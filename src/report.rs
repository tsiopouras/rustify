//! A small log kept on this computer, and the problem report built from it. Nothing is ever sent:
//! the user copies the report and decides who gets it.

use crate::config::config_dir;
use std::io::Write;
use std::path::PathBuf;

const MAX: u64 = 256 * 1024;
static LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

fn log_path() -> PathBuf {
    config_dir().join("rustify.log")
}
fn crash_path() -> PathBuf {
    config_dir().join("crash.txt")
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Leave out what doesn't belong in a report: the user's folder name, and links' query parts
/// (they can hold sign-in codes).
fn redact(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(home) = dirs::home_dir().map(|h| h.display().to_string()).filter(|h| h.len() > 3) {
        s = s.replace(&home, "~");
    }
    s.split(' ')
        .map(|w| match w.find("://").and_then(|i| w[i..].find('?').map(|q| i + q)) {
            Some(q) => format!("{}?…", &w[..q]),
            None => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn log(msg: impl AsRef<str>) {
    append(&format!("{} {}", stamp(), redact(msg.as_ref())), LOCK.lock());
}

fn append(line: &str, _guard: parking_lot::MutexGuard<'_, ()>) {
    let line = format!("{}\n", line.replace('\n', " | "));
    let path = log_path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Write down a crash as it happens, for the next start to offer.
pub fn install_crash_hook() {
    let _ = std::fs::create_dir_all(config_dir());
    log(format!("Rustify {} started ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    let before = std::panic::take_hook();
    let main = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        let text = redact(&format!("{} Rustify {} crashed on thread “{}”: {info}", stamp(), env!("CARGO_PKG_VERSION"), std::thread::current().name().unwrap_or("?")));
        if std::thread::current().id() == main {
            let _ = std::fs::write(crash_path(), &text);
        } else if let Some(guard) = LOCK.try_lock() {
            // A background job: only that job stops. (The lock may be held by the thread that crashed.)
            append(&text.replace("crashed on", "had an error on"), guard);
        }
        before(info);
    }));
}

/// Write down a crash Rust didn't see, unless the program already said more about it.
pub fn note_crash(why: &str) {
    if !crash_path().exists() {
        let _ = std::fs::write(crash_path(), format!("{} Rustify {} crashed: {why}", stamp(), env!("CARGO_PKG_VERSION")));
    }
}

/// The crash from last time, if there was one (told once).
pub fn take_crash() -> Option<String> {
    let text = std::fs::read_to_string(crash_path()).ok()?;
    let _ = std::fs::remove_file(crash_path());
    log(&text);
    Some(text)
}

/// The newest `n` log lines.
pub fn tail(n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(log_path()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

/// The text of a problem report: what's running, how it's set up, and the recent log.
pub fn build(facts: &[(&str, String)]) -> String {
    let mut out = format!("Rustify {} on {} {}\n", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    for (k, v) in facts {
        out.push_str(&format!("{k}: {}\n", redact(v)));
    }
    out.push_str("\nRecent log:\n");
    for l in tail(60) {
        out.push_str(&l);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn redacts_secrets_and_home() {
        let r = super::redact("GET https://accounts.spotify.com/authorize?code=SECRET failed");
        assert!(!r.contains("SECRET") && r.contains("accounts.spotify.com") && r.ends_with("failed"), "{r}");
        if let Some(h) = dirs::home_dir().filter(|h| h.display().to_string().len() > 3) {
            assert!(super::redact(&format!("open {}/x", h.display())).contains("open ~/x"));
        }
    }
}
