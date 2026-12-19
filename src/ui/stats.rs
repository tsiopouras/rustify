//! Your listening stats (from Rustify's own history) and Rustify Rewind, a Wrapped-style
//! year in review that drops on the same day as Spotify Wrapped.

use super::widgets::*;
use crate::app::*;
use crate::history::{self, Ranked, Summary};
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, Id, Layout, Pos2, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use egui_phosphor::regular as icon;

/// The periods on the Stats page: label, days back (0 = this calendar year, -1 = all time).
const RANGES: [(&str, i64); 4] = [("Last 7 days", 7), ("Last 30 days", 30), ("This year", 0), ("All time", -1)];

fn range_bounds(i: usize) -> (i64, i64) {
    let now = chrono::Utc::now().timestamp();
    match RANGES[i].1 {
        -1 => (i64::MIN, i64::MAX),
        0 => history::year_bounds(chrono::Datelike::year(&chrono::Local::now())),
        d => (now - d * 86_400, i64::MAX),
    }
}

/// Summaries are cached until the history or the period changes.
fn summary_for(app: &mut App, key: (i64, i64)) -> Summary {
    let n = app.history.plays.len();
    if let Some((k, len, s)) = &app.stats_cache
        && *k == key
        && *len == n
    {
        return s.clone();
    }
    let s = history::summarize(&app.history.plays, app.history.in_range(key.0, key.1));
    app.stats_cache = Some((key, n, s.clone()));
    s
}

pub fn stats(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(theme::lerp_color(pal.bg, pal.accent, 0.35));
    ui.add_space(8.0);
    ui.label(RichText::new("Your stats").font(theme::black(34.0)).color(pal.text));
    ui.label(RichText::new("Everything you've played in Rustify, kept only on this PC.").color(pal.text_dim));
    ui.add_space(16.0);

    rewind_banner(app, ui, true);

    ui.horizontal(|ui| {
        for (i, (label, _)) in RANGES.iter().enumerate() {
            if chip(ui, &pal, label, app.stats_range == i).clicked() {
                app.stats_range = i;
            }
        }
    });
    ui.add_space(16.0);
    let s = summary_for(app, range_bounds(app.stats_range));
    if s.plays == 0 {
        empty_state(ui, &pal, icon::CHART_LINE_UP, "Nothing here yet", "Play some music: every song you hear for 30 seconds or more shows up here.");
        return;
    }

    // Headline numbers.
    let w = ui.available_width();
    // A phone: two by two, and the paired lists one under the other.
    let phone = w < 560.0;
    let cols = if phone { 2.0 } else { 4.0 };
    let gap = 12.0;
    let cw = (w - gap * (cols - 1.0)) / cols;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (n, label) in [(fmt_num(s.minutes), "minutes"), (fmt_num(s.plays as u64), "plays"), (fmt_num(s.distinct_songs as u64), "songs"), (fmt_num(s.distinct_artists as u64), "artists")] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(cw, 86.0), Sense::hover());
            ui.painter().rect_filled(r, 12, pal.surface);
            ui.painter().text(r.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, n, theme::black(30.0), pal.text);
            ui.painter().text(r.left_bottom() + Vec2::new(16.0, -14.0), Align2::LEFT_BOTTOM, label, theme::medium(13.0), pal.text_dim);
        }
    });
    ui.add_space(22.0);

    let half = if phone { ui.available_width() } else { (ui.available_width() - 24.0) / 2.0 };
    let pairs = if phone { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Min) };
    ui.with_layout(pairs, |ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(half);
            section_title(ui, &pal, "Top songs", None);
            ranked_list(app, ui, &s.songs, 10, true);
        });
        ui.vertical(|ui| {
            ui.set_width(half);
            section_title(ui, &pal, "Top artists", None);
            ranked_list(app, ui, &s.artists, 10, false);
        });
    });
    ui.add_space(22.0);
    ui.with_layout(pairs, |ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(half);
            section_title(ui, &pal, "When you listen", None);
            bars(ui, &pal, &s.hours, |i| if i % 6 == 0 { format!("{i}:00") } else { String::new() }, 120.0);
        });
        ui.vertical(|ui| {
            ui.set_width(half);
            section_title(ui, &pal, "Days of the week", None);
            const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
            bars(ui, &pal, &s.weekdays, |i| DAYS[i].to_string(), 120.0);
        });
    });
    ui.add_space(22.0);
    if !s.albums.is_empty() {
        section_title(ui, &pal, "Top albums", None);
        ranked_list(app, ui, &s.albums, 5, true);
        ui.add_space(16.0);
    }
    let facts = [
        s.top_day.map(|(d, m)| format!("{}  Your biggest day: {} ({} minutes)", icon::CALENDAR_CHECK, history::day_name(d), m)),
        (s.longest_streak > 1).then(|| format!("{}  Longest streak: {} days in a row", icon::FIRE, s.longest_streak)),
        (s.new_artists > 0).then(|| format!("{}  New artists discovered: {}", icon::SPARKLE, s.new_artists)),
    ];
    for f in facts.into_iter().flatten() {
        ui.label(RichText::new(f).font(theme::medium(14.0)).color(pal.text));
        ui.add_space(4.0);
    }
    ui.add_space(24.0);
    let armed_id = Id::unique("clear_history_armed");
    let armed = ui.ctx().data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);
    if pill(ui, &pal, if armed { "Click again to delete your whole listening history" } else { "Clear listening history…" }, false).clicked() {
        if armed {
            app.history.clear();
            app.stats_cache = None;
            app.toast("Listening history cleared", ToastKind::Success);
        }
        ui.ctx().data_mut(|d| d.insert_temp(armed_id, !armed));
    }
}

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn ranked_list(app: &mut App, ui: &mut Ui, items: &[Ranked], n: usize, art: bool) {
    let pal = app.pal;
    for (i, r) in items.iter().take(n).enumerate() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
        ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::CENTER_CENTER, (i + 1).to_string(), theme::semibold(13.0), pal.text_dim);
        let img = Rect::from_min_size(rect.left_top() + Vec2::new(26.0, 4.0), Vec2::splat(40.0));
        paint_art(app, ui, img, r.image.as_deref(), if art { 6 } else { 20 }, if art { icon::MUSIC_NOTE } else { icon::USER });
        let x = img.right() + 12.0;
        let tw = rect.right() - x - 90.0;
        let p = ui.painter();
        let g = truncate_galley(ui, &r.name, theme::semibold(14.0), pal.text, tw, &p.layout_no_wrap(r.name.clone(), theme::semibold(14.0), pal.text));
        p.galley(Pos2::new(x, rect.top() + (if r.sub.is_empty() { 15.0 } else { 6.0 })), g, pal.text);
        if !r.sub.is_empty() {
            let g = truncate_galley(ui, &r.sub, theme::medium(12.5), pal.text_dim, tw, &p.layout_no_wrap(r.sub.clone(), theme::medium(12.5), pal.text_dim));
            p.galley(Pos2::new(x, rect.top() + 26.0), g, pal.text_dim);
        }
        let right = format!("{} plays · {} min", r.plays, r.ms / 60_000);
        p.text(rect.right_center() - Vec2::new(4.0, 0.0), Align2::RIGHT_CENTER, right, theme::medium(12.0), pal.text_dim);
    }
}

fn bars(ui: &mut Ui, pal: &theme::Palette, values: &[u64], label: impl Fn(usize) -> String, h: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h + 20.0), Sense::hover());
    let max = values.iter().copied().max().unwrap_or(1).max(1) as f32;
    let n = values.len() as f32;
    let bw = rect.width() / n;
    let hover = resp.hover_pos();
    for (i, v) in values.iter().enumerate() {
        let x = rect.left() + i as f32 * bw;
        let bh = (*v as f32 / max * h).max(2.0);
        let r = Rect::from_min_max(Pos2::new(x + bw * 0.15, rect.top() + h - bh), Pos2::new(x + bw * 0.85, rect.top() + h));
        let hot = hover.is_some_and(|p| p.x >= x && p.x < x + bw);
        ui.painter().rect_filled(r, 3, if hot { pal.accent_mid() } else { with_alpha(pal.accent_mid(), 0.55) });
        let l = label(i);
        if !l.is_empty() {
            ui.painter().text(Pos2::new(x + bw / 2.0, rect.bottom() - 2.0), Align2::CENTER_BOTTOM, l, theme::medium(11.0), pal.text_dim);
        }
        if hot {
            ui.painter().text(Pos2::new(x + bw / 2.0, r.top() - 4.0), Align2::CENTER_BOTTOM, format!("{v} min"), theme::semibold(11.5), pal.text);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Rustify Rewind

/// Rewind card for Home and Stats: "it's here" from drop day, otherwise (on Stats) a countdown.
pub fn rewind_banner(app: &mut App, ui: &mut Ui, show_countdown: bool) {
    let pal = app.pal;
    let today = chrono::Local::now().date_naive();
    let Some(year) = history::rewind_available(today) else {
        if show_countdown {
            let next = history::rewind_day(chrono::Datelike::year(&today));
            ui.label(RichText::new(format!("{}  Rustify Rewind {} drops {}.", icon::GIFT, chrono::Datelike::year(&next), history::day_name(next))).color(pal.text_dim));
            ui.add_space(14.0);
        }
        return;
    };
    // Home shows it until it's been watched; Stats always offers it.
    if !show_countdown && app.s.rewind_seen >= year {
        return;
    }
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::click());
    let t = ui.input(|i| i.time) as f32;
    // A slowly shifting three-colour gradient with real rounded corners.
    let (a, b, c) = (pal.accent, Color32::from_rgb(120, 60, 220), pal.accent2);
    let shift = 0.5 + 0.5 * (t * 0.35).sin();
    theme::gradient_round_rect(ui.painter(), rect, 16.0, |p| {
        let u = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let v = ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        let base = theme::lerp_color(theme::lerp_color(a, b, u), c, v * shift);
        theme::lerp_color(base, Color32::BLACK, 0.25)
    });
    app.wants_ambient = true;
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().text(rect.left_top() + Vec2::new(24.0, 22.0), Align2::LEFT_TOP, format!("{}  YOUR {year} REWIND IS HERE", icon::GIFT), theme::bold(12.0), with_alpha(Color32::WHITE, 0.85));
    ui.painter().text(rect.left_top() + Vec2::new(24.0, 42.0), Align2::LEFT_TOP, "Relive your year in music", theme::black(28.0 + 1.0 * hover), Color32::WHITE);
    ui.painter().text(rect.left_top() + Vec2::new(24.0, 82.0), Align2::LEFT_TOP, "Your top songs, artists, minutes and more.", theme::medium(13.5), with_alpha(Color32::WHITE, 0.8));
    let play = Rect::from_center_size(rect.right_center() - Vec2::new(60.0, 0.0), Vec2::splat(52.0 + 4.0 * hover));
    ui.painter().circle_filled(play.center(), play.width() / 2.0, Color32::WHITE);
    ui.painter().text(play.center() + Vec2::new(2.0, 0.0), Align2::CENTER_CENTER, egui_phosphor::fill::PLAY, theme::icon_fill(22.0), Color32::BLACK);
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.open_rewind(year);
    }
    ui.add_space(18.0);
}

/// The slides of a Rewind, built once when it opens.
#[derive(Clone)]
pub enum Slide {
    Intro,
    Minutes,
    TopGenre(Vec<String>),
    TopArtist,
    TopArtists,
    TopSong,
    TopSongs,
    OnRepeat,
    TopAlbum,
    TopAlbums,
    Months,
    Discoveries,
    Clock,
    Personality,
    TopDay,
    TopPodcast,
    FromSpotify(Vec<String>, Vec<String>),
    Summary,
}

pub struct RewindView {
    pub year: i32,
    pub summary: Summary,
    pub slides: Vec<Slide>,
    pub index: usize,
    pub shown_at: f64,
    pub paused: bool,
    /// The slide before (its colours blend into this one's) and seconds since this one appeared.
    pub prev: usize,
    pub t: f32,
    /// A summary-card save in progress: the result arrives from the screenshot callback.
    pub saving: Option<std::sync::Arc<parking_lot::Mutex<Option<Result<std::path::PathBuf, String>>>>>,
}

pub fn build_slides(s: &Summary, genres: Vec<String>, spotify: Option<(Vec<String>, Vec<String>)>) -> Vec<Slide> {
    let mut v = vec![Slide::Intro];
    if s.plays == 0 {
        v.push(Slide::Summary);
        return v;
    }
    v.push(Slide::Minutes);
    if !genres.is_empty() {
        v.push(Slide::TopGenre(genres));
    }
    if !s.artists.is_empty() {
        v.push(Slide::TopArtist);
        if s.artists.len() >= 3 {
            v.push(Slide::TopArtists);
        }
    }
    if !s.songs.is_empty() {
        v.push(Slide::TopSong);
        if s.songs.len() >= 3 {
            v.push(Slide::TopSongs);
        }
    }
    if s.repeat_day.as_ref().is_some_and(|(_, _, n)| *n >= 3) {
        v.push(Slide::OnRepeat);
    }
    if !s.albums.is_empty() {
        v.push(Slide::TopAlbum);
        if s.albums.len() >= 3 {
            v.push(Slide::TopAlbums);
        }
    }
    if s.months.iter().filter(|m| **m > 0).count() >= 2 {
        v.push(Slide::Months);
    }
    v.push(Slide::Discoveries);
    v.push(Slide::Clock);
    v.push(Slide::Personality);
    if s.top_day.is_some() {
        v.push(Slide::TopDay);
    }
    if !s.podcasts.is_empty() {
        v.push(Slide::TopPodcast);
    }
    if let Some((artists, songs)) = spotify.filter(|(a, s)| !a.is_empty() || !s.is_empty()) {
        v.push(Slide::FromSpotify(artists, songs));
    }
    v.push(Slide::Summary);
    v
}

const SLIDE_SECS: f64 = 7.0;

/// The full-window Rewind story. Click or → for next, ← for back, Space to pause, Esc to close.
pub fn rewind_overlay(app: &mut App, ctx: &egui::Context) {
    let Some(mut rw) = app.rewind.take() else { return };
    let screen = ctx.content_rect();
    let now = ctx.input(|i| i.time);
    if rw.shown_at < 0.0 {
        rw.shown_at = now;
    }
    let mut close = false;
    let (next, prev, pause, esc) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Space),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    let go = |rw: &mut RewindView, to: usize| {
        let to = to.min(rw.slides.len() - 1);
        if to != rw.index {
            rw.prev = rw.index;
            rw.index = to;
        }
        rw.shown_at = now;
    };
    if esc {
        close = true;
    }
    if pause {
        rw.paused = !rw.paused;
    }
    let i = rw.index;
    if next {
        go(&mut rw, i + 1);
    }
    if prev {
        go(&mut rw, i.saturating_sub(1));
    }
    let last = rw.index + 1 == rw.slides.len();
    let elapsed = now - rw.shown_at;
    if !rw.paused && !last && elapsed > SLIDE_SECS {
        let i = rw.index;
        go(&mut rw, i + 1);
    }
    app.wants_anim = true;

    // A saved summary card reports back from the screenshot callback.
    if let Some(done) = rw.saving.as_ref().and_then(|s| s.lock().take()) {
        rw.saving = None;
        match done {
            Ok(path) => app.toast(format!("Saved to {}", path.display()), ToastKind::Success),
            Err(e) => app.toast(format!("Couldn't save the image: {e}"), ToastKind::Error),
        }
    }

    egui::Area::new(Id::unique("rewind")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        ui.set_min_size(screen.size());
        let bg = ui.interact(screen, Id::unique("rewind_bg"), Sense::click());
        let pal = app.pal;
        // Background: drifting colour fields that blend into each slide's own palette.
        let blend = ((now - rw.shown_at) / 0.9).clamp(0.0, 1.0) as f32;
        let blend = blend * blend * (3.0 - 2.0 * blend);
        let (from, to) = (slide_colors(rw.prev), slide_colors(rw.index));
        let colors: [Color32; 3] = std::array::from_fn(|i| theme::lerp_color(from[i], to[i], blend));
        let p = ui.painter().clone();
        p.rect_filled(screen, 0, theme::lerp_color(colors[0], Color32::BLACK, 0.7));
        let t = now as f32;
        for (i, c) in colors.iter().enumerate() {
            let fx = 0.2 + 0.3 * i as f32 + 0.12 * (t * 0.23 + i as f32 * 1.7).sin();
            let fy = 0.25 + 0.25 * (i % 2) as f32 + 0.12 * (t * 0.19 + i as f32).cos();
            theme::radial_blob(&p, screen.min + Vec2::new(screen.width() * fx, screen.height() * fy), screen.width().max(screen.height()) * 0.55, with_alpha(*c, 0.9));
        }
        // Story progress bars.
        let n = rw.slides.len() as f32;
        let bar_w = (screen.width().min(760.0) - 40.0) / n;
        let x0 = screen.center().x - bar_w * n / 2.0;
        for i in 0..rw.slides.len() {
            let r = Rect::from_min_size(Pos2::new(x0 + i as f32 * bar_w + 2.0, screen.top() + 18.0), Vec2::new(bar_w - 4.0, 4.0));
            p.rect_filled(r, 2, with_alpha(Color32::WHITE, 0.3));
            let f = if i < rw.index { 1.0 } else if i == rw.index { if last { 1.0 } else { (elapsed / SLIDE_SECS).min(1.0) as f32 } } else { 0.0 };
            p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * f, r.height())), 2, Color32::WHITE);
        }
        // Close.
        let close_r = Rect::from_min_size(Pos2::new(screen.right() - 52.0, screen.top() + 34.0), Vec2::splat(36.0));
        let mut cu = ui.new_child(UiBuilder::new().max_rect(close_r));
        if icon_button(&mut cu, &pal, icon::X, 20.0, false, "Close (Esc)").clicked() {
            close = true;
        }
        // Slide content, fading and rising in.
        let k = ((now - rw.shown_at) / 0.5).clamp(0.0, 1.0) as f32;
        let k = 1.0 - (1.0 - k).powi(3);
        let body = Rect::from_center_size(screen.center() + Vec2::new(0.0, 20.0 + (1.0 - k) * 24.0), Vec2::new(screen.width().min(760.0), screen.height() - 140.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Center)));
        c.set_opacity(k);
        let slide = rw.slides[rw.index].clone();
        rw.t = (now - rw.shown_at) as f32;
        let action = slide_body(app, &mut c, &rw, &slide, body);
        match action {
            SlideAction::Save(r) => {
                let slot = std::sync::Arc::new(parking_lot::Mutex::new(None));
                rw.saving = Some(slot.clone());
                let (ppp, year, ctx2) = (ctx.pixels_per_point(), rw.year, ctx.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    *slot.lock() = Some(save_card(&img, r, ppp, year));
                    ctx2.request_repaint();
                })));
            }
            SlideAction::Replay => go(&mut rw, 0),
            SlideAction::None => {}
        }
        // Click left third = back, elsewhere = next.
        if bg.clicked() {
            if let Some(pos) = bg.interact_pointer_pos() {
                let i = rw.index;
                if pos.x < screen.left() + screen.width() / 3.0 {
                    go(&mut rw, i.saturating_sub(1));
                } else if !last {
                    go(&mut rw, i + 1);
                }
            }
        }
        if rw.paused {
            p.text(Pos2::new(screen.center().x, screen.bottom() - 30.0), Align2::CENTER_CENTER, "Paused · Space to continue", theme::medium(12.5), with_alpha(Color32::WHITE, 0.7));
        }
    });
    if !close {
        app.rewind = Some(rw);
    }
}

fn slide_colors(i: usize) -> [Color32; 3] {
    const SETS: [[Color32; 3]; 5] = [
        [Color32::from_rgb(30, 107, 229), Color32::from_rgb(79, 195, 247), Color32::from_rgb(120, 60, 220)],
        [Color32::from_rgb(230, 60, 140), Color32::from_rgb(255, 150, 60), Color32::from_rgb(120, 40, 160)],
        [Color32::from_rgb(20, 170, 130), Color32::from_rgb(40, 110, 220), Color32::from_rgb(200, 230, 90)],
        [Color32::from_rgb(250, 90, 70), Color32::from_rgb(120, 40, 200), Color32::from_rgb(250, 200, 70)],
        [Color32::from_rgb(90, 60, 230), Color32::from_rgb(230, 70, 170), Color32::from_rgb(60, 200, 240)],
    ];
    SETS[i % SETS.len()]
}

enum SlideAction {
    None,
    Save(Rect),
    Replay,
}

fn big(ui: &mut Ui, text: &str, size: f32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::black(size)).color(Color32::WHITE)).wrap());
}

fn line(ui: &mut Ui, text: &str, size: f32, alpha: f32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::semibold(size)).color(with_alpha(Color32::WHITE, alpha))).wrap());
}

/// 0→1 over `dur` seconds after `delay`, eased out.
fn appear(t: f32, delay: f32, dur: f32) -> f32 {
    let k = ((t - delay) / dur).clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
}

/// A number counting up to `v` as the slide opens.
fn count(v: u64, t: f32) -> String {
    fmt_num((v as f64 * appear(t, 0.15, 1.4) as f64).round() as u64)
}

fn cover(app: &mut App, ui: &mut Ui, url: Option<&str>, side: f32, round: bool, t: f32) {
    let (slot, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    // Pops in with a small overshoot.
    let k = ((t - 0.1) / 0.55).clamp(0.0, 1.0);
    let pop = 1.0 + 2.2 * (k - 1.0).powi(3) + 1.2 * (k - 1.0).powi(2);
    let r = Rect::from_center_size(slot.center(), Vec2::splat(side * (0.82 + 0.18 * pop)));
    ui.painter().rect_filled(r.translate(Vec2::new(0.0, 10.0)).shrink(6.0), 16, Color32::from_black_alpha(90));
    paint_art(app, ui, r, url, if round { (side / 2.0) as u8 } else { 14 }, if round { icon::USER } else { icon::MUSIC_NOTES });
}

fn top_list(app: &mut App, ui: &mut Ui, items: &[Ranked], t: f32, right: impl Fn(&Ranked) -> String) {
    let w = ui.available_width().min(520.0);
    for (i, r) in items.iter().take(5).enumerate() {
        let (slot, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
        // Rows slide in one after another.
        let k = appear(t, 0.2 + i as f32 * 0.12, 0.45);
        let rect = slot.translate(Vec2::new((1.0 - k) * 40.0, 0.0));
        let mut p = ui.painter().clone();
        p.multiply_opacity(k);
        p.text(rect.left_center() + Vec2::new(14.0, 0.0), Align2::CENTER_CENTER, (i + 1).to_string(), theme::black(26.0), Color32::WHITE);
        let img = Rect::from_min_size(rect.left_top() + Vec2::new(40.0, 6.0), Vec2::splat(52.0));
        if k > 0.05 {
            paint_art(app, ui, Rect::from_center_size(img.center(), img.size() * (0.7 + 0.3 * k)), r.image.as_deref(), 8, icon::MUSIC_NOTE);
        }
        let x = img.right() + 14.0;
        let tw = rect.right() - x - 80.0;
        let g = truncate_galley(ui, &r.name, theme::bold(17.0), Color32::WHITE, tw, &p.layout_no_wrap(r.name.clone(), theme::bold(17.0), Color32::WHITE));
        p.galley(Pos2::new(x, rect.top() + if r.sub.is_empty() { 21.0 } else { 12.0 }), g, Color32::WHITE);
        if !r.sub.is_empty() {
            let dim = with_alpha(Color32::WHITE, 0.75);
            let g = truncate_galley(ui, &r.sub, theme::medium(13.0), dim, tw, &p.layout_no_wrap(r.sub.clone(), theme::medium(13.0), dim));
            p.galley(Pos2::new(x, rect.top() + 36.0), g, dim);
        }
        p.text(rect.right_center(), Align2::RIGHT_CENTER, right(r), theme::semibold(13.0), with_alpha(Color32::WHITE, 0.8));
    }
}

fn slide_body(app: &mut App, ui: &mut Ui, rw: &RewindView, slide: &Slide, body: Rect) -> SlideAction {
    let s = &rw.summary;
    let y = rw.year;
    let top = |ui: &mut Ui, h: f32| ui.add_space(((body.height() - h) / 2.0).max(0.0));
    match slide {
        Slide::Intro => {
            top(ui, 260.0);
            line(ui, "RUSTIFY", 16.0, 0.85);
            big(ui, &format!("Your {y} Rewind"), 64.0);
            ui.add_space(10.0);
            if s.plays == 0 {
                line(ui, "No plays recorded this year yet: play some music in Rustify and come back.", 18.0, 0.85);
            } else {
                line(ui, "Let's look back at the music that made your year.", 20.0, 0.85);
                ui.add_space(30.0);
                line(ui, "Click or press → to continue", 14.0, 0.6);
            }
        }
        Slide::Minutes => {
            top(ui, 300.0);
            line(ui, "This year you listened for", 22.0, 0.85);
            big(ui, &count(s.minutes, rw.t), 110.0);
            line(ui, "minutes", 26.0, 0.95);
            ui.add_space(16.0);
            let days = s.minutes as f32 / 1440.0;
            if days >= 1.0 {
                line(ui, &format!("That's {:.1} days of music.", days), 18.0, 0.8);
            }
            if let Some(f) = &s.first_song {
                line(ui, &format!("It started with “{}” by {}.", f.title, f.artist), 16.0, 0.7);
            }
        }
        Slide::TopGenre(genres) => {
            top(ui, 300.0);
            line(ui, "Your top genres", 22.0, 0.85);
            ui.add_space(12.0);
            for (i, g) in genres.iter().take(5).enumerate() {
                big(ui, &format!("{}. {}", i + 1, title_case(g)), if i == 0 { 54.0 } else { 30.0 });
            }
        }
        Slide::TopArtist => {
            let a = &s.artists[0];
            top(ui, 420.0);
            line(ui, "Your top artist", 22.0, 0.85);
            ui.add_space(14.0);
            cover(app, ui, a.image.as_deref(), 200.0, true, rw.t);
            ui.add_space(14.0);
            big(ui, &a.name, 52.0);
            line(ui, &format!("{} minutes together · {} plays", fmt_num(a.ms / 60_000), a.plays), 18.0, 0.8);
        }
        Slide::TopArtists => {
            top(ui, 420.0);
            line(ui, "Your top artists", 26.0, 0.9);
            ui.add_space(16.0);
            let items = s.artists.clone();
            top_list(app, ui, &items, rw.t, |r| format!("{} min", fmt_num(r.ms / 60_000)));
        }
        Slide::TopSong => {
            let t = &s.songs[0];
            top(ui, 420.0);
            line(ui, "Your song of the year", 22.0, 0.85);
            ui.add_space(14.0);
            cover(app, ui, t.image.as_deref(), 200.0, false, rw.t);
            ui.add_space(14.0);
            big(ui, &t.name, 46.0);
            line(ui, &t.sub, 20.0, 0.85);
            ui.add_space(6.0);
            line(ui, &format!("You played it {} times.", t.plays), 18.0, 0.8);
        }
        Slide::TopSongs => {
            top(ui, 420.0);
            line(ui, "Your top songs", 26.0, 0.9);
            ui.add_space(16.0);
            let items = s.songs.clone();
            top_list(app, ui, &items, rw.t, |r| format!("{} plays", r.plays));
        }
        Slide::OnRepeat => {
            let (day, song, n) = s.repeat_day.clone().unwrap_or_default();
            top(ui, 440.0);
            line(ui, &format!("On {}, one song had you hooked", history::day_name(day)), 22.0, 0.85);
            ui.add_space(14.0);
            cover(app, ui, song.image.as_deref(), 180.0, false, rw.t);
            ui.add_space(14.0);
            big(ui, &format!("{} times", count(n as u64, rw.t)), 64.0);
            line(ui, &format!("“{}” by {}", song.name, song.sub), 20.0, 0.85);
        }
        Slide::TopAlbums => {
            top(ui, 420.0);
            line(ui, "Your top albums", 26.0, 0.9);
            ui.add_space(16.0);
            let items = s.albums.clone();
            top_list(app, ui, &items, rw.t, |r| format!("{} plays", r.plays));
        }
        Slide::Months => {
            const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            let best = s.months.iter().enumerate().max_by_key(|(_, m)| **m).map(|(i, _)| i).unwrap_or(0);
            top(ui, 400.0);
            line(ui, "Your year, month by month", 26.0, 0.9);
            ui.add_space(20.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(640.0), 230.0), Sense::hover());
            let max = s.months.iter().copied().max().unwrap_or(1).max(1) as f32;
            let bw = rect.width() / 12.0;
            for (i, m) in s.months.iter().enumerate() {
                let k = appear(rw.t, 0.25 + i as f32 * 0.05, 0.6);
                let h = (*m as f32 / max * (rect.height() - 30.0) * k).max(3.0);
                let x = rect.left() + i as f32 * bw;
                let bar = Rect::from_min_max(Pos2::new(x + bw * 0.18, rect.bottom() - 24.0 - h), Pos2::new(x + bw * 0.82, rect.bottom() - 24.0));
                ui.painter().rect_filled(bar, 6, with_alpha(Color32::WHITE, if i == best { 0.95 } else { 0.4 }));
                ui.painter().text(Pos2::new(x + bw / 2.0, rect.bottom()), Align2::CENTER_BOTTOM, &NAMES[i][..1], theme::semibold(13.0), with_alpha(Color32::WHITE, 0.75));
            }
            ui.add_space(16.0);
            line(ui, &format!("{} was your biggest month: {} minutes.", NAMES[best], fmt_num(s.months[best])), 19.0, 0.85);
        }
        Slide::Clock => {
            let peak = s.hours.iter().enumerate().max_by_key(|(_, m)| **m).map(|(h, _)| h).unwrap_or(0);
            top(ui, 440.0);
            line(ui, "Your listening clock", 26.0, 0.9);
            ui.add_space(14.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(300.0), Sense::hover());
            let c = rect.center();
            let max = s.hours.iter().copied().max().unwrap_or(1).max(1) as f32;
            let (inner, outer) = (52.0, 145.0);
            ui.painter().circle_stroke(c, inner - 6.0, egui::Stroke::new(1.5, with_alpha(Color32::WHITE, 0.3)));
            for h in 0..24 {
                let k = appear(rw.t, 0.2 + h as f32 * 0.03, 0.5);
                let len = (s.hours[h] as f32 / max * (outer - inner) * k).max(2.0);
                let dir = Vec2::angled((h as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2);
                let stroke = egui::Stroke::new(9.0, with_alpha(Color32::WHITE, if h == peak { 0.95 } else { 0.45 }));
                ui.painter().line_segment([c + dir * inner, c + dir * (inner + len)], stroke);
            }
            for (h, label) in [(0, "0"), (6, "6"), (12, "12"), (18, "18")] {
                let dir = Vec2::angled((h as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2);
                ui.painter().text(c + dir * (inner - 22.0), Align2::CENTER_CENTER, label, theme::semibold(12.0), with_alpha(Color32::WHITE, 0.7));
            }
            ui.add_space(10.0);
            line(ui, &format!("{peak}:00 is your hour."), 20.0, 0.9);
        }
        Slide::TopAlbum => {
            let a = &s.albums[0];
            top(ui, 420.0);
            line(ui, "The album you couldn't stop playing", 22.0, 0.85);
            ui.add_space(14.0);
            cover(app, ui, a.image.as_deref(), 200.0, false, rw.t);
            ui.add_space(14.0);
            big(ui, &a.name, 42.0);
            line(ui, &a.sub, 20.0, 0.85);
        }
        Slide::Discoveries => {
            top(ui, 300.0);
            line(ui, "You explored", 22.0, 0.85);
            big(ui, &count(s.distinct_artists as u64, rw.t), 100.0);
            line(ui, "artists", 26.0, 0.95);
            ui.add_space(12.0);
            line(ui, &format!("{} songs, and {} artists you'd never played before.", fmt_num(s.distinct_songs as u64), fmt_num(s.new_artists as u64)), 18.0, 0.8);
        }
        Slide::Personality => {
            let (name, desc) = history::personality(s);
            let peak = s.hours.iter().enumerate().max_by_key(|(_, m)| **m).map(|(h, _)| h).unwrap_or(0);
            top(ui, 300.0);
            line(ui, "Your listening personality", 22.0, 0.85);
            ui.add_space(10.0);
            big(ui, name, 64.0);
            line(ui, desc, 20.0, 0.85);
            ui.add_space(14.0);
            line(ui, &format!("Your music peaked around {peak}:00."), 17.0, 0.75);
        }
        Slide::TopDay => {
            let (d, m) = s.top_day.unwrap_or_default();
            top(ui, 300.0);
            line(ui, "Your biggest day of music", 22.0, 0.85);
            big(ui, &history::day_name(d), 52.0);
            line(ui, &format!("{m} minutes in one day."), 20.0, 0.85);
            if s.longest_streak > 1 {
                ui.add_space(14.0);
                line(ui, &format!("{}  Longest streak: {} days in a row.", icon::FIRE, s.longest_streak), 18.0, 0.8);
            }
        }
        Slide::TopPodcast => {
            let p = &s.podcasts[0];
            top(ui, 380.0);
            line(ui, "Your top podcast", 22.0, 0.85);
            ui.add_space(14.0);
            cover(app, ui, p.image.as_deref(), 180.0, false, rw.t);
            ui.add_space(14.0);
            big(ui, &p.name, 40.0);
            line(ui, &format!("{} minutes of listening", fmt_num(p.ms / 60_000)), 18.0, 0.8);
        }
        Slide::FromSpotify(artists, songs) => {
            top(ui, 380.0);
            line(ui, "And according to Spotify…", 22.0, 0.85);
            ui.add_space(8.0);
            line(ui, "Your top picks over the last six months, across all your devices.", 15.0, 0.7);
            ui.add_space(18.0);
            ui.columns(2, |cols| {
                cols[0].with_layout(Layout::top_down(Align::Center), |ui| {
                    line(ui, "Artists", 18.0, 0.9);
                    for a in artists.iter().take(5) {
                        line(ui, a, 17.0, 0.85);
                    }
                });
                cols[1].with_layout(Layout::top_down(Align::Center), |ui| {
                    line(ui, "Songs", 18.0, 0.9);
                    for t in songs.iter().take(5) {
                        line(ui, t, 17.0, 0.85);
                    }
                });
            });
        }
        Slide::Summary => return summary_card(app, ui, rw, body),
    }
    SlideAction::None
}

fn summary_card(app: &mut App, ui: &mut Ui, rw: &RewindView, body: Rect) -> SlideAction {
    let s = &rw.summary;
    let size = Vec2::new(520.0, 440.0f32.min(body.height() - 70.0));
    ui.add_space(((body.height() - size.y - 60.0) / 2.0).max(0.0));
    let (card, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter().clone();
    theme::gradient_round_rect(&p, card, 24.0, |q| {
        let u = ((q.x - card.left()) / card.width()).clamp(0.0, 1.0);
        let v = ((q.y - card.top()) / card.height()).clamp(0.0, 1.0);
        let top = theme::lerp_color(Color32::from_rgb(30, 107, 229), Color32::from_rgb(120, 60, 220), u);
        theme::lerp_color(top, Color32::from_rgb(14, 18, 30), v * 0.85)
    });
    let x = card.left() + 32.0;
    p.text(Pos2::new(x, card.top() + 28.0), Align2::LEFT_TOP, format!("RUSTIFY REWIND {}", rw.year), theme::bold(14.0), with_alpha(Color32::WHITE, 0.85));
    let top_art = s.artists.first().and_then(|a| a.image.clone());
    let art = Rect::from_min_size(Pos2::new(x, card.top() + 60.0), Vec2::splat(132.0));
    paint_art(app, ui, art, top_art.as_deref(), 12, icon::MUSIC_NOTES);
    let (name, _) = history::personality(s);
    p.text(Pos2::new(art.right() + 20.0, art.top() + 8.0), Align2::LEFT_TOP, "Minutes listened", theme::medium(13.0), with_alpha(Color32::WHITE, 0.75));
    p.text(Pos2::new(art.right() + 20.0, art.top() + 28.0), Align2::LEFT_TOP, fmt_num(s.minutes), theme::black(40.0), Color32::WHITE);
    p.text(Pos2::new(art.right() + 20.0, art.top() + 82.0), Align2::LEFT_TOP, "Personality", theme::medium(13.0), with_alpha(Color32::WHITE, 0.75));
    p.text(Pos2::new(art.right() + 20.0, art.top() + 100.0), Align2::LEFT_TOP, name, theme::bold(20.0), Color32::WHITE);
    let col_w = (card.width() - 64.0 - 20.0) / 2.0;
    let list_top = art.bottom() + 28.0;
    for (ci, (title, items)) in [("Top artists", &s.artists), ("Top songs", &s.songs)].into_iter().enumerate() {
        let cx = x + ci as f32 * (col_w + 20.0);
        p.text(Pos2::new(cx, list_top), Align2::LEFT_TOP, title, theme::medium(13.0), with_alpha(Color32::WHITE, 0.75));
        for (i, r) in items.iter().take(5).enumerate() {
            let t = format!("{}  {}", i + 1, r.name);
            let g = truncate_galley(ui, &t, theme::bold(16.0), Color32::WHITE, col_w, &p.layout_no_wrap(t.clone(), theme::bold(16.0), Color32::WHITE));
            p.galley(Pos2::new(cx, list_top + 24.0 + i as f32 * 28.0), g, Color32::WHITE);
        }
    }
    p.text(Pos2::new(card.right() - 28.0, card.bottom() - 24.0), Align2::RIGHT_BOTTOM, "rustify", theme::black(16.0), with_alpha(Color32::WHITE, 0.8));
    ui.add_space(18.0);
    let mut out = SlideAction::None;
    ui.horizontal(|ui| {
        let w = 2.0 * 150.0 + 12.0;
        ui.add_space((ui.available_width() - w).max(0.0) / 2.0);
        let pal = app.pal;
        if pill(ui, &pal, &format!("{}  Save image", icon::DOWNLOAD_SIMPLE), true).clicked() && rw.saving.is_none() {
            out = SlideAction::Save(card);
        }
        if pill(ui, &pal, &format!("{}  Watch again", icon::ARROW_LEFT), false).clicked() {
            out = SlideAction::Replay;
        }
    });
    out
}

fn title_case(s: &str) -> String {
    s.split(' ').map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// Crop the summary card out of a window screenshot and save it as a PNG in Pictures.
fn save_card(img: &egui::ColorImage, r: Rect, ppp: f32, year: i32) -> Result<std::path::PathBuf, String> {
    let [w, h] = img.resolution();
    let x0 = ((r.left() * ppp) as usize).min(w);
    let y0 = ((r.top() * ppp) as usize).min(h);
    let x1 = ((r.right() * ppp) as usize).min(w);
    let y1 = ((r.bottom() * ppp) as usize).min(h);
    if x1 <= x0 || y1 <= y0 {
        return Err("the card is off screen".into());
    }
    let (cw, ch) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let radius = 24.0 * ppp;
    let mut out = image::RgbaImage::new(cw as u32, ch as u32);
    for y in y0..y1 {
        for x in x0..x1 {
            let mut px = img.pixels()[y * w + x].to_srgba_unmultiplied();
            // Rounded corners stay transparent in the saved image.
            let (fx, fy) = ((x - x0) as f32 + 0.5, (y - y0) as f32 + 0.5);
            let dx = (radius - fx).max(fx - (cw - radius)).max(0.0);
            let dy = (radius - fy).max(fy - (ch - radius)).max(0.0);
            if dx > 0.0 && dy > 0.0 && (dx * dx + dy * dy).sqrt() > radius {
                px[3] = 0;
            }
            out.put_pixel((x - x0) as u32, (y - y0) as u32, image::Rgba(px));
        }
    }
    let dir = dirs::picture_dir().or_else(dirs::download_dir).unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("Rustify Rewind {year}.png"));
    out.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}
