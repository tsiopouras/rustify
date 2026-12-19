//! Rustify — a premium, Spotify-connected desktop music player.
//! Created by Trampis, Gvnx and Claude.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod auth;
mod config;
mod data;
mod discord;
mod dsp;
mod free;
mod history;
mod local;
mod localfiles;
mod lyrics;
mod net;
mod player;
mod scrobble;
mod smart;
mod startup;
mod system_media;
mod taskbar;
mod theme;
mod ui;
mod webplayer;
#[cfg(all(windows, target_env = "gnu"))]
mod webview2_loader;

use eframe::egui;

fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("bundled icon is a valid PNG")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData { rgba: img.into_raw(), width, height }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rustify")
            .with_app_id("rustify")
            .with_inner_size([1320.0, 840.0])
            .with_min_inner_size(if app::phone_test() { [320.0, 480.0] } else { [940.0, 600.0] })
            // Rustify draws its own title bar.
            .with_decorations(false)
            .with_icon(icon()),
        persist_window: true,
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Rustify", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
