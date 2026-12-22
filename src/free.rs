//! Free mode: music without Spotify Premium, full-length songs only.
//!
//! Songs stream from **Audius**, a free, open music platform (no key needed; mostly independent
//! artists). Other services (Spotify, Deezer, Apple Music, YouTube, SoundCloud) are only read
//! for song names when importing a playlist; each song is then matched to a full Audius version.
//! No free, legal API streams full-length mainstream songs, so songs Audius doesn't have are
//! reported as not found rather than replaced by previews.

use crate::api::{self, dev_override, parse_spotify_link, Spotify};
use crate::config::config_dir;
use crate::net::{agent, Shield};
use crate::ytdlp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

const APP_NAME: &str = "Rustify";

fn audius_base() -> String {
    dev_override("RUSTIFY_AUDIUS_BASE").unwrap_or_else(|| "https://api.audius.co/v1".into())
}
fn deezer_base() -> String {
    dev_override("RUSTIFY_DEEZER_BASE").unwrap_or_else(|| "https://api.deezer.com".into())
}
fn oembed_base() -> String {
    dev_override("RUSTIFY_OEMBED_BASE").unwrap_or_else(|| "https://open.spotify.com".into())
}
fn itunes_base() -> String {
    dev_override("RUSTIFY_ITUNES_BASE").unwrap_or_else(|| "https://itunes.apple.com".into())
}
fn youtube_base() -> String {
    dev_override("RUSTIFY_YOUTUBE_BASE").unwrap_or_else(|| "https://www.youtube.com".into())
}
fn soundcloud_base() -> String {
    dev_override("RUSTIFY_SOUNDCLOUD_BASE").unwrap_or_else(|| "https://soundcloud.com".into())
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Audius,
    Deezer,
    /// Through the YouTube bridge (the user's own yt-dlp).
    YouTube,
    /// A music file on this PC (`id` is its path).
    Local,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Audius => "Audius",
            Source::Deezer => "Deezer",
            Source::YouTube => "YouTube",
            Source::Local => "Your files",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FreeTrack {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub image_small: Option<String>,
    /// Length of the full song.
    pub duration_ms: u64,
    #[serde(default)]
    pub explicit: bool,
    /// Only a 30-second preview can be played.
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub link: String,
}

impl FreeTrack {
    pub fn uri(&self) -> String {
        match self.source {
            Source::Audius => format!("audius:track:{}", self.id),
            Source::Deezer => format!("deezer:track:{}", self.id),
            Source::YouTube => format!("youtube:track:{}", self.id),
            Source::Local => format!("file:track:{}", urlencoding::encode(&self.id)),
        }
    }

    /// The length Rustify can actually play.
    pub fn playable_ms(&self) -> u64 {
        if self.preview { 30_000.min(self.duration_ms.max(1)) } else { self.duration_ms }
    }

    /// The cover's address. For YouTube songs it also names the song, so the artwork loader can
    /// find the real album cover instead of the video's thumbnail.
    pub fn cover(&self, small: bool) -> Option<String> {
        let u = if small { self.image_small.as_ref().or(self.image.as_ref()) } else { self.image.as_ref() }?;
        if self.source != Source::YouTube || !REAL_COVERS.load(Ordering::Relaxed) || self.artist.is_empty() {
            return Some(u.clone());
        }
        Some(format!("{u}#{}|{}", urlencoding::encode(&self.artist), urlencoding::encode(&self.title)))
    }

    /// As a Spotify-shaped track, so every list, card and player view can show it.
    pub fn to_track(&self) -> api::Track {
        let mut images = Vec::new();
        if let Some(u) = self.cover(false) {
            images.push(api::Image { url: u, width: Some(640), height: Some(640) });
        }
        if let Some(u) = self.cover(true) {
            images.push(api::Image { url: u, width: Some(64), height: Some(64) });
        }
        api::Track {
            id: self.id.clone(),
            name: self.title.clone(),
            uri: self.uri(),
            kind: "track".into(),
            duration_ms: self.playable_ms(),
            explicit: self.explicit,
            // "free:<name>" opens Free mode's artist page (their songs on YouTube / Audius).
            artists: vec![api::ArtistRef { id: if self.artist.is_empty() { String::new() } else { format!("free:{}", self.artist) }, name: self.artist.clone(), uri: String::new() }],
            album: Some(api::Album { name: self.album.clone(), images, ..Default::default() }),
            preview: self.preview,
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------------------------------------
// HTTP

fn get_json(shield: &Shield, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    shield.check(url)?;
    let mut req = agent().get(url);
    for (k, v) in query {
        req = req.query(*k, *v);
    }
    let mut resp = req.call().map_err(|_| "Can't reach the music service. Check your connection.".to_string())?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(16 * 1024 * 1024).read_to_string().unwrap_or_default();
    if status == 404 {
        return Ok(Value::Null);
    }
    if !(200..300).contains(&status) {
        return Err(format!("The music service returned an error (HTTP {status})."));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Unexpected answer from the music service: {e}"))?;
    // Deezer reports errors inside a 200 response.
    if let Some(err) = v.get("error").filter(|e| e.is_object()) {
        if err["code"].as_i64() == Some(800) {
            return Ok(Value::Null); // "no data"
        }
        return Err(format!("Deezer: {}", err["message"].as_str().unwrap_or("error")));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------------------------
// Audius

fn audius_track(shield: &Shield, v: &Value) -> Option<FreeTrack> {
    if v["is_streamable"].as_bool() == Some(false) || v["is_delete"].as_bool() == Some(true) {
        return None;
    }
    let id = v["id"].as_str()?.to_string();
    let art = &v["artwork"];
    let image = art["1000x1000"].as_str().or(art["480x480"].as_str()).map(str::to_owned);
    let image_small = art["150x150"].as_str().map(str::to_owned);
    for u in image.iter().chain(image_small.iter()) {
        shield.trust_url(u);
    }
    let handle = v["user"]["handle"].as_str().unwrap_or("");
    let permalink = v["permalink"].as_str().unwrap_or("");
    Some(FreeTrack {
        source: Source::Audius,
        id,
        title: v["title"].as_str().unwrap_or("Untitled").to_string(),
        artist: v["user"]["name"].as_str().unwrap_or(handle).to_string(),
        album: v["genre"].as_str().unwrap_or("").to_string(),
        image,
        image_small,
        duration_ms: v["duration"].as_u64().unwrap_or(0) * 1000,
        explicit: false,
        preview: false,
        link: if permalink.is_empty() { String::new() } else { format!("https://audius.co{permalink}") },
    })
}

fn audius_list(shield: &Shield, v: &Value) -> Vec<FreeTrack> {
    v["data"].as_array().map(|a| a.iter().filter_map(|t| audius_track(shield, t)).collect()).unwrap_or_default()
}

pub fn audius_search(shield: &Shield, q: &str) -> Result<Vec<FreeTrack>, String> {
    let v = get_json(shield, &format!("{}/tracks/search", audius_base()), &[("query", q), ("app_name", APP_NAME)])?;
    Ok(audius_list(shield, &v))
}

pub fn audius_trending(shield: &Shield) -> Result<Vec<FreeTrack>, String> {
    let v = get_json(shield, &format!("{}/tracks/trending", audius_base()), &[("app_name", APP_NAME)])?;
    Ok(audius_list(shield, &v))
}

// ---------------------------------------------------------------------------------------------
// Deezer

fn deezer_track(v: &Value, album: Option<&Value>) -> Option<FreeTrack> {
    if v["title"].as_str().unwrap_or("").is_empty() {
        return None;
    }
    let al = if v["album"].is_object() { &v["album"] } else { album.unwrap_or(&Value::Null) };
    Some(FreeTrack {
        source: Source::Deezer,
        id: v["id"].as_u64().map(|i| i.to_string()).or_else(|| v["id"].as_str().map(str::to_owned))?,
        title: v["title"].as_str().unwrap_or("Untitled").to_string(),
        artist: v["artist"]["name"].as_str().unwrap_or("").to_string(),
        album: al["title"].as_str().unwrap_or("").to_string(),
        image: al["cover_xl"].as_str().or(al["cover_big"].as_str()).map(str::to_owned),
        image_small: al["cover_small"].as_str().or(al["cover_medium"].as_str()).map(str::to_owned),
        duration_ms: v["duration"].as_u64().unwrap_or(30) * 1000,
        explicit: v["explicit_lyrics"].as_bool().unwrap_or(false),
        preview: true,
        link: v["link"].as_str().unwrap_or("").to_string(),
    })
}

fn deezer_list(v: &Value, album: Option<&Value>) -> Vec<FreeTrack> {
    v["data"].as_array().map(|a| a.iter().filter_map(|t| deezer_track(t, album)).collect()).unwrap_or_default()
}

/// Collect every track of a Deezer playlist or album (follows `next` pages).
fn deezer_collection(shield: &Shield, kind: &str, id: &str) -> Result<(String, Vec<FreeTrack>), String> {
    let meta = get_json(shield, &format!("{}/{kind}/{id}", deezer_base()), &[])?;
    if meta.is_null() {
        return Err("That Deezer link doesn't point to anything public.".into());
    }
    let name = meta["title"].as_str().unwrap_or("Imported from Deezer").to_string();
    let album = (kind == "album").then_some(&meta);
    let mut tracks = deezer_list(&meta["tracks"], album);
    let mut next = meta["tracks"]["next"].as_str().map(str::to_owned);
    let mut guard = 0;
    while let Some(url) = next.take() {
        guard += 1;
        if guard > 40 {
            break;
        }
        let page = get_json(shield, &url, &[])?;
        tracks.extend(deezer_list(&page, album));
        next = page["next"].as_str().map(str::to_owned);
    }
    Ok((name, tracks))
}

// ---------------------------------------------------------------------------------------------
// Search & playback URLs

static AUDIUS_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Settings → Music source: Audius can be switched off (then only YouTube and your files).
pub fn set_audius(on: bool) {
    AUDIUS_ON.store(on, Ordering::Relaxed);
}

pub fn audius_on() -> bool {
    AUDIUS_ON.load(Ordering::Relaxed)
}

pub const NO_SOURCE: &str = "Every music source is off. Turn on Audius or the YouTube bridge in Settings → Music source.";

pub fn search(shield: &Shield, q: &str) -> Result<Vec<FreeTrack>, String> {
    match (audius_on(), ytdlp::path().is_some()) {
        (true, false) => return audius_search(shield, q),
        (false, true) => return youtube_search(q, 15),
        (false, false) => return Err(NO_SOURCE.into()),
        (true, true) => {}
    }
    // Audius and YouTube side by side; Audius first. Either one failing still shows the other.
    let (audius, youtube) = std::thread::scope(|s| {
        let yt = s.spawn(|| youtube_search(q, 8));
        (audius_search(shield, q), yt.join().unwrap_or_else(|_| Err("yt-dlp stopped".into())))
    });
    match (audius, youtube) {
        (Err(e), Err(_)) => Err(e),
        (a, y) => Ok(a.unwrap_or_default().into_iter().chain(y.unwrap_or_default()).collect()),
    }
}

/// A song ready to decode. Files on disk (your music, offline copies) are read as they play
/// rather than loaded whole, which keeps memory low for big lossless files.
#[derive(Clone)]
pub enum Media {
    Mem(std::sync::Arc<Vec<u8>>),
    File(std::path::PathBuf),
}

#[derive(Clone)]
pub struct SharedBytes(std::sync::Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

pub enum MediaReader {
    Mem(std::io::Cursor<SharedBytes>),
    File(std::io::BufReader<std::fs::File>),
}

impl std::io::Read for MediaReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            MediaReader::Mem(c) => c.read(buf),
            MediaReader::File(f) => f.read(buf),
        }
    }
}

impl std::io::Seek for MediaReader {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        match self {
            MediaReader::Mem(c) => c.seek(pos),
            MediaReader::File(f) => f.seek(pos),
        }
    }
}

impl Media {
    /// Size in bytes: the decoder needs it to seek (backwards too) and to know the length.
    pub fn len(&self) -> Option<u64> {
        match self {
            Media::Mem(b) => Some(b.len() as u64),
            Media::File(p) => std::fs::metadata(p).ok().map(|m| m.len()),
        }
    }

    pub fn open(&self) -> Result<MediaReader, String> {
        Ok(match self {
            Media::Mem(b) => MediaReader::Mem(std::io::Cursor::new(SharedBytes(b.clone()))),
            Media::File(p) => MediaReader::File(std::io::BufReader::new(std::fs::File::open(p).map_err(|e| format!("Couldn't open the file ({e})."))?)),
        })
    }
}

/// The song's audio, ready to decode: a saved offline copy when there is one.
pub fn fetch_audio(shield: &Shield, t: &FreeTrack) -> Result<Media, String> {
    if t.source == Source::Local {
        let p = std::path::PathBuf::from(&t.id);
        return if p.is_file() { Ok(Media::File(p)) } else { Err("The file isn't there any more.".into()) };
    }
    let offline = offline_path(t);
    if offline.is_file() {
        return Ok(Media::File(offline));
    }
    let played = played_path(t);
    if let Ok(f) = std::fs::File::options().append(true).open(&played) {
        // Used again: last in line to be cleared out.
        let _ = f.set_modified(std::time::SystemTime::now());
        return Ok(Media::File(played));
    }
    let bytes = match t.source {
        Source::YouTube => ytdlp::audio(&t.id, DATA_SAVER.load(Ordering::Relaxed))?,
        _ => crate::net::fetch_media(shield, &stream_url(t)?)?,
    };
    if keep_played(&played, &bytes, KEEP_PLAYED_MB.load(Ordering::Relaxed) * 1024 * 1024) {
        return Ok(Media::File(played));
    }
    Ok(Media::Mem(std::sync::Arc::new(bytes)))
}

// ---------------------------------------------------------------------------------------------
// Songs already played are kept for a while: they start at once and work without internet.

static KEEP_PLAYED_MB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1024);
static REAL_COVERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_keep_played(mb: u64) {
    KEEP_PLAYED_MB.store(mb, Ordering::Relaxed);
    if mb == 0 {
        std::thread::spawn(|| std::fs::remove_dir_all(played_dir()));
    } else {
        std::thread::spawn(move || make_room(&played_dir(), mb * 1024 * 1024));
    }
}

pub fn set_real_covers(on: bool) {
    REAL_COVERS.store(on, Ordering::Relaxed);
}

pub fn played_dir() -> std::path::PathBuf {
    crate::config::cache_dir().join("played")
}

fn played_path(t: &FreeTrack) -> std::path::PathBuf {
    played_dir().join(offline_path(t).file_name().unwrap_or_default())
}

/// Save a song that was just fetched; true when it's safely on disk.
fn keep_played(to: &std::path::Path, bytes: &[u8], limit: u64) -> bool {
    // (A song that would take up most of the space isn't worth clearing the rest out for.)
    if bytes.len() as u64 > limit / 4 {
        return false;
    }
    let Some(dir) = to.parent() else { return false };
    let part = to.with_extension("part");
    if std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&part, bytes)).and_then(|_| std::fs::rename(&part, to)).is_err() {
        let _ = std::fs::remove_file(&part);
        return false;
    }
    make_room(dir, limit);
    true
}

/// Delete the songs unused for longest until the folder is within `limit` bytes.
fn make_room(dir: &std::path::Path, limit: u64) {
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    files.sort();
    let mut used: u64 = files.iter().map(|f| f.1).sum();
    // The newest one is what's about to play.
    files.pop();
    for (_, len, path) in files {
        if used <= limit {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            used -= len;
        }
    }
}

/// The real album cover for a YouTube song, `song` being "artist|title" from [`FreeTrack::cover`].
/// Ok(None): there's no confident match.
pub fn real_cover(shield: &Shield, song: &str, small: bool) -> Result<Option<String>, String> {
    static FOUND: parking_lot::Mutex<Option<HashMap<String, Option<String>>>> = parking_lot::Mutex::new(None);
    let Some((artist, title)) = song.split_once('|') else { return Ok(None) };
    let text = |s: &str| urlencoding::decode(s).map(|s| s.into_owned()).unwrap_or_default();
    let (artist, title) = (text(artist), text(title));
    let size = |u: &str| u.replace("/500x500-", if small { "/120x120-" } else { "/1000x1000-" });
    if let Some(known) = FOUND.lock().get_or_insert_default().get(song) {
        return Ok(known.as_deref().map(size));
    }
    let v = get_json(shield, &format!("{}/search", deezer_base()), &[("q", &format!("{artist} {}", strip_extras(&title))), ("limit", "5")])?;
    let cover = v["data"].as_array().into_iter().flatten().find_map(|t| {
        let ok = same_song(t["title"].as_str()?, t["artist"]["name"].as_str()?, strip_extras(&title), &artist);
        ok.then(|| t["album"]["cover_big"].as_str().map(str::to_owned)).flatten().filter(|u| u.starts_with("https://"))
    });
    let mut found = FOUND.lock();
    let found = found.get_or_insert_default();
    if found.len() > 2000 {
        found.clear();
    }
    found.insert(song.to_string(), cover.clone());
    Ok(cover.as_deref().map(size))
}

/// "Song (feat. X) - Remastered" → "Song".
fn strip_extras(t: &str) -> &str {
    let cut = t.split(['(', '[']).next().unwrap_or(t).split(" - ").next().unwrap_or(t).trim();
    if cut.is_empty() { t } else { cut }
}

/// The song's audio, checked that it really decodes. When a YouTube upload can't be played
/// (deleted, blocked here, no usable audio), another upload of the same song is used instead;
/// it's returned too, so playlists can switch to it for good.
pub fn fetch_playable(shield: &Shield, t: &FreeTrack) -> Result<(Media, Option<FreeTrack>), String> {
    let get = |t: &FreeTrack| {
        let media = fetch_audio(shield, t)?;
        if t.source == Source::YouTube || matches!(&media, Media::File(p) if *p == played_path(t)) {
            if let Err(e) = crate::local::decoder(&media) {
                // A damaged kept copy must not be offered again.
                let _ = std::fs::remove_file(played_path(t));
                return Err(e);
            }
        }
        Ok::<_, String>(media)
    };
    let problem = match get(t) {
        Ok(m) => return Ok((m, None)),
        Err(e) if t.source != Source::YouTube || !ytdlp::is_video_problem(&e) => return Err(e),
        Err(e) => e,
    };
    let w = Wanted { title: t.title.clone(), artist: t.artist.clone(), isrc: None, duration_ms: t.duration_ms };
    for mut other in youtube_versions(&w, &t.id).unwrap_or_default().into_iter().take(3) {
        match get(&other) {
            Ok(m) => {
                (other.title, other.artist, other.album) = (t.title.clone(), t.artist.clone(), t.album.clone());
                return Ok((m, Some(other)));
            }
            // The connection or yt-dlp itself: more tries won't help.
            Err(e) if !ytdlp::is_video_problem(&e) => break,
            Err(_) => {}
        }
    }
    Err(problem)
}

// ---------------------------------------------------------------------------------------------
// Offline copies of streamed songs.

pub fn offline_dir() -> std::path::PathBuf {
    crate::config::cache_dir().join("offline")
}

pub fn offline_path(t: &FreeTrack) -> std::path::PathBuf {
    let safe: String = t.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    offline_dir().join(format!("{}-{safe}.audio", t.source.label().to_lowercase().replace(' ', "")))
}

pub fn is_offline(t: &FreeTrack) -> bool {
    t.source == Source::Local || offline_path(t).exists()
}

/// Download a song for offline listening.
pub fn save_offline(shield: &Shield, t: &FreeTrack) -> Result<(), String> {
    if is_offline(t) {
        return Ok(());
    }
    let (media, _) = fetch_playable(shield, t)?;
    std::fs::create_dir_all(offline_dir()).map_err(|e| e.to_string())?;
    let p = offline_path(t);
    let tmp = p.with_extension("part");
    match media {
        Media::Mem(bytes) => std::fs::write(&tmp, bytes.as_slice()),
        Media::File(from) => std::fs::copy(from, &tmp).map(|_| ()),
    }
    .map_err(|e| e.to_string())?;
    std::fs::rename(tmp, p).map_err(|e| e.to_string())
}

pub fn remove_offline(t: &FreeTrack) {
    let _ = std::fs::remove_file(offline_path(t));
}

/// Number of saved songs and their total size in bytes.
pub fn offline_usage() -> (usize, u64) {
    usage(&offline_dir())
}

pub fn usage(dir: &std::path::Path) -> (usize, u64) {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "audio")).fold((0, 0), |(n, b), e| (n + 1, b + e.metadata().map(|m| m.len()).unwrap_or(0))))
        .unwrap_or((0, 0))
}

pub fn stream_url(t: &FreeTrack) -> Result<String, String> {
    match t.source {
        Source::Audius => Ok(format!("{}/tracks/{}/stream?app_name={APP_NAME}", audius_base(), t.id)),
        // Older libraries may hold Deezer previews; Free mode only plays full songs.
        Source::Deezer => Err("Previews aren't played — Free mode plays full songs only.".into()),
        Source::YouTube => Err("YouTube songs are fetched by yt-dlp.".into()),
        Source::Local => Err("A file on this PC.".into()),
    }
}

// ---------------------------------------------------------------------------------------------
// Matching songs from other services

/// Lowercase, strip "(feat …)" / " - Remastered", drop punctuation.
pub fn normalize(s: &str) -> String {
    let base = crate::lyrics::strip_feat(s).to_lowercase();
    base.chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn same_song(cand_title: &str, cand_artist: &str, title: &str, artist: &str) -> bool {
    let (ct, ca, t, a) = (normalize(cand_title), normalize(cand_artist), normalize(title), normalize(artist));
    let title_ok = !t.is_empty() && (ct == t || ct.starts_with(&t) || t.starts_with(&ct) && ct.len() > 3);
    let artist_ok = a.is_empty() || ca.contains(&a) || a.contains(&ca) && !ca.is_empty();
    title_ok && artist_ok
}

#[derive(Clone, Debug)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub isrc: Option<String>,
    /// 0 = not known. Tells the real song from live versions, edits and loops.
    pub duration_ms: u64,
}

impl Wanted {
    pub fn label(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} — {}", self.artist, self.title) }
    }
}

/// Find a full version of a song: on YouTube when the bridge is on (nearly everything is there),
/// else or failing that on Audius. `Err` means the search itself failed, not "no such song".
pub fn find(shield: &Shield, w: &Wanted) -> Result<Option<FreeTrack>, String> {
    let mut problem = None;
    if ytdlp::path().is_some() {
        match youtube_versions(w, "") {
            Ok(v) if !v.is_empty() => return Ok(v.into_iter().next()),
            Ok(_) => {}
            Err(e) => problem = Some(e),
        }
    }
    if audius_on() {
        let q = format!("{} {}", w.artist, crate::lyrics::strip_feat(&w.title));
        match audius_search(shield, q.trim()) {
            Ok(r) => {
                if let Some(t) = r.into_iter().find(|t| same_song(&t.title, &t.artist, &w.title, &w.artist)) {
                    return Ok(Some(t));
                }
            }
            Err(e) => problem = problem.or(Some(e)),
        }
    } else if ytdlp::path().is_none() {
        return Err(NO_SOURCE.into());
    }
    problem.map_or(Ok(None), Err)
}

/// Lowercase words only, everything kept ("Song (Live)" → "song live").
fn words(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How well a video fits a song; `None` = it's something else. `raw` is the video's full title
/// and `channel` its uploader.
fn fit(t: &FreeTrack, raw: &str, channel: &str, w: &Wanted) -> Option<i32> {
    let has = |hay: &str, needle: &str| !needle.is_empty() && format!(" {hay} ").contains(&format!(" {needle} "));
    let (title, artist) = (normalize(&w.title), normalize(&w.artist));
    let (raw, chan, asked) = (words(raw), words(channel), words(&format!("{} {}", w.title, w.artist)));
    let short = normalize(&t.title);
    if !(has(&raw, &title) || short.len() > 3 && has(&title, &short)) {
        return None;
    }
    let extra = |list: &[&str]| list.iter().any(|b| has(&raw, b) && !has(&asked, b));
    if extra(&["karaoke", "cover", "covered by", "reaction", "tutorial", "lesson", "how to play", "1 hour", "10 hours", "hour loop", "8d audio", "8d", "instrumental", "type beat"]) {
        return None;
    }
    let mut score = 40;
    // Channels write artists as one word ("TheWeekndVEVO").
    let joined = artist.replace(' ', "");
    if artist.is_empty() {
        score += 20;
    } else if has(&raw, &artist) || has(&chan, &artist) || joined.len() > 3 && chan.replace(' ', "").contains(&joined) {
        score += 30;
    }
    if extra(&["live", "remix", "sped up", "speed up", "slowed", "nightcore", "acoustic", "bass boosted", "mashup", "extended", "edit", "demo", "loop", "teaser", "trailer", "behind the scenes"]) {
        score -= 45;
    }
    // Audio uploads match the released song (and its lyrics); videos add intros and scenes.
    if channel.ends_with(" - Topic") || has(&raw, "audio") {
        score += 15;
    } else if has(&raw, "lyrics") || has(&raw, "lyric video") || has(&raw, "official") {
        score += 5;
    }
    let (have, want) = (t.duration_ms as i64 / 1000, w.duration_ms as i64 / 1000);
    if have > 0 && want > 0 {
        if have > want * 2 + 30 || have * 2 + 10 < want {
            return None;
        }
        score += match (have - want).abs() {
            0..=2 => 30,
            3..=5 => 22,
            6..=12 => 8,
            13..=40 => -5,
            _ => -25,
        };
    } else if have > 15 * 60 {
        score -= 40; // an album or a mix
    }
    (score >= 25).then_some(score)
}

/// Uploads of a song on YouTube, best first, named after the song. `skip` is a video to leave out.
fn youtube_versions(w: &Wanted, skip: &str) -> Result<Vec<FreeTrack>, String> {
    let title = crate::lyrics::strip_feat(&w.title);
    for q in [format!("{} - {title}", w.artist), format!("{title} {} audio", w.artist)] {
        let hits = youtube_hits(q.trim_start_matches(" - ").trim(), 10)?;
        let mut fits: Vec<(i32, FreeTrack)> = hits.into_iter().filter(|(t, ..)| t.id != skip).filter_map(|(t, raw, chan)| fit(&t, &raw, &chan, w).map(|s| (s, t))).collect();
        fits.sort_by_key(|(s, _)| -s); // stable: YouTube's own order breaks ties
        if !fits.is_empty() {
            return Ok(fits
                .into_iter()
                .map(|(_, mut t)| {
                    // The song's real name, not the video's: lists read well and lyrics are found.
                    if !w.artist.is_empty() {
                        (t.title, t.artist) = (w.title.clone(), w.artist.clone());
                    }
                    t
                })
                .collect());
        }
    }
    Ok(Vec::new())
}

// ---------------------------------------------------------------------------------------------
// YouTube bridge (opt-in, personal use): the user's own yt-dlp finds and fetches the audio.

/// A video from yt-dlp's JSON, as a song: "Artist - Title (Official Video)" → artist + title.
fn youtube_entry(v: &Value) -> Option<FreeTrack> {
    let id = v["id"].as_str()?.to_string();
    if id.len() != 11 {
        return None; // channels and playlists, not videos
    }
    let raw_channel = v["channel"].as_str().or(v["uploader"].as_str()).unwrap_or("");
    let topic = raw_channel.ends_with(" - Topic");
    let channel = raw_channel.trim_end_matches(" - Topic").trim().to_string();
    let raw = v["title"].as_str().unwrap_or("");
    if raw.is_empty() || matches!(raw, "[Deleted video]" | "[Private video]") {
        return None;
    }
    let title = clean_video_title(raw);
    let title = if title.is_empty() { raw.trim().to_string() } else { title };
    // YouTube Music songs ("Artist - Topic" channels, or entries that name their artists) carry the
    // real song title, which may itself contain " - " (e.g. "Song - Remastered"): don't split it.
    let named = v["artists"].as_array().and_then(|a| a.first()).and_then(|a| a.as_str()).or(v["artist"].as_str()).map(str::to_owned);
    let (artist, title) = match (named, title.split_once(" - ")) {
        (Some(a), _) => (a, raw.trim().to_string()),
        (None, _) if topic => (channel, raw.trim().to_string()),
        (None, Some((a, t))) => (a.trim().to_string(), t.trim().to_string()),
        (None, None) => (channel, title),
    };
    Some(FreeTrack {
        source: Source::YouTube,
        link: format!("https://www.youtube.com/watch?v={id}"),
        image: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
        image_small: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
        duration_ms: (v["duration"].as_f64().unwrap_or(0.0) * 1000.0) as u64,
        id,
        title,
        artist,
        album: String::new(),
        explicit: false,
        preview: false,
    })
}

/// Videos for a search, each with its full title and channel.
fn youtube_hits(q: &str, n: usize) -> Result<Vec<(FreeTrack, String, String)>, String> {
    let out = ytdlp::run(&["--flat-playlist", "--dump-json", &format!("ytsearch{n}:{q}")])?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| !matches!(v["live_status"].as_str(), Some("is_live" | "is_upcoming")))
        .filter_map(|v| youtube_entry(&v).map(|t| (t, s(&v, "title"), if v["channel"].is_null() { s(&v, "uploader") } else { s(&v, "channel") })))
        .collect())
}

pub fn youtube_search(q: &str, n: usize) -> Result<Vec<FreeTrack>, String> {
    Ok(youtube_hits(q, n)?.into_iter().map(|(t, ..)| t).collect())
}

/// A YouTube Music link in the form yt-dlp reads best: `browse/VL<id>` is the playlist `<id>`.
fn youtube_link(link: &str) -> String {
    let link = link.trim();
    if let Some(rest) = link.split("music.youtube.com/browse/VL").nth(1) {
        let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        return format!("https://music.youtube.com/playlist?list={id}");
    }
    link.to_string()
}

/// A YouTube / YouTube Music playlist (every video) or a single video.
fn youtube_list(link: &str) -> Result<(String, Vec<FreeTrack>, usize), String> {
    let link = youtube_link(link);
    // yt-dlp reads YouTube Music pages itself; if that fails, the same list on youtube.com.
    let out = match ytdlp::run_maybe_signed_in(&["--flat-playlist", "--dump-single-json", &link]) {
        Err(e) if link.contains("music.youtube.com") => ytdlp::run_maybe_signed_in(&["--flat-playlist", "--dump-single-json", &link.replace("music.youtube.com", "www.youtube.com")]).map_err(|_| e),
        r => r,
    }
    .map_err(|e| {
        let l = e.to_lowercase();
        if l.contains("private") || l.contains("sign in") || l.contains("does not exist") || l.contains("login") {
            format!("{e}\n\nPrivate playlists and Liked Music need your YouTube sign-in: Settings → Music source → “Use my browser's YouTube sign-in”.")
        } else {
            e
        }
    })?;
    let v: Value = serde_json::from_slice(&out).map_err(|e| format!("yt-dlp gave unexpected output: {e}"))?;
    match v["entries"].as_array() {
        Some(entries) => {
            let tracks: Vec<FreeTrack> = entries.iter().filter_map(youtube_entry).collect();
            if tracks.is_empty() {
                return Err("That YouTube playlist is empty, or every song in it is private or deleted.".into());
            }
            let name = v["title"].as_str().unwrap_or("YouTube playlist").trim_start_matches("Album - ").to_string();
            let gone = entries.iter().filter(|e| matches!(e["title"].as_str(), Some("[Deleted video]" | "[Private video]"))).count();
            Ok((name, tracks, gone))
        }
        None => {
            let t = youtube_entry(&v).ok_or("That YouTube link isn't a video or a playlist.")?;
            Ok((t.title.clone(), vec![t], 0))
        }
    }
}

static DATA_SAVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sound quality setting: lower-bitrate streams where a source offers a choice.
pub fn set_data_saver(on: bool) {
    DATA_SAVER.store(on, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------
// Import

pub struct Imported {
    pub name: String,
    pub tracks: Vec<FreeTrack>,
    pub missing: Vec<String>,
    pub source: String,
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

/// "Artist - Title", "Title by Artist", or an Exportify-style CSV.
pub fn parse_song_list(text: &str) -> Vec<Wanted> {
    if let Some(rows) = parse_csv(text) {
        return rows;
    }
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| !l.starts_with("http") && !l.starts_with("spotify:"))
        .map(|l| {
            let l = l.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')').trim();
            for sep in [" - ", " – ", " — "] {
                if let Some((a, t)) = l.split_once(sep) {
                    return Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None, duration_ms: 0 };
                }
            }
            if let Some((t, a)) = l.rsplit_once(" by ") {
                return Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None, duration_ms: 0 };
            }
            Wanted { title: l.to_string(), artist: String::new(), isrc: None, duration_ms: 0 }
        })
        .collect()
}

/// A CSV export with a header row (Exportify "Track Name"/"Artist Name(s)", TuneMyMusic
/// "Track name"/"Artist name", Soundiiz "title"/"artist"); `None` when the text isn't one.
fn parse_csv(text: &str) -> Option<Vec<Wanted>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next()?;
    let header = split_csv(first);
    let col = |names: &[&str]| header.iter().position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n)));
    let ti = col(&["Track Name", "Track", "Title", "Song", "Song Name", "Name"]);
    if !first.contains(',') || ti.is_none() {
        return None;
    }
    let (ai, ii) = (col(&["Artist Name(s)", "Artist Name", "Artist", "Artists"]), col(&["ISRC"]));
    let di = col(&["Duration (ms)", "Track Duration (ms)", "Duration_ms", "Duration", "Length"]);
    Some(
        lines
            .filter_map(|l| {
                let f = split_csv(l);
                let title = f.get(ti?)?.trim().to_string();
                let artist = ai.and_then(|i| f.get(i)).map(|a| a.split(',').next().unwrap_or("").trim().to_string()).unwrap_or_default();
                let isrc = ii.and_then(|i| f.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                let duration_ms = di.and_then(|i| f.get(i)).map(|d| csv_duration(d)).unwrap_or(0);
                (!title.is_empty()).then_some(Wanted { title, artist, isrc, duration_ms })
            })
            .collect(),
    )
}

/// "200040" (ms), "200" (s) or "3:20" → ms; 0 when it's none of those.
fn csv_duration(d: &str) -> u64 {
    let d = d.trim();
    if let Some((m, s)) = d.split_once(':') {
        return m.parse::<u64>().ok().zip(s.parse::<u64>().ok()).map_or(0, |(m, s)| (m * 60 + s) * 1000);
    }
    match d.parse::<u64>() {
        Ok(n) if n >= 10_000 => n,
        Ok(n) => n * 1000,
        Err(_) => 0,
    }
}

fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// Song names for pasted Spotify track links, via Spotify's public oEmbed endpoint (the one
/// used for embeds; no account needed).
fn oembed_title(shield: &Shield, link: &str) -> Option<Wanted> {
    let v = get_json(shield, &format!("{}/oembed", oembed_base()), &[("url", link)]).ok()?;
    let title = v["title"].as_str()?.trim().to_string();
    let artist = v["author_name"].as_str().unwrap_or("").trim().to_string();
    (!title.is_empty()).then_some(Wanted { title, artist, isrc: None, duration_ms: 0 })
}

/// Read a Spotify playlist or album through the Web API (works without Premium when your
/// Spotify developer app is usable).
fn spotify_wanted(sp: &Spotify, kind: &str, id: &str) -> Result<(String, Vec<Wanted>), String> {
    let to_wanted = |t: &api::Track| Wanted {
        title: t.name.clone(),
        artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(),
        isrc: None,
        duration_ms: t.duration_ms,
    };
    match kind {
        "playlist" => {
            let p = sp.playlist(id).map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            let mut url = Some(format!("/playlists/{id}/items?limit=50"));
            while let Some(u) = url.take() {
                let page = sp.page::<api::PlaylistItem>(&u, None).map_err(|e| e.to_string())?;
                out.extend(page.items.iter().filter_map(|i| i.track()).filter(|t| !t.is_episode()).map(to_wanted));
                url = page.next;
            }
            Ok((p.name, out))
        }
        "album" => {
            let a = sp.album(id).map_err(|e| e.to_string())?;
            let page = sp.page::<api::Track>(&format!("/albums/{id}/tracks?limit=50"), None).map_err(|e| e.to_string())?;
            Ok((a.name, page.items.iter().map(to_wanted).collect()))
        }
        _ => Err("Only playlist and album links can be imported.".into()),
    }
}

pub const SPOTIFY_LINK_HELP: &str = "Spotify only lets apps read playlist links when the Spotify app owner has Premium. \
Instead, choose Import a playlist → Spotify: it shows how to export the playlist to a CSV file (with Exportify or TuneMyMusic) and drop it in — Rustify matches every song.";

pub const NO_API_HELP: &str = "doesn't offer a public way for apps to read playlists. Copy the song list, or export the playlist \
as CSV with a free tool such as TuneMyMusic, Soundiiz or Exportify, and paste it here — Rustify matches every song.";

/// What an import link or text turned into: songs to look up, or ready-to-play free tracks.
pub enum Collected {
    Wanted(String, Vec<Wanted>),
    Ready(String, Vec<FreeTrack>),
    /// Like `Ready`, plus how many of the playlist's videos are private or deleted.
    ReadyWithGaps(String, Vec<FreeTrack>, usize),
}

/// Read a link (Spotify, Deezer, Audius, Apple Music, YouTube, SoundCloud) or a pasted list.
pub fn collect(shield: &Shield, sp: Option<&Spotify>, input: &str, progress: &Progress) -> Result<Collected, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Paste a playlist link or a list of songs.".into());
    }
    // CSV exports first: Exportify rows contain Spotify track URIs, which aren't links to read.
    if let Some(rows) = parse_csv(input) {
        return if rows.is_empty() { Err("That CSV file has no songs in it.".into()) } else { Ok(Collected::Wanted("Imported songs".into(), rows)) };
    }
    let single = !input.contains('\n');
    if let Some((kind, id)) = deezer_link(input) {
        // Deezer is read for song names only; songs are matched to full versions.
        let (name, tracks) = if kind == "track" {
            let v = get_json(shield, &format!("{}/track/{id}", deezer_base()), &[])?;
            let t = deezer_track(&v, None).ok_or("That Deezer song isn't available.")?;
            (t.title.clone(), vec![t])
        } else {
            deezer_collection(shield, &kind, &id)?
        };
        let wanted = tracks.iter().map(|t| Wanted { title: t.title.clone(), artist: t.artist.clone(), isrc: None, duration_ms: t.duration_ms }).collect();
        return Ok(Collected::Wanted(name, wanted));
    }
    if single && input.contains("audius.co/") {
        let v = get_json(shield, &format!("{}/resolve", audius_base()), &[("url", input), ("app_name", APP_NAME)])?;
        let data = if v["data"].is_array() { v["data"][0].clone() } else { v["data"].clone() };
        if let Some(t) = audius_track(shield, &data).filter(|_| data["playlist_name"].is_null()) {
            return Ok(Collected::Ready(t.title.clone(), vec![t]));
        }
        let pid = data["id"].as_str().ok_or("That Audius link doesn't point to a public playlist or song.")?;
        let list = get_json(shield, &format!("{}/playlists/{pid}/tracks", audius_base()), &[("app_name", APP_NAME)])?;
        let name = data["playlist_name"].as_str().unwrap_or("Imported from Audius").to_string();
        return Ok(Collected::Ready(name, audius_list(shield, &list)));
    }
    if single && input.contains("music.apple.com/") {
        return apple_music(shield, input);
    }
    if single && input.contains("music.amazon.") {
        return Err(format!("Amazon Music {NO_API_HELP}"));
    }
    let lines: Vec<&str> = input.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // YouTube / YouTube Music / SoundCloud song links (one per line).
    let video_links: Vec<&str> = lines.iter().copied().filter(|l| is_youtube(l) || l.contains("soundcloud.com/")).collect();
    // YouTube bridge: YouTube / YouTube Music videos and playlists come in as themselves.
    if ytdlp::path().is_some() && !video_links.is_empty() && video_links.len() == lines.len() && video_links.iter().all(|l| is_youtube(l)) {
        progress.total.store(video_links.len(), Ordering::Relaxed);
        let mut name = String::from("Imported from YouTube");
        let mut tracks = Vec::new();
        let mut gone = 0;
        for l in &video_links {
            let (n, t, g) = youtube_list(l)?;
            gone += g;
            if video_links.len() == 1 {
                name = n;
            }
            tracks.extend(t);
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
        return Ok(Collected::ReadyWithGaps(name, tracks, gone));
    }
    if !video_links.is_empty() && video_links.len() == lines.len() {
        if video_links.iter().any(|l| l.contains("list=") || l.contains("/sets/")) {
            let svc = if video_links[0].contains("soundcloud") { "SoundCloud" } else { "YouTube" };
            return Err(format!("{svc} {NO_API_HELP}"));
        }
        progress.total.store(video_links.len(), Ordering::Relaxed);
        let wanted: Vec<Wanted> = video_links
            .iter()
            .filter_map(|l| {
                let w = if is_youtube(l) { youtube_song(shield, l) } else { soundcloud_song(shield, l) };
                progress.done.fetch_add(1, Ordering::Relaxed);
                w
            })
            .collect();
        if wanted.is_empty() {
            return Err("Couldn't read those links.".into());
        }
        return Ok(Collected::Wanted("Imported songs".into(), wanted));
    }
    let spotify_links: Vec<(String, String)> = lines.iter().filter_map(|l| parse_spotify_link(l)).collect();
    if spotify_links.len() == 1 && matches!(spotify_links[0].0.as_str(), "playlist" | "album") {
        let (kind, id) = &spotify_links[0];
        let sp = sp.ok_or_else(|| SPOTIFY_LINK_HELP.to_string())?;
        let (name, wanted) = spotify_wanted(sp, kind, id).map_err(|e| format!("{e}\n\n{SPOTIFY_LINK_HELP}"))?;
        return Ok(Collected::Wanted(name, wanted));
    }
    if !spotify_links.is_empty() {
        let tracks: Vec<&(String, String)> = spotify_links.iter().filter(|(k, _)| k == "track").collect();
        progress.total.store(tracks.len(), Ordering::Relaxed);
        let found: Vec<Wanted> = tracks
            .iter()
            .filter_map(|(_, id)| {
                // With a Spotify connection, read the real title and artist; Spotify's public
                // embed info only has the title.
                let w = sp
                    .and_then(|sp| sp.track(id).ok())
                    .map(|t| Wanted { title: t.name.clone(), artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(), isrc: None, duration_ms: t.duration_ms })
                    .or_else(|| oembed_title(shield, &format!("https://open.spotify.com/track/{id}")));
                progress.done.fetch_add(1, Ordering::Relaxed);
                w
            })
            .collect();
        if found.is_empty() {
            return Err("Couldn't read those Spotify links.".into());
        }
        return Ok(Collected::Wanted("Imported from Spotify".into(), found));
    }
    let wanted = parse_song_list(input);
    if wanted.is_empty() {
        return Err("Didn't find any songs in that text. Use one “Artist - Title” per line.".into());
    }
    Ok(Collected::Wanted("Imported songs".into(), wanted))
}

fn is_youtube(l: &str) -> bool {
    l.contains("youtube.com/") || l.contains("youtu.be/")
}

/// "Artist - Song (Official Video)" → artist + song. Channel names like "Artist - Topic" help.
fn youtube_song(shield: &Shield, link: &str) -> Option<Wanted> {
    let link = link.replace("music.youtube.com", "www.youtube.com");
    let v = get_json(shield, &format!("{}/oembed", youtube_base()), &[("url", &link), ("format", "json")]).ok()?;
    let title = clean_video_title(v["title"].as_str()?);
    let channel = v["author_name"].as_str().unwrap_or("").trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string();
    Some(match title.split_once(" - ") {
        Some((a, t)) => Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None, duration_ms: 0 },
        None => Wanted { title, artist: channel, isrc: None, duration_ms: 0 },
    })
}

/// Video titles carry extras like "(Official Video) (4K Remaster)" or "[Lyrics]": keep what's
/// before the first bracket.
fn clean_video_title(t: &str) -> String {
    t.split(['(', '[']).next().unwrap_or(t).trim().to_string()
}

/// SoundCloud oEmbed titles read "Song by Artist".
fn soundcloud_song(shield: &Shield, link: &str) -> Option<Wanted> {
    let v = get_json(shield, &format!("{}/oembed", soundcloud_base()), &[("url", link), ("format", "json")]).ok()?;
    let title = v["title"].as_str()?.to_string();
    let author = v["author_name"].as_str().unwrap_or("").to_string();
    Some(match title.rsplit_once(" by ") {
        Some((t, a)) => Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None, duration_ms: 0 },
        None => Wanted { title, artist: author, isrc: None, duration_ms: 0 },
    })
}

/// Apple Music albums and songs through Apple's public iTunes lookup. Playlists aren't public.
fn apple_music(shield: &Shield, link: &str) -> Result<Collected, String> {
    if link.contains("/playlist/") {
        return Err(format!("Apple Music {NO_API_HELP}"));
    }
    let path = link.split("music.apple.com/").nth(1).unwrap_or("");
    let country = path.split('/').next().filter(|c| c.len() == 2).unwrap_or("us");
    let song_id = link.split("?i=").nth(1).map(|x| x.split('&').next().unwrap_or("").to_string());
    let album_id = path.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
    let id = song_id.clone().unwrap_or(album_id);
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("That doesn't look like an Apple Music album or song link.".into());
    }
    let v = get_json(shield, &format!("{}/lookup", itunes_base()), &[("id", &id), ("entity", "song"), ("country", country)])?;
    let results = v["results"].as_array().cloned().unwrap_or_default();
    let name = results.first().and_then(|r| r["collectionName"].as_str().or(r["trackName"].as_str())).unwrap_or("Imported from Apple Music").to_string();
    let wanted: Vec<Wanted> = results
        .iter()
        .filter(|r| r["wrapperType"].as_str() == Some("track"))
        .filter(|r| song_id.is_none() || r["trackId"].as_u64().map(|t| t.to_string()) == song_id)
        .map(|r| Wanted {
            title: r["trackName"].as_str().unwrap_or("").to_string(),
            artist: r["artistName"].as_str().unwrap_or("").to_string(),
            isrc: None,
            duration_ms: r["trackTimeMillis"].as_u64().unwrap_or(0),
        })
        .filter(|w| !w.title.is_empty())
        .collect();
    if wanted.is_empty() {
        return Err("Apple didn't return any songs for that link.".into());
    }
    Ok(Collected::Wanted(name, wanted))
}

/// Match wanted songs in parallel (4 workers), keeping order. Returns (found, missing labels).
pub fn match_all<T: Clone + Send>(wanted: &[Wanted], progress: &Progress, find_one: impl Fn(&Wanted) -> Option<T> + Sync) -> (Vec<T>, Vec<String>) {
    progress.total.store(wanted.len(), Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let mut slots: Vec<Option<T>> = vec![None; wanted.len()];
    let results = parking_lot::Mutex::new(&mut slots);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= wanted.len() {
                    break;
                }
                let found = find_one(&wanted[i]);
                results.lock()[i] = found;
                progress.done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for (w, t) in wanted.iter().zip(slots) {
        match t {
            Some(t) => found.push(t),
            None => missing.push(w.label()),
        }
    }
    (found, missing)
}

/// Free mode: turn a link or pasted text into playable tracks.
pub fn import(shield: &Shield, sp: Option<&Spotify>, input: &str, progress: &Progress) -> Result<Imported, String> {
    let (name, tracks, missing) = match collect(shield, sp, input, progress)? {
        Collected::Ready(name, tracks) => (name, tracks, Vec::new()),
        Collected::ReadyWithGaps(name, tracks, gone) => (name, tracks, vec!["Private or deleted video".to_string(); gone]),
        Collected::Wanted(name, wanted) => {
            // A search that fails (rather than finds nothing) is tried once more; when they keep
            // failing, stop and say why instead of listing every song as missing.
            let failing = AtomicUsize::new(0);
            let problem = parking_lot::Mutex::new(None);
            let (found, missing) = match_all(&wanted, progress, |w| {
                for wait in [0, 2] {
                    if failing.load(Ordering::Relaxed) >= 6 {
                        return None;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(wait));
                    match find(shield, w) {
                        Ok(t) => {
                            failing.store(0, Ordering::Relaxed);
                            return t;
                        }
                        Err(e) => {
                            failing.fetch_add(1, Ordering::Relaxed);
                            *problem.lock() = Some(e);
                        }
                    }
                }
                None
            });
            if let Some(e) = problem.into_inner().filter(|_| found.is_empty() || failing.load(Ordering::Relaxed) >= 6) {
                return Err(if found.is_empty() { e } else { format!("The import stopped after {} of {} songs. {e}", found.len(), wanted.len()) });
            }
            (name, found, missing)
        }
    };
    let mut seen = std::collections::HashSet::new();
    let tracks = tracks.into_iter().filter(|t| seen.insert(t.uri())).collect();
    Ok(Imported { name, tracks, missing, source: input.lines().next().unwrap_or("").chars().take(200).collect() })
}

/// Spotify mode: find each song on Spotify (exact title/artist first, then a looser search).
pub fn spotify_match(sp: &Spotify, w: &Wanted) -> Option<String> {
    // An ISRC (e.g. from a CSV export) identifies the exact recording.
    if let Some(isrc) = w.isrc.as_deref().filter(|i| !i.is_empty()) {
        if let Some(t) = sp.search(&format!("isrc:{isrc}"), "track").ok().and_then(|r| r.tracks).and_then(|p| p.items.into_iter().next()) {
            return Some(t.uri);
        }
    }
    let title = crate::lyrics::strip_feat(&w.title);
    let strict = if w.artist.is_empty() { format!("track:\"{title}\"") } else { format!("track:\"{title}\" artist:\"{}\"", w.artist) };
    for q in [strict, format!("{} {}", w.artist, title)] {
        if let Ok(r) = sp.search(q.trim(), "track") {
            let items = r.tracks.map(|p| p.items).unwrap_or_default();
            if let Some(t) = items.iter().find(|t| same_song(&t.name, &t.artist_line(), &w.title, &w.artist)).or(items.first()) {
                return Some(t.uri.clone());
            }
        }
    }
    None
}

fn deezer_link(s: &str) -> Option<(String, String)> {
    if s.contains('\n') || !s.contains("deezer.com/") {
        return None;
    }
    let path = s.split("deezer.com/").nth(1)?.split(['?', '#']).next()?;
    let segs: Vec<&str> = path.split('/').filter(|x| !x.is_empty()).collect();
    let i = segs.iter().position(|x| matches!(*x, "playlist" | "album" | "track"))?;
    Some((segs[i].to_string(), segs.get(i + 1)?.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Local library

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct LocalPlaylist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tracks: Vec<FreeTrack>,
    pub source: String,
}

impl LocalPlaylist {
    pub fn uri(&self) -> String {
        format!("local:playlist:{}", self.id)
    }
    pub fn image(&self) -> Option<String> {
        self.tracks.iter().find_map(|t| t.cover(false))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FreeLibrary {
    pub liked: Vec<FreeTrack>,
    pub playlists: Vec<LocalPlaylist>,
}

impl FreeLibrary {
    pub fn path() -> std::path::PathBuf {
        config_dir().join("free_library.json")
    }
    pub fn load() -> Self {
        let path = Self::path();
        let mut lib = match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
                // Damaged: set it aside and use the newest backup, rather than starting empty
                // and saving over what's left.
                crate::report::log(format!("The library file is damaged ({e}); using the newest backup."));
                let _ = std::fs::rename(&path, path.with_extension("damaged.json"));
                crate::backup::newest().unwrap_or_default()
            }),
            Err(_) => Self::default(),
        };
        // Early builds saved 30-second previews; only full songs play now, so they'd only skew the counts.
        lib.liked.retain(|t| !t.preview);
        for p in &mut lib.playlists {
            p.tracks.retain(|t| !t.preview);
        }
        lib
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        crate::backup::keep_today(&path);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        std::fs::rename(tmp, path)
    }
    pub fn new_id() -> String {
        let mut b = [0u8; 6];
        let _ = getrandom::fill(&mut b);
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    pub fn playlist(&self, id: &str) -> Option<&LocalPlaylist> {
        self.playlists.iter().find(|p| p.id == id)
    }
    pub fn playlist_mut(&mut self, id: &str) -> Option<&mut LocalPlaylist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }
    pub fn is_liked(&self, uri: &str) -> bool {
        self.liked.iter().any(|t| t.uri() == uri)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn played_songs_make_room() {
        let d = std::env::temp_dir().join(format!("rustify-played-{}", std::process::id()));
        let day = std::time::Duration::from_secs(86_400);
        for (i, name) in ["old", "mid", "new"].iter().enumerate() {
            assert!(super::keep_played(&d.join(name), &[0; 100], 1000));
            let f = std::fs::File::options().append(true).open(d.join(name)).unwrap();
            f.set_modified(std::time::SystemTime::now() - day * (3 - i as u32)).unwrap();
        }
        // One more goes over the limit: the song unused for longest goes, the new one stays.
        assert!(super::keep_played(&d.join("newest"), &[0; 90], 360));
        let left = |n: &str| d.join(n).exists();
        assert!(!left("old") && left("mid") && left("new") && left("newest"));
        // Too big to be worth it.
        assert!(!super::keep_played(&d.join("huge"), &[0; 200], 360) && !left("huge"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    use super::*;

    #[test]
    fn song_lists_parse() {
        let w = parse_song_list("1. Radiohead - No Surprises\nDaft Punk – One More Time\nHello by Adele\n\nJust A Title");
        assert_eq!(w.len(), 4);
        assert_eq!((w[0].artist.as_str(), w[0].title.as_str()), ("Radiohead", "No Surprises"));
        assert_eq!((w[1].artist.as_str(), w[1].title.as_str()), ("Daft Punk", "One More Time"));
        assert_eq!((w[2].artist.as_str(), w[2].title.as_str()), ("Adele", "Hello"));
        assert_eq!(w[3].artist, "");
    }

    #[test]
    fn exportify_csv_parses() {
        let csv = "\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"ISRC\"\n\"spotify:track:1\",\"No Surprises\",\"Radiohead\",\"GBAYE9700134\"\n\"spotify:track:2\",\"Song, With Comma\",\"A, B\",\"\"";
        let w = parse_song_list(csv);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].isrc.as_deref(), Some("GBAYE9700134"));
        assert_eq!(w[1].title, "Song, With Comma");
        assert_eq!(w[1].artist, "A");
    }

    #[test]
    fn matching_is_strict_enough() {
        assert!(same_song("No Surprises (Remastered)", "Radiohead", "No Surprises", "Radiohead"));
        assert!(same_song("No Surprises", "Radiohead", "No Surprises - Remastered 2017", "Radiohead"));
        assert!(!same_song("No Surprises", "Some Cover Band", "No Surprises", "Radiohead"));
        assert!(!same_song("Creep", "Radiohead", "No Surprises", "Radiohead"));
    }

    #[test]
    fn video_titles_are_cleaned() {
        assert_eq!(clean_video_title("Never Gonna Give You Up (Official Video) (4K Remaster)"), "Never Gonna Give You Up");
        assert_eq!(clean_video_title("Song [Lyrics]"), "Song");
        assert_eq!(clean_video_title("Plain"), "Plain");
    }

    #[test]
    fn youtube_titles() {
        let v = serde_json::json!({"id": "dQw4w9WgXcQ", "title": "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)", "channel": "Rick Astley", "duration": 213.0});
        let t = youtube_entry(&v).unwrap();
        assert_eq!((t.artist.as_str(), t.title.as_str(), t.duration_ms, t.uri()), ("Rick Astley", "Never Gonna Give You Up", 213_000, "youtube:track:dQw4w9WgXcQ".to_string()));
        let v = serde_json::json!({"id": "abcdefghijk", "title": "Blinding Lights", "channel": "The Weeknd - Topic"});
        assert_eq!(youtube_entry(&v).unwrap().artist, "The Weeknd");
        assert!(youtube_entry(&serde_json::json!({"id": "UCchannel123456", "title": "x"})).is_none());
        assert!(youtube_entry(&serde_json::json!({"id": "abcdefghijk", "title": "[Private video]"})).is_none());
    }

    #[test]
    fn csv_headers() {
        let e = parse_song_list("\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"ISRC\"\nspotify:track:1,\"Hey, You\",\"Pink Floyd,X\",GBN9Y1100088");
        assert_eq!((e[0].title.as_str(), e[0].artist.as_str(), e[0].isrc.as_deref()), ("Hey, You", "Pink Floyd", Some("GBN9Y1100088")));
        assert!(parse_csv("spotify:track:abc\nspotify:track:def").is_none());
        assert_eq!(parse_csv("Track URI,Track Name,Artist Name(s),ISRC\nspotify:track:a,Hollow Fires,Aurora Vale,").unwrap()[0].isrc, None);
        let t = parse_song_list("Track name,Artist name,Album\nYellow,Coldplay,Parachutes");
        assert_eq!((t[0].title.as_str(), t[0].artist.as_str()), ("Yellow", "Coldplay"));
    }

    #[test]
    fn picks_the_right_upload() {
        let hit = |title: &str, channel: &str, secs: f64| {
            let v = serde_json::json!({"id": "abcdefghijk", "title": title, "channel": channel, "duration": secs});
            (youtube_entry(&v).unwrap(), title.to_string(), channel.to_string())
        };
        let w = Wanted { title: "Blinding Lights".into(), artist: "The Weeknd".into(), isrc: None, duration_ms: 200_040 };
        let score = |h: (FreeTrack, String, String)| fit(&h.0, &h.1, &h.2, &w);
        let audio = score(hit("The Weeknd - Blinding Lights (Official Audio)", "TheWeekndVEVO", 202.0));
        let topic = score(hit("Blinding Lights", "The Weeknd - Topic", 201.0));
        let video = score(hit("The Weeknd - Blinding Lights (Official Video)", "TheWeekndVEVO", 263.0));
        let live = score(hit("The Weeknd - Blinding Lights (Live)", "TheWeekndVEVO", 230.0));
        assert!(audio > video && topic > video && video.is_some() && live < video, "{audio:?} {topic:?} {video:?} {live:?}");
        for (t, c, s) in [
            ("Blinding Lights - The Weeknd (Karaoke Version)", "Sing King", 200.0),
            ("Blinding Lights (Cover)", "Someone", 200.0),
            ("The Weeknd - Blinding Lights [1 Hour]", "Loops", 3600.0),
            ("The Weeknd - Save Your Tears", "TheWeekndVEVO", 200.0),
        ] {
            assert_eq!(score(hit(t, c, s)), None, "{t}");
        }
        // A song that really is called that isn't thrown out for it.
        let w = Wanted { title: "Live Forever".into(), artist: "Oasis".into(), isrc: None, duration_ms: 0 };
        let h = hit("Oasis - Live Forever (Official Video)", "Oasis", 276.0);
        assert!(fit(&h.0, &h.1, &h.2, &w).unwrap() >= 70);
    }

    #[test]
    fn csv_lengths() {
        assert_eq!([csv_duration("200040"), csv_duration("200"), csv_duration("3:20"), csv_duration("x")], [200_040, 200_000, 200_000, 0]);
        assert_eq!(parse_csv("Track Name,Artist Name(s),Duration (ms)\nYellow,Coldplay,266773").unwrap()[0].duration_ms, 266_773);
    }

    #[test]
    fn deezer_links() {
        assert_eq!(deezer_link("https://www.deezer.com/en/playlist/908622995?x=1"), Some(("playlist".into(), "908622995".into())));
        assert_eq!(deezer_link("https://www.deezer.com/album/302127"), Some(("album".into(), "302127".into())));
        assert_eq!(deezer_link("https://www.deezer.com/track/3135556"), Some(("track".into(), "3135556".into())));
        assert_eq!(deezer_link("https://open.spotify.com/playlist/x"), None);
    }

    #[test]
    fn previews_play_thirty_seconds() {
        let t = FreeTrack {
            source: Source::Deezer,
            id: "1".into(),
            title: "x".into(),
            artist: "y".into(),
            album: String::new(),
            image: None,
            image_small: None,
            duration_ms: 200_000,
            explicit: false,
            preview: true,
            link: String::new(),
        };
        assert_eq!(t.playable_ms(), 30_000);
        assert!(t.to_track().preview);
        assert_eq!(t.uri(), "deezer:track:1");
    }
}

#[cfg(test)]
mod youtube_tests {
    use super::*;

    #[test]
    fn youtube_entries_and_links() {
        let e = |j: &str| youtube_entry(&serde_json::from_str(j).unwrap()).unwrap();
        // A YouTube Music song keeps its full title.
        let t = e(r#"{"id":"abcdefghijk","title":"Song - Remastered 2011","channel":"The Band - Topic"}"#);
        assert_eq!((t.artist.as_str(), t.title.as_str()), ("The Band", "Song - Remastered 2011"));
        // A music video is split into artist and title.
        let t = e(r#"{"id":"abcdefghijk","title":"The Band - Song (Official Video)","channel":"TheBandVEVO"}"#);
        assert_eq!((t.artist.as_str(), t.title.as_str()), ("The Band", "Song"));
        // Named artists win.
        let t = e(r#"{"id":"abcdefghijk","title":"Song","artists":["Singer"],"channel":"x"}"#);
        assert_eq!(t.artist, "Singer");
        assert_eq!(youtube_link("https://music.youtube.com/browse/VLPLabc_-1?si=x"), "https://music.youtube.com/playlist?list=PLabc_-1");
        assert_eq!(youtube_link("https://music.youtube.com/playlist?list=OLAK5uy"), "https://music.youtube.com/playlist?list=OLAK5uy");
    }
}
