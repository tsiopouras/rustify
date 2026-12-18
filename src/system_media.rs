#![cfg_attr(not(windows), allow(dead_code))]
//! Windows media integration: the song, its cover and play/pause/next/previous in the volume
//! popup, on the lock screen and wherever Windows shows "now playing" (System Media Transport
//! Controls, through `souvlaki`). Other platforms get a no-op.

/// What the system controls asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekTo(u64),
}

/// What's playing, as Windows should show it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A local image file (Windows loads it itself).
    pub cover_file: Option<std::path::PathBuf>,
    pub duration_ms: u64,
}

#[cfg(windows)]
pub use win::SystemMedia;

#[cfg(windows)]
mod win {
    use super::{MediaCommand, NowPlaying};
    use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
    use std::sync::mpsc::{channel, Receiver};
    use std::time::{Duration, Instant};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    pub struct SystemMedia {
        controls: MediaControls,
        events: Receiver<MediaCommand>,
        shown: Option<NowPlaying>,
        state: Option<(bool, Instant)>,
    }

    impl SystemMedia {
        pub fn new(window: &impl HasWindowHandle, ctx: &eframe::egui::Context) -> Option<Self> {
            let RawWindowHandle::Win32(h) = window.window_handle().ok()?.as_raw() else { return None };
            let config = PlatformConfig { display_name: "Rustify", dbus_name: "rustify", hwnd: Some(h.hwnd.get() as *mut std::ffi::c_void) };
            let mut controls = MediaControls::new(config).ok()?;
            let (tx, events) = channel();
            let ctx = ctx.clone();
            controls
                .attach(move |e| {
                    let cmd = match e {
                        MediaControlEvent::Play => MediaCommand::Play,
                        MediaControlEvent::Pause => MediaCommand::Pause,
                        MediaControlEvent::Toggle => MediaCommand::Toggle,
                        MediaControlEvent::Next => MediaCommand::Next,
                        MediaControlEvent::Previous => MediaCommand::Previous,
                        MediaControlEvent::SetPosition(MediaPosition(d)) => MediaCommand::SeekTo(d.as_millis() as u64),
                        _ => return,
                    };
                    let _ = tx.send(cmd);
                    ctx.request_repaint();
                })
                .ok()?;
            Some(Self { controls, events, shown: None, state: None })
        }

        pub fn commands(&self) -> Vec<MediaCommand> {
            self.events.try_iter().collect()
        }

        /// Called every frame; only talks to Windows when something changed (or every few
        /// seconds while playing, to keep the position right).
        pub fn update(&mut self, now: Option<&NowPlaying>, playing: bool, progress_ms: u64) {
            if self.shown.as_ref() != now {
                if let Some(n) = now {
                    let cover = n.cover_file.as_ref().map(|p| format!("file:///{}", p.display().to_string().replace('\\', "/")));
                    let _ = self.controls.set_metadata(MediaMetadata {
                        title: Some(&n.title),
                        artist: Some(&n.artist),
                        album: Some(&n.album),
                        cover_url: cover.as_deref(),
                        duration: Some(Duration::from_millis(n.duration_ms)),
                    });
                }
                self.shown = now.cloned();
                self.state = None;
            }
            let stale = self.state.is_none_or(|(p, at)| p != playing || (playing && at.elapsed() > Duration::from_secs(5)));
            if stale {
                let progress = Some(MediaPosition(Duration::from_millis(progress_ms)));
                let playback = match (now.is_some(), playing) {
                    (false, _) => MediaPlayback::Stopped,
                    (true, true) => MediaPlayback::Playing { progress },
                    (true, false) => MediaPlayback::Paused { progress },
                };
                let _ = self.controls.set_playback(playback);
                self.state = Some((playing, Instant::now()));
            }
        }
    }
}

/// Elsewhere there's nothing to integrate with (yet).
#[cfg(not(windows))]
pub struct SystemMedia;

#[cfg(not(windows))]
impl SystemMedia {
    pub fn new<W>(_window: &W, _ctx: &eframe::egui::Context) -> Option<Self> {
        None
    }
    pub fn commands(&self) -> Vec<MediaCommand> {
        Vec::new()
    }
    pub fn update(&mut self, _now: Option<&NowPlaying>, _playing: bool, _progress_ms: u64) {}
}
