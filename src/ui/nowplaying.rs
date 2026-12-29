//! Now Playing: side panel, expanded player, full-screen lyrics, queue, devices, audio quality.

use super::widgets::*;
use crate::api::*;
use crate::app::*;
use crate::lyrics::{current_line, Lyrics};
use crate::player::{fmt_ms, CmdKind};
use crate::theme::{self, with_alpha};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui,
    UiBuilder, Vec2,
};
use crate::market::Ext;
use egui_phosphor::regular as icon;

pub fn side_panel(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let card = ui.max_rect();
    if matches!(app.side, Side::Lyrics | Side::NowPlaying) && app.player.item().is_some() {
        // Now Playing and Lyrics sit on the cover's colours, like the full-screen view.
        let mut c = ui.new_child(UiBuilder::new().max_rect(card));
        c.set_clip_rect(card);
        backdrop(app, &c, card);
    } else {
        ui.painter().rect_filled(card, 12, pal.bg);
    }
    let mut inner = ui.new_child(UiBuilder::new().max_rect(card.shrink(14.0)).layout(Layout::top_down(Align::Min)));
    let ui = &mut inner;
    ui.horizontal(|ui| {
        for (side, label) in [(Side::NowPlaying, "Now Playing"), (Side::Lyrics, "Lyrics"), (Side::Queue, "Queue")] {
            let sel = app.side == side;
            let r = ui.add(egui::Label::new(RichText::new(label).font(theme::bold(14.0)).color(if sel { pal.text } else { pal.text_dim })).sense(Sense::click()));
            if sel {
                ui.painter().line_segment([r.rect.left_bottom() + Vec2::new(0.0, 4.0), r.rect.right_bottom() + Vec2::new(0.0, 4.0)], Stroke::new(2.0, pal.accent_mid()));
            }
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                app.side = side;
            }
            ui.add_space(10.0);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, &pal, icon::X, 15.0, false, "Close").clicked() {
                app.side = Side::None;
            }
        });
    });
    ui.add_space(12.0);
    match app.side {
        Side::Lyrics => {
            if icon_button(ui, &pal, icon::ARROWS_OUT, 16.0, false, "Full-screen lyrics (F)").clicked() {
                app.act(Action::SetOverlay(Overlay::Lyrics));
            }
            lyrics_view(app, ui, false);
        }
        Side::Queue => {
            egui::ScrollArea::vertical().id_salt("queue_scroll").auto_shrink([false, false]).show(ui, |ui| queue_view(app, ui));
        }
        _ => {
            egui::ScrollArea::vertical().id_salt("np_scroll").auto_shrink([false, false]).show(ui, |ui| now_playing_card(app, ui));
        }
    }
    mask_corners(&ui.ctx().layer_painter(ui.layer_id()), card, 12.0, pal.sidebar);
}

fn now_playing_card(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let Some(t) = app.player.item().cloned() else {
        if app.free_mode() {
            empty_state(ui, &pal, icon::MUSIC_NOTES, "Nothing playing", "Pick a song, or import a playlist.");
            return;
        }
        empty_state(ui, &pal, icon::MUSIC_NOTES, "Nothing playing", "Start something on any device and it shows up here.");
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            if pill(ui, &pal, "Choose a device", true).clicked() {
                if let Some(sp) = app.sp.clone() {
                    app.player.refresh_devices(&sp, ui.ctx());
                }
                app.act(Action::OpenModal(|| Modal::Devices));
            }
        });
        return;
    };
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(w), Sense::click());
    let spin = app.s.market.has(crate::market::Ext::Spin);
    ui.painter().rect_filled(rect.translate(Vec2::new(0.0, 8.0)).shrink(8.0), if spin { 255 } else { 10 }, Color32::from_black_alpha(100));
    paint_cover(app, ui, rect, t.image(640), app.s.art_corners.radius(w));
    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Expand").clicked() {
        app.act(Action::SetOverlay(Overlay::NowPlaying));
    }
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(w - 44.0);
            ui.add(egui::Label::new(RichText::new(&t.name).font(theme::black(22.0)).color(pal.text)).wrap());
            ui.add(egui::Label::new(RichText::new(t.artist_line()).font(theme::medium(14.0)).color(pal.text_dim)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let saved = app.store.is_saved(&t.uri);
            let busy = app.store.saved_busy.contains(&t.uri);
            if heart(ui, &pal, saved, busy, 22.0).clicked() && saved.is_some() && !busy {
                let save = saved != Some(true);
                app.act(Action::SetSaved {
                    uris: vec![t.uri.clone()],
                    save,
                    label: if save { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
                    track: Some(Box::new(t.clone())),
                });
            }
        });
    });
    ui.add_space(8.0);
    if !t.is_local && pill(ui, &pal, &format!("{}  Add to playlist", icon::PLUS), false).clicked() {
        app.act(Action::AddToPlaylistPicker(vec![t.uri.clone()]));
    }
    ui.add_space(14.0);
    lyrics_card(app, ui, &t);
    ui.add_space(10.0);
    if app.s.market.has(Ext::Wiki) && !t.is_episode() {
        info_card(ui, &pal, |ui| super::market::about_artist(app, ui, &t));
        ui.add_space(10.0);
    }
    info_card(ui, &pal, |ui| {
        ui.label(RichText::new("About this track").font(theme::bold(15.0)).color(pal.text));
        ui.add_space(6.0);
        if let Some(a) = t.album.as_ref().filter(|a| !a.name.is_empty()) {
            kv(ui, &pal, "Album", &a.name);
            if !a.release_date.is_empty() {
                kv(ui, &pal, "Released", &a.release_date);
            }
            if t.track_number > 0 {
                kv(ui, &pal, "Track", &format!("{} of {}", t.track_number, a.total_tracks.max(t.track_number)));
            }
        }
        if let Some(s) = &t.show {
            kv(ui, &pal, "Podcast", &s.name);
        }
        kv(ui, &pal, "Length", &fmt_ms(t.duration_ms));
        if t.explicit {
            kv(ui, &pal, "Content", "Explicit");
        }
        if let Some(ctx) = app.player.state.as_ref().and_then(|s| s.context.as_ref()) {
            let kind = match ctx.kind.as_str() {
                "playlist" => "a playlist",
                "album" => "an album",
                "artist" => "an artist",
                "collection" => "Liked Songs",
                "show" => "a podcast",
                _ => "Spotify",
            };
            kv(ui, &pal, "Playing from", kind);
        }
    });
    ui.add_space(10.0);
    audio_quality_card(app, ui);
    ui.add_space(10.0);
    // Next in queue
    ensure_queue(app, ui.ctx());
    if let Some(Ok(q)) = app.player.queue.as_ref().and_then(|p| p.ready())
        && let Some(next) = q.queue.first().cloned() {
            info_card(ui, &pal, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Next in queue").font(theme::bold(15.0)).color(pal.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if link_label(ui, &pal, "Open queue", theme::semibold(12.5), pal.text_dim).clicked() {
                            app.side = Side::Queue;
                        }
                    });
                });
                ui.add_space(6.0);
                mini_track(app, ui, &next, Some(0));
            });
        }
}

/// A live preview of the lyrics inside Now Playing; click to open the Lyrics tab.
fn lyrics_card(app: &mut App, ui: &mut Ui, t: &Track) {
    if !app.s.lyrics_enabled || t.is_episode() || t.preview {
        return;
    }
    app.lyrics_wanted = true;
    let Some((_, p)) = app.lyrics.as_ref().filter(|(id, _)| *id == t.uri) else { return };
    let lyrics = match p.ready() {
        Some(Ok(l @ (Lyrics::Synced(_) | Lyrics::Plain(_)))) => l.clone(),
        _ => return,
    };
    let pos = lyric_pos(app);
    let playing = app.player.is_playing();
    let animations = app.s.animations;
    let mut moving = false;
    let resp = Frame::new().fill(Color32::from_black_alpha(70)).corner_radius(12).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Lyrics").font(theme::bold(15.0)).color(Color32::WHITE));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("Open  {}", icon::CARET_RIGHT)).font(theme::semibold(12.5)).color(with_alpha(Color32::WHITE, 0.75)));
            });
        });
        ui.add_space(8.0);
        let w = ui.available_width();
        let font = theme::black(19.0);
        let lh = 23.0;
        match &lyrics {
            Lyrics::Synced(lines) => {
                // Every line is laid out (egui caches the galleys); the view glides to the sung one.
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 132.0), Sense::hover());
                let cur = current_line(lines, pos);
                let fonts_job = |i: usize| {
                    let text = if lines[i].text.trim().is_empty() { "♪" } else { lines[i].text.as_str() };
                    if Some(i) == cur {
                        let next = lines.get(i + 1).map(|l| l.ms).unwrap_or(lines[i].ms + 5000);
                        sweep_job(text, font.clone(), lh, Color32::WHITE, 1.0, sung_chars(&lines[i], next, pos), w)
                    } else {
                        plain_job(text, font.clone(), lh, Color32::WHITE, w)
                    }
                };
                let galleys: Vec<_> = (0..lines.len()).map(|i| ui.painter().layout_job(fonts_job(i))).collect();
                let gap = 6.0;
                let mut tops = Vec::with_capacity(lines.len());
                let mut y = 0.0;
                for g in &galleys {
                    tops.push(y);
                    y += g.size().y + gap;
                }
                // The sung line leads the card; the next ones follow below it.
                let target = cur.map(|c| tops[c] - 2.0).unwrap_or(-lh);
                let (off, m) = if animations { glide(ui.ctx(), Id::unique("np_lyrics_glide"), target, 0.55, None) } else { (target, false) };
                moving = m;
                let p = ui.painter().with_clip_rect(rect);
                for (i, g) in galleys.into_iter().enumerate() {
                    let top = rect.top() + tops[i] - off;
                    if top > rect.bottom() || top + g.size().y < rect.top() {
                        continue;
                    }
                    // Brightness by distance from the sung line, faded near the card's edges.
                    let dist = cur.map(|c| (i as i64 - c as i64).unsigned_abs()).unwrap_or(2);
                    let level = match dist {
                        0 => 1.0,
                        1 => 0.42,
                        _ => 0.28,
                    };
                    let mid = top + g.size().y / 2.0;
                    let edge = ((mid - rect.top()) / 22.0).min((rect.bottom() - mid) / 30.0).clamp(0.0, 1.0);
                    let pos = Pos2::new(rect.left(), top);
                    if Some(i) == cur {
                        // The sung line keeps its own per-word colours.
                        p.galley(pos, g, Color32::WHITE);
                    } else {
                        p.galley_with_override_text_color(pos, g, with_alpha(Color32::WHITE, level * edge));
                    }
                }
            }
            Lyrics::Plain(text) => {
                for l in text.lines().filter(|l| !l.trim().is_empty()).take(4) {
                    ui.add(egui::Label::new(RichText::new(l).font(font.clone()).color(with_alpha(Color32::WHITE, 0.85))).wrap());
                    ui.add_space(4.0);
                }
            }
            _ => {}
        }
    });
    if moving {
        app.wants_fast = true;
    } else if playing && matches!(lyrics, Lyrics::Synced(_)) {
        app.wants_ambient = true;
    }
    let r = ui.interact(resp.response.rect, Id::unique("np_lyrics_card"), Sense::click());
    if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Open lyrics").clicked() {
        app.side = Side::Lyrics;
    }
}

fn info_card(ui: &mut Ui, _pal: &theme::Palette, f: impl FnOnce(&mut Ui)) {
    Frame::new().fill(Color32::from_black_alpha(70)).corner_radius(10).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui);
    });
}

fn kv(ui: &mut Ui, pal: &theme::Palette, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(92.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(92.0);
            ui.label(RichText::new(k).color(pal.text_faint).size(12.5));
        });
        ui.add(egui::Label::new(RichText::new(v).color(pal.text).size(13.0)).truncate());
    });
}

/// Honest audio-quality information: the Web API doesn't report stream quality.
pub fn audio_quality_card(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    info_card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::WAVEFORM).size(18.0).color(pal.accent_mid()));
            ui.label(RichText::new("Audio quality").font(theme::bold(15.0)).color(pal.text));
        });
        ui.add_space(4.0);
        if app.free_mode() {
            let src = app.local.current().map(|t| (t.source.label(), t.preview));
            let text = match src {
                Some((_, true)) => "Previews aren't played in Free mode.".to_string(),
                Some((name, false)) => format!("Full-length stream from {name}, decoded by Rustify on this computer."),
                None => "Rustify plays free-mode music itself, on this computer.".into(),
            };
            ui.add(egui::Label::new(RichText::new(text).color(pal.text_dim).size(12.5)).wrap());
            if let Some(f) = &app.local.format {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Decoded: {f}")).font(theme::semibold(12.5)).color(pal.text));
            }
            return;
        }
        let device = app.player.device().cloned();
        let in_app = device.as_ref().and_then(|d| d.id.clone()).is_some_and(|id| Some(id) == crate::player::in_app_device());
        if in_app && app.engine == crate::app::Engine::Soloist {
            let (q, note) = match app.solo_quality.as_str() {
                "" => ("Waiting for Spotify", "Spotify tells Rustify the quality once the song streams."),
                q => (q, "Reported by Spotify's Soloist for this song. Choose the quality in Settings → Sound quality."),
            };
            ui.label(RichText::new(q).font(theme::bold(16.0)).color(if q.starts_with("Lossless") { pal.accent_mid() } else { pal.text }));
            ui.add(egui::Label::new(RichText::new(note).color(pal.text_dim).size(12.5)).wrap());
            return;
        }
        if in_app {
            ui.add(egui::Label::new(RichText::new("Playing inside Rustify through Spotify's web player: up to 256 kbps AAC on Premium, chosen by Spotify. Spotify doesn't offer Lossless to web players.").color(pal.text_dim).size(12.5)).wrap());
            return;
        }
        match device {
            Some(d) => {
                ui.add(egui::Label::new(RichText::new(format!(
                    "Audio is streamed and decoded by {} ({}). Spotify sets the quality there — including Lossless (up to 24-bit/44.1 kHz FLAC) on Premium plans where Spotify offers it.",
                    d.name,
                    d.kind.to_lowercase()
                )).color(pal.text_dim).size(12.5)).wrap());
            }
            None => {
                ui.add(egui::Label::new(RichText::new("No device is active. The device you play on decides the stream quality.").color(pal.text_dim).size(12.5)).wrap());
            }
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new("Spotify's API doesn't tell apps the bitrate of the current stream, so Rustify doesn't show a quality badge it can't verify. To check or change it, use the Media quality setting in Spotify on that device.").color(pal.text_faint).size(12.0)).wrap());
    });
}

/// `place`: where it is in "Next up" (a click plays it), or None for the song playing now.
fn mini_track(app: &mut App, ui: &mut Ui, t: &Track, place: Option<usize>) {
    let pal = app.pal;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().rect_filled(rect, 6, with_alpha(pal.text, 0.06 * hover));
    let art = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::splat(44.0));
    paint_art(app, ui, art, t.image(64), 4, icon::MUSIC_NOTE);
    let x = art.right() + 12.0;
    let w = rect.right() - x - 8.0;
    let p = ui.painter();
    let g = truncate_galley(ui, &t.name, theme::semibold(13.5), pal.text, w, &p.layout_no_wrap(t.name.clone(), theme::semibold(13.5), pal.text));
    p.galley(Pos2::new(x, rect.top() + 8.0), g, pal.text);
    let a = t.artist_line();
    let g = truncate_galley(ui, &a, theme::regular(12.5), pal.text_dim, w, &p.layout_no_wrap(a.clone(), theme::regular(12.5), pal.text_dim));
    p.galley(Pos2::new(x, rect.top() + 28.0), g, pal.text_dim);
    if resp.clicked() && !resp.double_clicked() && !resp.triple_clicked() {
        match place {
            Some(i) => app.act(Action::JumpTo(i, Box::new(t.clone()))),
            None if !app.player.shown_playing() => app.act(Action::TogglePlay),
            None => {}
        }
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let t2 = t.clone();
    resp.context_menu(|ui| super::collection::track_menu(app, ui, &t2, None));
}

fn ensure_queue(app: &mut App, ctx: &egui::Context) {
    let Some(sp) = app.sp.clone() else { return };
    let stale = app.player.queue_for != app.player.reported_uri();
    if app.player.queue.is_none() || (stale && app.player.queue.as_ref().is_some_and(|p| p.ready().is_some())) {
        app.player.refresh_queue(&sp, ctx);
    }
}

fn queue_view(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    if app.free_mode() {
        ui.label(RichText::new("Now playing").font(theme::bold(15.0)).color(pal.text));
        ui.add_space(4.0);
        match app.local.current().map(|t| t.to_track()) {
            Some(t) => mini_track(app, ui, &t, None),
            None => {
                ui.label(RichText::new("Nothing playing").color(pal.text_dim));
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Next up").font(theme::bold(15.0)).color(pal.text));
        if app.s.market.has(Ext::QueueTime) {
            let (n, ms) = app.local.time_left();
            queue_time(ui, &pal, n, ms);
        }
        ui.add_space(4.0);
        let next = app.local.queue_view();
        if next.is_empty() {
            ui.label(RichText::new("Nothing queued. Right-click any song → Add to queue.").color(pal.text_dim));
        }
        for (i, t) in next.iter().enumerate() {
            let t = t.to_track();
            ui.push_id(i, |ui| mini_track(app, ui, &t, Some(i)));
        }
        return;
    }
    ensure_queue(app, ui.ctx());
    match app.player.queue.as_ref().map(|p| p.ready().cloned()) {
        Some(Some(Ok(q))) => {
            ui.label(RichText::new("Now playing").font(theme::bold(15.0)).color(pal.text));
            ui.add_space(4.0);
            match q.currently_playing.as_ref().or(app.player.item()) {
                Some(t) => {
                    let t = t.clone();
                    mini_track(app, ui, &t, None);
                }
                None => {
                    ui.label(RichText::new("Nothing playing").color(pal.text_dim));
                }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Next up").font(theme::bold(15.0)).color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, &pal, icon::ARROW_CLOCKWISE, 14.0, false, "Refresh queue").clicked()
                        && let Some(sp) = app.sp.clone() {
                            app.player.refresh_queue(&sp, ui.ctx());
                        }
                });
            });
            if app.s.market.has(Ext::QueueTime) {
                queue_time(ui, &pal, q.queue.len(), q.queue.iter().map(|t| t.duration_ms).sum());
            }
            ui.add_space(4.0);
            if q.queue.is_empty() {
                ui.label(RichText::new("Your queue is empty. Right-click any song → Add to queue.").color(pal.text_dim));
            }
            for (i, t) in q.queue.iter().enumerate() {
                let t = t.clone();
                ui.push_id(i, |ui| mini_track(app, ui, &t, Some(i)));
            }
            ui.add_space(10.0);
            ui.add(egui::Label::new(RichText::new(format!("{}  Spotify's API lets apps add to the queue but not reorder or remove items.", icon::INFO)).small().color(pal.text_faint)).wrap());
        }
        Some(Some(Err(e))) => {
            if error_state(ui, &pal, &e.to_string()) {
                app.player.queue = None;
            }
        }
        _ => skeleton_rows(ui, &pal, 5, 52.0),
    }
}

fn queue_time(ui: &mut Ui, pal: &theme::Palette, n: usize, ms: u64) {
    if n > 0 {
        let min = ms.div_ceil(60_000);
        let time = if min >= 60 { format!("{} h {} min", min / 60, min % 60) } else { format!("{min} min") };
        ui.label(RichText::new(format!("{}, {time}", songs(n as u64))).size(12.5).color(pal.text_dim));
    }
}

// ---------------------------------------------------------------------------------------------
// Lyrics

pub fn lyrics_view(app: &mut App, ui: &mut Ui, big: bool) {
    let pal = app.pal;
    app.lyrics_wanted = true;
    if !app.s.lyrics_enabled {
        lyrics_message(ui, &pal, icon::MICROPHONE_SLASH, "Lyrics are turned off", "Turn them on in Settings → Lyrics.", big);
        return;
    }
    let Some(track) = app.player.item().cloned() else {
        lyrics_message(ui, &pal, icon::MICROPHONE_STAGE, "Play something to see lyrics", "", big);
        return;
    };
    if track.is_episode() {
        lyrics_message(ui, &pal, icon::MICROPHONE, "No lyrics for podcasts", "", big);
        return;
    }
    if track.preview {
        lyrics_message(ui, &pal, icon::MICROPHONE_SLASH, "No lyrics for previews", "A 30-second preview starts mid-song, so timed lyrics can't line up with it.", big);
        return;
    }
    let state = app.lyrics.as_ref().filter(|(id, _)| *id == track.uri).map(|(_, p)| p.ready().cloned());
    let lyrics = match state {
        Some(Some(Ok(l))) => l,
        Some(Some(Err(e))) => {
            lyrics_message(ui, &pal, icon::WIFI_SLASH, "Couldn't load lyrics", &e, big);
            ui.vertical_centered(|ui| {
                if pill(ui, &pal, "Try again", false).clicked() {
                    app.lyrics = None;
                }
            });
            return;
        }
        _ => {
            ui.add_space(if big { 80.0 } else { 20.0 });
            skeleton_lines(ui, &pal, if big { 7 } else { 6 }, if big { 34.0 } else { 20.0 });
            return;
        }
    };
    let scale = app.s.lyrics_scale;
    // Big, bold lines that scale with the space they have (a phone gets smaller ones).
    let fs = if big { (ui.available_width() * 0.062).clamp(26.0, 46.0) * scale } else { 22.0 * scale };
    let gap = if big { fs * 0.5 } else { 12.0 };
    let align = if app.s.lyrics_centered && !big { Align::Center } else { Align::Min };
    // Lyrics always sit on the cover-coloured backdrop: translucent white reads best there.
    let base = Color32::WHITE;
    match &lyrics {
        Lyrics::Synced(lines) => {
            let pos = lyric_pos(app);
            let cur = current_line(lines, pos);
            // Line fades are timed here rather than with egui's animations, which repaint at the
            // display's full rate; this keeps lyrics within the app's ~30 fps animation budget.
            let key = Id::unique(("lyrics_line_change", big));
            let now_t = ui.input(|i| i.time);
            // Stored: (line shown, line before it, when it changed).
            let (stored, mut prev_cur, mut changed_at) = ui.ctx().data(|d| d.get_temp::<(Option<usize>, Option<usize>, f64)>(key)).unwrap_or((cur, cur, -100.0));
            if stored != cur {
                prev_cur = stored;
                changed_at = now_t;
            }
            ui.ctx().data_mut(|d| d.insert_temp(key, (cur, prev_cur, changed_at)));
            let fade = if app.s.animations { ((now_t - changed_at) as f32 / 0.45).clamp(0.0, 1.0) } else { 1.0 };
            let fade = 1.0 - (1.0 - fade).powi(3);
            if fade < 1.0 {
                app.wants_anim = true;
            }
            let level = |c: Option<usize>, i: usize| match c.map(|c| (i as i64 - c as i64).unsigned_abs()).unwrap_or(i as u64 + 1) {
                0 => 1.0,
                1 => 0.5,
                2 => 0.4,
                3 => 0.32,
                _ => 0.26f32,
            };
            // Lyrics only move while music plays; line fades are driven by egui's own animations.
            if app.player.is_playing() {
                app.wants_anim = true;
            }
            toolbar(app, ui, &lyrics, true, big);
            let id = Id::unique(("lyrics_scroll", big));
            let user_scrolled_at = ui.ctx().data(|d| d.get_temp::<f64>(id.with("user"))).unwrap_or(-100.0);
            let now = ui.input(|i| i.time);
            // Follow the sung line with an eased glide (egui's own scroll-to jumps in ~0.2 s).
            // The line's position comes from the previous frame's layout.
            let follow = now - user_scrolled_at > 3.0;
            let was_following = ui.ctx().data(|d| d.get_temp::<bool>(id.with("following"))).unwrap_or(true);
            let actual = ui.ctx().data(|d| d.get_temp::<f32>(id.with("actual"))).unwrap_or(0.0);
            let target = ui.ctx().data(|d| d.get_temp::<f32>(id.with("target")));
            let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if follow && let Some(target) = target {
                let (y, moving) = glide(ui.ctx(), id.with("glide"), target, 0.65, (!was_following).then_some(actual));
                area = area.vertical_scroll_offset(y.max(0.0));
                if moving && app.s.animations {
                    app.wants_fast = true;
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(id.with("following"), follow));
            let mut follow_y: Option<f32> = None;
            let out = area.show(ui, |ui| {
                let content_top = ui.max_rect().top();
                let clip = ui.clip_rect();
                let view_h = clip.height();
                // Lines fade out as they approach the top and bottom edges of the view.
                let edge = |y: f32| ((y - clip.top() + 10.0) / (view_h * 0.16)).min((clip.bottom() - y) / (view_h * 0.22)).clamp(0.0, 1.0);
                // Keep the sung line about a third of the way down the view.
                let mut follow_at = |r: Rect| follow_y = Some((r.top() - content_top - view_h * if big { 0.32 } else { 0.25 }).max(0.0));
                ui.with_layout(Layout::top_down(align), |ui| {
                    ui.add_space(if big { view_h * 0.32 } else { view_h * 0.25 });
                    // Intro: animated dots until the first line starts.
                    let first = lines.first().map(|l| l.ms).unwrap_or(0);
                    if first > 3000 {
                        let active = cur.is_none();
                        let r = gap_dots(ui, fs, base, active, pos as f32 / first as f32, id.with("intro"));
                        if active {
                            follow_at(r);
                        }
                        ui.add_space(gap);
                    }
                    for (i, line) in lines.iter().enumerate() {
                        let a = egui::lerp(level(prev_cur, i)..=level(cur, i), fade) * edge(ui.cursor().top() + fs * 0.6);
                        if line.text.trim().is_empty() {
                            // Instrumental break: dots that fill up as the break plays out.
                            let next = lines.get(i + 1).map(|l| l.ms).unwrap_or(line.ms + 6000).max(line.ms + 1);
                            let active = cur == Some(i);
                            let p = (pos.saturating_sub(line.ms)) as f32 / (next - line.ms) as f32;
                            let r = gap_dots(ui, fs, base, active, p, id.with(("gap", i)));
                            if active {
                                follow_at(r);
                            }
                            ui.add_space(gap);
                            continue;
                        }
                        let active = cur == Some(i);
                        // Before the first line, it is the next one up.
                        let dist = cur.map(|c| (i as i64 - c as i64).unsigned_abs()).unwrap_or(i as u64 + 1);
                        let next_ms = lines.get(i + 1).map(|l| l.ms).unwrap_or(line.ms + 5000);
                        let sw = if active { sweep(line, next_ms, pos) } else { Sweep::default() };
                        let anim = app.s.animations;
                        let size = fs;
                        let font = theme::bold(size);
                        let lh = size * 1.18;
                        let wrap_w = ui.available_width();
                        // Like Spicy Lyrics: every line is translucent white, and lines further from the
                        // sung one are softly out of focus. The sung line lights up word by word (drawn
                        // on top; its label stays for clicking and selecting).
                        let blur = if anim && !active { (dist as f32 * 0.9).min(4.0) * size / 40.0 } else { 0.0 };
                        let crisp = if active { 0.0 } else { a * (1.0 - (blur / (4.0 * size / 40.0)) * 0.4) };
                        let fx = ui.painter().add(egui::Shape::Noop);
                        let galley = ui.painter().layout_job(plain_job(&line.text, font, lh, with_alpha(base, crisp), wrap_w));
                        let r = ui.add(egui::Label::new(galley.clone()).selectable(true).sense(Sense::click()));
                        let mut shapes = Vec::new();
                        if blur > 0.3 {
                            for k in 0..6 {
                                let off = Vec2::angled(k as f32 * std::f32::consts::TAU / 6.0 + 0.4) * blur;
                                shapes.push(egui::epaint::TextShape::new(r.rect.min + off, galley.clone(), base).with_override_text_color(with_alpha(base, a * 0.11)).into());
                            }
                        }
                        if active {
                            paint_sung_line(ui, &galley, r.rect.min, &line.text, &sw, size, a, if anim { fade } else { 0.0 });
                        }
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            shapes.push(egui::Shape::from(egui::epaint::RectShape::filled(r.rect.expand2(Vec2::new(12.0, 6.0)), 10, with_alpha(base, 0.07))));
                        }
                        ui.painter().set(fx, egui::Shape::Vec(shapes));
                        // How it's read, and what it means.
                        let (read, meant) = app.lyric_extras(&track.uri, i);
                        let mut whole = r.rect;
                        for (text, k) in [(read, 0.72), (meant, 0.6)].into_iter().filter(|(t, _)| !t.is_empty()) {
                            let small = RichText::new(text).font(theme::semibold((fs * 0.5).max(12.0))).color(with_alpha(base, a * k));
                            whole = whole.union(ui.add(egui::Label::new(small).wrap()).rect);
                        }
                        let r = r.on_hover_text("Click to play from here · drag to select · Ctrl+C to copy");
                        if r.clicked() {
                            app.act(Action::SeekTo(line.ms));
                        }
                        r.context_menu(|ui| {
                            if menu_item(ui, icon::COPY, "Copy line").clicked() {
                                app.act(Action::CopyText(line.text.clone(), "Line copied".into()));
                                ui.close();
                            }
                            if !cfg!(target_os = "android") && menu_item(ui, icon::IMAGE, "Make a lyric card").clicked() {
                                app.modal = Some(card_from(&lyrics, i));
                                ui.close();
                            }
                            if menu_item(ui, icon::COPY, "Copy all lyrics").clicked() {
                                app.act(Action::CopyText(lyrics.full_text(), "Lyrics copied".into()));
                                ui.close();
                            }
                            if menu_item(ui, icon::PLAY, "Play from this line").clicked() {
                                app.act(Action::SeekTo(line.ms));
                                ui.close();
                            }
                        });
                        if Some(i) == cur {
                            follow_at(whole);
                        }
                        ui.add_space(gap);
                    }
                    ui.add_space(view_h * 0.5);
                    source_note(ui, &pal);
                });
            });
            ui.ctx().data_mut(|d| {
                d.insert_temp(id.with("actual"), out.state.clamped_offset().y);
                match follow_y {
                    Some(y) => d.insert_temp(id.with("target"), y),
                    None => d.insert_temp(id.with("target"), 0.0f32),
                }
            });
            // Let the user scroll freely; auto-follow resumes after 3 s.
            if ui.rect_contains_pointer(out.inner_rect) && ui.input(|i| i.smooth_scroll_delta.y.abs() > 0.0) {
                ui.ctx().data_mut(|d| d.insert_temp(id.with("user"), now));
            }
        }
        Lyrics::Plain(text) => {
            toolbar(app, ui, &lyrics, false, big);
            egui::ScrollArea::vertical().id_salt(("plain_lyrics", big)).auto_shrink([false, false]).show(ui, |ui| {
                ui.with_layout(Layout::top_down(align), |ui| {
                    ui.add_space(24.0);
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = ui.available_width();
                    let big_line = egui::TextFormat { font_id: theme::bold(fs * 0.78), color: with_alpha(base, 0.85), line_height: Some(fs * 1.25), ..Default::default() };
                    let small_line = egui::TextFormat { font_id: theme::semibold((fs * 0.45).max(12.0)), color: with_alpha(base, 0.6), line_height: Some((fs * 0.7).max(18.0)), ..Default::default() };
                    for (i, l) in text.lines().enumerate() {
                        job.append(&format!("{}{l}", if i > 0 { "\n" } else { "" }), 0.0, big_line.clone());
                        let (read, meant) = app.lyric_extras(&track.uri, i);
                        for t in [read, meant].iter().filter(|t| !t.is_empty()) {
                            job.append(&format!("\n{t}"), 0.0, small_line.clone());
                        }
                    }
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                    ui.add_space(30.0);
                    source_note(ui, &pal);
                });
            });
        }
        Lyrics::Instrumental => lyrics_message(ui, &pal, icon::MUSIC_NOTES, "Instrumental", "Enjoy the music — this track has no lyrics.", big),
        Lyrics::NotFound => lyrics_message(ui, &pal, icon::MICROPHONE_SLASH, "No lyrics for this song", "LRCLIB doesn't have lyrics for it yet.", big),
    }
}

/// Ease a value toward `target` over `dur` seconds (ease-out cubic). `reset` restarts the glide
/// from `from_now`, e.g. the user's own scroll position. Returns (value, still moving).
fn glide(ctx: &egui::Context, id: Id, target: f32, dur: f64, reset: Option<f32>) -> (f32, bool) {
    let now = ctx.input(|i| i.time);
    let (mut from, mut to, mut start) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(id)).unwrap_or((target, target, -100.0));
    let at = |from: f32, to: f32, start: f64| {
        let t = ((now - start) / dur).clamp(0.0, 1.0) as f32;
        from + (to - from) * (1.0 - (1.0 - t).powi(3))
    };
    if let Some(r) = reset {
        (from, to, start) = (r, target, now);
    } else if (to - target).abs() > 0.5 {
        (from, to, start) = (at(from, to, start), target, now);
    }
    ctx.data_mut(|d| d.insert_temp(id, (from, to, start)));
    (at(from, to, start), now - start < dur)
}

/// How many characters of a line have been sung. LRCLIB times whole lines, so the pace within a
/// line is estimated: spread evenly over the time words usually take, capped by the next line.
pub fn sung_chars(line: &crate::lyrics::Line, next: u64, pos: u64) -> f32 {
    sweep(line, next, pos).sung
}

/// Where the singing is inside a line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sweep {
    /// Characters sung so far (fractional: the current letter is part-way).
    pub sung: f32,
    /// How strongly a note is being held right now, 0..1.
    pub held: f32,
    /// The word being sung: [start, end) in characters.
    pub word: (usize, usize),
}

/// Progress through a line. With word timings from the lyrics it's exact: each word or syllable
/// lights up over its own time, a gap waits, and a long one is a held note. With only the line's
/// time, words go by at an estimated pace and no note is ever shown as held (that would be a guess).
pub fn sweep(line: &crate::lyrics::Line, next: u64, pos: u64) -> Sweep {
    let text = &line.text;
    let n = text.chars().count();
    let natural = |chars: usize| 260.0 + 70.0 * chars as f32;
    if !line.words.is_empty() {
        let Some(k) = line.words.iter().rposition(|w| w.ms <= pos) else { return Sweep::default() };
        let w = line.words[k];
        let after = line.words.get(k + 1);
        // Up to the next word, without the space before it.
        let we = after.map(|a| a.at).unwrap_or(n).max(w.at);
        let we = we - text.chars().skip(w.at).take(we - w.at).collect::<Vec<_>>().iter().rev().take_while(|c| c.is_whitespace()).count();
        let limit = after.map(|a| a.ms).unwrap_or(next.min(w.ms + 6_000));
        let end = w.end.unwrap_or(limit).min(limit.max(w.ms + 1)).max(w.ms + 1);
        let (into, len) = ((pos - w.ms) as f32, (end - w.ms) as f32);
        let kf = (into / len).min(1.0);
        // (Without its own end time a word may include a breath: ask for a bit more.)
        let held = if len >= if w.end.is_some() { 900.0 } else { 1100.0 } && len >= natural(we - w.at) + 350.0 {
            (into / 260.0).min(1.0) * (1.0 - ((kf - 0.85) / 0.15).clamp(0.0, 1.0))
        } else {
            0.0
        };
        return Sweep { sung: w.at as f32 + (we - w.at) as f32 * kf, held, word: (w.at, we) };
    }
    let starts: Vec<usize> = std::iter::once(0).chain(text.chars().enumerate().filter(|(_, c)| *c == ' ').map(|(i, _)| i + 1)).collect();
    let word_end = |k: usize| starts.get(k + 1).map(|s| s - 1).unwrap_or(n);
    let lens: Vec<f32> = (0..starts.len()).map(|k| natural(word_end(k) - starts[k])).collect();
    let sum: f32 = lens.iter().sum();
    // Squeezed into a tight line, stretched a little in a roomy one; after that the line waits.
    let total = (next.max(line.ms + 400) - line.ms) as f32 - 250.0;
    let pace = (total.max(300.0) / sum).min(1.35);
    let t = pos.saturating_sub(line.ms) as f32;
    let mut acc = 0.0;
    for (k, d) in lens.iter().map(|d| d * pace).enumerate() {
        if t < acc + d {
            let (ws, we) = (starts[k], word_end(k));
            return Sweep { sung: ws as f32 + (we - ws) as f32 * (t - acc) / d, held: 0.0, word: (ws, we) };
        }
        acc += d;
    }
    Sweep { sung: n as f32, held: 0.0, word: (starts[starts.len() - 1], n) }
}

/// Where the lyrics are: the song's position plus the user's offset. The small lead makes up for
/// the light needing a moment to come on.
pub fn lyric_pos(app: &App) -> u64 {
    (app.player.progress_ms() as i64 + app.s.lyrics_offset_ms + 80).max(0) as u64
}

/// Screen rectangles of each glyph in a laid-out galley, in character order.
fn glyph_rects(galley: &egui::Galley, origin: Pos2) -> Vec<Rect> {
    let mut v = Vec::new();
    for row in &galley.rows {
        for g in &row.row.glyphs {
            let min = origin + row.pos.to_vec2() + Vec2::new(g.pos.x, g.pos.y - g.font_ascent);
            v.push(Rect::from_min_size(min, Vec2::new(g.advance_width, g.font_height)));
        }
    }
    v
}


fn plain_job(text: &str, font: egui::FontId, line_height: f32, color: Color32, wrap: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat { font_id: font, color, line_height: Some(line_height), ..Default::default() },
    );
    job.wrap.max_width = wrap;
    job
}

/// Per-character colours: sung characters bright, a soft three-character edge, the rest dim.
fn sweep_job(text: &str, font: egui::FontId, line_height: f32, base: Color32, alpha: f32, sung: f32, wrap: f32) -> egui::text::LayoutJob {
    sweep_job_dim(text, font, line_height, base, alpha, sung, wrap, 0.62)
}

/// `dim` is the brightness of not-yet-sung characters (0 = invisible, used for the glow layer).
#[allow(clippy::too_many_arguments)]
fn sweep_job_dim(text: &str, font: egui::FontId, line_height: f32, base: Color32, alpha: f32, sung: f32, wrap: f32, dim: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap;
    let dim = with_alpha(base, dim * alpha);
    let lit = with_alpha(base, alpha);
    let mut buf = [0u8; 4];
    for (ci, ch) in text.chars().enumerate() {
        let f = ((sung - ci as f32) / 3.0 + 0.5).clamp(0.0, 1.0);
        let color = theme::lerp_color(dim, lit, f * f * (3.0 - 2.0 * f));
        job.append(ch.encode_utf8(&mut buf), 0.0, egui::TextFormat { font_id: font.clone(), color, line_height: Some(line_height), ..Default::default() });
    }
    job
}

// Spicy Lyrics' word animation, as a word goes from unsung (0) to sung (1): it starts a touch
// small and low, swells and lifts as it's sung, then settles; its glow comes in fast and fades.
const WORD_SCALE: [(f32, f32); 3] = [(0.0, 0.95), (0.7, 1.04), (1.0, 1.0)];
const WORD_LIFT: [(f32, f32); 3] = [(0.0, 0.01), (0.9, -1.0 / 60.0), (1.0, 0.0)]; // em, down is +
const WORD_GLOW: [(f32, f32); 4] = [(0.0, 0.0), (0.15, 1.0), (0.6, 1.0), (1.0, 0.0)];

/// Smoothly interpolated keyframes.
fn keyframes(keys: &[(f32, f32)], t: f32) -> f32 {
    for w in keys.windows(2) {
        if t <= w[1].0 {
            let k = ((t - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
            return w[0].1 + (w[1].1 - w[0].1) * k * k * (3.0 - 2.0 * k);
        }
    }
    keys.last().map_or(0.0, |k| k.1)
}

/// Font sizes in half-pixel steps: each size egui sees gets its own glyphs, so free-running
/// sizes would keep adding to the font atlas.
fn step_size(px: f32) -> f32 {
    (px * 2.0).round() / 2.0
}

/// The sung line, word by word: a soft-edged fill of light, a swell and lift, and a glow. A held
/// note swells letter by letter around the one being sung. `enter` eases the effect in as the
/// line becomes the sung one.
#[allow(clippy::too_many_arguments)]
fn paint_sung_line(ui: &Ui, galley: &egui::Galley, origin: Pos2, text: &str, sw: &Sweep, size: f32, a: f32, enter: f32) {
    let painter = ui.painter();
    let chars: Vec<char> = text.chars().collect();
    let rects = glyph_rects(galley, origin);
    if rects.len() != chars.len() {
        // Text egui shapes differently from its characters: light the line as one sweep.
        let g = painter.layout_job(sweep_job(text, theme::bold(size), size * 1.18, Color32::WHITE, a, sw.sung, galley.job.wrap.max_width));
        painter.galley(origin, g, Color32::WHITE);
        return;
    }
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        // A word, split where it wraps onto the next row (only words longer than a row do).
        let s = i;
        while i < chars.len() && !chars[i].is_whitespace() && (rects[i].top() - rects[s].top()).abs() < 1.0 {
            i += 1;
        }
        let word: String = chars[s..i].iter().collect();
        let wr = rects[s..i].iter().fold(Rect::NOTHING, |acc, r| acc.union(*r));
        let p = ((sw.sung - s as f32) / (i - s) as f32).clamp(0.0, 1.0);
        // (The held part may be one syllable inside the word.)
        let held = if (s..i).contains(&sw.word.0) { sw.held * enter } else { 0.0 };
        if held > 0.04 {
            for (k, ch) in word.chars().enumerate() {
                let local = sw.sung - s as f32;
                let d = (k as f32 + 0.5 - local).abs();
                let near = 1.0 / (1.0 + d.powf(2.8));
                let fill = (sw.sung - (s + k) as f32).clamp(0.0, 1.0);
                let scale = 1.0 + 0.16 * held * near;
                let lift = -size * (1.0 / 56.0 + 0.04 * near) * held;
                paint_glyphs(painter, &ch.to_string(), rects[s + k].center() + Vec2::new(0.0, lift), size * scale, fill, held / (1.0 + 0.9 * d), size, a);
            }
        } else {
            let scale = 1.0 + (keyframes(&WORD_SCALE, p) - 1.0) * enter;
            let lift = keyframes(&WORD_LIFT, p) * size * enter;
            paint_glyphs(painter, &word, wr.center() + Vec2::new(0.0, lift), size * scale, p, keyframes(&WORD_GLOW, p) * enter, size, a);
        }
    }
}

/// `text` centred at `center`, lit from the left up to `fill` (0..=1) with a soft edge, and a
/// glow behind it of strength `glow`.
#[allow(clippy::too_many_arguments)]
fn paint_glyphs(painter: &egui::Painter, text: &str, center: Pos2, px: f32, fill: f32, glow: f32, size: f32, a: f32) {
    let white = Color32::WHITE;
    let g = painter.layout_no_wrap(text.to_string(), theme::bold(step_size(px)), white);
    let pos = center - g.size() / 2.0;
    let gr = Rect::from_min_size(pos, g.size());
    if glow > 0.02 {
        painter.add(theme::radial_blob_shape(gr.center(), gr.width() * 0.55 + size * 0.55, with_alpha(white, 0.14 * glow * a)));
        for k in 0..6 {
            let off = Vec2::angled(k as f32 * std::f32::consts::TAU / 6.0) * size * (0.04 + 0.05 * glow);
            painter.add(egui::epaint::TextShape::new(pos + off, g.clone(), white).with_override_text_color(with_alpha(white, 0.09 * glow * a)));
        }
    }
    let (lit, dim) = (a, a * 0.45);
    let band = |x0: f32, x1: f32, alpha: f32| {
        if x1 > x0 {
            let clip = Rect::from_x_y_ranges(x0..=x1, gr.expand(size * 0.3).y_range()).intersect(painter.clip_rect());
            painter.with_clip_rect(clip).add(egui::epaint::TextShape::new(pos, g.clone(), white).with_override_text_color(with_alpha(white, alpha)));
        }
    };
    if fill <= 0.0 {
        return band(gr.left() - 2.0, gr.right() + 2.0, dim);
    }
    if fill >= 1.0 {
        return band(gr.left() - 2.0, gr.right() + 2.0, lit);
    }
    // The edge travels from just before the word to just after it.
    let edge = (gr.width() * 0.3).max(size * 0.3);
    let x = gr.left() - edge / 2.0 + fill * (gr.width() + edge);
    band(gr.left() - 2.0, x - edge / 2.0, lit);
    for k in 0..4 {
        let f = (k as f32 + 0.5) / 4.0;
        band(x - edge / 2.0 + edge * k as f32 / 4.0, x - edge / 2.0 + edge * (k + 1) as f32 / 4.0, lit + (dim - lit) * f);
    }
    band(x + edge / 2.0, gr.right() + 2.0, dim);
}

/// Three dots that fill in turn as an instrumental break progresses, breathing while active.
fn gap_dots(ui: &mut Ui, fs: f32, color: Color32, active: bool, progress: f32, id: Id) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(fs * 2.0, fs * 1.0), Sense::hover());
    let shown = ui.ctx().animate_bool_with_time(id, active, 0.35);
    let t = ui.input(|i| i.time) as f32;
    let breathe = 1.0 + 0.10 * shown * (t * 2.6).sin();
    for k in 0..3 {
        let fill = (progress.clamp(0.0, 1.0) * 3.0 - k as f32).clamp(0.0, 1.0) * shown;
        let r = fs * 0.15 * breathe * (0.8 + 0.2 * fill);
        let c = Pos2::new(rect.left() + fs * 0.22 + k as f32 * fs * 0.56, rect.center().y);
        ui.painter().circle_filled(c, r, with_alpha(color, 0.22 + 0.78 * fill));
    }
    rect
}

fn skeleton_lines(ui: &mut Ui, pal: &theme::Palette, n: usize, h: f32) {
    let t = ui.input(|i| i.time) as f32;
    for i in 0..n {
        let w = ui.available_width() * [0.7, 0.55, 0.8, 0.45, 0.65, 0.75, 0.5][i % 7];
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let a = 0.05 + 0.04 * ((t * 2.2 - i as f32 * 0.35).sin() * 0.5 + 0.5);
        ui.painter().rect_filled(rect, (h / 3.0) as u8, with_alpha(pal.text, a));
        ui.add_space(h * 0.6);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

fn toolbar(app: &mut App, ui: &mut Ui, lyrics: &Lyrics, synced: bool, big: bool) {
    let pal = app.pal;
    ui.horizontal(|ui| {
        ui.label(RichText::new(if synced { "SYNCED" } else { "UNSYNCED" }).font(theme::bold(10.5)).color(pal.text_faint))
            .on_hover_text(if synced { "Lines highlight in time with the music" } else { "Only plain lyrics are available for this song — no timing." });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, &pal, icon::COPY, 15.0, false, "Copy all lyrics").clicked() {
                app.act(Action::CopyText(lyrics.full_text(), "Lyrics copied".into()));
            }
            if !cfg!(target_os = "android") && icon_button(ui, &pal, icon::IMAGE, 15.0, false, "Make a lyric card").clicked() {
                let at = match lyrics {
                    Lyrics::Synced(l) => current_line(l, lyric_pos(app)).unwrap_or(0),
                    _ => 0,
                };
                app.modal = Some(card_from(lyrics, at));
            }
            let problem = app.translation.as_ref().filter(|_| !app.s.translate_to.is_empty()).and_then(|(_, p)| p.ready()).and_then(|r| r.as_ref().err()).cloned();
            let tip = match &problem {
                Some(e) => e.as_str(),
                None if app.s.translate_to.is_empty() => "Translate",
                None => "Translation (on)",
            };
            let glyph = if problem.is_some() { icon::WARNING_CIRCLE } else { icon::TRANSLATE };
            if icon_button(ui, &pal, glyph, 15.0, !app.s.translate_to.is_empty(), tip).clicked() {
                app.modal = Some(Modal::Translate);
            }
            if synced {
                if icon_button(ui, &pal, icon::PLUS, 14.0, false, "Lyrics later (+0.25 s)").clicked() {
                    app.s.lyrics_offset_ms += 250;
                    app.dirty = true;
                }
                let off = app.s.lyrics_offset_ms;
                let r = ui.label(RichText::new(format!("{:+.2}s", off as f32 / 1000.0)).small().color(if off == 0 { pal.text_faint } else { pal.accent_mid() }));
                if r.on_hover_text("Timing offset — double-click to reset").double_clicked() {
                    app.s.lyrics_offset_ms = 0;
                    app.dirty = true;
                }
                if icon_button(ui, &pal, icon::MINUS, 14.0, false, "Lyrics earlier (−0.25 s)").clicked() {
                    app.s.lyrics_offset_ms -= 250;
                    app.dirty = true;
                }
            }
            if !big && icon_button(ui, &pal, icon::TEXT_AA, 15.0, false, "Text size").clicked() {
                app.s.lyrics_scale = if app.s.lyrics_scale >= 1.4 { 0.85 } else { app.s.lyrics_scale + 0.15 };
                app.dirty = true;
            }
        });
    });
}

/// The lyric card dialog, starting at line `i` (empty lines left out).
fn card_from(lyrics: &Lyrics, i: usize) -> Modal {
    let lines = lyrics.lines();
    let first = lines.iter().take(i).filter(|l| !l.trim().is_empty()).count();
    let all: Vec<String> = lines.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let first = first.min(all.len().saturating_sub(1));
    Modal::Card { all, first, count: 2, square: false, drawn: None }
}

fn source_note(ui: &mut Ui, pal: &theme::Palette) {
    ui.label(RichText::new("Lyrics from LRCLIB, a community lyrics database").small().color(pal.text_faint));
    ui.add_space(20.0);
}

fn lyrics_message(ui: &mut Ui, pal: &theme::Palette, glyph: &str, title: &str, body: &str, big: bool) {
    ui.add_space(if big { 120.0 } else { 40.0 });
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(glyph).size(if big { 48.0 } else { 32.0 }).color(pal.text_faint));
        ui.add_space(10.0);
        ui.label(RichText::new(title).font(theme::bold(if big { 28.0 } else { 18.0 })).color(pal.text));
        if !body.is_empty() {
            ui.add(egui::Label::new(RichText::new(body).color(pal.text_dim)).wrap());
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Devices

pub fn device_list(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.set_min_width(300.0);
    if app.free_mode() {
        ui.label(RichText::new("This computer").font(theme::bold(16.0)).color(pal.text));
        ui.add(egui::Label::new(RichText::new("In Free mode Rustify plays the music itself, through this computer's default audio output.").color(pal.text_dim)).wrap());
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Connect to a device").font(theme::bold(16.0)).color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, &pal, icon::ARROW_CLOCKWISE, 14.0, false, "Refresh").clicked()
                && let Some(sp) = app.sp.clone() {
                    app.player.refresh_devices(&sp, ui.ctx());
                }
        });
    });
    ui.add_space(6.0);
    if app.player.devices.is_none()
        && let Some(sp) = app.sp.clone() {
            app.player.refresh_devices(&sp, ui.ctx());
        }
    match app.player.devices.as_ref().map(|p| p.ready().cloned()) {
        Some(Some(Ok(devices))) => {
            if devices.is_empty() {
                ui.add(egui::Label::new(RichText::new("No devices found. Open Spotify on this computer, your phone or a speaker — Rustify controls playback through Spotify Connect.").color(pal.text_dim)).wrap());
                ui.add_space(10.0);
                if pill(ui, &pal, "Open Spotify on this PC", true).clicked() {
                    app.act(Action::OpenExternal("spotify:".into()));
                }
            }
            let switching = app.player.pending(CmdKind::Transfer);
            for d in devices {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), if d.is_restricted { Sense::hover() } else { Sense::click() });
                let hover = anim(ui, resp.id.with("h"), resp.hovered());
                let p = ui.painter();
                let col = if d.is_active { pal.accent_mid() } else { pal.text };
                p.rect_filled(rect, 8, if d.is_active { with_alpha(pal.accent, 0.12) } else { with_alpha(pal.text, 0.06 * hover) });
                p.text(rect.left_center() + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, d.icon(), theme::regular(22.0), col);
                p.text(Pos2::new(rect.left() + 50.0, rect.center().y - 8.0), Align2::LEFT_CENTER, &d.name, theme::semibold(14.0), col);
                let mut sub = if d.is_active { "Listening on this device".to_string() } else { d.kind.clone() };
                if d.is_private_session {
                    sub.push_str(" • Private session");
                }
                if d.is_restricted {
                    sub = "Can't be controlled by apps".into();
                }
                p.text(Pos2::new(rect.left() + 50.0, rect.center().y + 10.0), Align2::LEFT_CENTER, sub, theme::regular(12.0), pal.text_dim);
                if d.is_active {
                    theme::draw_equalizer(p, Rect::from_center_size(rect.right_center() - Vec2::new(20.0, 0.0), Vec2::new(14.0, 12.0)), col, ui.input(|i| i.time), app.player.is_playing());
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !d.is_active && !switching
                    && let Some(id) = &d.id {
                        app.act(Action::Transfer(id.clone()));
                        ui.close();
                    }
            }
        }
        Some(Some(Err(e))) => {
            ui.label(RichText::new(e.to_string()).color(pal.danger));
        }
        _ => skeleton_rows(ui, &pal, 2, 48.0),
    }
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new("Audio plays on the device you pick; its Spotify settings decide the quality.").small().color(pal.text_faint)).wrap());
}

// ---------------------------------------------------------------------------------------------
// Full-screen player: cover and controls beside the lyrics, over the cover's own colours.

/// Soft, slowly drifting glows in the cover's main colours, darkened enough for white text.
pub fn backdrop(app: &mut App, ui: &Ui, rect: Rect) {
    let pal = app.pal;
    if app.s.market.has(Ext::DarkLyrics) {
        ui.painter().rect_filled(rect, if app.overlay == Overlay::None { 12 } else { 0 }, Color32::from_gray(6));
        return;
    }
    let ctx = ui.ctx().clone();
    // The cover itself, blurred and slowly flowing (like Spicy Lyrics). Until it's ready, or
    // with cover colours off, the colour glows below stand in.
    let cover = app.player.item().and_then(|t| t.image(300).map(str::to_owned)).filter(|_| app.s.dynamic_colors);
    if let Some(url) = cover
        && app.cover_background(&ctx, &url) {
            let p = ui.painter().with_clip_rect(rect);
            if app.s.animations && app.player.is_playing() && ui.input(|i| i.viewport().focused.unwrap_or(true)) {
                app.drift += ui.input(|i| i.stable_dt).min(0.1);
                app.wants_ambient = true;
            }
            let t = app.drift;
            let now = ui.input(|i| i.time);
            p.rect_filled(rect, 0, Color32::BLACK);
            let fade = match &app.cover_bg_prev {
                Some((prev, at)) => {
                    let k = if app.s.animations { ((now - at) / 1.0).clamp(0.0, 1.0) as f32 } else { 1.0 };
                    if k < 1.0 {
                        cover_flow(&p, rect, prev.id(), t, 1.0);
                        app.wants_anim = true;
                    }
                    k
                }
                None => 1.0,
            };
            if fade >= 1.0 {
                app.cover_bg_prev = None;
            }
            if let Some((_, tex)) = &app.cover_bg {
                cover_flow(&p, rect, tex.id(), t, fade);
            }
            // Darker overall and a little more at the bottom, so white text always reads.
            p.rect_filled(rect, 0, Color32::from_black_alpha(92));
            theme::gradient_rect(&p, rect, Color32::from_black_alpha(10), Color32::from_black_alpha(90), Vec2::new(0.0, 1.0));
            return;
        }
    let target: Vec<Color32> = app
        .player
        .item()
        .and_then(|t| t.image(64).map(str::to_owned))
        .filter(|_| app.s.dynamic_colors)
        .and_then(|u| app.palette_for(&ctx, &u))
        .unwrap_or_else(|| vec![pal.accent2, pal.accent, theme::lerp_color(pal.accent2, pal.bg, 0.5)]);
    // Ease the shown colours toward the new cover's, so track changes cross-fade.
    let n = 5;
    if app.backdrop.len() != n {
        app.backdrop = (0..n).map(|i| target[i % target.len()]).collect();
    }
    let k = if app.s.animations { 0.04 } else { 1.0 };
    for i in 0..n {
        let want = target[i % target.len()];
        let now = app.backdrop[i];
        app.backdrop[i] = theme::ease_color(now, want, k);
        if app.backdrop[i] != want {
            app.wants_anim = true;
        }
    }
    // Glows are larger than the view: clip so they never bleed onto the title bar.
    let p = ui.painter().with_clip_rect(rect);
    let p = &p;
    let base = theme::lerp_color(app.backdrop[0], Color32::BLACK, 0.55);
    p.rect_filled(rect, 0, base);
    // Slow drift while music plays and the window is in front; frozen otherwise (costs nothing).
    if app.s.animations && app.player.is_playing() && ui.input(|i| i.viewport().focused.unwrap_or(true)) {
        app.drift += ui.input(|i| i.stable_dt).min(0.1);
        app.wants_ambient = true;
    }
    let t = app.drift;
    let anchors = [(0.18, 0.22), (0.82, 0.18), (0.78, 0.82), (0.22, 0.78), (0.5, 0.5)];
    let speeds = [0.34, 0.27, 0.31, 0.23, 0.19];
    let size = rect.width().max(rect.height());
    for (i, ((ax, ay), sp)) in anchors.iter().zip(speeds).enumerate() {
        let ph = t * sp + i as f32 * 1.7;
        let c = rect.min + Vec2::new(rect.width() * (ax + 0.2 * ph.cos()), rect.height() * (ay + 0.2 * (ph * 1.3).sin()));
        let breathe = 1.0 + 0.12 * (ph * 0.8).sin();
        let radius = size * breathe * if i == 4 { 0.5 } else { 0.62 };
        theme::radial_blob(p, c, radius, with_alpha(app.backdrop[i], 0.85));
    }
    // A gentle vignette keeps text crisp on bright covers.
    theme::gradient_rect(p, rect, Color32::from_black_alpha(40), Color32::from_black_alpha(110), Vec2::new(0.0, 1.0));
}

/// Two layers of the blurred cover on a gently warped grid, turning slowly against each other,
/// so the colours flow like liquid. A few hundred vertices: next to nothing to draw.
fn cover_flow(p: &egui::Painter, rect: Rect, tex: egui::TextureId, t: f32, alpha: f32) {
    for (zoom, spin, phase, a) in [(0.58f32, 0.030f32, 0.0f32, 1.0f32), (0.46, -0.045, 1.7, 0.55)] {
        p.add(egui::Shape::mesh(warped_cover_mesh(rect, tex, t, zoom, spin, phase, alpha * a)));
    }
}

fn warped_cover_mesh(rect: Rect, tex: egui::TextureId, t: f32, zoom: f32, spin: f32, phase: f32, alpha: f32) -> egui::Mesh {
    use std::f32::consts::TAU;
    let (nx, ny) = (16usize, 12usize);
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
    let tint = Color32::from_rgba_premultiplied(a, a, a, a);
    // Cover the view without squashing the cover: the longer side spans `zoom` of it.
    let aspect = rect.width() / rect.height().max(1.0);
    let (sx, sy) = if aspect >= 1.0 { (zoom, zoom / aspect) } else { (zoom * aspect, zoom) };
    let (sin, cos) = (t * spin + phase).sin_cos();
    let mut mesh = egui::Mesh::with_texture(tex);
    for j in 0..=ny {
        for i in 0..=nx {
            let (u, v) = (i as f32 / nx as f32, j as f32 / ny as f32);
            let (mut x, mut y) = ((u - 0.5) * sx, (v - 0.5) * sy);
            // A slow liquid warp, then the layer's turn. Stays inside the cover (|x|,|y| < 0.5).
            x += 0.05 * (TAU * (y * 1.3 + t * 0.045 + phase)).sin();
            y += 0.05 * (TAU * (x * 1.1 - t * 0.035 + phase * 0.6)).sin();
            let uv = Pos2::new(0.5 + x * cos - y * sin, 0.5 + x * sin + y * cos);
            mesh.vertices.push(egui::epaint::Vertex { pos: rect.lerp_inside(Vec2::new(u, v)), uv, color: tint });
        }
    }
    let w = (nx + 1) as u32;
    for j in 0..ny as u32 {
        for i in 0..nx as u32 {
            let k = j * w + i;
            mesh.indices.extend_from_slice(&[k, k + 1, k + w, k + 1, k + w + 1, k + w]);
        }
    }
    mesh
}

pub fn overlay(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let open = app.overlay != Overlay::None;
    let t = ctx.animate_bool_with_time(Id::unique("overlay_anim"), open, if app.s.animations { 0.32 } else { 0.0 });
    if t <= 0.0 {
        return;
    }
    // The cover flies between its two places, unless there's nothing to fly from.
    let flying = t < 1.0 && app.player.item().is_some() && ctx.data(|d| d.get_temp::<Rect>(cover_spot(false))).is_some();
    ctx.data_mut(|d| d.insert_temp(Id::unique("cover_flying"), flying));
    if t < 1.0 {
        app.wants_fast = true;
    }
    let mut screen = ctx.content_rect();
    // A phone's status and navigation bars.
    screen.min.y += app.insets.0;
    screen.max.y -= app.insets.1;
    if !app.fullscreen && !cfg!(target_os = "android") {
        // Keep Rustify's title bar (and its window buttons) visible.
        screen.min.y += super::titlebar::HEIGHT;
    }
    let ease = 1.0 - (1.0 - t).powi(3);
    let offset = (1.0 - ease) * screen.height() * 0.08;
    // Over the panels (the floating side panel too), but under dialogs and menus.
    ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, Id::unique("overlay")));
    egui::Area::new(Id::unique("overlay"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min + Vec2::new(0.0, offset))
        .interactable(true)
        .show(&ctx, |ui| {
            ui.set_opacity(ease);
            let rect = Rect::from_min_size(screen.min + Vec2::new(0.0, offset), screen.size());
            ui.set_min_size(rect.size());
            // Swallow clicks so nothing underneath reacts.
            let _ = ui.interact(rect, Id::unique("overlay_bg"), Sense::click());
            backdrop(app, ui, rect);
            full_screen(app, ui, rect);
            if flying {
                fly_cover(app, ui, ease, offset);
            }
        });
}

/// Where the small cover (in the player bar) and the big one (full screen) are.
pub fn cover_spot(big: bool) -> Id {
    Id::unique(("cover_spot", big))
}

/// While full screen opens or closes, the cover travels between the bar and its big place.
fn fly_cover(app: &mut App, ui: &mut Ui, k: f32, offset: f32) {
    let ctx = ui.ctx().clone();
    let (Some(from), Some((to, radius))) = (ctx.data(|d| d.get_temp::<Rect>(cover_spot(false))), ctx.data(|d| d.get_temp::<(Rect, u8)>(cover_spot(true)))) else { return };
    let Some(t) = app.player.item().cloned() else { return };
    let to = to.translate(Vec2::new(0.0, -offset));
    let r = Rect::from_center_size(from.center().lerp(to.center(), k), from.size() + (to.size() - from.size()) * k);
    let radius = egui::lerp(6.0..=radius as f32, k) as u8;
    ui.set_opacity(1.0);
    // The small picture is already loaded; the sharp one goes over it once it is too.
    paint_art(app, ui, r, t.image(64), radius, icon::MUSIC_NOTES);
    if let Some(u) = t.image(640) {
        let img = egui::Image::new(u).corner_radius(radius).show_loading_spinner(false);
        if matches!(img.load_for_size(&ctx, r.size()), Ok(egui::load::TexturePoll::Ready { .. })) {
            img.paint_at(ui, r);
        }
    }
}

fn full_screen(app: &mut App, ui: &mut Ui, rect: Rect) {
    let pal = app.pal;
    let white = Color32::WHITE;
    // Visualizer: bars along the bottom, moving with what Rustify is playing (Free mode).
    if app.free_mode() && app.s.visualizer && app.player.is_playing() {
        let n = 64;
        let levels = app.viz_levels(n);
        let band = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - rect.height() * 0.28), rect.max);
        let w = band.width() / n as f32;
        for (i, l) in levels.iter().enumerate() {
            let h = (l * l * band.height()).max(2.0);
            let r = Rect::from_min_max(Pos2::new(band.left() + i as f32 * w + w * 0.18, band.bottom() - h), Pos2::new(band.left() + (i + 1) as f32 * w - w * 0.18, band.bottom()));
            ui.painter().rect_filled(r, 2, with_alpha(white, 0.10 + 0.12 * l));
        }
        app.wants_anim = true;
    }
    // Top bar
    let top = Rect::from_min_size(rect.min + Vec2::new(28.0, 20.0), Vec2::new(rect.width() - 56.0, 44.0));
    let mut tb = ui.new_child(UiBuilder::new().max_rect(top).layout(Layout::left_to_right(Align::Center)));
    if icon_button(&mut tb, &pal, icon::CARET_DOWN, 22.0, false, "Close (Esc)").clicked() {
        app.act(Action::SetOverlay(Overlay::None));
    }
    tb.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let fs = if app.fullscreen { icon::ARROWS_IN } else { icon::ARROWS_OUT };
        if icon_button(ui, &pal, fs, 18.0, false, "Full screen (F11)").clicked() {
            app.act(Action::Fullscreen);
        }
        if app.s.market.song_tools() && app.player.item().is_some() && icon_button(ui, &pal, icon::PUZZLE_PIECE, 18.0, app.market.loop_b.is_some(), "Song tools").clicked() {
            super::market::open_tools(app);
        }
        let tip = if app.overlay_hide_lyrics { "Show lyrics" } else { "Hide lyrics" };
        if app.free_mode() && icon_button(ui, &pal, icon::MICROPHONE_SLASH, 18.0, app.s.karaoke, if app.s.karaoke { "Karaoke on (singer reduced)" } else { "Karaoke: reduce the singer" }).clicked() {
            app.s.karaoke = !app.s.karaoke;
            app.dirty = true;
            app.apply_sound();
        }
        if icon_button(ui, &pal, icon::MICROPHONE_STAGE, 18.0, !app.overlay_hide_lyrics, tip).clicked() {
            app.overlay_hide_lyrics = !app.overlay_hide_lyrics;
        }
        if let Some(d) = app.player.device() {
            ui.label(RichText::new(format!("{}  {}", d.icon(), d.name)).color(with_alpha(white, 0.7)));
        }
    });

    let body = Rect::from_min_max(rect.min + Vec2::new(0.0, 76.0), rect.max - Vec2::new(0.0, 28.0));
    let track = app.player.item().cloned();
    if rect.width() < 700.0 {
        return phone_full_screen(app, ui, body, track.as_ref());
    }
    let with_lyrics = !app.overlay_hide_lyrics && app.s.lyrics_enabled && track.as_ref().is_some_and(|t| !t.is_episode()) && rect.width() > 900.0;
    // Columns ease between "cover only, centred" and "cover beside lyrics".
    let split = ui.ctx().animate_bool_with_time(Id::unique("fs_split"), with_lyrics, if app.s.animations { 0.4 } else { 0.0 });
    if split > 0.0 && split < 1.0 {
        app.wants_fast = true;
    }
    let left_w = egui::lerp(body.width().min(640.0)..=body.width() * 0.44, split);
    let left_x = egui::lerp(body.center().x - left_w / 2.0..=body.left() + body.width() * 0.04, split);
    let left = Rect::from_min_size(Pos2::new(left_x, body.top()), Vec2::new(left_w, body.height()));
    player_column(app, ui, left, track.as_ref());

    if split > 0.01 {
        let right = Rect::from_min_max(Pos2::new(left.right() + body.width() * 0.04, body.top()), Pos2::new(body.right() - body.width() * 0.05, body.bottom()));
        let mut r = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::Min)));
        r.set_opacity(split);
        r.set_clip_rect(right.expand2(Vec2::new(16.0, 0.0)));
        lyrics_view(app, &mut r, true);
    }
}

/// A phone: with lyrics, a small cover and title on top, the lyrics in the middle and the
/// controls at the bottom; without them, the big cover.
fn phone_full_screen(app: &mut App, ui: &mut Ui, body: Rect, track: Option<&Track>) {
    let lyrics_on = !app.overlay_hide_lyrics && app.s.lyrics_enabled && track.is_some_and(|t| !t.is_episode());
    let Some(t) = track.filter(|_| lyrics_on) else {
        return player_column(app, ui, body.shrink2(Vec2::new(20.0, 0.0)), track);
    };
    let pad = 20.0;
    let head = Rect::from_min_size(body.min + Vec2::new(pad, 0.0), Vec2::new(body.width() - 2.0 * pad, 60.0));
    let art_rect = Rect::from_min_size(head.min, Vec2::splat(56.0));
    if !big_cover_flying(ui, art_rect, 8) {
        paint_cover(app, ui, art_rect, t.image(300), 8);
    }
    let mut h = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(head.min + Vec2::new(70.0, 6.0), head.max)).layout(Layout::top_down(Align::Min)));
    h.add(egui::Label::new(RichText::new(&t.name).font(theme::bold(18.0)).color(Color32::WHITE)).truncate());
    h.add(egui::Label::new(RichText::new(t.artist_line()).font(theme::medium(14.0)).color(with_alpha(Color32::WHITE, 0.7))).truncate());
    let controls = Rect::from_min_max(Pos2::new(body.left() + pad, body.bottom() - 120.0), Pos2::new(body.right() - pad, body.bottom()));
    track_controls(app, ui, controls, t, false);
    let mid = Rect::from_min_max(Pos2::new(body.left() + pad, head.bottom() + 10.0), Pos2::new(body.right() - pad, controls.top() - 6.0));
    let mut r = ui.new_child(UiBuilder::new().max_rect(mid).layout(Layout::top_down(Align::Min)));
    r.set_clip_rect(mid.expand2(Vec2::new(pad, 0.0)));
    lyrics_view(app, &mut r, true);
}

/// Notes where the big cover goes; true while it's still on its way.
fn big_cover_flying(ui: &Ui, rect: Rect, radius: u8) -> bool {
    ui.ctx().data_mut(|d| {
        d.insert_temp(cover_spot(true), (rect, radius));
        d.get_temp::<bool>(Id::unique("cover_flying")).unwrap_or(false)
    })
}

/// Cover, progress, title, artists and transport, stacked and vertically centred.
fn player_column(app: &mut App, ui: &mut Ui, col: Rect, track: Option<&Track>) {
    let pal = app.pal;
    let Some(t) = track else {
        let mut c = ui.new_child(UiBuilder::new().max_rect(col).layout(Layout::top_down(Align::Center)));
        c.add_space(col.height() * 0.3);
        lyrics_message(&mut c, &pal, icon::MUSIC_NOTES, "Nothing playing", "Start something on any Spotify device.", true);
        return;
    };
    let art = (col.width() * 0.82).min(col.height() - 250.0).max(180.0);
    let block_h = art + 210.0;
    let top = col.top() + ((col.height() - block_h) / 2.0).max(0.0);
    let art_rect = Rect::from_min_size(Pos2::new(col.center().x - art / 2.0, top), Vec2::splat(art));
    // Soft shadow under the cover, then the cover (while it's still flying here, only its place).
    let radius = app.s.art_corners.radius(art) + 4;
    if !big_cover_flying(ui, art_rect, radius) {
        for k in 0..6 {
            let f = k as f32;
            ui.painter().rect_filled(art_rect.translate(Vec2::new(0.0, 14.0 + f * 2.0)).expand(f * 3.0), if app.s.market.has(crate::market::Ext::Spin) { 255 } else { 18 }, Color32::from_black_alpha(14));
        }
        paint_cover(app, ui, art_rect, t.image(640), radius);
    }

    track_controls(app, ui, Rect::from_min_max(Pos2::new(art_rect.left(), art_rect.bottom() + 22.0), Pos2::new(art_rect.right(), col.bottom())), t, true);
}

/// Progress, (title and artists,) and the transport row, centred in `area`.
fn track_controls(app: &mut App, ui: &mut Ui, area: Rect, t: &Track, show_title: bool) {
    let pal = app.pal;
    let white = Color32::WHITE;
    let mut c = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)));
    // Progress
    let dur = app.player.duration_ms();
    let prog = app.player.progress_ms();
    c.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let shown = app.player.seek_drag.map(|f| (f * dur as f32) as u64).unwrap_or(prog);
        ui.label(RichText::new(fmt_ms(shown)).font(theme::medium(12.0)).color(with_alpha(white, 0.7)));
        let w = ui.available_width() - 48.0;
        let out = bar(ui, &pal, Id::unique("seek_full"), if dur > 0 { prog as f32 / dur as f32 } else { 0.0 }, w, !app.player.disallows().seeking);
        app.player.seek_drag = out.dragging;
        if let Some(f) = out.committed {
            app.act(Action::SeekTo((f * dur as f32) as u64));
        }
        ui.label(RichText::new(fmt_ms(dur)).font(theme::medium(12.0)).color(with_alpha(white, 0.7)));
    });
    c.add_space(14.0);
    if show_title {
        c.add(egui::Label::new(RichText::new(&t.name).font(theme::black(30.0)).color(white)).truncate());
        c.horizontal(|ui| {
            // Centre the artist links under the title.
            let names = t.artist_line();
            let w = ui.painter().layout_no_wrap(names.clone(), theme::medium(18.0), white).size().x.min(ui.available_width());
            ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing.x = 0.0;
            if t.artists.is_empty() {
                ui.label(RichText::new(names).font(theme::medium(18.0)).color(with_alpha(white, 0.72)));
            }
            for (i, a) in t.artists.iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new(", ").font(theme::medium(18.0)).color(with_alpha(white, 0.72)));
                }
                if link_label(ui, &pal, &a.name, theme::medium(18.0), with_alpha(white, 0.72)).clicked() && !a.id.is_empty() {
                    app.act(Action::Nav(Route::Artist(a.id.clone())));
                }
            }
        });
        c.add_space(18.0);
    }
    // Controls on one centre line in a fixed row: icon buttons are size+14 wide, heart size+8.
    let row_w = 34.0 + 38.0 + 52.0 + 38.0 + 34.0 + 28.0 + 5.0 * 12.0;
    let row = Rect::from_center_size(Pos2::new(area.center().x, c.cursor().top() + 28.0), Vec2::new(row_w, 56.0));
    let mut r = c.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    let ui = &mut r;
    ui.spacing_mut().item_spacing.x = 12.0;
    let st = app.player.state.clone();
    if icon_button(ui, &pal, icon::SHUFFLE, 20.0, st.as_ref().is_some_and(|s| s.shuffle_state), "Shuffle").clicked() {
        app.act(Action::ToggleShuffle);
    }
    if icon_button(ui, &pal, egui_phosphor::fill::SKIP_BACK, 24.0, false, "Previous").clicked() {
        app.act(Action::Prev);
    }
    if play_button(ui, &pal, 52.0, app.player.shown_playing(), app.player.play_pending()).clicked() {
        app.act(Action::TogglePlay);
    }
    if icon_button(ui, &pal, egui_phosphor::fill::SKIP_FORWARD, 24.0, false, "Next").clicked() {
        app.act(Action::Next);
    }
    let rep = st.map(|s| s.repeat_state).unwrap_or_default();
    if icon_button(ui, &pal, if rep == "track" { icon::REPEAT_ONCE } else { icon::REPEAT }, 20.0, rep == "track" || rep == "context", "Repeat").clicked() {
        app.act(Action::CycleRepeat);
    }
    let saved = app.store.is_saved(&t.uri);
    let busy = app.store.saved_busy.contains(&t.uri);
    if heart(ui, &pal, saved, busy, 20.0).clicked() && saved.is_some() && !busy {
        let save = saved != Some(true);
        app.act(Action::SetSaved {
            uris: vec![t.uri.clone()],
            save,
            label: if save { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
            track: Some(Box::new(t.clone())),
        });
    }
}

#[cfg(test)]
mod sweep_tests {
    use super::sweep;
    use crate::lyrics::{Line, Word};

    fn line(text: &str, words: Vec<Word>) -> Line {
        Line { ms: 0, text: text.into(), words }
    }

    #[test]
    fn estimated_timing() {
        let l = line("I will hold on", vec![]);
        // Only the line is timed: words go by in order and nothing pretends to be a held note.
        for next in [1800, 4000, 10_000] {
            let all: Vec<_> = (0..next).step_by(50).map(|t| sweep(&l, next, t)).collect();
            assert!(all.iter().all(|s| s.held == 0.0));
            assert!(all.windows(2).all(|w| w[0].sung <= w[1].sung));
            assert_eq!(all.last().unwrap().sung, 14.0);
        }
    }

    #[test]
    fn exact_word_timing() {
        let w = |ms, end, at| Word { ms, end: Some(end), at };
        // "e" + "nough": syllables, with "nough" held for 2 s; then a silent gap before "now".
        let l = line("long enough now", vec![w(0, 300, 0), w(400, 500, 5), w(500, 2500, 6), w(3000, 3200, 12)]);
        assert_eq!(sweep(&l, 3600, 350).sung, 4.0);
        let s = sweep(&l, 3600, 1500);
        assert_eq!(s.word, (6, 11));
        assert!(s.held > 0.9 && s.sung > 8.0 && s.sung < 9.0, "{s:?}");
        let gap = sweep(&l, 3600, 2800);
        assert!(gap.sung == 11.0 && gap.held < 0.01);
        assert_eq!(sweep(&l, 3600, 3300).sung, 15.0);
        // A quick word is never held.
        assert_eq!(sweep(&l, 3600, 200).held, 0.0);
        // Before the first word nothing is lit.
        assert_eq!(sweep(&line("a", vec![w(100, 200, 0)]), 500, 50).sung, 0.0);
    }
}

#[cfg(test)]
mod glyph_tests {
    #[test]
    fn glyphs_follow_characters() {
        let ctx = eframe::egui::Context::default();
        let mut out = None;
        crate::theme::install_fonts(&ctx);
        let mut full = ctx.run_ui(Default::default(), |_| {});
        full.textures_delta.clear();
        let mut full = ctx.run_ui(Default::default(), |ui| {
            let job = super::sweep_job("Oh, static satellites", crate::theme::black(40.0), 46.0, eframe::egui::Color32::WHITE, 1.0, 5.0, f32::INFINITY);
            let g = ui.painter().layout_job(job);
            let rects = super::glyph_rects(&g, eframe::egui::Pos2::ZERO);
            out = Some((g.job.text.chars().count(), rects.len(), rects.iter().map(|r| r.left()).collect::<Vec<_>>(), g.job.sections.len()));
        });
        full.textures_delta.clear();
        let (chars, glyphs, xs, sections) = out.unwrap();
        println!("chars {chars} glyphs {glyphs} sections {sections} xs {xs:?}");
        assert_eq!(chars, glyphs);
    }
}
