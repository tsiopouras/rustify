//! Settings, the Shield dashboard and About.

use super::widgets::*;
use crate::app::*;
use crate::auth;
use crate::config::*;
use crate::data::spawn;
use crate::net::{self, HostKind, AD_TRACKER_DOMAINS};
use crate::theme::{self, with_alpha, Palette};
use eframe::egui::{self, Align, Align2, CursorIcon, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

pub fn page_title(ui: &mut Ui, pal: &Palette, title: &str, sub: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).font(theme::black(32.0)).color(pal.text));
    if !sub.is_empty() {
        ui.label(RichText::new(sub).color(pal.text_dim));
    }
    ui.add_space(10.0);
}

pub fn section(ui: &mut Ui, pal: &Palette, glyph: &str, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.add_space(14.0);
    // Exactly the page's width: anything too wide inside is clipped here rather than widening
    // the page (egui grows a parent to fit its widest child, which on a phone pushes every
    // later section off the screen).
    let w = ui.available_width();
    let top = ui.cursor().min;
    let bounds = Rect::from_min_size(top, Vec2::new(w, f32::INFINITY));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bounds).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(child.clip_rect().intersect(Rect::from_x_y_ranges(top.x..=top.x + w, f32::NEG_INFINITY..=f32::INFINITY)));
    Frame::new().fill(pal.surface).corner_radius(12).inner_margin(Margin::same(20)).show(&mut child, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(glyph).size(20.0).color(pal.accent_mid()));
            ui.label(RichText::new(title).font(theme::bold(18.0)).color(pal.text));
        });
        ui.add_space(10.0);
        body(ui);
    });
    ui.allocate_rect(Rect::from_min_size(top, Vec2::new(w, child.min_rect().height())), Sense::hover());
}

fn account_buttons(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    if pill(ui, &pal, "Log out", false).clicked() {
        app.act(Action::SignOut);
    }
    if let Some(me) = app.me() {
        let uri = me.uri.clone();
        if pill(ui, &pal, "View profile", false).clicked() {
            app.act(Action::OpenExternal(crate::api::web_link(&uri)));
        }
    }
}

/// A labelled row with a control on the right (on a phone, under the text).
/// How Spotify plays inside Rustify: which player, its state, and Soloist's sound.
fn spotify_player(app: &mut App, ui: &mut Ui) {
    use crate::app::{Engine, Modal};
    use crate::webplayer::WebState;
    let pal = app.pal;
    let mut on = app.s.in_app_playback;
    if switch_row(ui, &pal, "Play Spotify inside Rustify", "Needs Premium. While this is on, Rustify never starts or uses the Spotify app. The player talks to Spotify directly, not through Shield.", &mut on) {
        app.s.in_app_playback = on;
        app.dirty = true;
    }
    if !on {
        return;
    }
    if crate::soloist::supported() {
        if cfg!(windows) {
            row(ui, &pal, "Player", "Soloist is Spotify's own small player: up to Lossless and little memory. The web player uses the Edge engine built into Windows: up to 256 kbps, no set-up.", |ui| {
                for (soloist, name) in [(false, "Web player"), (true, "Soloist")] {
                    if chip(ui, &pal, name, app.s.soloist == soloist).clicked() {
                        app.s.soloist = soloist;
                        app.dirty = true;
                    }
                }
            });
        }
        if app.s.soloist {
            let set_up = app.s.soloist_key && app.s.soloist_paired && crate::soloist::installed();
            let status = match (&app.web_state, app.engine) {
                _ if !set_up => "Not set up yet: get it from Spotify, add your key, and pick it once in a Spotify app.".to_string(),
                (WebState::Failed(m, _), _) => m.clone(),
                _ if app.solo_down => "Soloist stopped working, so the web player is used for now.".into(),
                (WebState::Ready, Engine::Soloist) if !app.solo_quality.is_empty() => format!("Connected as “{}”. Streaming now: {}.", crate::soloist::device_name(), app.solo_quality),
                (WebState::Ready, Engine::Soloist) => format!("Connected as “{}”.", crate::soloist::device_name()),
                _ => "Connecting to Spotify…".into(),
            };
            let trouble = set_up && (app.solo_down || matches!(app.web_state, WebState::Failed(..)));
            row(ui, &pal, "Spotify Soloist", &status, |ui| {
                if pill(ui, &pal, if set_up { "Set up again" } else { "Set up" }, !set_up).clicked() {
                    app.modal = Some(Modal::Soloist { key: String::new() });
                }
                if trouble && pill(ui, &pal, "Try again", true).clicked() {
                    app.retry_in_app();
                }
            });
            if set_up {
                let mut v = app.s.soloist_normalize;
                if switch_row(ui, &pal, "Even out loudness", "Quiet and loud songs play at a similar level. Off: exactly as mastered.", &mut v) {
                    app.s.soloist_normalize = v;
                    app.dirty = true;
                }
                let mut v = app.s.soloist_exclusive;
                if switch_row(ui, &pal, "Exclusive sound output", "Soloist gets the sound card to itself, with no mixing by the system. Other apps may be silent while it plays.", &mut v) {
                    app.s.soloist_exclusive = v;
                    app.dirty = true;
                }
            }
        }
    }
    if app.engine == Engine::Web {
        let status = match &app.web_state {
            WebState::Off => "Asleep: starts in a few seconds when you press play, and uses no memory until then.".to_string(),
            WebState::Starting => "Starting Spotify's web player…".into(),
            WebState::Ready => "On: Rustify is the Spotify Connect device “Rustify”, so the Spotify app can stay closed.".into(),
            WebState::Failed(m, _) => m.clone(),
        };
        let failed = if let WebState::Failed(_, reconnect) = &app.web_state { Some(*reconnect) } else { None };
        row(ui, &pal, "Web player", &status, |ui| {
            if failed == Some(true) && pill(ui, &pal, "Reconnect Spotify", true).clicked() {
                app.act(Action::Reconnect);
            }
            if failed.is_some() && pill(ui, &pal, "Try again", false).clicked() {
                app.web_state = WebState::Off;
                crate::player::request_in_app_start();
            }
        });
    }
    for l in &app.web_log {
        ui.label(RichText::new(format!("· {l}")).size(11.5).color(pal.text_faint));
    }
}

fn row(ui: &mut Ui, pal: &Palette, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 480.0 {
        ui.label(RichText::new(title).font(theme::semibold(14.0)).color(pal.text));
        if !desc.is_empty() {
            ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(pal.text_dim)).wrap());
        }
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), control);
        ui.add_space(12.0);
        return;
    }
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 260.0).max(200.0));
            ui.label(RichText::new(title).font(theme::semibold(14.0)).color(pal.text));
            if !desc.is_empty() {
                ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(pal.text_dim)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
    ui.add_space(10.0);
}

fn switch_row(ui: &mut Ui, pal: &Palette, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    row(ui, pal, title, desc, |ui| changed = switch(ui, pal, value));
    changed
}

fn segmented<T: PartialEq + Copy>(ui: &mut Ui, pal: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    for (v, label) in options.iter().rev() {
        if chip(ui, pal, label, *value == *v).clicked() && *value != *v {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// A small picture of the app in a theme's colours.
pub fn theme_tile(ui: &Ui, rect: Rect, tp: &Palette, name: &str, blurb: &str) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, 10, tp.bg);
    let side = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.28, rect.height()));
    p.rect_filled(side, egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, tp.sidebar);
    p.rect_filled(Rect::from_min_size(rect.min + Vec2::new(rect.width() * 0.36, 14.0), Vec2::new(rect.width() * 0.5, 10.0)), 3, tp.surface_hover);
    p.circle_filled(Pos2::new(rect.right() - 24.0, rect.top() + 22.0), 8.0, tp.accent);
    let x = rect.left() + rect.width() * 0.36;
    let line = |text: &str, font: egui::FontId, color| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - x - 8.0);
        p.layout_job(job)
    };
    p.galley(Pos2::new(x, rect.bottom() - 34.0), line(name, theme::bold(13.0), tp.text), tp.text);
    p.galley(Pos2::new(x, rect.bottom() - 17.0), line(blurb, theme::regular(10.5), tp.text_dim), tp.text_dim);
}

pub fn settings(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(pal.surface_hover);
    page_title(ui, &pal, "Settings", "Every option here changes how Rustify behaves, right away.");
    if app.phone {
        // Pages the phone's tabs don't have.
        ui.horizontal_wrapped(|ui| {
            for (label, route) in [("Your Top", Route::Top), ("Marketplace", Route::Market), ("Rustify Shield", Route::Shield), ("About Rustify", Route::About)] {
                if pill(ui, &pal, label, false).clicked() {
                    app.act(Action::Nav(route));
                }
            }
        });
        ui.add_space(14.0);
    }

    // Music source
    section(ui, &pal, icon::MUSIC_NOTES, "Music source", |ui| {
        let free = app.free_mode();
        // Side by side, or one above the other on a phone.
        let stack = ui.available_width() < 520.0;
        let w = if stack { ui.available_width() } else { ((ui.available_width() - 12.0) / 2.0).max(200.0) };
        ui.with_layout(if stack { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Min) }, |ui| {
            for (is_free, glyph, name, body) in [
                (false, icon::SPOTIFY_LOGO, "Spotify", "Your Spotify library and playlists, played through Spotify on this PC or any device. Needs Spotify Premium."),
                (true, icon::SPARKLE, "Free mode", "No Premium needed. Full-length songs from Audius (independent artists), playlists stored on this computer."),
            ] {
                let selected = free == is_free;
                let r = egui::Frame::new()
                    .fill(if selected { with_alpha(pal.accent, 0.14) } else { pal.surface_hover })
                    .stroke(egui::Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { pal.accent_mid() } else { pal.border }))
                    .corner_radius(12)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(w - 30.0);
                        // The row around the cards is horizontal; stack the card's own content.
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(glyph).size(20.0).color(pal.accent_mid()));
                                ui.label(RichText::new(name).font(theme::bold(15.0)).color(pal.text));
                                if selected {
                                    ui.label(RichText::new("In use").small().color(pal.accent_mid()));
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(body).size(12.5).color(pal.text_dim)).wrap());
                        });
                    })
                    .response;
                let r = ui.interact(r.rect, egui::Id::unique(("mode_card", is_free)), Sense::click());
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                    app.set_mode(if is_free { MusicMode::Free } else { MusicMode::Spotify });
                }
            }
        });
        ui.add_space(6.0);
        row(ui, &pal, "Import playlists", "From Spotify, Deezer, Audius, Apple Music, YouTube Music, SoundCloud, Amazon Music or any song list.", |ui| {
            if pill(ui, &pal, "Import…", false).clicked() {
                app.act(Action::OpenModal(Modal::import));
            }
        });
        // Your own music files (Free mode).
        let folders = app.s.music_folders.clone();
        let status = if app.local_scan.is_some() { "Scanning…".to_string() } else if folders.is_empty() { "No folders yet.".into() } else { format!("{} found.", songs(app.local_files.len())) };
        row(ui, &pal, "Your music files", &format!("Free mode plays songs from these folders, including lossless FLAC, WAV and ALAC. {status}"), |ui| {
            if !folders.is_empty() && pill(ui, &pal, "Rescan", false).clicked() {
                let ctx = ui.ctx().clone();
                app.rescan_local(&ctx);
            }
            #[cfg(windows)]
            if pill(ui, &pal, &format!("{}  Add folder…", icon::FOLDER_OPEN), false).clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                app.s.music_folders.push(dir.to_string_lossy().to_string());
                app.dirty = true;
                let ctx = ui.ctx().clone();
                app.rescan_local(&ctx);
            }
        });
        #[cfg(not(windows))]
        {
            let buf_id = egui::Id::unique("music_folder_edit");
            let mut path = ui.ctx().data(|d| d.get_temp::<String>(buf_id)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut path).hint_text("/path/to/music").desired_width((ui.available_width() - 150.0).clamp(80.0, 300.0)));
                if pill(ui, &pal, "Add folder", false).clicked() && std::path::Path::new(path.trim()).is_dir() {
                    app.s.music_folders.push(path.trim().to_string());
                    app.dirty = true;
                    path.clear();
                    let ctx = ui.ctx().clone();
                    app.rescan_local(&ctx);
                }
            });
            ui.ctx().data_mut(|d| d.insert_temp(buf_id, path));
        }
        for f in folders {
            // Remove on the right, the path shortened to fit before it.
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link_label(ui, &pal, "Remove", theme::semibold(12.0), pal.text_dim).clicked() {
                        app.s.music_folders.retain(|x| *x != f);
                        app.dirty = true;
                        let ctx = ui.ctx().clone();
                        app.rescan_local(&ctx);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(format!("{}  {f}", icon::FOLDER_OPEN)).color(pal.text_dim)).truncate()).on_hover_text(f.as_str());
                    });
                });
            });
        }
        // Offline copies.
        // Counting files touches the disk: refresh at most every few seconds, not every frame.
        let usage_id = egui::Id::unique("offline_usage");
        let now = ui.input(|i| i.time);
        let (n, bytes) = match ui.ctx().data(|d| d.get_temp::<(f64, usize, u64)>(usage_id)) {
            Some((at, n, b)) if now - at < 4.0 => (n, b),
            _ => {
                let (n, b) = crate::free::offline_usage();
                ui.ctx().data_mut(|d| d.insert_temp(usage_id, (now, n, b)));
                (n, b)
            }
        };
        row(ui, &pal, "Offline songs", &format!("Songs saved for listening without internet: {} ({:.0} MB). Save a song from its menu, or a whole playlist from its page.", songs(n), bytes as f64 / 1_048_576.0), |ui| {
            if n > 0 && pill(ui, &pal, "Remove all", false).clicked() {
                let _ = std::fs::remove_dir_all(crate::free::offline_dir());
                app.toast("Offline songs removed", ToastKind::Success);
            }
        });
        let mut audius = app.s.audius;
        if switch_row(ui, &pal, "Audius", "Free mode: search and play full songs from Audius, the free music service for independent artists. Turn it off to use only YouTube and your own files.", &mut audius) {
            app.s.audius = audius;
            app.dirty = true;
            app.apply_youtube_bridge();
        }
        // YouTube bridge (Free mode, personal use, the user's own yt-dlp). yt-dlp can't run on
        // phones: there, a PC does it.
        if app.is_phone() {
            from_pc(app, ui, &pal);
        } else {
        let mut on = app.s.youtube_bridge;
        let status = match (&app.ytdlp_found, app.s.youtube_bridge) {
            (_, false) => "Off.".to_string(),
            (Some(p), true) => format!("On, using {}.", p.display()),
            (None, true) => "Press “Set up” below to finish.".to_string(),
        };
        let desc = format!(
            "Free mode: search and play songs from YouTube, and import YouTube / YouTube Music playlists as they are. Uses your own copy of yt-dlp, which runs outside Shield. For personal use; YouTube's terms don't allow downloading. {status}"
        );
        if switch_row(ui, &pal, "YouTube bridge (yt-dlp)", &desc, &mut on) {
            app.s.youtube_bridge = on;
            app.dirty = true;
            app.apply_youtube_bridge();
        }
        if app.s.youtube_bridge {
            // Typed text lives in a buffer until the box loses focus, then it's applied.
            let buf_id = egui::Id::unique("ytdlp_path_edit");
            let mut path = ui.ctx().data(|d| d.get_temp::<String>(buf_id)).unwrap_or_else(|| app.s.ytdlp_path.clone());
            let mut changed = false;
            let helper = crate::ytdlp::has_deno();
            let setup = match (&app.ytdlp_found, helper) {
                (None, _) => "Downloads yt-dlp and Deno, the helper YouTube needs, from their official GitHub pages (about 65 MB). After that Rustify keeps yt-dlp up to date.",
                (Some(_), false) => "Deno, the helper YouTube now needs, is missing: many songs will fail with a “format” error. Set up gets it and the newest yt-dlp from their official GitHub pages (about 65 MB).",
                (Some(_), true) => "Ready. If songs stop playing, update: YouTube changes often.",
            };
            let busy = app.ytdlp_setup.as_ref().is_some_and(|(asked, _)| *asked);
            row(ui, &pal, "Set up YouTube", setup, |ui| {
                let label = if busy { "Downloading…" } else if app.ytdlp_found.is_some() && helper { "Update" } else { "Set up" };
                if pill(ui, &pal, label, !helper || app.ytdlp_found.is_none()).clicked() && !busy {
                    let ctx = ui.ctx().clone();
                    app.set_up_ytdlp(&ctx, true);
                }
            });
            row(ui, &pal, "yt-dlp location", "Optional: your own copy. Leave empty to use Rustify's, or one next to Rustify.exe or on PATH.", |ui| {
                changed = ui.add(egui::TextEdit::singleline(&mut path).hint_text("C:\\Tools\\yt-dlp.exe").desired_width(220.0)).lost_focus();
            });
            ui.ctx().data_mut(|d| d.insert_temp(buf_id, path.clone()));
            if changed && path != app.s.ytdlp_path {
                app.s.ytdlp_path = path;
                app.dirty = true;
                app.apply_youtube_bridge();
            }
            let mut cookies = app.s.ytdlp_cookies.clone();
            row(ui, &pal, "Use my browser's YouTube sign-in", "For private playlists and Liked Music. yt-dlp reads your YouTube sign-in from that browser; Firefox works best (close Chrome or Edge first if they're picked).", |ui| {
                let name = |b: &str| match b { "" => "Off", "firefox" => "Firefox", "edge" => "Edge", "chrome" => "Chrome", "brave" => "Brave", _ => "Other" };
                egui::ComboBox::from_id_salt("ytdlp_cookies").selected_text(name(&cookies)).width(120.0).show_ui(ui, |ui| {
                    for b in ["", "firefox", "edge", "chrome", "brave"] {
                        ui.selectable_value(&mut cookies, b.to_string(), name(b));
                    }
                });
            });
            if cookies != app.s.ytdlp_cookies {
                app.s.ytdlp_cookies = cookies;
                app.dirty = true;
                app.apply_youtube_bridge();
            }
            to_phone(app, ui, &pal);
        }
        }
    });

    if app.sp.is_some() {
    // Account
        section(ui, &pal, icon::USER_CIRCLE, "Spotify account", |ui| {
            let name = if app.s.market.has(crate::market::Ext::HideName) { "Hidden".into() } else { app.me().map(|m| m.name().to_string()).unwrap_or_else(|| "Loading…".into()) };
            let img = app.me().and_then(|m| crate::api::pick_image(&m.images, 64).map(str::to_owned));
            // A phone: the buttons go under the name.
            let phone = ui.available_width() < 480.0;
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                if img.is_some() {
                    paint_art(app, ui, rect, img.as_deref(), 28, icon::USER);
                } else {
                    theme::gradient_circle(ui.painter(), rect.center(), 28.0, pal.accent, pal.accent2);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name.chars().next().unwrap_or('?').to_uppercase().to_string(), theme::bold(22.0), pal.on_accent);
                }
                ui.add_space(10.0);
                // Leave room for the two buttons on the right; the text wraps instead of running under them.
                let text_w = if phone { ui.available_width() } else { (ui.available_width() - 250.0).max(120.0) };
                ui.vertical(|ui| {
                    ui.set_max_width(text_w);
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(&name).font(theme::bold(17.0)).color(pal.text)).truncate());
                    let note = if cfg!(windows) { "Signed in with Spotify · kept safe in Windows Credential Manager" } else { "Signed in with Spotify · kept in a private file" };
                    ui.add(egui::Label::new(RichText::new(note).size(12.5).color(pal.text_dim)).wrap());
                });
                if !phone {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| account_buttons(app, ui));
                }
            });
            if phone {
                ui.add_space(8.0);
                ui.horizontal(|ui| account_buttons(app, ui));
            }
            ui.add_space(10.0);
            row(ui, &pal, "Client ID", "Your Spotify developer app. Change it by logging out and connecting again.", |ui| {
                let id = &app.s.client_id;
                let masked = if id.len() > 8 { format!("{}…{}", &id[..4], &id[id.len() - 4..]) } else { id.clone() };
                ui.label(RichText::new(masked).monospace().color(pal.text_dim));
            });
            row(ui, &pal, "Spotify requirements", "Playback control needs Spotify Premium. Development-mode apps also need the app owner to have Premium and allow up to 5 listed users.", |ui| {
                if link_label(ui, &pal, "Developer dashboard", theme::semibold(13.0), pal.accent_mid()).clicked() {
                    app.act(Action::OpenExternal("https://developer.spotify.com/dashboard".into()));
                }
            });
        });
    }

    // Appearance
    section(ui, &pal, icon::PALETTE, "Appearance", |ui| {
        ui.label(RichText::new("Theme").font(theme::semibold(14.0)).color(pal.text));
        ui.add_space(6.0);
        grid(ui, ThemeId::ALL.len(), 150.0, |ui, i, w| {
            let t = ThemeId::ALL[i];
            let tp = Palette::new(t, app.s.accent);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::click());
            let sel = app.s.theme == t && app.s.custom_theme.is_none();
            let hover = anim(ui, resp.id.with("h"), resp.hovered());
            theme_tile(ui, rect, &tp, t.name(), t.blurb());
            let p = ui.painter();
            let stroke = if sel { egui::Stroke::new(2.0, pal.accent_mid()) } else { egui::Stroke::new(1.0, theme::lerp_color(pal.border, pal.text_dim, hover)) };
            p.rect_stroke(rect, 10, stroke, egui::StrokeKind::Inside);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                app.s.theme = t;
                app.s.custom_theme = None;
                app.dirty = true;
            }
        });
        super::extras::theme_tiles(app, ui);
        // Your own themes bring their own accents.
        if app.s.custom_theme.is_none() {
        ui.add_space(12.0);
        ui.label(RichText::new("Accent colour").font(theme::semibold(14.0)).color(pal.text));
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for a in AccentId::ALL {
                let ap = Palette::new(app.s.theme, a);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                let hover = anim(ui, resp.id.with("h"), resp.hovered());
                theme::gradient_circle(ui.painter(), rect.center(), 15.0 + 2.0 * hover, ap.accent, ap.accent2);
                if app.s.accent == a {
                    ui.painter().circle_stroke(rect.center(), 19.0, egui::Stroke::new(2.0, pal.text));
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(a.name()).clicked() {
                    app.s.accent = a;
                    app.dirty = true;
                }
            }
        });
        }
        ui.add_space(14.0);
        let mut v = app.s.cover_theme;
        if switch_row(ui, &pal, "Theme from the cover", "The whole app takes on the colours of the song that's playing.", &mut v) {
            app.s.cover_theme = v;
            app.dirty = true;
        }
        let mut d = app.s.density;
        row(ui, &pal, "Interface density", "Row heights and spacing in lists.", |ui| {
            if segmented(ui, &pal, &mut d, &[(Density::Compact, "Compact"), (Density::Comfortable, "Comfortable"), (Density::Spacious, "Spacious")]) {
                app.dirty = true;
            }
        });
        app.s.density = d;
        let mut c = app.s.art_corners;
        row(ui, &pal, "Artwork corners", "How album and playlist covers are framed.", |ui| {
            if segmented(ui, &pal, &mut c, &[(ArtCorners::Sharp, "Sharp"), (ArtCorners::Soft, "Soft"), (ArtCorners::Round, "Round")]) {
                app.dirty = true;
            }
        });
        app.s.art_corners = c;
        let mut scale = app.s.ui_scale;
        row(ui, &pal, "Interface size", "Also Ctrl + / Ctrl − / Ctrl 0.", |ui| {
            if ui.add(egui::Slider::new(&mut scale, 0.75..=1.6).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).drag_stopped() {
                app.dirty = true;
            }
        });
        if (scale - app.s.ui_scale).abs() > 0.001 && !ui.input(|i| i.pointer.any_down()) {
            app.s.ui_scale = scale;
            app.dirty = true;
        }
        let mut v = app.s.animations;
        if switch_row(ui, &pal, "Animations", "Page transitions, hover motion and smooth scrolling. Turn off to reduce motion.", &mut v) {
            app.s.animations = v;
            app.dirty = true;
        }
        let mut v = app.s.dynamic_colors;
        if switch_row(ui, &pal, "Colours from artwork", "Tint headers and the player with the colours of the current cover.", &mut v) {
            app.s.dynamic_colors = v;
            app.dirty = true;
        }
        let mut v = app.s.ambient_backdrop;
        if switch_row(ui, &pal, "Ambient backdrop", "A soft, blurred cover behind the expanded player and full-screen lyrics.", &mut v) {
            app.s.ambient_backdrop = v;
            app.dirty = true;
        }
        let mut v = app.s.show_now_playing_panel;
        if switch_row(ui, &pal, "Open Now Playing panel at start", "Show the right-hand panel when Rustify launches.", &mut v) {
            app.s.show_now_playing_panel = v;
            app.dirty = true;
        }
    });

    // Playback
    section(ui, &pal, icon::PLAY_CIRCLE, "Playback", |ui| {
        if !app.free_mode() && (cfg!(windows) || crate::soloist::supported()) {
            spotify_player(app, ui);
        }
        let mut v = app.s.endless;
        if switch_row(ui, &pal, "Never-ending music", "When your playlist or queue runs out, keep playing songs like the last one.", &mut v) {
            app.s.endless = v;
            app.dirty = true;
        }
        if app.free_mode() {
            let mut v = app.s.smart_shuffle;
            if switch_row(ui, &pal, "Smart shuffle", "Shuffle doesn't play the same artist twice in a row, and leaves songs you heard recently for later.", &mut v) {
                app.s.smart_shuffle = v;
                app.dirty = true;
                app.apply_sound();
            }
            let used = app.played_size.get_or_insert_with(|| spawn(ui.ctx(), || crate::free::usage(&crate::free::played_dir()))).ready().copied();
            let desc = match used {
                Some((n, b)) if n > 0 => format!("Songs you've played start at once the next time, even without internet. Now: {}, {:.0} MB. The ones unused for longest go first.", super::widgets::songs(n), b as f64 / 1e6),
                _ => "Songs you've played start at once the next time, even without internet.".into(),
            };
            let mut mb = app.s.keep_played_mb;
            row(ui, &pal, "Keep played songs", &desc, |ui| {
                segmented(ui, &pal, &mut mb, &[(0, "Off"), (512, "500 MB"), (1024, "1 GB"), (5120, "5 GB")]);
            });
            if mb != app.s.keep_played_mb {
                app.s.keep_played_mb = mb;
                app.dirty = true;
                app.played_size = None;
                crate::free::set_keep_played(mb);
            }
            let mut v = app.s.real_covers;
            if switch_row(ui, &pal, "Real album covers", "YouTube songs show their album's cover (looked up on Deezer by artist and title) instead of the video's picture.", &mut v) {
                app.s.real_covers = v;
                app.dirty = true;
                app.apply_sound();
            }
        }
        // Keyboard things: desktop only.
        if !cfg!(target_os = "android") {
        let mut v = app.s.media_keys;
        let desc = match &app.hotkey_error {
            Some(e) if app.s.media_keys => format!("Play/pause, next and previous keys work even when Rustify is in the background. {e}"),
            _ => "Play/pause, next and previous keys work even when Rustify is in the background. Turn off if the Spotify app on this PC should handle them instead.".into(),
        };
        if switch_row(ui, &pal, "Global media keys", &desc, &mut v) {
            let ctx = ui.ctx().clone();
            app.set_media_keys(&ctx, v);
        }
        let mut s = app.s.seek_step_secs;
        row(ui, &pal, "Seek step", "Shift + ← / → jumps by this much.", |ui| {
            ui.add(egui::Slider::new(&mut s, 5..=60).suffix(" s"));
        });
        if s != app.s.seek_step_secs {
            app.s.seek_step_secs = s;
            app.dirty = true;
        }
        let mut s = app.s.volume_step;
        row(ui, &pal, "Volume step", "Ctrl + ↑ / ↓ changes volume by this much.", |ui| {
            ui.add(egui::Slider::new(&mut s, 1..=20).suffix(" %"));
        });
        if s != app.s.volume_step {
            app.s.volume_step = s;
            app.dirty = true;
        }
        }
        let dev = app.s.preferred_device.clone();
        row(ui, &pal, "Preferred device", "Used automatically when nothing is playing anywhere. Set by picking a device.", |ui| {
            if dev.is_some() && pill(ui, &pal, "Forget", false).clicked() {
                app.s.preferred_device = None;
                app.player.preferred_device = None;
                app.dirty = true;
            }
            ui.label(RichText::new(if dev.is_some() { "Remembered" } else { "None yet" }).color(pal.text_dim));
        });
        row(ui, &pal, "Sleep timer", "Pause playback after a while.", |ui| {
            if pill(ui, &pal, &super::shell::sleep_label(app), false).clicked() {
                app.act(Action::OpenModal(|| Modal::SleepTimer));
            }
        });
    });

    // Sound
    section(ui, &pal, icon::SLIDERS_HORIZONTAL, "Sound", |ui| {
        ui.label(RichText::new("For everything Rustify plays itself: Free mode, the YouTube bridge and your files. (Spotify's own player handles Spotify audio.)").color(pal.text_dim));
        ui.add_space(8.0);
        let mut changed = false;
        let mut eq_on = app.s.eq_on;
        if switch_row(ui, &pal, "Equalizer", "Shape the sound with 10 bands, or pick a preset.", &mut eq_on) {
            app.s.eq_on = eq_on;
            changed = true;
        }
        if app.s.eq_on {
            ui.horizontal_wrapped(|ui| {
                for (name, gains) in crate::dsp::PRESETS {
                    if chip(ui, &pal, name, app.s.eq == gains).clicked() {
                        app.s.eq = gains;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            let gap = if ui.available_width() < 480.0 { 3.0 } else { ui.spacing().item_spacing.x };
            let band_w = ((ui.available_width() - 9.0 * gap) / 10.0).clamp(22.0, 52.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.spacing_mut().slider_width = 110.0;
                for (i, hz) in crate::dsp::BANDS.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(band_w);
                        let r = ui.add(egui::Slider::new(&mut app.s.eq[i], -12.0..=12.0).vertical().step_by(0.5).show_value(false));
                        changed |= r.changed();
                        let label = if *hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") };
                        ui.label(RichText::new(label).size(11.5).color(pal.text_dim));
                        ui.label(RichText::new(format!("{:+.0}", app.s.eq[i])).size(11.0).color(pal.text_faint));
                    });
                }
            });
            ui.add_space(6.0);
        }
        let mut level = app.s.level_volume;
        if switch_row(ui, &pal, "Volume levelling", "Plays every song at a similar loudness, so nothing jumps out.", &mut level) {
            app.s.level_volume = level;
            changed = true;
        }
        let mut cf = app.s.crossfade_secs;
        row(ui, &pal, "Crossfade", "Blend the end of one song into the start of the next.", |ui| {
            if ui.add(egui::Slider::new(&mut cf, 0..=12).suffix(" s")).changed() {
                changed = true;
            }
        });
        app.s.crossfade_secs = cf;
        let mut karaoke = app.s.karaoke;
        if switch_row(ui, &pal, "Karaoke", "Reduces the lead singer (works on most studio songs). Also in the full-screen player.", &mut karaoke) {
            app.s.karaoke = karaoke;
            changed = true;
        }
        let mut viz = app.s.visualizer;
        if switch_row(ui, &pal, "Visualizer", "Bars that move with the music in the full-screen player.", &mut viz) {
            app.s.visualizer = viz;
            changed = true;
        }
        if changed {
            app.dirty = true;
            app.apply_sound();
        }
    });

    // Scrobbling
    section(ui, &pal, icon::CHART_LINE_UP, "Scrobbling", |ui| {
        ui.label(RichText::new("Send what you play to ListenBrainz or Last.fm: “now playing”, then a scrobble after half the song (or 4 minutes). Works in every mode.").color(pal.text_dim));
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        // ListenBrainz: a user token from listenbrainz.org/settings.
        if app.s.listenbrainz_user.is_empty() {
            let buf_id = egui::Id::unique("lb_token_edit");
            let mut tok = ui.ctx().data(|d| d.get_temp::<String>(buf_id)).unwrap_or_default();
            let busy = app.lb_check.is_some();
            let mut connect = false;
            row(ui, &pal, "ListenBrainz", "Paste your user token from listenbrainz.org → Settings.", |ui| {
                if busy {
                    ui.spinner();
                } else if pill(ui, &pal, "Connect", true).clicked() && !tok.trim().is_empty() {
                    connect = true;
                }
                ui.add(egui::TextEdit::singleline(&mut tok).hint_text("User token").password(true).desired_width(220.0));
            });
            ui.ctx().data_mut(|d| d.insert_temp(buf_id, tok.clone()));
            if connect {
                let t = tok.trim().to_string();
                app.s.listenbrainz_token = t.clone();
                let shield = app.shield.clone();
                app.lb_check = Some(spawn(&ctx, move || crate::scrobble::listenbrainz_user(&shield, &t)));
            }
        } else {
            let user = app.s.listenbrainz_user.clone();
            row(ui, &pal, "ListenBrainz", &format!("Scrobbling as {user}."), |ui| {
                if pill(ui, &pal, "Disconnect", false).clicked() {
                    app.s.listenbrainz_token.clear();
                    app.s.listenbrainz_user.clear();
                    app.dirty = true;
                }
            });
        }
        // Last.fm: the user's own free API account (key + secret), then approval in the browser.
        if app.s.lastfm_session.is_empty() {
            row(ui, &pal, "Last.fm", "Create a free API account (any name), then paste its API key and shared secret.", |ui| {
                if link_label(ui, &pal, "Create API account", theme::semibold(12.5), pal.accent_mid()).clicked() {
                    app.act(Action::OpenExternal("https://www.last.fm/api/account/create".into()));
                }
            });
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut app.s.lastfm_key).hint_text("API key").desired_width(260.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut app.s.lastfm_secret).hint_text("Shared secret").password(true).desired_width(260.0)).changed();
            });
            if changed {
                app.dirty = true;
            }
            ui.add_space(6.0);
            let ready = !app.s.lastfm_key.trim().is_empty() && !app.s.lastfm_secret.trim().is_empty();
            ui.horizontal(|ui| {
                if app.lfm_step.is_some() {
                    ui.spinner();
                    return;
                }
                let (key, secret, shield) = (app.s.lastfm_key.trim().to_string(), app.s.lastfm_secret.trim().to_string(), app.shield.clone());
                if ui.add_enabled_ui(ready, |ui| pill(ui, &pal, "Connect Last.fm", app.lfm_token.is_none())).inner.clicked() {
                    app.lfm_step = Some((false, spawn(&ctx, move || crate::scrobble::lastfm_begin(&shield, &key, &secret))));
                } else if let Some(token) = app.lfm_token.clone() {
                    ui.label(RichText::new("Approve Rustify on the Last.fm page, then:").color(pal.text_dim));
                    let (key, secret, shield) = (app.s.lastfm_key.trim().to_string(), app.s.lastfm_secret.trim().to_string(), app.shield.clone());
                    if pill(ui, &pal, "I've approved it", true).clicked() {
                        app.lfm_step = Some((true, spawn(&ctx, move || crate::scrobble::lastfm_finish(&shield, &key, &secret, &token))));
                    }
                }
            });
        } else {
            let user = app.s.lastfm_user.clone();
            row(ui, &pal, "Last.fm", &format!("Scrobbling as {user}."), |ui| {
                if pill(ui, &pal, "Disconnect", false).clicked() {
                    app.s.lastfm_session.clear();
                    app.s.lastfm_user.clear();
                    app.dirty = true;
                }
            });
        }
    });

    // Sound quality
    section(ui, &pal, icon::WAVEFORM, "Sound quality", |ui| {
        let mut saver = app.s.data_saver;
        row(ui, &pal, "Streaming quality", "Best available plays every source at the highest quality it offers. Data saver uses lower-bitrate streams where a source has a choice.", |ui| {
            if chip(ui, &pal, "Data saver", saver).clicked() {
                saver = true;
            }
            if chip(ui, &pal, "Best available", !saver).clicked() {
                saver = false;
            }
        });
        if saver != app.s.data_saver {
            app.s.data_saver = saver;
            app.dirty = true;
            app.apply_sound();
        }
        if !app.free_mode() && app.s.soloist && app.s.soloist_paired {
            ui.add_space(4.0);
            ui.label(RichText::new("Spotify (Soloist)").font(theme::semibold(14.0)).color(pal.text));
            ui.add(egui::Label::new(RichText::new("Asked for when Soloist starts; the song carries on after a change. Lossless needs a plan that includes it. A quality set for this device in a Spotify app can win, and Now Playing always shows what really streams.").size(12.5).color(pal.text_dim)).wrap());
            ui.add_space(4.0);
            super::modals::quality_chips(app, ui);
        }
        ui.add_space(6.0);
        // What each source can actually deliver: no fake Hi-Fi badges.
        let youtube = if saver { "about 48 kbps AAC (data saver)" } else { "about 128 kbps AAC, the best audio YouTube serves" };
        for (glyph, source, quality) in [
            (icon::FOLDER_OPEN, "Your files", "Original quality, untouched. Lossless for FLAC, ALAC, WAV and AIFF.".to_string()),
            (icon::MUSIC_NOTES, "Audius (Free mode)", "Up to 320 kbps MP3, as the artist uploaded it.".to_string()),
            (icon::YOUTUBE_LOGO, "YouTube bridge", format!("{youtube}.")),
            (icon::SPOTIFY_LOGO, "Spotify through Soloist", "Up to Lossless (24-bit/44.1 kHz) on Premium plans that include it.".to_string()),
            (icon::GLOBE, "Spotify's web player", "Up to 256 kbps AAC on Premium. Spotify doesn't offer Lossless to web players.".to_string()),
            (icon::DEVICES, "Spotify on another device", "That device's own Media quality setting, including Lossless where your plan offers it.".to_string()),
        ] {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(glyph).size(16.0).color(pal.accent_mid()));
                ui.vertical(|ui| {
                    ui.label(RichText::new(source).font(theme::semibold(13.5)).color(pal.text));
                    ui.add(egui::Label::new(RichText::new(quality).size(12.5).color(pal.text_dim)).wrap());
                });
            });
            ui.add_space(4.0);
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new("While a song plays, Now Playing → Audio quality shows exactly what Rustify decoded (format, sample rate, lossless or not).").color(pal.text_faint).size(12.0)).wrap());
    });

    // Lyrics
    section(ui, &pal, icon::MICROPHONE_STAGE, "Lyrics", |ui| {
        let mut v = app.s.lyrics_enabled;
        if switch_row(ui, &pal, "Show lyrics", "Fetched from LRCLIB only while a lyrics view is open; that sends the song title, artist, album and length to lrclib.net.", &mut v) {
            app.s.lyrics_enabled = v;
            app.lyrics = None;
            app.dirty = true;
        }
        let mut sc = app.s.lyrics_scale;
        row(ui, &pal, "Text size", "", |ui| {
            ui.add(egui::Slider::new(&mut sc, 0.7..=1.8).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        });
        if (sc - app.s.lyrics_scale).abs() > 0.001 {
            app.s.lyrics_scale = sc;
            app.dirty = true;
        }
        let mut v = app.s.lyrics_centered;
        if switch_row(ui, &pal, "Centre lyrics in the side panel", "", &mut v) {
            app.s.lyrics_centered = v;
            app.dirty = true;
        }
        let mut off = app.s.lyrics_offset_ms as i32;
        row(ui, &pal, "Timing offset", "Shift synced lyrics if they run early or late on your setup.", |ui| {
            ui.add(egui::Slider::new(&mut off, -3000..=3000).step_by(50.0).suffix(" ms"));
        });
        if off as i64 != app.s.lyrics_offset_ms {
            app.s.lyrics_offset_ms = off as i64;
            app.dirty = true;
        }
        let mut v = app.s.romanize;
        if switch_row(ui, &pal, "Japanese and Korean in our letters", "How each line is read, under it. Worked out on this device.", &mut v) {
            app.s.romanize = v;
            app.dirty = true;
        }
        let name = crate::translate::LANGUAGES.iter().find(|l| l.0 == app.s.translate_to).map_or("Off", |l| l.1);
        row(ui, &pal, "Translation", "Each line in your language, under it.", |ui| {
            if pill(ui, &pal, name, false).clicked() {
                app.act(Action::OpenModal(|| Modal::Translate));
            }
        });
    });

    // Privacy
    section(ui, &pal, icon::SHIELD_CHECK, "Privacy & blocking", |ui| {
        row(ui, &pal, "Rustify Shield", "Firewall for every connection Rustify makes, with a live log.", |ui| {
            if pill(ui, &pal, "Open Shield", true).clicked() {
                app.act(Action::Nav(Route::Shield));
            }
        });
    });

    // Application
    section(ui, &pal, icon::GEAR, "Application", |ui| {
        if app.cache_size.is_none() {
            app.cache_size = Some(spawn(ui.ctx(), net::art_cache_size));
        }
        use crate::update::State;
        let status = match &app.update {
            State::Available(r) => format!("Rustify {} is ready to install.", r.version),
            State::Installing(..) => "Installing the new version…".into(),
            State::Ready(_) => "The new version starts when you reopen Rustify.".into(),
            State::Checking(..) => "Checking…".into(),
            State::Idle => format!("You have version {}.", env!("CARGO_PKG_VERSION")),
        };
        row(ui, &pal, "Updates", &status, |ui| {
            if pill(ui, &pal, if matches!(app.update, State::Idle | State::Checking(..)) { "Check now" } else { "Show" }, matches!(app.update, State::Available(_) | State::Ready(_))).clicked() {
                app.act(Action::CheckForUpdate);
            }
        });
        let mut v = app.s.auto_update;
        if switch_row(ui, &pal, "Check for updates by itself", "When Rustify opens and every few hours. You decide when to install.", &mut v) {
            app.s.auto_update = v;
            app.dirty = true;
        }
        row(ui, &pal, "Something not working?", "Checks your internet, sound, Spotify, YouTube and lyrics, and repairs what it can.", |ui| {
            if pill(ui, &pal, "Report", false).clicked() {
                app.act(Action::Report);
            }
            ui.add_space(4.0);
            if pill(ui, &pal, "Fix it", true).clicked() {
                app.act(Action::FixIt);
            }
        });
        if app.free_mode() {
            row(ui, &pal, "Library backups", "A copy of your playlists and Liked Songs from each day they change.", |ui| {
                if pill(ui, &pal, "Restore…", false).clicked() {
                    app.act(Action::OpenModal(|| Modal::Backups { list: crate::backup::list(), sure: None }));
                }
            });
        }
        let size = app.cache_size.as_ref().and_then(|p| p.ready()).copied();
        let label = size.map(|b| format!("{:.1} MB of artwork stored on this PC", b as f64 / 1_048_576.0)).unwrap_or_else(|| "Measuring…".into());
        row(ui, &pal, "Artwork cache", &label, |ui| {
            if pill(ui, &pal, "Clear cache", false).clicked() {
                net::clear_art_cache();
                ui.ctx().forget_all_images();
                app.cache_size = None;
                app.colors.clear();
                app.toast("Artwork cache cleared", ToastKind::Success);
            }
        });
        if !cfg!(target_os = "android") {
        row(ui, &pal, "Settings folder", &config_dir().display().to_string(), |ui| {
            if pill(ui, &pal, "Open", false).clicked() {
                app.act(Action::OpenExternal(config_dir().display().to_string()));
            }
        });
        // Windows (registry) and Linux (an autostart entry); not macOS, where that entry means nothing.
        let label = if cfg!(windows) { "Start with Windows" } else { "Start when you sign in" };
        let mut on_start = *app.startup_enabled.get_or_insert_with(crate::startup::is_enabled);
        if !cfg!(target_os = "macos") && switch_row(ui, &pal, label, "Open Rustify minimized when you sign in to your computer.", &mut on_start) {
            match crate::startup::set(on_start) {
                Ok(()) => {
                    app.startup_enabled = Some(on_start);
                    app.toast(if on_start { "Rustify will start with Windows" } else { "Rustify won't start with Windows" }, ToastKind::Success)
                }
                Err(e) => app.toast(format!("Couldn't change startup: {e}"), ToastKind::Error),
            }
        }
        row(ui, &pal, "Keyboard shortcuts", "Press ? anywhere to see them.", |ui| {
            if pill(ui, &pal, "Show", false).clicked() {
                app.act(Action::OpenModal(|| Modal::Shortcuts));
            }
        });
        }
        row(ui, &pal, "Reset preferences", "Restore default appearance and behaviour. You stay signed in.", |ui| {
            if pill(ui, &pal, "Reset", false).clicked() {
                let client_id = app.s.client_id.clone();
                app.s = Settings { client_id, onboarding_done: true, ..Settings::default() };
                *app.shield.settings.write() = app.s.shield.clone();
                app.dirty = true;
                app.toast("Preferences reset", ToastKind::Success);
            }
        });
    });

    // Discord's status comes from its desktop app.
    if !cfg!(target_os = "android") {
    section(ui, &pal, icon::DISCORD_LOGO, "Discord", |ui| {
        let mut on = app.s.discord_rpc;
        if switch_row(ui, &pal, "Show what you're listening to", "Your Discord status shows “Listening to Rustify” with the song, artist, cover and time.", &mut on) {
            app.s.discord_rpc = on;
            app.dirty = true;
        }
        if app.s.discord_rpc {
            row(ui, &pal, "Discord Application ID", "Discord needs an app to show a status: create one named “Rustify” in the Developer Portal (free) and paste its Application ID.", |ui| {
                let valid = crate::discord::valid_app_id(&app.s.discord_app_id);
                ui.label(RichText::new(if valid { icon::CHECK_CIRCLE } else { icon::WARNING_CIRCLE }).color(if valid { pal.success } else { pal.text_faint }));
                if ui.add(egui::TextEdit::singleline(&mut app.s.discord_app_id).desired_width(190.0).hint_text("e.g. 1234567890123456789")).changed() {
                    app.s.discord_app_id.retain(|c| c.is_ascii_digit());
                    app.dirty = true;
                }
            });
            if link_label(ui, &pal, &format!("{}  Open the Discord Developer Portal", icon::ARROW_SQUARE_OUT), theme::semibold(12.5), pal.accent_mid()).clicked() {
                app.act(Action::OpenExternal("https://discord.com/developers/applications".into()));
            }
        }
    });
    }

    section(ui, &pal, icon::INFO, "About", |ui| {
        row(ui, &pal, &format!("Rustify {}", env!("CARGO_PKG_VERSION")), "Created by Trampis, Gvnx and Claude.", |ui| {
            if pill(ui, &pal, "About Rustify", false).clicked() {
                app.act(Action::Nav(Route::About));
            }
        });
    });
}

// ---------------------------------------------------------------------------------------------
// Shield

pub fn shield(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(theme::lerp_color(pal.bg, pal.success, 0.4));
    page_title(ui, &pal, "Rustify Shield", "A firewall for every connection Rustify makes. Nothing leaves this app without passing it.");

    let (allowed, blocked, mut hosts, log) = {
        let s = app.shield.stats.lock();
        let mut hosts: Vec<(String, HostKind, u64, bool)> = s.allowed.iter().map(|(h, (k, n))| (h.clone(), *k, *n, false)).collect();
        hosts.extend(s.blocked.iter().map(|(h, (k, n))| (h.clone(), *k, *n, true)));
        (s.total_allowed, s.total_blocked, hosts, s.log.iter().take(60).cloned().collect::<Vec<_>>())
    };
    hosts.sort_by(|a, b| b.2.cmp(&a.2));

    let w = ((ui.available_width() - 20.0) / 3.0).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        stat(ui, &pal, w, icon::CHECK_CIRCLE, &allowed.to_string(), "requests allowed", pal.success);
        stat(ui, &pal, w, icon::PROHIBIT, &blocked.to_string(), "requests blocked", pal.accent_mid());
        stat(ui, &pal, w, icon::GLOBE, &hosts.len().to_string(), "hosts contacted", pal.text);
    });

    section(ui, &pal, icon::INFO, "What Shield does — and doesn't", |ui| {
        for line in [
            "Rustify is a native app with no embedded web pages, so there are no ad slots, trackers or third-party scripts to load. Shield guarantees it stays that way by checking every outbound request.",
            "Strict mode allows only the hosts Rustify needs: Spotify's API and sign-in, Spotify's artwork servers and (when lyrics are on) lrclib.net.",
            "Spotify only plays ads on Free accounts, and controlling playback through Spotify's API requires Premium — so Rustify listeners don't hear Spotify ads. Rustify does not modify Spotify's apps or skip ads on Free accounts.",
        ] {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").color(pal.accent_mid()));
                ui.add(egui::Label::new(RichText::new(line).color(pal.text_dim)).wrap());
            });
            ui.add_space(4.0);
        }
    });

    section(ui, &pal, icon::SLIDERS_HORIZONTAL, "Protection", |ui| {
        let mut s = app.shield.settings.read().clone();
        let mut changed = false;
        changed |= switch_row(ui, &pal, "Strict mode", "Block every host Rustify doesn't need.", &mut s.strict);
        changed |= switch_row(ui, &pal, "Block ads & trackers", &format!("{} known advertising, analytics and telemetry domains.", AD_TRACKER_DOMAINS.len()), &mut s.block_ads_trackers);
        changed |= switch_row(ui, &pal, "Load artwork", "Turn off to fetch no images at all (covers show placeholders).", &mut s.load_artwork);
        changed |= switch_row(ui, &pal, "Minimal identification", "Tell the lyrics service only “Rustify/version”, nothing more.", &mut s.minimal_user_agent);
        if changed {
            *app.shield.settings.write() = s;
            app.dirty = true;
        }
    });

    section(ui, &pal, icon::LIST_BULLETS, "Your block list", |ui| {
        ui.label(RichText::new("Add any domain to block it everywhere in Rustify (subdomains included).").color(pal.text_dim));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.set_max_width(520.0);
            let r = text_field(ui, &pal, &mut app.shield_input, "example.com", false);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (pill(ui, &pal, "Block", true).clicked() || enter) && !app.shield_input.trim().is_empty() {
                let d = app.shield_input.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
                if d.contains('.') && !d.contains(' ') {
                    let mut s = app.shield.settings.write();
                    if !s.custom_blocklist.contains(&d) {
                        s.custom_blocklist.push(d);
                    }
                    drop(s);
                    app.shield_input.clear();
                    app.dirty = true;
                } else {
                    app.toast("Enter a domain like example.com", ToastKind::Info);
                }
            }
        });
        ui.add_space(8.0);
        let list = app.shield.settings.read().custom_blocklist.clone();
        if list.is_empty() {
            ui.label(RichText::new("No custom rules yet.").color(pal.text_faint));
        }
        for d in list {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::PROHIBIT).color(pal.accent_mid()));
                ui.label(RichText::new(&d).color(pal.text));
                if ghost_icon(ui, &pal, icon::X, 14.0, None, "Remove rule").clicked() {
                    app.shield.settings.write().custom_blocklist.retain(|x| *x != d);
                    app.dirty = true;
                }
            });
        }
        if app.shield.settings.read().custom_blocklist.iter().any(|d| net::classify(d) == HostKind::Spotify) {
            ui.label(RichText::new("Blocking Spotify's own API will stop Rustify from working.").color(pal.danger));
        }
    });

    section(ui, &pal, icon::GLOBE, "Hosts", |ui| {
        if hosts.is_empty() {
            ui.label(RichText::new("No connections yet.").color(pal.text_faint));
        }
        for (h, kind, n, blocked) in hosts {
            ui.horizontal(|ui| {
                let (g, c) = if blocked { (icon::PROHIBIT, pal.accent_mid()) } else { (icon::CHECK, pal.success) };
                ui.label(RichText::new(g).color(c));
                ui.add_sized(Vec2::new(260.0, 18.0), egui::Label::new(RichText::new(&h).color(pal.text)).truncate());
                ui.add_sized(Vec2::new(120.0, 18.0), egui::Label::new(RichText::new(kind.label()).color(pal.text_dim)));
                ui.label(RichText::new(format!("{n}×")).color(pal.text_faint));
            });
        }
    });

    section(ui, &pal, icon::CLOCK_COUNTER_CLOCKWISE, "Recent activity", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("The latest 60 requests, newest first.").color(pal.text_dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, &pal, "Reset counters", false).clicked() {
                    app.shield.reset_stats();
                }
            });
        });
        ui.add_space(6.0);
        for e in log {
            let secs = e.at.elapsed().map(|d| d.as_secs()).unwrap_or(0);
            let ago = if secs < 60 { format!("{secs}s ago") } else { format!("{}m ago", secs / 60) };
            ui.horizontal(|ui| {
                let (g, c) = if e.blocked { (icon::PROHIBIT, pal.accent_mid()) } else { (icon::ARROW_UP_RIGHT, pal.text_faint) };
                ui.label(RichText::new(g).color(c));
                ui.add_sized(Vec2::new(70.0, 16.0), egui::Label::new(RichText::new(ago).size(12.0).color(pal.text_faint)));
                ui.add_sized(Vec2::new(240.0, 16.0), egui::Label::new(RichText::new(&e.host).size(12.5).color(pal.text)).truncate());
                ui.label(RichText::new(if e.blocked { e.reason } else { e.kind.label() }).size(12.0).color(if e.blocked { pal.accent_mid() } else { pal.text_dim }));
            });
        }
    });
}

fn stat(ui: &mut Ui, pal: &Palette, width: f32, glyph: &str, value: &str, label: &str, color: egui::Color32) {
    Frame::new().fill(pal.surface).corner_radius(12).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.set_width(width - 36.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(glyph).size(20.0).color(color));
            ui.label(RichText::new(value).font(theme::black(30.0)).color(pal.text));
            ui.label(RichText::new(label).color(pal.text_dim));
        });
    });
}

// ---------------------------------------------------------------------------------------------
// About

pub fn about(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(theme::BRAND_DEEP);
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(150.0), Sense::hover());
        let t = ui.input(|i| i.time) as f32;
        let pulse = if app.s.animations {
            app.wants_anim = true;
            Some(t * 0.35)
        } else {
            None
        };
        ui.painter().circle_filled(rect.center() + Vec2::new(0.0, 10.0), 66.0, with_alpha(theme::BRAND_DEEP, 0.25));
        theme::draw_logo(ui.painter(), rect.center(), 68.0, pulse);
        ui.add_space(18.0);
        ui.label(RichText::new("RUSTIFY").font(theme::black(52.0)).color(pal.text));
        ui.label(RichText::new("Your music. Your experience.").font(theme::semibold(18.0)).color(pal.text_dim));
        ui.add_space(4.0);
        ui.label(RichText::new("Music, refined.").font(theme::regular(14.0)).color(pal.text_faint));
        ui.add_space(26.0);
        ui.label(RichText::new("CREATED BY").font(theme::bold(11.0)).color(pal.text_faint));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let names = ["Trampis", "Gvnx", "Claude"];
            let w: f32 = 3.0 * 130.0;
            ui.add_space((ui.available_width() - w) / 2.0);
            for n in names {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(122.0, 44.0), Sense::hover());
                ui.painter().rect_filled(rect, 22, pal.surface);
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, n, theme::bold(16.0), pal.text);
                ui.add_space(8.0);
            }
        });
        ui.add_space(26.0);
        ui.label(RichText::new(format!("Version {}  •  Built with Rust and egui", env!("CARGO_PKG_VERSION"))).color(pal.text_dim));
        ui.add_space(4.0);
        ui.label(RichText::new("Lyrics by LRCLIB  •  Typeface: Inter  •  Icons: Phosphor").small().color(pal.text_faint));
        ui.add_space(18.0);
        ui.add(egui::Label::new(RichText::new(
            "Rustify is an independent app that uses the Spotify Web API. It is not affiliated with, sponsored or endorsed by Spotify. Spotify is a trademark of Spotify AB.",
        ).small().color(pal.text_faint)).wrap());
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 330.0) / 2.0);
            if pill(ui, &pal, "Keyboard shortcuts", false).clicked() {
                app.act(Action::OpenModal(|| Modal::Shortcuts));
            }
            ui.add_space(8.0);
            if pill(ui, &pal, "Settings", false).clicked() {
                app.act(Action::Nav(Route::Settings));
            }
        });
    });
    let _ = auth::REDIRECT_URI;
    let _ = Rect::NOTHING;
}

/// PC: hand YouTube songs to Rustify on a phone.
fn to_phone(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let mut on = app.s.phone_stream;
    if switch_row(ui, pal, "Stream to my phone", "Rustify on your Android phone plays YouTube songs through this PC. Leave Rustify open here and the PC awake. If Windows asks about the network, allow it for private networks.", &mut on) {
        app.s.phone_stream = on;
        app.dirty = true;
        app.apply_youtube_bridge();
    }
    if !app.s.phone_stream {
        return;
    }
    if let Some(e) = app.phone_stream_error.clone() {
        row(ui, pal, "Not running", &e, |ui| {
            if pill(ui, pal, "Try again", false).clicked() {
                app.apply_youtube_bridge();
            }
        });
        return;
    }
    // (Asking the system every frame would be wasteful.)
    let now = ui.input(|i| i.time);
    let id = egui::Id::unique("own_address");
    let address = match ui.ctx().data(|d| d.get_temp::<(f64, String)>(id)) {
        Some((at, a)) if now - at < 10.0 => a,
        _ => {
            let a = crate::pclink::own_address().map(|a| a.to_string()).unwrap_or_default();
            ui.ctx().data_mut(|d| d.insert_temp(id, (now, a.clone())));
            a
        }
    };
    let address = if address.is_empty() { "This PC isn't on a network right now.".to_string() } else { format!("If the phone can't find this PC by itself, also type the address {address} there.") };
    row(ui, pal, "Pairing code", &format!("On your phone: Settings → Music source → YouTube from your PC. {address} Keep the code to yourself; a new one unlinks every phone."), |ui| {
        if pill(ui, pal, "New code", false).clicked() {
            app.s.phone_code = crate::pclink::new_code();
            app.dirty = true;
            app.apply_youtube_bridge();
        }
    });
    ui.add(egui::Label::new(RichText::new(&app.s.phone_code).font(egui::FontId::monospace(24.0)).color(pal.accent_mid())).selectable(true));
    ui.add_space(12.0);
}

/// Phone: get YouTube songs from Rustify on a PC.
fn from_pc(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let linked = crate::pclink::linked();
    let busy = app.pc_check.as_ref().is_some_and(|p| p.ready().is_none());
    ui.label(RichText::new("YouTube from your PC").font(theme::semibold(14.0)).color(pal.text));
    let help = "Free mode: search and play songs from YouTube, and import YouTube playlists. Your PC gets them with yt-dlp and sends them here. On the PC: Settings → Music source, turn on “YouTube bridge” and “Stream to my phone”, then type its pairing code here. For personal use.";
    ui.add(egui::Label::new(RichText::new(help).size(12.5).color(pal.text_dim)).wrap());
    ui.add_space(8.0);
    // (Above the fields, where the phone's keyboard doesn't cover it.)
    let note = match app.pc_check.as_ref().map(|p| p.ready()) {
        Some(Some(Ok(name))) => Some((format!("{}  Connected to {name}.", icon::CHECK_CIRCLE), pal.accent_mid())),
        Some(Some(Err(e))) => Some((format!("{}  {e}", icon::WARNING), pal.text)),
        Some(None) => None,
        None => linked.then(|| ("Linked. Your PC is used whenever it's on and nearby.".to_string(), pal.text_dim)),
    };
    if let Some((t, c)) = note {
        ui.add(egui::Label::new(RichText::new(t).size(13.0).color(c)).wrap());
        ui.add_space(8.0);
    }
    let id = egui::Id::unique("pc_link_edit");
    let (mut code, mut address) = ui.ctx().data(|d| d.get_temp::<(String, String)>(id)).unwrap_or_else(|| (app.s.pc_code.clone(), app.s.pc_address.clone()));
    ui.scope(|ui| {
        // The card has the usual field colour, which would hide the fields.
        ui.visuals_mut().text_edit_bg_color = Some(pal.bg);
        text_field(ui, pal, &mut code, "Pairing code, like 7KQ2-M9XD-4RTB", false);
        ui.add_space(6.0);
        text_field(ui, pal, &mut address, "PC's address (only if it isn't found)", false);
    });
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if pill(ui, pal, if busy { "Looking for your PC…" } else if linked { "Check connection" } else { "Connect" }, true).clicked() && !busy {
            if crate::pclink::valid_code(&code) {
                let ctx = ui.ctx().clone();
                app.link_pc(&ctx, code.trim().to_uppercase(), address.trim().to_string());
            } else {
                app.toast("The pairing code has 12 letters and numbers.", ToastKind::Info);
            }
        }
        if linked && pill(ui, pal, "Unlink", false).clicked() {
            (code, address) = Default::default();
            (app.s.pc_code, app.s.pc_address, app.pc_check) = Default::default();
            app.dirty = true;
            app.apply_youtube_bridge();
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, (code, address)));
    ui.add_space(12.0);
}
