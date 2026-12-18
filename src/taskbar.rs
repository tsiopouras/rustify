//! Previous / play-pause / next buttons under Rustify's taskbar thumbnail (Windows).
//! The window is subclassed to hear the clicks, because Windows sends them straight to the
//! window procedure rather than through the message queue.
#![cfg_attr(not(windows), allow(dead_code))]

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous = 1,
    PlayPause = 2,
    Next = 3,
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

/// A white glyph on transparency, `size`×`size`, as BGRA rows (top-down), 4× supersampled.
fn draw(g: Glyph, size: usize) -> Vec<u8> {
    let inside = |x: f32, y: f32| -> bool {
        // Coordinates in 0..1. Triangles point right unless mirrored.
        let tri = |x: f32, y: f32, x0: f32, x1: f32| x >= x0 && x <= x1 && (y - 0.5).abs() <= 0.32 * (x1 - x) / (x1 - x0);
        let bar = |x: f32, y: f32, x0: f32, x1: f32| x >= x0 && x <= x1 && (0.18..=0.82).contains(&y);
        match g {
            Glyph::Play => tri(x, y, 0.28, 0.80),
            Glyph::Pause => bar(x, y, 0.26, 0.42) || bar(x, y, 0.58, 0.74),
            Glyph::Next => tri(x, y, 0.20, 0.66) || bar(x, y, 0.68, 0.80),
            Glyph::Previous => tri(1.0 - x, y, 0.20, 0.66) || bar(1.0 - x, y, 0.68, 0.80),
        }
    };
    let mut out = vec![0u8; size * size * 4];
    for py in 0..size {
        for px in 0..size {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f32 + (sx as f32 + 0.5) / 4.0) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / 4.0) / size as f32;
                    hits += inside(x, y) as u32;
                }
            }
            let a = (hits * 255 / 16) as u8;
            let i = (py * size + px) * 4;
            // Premultiplied white: B, G, R all equal alpha.
            out[i..i + 4].copy_from_slice(&[a, a, a, a]);
        }
    }
    out
}

#[cfg(windows)]
pub use win::Taskbar;

#[cfg(windows)]
mod win {
    use super::{draw, Button, Glyph};
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::OnceLock;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBN_CLICKED, THUMBBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, RegisterWindowMessageW, HICON, ICONINFO, WM_COMMAND};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    static CLICKS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();
    /// Explorer (re)created the taskbar button: the thumbnail buttons must be added again.
    static BUTTON_CREATED: AtomicBool = AtomicBool::new(true);
    static CREATED_MSG: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
            CLICKS.lock().push((wparam.0 & 0xffff) as u32);
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        } else if msg != 0 && msg == CREATED_MSG.load(Ordering::Relaxed) {
            BUTTON_CREATED.store(true, Ordering::Relaxed);
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    fn icon(g: Glyph) -> Option<HICON> {
        const S: usize = 32;
        let px = draw(g, S);
        unsafe {
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: S as i32,
                biHeight: -(S as i32), // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
            let mask = CreateBitmap(S as i32, S as i32, 1, 1, None);
            let ii = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&ii).ok();
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            icon
        }
    }

    pub struct Taskbar {
        hwnd: HWND,
        list: Option<ITaskbarList3>,
        icons: [Option<HICON>; 4],
        shown_playing: Option<bool>,
    }

    impl Taskbar {
        pub fn new(window: &impl HasWindowHandle, ctx: &eframe::egui::Context) -> Option<Self> {
            let RawWindowHandle::Win32(h) = window.window_handle().ok()?.as_raw() else { return None };
            let hwnd = HWND(h.hwnd.get() as *mut std::ffi::c_void);
            let _ = CTX.set(ctx.clone());
            unsafe {
                CREATED_MSG.store(RegisterWindowMessageW(w!("TaskbarButtonCreated")), Ordering::Relaxed);
                if !SetWindowSubclass(hwnd, Some(subclass), 0x5275_7374, 0).as_bool() {
                    return None;
                }
            }
            let icons = [icon(Glyph::Previous), icon(Glyph::Play), icon(Glyph::Pause), icon(Glyph::Next)];
            Some(Self { hwnd, list: None, icons, shown_playing: None })
        }

        fn buttons(&self, playing: bool) -> [THUMBBUTTON; 3] {
            let make = |id: Button, icon: Option<HICON>, tip: &str| {
                let mut b = THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: id as u32, hIcon: icon.unwrap_or_default(), dwFlags: THBF_ENABLED, ..Default::default() };
                for (i, c) in tip.encode_utf16().take(259).enumerate() {
                    b.szTip[i] = c;
                }
                b
            };
            [
                make(Button::Previous, self.icons[0], "Previous"),
                if playing { make(Button::PlayPause, self.icons[2], "Pause") } else { make(Button::PlayPause, self.icons[1], "Play") },
                make(Button::Next, self.icons[3], "Next"),
            ]
        }

        /// Add the buttons once the taskbar is ready, and swap play/pause when that changes.
        pub fn update(&mut self, playing: bool) {
            unsafe {
                if BUTTON_CREATED.swap(false, Ordering::Relaxed) {
                    self.list = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok().filter(|l| l.HrInit().is_ok());
                    let added = self.list.as_ref().is_some_and(|l| l.ThumbBarAddButtons(self.hwnd, &self.buttons(playing)).is_ok());
                    self.shown_playing = added.then_some(playing);
                    if !added {
                        // Try again on a later frame (the taskbar button may not exist yet).
                        BUTTON_CREATED.store(self.list.is_none(), Ordering::Relaxed);
                    }
                    return;
                }
                if self.shown_playing.is_some_and(|p| p != playing)
                    && let Some(l) = &self.list
                    && l.ThumbBarUpdateButtons(self.hwnd, &self.buttons(playing)).is_ok()
                {
                    self.shown_playing = Some(playing);
                }
            }
        }

        pub fn clicks(&self) -> Vec<Button> {
            std::mem::take(&mut *CLICKS.lock())
                .into_iter()
                .filter_map(|id| match id {
                    1 => Some(Button::Previous),
                    2 => Some(Button::PlayPause),
                    3 => Some(Button::Next),
                    _ => None,
                })
                .collect()
        }
    }
}

#[cfg(not(windows))]
pub struct Taskbar;

#[cfg(not(windows))]
impl Taskbar {
    pub fn new<W>(_window: &W, _ctx: &eframe::egui::Context) -> Option<Self> {
        None
    }
    pub fn update(&mut self, _playing: bool) {}
    pub fn clicks(&self) -> Vec<Button> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_drawn() {
        let s = 32;
        let alpha = |g: Glyph, x: usize, y: usize| draw(g, s)[(y * s + x) * 4 + 3];
        // Solid in the middle of the play triangle, empty in the corners.
        assert_eq!(alpha(Glyph::Play, 14, 16), 255);
        assert_eq!(alpha(Glyph::Play, 1, 1), 0);
        // Pause has a gap between its bars.
        assert_eq!(alpha(Glyph::Pause, 16, 16), 0);
        assert_eq!(alpha(Glyph::Pause, 11, 16), 255);
        // Previous mirrors next.
        assert_eq!(alpha(Glyph::Next, 24, 16), alpha(Glyph::Previous, 7, 16));
    }
}
