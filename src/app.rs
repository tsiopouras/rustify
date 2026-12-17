//! Application state, navigation, actions and the per-frame loop.

use crate::api::*;
use crate::auth;
use crate::config::*;
use crate::data::*;
use crate::lyrics::{self, Lyrics};
use crate::net::{self, Shield};
use crate::player::*;
use crate::theme::{self, Palette};
use crate::ui;
use eframe::egui::{self, Color32, Key, Modifiers};
use poll_promise::Promise;
use std::collections::HashMap;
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
    Fullscreen,
    SignOut,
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
    applied: Option<(ThemeId, AccentId, f32, bool)>,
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
    pub wants_anim: bool,
    pub shield_input: String,
    last_lib_sync: Instant,
    hotkeys: Option<global_hotkey::GlobalHotKeyManager>,
    hotkey_ids: Vec<(u32, Action)>,
    pub hotkey_error: Option<String>,
    pub art_seen: HashMap<String, Instant>,
    last_art_gc: Instant,
    pub cache_size: Option<Promise<u64>>,
    pub pending_saves: Vec<PendingSave>,
    pub pending_edits: Vec<PendingEdit>,
    /// Header tint requested by the current page (set during render, shown eased).
    pub page_tint: Option<Color32>,
    pub page_tint_shown: Color32,
    /// Open the playlist editor once that playlist has loaded.
    pub pending_edit_open: Option<String>,
    /// Text in the volume number box while the user is typing.
    pub volume_input: Option<String>,
    /// Main colours of each cover (for the full-screen backdrop), computed off-thread.
    pub palettes: HashMap<String, Promise<Vec<[u8; 3]>>>,
    /// Backdrop colours currently shown, eased toward the playing cover's palette.
    pub backdrop: Vec<Color32>,
    /// Full-screen view: hide the lyrics column and show only the cover.
    pub overlay_hide_lyrics: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let s = Settings::load();
        let shield = Shield::new(s.shield.clone(), s.lyrics_enabled);
        theme::install_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        cc.egui_ctx.add_bytes_loader(Arc::new(net::ArtLoader::new(shield.clone())));
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let pal = Palette::new(s.theme, s.accent);
        let mut app = Self {
            client_id_input: s.client_id.clone(),
            onboarding_step: if s.onboarding_done { 2 } else { 0 },
            dirty: false,
            last_save: Instant::now(),
            pal,
            applied: None,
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
            shield_input: String::new(),
            last_lib_sync: Instant::now(),
            hotkeys: None,
            hotkey_ids: Vec::new(),
            hotkey_error: None,
            art_seen: HashMap::new(),
            last_art_gc: Instant::now(),
            cache_size: None,
            pending_saves: Vec::new(),
            pending_edits: Vec::new(),
            page_tint: None,
            page_tint_shown: pal.bg,
            pending_edit_open: None,
            volume_input: None,
            palettes: HashMap::new(),
            backdrop: Vec::new(),
            overlay_hide_lyrics: false,
            s,
        };
        app.player.preferred_device = app.s.preferred_device.clone();
        // Restore a saved session; the access token is refreshed lazily on first use.
        if auth::valid_client_id(&app.s.client_id)
            && let Some(token) = auth::load_token() {
                app.start_session(&cc.egui_ctx, token);
            }
        app.setup_hotkeys(&cc.egui_ctx);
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
        self.store.playlists = Some(Pager::start(&sp, ctx, "/me/playlists?limit=50".into(), None));
        self.store.liked = Some(Pager::start(&sp, ctx, "/me/tracks?limit=50".into(), None));
        self.store.albums = Some(Pager::start(&sp, ctx, "/me/albums?limit=50".into(), None));
        self.store.artists = Some(Pager::start(&sp, ctx, "/me/following?type=artist&limit=50".into(), Some("artists")));
        self.store.shows = Some(Pager::start(&sp, ctx, "/me/shows?limit=50".into(), None));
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
        self.route_at = Instant::now();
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
        let Some(sp) = self.sp.clone() else { return };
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
            Action::Play(req) => self.player.play(&sp, ctx, req),
            Action::TogglePlay => self.player.toggle(&sp, ctx),
            Action::Next => {
                if !self.player.disallows().skipping_next {
                    self.player.command(&sp, ctx, CmdKind::Next, "Couldn't skip", |sp| sp.next());
                }
            }
            Action::Prev => {
                // Like every player: restart the track unless we're near its start.
                if self.player.progress_ms() > 3500 || self.player.disallows().skipping_prev {
                    self.player.seek(&sp, ctx, 0);
                } else {
                    self.player.command(&sp, ctx, CmdKind::Prev, "Couldn't go back", |sp| sp.previous());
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
                if let Some(v) = self.player.volume() {
                    self.player.set_volume((v as i32 + d).clamp(0, 100) as u32);
                }
            }
            Action::ToggleMute => {
                if let Some(v) = self.player.volume() {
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
            Action::CopyText(text, label) => {
                ctx.copy_text(text);
                self.toast(label, ToastKind::Success);
            }
            Action::OpenExternal(target) => {
                if let Err(e) = open::that_detached(&target) {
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
            Action::Refresh => self.refresh_route(ctx, &sp),
            Action::SetOverlay(o) => self.overlay = o,
            Action::ToggleSide(side) => {
                self.side = if self.side == side { Side::None } else { side };
            }
            Action::OpenModal(f) => self.modal = Some(f()),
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
            Action::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Action::SignOut => self.sign_out(None),
        }
    }

    fn set_mini(&mut self, ctx: &egui::Context, on: bool) {
        if on == self.mini {
            return;
        }
        self.mini = on;
        if on {
            self.pre_mini_size = Some(ctx.content_rect().size() * ctx.zoom_factor());
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(340.0, 120.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(420.0, 132.0) * ctx.zoom_factor()));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(940.0, 600.0)));
            let size = self.pre_mini_size.take().unwrap_or(egui::vec2(1320.0, 840.0));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.max(egui::vec2(940.0, 600.0))));
        }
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
                    Err(e) => self.auth_error = Some(e.clone()),
                }
                self.sign_in = None;
            }

        let Some(sp) = self.sp.clone() else { return };

        // Session validity (first request result).
        if let Some(Some(Err(e))) = self.store.me.as_ref().map(|p| p.ready()) {
            match e {
                ApiError::SessionExpired => {
                    self.sign_out(Some(e.to_string()));
                    return;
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
            return;
        }
        for ev in std::mem::take(&mut self.player.events) {
            match ev {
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

        // Lyrics: fetched only while a lyrics view is open (no listening data leaves otherwise).
        if self.lyrics_wanted && self.s.lyrics_enabled
            && let Some(t) = self.player.item().filter(|t| !t.is_episode()) {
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
        self.lyrics_wanted = false;

        // Album-art tint, eased toward the current artwork's colour.
        let target = self
            .player
            .item()
            .and_then(|t| t.image(64).map(str::to_owned))
            .and_then(|u| self.color_for(ctx, &u))
            .filter(|_| self.s.dynamic_colors)
            .unwrap_or(self.pal.accent2);
        if self.tint != target {
            let k = if self.s.animations { 0.08 } else { 1.0 };
            self.tint = theme::lerp_color(self.tint, target, k);
            if self.tint.to_array().iter().zip(target.to_array()).all(|(a, b)| a.abs_diff(b) <= 2) {
                self.tint = target;
            }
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
                let ctx2 = ctx.clone();
                global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |_| ctx2.request_repaint()));
                self.hotkeys = Some(m);
            }
            Err(e) => self.hotkey_error = Some(format!("Media keys unavailable: {e}")),
        }
    }

    pub fn set_media_keys(&mut self, ctx: &egui::Context, on: bool) {
        self.s.media_keys = on;
        self.dirty = true;
        self.hotkeys = None; // dropping the manager unregisters
        self.setup_hotkeys(ctx);
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state == global_hotkey::HotKeyState::Pressed
                && let Some((_, a)) = self.hotkey_ids.iter().find(|(id, _)| *id == ev.id) {
                    self.actions.push(a.clone());
                }
        }
        if self.sp.is_none() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let cmd = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let alt = Modifiers::ALT;
        let step = self.s.seek_step_secs as i64 * 1000;
        let vol = self.s.volume_step as i32;
        let mut acts = Vec::new();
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
            if i.consume_key(Modifiers::NONE, Key::Escape) {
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
        let key = (self.s.theme, self.s.accent, self.s.ui_scale, self.s.animations);
        if self.applied != Some(key) {
            self.pal = Palette::new(self.s.theme, self.s.accent);
            theme::apply(ctx, &self.pal, &self.s);
            self.applied = Some(key);
        }
        *self.shield.lyrics_enabled.write() = self.s.lyrics_enabled;
    }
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_style(&ctx);
        self.handle_input(&ctx);
        self.tick(&ctx);
        self.wants_anim = false;

        if self.sp.is_none() {
            ui::onboarding::show(self, ui);
        } else if self.mini {
            ui::shell::mini_player(self, ui);
        } else {
            ui::shell::main_layout(self, ui);
        }
        ui::shell::toasts(self, &ctx);
        self.process_actions(&ctx);

        // Repaint cadence: smooth when something animates, otherwise just enough for the clock.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let after = if self.wants_anim && focused {
            Duration::from_millis(16)
        } else if self.player.is_playing() && focused {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(1000)
        };
        ctx.request_repaint_after(after);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(si) = &self.sign_in {
            si.cancel.store(true, Ordering::Relaxed);
        }
        self.flush_settings();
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
    fn relative_dates() {
        assert_eq!(relative_date(&now_iso()), "Today");
        assert_eq!(relative_date("2020-02-29T10:00:00Z"), "Feb 29, 2020");
        assert_eq!(relative_date("garbage"), "");
    }
}
