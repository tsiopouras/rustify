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
use std::sync::atomic::{AtomicBool, Ordering};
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

/// What the player knows about a decoded song.
struct Meta {
    format: String,
    total: Option<Duration>,
    rate: u32,
    channels: u16,
    fade: Arc<crate::dsp::FadeOut>,
}

/// Gapless: the next song, already waiting behind the current one in the same player.
struct LinedUp {
    at: NextUp,
    track: FreeTrack,
    swap: Option<FreeTrack>,
    meta: Meta,
}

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
    /// Shuffle keeps an artist's songs apart and leaves recently heard songs for later.
    pub smart_shuffle: bool,
    /// Songs heard recently (URIs), for smart shuffle.
    pub recent: std::collections::HashSet<String>,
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
    channels: u16,
    lined_up: Option<LinedUp>,
    /// How many of `list` the user chose; the rest were added to keep the music going.
    own_songs: usize,
    /// The list came to its end on its own.
    ran_out: bool,
    /// Set by the audio thread when the speakers or headphones went away.
    output_lost: Arc<AtomicBool>,
    /// Where to continue once the song is loaded (after the output was lost).
    resume_at: Option<u64>,
    /// The next song, fetched early: YouTube songs take a while to arrive.
    preload: Option<(NextUp, FreeTrack, Promise<Loaded>)>,
    /// The previous song while it fades out.
    /// Which songs to step over (trash bin, explicit, versions).
    pub market: crate::market::Market,
    fading: Option<(rodio::Player, std::time::Instant)>,
}

/// A decoded song in the effects chain.
type Song = crate::dsp::Fx<rodio::Decoder<free::MediaReader>>;

/// Smart shuffle: takes a shuffled order and moves songs just far enough that an artist doesn't
/// play twice in a row (when there's anyone else left), with recently heard songs in the second half.
fn spread(order: &[usize], first: &str, artist: impl Fn(usize) -> String, recent: impl Fn(usize) -> bool) -> Vec<usize> {
    let (heard, fresh): (Vec<usize>, Vec<usize>) = order.iter().partition(|&&i| recent(i));
    let mut left: std::collections::VecDeque<(usize, String)> = fresh.into_iter().chain(heard).map(|i| (i, artist(i))).collect();
    // The commonest artist has to be spaced out from the start, or their songs pile up at the end.
    let mut count: std::collections::HashMap<String, usize> = Default::default();
    for (_, a) in &left {
        *count.entry(a.clone()).or_default() += 1;
    }
    let mut last = first.to_string();
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let crowded = count.iter().max_by_key(|c| c.1).filter(|(a, n)| **a != last && **n * 2 > left.len()).map(|c| c.0.clone());
        let at = match &crowded {
            Some(a) => left.iter().position(|(_, x)| x == a),
            None => left.iter().position(|(_, a)| *a != last),
        };
        let (i, a) = left.remove(at.unwrap_or(0)).unwrap();
        if let Some(n) = count.get_mut(&a) {
            *n -= 1;
            if *n == 0 {
                count.remove(&a);
            }
        }
        out.push(i);
        last = a;
    }
    out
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
            smart_shuffle: true,
            recent: Default::default(),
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
            channels: 2,
            lined_up: None,
            own_songs: 0,
            ran_out: false,
            output_lost: Default::default(),
            resume_at: None,
            preload: None,
            fading: None,
            market: Default::default(),
        }
    }

    /// Where the next song in the list is, stepping over the ones that shouldn't play.
    fn following(&self) -> Option<usize> {
        let (p, n) = (self.pos?, self.order.len());
        (1..=n).map(|k| p + k).take_while(|i| *i < n || self.repeat == Repeat::All).map(|i| i % n).find(|i| {
            let t = &self.list[self.order[*i]];
            self.market.skip_reason(&t.uri(), &t.title, &t.artist, t.explicit).is_none()
        })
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
    fn prepare(&self, track: &mut FreeTrack, media: free::Media, gain: f32, fade_in: Duration) -> Result<(Song, Meta), String> {
        let dec = decoder(&media)?;
        let ch = dec.channels().get();
        let rate = dec.sample_rate().get();
        let mut total = dec.total_duration();
        // YouTube lists whole seconds, or nothing: use the real length (lyrics are matched by it).
        if let Some(d) = total.filter(|_| track.source == free::Source::YouTube) {
            // (A video file's reported length can be nonsense: only believe one close to YouTube's.)
            let real = d.as_millis() as u64;
            if track.duration_ms == 0 || real.abs_diff(track.duration_ms) < 3000 {
                track.duration_ms = real;
            } else {
                total = None;
            }
        }
        let khz = rate as f32 / 1000.0;
        let (codec, lossless) = match track.source {
            free::Source::Local => (crate::localfiles::codec(&track.id), crate::localfiles::is_lossless(&track.id)),
            free::Source::YouTube => ("AAC".into(), false),
            _ => ("MP3".into(), false),
        };
        let tail = if lossless { " · lossless" } else { "" };
        let format = format!("{codec} · {khz:.1} kHz · {}{tail}", if ch >= 2 { "stereo" } else { "mono" });
        let fade = crate::dsp::FadeOut::new();
        let song = crate::dsp::Fx::new(dec, self.fx.clone(), gain, fade_in, fade.clone());
        Ok((song, Meta { format, total, rate, channels: ch, fade }))
    }

    /// `track` is the song playing now.
    fn now_playing(&mut self, track: FreeTrack, m: Meta) {
        self.current = Some(track);
        self.format = Some(m.format);
        (self.total, self.rate, self.channels, self.fade) = (m.total, m.rate, m.channels, m.fade);
    }

    fn advance_to(&mut self, at: NextUp) {
        match at {
            NextUp::Queued => {
                if !self.up_next.is_empty() {
                    self.up_next.remove(0);
                }
            }
            NextUp::At(i) => self.pos = Some(i),
        }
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
        let np = self.following()?;
        Some((NextUp::At(np), self.list[self.order[np]].clone()))
    }

    fn ensure_output(&mut self) -> bool {
        if self.player.is_some() {
            return true;
        }
        let lost = self.output_lost.clone();
        lost.store(false, Ordering::Relaxed);
        let watched = rodio::DeviceSinkBuilder::from_default_device().and_then(|b| {
            b.with_error_callback(move |e| {
                use rodio::cpal::ErrorKind;
                if matches!(e.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated) {
                    lost.store(true, Ordering::Relaxed);
                }
                crate::report::log(format!("Sound output: {e}"));
            })
            .open_stream()
        });
        match watched.or_else(|_| rodio::DeviceSinkBuilder::open_default_sink()) {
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
        self.lined_up = None;
        self.fading = None;
    }

    /// Open the sound output again (it was unplugged or changed) and carry on where the song was.
    pub fn reopen_output(&mut self, ctx: &egui::Context, shield: &Arc<Shield>) {
        let (at, playing) = (self.progress_ms(), self.wants_play);
        self.player = None;
        self.sink = None;
        self.lined_up = None;
        self.fading = None;
        if let Some(t) = self.current.clone() {
            self.start(ctx, shield, t);
            self.resume_at = Some(at);
            self.wants_play = playing && self.player.is_some();
        }
    }

    /// The song playing now came from the list itself, not from what was added to keep going.
    pub fn from_context(&self) -> bool {
        self.pos.and_then(|p| self.order.get(p)).is_none_or(|i| *i < self.own_songs)
    }

    pub fn has(&self, uri: &str) -> bool {
        self.list.iter().any(|t| t.uri() == uri)
    }

    /// Songs left to play after this one.
    pub fn remaining(&self) -> usize {
        self.up_next.len() + self.pos.map_or(0, |p| self.order.len().saturating_sub(p + 1))
    }

    /// The last `n` songs up to and including this one.
    pub fn just_played(&self, n: usize) -> Vec<String> {
        let end = self.pos.map_or(0, |p| p + 1).min(self.order.len());
        self.order[end.saturating_sub(n)..end].iter().map(|i| self.list[*i].uri()).collect()
    }

    /// (title, artist) of every song in the list, lower case.
    pub fn titles(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.list.iter().map(|t| (t.title.to_lowercase(), t.artist.to_lowercase()))
    }

    /// Add songs to the end of what's playing. True when the last song had already run out.
    pub fn extend(&mut self, tracks: Vec<FreeTrack>) -> bool {
        let added = !tracks.is_empty();
        for t in tracks {
            self.order.push(self.list.len());
            self.list.push(t);
        }
        added && self.ran_out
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

    /// How long the rest of the queue takes, and how many songs that is.
    pub fn time_left(&self) -> (usize, u64) {
        let rest = self.pos.map_or(&[][..], |p| self.order.get(p + 1..).unwrap_or(&[]));
        let all = self.up_next.iter().chain(rest.iter().filter_map(|i| self.list.get(*i)));
        all.fold((0, 0), |(n, ms), t| (n + 1, ms + t.duration_ms))
    }

    /// Start the song being loaded (or the next one that is) from here.
    pub fn start_from(&mut self, ms: u64) {
        self.resume_at = Some(ms);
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
            if self.smart_shuffle {
                let first = self.list[start].artist.to_lowercase();
                self.order = spread(&self.order, &first, |i| self.list[i].artist.to_lowercase(), |i| self.recent.contains(&self.list[i].uri()));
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
        self.own_songs = list.len();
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
        self.lined_up = None;
        self.ran_out = false;
        self.resume_at = None;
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
        if self.pos.is_none() {
            return;
        }
        if let Some(p) = self.following() {
            self.pos = Some(p);
        } else {
            // End of the list.
            if let Some(pl) = &self.player {
                pl.pause();
            }
            self.wants_play = false;
            self.ran_out = auto;
            return;
        }
        let t = self.list[self.order[self.pos.unwrap_or(0)]].clone();
        self.start(ctx, shield, t);
    }

    /// Jump to a song in the queue, as numbered in `queue_view`. Songs before it are skipped,
    /// but songs queued by hand stay queued when jumping past them into the list.
    pub fn jump(&mut self, ctx: &egui::Context, shield: &Arc<Shield>, i: usize) {
        let t = if i < self.up_next.len() {
            self.up_next.drain(..i);
            self.up_next.remove(0)
        } else {
            let Some(p) = self.pos.map(|p| p + 1 + i - self.up_next.len()) else { return };
            let Some(t) = self.order.get(p).and_then(|&x| self.list.get(x)).cloned() else { return };
            self.pos = Some(p);
            t
        };
        self.skipped = 0;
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
        if self.output_lost.swap(false, Ordering::Relaxed) {
            self.reopen_output(ctx, shield);
        }
        if let Some((job, p)) = &self.loading {
            if let Some(result) = p.ready() {
                let job = *job;
                let result = result.clone();
                self.loading = None;
                if job == self.generation {
                    changed = true;
                    let result = result.and_then(|(bytes, gain, swap)| {
                        self.swap(swap);
                        let mut t = self.current.clone().ok_or("Stopped.")?;
                        let (dec, meta) = self.prepare(&mut t, bytes, gain, Duration::ZERO)?;
                        self.now_playing(t, meta);
                        Ok(dec)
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
                                if let Some(at) = self.resume_at.take().filter(|at| *at > 1000) {
                                    let _ = pl.try_seek(Duration::from_millis(at));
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
        if let Some(l) = self.lined_up.take() {
            if self.player.as_ref().is_some_and(|p| p.len() < 2) {
                // The last song ran out and this one followed without a gap.
                self.advance_to(l.at);
                self.current = Some(l.track.clone());
                self.swap(l.swap);
                let track = self.current.clone().unwrap_or(l.track);
                self.now_playing(track, l.meta);
                return true;
            }
            // Still what's next? (Else it ends as soon as it starts, and the right song plays.)
            if next.as_ref().is_some_and(|(_, t)| t.uri() == l.track.uri()) {
                self.lined_up = Some(LinedUp { at: next.unwrap().0, ..l });
                ctx.request_repaint_after(Duration::from_millis(250));
                return false;
            }
            l.meta.fade.start.store(0, Ordering::Relaxed);
        }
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
            && (t.source == free::Source::YouTube && pos > 8_000 || left <= cf + 25_000)
        {
            let p = Self::fetch(shield, ctx, t.clone(), self.level);
            self.preload = Some((nx, t, p));
        }
        if self.crossfade == 0 || total < cf * 3 || pos > total {
            // No crossfade: line the next song up right behind this one, so nothing is silent in
            // between. (Only when both have the same shape; else it starts a moment later.)
            if left > 12_000 || self.player.as_ref().is_none_or(|p| p.len() != 1) {
                return false;
            }
            if let Some((at, mut track, p)) = self.preload.take() {
                match p.ready() {
                    Some(Ok((media, gain, swap))) => match self.prepare(&mut track, media.clone(), *gain, Duration::ZERO) {
                        Ok((song, meta)) if meta.rate == self.rate && meta.channels == self.channels => {
                            let swap = swap.clone();
                            if let Some(pl) = &self.player {
                                pl.append(song);
                            }
                            self.lined_up = Some(LinedUp { at, track, swap, meta });
                        }
                        _ => self.preload = Some((at, track, p)),
                    },
                    _ => self.preload = Some((at, track, p)),
                }
            }
            return false;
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
        self.fade.start.store((pos as f64 / 1000.0 * self.rate as f64) as u64, Ordering::Relaxed);
        self.fade.len.store((self.crossfade as u64) * self.rate as u64, Ordering::Relaxed);
        let old = self.player.take();
        let next = rodio::Player::connect_new(sink.mixer());
        self.advance_to(nx);
        self.current = Some(t.clone());
        self.swap(swap);
        let mut t = self.current.clone().unwrap_or(t);
        // …while the next one fades in on its own player.
        match self.prepare(&mut t, bytes, gain, Duration::from_secs(self.crossfade as u64)) {
            Ok((src, meta)) => {
                self.now_playing(t, meta);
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
            context: self.context.as_ref().filter(|_| self.from_context()).map(|c| crate::api::Context { uri: c.clone(), kind: "playlist".into() }),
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
    fn smart_shuffle_spreads() {
        let artists = ["a", "a", "a", "a", "b", "b", "c", "a", "d"];
        let order: Vec<usize> = (0..9).collect();
        let s = super::spread(&order, "b", |i| artists[i].into(), |_| false);
        let mut all = s.clone();
        all.sort();
        assert_eq!(all, order);
        assert!(s.windows(2).all(|w| artists[w[0]] != artists[w[1]]), "{s:?}");
        // One artist only: every song still plays once.
        assert_eq!(super::spread(&order, "x", |_| "x".into(), |_| false).len(), 9);
        // Heard recently: after the fresh ones (different artists, so nothing else moves).
        let s = super::spread(&order, "", |i| i.to_string(), |i| i < 3);
        assert_eq!(s, [3, 4, 5, 6, 7, 8, 0, 1, 2]);
    }

    /// What gapless relies on: a song lined up behind another follows without one silent sample,
    /// and the player says when it did and starts counting its time from zero.
    #[test]
    fn songs_follow_without_a_gap() {
        use rodio::buffer::SamplesBuffer;
        use std::num::NonZero;
        let tone = |v: f32| SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(8000).unwrap(), vec![v; 16_000]);
        let fx = std::sync::Arc::new(crate::dsp::Shared::default());
        let song = |v| crate::dsp::Fx::new(tone(v), fx.clone(), 1.0, std::time::Duration::ZERO, crate::dsp::FadeOut::new());
        let (player, mut out) = rodio::Player::new();
        player.append(song(0.5));
        player.append(song(0.25));
        assert_eq!(player.len(), 2);
        let heard: Vec<f32> = (0..31_000).map(|_| out.next().unwrap()).skip_while(|s| *s == 0.0).collect();
        assert!(heard.len() > 28_000 && heard.iter().all(|s| *s > 0.2), "silence between the songs");
        assert_eq!(player.len(), 1);
        assert!(player.get_pos().as_millis() < 1000, "{:?}", player.get_pos());
    }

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
