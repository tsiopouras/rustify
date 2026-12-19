//! First launch and sign-in.

use super::widgets::*;
use crate::app::App;
use crate::auth::{self, REDIRECT_URI};
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align2, Color32, Frame, Id, Margin, Pos2, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use egui_phosphor::regular as icon;

fn ambient(ui: &Ui, t: f32) {
    let rect = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(rect, 0, Color32::from_rgb(10, 8, 8));
    // Slowly drifting brand-coloured glows.
    for (i, (c, r)) in [(theme::BRAND_LIGHT, 0.55), (theme::BRAND_DEEP, 0.5), (Color32::from_rgb(20, 40, 120), 0.45)].iter().enumerate() {
        let phase = t * 0.08 + i as f32 * 2.1;
        let center = rect.center() + Vec2::new(phase.cos() * rect.width() * 0.25, (phase * 1.3).sin() * rect.height() * 0.2);
        let radius = rect.width().max(rect.height()) * r;
        theme::radial_blob(p, center, radius, with_alpha(*c, 0.32));
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let t = app.start.elapsed().as_secs_f32();
    ambient(ui, t);
    if app.s.animations {
        app.wants_anim = true;
    }
    let screen = ui.available_rect_before_wrap();
    let width = 600.0_f32.min(screen.width() - 32.0);
    let card = Rect::from_center_size(screen.center(), Vec2::new(width, screen.height() - 60.0));
    let mut c = ui.new_child(UiBuilder::new().max_rect(card).layout(egui::Layout::top_down(egui::Align::Center)));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut c, |ui| {
        ui.vertical_centered(|ui| {
            let appear = (t / 0.8).min(1.0);
            ui.set_opacity(1.0 - (1.0 - appear).powi(3));
            ui.add_space(((card.height() - 640.0) / 2.0).max(10.0));
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(120.0), Sense::hover());
            ui.painter().circle_filled(rect.center() + Vec2::new(0.0, 8.0), 52.0, with_alpha(theme::BRAND_DEEP, 0.25));
            let waiting = app.sign_in.is_some();
            theme::draw_logo(ui.painter(), rect.center(), 54.0, Some(t * if waiting { 1.2 } else { 0.3 }));
            ui.add_space(14.0);
            ui.label(RichText::new("RUSTIFY").font(theme::black(44.0)).color(pal.text));
            ui.label(RichText::new("Music, refined.").font(theme::medium(16.0)).color(pal.text_dim));
            ui.add_space(26.0);

            if waiting {
                waiting_view(app, ui);
            } else {
                match app.onboarding_step {
                    0 => welcome(app, ui),
                    1 => setup(app, ui),
                    _ => returning(app, ui),
                }
            }
            if let Some(e) = app.auth_error.clone() {
                ui.add_space(14.0);
                Frame::new().fill(with_alpha(pal.danger, 0.14)).corner_radius(10).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                    ui.set_max_width(width - 40.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(icon::WARNING_CIRCLE).color(pal.danger).size(17.0));
                        ui.label(RichText::new(e).color(pal.text));
                    });
                });
            }
            ui.add_space(30.0);
            ui.label(RichText::new("Trampis • Gvnx • Claude").small().color(pal.text_faint));
            ui.label(RichText::new("Not affiliated with Spotify AB.").small().color(pal.text_faint));
        });
    });
}

fn welcome(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.label(RichText::new("Your Spotify library, in a player built for listening.").font(theme::semibold(17.0)).color(pal.text));
    ui.add_space(18.0);
    for (g, title, body) in [
        (icon::BOOKS, "Your real library", "Playlists, Liked Songs, albums, artists and podcasts — straight from your Spotify account."),
        (icon::MICROPHONE_STAGE, "Lyrics that follow along", "Synced, line-by-line, selectable and copyable."),
        (icon::SHIELD_CHECK, "Private by design", "A built-in firewall shows every connection the app makes."),
    ] {
        Frame::new().fill(with_alpha(pal.surface, 0.8)).corner_radius(12).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width().min(460.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(g).size(24.0).color(pal.accent_mid()));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).font(theme::bold(14.5)).color(pal.text));
                    ui.add(egui::Label::new(RichText::new(body).size(12.5).color(pal.text_dim)).wrap());
                });
            });
        });
        ui.add_space(8.0);
    }
    ui.add_space(14.0);
    if pill(ui, &pal, "Get started", true).clicked() {
        app.onboarding_step = 1;
    }
    ui.add_space(10.0);
    free_link(app, ui);
}

fn step(ui: &mut Ui, pal: &theme::Palette, n: usize, title: &str, body: impl FnOnce(&mut Ui)) {
    Frame::new().fill(with_alpha(pal.surface, 0.85)).corner_radius(12).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(520.0));
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            theme::gradient_circle(ui.painter(), r.center(), 14.0, pal.accent, pal.accent2);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, n.to_string(), theme::bold(13.0), pal.on_accent);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(theme::bold(15.0)).color(pal.text));
                ui.add_space(4.0);
                body(ui);
            });
        });
    });
    ui.add_space(8.0);
}

fn setup(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.label(RichText::new("Connect your Spotify account").font(theme::bold(22.0)).color(pal.text));
    ui.add(egui::Label::new(RichText::new("Spotify asks independent apps to sign in through a developer app that you own. It takes about two minutes, once.").color(pal.text_dim)).wrap());
    ui.add_space(16.0);
    step(ui, &pal, 1, "Create a Spotify developer app", |ui| {
        ui.add(egui::Label::new(RichText::new("Sign in to the developer dashboard and click “Create app”. Any name and description will do.").size(13.0).color(pal.text_dim)).wrap());
        ui.add_space(6.0);
        if link_label(ui, &pal, &format!("{}  Open developer dashboard", icon::ARROW_SQUARE_OUT), theme::semibold(13.0), pal.accent_mid()).clicked() {
            let _ = crate::platform::open_url("https://developer.spotify.com/dashboard");
        }
    });
    step(ui, &pal, 2, "Add this Redirect URI and tick “Web API”", |ui| {
        ui.horizontal(|ui| {
            // Smaller on a phone so the address and its copy button fit on one line.
            let size = if ui.available_width() < 330.0 { 11.5 } else { 14.0 };
            Frame::new().fill(pal.bg).corner_radius(6).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.label(RichText::new(REDIRECT_URI).monospace().size(size).color(pal.text));
            });
            if icon_button(ui, &pal, icon::COPY, 15.0, false, "Copy").clicked() {
                ui.ctx().copy_text(REDIRECT_URI.into());
                app.toast("Redirect URI copied", crate::app::ToastKind::Success);
            }
        });
        ui.add(egui::Label::new(RichText::new("It must match exactly — including 127.0.0.1 (not “localhost”).").size(12.0).color(pal.text_faint)).wrap());
    });
    step(ui, &pal, 3, "Paste the app's Client ID", |ui| {
        // Android: egui can't reach the clipboard on its own, so the field gets a Paste button.
        let r = if cfg!(target_os = "android") {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 92.0).max(120.0);
                let r = ui.allocate_ui(Vec2::new(w, 36.0), |ui| text_field(ui, &pal, &mut app.client_id_input, "32-character Client ID", false)).inner;
                if pill(ui, &pal, "Paste", false).clicked() {
                    match crate::platform::clipboard_get() {
                        Some(t) if !t.trim().is_empty() => app.client_id_input = t.trim().to_string(),
                        _ => app.toast("Copy the Client ID first, then tap Paste", crate::app::ToastKind::Info),
                    }
                }
                r
            })
            .inner
        } else {
            text_field(ui, &pal, &mut app.client_id_input, "32-character Client ID", false)
        };
        let valid = auth::valid_client_id(app.client_id_input.trim());
        if !app.client_id_input.is_empty() {
            ui.label(RichText::new(if valid { format!("{}  Looks good", icon::CHECK_CIRCLE) } else { "Should be 32 letters and numbers".into() })
                .size(12.0)
                .color(if valid { pal.success } else { pal.text_faint }));
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
            let ctx = ui.ctx().clone();
            app.begin_sign_in(&ctx);
        }
    });
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{}  Spotify requires Premium for playback control, and a development-mode app's owner must have Premium. To share your app, add each listener's Spotify email under User Management (up to 5).",
                icon::INFO
            ))
            .size(12.0)
            .color(pal.text_faint),
        )
        .wrap(),
    );
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - 330.0).max(0.0) / 2.0);
        if pill(ui, &pal, "Back", false).clicked() {
            app.onboarding_step = 0;
        }
        ui.add_space(8.0);
        if pill(ui, &pal, &format!("{}  Connect with Spotify", icon::SIGN_IN), true).clicked() {
            let ctx = ui.ctx().clone();
            app.begin_sign_in(&ctx);
        }
    });
    ui.add_space(12.0);
    free_link(app, ui);
}

/// For people without Spotify Premium: Rustify's Free mode needs no account at all.
fn free_link(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    if link_label(ui, &pal, "No Spotify Premium? Use Rustify Free mode", theme::medium(13.0), pal.text_dim)
        .on_hover_text("Full-length songs from Audius, no account needed. Switch any time in Settings.")
        .clicked()
    {
        app.set_mode(crate::config::MusicMode::Free);
    }
}

fn returning(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.label(RichText::new("Welcome back").font(theme::bold(24.0)).color(pal.text));
    ui.label(RichText::new("Sign in to pick up where you left off.").color(pal.text_dim));
    ui.add_space(20.0);
    if pill(ui, &pal, &format!("{}  Connect with Spotify", icon::SIGN_IN), true).clicked() {
        let ctx = ui.ctx().clone();
        app.begin_sign_in(&ctx);
    }
    ui.add_space(12.0);
    if link_label(ui, &pal, "Use a different Client ID", theme::medium(13.0), pal.text_dim).clicked() {
        app.onboarding_step = 1;
    }
    ui.add_space(6.0);
    free_link(app, ui);
}

fn waiting_view(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.label(RichText::new("Waiting for Spotify…").font(theme::bold(22.0)).color(pal.text));
    ui.add(egui::Label::new(RichText::new("Approve Rustify in the browser window that just opened. You'll come straight back here.").color(pal.text_dim)).wrap());
    ui.add_space(20.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 4.0), Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    ui.painter().rect_filled(rect, 2, with_alpha(pal.text, 0.1));
    let x = (t * 0.8).fract();
    let seg = Rect::from_min_max(Pos2::new(rect.left() + rect.width() * (x - 0.3).max(0.0), rect.top()), Pos2::new(rect.left() + rect.width() * x.min(1.0), rect.bottom()));
    theme::gradient_rect(ui.painter(), seg, pal.accent, pal.accent2, Vec2::new(1.0, 0.0));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    ui.add_space(16.0);
    let failed = app.sign_in.as_ref().is_some_and(|s| s.browser_failed.load(std::sync::atomic::Ordering::Relaxed));
    if failed {
        ui.label(RichText::new("Your browser didn't open automatically.").color(pal.text));
    }
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - 330.0).max(0.0) / 2.0);
        if pill(ui, &pal, &format!("{}  Copy sign-in link", icon::LINK), failed).clicked()
            && let Some(si) = &app.sign_in {
                ui.ctx().copy_text(si.url.clone());
                app.toast("Sign-in link copied — paste it into your browser", crate::app::ToastKind::Success);
            }
        ui.add_space(8.0);
        if pill(ui, &pal, "Open browser again", false).clicked()
            && let Some(si) = &app.sign_in {
                let _ = crate::platform::open_url(&si.url);
            }
    });
    ui.add_space(12.0);
    if pill(ui, &pal, "Cancel", false).clicked()
        && let Some(si) = &app.sign_in {
            si.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    let _ = Id::NULL;
}
