//! Playback state synchronised with Spotify Connect.
//!
//! Rustify never fakes playback: the UI shows Spotify's reported state, interpolating only the
//! progress bar between polls. Commands show a pending indicator until Spotify confirms them.

use crate::api::*;
use crate::data::spawn;
use eframe::egui;
use poll_promise::Promise;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CmdKind {
    Play,
    Pause,
    Next,
    Prev,
    Seek,
    Volume,
    Shuffle,
    Repeat,
    Transfer,
    Queue,
}

pub struct Cmd {
    pub kind: CmdKind,
    pub promise: Promise<ApiResult<()>>,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SleepTimer {
    At(Instant),
    EndOfTrack(String),
}

pub struct Player {
    pub state: Option<PlaybackState>,
    pub fetched_at: Instant,
    pub poll: Option<Promise<ApiResult<Option<PlaybackState>>>>,
    pub next_poll: Instant,
    pub poll_error: Option<ApiError>,
    pub has_polled: bool,
    pub cmds: Vec<Cmd>,
    pub devices: Option<Promise<ApiResult<Vec<Device>>>>,
    pub queue: Option<Promise<ApiResult<Queue>>>,
    pub queue_for: String,
    pub seek_drag: Option<f32>,
    pub pending_seek: Option<(u64, Instant)>,
    pub volume_sent_at: Instant,
    pub volume_target: Option<u32>,
    /// Last value sent, so a value isn't re-sent while waiting for Spotify to report it.
    pub volume_sent: Option<u32>,
    pub last_volume: Option<u32>,
    pub sleep: Option<SleepTimer>,
    /// Set when a finished command reports something the app must react to.
    pub events: Vec<PlayerEvent>,
    pub preferred_device: Option<String>,
    /// Play/pause the user asked for most recently; commands are re-sent until Spotify agrees,
    /// so rapid clicking always ends in the state of the last click.
    pub want_playing: Option<bool>,
    want_since: Instant,
    last_sent: Option<bool>,
    /// When the in-flight poll was sent (its answer describes the moment halfway through).
    poll_sent: Instant,
    /// When the last command finished: polls sent before it may describe the old state.
    cmd_done: Option<Instant>,
    /// After a track change was requested: poll quickly until Spotify reports it (deadline, uri before).
    burst: Option<(Instant, String)>,
    /// The song just clicked in a list: shown at once when its play request goes out.
    pub clicked: Option<Track>,
    /// The track a skip is going to, shown until Spotify confirms it (or 5 s pass).
    optimistic: Option<(Track, Instant)>,
    seen_uri: String,
    seen_reported: String,
    /// The song Spotify reported before the current one, and when it moved on.
    left: Option<(String, Instant)>,
    /// When the last play/skip was sent: a move back after it is real, not a stale answer.
    track_cmd_at: Option<Instant>,
    /// Since when polls have looked stale (they're believed after a short while anyway).
    doubt_since: Option<Instant>,
    /// What Rustify's own player says it is playing (uri, when): firsthand, unlike the Web API.
    in_app_uri: Option<(String, Instant)>,
    /// The same player's full account of itself, for when the Web API loses track of it.
    engine: Option<Engine>,
}

/// What Rustify's own Spotify player last said about itself.
struct Engine {
    track: Track,
    position_ms: u64,
    paused: bool,
    at: Instant,
}

#[derive(Clone, Debug)]
pub enum PlayerEvent {
    Error(String, ApiError),
    NeedDevice,
    Info(String),
}

impl Default for Player {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            state: None,
            fetched_at: now,
            poll: None,
            next_poll: now,
            poll_error: None,
            has_polled: false,
            cmds: Vec::new(),
            devices: None,
            queue: None,
            queue_for: String::new(),
            seek_drag: None,
            pending_seek: None,
            volume_sent_at: now,
            volume_target: None,
            volume_sent: None,
            last_volume: None,
            sleep: None,
            events: Vec::new(),
            preferred_device: None,
            want_playing: None,
            want_since: now,
            last_sent: None,
            poll_sent: now,
            cmd_done: None,
            burst: None,
            clicked: None,
            optimistic: None,
            seen_uri: String::new(),
            seen_reported: String::new(),
            left: None,
            track_cmd_at: None,
            doubt_since: None,
            in_app_uri: None,
            engine: None,
        }
    }
}

impl Player {
    pub fn item(&self) -> Option<&Track> {
        if let Some((t, at)) = &self.optimistic
            && at.elapsed() < Duration::from_secs(5) {
                return Some(t);
            }
        self.state.as_ref().and_then(|s| s.item.as_ref())
    }

    /// Show `next` right away while Spotify switches to it, and poll until it confirms.
    pub fn expect_track(&mut self, next: Option<Track>) {
        // Remember what Spotify last reported (not a guess), to notice when it really moves.
        if self.burst.is_none() {
            self.burst = Some((Instant::now() + Duration::from_secs(4), self.reported_uri().to_string()));
        } else if let Some(b) = self.burst.as_mut() {
            b.0 = Instant::now() + Duration::from_secs(4);
        }
        // No guess is better than a wrong one: an unknown next song shows what Spotify reports.
        self.optimistic = next.map(|t| (t, Instant::now()));
    }

    /// The track Spotify last reported (ignoring any guess shown during a skip).
    pub fn reported_uri(&self) -> &str {
        self.state.as_ref().and_then(|s| s.item.as_ref()).map(|t| t.uri.as_str()).unwrap_or("")
    }

    /// The guessed track shown during a skip, if any.
    pub fn guessed_uri(&self) -> Option<&str> {
        self.optimistic.as_ref().map(|(t, _)| t.uri.as_str())
    }

    /// What the play button should show: the requested state while it's being applied.
    pub fn shown_playing(&self) -> bool {
        self.want_playing.unwrap_or_else(|| self.is_playing())
    }

    /// True while a play/pause request hasn't been confirmed by Spotify yet.
    pub fn play_pending(&self) -> bool {
        self.pending(CmdKind::Play) || self.pending(CmdKind::Pause) || self.want_playing.is_some_and(|w| w != self.is_playing())
    }

    pub fn is_playing(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.is_playing)
    }

    pub fn current_uri(&self) -> &str {
        self.item().map(|t| t.uri.as_str()).unwrap_or("")
    }

    pub fn context_uri(&self) -> &str {
        self.state
            .as_ref()
            .and_then(|s| s.context.as_ref())
            .map(|c| c.uri.as_str())
            .unwrap_or("")
    }

    pub fn duration_ms(&self) -> u64 {
        self.item().map(|t| t.duration_ms).unwrap_or(0)
    }

    /// Best estimate of the playback position right now.
    pub fn progress_ms(&self) -> u64 {
        if let Some((ms, at)) = self.pending_seek
            && at.elapsed() < Duration::from_millis(2500) {
                return ms;
            }
        if self.optimistic.as_ref().is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(5)) {
            return 0;
        }
        let Some(s) = &self.state else { return 0 };
        let base = s.progress_ms.unwrap_or(0);
        let elapsed = if s.is_playing { self.fetched_at.elapsed().as_millis() as u64 } else { 0 };
        (base + elapsed).min(self.duration_ms().max(base))
    }

    pub fn volume(&self) -> Option<u32> {
        if let Some(v) = self.volume_target {
            return Some(v);
        }
        self.state.as_ref().and_then(|s| s.device.volume_percent)
    }

    pub fn pending(&self, kind: CmdKind) -> bool {
        self.cmds.iter().any(|c| c.kind == kind)
    }

    pub fn device(&self) -> Option<&Device> {
        self.state.as_ref().map(|s| &s.device)
    }

    pub fn disallows(&self) -> Disallows {
        self.state.as_ref().map(|s| s.actions.disallows.clone()).unwrap_or_default()
    }

    pub fn poll_soon(&mut self, after: Duration) {
        let t = Instant::now() + after;
        if t < self.next_poll {
            self.next_poll = t;
        }
    }

    /// Called every frame. Returns true when the playing item changed.
    pub fn tick(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, focused: bool) -> bool {
        let mut changed = false;
        // Finished poll?
        if let Some(result) = self.poll.as_ref().and_then(|p| p.ready()).cloned() {
                let result = &result.map(|s| self.with_engine(s));
                // A poll sent before a command finished can describe the state before it: ask again.
                let stale = self.cmd_done.is_some_and(|d| d > self.poll_sent);
                let doubtful = match result {
                    Ok(state) if !stale => self.looks_stale(state.as_ref()),
                    _ => false,
                };
                match result {
                    Ok(_) if stale || doubtful => {}
                    Ok(state) => {
                        let before = self.progress_ms();
                        let same_track = state.as_ref().and_then(|s| s.item.as_ref()).map(|t| t.uri.as_str()) == self.state.as_ref().and_then(|s| s.item.as_ref()).map(|t| t.uri.as_str());
                        let was_playing = self.is_playing();
                        self.state = state.clone();
                        // Spotify measured the position while answering: about halfway through the request.
                        let now = Instant::now();
                        self.fetched_at = now - (now - self.poll_sent) / 2;
                        // Small corrections would make the lyrics twitch: keep the running clock.
                        if same_track && was_playing && self.is_playing() && self.pending_seek.is_none() && self.progress_ms().abs_diff(before) < 250
                            && let Some(st) = self.state.as_mut() {
                                st.progress_ms = Some(before);
                                self.fetched_at = now;
                            }
                        self.poll_error = None;
                        if let Some(v) = self.state.as_ref().and_then(|s| s.device.volume_percent) {
                            if v > 0 {
                                self.last_volume = Some(v);
                            }
                            if self.volume_target == Some(v) {
                                self.volume_target = None;
                            }
                        }
                        if let Some((ms, _)) = self.pending_seek {
                            let now = self.progress_ms_raw();
                            if now.abs_diff(ms) < 3000 {
                                self.pending_seek = None;
                            }
                        }
                        let reported = self.state.as_ref().and_then(|s| s.item.as_ref()).map(|t| t.uri.clone()).unwrap_or_default();
                        if !same_track && !self.seen_reported.is_empty() {
                            self.left = Some((std::mem::take(&mut self.seen_reported), Instant::now()));
                        }
                        self.seen_reported = reported.clone();
                        // Spotify has moved (and no other skip is on its way): believe it over any guess.
                        let moved = self.burst.as_ref().is_none_or(|(_, old)| *old != reported);
                        let skipping = self.pending(CmdKind::Next) || self.pending(CmdKind::Prev);
                        if self.optimistic.as_ref().is_some_and(|(t, at)| t.uri == reported || (moved && !skipping) || at.elapsed() > Duration::from_secs(5)) {
                            self.optimistic = None;
                        }
                        if self.burst.as_ref().is_some_and(|(until, old)| *old != reported || Instant::now() > *until) {
                            self.burst = None;
                        }
                    }
                    Err(e) => self.poll_error = Some(e.clone()),
                }
                self.has_polled = true;
                self.poll = None;
                let base = if stale {
                    0
                } else if doubtful {
                    300
                } else if self.burst.is_some() {
                    250
                } else if focused {
                    1000
                } else {
                    3000
                };
                let backoff = if self.poll_error.as_ref().is_some_and(|e| e.is_offline()) { 4000 } else { 0 };
                // Keep an earlier poll asked for while this one was in flight.
                self.next_poll = self.next_poll.min(Instant::now() + Duration::from_millis(base + backoff));
            }

        // Local end-of-track: ask Spotify what's next right away.
        if self.is_playing() && self.duration_ms() > 0 && self.progress_ms() + 400 >= self.duration_ms() {
            self.poll_soon(Duration::from_millis(600));
        }

        // Finished commands.
        let mut finished = Vec::new();
        self.cmds.retain(|c| {
            if let Some(r) = c.promise.ready() {
                finished.push((c.kind, c.label.clone(), r.clone()));
                false
            } else {
                true
            }
        });
        for (kind, label, result) in finished {
            self.cmd_done = Some(Instant::now());
            if result.is_err() && matches!(kind, CmdKind::Play | CmdKind::Next | CmdKind::Prev) {
                self.optimistic = None;
                self.burst = None;
            }
            match result {
                Ok(()) => {
                    if kind == CmdKind::Queue {
                        self.events.push(PlayerEvent::Info(label));
                        self.queue = None;
                    }
                }
                // The device was already in the requested state (e.g. pause while paused).
                Err(e) if e.reason() == "RESTRICTED" => {}
                Err(e) if e.reason() == "NO_ACTIVE_DEVICE" => {
                    self.want_playing = None;
                    self.events.push(PlayerEvent::NeedDevice);
                }
                Err(e) => {
                    if matches!(kind, CmdKind::Play | CmdKind::Pause) {
                        self.want_playing = None;
                    }
                    if kind == CmdKind::Seek {
                        self.pending_seek = None;
                    }
                    if kind == CmdKind::Volume {
                        self.volume_target = None;
                    }
                    self.events.push(PlayerEvent::Error(label, e));
                }
            }
            self.poll_soon(Duration::from_millis(if self.burst.is_some() { 120 } else { 250 }));
        }

        // Converge play/pause on the most recent request.
        if let Some(want) = self.want_playing {
            let busy = self.pending(CmdKind::Play) || self.pending(CmdKind::Pause);
            if !busy {
                if self.last_sent != Some(want) {
                    self.dispatch_play_pause(sp, ctx, want);
                } else if self.is_playing() == want || self.want_since.elapsed() > Duration::from_secs(6) {
                    self.want_playing = None;
                    self.last_sent = None;
                }
            }
        }

        // Throttled volume dragging.
        if let Some(v) = self.volume_target {
            let inflight = self.pending(CmdKind::Volume);
            let current = self.state.as_ref().and_then(|s| s.device.volume_percent);
            let resend_ok = self.volume_sent != Some(v) || self.volume_sent_at.elapsed() > Duration::from_secs(3);
            if !inflight && current != Some(v) && resend_ok && self.volume_sent_at.elapsed() > Duration::from_millis(200) {
                self.volume_sent_at = Instant::now();
                self.volume_sent = Some(v);
                let sp2 = sp.clone();
                self.cmds.push(Cmd {
                    kind: CmdKind::Volume,
                    label: "Couldn't change the volume".into(),
                    promise: spawn(ctx, move || sp2.volume(v)),
                });
            }
        }

        // Sleep timer.
        let fire = match &self.sleep {
            Some(SleepTimer::At(t)) => Instant::now() >= *t,
            Some(SleepTimer::EndOfTrack(uri)) => {
                (self.current_uri() != uri && !self.current_uri().is_empty())
                    || (self.duration_ms() > 0 && self.progress_ms() + 1200 >= self.duration_ms())
            }
            None => false,
        };
        if fire {
            self.sleep = None;
            if self.is_playing() {
                self.command(sp, ctx, CmdKind::Pause, "Sleep timer couldn't pause playback", pause);
            }
            self.events.push(PlayerEvent::Info("Sleep timer ended — playback paused".into()));
        }

        // Next poll.
        if self.poll.is_none() && Instant::now() >= self.next_poll {
            let sp2 = sp.clone();
            self.poll = Some(spawn(ctx, move || sp2.playback()));
            self.poll_sent = Instant::now();
            self.next_poll = Instant::now() + Duration::from_secs(30);
        }
        if self.optimistic.as_ref().is_some_and(|(_, at)| at.elapsed() >= Duration::from_secs(5)) {
            self.optimistic = None;
        }
        if self.optimistic.is_some() || self.burst.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.seen_uri != self.current_uri() {
            self.seen_uri = self.current_uri().to_string();
            changed = true;
        }
        changed
    }

    /// Spotify's Web API sometimes answers with a state from a few seconds ago, e.g. right after a
    /// seek: the song you had just left. Distrust a jump back to it that nobody asked for (or one
    /// that contradicts Rustify's own player) for up to 2.5 s.
    fn looks_stale(&mut self, state: Option<&PlaybackState>) -> bool {
        let new = state.and_then(|s| s.item.as_ref()).map(|t| t.uri.as_str()).unwrap_or("");
        let cur = self.reported_uri();
        let suspect = !new.is_empty() && !cur.is_empty() && new != cur && {
            let back = self.left.as_ref().is_some_and(|(u, at)| u == new && at.elapsed() < Duration::from_secs(8) && self.track_cmd_at.is_none_or(|c| c < *at));
            let ours = state.is_some_and(|s| s.device.id.is_some() && s.device.id == in_app_device());
            let contradicts = ours && self.in_app_uri.as_ref().is_some_and(|(u, at)| u == cur && at.elapsed() < Duration::from_secs(30));
            back || contradicts
        };
        if !suspect {
            self.doubt_since = None;
            return false;
        }
        let since = *self.doubt_since.get_or_insert_with(Instant::now);
        since.elapsed() < Duration::from_millis(2500)
    }

    /// Rustify's own player reported its state: trust it for the song, position and pause.
    pub fn in_app_state(&mut self, track: Track, position_ms: u64, paused: bool) {
        let now = Instant::now();
        let uri = track.uri.clone();
        let new_song = self.engine.as_ref().is_none_or(|e| e.track.uri != uri);
        self.in_app_uri = Some((uri.clone(), now));
        self.engine = Some(Engine { track: track.clone(), position_ms, paused, at: now });
        let ours = self.device().is_some_and(|d| d.id.is_some() && d.id == in_app_device());
        let same = self.reported_uri() == uri;
        if ours && self.pending_seek.is_none() && !self.play_pending() && (same || (new_song && !paused))
            && let Some(st) = self.state.as_mut() {
                st.progress_ms = Some(position_ms);
                st.is_playing = !paused;
                self.fetched_at = now;
                if same {
                    return;
                }
                // The next song began: show it now, the Web API fills in the details.
                st.item = Some(track);
            }
        self.poll_soon(Duration::from_millis(150));
    }

    /// Rustify's own player is making sound right now, by its own account.
    pub fn engine_playing(&self) -> bool {
        in_app_device().is_some()
            && self.engine.as_ref().is_some_and(|e| {
                // Silent long past the song's end: it isn't telling us anything any more.
                let pos = e.position_ms + e.at.elapsed().as_millis() as u64;
                !e.paused && (e.track.duration_ms == 0 || pos < e.track.duration_ms + 15_000)
            })
    }

    /// The Web API sometimes says nothing plays (or names a device that stopped long ago) while
    /// Rustify's own player is in the middle of a song. The player knows better.
    fn with_engine(&self, state: Option<PlaybackState>) -> Option<PlaybackState> {
        let lost = state.as_ref().is_none_or(|s| s.item.is_none() || (!s.is_playing && s.device.id != in_app_device()));
        let Some(e) = self.engine.as_ref().filter(|_| lost && self.engine_playing()) else {
            // Spotify forgets a song that's been paused for a while: keep showing it, paused.
            return state.or_else(|| {
                let mut old = self.state.clone().filter(|s| s.item.is_some())?;
                old.progress_ms = Some(self.progress_ms());
                old.is_playing = false;
                old.device.is_active = false;
                Some(old)
            });
        };
        let old = self.state.clone().unwrap_or_default();
        Some(PlaybackState {
            device: Device { id: in_app_device(), is_active: true, name: "Rustify".into(), kind: "Computer".into(), volume_percent: old.device.volume_percent, supports_volume: true, ..Default::default() },
            progress_ms: Some(e.position_ms + e.at.elapsed().as_millis() as u64),
            is_playing: true,
            item: Some(old.item.clone().filter(|t| t.uri == e.track.uri).unwrap_or_else(|| e.track.clone())),
            ..old
        })
    }

    fn progress_ms_raw(&self) -> u64 {
        self.state.as_ref().and_then(|s| s.progress_ms).unwrap_or(0)
    }

    pub fn command(
        &mut self,
        sp: &Arc<Spotify>,
        ctx: &egui::Context,
        kind: CmdKind,
        label: &str,
        f: impl FnOnce(&Spotify) -> ApiResult<()> + Send + 'static,
    ) {
        if matches!(kind, CmdKind::Play | CmdKind::Next | CmdKind::Prev | CmdKind::Transfer) {
            self.track_cmd_at = Some(Instant::now());
        }
        let sp2 = sp.clone();
        self.cmds.push(Cmd { kind, label: label.to_string(), promise: spawn(ctx, move || f(&sp2)) });
    }

    /// Start playback, recovering automatically when no device is active by choosing the
    /// preferred (or only/first) available device.
    pub fn play(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, req: PlayRequest) {
        let preferred = self.preferred_device.clone();
        if req.context_uri.is_some() || !req.uris.is_empty() {
            let clicked = self.clicked.take();
            self.expect_track(clicked);
            // A song that was just picked always plays, even right after a pause.
            self.want_playing = Some(true);
            self.want_since = Instant::now();
            // A pause still on its way could land last: then ask to play once more.
            self.last_sent = if self.pending(CmdKind::Pause) { None } else { Some(true) };
        }
        // Play here (this PC, or the device chosen in the device picker) unless already there.
        let at_home = self.device().is_some_and(|d| d.is_active && is_home(d, preferred.as_deref()));
        self.command(sp, ctx, CmdKind::Play, "Couldn't start playback", move |sp| {
            if at_home && req.context_uri.is_none() && req.uris.is_empty() && crate::soloist::control("play", serde_json::Value::Null) {
                return Ok(());
            }
            let target = if at_home {
                None
            } else if in_app_only() {
                Some(ensure_device(sp, preferred.as_deref(), 20)?)
            } else {
                ensure_device(sp, preferred.as_deref(), 20).ok()
            };
            let attempt = |device: &Option<String>| match sp.play(&req, device) {
                Err(e) if !matches!(e.reason(), "NO_ACTIVE_DEVICE" | "PREMIUM_REQUIRED") && !e.is_offline() => {
                    match &req.fallback {
                        Some(fb) => sp.play(fb, device),
                        None => Err(e),
                    }
                }
                r => r,
            };
            let result = match attempt(&target) {
                Err(e) if e.reason() == "NO_ACTIVE_DEVICE" => {
                    let dev = ensure_device(sp, preferred.as_deref(), 20)?;
                    attempt(&Some(dev))
                }
                r => r,
            };
            if let (Ok(()), Some(on)) = (&result, req.shuffle) {
                let _ = sp.shuffle(on);
            }
            result
        });
    }

    pub fn toggle(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        if self.state.is_none() {
            // Nothing loaded anywhere: resume on this PC (starting Spotify there if needed).
            if self.pending(CmdKind::Play) {
                return;
            }
            let preferred = self.preferred_device.clone();
            self.command(sp, ctx, CmdKind::Play, "Couldn't start playback", move |sp| {
                let d = ensure_device(sp, preferred.as_deref(), 20)?;
                sp.transfer(&d, true)
            });
            return;
        }
        let want = !self.shown_playing();
        self.want_playing = Some(want);
        self.want_since = Instant::now();
        if !(self.pending(CmdKind::Play) || self.pending(CmdKind::Pause)) {
            self.dispatch_play_pause(sp, ctx, want);
        }
    }

    /// Resume the last song on this PC (Windows start-up). Spotify may still be starting, so wait longer.
    pub fn resume_here(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        let preferred = self.preferred_device.clone();
        self.command(sp, ctx, CmdKind::Play, "Couldn't resume your last song", move |sp| {
            let d = ensure_device(sp, preferred.as_deref(), 60)?;
            sp.transfer(&d, true)
        });
    }

    fn dispatch_play_pause(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, play: bool) {
        self.last_sent = Some(play);
        if play {
            self.play(sp, ctx, PlayRequest::default());
        } else {
            self.command(sp, ctx, CmdKind::Pause, "Couldn't pause", pause);
        }
    }

    pub fn seek(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, ms: u64) {
        let ms = ms.min(self.duration_ms().saturating_sub(500));
        self.pending_seek = Some((ms, Instant::now()));
        self.command(sp, ctx, CmdKind::Seek, "Couldn't seek", move |sp| if crate::soloist::control("seek", serde_json::json!({ "position_ms": ms })) { Ok(()) } else { sp.seek(ms) });
    }

    pub fn set_volume(&mut self, v: u32) {
        self.volume_target = Some(v.min(100));
    }

    pub fn refresh_devices(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        let sp2 = sp.clone();
        self.devices = Some(spawn(ctx, move || sp2.devices()));
    }

    pub fn refresh_queue(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context) {
        let sp2 = sp.clone();
        self.queue_for = self.reported_uri().to_string();
        self.queue = Some(spawn(ctx, move || sp2.queue()));
    }
}

fn pause(sp: &Spotify) -> ApiResult<()> {
    if crate::soloist::control("pause", serde_json::Value::Null) { Ok(()) } else { sp.pause() }
}

/// Rustify's own in-app player (Soloist or the web player), once Spotify has registered it.
static IN_APP: parking_lot::Mutex<Option<String>> = parking_lot::Mutex::new(None);

pub fn set_in_app_device(id: Option<String>) {
    *IN_APP.lock() = id;
}

pub fn in_app_device() -> Option<String> {
    IN_APP.lock().clone()
}

/// In-app playback is switched on: play only in Rustify's own player, never in (or by starting)
/// the Spotify app. The reason it isn't ready, if it isn't, is kept for the error message.
static IN_APP_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static IN_APP_STATUS: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

pub fn set_in_app_only(on: bool) {
    IN_APP_ONLY.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn in_app_only() -> bool {
    IN_APP_ONLY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_in_app_status(msg: &str) {
    *IN_APP_STATUS.lock() = msg.to_string();
}

/// The engine runs only while needed: playback asks for it here, and the app starts it.
static IN_APP_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAKE: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

pub fn set_wake(ctx: &egui::Context) {
    let _ = WAKE.set(ctx.clone());
}

/// Ask the app to start the in-app player (from any thread).
pub fn request_in_app_start() {
    IN_APP_WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(c) = WAKE.get() {
        c.request_repaint();
    }
}

pub fn take_in_app_request() -> bool {
    IN_APP_WANTED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// The in-app player is still connecting: wait for it instead of starting the Spotify app.
static IN_APP_STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_in_app_starting(on: bool) {
    IN_APP_STARTING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The default place to play: Rustify's in-app player, the device chosen in the device picker,
/// else this PC.
pub fn is_home(d: &Device, preferred: Option<&str>) -> bool {
    if d.id.is_some() && d.id == in_app_device() {
        return true;
    }
    if preferred.is_some() && d.id.as_deref() == preferred {
        return true;
    }
    if in_app_only() {
        return false;
    }
    let here = this_pc_name().to_lowercase();
    (!here.is_empty() && d.name.to_lowercase() == here) || (preferred.is_none() && d.kind.eq_ignore_ascii_case("computer"))
}

fn home_device(devices: &[Device], preferred: Option<&str>) -> Option<String> {
    if let Some(id) = in_app_device() {
        return Some(id);
    }
    if in_app_only() {
        return None;
    }
    let usable: Vec<&Device> = devices.iter().filter(|d| !d.is_restricted && d.id.is_some()).collect();
    let here = this_pc_name().to_lowercase();
    usable
        .iter()
        .find(|d| preferred.is_some() && d.id.as_deref() == preferred)
        .or_else(|| usable.iter().find(|d| !here.is_empty() && d.name.to_lowercase() == here))
        .or_else(|| usable.iter().find(|d| d.kind.eq_ignore_ascii_case("computer")))
        .and_then(|d| d.id.clone())
}

/// Home device if listed, else whatever is active, else the first one.
pub fn pick_device(devices: &[Device], preferred: Option<&str>) -> Option<String> {
    home_device(devices, preferred).or_else(|| {
        let usable = devices.iter().filter(|d| !d.is_restricted && d.id.is_some());
        usable.clone().find(|d| d.is_active).or(usable.clone().next()).and_then(|d| d.id.clone())
    })
}

pub fn this_pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Start the Spotify app on this computer, minimised. False when it isn't installed.
pub fn launch_spotify() -> bool {
    #[cfg(windows)]
    {
        // Classic installer, then the Microsoft Store app's launcher alias.
        let paths = [("APPDATA", &["Spotify", "Spotify.exe"][..]), ("LOCALAPPDATA", &["Microsoft", "WindowsApps", "Spotify.exe"][..])];
        for (var, parts) in paths {
            if let Ok(base) = std::env::var(var) {
                let exe = parts.iter().fold(std::path::PathBuf::from(base), |p, x| p.join(x));
                if exe.exists() && std::process::Command::new(exe).arg("--minimized").spawn().is_ok() {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(target_os = "android")]
    {
        crate::platform::open_url("spotify:").is_ok()
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        std::process::Command::new("spotify").arg("--minimized").spawn().is_ok()
    }
}

/// Where to play: this PC (starting Spotify here if it isn't running), else any available device.
pub fn ensure_device(sp: &Spotify, preferred: Option<&str>, wait_secs: u32) -> ApiResult<String> {
    // Rustify's own player needs no Spotify app at all. It sleeps when unused: wake it, then
    // give it a moment to connect.
    if in_app_only() && in_app_device().is_none() && !IN_APP_STARTING.load(std::sync::atomic::Ordering::Relaxed) {
        // Request first, then mark as starting: the app only clears "starting" when no request is waiting.
        request_in_app_start();
        IN_APP_STARTING.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // Up to 40 s: right after Windows starts, the engine and Spotify's script take a while.
    for _ in 0..160 {
        if let Some(id) = in_app_device() {
            return Ok(id);
        }
        if !IN_APP_STARTING.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if in_app_only() {
        let why = IN_APP_STATUS.lock().clone();
        let message = if why.is_empty() { "Rustify's own Spotify player isn't connected yet. Try again in a moment.".to_string() } else { format!("Rustify's own Spotify player isn't running: {why}") };
        return Err(ApiError::Player { status: 404, reason: "UNKNOWN".into(), message });
    }
    if let Some(d) = home_device(&sp.devices()?, preferred) {
        return Ok(d);
    }
    if launch_spotify() {
        for _ in 0..wait_secs {
            std::thread::sleep(Duration::from_secs(1));
            if let Some(d) = home_device(&sp.devices()?, preferred) {
                return Ok(d);
            }
        }
    }
    pick_device(&sp.devices()?, preferred).ok_or(ApiError::Player { status: 404, reason: "NO_ACTIVE_DEVICE".into(), message: String::new() })
}

pub fn fmt_ms(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn fmt_total(ms: u64) -> String {
    let mins = ms / 60_000;
    if mins >= 60 {
        format!("{} hr {} min", mins / 60, mins % 60)
    } else {
        format!("{} min {} sec", mins, (ms / 1000) % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, kind: &str, active: bool) -> Device {
        Device { id: Some(id.into()), kind: kind.into(), is_active: active, name: id.into(), ..Default::default() }
    }

    #[test]
    fn device_choice() {
        let devs = vec![dev("phone", "Smartphone", false), dev("pc", "Computer", false), dev("spk", "Speaker", true)];
        assert_eq!(pick_device(&devs, Some("phone")).as_deref(), Some("phone"));
        // The PC wins over an active phone or speaker: this computer is the default.
        assert_eq!(pick_device(&devs, Some("gone")).as_deref(), Some("pc"));
        assert_eq!(pick_device(&[dev("phone", "Smartphone", true)], None).as_deref(), Some("phone"));
        assert!(is_home(&dev("pc", "Computer", true), None) && !is_home(&dev("phone", "Smartphone", true), None));
        assert!(is_home(&dev("phone", "Smartphone", true), Some("phone")));
        let devs = vec![dev("phone", "Smartphone", false), dev("pc", "Computer", false)];
        assert_eq!(pick_device(&devs, None).as_deref(), Some("pc"));
        let mut r = dev("r", "Computer", false);
        r.is_restricted = true;
        assert_eq!(pick_device(&[r], None), None);
    }

    fn at(uri: &str) -> PlaybackState {
        PlaybackState { item: Some(Track { uri: uri.into(), ..Default::default() }), ..Default::default() }
    }

    #[test]
    fn stale_jump_back_is_doubted() {
        let mut p = Player { state: Some(at("b")), seen_reported: "b".into(), ..Default::default() };
        p.left = Some(("a".into(), Instant::now()));
        // Back to the song just left, unasked: doubted for a moment.
        assert!(p.looks_stale(Some(&at("a"))));
        // Moving on to a new song is believed.
        assert!(!p.looks_stale(Some(&at("c"))));
        // After a skip or play request, going back is real.
        p.track_cmd_at = Some(Instant::now());
        assert!(!p.looks_stale(Some(&at("a"))));
        // A doubt never lasts: after 2.5 s Spotify is believed.
        p.track_cmd_at = None;
        p.doubt_since = Some(Instant::now() - Duration::from_secs(3));
        assert!(!p.looks_stale(Some(&at("a"))));
    }

    #[test]
    fn own_player_beats_an_empty_answer() {
        let song = |uri: &str| Track { uri: uri.into(), duration_ms: 200_000, ..Default::default() };
        let mut p = Player::default();
        set_in_app_device(Some("me".into()));
        p.in_app_state(song("a"), 5_000, false);
        // "Nothing is playing" while the song runs: keep showing it.
        let st = p.with_engine(None).unwrap();
        assert!(st.is_playing && st.item.unwrap().uri == "a" && st.device.id.as_deref() == Some("me"));
        // Music playing on another device is real.
        let mut phone = at("b");
        phone.is_playing = true;
        assert_eq!(p.with_engine(Some(phone)).unwrap().item.unwrap().uri, "b");
        // Forgotten after a pause: the song stays, paused.
        let mut q = Player { state: Some(at("c")), ..Default::default() };
        q.state.as_mut().unwrap().device.is_active = true;
        let st = q.with_engine(None).unwrap();
        assert!(st.item.unwrap().uri == "c" && !st.is_playing && !st.device.is_active);
        // Paused, or long past the end of the song: nothing to insist on.
        p.in_app_state(song("a"), 5_000, true);
        assert!(p.with_engine(None).is_none());
        p.in_app_state(song("a"), 220_000, false);
        assert!(p.with_engine(None).is_none());
        set_in_app_device(None);
    }

    #[test]
    fn time_formatting() {
        assert_eq!(fmt_ms(0), "0:00");
        assert_eq!(fmt_ms(61_000), "1:01");
        assert_eq!(fmt_ms(3_725_000), "1:02:05");
        assert_eq!(fmt_total(3_900_000), "1 hr 5 min");
    }

    #[test]
    fn progress_is_clamped_and_respects_pending_seek() {
        let mut p = Player::default();
        p.state = Some(PlaybackState {
            is_playing: false,
            progress_ms: Some(5000),
            item: Some(Track { duration_ms: 10_000, ..Default::default() }),
            ..Default::default()
        });
        assert_eq!(p.progress_ms(), 5000);
        p.pending_seek = Some((8000, Instant::now()));
        assert_eq!(p.progress_ms(), 8000);
    }
}
