//! Updates: the website's version.json says what's newest; the new program is downloaded, checked
//! against its published checksum and put in place of the running one.

use crate::net::Shield;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

pub const SITE: &str = "https://getrustify.pages.dev";

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Download {
    pub file: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    files: HashMap<String, Download>,
}

pub enum State {
    Idle,
    /// true: the user asked, so say it when there's nothing new.
    Checking(bool, poll_promise::Promise<Result<Option<Release>, String>>),
    Available(Release),
    Installing(Release, std::sync::Arc<AtomicU64>, poll_promise::Promise<Result<(), String>>),
    /// In place: starts with the next launch.
    Ready(Release),
}

fn site() -> String {
    crate::api::dev_override("RUSTIFY_UPDATE_BASE").unwrap_or_else(|| SITE.into())
}

/// Is version `a` newer than `b`? (1.10.0 is newer than 1.9.2.)
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|p| p.parse::<u32>().unwrap_or(0)).chain([0, 0, 0]).take(3).collect::<Vec<_>>();
    parts(a) > parts(b)
}

fn this_computer() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => "windows",
        ("linux", "x86_64") => "linux",
        ("android", _) => "android",
        _ => "other",
    }
}

impl Release {
    pub fn download(&self) -> Option<&Download> {
        // Only a plain file name on Rustify's own site.
        self.files.get(this_computer()).filter(|d| d.sha256.len() == 64 && !d.file.contains(['/', '\\', ':']))
    }
    /// Can Rustify replace itself here? Otherwise "Update" opens the website.
    pub fn installs_itself(&self) -> bool {
        cfg!(any(windows, target_os = "linux")) && self.download().is_some()
    }
}

pub fn check(shield: &Shield) -> Result<Option<Release>, String> {
    let url = format!("{}/version.json", site());
    shield.check(&url)?;
    let mut resp = crate::net::agent().get(&url).call().map_err(|e| format!("Couldn't check for updates: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Couldn't check for updates (HTTP {}).", resp.status().as_u16()));
    }
    let r: Release = resp.body_mut().read_json().map_err(|_| "The update information couldn't be read.".to_string())?;
    Ok(newer(&r.version, env!("CARGO_PKG_VERSION")).then_some(r))
}

fn old_copy(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("{}.old", exe.file_name().and_then(|n| n.to_str()).unwrap_or("rustify")))
}

/// Download `r` and swap it in. The running program keeps working; the new one starts next time.
pub fn install(shield: &Shield, r: &Release, got: &AtomicU64) -> Result<(), String> {
    let d = r.download().ok_or("There's no download for this kind of computer.")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // An app image or a link: replace the real file.
    let exe = exe.canonicalize().unwrap_or(exe);
    let dir = exe.parent().ok_or("Rustify's folder couldn't be found.")?;
    let no_write = |e: std::io::Error| format!("Rustify can't change its own folder ({e}). Download the new version from {SITE} instead.");
    let fresh = dir.join("rustify-update.tmp");
    std::fs::File::create(&fresh).map_err(no_write)?;
    let url = format!("{}/{}?v={}", site(), d.file, r.version);
    let mut done = crate::ytdlp::download(shield, &url, &d.sha256.to_lowercase(), &fresh, Some(got));
    if done.is_ok() && d.file.ends_with(".tar.gz") {
        done = std::fs::File::open(&fresh).map_err(|e| e.to_string()).and_then(|f| untar_one(flate2::read::GzDecoder::new(f), "rustify")).and_then(|bytes| std::fs::write(&fresh, bytes).map_err(|e| e.to_string()));
    }
    done = done.and_then(|_| crate::ytdlp::make_runnable(&fresh));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&fresh);
        return Err(e);
    }
    swap(&exe, &fresh).map_err(no_write)
}

/// Put `fresh` in `exe`'s place. A running program can be renamed (not overwritten) on Windows;
/// if the second step fails, the first is undone so Rustify is never left without its program.
fn swap(exe: &Path, fresh: &Path) -> std::io::Result<()> {
    let old = old_copy(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    std::fs::rename(fresh, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(fresh);
    })
}

/// After an update: remove the replaced program (the old copy may still be closing).
pub fn clean_up() {
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else { return };
        let old = old_copy(&exe.canonicalize().unwrap_or(exe));
        for _ in 0..10 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
}

/// Rustify's program file, also after an update replaced it.
pub fn program() -> Option<PathBuf> {
    // Linux names the renamed file: take the one in its place.
    let s = std::env::current_exe().ok()?.display().to_string();
    Some(PathBuf::from(s.trim_end_matches(" (deleted)").trim_end_matches(".old")))
}

/// Start Rustify again (called as the old one closes).
pub fn relaunch() {
    if let Some(exe) = program() {
        let _ = std::process::Command::new(exe).spawn();
    }
}

/// One file's contents out of a tar archive, found by its file name.
pub fn untar_one(mut tar: impl Read, name: &str) -> Result<Vec<u8>, String> {
    let bad = || "The download is damaged.".to_string();
    let mut head = [0u8; 512];
    loop {
        tar.read_exact(&mut head).map_err(|_| bad())?;
        if head.iter().all(|b| *b == 0) {
            return Err(bad());
        }
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(&head[r]).trim_matches(['\0', ' ']).to_string();
        let size = u64::from_str_radix(&text(124..136), 8).map_err(|_| bad())?;
        let path = text(0..100);
        let is_file = matches!(head[156], b'0' | 0);
        let padded = size.div_ceil(512) * 512;
        if is_file && path.rsplit('/').next() == Some(name) {
            let mut out = Vec::new();
            tar.take(size).read_to_end(&mut out).map_err(|_| bad())?;
            return if out.len() as u64 == size { Ok(out) } else { Err(bad()) };
        }
        std::io::copy(&mut tar.by_ref().take(padded), &mut std::io::sink()).map_err(|_| bad())?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(newer("1.10.0", "1.9.9") && newer("v2.0.0", "1.99.99") && newer("1.3", "1.2.6"));
        assert!(!newer("1.3.0", "1.3.0") && !newer("1.2.9", "1.3.0") && !newer("junk", "1.0.0"));
    }

    #[test]
    fn swaps_and_undoes() {
        let d = std::env::temp_dir().join(format!("rustify-swap-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, new) = (d.join("app"), d.join("new"));
        std::fs::write(&exe, "old").unwrap();
        // Nothing to put in place: the program must still be there.
        assert!(swap(&exe, &new).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
        std::fs::write(&new, "new").unwrap();
        swap(&exe, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(old_copy(&exe)).unwrap(), "old");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_plain_file_names() {
        let r: Release = serde_json::from_str(&format!(r#"{{"version":"9.0.0","files":{{"{}":{{"file":"../evil","sha256":"{}","size":1}}}}}}"#, this_computer(), "a".repeat(64))).unwrap();
        assert!(r.download().is_none());
    }

    #[test]
    fn untars() {
        let entry = |name: &str, body: &[u8]| {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[124..135].copy_from_slice(format!("{:011o}", body.len()).as_bytes());
            h[156] = b'0';
            let mut v = h.to_vec();
            v.extend(body);
            v.resize(v.len().div_ceil(512) * 512, 0);
            v
        };
        let mut tar = entry("rustify/README.txt", &[b'x'; 700]);
        tar.extend(entry("rustify/rustify", b"program"));
        tar.extend([0u8; 1024]);
        assert_eq!(untar_one(&tar[..], "rustify").unwrap(), b"program");
        assert!(untar_one(&tar[..], "missing").is_err());
        assert!(untar_one(&tar[..1500], "rustify").is_err());
    }
}
