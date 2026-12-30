//! Spotify Web API client and models.
//!
//! Targets the Web API as it stands after Spotify's February 2026 changes:
//! library saves/follows go through `/me/library`, playlist contents live under
//! `/playlists/{id}/items`, and playlist objects call their track list `items`.

use crate::auth::{self, Token};
use crate::net::{agent, Shield};
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Endpoint overrides exist only in debug builds (for the UI test harness); release builds
/// always talk to Spotify itself.
pub fn dev_override(var: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(var).ok() } else { None }
}

pub fn api_base() -> String {
    dev_override("RUSTIFY_API_BASE").unwrap_or_else(|| "https://api.spotify.com/v1".into())
}

// ---------------------------------------------------------------------------------------------
// Errors

#[derive(Clone, Debug)]
pub enum ApiError {
    Network(String),
    Blocked(String),
    /// Session can't be refreshed: the user must sign in again.
    SessionExpired,
    RateLimited(u64),
    /// 403/404 with Spotify's machine-readable `reason` (e.g. PREMIUM_REQUIRED, NO_ACTIVE_DEVICE).
    Player { status: u16, reason: String, message: String },
    Status { status: u16, message: String },
    Parse(String),
}

impl ApiError {
    pub fn reason(&self) -> &str {
        match self {
            ApiError::Player { reason, .. } => reason,
            _ => "",
        }
    }
    /// Technical detail for tooltips (the Display text stays friendly).
    pub fn detail(&self) -> String {
        match self {
            ApiError::Network(d) => d.clone(),
            ApiError::Player { status, reason, .. } => format!("HTTP {status} {reason}"),
            other => other.to_string(),
        }
    }
    pub fn status(&self) -> u16 {
        match self {
            ApiError::Player { status, .. } | ApiError::Status { status, .. } => *status,
            _ => 0,
        }
    }
    pub fn is_offline(&self) -> bool {
        matches!(self, ApiError::Network(_))
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Network(_) => write!(f, "Can't reach Spotify. Check your internet connection."),
            ApiError::Blocked(m) => write!(f, "{m}"),
            ApiError::SessionExpired => write!(f, "{}", auth::REVOKED),
            ApiError::RateLimited(s) => {
                write!(f, "Spotify is limiting requests right now. Try again in {s}s.")
            }
            ApiError::Player { reason, message, .. } => match reason.as_str() {
                "NO_ACTIVE_DEVICE" => write!(f, "No active Spotify device. Pick a device to play on."),
                "PREMIUM_REQUIRED" => write!(f, "Controlling playback requires Spotify Premium."),
                "UNKNOWN" | "" => write!(f, "{message}"),
                r => write!(f, "{message} ({})", r.to_lowercase().replace('_', " ")),
            },
            ApiError::Status { status: 403, message } if message.is_empty() => write!(
                f,
                "Spotify refused this request. Development-mode apps need the app owner to have Premium and your account added under User Management."
            ),
            ApiError::Status { status, message } if message.is_empty() => {
                write!(f, "Spotify returned an error (HTTP {status}).")
            }
            ApiError::Status { message, .. } => write!(f, "{message}"),
            ApiError::Parse(m) => write!(f, "Unexpected response from Spotify: {m}"),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

// ---------------------------------------------------------------------------------------------
// Models (every field defaulted: Spotify omits and nulls fields freely)

fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Lists can contain `null` entries (deleted playlists in search, unavailable items).
fn skip_nulls<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let v: Option<Vec<Option<T>>> = Option::deserialize(d)?;
    Ok(v.unwrap_or_default().into_iter().flatten().collect())
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Image {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Pick the smallest image at least `px` wide (or the largest available).
pub fn pick_image(images: &[Image], px: u32) -> Option<&str> {
    if images.is_empty() {
        return None;
    }
    let mut sorted: Vec<&Image> = images.iter().collect();
    sorted.sort_by_key(|i| i.width.unwrap_or(640));
    sorted
        .iter()
        .find(|i| i.width.unwrap_or(640) >= px)
        .or(sorted.last())
        .map(|i| i.url.as_str())
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct User {
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub display_name: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    pub uri: String,
}

impl User {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() { &self.id } else { &self.display_name }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ArtistRef {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    pub name: String,
    pub uri: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub uri: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    #[serde(deserialize_with = "null_default")]
    pub genres: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Copyright {
    pub text: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Album {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    pub name: String,
    pub uri: String,
    #[serde(deserialize_with = "null_default")]
    pub album_type: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    #[serde(deserialize_with = "null_default")]
    pub artists: Vec<ArtistRef>,
    #[serde(deserialize_with = "null_default")]
    pub release_date: String,
    pub total_tracks: u32,
    #[serde(deserialize_with = "null_default")]
    pub copyrights: Vec<Copyright>,
    #[serde(deserialize_with = "null_default")]
    pub genres: Vec<String>,
}

impl Album {
    pub fn year(&self) -> &str {
        self.release_date.get(..4).unwrap_or("")
    }
    pub fn kind_label(&self) -> &'static str {
        match self.album_type.as_str() {
            "single" => "Single",
            "compilation" => "Compilation",
            _ if self.total_tracks > 0 && self.total_tracks <= 6 => "EP",
            _ => "Album",
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ShowRef {
    pub id: String,
    pub name: String,
    pub uri: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    #[serde(deserialize_with = "null_default")]
    pub description: String,
    pub total_episodes: u32,
    #[serde(deserialize_with = "null_default")]
    pub publisher: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ResumePoint {
    pub fully_played: bool,
    pub resume_position_ms: u64,
}

/// A playable item: a music track or a podcast episode.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Track {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    pub name: String,
    pub uri: String,
    #[serde(rename = "type", deserialize_with = "null_default")]
    pub kind: String,
    pub duration_ms: u64,
    pub explicit: bool,
    pub is_local: bool,
    pub is_playable: Option<bool>,
    pub track_number: u32,
    pub disc_number: u32,
    #[serde(deserialize_with = "null_default")]
    pub artists: Vec<ArtistRef>,
    pub album: Option<Album>,
    // Episode fields
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    pub show: Option<ShowRef>,
    #[serde(deserialize_with = "null_default")]
    pub release_date: String,
    #[serde(deserialize_with = "null_default")]
    pub description: String,
    pub resume_point: Option<ResumePoint>,
    /// Free mode: this is a 30-second preview, not the full song.
    #[serde(skip)]
    pub preview: bool,
}

impl Track {
    pub fn is_episode(&self) -> bool {
        self.kind == "episode"
    }
    pub fn image(&self, px: u32) -> Option<&str> {
        if let Some(a) = &self.album
            && let Some(u) = pick_image(&a.images, px) {
                return Some(u);
            }
        pick_image(&self.images, px).or_else(|| self.show.as_ref().and_then(|s| pick_image(&s.images, px)))
    }
    pub fn artist_line(&self) -> String {
        if !self.artists.is_empty() {
            self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
        } else if let Some(s) = &self.show {
            s.name.clone()
        } else {
            String::new()
        }
    }
    pub fn unavailable(&self) -> bool {
        self.is_playable == Some(false)
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct TracksRef {
    pub total: u32,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub uri: String,
    #[serde(deserialize_with = "null_default")]
    pub description: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    pub owner: User,
    pub public: Option<bool>,
    pub collaborative: bool,
    #[serde(deserialize_with = "null_default")]
    pub snapshot_id: String,
    /// Pre-2026 name of the track list.
    pub tracks: Option<TracksRef>,
    /// Post-2026 name of the track list.
    pub items: Option<TracksRef>,
}

impl Playlist {
    pub fn total(&self) -> u32 {
        self.items.as_ref().or(self.tracks.as_ref()).map(|t| t.total).unwrap_or(0)
    }
    /// Spotify playlist descriptions are HTML-escaped and may contain links.
    pub fn clean_description(&self) -> String {
        clean_html(&self.description)
    }
}

pub fn clean_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#x2F;", "/")
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PlaylistItem {
    #[serde(deserialize_with = "null_default")]
    pub added_at: String,
    pub item: Option<Track>,
    pub track: Option<Track>,
    pub is_local: bool,
}

impl PlaylistItem {
    pub fn track(&self) -> Option<&Track> {
        self.item.as_ref().or(self.track.as_ref())
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SavedAlbum {
    #[serde(deserialize_with = "null_default")]
    pub added_at: String,
    pub album: Album,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SavedShow {
    #[serde(deserialize_with = "null_default")]
    pub added_at: String,
    pub show: ShowRef,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Context {
    pub uri: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PlayHistory {
    pub track: Track,
    pub played_at: String,
    pub context: Option<Context>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(bound = "T: DeserializeOwned")]
pub struct Page<T> {
    #[serde(default, deserialize_with = "skip_nulls")]
    pub items: Vec<T>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub total: Option<u32>,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self { items: Vec::new(), next: None, total: None }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SearchResults {
    pub tracks: Option<Page<Track>>,
    pub artists: Option<Page<Artist>>,
    pub albums: Option<Page<Album>>,
    pub playlists: Option<Page<Playlist>>,
    pub shows: Option<Page<ShowRef>>,
    pub episodes: Option<Page<Track>>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Device {
    pub id: Option<String>,
    pub is_active: bool,
    pub is_private_session: bool,
    pub is_restricted: bool,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub volume_percent: Option<u32>,
    pub supports_volume: bool,
}

impl Device {
    pub fn icon(&self) -> &'static str {
        use egui_phosphor::regular as i;
        match self.kind.to_ascii_lowercase().as_str() {
            "computer" => i::DESKTOP,
            "smartphone" => i::DEVICE_MOBILE,
            "tablet" => i::DEVICE_TABLET,
            "speaker" | "audiodongle" | "avr" | "stb" => i::SPEAKER_HIFI,
            "tv" | "castvideo" => i::TELEVISION,
            "castaudio" => i::SPEAKER_HIGH,
            "gameconsole" => i::GAME_CONTROLLER,
            "automobile" => i::CAR,
            _ => i::DEVICES,
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Disallows {
    pub pausing: bool,
    pub resuming: bool,
    pub seeking: bool,
    pub skipping_next: bool,
    pub skipping_prev: bool,
    pub toggling_shuffle: bool,
    pub toggling_repeat_context: bool,
    pub toggling_repeat_track: bool,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Actions {
    pub disallows: Disallows,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PlaybackState {
    pub device: Device,
    #[serde(deserialize_with = "null_default")]
    pub repeat_state: String,
    pub shuffle_state: bool,
    pub smart_shuffle: bool,
    pub context: Option<Context>,
    pub progress_ms: Option<u64>,
    pub is_playing: bool,
    pub item: Option<Track>,
    #[serde(deserialize_with = "null_default")]
    pub currently_playing_type: String,
    pub actions: Actions,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Queue {
    pub currently_playing: Option<Track>,
    #[serde(deserialize_with = "skip_nulls")]
    pub queue: Vec<Track>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TimeRange {
    Short,
    Medium,
    Long,
}

impl TimeRange {
    pub fn param(self) -> &'static str {
        match self {
            TimeRange::Short => "short_term",
            TimeRange::Medium => "medium_term",
            TimeRange::Long => "long_term",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TimeRange::Short => "Last 4 weeks",
            TimeRange::Medium => "Last 6 months",
            TimeRange::Long => "Last 12 months",
        }
    }
}

/// `spotify:track:abc` → `https://open.spotify.com/track/abc` (no tracking parameters).
pub fn web_link(uri: &str) -> String {
    let parts: Vec<&str> = uri.split(':').collect();
    match parts.as_slice() {
        ["spotify", "user", _, "collection"] => "https://open.spotify.com/collection/tracks".into(),
        ["spotify", kind, id] => format!("https://open.spotify.com/{kind}/{id}"),
        _ => String::new(),
    }
}

/// Parses `https://open.spotify.com/(intl-xx/)track/ID?si=…` or `spotify:track:ID`.
pub fn parse_spotify_link(s: &str) -> Option<(String, String)> {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("spotify:") {
        let mut it = rest.split(':');
        let (kind, id) = (it.next()?, it.next()?);
        return Some((kind.to_string(), id.to_string()));
    }
    let rest = s
        .strip_prefix("https://open.spotify.com/")
        .or_else(|| s.strip_prefix("http://open.spotify.com/"))
        .or_else(|| s.strip_prefix("open.spotify.com/"))?;
    let mut segs = rest.split(['?', '#']).next()?.split('/').filter(|x| !x.is_empty());
    let mut kind = segs.next()?;
    if kind.starts_with("intl-") {
        kind = segs.next()?;
    }
    let id = segs.next()?;
    matches!(kind, "track" | "album" | "artist" | "playlist" | "show" | "episode")
        .then(|| (kind.to_string(), id.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Client

pub struct Spotify {
    pub client_id: String,
    pub shield: Arc<Shield>,
    token: Mutex<Token>,
    base: String,
}

#[derive(Clone, Copy)]
enum Method {
    Get,
    Put,
    Post,
    Delete,
}

impl Spotify {
    pub fn new(client_id: String, shield: Arc<Shield>, token: Token) -> Arc<Self> {
        Arc::new(Self { client_id, shield, token: Mutex::new(token), base: api_base() })
    }

    /// Whether Spotify granted a permission; `None` when unknown (sessions saved by older versions).
    pub fn has_scope(&self, scope: &str) -> Option<bool> {
        let tok = self.token.lock();
        (!tok.scope.is_empty()).then(|| tok.scope.split_whitespace().any(|s| s == scope))
    }

    pub fn access_token(&self, force_refresh: bool) -> ApiResult<String> {
        let mut tok = self.token.lock();
        if force_refresh || tok.expires_soon() {
            // Renewing replaces the saved sign-in: when another copy of Rustify did it, use its one.
            if let Some(t) = auth::newer_token(&tok) {
                *tok = t;
                if !tok.expires_soon() {
                    return Ok(tok.access_token.clone());
                }
            }
            let mut renewed = auth::refresh(&self.client_id, &self.shield, &tok.refresh_token);
            if renewed.as_ref().is_err_and(|e| e == auth::REVOKED) {
                // Both at the same moment? Give the other one time to save.
                std::thread::sleep(Duration::from_secs(1));
                if let Some(t) = auth::newer_token(&tok) {
                    renewed = if t.expires_soon() { auth::refresh(&self.client_id, &self.shield, &t.refresh_token) } else { Ok(t) };
                }
            }
            match renewed {
                Ok(t) => *tok = t,
                Err(e) if e == auth::REVOKED => return Err(ApiError::SessionExpired),
                Err(e) if e.starts_with("Couldn't reach") => return Err(ApiError::Network(e)),
                Err(e) if e.starts_with("Rustify Shield") => return Err(ApiError::Blocked(e)),
                Err(e) => return Err(ApiError::Status { status: 401, message: e }),
            }
        }
        Ok(tok.access_token.clone())
    }

    fn url(&self, path: &str) -> String {
        if path.starts_with("http") { path.to_string() } else { format!("{}{}", self.base, path) }
    }

    /// Core request: auth, Shield, retry on 401 (refresh) and 429 (Retry-After), error mapping.
    fn request(&self, method: Method, path: &str, query: &[(&str, &str)], body: Option<&Value>) -> ApiResult<Option<Value>> {
        let url = self.url(path);
        self.shield.check(&url).map_err(ApiError::Blocked)?;
        let mut refreshed = false;
        let mut rate_retries = 0;
        let mut server_retries = 0;
        loop {
            let token = self.access_token(false)?;
            let auth = format!("Bearer {token}");
            let result = match method {
                Method::Get => {
                    let mut r = agent().get(&url).header("Authorization", &auth);
                    for (k, v) in query {
                        r = r.query(*k, *v);
                    }
                    r.call()
                }
                Method::Delete => {
                    let mut r = agent().delete(&url).header("Authorization", &auth);
                    for (k, v) in query {
                        r = r.query(*k, *v);
                    }
                    match body {
                        Some(b) => r.force_send_body().send_json(b),
                        None => r.call(),
                    }
                }
                Method::Put | Method::Post => {
                    let mut r = match method {
                        Method::Put => agent().put(&url),
                        _ => agent().post(&url),
                    }
                    .header("Authorization", &auth);
                    for (k, v) in query {
                        r = r.query(*k, *v);
                    }
                    match body {
                        Some(b) => r.send_json(b),
                        // Spotify requires a Content-Length on body-less PUT/POST.
                        None => r.header("Content-Type", "application/json").send("".as_bytes()),
                    }
                }
            };
            let mut resp = result.map_err(|e| {
                if cfg!(debug_assertions) {
                    eprintln!("[rustify] network error on {path}: {e:?}");
                }
                ApiError::Network(e.to_string())
            })?;
            let status = resp.status().as_u16();
            if status == 401 && !refreshed {
                refreshed = true;
                self.access_token(true)?;
                continue;
            }
            if status == 429 {
                let wait = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(2);
                if rate_retries < 2 && wait <= 10 {
                    rate_retries += 1;
                    std::thread::sleep(Duration::from_secs(wait));
                    continue;
                }
                return Err(ApiError::RateLimited(wait));
            }
            // Spotify returns 500/502/503 intermittently (especially when several requests land at
            // once). Retry with backoff — but never POST (next/previous/queue aren't idempotent).
            if (500..600).contains(&status) && server_retries < 3 && !matches!(method, Method::Post) {
                server_retries += 1;
                std::thread::sleep(Duration::from_millis(400 * (1 << server_retries)));
                continue;
            }
            let text = resp
                .body_mut()
                .with_config()
                .limit(32 * 1024 * 1024)
                .read_to_string()
                .unwrap_or_default();
            if (200..300).contains(&status) {
                if text.trim().is_empty() {
                    return Ok(None);
                }
                return serde_json::from_str(&text).map(Some).or(Ok(None));
            }
            let err: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let message = err["error"]["message"]
                .as_str()
                .or(err["error_description"].as_str())
                .unwrap_or("")
                .to_string();
            let reason = err["error"]["reason"].as_str().unwrap_or("").to_string();
            if status == 401 {
                return Err(ApiError::SessionExpired);
            }
            if path.starts_with("/me/player") && (status == 403 || status == 404) {
                let reason = if reason.is_empty() && status == 404 {
                    "NO_ACTIVE_DEVICE".into()
                } else if message.to_lowercase().contains("restriction violated") {
                    // e.g. pausing something that is already paused: the state just hadn't synced yet.
                    "RESTRICTED".into()
                } else {
                    reason
                };
                return Err(ApiError::Player { status, reason, message });
            }
            return Err(ApiError::Status { status, message });
        }
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> ApiResult<T> {
        let v = self.request(Method::Get, path, query, None)?.unwrap_or(Value::Null);
        serde_json::from_value(v).map_err(|e| ApiError::Parse(e.to_string()))
    }

    fn get_opt<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> ApiResult<Option<T>> {
        match self.request(Method::Get, path, query, None)? {
            None => Ok(None),
            Some(v) => serde_json::from_value(v).map(Some).map_err(|e| ApiError::Parse(e.to_string())),
        }
    }

    fn send(&self, method: Method, path: &str, query: &[(&str, &str)], body: Option<Value>) -> ApiResult<()> {
        self.request(method, path, query, body.as_ref()).map(|_| ())
    }

    /// Fetch one page by URL or path (used by the progressive pager).
    /// `wrapper` extracts a nested paging object (e.g. `{"artists": {...}}`).
    pub fn page<T: DeserializeOwned>(&self, url: &str, wrapper: Option<&str>) -> ApiResult<Page<T>> {
        let mut v = self.request(Method::Get, url, &[], None)?.unwrap_or(Value::Null);
        if let Some(w) = wrapper {
            v = v[w].take();
        }
        serde_json::from_value(v).map_err(|e| ApiError::Parse(e.to_string()))
    }

    // -- Profile & library --------------------------------------------------------------------

    pub fn me(&self) -> ApiResult<User> {
        self.get("/me", &[])
    }

    pub fn recently_played(&self) -> ApiResult<Page<PlayHistory>> {
        self.get("/me/player/recently-played", &[("limit", "50")])
    }

    pub fn top_artists(&self, range: TimeRange) -> ApiResult<Page<Artist>> {
        self.get("/me/top/artists", &[("time_range", range.param()), ("limit", "50")])
    }

    pub fn top_tracks(&self, range: TimeRange) -> ApiResult<Page<Track>> {
        self.get("/me/top/tracks", &[("time_range", range.param()), ("limit", "50")])
    }

    pub fn playlist(&self, id: &str) -> ApiResult<Playlist> {
        self.get(&format!("/playlists/{id}"), &[("additional_types", "track,episode")])
    }

    pub fn album(&self, id: &str) -> ApiResult<Album> {
        self.get(&format!("/albums/{id}"), &[])
    }

    pub fn artist(&self, id: &str) -> ApiResult<Artist> {
        self.get(&format!("/artists/{id}"), &[])
    }

    pub fn show(&self, id: &str) -> ApiResult<ShowRef> {
        self.get(&format!("/shows/{id}"), &[])
    }

    pub fn track(&self, id: &str) -> ApiResult<Track> {
        self.get(&format!("/tracks/{id}"), &[])
    }

    pub fn search(&self, q: &str, types: &str) -> ApiResult<SearchResults> {
        // Development-mode apps are capped at 10 results per type.
        self.get("/search", &[("q", q), ("type", types), ("limit", "10")])
    }

    /// Saved/followed state for any URIs (tracks, albums, artists, playlists, shows, episodes).
    /// Saved/followed state for any URIs (tracks, albums, artists, playlists, shows, episodes).
    pub fn library_contains(&self, uris: &[String]) -> ApiResult<Vec<bool>> {
        let mut out = Vec::with_capacity(uris.len());
        for chunk in uris.chunks(40) {
            let joined = chunk.join(",");
            match self.get::<Vec<bool>>("/me/library/contains", &[("uris", &joined)]) {
                Ok(v) if v.len() == chunk.len() => out.extend(v),
                Ok(_) | Err(ApiError::Status { .. }) | Err(ApiError::Parse(_)) => out.extend(self.legacy_contains(chunk)?),
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    pub fn library_save(&self, uris: &[String]) -> ApiResult<()> {
        self.library_change(uris, true)
    }

    pub fn library_remove(&self, uris: &[String]) -> ApiResult<()> {
        self.library_change(uris, false)
    }

    fn library_change(&self, uris: &[String], save: bool) -> ApiResult<()> {
        let method = if save { Method::Put } else { Method::Delete };
        for chunk in uris.chunks(40) {
            match self.send(method, "/me/library", &[("uris", &chunk.join(","))], None) {
                Ok(()) => {}
                // Accounts/apps still on the older API: use the per-type endpoints.
                Err(ApiError::Status { .. }) => self.legacy_change(chunk, save)?,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Pre-2026 per-type library endpoints, grouped by URI kind.
    fn legacy_change(&self, uris: &[String], save: bool) -> ApiResult<()> {
        let method = if save { Method::Put } else { Method::Delete };
        for (kind, ids) in group_by_kind(uris) {
            let joined = ids.join(",");
            match kind.as_str() {
                "track" => self.send(method, "/me/tracks", &[("ids", &joined)], None)?,
                "album" => self.send(method, "/me/albums", &[("ids", &joined)], None)?,
                "show" => self.send(method, "/me/shows", &[("ids", &joined)], None)?,
                "episode" => self.send(method, "/me/episodes", &[("ids", &joined)], None)?,
                "artist" => self.send(method, "/me/following", &[("type", "artist"), ("ids", &joined)], None)?,
                "playlist" => {
                    for id in &ids {
                        self.send(method, &format!("/playlists/{id}/followers"), &[], None)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn legacy_contains(&self, uris: &[String]) -> ApiResult<Vec<bool>> {
        let mut known: std::collections::HashMap<String, bool> = Default::default();
        for (kind, ids) in group_by_kind(uris) {
            let joined = ids.join(",");
            let flags: Vec<bool> = match kind.as_str() {
                "track" => self.get("/me/tracks/contains", &[("ids", &joined)])?,
                "album" => self.get("/me/albums/contains", &[("ids", &joined)])?,
                "show" => self.get("/me/shows/contains", &[("ids", &joined)])?,
                "episode" => self.get("/me/episodes/contains", &[("ids", &joined)])?,
                "artist" => self.get("/me/following/contains", &[("type", "artist"), ("ids", &joined)])?,
                _ => vec![false; ids.len()], // playlists: known from the library list instead
            };
            for (id, f) in ids.iter().zip(flags) {
                known.insert(format!("spotify:{kind}:{id}"), f);
            }
        }
        Ok(uris.iter().map(|u| known.get(u).copied().unwrap_or(false)).collect())
    }

    pub fn create_playlist(&self, name: &str, description: &str, public: bool) -> ApiResult<Playlist> {
        let v = self
            .request(
                Method::Post,
                "/me/playlists",
                &[],
                Some(&json!({ "name": name, "description": description, "public": public })),
            )?
            .unwrap_or(Value::Null);
        serde_json::from_value(v).map_err(|e| ApiError::Parse(e.to_string()))
    }

    pub fn update_playlist(&self, id: &str, name: &str, description: &str, public: bool) -> ApiResult<()> {
        self.send(
            Method::Put,
            &format!("/playlists/{id}"),
            &[],
            Some(json!({ "name": name, "description": description, "public": public })),
        )
    }

    pub fn add_to_playlist(&self, id: &str, uris: &[String]) -> ApiResult<()> {
        for chunk in uris.chunks(100) {
            self.send(Method::Post, &format!("/playlists/{id}/items"), &[], Some(json!({ "uris": chunk })))?;
        }
        Ok(())
    }

    pub fn remove_from_playlist(&self, id: &str, uris: &[String], snapshot: &str) -> ApiResult<()> {
        let items: Vec<Value> = uris.iter().map(|u| json!({ "uri": u })).collect();
        let mut body = json!({ "items": items });
        if !snapshot.is_empty() {
            body["snapshot_id"] = json!(snapshot);
        }
        self.send(Method::Delete, &format!("/playlists/{id}/items"), &[], Some(body))
    }

    // -- Player -------------------------------------------------------------------------------

    pub fn playback(&self) -> ApiResult<Option<PlaybackState>> {
        self.get_opt("/me/player", &[("additional_types", "track,episode")])
    }

    pub fn devices(&self) -> ApiResult<Vec<Device>> {
        #[derive(Deserialize)]
        struct D {
            #[serde(default)]
            devices: Vec<Device>,
        }
        self.get::<D>("/me/player/devices", &[]).map(|d| d.devices)
    }

    pub fn queue(&self) -> ApiResult<Queue> {
        self.get("/me/player/queue", &[])
    }

    fn dev(device: &Option<String>) -> Vec<(&'static str, &str)> {
        device.as_deref().map(|d| vec![("device_id", d)]).unwrap_or_default()
    }

    pub fn play(&self, req: &PlayRequest, device: &Option<String>) -> ApiResult<()> {
        let mut body = json!({});
        if let Some(c) = &req.context_uri {
            body["context_uri"] = json!(c);
        }
        if !req.uris.is_empty() {
            body["uris"] = json!(req.uris);
        }
        if let Some(o) = &req.offset_uri {
            body["offset"] = json!({ "uri": o });
        } else if let Some(p) = req.offset_position {
            body["offset"] = json!({ "position": p });
        }
        if let Some(ms) = req.position_ms {
            body["position_ms"] = json!(ms);
        }
        let empty = body.as_object().is_some_and(|o| o.is_empty());
        self.send(Method::Put, "/me/player/play", &Self::dev(device), (!empty).then_some(body))
    }

    pub fn pause(&self) -> ApiResult<()> {
        self.send(Method::Put, "/me/player/pause", &[], None)
    }
    pub fn next(&self) -> ApiResult<()> {
        self.send(Method::Post, "/me/player/next", &[], None)
    }
    pub fn previous(&self) -> ApiResult<()> {
        self.send(Method::Post, "/me/player/previous", &[], None)
    }
    pub fn seek(&self, ms: u64) -> ApiResult<()> {
        self.send(Method::Put, "/me/player/seek", &[("position_ms", &ms.to_string())], None)
    }
    pub fn volume(&self, pct: u32) -> ApiResult<()> {
        self.send(Method::Put, "/me/player/volume", &[("volume_percent", &pct.min(100).to_string())], None)
    }
    pub fn shuffle(&self, on: bool) -> ApiResult<()> {
        self.send(Method::Put, "/me/player/shuffle", &[("state", if on { "true" } else { "false" })], None)
    }
    pub fn repeat(&self, state: &str) -> ApiResult<()> {
        self.send(Method::Put, "/me/player/repeat", &[("state", state)], None)
    }
    pub fn transfer(&self, device_id: &str, play: bool) -> ApiResult<()> {
        self.send(Method::Put, "/me/player", &[], Some(json!({ "device_ids": [device_id], "play": play })))
    }
    pub fn add_to_queue(&self, uri: &str) -> ApiResult<()> {
        self.send(Method::Post, "/me/player/queue", &[("uri", uri)], None)
    }
}

fn group_by_kind(uris: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for u in uris {
        let mut parts = u.split(':').skip(1);
        let (Some(kind), Some(id)) = (parts.next(), parts.next()) else { continue };
        match out.iter_mut().find(|(k, _)| k == kind) {
            Some((_, ids)) => ids.push(id.to_string()),
            None => out.push((kind.to_string(), vec![id.to_string()])),
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct PlayRequest {
    pub context_uri: Option<String>,
    pub uris: Vec<String>,
    pub offset_uri: Option<String>,
    pub offset_position: Option<u32>,
    pub position_ms: Option<u64>,
    /// Tried if Spotify rejects the primary request (e.g. a context it can't start).
    pub fallback: Option<Box<PlayRequest>>,
    /// Turn shuffle on/off once playback has started.
    pub shuffle: Option<bool>,
}

impl PlayRequest {
    pub fn context(uri: &str) -> Self {
        Self { context_uri: Some(uri.to_string()), ..Default::default() }
    }
    pub fn tracks(uris: Vec<String>, start: usize) -> Self {
        Self { uris, offset_position: Some(start as u32), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_supports_old_and_new_track_field_names() {
        let new: Playlist = serde_json::from_str(r#"{"id":"1","name":"a","items":{"total":12},"images":null,"description":null}"#).unwrap();
        let old: Playlist = serde_json::from_str(r#"{"id":"1","name":"a","tracks":{"total":7}}"#).unwrap();
        assert_eq!(new.total(), 12);
        assert_eq!(old.total(), 7);
        let item: PlaylistItem = serde_json::from_str(r#"{"added_at":"2024-01-01T00:00:00Z","item":{"name":"x","type":"track"}}"#).unwrap();
        assert_eq!(item.track().unwrap().name, "x");
        let item: PlaylistItem = serde_json::from_str(r#"{"track":{"name":"y"}}"#).unwrap();
        assert_eq!(item.track().unwrap().name, "y");
    }

    #[test]
    fn pages_skip_null_entries() {
        let p: Page<Playlist> = serde_json::from_str(r#"{"items":[null,{"id":"a","name":"x"},null],"next":null}"#).unwrap();
        assert_eq!(p.items.len(), 1);
    }

    #[test]
    fn links() {
        assert_eq!(web_link("spotify:track:abc"), "https://open.spotify.com/track/abc");
        assert_eq!(
            parse_spotify_link("https://open.spotify.com/intl-de/album/xyz?si=123abc"),
            Some(("album".into(), "xyz".into()))
        );
        assert_eq!(parse_spotify_link("spotify:playlist:p1"), Some(("playlist".into(), "p1".into())));
        assert_eq!(parse_spotify_link("hello world"), None);
        assert_eq!(parse_spotify_link("https://open.spotify.com/user/bob"), None);
    }

    #[test]
    fn uris_group_by_kind() {
        let g = group_by_kind(&["spotify:track:a".into(), "spotify:album:b".into(), "spotify:track:c".into(), "bad".into()]);
        assert_eq!(g, vec![("track".into(), vec!["a".into(), "c".into()]), ("album".into(), vec!["b".into()])]);
    }

    #[test]
    fn html_cleanup() {
        assert_eq!(clean_html(r#"Best of <a href="x">Rock</a> &amp; roll"#), "Best of Rock & roll");
    }

    #[test]
    fn image_picking() {
        let imgs = vec![
            Image { url: "640".into(), width: Some(640), height: None },
            Image { url: "64".into(), width: Some(64), height: None },
            Image { url: "300".into(), width: Some(300), height: None },
        ];
        assert_eq!(pick_image(&imgs, 50), Some("64"));
        assert_eq!(pick_image(&imgs, 200), Some("300"));
        assert_eq!(pick_image(&imgs, 1000), Some("640"));
        assert_eq!(pick_image(&[], 10), None);
    }

    #[test]
    fn errors_read_well() {
        let e = ApiError::Player { status: 404, reason: "NO_ACTIVE_DEVICE".into(), message: String::new() };
        assert!(e.to_string().contains("No active Spotify device"));
    }
}
