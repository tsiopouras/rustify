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
use serde::{Deserialize, Serialize};
use serde_json::Value;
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

    /// As a Spotify-shaped track, so every list, card and player view can show it.
    pub fn to_track(&self) -> api::Track {
        let mut images = Vec::new();
        if let Some(u) = &self.image {
            images.push(api::Image { url: u.clone(), width: Some(640), height: Some(640) });
        }
        if let Some(u) = &self.image_small {
            images.push(api::Image { url: u.clone(), width: Some(64), height: Some(64) });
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
    match (audius_on(), ytdlp().is_some()) {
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
    let bytes = match t.source {
        Source::YouTube => youtube_audio(&t.id)?,
        _ => crate::net::fetch_media(shield, &stream_url(t)?)?,
    };
    Ok(Media::Mem(std::sync::Arc::new(bytes)))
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
    let Media::Mem(bytes) = fetch_audio(shield, t)? else { return Ok(()) };
    std::fs::create_dir_all(offline_dir()).map_err(|e| e.to_string())?;
    let p = offline_path(t);
    let tmp = p.with_extension("part");
    std::fs::write(&tmp, bytes.as_slice()).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, p).map_err(|e| e.to_string())
}

pub fn remove_offline(t: &FreeTrack) {
    let _ = std::fs::remove_file(offline_path(t));
}

/// Number of saved songs and their total size in bytes.
pub fn offline_usage() -> (usize, u64) {
    std::fs::read_dir(offline_dir())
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
}

impl Wanted {
    pub fn label(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} — {}", self.artist, self.title) }
    }
}

/// Find a full-length version on Audius that clearly matches (title and artist).
pub fn find(shield: &Shield, w: &Wanted) -> Option<FreeTrack> {
    let q = format!("{} {}", w.artist, crate::lyrics::strip_feat(&w.title));
    let audius = if audius_on() { audius_search(shield, q.trim()).ok().and_then(|r| r.into_iter().find(|t| same_song(&t.title, &t.artist, &w.title, &w.artist))) } else { None };
    if audius.is_some() || ytdlp().is_none() {
        return audius;
    }
    // YouTube bridge: the first result that is really this song.
    let q = format!("{} - {}", w.artist, crate::lyrics::strip_feat(&w.title));
    let found = youtube_search(q.trim_start_matches(" - "), 4).ok()?;
    let want = normalize(&crate::lyrics::strip_feat(&w.title));
    found
        .iter()
        .find(|t| same_song(&t.title, &t.artist, &w.title, &w.artist))
        .or_else(|| found.iter().find(|t| !want.is_empty() && normalize(&t.title).contains(&want)))
        .cloned()
}

// ---------------------------------------------------------------------------------------------
// YouTube bridge (opt-in, personal use): the user's own yt-dlp finds and fetches the audio.

static YTDLP: parking_lot::Mutex<Option<std::path::PathBuf>> = parking_lot::Mutex::new(None);

pub fn set_ytdlp(path: Option<std::path::PathBuf>) {
    *YTDLP.lock() = path;
}

pub fn ytdlp() -> Option<std::path::PathBuf> {
    YTDLP.lock().clone()
}

/// yt-dlp: the path from Settings, else next to Rustify.exe, else on PATH.
pub fn locate_ytdlp(custom: &str) -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let mut places = Vec::new();
    if !custom.trim().is_empty() {
        places.push(std::path::PathBuf::from(custom.trim().trim_matches('"')));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
        places.push(dir.join(name));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&paths).map(|d| d.join(name)));
    }
    places.into_iter().find(|p| p.is_file())
}

static YTDLP_COOKIES: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

/// Settings: let yt-dlp use this browser's YouTube sign-in (private playlists, Liked Music).
pub fn set_ytdlp_cookies(browser: &str) {
    *YTDLP_COOKIES.lock() = browser.to_string();
}

fn ytdlp_run(args: &[&str]) -> Result<Vec<u8>, String> {
    let exe = ytdlp().ok_or("The YouTube bridge is off (Settings → Music source).")?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--ignore-config", "--no-warnings", "--quiet"]);
    let browser = YTDLP_COOKIES.lock().clone();
    if !browser.is_empty() {
        cmd.args(["--cookies-from-browser", &browser]);
    }
    cmd.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let out = cmd.output().map_err(|e| format!("Couldn't run yt-dlp: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("it stopped with an error");
        return Err(format!("yt-dlp: {last}"));
    }
    Ok(out.stdout)
}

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

pub fn youtube_search(q: &str, n: usize) -> Result<Vec<FreeTrack>, String> {
    let out = ytdlp_run(&["--flat-playlist", "--dump-json", &format!("ytsearch{n}:{q}")])?;
    Ok(String::from_utf8_lossy(&out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter_map(|v| youtube_entry(&v)).collect())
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
fn youtube_list(link: &str) -> Result<(String, Vec<FreeTrack>), String> {
    let link = youtube_link(link);
    // yt-dlp reads YouTube Music pages itself; if that fails, the same list on youtube.com.
    let out = match ytdlp_run(&["--flat-playlist", "--dump-single-json", &link]) {
        Err(e) if link.contains("music.youtube.com") => ytdlp_run(&["--flat-playlist", "--dump-single-json", &link.replace("music.youtube.com", "www.youtube.com")]).map_err(|_| e),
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
            Ok((name, tracks))
        }
        None => {
            let t = youtube_entry(&v).ok_or("That YouTube link isn't a video or a playlist.")?;
            Ok((t.title.clone(), vec![t]))
        }
    }
}

static DATA_SAVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sound quality setting: lower-bitrate streams where a source offers a choice.
pub fn set_data_saver(on: bool) {
    DATA_SAVER.store(on, Ordering::Relaxed);
}

/// The audio (AAC in MP4, which Rustify decodes) of a video, fetched by yt-dlp.
fn youtube_audio(id: &str) -> Result<Vec<u8>, String> {
    let format = if DATA_SAVER.load(Ordering::Relaxed) { "worstaudio[ext=m4a]/worstaudio[acodec^=mp4a]" } else { "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]" };
    let out = ytdlp_run(&["-f", format, "-o", "-", &format!("https://www.youtube.com/watch?v={id}")])?;
    if out.is_empty() {
        return Err("yt-dlp returned no audio for this video.".into());
    }
    Ok(out)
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
                    return Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None };
                }
            }
            if let Some((t, a)) = l.rsplit_once(" by ") {
                return Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None };
            }
            Wanted { title: l.to_string(), artist: String::new(), isrc: None }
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
    Some(
        lines
            .filter_map(|l| {
                let f = split_csv(l);
                let title = f.get(ti?)?.trim().to_string();
                let artist = ai.and_then(|i| f.get(i)).map(|a| a.split(',').next().unwrap_or("").trim().to_string()).unwrap_or_default();
                let isrc = ii.and_then(|i| f.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                (!title.is_empty()).then_some(Wanted { title, artist, isrc })
            })
            .collect(),
    )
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
    (!title.is_empty()).then_some(Wanted { title, artist, isrc: None })
}

/// Read a Spotify playlist or album through the Web API (works without Premium when your
/// Spotify developer app is usable).
fn spotify_wanted(sp: &Spotify, kind: &str, id: &str) -> Result<(String, Vec<Wanted>), String> {
    let to_wanted = |t: &api::Track| Wanted {
        title: t.name.clone(),
        artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(),
        isrc: None,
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
        let wanted = tracks.iter().map(|t| Wanted { title: t.title.clone(), artist: t.artist.clone(), isrc: None }).collect();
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
    if ytdlp().is_some() && !video_links.is_empty() && video_links.len() == lines.len() && video_links.iter().all(|l| is_youtube(l)) {
        progress.total.store(video_links.len(), Ordering::Relaxed);
        let mut name = String::from("Imported from YouTube");
        let mut tracks = Vec::new();
        for l in &video_links {
            let (n, t) = youtube_list(l)?;
            if video_links.len() == 1 {
                name = n;
            }
            tracks.extend(t);
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
        return Ok(Collected::Ready(name, tracks));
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
                    .map(|t| Wanted { title: t.name.clone(), artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(), isrc: None })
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
        Some((a, t)) => Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None },
        None => Wanted { title, artist: channel, isrc: None },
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
        Some((t, a)) => Wanted { title: t.trim().into(), artist: a.trim().into(), isrc: None },
        None => Wanted { title, artist: author, isrc: None },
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
        Collected::Wanted(name, wanted) => {
            let (found, missing) = match_all(&wanted, progress, |w| find(shield, w));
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
    pub fn image(&self) -> Option<&str> {
        self.tracks.iter().find_map(|t| t.image.as_deref())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FreeLibrary {
    pub liked: Vec<FreeTrack>,
    pub playlists: Vec<LocalPlaylist>,
}

impl FreeLibrary {
    fn path() -> std::path::PathBuf {
        config_dir().join("free_library.json")
    }
    pub fn load() -> Self {
        let mut lib: Self = std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // Early builds saved 30-second previews; only full songs play now, so they'd only skew the counts.
        lib.liked.retain(|t| !t.preview);
        for p in &mut lib.playlists {
            p.tracks.retain(|t| !t.preview);
        }
        lib
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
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
