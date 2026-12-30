//! Rustify — a premium, Spotify-connected music player, for Windows and Android.
//! Created by Trampis, Gvnx and Claude.

mod api;
mod app;
mod auth;
mod backup;
mod card;
mod config;
mod crash;
mod data;
mod discord;
mod doctor;
mod dsp;
mod free;
mod history;
mod local;
mod localfiles;
mod lyrics;
mod market;
mod net;
mod pclink;
mod player;
mod report;
mod romaji;
mod scrobble;
mod smart;
mod soloist;
mod startup;
mod system_media;
mod taskbar;
mod theme;
mod translate;
mod ui;
mod update;
mod webplayer;
mod ytdlp;
#[cfg(all(windows, target_env = "gnu"))]
mod webview2_loader;

mod platform;

use eframe::egui;

fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("bundled icon is a valid PNG")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData { rgba: img.into_raw(), width, height }
}

/// The desktop app (Windows; Linux for development).
pub fn run_desktop() -> eframe::Result {
    crash::watch();
    #[cfg(windows)]
    crash::catch_faults();
    report::install_crash_hook();
    update::clean_up();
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

/// The Android app, started by the `rustify-android` library's `android_main`.
#[cfg(target_os = "android")]
pub fn run_android(android: platform::AndroidApp) -> eframe::Result {
    // Settings, sign-in, history and caches live in the app's private storage.
    let dir = android.internal_data_path().unwrap_or_else(std::env::temp_dir);
    config::set_base_dir(dir.clone());
    platform::set_android_app(android.clone());
    report::install_crash_hook();
    let options = eframe::NativeOptions {
        android_app: Some(android),
        persistence_path: Some(dir.join("window.ron")),
        ..Default::default()
    };
    eframe::run_native("Rustify", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
