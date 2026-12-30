//! Application state, navigation, actions and the per-frame loop.

use crate::api::*;
use crate::auth;
use crate::config::*;
use crate::data::*;
use crate::free::{self, FreeLibrary, FreeTrack};
use crate::local::{LocalPlayer, Repeat};
use crate::lyrics::{self, Lyrics};
use crate::net::{self, Shield};
use crate::player::*;
use crate::theme::{self, Palette};
use crate::ui;
use eframe::egui::{self, Color32, Key, Modifiers};
use poll_promise::Promise;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Route {
    Home,
    Search,
    Library,
    Liked,
    Playlist(String),
    Album(String),
    Artist(String),
    Show(String),
    Top,
    Stats,
    Smart(String),
    Market,
    Shield,
    Settings,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    NowPlaying,
    Lyrics,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    None,
    NowPlaying,
    Lyrics,
    Queue,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibTab {
    Playlists,
    Albums,
    Artists,
    Podcasts,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchFilter {
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
    Podcasts,
}

impl SearchFilter {
    pub const ALL: [SearchFilter; 6] = [
        SearchFilter::All,
        SearchFilter::Songs,
        SearchFilter::Artists,
        SearchFilter::Albums,
        SearchFilter::Playlists,
        SearchFilter::Podcasts,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SearchFilter::All => "All",
            SearchFilter::Songs => "Songs",
            SearchFilter::Artists => "Artists",
            SearchFilter::Albums => "Albums",
            SearchFilter::Playlists => "Playlists",
            SearchFilter::Podcasts => "Podcasts",
        }
    }
    pub fn types(self) -> &'static str {
        match self {
            SearchFilter::All => "track,artist,album,playlist,show",
            SearchFilter::Songs => "track",
            SearchFilter::Artists => "artist",
            SearchFilter::Albums => "album",
            SearchFilter::Playlists => "playlist",
            SearchFilter::Podcasts => "show,episode",
        }
    }
}

pub enum Modal {
    CreatePlaylist { name: String, description: String, public: bool, add: Vec<String>, busy: Option<Load<Playlist>> },
    EditPlaylist { id: String, name: String, description: String, public: bool, busy: Option<Load<()>> },
    AddToPlaylist { uris: Vec<String>, filter: String },
    ConfirmRemove { uri: String, name: String, busy: Option<Load<()>> },
    Devices,
    Palette { query: String, selected: usize },
    SleepTimer,
    Shortcuts,
    Import { text: String, job: Option<ImportJob>, source: Option<ImportSource>, name: Option<String> },
    PremiumPrompt,
    /// Signed in before in-app playback: one reconnect grants Spotify's playback permission.
    InAppReconnect,
    /// Setting up Spotify Soloist, step by step.
    Soloist { key: String },
    Smart { draft: crate::smart::SmartPlaylist, new: bool },
    /// A new version of Rustify: what's in it, and installing it.
    Update,
    /// Checking (and repairing) everything music needs.
    FixIt,
    Report { text: String, crashed: bool },
    Backups { list: Vec<crate::backup::Backup>, sure: Option<usize> },
    Translate,
    /// A lyric card: the lines to pick from, the first one and how many.
    Card { all: Vec<String>, first: usize, count: usize, square: bool, drawn: Option<DrawnCard> },
    /// Marketplace: loop, bookmarks, note and more for the song playing.
    SongTools { uri: String, note: String },
    /// A sentence turned into a playlist.
    Phrase { text: String, job: Option<PhraseJob> },
    Notices,
    /// Editing a theme: which one, and what it was before (None: it's new).
    Theme { index: usize, before: Option<crate::config::CustomTheme>, back_to: Option<usize>, code: String },
}

/// How Spotify plays inside Rustify.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    None,
    /// Spotify Soloist.
    Soloist,
    /// Spotify's Web Playback SDK in the Edge engine of Windows.
    Web,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoloJob {
    Install,
    Key,
}

/// The songs (Free mode: with what plays them) and the words no song was found for.
pub type PhraseSongs = (Vec<(Track, Option<FreeTrack>)>, Vec<String>);

pub struct PhraseJob {
    pub done: Arc<std::sync::atomic::AtomicUsize>,
    pub words: usize,
    pub job: Promise<Result<PhraseSongs, String>>,
}

/// What the marketplace keeps while running.
#[derive(Default)]
pub struct MarketRun {
    /// The song the skip rules last looked at, and songs picked by hand (which always play).
    seen: String,
    picked: std::collections::VecDeque<String>,
    picking: Option<Instant>,
    skipped: u32,
    tasted: bool,
    cuts: Option<Promise<Result<Vec<(u64, u64)>, String>>>,
    cut: Vec<u64>,
    /// Loop a part: its start and end.
    pub loop_a: Option<u64>,
    pub loop_b: Option<u64>,
    pub wiki: Option<(String, Promise<Result<Option<crate::market::Wiki>, String>>)>,
    pub tab: usize,
    pub set: usize,
    pub link: String,
    pub adding: Option<Promise<Result<crate::market::ThemeSet, String>>>,
    pub added: Vec<crate::market::ThemeSet>,
    pub found: Option<Promise<Result<Vec<crate::market::ThemeSet>, String>>>,
    /// The dancing cat: how high it is, and the loudness it compares the beat with.
    pub hop: f32,
    pub hop_v: f32,
    pub loud: f32,
    /// The chasing cat: where, how far it has run, and since when it rests.
    pub cat: Option<(egui::Pos2, f32, f64)>,
    /// The player bar the dancing cat stands on.
    pub perch: Option<egui::Rect>,
    /// How far the record has turned.
    pub turn: f32,
}

/// The card shown in the dialog: what it's of, the picture, and it on screen.
pub struct DrawnCard {
    pub card: crate::card::Card,
    pub job: Promise<Arc<egui::ColorImage>>,
    pub shown: Option<egui::TextureHandle>,
    /// `shown` is still an earlier picture.
    pub stale: bool,
}

impl Modal {
    /// The import dialog, starting at "choose the app".
    pub fn import() -> Modal {
        Modal::Import { text: String::new(), job: None, source: None, name: None }
    }
}

/// Where a playlist is being imported from (picked in the import dialog).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImportSource {
    Spotify,
    AppleMusic,
    YouTubeMusic,
    SoundCloud,
    Deezer,
    Audius,
    AmazonMusic,
    List,
}

impl ImportSource {
    pub const ALL: [ImportSource; 8] = [
        ImportSource::Spotify,
        ImportSource::AppleMusic,
        ImportSource::YouTubeMusic,
        ImportSource::SoundCloud,
        ImportSource::Deezer,
        ImportSource::Audius,
        ImportSource::AmazonMusic,
        ImportSource::List,
    ];
    pub fn name(self) -> &'static str {
        match self {
            ImportSource::Spotify => "Spotify",
            ImportSource::AppleMusic => "Apple Music",
            ImportSource::YouTubeMusic => "YouTube Music",
            ImportSource::SoundCloud => "SoundCloud",
            ImportSource::Deezer => "Deezer",
            ImportSource::Audius => "Audius",
            ImportSource::AmazonMusic => "Amazon Music",
            ImportSource::List => "Song list / CSV",
        }
    }
    pub fn glyph(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            ImportSource::Spotify => i::SPOTIFY_LOGO,
            ImportSource::AppleMusic => i::APPLE_LOGO,
            ImportSource::YouTubeMusic => i::YOUTUBE_LOGO,
            ImportSource::SoundCloud => i::SOUNDCLOUD_LOGO,
            ImportSource::Deezer => i::WAVEFORM,
            ImportSource::Audius => i::MUSIC_NOTES,
            ImportSource::AmazonMusic => i::AMAZON_LOGO,
            ImportSource::List => i::FILE_CSV,
        }
    }
    /// Each service's brand colour (shown only to say which service a tile is).
    pub fn color(self) -> Color32 {
        match self {
            ImportSource::Spotify => Color32::from_rgb(30, 215, 96),
            ImportSource::AppleMusic => Color32::from_rgb(250, 36, 60),
            ImportSource::YouTubeMusic => Color32::from_rgb(255, 0, 0),
            ImportSource::SoundCloud => Color32::from_rgb(255, 85, 0),
            ImportSource::Deezer => Color32::from_rgb(162, 56, 255),
            ImportSource::Audius => Color32::from_rgb(204, 15, 224),
            ImportSource::AmazonMusic => Color32::from_rgb(37, 209, 218),
            ImportSource::List => Color32::from_rgb(160, 160, 170),
        }
    }
}

pub enum ImportOutcome {
    /// Free mode: a new local playlist.
    Local(free::Imported),
    /// Spotify mode: a new playlist in the user's Spotify account.
    Spotify { playlist: Playlist, added: usize, missing: Vec<String> },
}

pub struct ImportJob {
    pub progress: Arc<free::Progress>,
    pub promise: Promise<Result<ImportOutcome, String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: Instant,
}

#[derive(Clone)]
pub enum Action {
    Nav(Route),
    Back,
    Forward,
    Play(PlayRequest),
    TogglePlay,
    Next,
    Prev,
    /// Jump to a song in the queue: its place in "Next up".
    JumpTo(usize, Box<Track>),
    SeekTo(u64),
    SeekBy(i64),
    VolumeBy(i32),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    Transfer(String),
    AddToQueue(String, String),
    SetSaved { uris: Vec<String>, save: bool, label: String, track: Option<Box<Track>> },
    AddToPlaylist { playlist_id: String, playlist_name: String, uris: Vec<String> },
    RemoveFromPlaylist { playlist_id: String, uris: Vec<String>, snapshot: String },
    CopyLink(String),
    CopyText(String, String),
    OpenExternal(String),
    TogglePin(String),
    Refresh,
    SetOverlay(Overlay),
    ToggleSide(Side),
    OpenModal(fn() -> Modal),
    EditPlaylist(String),
    NewPlaylistWith(Vec<String>),
    AddToPlaylistPicker(Vec<String>),
    ConfirmRemove(String, String),
    Mini(bool),
    /// Mini player: switch between the bar and card layouts.
    MiniLayout,
    /// Mini player: keep above other windows, or not.
    MiniPin,
    /// A queue of songs like this one, from the same and related artists.
    StartRadio(Box<Track>),
    /// Run Spotify sign-in again (e.g. to grant a new permission), staying signed in meanwhile.
    Reconnect,
    Fullscreen,
    SignOut,
    FixIt,
    CheckForUpdate,
    Report,
}

pub struct SignIn {
    pub cancel: Arc<AtomicBool>,
    pub url: String,
    pub browser_failed: Arc<AtomicBool>,
    pub promise: Promise<Result<auth::Token, String>>,
}

pub struct App {
    pub s: Settings,
    pub dirty: bool,
    last_save: Instant,
    pub pal: Palette,
    applied: Option<(Palette, f32, bool)>,
    /// The chosen theme without any cover colours, and how far the cover's have taken over (0..1).
    base_pal: Palette,
    cover_k: f32,
    pub update: crate::update::State,
    update_checked: Option<Instant>,
    relaunch: bool,
    pub fixit: Option<crate::doctor::Run>,
    /// Similar songs being fetched because the music is about to run out, and the song that was for.
    endless_job: Option<Promise<Result<Vec<FreeTrack>, String>>>,
    endless_for: String,
    /// The playing song's lyrics in Latin letters, and translated ("uri|language").
    pub romaji: Option<(String, Promise<Vec<String>>)>,
    pub translation: Option<(String, Promise<Result<Vec<String>, String>>)>,
    pub shield: Arc<Shield>,
    pub sp: Option<Arc<Spotify>>,
    pub store: Store,
    pub player: Player,
    pub route: Route,
    back: Vec<Route>,
    fwd: Vec<Route>,
    pub route_at: Instant,
    pub overlay: Overlay,
    pub side: Side,
    pub modal: Option<Modal>,
    pub toasts: Vec<Toast>,
    pub actions: Vec<Action>,
    pub lyrics: Option<(String, Promise<Result<Lyrics, String>>)>,
    pub lyrics_wanted: bool,
    pub colors: HashMap<String, Promise<Option<[u8; 3]>>>,
    pub tint: Color32,
    pub search_query: String,
    pub search_live: String,
    pub search_edited: Instant,
    pub search_filter: SearchFilter,
    pub focus_search: bool,
    pub library_tab: LibTab,
    pub library_filter: String,
    pub top_range: TimeRange,
    pub collection_filter: String,
    pub discography_tab: u8,
    pub sign_in: Option<SignIn>,
    pub auth_error: Option<String>,
    pub client_id_input: String,
    pub onboarding_step: u8,
    pub mini: bool,
    pre_mini_size: Option<egui::Vec2>,
    pub fullscreen: bool,
    pub start: Instant,
    /// A continuous ambient animation is on screen (capped at ~30 fps).
    pub wants_anim: bool,
    /// A short transition is running (full frame rate).
    pub wants_fast: bool,
    /// Slow ambient motion (drifting backdrops, the lyrics card): ~15 fps, only while focused.
    pub wants_ambient: bool,
    /// Check artwork memory at the next frame (set on page changes).
    trim_images: bool,
    trimmed_at: Instant,
    /// In-app Spotify playback (Web Playback SDK in a hidden WebView2).
    pub web_state: crate::webplayer::WebState,
    /// The in-app player's progress lines (newest last), shown in Settings.
    pub web_log: Vec<String>,
    /// Which of the two in-app players is in use.
    pub engine: Engine,
    solo: Option<crate::soloist::Soloist>,
    /// What Soloist runs with; it restarts when they change.
    solo_options: Option<crate::soloist::Options>,
    solo_device: Option<Load<Option<String>>>,
    /// Soloist failed: use the web player (where there is one) until the user tries again.
    pub solo_down: bool,
    pub solo_logged_in: bool,
    pub solo_quality: String,
    /// A step of the set-up running in the background.
    pub solo_job: Option<(SoloJob, Promise<Result<(), String>>)>,
    pub solo_got: Arc<std::sync::atomic::AtomicU64>,
    pub solo_error: String,
    /// It lost its connection to Spotify in the middle of a song.
    web_dropped: bool,
    solo_restarted: bool,
    /// Listening history (this PC only), for Stats and Rustify Rewind.
    pub history: crate::history::History,
    /// The play being listened to now: what it is, and when time was last added.
    /// (the play, when time was last added, the song's length)
    listening: Option<(crate::history::Play, Instant, u64)>,
    scrobbler: crate::scrobble::Scrobbler,
    /// Connecting a scrobbling service: ListenBrainz token check, Last.fm token / session.
    pub lb_check: Option<Promise<Result<String, String>>>,
    pub lfm_step: Option<(bool, Promise<Result<(String, String), String>>)>,
    pub lfm_token: Option<String>,
    /// Song radio being put together: (seed title, uris, free tracks to register).
    radio_job: Option<Promise<Result<(String, Vec<String>, Vec<FreeTrack>), String>>>,
    /// Your own music files (Free mode), and a scan in progress.
    pub local_files: Vec<FreeTrack>,
    viz: Vec<f32>,
    pub local_scan: Option<Promise<Vec<FreeTrack>>>,
    /// Saving songs for offline: (done, total, job).
    pub offline_job: Option<(Arc<std::sync::atomic::AtomicUsize>, usize, Promise<usize>)>,
    history_sync: Option<Promise<ApiResult<crate::api::Page<crate::api::PlayHistory>>>>,
    history_synced_at: Option<Instant>,
    pub stats_range: usize,
    pub stats_cache: Option<((i64, i64), usize, crate::history::Summary)>,
    pub rewind: Option<crate::ui::stats::RewindView>,
    /// Windows' own media controls (volume popup, lock screen).
    system_media: Option<crate::system_media::SystemMedia>,
    taskbar: Option<crate::taskbar::Taskbar>,
    /// The yt-dlp the YouTube bridge uses, when it's on and found.
    pub ytdlp_found: Option<std::path::PathBuf>,
    /// yt-dlp being downloaded or updated; true when the user asked for it (then say how it went).
    pub ytdlp_setup: Option<(bool, poll_promise::Promise<Result<(), String>>)>,
    /// PC: why streaming to the phone couldn't start.
    pub phone_stream_error: Option<String>,
    /// Phone: the last look for the linked PC (its name, or what's wrong).
    pub pc_check: Option<poll_promise::Promise<Result<String, String>>>,
    web_started: Instant,
    web_idle: Option<Instant>,
    web_token: Option<Promise<ApiResult<String>>>,
    #[cfg(windows)]
    webplayer: Option<crate::webplayer::WebPlayer>,
    pub shield_input: String,
    last_lib_sync: Instant,
    #[cfg(not(target_os = "android"))]
    hotkeys: Option<global_hotkey::GlobalHotKeyManager>,
    #[cfg(target_os = "android")]
    hotkeys: Option<()>,
    /// Android: whether the phone's keyboard is up.
    keyboard_up: bool,
    /// Phone: space covered by the status bar (top) and the navigation bar or keyboard (bottom), in points.
    pub insets: (f32, f32),
    insets_at: Instant,
    /// Phone: the text field last typed in, a paste waiting for it, and when typing stopped.
    last_focus: Option<egui::Id>,
    paste_pending: Option<String>,
    typing_off_since: Option<Instant>,
    /// Window, sidebar and side panel widths last frame, to tell a drag from a squeeze.
    pub last_widths: [f32; 3],
    scroll_to_focus: bool,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    hotkey_ids: Vec<(u32, Action)>,
    pub hotkey_error: Option<String>,
    pub art_seen: HashMap<String, Instant>,
    last_art_gc: Instant,
    pub cache_size: Option<Promise<u64>>,
    pub played_size: Option<Promise<(usize, u64)>>,
    pub pending_saves: Vec<PendingSave>,
    pub pending_edits: Vec<PendingEdit>,
    /// Header tint requested by the current page (set during render, shown eased).
    pub page_tint: Option<Color32>,
    pub page_tint_shown: Color32,
    /// The page's header wash this frame: (top y, height, top colour, bottom colour).
    pub wash: (f32, f32, Color32, Color32),
    /// Open the playlist editor once that playlist has loaded.
    pub pending_edit_open: Option<String>,
    /// Text in the volume number box while the user is typing.
    pub volume_input: Option<String>,
    /// Main colours of each cover (for the full-screen backdrop), computed off-thread.
    pub palettes: HashMap<String, Promise<Vec<[u8; 3]>>>,
    /// Lyrics background: (cover url, blurred cover being made).
    cover_bg_job: Option<(String, Promise<Option<(usize, Vec<u8>)>>)>,
    /// Lyrics background shown now, and the one it fades from (with when the fade began).
    pub cover_bg: Option<(String, egui::TextureHandle)>,
    pub cover_bg_prev: Option<(egui::TextureHandle, f64)>,
    /// Backdrop colours currently shown, eased toward the playing cover's palette.
    pub backdrop: Vec<Color32>,
    /// Full-screen view: hide the lyrics column and show only the cover.
    pub overlay_hide_lyrics: bool,
    size_checked: bool,
    /// Phone layout: Android, or a window too narrow for the desktop one.
    pub phone: bool,
    /// Started with Windows (--minimized).
    start_minimized: bool,
    minimize_sent: bool,
    launched: Instant,
    minimized_at: Option<Instant>,
    was_focused: bool,
    memory_trimmed: bool,
    /// The player engine's memory mode, as last set (low only while paused).
    #[cfg_attr(not(windows), allow(dead_code))]
    web_low_memory: Option<bool>,
    /// Started with Windows: play the last song once the player is ready.
    resume_pending: bool,
    /// After a start-up resume: (when it was last tried, attempts). Retried until the song really
    /// plays, because right after Windows signs in the network or the player may not be ready.
    resume_watch: Option<(Instant, u8)>,
    /// Phase of the moving artwork backdrop (advances only while playing).
    pub drift: f32,
    /// Start the next page at the top (pages otherwise remember where they were scrolled).
    pub scroll_to_top: bool,
    /// "Start with Windows" state, read once (asking the registry means starting a process).
    pub startup_enabled: Option<bool>,
    pub mini_at: Instant,
    // Free mode
    pub local: LocalPlayer,
    pub market: MarketRun,
    pub free_lib: FreeLibrary,
    /// Every free track the UI has seen, by URI (so lists of `Track`s can be played).
    pub free_tracks: HashMap<String, FreeTrack>,
    pub free_results: HashMap<String, Promise<Result<Vec<FreeTrack>, String>>>,
    pub free_trending: Option<Promise<Result<Vec<FreeTrack>, String>>>,
    pub premium_prompted: bool,
    discord: Option<(String, std::sync::mpsc::Sender<crate::discord::Msg>)>,
    discord_key: Option<(String, bool, i64)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut s = Settings::load();
        let token = auth::restore_token();
        // The settings were lost but the sign-in wasn't: it knows which Spotify app it belongs to.
        if let Some(t) = token.as_ref().filter(|t| auth::valid_client_id(&t.client_id) && !auth::valid_client_id(&s.client_id)) {
            s.client_id = t.client_id.clone();
            s.onboarding_done = true;
        }
        let arg = |name: &str| std::env::args().any(|a| a == name);
        // Back after a crash: the same way it was.
        let recovered = arg(crate::crash::RECOVERED);
        let start_minimized = if recovered { s.was.1 } else { arg("--minimized") };
        let resume_pending = if recovered { s.was.0 && !arg(crate::crash::SAFE) } else { arg("--minimized") };
        let shield = Shield::new(s.shield.clone(), s.lyrics_enabled);
        let scrobble_shield = shield.clone();
        theme::install_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        cc.egui_ctx.add_bytes_loader(Arc::new(net::ArtLoader::new(shield.clone())));
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let pal = Palette::of(&s);
        let crash = crate::report::take_crash();
        let mut app = Self {
            client_id_input: s.client_id.clone(),
            onboarding_step: if s.onboarding_done { 2 } else { 0 },
            dirty: false,
            last_save: Instant::now(),
            pal,
            applied: None,
            base_pal: pal,
            cover_k: 0.0,
            update: crate::update::State::Idle,
            update_checked: None,
            relaunch: false,
            fixit: None,
            endless_job: None,
            endless_for: String::new(),
            romaji: None,
            translation: None,
            shield,
            sp: None,
            store: Store::default(),
            player: Player::default(),
            route: Route::Home,
            back: Vec::new(),
            fwd: Vec::new(),
            route_at: Instant::now(),
            overlay: Overlay::None,
            side: if s.show_now_playing_panel { Side::NowPlaying } else { Side::None },
            modal: None,
            toasts: Vec::new(),
            actions: Vec::new(),
            lyrics: None,
            lyrics_wanted: false,
            colors: HashMap::new(),
            tint: pal.accent2,
            search_query: String::new(),
            search_live: String::new(),
            search_edited: Instant::now(),
            search_filter: SearchFilter::All,
            focus_search: false,
            library_tab: LibTab::Playlists,
            library_filter: String::new(),
            top_range: TimeRange::Short,
            collection_filter: String::new(),
            discography_tab: 0,
            sign_in: None,
            auth_error: None,
            mini: false,
            pre_mini_size: None,
            fullscreen: false,
            start: Instant::now(),
            wants_anim: false,
            wants_fast: false,
            wants_ambient: false,
            trim_images: false,
            trimmed_at: Instant::now(),
            web_state: crate::webplayer::WebState::Off,
            web_log: Vec::new(),
            web_dropped: false,
            solo_restarted: false,
            engine: Engine::None,
            solo: None,
            solo_options: None,
            solo_device: None,
            solo_down: false,
            solo_logged_in: false,
            solo_quality: String::new(),
            solo_job: None,
            solo_got: Default::default(),
            solo_error: String::new(),
            ytdlp_found: None,
            ytdlp_setup: None,
            phone_stream_error: None,
            pc_check: None,
            history: crate::history::History::load(),
            listening: None,
            scrobbler: crate::scrobble::Scrobbler::start(scrobble_shield),
            lb_check: None,
            lfm_step: None,
            lfm_token: None,
            radio_job: None,
            local_files: Vec::new(),
            viz: Vec::new(),
            local_scan: None,
            offline_job: None,
            history_sync: None,
            history_synced_at: None,
            stats_range: 2,
            stats_cache: None,
            rewind: None,
            system_media: None,
            taskbar: None,
            web_started: Instant::now(),
            web_idle: None,
            web_token: None,
            #[cfg(windows)]
            webplayer: None,
            shield_input: String::new(),
            last_lib_sync: Instant::now(),
            hotkeys: None,
            keyboard_up: false,
            insets: (0.0, 0.0),
            insets_at: Instant::now(),
            last_focus: None,
            paste_pending: None,
            typing_off_since: None,
            last_widths: [0.0; 3],
            scroll_to_focus: false,
            hotkey_ids: Vec::new(),
            hotkey_error: None,
            art_seen: HashMap::new(),
            last_art_gc: Instant::now(),
            cache_size: None,
            played_size: None,
            pending_saves: Vec::new(),
            pending_edits: Vec::new(),
            page_tint: None,
            wash: (0.0, 1.0, Color32::BLACK, Color32::BLACK),
            page_tint_shown: pal.bg,
            pending_edit_open: None,
            volume_input: None,
            palettes: HashMap::new(),
            cover_bg_job: None,
            cover_bg: None,
            cover_bg_prev: None,
            backdrop: Vec::new(),
            overlay_hide_lyrics: false,
            size_checked: false,
            phone: cfg!(target_os = "android"),
            start_minimized,
            minimize_sent: false,
            launched: Instant::now(),
            minimized_at: None,
            was_focused: true,
            memory_trimmed: false,
            web_low_memory: None,
            resume_pending,
            resume_watch: None,
            drift: 0.0,
            scroll_to_top: false,
            startup_enabled: None,
            mini_at: Instant::now(),
            local: LocalPlayer::new(70),
            market: MarketRun::default(),
            free_lib: FreeLibrary::load(),
            free_tracks: HashMap::new(),
            free_results: HashMap::new(),
            free_trending: None,
            premium_prompted: false,
            discord: None,
            discord_key: None,
            s,
        };
        app.player.preferred_device = app.s.preferred_device.clone();
        app.local.set_volume(app.s.free_volume);
        app.market_changed();
        let lib: Vec<FreeTrack> = app.free_lib.liked.iter().chain(app.free_lib.playlists.iter().flat_map(|p| p.tracks.iter())).cloned().collect();
        app.register_free(&lib);
        // Restore a saved session; the access token is refreshed lazily on first use.
        if auth::valid_client_id(&app.s.client_id)
            && let Some(token) = token {
                app.start_session(&cc.egui_ctx, token);
            }
        app.setup_hotkeys(&cc.egui_ctx);
        app.apply_youtube_bridge();
        if crate::ytdlp::update_due() {
            app.set_up_ytdlp(&cc.egui_ctx, false);
        }
        app.system_media = crate::system_media::SystemMedia::new(cc, &cc.egui_ctx);
        crate::player::set_wake(&cc.egui_ctx);
        app.taskbar = crate::taskbar::Taskbar::new(cc, &cc.egui_ctx);
        app.rescan_local(&cc.egui_ctx);
        app.apply_sound();
        crate::free::set_keep_played(app.s.keep_played_mb);
        if recovered {
            app.toast("Rustify ran into a problem and restarted itself. You can see why in Settings: “Something not working?” → Report.", ToastKind::Info);
        } else if crash.is_some() {
            app.modal = Some(Modal::Report { text: app.report_text(), crashed: true });
        }
        app
    }

    // ---------------------------------------------------------------------------------------
    // Session

    pub fn start_session(&mut self, ctx: &egui::Context, token: auth::Token) {
        let sp = Spotify::new(self.s.client_id.clone(), self.shield.clone(), token);
        self.store = Store::default();
        self.player = Player::default();
        self.player.preferred_device = self.s.preferred_device.clone();
        self.auth_error = None;
        let sp2 = sp.clone();
        self.store.me = Some(spawn(ctx, move || sp2.me()));
        let ms = Duration::from_millis;
        self.store.playlists = Some(Pager::start_delayed(&sp, ctx, "/me/playlists?limit=50".into(), None, ms(150)));
        self.store.liked = Some(Pager::start_delayed(&sp, ctx, "/me/tracks?limit=50".into(), None, ms(500)));
        self.store.albums = Some(Pager::start_delayed(&sp, ctx, "/me/albums?limit=50".into(), None, ms(900)));
        self.store.artists = Some(Pager::start_delayed(&sp, ctx, "/me/following?type=artist&limit=50".into(), Some("artists"), ms(1300)));
        self.store.shows = Some(Pager::start_delayed(&sp, ctx, "/me/shows?limit=50".into(), None, ms(1700)));
        // A new session (e.g. after reconnecting) restarts the in-app player with the new token.
        self.stop_webplayer();
        self.sp = Some(sp);
    }

    pub fn begin_sign_in(&mut self, ctx: &egui::Context) {
        let id = self.client_id_input.trim().to_string();
        if !auth::valid_client_id(&id) {
            self.auth_error = Some("That doesn't look like a Spotify Client ID (32 letters and numbers).".into());
            return;
        }
        if self.s.client_id != id {
            self.s.client_id = id.clone();
            self.dirty = true;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let browser_failed = Arc::new(AtomicBool::new(false));
        let req = auth::prepare(&id);
        let url = req.url.clone();
        let (c2, b2, shield) = (cancel.clone(), browser_failed.clone(), self.shield.clone());
        self.auth_error = None;
        self.sign_in = Some(SignIn {
            cancel,
            url,
            browser_failed,
            promise: spawn(ctx, move || auth::sign_in(req, &id, &shield, c2, b2)),
        });
    }

    pub fn sign_out(&mut self, reason: Option<String>) {
        auth::clear_token();
        self.stop_webplayer();
        self.sp = None;
        self.store = Store::default();
        self.player = Player::default();
        self.lyrics = None;
        self.overlay = Overlay::None;
        self.modal = None;
        self.route = Route::Home;
        self.back.clear();
        self.fwd.clear();
        self.onboarding_step = 2;
        self.auth_error = reason;
    }

    /// Build a radio queue in the background: the seed's artist, artists you play alongside
    /// them, and (Spotify) your liked songs by those artists, interleaved.
    fn start_radio(&mut self, ctx: &egui::Context, seed: Track) {
        let artist = seed.artists.first().map(|a| a.name.clone()).unwrap_or_default();
        if artist.is_empty() {
            self.toast("This song has no artist to build a radio from.", ToastKind::Info);
            return;
        }
        let mut artists = vec![artist.clone()];
        artists.extend(crate::smart::co_listened(&self.history.plays, &artist, 3));
        let (title, seed_uri) = (seed.name.clone(), seed.uri.clone());
        self.toast(format!("Starting radio from “{title}”…"), ToastKind::Info);
        if self.free_mode() {
            let shield = self.shield.clone();
            self.radio_job = Some(spawn(ctx, move || {
                let tracks = free_radio(&shield, &artists, &seed_uri);
                if tracks.is_empty() {
                    return Err("Couldn't find songs for this radio.".into());
                }
                let uris = std::iter::once(seed_uri.clone()).chain(tracks.iter().map(|t| t.uri())).collect();
                Ok((title, uris, tracks))
            }));
            return;
        }
        let Some(sp) = self.sp.clone() else { return };
        let keys: Vec<String> = artists.iter().map(|a| a.to_lowercase()).collect();
        let liked: Vec<String> = crate::ui::smart::pool(self, crate::smart::Pool::Liked)
            .into_iter()
            .filter(|c| keys.iter().any(|k| c.artist.to_lowercase().contains(k)))
            .map(|c| c.uri)
            .collect();
        self.radio_job = Some(spawn(ctx, move || {
            let mut lists = spotify_radio(&sp, &artists).map_err(|e| e.to_string())?;
            lists.push(liked);
            let uris: Vec<String> = std::iter::once(seed_uri.clone()).chain(crate::smart::interleave(lists, |u| u.clone(), &seed_uri, 50)).collect();
            if uris.len() < 2 {
                return Err("Couldn't find songs for this radio.".into());
            }
            Ok((title, uris, Vec::new()))
        }));
    }

    /// Hand the Sound settings to the audio engine.
    pub fn apply_sound(&mut self) {
        self.local.fx.set(crate::dsp::FxSettings { eq_on: self.s.eq_on, eq: self.s.eq, karaoke: self.s.karaoke });
        self.local.level = self.s.level_volume;
        self.local.crossfade = self.s.crossfade_secs;
        self.local.smart_shuffle = self.s.smart_shuffle;
        crate::free::set_data_saver(self.s.data_saver);
        crate::free::set_real_covers(self.s.real_covers);
    }

    // ---------------------------------------------------------------------------------------
    // Keeping going when the music runs out

    fn tick_endless(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.endless_job.as_ref().and_then(|p| p.ready()).cloned() {
            self.endless_job = None;
            match r {
                Ok(tracks) if self.free_mode() && self.local.current().is_some_and(|t| t.uri() == self.endless_for) => {
                    let had: HashSet<(String, String)> = self.local.titles().collect();
                    // Not hour-long mixes, nor ten-second clips.
                    let songs: Vec<FreeTrack> = tracks.into_iter().filter(|t| !t.preview && (t.duration_ms == 0 || (30_000..=720_000).contains(&t.duration_ms))).collect();
                    let is_new = |t: &&FreeTrack| !self.local.has(&t.uri()) && !had.contains(&(t.title.to_lowercase(), t.artist.to_lowercase()));
                    let mut fresh: Vec<FreeTrack> = songs.iter().filter(is_new).take(20).cloned().collect();
                    if fresh.is_empty() {
                        // Everything like this has been played: go round again, the latest songs last.
                        let latest = self.local.just_played(if songs.len() > 8 { 5 } else { 1 });
                        fresh = songs.into_iter().filter(|t| !latest.contains(&t.uri())).take(20).collect();
                    }
                    self.register_free(&fresh);
                    // The song may have ended while these were being found.
                    let ended = self.local.extend(fresh);
                    if ended {
                        let shield = self.shield.clone();
                        self.local.next(ctx, &shield, false);
                    }
                }
                Ok(_) => {}
                Err(e) => crate::report::log(format!("Similar songs: {e}")),
            }
        }
        let Some(t) = self.player.item().filter(|t| self.s.endless && !t.is_episode() && t.uri != self.endless_for) else { return };
        if self.endless_job.is_some() || !self.player.is_playing() || self.player.state.as_ref().is_some_and(|s| s.repeat_state != "off") {
            return;
        }
        let artist = t.artists.first().map(|a| a.name.clone()).unwrap_or_default();
        let uri = t.uri.clone();
        let left = self.player.duration_ms().saturating_sub(self.player.progress_ms());
        if artist.is_empty() {
            return;
        }
        let artists: Vec<String> = std::iter::once(artist.clone()).chain(crate::smart::co_listened(&self.history.plays, &artist, 3)).collect();
        if self.free_mode() {
            // (A few seconds in, so skipping through songs doesn't start a search for each.)
            if self.local.remaining() == 0 && self.player.progress_ms() > 5_000 && !self.local.is_loading() {
                let shield = self.shield.clone();
                self.endless_for = uri.clone();
                self.endless_job = Some(spawn(ctx, move || Ok(free_radio(&shield, &artists, &uri))));
            }
        } else if let Some(sp) = self.sp.clone().filter(|_| (1..25_000).contains(&left)) {
            self.endless_for = uri.clone();
            self.endless_job = Some(spawn(ctx, move || {
                // Spotify repeats the current song in its queue when nothing else is left.
                if sp.queue().map_err(|e| e.to_string())?.queue.iter().any(|t| t.uri != uri) {
                    return Ok(Vec::new());
                }
                let lists = spotify_radio(&sp, &artists).map_err(|e| e.to_string())?;
                for u in crate::smart::interleave(lists, |u| u.clone(), &uri, 8) {
                    sp.add_to_queue(&u).map_err(|e| e.to_string())?;
                }
                Ok(Vec::new())
            }));
        }
    }

    // ---------------------------------------------------------------------------------------
    // Updates, repairs and reports

    pub fn check_for_update(&mut self, ctx: &egui::Context, asked: bool) {
        self.update_checked = Some(Instant::now());
        let shield = self.shield.clone();
        self.update = crate::update::State::Checking(asked, spawn(ctx, move || crate::update::check(&shield)));
    }

    pub fn install_update(&mut self, ctx: &egui::Context) {
        let crate::update::State::Available(r) = std::mem::replace(&mut self.update, crate::update::State::Idle) else { return };
        let got = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (shield, r2, g2) = (self.shield.clone(), r.clone(), got.clone());
        self.update = crate::update::State::Installing(r, got, spawn(ctx, move || crate::update::install(&shield, &r2, &g2)));
    }

    /// Close and start the version just installed.
    pub fn restart(&mut self, ctx: &egui::Context) {
        self.relaunch = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn tick_update(&mut self, ctx: &egui::Context) {
        use crate::update::State;
        let due = match self.update_checked {
            None => self.launched.elapsed() > Duration::from_secs(6),
            Some(t) => t.elapsed() > Duration::from_secs(6 * 3600),
        };
        if self.s.auto_update && due && matches!(self.update, State::Idle) {
            self.check_for_update(ctx, false);
        }
        if self.fixit.as_ref().is_some_and(|r| !r.finished && r.job.ready().is_some()) {
            self.fixit.as_mut().unwrap().finished = true;
            self.finish_fix(ctx);
        }
        match std::mem::replace(&mut self.update, State::Idle) {
            State::Checking(asked, p) => match p.ready() {
                None => self.update = State::Checking(asked, p),
                Some(Ok(Some(r))) => {
                    self.toast(format!("Rustify {} is ready to install.", r.version), ToastKind::Info);
                    self.update = State::Available(r.clone());
                }
                // (An open update window already says it.)
                Some(Ok(None)) if asked && !matches!(self.modal, Some(Modal::Update)) => self.toast("You have the newest Rustify.", ToastKind::Success),
                Some(Err(e)) if asked => self.toast(e.clone(), ToastKind::Error),
                Some(Err(e)) => crate::report::log(e),
                Some(Ok(None)) => {}
            },
            State::Installing(r, got, p) => match p.ready() {
                None => {
                    self.wants_anim = true;
                    self.update = State::Installing(r, got, p);
                }
                Some(Ok(())) => {
                    self.toast(format!("Rustify {} is installed. Restart to use it.", r.version), ToastKind::Success);
                    self.update = State::Ready(r);
                }
                Some(Err(e)) => {
                    self.toast(e.clone(), ToastKind::Error);
                    self.update = State::Available(r);
                }
            },
            s => self.update = s,
        }
    }

    pub fn fix_it(&mut self, ctx: &egui::Context) {
        use crate::webplayer::WebState;
        let in_app = match &self.web_state {
            _ if self.engine == Engine::None => None,
            WebState::Failed(m, reconnect) => Some(Err((m.clone(), *reconnect))),
            _ => Some(Ok(())),
        };
        let setup = crate::doctor::Setup {
            free: self.free_mode(),
            audius: self.s.audius,
            youtube: self.s.youtube_bridge || crate::pclink::linked(),
            lyrics: self.s.lyrics_enabled,
            spotify: self.sp.clone(),
            in_app,
        };
        self.fixit = Some(crate::doctor::start(ctx, self.shield.clone(), setup));
        self.modal = Some(Modal::FixIt);
    }

    /// What the checks can't do from their own thread, once they're done.
    pub fn finish_fix(&mut self, ctx: &egui::Context) {
        use crate::webplayer::WebState;
        let shield = self.shield.clone();
        if self.free_mode() {
            self.apply_youtube_bridge();
            if self.local.current().is_some() && !self.local.is_playing() {
                self.local.reopen_output(ctx, &shield);
            }
        } else if matches!(self.web_state, WebState::Failed(_, false)) || self.solo_down {
            self.solo_down = false;
            self.stop_webplayer();
            crate::player::request_in_app_start();
        }
        self.lyrics = None;
    }

    pub fn report_text(&self) -> String {
        let yes = |b: bool| if b { "on" } else { "off" }.to_string();
        crate::report::build(&[
            ("Mode", if self.free_mode() { "Free".into() } else { "Spotify".into() }),
            ("Signed in to Spotify", yes(self.sp.is_some())),
            ("Spotify inside Rustify", format!("{} ({:?}, {:?}{})", yes(self.s.in_app_playback), self.engine, self.web_state, if self.solo_down { ", Soloist failed" } else { "" })),
            ("Audius", yes(self.s.audius)),
            ("YouTube bridge", format!("{}, yt-dlp {}, Deno {}", yes(self.s.youtube_bridge), if self.ytdlp_found.is_some() { "found" } else { "missing" }, if crate::ytdlp::has_deno() { "found" } else { "missing" })),
            ("Stream to phone / from PC", format!("{} / {}", yes(self.s.phone_stream), yes(crate::pclink::linked()))),
            ("Crossfade", format!("{} s", self.s.crossfade_secs)),
            ("Equaliser / karaoke", format!("{} / {}", yes(self.s.eq_on), yes(self.s.karaoke))),
        ])
    }

    /// Lyrics in Latin letters and translated, worked out once per song while a lyrics view is open.
    fn tick_lyric_extras(&mut self, ctx: &egui::Context) {
        let Some((uri, Some(Ok(l)))) = self.lyrics.as_ref().map(|(u, p)| (u, p.ready())) else { return };
        let to = self.s.translate_to.clone();
        let key = format!("{uri}|{to}|{}", self.s.deepl_key.len());
        let want_romaji = self.s.romanize && self.romaji.as_ref().is_none_or(|(u, _)| u != uri);
        let want_translation = !to.is_empty() && self.translation.as_ref().is_none_or(|(k, _)| *k != key);
        if !want_romaji && !want_translation {
            return;
        }
        let (uri, lines) = (uri.clone(), l.lines());
        if want_romaji {
            let lines = lines.clone();
            self.romaji = Some((uri, spawn(ctx, move || crate::romaji::lines(&lines))));
        }
        if want_translation {
            let (shield, deepl) = (self.shield.clone(), self.s.deepl_key.clone());
            self.translation = Some((key, spawn(ctx, move || crate::translate::lines(&shield, &lines, &to, &deepl))));
        }
    }

    /// (In Latin letters, translated) for line `i` of the playing song; empty when there's nothing.
    pub fn lyric_extras(&self, uri: &str, i: usize) -> (String, String) {
        let r = self.romaji.as_ref().filter(|(u, _)| self.s.romanize && u == uri).and_then(|(_, p)| p.ready()).and_then(|v| v.get(i));
        let t = self
            .translation
            .as_ref()
            .filter(|(k, _)| !self.s.translate_to.is_empty() && k.starts_with(&format!("{uri}|{}|", self.s.translate_to)))
            .and_then(|(_, p)| p.ready())
            .and_then(|r| r.as_ref().ok())
            .and_then(|v| v.get(i));
        (r.cloned().unwrap_or_default(), t.cloned().unwrap_or_default())
    }

    /// Scan the music folders again (in the background).
    pub fn rescan_local(&mut self, ctx: &egui::Context) {
        if self.s.music_folders.is_empty() {
            self.local_files.clear();
            return;
        }
        let folders = self.s.music_folders.clone();
        self.local_scan = Some(spawn(ctx, move || crate::localfiles::scan(&folders)));
    }

    /// Save songs for offline listening, one after another in the background.
    pub fn save_offline(&mut self, ctx: &egui::Context, tracks: Vec<FreeTrack>) {
        let tracks: Vec<FreeTrack> = tracks.into_iter().filter(|t| !crate::free::is_offline(t) && !t.preview).collect();
        if tracks.is_empty() {
            self.toast("Already saved for offline.", ToastKind::Info);
            return;
        }
        if self.offline_job.is_some() {
            self.toast("Already saving songs; try again when that's done.", ToastKind::Info);
            return;
        }
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (d2, shield, total) = (done.clone(), self.shield.clone(), tracks.len());
        self.offline_job = Some((done, total, spawn(ctx, move || {
            let mut ok = 0;
            for t in &tracks {
                if crate::free::save_offline(&shield, t).is_ok() {
                    ok += 1;
                }
                d2.fetch_add(1, Ordering::Relaxed);
            }
            ok
        })));
    }

    fn tick_local(&mut self) {
        if let Some(files) = self.local_scan.as_ref().and_then(|p| p.ready()).cloned() {
            self.local_scan = None;
            self.register_free(&files);
            self.local_files = files;
        }
        if let Some((_, total, p)) = &self.offline_job
            && let Some(ok) = p.ready()
        {
            let (ok, total) = (*ok, *total);
            self.offline_job = None;
            if ok == total {
                self.toast(format!("Saved {} for offline listening", crate::ui::widgets::songs(ok)), ToastKind::Success);
            } else {
                self.toast(format!("Saved {ok} of {total} songs; the rest couldn't be downloaded."), ToastKind::Error);
            }
        }
    }

    fn tick_radio(&mut self) {
        let Some(r) = self.radio_job.as_ref().and_then(|p| p.ready()).cloned() else { return };
        self.radio_job = None;
        match r {
            Ok((title, uris, free)) => {
                self.register_free(&free);
                let n = uris.len();
                self.actions.push(Action::Play(PlayRequest { uris, ..Default::default() }));
                self.toast(format!("Radio: {n} songs like “{title}”"), ToastKind::Success);
            }
            Err(e) => self.toast(e, ToastKind::Error),
        }
    }

    /// Visualizer levels (0..1 per band), smoothed: quick to rise, slow to fall.
    pub fn viz_levels(&mut self, bands: usize) -> Vec<f32> {
        let (samples, rate) = {
            let v = self.local.fx.viz.lock();
            (v.latest(1024), v.rate)
        };
        let fresh = crate::dsp::spectrum(&samples, rate, bands);
        if self.viz.len() != bands {
            self.viz = vec![0.0; bands];
        }
        for (old, new) in self.viz.iter_mut().zip(fresh) {
            *old = if new > *old { *old + (new - *old) * 0.6 } else { *old * 0.85 + new * 0.15 };
        }
        self.viz.clone()
    }

    pub fn scrobble_accounts(&self) -> crate::scrobble::Accounts {
        crate::scrobble::Accounts {
            listenbrainz_token: self.s.listenbrainz_token.clone(),
            lastfm_key: self.s.lastfm_key.clone(),
            lastfm_secret: self.s.lastfm_secret.clone(),
            lastfm_session: self.s.lastfm_session.clone(),
        }
    }

    /// Finish connecting ListenBrainz / Last.fm, and report scrobbling problems.
    fn tick_scrobbling(&mut self) {
        if let Some(e) = self.scrobbler.errors.try_iter().last() {
            self.toast(e, ToastKind::Info);
        }
        if let Some(r) = self.lb_check.as_ref().and_then(|p| p.ready()).cloned() {
            self.lb_check = None;
            match r {
                Ok(user) => {
                    self.s.listenbrainz_user = user.clone();
                    self.dirty = true;
                    self.toast(format!("Scrobbling to ListenBrainz as {user}"), ToastKind::Success);
                }
                Err(e) => {
                    self.s.listenbrainz_token.clear();
                    self.toast(e, ToastKind::Error);
                }
            }
        }
        if let Some((finish, r)) = self.lfm_step.as_ref().and_then(|(f, p)| p.ready().map(|r| (*f, r.clone()))) {
            self.lfm_step = None;
            match (finish, r) {
                (false, Ok((token, url))) => {
                    self.lfm_token = Some(token);
                    self.act(Action::OpenExternal(url));
                }
                (true, Ok((session, user))) => {
                    self.s.lastfm_session = session;
                    self.s.lastfm_user = user.clone();
                    self.lfm_token = None;
                    self.dirty = true;
                    self.toast(format!("Scrobbling to Last.fm as {user}"), ToastKind::Success);
                }
                (_, Err(e)) => self.toast(e, ToastKind::Error),
            }
        }
    }

    /// Keep Windows' media controls in step, and act on their buttons.
    fn tick_system_media(&mut self) {
        if let Some(tb) = self.taskbar.as_mut() {
            tb.update(self.player.shown_playing());
            for b in tb.clicks() {
                use crate::taskbar::Button;
                self.actions.push(match b {
                    Button::Previous => Action::Prev,
                    Button::PlayPause => Action::TogglePlay,
                    Button::Next => Action::Next,
                });
            }
        }
        let Some(sm) = self.system_media.as_mut() else { return };
        let now = self.player.item().map(|t| crate::system_media::NowPlaying {
            title: t.name.clone(),
            artist: t.artist_line(),
            album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            // Windows reads the cover from Rustify's artwork cache (already downloaded for the UI).
            cover_file: t.image(300).map(net::art_path).filter(|p| p.exists()),
            duration_ms: t.duration_ms,
        });
        sm.update(now.as_ref(), self.player.shown_playing(), self.player.progress_ms());
        for c in sm.commands() {
            use crate::system_media::MediaCommand as M;
            let playing = self.player.shown_playing();
            match c {
                M::Play if !playing => self.actions.push(Action::TogglePlay),
                M::Pause if playing => self.actions.push(Action::TogglePlay),
                M::Toggle => self.actions.push(Action::TogglePlay),
                M::Next => self.actions.push(Action::Next),
                M::Previous => self.actions.push(Action::Prev),
                M::SeekTo(ms) => self.actions.push(Action::SeekTo(ms)),
                _ => {}
            }
        }
    }

    /// Count listening time for the current item; a finished item becomes a play in the history.
    fn track_listening(&mut self) {
        let uri = self.player.current_uri().to_string();
        if self.listening.as_ref().is_some_and(|(p, _, _)| p.uri != uri) {
            self.finish_listening();
        }
        let playing = self.player.is_playing();
        if self.listening.is_none() && playing && !uri.is_empty() {
            if let Some(t) = self.player.item() {
                let source = match uri.split(':').next().unwrap_or("") {
                    "spotify" => "spotify",
                    "audius" => "audius",
                    "youtube" => "youtube",
                    "file" => "local",
                    other => other,
                };
                let play = crate::history::Play {
                    ts: chrono::Utc::now().timestamp(),
                    ms: 0,
                    uri: uri.clone(),
                    title: t.name.clone(),
                    artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(),
                    album: if t.is_episode() { t.show.as_ref().map(|s| s.name.clone()).unwrap_or_default() } else { t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default() },
                    image: t.image(300).map(str::to_owned),
                    source: source.into(),
                    podcast: t.is_episode(),
                };
                if !play.podcast && !play.artist.is_empty() {
                    let song = crate::scrobble::Song { artist: play.artist.clone(), title: play.title.clone(), album: play.album.clone(), duration_ms: t.duration_ms };
                    self.scrobbler.now_playing(&self.scrobble_accounts(), song);
                }
                self.listening = Some((play, Instant::now(), t.duration_ms));
            }
        }
        if let Some((play, last, _)) = self.listening.as_mut() {
            // Gaps (a sleeping PC) never count as listening.
            if playing {
                play.ms += last.elapsed().min(Duration::from_secs(5)).as_millis() as u64;
            }
            *last = Instant::now();
        }
    }

    fn finish_listening(&mut self) {
        if let Some((play, _, dur)) = self.listening.take() {
            if !play.podcast && !play.artist.is_empty() && crate::scrobble::counts(play.ms, dur) {
                let song = crate::scrobble::Song { artist: play.artist.clone(), title: play.title.clone(), album: play.album.clone(), duration_ms: dur };
                self.scrobbler.scrobble(&self.scrobble_accounts(), song, play.ts);
            }
            self.history.add(play);
        }
    }

    /// Open the Rewind story for `year`.
    pub fn open_rewind(&mut self, year: i32) {
        self.finish_listening();
        let (from, to) = crate::history::year_bounds(year);
        let summary = crate::history::summarize(&self.history.plays, self.history.in_range(from, to));
        // Spotify mode adds genres and Spotify's own six-month top lists, when they've loaded.
        let medium = crate::api::TimeRange::Medium;
        let artists: Vec<crate::api::Artist> = self.store.top_artists.get(&medium).and_then(|p| p.ready()).and_then(|r| r.as_ref().ok()).map(|p| p.items.clone()).unwrap_or_default();
        let tracks: Vec<crate::api::Track> = self.store.top_tracks.get(&medium).and_then(|p| p.ready()).and_then(|r| r.as_ref().ok()).map(|p| p.items.clone()).unwrap_or_default();
        let mut genres: Vec<(String, usize)> = Vec::new();
        for (rank, a) in artists.iter().enumerate() {
            for g in &a.genres {
                let w = artists.len() - rank;
                match genres.iter_mut().find(|(n, _)| n == g) {
                    Some(e) => e.1 += w,
                    None => genres.push((g.clone(), w)),
                }
            }
        }
        genres.sort_by(|a, b| b.1.cmp(&a.1));
        let spotify = (!self.free_mode()).then(|| (artists.iter().map(|a| a.name.clone()).collect(), tracks.iter().map(|t| format!("{} · {}", t.name, t.artist_line())).collect()));
        let slides = crate::ui::stats::build_slides(&summary, genres.into_iter().map(|(g, _)| g).collect(), spotify);
        self.rewind = Some(crate::ui::stats::RewindView { year, summary, slides, index: 0, shown_at: -1.0, paused: false, saving: None, prev: 0, t: 0.0 });
        if self.s.rewind_seen < year {
            self.s.rewind_seen = year;
            self.dirty = true;
        }
    }

    /// Spotify mode: add plays from other devices (Spotify's recently-played list) every 20 min.
    fn sync_spotify_history(&mut self, ctx: &egui::Context, sp: &Arc<Spotify>) {
        if let Some(Some(r)) = self.history_sync.as_ref().map(|p| p.ready()) {
            if let Ok(page) = r {
                let mut added = Vec::new();
                for h in &page.items {
                    let Ok(at) = chrono::DateTime::parse_from_rfc3339(&h.played_at) else { continue };
                    let t = &h.track;
                    // Spotify's time is when the song ended.
                    let ended = at.timestamp();
                    if t.uri.is_empty() || self.history.knows(&t.uri, ended) {
                        continue;
                    }
                    added.push(crate::history::Play {
                        ts: ended - (t.duration_ms / 1000) as i64,
                        ms: t.duration_ms,
                        uri: t.uri.clone(),
                        title: t.name.clone(),
                        artist: t.artists.first().map(|a| a.name.clone()).unwrap_or_default(),
                        album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                        image: t.image(300).map(str::to_owned),
                        source: "spotify-other".into(),
                        podcast: t.is_episode(),
                    });
                }
                for p in added {
                    self.history.add(p);
                }
            }
            self.history_sync = None;
            self.history_synced_at = Some(Instant::now());
        }
        let due = self.history_synced_at.is_none_or(|t| t.elapsed() > Duration::from_secs(20 * 60));
        if due && self.history_sync.is_none() && self.player.has_polled {
            let sp = sp.clone();
            self.history_sync = Some(spawn(ctx, move || sp.recently_played()));
        }
    }

    /// Download the newest yt-dlp and its JavaScript helper from their official releases.
    pub fn set_up_ytdlp(&mut self, ctx: &egui::Context, asked: bool) {
        if self.ytdlp_setup.is_none() {
            let shield = self.shield.clone();
            self.ytdlp_setup = Some((asked, spawn(ctx, move || crate::ytdlp::set_up(&shield))));
        }
    }

    fn tick_ytdlp_setup(&mut self) {
        let Some((asked, Some(done))) = self.ytdlp_setup.as_ref().map(|(a, p)| (*a, p.ready().cloned())) else { return };
        self.ytdlp_setup = None;
        match done {
            Ok(()) => {
                if asked {
                    self.s.ytdlp_path.clear(); // use the copy just set up
                    self.s.youtube_bridge = true;
                    self.dirty = true;
                    self.toast("YouTube is ready.", ToastKind::Success);
                }
                self.apply_youtube_bridge();
            }
            Err(e) if asked => self.toast(e, ToastKind::Error),
            Err(_) => {} // a quiet update; the current copy stays
        }
    }

    /// A phone gets YouTube from a linked PC; everything else runs yt-dlp itself.
    pub fn is_phone(&self) -> bool {
        cfg!(target_os = "android") || phone_test()
    }

    /// Phone: link to the PC with this code and see if it answers.
    pub fn link_pc(&mut self, ctx: &egui::Context, code: String, address: String) {
        (self.s.pc_code, self.s.pc_address) = (code, address);
        self.dirty = true;
        self.apply_youtube_bridge();
        self.pc_check = Some(spawn(ctx, crate::pclink::hello));
    }

    /// Point Free mode at yt-dlp (or nowhere) after the YouTube bridge settings change.
    pub fn apply_youtube_bridge(&mut self) {
        self.ytdlp_found = if self.s.youtube_bridge { crate::ytdlp::locate(&self.s.ytdlp_path) } else { None };
        crate::ytdlp::set_path(self.ytdlp_found.clone());
        crate::ytdlp::set_cookies(&self.s.ytdlp_cookies);
        if self.is_phone() {
            crate::pclink::link(&self.s.pc_code, &self.s.pc_address);
        } else {
            if self.s.phone_stream && !crate::pclink::valid_code(&self.s.phone_code) {
                self.s.phone_code = crate::pclink::new_code();
                self.dirty = true;
            }
            let on = self.s.phone_stream && self.s.youtube_bridge;
            self.phone_stream_error = crate::pclink::serve(on.then_some(self.s.phone_code.as_str())).err();
        }
        free::set_audius(self.s.audius);
        self.free_results.clear();
        self.free_trending = None;
    }

    /// Close the in-app player (its engine and memory go with it).
    pub fn stop_webplayer(&mut self) {
        #[cfg(windows)]
        {
            self.webplayer = None;
            self.web_low_memory = None;
        }
        self.solo = None;
        self.solo_device = None;
        self.solo_logged_in = false;
        self.solo_quality.clear();
        self.web_token = None;
        self.web_state = crate::webplayer::WebState::Off;
        crate::player::set_in_app_device(None);
        crate::player::set_in_app_starting(false);
    }

    /// The volume to show: Rustify's own players always know theirs, even before anything plays.
    pub fn shown_volume(&self) -> Option<u32> {
        if self.free_mode() {
            Some(self.player.volume_target.unwrap_or(self.local.volume))
        } else if self.owns_volume() {
            Some(self.player.volume_target.or(self.s.spotify_volume).unwrap_or(70))
        } else {
            self.player.volume()
        }
    }

    /// Spotify plays (or would play) in Rustify's own player, so its volume is Rustify's to keep.
    fn owns_volume(&self) -> bool {
        let elsewhere = |d: &crate::api::Device| d.is_active && d.id.is_some() && d.id != crate::player::in_app_device();
        // Another device that's paused doesn't count, unless the user picked it: Play starts here.
        crate::player::in_app_only()
            && !self.player.device().is_some_and(|d| elsewhere(d) && (self.player.is_playing() || crate::player::is_home(d, self.player.preferred_device.as_deref())))
    }

    /// Volume of Rustify's own Spotify player: set there directly and remembered. The Web API
    /// reports it late, and as 0 while the player starts.
    fn tick_volume(&mut self) {
        if self.free_mode() || !self.owns_volume() {
            return;
        }
        if let Some(v) = self.player.volume_target.take() {
            if v > 0 {
                self.player.last_volume = Some(v);
            }
            self.s.spotify_volume = Some(v);
            self.dirty = true;
            #[cfg(windows)]
            if let Some(w) = &self.webplayer {
                w.set_volume(v);
            }
            if let Some(s) = &self.solo {
                s.set_volume(v);
            }
        }
        let v = self.shown_volume();
        if let Some(st) = self.player.state.as_mut() {
            st.device.volume_percent = v;
        }
    }

    /// Start, feed and watch the in-app player while it's wanted (Spotify mode, signed in, on).
    fn tick_webplayer(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        use crate::webplayer::{WebEvent, WebState};
        let engine = self.wanted_engine();
        crate::player::set_in_app_only(engine != Engine::None);
        if engine != self.engine {
            self.stop_webplayer();
            self.engine = engine;
        }
        self.tick_solo_setup(ctx);
        match engine {
            Engine::None => return,
            Engine::Soloist => return self.tick_soloist(ctx),
            Engine::Web => {}
        }
        if self.web_state == WebState::Off && self.sp.as_ref().and_then(|sp| sp.has_scope("streaming")) == Some(false) {
            // Signed in before in-app playback existed: Spotify needs to grant one more permission.
            let msg = "Spotify needs one more permission: reconnect Spotify once (Settings → Playback → Reconnect Spotify).";
            self.web_state = WebState::Failed(msg.into(), true);
            crate::player::set_in_app_status(msg);
            self.web_log = vec!["your Spotify sign-in is missing the playback permission (\"streaming\"); reconnect to grant it".into()];
            if self.modal.is_none() {
                self.modal = Some(Modal::InAppReconnect);
            }
            return;
        }
        // The engine starts only when playback asks for it (or "Try again"), and retries after
        // a failure that a reconnect wouldn't fix.
        let requested = crate::player::take_in_app_request();
        let retry = matches!(self.web_state, WebState::Failed(_, false)) && requested;
        if retry {
            self.web_state = WebState::Off;
        }
        if self.web_state == WebState::Off && !requested {
            crate::player::set_in_app_starting(false);
        }
        if self.web_state == WebState::Off && requested {
            self.web_state = WebState::Starting;
            self.web_log.clear();
            crate::player::set_in_app_status("");
            self.web_started = Instant::now();
            crate::player::set_in_app_starting(true);
            #[cfg(windows)]
            match crate::webplayer::WebPlayer::start(frame, ctx, self.shown_volume().unwrap_or(70)) {
                Ok(w) => self.webplayer = Some(w),
                Err(e) => self.web_failed(e, false),
            }
            #[cfg(not(windows))]
            {
                let _ = frame;
                self.web_state = WebState::Failed("In-app playback is available on Windows.".into(), false);
            }
        }
        #[cfg(windows)]
        let events = self.webplayer.as_ref().map(|w| w.events()).unwrap_or_default();
        #[cfg(not(windows))]
        let events: Vec<WebEvent> = Vec::new();
        for ev in events {
            // After a failure the engine is gone; later messages from it are moot.
            if matches!(self.web_state, WebState::Failed(..)) {
                break;
            }
            match ev {
                WebEvent::Log(m) => {
                    self.web_log.push(m);
                    let n = self.web_log.len();
                    self.web_log.drain(..n.saturating_sub(8));
                }
                WebEvent::NeedToken => {
                    if let Some(sp) = self.sp.clone() {
                        self.web_token = Some(spawn(ctx, move || sp.access_token(false)));
                    }
                }
                WebEvent::Ready(id) => {
                    #[cfg(windows)]
                    if let (Some(w), Some(v)) = (&self.webplayer, self.s.spotify_volume) {
                        w.set_volume(v);
                    }
                    crate::player::set_in_app_device(Some(id));
                    crate::player::set_in_app_starting(false);
                    self.web_state = WebState::Ready;
                    self.player.poll_soon(Duration::from_millis(300));
                    if std::mem::take(&mut self.web_dropped) {
                        // Reconnected mid-song: if the music doesn't come back by itself, resume it.
                        self.resume_watch = Some((Instant::now(), 0));
                    }
                }
                WebEvent::State(track, pos, paused) => self.player.in_app_state(*track, pos, paused),
                WebEvent::Volume(v) => {
                    if self.s.spotify_volume != Some(v) && self.player.volume_target.is_none() {
                        self.s.spotify_volume = Some(v);
                        self.dirty = true;
                    }
                }
                WebEvent::NotReady => {
                    // A short network drop: the player reconnects by itself, so give it time.
                    self.web_dropped |= self.player.engine_playing() || self.player.is_playing();
                    crate::player::set_in_app_device(None);
                    crate::player::set_in_app_starting(true);
                    self.web_state = WebState::Starting;
                    self.web_started = Instant::now();
                }
                // A song that won't play is a song problem, not a reason to drop the player.
                WebEvent::Error { kind, message } if kind == "playback_error" || kind == "autoplay_failed" => {
                    self.toast(format!("Spotify's player couldn't play this: {message}"), ToastKind::Error);
                }
                WebEvent::Error { kind, message } => {
                    let (msg, reconnect) = crate::webplayer::describe_error(&kind, &message);
                    self.web_failed(msg, reconnect);
                }
            }
        }
        if let Some(r) = self.web_token.as_ref().and_then(|p| p.ready()).cloned() {
            self.web_token = None;
            #[cfg(windows)]
            if let (Ok(t), Some(w)) = (&r, &self.webplayer) {
                w.give_token(t);
            }
            #[cfg(not(windows))]
            let _ = r;
        }
        // Spotify's player should register within seconds; don't hold playback back forever.
        // Asleep after 5 minutes without music: the engine's memory is given back.
        let in_use = self.player.engine_playing() || self.player.is_playing() && self.player.device().and_then(|d| d.id.clone()) == crate::player::in_app_device();
        if self.web_state == WebState::Ready && !in_use {
            let idle = *self.web_idle.get_or_insert_with(Instant::now);
            if idle.elapsed() > Duration::from_secs(300) {
                self.web_idle = None;
                self.stop_webplayer();
                self.web_log = vec!["asleep to save memory; starts again when you press play".into()];
                return;
            }
        } else {
            self.web_idle = None;
        }
        // It should register within seconds. If not, say what the engine last reported.
        if self.web_state == WebState::Starting && self.web_started.elapsed() > Duration::from_secs(30) {
            if std::mem::take(&mut self.web_dropped) {
                // It lost Spotify mid-song and never came back: start a fresh one and carry on.
                self.stop_webplayer();
                self.resume_watch = Some((Instant::now() - Duration::from_secs(9), 0));
                return;
            }
            let last = self.web_log.last().cloned().unwrap_or_else(|| "the engine never reported in".into());
            self.web_failed(format!("Spotify's player didn't connect (last step: {last})."), false);
        }
    }

    pub fn retry_in_app(&mut self) {
        self.solo_down = false;
        self.stop_webplayer();
        crate::player::request_in_app_start();
    }

    /// The player to use for Spotify: Soloist once it's set up, else the web player on Windows
    /// (it needs the Edge engine), else none, and playback happens on other devices.
    fn wanted_engine(&self) -> Engine {
        if self.free_mode() || self.sp.is_none() || !self.s.in_app_playback {
            return Engine::None;
        }
        let pairing = matches!(self.modal, Some(Modal::Soloist { .. }));
        let ready = self.s.soloist && self.s.soloist_key && (self.s.soloist_paired || pairing) && !self.solo_down;
        if ready && crate::soloist::installed() {
            Engine::Soloist
        } else if cfg!(windows) {
            Engine::Web
        } else {
            Engine::None
        }
    }

    fn solo_options(&self) -> crate::soloist::Options {
        crate::soloist::Options { quality: self.s.soloist_quality, normalize: self.s.soloist_normalize, exclusive: self.s.soloist_exclusive, volume: 0 }
    }

    /// Offer the set-up once, and finish its steps.
    fn tick_solo_setup(&mut self, ctx: &egui::Context) {
        if self.s.soloist && self.s.in_app_playback && !self.s.soloist_offered && !self.free_mode() && self.sp.is_some() && self.modal.is_none() && self.player.has_polled && crate::soloist::supported() {
            self.s.soloist_offered = true;
            self.dirty = true;
            if !self.s.soloist_paired {
                self.modal = Some(Modal::Soloist { key: String::new() });
            }
        }
        let Some((job, r)) = self.solo_job.as_ref().and_then(|(j, p)| p.ready().map(|r| (*j, r.clone()))) else { return };
        self.solo_job = None;
        match r {
            Err(e) => self.solo_error = e,
            Ok(()) => {
                self.solo_error.clear();
                self.solo_down = false;
                if job == SoloJob::Key {
                    // A new key counts from the next start.
                    self.s.soloist_key = true;
                    self.dirty = true;
                    self.stop_webplayer();
                }
            }
        }
        ctx.request_repaint();
    }

    pub fn solo_install(&mut self, ctx: &egui::Context) {
        // The program can't be replaced while it runs.
        if self.engine == Engine::Soloist {
            self.stop_webplayer();
        }
        self.solo_error.clear();
        self.solo_got.store(0, Ordering::Relaxed);
        let (shield, got) = (self.shield.clone(), self.solo_got.clone());
        self.solo_job = Some((SoloJob::Install, spawn(ctx, move || crate::soloist::install(&shield, &got))));
    }

    pub fn solo_save_key(&mut self, ctx: &egui::Context, key: String) {
        if self.engine == Engine::Soloist {
            self.stop_webplayer();
        }
        self.solo_error.clear();
        self.solo_job = Some((SoloJob::Key, spawn(ctx, move || crate::soloist::save_key(&key))));
    }

    /// Start Soloist, follow what it says, and find it in Spotify's device list.
    fn tick_soloist(&mut self, ctx: &egui::Context) {
        use crate::soloist::{Event, Soloist};
        use crate::webplayer::WebState;
        if self.solo_job.is_some() {
            return; // The program or its key is being replaced.
        }
        let requested = crate::player::take_in_app_request();
        let options = self.solo_options();
        if self.solo.is_some() && self.solo_options.as_ref() != Some(&options) {
            // Quality and sound settings apply from its next start: carry on with the song after.
            self.web_dropped = self.player.engine_playing();
            self.remember_position();
            self.stop_webplayer();
            self.solo_restarted = true;
        }
        if self.solo.is_none() {
            self.solo = Some(Soloist::start(ctx, self.shield.clone(), crate::soloist::Options { volume: self.s.spotify_volume.unwrap_or(70), ..options.clone() }));
            self.solo_options = Some(options);
            self.web_state = WebState::Starting;
            self.web_started = Instant::now();
            self.web_log.clear();
            crate::player::set_in_app_status("");
            crate::player::set_in_app_starting(true);
        }
        for ev in self.solo.as_ref().map(|s| s.events()).unwrap_or_default() {
            match ev {
                Event::Log(m) => {
                    self.web_log.push(m);
                    let n = self.web_log.len();
                    self.web_log.drain(..n.saturating_sub(8));
                }
                Event::LoggedIn(on) => {
                    self.solo_logged_in = on;
                    if on && !self.s.soloist_paired {
                        self.s.soloist_paired = true;
                        self.dirty = true;
                    }
                    if !on && crate::player::in_app_device().is_some() {
                        self.solo_lost();
                    }
                }
                Event::State(track, pos, paused) => self.player.in_app_state(*track, pos, paused),
                Event::Volume(v) => {
                    if self.s.spotify_volume != Some(v) && self.player.volume_target.is_none() && self.solo_logged_in {
                        self.s.spotify_volume = Some(v);
                        self.dirty = true;
                    }
                }
                Event::Quality(q) => self.solo_quality = q,
                Event::Lost => self.solo_lost(),
                Event::Failed(why) => {
                    let why = if why.to_lowercase().contains("api key") {
                        self.s.soloist_key = false; // The guide starts again at the key.
                        self.dirty = true;
                        "Soloist needs its key again: Settings → Playback → Spotify Soloist → Set up.".to_string()
                    } else {
                        why
                    };
                    // The web player takes over where there is one.
                    self.solo_down = true;
                    self.web_dropped = false;
                    self.stop_webplayer();
                    self.web_state = WebState::Failed(why.clone(), false);
                    crate::player::set_in_app_status(&why);
                    crate::player::set_in_app_starting(false);
                    self.toast(if cfg!(windows) { format!("{why} Using Spotify's web player for now.") } else { why }, ToastKind::Error);
                    return;
                }
            }
        }
        // Signed in: Spotify lists it as a device within a moment. Ask until it does.
        if self.solo_logged_in && crate::player::in_app_device().is_none() {
            match self.solo_device.as_ref().map(|p| p.ready().cloned()) {
                None => {
                    if let Some(sp) = self.sp.clone() {
                        let name = crate::soloist::device_name();
                        self.solo_device = Some(spawn(ctx, move || {
                            std::thread::sleep(Duration::from_millis(700));
                            Ok(sp.devices()?.into_iter().find(|d| d.name == name).and_then(|d| d.id))
                        }));
                    }
                }
                Some(None) => {}
                Some(Some(Ok(Some(id)))) => {
                    self.solo_device = None;
                    crate::player::set_in_app_device(Some(id));
                    crate::player::set_in_app_starting(false);
                    crate::player::set_in_app_status("");
                    self.web_state = WebState::Ready;
                    self.player.poll_soon(Duration::ZERO);
                    if std::mem::take(&mut self.web_dropped) {
                        // It was stopped mid-song. After our own restart nothing brings that back.
                        let ago = if std::mem::take(&mut self.solo_restarted) { 9 } else { 0 };
                        self.resume_watch = Instant::now().checked_sub(Duration::from_secs(ago)).map(|t| (t, 0));
                    }
                }
                Some(Some(_)) => {
                    self.solo_device = None;
                    // Not listed yet: making it the active device gets it there, but never take
                    // the music away from another device for that.
                    if self.web_started.elapsed() > Duration::from_secs(6) && !self.player.is_playing()
                        && let Some(s) = &self.solo {
                            s.activate();
                        }
                }
            }
        }
        let waiting = self.web_started.elapsed();
        if crate::player::in_app_device().is_none() && waiting > Duration::from_secs(30) {
            let why = if !self.solo_logged_in {
                "Soloist isn't signed in to Spotify. If you're online, pair it again: Settings → Playback → Set up."
            } else {
                "Soloist runs, but your Spotify account doesn't list it. It may be paired with another account: pick it once in the Spotify app of this account."
            };
            if self.web_state == WebState::Starting {
                self.web_state = WebState::Failed(why.into(), false);
                crate::player::set_in_app_status(why);
                crate::player::set_in_app_starting(false);
            }
            if requested && cfg!(windows) && self.s.soloist_paired {
                // Playback was asked for and Soloist can't: let the web player do it.
                self.solo_down = true;
                crate::player::request_in_app_start();
            }
        }
    }

    /// Soloist lost Spotify or stopped; it's coming back.
    fn solo_lost(&mut self) {
        self.web_dropped |= self.player.engine_playing() || self.player.is_playing();
        self.remember_position();
        self.solo_device = None;
        self.solo_logged_in = false;
        crate::player::set_in_app_device(None);
        crate::player::set_in_app_starting(true);
        self.web_state = crate::webplayer::WebState::Starting;
        self.web_started = Instant::now();
    }

    /// Carry on with the last song, in its playlist and where it was, in the default place to play.
    fn resume_last(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        let Some((uri, context, pos)) = self.s.last_spotify.clone() else { return self.player.resume_here(sp, ctx) };
        let only = PlayRequest { uris: vec![uri.clone()], position_ms: Some(pos), ..Default::default() };
        let req = match context {
            // Some contexts (Liked Songs, artists) can't start at a song: then just the song.
            Some(c) => PlayRequest { context_uri: Some(c), offset_uri: Some(uri), position_ms: Some(pos), fallback: Some(Box::new(only)), ..Default::default() },
            None => only,
        };
        self.player.play(sp, ctx, req);
    }

    /// Keep where the song is now, so it carries on from there.
    fn remember_position(&mut self) {
        let (now, len) = (self.player.progress_ms(), self.player.duration_ms());
        let uri = self.player.reported_uri().to_string();
        if let Some((_, _, pos)) = self.s.last_spotify.as_mut().filter(|(u, _, _)| *u == uri) {
            *pos = resume_point(now, len);
            self.dirty = true;
        }
    }

    fn web_failed(&mut self, msg: String, reconnect: bool) {
        #[cfg(windows)]
        {
            self.webplayer = None;
            self.web_low_memory = None;
        }
        crate::player::set_in_app_device(None);
        crate::player::set_in_app_starting(false);
        crate::player::set_in_app_status(&msg);
        // (A start-up resume is retried quietly: Windows may not be online yet.)
        if self.resume_watch.is_none() || reconnect {
            self.toast(format!("{msg} Rustify won't start the Spotify app: fix this in Settings → Playback, or turn in-app playback off."), ToastKind::Error);
        }
        self.web_state = crate::webplayer::WebState::Failed(msg, reconnect);
    }

    pub fn free_mode(&self) -> bool {
        self.s.mode == MusicMode::Free
    }

    pub fn set_mode(&mut self, mode: MusicMode) {
        if self.s.mode == mode {
            return;
        }
        self.s.mode = mode;
        self.s.onboarding_done = true;
        self.dirty = true;
        self.player.state = None;
        self.route = Route::Home;
        self.back.clear();
        self.fwd.clear();
        self.on_route_change();
        if mode == MusicMode::Spotify {
            self.local.stop();
        }
    }

    /// Remember free tracks so any list showing them can play, like and queue them.
    pub fn register_free(&mut self, tracks: &[FreeTrack]) {
        for t in tracks {
            let uri = t.uri();
            let liked = self.free_lib.is_liked(&uri);
            self.store.saved.insert(uri.clone(), liked);
            self.free_tracks.entry(uri).or_insert_with(|| t.clone());
        }
    }

    /// Put a backup in place of the Free-mode library (which is itself kept as a backup first).
    pub fn restore_library(&mut self, from: &std::path::Path) -> bool {
        let Some(lib) = crate::backup::read(from) else {
            self.toast("That backup can't be read.", ToastKind::Error);
            return false;
        };
        crate::backup::keep_before_restore(&FreeLibrary::path());
        self.free_lib = lib;
        self.save_free_lib();
        let all: Vec<FreeTrack> = self.free_lib.liked.iter().chain(self.free_lib.playlists.iter().flat_map(|p| p.tracks.iter())).cloned().collect();
        self.register_free(&all);
        self.toast("Your library is restored.", ToastKind::Success);
        true
    }

    pub fn save_free_lib(&mut self) {
        if let Err(e) = self.free_lib.save() {
            self.toast(format!("Couldn't save your library: {e}"), ToastKind::Error);
        }
    }

    pub fn me(&self) -> Option<&User> {
        self.store.me.as_ref().and_then(|p| p.ready()).and_then(|r| r.as_ref().ok())
    }

    pub fn owns(&self, p: &Playlist) -> bool {
        self.me().is_some_and(|m| m.id == p.owner.id) || p.collaborative
    }

    // ---------------------------------------------------------------------------------------
    // Navigation & actions

    pub fn act(&mut self, a: Action) {
        self.actions.push(a);
    }

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        let text = text.into();
        if matches!(kind, ToastKind::Error) {
            crate::report::log(&text);
        }
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, kind, at: Instant::now() });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn navigate(&mut self, r: Route) {
        if r == self.route {
            return;
        }
        self.back.push(std::mem::replace(&mut self.route, r));
        self.fwd.clear();
        self.on_route_change();
    }

    fn on_route_change(&mut self) {
        self.played_size = None;
        self.trim_images = true;
        self.route_at = Instant::now();
        self.scroll_to_top = true;
        self.collection_filter.clear();
        self.discography_tab = 0;
        self.overlay = Overlay::None;
        if self.route == Route::Search {
            self.focus_search = true;
        }
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.fwd.is_empty()
    }

    fn process_actions(&mut self, ctx: &egui::Context) {
        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.run(ctx, a);
        }
    }

    fn run(&mut self, ctx: &egui::Context, a: Action) {
        // The user took over: a start-up resume must not fight them.
        if matches!(a, Action::Play(_) | Action::TogglePlay | Action::Next | Action::Prev | Action::JumpTo(..) | Action::SeekTo(_) | Action::Transfer(_)) {
            self.resume_watch = None;
        }
        self.note_picks(&a);
        if self.free_mode() {
            if let Some(a) = self.run_free(ctx, a) {
                self.run_shared(ctx, a);
            }
            return;
        }
        let Some(sp) = self.sp.clone() else { return };
        match a {
            Action::Play(req) => self.player.play(&sp, ctx, req),
            // Spotify no longer has a song loaded: start the last one again ourselves.
            Action::TogglePlay if self.player.state.as_ref().is_none_or(|s| !s.is_playing && !s.device.is_active) => {
                if !self.player.pending(CmdKind::Play) {
                    self.remember_position();
                    self.resume_last(&sp, ctx);
                }
            }
            Action::TogglePlay => self.player.toggle(&sp, ctx),
            Action::Next => {
                if !self.player.disallows().skipping_next {
                    // Show the next song straight away when the queue already says what it is.
                    // On a rapid second skip, the guess is the song after the one already guessed.
                    let queue = (self.player.queue_for == self.player.reported_uri())
                        .then(|| self.player.queue.as_ref().and_then(|q| q.ready()).and_then(|q| q.as_ref().ok()).map(|q| q.queue.clone()))
                        .flatten()
                        .unwrap_or_default();
                    let next = match self.player.guessed_uri() {
                        Some(g) => queue.iter().position(|t| t.uri == g).and_then(|i| queue.get(i + 1)).cloned(),
                        None => queue.first().cloned(),
                    };
                    self.player.expect_track(next);
                    self.player.command(&sp, ctx, CmdKind::Next, "Couldn't skip", |sp| if crate::soloist::control("skip_next", serde_json::Value::Null) { Ok(()) } else { sp.next() });
                }
            }
            Action::JumpTo(i, t) => {
                self.player.expect_track(Some(*t));
                // Spotify has no "jump to": skip until it's there.
                self.player.command(&sp, ctx, CmdKind::Next, "Couldn't play that song", move |sp| (0..=i).try_for_each(|_| sp.next()));
            }
            Action::Prev => {
                // Like every player: restart the track unless we're near its start.
                if self.player.progress_ms() > 3500 || self.player.disallows().skipping_prev {
                    self.player.seek(&sp, ctx, 0);
                } else {
                    self.player.expect_track(None);
                    self.player.command(&sp, ctx, CmdKind::Prev, "Couldn't go back", |sp| if crate::soloist::control("skip_prev", serde_json::Value::Null) { Ok(()) } else { sp.previous() });
                }
            }
            Action::SeekTo(ms) => self.player.seek(&sp, ctx, ms),
            Action::SeekBy(delta) => {
                if self.player.item().is_some() {
                    let ms = (self.player.progress_ms() as i64 + delta).max(0) as u64;
                    self.player.seek(&sp, ctx, ms);
                }
            }
            Action::VolumeBy(d) => {
                if let Some(v) = self.shown_volume() {
                    self.player.set_volume((v as i32 + d).clamp(0, 100) as u32);
                }
            }
            Action::ToggleMute => {
                if let Some(v) = self.shown_volume() {
                    let target = if v > 0 { 0 } else { self.player.last_volume.unwrap_or(60).max(10) };
                    self.player.set_volume(target);
                }
            }
            Action::ToggleShuffle => {
                if let Some(st) = &self.player.state {
                    let on = !st.shuffle_state;
                    self.player.command(&sp, ctx, CmdKind::Shuffle, "Couldn't change shuffle", move |sp| sp.shuffle(on));
                }
            }
            Action::CycleRepeat => {
                if let Some(st) = &self.player.state {
                    let next = match st.repeat_state.as_str() {
                        "off" => "context",
                        "context" => "track",
                        _ => "off",
                    };
                    self.player.command(&sp, ctx, CmdKind::Repeat, "Couldn't change repeat", move |sp| sp.repeat(next));
                }
            }
            Action::Transfer(id) => {
                let playing = self.player.is_playing() || self.player.state.is_none();
                self.s.preferred_device = Some(id.clone());
                self.player.preferred_device = Some(id.clone());
                self.dirty = true;
                self.player.command(&sp, ctx, CmdKind::Transfer, "Couldn't switch device", move |sp| sp.transfer(&id, playing));
                self.player.devices = None;
            }
            Action::AddToQueue(uri, name) => {
                self.player.command(&sp, ctx, CmdKind::Queue, &format!("Added “{name}” to queue"), move |sp| sp.add_to_queue(&uri));
            }
            Action::SetSaved { uris, save, label, track } => {
                for u in &uris {
                    self.store.saved_busy.insert(u.clone());
                }
                let sp2 = sp.clone();
                let uris2 = uris.clone();
                let p = spawn(ctx, move || if save { sp2.library_save(&uris2) } else { sp2.library_remove(&uris2) });
                self.pending_saves.push(PendingSave { uris, save, label, track, promise: p });
            }
            Action::AddToPlaylist { playlist_id, playlist_name, uris } => {
                let sp2 = sp.clone();
                let id2 = playlist_id.clone();
                let n = uris.len();
                let p = spawn(ctx, move || sp2.add_to_playlist(&id2, &uris));
                let label = if n == 1 { format!("Added to {playlist_name}") } else { format!("Added {n} songs to {playlist_name}") };
                self.pending_edits.push(PendingEdit { playlist_id, label, promise: p });
            }
            Action::RemoveFromPlaylist { playlist_id, uris, snapshot } => {
                let sp2 = sp.clone();
                let id2 = playlist_id.clone();
                let p = spawn(ctx, move || sp2.remove_from_playlist(&id2, &uris, &snapshot));
                self.pending_edits.push(PendingEdit { playlist_id, label: "Removed from playlist".into(), promise: p });
            }
            Action::CopyLink(uri) => {
                let link = web_link(&uri);
                if !link.is_empty() {
                    ctx.copy_text(link);
                    self.toast("Link copied — without tracking parameters", ToastKind::Success);
                }
            }
            Action::Refresh => self.refresh_route(ctx, &sp),
            Action::EditPlaylist(id) => {
                if let Some(p) = self.store.playlist.get(&id).and_then(|p| p.ready()).and_then(|r| r.as_ref().ok()) {
                    self.modal = Some(Modal::EditPlaylist {
                        id,
                        name: p.name.clone(),
                        description: p.clean_description(),
                        public: p.public.unwrap_or(false),
                        busy: None,
                    });
                }
            }
            other => self.run_shared(ctx, other),
        }
    }

    /// Actions that work the same in Spotify and Free mode.
    fn run_shared(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::Nav(r) => self.navigate(r),
            Action::Back => {
                if let Some(r) = self.back.pop() {
                    self.fwd.push(std::mem::replace(&mut self.route, r));
                    self.on_route_change();
                }
            }
            Action::Forward => {
                if let Some(r) = self.fwd.pop() {
                    self.back.push(std::mem::replace(&mut self.route, r));
                    self.on_route_change();
                }
            }
            Action::CopyText(text, label) => {
                ctx.copy_text(text);
                self.toast(label, ToastKind::Success);
            }
            Action::OpenExternal(target) => {
                if let Err(e) = crate::platform::open_url(&target) {
                    self.toast(format!("Couldn't open {target}: {e}"), ToastKind::Error);
                }
            }
            Action::TogglePin(uri) => {
                if let Some(i) = self.s.pinned.iter().position(|u| *u == uri) {
                    self.s.pinned.remove(i);
                    self.toast("Unpinned", ToastKind::Info);
                } else {
                    self.s.pinned.insert(0, uri);
                    self.toast("Pinned to the top of Your Library", ToastKind::Success);
                }
                self.dirty = true;
            }
            Action::SetOverlay(o) => self.overlay = o,
            Action::ToggleSide(side) => {
                self.side = if self.side == side { Side::None } else { side };
            }
            Action::OpenModal(f) => self.modal = Some(f()),
            Action::NewPlaylistWith(uris) => {
                self.modal = Some(Modal::CreatePlaylist {
                    name: String::new(),
                    description: String::new(),
                    public: false,
                    add: uris,
                    busy: None,
                })
            }
            Action::AddToPlaylistPicker(uris) => self.modal = Some(Modal::AddToPlaylist { uris, filter: String::new() }),
            Action::ConfirmRemove(uri, name) => self.modal = Some(Modal::ConfirmRemove { uri, name, busy: None }),
            Action::Mini(on) => self.set_mini(ctx, on),
            Action::MiniLayout => {
                self.s.mini_card = !self.s.mini_card;
                self.dirty = true;
                self.mini_at = Instant::now();
                self.apply_mini_size(ctx);
            }
            Action::Reconnect => {
                self.client_id_input = self.s.client_id.clone();
                self.begin_sign_in(ctx);
                if let Some(e) = self.auth_error.take() {
                    self.toast(e, ToastKind::Error);
                } else {
                    self.toast("Approve Rustify in your browser to finish reconnecting.", ToastKind::Info);
                }
            }
            Action::StartRadio(seed) => self.start_radio(ctx, *seed),
            Action::FixIt => self.fix_it(ctx),
            Action::Report => self.modal = Some(Modal::Report { text: self.report_text(), crashed: false }),
            Action::CheckForUpdate => {
                if matches!(self.update, crate::update::State::Idle) {
                    self.check_for_update(ctx, true);
                }
                self.modal = Some(Modal::Update);
            }
            Action::MiniPin => {
                self.s.mini_pinned = !self.s.mini_pinned;
                self.dirty = true;
                let level = if self.s.mini_pinned { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            }
            Action::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Action::SignOut => self.sign_out(None),
            _ => {}
        }
    }

    fn set_mini(&mut self, ctx: &egui::Context, on: bool) {
        if on == self.mini {
            return;
        }
        self.mini = on;
        // Both directions fade in: the mini player via `mini_at`, the full layout via `route_at`.
        self.mini_at = Instant::now();
        self.route_at = Instant::now();
        if on {
            self.pre_mini_size = Some(ctx.content_rect().size() * ctx.zoom_factor());
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.apply_mini_size(ctx);
            if self.s.mini_pinned {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(940.0, 600.0)));
            let size = self.pre_mini_size.take().unwrap_or(egui::vec2(1320.0, 840.0));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.max(egui::vec2(940.0, 600.0))));
        }
    }

    fn apply_mini_size(&self, ctx: &egui::Context) {
        let (min, size) = if self.s.mini_card { (egui::vec2(280.0, 400.0), egui::vec2(320.0, 470.0)) } else { (egui::vec2(380.0, 150.0), egui::vec2(470.0, 164.0)) };
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size * ctx.zoom_factor()));
    }

    pub fn refresh_route(&mut self, ctx: &egui::Context, sp: &Arc<Spotify>) {
        match self.route.clone() {
            Route::Home => {
                self.store.recent = None;
                self.store.top_artists.clear();
                self.store.top_tracks.clear();
            }
            Route::Library => {
                self.store.playlists = Some(Pager::start(sp, ctx, "/me/playlists?limit=50".into(), None));
                self.store.albums = Some(Pager::start(sp, ctx, "/me/albums?limit=50".into(), None));
                self.store.artists = Some(Pager::start(sp, ctx, "/me/following?type=artist&limit=50".into(), Some("artists")));
                self.store.shows = Some(Pager::start(sp, ctx, "/me/shows?limit=50".into(), None));
            }
            Route::Liked => self.store.liked = Some(Pager::start(sp, ctx, "/me/tracks?limit=50".into(), None)),
            Route::Playlist(id) => {
                self.store.playlist.remove(&id);
                self.store.playlist_items.remove(&id);
            }
            Route::Album(id) => {
                self.store.album.remove(&id);
                self.store.album_tracks.remove(&id);
            }
            Route::Artist(id) => {
                self.store.artist.remove(&id);
                self.store.artist_albums.remove(&id);
            }
            Route::Show(id) => {
                self.store.show.remove(&id);
                self.store.show_episodes.remove(&id);
            }
            Route::Top => {
                self.store.top_artists.clear();
                self.store.top_tracks.clear();
            }
            Route::Search => self.store.search.clear(),
            _ => {}
        }
    }

    // ---------------------------------------------------------------------------------------
    // Background bookkeeping

    fn tick(&mut self, ctx: &egui::Context) {
        // Sign-in completion.
        if let Some(si) = &self.sign_in
            && let Some(r) = si.promise.ready() {
                match r {
                    Ok(token) => {
                        let token = token.clone();
                        self.s.onboarding_done = true;
                        self.dirty = true;
                        self.start_session(ctx, token);
                        self.toast("Connected to Spotify", ToastKind::Success);
                    }
                    Err(e) => {
                        let e = e.clone();
                        if self.sp.is_some() {
                            self.toast(e.clone(), ToastKind::Error);
                        }
                        self.auth_error = Some(e);
                    }
                }
                self.sign_in = None;
            }

        self.track_listening();
        self.tick_system_media();
        self.tick_scrobbling();
        self.tick_radio();
        self.tick_local();
        self.tick_update(ctx);
        self.tick_endless(ctx);
        if self.free_mode() {
            self.tick_free(ctx);
        } else if let Some(sp) = self.sp.clone() {
            if !self.tick_spotify(ctx, &sp) {
                return;
            }
        } else {
            return;
        }
        self.tick_common(ctx);
    }

    /// Free-mode bookkeeping: the local player feeds the shared playback state.
    fn tick_free(&mut self, ctx: &egui::Context) {
        let shield = self.shield.clone();
        self.local.tick(ctx, &shield);
        let swaps = std::mem::take(&mut self.local.swaps);
        if !swaps.is_empty() {
            for (old, new) in &swaps {
                let lists = self.free_lib.playlists.iter_mut().map(|p| &mut p.tracks).chain([&mut self.free_lib.liked]);
                for t in lists.flatten().filter(|t| t.uri() == *old) {
                    *t = new.clone();
                }
                self.free_tracks.insert(new.uri(), new.clone());
                self.register_free(std::slice::from_ref(new));
            }
            self.save_free_lib();
            self.toast("That upload doesn't play any more, so Rustify switched to another one.", ToastKind::Info);
        }
        let retrying = self.resume_watch.is_some_and(|(_, n)| n < 4);
        for e in std::mem::take(&mut self.local.errors) {
            // A start-up resume that fails (no network yet) is retried quietly.
            if !retrying {
                self.toast(e, ToastKind::Error);
            }
        }
        // Volume set through the shared controls (slider, number box, keys).
        if let Some(v) = self.player.volume_target.take() {
            self.local.set_volume(v);
            if v > 0 {
                self.player.last_volume = Some(v);
            }
            self.s.free_volume = v;
            self.dirty = true;
        }
        // Remember the song for start-up resume; resume it once when started with Windows.
        if let Some(t) = self.local.current()
            && self.s.last_free.as_ref().is_none_or(|(l, _)| l.uri() != t.uri()) {
                self.s.last_free = Some((t.clone(), self.local.context.clone().filter(|_| self.local.from_context())));
                self.dirty = true;
            }
        let resume_now = std::mem::take(&mut self.resume_pending) && self.local.current().is_none();
        let retry = match self.resume_watch {
            Some(_) if self.local.is_playing() && !self.local.is_loading() && self.local.progress_ms() > 0 => {
                self.resume_watch = None;
                false
            }
            Some((at, n)) if at.elapsed() > Duration::from_secs(6) && !self.local.is_loading() => {
                if n >= 4 {
                    self.resume_watch = None;
                    self.toast("Couldn't resume your last song. Check your connection.", ToastKind::Error);
                    false
                } else {
                    self.resume_watch = Some((Instant::now(), n + 1));
                    true
                }
            }
            _ => false,
        };
        if (resume_now || retry)
            && let Some((t, context)) = self.s.last_free.clone() {
                if resume_now {
                    self.resume_watch = Some((Instant::now(), 0));
                }
                self.register_free(std::slice::from_ref(&t));
                let req = match context {
                    Some(c) => PlayRequest { context_uri: Some(c), offset_uri: Some(t.uri()), ..Default::default() },
                    None => PlayRequest { uris: vec![t.uri()], ..Default::default() },
                };
                self.play_free(ctx, req);
            }
        self.player.state = self.local.state();
        self.player.fetched_at = Instant::now();
        self.player.has_polled = true;
        self.player.poll_error = None;
        self.player.pending_seek = None;
        if self.local.is_loading() {
            self.wants_anim = true;
        }
        // Free search (debounced query is updated in tick_common).
        if !self.search_query.is_empty() {
            let key = self.search_query.clone();
            if !self.free_results.contains_key(&key) {
                let q = self.search_query.clone();
                self.free_results.insert(key, spawn(ctx, move || free::search(&shield, &q)));
                if self.free_results.len() > 30 {
                    self.free_results.clear();
                }
            }
        }
    }

    /// Play a free-mode request: a list of track URIs or a local playlist / liked context.
    fn play_free(&mut self, ctx: &egui::Context, req: PlayRequest) {
        let (list, context): (Vec<FreeTrack>, Option<String>) = match req.context_uri.as_deref() {
            Some("local:liked") => (self.free_lib.liked.clone(), Some("local:liked".into())),
            Some("local:playlist:files") => (self.local_files.clone(), Some("local:playlist:files".into())),
            Some(c) if c.starts_with("local:playlist:") => {
                let id = c.trim_start_matches("local:playlist:");
                (self.free_lib.playlist(id).map(|p| p.tracks.clone()).unwrap_or_default(), Some(c.to_string()))
            }
            _ => (req.uris.iter().filter_map(|u| self.free_tracks.get(u).cloned()).collect(), None),
        };
        // Full songs only (older libraries may still hold previews).
        let list: Vec<FreeTrack> = list.into_iter().filter(|t| !t.preview).collect();
        if list.is_empty() {
            self.toast("Nothing to play here yet.", ToastKind::Info);
            return;
        }
        let start = req
            .offset_uri
            .as_ref()
            .and_then(|u| list.iter().position(|t| t.uri() == *u))
            .or(req.offset_position.map(|p| p as usize))
            .unwrap_or(0);
        if let Some(on) = req.shuffle {
            self.local.shuffle = on;
        }
        self.local.recent = self.history.plays.iter().rev().take(60).map(|p| p.uri.clone()).collect();
        let shield = self.shield.clone();
        self.local.play_list(ctx, &shield, list, start, context);
        if let Some(ms) = req.position_ms {
            self.local.start_from(ms);
        }
    }

    /// Free-mode actions. Returns the action back when it isn't mode-specific.
    fn run_free(&mut self, ctx: &egui::Context, a: Action) -> Option<Action> {
        let shield = self.shield.clone();
        match a {
            Action::Play(req) => self.play_free(ctx, req),
            Action::TogglePlay => self.local.toggle(ctx, &shield),
            Action::JumpTo(i, _) => self.local.jump(ctx, &shield, i),
            Action::Next => self.local.next(ctx, &shield, false),
            Action::Prev => self.local.prev(ctx, &shield),
            Action::SeekTo(ms) => self.local.seek(ms),
            Action::SeekBy(d) => {
                let ms = (self.local.progress_ms() as i64 + d).max(0) as u64;
                self.local.seek(ms);
            }
            Action::VolumeBy(d) => self.player.set_volume((self.local.volume as i32 + d).clamp(0, 100) as u32),
            Action::ToggleMute => {
                let v = if self.local.volume > 0 { 0 } else { self.player.last_volume.unwrap_or(60).max(10) };
                self.player.set_volume(v);
            }
            Action::ToggleShuffle => {
                let on = !self.local.shuffle;
                self.local.set_shuffle(on);
            }
            Action::CycleRepeat => {
                self.local.repeat = match self.local.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                }
            }
            Action::Transfer(_) => self.toast("Free mode plays on this computer.", ToastKind::Info),
            Action::AddToQueue(uri, name) => {
                if let Some(t) = self.free_tracks.get(&uri).cloned() {
                    self.local.up_next.push(t);
                    self.toast(format!("Added “{name}” to queue"), ToastKind::Success);
                }
            }
            Action::SetSaved { uris, save, label, .. } => {
                for u in &uris {
                    if save {
                        if let Some(t) = self.free_tracks.get(u).cloned().filter(|_| !self.free_lib.is_liked(u)) {
                            self.free_lib.liked.insert(0, t);
                        }
                    } else {
                        self.free_lib.liked.retain(|t| t.uri() != *u);
                    }
                    self.store.saved.insert(u.clone(), save);
                }
                self.save_free_lib();
                self.toast(label, ToastKind::Success);
            }
            Action::AddToPlaylist { playlist_id, playlist_name, uris } => {
                let tracks: Vec<FreeTrack> = uris.iter().filter_map(|u| self.free_tracks.get(u).cloned()).collect();
                if let Some(p) = self.free_lib.playlist_mut(&playlist_id) {
                    for t in tracks {
                        if !p.tracks.iter().any(|x| x.uri() == t.uri()) {
                            p.tracks.push(t);
                        }
                    }
                    self.save_free_lib();
                    self.toast(format!("Added to {playlist_name}"), ToastKind::Success);
                }
            }
            Action::RemoveFromPlaylist { playlist_id, uris, .. } => {
                if let Some(p) = self.free_lib.playlist_mut(&playlist_id) {
                    p.tracks.retain(|t| !uris.contains(&t.uri()));
                    self.save_free_lib();
                    self.toast("Removed from playlist", ToastKind::Success);
                }
            }
            Action::CopyLink(uri) => match self.free_tracks.get(&uri).map(|t| t.link.clone()).filter(|l| !l.is_empty()) {
                Some(link) => {
                    ctx.copy_text(link);
                    self.toast("Link copied", ToastKind::Success);
                }
                None => self.toast("No link for this song.", ToastKind::Info),
            },
            Action::OpenExternal(target) if target.starts_with("audius:") || target.starts_with("deezer:") => {
                if let Some(link) = self.free_tracks.get(&target).map(|t| t.link.clone()).filter(|l| !l.is_empty()) {
                    let _ = crate::platform::open_url(&link);
                }
            }
            Action::EditPlaylist(id) => {
                if let Some(p) = self.free_lib.playlist(&id) {
                    self.modal = Some(Modal::EditPlaylist { id, name: p.name.clone(), description: p.description.clone(), public: false, busy: None });
                }
            }
            Action::Refresh => {
                self.free_results.clear();
                self.free_trending = None;
            }
            Action::SignOut => {}
            other => return Some(other),
        }
        None
    }

    /// Keep Discord's "Listening to Rustify" status in step (only on real changes).
    fn tick_discord(&mut self) {
        let enabled = self.s.discord_rpc && crate::discord::valid_app_id(&self.s.discord_app_id);
        match (&self.discord, enabled) {
            (Some((id, tx)), true) if *id != self.s.discord_app_id => {
                let _ = tx.send(crate::discord::Msg::Stop);
                self.discord = None;
            }
            (Some((_, tx)), false) => {
                let _ = tx.send(crate::discord::Msg::Stop);
                self.discord = None;
                self.discord_key = None;
                return;
            }
            (None, true) => {
                self.discord = Some((self.s.discord_app_id.clone(), crate::discord::spawn(self.s.discord_app_id.clone())));
                self.discord_key = None;
            }
            _ => {}
        }
        let Some((_, tx)) = &self.discord else { return };
        let now_ms = auth::now_secs() as i64 * 1000;
        let item = self.player.item().cloned();
        let playing = self.player.is_playing();
        let start = now_ms - self.player.progress_ms() as i64;
        let key = item.as_ref().map(|t| (t.uri.clone(), playing, start / 3000));
        if key == self.discord_key {
            return;
        }
        self.discord_key = key;
        let presence = item.map(|t| crate::discord::Presence {
            title: t.name.clone(),
            artist: t.artist_line(),
            album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            image: t.image(300).map(str::to_owned),
            span: playing.then(|| (start, start + t.duration_ms as i64)),
        });
        let _ = tx.send(crate::discord::Msg::Set(presence));
    }

    /// Start importing a link or pasted list (Free mode → local playlist, Spotify mode → Spotify playlist).
    pub fn start_import(&mut self, ctx: &egui::Context, text: String, name: Option<String>) -> ImportJob {
        let progress = Arc::new(free::Progress::default());
        let (p2, shield, sp) = (progress.clone(), self.shield.clone(), self.sp.clone());
        let free_mode = self.free_mode();
        let promise = spawn(ctx, move || {
            if free_mode {
                return free::import(&shield, sp.as_deref(), &text, &p2).map(|mut imp| {
                    if let Some(n) = name {
                        imp.name = n;
                    }
                    ImportOutcome::Local(imp)
                });
            }
            let sp = sp.ok_or("Connect Spotify first.")?;
            let (name_from_source, wanted) = match free::collect(&shield, Some(&sp), &text, &p2)? {
                free::Collected::Wanted(n, w) => (n, w),
                free::Collected::Ready(n, tracks) | free::Collected::ReadyWithGaps(n, tracks, _) => (
                    n,
                    tracks.iter().map(|t| free::Wanted { title: t.title.clone(), artist: t.artist.clone(), isrc: None, duration_ms: t.duration_ms }).collect(),
                ),
            };
            let name = name.unwrap_or(name_from_source);
            let (uris, missing) = free::match_all(&wanted, &p2, |w| free::spotify_match(&sp, w));
            if uris.is_empty() {
                return Err("None of those songs were found on Spotify.".into());
            }
            let playlist = sp.create_playlist(&name, "Imported with Rustify", false).map_err(|e| e.to_string())?;
            sp.add_to_playlist(&playlist.id, &uris).map_err(|e| e.to_string())?;
            Ok(ImportOutcome::Spotify { playlist, added: uris.len(), missing })
        });
        ImportJob { progress, promise }
    }

    /// Spotify-mode bookkeeping. Returns false when the session ended.
    fn tick_spotify(&mut self, ctx: &egui::Context, sp: &Arc<Spotify>) -> bool {
        let sp = sp.clone();
        self.sync_spotify_history(ctx, &sp);
        // Rewind season: have Spotify's six-month top lists ready for its last slides.
        if crate::history::rewind_available(chrono::Local::now().date_naive()).is_some() {
            let r = crate::api::TimeRange::Medium;
            self.store.top_artists.entry(r).or_insert_with(|| {
                let s = sp.clone();
                spawn(ctx, move || s.top_artists(r))
            });
            self.store.top_tracks.entry(r).or_insert_with(|| {
                let s = sp.clone();
                spawn(ctx, move || s.top_tracks(r))
            });
        }
        // Started with Windows: carry on with the last song, on this PC.
        // (Wait for the in-app player first, so the song resumes there rather than in the Spotify app.)
        let web_starting = self.web_state == crate::webplayer::WebState::Starting && self.web_started.elapsed() < Duration::from_secs(25);
        let mut resume = false;
        // (And for the connection: right after sign-in Windows is often still offline.)
        let online = self.player.has_polled && self.player.poll_error.is_none();
        if self.resume_pending && online && !web_starting {
            self.resume_pending = false;
            if !self.player.is_playing() {
                resume = true;
                self.resume_watch = Some((Instant::now(), 0));
            }
        }
        // A fresh player can accept the request and still sit at 0:00, and right after sign-in the
        // network may not be up yet: check, and try again a few times.
        if let Some((at, n)) = self.resume_watch {
            let busy = self.player.pending(CmdKind::Play) || self.player.pending(CmdKind::Transfer);
            let sounding = self.player.is_playing() && (!crate::player::in_app_only() || self.player.engine_playing() || self.player.device().is_some_and(|d| d.id != crate::player::in_app_device()));
            if sounding && self.player.progress_ms() > 1500 {
                self.resume_watch = None;
            } else if !busy && online && !web_starting && at.elapsed() > Duration::from_secs(8) {
                if n >= 6 {
                    self.resume_watch = None;
                    self.toast("Couldn't carry on with your last song. Press play to try again.", ToastKind::Error);
                } else {
                    self.resume_watch = Some((Instant::now(), n + 1));
                    resume = true;
                }
            }
        }
        if resume {
            self.resume_last(&sp, ctx);
        }
        // Remember the song (and roughly where in it) and the in-app player's volume for next time.
        // (Not before the start-up resume is done: Spotify first reports where the last session ended.)
        if let Some(st) = &self.player.state
            && !self.resume_pending && self.resume_watch.is_none() {
            if let Some(item) = &st.item {
                let pos = resume_point(self.player.progress_ms(), item.duration_ms);
                let context = st.context.as_ref().map(|c| c.uri.clone());
                if self.s.last_spotify.as_ref().is_none_or(|(u, c, p)| *u != item.uri || *c != context || (st.is_playing && pos.abs_diff(*p) > 20_000)) {
                    self.s.last_spotify = Some((item.uri.clone(), context, pos));
                    self.dirty = true;
                }
            }
        }
        // Session validity (first request result).
        if let Some(Some(Err(e))) = self.store.me.as_ref().map(|p| p.ready()) {
            match e {
                ApiError::SessionExpired => {
                    self.sign_out(Some(e.to_string()));
                    return false;
                }
                ApiError::Network(_)
                    // Retry profile later; the offline banner explains.
                    if self.last_lib_sync.elapsed() > Duration::from_secs(5) => {
                        let sp2 = sp.clone();
                        self.store.me = Some(spawn(ctx, move || sp2.me()));
                        self.last_lib_sync = Instant::now();
                    }
                _ => {}
            }
        }

        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if self.player.tick(&sp, ctx, focused) {
            self.on_track_change(ctx);
        }
        if let Some(ApiError::SessionExpired) = &self.player.poll_error {
            self.sign_out(Some(auth::REVOKED.into()));
            return false;
        }
        for ev in std::mem::take(&mut self.player.events) {
            match ev {
                PlayerEvent::Error(_, e) if e.reason() == "PREMIUM_REQUIRED" && !self.premium_prompted => {
                    self.premium_prompted = true;
                    self.modal = Some(Modal::PremiumPrompt);
                }
                // Rustify's own player needs a reconnect: offer it right away rather than a dead end.
                PlayerEvent::Error(_, _) if matches!(self.web_state, crate::webplayer::WebState::Failed(_, true)) && self.modal.is_none() => {
                    self.modal = Some(Modal::InAppReconnect);
                }
                PlayerEvent::Error(label, e) => self.toast(format!("{label}. {e}"), ToastKind::Error),
                PlayerEvent::Info(t) => self.toast(t, ToastKind::Success),
                PlayerEvent::NeedDevice => {
                    self.toast("No active device. Choose where to play.", ToastKind::Info);
                    self.player.refresh_devices(&sp, ctx);
                    self.modal = Some(Modal::Devices);
                }
            }
        }
        self.store.tick(&sp, ctx);
        if self.last_lib_sync.elapsed() > Duration::from_secs(3) {
            self.store.mark_library_saved();
            self.last_lib_sync = Instant::now();
        }
        self.finish_saves(ctx, &sp);
        if let Some(id) = self.pending_edit_open.clone() {
            match self.store.playlist.get(&id).and_then(|p| p.ready()) {
                Some(Ok(_)) => {
                    self.pending_edit_open = None;
                    self.actions.push(Action::EditPlaylist(id));
                }
                Some(Err(e)) => {
                    self.pending_edit_open = None;
                    let msg = format!("Couldn't load the playlist. {e}");
                    self.toast(msg, ToastKind::Error);
                }
                None => {}
            }
        }

        // Track the current item's saved state.
        if let Some(uri) = self.player.item().map(|t| t.uri.clone()) {
            self.store.want_saved(&uri);
        }

        // Spotify search (debounced query is updated in tick_common).
        if !self.search_query.is_empty() && parse_spotify_link(&self.search_query).is_none() {
            let key = format!("{}|{}", self.search_filter.types(), self.search_query);
            if !self.store.search.contains_key(&key) {
                let (sp2, q, types) = (sp.clone(), self.search_query.clone(), self.search_filter.types());
                self.store.search.insert(key, spawn(ctx, move || sp2.search(&q, types)));
                if self.store.search.len() > 40 {
                    self.store.search.clear();
                }
            }
        }
        true
    }

    /// Bookkeeping shared by both modes: lyrics, colours, artwork memory, search input, settings.
    /// Settings of the marketplace changed: everything that follows them hears about it.
    pub fn market_changed(&mut self) {
        self.s.market.apply();
        self.local.market = self.s.market.clone();
        self.dirty = true;
    }

    /// A song the user picked by hand plays, whatever the skip rules say.
    fn note_picks(&mut self, a: &Action) {
        match a {
            Action::Play(r) => {
                self.market.skipped = 0;
                let one = r.offset_uri.clone().or_else(|| (r.offset_position.is_none() && r.context_uri.is_none()).then(|| r.uris.first().cloned()).flatten());
                match one {
                    Some(u) => self.market.picked.push_back(u),
                    None if r.offset_position.is_some() => self.market.picking = Some(Instant::now()),
                    None => {}
                }
                self.market.seen.clear();
            }
            Action::AddToQueue(u, _) => self.market.picked.push_back(u.clone()),
            Action::JumpTo(_, t) => self.market.picked.push_back(t.uri.clone()),
            Action::Prev => self.market.picking = Some(Instant::now()),
            _ => {}
        }
        while self.market.picked.len() > 50 {
            self.market.picked.pop_front();
        }
    }

    /// Marketplace extensions that follow the music.
    fn tick_market(&mut self, ctx: &egui::Context) {
        let mut m = std::mem::take(&mut self.market);
        self.follow_music(ctx, &mut m);
        self.market = m;
    }

    fn follow_music(&mut self, ctx: &egui::Context, m: &mut MarketRun) {
        use crate::market::Ext;
        if self.s.market.count() == 0 || self.player.guessed_uri().is_some() {
            return;
        }
        let Some(t) = self.player.item().filter(|t| !t.is_episode()).cloned() else { return };
        if m.seen != t.uri {
            m.seen = t.uri.clone();
            (m.tasted, m.cuts, m.loop_a, m.loop_b) = (false, None, None, None);
            m.cut.clear();
            if m.picking.take().is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
                m.picked.push_back(t.uri.clone());
            }
            match self.s.market.skips(&t).filter(|_| !m.picked.contains(&t.uri)) {
                // (A whole list of songs to skip: stop after a while and just play.)
                Some(why) if m.skipped < 20 => {
                    m.skipped += 1;
                    self.toast(format!("Skipped “{}”: {why}", t.name), ToastKind::Info);
                    self.act(Action::Next);
                    return;
                }
                _ => m.skipped = 0,
            }
            if self.s.market.has(Ext::Cuts)
                && let Some(id) = t.uri.strip_prefix("youtube:track:")
            {
                let (shield, id) = (self.shield.clone(), id.to_string());
                m.cuts = Some(spawn(ctx, move || crate::market::cuts(&shield, &id)));
            }
        }
        if !self.player.is_playing() || self.player.seek_drag.is_some() || self.free_mode() && self.local.is_loading() {
            return;
        }
        let (pos, dur) = (self.player.progress_ms(), self.player.duration_ms());
        let wake = |at: u64| ctx.request_repaint_after(Duration::from_millis(at.saturating_sub(pos).max(20)));
        if let (Some(a), Some(b)) = (m.loop_a, m.loop_b) {
            // (Well past the end: the user went there on purpose.)
            if pos >= b && pos < b + 4000 || pos + 700 >= dur && b + 700 >= dur {
                self.act(Action::SeekTo(a));
                return;
            }
            if pos < b {
                wake(b);
            }
        }
        if let Some(Ok(cuts)) = m.cuts.as_ref().and_then(|p| p.ready()) {
            // Each part is skipped once; going back into it plays it.
            m.cut.retain(|a| a + 300 < pos);
            if let Some((a, b)) = cuts.iter().copied().find(|(a, b)| pos >= *a && pos + 300 < *b && !m.cut.contains(a)) {
                m.cut.push(a);
                let end = b + 1500 >= dur;
                self.toast("Skipped a part that isn't music", ToastKind::Info);
                self.act(if end { Action::Next } else { Action::SeekTo(b) });
                return;
            }
            if let Some((a, _)) = cuts.iter().find(|(a, _)| *a > pos) {
                wake(*a);
            }
        }
        if self.s.market.has(Ext::SkipAfter) && !m.tasted {
            let end = self.s.market.skip_after_s as u64 * 1000;
            if pos >= end {
                // (Far past it: the user jumped there to hear more.)
                m.tasted = true;
                if pos < end + 4000 && dur > end + 5000 {
                    self.act(Action::Next);
                }
            } else {
                wake(end);
            }
        }
    }

    /// Trash bin: this song (or everything by its artist) never plays again.
    pub fn trash(&mut self, t: &Track, whole_artist: bool) {
        let artist = t.artists.first().map(|a| a.name.clone()).unwrap_or_default();
        self.toast(format!("{} won't play any more", if whole_artist { &artist } else { &t.name }), ToastKind::Success);
        self.market.picked.retain(|u| *u != t.uri);
        self.s.market.trash.push(crate::market::Banned { uri: t.uri.clone(), title: t.name.clone(), artist, whole_artist });
        self.market_changed();
        if self.player.item().is_some_and(|c| self.s.market.skips(c).is_some()) {
            self.act(Action::Next);
        }
    }

    /// Play a bookmarked moment.
    pub fn open_bookmark(&mut self, b: &crate::market::Bookmark) {
        if self.player.item().is_some_and(|t| t.uri == b.uri) {
            self.act(Action::SeekTo(b.ms));
        } else {
            if let Some(s) = &b.song {
                self.register_free(std::slice::from_ref(s));
            }
            self.act(Action::Play(PlayRequest { uris: vec![b.uri.clone()], position_ms: Some(b.ms), ..Default::default() }));
        }
    }

    fn tick_common(&mut self, ctx: &egui::Context) {
        self.tick_market(ctx);
        self.tick_ytdlp_setup();
        // Lyrics: fetched only while a lyrics view is open (no listening data leaves otherwise).
        if self.lyrics_wanted && self.s.lyrics_enabled
            && let Some(t) = self.player.item().filter(|t| !t.is_episode() && !t.preview && (t.duration_ms > 0 || !self.local.is_loading())) {
                let id = t.uri.clone();
                if self.lyrics.as_ref().map(|(i, _)| i != &id).unwrap_or(true) {
                    let (title, artist, album, dur) = (
                        t.name.clone(),
                        t.artists.first().map(|a| a.name.clone()).unwrap_or_default(),
                        t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                        t.duration_ms,
                    );
                    let shield = self.shield.clone();
                    self.lyrics = Some((id, spawn(ctx, move || lyrics::fetch(&shield, &title, &artist, &album, dur))));
                }
            }
        if self.lyrics_wanted {
            self.tick_lyric_extras(ctx);
        }
        self.lyrics_wanted = false;

        // Album-art tint, eased toward the current artwork's colour.
        let cover = self.player.item().and_then(|t| t.image(64).map(str::to_owned)).and_then(|u| self.color_for(ctx, &u)).filter(|_| self.s.dynamic_colors || self.s.cover_theme);
        // The whole app in the cover's colours: eased in, and back out when nothing plays.
        let want = if self.s.cover_theme && cover.is_some() { 1.0 } else { 0.0 };
        if self.cover_k != want {
            let step = if self.s.animations { 0.06 } else { 1.0 };
            self.cover_k = if want > self.cover_k { (self.cover_k + step).min(want) } else { (self.cover_k - step).max(want) };
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let target = cover.unwrap_or(self.base_pal.accent2);
        if self.tint != target {
            let k = if self.s.animations { 0.08 } else { 1.0 };
            self.tint = theme::ease_color(self.tint, target, k);
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // Artwork texture GC: drop textures not drawn for two minutes once many are loaded.
        if self.last_art_gc.elapsed() > Duration::from_secs(20) {
            self.last_art_gc = Instant::now();
            if self.art_seen.len() > 400 {
                let stale: Vec<String> = self
                    .art_seen
                    .iter()
                    .filter(|(_, t)| t.elapsed() > Duration::from_secs(120))
                    .map(|(u, _)| u.clone())
                    .collect();
                for u in stale {
                    ctx.forget_image(&u);
                    self.art_seen.remove(&u);
                }
            }
        }

        // Debounced search.
        if self.search_live.trim() != self.search_query
            && self.search_edited.elapsed() > Duration::from_millis(260)
        {
            self.search_query = self.search_live.trim().to_string();
        }

        self.tick_discord();

        let was = (self.player.is_playing(), ctx.input(|i| i.viewport().minimized.unwrap_or(false)));
        // (Not while a resume is still on its way: another crash should try it again.)
        if self.s.was != was && !self.resume_pending && self.resume_watch.is_none() {
            self.s.was = was;
            self.dirty = true;
        }
        // Settings persistence (debounced).
        if self.dirty && self.last_save.elapsed() > Duration::from_millis(600) {
            self.flush_settings();
        }
    }

    pub fn flush_settings(&mut self) {
        self.s.shield = self.shield.settings.read().clone();
        if let Err(e) = self.s.save() {
            self.toast(format!("Couldn't save preferences: {e}"), ToastKind::Error);
        }
        self.dirty = false;
        self.last_save = Instant::now();
    }

    fn on_track_change(&mut self, ctx: &egui::Context) {
        if (self.side == Side::Queue || self.overlay != Overlay::None)
            && let Some(sp) = self.sp.clone() {
                self.player.refresh_queue(&sp, ctx);
            }
    }

    /// Dominant colour of an image (cached; computed off-thread).
    pub fn color_for(&mut self, ctx: &egui::Context, url: &str) -> Option<Color32> {
        if !self.colors.contains_key(url) {
            let (u, shield) = (url.to_string(), self.shield.clone());
            self.colors.insert(url.to_string(), spawn(ctx, move || net::fetch_art(&shield, &u).ok().and_then(|b| net::dominant_color(&b))));
        }
        self.colors
            .get(url)
            .and_then(|p| p.ready())
            .and_then(|c| *c)
            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
    }

    /// Main colours of an image (cached; computed off-thread).
/// Keeps the blurred-cover background in step with `url`; returns true once one is shown.
    pub fn cover_background(&mut self, ctx: &egui::Context, url: &str) -> bool {
        if self.cover_bg.as_ref().is_none_or(|(u, _)| u != url) && self.cover_bg_job.as_ref().is_none_or(|(u, _)| u != url) {
            let (u, shield) = (url.to_string(), self.shield.clone());
            self.cover_bg_job = Some((url.to_string(), spawn(ctx, move || net::fetch_art(&shield, &u).ok().and_then(|b| net::blurred_cover(&b)))));
        }
        if let Some((u, job)) = &self.cover_bg_job
            && let Some(done) = job.ready() {
                let u = u.clone();
                if let Some((n, rgb)) = done {
                    let img = egui::ColorImage::from_rgb([*n, *n], rgb);
                    let tex = ctx.load_texture("cover-bg", img, egui::TextureOptions::LINEAR);
                    let now = ctx.input(|i| i.time);
                    self.cover_bg_prev = self.cover_bg.take().map(|(_, t)| (t, now));
                    self.cover_bg = Some((u, tex));
                }
                self.cover_bg_job = None;
            }
        self.cover_bg.as_ref().is_some_and(|(u, _)| u == url)
    }

    pub fn palette_for(&mut self, ctx: &egui::Context, url: &str) -> Option<Vec<Color32>> {
        if !self.palettes.contains_key(url) {
            if self.palettes.len() > 64 {
                self.palettes.clear();
            }
            let (u, shield) = (url.to_string(), self.shield.clone());
            self.palettes.insert(url.to_string(), spawn(ctx, move || net::fetch_art(&shield, &u).map(|b| net::palette(&b, 5)).unwrap_or_default()));
        }
        self.palettes
            .get(url)
            .and_then(|p| p.ready())
            .filter(|v| !v.is_empty())
            .map(|v| v.iter().map(|[r, g, b]| Color32::from_rgb(*r, *g, *b)).collect())
    }

    fn finish_saves(&mut self, ctx: &egui::Context, sp: &Arc<Spotify>) {
        let mut i = 0;
        while i < self.pending_saves.len() {
            if self.pending_saves[i].promise.ready().is_none() {
                i += 1;
                continue;
            }
            let ps = self.pending_saves.remove(i);
            for u in &ps.uris {
                self.store.saved_busy.remove(u);
            }
            match ps.promise.ready().unwrap() {
                Ok(()) => {
                    for u in &ps.uris {
                        self.store.saved.insert(u.clone(), ps.save);
                    }
                    self.apply_library_change(ctx, sp, &ps);
                    self.toast(ps.label.clone(), ToastKind::Success);
                }
                Err(e) => self.toast(format!("Couldn't update your library. {e}"), ToastKind::Error),
            }
        }
        let mut i = 0;
        while i < self.pending_edits.len() {
            if self.pending_edits[i].promise.ready().is_none() {
                i += 1;
                continue;
            }
            let pe = self.pending_edits.remove(i);
            match pe.promise.ready().unwrap() {
                Ok(()) => {
                    self.store.playlist.remove(&pe.playlist_id);
                    self.store.playlist_items.remove(&pe.playlist_id);
                    self.store.playlists = Some(Pager::start(sp, ctx, "/me/playlists?limit=50".into(), None));
                    self.toast(pe.label, ToastKind::Success);
                }
                Err(e) => self.toast(format!("Couldn't change the playlist. {e}"), ToastKind::Error),
            }
        }
    }

    /// Keep local library lists in step with a confirmed save/remove (no full reload).
    fn apply_library_change(&mut self, ctx: &egui::Context, sp: &Arc<Spotify>, ps: &PendingSave) {
        let kind = ps.uris.first().map(|u| u.split(':').nth(1).unwrap_or("").to_string()).unwrap_or_default();
        match kind.as_str() {
            "track" | "episode" => {
                if let Some(liked) = &self.store.liked {
                    let mut l = liked.lock();
                    if ps.save {
                        if let Some(t) = &ps.track {
                            l.items.insert(0, PlaylistItem { added_at: now_iso(), track: Some((**t).clone()), ..Default::default() });
                            l.total = l.total.map(|n| n + 1);
                        }
                    } else {
                        let before = l.items.len();
                        l.items.retain(|i| i.track().map(|t| !ps.uris.contains(&t.uri)).unwrap_or(true));
                        let removed = (before - l.items.len()) as u32;
                        l.total = l.total.map(|n| n.saturating_sub(removed));
                    }
                }
            }
            "playlist" => self.store.playlists = Some(Pager::start(sp, ctx, "/me/playlists?limit=50".into(), None)),
            "album" => self.store.albums = Some(Pager::start(sp, ctx, "/me/albums?limit=50".into(), None)),
            "artist" => self.store.artists = Some(Pager::start(sp, ctx, "/me/following?type=artist&limit=50".into(), Some("artists"))),
            "show" => self.store.shows = Some(Pager::start(sp, ctx, "/me/shows?limit=50".into(), None)),
            _ => {}
        }
    }

    // ---------------------------------------------------------------------------------------
    // Input

    fn setup_hotkeys(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        let _ = ctx;
        #[cfg(not(target_os = "android"))]
        {
        use global_hotkey::hotkey::{Code, HotKey};
            if !self.s.media_keys {
                self.hotkeys = None;
                self.hotkey_ids.clear();
                return;
            }
            match global_hotkey::GlobalHotKeyManager::new() {
                Ok(m) => {
                    let keys = [
                        (Code::MediaPlayPause, Action::TogglePlay),
                        (Code::MediaTrackNext, Action::Next),
                        (Code::MediaTrackPrevious, Action::Prev),
                    ];
                    let mut failed = Vec::new();
                    self.hotkey_ids.clear();
                    for (code, action) in keys {
                        let hk = HotKey::new(None, code);
                        match m.register(hk) {
                            Ok(()) => self.hotkey_ids.push((hk.id(), action)),
                            Err(_) => failed.push(format!("{code:?}")),
                        }
                    }
                    self.hotkey_error = (!failed.is_empty())
                        .then(|| format!("Another app already owns: {}", failed.join(", ")));
                    hotkey_events(ctx);
                    self.hotkeys = Some(m);
                }
                Err(e) => self.hotkey_error = Some(format!("Media keys unavailable: {e}")),
            }
    }
    }

    pub fn set_media_keys(&mut self, ctx: &egui::Context, on: bool) {
        self.s.media_keys = on;
        self.dirty = true;
        self.hotkeys = None; // dropping the manager unregisters
        self.setup_hotkeys(ctx);
    }

    /// Global shortcuts work whether or not the window is shown.
    fn take_hotkeys(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        let _ = ctx;
        #[cfg(not(target_os = "android"))]
        while let Ok(ev) = hotkey_events(ctx).lock().try_recv() {
            if ev.state == global_hotkey::HotKeyState::Pressed
                && let Some((_, a)) = self.hotkey_ids.iter().find(|(id, _)| *id == ev.id) {
                    self.actions.push(a.clone());
                }
        }
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        // Android's back button: close the player, else go back a page.
        if ctx.input(|i| i.key_pressed(egui::Key::BrowserBack)) && self.rewind.is_none() {
            if self.overlay != Overlay::None {
                self.actions.push(Action::SetOverlay(Overlay::None));
            } else if self.can_back() {
                self.actions.push(Action::Back);
            }
        }
        // The Rewind story uses Space, the arrows and Esc itself.
        if (self.sp.is_none() && !self.free_mode()) || self.rewind.is_some() {
            return;
        }
        // Only a text field takes the keys. A slider or button clicked before must not.
        let typing = ctx.text_edit_focused();
        let cmd = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let alt = Modifiers::ALT;
        let step = self.s.seek_step_secs as i64 * 1000;
        let vol = self.s.volume_step as i32;
        let mut acts = Vec::new();
        let number_keys = self.s.market.has(crate::market::Ext::NumberKeys) && self.modal.is_none() && self.player.duration_ms() > 0;
        let length = self.player.duration_ms();
        // egui's key matching ignores Shift, so the Shift variant must be checked first.
        let like_current = !typing && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::L));
        ctx.input_mut(|i| {
            // Work even while typing.
            if i.consume_key(cmd, Key::K) {
                acts.push(Action::OpenModal(|| Modal::Palette { query: String::new(), selected: 0 }));
            }
            if i.consume_key(cmd, Key::L) {
                acts.push(Action::Nav(Route::Search));
            }
            if i.consume_key(Modifiers::NONE, Key::F11) {
                acts.push(Action::Fullscreen);
            }
            if i.consume_key(cmd, Key::M) {
                acts.push(Action::Mini(!self.mini));
            }
            if i.consume_key(cmd, Key::Comma) {
                acts.push(Action::Nav(Route::Settings));
            }
            if i.consume_key(alt, Key::ArrowLeft) || i.pointer.button_pressed(egui::PointerButton::Extra1) {
                acts.push(Action::Back);
            }
            if i.consume_key(alt, Key::ArrowRight) || i.pointer.button_pressed(egui::PointerButton::Extra2) {
                acts.push(Action::Forward);
            }
            if i.consume_key(cmd, Key::Plus) || i.consume_key(cmd, Key::Equals) {
                self.s.ui_scale = (self.s.ui_scale + 0.1).min(1.6);
                self.dirty = true;
            }
            if i.consume_key(cmd, Key::Minus) {
                self.s.ui_scale = (self.s.ui_scale - 0.1).max(0.75);
                self.dirty = true;
            }
            if i.consume_key(cmd, Key::Num0) {
                self.s.ui_scale = 1.0;
                self.dirty = true;
            }
            if typing {
                return;
            }
            if i.consume_key(Modifiers::NONE, Key::Space) {
                acts.push(Action::TogglePlay);
            }
            if i.consume_key(cmd, Key::ArrowRight) {
                acts.push(Action::Next);
            }
            if i.consume_key(cmd, Key::ArrowLeft) {
                acts.push(Action::Prev);
            }
            if i.consume_key(shift, Key::ArrowRight) {
                acts.push(Action::SeekBy(step));
            }
            if i.consume_key(shift, Key::ArrowLeft) {
                acts.push(Action::SeekBy(-step));
            }
            // (After Ctrl, Alt and Shift: matching ignores Shift. A dialog keeps its arrows.)
            if self.modal.is_none() {
                if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                    acts.push(Action::SeekBy(step));
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                    acts.push(Action::SeekBy(-step));
                }
            }
            if i.consume_key(cmd, Key::ArrowUp) {
                acts.push(Action::VolumeBy(vol));
            }
            if i.consume_key(cmd, Key::ArrowDown) {
                acts.push(Action::VolumeBy(-vol));
            }
            if i.consume_key(cmd, Key::S) {
                acts.push(Action::ToggleShuffle);
            }
            if i.consume_key(cmd, Key::R) {
                acts.push(Action::CycleRepeat);
            }
            if i.consume_key(Modifiers::NONE, Key::Slash) {
                acts.push(Action::Nav(Route::Search));
            }
            if number_keys {
                let keys = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
                for (n, k) in keys.into_iter().enumerate() {
                    if i.consume_key(Modifiers::NONE, k) {
                        acts.push(Action::SeekTo(length * n as u64 / 10));
                    }
                }
            }
            if i.consume_key(Modifiers::NONE, Key::L) {
                acts.push(Action::ToggleSide(Side::Lyrics));
            }
            if i.consume_key(Modifiers::NONE, Key::Q) {
                acts.push(Action::ToggleSide(Side::Queue));
            }
            if i.consume_key(Modifiers::NONE, Key::F) {
                acts.push(Action::SetOverlay(Overlay::Lyrics));
            }
            if i.consume_key(Modifiers::NONE, Key::M) {
                acts.push(Action::ToggleMute);
            }
            if i.consume_key(shift, Key::Questionmark) || i.consume_key(Modifiers::NONE, Key::Questionmark) {
                acts.push(Action::OpenModal(|| Modal::Shortcuts));
            }
            // (A dialog closes itself with Escape: leave it the key.)
            if self.modal.is_none() && (self.overlay != Overlay::None || self.fullscreen) && i.consume_key(Modifiers::NONE, Key::Escape) {
                if self.overlay != Overlay::None {
                    acts.push(Action::SetOverlay(Overlay::None));
                } else if self.fullscreen {
                    acts.push(Action::Fullscreen);
                }
            }
        });
        if like_current {
            {
                if let Some(t) = self.player.item().cloned() {
                    let saved = self.store.is_saved(&t.uri).unwrap_or(false);
                    acts.push(Action::SetSaved {
                        uris: vec![t.uri.clone()],
                        save: !saved,
                        label: if saved { "Removed from Liked Songs".into() } else { "Added to Liked Songs".into() },
                        track: Some(Box::new(t)),
                    });
                }
            }
        }
        self.actions.extend(acts);
    }

    fn apply_style(&mut self, ctx: &egui::Context) {
        self.base_pal = Palette::of(&self.s);
        let pal = if self.cover_k > 0.0 { self.base_pal.toward(&self.base_pal.with_cover(self.tint), self.cover_k) } else { self.base_pal };
        let key = (pal, self.s.ui_scale, self.s.animations);
        if self.applied != Some(key) {
            self.pal = pal;
            theme::apply(ctx, &self.pal, &self.s);
            self.applied = Some(key);
        }
        *self.shield.lyrics_enabled.write() = self.s.lyrics_enabled;
    }
}

/// Songs by these artists, mixed (Free mode).
fn free_radio(shield: &Shield, artists: &[String], seed: &str) -> Vec<FreeTrack> {
    let lists = artists.iter().map(|a| crate::free::search(shield, a).unwrap_or_default()).collect();
    crate::smart::interleave(lists, |t| t.uri(), seed, 50)
}

/// Songs by each of these artists on Spotify.
fn spotify_radio(sp: &Spotify, artists: &[String]) -> ApiResult<Vec<Vec<String>>> {
    artists
        .iter()
        .map(|a| {
            let found = sp.search(&format!("artist:\"{a}\""), "track")?;
            Ok(found.tracks.map(|p| p.items.into_iter().filter(|t| t.is_playable.unwrap_or(true)).map(|t| t.uri).collect()).unwrap_or_default())
        })
        .collect()
}

pub struct PendingSave {
    pub uris: Vec<String>,
    pub save: bool,
    pub label: String,
    pub track: Option<Box<Track>>,
    pub promise: Load<()>,
}

pub struct PendingEdit {
    pub playlist_id: String,
    pub label: String,
    pub promise: Load<()>,
}

pub fn now_iso() -> String {
    let secs = auth::now_secs() as i64;
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let rem = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem / 60) % 60, rem % 60)
}

/// Howard Hinnant's days→civil date algorithm.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2024-03-05T…" → "Today" / "3 days ago" / "Mar 5, 2024".
pub fn relative_date(iso: &str) -> String {
    let parse = || -> Option<(i64, u32, u32)> {
        Some((iso.get(0..4)?.parse().ok()?, iso.get(5..7)?.parse().ok()?, iso.get(8..10)?.parse().ok()?))
    };
    let Some((y, m, d)) = parse() else { return String::new() };
    let then = days_from_civil(y, m, d);
    let today = (auth::now_secs() / 86_400) as i64;
    let ago = today - then;
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match ago {
        i64::MIN..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => format!("{ago} days ago"),
        7..=13 => "1 week ago".into(),
        14..=34 => format!("{} weeks ago", ago / 7),
        _ => format!("{} {}, {}", MONTHS[(m as usize).clamp(1, 12) - 1], d, y),
    }
}

/// Artwork kept in memory (encoded and decoded) past this is dropped on the next page change;
/// covers still on screen reload from the disk cache within a frame or two.
const IMAGE_BUDGET: usize = 16 * 1024 * 1024;

impl App {
    /// Phone, before drawing: the bars and keyboard, the keyboard itself, and a waiting paste.
    fn phone_frame_start(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if self.insets_at.elapsed() > Duration::from_millis(150) {
            self.insets_at = Instant::now();
            let ppp = ctx.pixels_per_point();
            let (t, b) = crate::platform::safe_insets_px();
            let now = (t / ppp, b / ppp);
            // The keyboard just came up: bring the field being typed in into view.
            if now.1 > self.insets.1 + 40.0 {
                self.scroll_to_focus = true;
            }
            self.insets = now;
        }
        let typing = ctx.egui_wants_keyboard_input();
        if typing {
            self.last_focus = ctx.memory(|m| m.focused());
            self.typing_off_since = None;
        } else if self.keyboard_up && self.typing_off_since.is_none() {
            self.typing_off_since = Some(Instant::now());
        }
        // Hide the keyboard only after a moment, so tapping Paste doesn't make it flicker.
        let want = typing || self.typing_off_since.is_some_and(|t| t.elapsed() < Duration::from_millis(450));
        if want != self.keyboard_up {
            self.keyboard_up = want;
            crate::platform::soft_keyboard(want);
        }
        if self.keyboard_up && !typing {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let (Some(text), Some(id)) = (self.paste_pending.take(), self.last_focus) {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
        }
        if std::mem::take(&mut self.scroll_to_focus)
            && let Some(r) = self.last_focus.and_then(|id| ctx.read_response(id)) {
                ui.scroll_to_rect(r.rect, Some(egui::Align::Center));
            }
    }

    /// Phone, after drawing: a Paste button while typing, and copies onto the phone's clipboard.
    fn phone_frame_end(&mut self, ctx: &egui::Context) {
        if self.keyboard_up {
            let pal = self.pal;
            // Above the keyboard when Android reports it, else under the status bar.
            let (anchor, offset) = if self.insets.1 > 120.0 {
                (egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -self.insets.1 - 10.0))
            } else {
                (egui::Align2::RIGHT_TOP, egui::vec2(-12.0, self.insets.0 + 8.0))
            };
            egui::Area::new(egui::Id::unique("paste_chip")).order(egui::Order::Tooltip).anchor(anchor, offset).show(ctx, |ui| {
                if ui::widgets::pill(ui, &pal, &format!("{}  Paste", egui_phosphor::regular::CLIPBOARD_TEXT), true).clicked() {
                    match crate::platform::clipboard_get().filter(|t| !t.is_empty()) {
                        Some(t) => self.paste_pending = Some(t),
                        None => self.toast("The clipboard is empty", ToastKind::Info),
                    }
                }
            });
        }
        let copied = ctx.output(|o| o.commands.iter().rev().find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        }));
        if let Some(t) = copied {
            crate::platform::clipboard_set(&t);
        }
    }
}

/// Debug builds only: `RUSTIFY_PHONE=1` lets the window shrink to phone size, to try the phone layout.
pub fn phone_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("RUSTIFY_PHONE").is_some()
}

/// Returns pages the process isn't using to Windows (they come back on demand).
fn release_memory() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::{ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess};
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

fn trim_image_memory(ctx: &egui::Context) {
    let l = ctx.loaders();
    let used = l.bytes.lock().iter().map(|x| x.byte_size()).sum::<usize>() + l.image.lock().iter().map(|x| x.byte_size()).sum::<usize>();
    if used > IMAGE_BUDGET {
        ctx.forget_all_images();
    }
}

/// Media-key events. A handler (rather than the library's own channel, which a handler disables)
/// forwards them here and wakes the UI, so keys work even while the window sleeps.
#[cfg(not(target_os = "android"))]
fn hotkey_events(ctx: &egui::Context) -> &'static parking_lot::Mutex<std::sync::mpsc::Receiver<global_hotkey::GlobalHotKeyEvent>> {
    static EVENTS: std::sync::OnceLock<parking_lot::Mutex<std::sync::mpsc::Receiver<global_hotkey::GlobalHotKeyEvent>>> = std::sync::OnceLock::new();
    EVENTS.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |e| {
            let _ = tx.send(e);
            ctx.request_repaint();
        }));
        parking_lot::Mutex::new(rx)
    })
}

/// Where to carry on next time: the same spot, or the beginning when the song was nearly over.
fn resume_point(pos: u64, duration: u64) -> u64 {
    if duration > 0 && pos + 45_000 > duration { 0 } else { pos }
}

impl App {
    /// Give memory back while nobody is looking or nothing plays.
    fn save_memory(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        // Minimized for a few seconds: drop the artwork and hand unused memory back to Windows.
        // Everything reloads when the window comes back.
        match (minimized, self.minimized_at) {
            (true, None) => self.minimized_at = Some(Instant::now()),
            (true, Some(t)) if !self.memory_trimmed && t.elapsed() > Duration::from_secs(4) => {
                self.memory_trimmed = true;
                ctx.forget_all_images();
                // Rustify plays Free-mode audio itself: never page that out mid-song.
                if !(self.free_mode() && self.player.is_playing()) {
                    release_memory();
                }
            }
            (false, Some(_)) => {
                self.minimized_at = None;
                self.memory_trimmed = false;
            }
            _ => {}
        }
        #[cfg(windows)]
        let playing = self.player.is_playing() || self.player.engine_playing();
        #[cfg(windows)]
        if let Some(w) = &self.webplayer
            && self.web_low_memory != Some(!playing) {
                self.web_low_memory = Some(!playing);
                w.set_low_memory(!playing);
            }
    }
}

impl eframe::App for App {
    /// Everything that keeps the music going. This also runs while the window is minimized or
    /// covered; `ui` doesn't, so nothing playback needs may live there.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.tick_volume();
        self.tick_webplayer(ctx, frame);
        self.take_hotkeys(ctx);
        self.tick(ctx);
        self.process_actions(ctx);
        self.save_memory(ctx);
        let (focused, minimized) = ctx.input(|i| (i.viewport().focused.unwrap_or(true), i.viewport().minimized.unwrap_or(false)));
        if focused && !self.was_focused {
            // Back in front: show what's playing now, not what was playing at the last slow check.
            self.player.poll_soon(Duration::ZERO);
        }
        self.was_focused = focused;
        // A shown window repaints faster than this when something on screen moves (see `ui`).
        let ms = match (self.free_mode() && self.player.is_playing(), self.player.is_playing()) {
            (true, _) => 500,
            (_, true) if !minimized => 1000,
            _ => 3000,
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
                if std::env::var_os("RUSTIFY_FPS").is_some() {
            // Diagnostics: repaint rate and average UI time per frame (the drivers of CPU use).
            let cpu = frame.info().cpu_usage.unwrap_or(0.0);
            let n = ctx.data_mut(|d| {
                let c = d.get_temp_mut_or_insert_with(egui::Id::unique("fps"), || (0u32, 0f32, 0f32, Instant::now()));
                c.0 += 1;
                c.1 += cpu;
                c.2 = c.2.max(cpu);
                if c.3.elapsed() >= Duration::from_secs(5) {
                    let r = (c.0, c.1, c.2);
                    *c = (0, 0.0, 0.0, Instant::now());
                    Some(r)
                } else {
                    None
                }
            });
            if let Some((n, sum, max)) = n {
                eprintln!("[fps] {:.1} ui={:.2}ms max={:.2}ms route={:?} side={:?} overlay={:?}", n as f32 / 5.0, sum * 1000.0 / n.max(1) as f32, max * 1000.0, self.route, self.side, self.overlay);
            }
            if std::env::var_os("RUSTIFY_FPS_CAUSES").is_some() {
                for c in ctx.repaint_causes() {
                    eprintln!("[cause] {c}");
                }
            }
        }
        self.apply_style(&ctx);
        if !self.size_checked {
            let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            if self.start_minimized {
                // Started with Windows: minimize, then check the size once the window is opened.
                if !self.minimize_sent {
                    self.minimize_sent = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if minimized || self.launched.elapsed() > Duration::from_secs(5) {
                    self.start_minimized = false;
                }
            } else if !minimized {
                // A window saved while minimized or in mini-player mode comes back tiny (and maybe
                // off screen): give it its normal size, centred. Only a visible window reports its size.
                self.size_checked = true;
                let size = ctx.content_rect().size() * ctx.zoom_factor();
                // Windows parks minimized windows at -32000,-32000; a window saved there is lost.
                let lost = ctx.input(|i| i.viewport().outer_rect).is_some_and(|r| r.min.x < -10_000.0 || r.min.y < -10_000.0);
                if (size.x < 900.0 || size.y < 560.0 || lost) && !phone_test() {
                    let full = if lost { size.max(egui::vec2(1320.0, 840.0)) } else { egui::vec2(1320.0, 840.0) };
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(full));
                    if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(((m - full) / 2.0).max(egui::Vec2::ZERO).to_pos2()));
                    }
                }
            }
        }
        // Also check once a minute, not only on page changes.
        if std::mem::take(&mut self.trim_images) || self.trimmed_at.elapsed() > Duration::from_secs(60) {
            self.trimmed_at = Instant::now();
            trim_image_memory(&ctx);
        }
        self.handle_input(&ctx);
        self.wants_anim = false;
        self.wants_fast = false;
        self.wants_ambient = false;

        self.phone = cfg!(target_os = "android") || ctx.content_rect().width() < 700.0;
        let phone_os = cfg!(target_os = "android") || phone_test();
        if phone_os {
            self.phone_frame_start(&ctx, ui);
        }
        if !self.mini && !cfg!(target_os = "android") {
            ui::titlebar::show(self, ui);
            ui::titlebar::resize_edges(&ctx);
        }
        // The phone's status and navigation bars (and the keyboard) cover these edges.
        if self.insets.0 > 0.5 {
            egui::Panel::top("safe_top").exact_size(self.insets.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(self.pal.bg)).show(ui, |_| {});
        }
        if self.insets.1 > 0.5 {
            egui::Panel::bottom("safe_bottom").exact_size(self.insets.1).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(self.pal.sidebar)).show(ui, |_| {});
        }
        if self.sp.is_none() && !self.free_mode() {
            ui::onboarding::show(self, ui);
        } else if self.rewind.is_some() {
            // Rewind covers the window: don't spend each frame drawing the app hidden beneath it.
            ui::stats::rewind_overlay(self, &ctx);
        } else if self.mini {
            ui::shell::mini_player(self, ui);
        } else {
            ui::shell::main_layout(self, ui);
        }
        ui::shell::toasts(self, &ctx);
        if phone_os {
            self.phone_frame_end(&ctx);
        }
        self.process_actions(&ctx);

        // Repaint only as often as something on screen needs. Background windows get no
        // animation at all: `logic` wakes them often enough for playback.
        if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            return;
        }
        let playing = self.player.is_playing();
        let ms = if self.wants_fast {
            16
        } else if self.wants_anim {
            33
        } else if self.wants_ambient {
            66
        } else if playing {
            250
        } else {
            1000
        };
        if std::env::var_os("RUSTIFY_FPS_CAUSES").is_some() {
            eprintln!("[wants] fast={} anim={} ambient={} -> {ms}ms", self.wants_fast, self.wants_anim, self.wants_ambient);
        }
        ctx.request_repaint_after(Duration::from_millis(ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.remember_position();
        self.finish_listening();
        self.solo = None;
        if let Some(si) = &self.sign_in {
            si.cancel.store(true, Ordering::Relaxed);
        }
        self.flush_settings();
        if self.relaunch {
            // The new copy needs the media keys and Spotify's player for itself.
            self.hotkeys = None;
            self.stop_webplayer();
            crate::update::relaunch();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(self.pal.bg).to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_roundtrip() {
        for days in [-1000i64, 0, 1, 19_000, 20_439, 30_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    }

    #[test]
    fn resume_never_starts_at_the_end() {
        assert_eq!(resume_point(60_000, 200_000), 60_000);
        assert_eq!(resume_point(190_000, 200_000), 0);
        assert_eq!(resume_point(5_000, 30_000), 0);
        assert_eq!(resume_point(5_000, 0), 5_000);
    }

    #[test]
    fn relative_dates() {
        assert_eq!(relative_date(&now_iso()), "Today");
        assert_eq!(relative_date("2020-02-29T10:00:00Z"), "Feb 29, 2020");
        assert_eq!(relative_date("garbage"), "");
    }
}
