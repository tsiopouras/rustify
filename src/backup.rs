//! Daily copies of the Free-mode library (playlists and Liked Songs), and getting one back.

use crate::free::FreeLibrary;
use std::path::{Path, PathBuf};

const KEEP: usize = 14;

pub fn dir() -> PathBuf {
    crate::config::config_dir().join("backups")
}

pub struct Backup {
    pub path: PathBuf,
    pub date: String,
    pub songs: usize,
    pub playlists: usize,
}

fn is_empty(l: &FreeLibrary) -> bool {
    l.liked.is_empty() && l.playlists.is_empty()
}

pub fn read(path: &Path) -> Option<FreeLibrary> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Before the library changes for the first time today, keep it as it is.
pub fn keep_today(library: &Path) {
    keep(library, &dir(), &chrono::Local::now().format("%Y-%m-%d").to_string());
}

fn keep(library: &Path, dir: &Path, name: &str) {
    let to = dir.join(format!("library-{name}.json"));
    // An empty or unreadable library is no backup: it would only push a good one out.
    if to.exists() || read(library).is_none_or(|l| is_empty(&l)) || std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let part = to.with_extension("part");
    if std::fs::copy(library, &part).and_then(|_| std::fs::rename(&part, &to)).is_err() {
        return;
    }
    let mut all = files(dir);
    while all.len() > KEEP {
        let _ = std::fs::remove_file(all.pop().unwrap());
    }
}

/// Backup files, newest first.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

pub fn list() -> Vec<Backup> {
    files(&dir())
        .into_iter()
        .filter_map(|path| {
            let l = read(&path)?;
            let date = path.file_stem()?.to_str()?.trim_start_matches("library-").to_string();
            Some(Backup { date, songs: l.liked.len() + l.playlists.iter().map(|p| p.tracks.len()).sum::<usize>(), playlists: l.playlists.len(), path })
        })
        .collect()
}

/// The newest backup that can be read (used when the library file itself is damaged).
pub fn newest() -> Option<FreeLibrary> {
    files(&dir()).iter().find_map(|p| read(p))
}

/// Keep the current library before restoring an older one over it.
pub fn keep_before_restore(library: &Path) {
    keep(library, &dir(), &chrono::Local::now().format("%Y-%m-%d before restoring at %H.%M.%S").to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_fortnight_and_never_empties() {
        let d = std::env::temp_dir().join(format!("rustify-backup-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (lib, dir) = (d.join("lib.json"), d.join("b"));
        std::fs::write(&lib, r#"{"liked":[],"playlists":[]}"#).unwrap();
        keep(&lib, &dir, "2026-01-01");
        std::fs::write(&lib, "{broken").unwrap();
        keep(&lib, &dir, "2026-01-02");
        assert!(files(&dir).is_empty());
        std::fs::write(&lib, r#"{"liked":[],"playlists":[{"id":"a","name":"Mix","description":"","tracks":[]}]}"#).unwrap();
        for day in 1..=20 {
            keep(&lib, &dir, &format!("2026-02-{day:02}"));
        }
        let f = files(&dir);
        assert_eq!(f.len(), KEEP);
        assert!(f[0].ends_with("library-2026-02-20.json") && f.last().unwrap().ends_with("library-2026-02-07.json"));
        assert_eq!(read(&f[0]).unwrap().playlists[0].name, "Mix");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
