//! Free-mode audio engine: Rustify downloads and decodes the song itself (rodio).
//!
//! It exposes its state as a Spotify-shaped `PlaybackState`, so the player bar, full-screen
//! view, lyrics and mini player work the same in both modes.

use crate::api::{Actions, Device, Disallows, PlaybackState};
use crate::data::spawn;
use crate::free::{self, FreeTrack};
use crate::net::Shield;
use eframe::egui;
use poll_promise::Promise;
use rodio::Source;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Off,
    All,
    One,
}

/// The song's bytes, its volume-levelling gain, and the version that replaced it (when the
/// original upload can't be played).
type Loaded = Result<(free::Media, f32, Option<FreeTrack>), String>;

/// What plays after the current song: the first "Add to queue" song, or a list position.
#[derive(Clone, Copy)]
enum NextUp {
    Queued,
    At(usize),
}

pub struct LocalPlayer {
    sink: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    pub list: Vec<FreeTrack>,
    /// Play order (indices into `list`); shuffled when shuffle is on.
    order: Vec<usize>,
    pos: Option<usize>,
    /// Songs added with "Add to queue", played before the rest of the list.
    pub up_next: Vec<FreeTrack>,
    current: Option<FreeTrack>,
    loading: Option<(u64, Promise<Loaded>)>,
    generation: u64,
    wants_play: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: u32,
    /// What was actually decoded, e.g. "MP3 · 44.1 kHz · stereo".
    pub format: Option<String>,
    pub errors: Vec<String>,
    /// Songs whose upload didn't work and the one now used instead: (old URI, new song).
    pub swaps: Vec<(String, FreeTrack)>,
    /// Songs in a row that couldn't be played and were skipped.
    skipped: u32,
    pub context: Option<String>,
    /// Effects shared with the audio thread (EQ, karaoke, visualizer tap).
    pub fx: Arc<crate::dsp::Shared>,
    /// Volume levelling and crossfade length (seconds, 0 = off), from Settings.
    pub level: bool,
    pub crossfade: u32,
    /// The current song's fade-out control, length and sample rate.
    fade: Arc<crate::dsp::FadeOut>,
    total: Option<Duration>,
    rate: u32,
    /// The next song, fetched early: for a crossfade, or because YouTube songs take a while to arrive.
    preload: Option<(NextUp, FreeTrack, Promise<Loaded>)>,
    /// The previous song while it fades out.
    fading: Option<(rodio::Player, std::time::Instant)>,
}

/// Slider percent → amplitude. Squared through the middle (a linear slider is too loud low down),
/// but never below a tenth of linear, so 1–9% stay audible and every step is a step.
pub fn gain(percent: u32) -> f32 {
    let f = percent.min(100) as f32 / 100.0;
    (f * f).max(f * 0.1)
}

/// Seekable with a known size, or rodio only seeks forwards (clicking back in a song fails).
pub fn decoder(media: &free::Media) -> Result<rodio::Decoder<free::MediaReader>, String> {
    let mut builder = rodio::Decoder::builder().with_data(media.open()?).with_seekable(true);
    if let Some(len) = media.len() {
        builder = builder.with_byte_len(len);
    }
    builder.build().map_err(|e| format!("Couldn't decode this song ({e})."))
}

impl LocalPlayer {
    pub fn new(volume: u32) -> Self {
        Self {
            sink: None,
            player: None,
            list: Vec::new(),
            order: Vec::new(),
            pos: None,
            up_next: Vec::new(),
            current: None,
            loading: None,
            generation: 0,
            wants_play: false,
            shuffle: false,
            repeat: Repeat::Off,
            volume,
            format: None,
            errors: Vec::new(),
            swaps: Vec::new(),
            skipped: 0,
            context: None,
            fx: Arc::new(crate::dsp::Shared::default()),
            level: false,
            crossfade: 0,
            fade: crate::dsp::FadeOut::new(),
            total: None,
            rate: 44_100,
            preload: None,
            fading: None,
        }
    }

    fn fetch(shield: &Arc<Shield>, ctx: &egui::Context, t: FreeTrack, level: bool) -> Promise<Loaded> {
        let shield = shield.clone();
        spawn(ctx, move || {
            let (media, swap) = free::fetch_playable(&shield, &t)?;
            let gain = if level { crate::dsp::level_gain(&media) } else { 1.0 };
            Ok((media, gain, swap))
        })
    }

    /// Decode a song and wrap it in the effects chain; describes the format for the audio card.
    fn prepare(&mut self, media: free::Media, gain: f32, fade_in: Duration) -> Result<crate::dsp::Fx<rodio::Decoder<free::MediaReader>>, String> {
        let dec = decoder(&media)?;
        let ch = dec.channels().get();
        self.rate = dec.sample_rate().get();
        self.total = dec.total_duration();
        // YouTube lists whole seconds, or nothing: use the real length (lyrics are matched by it).
        if let (Some(t), Some(d)) = (self.current.as_mut().filter(|t| t.source == free::Source::YouTube), self.total) {
            // (A video file's reported length can be nonsense: only believe one close to YouTube's.)
            let real = d.as_millis() as u64;
            if t.duration_ms == 0 || real.abs_diff(t.duration_ms) < 3000 {
                t.duration_ms = real;
            } else {
                self.total = None;
            }
        }
        let khz = self.rate as f32 / 1000.0;
        let (codec, lossless) = match self.current.as_ref() {
            Some(t) if t.source == free::Source::Local => (crate::localfiles::codec(&t.id), crate::localfiles::is_lossless(&t.id)),
            Some(t) if t.source == free::Source::YouTube => ("AAC".into(), false),
            _ => ("MP3".into(), false),
        };
        let tail = if lossless { " · lossless" } else { "" };
        self.format = Some(format!("{codec} · {khz:.1} kHz · {}{tail}", if ch >= 2 { "stereo" } else { "mono" }));
        self.fade = crate::dsp::FadeOut::new();
        Ok(crate::dsp::Fx::new(dec, self.fx.clone(), gain, fade_in, self.fade.clone()))
    }

    /// Another upload took a song's place: use it from now on.
    fn swap(&mut self, new: Option<FreeTrack>) {
        let (Some(new), Some(old)) = (new, self.current.as_ref().map(|t| t.uri())) else { return };
        for t in self.list.iter_mut().filter(|t| t.uri() == old) {
            *t = new.clone();
        }
        self.current = Some(new.clone());
        self.swaps.push((old, new));
    }

    fn peek_next(&self) -> Option<(NextUp, FreeTrack)> {
        if self.repeat == Repeat::One {
            return None;
        }
        if let Some(t) = self.up_next.first() {
            return Some((NextUp::Queued, t.clone()));
        }
        let p = self.pos?;
        let n = self.order.len();
        let np = if p + 1 < n { p + 1 } else if self.repeat == Repeat::All && n > 0 { 0 } else { return None };
        Some((NextUp::At(np), self.list[self.order[np]].clone()))
    }

    fn ensure_output(&mut self) -> bool {
        if self.player.is_some() {
            return true;
        }
        match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                let player = rodio::Player::connect_new(sink.mixer());
                player.set_volume(gain(self.volume));
                self.player = Some(player);
                self.sink = Some(sink);
                true
            }
            Err(e) => {
                self.errors.push(format!("No audio output device is available ({e})."));
                false
            }
        }
    }

    /// Stop playback (used when switching back to Spotify).
    pub fn stop(&mut self) {
        if let Some(p) = &self.player {
            p.clear();
        }
        self.wants_play = false;
        self.loading = None;
        self.current = None;
        self.preload = None;
        self.fading = None;
    }

    pub fn current(&self) -> Option<&FreeTrack> {
        self.current.as_ref()
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.wants_play && self.current.is_some()
    }

    fn make_order(&mut self, start: usize) {
        self.order = (0..self.list.len()).collect();
        if self.shuffle && self.list.len() > 1 {
            // Fisher–Yates, keeping the chosen song first.
            self.order.retain(|&i| i != start);
            let mut bytes = vec![0u8; self.order.len() * 4];
            let _ = getrandom::fill(&mut bytes);
            for i in (1..self.order.len()).rev() {
                let r = u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap_or([0; 4])) as usize % (i + 1);
                self.order.swap(i, r);
            }
            self.order.insert(0, start);
            self.pos = Some(0);
        } else {
            self.pos = Some(start.min(self.list.len().saturating_sub(1)));
        }
    }

    pub fn play_list(&mut self, ctx: &egui::Context, shield: &Arc<Shield>, list: Vec<FreeTrack>, start: usize, context: Option<String>) {
        if list.is_empty() {
            return;
        }
        let start = start.min(list.len() - 1);
        self.list = list;
        self.skipped = 0;
        self.context = context;
        self.make_order(start);
        let t = self.list[self.order[self.pos.unwrap_or(0)]].clone();
        self.start(ctx, shield, t);
    }

    fn start(&mut self, ctx: &egui::Context, shield: &Arc<Shield>, t: FreeTrack) {
        if !self.ensure_output() {
            return;
        }
        if let Some(p) = &self.player {
            p.clear();
        }
        // Already fetched as "next"? Then it starts at once.
        let ready = self.preload.take().filter(|(_, n, p)| n.uri() == t.uri() && !matches!(p.ready(), Some(Err(_)))).map(|(.., p)| p);
        ctx.request_repaint();
        // A manual change ends any crossfade in progress.
        self.fading = None;
        self.generation += 1;
        self.format = None;
        self.current = Some(t.clone());
        self.wants_play = true;
        let level = self.level;
        self.loading = Some((self.generation, ready.unwrap_or_else(|| Self::fetch(shield, ctx, t, level))));
    }

    /// Advance; `auto` is true when the previous song simply ended.
    pub fn next(&mut self, ctx: &egui::Context, shield: &Arc<Shield>, auto: bool) {
        if auto && self.repeat == Repeat::One {
            if let Some(t) = self.current.clone() {
                self.start(ctx, shield, t);
            }
            return;
        }
        if !self.up_next.is_empty() {
            let t = self.up_next.remove(0);
            self.start(ctx, shield, t);
            return;
        }
        let Some(p) = self.pos else { return };
        let n = self.order.len();
        if p + 1 < n {
            self.pos = Some(p + 1);
        } else if self.repeat == Repeat::All && n > 0 {
            self.pos = Some(0);
        } else {
            // End of the list.
            if let Some(pl) = &self.player {
                pl.pause();
            }
            self.wants_play = false;
            return;
        }
        let t = self.list[self.order[self.pos.unwrap_or(0)]].clone();
        self.start(ctx, shield, t);
    }

    pub fn prev(&mut self, ctx: &egui::Context, shield: &Arc<Shield>) {
        if self.progress_ms() > 3500 {
            self.seek(0);
            return;
        }
        let Some(p) = self.pos else { return };
        let i = if p > 0 { p - 1 } else if self.repeat == Repeat::All { self.order.len().saturating_sub(1) } else { 0 };
        self.pos = Some(i);
        if let Some(&idx) = self.order.get(i) {
            let t = self.list[idx].clone();
            self.start(ctx, shield, t);
        }
    }

    pub fn toggle(&mut self, ctx: &egui::Context, shield: &Arc<Shield>) {
        let Some(player) = &self.player else {
            if let Some(t) = self.current.clone() {
                self.start(ctx, shield, t);
            }
            return;
        };
        if self.wants_play {
            player.pause();
            self.wants_play = false;
        } else {
            self.wants_play = true;
            if player.empty() && self.loading.is_none() {
                if let Some(t) = self.current.clone() {
                    self.start(ctx, shield, t);
                }
            } else {
                player.play();
            }
        }
    }

    pub fn seek(&mut self, ms: u64) {
        if let Some(p) = &self.player {
            if p.try_seek(Duration::from_millis(ms)).is_err() {
                self.errors.push("This song can't be seeked.".into());
            }
        }
    }

    pub fn set_volume(&mut self, v: u32) {
        self.volume = v.min(100);
        if let Some(p) = &self.player {
            p.set_volume(gain(self.volume));
        }
    }

    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        if let Some(cur) = self.pos.and_then(|p| self.order.get(p).copied()) {
            self.make_order(cur);
        }
    }

    pub fn progress_ms(&self) -> u64 {
        self.player.as_ref().map(|p| p.get_pos().as_millis() as u64).unwrap_or(0)
    }

    /// Call every frame. Returns true when the current song changed.
    pub fn tick(&mut self, ctx: &egui::Context, shield: &Arc<Shield>) -> bool {
        let mut changed = false;
        if let Some((job, p)) = &self.loading {
            if let Some(result) = p.ready() {
                let job = *job;
                let result = result.clone();
                self.loading = None;
                if job == self.generation {
                    changed = true;
                    let result = result.and_then(|(bytes, gain, swap)| {
                        self.swap(swap);
                        self.prepare(bytes, gain, Duration::ZERO)
                    });
                    match result {
                        Ok(dec) => {
                            self.skipped = 0;
                            self.set_volume(self.volume);
                            if let Some(pl) = &self.player {
                                pl.append(dec);
                                if self.wants_play {
                                    pl.play();
                                } else {
                                    pl.pause();
                                }
                            }
                        }
                        Err(e) => {
                            let title = self.current.as_ref().map(|t| t.title.clone()).unwrap_or_default();
                            // One bad song shouldn't stop the music; a broken connection would skip everything.
                            let skip = self.wants_play && self.skipped < 3 && self.repeat != Repeat::One && crate::ytdlp::is_video_problem(&e) && self.peek_next().is_some();
                            self.errors.push(format!("Couldn't play “{title}”{}. {e}", if skip { ", so it was skipped" } else { "" }));
                            if skip {
                                self.skipped += 1;
                                self.next(ctx, shield, false);
                            } else {
                                self.wants_play = false;
                            }
                        }
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        changed |= self.tick_crossfade(ctx, shield);
        // Song finished on its own → next.
        if self.wants_play && self.loading.is_none() && self.current.is_some() {
            if let Some(p) = &self.player {
                if p.empty() {
                    self.next(ctx, shield, true);
                    changed = true;
                }
            }
        }
        changed
    }

    /// Crossfade: fetch the next song a little early, then start it fading in on a second
    /// player while this one fades out. Returns true when the song changed.
    fn tick_crossfade(&mut self, ctx: &egui::Context, shield: &Arc<Shield>) -> bool {
        if self.fading.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(self.crossfade as u64 + 1)) {
            self.fading = None;
        }
        if !self.wants_play || self.loading.is_some() || self.player.as_ref().is_none_or(|p| p.empty()) {
            return false;
        }
        // Shuffle, repeat or the queue may have changed what's next since it was fetched.
        let next = self.peek_next();
        match (&mut self.preload, &next) {
            (Some((nx, t, _)), Some((n, want))) if t.uri() == want.uri() => *nx = *n,
            (p, _) => *p = None,
        }
        let total = self.total.map(|d| d.as_millis() as u64).or(self.current.as_ref().map(|t| t.duration_ms)).unwrap_or(0);
        let cf = self.crossfade as u64 * 1000;
        let pos = self.progress_ms();
        let left = total.saturating_sub(pos);
        if self.preload.is_none()
            && let Some((nx, t)) = next
            && (t.source == free::Source::YouTube && pos > 8_000 || self.crossfade > 0 && total >= cf * 3 && left <= cf + 8_000)
        {
            let p = Self::fetch(shield, ctx, t.clone(), self.level);
            self.preload = Some((nx, t, p));
        }
        if self.crossfade == 0 || total < cf * 3 || pos > total {
            return false; // off, or too short to crossfade
        }
        if left > cf {
            ctx.request_repaint_after(Duration::from_millis(250));
            return false;
        }
        let Some((nx, t, p)) = self.preload.take() else { return false };
        let Some(Ok((bytes, gain, swap))) = p.ready().cloned() else {
            // Not downloaded in time, or it failed: the normal change happens at the end.
            self.preload = Some((nx, t, p));
            return false;
        };
        let Some(sink) = &self.sink else { return false };
        // Fade the current song out from here…
        self.fade.start.store((pos as f64 / 1000.0 * self.rate as f64) as u64, std::sync::atomic::Ordering::Relaxed);
        self.fade.len.store((self.crossfade as u64) * self.rate as u64, std::sync::atomic::Ordering::Relaxed);
        let old = self.player.take();
        let next = rodio::Player::connect_new(sink.mixer());
        match nx {
            NextUp::Queued => {
                if !self.up_next.is_empty() {
                    self.up_next.remove(0);
                }
            }
            NextUp::At(i) => self.pos = Some(i),
        }
        self.current = Some(t);
        self.swap(swap);
        // …while the next one fades in on its own player.
        match self.prepare(bytes, gain, Duration::from_secs(self.crossfade as u64)) {
            Ok(src) => {
                next.append(src);
                next.play();
                self.player = Some(next);
                self.set_volume(self.volume);
                self.fading = old.map(|o| (o, std::time::Instant::now()));
            }
            Err(e) => {
                self.player = old;
                self.errors.push(e);
            }
        }
        true
    }

    /// Spotify-shaped state for the shared player UI.
    pub fn state(&self) -> Option<PlaybackState> {
        let t = self.current.as_ref()?;
        Some(PlaybackState {
            device: Device {
                id: Some("rustify-local".into()),
                is_active: true,
                name: "This computer".into(),
                kind: "Computer".into(),
                volume_percent: Some(self.volume),
                supports_volume: true,
                ..Default::default()
            },
            repeat_state: match self.repeat {
                Repeat::Off => "off",
                Repeat::All => "context",
                Repeat::One => "track",
            }
            .into(),
            shuffle_state: self.shuffle,
            context: self.context.as_ref().map(|c| crate::api::Context { uri: c.clone(), kind: "playlist".into() }),
            progress_ms: Some(self.progress_ms()),
            is_playing: self.is_playing() && self.loading.is_none(),
            item: Some(t.to_track()),
            currently_playing_type: "track".into(),
            actions: Actions { disallows: Disallows { seeking: self.loading.is_some(), ..Default::default() } },
            ..Default::default()
        })
    }

    pub fn queue_view(&self) -> Vec<FreeTrack> {
        let mut out = self.up_next.clone();
        if let Some(p) = self.pos {
            out.extend(self.order.iter().skip(p + 1).filter_map(|&i| self.list.get(i).cloned()));
        }
        out.truncate(50);
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn volume_curve() {
        use super::gain;
        assert_eq!(gain(0), 0.0);
        assert_eq!(gain(100), 1.0);
        // Every percent is louder than the one below it, and 1% isn't silence (-60 dB).
        assert!((1..=100).all(|p| gain(p) > gain(p - 1)));
        assert!((gain(1) - 0.001).abs() < 1e-6);
        assert!((gain(50) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn seeks_backwards() {
        use rodio::Source;
        // 3 s of 8 kHz mono 16-bit WAV, a ramp so positions are recognisable.
        let n = 24_000u32;
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + n * 2).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(8000u32.to_le_bytes());
        w.extend(16000u32.to_le_bytes());
        w.extend(2u16.to_le_bytes());
        w.extend(16u16.to_le_bytes());
        w.extend(b"data");
        w.extend((n * 2).to_le_bytes());
        for i in 0..n {
            w.extend(((i % 30_000) as i16).to_le_bytes());
        }
        let media = crate::free::Media::Mem(std::sync::Arc::new(w));
        let mut d = super::decoder(&media).unwrap();
        assert!(d.total_duration().is_some_and(|t| t.as_millis().abs_diff(3000) < 50));
        d.try_seek(std::time::Duration::from_secs(2)).unwrap();
        let late = d.next().unwrap();
        d.try_seek(std::time::Duration::from_millis(500)).unwrap();
        let early = d.next().unwrap();
        assert!(early < late, "back seek landed at {early} vs {late}");
    }
}
