//! Stream from your PC: Rustify on a computer fetches YouTube songs with its yt-dlp and hands
//! them to Rustify on your phone, where yt-dlp can't run.
//!
//! The phone knows a pairing code shown on the PC. The code itself is never sent: both sides
//! prove they know it (HMAC-SHA256) over a number that's new for every connection, and the
//! answers are signed too. The phone can only ask for a search, a playlist or a song's sound;
//! nothing it sends reaches a command line unchecked.
//!
//! One question per connection:
//!   PC:    RUSTIFY1 <nonce>
//!   phone: <proof> <question as JSON>
//!   PC:    wait            (every few seconds while yt-dlp works)
//!   PC:    ok|no <length> <proof>, then that many bytes (`no`: the error message)

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PORT: u16 = 47815;
const HELLO: &str = "RUSTIFY1";
/// The PC says "wait" this often, so the phone notices within `PATIENCE` when it's gone.
const BEAT: Duration = Duration::from_secs(4);
const PATIENCE: Duration = Duration::from_secs(15);
/// More than any song; keeps a broken answer from filling the phone's memory.
const MAX_ANSWER: usize = 300 * 1024 * 1024;

// ---------------------------------------------------------------------------------------------
// The pairing code

type Key = [u8; 32];

/// 12 letters and digits (60 random bits), without lookalikes: "7KQ2-M9XD-4RTB".
pub fn new_code() -> String {
    let mut b = [0u8; 12];
    getrandom::fill(&mut b).expect("the system's random numbers");
    let c: Vec<char> = b.iter().map(|x| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[(x % 32) as usize] as char).collect();
    c.chunks(4).map(|p| p.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// A typed code as meant: any case, spaces or dashes; O is 0, I and L are 1.
fn tidy(code: &str) -> String {
    code.to_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c { 'O' => '0', 'I' | 'L' => '1', c => c })
        .collect()
}

pub fn valid_code(code: &str) -> bool {
    tidy(code).len() == 12
}

fn key(code: &str) -> Key {
    Sha256::digest(format!("rustify pc stream {}", tidy(code))).into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn nonce() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system's random numbers");
    hex(&b)
}

/// HMAC-SHA256 over the parts, each with its length so they can't run into each other.
fn proof(key: &Key, parts: &[&[u8]]) -> String {
    let pad = |x: u8| {
        let mut p = [x; 64];
        p.iter_mut().zip(key).for_each(|(p, k)| *p ^= k);
        p
    };
    let mut inner = Sha256::new_with_prefix(pad(0x36));
    for p in parts {
        inner.update((p.len() as u64).to_le_bytes());
        inner.update(p);
    }
    hex(&Sha256::new_with_prefix(pad(0x5c)).chain_update(inner.finalize()).finalize())
}

/// Compare without giving away how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// One short line, never more than `max` bytes.
fn read_line(r: &mut impl BufRead, max: u64) -> std::io::Result<String> {
    let mut s = String::new();
    r.take(max).read_line(&mut s)?;
    if !s.ends_with('\n') {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    Ok(s.trim_end().to_string())
}

// ---------------------------------------------------------------------------------------------
// The PC

type Job = fn(&Value) -> Result<Vec<u8>, String>;

struct Server {
    stop: Arc<AtomicBool>,
    key: Arc<parking_lot::Mutex<Key>>,
    port: u16,
    threads: Vec<std::thread::JoinHandle<()>>,
}

static SERVER: parking_lot::Mutex<Option<Server>> = parking_lot::Mutex::new(None);

/// Settings: hand songs to phones that know the code (`None` = off).
pub fn serve(code: Option<&str>) -> Result<(), String> {
    let mut running = SERVER.lock();
    match (code.filter(|c| valid_code(c)), running.as_ref()) {
        (Some(c), Some(s)) => *s.key.lock() = key(c),
        (Some(c), None) => *running = Some(start(PORT, key(c), job)?),
        (None, _) => {
            if let Some(s) = running.take() {
                s.end();
            }
        }
    }
    Ok(())
}

fn start(port: u16, key: Key, job: Job) -> Result<Server, String> {
    let any = Ipv4Addr::UNSPECIFIED;
    let busy = |e: std::io::Error| format!("Couldn't start streaming to your phone ({e}). Is another Rustify open?");
    let tcp = TcpListener::bind((any, port)).map_err(busy)?;
    let port = tcp.local_addr().map_err(busy)?.port();
    let udp = UdpSocket::bind((any, port)).map_err(busy)?;
    // `end` wakes it; this is in case that packet gets lost.
    udp.set_read_timeout(Some(Duration::from_secs(5))).map_err(busy)?;
    let stop = Arc::new(AtomicBool::new(false));
    let key = Arc::new(parking_lot::Mutex::new(key));
    let (stop2, key2) = (stop.clone(), key.clone());
    let finder = std::thread::spawn(move || {
        let mut b = [0u8; 256];
        while !stop2.load(Ordering::Relaxed) {
            // (Windows reports a phone that left as an error here.)
            let Ok((n, from)) = udp.recv_from(&mut b) else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if let Some(reply) = here(&key2.lock(), &b[..n]) {
                let _ = udp.send_to(reply.as_bytes(), from);
            }
        }
    });
    let (stop2, key2) = (stop.clone(), key.clone());
    let door = std::thread::spawn(move || {
        let open = Arc::new(AtomicUsize::new(0));
        for s in tcp.incoming() {
            if stop2.load(Ordering::Relaxed) {
                break;
            }
            let Ok(s) = s else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if open.fetch_add(1, Ordering::Relaxed) >= 16 {
                open.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let (open, k) = (open.clone(), *key2.lock());
            std::thread::spawn(move || {
                let _ = answer(s, &k, job);
                open.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    Ok(Server { stop, key, port, threads: vec![finder, door] })
}

impl Server {
    fn end(self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake both so they see it.
        let me = (Ipv4Addr::LOCALHOST, self.port);
        let _ = TcpStream::connect(me);
        let _ = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|u| u.send_to(b"", me));
        for t in self.threads {
            let _ = t.join();
        }
    }
}

/// The reply to a phone looking for its PC; nothing for anyone who doesn't know the code.
fn here(key: &Key, ask: &[u8]) -> Option<String> {
    let mut w = std::str::from_utf8(ask).ok()?.split(' ');
    let (HELLO, nonce, p) = (w.next()?, w.next()?, w.next()?) else { return None };
    same(p, &proof(key, &[b"find", nonce.as_bytes()])).then(|| format!("{HELLO} {}", proof(key, &[b"here", nonce.as_bytes()])))
}

fn answer(mut s: TcpStream, key: &Key, job: Job) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let n = nonce();
    writeln!(s, "{HELLO} {n}")?;
    let line = read_line(&mut BufReader::new(&s), 8192)?;
    let (p, ask) = line.split_once(' ').unwrap_or_default();
    if !same(p, &proof(key, &[b"ask", n.as_bytes(), ask.as_bytes()])) {
        return s.write_all(b"code\n");
    }
    let v: Value = serde_json::from_str(ask).unwrap_or_default();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(job(&v)));
    let r = loop {
        match rx.recv_timeout(BEAT) {
            Ok(r) => break r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => s.write_all(b"wait\n")?,
            Err(_) => break Err("Something went wrong with that request.".into()),
        }
    };
    let (word, body) = match r {
        Ok(b) => ("ok", b),
        Err(e) => ("no", e.into_bytes()),
    };
    writeln!(s, "{word} {} {}", body.len(), proof(key, &[b"answer", n.as_bytes(), ask.as_bytes(), word.as_bytes(), &body]))?;
    s.write_all(&body)
}

/// What a phone may ask for. Everything is checked before yt-dlp sees it.
fn job(v: &Value) -> Result<Vec<u8>, String> {
    use crate::ytdlp;
    let s = |k: &str| v[k].as_str().unwrap_or("").trim();
    match s("do") {
        "hello" => Ok(json!({ "name": crate::player::this_pc_name(), "ready": ytdlp::path().is_some() }).to_string().into_bytes()),
        "search" => {
            let q: String = s("q").chars().filter(|c| !c.is_control()).take(300).collect();
            ytdlp::search(v["n"].as_u64().unwrap_or(10).clamp(1, 50) as usize, &q)
        }
        "playlist" if youtube_page(s("link")) => ytdlp::playlist(s("link")),
        "audio" if video_id(s("id")) => ytdlp::audio(s("id"), v["saver"].as_bool().unwrap_or(false)),
        _ => Err("Your PC's Rustify doesn't know this request. Update Rustify on both.".into()),
    }
}

fn video_id(id: &str) -> bool {
    (6..=20).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn youtube_page(link: &str) -> bool {
    ["https://www.youtube.com/", "https://youtube.com/", "https://m.youtube.com/", "https://music.youtube.com/", "https://youtu.be/"].iter().any(|h| link.starts_with(h))
        && !link.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// This PC's address on the home network, for typing in by hand.
pub fn own_address() -> Option<Ipv4Addr> {
    // Asks the system which way it would send; nothing is sent.
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    u.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match u.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(a) if !a.is_loopback() && !a.is_unspecified() => Some(a),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// The phone

#[derive(Clone)]
struct Link {
    key: Key,
    /// Typed in by hand; empty = look on the network.
    address: String,
    /// Where the PC last answered.
    at: Option<SocketAddr>,
    /// Couldn't be reached just now: don't make every song wait for the same answer.
    down: Option<Instant>,
}

static LINK: parking_lot::Mutex<Option<Link>> = parking_lot::Mutex::new(None);

pub const NOT_FOUND: &str = "Can't reach your PC. Check that it's on and awake, Rustify is open there with “Stream to my phone” on, both use the same Wi-Fi, and the pairing code is right.";
const WRONG_CODE: &str = "Your PC doesn't accept this code. Copy it again from Rustify on your PC (Settings → Music source).";

pub fn link(code: &str, address: &str) {
    *LINK.lock() = valid_code(code).then(|| Link { key: key(code), address: address.trim().into(), at: None, down: None });
}

pub fn linked() -> bool {
    LINK.lock().is_some()
}

/// Linked, but the PC didn't answer the last time.
pub fn unreachable() -> bool {
    LINK.lock().as_ref().is_some_and(|l| l.down.is_some())
}

/// Look for the PC again right away.
pub fn retry() {
    if let Some(l) = LINK.lock().as_mut() {
        l.down = None;
    }
}

/// Is the PC there and ready? Its name.
pub fn hello() -> Result<String, String> {
    retry();
    let v: Value = serde_json::from_slice(&ask(json!({ "do": "hello" }))?).map_err(|e| e.to_string())?;
    let name = v["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("your PC").to_string();
    if v["ready"].as_bool() == Some(true) { Ok(name) } else { Err(format!("Found {name}, but YouTube isn't set up there yet. On the PC: Settings → Music source → YouTube bridge → Set up.")) }
}

enum Failed {
    /// No connection, or it broke off: the PC may have a new address.
    Gone,
    /// The PC answered with this problem.
    Said(String),
}

/// Ask the PC something and wait for its answer.
pub fn ask(question: Value) -> Result<Vec<u8>, String> {
    let l = LINK.lock().clone().ok_or("No PC is linked (Settings → Music source).")?;
    if l.down.is_some_and(|t| t.elapsed() < Duration::from_secs(15)) {
        return Err(NOT_FOUND.into());
    }
    let q = question.to_string();
    let mut r = l.at.map_or(Err(Failed::Gone), |a| talk(a, &l.key, &q));
    if matches!(r, Err(Failed::Gone)) {
        let found = if l.address.is_empty() { find(&l.key, &everyone(PORT)) } else { resolve(&l.address) };
        if let Some(a) = found {
            r = talk(a, &l.key, &q);
            if !matches!(r, Err(Failed::Gone)) {
                note(&l, |l| l.at = found);
            }
        }
    }
    let gone = matches!(r, Err(Failed::Gone));
    note(&l, |l| l.down = gone.then(Instant::now));
    r.map_err(|e| match e {
        Failed::Gone => NOT_FOUND.into(),
        Failed::Said(e) => e,
    })
}

/// Remember something about the link, unless it was changed in Settings meanwhile.
fn note(was: &Link, f: impl FnOnce(&mut Link)) {
    if let Some(l) = LINK.lock().as_mut().filter(|l| l.key == was.key && l.address == was.address) {
        f(l);
    }
}

fn resolve(address: &str) -> Option<SocketAddr> {
    let a = address.trim();
    let all = if a.contains(':') { a.to_socket_addrs() } else { (a, PORT).to_socket_addrs() };
    all.ok()?.find(SocketAddr::is_ipv4)
}

/// Everyone on this network. Some routers only pass on one of the two.
fn everyone(port: u16) -> Vec<SocketAddr> {
    let mut to = vec![(Ipv4Addr::BROADCAST, port).into()];
    if let Some([a, b, c, _]) = own_address().map(|a| a.octets()) {
        to.push((Ipv4Addr::new(a, b, c, 255), port).into());
    }
    to
}

/// Call out on the network; only the PC with the same code can answer right.
fn find(key: &Key, to: &[SocketAddr]) -> Option<SocketAddr> {
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    u.set_broadcast(true).ok()?;
    let n = nonce();
    let call = format!("{HELLO} {n} {}", proof(key, &[b"find", n.as_bytes()]));
    let right = format!("{HELLO} {}", proof(key, &[b"here", n.as_bytes()]));
    let mut b = [0u8; 256];
    for _ in 0..4 {
        for a in to {
            let _ = u.send_to(call.as_bytes(), a);
        }
        let until = Instant::now() + Duration::from_millis(700);
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|l| !l.is_zero()) {
            u.set_read_timeout(Some(left)).ok()?;
            match u.recv_from(&mut b) {
                Ok((len, from)) if same(std::str::from_utf8(&b[..len]).unwrap_or(""), &right) => return Some(from),
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
    None
}

fn talk(at: SocketAddr, key: &Key, ask: &str) -> Result<Vec<u8>, Failed> {
    let gone = |_| Failed::Gone;
    let mut s = TcpStream::connect_timeout(&at, Duration::from_secs(4)).map_err(gone)?;
    s.set_read_timeout(Some(PATIENCE)).map_err(gone)?;
    s.set_write_timeout(Some(PATIENCE)).map_err(gone)?;
    let mut r = BufReader::new(s.try_clone().map_err(gone)?);
    let first = read_line(&mut r, 256).map_err(gone)?;
    let Some((HELLO, n)) = first.split_once(' ') else { return Err(Failed::Gone) };
    writeln!(s, "{} {ask}", proof(key, &[b"ask", n.as_bytes(), ask.as_bytes()])).map_err(gone)?;
    let line = loop {
        match read_line(&mut r, 256).map_err(gone)?.as_str() {
            "wait" => {}
            "code" => return Err(Failed::Said(WRONG_CODE.into())),
            l => break l.to_string(),
        }
    };
    let mut w = line.split(' ');
    let (word, len, p) = (w.next().unwrap_or(""), w.next().and_then(|l| l.parse::<usize>().ok()).unwrap_or(usize::MAX), w.next().unwrap_or(""));
    if len > MAX_ANSWER {
        return Err(Failed::Said("Your PC sent something Rustify can't use.".into()));
    }
    let mut body = Vec::new();
    r.take(len as u64).read_to_end(&mut body).map_err(gone)?;
    if body.len() != len {
        return Err(Failed::Gone);
    }
    if !same(p, &proof(key, &[b"answer", n.as_bytes(), ask.as_bytes(), word.as_bytes(), &body])) {
        return Err(Failed::Said("Something other than your PC answered. Rustify ignored it.".into()));
    }
    if word == "ok" { Ok(body) } else { Err(Failed::Said(format!("On your PC: {}", String::from_utf8_lossy(&body)))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(v: &Value) -> Result<Vec<u8>, String> {
        match v["do"].as_str() {
            Some("big") => Ok(vec![7; 3_000_000]),
            Some("slow") => {
                std::thread::sleep(BEAT + Duration::from_millis(300));
                Ok(b"done".to_vec())
            }
            _ => Err("This video is unavailable".into()),
        }
    }

    #[test]
    fn phone_and_pc() {
        let code = new_code();
        assert!(valid_code(&code) && !valid_code("1234"));
        let k = key(&code);
        assert_eq!(k, key(&code.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l")), "typed loosely");
        let s = start(0, k, echo).unwrap();
        let at: SocketAddr = (Ipv4Addr::LOCALHOST, s.port).into();
        assert_eq!(find(&k, &[at]), Some(at), "found by its code");
        assert_eq!(talk(at, &k, r#"{"do":"big"}"#).ok(), Some(vec![7; 3_000_000]));
        assert_eq!(talk(at, &k, r#"{"do":"slow"}"#).ok().as_deref(), Some(&b"done"[..]));
        let Err(Failed::Said(e)) = talk(at, &k, "{}") else { panic!() };
        assert!(crate::ytdlp::is_video_problem(&e), "another upload is still tried: {e}");
        // The wrong code gets nothing, and no answer to a search for the PC.
        let bad = key("0000-0000-0000");
        assert!(matches!(talk(at, &bad, r#"{"do":"big"}"#), Err(Failed::Said(e)) if e == WRONG_CODE));
        assert!(here(&bad, format!("{HELLO} ab {}", proof(&k, &[b"find", b"ab"])).as_bytes()).is_none());
        // A new code locks old phones out at once.
        *s.key.lock() = bad;
        assert!(matches!(talk(at, &k, "{}"), Err(Failed::Said(e)) if e == WRONG_CODE));
        let port = s.port;
        s.end();
        assert!(matches!(talk(at, &k, "{}"), Err(Failed::Gone)));
        start(port, k, echo).expect("the port is free again").end();
    }

    #[test]
    fn only_safe_questions() {
        for (link, ok) in [
            ("https://music.youtube.com/playlist?list=PL1", true),
            ("https://youtu.be/abc", true),
            ("--exec=calc", false),
            ("file:///etc/passwd", false),
            ("https://www.youtube.com.evil.com/", false),
            ("https://www.youtube.com/ --exec x", false),
        ] {
            assert_eq!(youtube_page(link), ok, "{link}");
        }
        assert!(video_id("dQw4w9WgXcQ") && !video_id("a b c d") && !video_id("../../x"));
        assert!(job(&json!({ "do": "audio", "id": "x;rm" })).is_err());
        assert!(job(&Value::Null).is_err());
    }
}
