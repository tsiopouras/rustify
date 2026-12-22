//! The Marketplace page, its dialogs, and the cats.

use super::widgets::*;
use crate::api::Track;
use crate::app::*;
use crate::config::CustomTheme;
use crate::data::spawn;
use crate::market::{self, Bookmark, Ext, Item, ThemeSet};
use crate::theme::{self, with_alpha, Palette};
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, Id, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use egui_phosphor::regular as icon;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn note(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).color(pal.text_dim)).wrap());
}

fn title(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.label(RichText::new(t).font(theme::bold(22.0)).color(pal.text));
    ui.add_space(8.0);
}

fn heading(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(t).font(theme::bold(14.0)).color(pal.text));
    ui.add_space(4.0);
}

pub fn page(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(theme::lerp_color(pal.bg, pal.accent, 0.35));
    super::settings::page_title(ui, &pal, "Marketplace", "The most popular Spicetify extensions, themes and looks, made for Rustify.");
    ui.horizontal(|ui| {
        for (i, l) in ["Extensions", "Themes", "Looks"].into_iter().enumerate() {
            if chip(ui, &pal, l, app.market.tab == i).clicked() {
                app.market.tab = i;
            }
        }
    });
    ui.add_space(12.0);
    match app.market.tab {
        1 => themes(app, ui),
        2 => {
            items(app, ui, &market::LOOKS);
            ui.add_space(6.0);
            note(ui, &pal, "The cats and the spinning record keep the screen moving while music plays, so they use a little more power.");
        }
        _ => {
            items(app, ui, &market::EXTENSIONS);
            set_up(app, ui);
            section_title(ui, &pal, "Already built in", None);
            note(ui, &pal, "Popular Spicetify extensions you don't need here, because Rustify already does it.");
            ui.add_space(8.0);
            grid(ui, market::BUILT_IN.len(), 280.0, |ui, i, w| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 66.0), Sense::hover());
                ui.painter().rect_filled(rect, 10, with_alpha(pal.surface, 0.6));
                ui.painter().text(rect.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, icon::CHECK_CIRCLE, theme::regular(20.0), pal.success);
                let (name, what) = market::BUILT_IN[i];
                let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(rect.min + Vec2::new(46.0, 10.0), rect.max - Vec2::splat(8.0))).layout(Layout::top_down(Align::Min)));
                c.spacing_mut().item_spacing.y = 2.0;
                c.add(egui::Label::new(RichText::new(name).font(theme::semibold(13.5)).color(pal.text)).truncate());
                c.add(egui::Label::new(RichText::new(what).size(12.0).color(pal.text_dim)).wrap());
            });
        }
    }
    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Rustify isn't part of Spicetify. Extensions and looks are Rustify's own code; theme colours belong to their makers.").size(12.0).color(pal.text_faint));
        if link_label(ui, &pal, "Licences", theme::medium(12.0), pal.text_dim).clicked() {
            app.act(Action::OpenModal(|| Modal::Notices));
        }
    });
}

/// Does it make sense on this screen?
fn fits(app: &App, e: Ext) -> bool {
    !(app.phone && matches!(e, Ext::Clock | Ext::NumberKeys | Ext::Floating | Ext::Declutter))
}

fn glyph(e: Ext) -> &'static str {
    match e {
        Ext::Cuts => icon::SCISSORS,
        Ext::Trash => icon::TRASH,
        Ext::NoExplicit => icon::PROHIBIT,
        Ext::NoVersions => icon::FUNNEL,
        Ext::Loop => icon::REPEAT_ONCE,
        Ext::Bookmarks => icon::BOOKMARK_SIMPLE,
        Ext::Wiki => icon::BOOK_OPEN_TEXT,
        Ext::Notes => icon::NOTE_PENCIL,
        Ext::NumberKeys => icon::KEYBOARD,
        Ext::QueueTime => icon::HOURGLASS,
        Ext::Clock => icon::CLOCK,
        Ext::Phrase => icon::TEXT_AA,
        Ext::SkipAfter => icon::TIMER,
        Ext::DancingCat | Ext::ChasingCat => icon::CAT,
        Ext::CatBar => icon::RAINBOW,
        Ext::Spin => icon::VINYL_RECORD,
        Ext::Floating => icon::PILL,
        Ext::ThickBars => icon::SLIDERS_HORIZONTAL,
        Ext::DarkLyrics => icon::MOON,
        Ext::QuietHome => icon::HOUSE,
        Ext::HideName => icon::EYE_SLASH,
        Ext::Declutter => icon::BROOM,
    }
}

fn items(app: &mut App, ui: &mut Ui, list: &[Item]) {
    let pal = app.pal;
    let list: Vec<&Item> = list.iter().filter(|i| fits(app, i.ext)).collect();
    grid(ui, list.len(), 300.0, |ui, i, w| {
        let it = list[i];
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 116.0), Sense::hover());
        let mut on = app.s.market.has(it.ext);
        let hover = anim(ui, resp.id.with("h"), resp.hovered());
        let p = ui.painter();
        p.rect_filled(rect, 12, theme::lerp_color(pal.surface, pal.surface_hover, hover));
        if on {
            p.rect_stroke(rect, 12, Stroke::new(1.5, with_alpha(pal.accent_mid(), 0.7)), StrokeKind::Inside);
        }
        let tile = Rect::from_min_size(rect.min + Vec2::splat(14.0), Vec2::splat(38.0));
        p.rect_filled(tile, 10, with_alpha(pal.accent_mid(), 0.16));
        p.text(tile.center(), Align2::CENTER_CENTER, glyph(it.ext), theme::regular(21.0), pal.accent_mid());
        let right = Rect::from_min_max(Pos2::new(rect.right() - 90.0, tile.top()), Pos2::new(rect.right() - 14.0, tile.bottom()));
        let mut head = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(tile.right() + 10.0, tile.top() + 2.0), Pos2::new(right.left() - 4.0, tile.bottom() + 4.0))).layout(Layout::top_down(Align::Min)));
        head.spacing_mut().item_spacing.y = 1.0;
        head.add(egui::Label::new(RichText::new(it.name).font(theme::bold(15.0)).color(pal.text)).truncate());
        head.add(egui::Label::new(RichText::new(format!("Like {}", it.from)).size(11.5).color(pal.text_faint)).truncate());
        let mut body = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(tile.left(), tile.bottom() + 10.0), rect.max - Vec2::new(14.0, 8.0))).layout(Layout::top_down(Align::Min)));
        body.add(egui::Label::new(RichText::new(it.what).size(12.5).color(pal.text_dim)).wrap());
        let mut sw = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
        if it.ext == Ext::Phrase {
            if pill(&mut sw, &pal, "Open", false).clicked() {
                app.act(Action::OpenModal(|| Modal::Phrase { text: String::new(), job: None }));
            }
        } else if switch(&mut sw, &pal, &mut on) {
            app.s.market.set(it.ext, !app.s.market.has(it.ext));
            app.market_changed();
        }
    });
}

/// Choices of the extensions that are on.
fn set_up(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let mut changed = false;
    let m = &mut app.s.market;
    if m.has(Ext::NoVersions) {
        super::settings::section(ui, &pal, icon::FUNNEL, "Skip versions", |ui| {
            note(ui, &pal, "Songs you pick yourself always play.");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (n, _) in market::VERSIONS {
                    let on = m.versions.contains(n);
                    if chip(ui, &pal, n, on).clicked() {
                        if on {
                            m.versions.remove(n);
                        } else {
                            m.versions.insert(n.into());
                        }
                        changed = true;
                    }
                }
            });
        });
    }
    if m.has(Ext::SkipAfter) {
        super::settings::section(ui, &pal, icon::TIMER, "Taster", |ui| {
            note(ui, &pal, "How much of each song to play:");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for s in [15, 30, 45, 60, 90, 120] {
                    if chip(ui, &pal, &format!("{s} seconds"), m.skip_after_s == s).clicked() {
                        m.skip_after_s = s;
                        changed = true;
                    }
                }
            });
        });
    }
    if m.has(Ext::Trash) {
        super::settings::section(ui, &pal, icon::TRASH, "Trash bin", |ui| {
            if m.trash.is_empty() {
                note(ui, &pal, "Nothing here yet. Right-click a song (hold it on a phone), then Never play this song.");
            }
            let mut back = None;
            for (i, b) in m.trash.iter().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        if pill(ui, &pal, "Put back", false).clicked() {
                            back = Some(i);
                        }
                        let t = if b.whole_artist { format!("Everything by {}", b.artist) } else { format!("{}, {}", b.title, b.artist) };
                        ui.add(egui::Label::new(RichText::new(t).color(pal.text)).truncate());
                    });
                });
                ui.add_space(4.0);
            }
            if let Some(i) = back {
                m.trash.remove(i);
                changed = true;
            }
        });
    }
    if app.s.market.has(Ext::Bookmarks) {
        super::settings::section(ui, &pal, icon::BOOKMARK_SIMPLE, "Bookmarks", |ui| {
            if app.s.market.bookmarks.is_empty() {
                note(ui, &pal, "Nothing here yet. While a song plays, open Song tools (the puzzle piece) and press Save this moment.");
            }
            let all: Vec<usize> = (0..app.s.market.bookmarks.len()).collect();
            bookmarks(app, ui, &all, true);
        });
    }
    if changed {
        app.market_changed();
    }
}

fn bookmarks(app: &mut App, ui: &mut Ui, which: &[usize], names: bool) {
    let pal = app.pal;
    let mut remove = None;
    for &i in which {
        let b = app.s.market.bookmarks[i].clone();
        ui.push_id(("bookmark", i), |ui| {
            ui.horizontal(|ui| {
                if pill(ui, &pal, &format!("{}  {}", icon::PLAY, crate::player::fmt_ms(b.ms)), false).clicked() {
                    app.open_bookmark(&b);
                }
                if icon_button(ui, &pal, icon::TRASH, 14.0, false, "Delete bookmark").clicked() {
                    remove = Some(i);
                }
                if names {
                    ui.add(egui::Label::new(RichText::new(format!("{}, {}", b.title, b.artist)).color(pal.text)).truncate());
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(i) = remove {
        app.s.market.bookmarks.remove(i);
        app.dirty = true;
    }
}

// ---------------------------------------------------------------------------------------------
// Themes

fn themes(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    if app.market.adding.as_ref().is_some_and(|p| p.ready().is_some())
        && let Some(Ok(r)) = app.market.adding.take().map(|p| p.try_take())
    {
        match r {
            Ok(set) => {
                app.toast(format!("Added {} from GitHub", set.name), ToastKind::Success);
                add_set(app, set);
            }
            Err(e) => app.toast(e, ToastKind::Error),
        }
    }
    // Added ones first, then a taste of each, then every set.
    let sets: Vec<ThemeSet> = app.market.added.iter().chain(market::themes()).cloned().collect();
    let popular = app.market.added.len();
    ui.horizontal_wrapped(|ui| {
        for i in 0..=sets.len() {
            let name = match i {
                i if i == popular => "Popular",
                i if i < popular => &sets[i].name,
                i => &sets[i - 1].name,
            };
            if chip(ui, &pal, name, app.market.set == i).clicked() {
                app.market.set = i;
            }
        }
    });
    ui.add_space(10.0);
    let at = app.market.set.min(sets.len());
    let looks: Vec<CustomTheme> = if at == popular {
        market::themes().iter().flat_map(|s| s.looks.iter().take(2)).cloned().collect()
    } else {
        let s = &sets[if at < popular { at } else { at - 1 }];
        ui.horizontal_wrapped(|ui| {
            let stars = if s.stars > 0 { format!(", {} stars", s.stars) } else { String::new() };
            ui.label(RichText::new(format!("{} on GitHub{stars}", s.repo)).color(pal.text_dim));
            if link_label(ui, &pal, "Open", theme::medium(13.0), pal.text).clicked() {
                app.act(Action::OpenExternal(format!("https://github.com/{}", s.repo)));
            }
        });
        ui.add_space(6.0);
        s.looks.clone()
    };
    let current = app.s.custom_theme.and_then(|i| app.s.custom_themes.get(i)).cloned();
    grid(ui, looks.len(), 170.0, |ui, i, w| {
        let t = &looks[i];
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let hover = anim(ui, resp.id.with("h"), resp.hovered());
        let (set, scheme) = t.name.split_once(" · ").unwrap_or(("Click to use", &t.name));
        let on = current.as_ref() == Some(t);
        super::settings::theme_tile(ui, rect, &Palette::custom(t), scheme, if on { "On" } else { set });
        let edge = if on { Stroke::new(2.0, pal.accent_mid()) } else { Stroke::new(1.0, theme::lerp_color(pal.border, pal.text_dim, hover)) };
        ui.painter().rect_stroke(rect, 10, edge, StrokeKind::Inside);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            use_theme(app, t, &sets);
        }
    });
    ui.add_space(4.0);
    note(ui, &pal, "The theme you use is saved in Settings, Appearance, under Your themes, where you can edit it or go back.");
    if app.s.custom_theme.is_some() {
        ui.add_space(6.0);
        if pill(ui, &pal, "Back to Rustify's own look", false).clicked() {
            app.s.custom_theme = None;
            app.dirty = true;
        }
    }

    section_title(ui, &pal, "More from Spicetify", None);
    note(ui, &pal, "Paste the GitHub link of any Spicetify theme. Rustify takes its colours; layouts and scripts only work inside Spotify's own app.");
    ui.add_space(8.0);
    let busy = app.market.adding.is_some();
    let mut add = None;
    let mut show = None;
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 90.0).min(460.0);
        let r = ui.allocate_ui(Vec2::new(w, 36.0), |ui| text_field(ui, &pal, &mut app.market.link, "https://github.com/…", false)).inner;
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if busy {
            ui.spinner();
        } else if pill(ui, &pal, "Add", true).clicked() || enter {
            add = Some(app.market.link.clone());
        }
    });
    ui.add_space(10.0);
    match app.market.found.as_ref().map(|p| p.ready().cloned()) {
        None => {
            if pill(ui, &pal, &format!("{}  Browse themes on GitHub", icon::GITHUB_LOGO), false).clicked() {
                let shield = app.shield.clone();
                app.market.found = Some(spawn(ui.ctx(), move || market::browse(&shield)));
            }
        }
        Some(None) => {
            note(ui, &pal, "Checking the most popular themes…");
            skeleton_rows(ui, &pal, 4, 52.0);
        }
        Some(Some(Err(e))) => {
            if error_state(ui, &pal, &e) {
                app.market.found = None;
            }
        }
        Some(Some(Ok(list))) => {
            for f in &list {
                ui.push_id(&f.repo, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        return;
                    }
                    ui.painter().rect_filled(rect, 10, with_alpha(pal.surface, 0.7));
                    // Its colours, as dots.
                    for (k, t) in f.looks.iter().take(4).enumerate() {
                        let c = rect.left_center() + Vec2::new(24.0 + k as f32 * 15.0, 0.0);
                        let tp = Palette::custom(t);
                        ui.painter().circle(c, 9.0, tp.bg, Stroke::new(2.5, tp.accent));
                    }
                    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(rect.min + Vec2::new(92.0, 8.0), rect.max - Vec2::new(150.0, 4.0))).layout(Layout::top_down(Align::Min)));
                    c.spacing_mut().item_spacing.y = 1.0;
                    c.add(egui::Label::new(RichText::new(&f.name).font(theme::semibold(13.5)).color(pal.text)).truncate());
                    c.add(egui::Label::new(RichText::new(format!("{}, {} look{}", f.repo, f.looks.len(), if f.looks.len() == 1 { "" } else { "s" })).size(12.0).color(pal.text_dim)).truncate());
                    let mut r = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(Vec2::new(12.0, 8.0))).layout(Layout::right_to_left(Align::Center)));
                    if pill(&mut r, &pal, "Show", false).clicked() {
                        show = Some(f.clone());
                    }
                    r.label(RichText::new(format!("{} {}", icon::STAR, f.stars)).size(12.5).color(pal.text_faint));
                });
                ui.add_space(2.0);
            }
        }
    }
    if let Some(set) = show {
        add_set(app, set);
    }
    if let Some(link) = add.filter(|_| !busy) {
        match market::repo_of(&link) {
            Some(repo) => {
                let shield = app.shield.clone();
                app.market.adding = Some(spawn(ui.ctx(), move || market::fetch_theme(&shield, &repo)));
                app.market.link.clear();
            }
            None => app.toast("That isn't a GitHub link. It looks like github.com/name/theme.", ToastKind::Error),
        }
    }
}

fn add_set(app: &mut App, set: ThemeSet) {
    app.market.added.retain(|s| s.repo != set.repo);
    app.market.added.insert(0, set);
    app.market.set = 0;
    app.scroll_to_top = true;
}

/// Trying several themes keeps one of them, not all.
fn use_theme(app: &mut App, t: &CustomTheme, sets: &[ThemeSet]) {
    let s = &mut app.s;
    let known = s.custom_themes.iter().position(|c| c == t);
    let trying = s.custom_theme.filter(|i| s.custom_themes.get(*i).is_some_and(|c| sets.iter().any(|set| set.looks.contains(c))));
    s.custom_theme = Some(match (known, trying) {
        (Some(i), _) => i,
        (None, Some(i)) => {
            s.custom_themes[i] = t.clone();
            i
        }
        (None, None) => {
            s.custom_themes.push(t.clone());
            s.custom_themes.len() - 1
        }
    });
    app.dirty = true;
}

// ---------------------------------------------------------------------------------------------
// Dialogs

pub fn open_tools(app: &mut App) {
    let Some(t) = app.player.item() else { return };
    let uri = t.uri.clone();
    let note = app.s.market.notes.get(&uri).cloned().unwrap_or_default();
    app.modal = Some(Modal::SongTools { uri, note });
}

/// Draws the dialog if it's one of these; false closes it.
pub fn body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> Option<bool> {
    let pal = app.pal;
    Some(match modal {
        Modal::SongTools { uri, note } => {
            let screen = ui.ctx().content_rect().height();
            // A phone or a small window: the dialog scrolls.
            if screen < 780.0 {
                let h = (screen - 110.0).max(200.0);
                egui::ScrollArea::vertical().max_height(h).min_scrolled_height(h).show(ui, |ui| song_tools(app, ui, &pal, uri, note)).inner
            } else {
                song_tools(app, ui, &pal, uri, note)
            }
        }
        Modal::Phrase { text, job } => phrase(app, ui, &pal, text, job),
        Modal::Notices => {
            title(ui, &pal, "Licences");
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(include_str!("../../THIRD_PARTY.md")).size(12.0).color(pal.text_dim)).wrap().selectable(true));
            });
            ui.add_space(12.0);
            !pill(ui, &pal, "Close", true).clicked()
        }
        _ => return None,
    })
}

fn song_tools(app: &mut App, ui: &mut Ui, pal: &Palette, uri: &mut String, text: &mut String) -> bool {
    let Some(t) = app.player.item().cloned() else { return false };
    if *uri != t.uri {
        // The next song started: its own note.
        *uri = t.uri.clone();
        *text = app.s.market.notes.get(uri).cloned().unwrap_or_default();
    }
    title(ui, pal, "Song tools");
    note(ui, pal, &format!("{}, {}", t.name, t.artist_line()));
    let (pos, dur) = (app.player.progress_ms(), app.player.duration_ms());
    let fmt = crate::player::fmt_ms;
    if app.s.market.has(Ext::Loop) {
        heading(ui, pal, "Loop a part");
        let (a, b) = (app.market.loop_a, app.market.loop_b);
        ui.horizontal_wrapped(|ui| {
            if pill(ui, pal, &a.map_or("Start here".into(), |a| format!("Start {}", fmt(a))), false).clicked() {
                app.market.loop_a = Some(pos);
                app.market.loop_b = None;
            }
            // (Shorter than two seconds is a slip of the finger.)
            let ok = a.is_some_and(|a| pos > a + 2000);
            ui.add_enabled_ui(ok, |ui| {
                if pill(ui, pal, &b.map_or("End here".into(), |b| format!("End {}", fmt(b))), a.is_some() && b.is_none()).clicked() {
                    app.market.loop_b = Some(pos.min(dur));
                }
            });
            if a.is_some() && pill(ui, pal, "Stop looping", false).clicked() {
                (app.market.loop_a, app.market.loop_b) = (None, None);
            }
        });
        note(ui, pal, match (a, b) {
            (Some(_), Some(_)) => "This part repeats until you stop it or the song changes.",
            (Some(_), None) => "Now let it play to the end of the part, then press End here.",
            _ => "Press Start here where the part begins.",
        });
    }
    if app.s.market.has(Ext::Bookmarks) {
        heading(ui, pal, "Bookmarks");
        if pill(ui, pal, &format!("{}  Save this moment ({})", icon::BOOKMARK_SIMPLE, fmt(pos)), false).clicked() {
            app.s.market.bookmarks.insert(0, Bookmark {
                uri: t.uri.clone(),
                title: t.name.clone(),
                artist: t.artist_line(),
                ms: pos,
                song: app.free_tracks.get(&t.uri).cloned(),
            });
            app.dirty = true;
        }
        ui.add_space(6.0);
        let here: Vec<usize> = app.s.market.bookmarks.iter().enumerate().filter(|(_, b)| b.uri == t.uri).map(|(i, _)| i).collect();
        egui::ScrollArea::vertical().id_salt("marks").max_height(150.0).show(ui, |ui| bookmarks(app, ui, &here, false));
    }
    if app.s.market.has(Ext::Notes) {
        heading(ui, pal, "Note");
        if text_field(ui, pal, text, "Write something about this song…", true).changed() {
            text.truncate(text.char_indices().nth(2000).map_or(text.len(), |(i, _)| i));
            if text.trim().is_empty() {
                app.s.market.notes.remove(uri);
            } else {
                app.s.market.notes.insert(uri.clone(), text.clone());
            }
            app.dirty = true;
        }
    }
    if app.s.market.has(Ext::Wiki) {
        ui.add_space(14.0);
        about_artist(app, ui, &t);
    }
    if app.s.market.has(Ext::Trash) {
        heading(ui, pal, "Trash bin");
        ui.horizontal_wrapped(|ui| {
            if pill(ui, pal, "Never play this song", false).clicked() {
                app.trash(&t, false);
            }
            if pill(ui, pal, "Never play this artist", false).clicked() {
                app.trash(&t, true);
            }
        });
    }
    ui.add_space(16.0);
    let mut keep = true;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| keep = !pill(ui, pal, "Done", true).clicked());
    keep
}

pub fn about_artist(app: &mut App, ui: &mut Ui, t: &Track) {
    let pal = app.pal;
    let artist = t.artists.first().map(|a| a.name.clone()).unwrap_or_default();
    ui.label(RichText::new("About the artist").font(theme::bold(15.0)).color(pal.text));
    ui.add_space(6.0);
    if app.market.wiki.as_ref().is_none_or(|(a, _)| *a != artist) {
        let (shield, a) = (app.shield.clone(), artist.clone());
        app.market.wiki = Some((artist.clone(), spawn(ui.ctx(), move || market::wiki(&shield, &a))));
    }
    match app.market.wiki.as_ref().and_then(|(_, p)| p.ready()).cloned() {
        None => skeleton_rows(ui, &pal, 2, 18.0),
        Some(Ok(Some(w))) => {
            let short: String = w.text.chars().take(520).collect();
            note(ui, &pal, &if short.len() < w.text.len() { format!("{}…", short.trim_end()) } else { short });
            ui.add_space(4.0);
            if !w.url.is_empty() && link_label(ui, &pal, "Read more on Wikipedia", theme::medium(12.5), pal.text).on_hover_text(&w.title).clicked() {
                app.act(Action::OpenExternal(w.url));
            }
        }
        Some(Ok(None)) => note(ui, &pal, &format!("Wikipedia has no page for {artist}.")),
        Some(Err(e)) => note(ui, &pal, &e),
    }
}

fn phrase(app: &mut App, ui: &mut Ui, pal: &Palette, text: &mut String, job: &mut Option<PhraseJob>) -> bool {
    title(ui, pal, "Phrase to playlist");
    note(ui, pal, "Type a sentence. Rustify looks for songs whose titles spell it out, in order. Up to 15 words.");
    ui.add_space(8.0);
    let running = job.as_ref().is_some_and(|j| j.job.ready().is_none());
    let r = ui.add_enabled_ui(!running, |ui| text_field(ui, pal, text, "hello I miss you", false)).inner;
    if job.is_none() && text.is_empty() {
        r.request_focus();
    }
    ui.add_space(8.0);
    if let Some(j) = job {
        match j.job.ready() {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Looking for songs… word {} of {}", (j.done.load(Ordering::Relaxed) + 1).min(j.words), j.words)).color(pal.text_dim));
                });
            }
            Some(Err(e)) => note(ui, pal, e),
            Some(Ok((songs, missing))) => {
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (t, _) in songs {
                        ui.add(egui::Label::new(RichText::new(format!("{}  ·  {}", t.name, t.artist_line())).color(pal.text)).truncate());
                    }
                });
                if songs.is_empty() {
                    note(ui, pal, "No song titles match. Try simpler, more common words.");
                } else if !missing.is_empty() {
                    note(ui, pal, &format!("No song found for: {}", missing.join(", ")));
                }
            }
        }
    }
    let found = job.as_ref().and_then(|j| j.job.ready()).and_then(|r| r.as_ref().ok()).filter(|(s, _)| !s.is_empty());
    let mut keep = true;
    let mut go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !running;
    let mut make = false;
    ui.add_space(14.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if found.is_some() {
            make = pill(ui, pal, "Create playlist", true).clicked();
            ui.add_space(4.0);
            go |= pill(ui, pal, "Try again", false).clicked();
        } else {
            ui.add_enabled_ui(!running && !text.trim().is_empty(), |ui| go |= pill(ui, pal, "Find songs", true).clicked());
        }
        ui.add_space(4.0);
        keep = !pill(ui, pal, "Close", false).clicked();
    });
    if make && let Some((songs, _)) = found {
        let free: Vec<_> = songs.iter().filter_map(|(_, f)| f.clone()).collect();
        app.register_free(&free);
        app.modal = Some(Modal::CreatePlaylist { name: text.trim().chars().take(80).collect(), description: String::new(), public: false, add: songs.iter().map(|(t, _)| t.uri.clone()).collect(), busy: None });
        return false;
    }
    if go && !text.trim().is_empty() {
        let done = Arc::new(AtomicUsize::new(0));
        let words = text.split_whitespace().count().clamp(1, 15);
        let (t, d, shield) = (text.clone(), done.clone(), app.shield.clone());
        let sp = app.sp.clone().filter(|_| !app.free_mode());
        let said = move |i: usize, _: usize| d.store(i, Ordering::Relaxed);
        *job = Some(PhraseJob {
            done,
            words,
            job: spawn(ui.ctx(), move || {
                let find = |q: &str| -> Result<Vec<(String, (Track, Option<crate::free::FreeTrack>))>, String> {
                    match &sp {
                        Some(sp) => {
                            let r = sp.search(&format!("track:\"{q}\""), "track").map_err(|e| e.to_string())?;
                            Ok(r.tracks.map(|p| p.items).unwrap_or_default().into_iter().map(|t| (t.name.clone(), (t, None))).collect())
                        }
                        None => Ok(crate::free::search(&shield, q)?.into_iter().filter(|f| !f.preview).map(|f| (f.title.clone(), (f.to_track(), Some(f)))).collect()),
                    }
                };
                market::phrase(&t, find, said)
            }),
        });
    }
    keep
}

// ---------------------------------------------------------------------------------------------
// The cats (Rustify's own drawings)

const RAINBOW: [Color32; 6] = [
    Color32::from_rgb(255, 84, 84), Color32::from_rgb(255, 166, 66), Color32::from_rgb(255, 226, 92),
    Color32::from_rgb(98, 214, 116), Color32::from_rgb(84, 160, 255), Color32::from_rgb(166, 112, 255),
];

/// The progress bar: a wavy rainbow up to `x`, and the cat that made it.
pub fn rainbow_cat(ui: &Ui, track: Rect, x: f32) {
    let p = ui.painter();
    let t = ui.input(|i| i.time) as f32;
    let h = track.height() / 6.0;
    let seg = 7.0;
    let n = ((x - track.left()) / seg).max(0.0) as usize;
    for (k, c) in RAINBOW.into_iter().enumerate() {
        let mut line: Vec<Pos2> = (0..=n).map(|i| Pos2::new(track.left() + i as f32 * seg, track.top() + (k as f32 + 0.5) * h + (i as f32 * 0.9 + t * 1.2).sin() * 0.9)).collect();
        line.push(Pos2::new(x.max(track.left()), track.top() + (k as f32 + 0.5) * h));
        p.line(line, Stroke::new(h + 0.4, c));
    }
    cat_head(p, Pos2::new(x, track.center().y + (t * 1.6).sin() * 0.6), 8.5, false, Color32::from_rgb(250, 190, 120));
}

/// A cat's face: ears, eyes (closed when it's happy or asleep), nose and whiskers.
fn cat_head(p: &egui::Painter, c: Pos2, r: f32, closed: bool, fur: Color32) {
    let dark = Color32::from_rgb(44, 34, 40);
    let edge = Stroke::new((r * 0.12).max(0.8), dark);
    for s in [-1.0, 1.0] {
        let ear = |k: f32| vec![c + Vec2::new(s * r * 0.92, -r * 0.35) * k, c + Vec2::new(s * r * 0.88, -r * 1.3) * k, c + Vec2::new(s * r * 0.2, -r * 0.88) * k];
        p.add(egui::Shape::convex_polygon(ear(1.0), fur, edge));
        p.add(egui::Shape::convex_polygon(ear(0.86), Color32::from_rgb(255, 160, 170), Stroke::NONE));
    }
    p.circle(c, r, fur, edge);
    for s in [-1.0, 1.0] {
        let e = c + Vec2::new(s * r * 0.4, -r * 0.08);
        if closed {
            let q = r * 0.2;
            p.line(vec![e + Vec2::new(-q, q * 0.4), e + Vec2::new(0.0, -q * 0.6), e + Vec2::new(q, q * 0.4)], Stroke::new((r * 0.12).max(0.8), dark));
        } else {
            p.circle_filled(e, r * 0.16, dark);
            p.circle_filled(e + Vec2::new(r * 0.05, -r * 0.06), r * 0.05, Color32::WHITE);
        }
        p.circle_filled(c + Vec2::new(s * r * 0.62, r * 0.28), r * 0.14, Color32::from_rgba_unmultiplied(255, 120, 130, 110));
        for d in [-0.1, 0.14] {
            p.line_segment([c + Vec2::new(s * r * 0.7, r * (0.22 + d * 0.5)), c + Vec2::new(s * r * 1.25, r * (0.2 + d))], Stroke::new((r * 0.05).max(0.5), dark));
        }
    }
    p.circle_filled(c + Vec2::new(0.0, r * 0.22), r * 0.09, Color32::from_rgb(230, 100, 115));
    p.line(vec![c + Vec2::new(-r * 0.18, r * 0.42), c + Vec2::new(0.0, r * 0.34), c + Vec2::new(r * 0.18, r * 0.42)], Stroke::new((r * 0.08).max(0.6), dark));
}

fn limb(p: &egui::Painter, a: Pos2, b: Pos2, w: f32, fur: Color32) {
    let dark = Color32::from_rgb(44, 34, 40);
    p.line_segment([a, b], Stroke::new(w + 1.6, dark));
    p.circle_filled(b, w * 0.5 + 0.8, dark);
    p.line_segment([a, b], Stroke::new(w, fur));
    p.circle_filled(b, w * 0.5, fur);
}

/// Everything that lives on top of the app; also turns the record.
pub fn pets(app: &mut App, ui: &Ui) {
    let focused = ui.input(|i| i.viewport().focused.unwrap_or(true));
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let playing = app.player.is_playing();
    if playing && focused && app.s.animations {
        app.market.turn = (app.market.turn + dt * 0.7) % std::f32::consts::TAU;
    }
    let perch = app.market.perch.take();
    if app.s.market.has(Ext::DancingCat)
        && app.overlay == Overlay::None
        && app.player.item().is_some()
        && let Some(bar) = perch
    {
        dancing_cat(app, ui, bar, playing && focused, dt);
    }
    if app.s.market.has(Ext::ChasingCat) {
        chasing_cat(app, ui, focused, dt);
    }
}

fn dancing_cat(app: &mut App, ui: &Ui, bar: Rect, dancing: bool, dt: f32) {
    let t = ui.input(|i| i.time) as f32;
    if dancing {
        app.wants_anim = true;
        // Free mode hears the music itself: a bass hit makes it hop. With Spotify, which doesn't
        // share the sound, it keeps a steady beat.
        let hit = if app.free_mode() {
            let bass = app.viz_levels(24).iter().take(5).sum::<f32>() / 5.0;
            let hit = bass > app.market.loud * 1.12 + 0.02;
            app.market.loud += (bass - app.market.loud) * (dt * 3.0).min(1.0);
            hit
        } else {
            (t * 1.95).fract() < 0.1
        };
        if hit && app.market.hop <= 0.01 {
            app.market.hop_v = 62.0;
        }
    }
    app.market.hop = (app.market.hop + app.market.hop_v * dt).max(0.0);
    app.market.hop_v = if app.market.hop > 0.0 { app.market.hop_v - 420.0 * dt } else { 0.0 };
    let hop = app.market.hop;
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::unique("dancing_cat")));
    let size = if app.phone { 0.8 } else { 1.0 };
    let sway = if dancing { (t * 6.1).sin() } else { 0.0 };
    let squash = 1.0 - (3.0 - hop).max(0.0) * 0.03 * dancing as u8 as f32;
    let foot = Pos2::new(bar.right() - 96.0 * size, bar.top() + 2.0);
    let at = |x: f32, y: f32| foot + Vec2::new(x + sway * -y * 0.09, y * squash) * size - Vec2::new(0.0, hop);
    let fur = Color32::from_rgb(244, 236, 226);
    let dark = Color32::from_rgb(44, 34, 40);
    p.add(egui::Shape::ellipse_filled(foot, Vec2::new(15.0 - hop * 0.5, 2.6) * size, Color32::from_black_alpha(70)));
    // Tail, feet, body, paws, head.
    let tail: Vec<Pos2> = (0..=8).map(|i| { let k = i as f32 / 8.0; at(11.0 + k * 12.0, -8.0 - k * 14.0 + (k * 4.0 + t * if dancing { 6.0 } else { 1.0 }).sin() * 3.0 * k) }).collect();
    p.line(tail.clone(), Stroke::new(5.6 * size, dark));
    p.line(tail, Stroke::new(4.0 * size, fur));
    for s in [-1.0, 1.0] {
        limb(&p, at(s * 6.0, -6.0), at(s * 7.5, -1.5), 5.0 * size, fur);
    }
    p.add(egui::Shape::ellipse_filled(at(0.0, -13.0), Vec2::new(12.6, 13.4) * size, dark));
    p.add(egui::Shape::ellipse_filled(at(0.0, -13.0), Vec2::new(11.6, 12.4) * size, fur));
    p.add(egui::Shape::ellipse_filled(at(0.0, -11.0), Vec2::new(6.8, 8.2) * size, Color32::WHITE));
    for s in [-1.0, 1.0] {
        let up = if dancing { 24.0 + (t * 6.1 + s * 1.57).sin() * 7.0 } else { 9.0 };
        limb(&p, at(s * 9.0, -17.0), at(s * if dancing { 16.0 } else { 7.0 }, -up), 4.4 * size, fur);
    }
    cat_head(&p, at(sway * 1.5, -34.0), 12.5 * size, !dancing || hop > 2.0, fur);
}

fn chasing_cat(app: &mut App, ui: &Ui, awake: bool, dt: f32) {
    let now = ui.input(|i| i.time);
    let screen = ui.ctx().content_rect().shrink(20.0);
    let (mut c, mut run, mut rest) = app.market.cat.unwrap_or((screen.left_bottom() + Vec2::new(60.0, -120.0), 0.0, now));
    // It stops beside the pointer, never under it.
    let goal = ui.input(|i| i.pointer.latest_pos()).map(|g| screen.clamp(g + Vec2::new(if g.x > c.x { -30.0 } else { 30.0 }, 14.0))).unwrap_or(c);
    let d = goal - c;
    let far = d.length();
    let moving = awake && far > if now - rest > 0.4 { 46.0 } else { 4.0 };
    if moving {
        let step = (190.0 * dt).min(far);
        c += d / far.max(0.01) * step;
        run += step;
        rest = now;
        app.wants_anim = true;
    }
    let left = d.x < 0.0;
    app.market.cat = Some((c, run, rest));
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("chasing_cat")));
    let s = if left { -1.0 } else { 1.0 };
    let at = |x: f32, y: f32| c + Vec2::new(x * s, y);
    let (fur, dark) = (Color32::from_rgb(92, 88, 104), Color32::from_rgb(44, 34, 40));
    p.add(egui::Shape::ellipse_filled(c + Vec2::new(0.0, 11.0), Vec2::new(14.0, 2.4), Color32::from_black_alpha(60)));
    let asleep = !moving && now - rest > 5.0;
    if asleep {
        p.add(egui::Shape::ellipse_filled(at(0.0, 5.0), Vec2::new(14.0, 7.6), dark));
        p.add(egui::Shape::ellipse_filled(at(0.0, 5.0), Vec2::new(13.0, 6.6), fur));
        p.line(vec![at(-12.0, 6.0), at(-9.0, 10.0), at(0.0, 10.5), at(5.0, 9.5)], Stroke::new(3.4, theme::lerp_color(fur, Color32::WHITE, 0.15)));
        cat_head(&p, at(9.0, 2.5), 6.6, true, fur);
        // One quiet z at a time: a frame a second is plenty.
        let k = (now % 3.0) as f32;
        p.text(at(15.0, -8.0 - k * 2.0), Align2::CENTER_CENTER, "z", theme::bold(8.0 + k * 1.5), with_alpha(app.pal.text, 0.75 - k * 0.2));
        return;
    }
    let step = run * 0.22;
    let tail: Vec<Pos2> = (0..=6).map(|i| { let k = i as f32 / 6.0; at(-10.0 - k * 9.0, -k * 9.0 + (k * 3.0 + step).sin() * 2.0 * k) }).collect();
    p.line(tail.clone(), Stroke::new(4.4, dark));
    p.line(tail, Stroke::new(3.0, fur));
    for (i, x) in [-8.0, -4.5, 4.5, 8.0].into_iter().enumerate() {
        let swing = if moving { (step + i as f32 * 1.6).sin() * 4.0 } else { 0.0 };
        limb(&p, at(x, 4.0), at(x + swing, 10.0), 3.0, fur);
    }
    p.add(egui::Shape::ellipse_filled(at(0.0, 2.0), Vec2::new(12.4, 6.6), dark));
    p.add(egui::Shape::ellipse_filled(at(0.0, 2.0), Vec2::new(11.4, 5.6), fur));
    cat_head(&p, at(11.0, -4.0), 6.8, false, fur);
}
