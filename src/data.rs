//! Background loading: promises for single requests and progressive pagers that stream
//! very large collections (thousands of liked songs, long playlists) without blocking the UI.

use crate::api::*;
use eframe::egui;
use parking_lot::{Mutex, MutexGuard};
use poll_promise::Promise;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};
use std::time::Duration;

pub type Load<T> = Promise<ApiResult<T>>;

/// What a background job answers when it failed inside (an unread bug, a file no decoder expects).
pub trait Broken {
    fn broken() -> Self;
}
const BROKEN: &str = "Something went wrong inside Rustify. Try again.";
impl<T> Broken for Result<T, String> {
    fn broken() -> Self {
        Err(BROKEN.into())
    }
}
impl<T> Broken for ApiResult<T> {
    fn broken() -> Self {
        Err(ApiError::Status { status: 0, message: BROKEN.into() })
    }
}
impl<T> Broken for Option<T> {
    fn broken() -> Self {
        None
    }
}

impl<T> Broken for Vec<T> {
    fn broken() -> Self {
        Vec::new()
    }
}
impl<T: Default> Broken for Arc<T> {
    fn broken() -> Self {
        Default::default()
    }
}
impl<A: Default, B: Broken> Broken for (A, B) {
    fn broken() -> Self {
        (A::default(), B::broken())
    }
}
macro_rules! broken_is_default {
    ($($t:ty),*) => { $(impl Broken for $t { fn broken() -> Self { Default::default() } })* };
}
broken_is_default!((), i32, u32, u64, usize);

/// Run a job without letting an error inside it spread. (The crash hook writes it in the log.)
pub fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// Run `f` on a worker thread; the UI repaints when it finishes.
pub fn spawn<T: Broken + Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Promise<T> {
    let ctx = ctx.clone();
    Promise::spawn_thread("rustify-task", move || {
        let out = guarded(f).unwrap_or_else(T::broken);
        ctx.request_repaint();
        out
    })
}

pub struct PagerState<T> {
    pub items: Vec<T>,
    pub total: Option<u32>,
    pub done: bool,
    pub error: Option<ApiError>,
}

pub struct Pager<T> {
    inner: Arc<Mutex<PagerState<T>>>,
}

impl<T> Clone for Pager<T> {
    fn clone(&self) -> Self {
        Self { inner: self.inner.clone() }
    }
}

impl<T: DeserializeOwned + Send + 'static> Pager<T> {
    pub fn start(sp: &Arc<Spotify>, ctx: &egui::Context, first: String, wrapper: Option<&'static str>) -> Self {
        Self::start_delayed(sp, ctx, first, wrapper, Duration::ZERO)
    }

    /// Like `start`, but waits first — used to spread the burst of requests at sign-in.
    pub fn start_delayed(sp: &Arc<Spotify>, ctx: &egui::Context, first: String, wrapper: Option<&'static str>, delay: Duration) -> Self {
        let inner = Arc::new(Mutex::new(PagerState { items: Vec::new(), total: None, done: false, error: None }));
        let weak: Weak<Mutex<PagerState<T>>> = Arc::downgrade(&inner);
        let (sp, ctx) = (sp.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("rustify-pager".into())
            .spawn(move || {
                std::thread::sleep(delay);
                let mut url = Some(first);
                let mut first_page = true;
                while let Some(u) = url.take() {
                    let result = guarded(|| match sp.page::<T>(&u, wrapper) {
                        // Some endpoints cap `limit` lower for development-mode apps: retry smaller.
                        Err(ApiError::Status { status: 400, .. }) if first_page && u.contains("limit=50") => {
                            sp.page::<T>(&u.replace("limit=50", "limit=10"), wrapper)
                        }
                        r => r,
                    })
                    .unwrap_or_else(Broken::broken);
                    first_page = false;
                    let Some(state) = weak.upgrade() else { return };
                    let mut s = state.lock();
                    match result {
                        Ok(page) => {
                            s.total = page.total.or(s.total);
                            s.items.extend(page.items);
                            url = page.next;
                            if url.is_none() {
                                s.done = true;
                            }
                        }
                        // A list that still fails with a server error after the retries in
                        // `Spotify::request` is shown as empty rather than as an error, when nothing
                        // has loaded yet (Spotify answers 5xx for some empty libraries).
                        Err(e) if e.status() >= 500 && s.items.is_empty() => s.done = true,
                        Err(e) => {
                            s.error = Some(e);
                            s.done = true;
                        }
                    }
                    drop(s);
                    ctx.request_repaint();
                    if url.is_some() {
                        std::thread::sleep(Duration::from_millis(60));
                    }
                }
            })
            .ok();
        Self { inner }
    }
}

impl<T> Pager<T> {
    pub fn lock(&self) -> MutexGuard<'_, PagerState<T>> {
        // Asking twice on one thread freezes the app: in testing, fail loudly instead.
        #[cfg(debug_assertions)]
        return self.inner.try_lock_for(Duration::from_secs(5)).expect("a list was locked twice");
        #[cfg(not(debug_assertions))]
        self.inner.lock()
    }
    pub fn is_loading(&self) -> bool {
        !self.inner.lock().done
    }
}

/// Everything loaded from Spotify, cached per screen.
#[derive(Default)]
pub struct Store {
    pub me: Option<Load<User>>,
    pub playlists: Option<Pager<Playlist>>,
    pub liked: Option<Pager<PlaylistItem>>,
    pub albums: Option<Pager<SavedAlbum>>,
    pub artists: Option<Pager<Artist>>,
    pub shows: Option<Pager<SavedShow>>,
    pub recent: Option<Load<Page<PlayHistory>>>,
    pub top_artists: HashMap<TimeRange, Load<Page<Artist>>>,
    pub top_tracks: HashMap<TimeRange, Load<Page<Track>>>,
    pub playlist: HashMap<String, Load<Playlist>>,
    pub playlist_items: HashMap<String, Pager<PlaylistItem>>,
    pub album: HashMap<String, Load<Album>>,
    pub album_tracks: HashMap<String, Pager<Track>>,
    pub artist: HashMap<String, Load<Artist>>,
    pub artist_albums: HashMap<String, Pager<Album>>,
    pub show: HashMap<String, Load<ShowRef>>,
    pub show_episodes: HashMap<String, Pager<Track>>,
    pub search: HashMap<String, Load<SearchResults>>,
    /// uri → saved / followed, as last confirmed by Spotify.
    pub saved: HashMap<String, bool>,
    pub saved_busy: HashSet<String>,
    saved_wanted: Vec<String>,
    saved_requested: HashSet<String>,
    saved_inflight: Option<Promise<(Vec<String>, ApiResult<Vec<bool>>)>>,
}

impl Store {
    /// Ask for the saved/liked status of a URI (batched, deduplicated).
    pub fn want_saved(&mut self, uri: &str) {
        if uri.is_empty() || uri.starts_with("spotify:local:") || self.saved.contains_key(uri) || self.saved_requested.contains(uri) {
            return;
        }
        self.saved_requested.insert(uri.to_string());
        self.saved_wanted.push(uri.to_string());
    }

    pub fn is_saved(&self, uri: &str) -> Option<bool> {
        self.saved.get(uri).copied()
    }

    pub fn tick(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        if let Some(p) = &self.saved_inflight
            && let Some((uris, result)) = p.ready() {
                match result {
                    Ok(flags) => {
                        for (u, f) in uris.iter().zip(flags) {
                            self.saved.entry(u.clone()).or_insert(*f);
                        }
                    }
                    Err(_) => {
                        // Leave unknown; allow a later retry.
                        for u in uris {
                            self.saved_requested.remove(u);
                        }
                    }
                }
                self.saved_inflight = None;
            }
        if self.saved_inflight.is_none() && !self.saved_wanted.is_empty() {
            let n = self.saved_wanted.len().min(40);
            let batch: Vec<String> = self.saved_wanted.drain(..n).collect();
            let sp = sp.clone();
            self.saved_inflight = Some(spawn(ctx, move || {
                let r = guarded(|| sp.library_contains(&batch)).unwrap_or_else(Broken::broken);
                (batch, r)
            }));
        }
    }

    pub fn mark_library_saved(&mut self) {
        let mut uris = Vec::new();
        if let Some(p) = &self.liked {
            uris.extend(p.lock().items.iter().filter_map(|i| i.track().map(|t| t.uri.clone())));
        }
        if let Some(p) = &self.playlists {
            uris.extend(p.lock().items.iter().map(|x| x.uri.clone()));
        }
        if let Some(p) = &self.albums {
            uris.extend(p.lock().items.iter().map(|x| x.album.uri.clone()));
        }
        if let Some(p) = &self.artists {
            uris.extend(p.lock().items.iter().map(|x| x.uri.clone()));
        }
        if let Some(p) = &self.shows {
            uris.extend(p.lock().items.iter().map(|x| x.show.uri.clone()));
        }
        for u in uris {
            self.saved.entry(u).or_insert(true);
        }
    }
}

#[cfg(test)]
mod broken_tests {
    use super::*;

    #[test]
    fn a_failing_job_answers_instead_of_crashing() {
        let ctx = egui::Context::default();
        let job: Promise<Result<u8, String>> = spawn(&ctx, || panic!("bad picture"));
        assert_eq!(job.block_and_take(), Err(BROKEN.into()));
    }
}
