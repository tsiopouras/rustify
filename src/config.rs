//! Persistent application preferences (JSON in the platform config directory).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeId {
    Ember,
    Midnight,
    Obsidian,
    #[default]
    Graphite,
    Dusk,
    Oled,
}

impl ThemeId {
    pub const ALL: [ThemeId; 6] = [
        ThemeId::Ember,
        ThemeId::Midnight,
        ThemeId::Obsidian,
        ThemeId::Graphite,
        ThemeId::Dusk,
        ThemeId::Oled,
    ];
    pub fn name(self) -> &'static str {
        match self {
            ThemeId::Ember => "Ember",
            ThemeId::Midnight => "Midnight",
            ThemeId::Obsidian => "Obsidian",
            ThemeId::Graphite => "Graphite",
            ThemeId::Dusk => "Dusk",
            ThemeId::Oled => "True Black",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            ThemeId::Ember => "Warm dark",
            ThemeId::Midnight => "Deep blue night",
            ThemeId::Obsidian => "Neutral and calm",
            ThemeId::Graphite => "Signature greys",
            ThemeId::Dusk => "Violet twilight",
            ThemeId::Oled => "Pure black for OLED",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AccentId {
    Ember,
    Sunset,
    Crimson,
    Amber,
    Rose,
    Violet,
    #[default]
    Ocean,
    Mint,
}

impl AccentId {
    pub const ALL: [AccentId; 8] = [
        AccentId::Ember,
        AccentId::Sunset,
        AccentId::Crimson,
        AccentId::Amber,
        AccentId::Rose,
        AccentId::Violet,
        AccentId::Ocean,
        AccentId::Mint,
    ];
    pub fn name(self) -> &'static str {
        match self {
            AccentId::Ember => "Ember",
            AccentId::Sunset => "Sunset",
            AccentId::Crimson => "Crimson",
            AccentId::Amber => "Amber",
            AccentId::Rose => "Rose",
            AccentId::Violet => "Violet",
            AccentId::Ocean => "Ocean",
            AccentId::Mint => "Mint",
        }
    }
}

/// Where music comes from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MusicMode {
    /// Your Spotify account, played through Spotify Connect (needs Premium).
    #[default]
    Spotify,
    /// Free full-length songs played by Rustify itself (Audius).
    Free,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl Density {
    pub fn factor(self) -> f32 {
        match self {
            Density::Compact => 0.84,
            Density::Comfortable => 1.0,
            Density::Spacious => 1.16,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ArtCorners {
    Sharp,
    #[default]
    Soft,
    Round,
}

impl ArtCorners {
    pub fn radius(self, size: f32) -> u8 {
        let r = match self {
            ArtCorners::Sharp => 2.0,
            ArtCorners::Soft => (size * 0.04).clamp(4.0, 8.0),
            ArtCorners::Round => (size * 0.09).clamp(6.0, 18.0),
        };
        r as u8
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibraryView {
    #[default]
    Grid,
    List,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibrarySort {
    #[default]
    Spotify,
    Alphabetical,
    Creator,
    RecentlyAdded,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 4] = [
        LibrarySort::Spotify,
        LibrarySort::RecentlyAdded,
        LibrarySort::Alphabetical,
        LibrarySort::Creator,
    ];
    pub fn name(self) -> &'static str {
        match self {
            LibrarySort::Spotify => "Custom order",
            LibrarySort::Alphabetical => "Alphabetical",
            LibrarySort::Creator => "Creator",
            LibrarySort::RecentlyAdded => "Recently added",
        }
    }
}

/// Order of songs inside a playlist or Liked Songs.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TrackSort {
    #[default]
    Custom,
    AddedNewest,
    AddedOldest,
    Title,
    Artist,
    Album,
    Duration,
}

impl TrackSort {
    pub const ALL: [TrackSort; 7] = [
        TrackSort::Custom,
        TrackSort::AddedNewest,
        TrackSort::AddedOldest,
        TrackSort::Title,
        TrackSort::Artist,
        TrackSort::Album,
        TrackSort::Duration,
    ];
    pub fn name(self) -> &'static str {
        match self {
            TrackSort::Custom => "Custom order",
            TrackSort::AddedNewest => "Recently added",
            TrackSort::AddedOldest => "Oldest added",
            TrackSort::Title => "Title",
            TrackSort::Artist => "Artist",
            TrackSort::Album => "Album",
            TrackSort::Duration => "Duration",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ShieldSettings {
    /// Only allow hosts Rustify needs (Spotify API, Spotify artwork CDNs, lyrics).
    pub strict: bool,
    /// Block the built-in list of advertising and tracking domains.
    pub block_ads_trackers: bool,
    /// Load album/playlist artwork from Spotify's image CDN.
    pub load_artwork: bool,
    /// Extra domains the user wants blocked.
    pub custom_blocklist: Vec<String>,
    /// Send no identifying User-Agent details to third parties (lyrics provider).
    pub minimal_user_agent: bool,
}

impl Default for ShieldSettings {
    fn default() -> Self {
        Self {
            strict: true,
            block_ads_trackers: true,
            load_artwork: true,
            custom_blocklist: Vec::new(),
            minimal_user_agent: true,
        }
    }
}

/// A theme the user made: five colours, everything else follows from them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomTheme {
    pub name: String,
    pub background: [u8; 3],
    pub cards: [u8; 3],
    pub text: [u8; 3],
    pub accent: [u8; 3],
    pub accent2: [u8; 3],
}

impl CustomTheme {
    fn colors(&self) -> [[u8; 3]; 5] {
        [self.background, self.cards, self.text, self.accent, self.accent2]
    }

    /// A short code to share the theme with a friend.
    pub fn code(&self) -> String {
        let hex: String = self.colors().iter().flatten().map(|b| format!("{b:02x}")).collect();
        format!("RUSTIFY-{hex}-{}", urlencoding::encode(&self.name))
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let (hex, name) = code.trim().strip_prefix("RUSTIFY-")?.split_once('-')?;
        if hex.len() != 30 || !hex.is_ascii() {
            return None;
        }
        let b: Vec<u8> = (0..15).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)).collect::<Result<_, _>>().ok()?;
        let c = |i: usize| [b[i * 3], b[i * 3 + 1], b[i * 3 + 2]];
        let name: String = urlencoding::decode(name).ok()?.chars().filter(|c| !c.is_control()).take(24).collect();
        Some(Self { name: if name.trim().is_empty() { "Shared theme".into() } else { name }, background: c(0), cards: c(1), text: c(2), accent: c(3), accent2: c(4) })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub client_id: String,
    pub onboarding_done: bool,
    pub mode: MusicMode,
    pub free_volume: u32,
    pub discord_rpc: bool,
    pub discord_app_id: String,

    // Appearance
    pub theme: ThemeId,
    pub accent: AccentId,
    /// Themes the user made, and which one is on (instead of `theme` and `accent`).
    pub custom_themes: Vec<CustomTheme>,
    pub custom_theme: Option<usize>,
    /// Marketplace: what's switched on, and what those things keep.
    pub market: crate::market::Market,
    /// The whole app takes on the colours of the playing song's cover.
    pub cover_theme: bool,
    /// Set once the 1.0.2 default look (Graphite + Ocean blue) has been applied to older settings.
    pub look_v2: bool,
    pub density: Density,
    pub art_corners: ArtCorners,
    pub ui_scale: f32,
    pub animations: bool,
    pub dynamic_colors: bool,
    pub ambient_backdrop: bool,
    pub show_now_playing_panel: bool,
    pub sidebar_width: f32,
    /// The Now Playing / Lyrics / Queue panel on the right.
    pub side_panel_width: f32,

    // Library
    pub library_view: LibraryView,
    pub library_sort: LibrarySort,
    pub pinned: Vec<String>,
    /// Song order chosen per playlist (by URI).
    pub track_sorts: std::collections::HashMap<String, TrackSort>,
    pub recent_searches: Vec<String>,

    // Playback
    pub media_keys: bool,
    pub seek_step_secs: u32,
    pub volume_step: u32,
    pub preferred_device: Option<String>,

    // Lyrics
    pub lyrics_enabled: bool,
    pub lyrics_scale: f32,
    pub lyrics_centered: bool,
    pub lyrics_offset_ms: i64,

    pub shield: ShieldSettings,
    /// Free mode: the last song and where it was playing from, resumed at Windows start-up.
    pub last_free: Option<(crate::free::FreeTrack, Option<String>)>,
    /// Spotify mode: the last song, where it was playing from and how far in, resumed at Windows start-up.
    pub last_spotify: Option<(String, Option<String>, u64)>,
    /// (playing, minimized) right now, to come back the same way after a crash.
    pub was: (bool, bool),
    /// Spotify mode: the volume of Rustify's own player, set again whenever it starts.
    pub spotify_volume: Option<u32>,
    /// Mini player: the tall card layout (big artwork) instead of the compact bar.
    pub mini_card: bool,
    /// Mini player stays above other windows.
    pub mini_pinned: bool,
    /// Spotify mode: play inside Rustify (Spotify's Web Playback SDK) instead of the Spotify app.
    pub in_app_playback: bool,
    /// ...with Spotify Soloist, once it's set up (off: Spotify's web player).
    pub soloist: bool,
    /// Soloist has the user's key, and has been signed in from a Spotify app.
    pub soloist_key: bool,
    pub soloist_paired: bool,
    /// The set-up guide was offered at start-up.
    pub soloist_offered: bool,
    /// See `soloist::QUALITIES`.
    pub soloist_quality: u8,
    pub soloist_normalize: bool,
    pub soloist_exclusive: bool,
    /// Free mode: also find and play songs on YouTube through the user's own yt-dlp (personal use).
    pub youtube_bridge: bool,
    /// Where yt-dlp is; empty = next to Rustify.exe or on PATH.
    pub ytdlp_path: String,
    /// Free mode: use Audius (off = only YouTube and your own files).
    pub audius: bool,
    /// yt-dlp uses this browser's YouTube sign-in ("" = none): private playlists, Liked Music.
    pub ytdlp_cookies: String,
    /// PC: hand YouTube songs to phones that know `phone_code`.
    pub phone_stream: bool,
    pub phone_code: String,
    /// Phone: the code of the PC that fetches YouTube songs, and its address if it can't be found.
    pub pc_code: String,
    pub pc_address: String,
    /// The latest year whose Rustify Rewind has been opened (hides the Home banner).
    pub rewind_seen: i32,
    /// Scrobbling (empty = not connected).
    pub listenbrainz_token: String,
    pub listenbrainz_user: String,
    pub lastfm_key: String,
    pub lastfm_secret: String,
    pub lastfm_session: String,
    pub lastfm_user: String,
    pub smart_playlists: Vec<crate::smart::SmartPlaylist>,
    /// Folders scanned for your own music files (Free mode).
    pub music_folders: Vec<String>,
    /// Sound (Free mode, YouTube bridge, your files).
    pub eq_on: bool,
    pub eq: [f32; 10],
    pub level_volume: bool,
    pub crossfade_secs: u32,
    pub karaoke: bool,
    pub visualizer: bool,
    /// Stream at lower quality to save data (YouTube bridge).
    pub data_saver: bool,
    /// Keep playing similar songs when the music runs out.
    pub endless: bool,
    pub smart_shuffle: bool,
    /// Space for songs already played (MB, 0 = don't keep them).
    pub keep_played_mb: u64,
    /// YouTube songs: look up the real album cover (Deezer) instead of the video's thumbnail.
    pub real_covers: bool,
    /// Japanese and Korean lyrics: show how each line is read.
    pub romanize: bool,
    /// Translate lyrics to this language ("" = off), with DeepL when there's a key.
    pub translate_to: String,
    pub deepl_key: String,
    /// Look for new versions of Rustify at start and every few hours.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            onboarding_done: false,
            mode: MusicMode::Spotify,
            free_volume: 70,
            discord_rpc: false,
            discord_app_id: String::new(),
            theme: ThemeId::Graphite,
            accent: AccentId::Ocean,
            custom_themes: Vec::new(),
            custom_theme: None,
            market: Default::default(),
            cover_theme: false,
            look_v2: false,
            density: Density::Comfortable,
            art_corners: ArtCorners::Soft,
            ui_scale: 1.0,
            animations: true,
            dynamic_colors: true,
            ambient_backdrop: true,
            show_now_playing_panel: true,
            sidebar_width: 280.0,
            side_panel_width: 340.0,
            library_view: LibraryView::Grid,
            library_sort: LibrarySort::Spotify,
            pinned: Vec::new(),
            track_sorts: Default::default(),
            recent_searches: Vec::new(),
            media_keys: true,
            seek_step_secs: 10,
            volume_step: 5,
            preferred_device: None,
            lyrics_enabled: true,
            lyrics_scale: 1.0,
            lyrics_centered: false,
            lyrics_offset_ms: 0,
            shield: ShieldSettings::default(),
            last_free: None,
            last_spotify: None,
            was: (false, false),
            spotify_volume: None,
            mini_card: false,
            mini_pinned: true,
            in_app_playback: true,
            soloist: true,
            soloist_key: false,
            soloist_paired: false,
            soloist_offered: false,
            soloist_quality: 5,
            soloist_normalize: true,
            soloist_exclusive: false,
            youtube_bridge: false,
            ytdlp_path: String::new(),
            audius: true,
            ytdlp_cookies: String::new(),
            phone_stream: false,
            phone_code: String::new(),
            pc_code: String::new(),
            pc_address: String::new(),
            rewind_seen: 0,
            listenbrainz_token: String::new(),
            listenbrainz_user: String::new(),
            lastfm_key: String::new(),
            lastfm_secret: String::new(),
            lastfm_session: String::new(),
            lastfm_user: String::new(),
            smart_playlists: Vec::new(),
            music_folders: Vec::new(),
            eq_on: false,
            eq: [0.0; 10],
            level_volume: true,
            crossfade_secs: 0,
            karaoke: false,
            visualizer: true,
            data_saver: false,
            endless: true,
            smart_shuffle: true,
            keep_played_mb: 1024,
            real_covers: true,
            romanize: true,
            translate_to: String::new(),
            deepl_key: String::new(),
            auto_update: true,
        }
    }
}

/// Android: the app's private folder, set once at start (phones have no config/cache dirs).
static BASE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_base_dir(dir: PathBuf) {
    let _ = BASE_DIR.set(dir);
}

/// Resolved and created once (the UI asks for these paths while drawing).
pub fn config_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = BASE_DIR.get().map(|b| b.join("config")).unwrap_or_else(|| dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Rustify"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

pub fn cache_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = BASE_DIR.get().map(|b| b.join("cache")).unwrap_or_else(|| dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("Rustify"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

/// Replace a file so that even the computer crashing or losing power leaves the old or the new one:
/// without the syncs, a file renamed just before comes back empty.
pub fn write_safely(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    // (Its own name for each copy of Rustify, so two can't write into the same one.)
    let tmp = path.with_added_extension(format!("{}.tmp", std::process::id()));
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut f = open.open(&tmp)?;
    std::io::Write::write_all(&mut f, bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    // The rename itself has to reach the disk too.
    #[cfg(unix)]
    let renamed = path.parent().map(std::fs::File::open);
    #[cfg(windows)]
    let renamed = Some(std::fs::OpenOptions::new().write(true).open(path));
    if let Some(Ok(f)) = renamed {
        let _ = f.sync_all();
    }
    Ok(())
}

impl Settings {
    fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    pub fn load() -> Self {
        match std::fs::read_to_string(Self::path()) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => {
                    // Known good: a copy that's really on the disk. (`save` runs too often to wait for it.)
                    let _ = write_safely(&Self::path().with_extension("json.bak"), text.as_bytes());
                    s.sanitized()
                }
                Err(_) => {
                    // Keep the unreadable file instead of overwriting it with defaults on the next save.
                    let _ = std::fs::copy(Self::path(), Self::path().with_extension("json.unreadable"));
                    Self::previous()
                }
            },
            Err(_) => Self::previous(),
        }
    }

    /// The settings as they were at the last start, for when the newest were lost or damaged in a crash.
    fn previous() -> Self {
        let text = std::fs::read_to_string(Self::path().with_extension("json.bak")).unwrap_or_default();
        serde_json::from_str::<Settings>(&text).map(Self::sanitized).unwrap_or_default()
    }

    fn sanitized(mut self) -> Self {
        // 1.0.2 changed the default look; move people still on the old default (Ember + Ember) to it once.
        if !self.look_v2 {
            if self.theme == ThemeId::Ember && self.accent == AccentId::Ember {
                self.theme = ThemeId::Graphite;
                self.accent = AccentId::Ocean;
            }
            self.look_v2 = true;
        }
        self.ui_scale = self.ui_scale.clamp(0.75, 1.6);
        self.lyrics_scale = self.lyrics_scale.clamp(0.7, 1.8);
        self.sidebar_width = self.sidebar_width.clamp(220.0, 420.0);
        self.side_panel_width = self.side_panel_width.clamp(300.0, 640.0);
        self.seek_step_secs = self.seek_step_secs.clamp(5, 60);
        self.volume_step = self.volume_step.clamp(1, 20);
        self.recent_searches.truncate(12);
        self
    }

    /// Writes atomically (temp file + rename) so a crash never leaves a half-written file.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn push_recent_search(&mut self, q: &str) {
        let q = q.trim();
        if q.is_empty() {
            return;
        }
        self.recent_searches.retain(|s| !s.eq_ignore_ascii_case(q));
        self.recent_searches.insert(0, q.to_string());
        self.recent_searches.truncate(12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_partial_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"client_id":"abc","ui_scale":9.0}"#).unwrap();
        let s = s.sanitized();
        assert_eq!(s.client_id, "abc");
        assert_eq!(s.ui_scale, 1.6);
        assert!(s.shield.strict);
    }

    #[test]
    fn recent_searches_dedupe_and_cap() {
        let mut s = Settings::default();
        for i in 0..20 {
            s.push_recent_search(&format!("q{i}"));
        }
        s.push_recent_search("Q5");
        assert_eq!(s.recent_searches.len(), 12);
        assert_eq!(s.recent_searches[0], "Q5");
        assert_eq!(s.recent_searches.iter().filter(|q| q.eq_ignore_ascii_case("q5")).count(), 1);
    }
}
