//! Playlist, album, Liked Songs, artist and podcast screens, plus the shared track table.

use super::pages::{artist_entry, card_entry, liked_play_request, liked_request};
use super::shell::{liked_art, LibEntry};
use super::widgets::*;
use crate::api::*;
use crate::app::*;
use crate::config::TrackSort;
use crate::data::{spawn, Pager};
use crate::player::{fmt_ms, fmt_total};
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, Id, Layout, Pos2, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use egui_phosphor::regular as icon;

pub struct Row<'a> {
    pub track: &'a Track,
    pub added: Option<&'a str>,
    /// Position in the full (unfiltered) list.
    pub index: usize,
}

#[derive(Default, Clone)]
pub struct ListCtx {
    pub context_uri: Option<String>,
    pub uris: Vec<String>,
    pub liked: bool,
    /// (playlist id, snapshot id, name) when the user may edit this playlist.
    pub playlist: Option<(String, String, String)>,
    pub show_album: bool,
    pub show_added: bool,
    pub hide_art: bool,
    pub album_numbers: bool,
    pub compact: bool,
    pub album: Option<Album>,
}

fn play_request(app: &App, ctx: &ListCtx, rows: &[Row], at: usize) -> PlayRequest {
    let row = &rows[at];
    if ctx.liked {
        let me = app.me().map(|m| m.id.clone()).unwrap_or_default();
        return liked_request(&me, rows[at..].iter().take(200).map(|r| r.track.uri.clone()).collect());
    }
    if let Some(c) = &ctx.context_uri {
        return PlayRequest { context_uri: Some(c.clone()), offset_position: Some(row.index as u32), ..Default::default() };
    }
    let start = row.index.min(ctx.uris.len());
    let window: Vec<String> = ctx.uris[start..].iter().take(300).cloned().collect();
    if window.is_empty() {
        PlayRequest::tracks(vec![row.track.uri.clone()], 0)
    } else {
        PlayRequest::tracks(window, 0)
    }
}

/// Virtualised track table: only visible rows are laid out, so 10,000-song lists stay smooth.
/// Returns true if the user interacted with a row.
pub fn track_table(app: &mut App, ui: &mut Ui, rows: &[Row], ctx: &ListCtx) -> bool {
    let pal = app.pal;
    let width = ui.available_width();
    let row_h = (if ctx.hide_art { 50.0 } else { 58.0 }) * app.s.density.factor();
    let idx_w = 44.0;
    let dur_w = 64.0;
    let heart_w = 34.0;
    let more_w = 34.0;
    let added_w = if ctx.show_added && width > 820.0 { 130.0 } else { 0.0 };
    let fixed = idx_w + dur_w + heart_w + more_w + added_w + 16.0;
    let album_w = if ctx.show_album && width > 680.0 { ((width - fixed) * 0.36).floor() } else { 0.0 };
    let title_w = width - fixed - album_w;

    if !ctx.compact {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
        let p = ui.painter();
        let y = rect.center().y;
        let font = theme::medium(12.5);
        p.text(Pos2::new(rect.left() + idx_w / 2.0, y), Align2::CENTER_CENTER, "#", font.clone(), pal.text_dim);
        p.text(Pos2::new(rect.left() + idx_w, y), Align2::LEFT_CENTER, "Title", font.clone(), pal.text_dim);
        if album_w > 0.0 {
            p.text(Pos2::new(rect.left() + idx_w + title_w + 8.0, y), Align2::LEFT_CENTER, "Album", font.clone(), pal.text_dim);
        }
        if added_w > 0.0 {
            p.text(Pos2::new(rect.left() + idx_w + title_w + album_w + 8.0, y), Align2::LEFT_CENTER, "Date added", font.clone(), pal.text_dim);
        }
        p.text(Pos2::new(rect.right() - more_w - dur_w / 2.0, y), Align2::CENTER_CENTER, icon::CLOCK, theme::regular(15.0), pal.text_dim);
        p.line_segment([rect.left_bottom(), rect.right_bottom()], egui::Stroke::new(1.0, pal.border));
        ui.add_space(8.0);
    }

    let (list_rect, _) = ui.allocate_exact_size(Vec2::new(width, row_h * rows.len() as f32), Sense::hover());
    let clip = ui.clip_rect();
    let first = (((clip.top() - list_rect.top()) / row_h).floor().max(0.0)) as usize;
    let last = ((((clip.bottom() - list_rect.top()) / row_h).ceil()).max(0.0) as usize).min(rows.len());
    let mut engaged = false;
    let current = app.player.current_uri().to_string();
    let playing = app.player.is_playing();
    let time = ui.input(|i| i.time);
    for i in first..last {
        let row = &rows[i];
        let t = row.track;
        let rect = Rect::from_min_size(Pos2::new(list_rect.left(), list_rect.top() + i as f32 * row_h), Vec2::new(width, row_h));
        let id = Id::unique(("row", &t.uri, row.index, ctx.context_uri.as_deref().unwrap_or("")));
        let resp = ui.interact(rect, id, Sense::click());
        // Geometric hover: links, heart and "…" sit on top of the row and would otherwise steal it.
        let hover = anim(ui, id.with("h"), ui.rect_contains_pointer(rect) || resp.context_menu_opened());
        let is_current = !current.is_empty() && t.uri == current;
        let unavailable = t.unavailable();
        let p = ui.painter();
        if hover > 0.0 {
            p.rect_filled(rect, 6, with_alpha(pal.text, 0.07 * hover));
        }
        let mut c = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
        if unavailable {
            c.set_opacity(0.45);
        }
        c.spacing_mut().item_spacing.x = 0.0;
        // Index / play / equaliser
        let (irect, iresp) = c.allocate_exact_size(Vec2::new(idx_w, row_h), Sense::click());
        let center = irect.center();
        if hover > 0.5 && !unavailable {
            let glyph = if is_current && playing { egui_phosphor::fill::PAUSE } else { egui_phosphor::fill::PLAY };
            c.painter().text(center, Align2::CENTER_CENTER, glyph, theme::icon_fill(15.0), pal.text);
        } else if is_current {
            if playing {
                theme::draw_equalizer(c.painter(), Rect::from_center_size(center, Vec2::new(14.0, 13.0)), pal.accent_mid(), time, true);
                app.wants_anim = true;
            } else {
                c.painter().text(center, Align2::CENTER_CENTER, number(ctx, row), theme::medium(14.0), pal.accent_mid());
            }
        } else {
            c.painter().text(center, Align2::CENTER_CENTER, number(ctx, row), theme::regular(14.0), pal.text_dim);
        }
        if iresp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !unavailable {
            engaged = true;
            if is_current {
                app.act(Action::TogglePlay);
            } else {
                play_row(app, ctx, rows, i);
            }
        }
        // Art + title + artists
        let title_rect_w = title_w;
        let mut tc = c.new_child(UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(irect.right(), rect.top()), Vec2::new(title_rect_w, row_h))).layout(Layout::left_to_right(Align::Center)));
        if !ctx.hide_art {
            let s = row_h - 16.0;
            let (arect, _) = tc.allocate_exact_size(Vec2::splat(s), Sense::hover());
            paint_art(app, &tc, arect, t.image(64), 4, if t.is_episode() { icon::MICROPHONE } else { icon::MUSIC_NOTE });
            tc.add_space(12.0);
        }
        tc.vertical(|ui| {
            ui.set_max_width(title_rect_w - if ctx.hide_art { 10.0 } else { row_h + 6.0 });
            ui.spacing_mut().item_spacing.y = 2.0;
            // Centre the two text lines (title ≈ 18 px, artists ≈ 17 px, 2 px gap) in the row.
            ui.add_space(((row_h - 37.0) / 2.0).max(0.0));
            let tcol = if is_current { pal.accent_mid() } else { pal.text };
            ui.add(egui::Label::new(RichText::new(&t.name).font(theme::medium(14.5)).color(tcol)).truncate().selectable(false));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if t.explicit {
                    badge(ui, &pal, "E");
                    ui.add_space(6.0);
                }
                if t.is_local {
                    badge(ui, &pal, "LOCAL");
                    ui.add_space(6.0);
                }
                if t.preview {
                    badge(ui, &pal, "PREVIEW");
                    ui.add_space(6.0);
                }
                if t.artists.is_empty() {
                    let sub = if t.is_episode() && !t.release_date.is_empty() { format!("{} • {}", t.artist_line(), t.release_date) } else { t.artist_line() };
                    ui.add(egui::Label::new(RichText::new(sub).font(theme::regular(13.0)).color(pal.text_dim)).truncate().selectable(false));
                }
                for (k, a) in t.artists.iter().enumerate() {
                    if k > 0 {
                        ui.add(egui::Label::new(RichText::new(", ").font(theme::regular(13.0)).color(pal.text_dim)).selectable(false));
                    }
                    let col = theme::lerp_color(pal.text_dim, pal.text, hover * 0.4);
                    if a.id.is_empty() {
                        // No artist page (e.g. Free mode): plain text, so clicks reach the row.
                        ui.add(egui::Label::new(RichText::new(&a.name).font(theme::regular(13.0)).color(col)).truncate().selectable(false));
                    } else if link_label(ui, &pal, &a.name, theme::regular(13.0), col).clicked() {
                        app.act(Action::Nav(Route::Artist(a.id.clone())));
                        engaged = true;
                    }
                }
            });
        });
        // Album
        if album_w > 0.0 {
            let arect = Rect::from_min_size(Pos2::new(irect.right() + title_w + 8.0, rect.top()), Vec2::new(album_w - 16.0, row_h));
            let mut ac = c.new_child(UiBuilder::new().max_rect(arect).layout(Layout::left_to_right(Align::Center)));
            let album = t.album.as_ref().or(ctx.album.as_ref());
            if let Some(a) = album.filter(|a| a.id.is_empty()) {
                ac.add(egui::Label::new(RichText::new(&a.name).font(theme::regular(13.5)).color(pal.text_dim)).truncate().selectable(false));
            } else if let Some(a) = album {
                if link_label(&mut ac, &pal, &a.name, theme::regular(13.5), pal.text_dim).clicked() {
                    app.act(Action::Nav(Route::Album(a.id.clone())));
                    engaged = true;
                }
            } else if let Some(s) = &t.show
                && link_label(&mut ac, &pal, &s.name, theme::regular(13.5), pal.text_dim).clicked() {
                    app.act(Action::Nav(Route::Show(s.id.clone())));
                }
        }
        let p = ui.painter();
        if added_w > 0.0
            && let Some(a) = row.added {
                p.text(Pos2::new(irect.right() + title_w + album_w + 8.0, rect.center().y), Align2::LEFT_CENTER, relative_date(a), theme::regular(13.0), pal.text_dim);
            }
        // Heart, duration, more
        let right = rect.right();
        p.text(Pos2::new(right - more_w - 14.0, rect.center().y), Align2::RIGHT_CENTER, fmt_ms(t.duration_ms), theme::regular(13.0), pal.text_dim);
        if !t.is_local && !t.uri.is_empty() {
            app.store.want_saved(&t.uri);
        }
        let saved = app.store.is_saved(&t.uri);
        let busy = app.store.saved_busy.contains(&t.uri);
        if saved == Some(true) || hover > 0.1 || busy {
            let hrect = Rect::from_center_size(Pos2::new(right - more_w - dur_w - heart_w / 2.0 + 6.0, rect.center().y), Vec2::splat(heart_w));
            let mut hc = ui.new_child(UiBuilder::new().max_rect(hrect).layout(Layout::left_to_right(Align::Center)));
            if heart(&mut hc, &pal, saved, busy, 16.0).clicked() && saved.is_some() && !busy && !t.is_local {
                let save = !saved.unwrap_or(false);
                app.act(Action::SetSaved {
                    uris: vec![t.uri.clone()],
                    save,
                    label: if save { "Added to Liked Songs".into() } else { "Removed from Liked Songs".into() },
                    track: Some(Box::new(with_album(t, ctx))),
                });
                engaged = true;
            }
        }
        if hover > 0.1 {
            let mrect = Rect::from_center_size(Pos2::new(right - more_w / 2.0, rect.center().y), Vec2::splat(more_w));
            let mut mc = ui.new_child(UiBuilder::new().max_rect(mrect).layout(Layout::left_to_right(Align::Center)));
            let mresp = ghost_icon(&mut mc, &pal, icon::DOTS_THREE, 18.0, None, "More options");
            let t2 = with_album(t, ctx);
            egui::Popup::menu(&mresp).show(|ui| track_menu(app, ui, &t2, Some(ctx)));
        }
        // One click plays. (The second click of a double-click must not start it over.)
        if resp.clicked() && !resp.double_clicked() && !resp.triple_clicked() {
            engaged = true;
            if unavailable {
                app.toast("This song isn't available in your country.", ToastKind::Info);
            } else if !is_current {
                play_row(app, ctx, rows, i);
            } else if !app.player.shown_playing() {
                app.act(Action::TogglePlay);
            }
        }
        if unavailable && resp.hovered() {
            resp.clone().on_hover_text("Unavailable in your country");
        }
        let t2 = with_album(t, ctx);
        resp.context_menu(|ui| track_menu(app, ui, &t2, Some(ctx)));
    }
    engaged
}

/// Play a row, showing it as the current song straight away.
fn play_row(app: &mut App, ctx: &ListCtx, rows: &[Row], i: usize) {
    if !app.free_mode() {
        app.player.clicked = Some(with_album(rows[i].track, ctx));
    }
    app.act(Action::Play(play_request(app, ctx, rows, i)));
}

fn with_album(t: &Track, ctx: &ListCtx) -> Track {
    let mut t = t.clone();
    if t.album.is_none() {
        t.album = ctx.album.clone();
    }
    t
}

fn number(ctx: &ListCtx, row: &Row) -> String {
    if ctx.album_numbers && row.track.track_number > 0 {
        row.track.track_number.to_string()
    } else {
        (row.index + 1).to_string()
    }
}

pub fn track_menu(app: &mut App, ui: &mut Ui, t: &Track, ctx: Option<&ListCtx>) {
    let pal = app.pal;
    ui.set_min_width(230.0);
    if menu_item(ui, icon::QUEUE, "Add to queue").clicked() {
        app.act(Action::AddToQueue(t.uri.clone(), t.name.clone()));
        ui.close();
    }
    if !t.is_episode() && menu_item(ui, icon::RADIO, "Start radio").clicked() {
        app.act(Action::StartRadio(Box::new(t.clone())));
        ui.close();
    }
    if !t.is_episode() && app.s.market.has(crate::market::Ext::Trash) {
        if menu_item(ui, icon::PROHIBIT, "Never play this song").clicked() {
            app.trash(t, false);
            ui.close();
        }
        if t.artists.first().is_some_and(|a| !a.name.is_empty()) && menu_item(ui, icon::USER_MINUS, "Never play this artist").clicked() {
            app.trash(t, true);
            ui.close();
        }
    }
    // Free mode: keep a streamed song for offline listening.
    if let Some(ft) = app.free_tracks.get(&t.uri).filter(|f| f.source != crate::free::Source::Local && !f.preview).cloned() {
        if crate::free::is_offline(&ft) {
            if menu_item(ui, icon::TRASH, "Remove offline copy").clicked() {
                crate::free::remove_offline(&ft);
                app.toast("Offline copy removed", ToastKind::Success);
                ui.close();
            }
        } else if menu_item(ui, icon::CLOUD_ARROW_DOWN, "Save for offline").clicked() {
            let ctx = ui.ctx().clone();
            app.save_offline(&ctx, vec![ft]);
            ui.close();
        }
    }
    ui.separator();
    let saved = app.store.is_saved(&t.uri).unwrap_or(false);
    if !t.is_local {
        let (g, label) = if saved { (icon::HEART_BREAK, "Remove from Liked Songs") } else { (icon::HEART, "Save to Liked Songs") };
        if menu_item(ui, g, label).clicked() {
            app.act(Action::SetSaved {
                uris: vec![t.uri.clone()],
                save: !saved,
                label: if saved { "Removed from Liked Songs".into() } else { "Added to Liked Songs".into() },
                track: Some(Box::new(t.clone())),
            });
            ui.close();
        }
        ui.menu_button(format!("{}   Add to playlist", icon::PLUS_CIRCLE), |ui| {
            ui.set_min_width(240.0);
            if menu_item(ui, icon::PLUS, "New playlist").clicked() {
                app.act(Action::NewPlaylistWith(vec![t.uri.clone()]));
                ui.close();
            }
            ui.separator();
            let own: Vec<(String, String)> = if app.free_mode() {
                app.free_lib.playlists.iter().map(|p| (p.id.clone(), p.name.clone())).collect()
            } else {
                app.store
                    .playlists
                    .as_ref()
                    .map(|p| p.lock().items.iter().filter(|pl| app.owns(pl)).map(|pl| (pl.id.clone(), pl.name.clone())).collect())
                    .unwrap_or_default()
            };
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (id, name) in own {
                    if ui.add(egui::Button::new(RichText::new(&name).size(13.5)).frame_when_inactive(false).min_size(Vec2::new(220.0, 28.0))).clicked() {
                        app.act(Action::AddToPlaylist { playlist_id: id, playlist_name: name, uris: vec![t.uri.clone()] });
                        ui.close();
                    }
                }
            });
        });
    }
    if let Some((id, snap, _)) = ctx.and_then(|c| c.playlist.as_ref())
        && menu_item(ui, icon::TRASH, "Remove from this playlist").clicked() {
            app.act(Action::RemoveFromPlaylist { playlist_id: id.clone(), uris: vec![t.uri.clone()], snapshot: snap.clone() });
            ui.close();
        }
    ui.separator();
    let artists: Vec<&ArtistRef> = t.artists.iter().filter(|a| !a.id.is_empty()).collect();
    if artists.len() == 1 {
        if menu_item(ui, icon::USER, "Go to artist").clicked() {
            app.act(Action::Nav(Route::Artist(artists[0].id.clone())));
            ui.close();
        }
    } else if artists.len() > 1 {
        ui.menu_button(format!("{}   Go to artist", icon::USER), |ui| {
            for a in &artists {
                if ui.add(egui::Button::new(&a.name).frame_when_inactive(false).min_size(Vec2::new(180.0, 28.0))).clicked() {
                    app.act(Action::Nav(Route::Artist(a.id.clone())));
                    ui.close();
                }
            }
        });
    }
    if let Some(a) = t.album.as_ref().filter(|a| !a.id.is_empty())
        && menu_item(ui, icon::VINYL_RECORD, "Go to album").clicked() {
            app.act(Action::Nav(Route::Album(a.id.clone())));
            ui.close();
        }
    if let Some(s) = &t.show
        && menu_item(ui, icon::MICROPHONE, "Go to podcast").clicked() {
            app.act(Action::Nav(Route::Show(s.id.clone())));
            ui.close();
        }
    ui.separator();
    if menu_item(ui, icon::LINK, if t.is_episode() { "Copy episode link" } else { "Copy song link" }).clicked() {
        app.act(Action::CopyLink(t.uri.clone()));
        ui.close();
    }
    let open_label = if t.uri.starts_with("audius:") {
        "Open on Audius"
    } else if t.uri.starts_with("deezer:") {
        "Open on Deezer"
    } else {
        "Open in Spotify"
    };
    if menu_item(ui, icon::ARROW_SQUARE_OUT, open_label).clicked() {
        app.act(Action::OpenExternal(t.uri.clone()));
        ui.close();
    }
    let _ = pal;
}

// ---------------------------------------------------------------------------------------------
// Header

struct Header<'a> {
    art: Option<&'a str>,
    liked_tile: bool,
    circle: bool,
    kind: &'a str,
    title: &'a str,
    description: &'a str,
    owner: Option<(&'a str, Option<Route>)>,
    meta: String,
}

fn header(app: &mut App, ui: &mut Ui, h: Header) {
    let pal = app.pal;
    let t = (app.route_at.elapsed().as_secs_f32() / 0.35).min(1.0);
    let ease = 1.0 - (1.0 - t).powi(3);
    if t < 1.0 && app.s.animations {
        app.wants_fast = true;
    }
    let scale = if app.s.animations { 0.92 + 0.08 * ease } else { 1.0 };
    let phone = ui.available_width() < 560.0;
    let size = if phone { (ui.available_width() * 0.62).min(240.0) } else if ui.available_width() > 900.0 { 228.0 } else { 180.0 };
    ui.add_space(12.0);
    // A phone: the cover centred on top, the title under it.
    // The row is only as tall as the cover: `with_layout` would hand it the page's whole height and
    // centre the cover in it, far below the title.
    let layout = if phone { Layout::top_down(Align::Center) } else { Layout::left_to_right(Align::Min) };
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), size), layout, |ui| {
        let (slot, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let rect = Rect::from_center_size(slot.center(), slot.size() * scale);
        let radius = if h.circle { (rect.width() / 2.0) as u8 } else { app.s.art_corners.radius(size) };
        ui.painter().rect_filled(rect.translate(Vec2::new(0.0, 10.0)).shrink(6.0), radius, Color32::from_black_alpha(110));
        if h.liked_tile {
            liked_art(ui.painter(), &pal, rect, radius);
        } else {
            paint_art(app, ui, rect, h.art, radius, if h.circle { icon::USER } else { icon::MUSIC_NOTES });
        }
        ui.add_space(if phone { 16.0 } else { 24.0 });
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width());
            if !phone {
                ui.add_space((size - 160.0).max(0.0) * 0.5);
            }
            ui.label(RichText::new(h.kind).font(theme::semibold(13.0)).color(pal.text));
            let len = h.title.chars().count();
            let fs = match (phone, len) {
                (true, l) if l > 22 => 24.0,
                (true, _) => 32.0,
                (false, l) if l > 40 => 30.0,
                (false, l) if l > 22 => 44.0,
                _ => 64.0,
            };
            ui.add(egui::Label::new(RichText::new(h.title).font(theme::black(fs)).color(pal.text)).wrap());
            if !h.description.is_empty() {
                ui.add(egui::Label::new(RichText::new(h.description).font(theme::regular(13.5)).color(pal.text_dim)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if let Some((name, route)) = &h.owner {
                    let r = link_label(ui, &pal, name, theme::bold(13.5), pal.text);
                    if r.clicked()
                        && let Some(rt) = route {
                            app.act(Action::Nav(rt.clone()));
                        }
                    if !h.meta.is_empty() {
                        ui.label(RichText::new(" • ").color(pal.text_dim));
                    }
                }
                ui.label(RichText::new(&h.meta).font(theme::regular(13.5)).color(pal.text_dim));
            });
        });
    });
    ui.add_space(20.0);
}

struct Actions<'a> {
    uri: &'a str,
    play: PlayRequest,
    shuffle_play: Option<PlayRequest>,
    can_save: bool,
    owned: bool,
    route: Route,
    title: &'a str,
    follow_label: Option<(&'a str, &'a str)>,
    /// Offer song sorting for this list (stored per URI).
    sortable: bool,
}

fn action_bar(app: &mut App, ui: &mut Ui, a: Actions) {
    let pal = app.pal;
    let phone = ui.available_width() < 560.0;
    let (list_uri, sortable) = (a.uri, a.sortable);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let here = app.player.context_uri() == a.uri && !a.uri.is_empty();
        let playing = here && app.player.is_playing();
        let pending = app.player.pending(crate::player::CmdKind::Play);
        if play_button(ui, &pal, 56.0, playing, pending && here).clicked() {
            app.act(if here { Action::TogglePlay } else { Action::Play(a.play.clone()) });
        }
        if let Some(sp) = a.shuffle_play
            && icon_button(ui, &pal, icon::SHUFFLE, 24.0, false, "Shuffle play").clicked() {
                app.act(Action::Play(sp));
            }
        if a.can_save {
            app.store.want_saved(a.uri);
            let saved = app.store.is_saved(a.uri);
            let busy = app.store.saved_busy.contains(a.uri);
            match a.follow_label {
                Some((on, off)) => {
                    let label = if saved == Some(true) { on } else { off };
                    if pill(ui, &pal, label, false).clicked() && saved.is_some() && !busy {
                        let save = saved != Some(true);
                        app.act(Action::SetSaved {
                            uris: vec![a.uri.to_string()],
                            save,
                            label: if save { format!("Following {}", a.title) } else { format!("Unfollowed {}", a.title) },
                            track: None,
                        });
                    }
                }
                None => {
                    if heart(ui, &pal, saved, busy, 28.0).clicked() && saved.is_some() && !busy {
                        let save = saved != Some(true);
                        app.act(Action::SetSaved {
                            uris: vec![a.uri.to_string()],
                            save,
                            label: if save { "Saved to Your Library".into() } else { "Removed from Your Library".into() },
                            track: None,
                        });
                    }
                }
            }
        }
        let more = icon_button(ui, &pal, icon::DOTS_THREE, 24.0, false, "More options");
        let pinned = app.s.pinned.contains(&a.uri.to_string());
        let (uri, title, owned, route) = (a.uri.to_string(), a.title.to_string(), a.owned, a.route.clone());
        egui::Popup::menu(&more).show(|ui| {
            if !uri.is_empty() {
                super::shell::entry_menu(app, ui, &uri, &title, owned, &route, pinned);
            }
        });
        if !phone {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| list_tools(app, ui, list_uri, sortable));
        }
    });
    // A phone: sorting and searching get their own row under the buttons.
    if phone {
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| list_tools(app, ui, list_uri, sortable));
    }
    ui.add_space(12.0);
}

/// Search-in-list and, where offered, song order.
fn list_tools(app: &mut App, ui: &mut Ui, uri: &str, sortable: bool) {
    let pal = app.pal;
        search_field(ui, &pal, &mut app.collection_filter, "Search in list", 200.0, Id::unique("coll_filter"));
        if sortable {
            let key = uri.to_string();
            let mut sort = app.s.track_sorts.get(&key).copied().unwrap_or_default();
            let before = sort;
            egui::ComboBox::from_id_salt(("track_sort", &key))
                .selected_text(RichText::new(format!("{}  {}", icon::SORT_ASCENDING, sort.name())).color(pal.text_dim))
                .width(160.0)
                .show_ui(ui, |ui| {
                    for s in TrackSort::ALL {
                        ui.selectable_value(&mut sort, s, s.name());
                    }
                });
            if sort != before {
                if sort == TrackSort::Custom {
                    app.s.track_sorts.remove(&key);
                } else {
                    app.s.track_sorts.insert(key, sort);
                }
                app.dirty = true;
            }
        }
}

/// Apply the user's chosen order. A sorted list plays in the order shown (as a list of songs).
fn apply_sort(rows: &mut [Row], ctx: &mut ListCtx, sort: TrackSort) {
    if sort == TrackSort::Custom {
        return;
    }
    let key = |r: &Row, f: fn(&Track) -> String| f(r.track).to_lowercase();
    match sort {
        TrackSort::AddedNewest => rows.sort_by(|a, b| b.added.cmp(&a.added)),
        TrackSort::AddedOldest => rows.sort_by(|a, b| a.added.cmp(&b.added)),
        TrackSort::Title => rows.sort_by_cached_key(|r| key(r, |t| t.name.clone())),
        TrackSort::Artist => rows.sort_by_cached_key(|r| (key(r, |t| t.artist_line()), key(r, |t| t.name.clone()))),
        TrackSort::Album => rows.sort_by_cached_key(|r| (key(r, |t| t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default()), r.track.track_number)),
        TrackSort::Duration => rows.sort_by_key(|r| r.track.duration_ms),
        TrackSort::Custom => {}
    }
    for (i, r) in rows.iter_mut().enumerate() {
        r.index = i;
    }
    ctx.uris = rows.iter().map(|r| r.track.uri.clone()).collect();
    ctx.context_uri = None;
    ctx.liked = false;
}

fn matches_filter(t: &Track, f: &str) -> bool {
    f.is_empty()
        || t.name.to_lowercase().contains(f)
        || t.artists.iter().any(|a| a.name.to_lowercase().contains(f))
        || t.album.as_ref().is_some_and(|a| a.name.to_lowercase().contains(f))
}

fn tint_from(app: &mut App, ui: &Ui, url: Option<&str>) {
    if let Some(u) = url
        && let Some(c) = app.color_for(ui.ctx(), u)
            && app.s.dynamic_colors {
                app.page_tint = Some(c);
                return;
            }
    app.page_tint = Some(app.pal.surface_hover);
}

fn pager_footer<T>(ui: &mut Ui, app: &App, pager: &Pager<T>, shown: usize) {
    let s = pager.lock();
    if !s.done {
        skeleton_rows(ui, &app.pal, 3.min(s.total.unwrap_or(3) as usize).max(1), 56.0);
    }
    if let Some(e) = &s.error {
        ui.add_space(8.0);
        ui.label(RichText::new(format!("{}  Couldn't load everything: {e}", icon::WARNING_CIRCLE)).color(app.pal.danger));
    }
    let _ = shown;
}

// ---------------------------------------------------------------------------------------------
// Pages

pub fn liked(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(pal.accent2);
    let Some(pager) = app.store.liked.clone() else { return };
    let me = app.me().cloned().unwrap_or_default();
    let total = pager.lock().total.unwrap_or(0);
    header(app, ui, Header {
        art: None,
        liked_tile: true,
        circle: false,
        kind: "Playlist",
        title: "Liked Songs",
        description: "",
        owner: Some((me.name(), None)),
        meta: songs(total),
    });
    let ctx_uri = format!("spotify:user:{}:collection", me.id);
    let play = liked_play_request(app, &me.id, 0);
    let mut shuffle = play.clone();
    let n = pager.lock().items.len().max(1);
    shuffle.offset_uri = None;
    shuffle.offset_position = Some(rand_index(n) as u32);
    if let Some(fb) = shuffle.fallback.as_mut() {
        fb.offset_position = shuffle.offset_position;
    }
    shuffle.shuffle = Some(true);
    action_bar(app, ui, Actions { uri: &ctx_uri, play, shuffle_play: Some(shuffle), can_save: false, owned: false, route: Route::Liked, title: "Liked Songs", follow_label: None, sortable: true });
    let state = pager.lock();
    if state.items.is_empty() && state.done && state.error.is_none() {
        drop(state);
        empty_state(ui, &pal, icon::HEART, "Songs you like will appear here", "Save songs by tapping the heart icon.");
        return;
    }
    let f = app.collection_filter.to_lowercase();
    let mut rows: Vec<Row> = state
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| it.track().map(|t| Row { track: t, added: Some(it.added_at.as_str()), index: i }))
        .filter(|r| matches_filter(r.track, &f))
        .collect();
    let mut ctx = ListCtx { liked: true, show_album: true, show_added: true, ..Default::default() };
    apply_sort(&mut rows, &mut ctx, app.s.track_sorts.get(&ctx_uri).copied().unwrap_or_default());
    track_table(app, ui, &rows, &ctx);
    drop(state);
    pager_footer(ui, app, &pager, rows_len(&pager));
}

fn rows_len<T>(p: &Pager<T>) -> usize {
    p.lock().items.len()
}

fn rand_index(n: usize) -> usize {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    (u64::from_le_bytes(b) % n.max(1) as u64) as usize
}

pub fn playlist(app: &mut App, ui: &mut Ui, id: &str) {
    let pal = app.pal;
    let Some(sp) = app.sp.clone() else { return };
    let ctx = ui.ctx().clone();
    if !app.store.playlist.contains_key(id) {
        let (s, i) = (sp.clone(), id.to_string());
        app.store.playlist.insert(id.to_string(), spawn(&ctx, move || s.playlist(&i)));
    }
    if !app.store.playlist_items.contains_key(id) {
        let url = format!("/playlists/{id}/items?limit=50&additional_types=track,episode");
        app.store.playlist_items.insert(id.to_string(), Pager::start(&sp, &ctx, url, None));
    }
    let meta = match app.store.playlist.get(id).and_then(|p| p.ready()) {
        Some(Ok(p)) => p.clone(),
        Some(Err(e)) => {
            let msg = e.to_string();
            if error_state(ui, &pal, &msg) {
                app.store.playlist.remove(id);
                app.store.playlist_items.remove(id);
            }
            return;
        }
        None => {
            loading(ui, &pal, "Opening playlist…");
            return;
        }
    };
    let pager = app.store.playlist_items[id].clone();
    let small = pick_image(&meta.images, 60).map(str::to_owned);
    tint_from(app, ui, small.as_deref());
    let owned = app.owns(&meta);
    let total_ms: u64 = pager.lock().items.iter().filter_map(|i| i.track()).map(|t| t.duration_ms).sum();
    let count = meta.total();
    let loaded_all = pager.lock().done;
    let dur = if loaded_all && total_ms > 0 { format!(", {}", fmt_total(total_ms)) } else { String::new() };
    let owner_route = None;
    let desc = meta.clean_description();
    let visibility = match (meta.collaborative, meta.public) {
        (true, _) => "Collaborative playlist",
        (_, Some(false)) => "Private playlist",
        _ => "Public playlist",
    };
    header(app, ui, Header {
        art: pick_image(&meta.images, 300),
        liked_tile: false,
        circle: false,
        kind: visibility,
        title: &meta.name,
        description: &desc,
        owner: Some((meta.owner.name(), owner_route)),
        meta: format!("{count} songs{dur}"),
    });
    let mut shuffle = PlayRequest::context(&meta.uri);
    shuffle.offset_position = Some(rand_index(count as usize) as u32);
    shuffle.shuffle = Some(true);
    action_bar(app, ui, Actions {
        uri: &meta.uri,
        play: PlayRequest::context(&meta.uri),
        shuffle_play: (count > 1).then_some(shuffle),
        can_save: !owned,
        owned,
        route: Route::Playlist(id.to_string()),
        title: &meta.name,
        follow_label: None,
        sortable: true,
    });
    let state = pager.lock();
    if state.items.is_empty() && state.done && state.error.is_none() {
        drop(state);
        empty_state(ui, &pal, icon::PLAYLIST, "This playlist is empty", if owned { "Find songs with Search, then use “Add to playlist”." } else { "Nothing here yet." });
        if owned {
            ui.vertical_centered(|ui| {
                ui.add_space(12.0);
                if pill(ui, &pal, "Find something to add", true).clicked() {
                    app.act(Action::Nav(Route::Search));
                }
            });
        }
        return;
    }
    let f = app.collection_filter.to_lowercase();
    let mut rows: Vec<Row> = state
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| it.track().map(|t| Row { track: t, added: Some(it.added_at.as_str()), index: i }))
        .filter(|r| matches_filter(r.track, &f))
        .collect();
    let mut lctx = ListCtx {
        context_uri: Some(meta.uri.clone()),
        playlist: owned.then(|| (meta.id.clone(), meta.snapshot_id.clone(), meta.name.clone())),
        show_album: true,
        show_added: true,
        ..Default::default()
    };
    apply_sort(&mut rows, &mut lctx, app.s.track_sorts.get(&meta.uri).copied().unwrap_or_default());
    track_table(app, ui, &rows, &lctx);
    drop(state);
    pager_footer(ui, app, &pager, 0);
}

pub fn album(app: &mut App, ui: &mut Ui, id: &str) {
    let pal = app.pal;
    let Some(sp) = app.sp.clone() else { return };
    let ctx = ui.ctx().clone();
    if !app.store.album.contains_key(id) {
        let (s, i) = (sp.clone(), id.to_string());
        app.store.album.insert(id.to_string(), spawn(&ctx, move || s.album(&i)));
    }
    if !app.store.album_tracks.contains_key(id) {
        app.store.album_tracks.insert(id.to_string(), Pager::start(&sp, &ctx, format!("/albums/{id}/tracks?limit=50"), None));
    }
    let meta = match app.store.album.get(id).and_then(|p| p.ready()) {
        Some(Ok(a)) => a.clone(),
        Some(Err(e)) => {
            let msg = e.to_string();
            if error_state(ui, &pal, &msg) {
                app.store.album.remove(id);
                app.store.album_tracks.remove(id);
            }
            return;
        }
        None => {
            loading(ui, &pal, "Opening album…");
            return;
        }
    };
    let pager = app.store.album_tracks[id].clone();
    let small = pick_image(&meta.images, 60).map(str::to_owned);
    tint_from(app, ui, small.as_deref());
    let artist = meta.artists.first().cloned().unwrap_or_default();
    let total_ms: u64 = pager.lock().items.iter().map(|t| t.duration_ms).sum();
    let mut meta_line = format!("{} • {}", meta.year(), songs(meta.total_tracks));
    if total_ms > 0 && pager.lock().done {
        meta_line.push_str(&format!(", {}", fmt_total(total_ms)));
    }
    header(app, ui, Header {
        art: pick_image(&meta.images, 300),
        liked_tile: false,
        circle: false,
        kind: meta.kind_label(),
        title: &meta.name,
        description: "",
        owner: Some((&artist.name, (!artist.id.is_empty()).then(|| Route::Artist(artist.id.clone())))),
        meta: meta_line,
    });
    let mut shuffle = PlayRequest::context(&meta.uri);
    shuffle.offset_position = Some(rand_index(meta.total_tracks as usize) as u32);
    shuffle.shuffle = Some(true);
    action_bar(app, ui, Actions {
        uri: &meta.uri,
        play: PlayRequest::context(&meta.uri),
        shuffle_play: (meta.total_tracks > 1).then_some(shuffle),
        can_save: true,
        owned: false,
        route: Route::Album(id.to_string()),
        title: &meta.name,
        follow_label: None,
        sortable: false,
    });
    let state = pager.lock();
    let f = app.collection_filter.to_lowercase();
    let multi_disc = state.items.iter().any(|t| t.disc_number > 1);
    let rows: Vec<Row> = state.items.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).filter(|r| matches_filter(r.track, &f)).collect();
    let lctx = ListCtx { context_uri: Some(meta.uri.clone()), hide_art: true, album_numbers: !multi_disc, album: Some(meta.clone()), ..Default::default() };
    track_table(app, ui, &rows, &lctx);
    drop(state);
    pager_footer(ui, app, &pager, 0);
    if !meta.release_date.is_empty() {
        ui.add_space(18.0);
        ui.label(RichText::new(long_date(&meta.release_date)).font(theme::medium(13.0)).color(pal.text_dim));
    }
    for c in &meta.copyrights {
        ui.label(RichText::new(&c.text).small().color(pal.text_faint));
    }
    // More by this artist
    if !artist.id.is_empty() {
        ensure_artist_albums(app, &ctx, &artist.id);
        if let Some(p) = app.store.artist_albums.get(&artist.id).cloned() {
            let entries: Vec<LibEntry> = p.lock().items.iter().filter(|a| a.id != meta.id).map(album_entry).collect();
            if !entries.is_empty() {
                if section_title(ui, &pal, &format!("More by {}", artist.name), Some("Show discography")) {
                    app.act(Action::Nav(Route::Artist(artist.id.clone())));
                }
                let n = shelf_count(ui, 168.0).min(entries.len());
                grid(ui, n, 168.0, |ui, i, w| card_entry(app, ui, &entries[i], w));
            }
        }
    }
}

fn long_date(d: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let parts: Vec<&str> = d.split('-').collect();
    match parts.as_slice() {
        [y, m, day] => format!("{} {}, {}", MONTHS[m.parse::<usize>().unwrap_or(1).clamp(1, 12) - 1], day.trim_start_matches('0'), y),
        [y, m] => format!("{} {}", MONTHS[m.parse::<usize>().unwrap_or(1).clamp(1, 12) - 1], y),
        _ => d.to_string(),
    }
}

fn album_entry(a: &Album) -> LibEntry {
    LibEntry {
        uri: a.uri.clone(),
        route: Route::Album(a.id.clone()),
        title: a.name.clone(),
        subtitle: format!("{} • {}", a.year(), a.kind_label()),
        image: pick_image(&a.images, 300).map(str::to_owned),
        circle: false,
        added: String::new(),
        creator: String::new(),
        owned: false,
    }
}

fn ensure_artist_albums(app: &mut App, ctx: &egui::Context, id: &str) {
    if let Some(sp) = app.sp.clone() {
        app.store
            .artist_albums
            .entry(id.to_string())
            .or_insert_with(|| Pager::start(&sp, ctx, format!("/artists/{id}/albums?include_groups=album,single,compilation&limit=50"), None));
    }
}

pub fn artist(app: &mut App, ui: &mut Ui, id: &str) {
    let pal = app.pal;
    let Some(sp) = app.sp.clone() else { return };
    let ctx = ui.ctx().clone();
    if !app.store.artist.contains_key(id) {
        let (s, i) = (sp.clone(), id.to_string());
        app.store.artist.insert(id.to_string(), spawn(&ctx, move || s.artist(&i)));
    }
    ensure_artist_albums(app, &ctx, id);
    let meta = match app.store.artist.get(id).and_then(|p| p.ready()) {
        Some(Ok(a)) => a.clone(),
        Some(Err(e)) => {
            let msg = e.to_string();
            if error_state(ui, &pal, &msg) {
                app.store.artist.remove(id);
            }
            return;
        }
        None => {
            loading(ui, &pal, "Opening artist…");
            return;
        }
    };
    let small = pick_image(&meta.images, 60).map(str::to_owned);
    tint_from(app, ui, small.as_deref());
    let genres = meta.genres.iter().take(4).cloned().collect::<Vec<_>>().join(" • ");
    header(app, ui, Header {
        art: pick_image(&meta.images, 300),
        liked_tile: false,
        circle: true,
        kind: "Artist",
        title: &meta.name,
        description: "",
        owner: None,
        meta: genres,
    });
    action_bar(app, ui, Actions {
        uri: &meta.uri,
        play: PlayRequest::context(&meta.uri),
        shuffle_play: Some(PlayRequest { shuffle: Some(true), ..PlayRequest::context(&meta.uri) }),
        can_save: true,
        owned: false,
        route: Route::Artist(id.to_string()),
        title: &meta.name,
        follow_label: Some(("Following", "Follow")),
        sortable: false,
    });
    let pager = app.store.artist_albums[id].clone();
    ui.label(RichText::new("Discography").font(theme::bold(22.0)).color(pal.text));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        for (i, label) in ["All", "Albums", "Singles & EPs", "Compilations"].iter().enumerate() {
            if chip(ui, &pal, label, app.discography_tab == i as u8).clicked() {
                app.discography_tab = i as u8;
            }
        }
    });
    ui.add_space(10.0);
    let tab = app.discography_tab;
    let entries: Vec<LibEntry> = pager
        .lock()
        .items
        .iter()
        .filter(|a| match tab {
            1 => a.album_type == "album",
            2 => a.album_type == "single",
            3 => a.album_type == "compilation",
            _ => true,
        })
        .filter(|a| matches_text(&a.name, &app.collection_filter))
        .map(album_entry)
        .collect();
    if entries.is_empty() && !pager.is_loading() {
        empty_state(ui, &pal, icon::VINYL_RECORD, "Nothing here", "No releases of this type.");
    }
    grid(ui, entries.len(), 168.0, |ui, i, w| card_entry(app, ui, &entries[i], w));
    pager_footer(ui, app, &pager, 0);
    ui.add_space(14.0);
    ui.label(
        RichText::new(format!("{}  Spotify no longer offers an artist's top tracks to independent apps, so Rustify shows the full discography instead.", icon::INFO))
            .small()
            .color(pal.text_faint),
    );
    let _ = artist_entry;
}

fn matches_text(s: &str, f: &str) -> bool {
    f.is_empty() || s.to_lowercase().contains(&f.to_lowercase())
}

pub fn show(app: &mut App, ui: &mut Ui, id: &str) {
    let pal = app.pal;
    let Some(sp) = app.sp.clone() else { return };
    let ctx = ui.ctx().clone();
    if !app.store.show.contains_key(id) {
        let (s, i) = (sp.clone(), id.to_string());
        app.store.show.insert(id.to_string(), spawn(&ctx, move || s.show(&i)));
    }
    if !app.store.show_episodes.contains_key(id) {
        app.store.show_episodes.insert(id.to_string(), Pager::start(&sp, &ctx, format!("/shows/{id}/episodes?limit=50"), None));
    }
    let meta = match app.store.show.get(id).and_then(|p| p.ready()) {
        Some(Ok(s)) => s.clone(),
        Some(Err(e)) => {
            let msg = e.to_string();
            if error_state(ui, &pal, &msg) {
                app.store.show.remove(id);
                app.store.show_episodes.remove(id);
            }
            return;
        }
        None => {
            loading(ui, &pal, "Opening podcast…");
            return;
        }
    };
    let small = pick_image(&meta.images, 60).map(str::to_owned);
    tint_from(app, ui, small.as_deref());
    let desc = clean_html(&meta.description);
    let short: String = desc.chars().take(260).collect();
    let short = if desc.chars().count() > 260 { format!("{short}…") } else { short };
    header(app, ui, Header {
        art: pick_image(&meta.images, 300),
        liked_tile: false,
        circle: false,
        kind: "Podcast",
        title: &meta.name,
        description: &short,
        owner: (!meta.publisher.is_empty()).then_some((meta.publisher.as_str(), None)),
        meta: if meta.total_episodes > 0 { format!("{} episodes", meta.total_episodes) } else { String::new() },
    });
    action_bar(app, ui, Actions {
        uri: &meta.uri,
        play: PlayRequest::context(&meta.uri),
        shuffle_play: None,
        can_save: true,
        owned: false,
        route: Route::Show(id.to_string()),
        title: &meta.name,
        follow_label: Some(("Following", "Follow")),
        sortable: false,
    });
    let pager = app.store.show_episodes[id].clone();
    let state = pager.lock();
    let f = app.collection_filter.to_lowercase();
    for (i, ep) in state.items.iter().enumerate().filter(|(_, e)| matches_text(&e.name, &f)) {
        episode_row(app, ui, ep, &meta, i);
    }
    drop(state);
    pager_footer(ui, app, &pager, 0);
}

fn episode_row(app: &mut App, ui: &mut Ui, ep: &Track, show: &ShowRef, index: usize) {
    let pal = app.pal;
    let h = 132.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let hover = anim(ui, resp.id.with("h"), ui.rect_contains_pointer(rect));
    let p = ui.painter();
    p.rect_filled(rect, 8, with_alpha(pal.text, 0.06 * hover));
    p.line_segment([rect.left_top() + Vec2::new(8.0, 0.0), rect.right_top() - Vec2::new(8.0, 0.0)], egui::Stroke::new(1.0, pal.border));
    let art = Rect::from_min_size(rect.min + Vec2::new(12.0, 16.0), Vec2::splat(100.0));
    let img = ep.image(160).map(str::to_owned).or_else(|| pick_image(&show.images, 160).map(str::to_owned));
    paint_art(app, ui, art, img.as_deref(), 8, icon::MICROPHONE);
    let x = art.right() + 18.0;
    let w = rect.right() - x - 20.0;
    let current = app.player.current_uri() == ep.uri;
    let p = ui.painter();
    let tcol = if current { pal.accent_mid() } else { pal.text };
    let g = truncate_galley(ui, &ep.name, theme::bold(15.5), tcol, w, &p.layout_no_wrap(ep.name.clone(), theme::bold(15.5), tcol));
    p.galley(Pos2::new(x, art.top()), g, tcol);
    let desc = clean_html(&ep.description);
    let mut job = egui::text::LayoutJob::simple(desc, theme::regular(13.0), pal.text_dim, w);
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let g = ui.painter().layout_job(job);
    ui.painter().galley(Pos2::new(x, art.top() + 26.0), g, pal.text_dim);
    let mut meta = format!("{} • {}", ep.release_date, fmt_total(ep.duration_ms));
    if let Some(rp) = &ep.resume_point {
        if rp.fully_played {
            meta.push_str(" • Played");
        } else if rp.resume_position_ms > 0 {
            meta.push_str(&format!(" • {} left", fmt_total(ep.duration_ms.saturating_sub(rp.resume_position_ms))));
        }
    }
    ui.painter().text(Pos2::new(x + 52.0, art.bottom() - 14.0), Align2::LEFT_CENTER, meta, theme::medium(12.5), pal.text_dim);
    let prect = Rect::from_center_size(Pos2::new(x + 18.0, art.bottom() - 14.0), Vec2::splat(34.0));
    let presp = ui.interact(prect, resp.id.with("play"), Sense::click());
    let playing = current && app.player.is_playing();
    paint_play_button(ui, &pal, prect, &presp, playing, false);
    if let Some(rp) = ep.resume_point.as_ref().filter(|r| r.resume_position_ms > 0 && !r.fully_played) {
        let bar = Rect::from_min_size(Pos2::new(x + 52.0 + 220.0, art.bottom() - 16.0), Vec2::new(90.0, 4.0));
        ui.painter().rect_filled(bar, 2, with_alpha(pal.text, 0.2));
        let f = rp.resume_position_ms as f32 / ep.duration_ms.max(1) as f32;
        ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, 4.0)), 2, pal.text);
    }
    let row_click = resp.clicked() && !resp.double_clicked() && !resp.triple_clicked();
    if presp.clicked() || row_click {
        if current {
            // The button pauses; the rest of the row only ever starts it.
            if presp.clicked() || !app.player.shown_playing() {
                app.act(Action::TogglePlay);
            }
        } else {
            app.act(Action::Play(PlayRequest { context_uri: Some(show.uri.clone()), offset_uri: Some(ep.uri.clone()), ..Default::default() }));
        }
    }
    let _ = index;
    let ep2 = ep.clone();
    resp.context_menu(|ui| track_menu(app, ui, &ep2, None));
}
