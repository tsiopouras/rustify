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
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Off,
    All,
    One,
}

type Loaded = Result<Vec<u8>, String>;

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
    pub context: Option<String>,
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
            context: None,
        }
    }

    fn ensure_output(&mut self) -> bool {
        if self.player.is_some() {
            return true;
        }
        match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                let player = rodio::Player::connect_new(sink.mixer());
                player.set_volume(self.volume as f32 / 100.0);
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
        self.generation += 1;
        self.format = None;
        self.current = Some(t.clone());
        self.wants_play = true;
        let shield = shield.clone();
        self.loading = Some((self.generation, spawn(ctx, move || {
            free::fetch_audio(&shield, &t)
        })));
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
            // Perceptual curve: linear sliders feel too loud at the low end.
            let f = self.volume as f32 / 100.0;
            p.set_volume(f * f);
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
                    match result.and_then(|bytes| rodio::Decoder::new(Cursor::new(bytes)).map_err(|e| format!("Couldn't decode this song ({e}).")))
                    {
                        Ok(dec) => {
                            let ch = dec.channels().get();
                            let khz = dec.sample_rate().get() as f32 / 1000.0;
                            let (codec, lossless) = match self.current.as_ref() {
                                Some(t) if t.source == free::Source::Local => (crate::localfiles::codec(&t.id), crate::localfiles::is_lossless(&t.id)),
                                Some(t) if t.source == free::Source::YouTube => ("AAC".into(), false),
                                _ => ("MP3".into(), false),
                            };
                            let tail = if lossless { " · lossless" } else { "" };
                            self.format = Some(format!("{codec} · {khz:.1} kHz · {}{tail}", if ch >= 2 { "stereo" } else { "mono" }));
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
                            self.errors.push(format!("Couldn't play “{title}”. {e}"));
                            self.wants_play = false;
                        }
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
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
