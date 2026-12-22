//! Rustify's own window title bar (the window has no system frame) and resize edges.

use crate::app::App;
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Pos2, Rect, ResizeDirection, Sense, Ui, Vec2, ViewportCommand};
use egui_phosphor::regular as icon;

pub const HEIGHT: f32 = 34.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    egui::Panel::top("titlebar")
        .exact_size(HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(pal.sidebar))
        .show(ui, |ui| bar(app, ui));
}

fn bar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let rect = ui.max_rect();
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    // The empty bar moves the window; double-click maximises.
    let drag = ui.interact(rect, Id::unique("titlebar_drag"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    let brand = Rect::from_min_size(rect.min, Vec2::new(100.0, rect.height()));
    let brand_resp = ui.interact(brand, Id::unique("titlebar_brand"), Sense::click());
    let p = ui.painter();
    theme::draw_logo(p, Pos2::new(rect.left() + 20.0, rect.center().y), 9.0, None);
    p.text(Pos2::new(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, "Rustify", theme::bold(13.0), pal.text_dim);
    if app.sp.is_some() && brand_resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("About Rustify").clicked() {
        app.act(crate::app::Action::Nav(crate::app::Route::About));
    }

    // A new version, or how its download is going.
    let ready = match &app.update {
        crate::update::State::Available(_) => Some("Update"),
        crate::update::State::Installing(..) => Some("Updating…"),
        crate::update::State::Ready(_) => Some("Restart to update"),
        _ => None,
    };
    if let Some(text) = ready {
        let g = ui.painter().layout_no_wrap(format!("{}  {text}", egui_phosphor::regular::ARROW_CIRCLE_DOWN), theme::semibold(12.0), pal.on_accent);
        let r = Rect::from_min_size(Pos2::new(rect.left() + 104.0, rect.center().y - 11.0), Vec2::new(g.size().x + 20.0, 22.0));
        let resp = ui.interact(r, Id::unique("titlebar_update"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().rect_filled(r, 11, theme::lerp_color(pal.accent_mid(), Color32::WHITE, if resp.hovered() { 0.12 } else { 0.0 }));
        ui.painter().galley(r.center() - g.size() / 2.0, g, pal.on_accent);
        if resp.clicked() {
            app.modal = Some(crate::app::Modal::Update);
        }
    }

    // What's playing, centred.
    if let Some(t) = app.player.item() {
        let text = format!("{}  ·  {}", t.name, t.artist_line());
        let max = (rect.width() - 360.0).max(80.0);
        let mut job = egui::text::LayoutJob::simple_singleline(text, theme::medium(12.0), pal.text_faint);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max);
        let g = ui.painter().layout_job(job);
        let pos = Pos2::new(rect.center().x - g.size().x / 2.0, rect.center().y - g.size().y / 2.0);
        ui.painter().galley(pos, g, pal.text_faint);
    }

    // The song title already fills a narrow window.
    if app.s.market.has(crate::market::Ext::Clock) && rect.width() > 640.0 {
        let now = chrono::Local::now().format("%H:%M").to_string();
        ui.painter().text(Pos2::new(rect.right() - 46.0 * 3.0 - 12.0, rect.center().y), Align2::RIGHT_CENTER, now, theme::semibold(12.5), pal.text_dim);
    }

    // Window buttons
    let w = 46.0;
    let close = Rect::from_min_size(Pos2::new(rect.right() - w, rect.top()), Vec2::new(w, rect.height()));
    let max_r = close.translate(Vec2::new(-w, 0.0));
    let min_r = max_r.translate(Vec2::new(-w, 0.0));
    if button(ui, min_r, icon::MINUS, "Minimize", None).clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    let (glyph, tip) = if maximized { (icon::COPY, "Restore") } else { (icon::SQUARE, "Maximize") };
    if button(ui, max_r, glyph, tip, None).clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if button(ui, close, icon::X, "Close", Some(Color32::from_rgb(232, 17, 35))).clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
}

fn button(ui: &mut Ui, rect: Rect, glyph: &str, tip: &str, danger: Option<Color32>) -> egui::Response {
    let resp = ui.interact(rect, Id::unique(("titlebar_btn", tip)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let p = ui.painter();
    let (bg, fg) = match danger {
        Some(red) => (with_alpha(red, hover), theme::lerp_color(Color32::from_gray(200), Color32::WHITE, hover)),
        None => (with_alpha(Color32::WHITE, 0.08 * hover), Color32::from_gray(200)),
    };
    p.rect_filled(rect, 0, bg);
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, theme::regular(14.0), fg);
    resp.on_hover_text(tip)
}

/// Without a system frame the window edges must start resizes themselves.
pub fn resize_edges(ctx: &egui::Context) {
    let (maximized, fullscreen) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
    if maximized || fullscreen {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let r = ctx.content_rect();
    let m = 5.0;
    let (l, rgt, t, b) = (pos.x - r.left() < m, r.right() - pos.x < m, pos.y - r.top() < m, r.bottom() - pos.y < m);
    let dir = match (l, rgt, t, b) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::West,
        (_, true, ..) => ResizeDirection::East,
        (_, _, true, _) => ResizeDirection::North,
        (_, _, _, true) => ResizeDirection::South,
        _ => return,
    };
    ctx.set_cursor_icon(match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}
