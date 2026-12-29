//! Running yt-dlp for the YouTube bridge (opt-in, personal use), and setting it up.
//!
//! YouTube now needs a JavaScript runtime (Deno) to hand out most audio streams. Without one,
//! yt-dlp often finds no audio at all: "Requested format is not available". Rustify can fetch
//! both official programs itself, and falls back through the ways YouTube offers audio.

use crate::config::config_dir;
use crate::net::Shield;
use serde_json::json;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static YTDLP: parking_lot::Mutex<Option<PathBuf>> = parking_lot::Mutex::new(None);
static COOKIES: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());
/// Set when this yt-dlp is too old to know `--js-runtimes`.
static NO_JS_OPTION: AtomicBool = AtomicBool::new(false);

pub fn set_path(path: Option<PathBuf>) {
    NO_JS_OPTION.store(false, Ordering::Relaxed);
    *YTDLP.lock() = path;
}

pub fn path() -> Option<PathBuf> {
    YTDLP.lock().clone()
}

/// Can YouTube be used: with yt-dlp here, or through the PC this phone is linked to?
pub fn ready() -> bool {
    path().is_some() || crate::pclink::linked()
}

/// The first `n` videos for a search, as yt-dlp's JSON lines.
pub fn search(n: usize, q: &str) -> Result<Vec<u8>, String> {
    if crate::pclink::linked() {
        return crate::pclink::ask(json!({ "do": "search", "n": n, "q": q }));
    }
    run_once(&["--flat-playlist", "--dump-json", &format!("ytsearch{n}:{q}")], "").map_err(|e| explain(&e))
}

/// A playlist or video page, as yt-dlp's JSON.
pub fn playlist(link: &str) -> Result<Vec<u8>, String> {
    if crate::pclink::linked() {
        return crate::pclink::ask(json!({ "do": "playlist", "link": link }));
    }
    run_maybe_signed_in(&["--flat-playlist", "--dump-single-json", link])
}

/// Settings: let yt-dlp use this browser's YouTube sign-in (private playlists, age limits).
pub fn set_cookies(browser: &str) {
    *COOKIES.lock() = browser.to_string();
}

/// Where Rustify keeps the copies it set up itself.
fn tools_dir() -> PathBuf {
    config_dir().join("tools")
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// A program: Rustify's own copy (kept up to date), else next to Rustify.exe, else on PATH.
fn locate_tool(name: &str) -> Option<PathBuf> {
    let file = exe(name);
    let mut places = vec![tools_dir().join(&file)];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        places.push(dir.join(&file));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&paths).map(|d| d.join(&file)));
    }
    places.into_iter().find(|p| p.is_file())
}

/// yt-dlp: the path from Settings first.
pub fn locate(custom: &str) -> Option<PathBuf> {
    let custom = custom.trim().trim_matches('"');
    Some(PathBuf::from(custom)).filter(|p| !custom.is_empty() && p.is_file()).or_else(|| locate_tool("yt-dlp"))
}

/// The JavaScript runtimes yt-dlp can use here, as `--js-runtimes` values.
fn js_runtimes() -> Vec<String> {
    [("deno", "deno"), ("node", "node"), ("qjs", "quickjs"), ("bun", "bun")]
        .iter()
        .filter_map(|(file, name)| locate_tool(file).map(|p| format!("{name}:{}", p.display())))
        .collect()
}

/// Deno counts; an installed Node or Bun is used too, but may be too old for yt-dlp.
pub fn has_deno() -> bool {
    locate_tool("deno").is_some()
}

fn command(exe: &Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    cmd
}

fn run_once(args: &[&str], cookies: &str) -> Result<Vec<u8>, String> {
    let exe = path().ok_or("The YouTube bridge is off (Settings → Music source).")?;
    let js = if NO_JS_OPTION.load(Ordering::Relaxed) { Vec::new() } else { js_runtimes() };
    let mut cmd = command(&exe);
    cmd.args(["--ignore-config", "--no-warnings", "--quiet", "--socket-timeout", "20"]);
    for r in &js {
        cmd.args(["--js-runtimes", r]);
    }
    if !cookies.is_empty() {
        cmd.args(["--cookies-from-browser", cookies]);
    }
    let out = cmd.args(args).stdin(std::process::Stdio::null()).output().map_err(|e| format!("Couldn't run yt-dlp: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if !js.is_empty() && err.contains("no such option: --js-runtimes") {
        NO_JS_OPTION.store(true, Ordering::Relaxed);
        return run_once(args, cookies);
    }
    let last = err.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("it stopped with an error");
    Err(last.trim_start_matches("ERROR: ").to_string())
}

/// Run yt-dlp; if that fails, once more with the browser's YouTube sign-in (when chosen in
/// Settings). Not the other way round: signed in, YouTube offers fewer audio formats, and a
/// browser that keeps its cookies locked would break everything.
fn run_maybe_signed_in(args: &[&str]) -> Result<Vec<u8>, String> {
    let cookies = COOKIES.lock().clone();
    match run_once(args, "") {
        Err(_) if !cookies.is_empty() => run_once(args, &cookies),
        r => r,
    }
    .map_err(|e| explain(&e))
}

const UPDATE_HINT: &str = "Press “Set up” under Settings → Music source to get the newest yt-dlp and the helper it needs.";

/// yt-dlp's last error line, with what to do about it for the ones that have an answer.
fn explain(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("format is not available") || l.contains("only images are available") {
        format!("YouTube didn't offer any audio for this one (format is not available). If it's every song: {UPDATE_HINT}")
    } else if l.contains("not a bot") {
        "YouTube is asking this connection to prove it isn't a bot. Wait a while, or choose your browser under Settings → Music source → “Use my browser's YouTube sign-in”.".into()
    } else if l.contains("http error 403") || l.contains("failed to extract any player response") || l.contains("nsig") || l.contains("signature") {
        format!("yt-dlp: {e}\n{UPDATE_HINT}")
    } else {
        format!("yt-dlp: {e}")
    }
}

/// Is this about the one video (another upload of the song may work), rather than the
/// connection or yt-dlp itself?
pub fn is_video_problem(e: &str) -> bool {
    let l = e.to_lowercase();
    ["unavailable", "not available", "private video", "removed", "copyright", "confirm your age", "age-restricted", "members-only", "terminated", "drm", "live event", "premieres in", "couldn't decode", "no longer"]
        .iter()
        .any(|x| l.contains(x))
}

/// Audio Rustify can decode (stereo AAC-LC), best first: a plain audio file, any audio-only
/// stream, the old 360p file with its sound, then the HLS streams.
const FORMATS: &str = "bestaudio[acodec=mp4a.40.2][protocol=https][audio_channels<=?2]\
/bestaudio[acodec=mp4a.40.2][protocol^=http][audio_channels<=?2]\
/18\
/bestaudio[acodec=mp4a.40.2]\
/worst[acodec=mp4a.40.2]";

/// The sound of a video.
pub fn audio(id: &str, data_saver: bool) -> Result<Vec<u8>, String> {
    if crate::pclink::linked() {
        return crate::pclink::ask(json!({ "do": "audio", "id": id, "saver": data_saver }));
    }
    let url = format!("https://www.youtube.com/watch?v={id}");
    // (YouTube Premium accounts are offered twice the usual bitrate.)
    let formats = if data_saver { format!("bestaudio[acodec=mp4a.40.2][protocol^=http][abr<=140]/{FORMATS}") } else { FORMATS.to_string() };
    let base = ["-f", &formats, "--no-playlist", "-o", "-"];
    let cookies = COOKIES.lock().clone();
    // The usual way, then signed in, then as other kinds of player: YouTube limits each differently.
    let mut ways: Vec<(&str, &[&str])> = vec![("", &[])];
    if !cookies.is_empty() {
        ways.push((&cookies, &[]));
    }
    ways.push(("", &["--extractor-args", "youtube:player_client=android_vr,web_embedded,visionos,mweb,ios_producer"]));
    let mut first_err = None;
    for (cookies, extra) in ways {
        let args: Vec<&str> = base.iter().chain(extra).copied().chain([url.as_str()]).collect();
        match run_once(&args, cookies) {
            Ok(out) if !out.is_empty() => return Ok(ts_to_adts(&out).unwrap_or(out)),
            Ok(_) => {
                first_err.get_or_insert("yt-dlp returned no audio for this video.".to_string());
            }
            Err(e) => {
                let gone = is_video_problem(&e) && !e.contains("format is not available") && !e.to_lowercase().contains("age");
                first_err.get_or_insert(e);
                if gone {
                    break; // deleted, private or blocked: no other way in
                }
            }
        }
    }
    Err(explain(&first_err.unwrap_or_default()))
}

/// HLS audio arrives in an MPEG transport stream: take the AAC (ADTS) out of it.
/// `None` when the data isn't a transport stream.
fn ts_to_adts(ts: &[u8]) -> Option<Vec<u8>> {
    if ts.len() < 188 * 2 || ts[0] != 0x47 || ts[188] != 0x47 {
        return None;
    }
    let mut out = Vec::new();
    let mut audio_pid = None;
    for p in ts.chunks_exact(188) {
        if p[0] != 0x47 {
            continue;
        }
        let start = p[1] & 0x40 != 0;
        let pid = u16::from_be_bytes([p[1] & 0x1f, p[2]]);
        let mut at = 4;
        if p[3] & 0x20 != 0 {
            at += 1 + p[4] as usize; // adaptation field
        }
        if p[3] & 0x10 == 0 || at >= 188 {
            continue;
        }
        let mut data = &p[at..];
        if start {
            if data.len() < 9 || data[..3] != [0, 0, 1] {
                continue; // tables, not media
            }
            // Audio stream ids are 0xC0–0xDF; keep to the first one.
            if !(0xc0..0xe0).contains(&data[3]) || audio_pid.is_some_and(|a| a != pid) {
                continue;
            }
            audio_pid = Some(pid);
            data = data.get(9 + data[8] as usize..).unwrap_or_default();
        } else if audio_pid != Some(pid) {
            continue;
        }
        out.extend_from_slice(data);
    }
    (!out.is_empty()).then_some(out)
}

// ---------------------------------------------------------------------------------------------
// Setup: the official releases, checked against their published checksums.

/// Release file names for this computer: (yt-dlp, Deno).
fn assets() -> Option<(&'static str, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => ("yt-dlp.exe", "deno-x86_64-pc-windows-msvc.zip"),
        ("linux", "x86_64") => ("yt-dlp_linux", "deno-x86_64-unknown-linux-gnu.zip"),
        ("linux", "aarch64") => ("yt-dlp_linux_aarch64", "deno-aarch64-unknown-linux-gnu.zip"),
        ("macos", "aarch64") => ("yt-dlp_macos", "deno-aarch64-apple-darwin.zip"),
        ("macos", _) => ("yt-dlp_macos", "deno-x86_64-apple-darwin.zip"),
        _ => return None,
    })
}

/// The SHA-256 for `name` in a checksum file: "hash  name" rows, or one file's hash on its own.
fn checksum(list: &str, name: &str) -> Option<String> {
    let is_hash = |w: &str| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit());
    let hash = |l: &str| l.split_whitespace().find(|w| is_hash(w)).map(str::to_lowercase);
    let named: Vec<&str> = list.lines().filter(|l| l.split_whitespace().any(is_hash) && l.split_whitespace().count() == 2).collect();
    match named.iter().find(|l| l.split_whitespace().last() == Some(name)) {
        Some(l) => hash(l),
        None if named.is_empty() => list.lines().find_map(hash),
        None => None,
    }
}

/// Download to `to` and check it. The file only appears under its name once it's verified.
/// `got` counts the bytes received so far. An empty `sum`: the publisher gives no checksum.
pub fn download(shield: &Shield, url: &str, sum: &str, to: &Path, got: Option<&std::sync::atomic::AtomicU64>) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    shield.trust_url(url);
    shield.check(url)?;
    let _ = crate::net::agent(); // installs the TLS provider
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(900))).timeout_connect(Some(Duration::from_secs(20))).tls_config(crate::net::tls()).build().into();
    let fail = |e: String| format!("Couldn't download from {}: {e}", crate::net::host_of(url));
    let mut body = agent.get(url).call().map_err(|e| fail(e.to_string()))?.into_body().into_reader();
    let part = to.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = body.read(&mut buf).map_err(|e| fail(e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        if let Some(got) = got {
            got.fetch_add(n as u64, Ordering::Relaxed);
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    drop(file);
    let sha: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !sum.is_empty() && sha != sum {
        let _ = std::fs::remove_file(&part);
        return Err("A download didn't match its published checksum, so it was deleted. Try again.".into());
    }
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}

fn text(shield: &Shield, url: &str) -> Result<String, String> {
    shield.trust_url(url);
    shield.check(url)?;
    crate::net::agent().get(url).call().map_err(|e| format!("Couldn't reach GitHub: {e}"))?.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// Unpack one file from a zip archive.
pub fn unzip_one(zip: &Path, name: &str, to: &Path) -> Result<(), String> {
    let bad = || "The downloaded archive couldn't be read.".to_string();
    let io = |e: std::io::Error| e.to_string();
    let mut f = std::fs::File::open(zip).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    let u16_at = |b: &[u8], i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let u32_at = |b: &[u8], i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64);
    // The archive's list of files is at its end.
    let tail_at = len.saturating_sub(66_000);
    f.seek(SeekFrom::Start(tail_at)).map_err(io)?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).map_err(io)?;
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(bad)?;
    let (size, start) = (u32_at(&tail, end + 12).ok_or_else(bad)?, u32_at(&tail, end + 16).ok_or_else(bad)?);
    if start + size > len {
        return Err(bad());
    }
    f.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut dir = vec![0; size as usize];
    f.read_exact(&mut dir).map_err(io)?;
    let mut at = 0;
    while dir.get(at..at + 4) == Some(b"PK\x01\x02".as_slice()) {
        let (method, packed) = (u16_at(&dir, at + 10).ok_or_else(bad)?, u32_at(&dir, at + 20).ok_or_else(bad)?);
        let (n, x, c) = (u16_at(&dir, at + 28).ok_or_else(bad)?, u16_at(&dir, at + 30).ok_or_else(bad)?, u16_at(&dir, at + 32).ok_or_else(bad)?);
        let offset = u32_at(&dir, at + 42).ok_or_else(bad)?;
        if dir.get(at + 46..at + 46 + n) != Some(name.as_bytes()) {
            at += 46 + n + x + c;
            continue;
        }
        let mut head = [0; 30];
        f.seek(SeekFrom::Start(offset)).map_err(io)?;
        f.read_exact(&mut head).map_err(io)?;
        let skip = 30 + u16_at(&head, 26).ok_or_else(bad)? + u16_at(&head, 28).ok_or_else(bad)?;
        f.seek(SeekFrom::Start(offset + skip as u64)).map_err(io)?;
        let part = to.with_extension("part");
        let mut out = std::fs::File::create(&part).map_err(io)?;
        let data = f.take(packed);
        match method {
            0 => std::io::copy(&mut { data }, &mut out),
            8 => std::io::copy(&mut flate2::read::DeflateDecoder::new(data), &mut out),
            _ => return Err(bad()),
        }
        .map_err(io)?;
        drop(out);
        return std::fs::rename(&part, to).map_err(io);
    }
    Err(bad())
}

#[cfg(unix)]
pub fn make_runnable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}
#[cfg(not(unix))]
pub fn make_runnable(_: &Path) -> Result<(), String> {
    Ok(())
}

fn older_than(p: &Path, days: u64) -> bool {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(days * 86_400))
}

/// Get the newest yt-dlp and, when it's missing or old, Deno.
pub fn set_up(shield: &Shield) -> Result<(), String> {
    let (ytdlp, deno) = assets().ok_or("There's no yt-dlp for this kind of device.")?;
    let dir = tools_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let base = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
    let sum = checksum(&text(shield, &format!("{base}/SHA2-256SUMS"))?, ytdlp).ok_or("GitHub's checksum list doesn't have yt-dlp in it.")?;
    let fresh = dir.join("yt-dlp.new");
    download(shield, &format!("{base}/{ytdlp}"), &sum, &fresh, None)?;
    make_runnable(&fresh)?;
    std::fs::rename(&fresh, dir.join(exe("yt-dlp"))).map_err(|e| format!("Couldn't replace yt-dlp ({e}). Stop the music and try again."))?;
    let own = dir.join(exe("deno"));
    if !has_deno() || older_than(&own, 60) {
        let base = "https://github.com/denoland/deno/releases/latest/download";
        let sum = checksum(&text(shield, &format!("{base}/{deno}.sha256sum"))?, deno).ok_or("GitHub's checksum for Deno couldn't be read.")?;
        let zip = dir.join("deno.zip");
        download(shield, &format!("{base}/{deno}"), &sum, &zip, None)?;
        let done = unzip_one(&zip, &exe("deno"), &own).and_then(|_| make_runnable(&own));
        let _ = std::fs::remove_file(&zip);
        done?;
    }
    Ok(())
}

/// YouTube changes often and old yt-dlp versions stop working: is Rustify's own copy due an update?
pub fn update_due() -> bool {
    let p = tools_dir().join(exe("yt-dlp"));
    path().as_ref() == Some(&p) && older_than(&p, 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums() {
        let h = "a".repeat(64);
        let b = "b".repeat(64);
        assert_eq!(checksum(&format!("{b}  yt-dlp\n{h}  yt-dlp.exe\n"), "yt-dlp.exe"), Some(h.clone()));
        assert_eq!(checksum(&format!("{b}  yt-dlp\n{b}  other\n"), "yt-dlp.exe"), None);
        // Deno's Windows checksum file is PowerShell output.
        assert_eq!(checksum(&format!("\r\nAlgorithm : SHA256\r\nHash      : {}\r\nPath      : C:\\a\\x.zip\r\n", h.to_uppercase()), "x.zip"), Some(h));
    }

    #[test]
    fn tells_song_problems_from_connection_problems() {
        assert!(is_video_problem("[youtube] x: Video unavailable. This video is not available"));
        assert!(is_video_problem(&explain("[youtube] x: Requested format is not available. Use --list-formats")));
        assert!(!is_video_problem("Unable to download API page: HTTP Error 403: Forbidden"));
        assert!(!is_video_problem(&explain("Sign in to confirm you’re not a bot.")));
    }

    #[test]
    fn transport_streams() {
        assert!(ts_to_adts(b"not a transport stream").is_none());
        let mut p = vec![0xffu8; 188 * 2];
        p[..4].copy_from_slice(&[0x47, 0x41, 0x00, 0x10]);
        p[4..13].copy_from_slice(&[0, 0, 1, 0xc0, 0, 0, 0x80, 0, 2]);
        p[188..192].copy_from_slice(&[0x47, 0x01, 0x00, 0x10]);
        // First packet: 4 header + 9 PES header + 2 extra; second: 4 header.
        assert_eq!(ts_to_adts(&p).unwrap().len(), (188 - 15) + (188 - 4));
    }

    /// Every shape of audio the fallbacks can hand over decodes and seeks. Needs sample files:
    /// `RUSTIFY_SAMPLES=dir cargo test fallback_audio -- --ignored`.
    #[test]
    #[ignore]
    fn fallback_audio_decodes() {
        use rodio::Source;
        let dir = std::env::var("RUSTIFY_SAMPLES").unwrap();
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let raw = std::fs::read(f.path()).unwrap();
            let media = crate::free::Media::Mem(std::sync::Arc::new(ts_to_adts(&raw).unwrap_or(raw)));
            let mut d = crate::local::decoder(&media).unwrap_or_else(|e| panic!("{:?}: {e}", f.path()));
            let total = d.total_duration();
            let rate = d.sample_rate().get() as usize * d.channels().get() as usize;
            let forward = d.try_seek(Duration::from_secs(12)).is_ok();
            let back = d.try_seek(Duration::from_secs(3)).is_ok();
            let left = d.count() as f32 / rate as f32;
            println!("{:?} total {total:?} seek {forward}/{back} left after 3s: {left:.2}", f.file_name());
        }
    }

    /// Import through a yt-dlp (or a stand-in): `RUSTIFY_YTDLP=path cargo test imports_songs -- --ignored`.
    #[test]
    #[ignore]
    fn imports_songs() {
        set_path(Some(std::env::var("RUSTIFY_YTDLP").unwrap().into()));
        crate::free::set_audius(false);
        let shield = Shield::new(Default::default(), true);
        for input in [
            "Track Name,Artist Name(s),Duration (ms)\nBlinding Lights,The Weeknd,200040\nSomeone Like You,Adele,285000\nNo Such Song,Nobody,100000",
            "https://music.youtube.com/playlist?list=PLx",
        ] {
            let i = crate::free::import(&shield, None, input, &Default::default()).unwrap();
            println!("{}: {:?} missing {:?}", i.name, i.tracks.iter().map(|t| (&t.id, &t.artist, &t.title)).collect::<Vec<_>>(), i.missing);
        }
    }

    /// Needs the network: `cargo test --release setup_works -- --ignored`.
    #[test]
    #[ignore]
    fn setup_works() {
        let shield = Shield::new(Default::default(), true);
        set_up(&shield).unwrap();
        for t in ["yt-dlp", "deno"] {
            let out = command(&tools_dir().join(exe(t))).arg("--version").output().unwrap();
            assert!(out.status.success());
            println!("{t} {}", String::from_utf8_lossy(&out.stdout));
        }
    }
}
