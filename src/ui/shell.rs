//! Window chrome: layout, sidebar, top bar, player bar, toasts and the mini player.

use super::widgets::*;
use super::{modals, nowplaying, pages};
use crate::api::*;
use crate::app::*;
use crate::config::LibrarySort;
use crate::player::{fmt_ms, CmdKind};
use crate::theme::{self, with_alpha};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, Ui, UiBuilder, Vec2,
};
use crate::market::Ext;
use egui_phosphor::regular as icon;

pub fn main_layout(app: &mut App, ui: &mut Ui) {
    if app.phone {
        return phone_layout(app, ui);
    }
    let pal = app.pal;
    // The player is a floating dock tinted by the current cover.
    egui::Panel::bottom("player_bar")
        .exact_size(100.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 8, right: 8, top: 4, bottom: 8 }))
        .show(ui, |ui| {
            let floating = app.s.market.has(Ext::Floating);
            let dock = if floating { ui.max_rect().shrink2(Vec2::new((ui.max_rect().width() * 0.06).min(90.0), 3.0)) } else { ui.max_rect() };
            let round: u8 = if floating { 42 } else { 16 };
            let glow = theme::lerp_color(pal.surface, app.tint, 0.32);
            ui.painter().rect_filled(dock.translate(Vec2::new(0.0, 3.0)), round, Color32::from_black_alpha(60));
            theme::gradient_rounded(ui.ctx(), ui.painter(), dock, round, glow, pal.surface, Vec2::new(1.0, 0.25));
            ui.painter().rect_stroke(dock, round, Stroke::new(1.0, with_alpha(pal.text, 0.06)), egui::StrokeKind::Inside);
            let mut inner = ui.new_child(UiBuilder::new().max_rect(dock.shrink2(Vec2::new(if floating { 28.0 } else { 14.0 }, if floating { 5.0 } else { 8.0 }))).layout(Layout::left_to_right(Align::Center)));
            player_bar(app, &mut inner);
            app.market.perch = Some(dock);
        });

    // The page keeps at least PAGE_MIN: the sidebar gives way first, then the side panel floats over
    // the page instead of squeezing it.
    const PAGE_MIN: f32 = 600.0;
    let total = ui.available_width();
    let side_open = app.side != Side::None;
    let side_docked = side_open && total - 220.0 - 300.0 >= PAGE_MIN;
    let side_room = if side_docked { 300.0 } else { 0.0 };
    let sidebar_max = (total - PAGE_MIN - side_room).clamp(220.0, 420.0);
    let down = ui.ctx().input(|i| i.pointer.any_down());
    let same_window = (total - app.last_widths[0]).abs() < 0.5;
    let side = egui::Panel::left("sidebar")
        .resizable(true)
        .default_size(app.s.sidebar_width.min(sidebar_max))
        .size_range(kept_range(220.0..=sidebar_max, app.s.sidebar_width, app.last_widths[1], down))
        .show_separator_line(false)
        .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 8, right: 0, top: 8, bottom: 0 }))
        .show(ui, |ui| sidebar(app, ui));
    let left_w = side.response.rect.width();
    // Only a drag changes a saved width, not the squeeze from a small window.
    let left_drag = down && same_window && app.last_widths[1] > 0.0 && (left_w - app.last_widths[1]).abs() > 0.5;
    if left_drag {
        app.s.sidebar_width = left_w;
        app.dirty = true;
    }

    let mut right_w = 0.0;
    if side_docked {
        let side_max = (total - left_w - PAGE_MIN).clamp(300.0, 640.0);
        let panel = egui::Panel::right("side_panel")
            .resizable(true)
            .default_size(app.s.side_panel_width.clamp(300.0, side_max))
            .size_range(kept_range(300.0..=side_max, app.s.side_panel_width, app.last_widths[2], down))
            .show_separator_line(false)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 0, right: 8, top: 8, bottom: 0 }))
            .show(ui, |ui| {
                // A panel shrinks to its contents, and undid every drag. Fill it instead.
                ui.take_available_width();
                nowplaying::side_panel(app, ui)
            });
        right_w = panel.response.rect.width();
        if down && same_window && !left_drag && app.last_widths[2] > 0.0 && (right_w - app.last_widths[2]).abs() > 0.5 {
            app.s.side_panel_width = right_w;
            app.dirty = true;
        }
    }
    app.last_widths = [total, left_w, right_w];

    let mut page_rect = Rect::NOTHING;
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 0 }))
        .show(ui, |ui| {
            let card = ui.max_rect();
            page_rect = card;
            ui.painter().rect_filled(card, 12, pal.bg);
            let mut inner = ui.new_child(UiBuilder::new().max_rect(card).layout(Layout::top_down(Align::Min)));
            inner.set_clip_rect(card);
            // Header wash uses the colour the page reported last frame, eased.
            let target = app.page_tint.unwrap_or(pal.bg);
            app.page_tint_shown = theme::ease_color(app.page_tint_shown, target, if app.s.animations { 0.12 } else { 1.0 });
            if app.page_tint_shown != target {
                app.wants_fast = true;
            }
            app.page_tint = None;
            let wash = Rect::from_min_size(card.min, Vec2::new(card.width(), 340.0));
            let wash_top = theme::lerp_color(pal.bg, app.page_tint_shown, 0.5);
            theme::gradient_rect(inner.painter(), wash, wash_top, pal.bg, Vec2::new(0.0, 1.0));
            app.wash = (wash.top(), wash.height(), wash_top, pal.bg);

            top_bar(app, &mut inner);
            banners(app, &mut inner);
            page(app, &mut inner);
            mask_corners(ui.painter(), card, 12.0, pal.sidebar);
        });

    if side_open && !side_docked {
        floating_side_panel(app, ui, page_rect);
    }
    nowplaying::overlay(app, ui);
    super::market::pets(app, ui);
    modals::show(app, ui.ctx());
}

/// The widths a panel may have now. While nothing is held, a panel narrower than the user
/// chose (a small window squeezed it) goes back to it as far as there's room.
fn kept_range(range: std::ops::RangeInclusive<f32>, want: f32, last: f32, down: bool) -> std::ops::RangeInclusive<f32> {
    let want = want.clamp(*range.start(), *range.end());
    if !down && last > 0.0 && last < want - 1.0 { want..=want } else { range }
}

// ---------------------------------------------------------------------------------------------
// Phone: tabs at the bottom, a mini player above them, full-width pages.

fn phone_layout(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    egui::Panel::bottom("phone_tabs")
        .exact_size(62.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 4, right: 4, top: 4, bottom: 6 }))
        .show(ui, |ui| phone_tabs(app, ui));
    if app.player.item().is_some() {
        egui::Panel::bottom("phone_mini")
            .exact_size(70.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 8, right: 8, top: 6, bottom: 2 }))
            .show(ui, |ui| phone_mini_player(app, ui));
    }
    egui::CentralPanel::no_frame().frame(Frame::new().fill(pal.bg)).show(ui, |ui| {
        let card = ui.max_rect();
        let mut inner = ui.new_child(UiBuilder::new().max_rect(card).layout(Layout::top_down(Align::Min)));
        inner.set_clip_rect(card);
        let target = app.page_tint.unwrap_or(pal.bg);
        app.page_tint_shown = theme::ease_color(app.page_tint_shown, target, if app.s.animations { 0.12 } else { 1.0 });
        if app.page_tint_shown != target {
            app.wants_fast = true;
        }
        app.page_tint = None;
        let wash = Rect::from_min_size(card.min, Vec2::new(card.width(), 300.0));
        let wash_top = theme::lerp_color(pal.bg, app.page_tint_shown, 0.5);
        theme::gradient_rect(inner.painter(), wash, wash_top, pal.bg, Vec2::new(0.0, 1.0));
        app.wash = (wash.top(), wash.height(), wash_top, pal.bg);
        phone_top_bar(app, &mut inner);
        banners(app, &mut inner);
        page(app, &mut inner);
    });
    nowplaying::overlay(app, ui);
    super::market::pets(app, ui);
    modals::show(app, ui.ctx());
}

const PHONE_TABS: [(&str, &str, fn() -> Route); 5] = [
    (icon::HOUSE, "Home", || Route::Home),
    (icon::MAGNIFYING_GLASS, "Search", || Route::Search),
    (icon::BOOKS, "Library", || Route::Library),
    (icon::CHART_LINE_UP, "Stats", || Route::Stats),
    (icon::GEAR, "Settings", || Route::Settings),
];

fn phone_tab_of(route: &Route) -> usize {
    match route {
        Route::Home => 0,
        Route::Search => 1,
        Route::Stats | Route::Top => 3,
        Route::Settings | Route::Market | Route::Shield | Route::About => 4,
        _ => 2,
    }
}

fn phone_tabs(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let full = ui.max_rect();
    let w = full.width() / PHONE_TABS.len() as f32;
    let current = phone_tab_of(&app.route);
    for (i, (glyph, label, route)) in PHONE_TABS.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(full.left() + i as f32 * w, full.top()), Vec2::new(w, full.height()));
        let resp = ui.interact(r, Id::unique(("phone_tab", i)), Sense::click());
        let on = i == current;
        let lit = anim(ui, resp.id.with("on"), on);
        let color = theme::lerp_color(pal.text_dim, pal.text, lit);
        if lit > 0.01 {
            ui.painter().rect_filled(Rect::from_center_size(Pos2::new(r.center().x, r.top() + 15.0), Vec2::new(52.0 * (0.6 + 0.4 * lit), 28.0)), 14, with_alpha(pal.accent_mid(), 0.22 * lit));
        }
        let g = if on { egui_phosphor_fill(glyph) } else { glyph.to_string() };
        ui.painter().text(Pos2::new(r.center().x, r.top() + 15.0), Align2::CENTER_CENTER, g, egui::FontId::proportional(21.0), color);
        ui.painter().text(Pos2::new(r.center().x, r.top() + 40.0), Align2::CENTER_CENTER, *label, theme::medium(11.0), color);
        if resp.clicked() {
            app.act(Action::Nav(route()));
        }
    }
}

/// The filled version of a phosphor glyph, for the selected tab.
fn egui_phosphor_fill(glyph: &str) -> String {
    match glyph {
        g if g == icon::HOUSE => egui_phosphor::fill::HOUSE,
        g if g == icon::MAGNIFYING_GLASS => egui_phosphor::fill::MAGNIFYING_GLASS,
        g if g == icon::BOOKS => egui_phosphor::fill::BOOKS,
        g if g == icon::CHART_LINE_UP => egui_phosphor::fill::CHART_LINE_UP,
        g if g == icon::GEAR => egui_phosphor::fill::GEAR,
        g => g,
    }
    .to_string()
}

fn phone_mini_player(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let Some(t) = app.player.item().cloned() else { return };
    let card = ui.max_rect();
    app.market.perch = Some(card);
    let glow = theme::lerp_color(pal.surface, app.tint, 0.4);
    theme::gradient_rounded(ui.ctx(), ui.painter(), card, 12, glow, pal.surface, Vec2::new(1.0, 0.25));
    // Tap anywhere but the buttons: the full-screen player, with lyrics.
    let open = ui.interact(card, Id::unique("phone_mini_open"), Sense::click());
    let art = Rect::from_min_size(card.min + Vec2::new(8.0, 8.0), Vec2::splat(card.height() - 16.0));
    ui.ctx().data_mut(|d| d.insert_temp(super::nowplaying::cover_spot(false), art));
    paint_cover(app, ui, art, t.image(300), 6);
    let text_left = card.left() + card.height() + 2.0;
    let buttons_w = 96.0;
    let mut txt = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(text_left, card.top() + 11.0), Pos2::new(card.right() - buttons_w, card.bottom()))).layout(Layout::top_down(Align::Min)));
    txt.add(egui::Label::new(RichText::new(&t.name).font(theme::bold(14.0)).color(pal.text)).truncate().selectable(false));
    txt.add(egui::Label::new(RichText::new(t.artist_line()).font(theme::medium(12.0)).color(pal.text_dim)).truncate().selectable(false));
    let mut b = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(card.right() - buttons_w, card.top()), card.max - Vec2::new(6.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
    if icon_button(&mut b, &pal, egui_phosphor::fill::SKIP_FORWARD, 22.0, false, "Next").clicked() {
        app.act(Action::Next);
    }
    if play_button(&mut b, &pal, 38.0, app.player.shown_playing(), app.player.play_pending()).clicked() {
        app.act(Action::TogglePlay);
    }
    // Progress along the bottom edge.
    let dur = app.player.duration_ms().max(1) as f32;
    let f = (app.player.progress_ms() as f32 / dur).clamp(0.0, 1.0);
    let line = Rect::from_min_size(Pos2::new(card.left() + 10.0, card.bottom() - 3.0), Vec2::new((card.width() - 20.0) * f, 2.0));
    ui.painter().rect_filled(Rect::from_min_size(line.min, Vec2::new(card.width() - 20.0, 2.0)), 1, with_alpha(pal.text, 0.15));
    ui.painter().rect_filled(line, 1, pal.text);
    if open.clicked() {
        app.act(Action::SetOverlay(Overlay::NowPlaying));
    }
}

fn phone_top_bar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    Frame::new().inner_margin(Margin { left: 10, right: 10, top: 10, bottom: 6 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if app.can_back() && nav_arrow(ui, &pal, icon::CARET_LEFT, true, "Back").clicked() {
                app.act(Action::Back);
            }
            if app.route == Route::Search {
                let id = Id::unique("search_box");
                let before = app.search_live.clone();
                let resp = search_field(ui, &pal, &mut app.search_live, "What do you want to play?", (ui.available_width() - 46.0).max(120.0), id);
                if app.focus_search {
                    resp.request_focus();
                    app.focus_search = false;
                }
                if app.search_live != before {
                    app.search_edited = std::time::Instant::now();
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    app.search_query = app.search_live.trim().to_string();
                    let q = app.search_query.clone();
                    app.s.push_recent_search(&q);
                    app.dirty = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| profile_button(app, ui));
        });
    });
}

fn page(app: &mut App, ui: &mut Ui) {
    let t = if app.s.animations { (app.route_at.elapsed().as_secs_f32() / 0.24).min(1.0) } else { 1.0 };
    let eased = 1.0 - (1.0 - t).powi(3);
    if t < 1.0 {
        app.wants_fast = true;
    }
    let route = app.route.clone();
    let scroll_id = Id::unique(("page", format!("{route:?}")));
    let mut scroll = egui::ScrollArea::vertical().id_salt(scroll_id).auto_shrink([false, false]);
    if std::mem::take(&mut app.scroll_to_top) {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    scroll
        .show(ui, |ui| {
            let side = if app.phone { 14 } else { 28 };
            Frame::new().inner_margin(Margin { left: side, right: side, top: 4, bottom: 36 }).show(ui, |ui| {
                ui.set_opacity(eased);
                ui.add_space((1.0 - eased) * 14.0);
                let free = app.free_mode();
                match route {
                    Route::Home if free => super::freeui::home(app, ui),
                    Route::Search if free => super::freeui::search(app, ui),
                    Route::Library if free => super::freeui::library(app, ui),
                    Route::Liked if free => super::freeui::collection(app, ui, None),
                    Route::Playlist(id) if id.starts_with("local:") => super::freeui::collection(app, ui, Some(&id["local:".len()..])),
                    Route::Smart(id) => super::smart::page(app, ui, &id),
                    Route::Artist(id) if free => super::freeui::artist(app, ui, id.strip_prefix("free:").unwrap_or(&id)),
                    Route::Stats => super::stats::stats(app, ui),
                    Route::Top | Route::Album(_) | Route::Artist(_) | Route::Show(_) | Route::Playlist(_) if free => super::freeui::home(app, ui),
                    Route::Home => pages::home(app, ui),
                    Route::Search => pages::search(app, ui),
                    Route::Library => pages::library(app, ui),
                    Route::Top => pages::top(app, ui),
                    Route::Liked => super::collection::liked(app, ui),
                    Route::Playlist(id) => super::collection::playlist(app, ui, &id),
                    Route::Album(id) => super::collection::album(app, ui, &id),
                    Route::Artist(id) => super::collection::artist(app, ui, &id),
                    Route::Show(id) => super::collection::show(app, ui, &id),
                    Route::Market => super::market::page(app, ui),
                    Route::Shield => super::settings::shield(app, ui),
                    Route::Settings => super::settings::settings(app, ui),
                    Route::About => super::settings::about(app, ui),
                }
            });
        });
}

// ---------------------------------------------------------------------------------------------
// Sidebar

const NAV: [(&str, &str, fn() -> Route); 7] = [
    (icon::HOUSE, "Home", || Route::Home),
    (icon::MAGNIFYING_GLASS, "Search", || Route::Search),
    (icon::CHART_BAR, "Your Top", || Route::Top),
    (icon::CHART_LINE_UP, "Stats", || Route::Stats),
    (icon::STOREFRONT, "Marketplace", || Route::Market),
    (icon::SHIELD_CHECK, "Shield", || Route::Shield),
    (icon::GEAR, "Settings", || Route::Settings),
];

fn sidebar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    // Card 1: brand + navigation
    Frame::new().fill(pal.bg).corner_radius(12).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());

        let item_h = 40.0;
        // Exact pitch per item (item_h), so the indicator's position math matches the layout.
        ui.spacing_mut().item_spacing.y = 0.0;
        let top = ui.cursor().top();
        // Your Top comes from Spotify's listening history: hidden in Free mode.
        let free = app.free_mode();
        let nav: Vec<&(&str, &str, fn() -> Route)> = NAV.iter().filter(|(_, l, _)| !(free && *l == "Your Top")).collect();
        let selected = nav.iter().position(|(_, _, r)| r() == app.route);
        let target_y = selected.map(|i| top + i as f32 * item_h).unwrap_or(top);
        let y = ui.ctx().animate_value_with_time(Id::unique("nav_indicator"), target_y, if app.s.animations { 0.22 } else { 0.0 });
        if (y - target_y).abs() > 0.5 {
            app.wants_fast = true;
        }
        let vis = ui.ctx().animate_bool_with_time(Id::unique("nav_vis"), selected.is_some(), 0.15);
        if vis > 0.0 {
            let r = Rect::from_min_size(Pos2::new(ui.max_rect().left(), y), Vec2::new(ui.available_width(), item_h - 4.0));
            ui.painter().rect_filled(r, 8, with_alpha(pal.surface_hover, vis));
            let bar = Rect::from_min_size(r.left_top() + Vec2::new(0.0, 9.0), Vec2::new(3.0, r.height() - 18.0));
            ui.painter().rect_filled(bar, 2, with_alpha(pal.accent_mid(), vis));
        }
        let count = nav.len();
        for (i, (glyph, label, route)) in nav.into_iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), item_h - 4.0), Sense::click());
            if i + 1 < count {
                ui.add_space(4.0);
            }
            let on = selected == Some(i);
            let hover = anim(ui, resp.id.with("h"), resp.hovered());
            let color = if on { pal.text } else { theme::lerp_color(pal.text_dim, pal.text, hover) };
            let p = ui.painter();
            let glyph = if on && i == 0 { egui_phosphor::fill::HOUSE } else { glyph };
            let gf = if on && i == 0 { theme::icon_fill(20.0) } else { theme::regular(20.0) };
            p.text(Pos2::new(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, glyph, gf, color);
            p.text(Pos2::new(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, *label, theme::bold(14.5), color);
            if *label == "Shield" {
                let blocked = app.shield.stats.lock().total_blocked;
                if blocked > 0 {
                    p.text(rect.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, format!("{blocked}"), theme::semibold(11.5), pal.text_faint);
                }
            }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                app.act(Action::Nav(route()));
            }
        }
    });
    ui.add_space(8.0);

    // Card 2: Your Library
    Frame::new().fill(pal.bg).corner_radius(12).inner_margin(Margin { left: 10, right: 6, top: 10, bottom: 6 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height());
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::Label::new(RichText::new(format!("{}  Your Library", icon::BOOKS)).font(theme::bold(15.0)).color(if app.route == Route::Library { pal.text } else { pal.text_dim }))
                    .sense(Sense::click()),
            );
            if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Open Your Library").clicked() {
                app.act(Action::Nav(Route::Library));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, &pal, icon::PLUS, 17.0, false, "Create playlist").clicked() {
                    app.act(Action::NewPlaylistWith(Vec::new()));
                }
            });
        });
        ui.add_space(6.0);
        if !app.free_mode() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (tab, label) in [(LibTab::Playlists, "Playlists"), (LibTab::Albums, "Albums"), (LibTab::Artists, "Artists"), (LibTab::Podcasts, "Podcasts")] {
                    if small_chip(ui, &pal, label, app.library_tab == tab).clicked() {
                        app.library_tab = tab;
                    }
                }
            });
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("sidebar_lib").auto_shrink([false, false]).show(ui, |ui| {
            sidebar_library(app, ui);
        });
    });
}

fn small_chip(ui: &mut Ui, pal: &theme::Palette, text: &str, selected: bool) -> egui::Response {
    let font = theme::medium(12.0);
    let g = ui.painter().layout_no_wrap(text.to_string(), font.clone(), pal.text);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 18.0, 26.0), Sense::click());
    let sel = anim(ui, resp.id.with("s"), selected);
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let bg = theme::lerp_color(theme::lerp_color(pal.surface, pal.surface_hover, hover), pal.text, sel);
    ui.painter().rect_filled(rect, 13, bg);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, theme::lerp_color(pal.text, pal.bg, sel));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// An entry in a compact library list.
pub struct LibEntry {
    pub uri: String,
    pub route: Route,
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub circle: bool,
    pub added: String,
    pub creator: String,
    pub owned: bool,
}

pub fn library_entries(app: &App, tab: LibTab) -> (Vec<LibEntry>, bool, Option<String>) {
    let mut out = Vec::new();
    let mut loading = false;
    let mut error = None;
    match tab {
        LibTab::Playlists => {
            if let Some(p) = &app.store.playlists {
                let s = p.lock();
                loading = !s.done;
                error = s.error.as_ref().map(|e| e.to_string());
                for pl in &s.items {
                    out.push(LibEntry {
                        uri: pl.uri.clone(),
                        route: Route::Playlist(pl.id.clone()),
                        title: pl.name.clone(),
                        subtitle: format!("Playlist • {}", pl.owner.name()),
                        image: pick_image(&pl.images, 160).map(str::to_owned),
                        circle: false,
                        added: String::new(),
                        creator: pl.owner.name().to_string(),
                        owned: app.owns(pl),
                    });
                }
            }
        }
        LibTab::Albums => {
            if let Some(p) = &app.store.albums {
                let s = p.lock();
                loading = !s.done;
                error = s.error.as_ref().map(|e| e.to_string());
                for a in &s.items {
                    let artist = a.album.artists.first().map(|x| x.name.clone()).unwrap_or_default();
                    out.push(LibEntry {
                        uri: a.album.uri.clone(),
                        route: Route::Album(a.album.id.clone()),
                        title: a.album.name.clone(),
                        subtitle: format!("Album • {artist}"),
                        image: pick_image(&a.album.images, 160).map(str::to_owned),
                        circle: false,
                        added: a.added_at.clone(),
                        creator: artist,
                        owned: false,
                    });
                }
            }
        }
        LibTab::Artists => {
            if let Some(p) = &app.store.artists {
                let s = p.lock();
                loading = !s.done;
                error = s.error.as_ref().map(|e| e.to_string());
                for a in &s.items {
                    out.push(LibEntry {
                        uri: a.uri.clone(),
                        route: Route::Artist(a.id.clone()),
                        title: a.name.clone(),
                        subtitle: "Artist".into(),
                        image: pick_image(&a.images, 160).map(str::to_owned),
                        circle: true,
                        added: String::new(),
                        creator: a.name.clone(),
                        owned: false,
                    });
                }
            }
        }
        LibTab::Podcasts => {
            if let Some(p) = &app.store.shows {
                let s = p.lock();
                loading = !s.done;
                error = s.error.as_ref().map(|e| e.to_string());
                for sh in &s.items {
                    out.push(LibEntry {
                        uri: sh.show.uri.clone(),
                        route: Route::Show(sh.show.id.clone()),
                        title: sh.show.name.clone(),
                        subtitle: if sh.show.publisher.is_empty() { "Podcast".into() } else { format!("Podcast • {}", sh.show.publisher) },
                        image: pick_image(&sh.show.images, 160).map(str::to_owned),
                        circle: false,
                        added: sh.added_at.clone(),
                        creator: sh.show.publisher.clone(),
                        owned: false,
                    });
                }
            }
        }
    }
    (out, loading, error)
}

/// Apply the user's sort and pins.
pub fn sort_entries(app: &App, entries: &mut Vec<LibEntry>, sort: LibrarySort) {
    match sort {
        LibrarySort::Spotify => {}
        LibrarySort::Alphabetical => entries.sort_by_key(|e| e.title.to_lowercase()),
        LibrarySort::Creator => entries.sort_by_key(|e| (e.creator.to_lowercase(), e.title.to_lowercase())),
        LibrarySort::RecentlyAdded => entries.sort_by(|a, b| b.added.cmp(&a.added)),
    }
    let pinned = &app.s.pinned;
    entries.sort_by_key(|e| pinned.iter().position(|p| *p == e.uri).unwrap_or(usize::MAX));
}

/// Smart playlists in the sidebar, plus a way to make one.
fn smart_rows(app: &mut App, ui: &mut Ui) {
    let list: Vec<(String, String)> = app.s.smart_playlists.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
    for (id, name) in list {
        let route = Route::Smart(id);
        let r = lib_row(app, ui, None, &name, &format!("{} Smart playlist", icon::MAGIC_WAND), false, app.route == route, false, false, None);
        if r.open {
            app.act(Action::Nav(route));
        }
    }
    let pal = app.pal;
    if link_label(ui, &pal, &format!("{}  New smart playlist", icon::MAGIC_WAND), theme::semibold(12.5), pal.text_dim).clicked() {
        app.modal = Some(Modal::Smart { draft: crate::smart::SmartPlaylist::default(), new: true });
    }
    ui.add_space(6.0);
}

fn sidebar_library(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    if app.free_mode() {
        let liked = app.free_lib.liked.len();
        let here = app.player.context_uri() == "local:liked";
        if lib_row(app, ui, None, "Liked Songs", &songs(liked), false, app.route == Route::Liked, here, true, Some(PlayRequest::context("local:liked"))).open {
            app.act(Action::Nav(Route::Liked));
        }
        let lists: Vec<(String, String, usize, Option<String>)> =
            app.free_lib.playlists.iter().map(|p| (p.id.clone(), p.name.clone(), p.tracks.len(), p.image())).collect();
        smart_rows(app, ui);
        if !app.s.music_folders.is_empty() {
            let route = Route::Playlist("local:files".into());
            let sub = if app.local_scan.is_some() { "Scanning…".to_string() } else { format!("{} On this PC • {}", icon::FOLDER_OPEN, songs(app.local_files.len())) };
            let playing = app.player.context_uri() == "local:playlist:files";
            if lib_row(app, ui, None, "Your files", &sub, false, app.route == route, playing, false, Some(PlayRequest::context("local:playlist:files"))).open {
                app.act(Action::Nav(route));
            }
        }
        for (id, name, n, img) in lists {
            let route = Route::Playlist(format!("local:{id}"));
            let playing = app.player.context_uri() == format!("local:playlist:{id}");
            let play = PlayRequest::context(&format!("local:playlist:{id}"));
            let r = lib_row(app, ui, img.as_deref(), &name, &format!("Playlist • {}", songs(n)), false, app.route == route, playing, false, Some(play));
            if r.open {
                app.act(Action::Nav(route));
            }
        }
        ui.add_space(8.0);
        if pill(ui, &pal, &format!("{}  Import a playlist", icon::DOWNLOAD_SIMPLE), false).clicked() {
            app.act(Action::OpenModal(Modal::import));
        }
        return;
    }
    let tab = app.library_tab;
    if tab == LibTab::Playlists {
        let total = app.store.liked.as_ref().and_then(|p| p.lock().total).unwrap_or(0);
        let me_id = app.me().map(|m| m.id.clone()).unwrap_or_default();
        let liked_ctx = format!("spotify:user:{me_id}:collection");
        let play = pages::liked_play_request(app, &me_id, 0);
        let row = lib_row(app, ui, None, "Liked Songs", &format!("{} Pinned • {}", icon::PUSH_PIN, songs(total)), false, app.route == Route::Liked, app.player.context_uri() == liked_ctx, true, Some(play));
        if row.open {
            app.act(Action::Nav(Route::Liked));
        }
        smart_rows(app, ui);
    }
    let (mut entries, loading, error) = library_entries(app, tab);
    sort_entries(app, &mut entries, app.s.library_sort);
    for e in &entries {
        let selected = app.route == e.route;
        let playing = app.player.context_uri() == e.uri;
        let pinned = app.s.pinned.contains(&e.uri);
        let sub = if pinned { format!("{} {}", icon::PUSH_PIN, e.subtitle) } else { e.subtitle.clone() };
        let row = lib_row(app, ui, e.image.as_deref(), &e.title, &sub, e.circle, selected, playing, false, Some(PlayRequest::context(&e.uri)));
        if row.open {
            app.act(Action::Nav(e.route.clone()));
        }
        let (uri, title, owned, route) = (e.uri.clone(), e.title.clone(), e.owned, e.route.clone());
        row.resp.context_menu(|ui| entry_menu(app, ui, &uri, &title, owned, &route, pinned));
    }
    if loading {
        skeleton_rows(ui, &pal, 3, 54.0);
    }
    if let Some(e) = error {
        ui.label(RichText::new(e).color(pal.danger).small());
    }
    if !loading && entries.is_empty() && tab != LibTab::Playlists {
        ui.add_space(8.0);
        ui.label(RichText::new(match tab {
            LibTab::Albums => "Albums you save on Spotify appear here.",
            LibTab::Artists => "Artists you follow appear here.",
            _ => "Podcasts you follow appear here.",
        }).color(pal.text_faint));
    }
}

pub fn entry_menu(app: &mut App, ui: &mut Ui, uri: &str, title: &str, owned: bool, route: &Route, pinned: bool) {
    if menu_item(ui, icon::PLAY, "Play").clicked() {
        app.act(Action::Play(PlayRequest::context(uri)));
        ui.close();
    }
    if menu_item(ui, icon::ARROW_SQUARE_OUT, "Open").clicked() {
        app.act(Action::Nav(route.clone()));
        ui.close();
    }
    if menu_item(ui, icon::PUSH_PIN, if pinned { "Unpin" } else { "Pin to top" }).clicked() {
        app.act(Action::TogglePin(uri.to_string()));
        ui.close();
    }
    if owned
        && let Route::Playlist(id) = route
            && menu_item(ui, icon::PENCIL_SIMPLE, "Edit details").clicked() {
                // Make sure the full playlist is loaded for the editor.
                if let Some(sp) = app.sp.clone() {
                    let id2 = id.clone();
                    app.store.playlist.entry(id.clone()).or_insert_with(|| crate::data::spawn(ui.ctx(), move || sp.playlist(&id2)));
                }
                app.pending_edit_open = Some(id.clone());
                ui.close();
            }
    ui.separator();
    if menu_item(ui, icon::LINK, "Copy link").clicked() {
        app.act(Action::CopyLink(uri.to_string()));
        ui.close();
    }
    if menu_item(ui, icon::SPOTIFY_LOGO, "Open in Spotify").clicked() {
        app.act(Action::OpenExternal(uri.to_string()));
        ui.close();
    }
    ui.separator();
    let label = if matches!(route, Route::Artist(_)) { "Unfollow" } else if owned { "Delete playlist" } else { "Remove from Your Library" };
    if menu_item(ui, icon::TRASH, label).clicked() {
        app.act(Action::ConfirmRemove(uri.to_string(), title.to_string()));
        ui.close();
    }
}

#[allow(clippy::too_many_arguments)]
struct LibRow {
    resp: egui::Response,
    /// Clicked anywhere but a playable cover: open the list.
    open: bool,
}

/// A library row. With `play`, the cover becomes a play button on hover, as in Spotify's sidebar.
#[allow(clippy::too_many_arguments)]
fn lib_row(app: &mut App, ui: &mut Ui, img: Option<&str>, title: &str, sub: &str, circle: bool, selected: bool, playing: bool, liked_tile: bool, play: Option<PlayRequest>) -> LibRow {
    let pal = app.pal;
    let h = 54.0 * app.s.density.factor().max(0.9);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 4.0, h), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let sel = anim(ui, resp.id.with("s"), selected);
    let p = ui.painter();
    if hover > 0.0 || sel > 0.0 {
        p.rect_filled(rect, 8, theme::lerp_color(with_alpha(pal.surface_hover, hover * 0.7), pal.surface_hover, sel));
    }
    let s = h - 10.0;
    let art_rect = Rect::from_min_size(Pos2::new(rect.left() + 5.0, rect.top() + 5.0), Vec2::splat(s));
    if liked_tile {
        liked_art(ui.painter(), &pal, art_rect, 5);
    } else {
        let radius = if circle { (s / 2.0) as u8 } else { 5 };
        paint_art(app, ui, art_rect, img, radius, if circle { icon::USER } else { icon::MUSIC_NOTES });
    }
    let mut play_clicked = false;
    if let Some(req) = play {
        let on_art = resp.hovered() && ui.rect_contains_pointer(art_rect);
        let t = anim(ui, resp.id.with("art"), on_art);
        if t > 0.0 {
            let radius = if circle { (s / 2.0) as u8 } else { 5 };
            let p = ui.painter();
            p.rect_filled(art_rect, radius, Color32::from_black_alpha((130.0 * t) as u8));
            let paused_here = !(playing && app.player.is_playing());
            let glyph = if paused_here { egui_phosphor::fill::PLAY } else { egui_phosphor::fill::PAUSE };
            p.text(art_rect.center(), Align2::CENTER_CENTER, glyph, theme::icon_fill(s * 0.42 * (0.85 + 0.15 * t)), with_alpha(Color32::WHITE, t));
        }
        if on_art && resp.clicked() {
            play_clicked = true;
            app.act(if playing { Action::TogglePlay } else { Action::Play(req) });
        }
    }
    let p = ui.painter();
    let tx = art_rect.right() + 12.0;
    let tw = rect.right() - tx - if playing { 26.0 } else { 6.0 };
    let tcol = if playing { pal.accent_mid() } else { pal.text };
    let g = truncate_galley(ui, title, theme::semibold(14.0), tcol, tw, &p.layout_no_wrap(title.into(), theme::semibold(14.0), tcol));
    p.galley(Pos2::new(tx, rect.center().y - 17.0), g, tcol);
    let g2 = truncate_galley(ui, sub, theme::regular(12.5), pal.text_dim, tw, &p.layout_no_wrap(sub.into(), theme::regular(12.5), pal.text_dim));
    p.galley(Pos2::new(tx, rect.center().y + 2.0), g2, pal.text_dim);
    if playing {
        p.text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, icon::SPEAKER_HIGH, theme::regular(16.0), pal.accent_mid());
    }
    let open = resp.clicked() && !play_clicked;
    LibRow { resp: resp.on_hover_cursor(CursorIcon::PointingHand), open }
}

pub fn liked_art(p: &egui::Painter, pal: &theme::Palette, rect: Rect, radius: u8) {
    theme::gradient_rounded(p.ctx(), p, rect, radius, pal.accent, pal.accent2, Vec2::new(1.0, 1.0));
    p.text(rect.center(), Align2::CENTER_CENTER, egui_phosphor::fill::HEART, theme::icon_fill(rect.height() * 0.42), Color32::WHITE);
}

// ---------------------------------------------------------------------------------------------
// Top bar & banners

fn top_bar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    Frame::new().inner_margin(Margin { left: 20, right: 16, top: 12, bottom: 8 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let back = nav_arrow(ui, &pal, icon::CARET_LEFT, app.can_back(), "Go back (Alt+←)");
            if back.clicked() {
                app.act(Action::Back);
            }
            if nav_arrow(ui, &pal, icon::CARET_RIGHT, app.can_forward(), "Go forward (Alt+→)").clicked() {
                app.act(Action::Forward);
            }
            ui.add_space(8.0);
            if app.route == Route::Search {
                let id = Id::unique("search_box");
                let before = app.search_live.clone();
                let resp = search_field(ui, &pal, &mut app.search_live, "What do you want to play?", 360.0_f32.min(ui.available_width() - 160.0), id);
                if app.focus_search {
                    resp.request_focus();
                    app.focus_search = false;
                }
                if app.search_live != before {
                    app.search_edited = std::time::Instant::now();
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    app.search_query = app.search_live.trim().to_string();
                    let q = app.search_query.clone();
                    app.s.push_recent_search(&q);
                    app.dirty = true;
                }
            } else {
                let r = ui.add(
                    egui::Button::new(RichText::new(format!("{}   Search", icon::MAGNIFYING_GLASS)).color(pal.text_dim))
                        // Translucent: a solid surface colour vanishes on pages tinted the same.
                        .fill(with_alpha(pal.text, 0.08))
                        .stroke(Stroke::new(1.0, with_alpha(pal.text, 0.06)))
                        .corner_radius(18)
                        .min_size(Vec2::new(220.0, 36.0)),
                );
                if r.on_hover_text("Search (Ctrl+L or /)").clicked() {
                    app.act(Action::Nav(Route::Search));
                }
                let r = ui.add(
                    egui::Button::new(RichText::new(format!("{}  Ctrl K", icon::COMMAND)).color(pal.text_faint).size(12.0))
                        .fill(Color32::TRANSPARENT)
                        .corner_radius(18)
                        .min_size(Vec2::new(0.0, 36.0)),
                );
                if r.on_hover_text("Quick jump: playlists, pages, actions").clicked() {
                    app.act(Action::OpenModal(|| Modal::Palette { query: String::new(), selected: 0 }));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                profile_button(app, ui);
                if icon_button(ui, &pal, icon::ARROW_CLOCKWISE, 17.0, false, "Refresh this page").clicked() {
                    app.act(Action::Refresh);
                }
            });
        });
    });
}

fn nav_arrow(ui: &mut Ui, pal: &theme::Palette, glyph: &str, enabled: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), if enabled { Sense::click() } else { Sense::hover() });
    let hover = anim(ui, resp.id.with("h"), resp.hovered() && enabled);
    let p = ui.painter();
    p.circle_filled(rect.center(), 17.0, theme::lerp_color(with_alpha(Color32::BLACK, 0.45), pal.surface_hover, hover));
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, theme::bold(16.0), if enabled { pal.text } else { pal.text_faint });
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip) } else { resp }
}

fn profile_button(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().circle_filled(rect.center(), 19.0, with_alpha(Color32::BLACK, 0.5));
    let hidden = app.s.market.has(Ext::HideName);
    let img = app.me().and_then(|m| pick_image(&m.images, 64).map(str::to_owned)).filter(|_| !hidden);
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(30.0 + hover * 2.0));
    if img.is_some() {
        paint_art(app, ui, inner, img.as_deref(), 15, icon::USER);
    } else {
        let initial = if hidden { icon::USER.to_string() } else { app.me().and_then(|m| m.name().chars().next()).unwrap_or('?').to_uppercase().to_string() };
        theme::gradient_circle(ui.painter(), inner.center(), 15.0, pal.accent, pal.accent2);
        ui.painter().text(inner.center(), Align2::CENTER_CENTER, initial, if hidden { theme::regular(16.0) } else { theme::bold(14.0) }, pal.on_accent);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    egui::Popup::menu(&resp).width(240.0).show(|ui| {
        if let Some(me) = app.me() {
            ui.label(RichText::new(if hidden { "Hidden" } else { me.name() }).font(theme::bold(15.0)).color(pal.text));
            ui.label(RichText::new("Spotify account").small().color(pal.text_faint));
            ui.separator();
        }
        if menu_item(ui, icon::USER_CIRCLE, "Account & settings").clicked() {
            app.act(Action::Nav(Route::Settings));
            ui.close();
        }
        if menu_item(ui, icon::SHIELD_CHECK, "Privacy Shield").clicked() {
            app.act(Action::Nav(Route::Shield));
            ui.close();
        }
        if menu_item(ui, icon::KEYBOARD, "Keyboard shortcuts").clicked() {
            app.act(Action::OpenModal(|| Modal::Shortcuts));
            ui.close();
        }
        if menu_item(ui, icon::INFO, "About Rustify").clicked() {
            app.act(Action::Nav(Route::About));
            ui.close();
        }
        ui.separator();
        if menu_item(ui, icon::SIGN_OUT, "Log out").clicked() {
            app.act(Action::SignOut);
            ui.close();
        }
    });
}

fn banners(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let msg = match &app.player.poll_error {
        Some(e @ ApiError::Network(_)) => Some((icon::WIFI_SLASH, format!("You're offline. Rustify will reconnect automatically. ({})", e.detail()), pal.text_dim)),
        Some(ApiError::RateLimited(s)) => Some((icon::TIMER, format!("Spotify is rate-limiting requests. Retrying in {s}s."), pal.text_dim)),
        Some(e @ ApiError::Status { status: 403, .. }) => Some((icon::LOCK, e.to_string(), pal.danger)),
        _ => match app.store.me.as_ref().and_then(|p| p.ready()) {
            Some(Err(e)) if !e.is_offline() => Some((icon::WARNING_CIRCLE, e.to_string(), pal.danger)),
            _ => None,
        },
    };
    if let Some((glyph, text, color)) = msg {
        Frame::new()
            .fill(with_alpha(color, 0.12))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(14, 8))
            .outer_margin(Margin { left: 20, right: 20, top: 0, bottom: 6 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(glyph).color(color).size(16.0));
                    ui.label(RichText::new(text).color(pal.text));
                });
            });
    }
}

// ---------------------------------------------------------------------------------------------
// Player bar

fn player_bar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let full = ui.max_rect();
    let left_w = (full.width() * 0.3).min(380.0);
    let right_w = (full.width() * 0.3).min(380.0);
    let left = Rect::from_min_size(full.min, Vec2::new(left_w, full.height()));
    let right = Rect::from_min_max(Pos2::new(full.right() - right_w, full.top()), full.max);
    let center = Rect::from_min_max(Pos2::new(left.right() + 12.0, full.top()), Pos2::new(right.left() - 12.0, full.bottom()));

    let mut l = ui.new_child(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)));
    now_playing_info(app, &mut l);
    let mut c = ui.new_child(UiBuilder::new().max_rect(center).layout(Layout::top_down(Align::Center)));
    transport(app, &mut c, center.width().min(680.0));
    let mut r = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
    right_controls(app, &mut r);
    let _ = pal;
}

fn now_playing_info(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let Some(track) = app.player.item().cloned() else {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
        theme::draw_art_placeholder(ui.painter(), rect, 6, &pal, icon::MUSIC_NOTES);
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.add_space(14.0);
            let (title, sub) = if app.free_mode() {
                ("Nothing playing", "Pick a song to play it here")
            } else if !app.player.has_polled {
                ("Connecting to Spotify…", "")
            } else {
                ("Nothing playing", "Pick something, or choose a device")
            };
            ui.label(RichText::new(title).font(theme::semibold(14.0)).color(pal.text));
            ui.label(RichText::new(sub).small().color(pal.text_dim));
        });
        return;
    };
    let url = track.image(64).map(str::to_owned);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::click());
    ui.ctx().data_mut(|d| d.insert_temp(super::nowplaying::cover_spot(false), rect));
    paint_cover(app, ui, rect, url.as_deref(), 6);
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    if hover > 0.0 {
        ui.painter().rect_filled(rect, if app.s.market.has(Ext::Spin) { 28 } else { 6 }, with_alpha(Color32::BLACK, 0.45 * hover));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::ARROWS_OUT_SIMPLE, theme::regular(20.0), with_alpha(Color32::WHITE, hover));
    }
    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Expand (Now Playing)").clicked() {
        app.act(Action::SetOverlay(Overlay::NowPlaying));
    }
    ui.add_space(10.0);
    let text_w = ui.available_width() - 40.0;
    ui.vertical(|ui| {
        ui.set_max_width(text_w);
        ui.add_space(16.0);
        let title_r = link_label(ui, &pal, &track.name, theme::semibold(14.0), pal.text);
        if title_r.clicked() {
            if let Some(a) = track.album.as_ref().filter(|a| !a.id.is_empty()) {
                app.act(Action::Nav(Route::Album(a.id.clone())));
            } else if let Some(s) = &track.show {
                app.act(Action::Nav(Route::Show(s.id.clone())));
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if track.artists.is_empty() {
                ui.label(RichText::new(track.artist_line()).small().color(pal.text_dim));
            }
            for (i, a) in track.artists.iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new(", ").small().color(pal.text_dim));
                }
                if link_label(ui, &pal, &a.name, theme::regular(12.5), pal.text_dim).clicked() && !a.id.is_empty() {
                    app.act(Action::Nav(Route::Artist(a.id.clone())));
                }
            }
        });
    });
    let uri = track.uri.clone();
    let saved = app.store.is_saved(&uri);
    let busy = app.store.saved_busy.contains(&uri);
    if heart(ui, &pal, saved, busy, 18.0).clicked() && saved.is_some() && !busy {
        let save = !saved.unwrap_or(false);
        app.act(Action::SetSaved {
            uris: vec![uri],
            save,
            label: if save { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
            track: Some(Box::new(track)),
        });
    }
}

fn transport(app: &mut App, ui: &mut Ui, width: f32) {
    let pal = app.pal;
    let has = app.player.item().is_some();
    let st = app.player.state.clone();
    let dis = app.player.disallows();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let controls_w = 5.0 * 36.0 + 44.0;
        ui.add_space(((ui.available_width() - controls_w) / 2.0).max(0.0));
        ui.spacing_mut().item_spacing.x = 8.0;
        let shuffle_on = st.as_ref().is_some_and(|s| s.shuffle_state);
        let shuffle_tip = if st.as_ref().is_some_and(|s| s.smart_shuffle) { "Smart Shuffle is on" } else if shuffle_on { "Disable shuffle (Ctrl+S)" } else { "Enable shuffle (Ctrl+S)" };
        let r = icon_button(ui, &pal, icon::SHUFFLE, 18.0, shuffle_on, shuffle_tip);
        if r.clicked() && has && !dis.toggling_shuffle {
            app.act(Action::ToggleShuffle);
        }
        pending_dot(ui, &pal, r.rect, app.player.pending(CmdKind::Shuffle));
        if icon_button(ui, &pal, egui_phosphor::fill::SKIP_BACK, 20.0, false, "Previous (Ctrl+←)").clicked() && has {
            app.act(Action::Prev);
        }
        let playing = app.player.shown_playing();
        let pending = app.player.play_pending();
        if play_button(ui, &pal, 40.0, playing, pending).clicked() {
            app.act(Action::TogglePlay);
        }
        if icon_button(ui, &pal, egui_phosphor::fill::SKIP_FORWARD, 20.0, false, "Next (Ctrl+→)").clicked() && has {
            app.act(Action::Next);
        }
        let repeat = st.as_ref().map(|s| s.repeat_state.clone()).unwrap_or_default();
        let (glyph, tip) = match repeat.as_str() {
            "track" => (icon::REPEAT_ONCE, "Disable repeat (Ctrl+R)"),
            "context" => (icon::REPEAT, "Repeat this track (Ctrl+R)"),
            _ => (icon::REPEAT, "Repeat (Ctrl+R)"),
        };
        let r = icon_button(ui, &pal, glyph, 18.0, repeat == "track" || repeat == "context", tip);
        if r.clicked() && has {
            app.act(Action::CycleRepeat);
        }
        pending_dot(ui, &pal, r.rect, app.player.pending(CmdKind::Repeat));
    });
    ui.horizontal(|ui| {
        let dur = app.player.duration_ms();
        let prog = app.player.progress_ms();
        let time_w = 44.0;
        let bar_w = (width - time_w * 2.0 - 16.0).max(120.0);
        ui.add_space(((ui.available_width() - bar_w - time_w * 2.0 - 16.0) / 2.0).max(0.0));
        let shown = app.player.seek_drag.map(|f| (f * dur as f32) as u64).unwrap_or(prog);
        time_label(ui, &pal, &fmt_ms(shown), time_w, Align::Max);
        let frac = if dur > 0 { prog as f32 / dur as f32 } else { 0.0 };
        let out = bar(ui, &pal, Id::unique("seek"), frac, bar_w, has && !dis.seeking);
        app.player.seek_drag = out.dragging;
        if let Some(f) = out.committed {
            app.act(Action::SeekTo((f * dur as f32) as u64));
        }
        time_label(ui, &pal, &fmt_ms(dur), time_w, Align::Min);
    });
}

fn pending_dot(ui: &Ui, pal: &theme::Palette, rect: Rect, pending: bool) {
    if pending {
        let t = ui.input(|i| i.time) as f32;
        ui.painter().circle_stroke(rect.center(), rect.width() / 2.0 - 1.0, Stroke::new(1.0, with_alpha(pal.accent, 0.3 + 0.4 * (t * 6.0).sin().abs())));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }
}

fn time_label(ui: &mut Ui, pal: &theme::Palette, text: &str, w: f32, align: Align) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::hover());
    let (pos, anchor) = if align == Align::Max { (rect.right_center(), Align2::RIGHT_CENTER) } else { (rect.left_center(), Align2::LEFT_CENTER) };
    ui.painter().text(pos, anchor, text, theme::medium(11.5), pal.text_dim);
}

fn right_controls(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.spacing_mut().item_spacing.x = 2.0;
    let tidy = app.s.market.has(Ext::Declutter);
    if !tidy && icon_button(ui, &pal, icon::ARROWS_OUT_SIMPLE, 17.0, false, "Full-screen Now Playing").clicked() {
        app.act(Action::SetOverlay(Overlay::NowPlaying));
    }
    if !tidy && icon_button(ui, &pal, icon::PICTURE_IN_PICTURE, 17.0, false, "Mini player (Ctrl+M)").clicked() {
        app.act(Action::Mini(true));
    }
    // Volume
    // Free mode always knows its own volume, even before anything plays.
    let vol = if app.free_mode() { Some(app.player.volume_target.unwrap_or(app.local.volume)) } else { app.player.volume() };
    let supports = app.free_mode() || app.player.device().is_some_and(|d| d.supports_volume);
    volume_number(app, ui, vol, supports && vol.is_some());
    let v = vol.unwrap_or(0) as f32 / 100.0;
    let out = bar(ui, &pal, Id::unique("volume"), v, 96.0, supports && vol.is_some());
    if let Some(f) = out.dragging.or(out.committed) {
        app.player.set_volume((f * 100.0).round() as u32);
    }
    if out.hovered {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.5 && vol.is_some() {
            app.player.set_volume((vol.unwrap_or(0) as f32 + scroll * 0.15).clamp(0.0, 100.0) as u32);
        }
    }
    let vol_icon = match vol {
        None => icon::SPEAKER_SLASH,
        Some(0) => icon::SPEAKER_X,
        Some(v) if v < 40 => icon::SPEAKER_LOW,
        _ => icon::SPEAKER_HIGH,
    };
    let tip = if !supports && app.player.device().is_some() { "This device doesn't allow volume control".to_string() } else { format!("Volume {}% (M to mute)", vol.unwrap_or(0)) };
    if icon_button(ui, &pal, vol_icon, 18.0, false, &tip).clicked() {
        app.act(Action::ToggleMute);
    }
    // Devices
    let remote = app.player.device().is_some_and(|d| d.is_active);
    let dev_icon = app.player.device().map(|d| d.icon()).unwrap_or(icon::DEVICES);
    let dev_name = app.player.device().map(|d| d.name.clone()).unwrap_or_default();
    let tip = if dev_name.is_empty() { "Connect to a device".to_string() } else { format!("Playing on {dev_name}") };
    let dresp = icon_button(ui, &pal, dev_icon, 18.0, remote, &tip);
    if dresp.clicked()
        && let Some(sp) = app.sp.clone() {
            app.player.refresh_devices(&sp, ui.ctx());
        }
    egui::Popup::from_toggle_button_response(&dresp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(320.0)
        .show(|ui| nowplaying::device_list(app, ui));
    if icon_button(ui, &pal, icon::QUEUE, 18.0, app.side == Side::Queue, "Queue (Q)").clicked() {
        app.act(Action::ToggleSide(Side::Queue));
    }
    if icon_button(ui, &pal, icon::MICROPHONE_STAGE, 18.0, app.side == Side::Lyrics, "Lyrics (L)").clicked() {
        app.act(Action::ToggleSide(Side::Lyrics));
    }
    if !tidy && icon_button(ui, &pal, icon::SIDEBAR_SIMPLE, 18.0, app.side == Side::NowPlaying, "Now Playing view").clicked() {
        app.act(Action::ToggleSide(Side::NowPlaying));
    }
    if app.s.market.song_tools() && app.player.item().is_some() && icon_button(ui, &pal, icon::PUZZLE_PIECE, 18.0, app.market.loop_b.is_some(), "Song tools").clicked() {
        super::market::open_tools(app);
    }
    if app.player.sleep.is_some()
        && icon_button(ui, &pal, icon::MOON_STARS, 17.0, true, &sleep_label(app)).clicked() {
            app.act(Action::OpenModal(|| Modal::SleepTimer));
        }
}

/// Type an exact volume (0–100) right next to the slider. Enter applies, Esc cancels.
fn volume_number(app: &mut App, ui: &mut Ui, vol: Option<u32>, enabled: bool) {
    let pal = app.pal;
    let id = Id::unique("volume_number");
    let editing = app.volume_input.is_some();
    // The player bar's right side is laid out right-to-left: add "%" first so it sits after the box.
    ui.label(RichText::new("%").font(theme::medium(11.5)).color(pal.text_faint));
    let mut text = app.volume_input.clone().unwrap_or_else(|| vol.map(|v| v.to_string()).unwrap_or_else(|| "–".into()));
    let resp = ui.add_enabled(
        enabled,
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(30.0)
            .char_limit(3)
            .align(Align2::CENTER_CENTER)
            .font(theme::medium(12.5))
            .text_color(if editing { pal.text } else { pal.text_dim })
            .background_color(if editing { pal.surface_hover } else { Color32::TRANSPARENT })
            .margin(Margin::symmetric(2, 3)),
    );
    let resp = resp.on_hover_text("Type a volume from 0 to 100, then press Enter");
    if resp.gained_focus() {
        // Start with the current value selected-equivalent: clear it so typing replaces it.
        app.volume_input = Some(String::new());
        return;
    }
    if resp.has_focus() {
        text.retain(|c| c.is_ascii_digit());
        app.volume_input = Some(text.clone());
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.volume_input = None;
            ui.memory_mut(|m| m.surrender_focus(id));
        }
    }
    if resp.lost_focus() {
        let commit = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if commit
            && let Ok(v) = text.trim().parse::<u32>() {
                app.player.set_volume(v.min(100));
            }
        app.volume_input = None;
    }
}

pub fn sleep_label(app: &App) -> String {
    match &app.player.sleep {
        Some(crate::player::SleepTimer::At(t)) => {
            let left = t.saturating_duration_since(std::time::Instant::now()).as_secs();
            format!("Sleep timer: {}:{:02} left", left / 60, left % 60)
        }
        Some(crate::player::SleepTimer::EndOfTrack(_)) => "Sleep timer: end of this track".into(),
        None => "Sleep timer".into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Toasts

pub fn toasts(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    app.toasts.retain(|t| t.at.elapsed().as_secs_f32() < if t.kind == ToastKind::Error { 7.0 } else { 4.0 });
    if app.toasts.is_empty() {
        return;
    }
    let screen = ctx.content_rect();
    let bottom = if app.sp.is_some() && !app.mini { screen.bottom() - 108.0 } else { screen.bottom() - 24.0 };
    let mut y = bottom;
    let mut dismiss = None;
    for (i, t) in app.toasts.iter().enumerate().rev() {
        let age = t.at.elapsed().as_secs_f32();
        let life = if t.kind == ToastKind::Error { 7.0 } else { 4.0 };
        let a = (age / 0.18).min(1.0).min(((life - age) / 0.3).max(0.0));
        let (glyph, color) = match t.kind {
            ToastKind::Info => (icon::INFO, pal.text),
            ToastKind::Success => (icon::CHECK_CIRCLE, pal.accent_mid()),
            ToastKind::Error => (icon::WARNING_CIRCLE, pal.danger),
        };
        let resp = egui::Area::new(Id::unique(("toast", i)))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, y - screen.bottom() + (1.0 - a) * 12.0))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                Frame::new()
                    .fill(pal.text)
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(16, 11))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) })
                    .show(ui, |ui| {
                        ui.set_max_width(520.0);
                        ui.horizontal(|ui| {
                            let c = if t.kind == ToastKind::Info { pal.bg } else { color };
                            ui.label(RichText::new(glyph).size(17.0).color(theme::lerp_color(c, pal.bg, 0.25)));
                            ui.add(egui::Label::new(RichText::new(&t.text).font(theme::medium(13.5)).color(pal.bg)).wrap());
                        });
                    });
            })
            .response;
        if resp.clicked() {
            dismiss = Some(i);
        }
        y -= resp.rect.height() + 8.0;
    }
    if let Some(i) = dismiss {
        app.toasts.remove(i);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
}

// ---------------------------------------------------------------------------------------------
// Mini player

pub fn mini_player(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let rect = ui.max_rect();
    let drag = ui.interact(rect, Id::unique("mini_drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    // Cover-coloured, softly moving background (same as full screen).
    super::nowplaying::backdrop(app, ui, rect);

    // Mouse wheel anywhere: volume, with a brief readout.
    let wheel: f32 = ui.input(|i| i.raw.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.y } else { 0.0 }).sum());
    if wheel.abs() > 0.01 && ui.rect_contains_pointer(rect) {
        app.act(Action::VolumeBy(if wheel > 0.0 { 5 } else { -5 }));
        let now = ui.input(|i| i.time);
        ui.ctx().data_mut(|d| d.insert_temp(Id::unique("mini_vol_at"), now));
    }

    // Entrance (and layout switch): fade and rise.
    let t = if app.s.animations { (app.mini_at.elapsed().as_secs_f32() / 0.35).min(1.0) } else { 1.0 };
    let ease = 1.0 - (1.0 - t).powi(3);
    if t < 1.0 {
        app.wants_fast = true;
    }
    let lift = (1.0 - ease) * 10.0;
    let mut root = ui.new_child(UiBuilder::new().max_rect(rect.translate(Vec2::new(0.0, lift))));
    root.set_opacity(ease);
    let ui = &mut root;
    let rect = rect.translate(Vec2::new(0.0, lift));

    let track = app.player.item().cloned();
    let white = Color32::WHITE;
    let dim = with_alpha(white, 0.72);
    let pad = 14.0;
    let card = app.s.mini_card;

    // Artwork and the text column.
    let (art, text_x, text_w, text_top) = if card {
        // Room below the cover: title, artist, lyric, progress and controls (~200 px).
        let side = (rect.width() - pad * 2.0).min(rect.height() - pad - 26.0 - 206.0).max(120.0);
        let art = Rect::from_min_size(Pos2::new(rect.center().x - side / 2.0, rect.top() + pad + 26.0), Vec2::splat(side));
        (art, rect.left() + pad + 4.0, rect.width() - pad * 2.0 - 8.0, art.bottom() + 14.0)
    } else {
        let side = rect.height() - pad * 2.0;
        let art = Rect::from_min_size(rect.min + Vec2::splat(pad), Vec2::splat(side));
        (art, art.right() + 14.0, rect.right() - art.right() - 14.0 - 104.0, art.top() + 2.0)
    };
    for k in 0..4 {
        ui.painter().rect_filled(art.translate(Vec2::new(0.0, 6.0 + k as f32 * 2.0)).expand(k as f32 * 2.0), 12, Color32::from_black_alpha(18));
    }
    paint_art(app, ui, art, track.as_ref().and_then(|t| t.image(if card { 640 } else { 300 })), if card { 14 } else { 10 }, icon::MUSIC_NOTES);

    let title = track.as_ref().map(|t| t.name.clone()).unwrap_or_else(|| "Nothing playing".into());
    let artist = track.as_ref().map(|t| t.artist_line()).unwrap_or_default();
    let (tf, af) = if card { (theme::black(18.0), theme::medium(13.5)) } else { (theme::black(16.0), theme::medium(12.5)) };
    let p = ui.painter().clone();
    let g = truncate_galley(ui, &title, tf.clone(), white, text_w, &p.layout_no_wrap(title.clone(), tf.clone(), white));
    p.galley(Pos2::new(text_x, text_top), g, white);
    let g = truncate_galley(ui, &artist, af.clone(), dim, text_w, &p.layout_no_wrap(artist.clone(), af.clone(), dim));
    p.galley(Pos2::new(text_x, text_top + if card { 26.0 } else { 22.0 }), g, dim);

    // Live lyric line: the new line slides up as the old one leaves.
    let lyric_rect = Rect::from_min_size(Pos2::new(text_x, text_top + if card { 50.0 } else { 42.0 }), Vec2::new(text_w, 20.0));
    if let Some(t) = track.as_ref().filter(|t| !t.is_episode() && !t.preview && app.s.lyrics_enabled) {
        app.lyrics_wanted = true;
        if let Some(Some(Ok(crate::lyrics::Lyrics::Synced(lines)))) = app.lyrics.as_ref().filter(|(id, _)| *id == t.uri).map(|(_, p)| p.ready()) {
            let pos = crate::ui::nowplaying::lyric_pos(app);
            let cur = crate::lyrics::current_line(lines, pos);
            let text_of = |i: Option<usize>| match i {
                Some(i) if !lines[i].text.trim().is_empty() => lines[i].text.clone(),
                Some(_) => "♪".to_string(),
                None => String::new(),
            };
            let key = Id::unique("mini_lyric");
            let now = ui.input(|i| i.time);
            let (shown, prev, at) = ui.ctx().data(|d| d.get_temp::<(Option<usize>, Option<usize>, f64)>(key)).unwrap_or((cur, cur, -9.0));
            let (prev, at) = if shown != cur { (shown, now) } else { (prev, at) };
            ui.ctx().data_mut(|d| d.insert_temp(key, (cur, prev, at)));
            let k = if app.s.animations { ((now - at) / 0.35).clamp(0.0, 1.0) as f32 } else { 1.0 };
            let k = 1.0 - (1.0 - k).powi(3);
            if k < 1.0 {
                app.wants_fast = true;
            }
            let lp = ui.painter().with_clip_rect(lyric_rect.expand2(Vec2::new(0.0, 2.0)));
            let font = theme::bold(if card { 14.0 } else { 12.5 });
            for (text, a, dy) in [(text_of(prev), 1.0 - k, -k * 18.0), (text_of(cur), k, (1.0 - k) * 18.0)] {
                if text.is_empty() || a <= 0.01 {
                    continue;
                }
                let c = with_alpha(white, 0.92 * a);
                let g = truncate_galley(ui, &text, font.clone(), c, text_w, &lp.layout_no_wrap(text.clone(), font.clone(), c));
                lp.galley(lyric_rect.min + Vec2::new(0.0, dy), g, c);
            }
        }
    }

    // Progress with times.
    let dur = app.player.duration_ms();
    let prog = app.player.progress_ms();
    let bar_rect = if card {
        Rect::from_min_size(Pos2::new(text_x, lyric_rect.bottom() + 12.0), Vec2::new(text_w, 18.0))
    } else {
        Rect::from_min_size(Pos2::new(text_x, art.bottom() - 18.0), Vec2::new(rect.right() - text_x - pad, 18.0))
    };
    let mut b = ui.new_child(UiBuilder::new().max_rect(bar_rect).layout(Layout::left_to_right(Align::Center)));
    b.spacing_mut().item_spacing.x = 8.0;
    let shown = app.player.seek_drag.map(|f| (f * dur as f32) as u64).unwrap_or(prog);
    b.label(RichText::new(fmt_ms(shown)).font(theme::medium(10.5)).color(dim));
    let w = b.available_width() - 40.0;
    let out = bar(&mut b, &pal, Id::unique("mini_seek"), if dur > 0 { prog as f32 / dur as f32 } else { 0.0 }, w, track.is_some() && !app.player.disallows().seeking);
    app.player.seek_drag = out.dragging;
    if let Some(f) = out.committed {
        app.act(Action::SeekTo((f * dur as f32) as u64));
    }
    b.label(RichText::new(fmt_ms(dur)).font(theme::medium(10.5)).color(dim));

    // Transport.
    let row_w = 4.0 * 34.0 + 44.0;
    let ctrl = if card {
        Rect::from_min_size(Pos2::new(rect.center().x - row_w / 2.0, bar_rect.bottom() + 8.0), Vec2::new(row_w, 44.0))
    } else {
        Rect::from_min_size(Pos2::new(text_x - 6.0, art.bottom() - 62.0), Vec2::new(row_w + 20.0, 40.0))
    };
    let mut c = ui.new_child(UiBuilder::new().max_rect(ctrl).layout(Layout::left_to_right(Align::Center)));
    c.spacing_mut().item_spacing.x = 4.0;
    if let Some(t) = &track {
        let saved = app.store.is_saved(&t.uri);
        let busy = app.store.saved_busy.contains(&t.uri);
        if card && heart(&mut c, &pal, saved, busy, 16.0).clicked() && saved.is_some() && !busy {
            app.act(Action::SetSaved {
                uris: vec![t.uri.clone()],
                save: !saved.unwrap_or(false),
                label: if saved != Some(true) { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
                track: Some(Box::new(t.clone())),
            });
        }
    }
    if icon_button(&mut c, &pal, egui_phosphor::fill::SKIP_BACK, 17.0, false, "Previous").clicked() {
        app.act(Action::Prev);
    }
    let pending = app.player.play_pending();
    if play_button(&mut c, &pal, if card { 42.0 } else { 36.0 }, app.player.shown_playing(), pending).clicked() {
        app.act(Action::TogglePlay);
    }
    if icon_button(&mut c, &pal, egui_phosphor::fill::SKIP_FORWARD, 17.0, false, "Next").clicked() {
        app.act(Action::Next);
    }
    if let Some(t) = track.as_ref().filter(|_| !card) {
        let saved = app.store.is_saved(&t.uri);
        let busy = app.store.saved_busy.contains(&t.uri);
        if heart(&mut c, &pal, saved, busy, 16.0).clicked() && saved.is_some() && !busy {
            app.act(Action::SetSaved {
                uris: vec![t.uri.clone()],
                save: !saved.unwrap_or(false),
                label: if saved != Some(true) { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
                track: Some(Box::new(t.clone())),
            });
        }
    }

    // Window buttons, top right: pin, layout, back to the full window. Brighter on hover.
    let hover = anim(ui, Id::unique("mini_hover"), ui.rect_contains_pointer(rect));
    let tools = Rect::from_min_size(Pos2::new(rect.right() - 6.0 - 3.0 * 30.0, rect.top() + 6.0), Vec2::new(3.0 * 30.0, 28.0));
    let mut e = ui.new_child(UiBuilder::new().max_rect(tools).layout(Layout::right_to_left(Align::Center)));
    e.set_opacity(0.55 + 0.45 * hover);
    e.spacing_mut().item_spacing.x = 2.0;
    if icon_button(&mut e, &pal, icon::ARROWS_OUT_SIMPLE, 14.0, false, "Back to full player (Ctrl+M)").clicked() {
        app.act(Action::Mini(false));
    }
    let (glyph, tip) = if card { (icon::RECTANGLE, "Compact layout") } else { (icon::SQUARE_HALF, "Large artwork layout") };
    if icon_button(&mut e, &pal, glyph, 14.0, false, tip).clicked() {
        app.act(Action::MiniLayout);
    }
    let (glyph, tip) = if app.s.mini_pinned { (icon::PUSH_PIN, "Unpin (stop staying on top)") } else { (icon::PUSH_PIN_SLASH, "Pin on top of other windows") };
    if icon_button(&mut e, &pal, glyph, 14.0, app.s.mini_pinned, tip).clicked() {
        app.act(Action::MiniPin);
    }

    // Volume readout after a wheel turn.
    let since = ui.input(|i| i.time) - ui.ctx().data(|d| d.get_temp::<f64>(Id::unique("mini_vol_at"))).unwrap_or(-9.0);
    if since < 1.4 {
        let a = (((1.4 - since) / 0.3).min(1.0)) as f32;
        app.wants_anim = true;
        let vol = app.player.volume().unwrap_or(0);
        let text = format!("{}  {vol}%", icon::SPEAKER_HIGH);
        let g = ui.painter().layout_no_wrap(text, theme::semibold(12.5), with_alpha(white, a));
        let r = Rect::from_center_size(art.center(), g.size() + Vec2::new(20.0, 10.0));
        ui.painter().rect_filled(r, 12, Color32::from_black_alpha((150.0 * a) as u8));
        ui.painter().galley(r.min + Vec2::new(10.0, 5.0), g, white);
    }
}

/// A small window: the side panel floats over the right of the page.
fn floating_side_panel(app: &mut App, ui: &mut Ui, page: Rect) {
    let rect = Rect::from_min_max(Pos2::new(page.right() - 330.0_f32.min(page.width() * 0.6), page.top()), page.max);
    egui::Area::new(Id::unique("side_panel_float"))
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            ui.painter().rect_filled(r.expand(4.0).translate(Vec2::new(-3.0, 4.0)), 16, Color32::from_black_alpha(90));
            let mut c = ui.new_child(UiBuilder::new().max_rect(r));
            c.set_clip_rect(r);
            nowplaying::side_panel(app, &mut c);
        });
}
