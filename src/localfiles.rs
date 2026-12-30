//! Your own music files: folders are scanned for songs, tags and embedded covers are read, and
//! Rustify plays them itself (FLAC, WAV, AIFF and ALAC losslessly).

use crate::free::{FreeTrack, Source};
use lofty::prelude::*;
use std::path::{Path, PathBuf};

/// File types Rustify can decode.
pub const EXTENSIONS: [&str; 10] = ["mp3", "flac", "wav", "aiff", "aif", "m4a", "aac", "ogg", "oga", "alac"];
/// Formats that are lossless whenever they're used.
pub const LOSSLESS: [&str; 4] = ["flac", "wav", "aiff", "aif"];

/// Stop runaway scans (e.g. someone adds C:\).
const MAX_FILES: usize = 50_000;

pub fn is_music(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Every song under the folders, sorted by artist, album, track order.
pub fn scan(folders: &[String]) -> Vec<FreeTrack> {
    let mut files = Vec::new();
    for f in folders {
        walk(Path::new(f), &mut files, 0);
    }
    files.sort();
    files.dedup();
    let mut out: Vec<(FreeTrack, u32)> = files.iter().filter_map(|p| crate::data::guarded(|| read_track(p)).flatten()).collect();
    out.sort_by(|a, b| (a.0.artist.to_lowercase(), a.0.album.to_lowercase(), a.1, a.0.title.to_lowercase()).cmp(&(b.0.artist.to_lowercase(), b.0.album.to_lowercase(), b.1, b.0.title.to_lowercase())));
    out.into_iter().map(|(t, _)| t).collect()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 12 || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
        match e.file_type() {
            Ok(t) if t.is_dir() && !hidden => walk(&p, out, depth + 1),
            Ok(t) if t.is_file() && is_music(&p) => out.push(p),
            _ => {}
        }
        if out.len() >= MAX_FILES {
            return;
        }
    }
}

/// A song from its tags (falling back to the file name), and its track number for ordering.
pub fn read_track(path: &Path) -> Option<(FreeTrack, u32)> {
    let file = lofty::read_from_path(path).ok();
    let tag = file.as_ref().and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let get = |v: Option<std::borrow::Cow<'_, str>>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let title = get(tag.and_then(|t| t.title())).unwrap_or_else(|| stem.clone());
    let artist = get(tag.and_then(|t| t.artist())).unwrap_or_else(|| "Unknown artist".into());
    let album = get(tag.and_then(|t| t.album())).unwrap_or_default();
    let number = tag.and_then(|t| t.track()).unwrap_or(0);
    let duration_ms = file.as_ref().map(|f| f.properties().duration().as_millis() as u64).unwrap_or(0);
    // Embedded cover → a file in the cache, shown like any other artwork.
    let image = tag.and_then(|t| t.pictures().first()).and_then(|pic| {
        let data = pic.data();
        let ext = if data.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
        let name = format!("{:016x}.{ext}", fnv(data));
        let p = crate::config::cache_dir().join("covers").join(name);
        if !p.exists() {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::write(&p, data).ok()?;
        }
        Some(file_url(&p))
    });
    let id = path.to_string_lossy().to_string();
    Some((
        FreeTrack { source: Source::Local, link: id.clone(), id, title, artist, album, image_small: image.clone(), image, duration_ms, explicit: false, preview: false },
        number,
    ))
}

pub fn file_url(p: &Path) -> String {
    format!("file:///{}", p.to_string_lossy().replace('\\', "/").trim_start_matches('/'))
}

/// A quick content hash for cover file names (same cover → same file).
fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// "FLAC" / "MP3"… from the file name.
pub fn codec(path: &str) -> String {
    Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("audio").to_ascii_uppercase()
}

pub fn is_lossless(path: &str) -> bool {
    Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| LOSSLESS.contains(&e.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_folders_and_falls_back_to_file_names() {
        let dir = std::env::temp_dir().join(format!("rustify-scan-{}", std::process::id()));
        let sub = dir.join("Album");
        std::fs::create_dir_all(&sub).unwrap();
        // Not real audio: tags can't be read, so names come from the files.
        std::fs::write(sub.join("02 Second.flac"), b"x").unwrap();
        std::fs::write(sub.join("01 First.mp3"), b"x").unwrap();
        std::fs::write(sub.join("cover.jpg"), b"x").unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join(".hidden").join("skip.mp3"), b"x").unwrap();
        let found = scan(&[dir.to_string_lossy().to_string()]);
        let titles: Vec<&str> = found.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["01 First", "02 Second"]);
        assert_eq!(found[0].source, Source::Local);
        assert!(is_lossless(&found[1].id) && !is_lossless(&found[0].id));
        assert_eq!(codec(&found[1].id), "FLAC");
        std::fs::remove_dir_all(dir).ok();
    }
}
