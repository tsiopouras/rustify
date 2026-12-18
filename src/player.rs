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
        }
    }
}

impl Player {
    pub fn item(&self) -> Option<&Track> {
        self.state.as_ref().and_then(|s| s.item.as_ref())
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
        if let Some(p) = &self.poll
            && let Some(result) = p.ready() {
                match result {
                    Ok(state) => {
                        let old = self.current_uri().to_string();
                        self.state = state.clone();
                        self.fetched_at = Instant::now();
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
                        changed = old != self.current_uri();
                    }
                    Err(e) => self.poll_error = Some(e.clone()),
                }
                self.has_polled = true;
                self.poll = None;
                let base = if focused { 1000 } else { 3000 };
                let backoff = if self.poll_error.as_ref().is_some_and(|e| e.is_offline()) { 4000 } else { 0 };
                self.next_poll = Instant::now() + Duration::from_millis(base + backoff);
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
            self.poll_soon(Duration::from_millis(300));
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
                self.command(sp, ctx, CmdKind::Pause, "Sleep timer couldn't pause playback", |sp| sp.pause());
            }
            self.events.push(PlayerEvent::Info("Sleep timer ended — playback paused".into()));
        }

        // Next poll.
        if self.poll.is_none() && Instant::now() >= self.next_poll {
            let sp2 = sp.clone();
            self.poll = Some(spawn(ctx, move || sp2.playback()));
            self.next_poll = Instant::now() + Duration::from_secs(30);
        }
        changed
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
        let sp2 = sp.clone();
        self.cmds.push(Cmd { kind, label: label.to_string(), promise: spawn(ctx, move || f(&sp2)) });
    }

    /// Start playback, recovering automatically when no device is active by choosing the
    /// preferred (or only/first) available device.
    pub fn play(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, req: PlayRequest) {
        let preferred = self.preferred_device.clone();
        self.command(sp, ctx, CmdKind::Play, "Couldn't start playback", move |sp| {
            let attempt = |device: &Option<String>| match sp.play(&req, device) {
                Err(e) if !matches!(e.reason(), "NO_ACTIVE_DEVICE" | "PREMIUM_REQUIRED") && !e.is_offline() => {
                    match &req.fallback {
                        Some(fb) => sp.play(fb, device),
                        None => Err(e),
                    }
                }
                r => r,
            };
            let result = match attempt(&None) {
                Err(e) if e.reason() == "NO_ACTIVE_DEVICE" => {
                    let dev = ensure_device(sp, preferred.as_deref())?;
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
                let d = ensure_device(sp, preferred.as_deref())?;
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

    fn dispatch_play_pause(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, play: bool) {
        self.last_sent = Some(play);
        if play {
            self.play(sp, ctx, PlayRequest::default());
        } else {
            self.command(sp, ctx, CmdKind::Pause, "Couldn't pause", |sp| sp.pause());
        }
    }

    pub fn seek(&mut self, sp: &Arc<Spotify>, ctx: &egui::Context, ms: u64) {
        let ms = ms.min(self.duration_ms().saturating_sub(500));
        self.pending_seek = Some((ms, Instant::now()));
        self.command(sp, ctx, CmdKind::Seek, "Couldn't seek", move |sp| sp.seek(ms));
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
        self.queue_for = self.current_uri().to_string();
        self.queue = Some(spawn(ctx, move || sp2.queue()));
    }
}

pub fn pick_device(devices: &[Device], preferred: Option<&str>) -> Option<String> {
    let usable: Vec<&Device> = devices.iter().filter(|d| !d.is_restricted && d.id.is_some()).collect();
    let here = this_pc_name().to_lowercase();
    usable
        .iter()
        .find(|d| d.id.as_deref() == preferred && preferred.is_some())
        .or_else(|| usable.iter().find(|d| d.is_active))
        // Default to this computer.
        .or_else(|| usable.iter().find(|d| !here.is_empty() && d.name.to_lowercase() == here))
        .or_else(|| usable.iter().find(|d| d.kind.eq_ignore_ascii_case("computer")))
        .or(usable.first())
        .and_then(|d| d.id.clone())
}

pub fn this_pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Start the Spotify app on this computer, minimised, so it can be the playback device.
pub fn launch_spotify() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let classic = std::env::var("APPDATA").map(|a| std::path::PathBuf::from(a).join("Spotify").join("Spotify.exe"));
        if let Ok(exe) = classic {
            if exe.exists() && std::process::Command::new(exe).arg("--minimized").spawn().is_ok() {
                return;
            }
        }
        // Microsoft Store install: start it through its protocol handler.
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", "/min", "spotify:"]).creation_flags(NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("spotify").arg("--minimized").spawn();
    }
}

/// A device to play on: an available one, or this PC after starting Spotify here.
pub fn ensure_device(sp: &Spotify, preferred: Option<&str>) -> ApiResult<String> {
    if let Some(d) = pick_device(&sp.devices()?, preferred) {
        return Ok(d);
    }
    launch_spotify();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_secs(1));
        if let Some(d) = pick_device(&sp.devices()?, preferred) {
            return Ok(d);
        }
    }
    Err(ApiError::Player { status: 404, reason: "NO_ACTIVE_DEVICE".into(), message: String::new() })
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
        assert_eq!(pick_device(&devs, Some("gone")).as_deref(), Some("spk"));
        let devs = vec![dev("phone", "Smartphone", false), dev("pc", "Computer", false)];
        assert_eq!(pick_device(&devs, None).as_deref(), Some("pc"));
        let mut r = dev("r", "Computer", false);
        r.is_restricted = true;
        assert_eq!(pick_device(&[r], None), None);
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
