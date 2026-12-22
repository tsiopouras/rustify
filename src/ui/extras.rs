//! Dialogs for updates, repairs, reports, backups, translation, lyric cards and themes.

use super::widgets::*;
use crate::app::*;
use crate::config::CustomTheme;
use crate::data::spawn;
use crate::doctor::Verdict;
use crate::theme::{self, with_alpha, Palette};
use crate::update::State;
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn title(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.label(RichText::new(t).font(theme::bold(22.0)).color(pal.text));
    ui.add_space(8.0);
}

fn note(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).color(pal.text_dim)).wrap());
}

/// Buttons along the bottom right, the main one first. Returns the one clicked.
fn choices(ui: &mut Ui, pal: &Palette, labels: &[&str]) -> Option<usize> {
    let mut hit = None;
    ui.add_space(16.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        for (i, l) in labels.iter().enumerate() {
            if pill(ui, pal, l, i == 0).clicked() {
                hit = Some(i);
            }
            ui.add_space(4.0);
        }
    });
    hit
}

/// Draws the dialog if it's one of these; false closes it.
pub fn body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> Option<bool> {
    let pal = app.pal;
    Some(match modal {
        Modal::Update => update(app, ui, &pal),
        Modal::FixIt => fix_it(app, ui, &pal),
        Modal::Report { text, crashed } => {
            title(ui, &pal, if *crashed { "Rustify stopped unexpectedly last time" } else { "Report a problem" });
            note(ui, &pal, "This is everything the report says. It stays on this device until you copy it and send it to someone yourself.");
            ui.add_space(8.0);
            egui::Frame::new().fill(pal.bg).corner_radius(8).inner_margin(10).show(ui, |ui| {
                egui::ScrollArea::both().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text.as_str()).monospace().size(11.0).color(pal.text_dim)).extend().selectable(true));
                });
            });
            match choices(ui, &pal, &["Copy report", "Fix it", "Close"]) {
                Some(0) => {
                    app.act(Action::CopyText(text.clone(), "Report copied".into()));
                    false
                }
                Some(1) => {
                    let ctx = ui.ctx().clone();
                    app.fix_it(&ctx);
                    false
                }
                Some(_) => false,
                None => true,
            }
        }
        Modal::Backups { list, sure } => backups(app, ui, &pal, list, sure),
        Modal::Translate => translate(app, ui, &pal),
        Modal::Card { all, first, count, square, drawn } => card(app, ui, &pal, all, first, count, square, drawn),
        Modal::Theme { index, before, back_to, code } => theme_editor(app, ui, &pal, *index, before, back_to, code),
        _ => return None,
    })
}

fn update(app: &mut App, ui: &mut Ui, pal: &Palette) -> bool {
    let ctx = ui.ctx().clone();
    let notes = |ui: &mut Ui, r: &crate::update::Release| {
        for n in &r.notes {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").color(pal.accent_mid()));
                note(ui, pal, n);
            });
        }
    };
    match &app.update {
        State::Idle => {
            title(ui, pal, "You're up to date");
            note(ui, pal, &format!("Rustify {} is the newest version.", env!("CARGO_PKG_VERSION")));
            choices(ui, pal, &["Close"]).is_none()
        }
        State::Checking(..) => {
            title(ui, pal, "Checking for updates…");
            ui.spinner();
            true
        }
        State::Available(r) => {
            title(ui, pal, &format!("Rustify {}", r.version));
            notes(ui, r);
            let itself = r.installs_itself();
            ui.add_space(6.0);
            let size = r.download().map(|d| format!("{:.0} MB. ", d.size as f64 / 1e6)).unwrap_or_default();
            note(ui, pal, &if itself { format!("{size}The download is checked before it replaces this version. Your music, playlists and settings stay.") } else { "This opens Rustify's website, where you can download it.".into() });
            match choices(ui, pal, &[if itself { "Update now" } else { "Open the website" }, "Later"]) {
                Some(0) if itself => {
                    app.install_update(&ctx);
                    true
                }
                Some(0) => {
                    app.act(Action::OpenExternal(crate::update::SITE.into()));
                    false
                }
                Some(_) => false,
                None => true,
            }
        }
        State::Installing(r, got, _) => {
            title(ui, pal, &format!("Installing Rustify {}…", r.version));
            let size = r.download().map_or(1, |d| d.size.max(1));
            let k = (got.load(Ordering::Relaxed) as f32 / size as f32).min(1.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(rect, 4, pal.border);
            let mut done = rect;
            done.set_width(rect.width() * k);
            ui.painter().rect_filled(done, 4, pal.accent_mid());
            ui.add_space(8.0);
            note(ui, pal, "You can keep listening.");
            choices(ui, pal, &["Hide"]).is_none()
        }
        State::Ready(r) => {
            title(ui, pal, &format!("Rustify {} is installed", r.version));
            note(ui, pal, "It starts the next time you open Rustify, or right now if you restart.");
            match choices(ui, pal, &["Restart now", "Later"]) {
                Some(0) => {
                    app.restart(&ctx);
                    false
                }
                Some(_) => false,
                None => true,
            }
        }
    }
}

fn fix_it(app: &mut App, ui: &mut Ui, pal: &Palette) -> bool {
    let Some(run) = &app.fixit else { return false };
    let done = run.job.ready().is_some();
    let checks = run.checks.lock().clone();
    title(ui, pal, if done { "All checked" } else { "Checking everything…" });
    for c in checks.iter().filter(|c| c.verdict != Verdict::Skipped) {
        ui.horizontal_top(|ui| {
            let (glyph, color) = match c.verdict {
                Verdict::Good => (icon::CHECK_CIRCLE, pal.success),
                Verdict::Fixed => (icon::WRENCH, pal.success),
                Verdict::Bad => (icon::WARNING_CIRCLE, pal.danger),
                _ => (icon::CIRCLE, pal.text_faint),
            };
            if c.verdict == Verdict::Running {
                ui.add(egui::Spinner::new().size(18.0));
            } else {
                ui.label(RichText::new(glyph).size(18.0).color(color));
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(c.name).font(theme::semibold(14.0)).color(pal.text));
                if !c.note.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&c.note).size(12.5).color(pal.text_dim)).wrap());
                }
            });
        });
        ui.add_space(6.0);
    }
    if !done {
        note(ui, pal, "Setting up yt-dlp again can take a minute.");
        return true;
    }
    match choices(ui, pal, &["Done", "Copy report"]) {
        None => true,
        hit => {
            if hit == Some(1) {
                let t = app.report_text();
                app.act(Action::CopyText(t, "Report copied".into()));
            }
            false
        }
    }
}

fn backups(app: &mut App, ui: &mut Ui, pal: &Palette, list: &[crate::backup::Backup], sure: &mut Option<usize>) -> bool {
    title(ui, pal, "Library backups");
    note(ui, pal, "Rustify keeps a copy of your playlists and Liked Songs (Free mode) from each day you change them, for the last 14. Spotify keeps your Spotify library itself.");
    ui.add_space(10.0);
    if list.is_empty() {
        note(ui, pal, "There are no backups yet. The first one is made when you next change a playlist or like a song.");
    }
    let mut restored = false;
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (i, b) in list.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&b.date).font(theme::semibold(14.0)).color(pal.text));
                    let p = if b.playlists == 1 { "1 playlist".into() } else { format!("{} playlists", b.playlists) };
                    ui.label(RichText::new(format!("{p}, {}", songs(b.songs))).size(12.5).color(pal.text_dim));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if *sure == Some(i) {
                        if pill(ui, pal, "Replace my library", true).clicked() {
                            restored = app.restore_library(&b.path);
                        }
                    } else if pill(ui, pal, "Restore", false).clicked() {
                        *sure = Some(i);
                    }
                });
            });
            ui.add_space(8.0);
        }
    });
    if sure.is_some() {
        note(ui, pal, "Your library as it is now is kept as a backup too, so you can go back.");
    }
    choices(ui, pal, &["Close"]).is_none() && !restored
}

fn translate(app: &mut App, ui: &mut Ui, pal: &Palette) -> bool {
    title(ui, pal, "Translate lyrics");
    note(ui, pal, "Each line's translation appears under it. To translate, the lyrics are sent to MyMemory (free, about 5,000 letters a day) or, with your own key, to DeepL.");
    ui.add_space(10.0);
    let mut to = app.s.translate_to.clone();
    ui.horizontal_wrapped(|ui| {
        for (code, name) in std::iter::once(("", "Off")).chain(crate::translate::LANGUAGES) {
            if chip(ui, pal, name, to == code).clicked() {
                to = code.into();
            }
        }
    });
    if to != app.s.translate_to {
        app.s.translate_to = to;
        app.translation = None;
        app.dirty = true;
    }
    ui.add_space(12.0);
    ui.label(RichText::new("DeepL key (optional)").font(theme::semibold(14.0)).color(pal.text));
    ui.add_space(4.0);
    if ui.add(egui::TextEdit::singleline(&mut app.s.deepl_key).password(true).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 8.0)).hint_text("Better translations, 500,000 letters a month")).changed() {
        app.s.deepl_key.retain(|c| !c.is_whitespace());
        app.translation = None;
        app.dirty = true;
    }
    if link_label(ui, pal, &format!("{}  Get a free DeepL key", icon::ARROW_SQUARE_OUT), theme::semibold(12.5), pal.accent_mid()).clicked() {
        app.act(Action::OpenExternal("https://www.deepl.com/pro-api".into()));
    }
    choices(ui, pal, &["Done"]).is_none()
}

#[allow(clippy::too_many_arguments)]
fn card(app: &mut App, ui: &mut Ui, pal: &Palette, all: &[String], first: &mut usize, count: &mut usize, square: &mut bool, drawn: &mut Option<DrawnCard>) -> bool {
    title(ui, pal, "Lyric card");
    let Some(t) = app.player.item() else { return false };
    let ctx = ui.ctx().clone();
    *count = (*count).clamp(1, (all.len() - *first).clamp(1, 6));
    let want = crate::card::Card {
        lines: all[*first..(*first + *count).min(all.len())].to_vec(),
        title: t.name.clone(),
        artist: t.artist_line(),
        cover: t.image(640).map(str::to_owned),
        square: *square,
    };
    if drawn.as_ref().is_none_or(|d| d.card != want) {
        let (c, shield) = (want.clone(), app.shield.clone());
        let job = spawn(&ctx, move || {
            let cover = c.cover.as_ref().and_then(|u| crate::net::fetch_art(&shield, u).ok());
            Arc::new(crate::card::render(&c, cover.as_deref()))
        });
        // Keep showing the last picture until the new one is drawn.
        let shown = drawn.take().and_then(|d| d.shown).filter(|s| (s.resolution()[1] == s.resolution()[0]) == *square);
        *drawn = Some(DrawnCard { card: want, job, shown, stale: true });
    }
    let d = drawn.as_mut().unwrap();
    let ready = d.job.ready().cloned();
    if let Some(img) = &ready
        && d.stale
    {
        // Half size is plenty for the preview.
        let (w, h) = (img.resolution()[0] / 2, img.resolution()[1] / 2);
        let half = egui::ColorImage::new([w, h], {
            let (px, row) = (img.pixels(), img.resolution()[0]);
            let mid = |i: usize| theme::lerp_color(px[i], px[i + 1], 0.5);
            (0..w * h).map(|i| (i / w) * 2 * row + (i % w) * 2).map(|i| theme::lerp_color(mid(i), mid(i + row), 0.5)).collect()
        });
        d.shown = Some(ctx.load_texture("lyric-card", half, egui::TextureOptions::LINEAR));
        d.stale = false;
    }
    let h = (ctx.content_rect().height() - 330.0).clamp(200.0, 440.0);
    let size = if *square { Vec2::splat(h.min(ui.available_width())) } else { Vec2::new(h * 9.0 / 16.0, h) };
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        match &d.shown {
            Some(tex) => {
                egui::Image::new((tex.id(), size)).corner_radius(12).paint_at(ui, rect);
            }
            None => {
                ui.painter().rect_filled(rect, 12, pal.surface_hover);
                ui.put(rect, egui::Spinner::new());
            }
        }
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        for (v, name) in [(false, "Story"), (true, "Square")] {
            if chip(ui, pal, name, *square == v).clicked() {
                *square = v;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, pal, icon::PLUS, 15.0, false, "One more line").clicked() {
                *count += 1;
            }
            ui.label(RichText::new(if *count == 1 { "1 line".into() } else { format!("{count} lines") }).color(pal.text_dim));
            if icon_button(ui, pal, icon::MINUS, 15.0, false, "One line less").clicked() && *count > 1 {
                *count -= 1;
            }
            ui.add_space(10.0);
            if icon_button(ui, pal, icon::CARET_DOWN, 15.0, false, "Start one line later").clicked() && *first + 1 < all.len() {
                *first += 1;
            }
            if icon_button(ui, pal, icon::CARET_UP, 15.0, false, "Start one line earlier").clicked() && *first > 0 {
                *first -= 1;
            }
        });
    });
    match (choices(ui, pal, &["Save picture", "Copy picture", "Close"]), ready) {
        (Some(2), _) => false,
        (Some(_), None) => true, // still drawing
        (Some(0), Some(img)) => {
            match crate::card::save(&img, &d.card.title) {
                Ok(p) => app.toast(format!("Saved to {}", p.display()), ToastKind::Success),
                Err(e) => app.toast(e, ToastKind::Error),
            }
            true
        }
        (Some(_), Some(img)) => {
            ctx.copy_image((*img).clone());
            app.toast("Picture copied", ToastKind::Success);
            true
        }
        (None, _) => true,
    }
}

fn theme_editor(app: &mut App, ui: &mut Ui, pal: &Palette, index: usize, before: &Option<CustomTheme>, back_to: &Option<usize>, code: &mut String) -> bool {
    let Some(t) = app.s.custom_themes.get_mut(index) else { return false };
    let was = t.clone();
    title(ui, pal, if before.is_some() { "Edit theme" } else { "New theme" });
    note(ui, pal, "The whole app changes as you pick. Colours too bright for the background, or too dark to read, are adjusted.");
    ui.add_space(10.0);
    ui.add(egui::TextEdit::singleline(&mut t.name).char_limit(24).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 8.0)).hint_text("Name"));
    ui.add_space(10.0);
    for (name, hint, c) in [
        ("Background", "Behind everything", &mut t.background),
        ("Cards", "Panels, menus and boxes", &mut t.cards),
        ("Text", "", &mut t.text),
        ("Accent", "Buttons, sliders and highlights", &mut t.accent),
        ("Second accent", "Buttons blend into this", &mut t.accent2),
    ] {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = Vec2::new(54.0, 26.0);
            let r = ui.color_edit_button_srgb(c);
            // An outline, so a dark colour's button can still be seen.
            ui.painter().rect_stroke(r.rect, 6, egui::Stroke::new(1.0, with_alpha(pal.text, 0.35)), egui::StrokeKind::Outside);
            ui.label(RichText::new(name).font(theme::semibold(14.0)).color(pal.text));
            ui.label(RichText::new(hint).size(12.5).color(pal.text_faint));
        });
        ui.add_space(4.0);
    }
    ui.add_space(8.0);
    let mut pasted = None;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(code).desired_width((ui.available_width() - 130.0).max(120.0)).margin(Vec2::new(10.0, 8.0)).hint_text("Paste a friend's theme code"));
        if r.changed() {
            pasted = CustomTheme::from_code(code);
        }
        if pill(ui, pal, "Copy code", false).clicked() {
            app.actions.push(Action::CopyText(t.code(), "Theme code copied".into()));
        }
    });
    if !code.trim().is_empty() && pasted.is_none() && CustomTheme::from_code(code).is_none() {
        ui.label(RichText::new("That isn't a Rustify theme code.").size(12.5).color(pal.danger));
    }
    if let Some(p) = pasted {
        *t = p;
        code.clear();
    }
    if *t != was {
        app.dirty = true;
    }
    match choices(ui, pal, &["Done", if before.is_some() { "Undo changes" } else { "Cancel" }]) {
        Some(0) => false,
        Some(_) => {
            match before {
                Some(b) => app.s.custom_themes[index] = b.clone(),
                None => {
                    app.s.custom_themes.remove(index);
                    app.s.custom_theme = *back_to;
                }
            }
            app.dirty = true;
            before.is_some()
        }
        None => true,
    }
}

/// The user's own themes, as tiles, with one to add another. In Settings, under the built-in ones.
pub fn theme_tiles(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.add_space(12.0);
    ui.label(RichText::new("Your themes").font(theme::semibold(14.0)).color(pal.text));
    ui.add_space(6.0);
    let n = app.s.custom_themes.len();
    let mut delete = None;
    grid(ui, n + 1, 150.0, |ui, i, w| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::click());
        let hover = anim(ui, resp.id.with("h"), resp.hovered());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let edge = |on: bool| if on { egui::Stroke::new(2.0, pal.accent_mid()) } else { egui::Stroke::new(1.0, theme::lerp_color(pal.border, pal.text_dim, hover)) };
        let Some(t) = app.s.custom_themes.get(i).cloned() else {
            let p = ui.painter();
            p.rect_filled(rect, 10, with_alpha(pal.text, 0.03 + 0.04 * hover));
            p.rect_stroke(rect, 10, edge(false), egui::StrokeKind::Inside);
            p.text(rect.center() - Vec2::new(0.0, 10.0), egui::Align2::CENTER_CENTER, icon::PLUS, theme::regular(22.0), pal.text_dim);
            p.text(rect.center() + Vec2::new(0.0, 16.0), egui::Align2::CENTER_CENTER, "New theme", theme::semibold(12.5), pal.text_dim);
            if resp.clicked() {
                // Start from what's on screen now, so there's something good to change.
                let b = Palette::of(&app.s);
                let c = |c: Color32| [c.r(), c.g(), c.b()];
                let back_to = app.s.custom_theme;
                app.s.custom_themes.push(CustomTheme { name: format!("My theme {}", n + 1), background: c(b.bg), cards: c(b.surface), text: c(b.text), accent: c(b.accent), accent2: c(b.accent2) });
                app.s.custom_theme = Some(n);
                app.modal = Some(Modal::Theme { index: n, before: None, back_to, code: String::new() });
                app.dirty = true;
            }
            return;
        };
        let tp = Palette::custom(&t);
        let on = app.s.custom_theme == Some(i);
        super::settings::theme_tile(ui, rect, &tp, &t.name, if on { "Click to edit" } else { "Yours" });
        ui.painter().rect_stroke(rect, 10, edge(on), egui::StrokeKind::Inside);
        let edit = |app: &mut App| app.modal = Some(Modal::Theme { index: i, before: Some(t.clone()), back_to: None, code: String::new() });
        if resp.clicked() {
            if on {
                edit(app);
            } else {
                app.s.custom_theme = Some(i);
                app.dirty = true;
            }
        }
        resp.context_menu(|ui| {
            if menu_item(ui, icon::PENCIL_SIMPLE, "Edit").clicked() {
                app.s.custom_theme = Some(i);
                app.dirty = true;
                edit(app);
                ui.close();
            }
            if menu_item(ui, icon::COPY, "Copy code").clicked() {
                app.act(Action::CopyText(t.code(), "Theme code copied".into()));
                ui.close();
            }
            if menu_item(ui, icon::TRASH, "Delete").clicked() {
                delete = Some(i);
                ui.close();
            }
        });
    });
    if let Some(i) = delete {
        app.s.custom_themes.remove(i);
        app.s.custom_theme = app.s.custom_theme.filter(|c| *c != i).map(|c| if c > i { c - 1 } else { c });
        app.dirty = true;
    }
}
