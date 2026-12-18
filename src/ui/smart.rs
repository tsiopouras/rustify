//! Smart playlist pages, the rule editor, and their sidebar entries.

use super::widgets::*;
use crate::api::PlayRequest;
use crate::app::*;
use crate::smart::{self, Candidate, Order, Pool, SmartPlaylist};
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

/// The songs a pool offers in the current mode (only songs that can be played here).
pub fn pool(app: &App, pool: Pool) -> Vec<Candidate> {
    let free = app.free_mode();
    match pool {
        Pool::Played => smart::played_candidates(&app.history.plays)
            .into_iter()
            .filter(|c| if free { app.free_tracks.contains_key(&c.uri) } else { c.uri.starts_with("spotify:track:") })
            .collect(),
        Pool::Liked if free => {
            let mut seen = std::collections::HashSet::new();
            app.free_lib
                .liked
                .iter()
                .chain(app.free_lib.playlists.iter().flat_map(|p| p.tracks.iter()))
                .filter(|t| !t.preview && seen.insert(t.uri()))
                .map(|t| Candidate { uri: t.uri(), title: t.title.clone(), artist: t.artist.clone(), image: t.image_small.clone().or(t.image.clone()), added: None })
                .collect()
        }
        Pool::Liked => app
            .store
            .liked
            .as_ref()
            .map(|p| {
                p.lock()
                    .items
                    .iter()
                    .filter_map(|it| {
                        let t = it.track()?;
                        let added = chrono::DateTime::parse_from_rfc3339(&it.added_at).ok().map(|d| d.timestamp());
                        Some(Candidate { uri: t.uri.clone(), title: t.name.clone(), artist: t.artist_line(), image: t.image(64).map(str::to_owned), added })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn results(app: &App, sp: &SmartPlaylist) -> Vec<(Candidate, u32)> {
    // Shuffle stays the same for a day, so the list doesn't jump around while you look at it.
    let day = chrono::Utc::now().timestamp() / 86_400;
    let seed = sp.id.bytes().fold(day as u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
    smart::evaluate(sp, pool(app, sp.pool), &app.history.plays, chrono::Utc::now().timestamp(), seed)
}

pub fn page(app: &mut App, ui: &mut Ui, id: &str) {
    let pal = app.pal;
    let Some(sp) = app.s.smart_playlists.iter().find(|s| s.id == id).cloned() else {
        empty_state(ui, &pal, icon::MAGIC_WAND, "Smart playlist not found", "It may have been deleted.");
        return;
    };
    app.page_tint = Some(theme::lerp_color(pal.bg, pal.accent2, 0.5));
    if app.free_mode() {
        // Library songs must be known to the player before they can be queued from here.
        let lib: Vec<crate::free::FreeTrack> = app.free_lib.liked.iter().chain(app.free_lib.playlists.iter().flat_map(|p| p.tracks.iter())).filter(|t| !app.free_tracks.contains_key(&t.uri())).cloned().collect();
        if !lib.is_empty() {
            app.register_free(&lib);
        }
    }
    let list = results(app, &sp);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(150.0), Sense::hover());
        theme::gradient_round_rect(ui.painter(), r, 12.0, |p| theme::lerp_color(pal.accent, Color32::from_rgb(120, 60, 220), ((p.x - r.left()) + (p.y - r.top())) / (2.0 * r.width())));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::MAGIC_WAND, theme::regular(56.0), Color32::WHITE);
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.add_space(22.0);
            ui.label(RichText::new("Smart playlist · updates itself").font(theme::semibold(13.0)).color(pal.text));
            ui.label(RichText::new(&sp.name).font(theme::black(46.0)).color(pal.text));
            ui.label(RichText::new(sp.describe()).color(pal.text_dim));
            ui.label(RichText::new(songs(list.len())).color(pal.text_dim));
        });
    });
    ui.add_space(16.0);
    let uris: Vec<String> = list.iter().map(|(c, _)| c.uri.clone()).collect();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if play_button(ui, &pal, 52.0, false, false).on_hover_text("Play").clicked() && !uris.is_empty() {
            app.act(Action::Play(PlayRequest { uris: uris.clone(), shuffle: Some(false), ..Default::default() }));
        }
        if ghost_icon(ui, &pal, icon::SHUFFLE, 22.0, None, "Shuffle play").clicked() && !uris.is_empty() {
            app.act(Action::Play(PlayRequest { uris: uris.clone(), shuffle: Some(true), ..Default::default() }));
        }
        if pill(ui, &pal, &format!("{}  Edit rules", icon::SLIDERS_HORIZONTAL), false).clicked() {
            app.modal = Some(Modal::Smart { draft: sp.clone(), new: false });
        }
        if !uris.is_empty() && pill(ui, &pal, &format!("{}  Save as a regular playlist", icon::LIST_PLUS), false).clicked() {
            app.act(Action::NewPlaylistWith(uris.clone()));
        }
        let armed_id = Id::unique(("smart_delete", sp.id.clone()));
        let armed = ui.ctx().data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false);
        if pill(ui, &pal, if armed { "Click again to delete" } else { "Delete" }, false).clicked() {
            if armed {
                app.s.smart_playlists.retain(|s| s.id != sp.id);
                app.dirty = true;
                app.act(Action::Nav(Route::Library));
            }
            ui.ctx().data_mut(|d| d.insert_temp(armed_id, !armed));
        }
    });
    ui.add_space(14.0);
    if list.is_empty() {
        let hint = match sp.pool {
            Pool::Played => "Nothing you've played matches these rules yet. Listen a little more, or loosen the rules.",
            Pool::Liked => "No songs in your library match these rules. Try loosening them.",
        };
        empty_state(ui, &pal, icon::MAGIC_WAND, "No songs match yet", hint);
        return;
    }
    for (i, (c, plays)) in list.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
        let hover = anim(ui, resp.id.with("h"), resp.hovered());
        let playing = app.player.current_uri() == c.uri;
        ui.painter().rect_filled(rect, 6, with_alpha(pal.surface_hover, hover));
        let num = if hover > 0.5 { egui_phosphor::fill::PLAY.to_string() } else { (i + 1).to_string() };
        ui.painter().text(rect.left_center() + Vec2::new(18.0, 0.0), Align2::CENTER_CENTER, num, if hover > 0.5 { theme::icon_fill(14.0) } else { theme::medium(13.5) }, if playing { pal.accent_mid() } else { pal.text_dim });
        let img = Rect::from_min_size(rect.left_top() + Vec2::new(40.0, 6.0), Vec2::splat(40.0));
        paint_art(app, ui, img, c.image.as_deref(), 5, icon::MUSIC_NOTE);
        let x = img.right() + 12.0;
        let tw = rect.right() - x - 110.0;
        let p = ui.painter();
        let color = if playing { pal.accent_mid() } else { pal.text };
        let g = truncate_galley(ui, &c.title, theme::semibold(14.0), color, tw, &p.layout_no_wrap(c.title.clone(), theme::semibold(14.0), color));
        p.galley(Pos2::new(x, rect.top() + 8.0), g, color);
        let g = truncate_galley(ui, &c.artist, theme::medium(12.5), pal.text_dim, tw, &p.layout_no_wrap(c.artist.clone(), theme::medium(12.5), pal.text_dim));
        p.galley(Pos2::new(x, rect.top() + 28.0), g, pal.text_dim);
        if *plays > 0 {
            p.text(rect.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, format!("{plays} plays"), theme::medium(12.5), pal.text_dim);
        }
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            app.act(Action::Play(PlayRequest { uris: uris.clone(), offset_position: Some(i as u32), ..Default::default() }));
        }
    }
}

/// The rule editor. Returns false to close.
pub fn editor(app: &mut App, ui: &mut Ui, draft: &mut SmartPlaylist, new: bool) -> bool {
    let pal = app.pal;
    ui.label(RichText::new(if new { "New smart playlist" } else { "Edit smart playlist" }).font(theme::bold(20.0)).color(pal.text));
    ui.label(RichText::new("It fills itself from your music and keeps up as you listen.").color(pal.text_dim));
    ui.add_space(10.0);
    if new {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Start from:").color(pal.text_dim));
            for (label, preset) in SmartPlaylist::presets() {
                if chip(ui, &pal, label, draft.name == preset.name).clicked() {
                    let id = draft.id.clone();
                    *draft = SmartPlaylist { id, ..preset };
                }
            }
        });
        ui.add_space(10.0);
    }
    let field = |ui: &mut Ui, label: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(label).font(theme::semibold(13.0)).color(pal.text));
    };
    field(ui, "Name");
    ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(f32::INFINITY));
    field(ui, "Songs from");
    ui.horizontal(|ui| {
        for (p, l) in [(Pool::Liked, if app.free_mode() { "Your library" } else { "Liked Songs" }), (Pool::Played, "Everything you've played")] {
            if chip(ui, &pal, l, draft.pool == p).clicked() {
                draft.pool = p;
            }
        }
    });
    field(ui, "Artist contains (optional)");
    ui.add(egui::TextEdit::singleline(&mut draft.artist).hint_text("Any artist").desired_width(f32::INFINITY));
    field(ui, "Played at least");
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(&mut draft.min_plays, 0..=50).suffix(" times"));
        ui.label(RichText::new("in the last").color(pal.text_dim));
        ui.add(egui::Slider::new(&mut draft.plays_within_days, 0..=365).suffix(" days"));
    });
    ui.label(RichText::new("0 times = any; 0 days = all time.").size(11.5).color(pal.text_faint));
    field(ui, "Not played in the last");
    ui.add(egui::Slider::new(&mut draft.not_played_days, 0..=365).suffix(" days (0 = off)"));
    if draft.pool == Pool::Liked && !app.free_mode() {
        field(ui, "Added in the last");
        ui.add(egui::Slider::new(&mut draft.added_days, 0..=365).suffix(" days (0 = off)"));
    }
    field(ui, "Order");
    ui.horizontal_wrapped(|ui| {
        let mut orders = vec![(Order::MostPlayed, "Most played"), (Order::RecentlyPlayed, "Recently played"), (Order::Shuffle, "Shuffle"), (Order::Title, "Title")];
        if draft.pool == Pool::Liked && !app.free_mode() {
            orders.insert(1, (Order::RecentlyAdded, "Recently added"));
        }
        for (o, l) in orders {
            if chip(ui, &pal, l, draft.order == o).clicked() {
                draft.order = o;
            }
        }
    });
    field(ui, "At most");
    ui.add(egui::Slider::new(&mut draft.limit, 10..=500).suffix(" songs"));
    ui.add_space(8.0);
    let preview = results(app, draft).len();
    ui.label(RichText::new(format!("Matches {} right now.", songs(preview))).color(pal.text_dim));
    let mut keep = true;
    ui.add_space(12.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if pill(ui, &pal, if new { "Create" } else { "Save" }, true).clicked() && !draft.name.trim().is_empty() {
            if new {
                draft.id = crate::free::FreeLibrary::new_id();
                app.s.smart_playlists.insert(0, draft.clone());
            } else if let Some(s) = app.s.smart_playlists.iter_mut().find(|s| s.id == draft.id) {
                *s = draft.clone();
            }
            app.dirty = true;
            app.act(Action::Nav(Route::Smart(draft.id.clone())));
            keep = false;
        }
        ui.add_space(8.0);
        if pill(ui, &pal, "Cancel", false).clicked() {
            keep = false;
        }
    });
    keep
}
