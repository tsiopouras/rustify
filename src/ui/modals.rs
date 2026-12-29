//! Dialogs: playlists, confirmations, devices, sleep timer, command palette, shortcuts.

use super::nowplaying::device_list;
use super::widgets::*;
use crate::api::*;
use crate::app::*;
use crate::app::ImportSource;
use crate::data::{spawn, Pager};
use crate::player::SleepTimer;
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align, Color32, CursorIcon, Frame, Id, Key, Layout, Margin, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;
use std::time::{Duration, Instant};

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut modal) = app.modal.take() else { return };
    let pal = app.pal;
    let mut keep = true;
    // A phone: the dialog fills the screen's width (less a little edge) with tighter padding.
    let screen_w = ctx.content_rect().width();
    let phone = screen_w < 600.0;
    let pad: i8 = if phone { 16 } else { 24 };
    let resp = egui::Modal::new(Id::unique("modal"))
        // (Editing a theme: the app behind is the preview.)
        .backdrop_color(Color32::from_black_alpha(if matches!(modal, Modal::Theme { .. }) { 30 } else { 150 }))
        .frame(Frame::new().fill(pal.elevated).corner_radius(14).inner_margin(Margin::same(pad)).stroke(egui::Stroke::new(1.0, pal.border)))
        .show(ctx, |ui| {
            let want: f32 = match modal {
                Modal::Palette { .. } | Modal::Import { .. } | Modal::Smart { .. } => 560.0,
                Modal::Shortcuts => 520.0,
                _ => 440.0,
            };
            ui.set_width(want.min(screen_w - 2.0 * pad as f32 - 24.0));
            keep = body(app, ui, &mut modal);
        });
    if resp.should_close() && !matches!(modal, Modal::CreatePlaylist { busy: Some(_), .. } | Modal::EditPlaylist { busy: Some(_), .. } | Modal::ConfirmRemove { busy: Some(_), .. }) {
        keep = false;
    }
    if keep && app.modal.is_none() {
        app.modal = Some(modal);
    }
}

fn title(ui: &mut Ui, pal: &theme::Palette, t: &str) {
    ui.label(RichText::new(t).font(theme::bold(22.0)).color(pal.text));
    ui.add_space(12.0);
}

fn buttons(ui: &mut Ui, pal: &theme::Palette, primary: &str, enabled: bool, busy: bool) -> (bool, bool) {
    let mut out = (false, false);
    ui.add_space(16.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if busy {
            ui.spinner();
            ui.label(RichText::new("Saving to Spotify…").color(pal.text_dim));
            return;
        }
        ui.add_enabled_ui(enabled, |ui| out.0 = pill(ui, pal, primary, true).clicked());
        ui.add_space(8.0);
        out.1 = pill(ui, pal, "Cancel", false).clicked();
    });
    out
}

/// Returns false to close.
fn body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> bool {
    let pal = app.pal;
    if let Some(keep) = super::extras::body(app, ui, modal).or_else(|| super::market::body(app, ui, modal)).or_else(|| shared_body(app, ui, modal)) {
        return keep;
    }
    if app.free_mode() {
        if let Some(keep) = free_body(app, ui, modal) {
            return keep;
        }
    }
    let sp_opt = app.sp.clone();
    match modal {
        Modal::CreatePlaylist { name, description, public, add, busy } => {
            let Some(sp) = sp_opt.clone() else { return false };
            title(ui, &pal, if add.is_empty() { "Create playlist" } else { "New playlist" });
            let r = text_field(ui, &pal, name, "My playlist", false);
            if busy.is_none() && name.is_empty() {
                r.request_focus();
            }
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Add an optional description", true);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                switch(ui, &pal, public);
                ui.label(RichText::new(if *public { "Public — appears on your profile" } else { "Private — only you can see it" }).color(pal.text_dim));
            });
            if !add.is_empty() {
                ui.label(RichText::new(format!("{} song{} will be added.", add.len(), if add.len() == 1 { "" } else { "s" })).color(pal.text_faint));
            }
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(pl) => {
                            let id = pl.id.clone();
                            app.store.playlists = Some(Pager::start(&sp, ui.ctx(), "/me/playlists?limit=50".into(), None));
                            app.toast(format!("Created “{}”", pl.name), ToastKind::Success);
                            app.act(Action::Nav(Route::Playlist(id)));
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't create the playlist. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let submit = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let (ok, cancel) = buttons(ui, &pal, "Create", !name.trim().is_empty(), busy.is_some());
            if cancel {
                return false;
            }
            if (ok || submit) && !name.trim().is_empty() && busy.is_none() {
                let (n, d, p, uris, s) = (name.trim().to_string(), description.clone(), *public, add.clone(), sp.clone());
                *busy = Some(spawn(ui.ctx(), move || {
                    let pl = s.create_playlist(&n, &d, p)?;
                    if !uris.is_empty() {
                        s.add_to_playlist(&pl.id, &uris)?;
                    }
                    Ok(pl)
                }));
            }
            true
        }
        Modal::EditPlaylist { id, name, description, public, busy } => {
            let Some(sp) = sp_opt.clone() else { return false };
            title(ui, &pal, "Edit details");
            text_field(ui, &pal, name, "Name", false);
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Description", true);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                switch(ui, &pal, public);
                ui.label(RichText::new(if *public { "Public" } else { "Private" }).color(pal.text_dim));
            });
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(()) => {
                            app.store.playlist.remove(id.as_str());
                            app.store.playlists = Some(Pager::start(&sp, ui.ctx(), "/me/playlists?limit=50".into(), None));
                            app.toast("Playlist updated", ToastKind::Success);
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't save changes. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let (ok, cancel) = buttons(ui, &pal, "Save", !name.trim().is_empty(), busy.is_some());
            if cancel {
                return false;
            }
            if ok && busy.is_none() {
                let (i, n, d, p, s) = (id.clone(), name.trim().to_string(), description.clone(), *public, sp.clone());
                *busy = Some(spawn(ui.ctx(), move || s.update_playlist(&i, &n, &d, p)));
            }
            true
        }
        Modal::AddToPlaylist { uris, filter } => {
            title(ui, &pal, "Add to playlist");
            search_field(ui, &pal, filter, "Find a playlist", ui.available_width() - 30.0, Id::unique("atp_filter"));
            ui.add_space(8.0);
            let f = filter.to_lowercase();
            let own: Vec<Playlist> = app
                .store
                .playlists
                .as_ref()
                .map(|p| p.lock().items.iter().filter(|pl| app.owns(pl) && pl.name.to_lowercase().contains(&f)).cloned().collect())
                .unwrap_or_default();
            let mut close = false;
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if row(app, ui, None, &format!("{}  New playlist", icon::PLUS), "") {
                    app.act(Action::NewPlaylistWith(uris.clone()));
                    close = true;
                }
                for pl in &own {
                    let img = pick_image(&pl.images, 64).map(str::to_owned);
                    if row(app, ui, img.as_deref(), &pl.name, &songs(pl.total())) {
                        app.act(Action::AddToPlaylist { playlist_id: pl.id.clone(), playlist_name: pl.name.clone(), uris: uris.clone() });
                        close = true;
                    }
                }
            });
            if close {
                return false;
            }
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            !cancel
        }
        Modal::ConfirmRemove { uri, name, busy } => {
            let Some(sp) = sp_opt.clone() else { return false };
            let kind = uri.split(':').nth(1).unwrap_or("");
            let owned_playlist = kind == "playlist"
                && app.store.playlists.as_ref().is_some_and(|p| p.lock().items.iter().any(|pl| pl.uri == *uri && app.me().is_some_and(|m| m.id == pl.owner.id)));
            title(ui, &pal, if owned_playlist { "Delete playlist?" } else if kind == "artist" { "Unfollow artist?" } else { "Remove from Your Library?" });
            let text = if owned_playlist {
                format!("This removes “{name}” from Your Library. Spotify lets you recover deleted playlists for 90 days from your account page.")
            } else {
                format!("“{name}” will be removed from Your Library on Spotify.")
            };
            ui.add(egui::Label::new(RichText::new(text).color(pal.text_dim)).wrap());
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(()) => {
                            app.store.saved.insert(uri.clone(), false);
                            let s2 = sp.clone();
                            let ctx = ui.ctx().clone();
                            match kind {
                                "playlist" => app.store.playlists = Some(Pager::start(&s2, &ctx, "/me/playlists?limit=50".into(), None)),
                                "album" => app.store.albums = Some(Pager::start(&s2, &ctx, "/me/albums?limit=50".into(), None)),
                                "artist" => app.store.artists = Some(Pager::start(&s2, &ctx, "/me/following?type=artist&limit=50".into(), Some("artists"))),
                                "show" => app.store.shows = Some(Pager::start(&s2, &ctx, "/me/shows?limit=50".into(), None)),
                                _ => {}
                            }
                            app.s.pinned.retain(|p| p != uri);
                            app.toast(format!("Removed “{name}”"), ToastKind::Success);
                            if matches!(&app.route, Route::Playlist(id) if uri.ends_with(id.as_str())) {
                                app.act(Action::Nav(Route::Library));
                            }
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't remove it. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let (ok, cancel) = buttons(ui, &pal, if owned_playlist { "Delete" } else { "Remove" }, true, busy.is_some());
            if cancel {
                return false;
            }
            if ok && busy.is_none() {
                let (u, s) = (uri.clone(), sp.clone());
                *busy = Some(spawn(ui.ctx(), move || s.library_remove(&[u])));
            }
            true
        }
        Modal::Devices => {
            device_list(app, ui);
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            let picked = app.actions.iter().any(|a| matches!(a, Action::Transfer(_)));
            !cancel && !picked
        }
        Modal::SleepTimer => {
            title(ui, &pal, "Sleep timer");
            ui.label(RichText::new("Pause playback after…").color(pal.text_dim));
            ui.add_space(10.0);
            let mut choice: Option<Option<SleepTimer>> = None;
            ui.horizontal_wrapped(|ui| {
                for m in [5u64, 15, 30, 45, 60, 90] {
                    if chip(ui, &pal, &format!("{m} min"), false).clicked() {
                        choice = Some(Some(SleepTimer::At(Instant::now() + Duration::from_secs(m * 60))));
                    }
                }
                if chip(ui, &pal, "End of track", false).clicked() {
                    let uri = app.player.current_uri().to_string();
                    choice = Some((!uri.is_empty()).then_some(SleepTimer::EndOfTrack(uri)));
                }
            });
            if app.player.sleep.is_some() {
                ui.add_space(10.0);
                ui.label(RichText::new(super::shell::sleep_label(app)).color(pal.accent_mid()));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            ui.add_space(6.0);
            let (off, cancel) = buttons(ui, &pal, "Turn off", app.player.sleep.is_some(), false);
            if off {
                app.player.sleep = None;
                app.toast("Sleep timer off", ToastKind::Info);
                return false;
            }
            if let Some(c) = choice {
                app.player.sleep = c;
                let label = super::shell::sleep_label(app);
                app.toast(label, ToastKind::Success);
                return false;
            }
            !cancel
        }
        Modal::Shortcuts => {
            title(ui, &pal, "Keyboard shortcuts");
            let rows = [
                ("Space", "Play / pause"),
                ("Ctrl →  /  Ctrl ←", "Next / previous"),
                ("→  /  ←", "Forward / back in the song"),
                ("Ctrl ↑  /  Ctrl ↓", "Volume up / down"),
                ("M", "Mute / unmute"),
                ("Ctrl S", "Shuffle"),
                ("Ctrl R", "Repeat"),
                ("Ctrl Shift L", "Like the current song"),
                ("L  /  Q", "Lyrics / queue panel"),
                ("F", "Full-screen lyrics"),
                ("Ctrl K", "Quick jump"),
                ("Ctrl L  or  /", "Search"),
                ("Alt ←  /  Alt →", "Back / forward"),
                ("Ctrl M", "Mini player"),
                ("F11", "Full screen"),
                ("Ctrl +  /  Ctrl −  /  Ctrl 0", "Interface size"),
                ("Ctrl ,", "Settings"),
                ("Media keys", "Play/pause, next, previous (global)"),
            ];
            egui::Grid::new("shortcuts").num_columns(2).spacing(Vec2::new(24.0, 8.0)).show(ui, |ui| {
                for (k, v) in rows {
                    Frame::new().fill(pal.surface_hover).corner_radius(6).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.label(RichText::new(k).font(theme::semibold(12.5)).color(pal.text));
                    });
                    ui.label(RichText::new(v).color(pal.text_dim));
                    ui.end_row();
                }
            });
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            !cancel
        }
        Modal::Palette { query, selected } => palette(app, ui, query, selected),
        // (Drawn by shared_body or extras::body.)
        _ => false,
    }
}

/// Dialogs that look the same in both modes. `None` = not one of these.
fn shared_body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> Option<bool> {
    let pal = app.pal;
    match modal {
        Modal::PremiumPrompt => {
            title(ui, &pal, "Spotify Premium not detected");
            ui.add(egui::Label::new(RichText::new(
                "Spotify only lets apps control playback for Premium accounts. You can switch Rustify to Free mode: it plays full-length songs from Audius right here, with your own local playlists — and you can import your Spotify playlists by link (each song is matched to a full version on Audius).",
            ).color(pal.text_dim)).wrap());
            ui.add_space(8.0);
            ui.label(RichText::new("You can switch back any time in Settings → Music source.").small().color(pal.text_faint));
            let mut keep = true;
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, &pal, "Switch to Free mode", true).clicked() {
                    app.set_mode(crate::config::MusicMode::Free);
                    app.toast("Free mode on — music now plays on this computer.", ToastKind::Success);
                    keep = false;
                }
                ui.add_space(8.0);
                if pill(ui, &pal, "Keep Spotify", false).clicked() {
                    keep = false;
                }
            });
            Some(keep)
        }
        Modal::InAppReconnect => {
            title(ui, &pal, "One step to play inside Rustify");
            ui.add(egui::Label::new(RichText::new(
                "You signed in before Rustify could play Spotify itself, so Spotify hasn't given it the playback permission yet. Reconnect once: approve Rustify in your browser and you're done. You stay signed in, and the Spotify app is never needed.",
            ).color(pal.text_dim)).wrap());
            let mut keep = true;
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, &pal, "Reconnect Spotify", true).clicked() {
                    app.act(Action::Reconnect);
                    keep = false;
                }
                ui.add_space(8.0);
                if pill(ui, &pal, "Not now", false).clicked() {
                    keep = false;
                }
            });
            Some(keep)
        }
        Modal::Soloist { key } => Some(soloist_dialog(app, ui, key)),
        Modal::Import { text, job, source, name } => Some(import_dialog(app, ui, text, job, source, name)),
        Modal::Smart { draft, new } => Some(super::smart::editor(app, ui, draft, *new)),
        _ => None,
    }
}

/// Three steps: get Spotify's player, add your key, pick it once in a Spotify app.
fn soloist_dialog(app: &mut App, ui: &mut Ui, key: &mut String) -> bool {
    use crate::app::SoloJob;
    use crate::soloist;
    let pal = app.pal;
    let mut keep = true;
    title(ui, &pal, "Set up Spotify Soloist");
    let say = |ui: &mut Ui, t: &str| ui.add(egui::Label::new(RichText::new(t).color(pal.text_dim)).wrap());
    say(ui, "Soloist is Spotify's own small player. It plays Spotify inside Rustify in up to Lossless quality and needs far less memory than a web player. You need Premium. Setting it up takes about two minutes, once.");
    ui.add_space(14.0);
    let job = app.solo_job.as_ref().map(|(j, _)| *j);
    let installed = soloist::installed() && job != Some(SoloJob::Install);
    let have_key = installed && app.s.soloist_key;
    let paired = have_key && app.solo_logged_in;
    let step = if !installed { 1 } else if !have_key { 2 } else if !paired { 3 } else { 4 };
    let head = |ui: &mut Ui, n: usize, text: &str| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            let done = step > n;
            ui.painter().circle_filled(r.center(), 12.0, if step >= n { pal.accent_mid() } else { pal.border });
            let mark = if done { icon::CHECK.to_string() } else { n.to_string() };
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, mark, theme::semibold(12.5), if step >= n { egui::Color32::WHITE } else { pal.text_faint });
            ui.label(RichText::new(text).font(theme::semibold(14.5)).color(if step >= n { pal.text } else { pal.text_faint }));
        });
    };
    head(ui, 1, "Get Soloist from Spotify");
    if step == 1 {
        ui.indent("solo1", |ui| {
            if job == Some(SoloJob::Install) {
                let mb = app.solo_got.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1_048_576.0;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Downloading… {mb:.0} MB")).color(pal.text_dim));
                });
            } else {
                say(ui, "Rustify downloads it straight from Spotify's server (about 15 MB) and keeps it up to date.");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, &pal, "Download Soloist", true).clicked() {
                        app.solo_install(ui.ctx());
                    }
                    if link_label(ui, &pal, "Spotify's download page", theme::medium(12.5), pal.text_dim).clicked() {
                        let _ = crate::platform::open_url(soloist::DOWNLOADS_PAGE);
                    }
                });
            }
        });
    }
    ui.add_space(10.0);
    head(ui, 2, "Add your Soloist key");
    if step == 2 {
        ui.indent("solo2", |ui| {
            say(ui, "Open Spotify's key page, sign in, choose Generate API key and copy it. The key is yours alone: Rustify hands it to Soloist on this computer and keeps no copy.");
            ui.add_space(6.0);
            if pill(ui, &pal, "Open Spotify's key page", key.is_empty()).clicked() {
                let _ = crate::platform::open_url(soloist::KEY_PAGE);
            }
            ui.add_space(8.0);
            let r = ui.add(egui::TextEdit::singleline(key).password(true).hint_text(RichText::new("Paste your key here").color(pal.text_faint)).desired_width(f32::INFINITY).margin(Vec2::new(12.0, 10.0)));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(8.0);
            if job == Some(SoloJob::Key) {
                ui.spinner();
            } else if !key.trim().is_empty() && (pill(ui, &pal, "Save key", true).clicked() || enter) {
                app.solo_save_key(ui.ctx(), std::mem::take(key));
            }
        });
    }
    ui.add_space(10.0);
    head(ui, 3, "Pick it once in a Spotify app");
    if step == 3 {
        ui.indent("solo3", |ui| {
            say(ui, &format!("1. Open Spotify on your phone (same Wi-Fi as this computer) or on this computer.\n2. Tap the devices button and pick “{}”.\n3. That's it. The Spotify app isn't needed again.", soloist::device_name()));
            ui.add_space(8.0);
            if let crate::webplayer::WebState::Failed(m, _) = &app.web_state
                && !m.contains("isn't signed in") {
                    ui.add(egui::Label::new(RichText::new(m).color(pal.danger)).wrap());
                    if pill(ui, &pal, "Try again", false).clicked() {
                        app.retry_in_app();
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Waiting for Spotify…").color(pal.text_dim));
                    });
                }
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(if cfg!(windows) { "If Windows asks about network access for Soloist, choose Allow, or your phone can't find it." } else { "Not listed? A VPN, a firewall or a guest Wi-Fi can hide it." }).size(12.0).color(pal.text_faint)).wrap());
            if link_label(ui, &pal, "Use a different key", theme::medium(12.5), pal.text_dim).clicked() {
                app.s.soloist_key = false;
                app.dirty = true;
            }
        });
    }
    if !app.solo_error.is_empty() {
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(&app.solo_error).color(pal.danger)).wrap());
    }
    if step == 4 {
        ui.add_space(12.0);
        ui.label(RichText::new("Ready. Spotify now plays in Rustify through Soloist.").font(theme::semibold(14.0)).color(pal.success));
        ui.add_space(8.0);
        quality_chips(app, ui);
    }
    ui.add_space(16.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if pill(ui, &pal, if step == 4 { "Done" } else { "Not now" }, step == 4).clicked() {
            keep = false;
        }
        if step < 4 {
            let later = if cfg!(windows) { "Until then Spotify's web player is used." } else { "Later: Settings → Playback." };
            ui.label(RichText::new(later).size(12.0).color(pal.text_faint));
        }
    });
    keep
}

/// The quality to ask Spotify for.
pub fn quality_chips(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.horizontal_wrapped(|ui| {
        for (level, name) in crate::soloist::QUALITIES {
            if chip(ui, &pal, name, app.s.soloist_quality == level).clicked() && app.s.soloist_quality != level {
                app.s.soloist_quality = level;
                app.dirty = true;
            }
        }
    });
}

const EXPORTIFY: &str = "https://watsonbox.github.io/exportify/";

/// Step 1: pick the app. Step 2: that app's instructions, a link/paste box and CSV drop.
fn import_dialog(app: &mut App, ui: &mut Ui, text: &mut String, job: &mut Option<crate::app::ImportJob>, source: &mut Option<ImportSource>, name: &mut Option<String>) -> bool {
    let pal = app.pal;
    let target = if app.free_mode() { "a playlist on this computer (Free mode)" } else { "a new playlist in your Spotify account" };
    let Some(src) = *source else {
        title(ui, &pal, "Import a playlist");
        ui.label(RichText::new(format!("Where is it now? It'll become {target}.")).color(pal.text_dim));
        ui.add_space(14.0);
        // Four across, or three on a phone so the app names fit.
        let cols = if ui.available_width() < 420.0 { 3 } else { 4 };
        let gap = 10.0;
        let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for row in ImportSource::ALL.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for s in row {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 104.0), Sense::click());
                    let hover = anim(ui, resp.id.with("h"), resp.hovered());
                    let p = ui.painter();
                    p.rect_filled(rect, 12, theme::lerp_color(pal.surface, pal.surface_hover, hover));
                    p.rect_stroke(rect, 12, egui::Stroke::new(1.0, theme::lerp_color(pal.border, s.color(), hover * 0.8)), egui::StrokeKind::Inside);
                    let c = rect.center_top() + Vec2::new(0.0, 36.0 - 3.0 * hover);
                    p.circle_filled(c, 22.0, with_alpha(s.color(), 0.16 + 0.1 * hover));
                    p.text(c, egui::Align2::CENTER_CENTER, s.glyph(), theme::regular(24.0), s.color());
                    p.text(rect.center_bottom() - Vec2::new(0.0, 20.0), egui::Align2::CENTER_CENTER, s.name(), theme::semibold(12.5), pal.text);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        *source = Some(*s);
                    }
                }
            });
            ui.add_space(gap);
        }
        ui.add_space(6.0);
        let mut cancel = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| cancel = pill(ui, &pal, "Cancel", false).clicked());
        return !cancel;
    };

    // Header: back + the chosen app.
    let busy = job.is_some();
    ui.horizontal(|ui| {
        if !busy && ghost_icon(ui, &pal, icon::CARET_LEFT, 18.0, None, "Choose another app").clicked() {
            *source = None;
        }
        ui.label(RichText::new(src.glyph()).size(24.0).color(src.color()));
        ui.label(RichText::new(format!("Import from {}", src.name())).font(theme::bold(20.0)).color(pal.text));
    });
    ui.add_space(8.0);
    let spotify_ok = app.sp.is_some() && app.me().is_some();
    let step = |ui: &mut Ui, n: &str, t: &str| {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(n).font(theme::bold(13.0)).color(src.color()));
            ui.add(egui::Label::new(RichText::new(t).color(pal.text_dim)).wrap());
        });
    };
    let mut link: Option<(&str, &str)> = None;
    match src {
        ImportSource::Spotify if spotify_ok => {
            step(ui, "•", "Paste a Spotify playlist or album link — or copied songs (select them in Spotify, Ctrl+A, Ctrl+C).");
            step(ui, "•", "Or drop a CSV file exported with Exportify.");
            link = Some(("Open Exportify", EXPORTIFY));
        }
        ImportSource::Spotify => {
            step(ui, "1", "Rustify can't read Spotify playlists without Premium. Instead, export the playlist to a CSV file with a free website: Exportify (sign in with Spotify, then click Export next to the playlist) or TuneMyMusic.");
            step(ui, "2", "Drop the downloaded CSV file onto this window. Rustify finds every song and builds the playlist.");
            link = Some(("Open Exportify", EXPORTIFY));
        }
        ImportSource::AppleMusic => {
            step(ui, "•", "Paste an Apple Music album or song link.");
            step(ui, "•", "Playlists aren't public: export one to a CSV file with TuneMyMusic (free) and drop it here.");
            link = Some(("Open TuneMyMusic", "https://www.tunemymusic.com"));
        }
        ImportSource::YouTubeMusic if crate::ytdlp::ready() => {
            step(ui, "•", "Paste a YouTube or YouTube Music playlist link, or song links one per line.");
            step(ui, "•", "The YouTube bridge reads them with yt-dlp, so whole playlists come in exactly as they are.");
        }
        ImportSource::YouTubeMusic | ImportSource::SoundCloud => {
            step(ui, "•", "Paste song links, one per line.");
            step(ui, "•", "For a whole playlist, export it to a CSV file with TuneMyMusic (free) and drop it here.");
            link = Some(("Open TuneMyMusic", "https://www.tunemymusic.com"));
        }
        ImportSource::Deezer => step(ui, "•", "Paste a Deezer playlist, album or song link."),
        ImportSource::Audius => step(ui, "•", "Paste an Audius playlist or song link."),
        ImportSource::AmazonMusic => {
            step(ui, "1", "Amazon doesn't let apps read playlists. Export yours to a CSV file with TuneMyMusic (free).");
            step(ui, "2", "Drop the file here — or paste the songs as “Artist - Title” lines.");
            link = Some(("Open TuneMyMusic", "https://www.tunemymusic.com"));
        }
        ImportSource::List => step(ui, "•", "Paste songs, one per line as “Artist - Title”, or drop a CSV file."),
    }
    if let Some((label, url)) = link {
        ui.add_space(4.0);
        if link_label(ui, &pal, &format!("{}  {label}", icon::ARROW_SQUARE_OUT), theme::semibold(12.5), src.color()).clicked() {
            app.act(Action::OpenExternal(url.into()));
        }
    }
    ui.add_space(10.0);

    // A dropped (or chosen) CSV / text file becomes the input; its name names the playlist.
    let dropped = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).next());
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut chosen = dropped;
    let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    ui.add_enabled_ui(!busy, |ui| {
        let hint = match src {
            ImportSource::Spotify | ImportSource::Deezer | ImportSource::Audius | ImportSource::AppleMusic => "Paste a link",
            _ => "Paste here",
        };
        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(text).hint_text(hint).desired_rows(3).desired_width(f32::INFINITY));
        });
    });
    ui.add_space(8.0);
    // Drop zone (the whole window accepts the drop; this shows where it goes).
    let (zone, zresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), if cfg!(windows) && !busy { Sense::click() } else { Sense::hover() });
    let lit = anim(ui, zresp.id.with("lit"), hovering || (cfg!(windows) && zresp.hovered()));
    {
        let p = ui.painter();
        p.rect_filled(zone, 10, with_alpha(src.color(), 0.04 + 0.08 * lit));
        // Dashed outline.
        let stroke = egui::Stroke::new(1.2, theme::lerp_color(pal.border, src.color(), lit));
        let r = zone.shrink(0.5);
        for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
            p.extend(egui::Shape::dashed_line(&[a, b], stroke, 6.0, 5.0));
        }
        let (glyph, line) = match name.as_ref() {
            Some(n) => (icon::FILE_CSV, format!("{n}  ·  ready to import")),
            None if hovering => (icon::FILE_ARROW_DOWN, "Release to load the file".to_string()),
            None if cfg!(windows) => (icon::FILE_ARROW_UP, "Drop a CSV file here, or click to choose one".to_string()),
            None => (icon::FILE_ARROW_UP, "Drop a CSV file anywhere on this window".to_string()),
        };
        let g = p.layout_no_wrap(format!("{glyph}  "), theme::regular(18.0), src.color());
        let t = p.layout_no_wrap(line, theme::medium(13.0), if name.is_some() { pal.text } else { pal.text_dim });
        let x = zone.center().x - (g.size().x + t.size().x) / 2.0;
        p.galley(egui::pos2(x, zone.center().y - g.size().y / 2.0), g.clone(), pal.text);
        p.galley(egui::pos2(x + g.size().x, zone.center().y - t.size().y / 2.0), t, pal.text);
    }
    if hovering {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    #[cfg(windows)]
    if zresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        chosen = rfd::FileDialog::new().add_filter("CSV or text", &["csv", "txt"]).pick_file();
    }
    #[cfg(not(windows))]
    let _ = zresp;
    if let Some(path) = chosen.filter(|_| !busy) {
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() <= 8 * 1024 * 1024 => {
                *text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
                let stem = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
                *name = (!stem.trim().is_empty()).then(|| stem.trim().to_string());
            }
            Ok(_) => app.toast("That file is too large to be a playlist export.", ToastKind::Error),
            Err(e) => app.toast(format!("Couldn't read the file: {e}"), ToastKind::Error),
        }
    }

    if let Some(j) = job {
        let (done, total) = (j.progress.done.load(std::sync::atomic::Ordering::Relaxed), j.progress.total.load(std::sync::atomic::Ordering::Relaxed));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(if total > 0 { format!("Matching songs… {done} / {total}") } else { "Reading…".into() }).color(pal.text_dim));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        if let Some(r) = j.promise.ready() {
            let msg = match r {
                Ok(crate::app::ImportOutcome::Local(imp)) => {
                    let pl = crate::free::LocalPlaylist {
                        id: crate::free::FreeLibrary::new_id(),
                        name: imp.name.clone(),
                        description: if imp.missing.is_empty() { String::new() } else { if imp.missing.len() == 1 { "1 song wasn't found".into() } else { format!("{} songs weren't found", imp.missing.len()) } },
                        tracks: imp.tracks.clone(),
                        source: imp.source.clone(),
                    };
                    let id = pl.id.clone();
                    app.register_free(&imp.tracks);
                    app.free_lib.playlists.insert(0, pl);
                    app.save_free_lib();
                    app.act(Action::Nav(Route::Playlist(format!("local:{id}"))));
                    Ok(format!("Imported {}{}", songs(imp.tracks.len()), missing_note(imp.missing.len())))
                }
                Ok(crate::app::ImportOutcome::Spotify { playlist, added, missing }) => {
                    if let Some(sp) = app.sp.clone() {
                        app.store.playlists = Some(crate::data::Pager::start(&sp, ui.ctx(), "/me/playlists?limit=50".into(), None));
                    }
                    app.act(Action::Nav(Route::Playlist(playlist.id.clone())));
                    Ok(format!("Created “{}” with {}{}", playlist.name, songs(*added), missing_note(missing.len())))
                }
                Err(e) => Err(e.clone()),
            };
            *job = None;
            match msg {
                Ok(m) => {
                    app.toast(m, ToastKind::Success);
                    return false;
                }
                Err(e) => app.toast(e, ToastKind::Error),
            }
        }
    }
    if busy {
        return true; // the progress row above stands in for the buttons
    }
    let (ok, cancel) = buttons(ui, &pal, "Import", !text.trim().is_empty(), false);
    if cancel {
        return false;
    }
    if ok {
        *job = Some(app.start_import(ui.ctx(), text.clone(), name.clone()));
    }
    true
}

fn missing_note(n: usize) -> String {
    if n == 0 { String::new() } else { format!(" ({n} not found)") }
}

/// Free-mode versions of the playlist dialogs (local library). `None` = not one of these.
fn free_body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> Option<bool> {
    let pal = app.pal;
    match modal {
        Modal::CreatePlaylist { name, description, add, .. } => {
            title(ui, &pal, "New playlist");
            let r = text_field(ui, &pal, name, "My playlist", false);
            if name.is_empty() {
                r.request_focus();
            }
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Add an optional description", true);
            let submit = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let (ok, cancel) = buttons(ui, &pal, "Create", !name.trim().is_empty(), false);
            if cancel {
                return Some(false);
            }
            if (ok || submit) && !name.trim().is_empty() {
                let tracks = add.iter().filter_map(|u| app.free_tracks.get(u).cloned()).collect();
                let pl = crate::free::LocalPlaylist { id: crate::free::FreeLibrary::new_id(), name: name.trim().into(), description: description.clone(), tracks, source: String::new() };
                let id = pl.id.clone();
                app.free_lib.playlists.insert(0, pl);
                app.save_free_lib();
                app.toast(format!("Created “{}”", name.trim()), ToastKind::Success);
                app.act(Action::Nav(Route::Playlist(format!("local:{id}"))));
                return Some(false);
            }
            Some(true)
        }
        Modal::EditPlaylist { id, name, description, .. } => {
            title(ui, &pal, "Edit details");
            text_field(ui, &pal, name, "Name", false);
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Description", true);
            let (ok, cancel) = buttons(ui, &pal, "Save", !name.trim().is_empty(), false);
            if cancel {
                return Some(false);
            }
            if ok {
                if let Some(p) = app.free_lib.playlist_mut(id) {
                    p.name = name.trim().to_string();
                    p.description = description.clone();
                }
                app.save_free_lib();
                app.toast("Playlist updated", ToastKind::Success);
                return Some(false);
            }
            Some(true)
        }
        Modal::AddToPlaylist { uris, filter } => {
            title(ui, &pal, "Add to playlist");
            search_field(ui, &pal, filter, "Find a playlist", ui.available_width() - 30.0, Id::unique("atp_free"));
            ui.add_space(8.0);
            let f = filter.to_lowercase();
            let lists: Vec<(String, String, usize, Option<String>)> = app
                .free_lib
                .playlists
                .iter()
                .filter(|p| p.name.to_lowercase().contains(&f))
                .map(|p| (p.id.clone(), p.name.clone(), p.tracks.len(), p.image()))
                .collect();
            let mut close = false;
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if row(app, ui, None, &format!("{}  New playlist", icon::PLUS), "") {
                    app.act(Action::NewPlaylistWith(uris.clone()));
                    close = true;
                }
                for (id, n, count, img) in lists {
                    if row(app, ui, img.as_deref(), &n, &songs(count)) {
                        app.act(Action::AddToPlaylist { playlist_id: id, playlist_name: n, uris: uris.clone() });
                        close = true;
                    }
                }
            });
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            Some(!close && !cancel)
        }
        Modal::ConfirmRemove { uri, name, .. } => {
            title(ui, &pal, "Delete playlist?");
            ui.add(egui::Label::new(RichText::new(format!("“{name}” will be deleted from this computer. This can't be undone.")).color(pal.text_dim)).wrap());
            let (ok, cancel) = buttons(ui, &pal, "Delete", true, false);
            if cancel {
                return Some(false);
            }
            if ok {
                let id = uri.trim_start_matches("local:playlist:").to_string();
                app.free_lib.playlists.retain(|p| p.id != id);
                app.save_free_lib();
                app.toast(format!("Deleted “{name}”"), ToastKind::Success);
                app.act(Action::Nav(Route::Library));
                return Some(false);
            }
            Some(true)
        }
        _ => None,
    }
}

fn row(app: &mut App, ui: &mut Ui, img: Option<&str>, title: &str, sub: &str) -> bool {
    let pal = app.pal;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().rect_filled(rect, 8, with_alpha(pal.text, 0.07 * hover));
    let art = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::splat(40.0));
    if img.is_some() || !sub.is_empty() {
        paint_art(app, ui, art, img, 4, icon::MUSIC_NOTES);
    }
    let x = if img.is_some() || !sub.is_empty() { art.right() + 12.0 } else { rect.left() + 12.0 };
    ui.painter().text(egui::pos2(x, rect.center().y - if sub.is_empty() { 0.0 } else { 8.0 }), egui::Align2::LEFT_CENTER, title, theme::semibold(14.0), pal.text);
    if !sub.is_empty() {
        ui.painter().text(egui::pos2(x, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, sub, theme::regular(12.0), pal.text_dim);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

// ---------------------------------------------------------------------------------------------
// Command palette

struct Entry {
    glyph: &'static str,
    label: String,
    hint: &'static str,
    action: Action,
}

/// Subsequence fuzzy score (higher is better), None if no match.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let t = text.to_lowercase();
    let q = query.to_lowercase();
    if let Some(i) = t.find(&q) {
        return Some(1000 - i as i32 * 3 - (t.len() as i32 - q.len() as i32));
    }
    let mut score = 0;
    let mut last = 0usize;
    let mut chars = t.char_indices();
    for qc in q.chars() {
        let (i, _) = chars.by_ref().find(|(_, c)| *c == qc)?;
        score += if i == last + 1 { 8 } else { 1 };
        last = i;
    }
    Some(score)
}

fn palette(app: &mut App, ui: &mut Ui, query: &mut String, selected: &mut usize) -> bool {
    let pal = app.pal;
    let r = search_field(ui, &pal, query, "Jump to a page, playlist, artist or action…", ui.available_width() - 30.0, Id::unique("palette_q"));
    r.request_focus();
    ui.add_space(8.0);
    let mut entries: Vec<Entry> = vec![
        Entry { glyph: icon::HOUSE, label: "Home".into(), hint: "Page", action: Action::Nav(Route::Home) },
        Entry { glyph: icon::MAGNIFYING_GLASS, label: "Search".into(), hint: "Page", action: Action::Nav(Route::Search) },
        Entry { glyph: icon::BOOKS, label: "Your Library".into(), hint: "Page", action: Action::Nav(Route::Library) },
        Entry { glyph: icon::HEART, label: "Liked Songs".into(), hint: "Playlist", action: Action::Nav(Route::Liked) },
        Entry { glyph: icon::CHART_BAR, label: "Your Top".into(), hint: "Page", action: Action::Nav(Route::Top) },
        Entry { glyph: icon::CHART_LINE_UP, label: "Stats".into(), hint: "Page", action: Action::Nav(Route::Stats) },
        Entry { glyph: icon::STOREFRONT, label: "Marketplace".into(), hint: "Page", action: Action::Nav(Route::Market) },
        Entry { glyph: icon::TEXT_AA, label: "Phrase to playlist".into(), hint: "Action", action: Action::OpenModal(|| Modal::Phrase { text: String::new(), job: None }) },
        Entry { glyph: icon::SHIELD_CHECK, label: "Shield".into(), hint: "Page", action: Action::Nav(Route::Shield) },
        Entry { glyph: icon::GEAR, label: "Settings".into(), hint: "Page", action: Action::Nav(Route::Settings) },
        Entry { glyph: icon::INFO, label: "About Rustify".into(), hint: "Page", action: Action::Nav(Route::About) },
        Entry { glyph: icon::PLAY, label: "Play / Pause".into(), hint: "Space", action: Action::TogglePlay },
        Entry { glyph: icon::SKIP_FORWARD, label: "Next track".into(), hint: "Ctrl →", action: Action::Next },
        Entry { glyph: icon::SKIP_BACK, label: "Previous track".into(), hint: "Ctrl ←", action: Action::Prev },
        Entry { glyph: icon::SHUFFLE, label: "Toggle shuffle".into(), hint: "Ctrl S", action: Action::ToggleShuffle },
        Entry { glyph: icon::REPEAT, label: "Cycle repeat".into(), hint: "Ctrl R", action: Action::CycleRepeat },
        Entry { glyph: icon::MICROPHONE_STAGE, label: "Full-screen lyrics".into(), hint: "F", action: Action::SetOverlay(Overlay::Lyrics) },
        Entry { glyph: icon::ARROWS_OUT_SIMPLE, label: "Expanded Now Playing".into(), hint: "Action", action: Action::SetOverlay(Overlay::NowPlaying) },
        Entry { glyph: icon::QUEUE, label: "Show queue".into(), hint: "Q", action: Action::ToggleSide(Side::Queue) },
        Entry { glyph: icon::PICTURE_IN_PICTURE, label: "Mini player".into(), hint: "Ctrl M", action: Action::Mini(true) },
        Entry { glyph: icon::DEVICES, label: "Choose device".into(), hint: "Action", action: Action::OpenModal(|| Modal::Devices) },
        Entry { glyph: icon::MOON_STARS, label: "Sleep timer".into(), hint: "Action", action: Action::OpenModal(|| Modal::SleepTimer) },
        Entry { glyph: icon::PLUS, label: "Create playlist".into(), hint: "Action", action: Action::NewPlaylistWith(Vec::new()) },
        Entry { glyph: icon::DOWNLOAD_SIMPLE, label: "Import a playlist".into(), hint: "Action", action: Action::OpenModal(Modal::import) },
        Entry { glyph: icon::WRENCH, label: "Fix it: check everything".into(), hint: "Action", action: Action::FixIt },
        Entry { glyph: icon::ARROWS_CLOCKWISE, label: "Check for updates".into(), hint: "Action", action: Action::CheckForUpdate },
        Entry { glyph: icon::TRANSLATE, label: "Translate lyrics".into(), hint: "Action", action: Action::OpenModal(|| Modal::Translate) },
        Entry { glyph: icon::BUG, label: "Report a problem".into(), hint: "Action", action: Action::Report },
        Entry { glyph: icon::KEYBOARD, label: "Keyboard shortcuts".into(), hint: "?", action: Action::OpenModal(|| Modal::Shortcuts) },
        Entry { glyph: icon::SIGN_OUT, label: "Log out".into(), hint: "Action", action: Action::SignOut },
    ];
    if app.free_mode() {
        let open = || Modal::Backups { list: crate::backup::list(), sure: None };
        entries.push(Entry { glyph: icon::CLOCK_COUNTER_CLOCKWISE, label: "Library backups".into(), hint: "Action", action: Action::OpenModal(open) });
    }
    for tab in [LibTab::Playlists, LibTab::Albums, LibTab::Artists, LibTab::Podcasts] {
        let (items, _, _) = super::shell::library_entries(app, tab);
        let (glyph, hint) = match tab {
            LibTab::Playlists => (icon::PLAYLIST, "Playlist"),
            LibTab::Albums => (icon::VINYL_RECORD, "Album"),
            LibTab::Artists => (icon::USER, "Artist"),
            LibTab::Podcasts => (icon::MICROPHONE, "Podcast"),
        };
        for e in items {
            entries.push(Entry { glyph, label: e.title, hint, action: Action::Nav(e.route) });
        }
    }
    let mut scored: Vec<(i32, Entry)> = entries.into_iter().filter_map(|e| fuzzy(query, &e.label).map(|s| (s, e))).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.truncate(9);
    if scored.is_empty() {
        ui.label(RichText::new("No matches").color(pal.text_dim));
    }
    *selected = (*selected).min(scored.len().saturating_sub(1));
    let (down, up, enter, esc) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, Key::Enter),
            i.consume_key(egui::Modifiers::NONE, Key::Escape),
        )
    });
    if down {
        *selected = (*selected + 1).min(scored.len().saturating_sub(1));
    }
    if up {
        *selected = selected.saturating_sub(1);
    }
    let mut run = None;
    for (i, (_, e)) in scored.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
        if resp.hovered() && ui.input(|i| i.pointer.delta().length_sq() > 0.0) {
            *selected = i;
        }
        let sel = *selected == i;
        let p = ui.painter();
        if sel {
            p.rect_filled(rect, 8, with_alpha(pal.accent, 0.16));
        }
        p.text(rect.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, e.glyph, theme::regular(18.0), if sel { pal.accent_mid() } else { pal.text_dim });
        p.text(rect.left_center() + Vec2::new(44.0, 0.0), egui::Align2::LEFT_CENTER, &e.label, theme::medium(14.0), pal.text);
        p.text(rect.right_center() - Vec2::new(14.0, 0.0), egui::Align2::RIGHT_CENTER, e.hint, theme::regular(12.0), pal.text_faint);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            run = Some(i);
        }
    }
    if enter && !scored.is_empty() {
        run = Some(*selected);
    }
    if let Some(i) = run {
        let action = scored[i].1.action.clone();
        app.act(action);
        return false;
    }
    !esc
}

#[cfg(test)]
mod tests {
    use super::fuzzy;

    #[test]
    fn fuzzy_ranks_substrings_first() {
        assert!(fuzzy("lik", "Liked Songs").unwrap() > fuzzy("lsg", "Liked Songs").unwrap());
        assert!(fuzzy("xyz", "Liked Songs").is_none());
        assert_eq!(fuzzy("", "anything"), Some(0));
    }
}
