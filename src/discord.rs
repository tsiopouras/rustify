//! Discord Rich Presence over Discord's local IPC socket (no SDK).
//!
//! Frames are: op (u32 LE), length (u32 LE), JSON. Op 0 = handshake, 1 = command.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Presence {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub image: Option<String>,
    /// Unix ms when the song started / will end (only while playing).
    pub span: Option<(i64, i64)>,
}

pub enum Msg {
    Set(Option<Presence>),
    Stop,
}

#[cfg(windows)]
type Conn = std::fs::File;
#[cfg(not(windows))]
type Conn = std::os::unix::net::UnixStream;

fn connect() -> Option<Conn> {
    for i in 0..10 {
        #[cfg(windows)]
        let c = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}"));
        #[cfg(not(windows))]
        let c = {
            let dir = std::env::var("XDG_RUNTIME_DIR").or_else(|_| std::env::var("TMPDIR")).unwrap_or_else(|_| "/tmp".into());
            std::os::unix::net::UnixStream::connect(format!("{dir}/discord-ipc-{i}"))
        };
        if let Ok(c) = c {
            return Some(c);
        }
    }
    None
}

pub fn frame(op: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn read_frame(c: &mut Conn) -> std::io::Result<Value> {
    let mut head = [0u8; 8];
    c.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let mut body = vec![0u8; len.min(1 << 20)];
    c.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body).unwrap_or(Value::Null))
}

pub fn activity(p: &Presence) -> Value {
    let mut a = json!({
        "type": 2, // "Listening to"
        "details": truncate(&p.title, 128),
        "state": truncate(&format!("by {}", p.artist), 128),
    });
    if let Some((start, end)) = p.span {
        a["timestamps"] = json!({ "start": start, "end": end });
    } else {
        a["state"] = json!(truncate(&format!("by {} · Paused", p.artist), 128));
    }
    let mut assets = json!({ "large_text": truncate(if p.album.is_empty() { "Rustify" } else { &p.album }, 128) });
    if let Some(img) = &p.image {
        assets["large_image"] = json!(img);
    }
    a["assets"] = assets;
    a
}

fn truncate(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if t.chars().count() < 2 { format!("{t}  ") } else { t }
}

fn send_activity(c: &mut Conn, p: &Option<Presence>, nonce: &mut u64) -> std::io::Result<()> {
    *nonce += 1;
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": p.as_ref().map(activity) },
        "nonce": nonce.to_string(),
    });
    c.write_all(&frame(1, &payload))?;
    read_frame(c).map(|_| ())
}

/// Background worker: keeps one connection, reconnecting when Discord restarts.
pub fn spawn(app_id: String) -> Sender<Msg> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("discord-rpc".into()).spawn(move || run(app_id, rx));
    tx
}

fn run(app_id: String, rx: Receiver<Msg>) {
    let mut conn: Option<Conn> = None;
    let mut want: Option<Presence> = None;
    let mut sent: Option<Option<Presence>> = None;
    let mut nonce = 0u64;
    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Msg::Set(p)) => want = p,
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                if let Some(c) = conn.as_mut() {
                    let _ = send_activity(c, &None, &mut nonce);
                }
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if conn.is_none() {
            conn = connect().and_then(|mut c| {
                c.write_all(&frame(0, &json!({ "v": 1, "client_id": app_id }))).ok()?;
                read_frame(&mut c).ok()?;
                Some(c)
            });
            sent = None;
        }
        if let Some(c) = conn.as_mut() {
            if sent.as_ref() != Some(&want) {
                if send_activity(c, &want, &mut nonce).is_ok() {
                    sent = Some(want.clone());
                } else {
                    conn = None; // Discord closed; retry on the next message or in 15 s.
                }
            }
        }
    }
}

pub fn valid_app_id(id: &str) -> bool {
    (17..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_little_endian_op_len_json() {
        let f = frame(1, &json!({"a": 1}));
        assert_eq!(&f[..4], &1u32.to_le_bytes());
        assert_eq!(u32::from_le_bytes([f[4], f[5], f[6], f[7]]) as usize, f.len() - 8);
        assert_eq!(&f[8..], br#"{"a":1}"#);
    }

    #[test]
    fn activity_shape() {
        let p = Presence { title: "Song".into(), artist: "Band".into(), album: "LP".into(), image: Some("https://x/y.jpg".into()), span: Some((1, 2)) };
        let a = activity(&p);
        assert_eq!(a["type"], 2);
        assert_eq!(a["timestamps"]["end"], 2);
        assert_eq!(a["assets"]["large_image"], "https://x/y.jpg");
        let paused = activity(&Presence { span: None, ..p });
        assert!(paused["state"].as_str().unwrap().contains("Paused"));
        assert!(valid_app_id("123456789012345678"));
        assert!(!valid_app_id("abc"));
    }
}
