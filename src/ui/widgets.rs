//! Rustify's component library: custom-painted, animated widgets with one visual language.

use crate::app::App;
use crate::theme::{self, with_alpha, Palette};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2,
};
use egui_phosphor::regular as icon;
use std::time::Instant;

pub fn anim(ui: &Ui, id: Id, on: bool) -> f32 {
    ui.ctx().animate_bool_with_time(id, on, ui.style().animation_time)
}

/// Circular-hover icon button. `active` tints it with the accent and adds an indicator dot.
pub fn icon_button(ui: &mut Ui, pal: &Palette, glyph: &str, size: f32, active: bool, tooltip: &str) -> Response {
    let side = size + 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let press = if resp.is_pointer_button_down_on() { 0.9 } else { 1.0 };
    let p = ui.painter();
    if hover > 0.0 {
        p.circle_filled(rect.center(), side / 2.0, with_alpha(pal.text, 0.07 * hover));
    }
    let base = if active { pal.accent_mid() } else { pal.text_dim };
    let color = if active { base } else { theme::lerp_color(base, pal.text, hover) };
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, theme::regular(size * press), color);
    if active {
        p.circle_filled(rect.center_bottom() - Vec2::new(0.0, 2.0), 2.0, base);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

/// Plain icon button without circular hover (for compact rows).
pub fn ghost_icon(ui: &mut Ui, pal: &Palette, glyph: &str, size: f32, color: Option<Color32>, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 8.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let c = color.unwrap_or_else(|| theme::lerp_color(pal.text_dim, pal.text, hover));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, theme::regular(size), c);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

/// Filled heart when saved, outline otherwise. `busy` while Spotify confirms.
pub fn heart(ui: &mut Ui, pal: &Palette, saved: Option<bool>, busy: bool, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 8.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let on = saved.unwrap_or(false);
    let pop = anim(ui, resp.id.with("pop"), on);
    let p = ui.painter();
    let scale = 1.0 + 0.18 * (pop * std::f32::consts::PI).sin();
    if on {
        p.text(rect.center(), Align2::CENTER_CENTER, egui_phosphor::fill::HEART, theme::icon_fill(size * scale), pal.accent_mid());
    } else {
        let c = theme::lerp_color(pal.text_dim, pal.text, hover);
        p.text(rect.center(), Align2::CENTER_CENTER, icon::HEART, theme::regular(size), c);
    }
    if busy {
        let t = ui.input(|i| i.time) as f32;
        p.circle_stroke(rect.center(), size * 0.75, Stroke::new(1.0, with_alpha(pal.accent, 0.3 + 0.3 * (t * 6.0).sin().abs())));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }
    let tip = match saved {
        Some(true) => "Remove from Your Library",
        Some(false) => "Save to Your Library",
        None => "Checking…",
    };
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip)
}

/// The signature accent-gradient play button.
pub fn play_button(ui: &mut Ui, pal: &Palette, size: f32, playing: bool, pending: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_play_button(ui, pal, rect, &resp, playing, pending);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if playing { "Pause" } else { "Play" })
}

pub fn paint_play_button(ui: &Ui, pal: &Palette, rect: Rect, resp: &Response, playing: bool, pending: bool) {
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let press = if resp.is_pointer_button_down_on() { 0.94 } else { 1.0 };
    let r = rect.width() / 2.0 * (1.0 + 0.05 * hover) * press;
    let p = ui.painter();
    p.circle_filled(rect.center() + Vec2::new(0.0, 3.0), r, Color32::from_black_alpha(70));
    theme::gradient_circle(p, rect.center(), r, pal.accent, pal.accent2);
    let glyph = if playing { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY };
    let nudge = if playing { 0.0 } else { r * 0.06 };
    p.text(
        rect.center() + Vec2::new(nudge, 0.0),
        Align2::CENTER_CENTER,
        glyph,
        theme::icon_fill(r * 0.92),
        pal.on_accent,
    );
    if pending {
        let t = ui.input(|i| i.time) as f32;
        let a0 = t * 5.0;
        let pts: Vec<Pos2> = (0..=24)
            .map(|i| rect.center() + Vec2::angled(a0 + i as f32 / 24.0 * 1.6) * (r + 3.5))
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0, pal.text)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }
}

/// Rounded pill button: primary uses the accent gradient, secondary is an outline.
pub fn pill(ui: &mut Ui, pal: &Palette, text: &str, primary: bool) -> Response {
    let font = theme::semibold(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), pal.text);
    let size = Vec2::new(galley.size().x + 36.0, 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let p = ui.painter();
    let rr = CornerRadius::same(19);
    let rect2 = rect.expand(hover * 1.5);
    if primary {
        theme::gradient_rounded(ui.ctx(), p, rect2, rr, pal.accent, pal.accent2, Vec2::new(1.0, 0.4));
        p.text(rect.center(), Align2::CENTER_CENTER, text, font, pal.on_accent);
    } else {
        p.rect_stroke(rect2, rr, Stroke::new(1.0, theme::lerp_color(pal.text_faint, pal.text, hover)), StrokeKind::Inside);
        p.text(rect.center(), Align2::CENTER_CENTER, text, font, pal.text);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Paint the outside of a rounded rect's corners with `bg` (cheap rounded clipping for meshes).
pub fn mask_corners(p: &egui::Painter, rect: Rect, r: f32, bg: Color32) {
    mask_corners_with(p, rect, r, |_| bg);
}

/// Like `mask_corners`, for a background that changes colour (e.g. the page's header wash).
pub fn mask_corners_with(p: &egui::Painter, rect: Rect, r: f32, bg_at: impl Fn(Pos2) -> Color32) {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0);
    for (corner, sx, sy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.right_bottom(), -1.0, -1.0),
        (rect.left_bottom(), 1.0, -1.0),
    ] {
        let center = corner + Vec2::new(sx * r, sy * r);
        let mut pts = vec![corner];
        let steps = 8;
        for i in 0..=steps {
            let t = i as f32 / steps as f32 * std::f32::consts::FRAC_PI_2;
            let (dx, dy) = (-sx * t.cos(), -sy * t.sin());
            pts.push(center + Vec2::new(dx * r, dy * r));
        }
        p.add(egui::Shape::convex_polygon(pts, bg_at(corner), Stroke::NONE));
    }
}

pub fn chip(ui: &mut Ui, pal: &Palette, text: &str, selected: bool) -> Response {
    let font = theme::medium(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), pal.text);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 26.0, 32.0), Sense::click());
    let sel = anim(ui, resp.id.with("s"), selected);
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    let p = ui.painter();
    let bg = theme::lerp_color(theme::lerp_color(pal.surface, pal.surface_hover, hover), pal.text, sel);
    p.rect_filled(rect, CornerRadius::same(16), bg);
    p.text(rect.center(), Align2::CENTER_CENTER, text, font, theme::lerp_color(pal.text, pal.bg, sel));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// iOS-style switch. Returns true when toggled.
pub fn switch(ui: &mut Ui, pal: &Palette, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = anim(ui, resp.id, *on);
    let p = ui.painter();
    let bg = theme::lerp_color(pal.surface_hover, pal.accent, t);
    p.rect_filled(rect, CornerRadius::same(11), bg);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    p.circle_filled(Pos2::new(x, rect.center().y), 8.0, if *on { pal.on_accent } else { pal.text });
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Thin progress/volume bar. Returns (value being dragged, value released/clicked).
pub struct BarOut {
    pub dragging: Option<f32>,
    pub committed: Option<f32>,
    pub hovered: bool,
}

pub fn bar(ui: &mut Ui, pal: &Palette, id: Id, value: f32, width: f32, enabled: bool) -> BarOut {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense);
    let hovered = resp.hovered() || resp.dragged();
    let h = anim(ui, id.with("h"), hovered && enabled);
    let pos_value = |pos: Pos2| ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let mut out = BarOut { dragging: None, committed: None, hovered };
    if resp.dragged() {
        out.dragging = resp.interact_pointer_pos().map(pos_value);
    }
    if resp.drag_stopped() || resp.clicked() {
        out.committed = resp.interact_pointer_pos().map(pos_value);
    }
    let shown = out.dragging.unwrap_or(value).clamp(0.0, 1.0);
    use std::sync::atomic::Ordering::Relaxed;
    let cat = crate::market::CAT_BAR.load(Relaxed) && id != Id::unique("volume");
    let thickness = if cat { 10.0 } else if crate::market::THICK_BARS.load(Relaxed) { 9.0 + h } else { 4.0 + 1.5 * h };
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), thickness));
    let p = ui.painter();
    let r = CornerRadius::same((thickness / 2.0) as u8 + 1);
    p.rect_filled(track, r, with_alpha(pal.text, 0.18));
    let filled = Rect::from_min_max(track.min, Pos2::new(track.left() + track.width() * shown, track.bottom()));
    if cat {
        super::market::rainbow_cat(ui, track, filled.right());
    } else if filled.width() > 0.5 {
        if h > 0.0 {
            p.rect_filled(filled, r, theme::lerp_color(pal.text, pal.accent, h));
        } else {
            p.rect_filled(filled, r, pal.text);
        }
    }
    if h > 0.01 && !cat {
        p.circle_filled(Pos2::new(filled.right(), track.center().y), (6.0 * h).max(thickness * 0.7 * h), pal.text);
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    out
}

/// Draw artwork into `rect` (or a placeholder) and record it for texture GC.
pub fn paint_art(app: &mut App, ui: &Ui, rect: Rect, url: Option<&str>, radius: u8, placeholder: &str) {
    let pal = app.pal;
    match url {
        Some(u) if app.shield.settings.read().load_artwork => {
            app.art_seen.insert(u.to_string(), Instant::now());
            let img = egui::Image::new(u).corner_radius(radius).show_loading_spinner(false);
            match img.load_for_size(ui.ctx(), rect.size()) {
                Ok(egui::load::TexturePoll::Ready { .. }) => {
                    // Fade in once loaded.
                    let t = ui.ctx().animate_bool_with_time(Id::unique(("art", u)), true, 0.25);
                    if t < 1.0 {
                        theme::draw_art_placeholder(ui.painter(), rect, radius, &pal, placeholder);
                    }
                    img.tint(Color32::from_white_alpha((t * 255.0) as u8)).paint_at(ui, rect);
                }
                Ok(_) => {
                    let t = ui.input(|i| i.time) as f32;
                    theme::draw_art_placeholder(ui.painter(), rect, radius, &pal, "");
                    ui.painter().rect_filled(rect, radius, with_alpha(pal.text, 0.03 + 0.03 * (t * 3.0).sin().abs()));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                }
                Err(_) => theme::draw_art_placeholder(ui.painter(), rect, radius, &pal, placeholder),
            }
        }
        _ => theme::draw_art_placeholder(ui.painter(), rect, radius, &pal, placeholder),
    }
}

/// The playing song's cover: a record that turns while it plays, when that look is on.
pub fn paint_cover(app: &mut App, ui: &Ui, rect: Rect, url: Option<&str>, radius: u8) {
    if !app.s.market.has(crate::market::Ext::Spin) {
        return paint_art(app, ui, rect, url, radius, icon::MUSIC_NOTES);
    }
    let r = rect.width() / 2.0;
    let c = rect.center();
    let pic = url.filter(|_| app.shield.settings.read().load_artwork).and_then(|u| {
        app.art_seen.insert(u.to_string(), Instant::now());
        match egui::Image::new(u).load_for_size(ui.ctx(), rect.size()) {
            Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture.id),
            _ => None,
        }
    });
    let Some(tex) = pic else {
        return paint_art(app, ui, rect, url, r.min(255.0) as u8, icon::MUSIC_NOTES);
    };
    if app.player.is_playing() && app.s.animations && ui.input(|i| i.viewport().focused.unwrap_or(true)) {
        app.wants_anim = true;
    }
    let p = ui.painter();
    let white = Color32::WHITE;
    let mut m = egui::Mesh::with_texture(tex);
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: Pos2::new(0.5, 0.5), color: white });
    const N: u32 = 72;
    for i in 0..=N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let uv = Vec2::angled(a - app.market.turn) * 0.5;
        m.vertices.push(egui::epaint::Vertex { pos: c + Vec2::angled(a) * (r - 0.5), uv: Pos2::new(0.5, 0.5) + uv, color: white });
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    p.add(m);
    // A smooth edge, a few grooves and the hole.
    p.circle_stroke(c, r - 0.5, egui::Stroke::new(1.5, Color32::from_black_alpha(150)));
    for k in [0.94, 0.82, 0.7, 0.58] {
        p.circle_stroke(c, r * k, egui::Stroke::new(1.0, Color32::from_black_alpha(28)));
    }
    p.circle_filled(c, r * 0.17, Color32::from_black_alpha(190));
    p.circle_filled(c, r * 0.05, with_alpha(app.pal.text, 0.85));
}

pub struct CardOut {
    pub open: bool,
    pub play: bool,
    pub response: Response,
}

/// Media card with hover lift and a play button that rises into view.
pub fn card(
    app: &mut App,
    ui: &mut Ui,
    id: Id,
    url: Option<&str>,
    title: &str,
    subtitle: &str,
    circle: bool,
    width: f32,
    playing: bool,
) -> CardOut {
    let pal = app.pal;
    let pad = 10.0;
    let art_size = width - pad * 2.0;
    let height = width + 46.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    let hover = anim(ui, id.with("h"), ui.rect_contains_pointer(rect));
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), theme::lerp_color(with_alpha(pal.surface, 0.0), pal.surface, hover));
    let art_rect = Rect::from_min_size(rect.min + Vec2::splat(pad), Vec2::splat(art_size));
    let radius = if circle { (art_size / 2.0) as u8 } else { app.s.art_corners.radius(art_size) };
    if hover > 0.0 {
        p.rect_filled(
            art_rect.translate(Vec2::new(0.0, 6.0)).shrink(6.0),
            radius,
            Color32::from_black_alpha((90.0 * hover) as u8),
        );
    }
    paint_art(app, ui, art_rect, url, radius, if circle { icon::USER } else { icon::MUSIC_NOTES });
    let p = ui.painter();
    let text_w = width - pad * 2.0;
    let title_g = p.layout(title.to_string(), theme::semibold(14.0), pal.text, text_w);
    let title_g = truncate_galley(ui, title, theme::semibold(14.0), pal.text, text_w, &title_g);
    p.galley(Pos2::new(rect.left() + pad, art_rect.bottom() + 8.0), title_g, pal.text);
    let sub_g = truncate_galley(ui, subtitle, theme::regular(12.5), pal.text_dim, text_w, &p.layout(subtitle.to_string(), theme::regular(12.5), pal.text_dim, text_w));
    p.galley(Pos2::new(rect.left() + pad, art_rect.bottom() + 28.0), sub_g, pal.text_dim);

    // Play button: slides up and fades in on hover; stays visible while this item plays.
    let show = hover.max(if playing { 1.0 } else { 0.0 });
    let mut play = false;
    if show > 0.01 {
        let s = 46.0;
        let center = art_rect.right_bottom() - Vec2::new(s / 2.0 + 8.0, s / 2.0 + 8.0 - (1.0 - show) * 10.0);
        let prect = Rect::from_center_size(center, Vec2::splat(s));
        let presp = ui.interact(prect, id.with("play"), Sense::click());
        let mut painter_ui = ui.new_child(UiBuilder::new().max_rect(prect));
        painter_ui.set_opacity(show);
        paint_play_button(&painter_ui, &pal, prect, &presp, playing, false);
        play = presp.clicked();
    }
    CardOut { open: resp.clicked() && !play, play, response: resp.on_hover_cursor(CursorIcon::PointingHand) }
}

/// Single-line ellipsis truncation of a galley.
pub fn truncate_galley(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
    galley: &std::sync::Arc<egui::Galley>,
) -> std::sync::Arc<egui::Galley> {
    if galley.rows.len() <= 1 && galley.size().x <= width {
        return galley.clone();
    }
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// Lay out `n` cards in a responsive grid; `f(ui, index, card_width)`.
pub fn grid(ui: &mut Ui, n: usize, min_width: f32, mut f: impl FnMut(&mut Ui, usize, f32)) {
    let avail = ui.available_width();
    let gap = 8.0;
    let cols = (((avail + gap) / (min_width + gap)).floor() as usize).max(1);
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    for row in 0..n.div_ceil(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..cols {
                let i = row * cols + c;
                if i < n {
                    f(ui, i, w);
                }
            }
        });
        ui.add_space(4.0);
    }
}

/// How many cards fit in one row (for single-row "shelves").
pub fn shelf_count(ui: &Ui, min_width: f32) -> usize {
    let gap = 8.0;
    (((ui.available_width() + gap) / (min_width + gap)).floor() as usize).max(1)
}

pub fn section_title(ui: &mut Ui, pal: &Palette, title: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::bold(22.0)).color(pal.text));
        if let Some(a) = action {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(egui::Label::new(RichText::new(a).font(theme::semibold(13.0)).color(pal.text_dim)).sense(Sense::click()));
                if r.hovered() {
                    ui.painter().line_segment([r.rect.left_bottom(), r.rect.right_bottom()], Stroke::new(1.0, pal.text_dim));
                }
                clicked = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
            });
        }
    });
    ui.add_space(6.0);
    clicked
}

pub fn loading(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(54.0), Sense::hover());
        let t = ui.input(|i| i.time) as f32;
        theme::draw_logo(ui.painter(), rect.center(), 24.0, Some(t * 0.9));
        ui.add_space(12.0);
        ui.label(RichText::new(text).color(pal.text_dim));
    });
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

/// A skeleton list while data loads.
pub fn skeleton_rows(ui: &mut Ui, pal: &Palette, n: usize, row_h: f32) {
    let t = ui.input(|i| i.time) as f32;
    for i in 0..n {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
        let a = 0.04 + 0.03 * ((t * 2.5 - i as f32 * 0.3).sin() * 0.5 + 0.5);
        let p = ui.painter();
        let art = Rect::from_min_size(rect.min + Vec2::new(48.0, 8.0), Vec2::splat(row_h - 16.0));
        p.rect_filled(art, 4, with_alpha(pal.text, a));
        let line = |y: f32, w: f32| Rect::from_min_size(Pos2::new(art.right() + 12.0, rect.top() + y), Vec2::new(w, 10.0));
        p.rect_filled(line(row_h * 0.3, 180.0 + (i % 3) as f32 * 40.0), 4, with_alpha(pal.text, a));
        p.rect_filled(line(row_h * 0.58, 110.0), 4, with_alpha(pal.text, a * 0.7));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

pub fn empty_state(ui: &mut Ui, pal: &Palette, glyph: &str, title: &str, body: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 36.0, pal.surface);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, theme::regular(30.0), pal.accent_mid());
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(theme::bold(20.0)).color(pal.text));
        ui.add_space(4.0);
        ui.label(RichText::new(body).color(pal.text_dim));
    });
}

/// Error panel with a retry button. Returns true when retry was clicked.
pub fn error_state(ui: &mut Ui, pal: &Palette, message: &str) -> bool {
    let mut retry = false;
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 32.0, with_alpha(pal.danger, 0.12));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::WARNING_CIRCLE, theme::regular(28.0), pal.danger);
        ui.add_space(12.0);
        ui.label(RichText::new("Something went wrong").font(theme::bold(18.0)).color(pal.text));
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(message).color(pal.text_dim)).wrap());
        ui.add_space(14.0);
        retry = pill(ui, pal, "Try again", false).clicked();
    });
    retry
}

/// Search-style text field with a leading icon and a clear button.
pub fn search_field(ui: &mut Ui, pal: &Palette, text: &mut String, hint: &str, width: f32, id: Id) -> Response {
    let frame = egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::symmetric(12, 6));
    let mut out = None;
    frame.show(ui, |ui| {
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::MAGNIFYING_GLASS).size(17.0).color(pal.text_dim));
            let w = ui.available_width() - if text.is_empty() { 0.0 } else { 26.0 };
            let r = ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .hint_text(RichText::new(hint).color(pal.text_faint))
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(egui::Margin::symmetric(0, 4))
                    .font(theme::regular(14.5))
                    .text_color(pal.text)
                    .desired_width(w),
            );
            if !text.is_empty() && ghost_icon(ui, pal, icon::X, 14.0, None, "Clear").clicked() {
                text.clear();
                r.request_focus();
            }
            out = Some(r);
        });
    });
    out.unwrap()
}

pub fn text_field(ui: &mut Ui, pal: &Palette, text: &mut String, hint: &str, multiline: bool) -> Response {
    let edit = if multiline { egui::TextEdit::multiline(text).desired_rows(3) } else { egui::TextEdit::singleline(text) };
    ui.add(
        edit.hint_text(RichText::new(hint).color(pal.text_faint))
            .font(theme::regular(14.0))
            .text_color(pal.text)
            .margin(egui::Margin::symmetric(10, 8))
            .desired_width(f32::INFINITY),
    )
}

/// Small rounded label (e.g. "E" explicit badge, "LYRICS" type badges).
pub fn badge(ui: &mut Ui, pal: &Palette, text: &str) {
    let font = theme::bold(9.5);
    let g = ui.painter().layout_no_wrap(text.to_string(), font.clone(), pal.bg);
    let (rect, _) = ui.allocate_exact_size(g.size() + Vec2::new(8.0, 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 3, pal.text_dim);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, pal.bg);
}

pub fn link_label(ui: &mut Ui, pal: &Palette, text: &str, font: egui::FontId, color: Color32) -> Response {
    let r = ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).sense(Sense::click()).truncate());
    if r.hovered() {
        let y = r.rect.bottom() - 1.0;
        ui.painter().line_segment([Pos2::new(r.rect.left(), y), Pos2::new(r.rect.right(), y)], Stroke::new(1.0, color));
    }
    let _ = pal;
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn menu_item(ui: &mut Ui, glyph: &str, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(format!("{glyph}   {text}")).size(13.5)).frame_when_inactive(false).min_size(Vec2::new(220.0, 30.0)))
}

/// "1 song" / "12 songs".
pub fn songs(n: impl TryInto<u64>) -> String {
    match n.try_into().unwrap_or(0) {
        1 => "1 song".into(),
        n => format!("{n} songs"),
    }
}
