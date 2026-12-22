//! Home, Search, Your Library and Your Top.

use super::collection::{track_table, ListCtx, Row};
use super::shell::{library_entries, liked_art, sort_entries, LibEntry};
use super::widgets::*;
use crate::api::*;
use crate::app::*;
use crate::config::{LibrarySort, LibraryView};
use crate::data::spawn;
use crate::theme::{self, with_alpha};
use chrono::Timelike;
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, Id, Layout, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

fn ensure_home(app: &mut App, ctx: &egui::Context) {
    let Some(sp) = app.sp.clone() else { return };
    if app.store.recent.is_none() {
        let s = sp.clone();
        app.store.recent = Some(spawn(ctx, move || s.recently_played()));
    }
    {
        let r = TimeRange::Short;
        app.store.top_artists.entry(r).or_insert_with(|| {
            let s = sp.clone();
            spawn(ctx, move || s.top_artists(r))
        });
        app.store.top_tracks.entry(r).or_insert_with(|| {
            let s = sp.clone();
            spawn(ctx, move || s.top_tracks(r))
        });
    }
}

pub fn card_entry(app: &mut App, ui: &mut Ui, e: &LibEntry, w: f32) {
    let playing = app.player.is_playing() && app.player.context_uri() == e.uri;
    let out = card(app, ui, Id::unique(("card", &e.uri)), e.image.as_deref(), &e.title, &e.subtitle, e.circle, w, playing);
    if out.open {
        app.act(Action::Nav(e.route.clone()));
    }
    if out.play {
        if playing {
            app.act(Action::TogglePlay);
        } else {
            app.act(Action::Play(PlayRequest::context(&e.uri)));
        }
    }
    let pinned = app.s.pinned.contains(&e.uri);
    out.response.context_menu(|ui| super::shell::entry_menu(app, ui, &e.uri, &e.title, e.owned, &e.route, pinned));
}

fn shelf(app: &mut App, ui: &mut Ui, title: &str, entries: &[LibEntry], see_all: Option<Route>) {
    if entries.is_empty() {
        return;
    }
    if section_title(ui, &app.pal, title, see_all.as_ref().map(|_| "Show all"))
        && let Some(r) = see_all {
            app.act(Action::Nav(r));
        }
    let n = shelf_count(ui, 168.0).min(entries.len());
    grid(ui, n, 168.0, |ui, i, w| card_entry(app, ui, &entries[i], w));
}

fn greeting() -> &'static str {
    match chrono::Local::now().hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

pub fn home(app: &mut App, ui: &mut Ui) {
    ensure_home(app, ui.ctx());
    let pal = app.pal;
    app.page_tint = Some(app.tint);
    let quiet = app.s.market.has(crate::market::Ext::QuietHome);
    let hidden = app.s.market.has(crate::market::Ext::HideName);
    let name = app.me().filter(|_| !hidden).map(|m| m.name().split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
    ui.add_space(8.0);
    let hello = if name.is_empty() { greeting().to_string() } else { format!("{}, {name}", greeting()) };
    ui.label(RichText::new(hello).font(theme::black(32.0)).color(pal.text));
    ui.add_space(14.0);
    super::stats::rewind_banner(app, ui, false);
    now_playing_hero(app, ui);

    // Quick-access tiles: Liked Songs + places you've been listening.
    let mut tiles: Vec<LibEntry> = Vec::new();
    let me_id = app.me().map(|m| m.id.clone()).unwrap_or_default();
    let (playlists, _, _) = library_entries(app, LibTab::Playlists);
    if let Some(Ok(recent)) = app.store.recent.as_ref().and_then(|p| p.ready()) {
        for h in &recent.items {
            let ctx = h.context.as_ref();
            let entry = match ctx.map(|c| c.kind.as_str()) {
                Some("playlist") => playlists.iter().find(|p| p.uri == ctx.unwrap().uri).map(|p| LibEntry { subtitle: "Playlist".into(), ..clone_entry(p) }),
                _ => h.track.album.as_ref().filter(|a| !a.id.is_empty()).map(|a| LibEntry {
                    uri: a.uri.clone(),
                    route: Route::Album(a.id.clone()),
                    title: a.name.clone(),
                    subtitle: a.artists.first().map(|x| x.name.clone()).unwrap_or_default(),
                    image: pick_image(&a.images, 160).map(str::to_owned),
                    circle: false,
                    added: String::new(),
                    creator: String::new(),
                    owned: false,
                }),
            };
            if let Some(e) = entry
                && !tiles.iter().any(|t| t.uri == e.uri) {
                    tiles.push(e);
                }
            if tiles.len() >= 7 {
                break;
            }
        }
    }
    if tiles.len() < 7 {
        for p in playlists.iter() {
            if tiles.len() >= 7 {
                break;
            }
            if !tiles.iter().any(|t| t.uri == p.uri) {
                tiles.push(clone_entry(p));
            }
        }
    }
    let liked = LibEntry {
        uri: format!("spotify:user:{me_id}:collection"),
        route: Route::Liked,
        title: "Liked Songs".into(),
        subtitle: String::new(),
        image: None,
        circle: false,
        added: String::new(),
        creator: String::new(),
        owned: false,
    };
    tiles.insert(0, liked);
    let cols = if ui.available_width() > 900.0 { 4 } else { 2 };
    let gap = 10.0;
    let tw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    for row in tiles.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for e in row {
                quick_tile(app, ui, e, tw);
            }
        });
        ui.add_space(gap - 6.0);
    }

    // Recently played tracks
    match app.store.recent.as_ref().map(|p| p.ready()) {
        _ if quiet => {}
        Some(Some(Ok(recent))) => {
            let mut seen = std::collections::HashSet::new();
            let tracks: Vec<Track> = recent.items.iter().filter(|h| seen.insert(h.track.uri.clone())).map(|h| h.track.clone()).collect();
            if !tracks.is_empty() {
                section_title(ui, &pal, "Recently played", None);
                track_cards(app, ui, &tracks, "recent");
            }
        }
        Some(Some(Err(e))) => {
            section_title(ui, &pal, "Recently played", None);
            ui.label(RichText::new(e.to_string()).color(pal.text_dim));
        }
        _ => {
            section_title(ui, &pal, "Recently played", None);
            skeleton_rows(ui, &pal, 2, 56.0);
        }
    }

    if let Some(Ok(top)) = app.store.top_tracks.get(&TimeRange::Short).and_then(|p| p.ready()) {
        let tracks = top.items.clone();
        if !tracks.is_empty() && !quiet {
            if section_title(ui, &pal, "On repeat", Some("Show all")) {
                app.top_range = TimeRange::Short;
                app.act(Action::Nav(Route::Top));
            }
            track_cards(app, ui, &tracks, "repeat");
        }
    }

    if let Some(Ok(top)) = app.store.top_artists.get(&TimeRange::Short).and_then(|p| p.ready()) {
        let artists: Vec<LibEntry> = top.items.iter().filter(|_| !quiet).map(artist_entry).collect();
        shelf(app, ui, "Your top artists", &artists, Some(Route::Top));
    }

    shelf(app, ui, "Your playlists", &playlists, Some(Route::Library));
    let (albums, _, _) = library_entries(app, LibTab::Albums);
    shelf(app, ui, "Saved albums", &albums, Some(Route::Library));
    let (artists, _, _) = library_entries(app, LibTab::Artists);
    shelf(app, ui, "Artists you follow", &artists, Some(Route::Library));
    let (shows, _, _) = library_entries(app, LibTab::Podcasts);
    shelf(app, ui, "Your podcasts", &shows, Some(Route::Library));
}

/// Home's "Now playing" hero: the cover's colours, the live lyric line and quick controls.
fn now_playing_hero(app: &mut App, ui: &mut Ui) {
    let Some(t) = app.player.item().cloned() else { return };
    let pal = app.pal;
    let h = 176.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let colors = t.image(64).map(str::to_owned).and_then(|u| app.palette_for(ui.ctx(), &u)).unwrap_or_else(|| vec![app.tint, pal.accent2]);
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 16, theme::lerp_color(colors[0], Color32::BLACK, 0.5));
    for (i, (fx, fy)) in [(0.15, 0.3), (0.85, 0.2), (0.6, 1.0), (0.35, 0.9)].iter().enumerate() {
        let c = colors[i % colors.len()];
        theme::radial_blob(&p, rect.min + Vec2::new(rect.width() * fx, rect.height() * fy), rect.width() * 0.45, with_alpha(c, 0.9));
    }
    theme::gradient_rect(&p, rect, Color32::from_black_alpha(20), Color32::from_black_alpha(90), Vec2::new(1.0, 0.0));
    let wash = app.wash;
    let bg_at = |p: Pos2| {
        let (top, h, a, b) = wash;
        theme::lerp_color(a, b, ((p.y - top) / h).clamp(0.0, 1.0))
    };
    mask_corners_with(ui.painter(), rect, 16.0, bg_at);

    let art = Rect::from_min_size(rect.min + Vec2::splat(18.0), Vec2::splat(h - 36.0));
    ui.painter().rect_filled(art.translate(Vec2::new(0.0, 6.0)), 10, Color32::from_black_alpha(80));
    paint_art(app, ui, art, t.image(300), 10, icon::MUSIC_NOTES);
    let x = art.right() + 22.0;
    let white = Color32::WHITE;
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(x, art.top()), rect.max - Vec2::new(18.0, 18.0))).layout(Layout::top_down(Align::Min)));
    c.label(RichText::new(if app.player.is_playing() { "NOW PLAYING" } else { "PAUSED" }).font(theme::bold(11.0)).color(with_alpha(white, 0.75)));
    c.add(egui::Label::new(RichText::new(&t.name).font(theme::black(28.0)).color(white)).truncate());
    c.label(RichText::new(t.artist_line()).font(theme::medium(14.0)).color(with_alpha(white, 0.8)));
    // The line being sung right now, when lyrics are loaded.
    if let Some(Some(Ok(crate::lyrics::Lyrics::Synced(lines)))) = app.lyrics.as_ref().filter(|(id, _)| *id == t.uri).map(|(_, p)| p.ready()) {
        let pos = crate::ui::nowplaying::lyric_pos(app);
        if let Some(i) = crate::lyrics::current_line(lines, pos).filter(|&i| !lines[i].text.is_empty()) {
            c.add(egui::Label::new(RichText::new(format!("“{}”", lines[i].text)).font(theme::bold(13.5)).color(with_alpha(white, 0.9))).truncate());
        }
    }
    if app.s.lyrics_enabled && !t.preview {
        app.lyrics_wanted = true;
    }
    c.add_space(8.0);
    c.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if play_button(ui, &pal, 40.0, app.player.shown_playing(), app.player.play_pending()).clicked() {
            app.act(Action::TogglePlay);
        }
        // A phone has no side panel: Lyrics opens the full-screen player instead.
        if !app.phone && pill(ui, &pal, &format!("{}  Full screen", icon::ARROWS_OUT), false).clicked() {
            app.act(Action::SetOverlay(Overlay::NowPlaying));
        }
        if pill(ui, &pal, &format!("{}  Lyrics", icon::MICROPHONE_STAGE), false).clicked() {
            if app.phone {
                app.act(Action::SetOverlay(Overlay::Lyrics));
            } else {
                app.side = Side::Lyrics;
            }
        }
    });
    ui.add_space(14.0);
}

fn clone_entry(e: &LibEntry) -> LibEntry {
    LibEntry {
        uri: e.uri.clone(),
        route: e.route.clone(),
        title: e.title.clone(),
        subtitle: e.subtitle.clone(),
        image: e.image.clone(),
        circle: e.circle,
        added: e.added.clone(),
        creator: e.creator.clone(),
        owned: e.owned,
    }
}

pub fn artist_entry(a: &Artist) -> LibEntry {
    LibEntry {
        uri: a.uri.clone(),
        route: Route::Artist(a.id.clone()),
        title: a.name.clone(),
        subtitle: "Artist".into(),
        image: pick_image(&a.images, 300).map(str::to_owned),
        circle: true,
        added: String::new(),
        creator: String::new(),
        owned: false,
    }
}

fn quick_tile(app: &mut App, ui: &mut Ui, e: &LibEntry, w: f32) {
    let pal = app.pal;
    let h = 60.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hover = anim(ui, resp.id.with("h"), ui.rect_contains_pointer(rect));
    let p = ui.painter();
    p.rect_filled(rect, 6, theme::lerp_color(with_alpha(pal.text, 0.07), with_alpha(pal.text, 0.14), hover));
    let art = Rect::from_min_size(rect.min, Vec2::splat(h));
    if e.route == Route::Liked {
        liked_art(ui.painter(), &pal, art, 6);
    } else {
        paint_art(app, ui, art, e.image.as_deref(), 6, icon::MUSIC_NOTES);
    }
    let playing_here = app.player.context_uri() == e.uri && app.player.is_playing();
    let tw = w - h - 24.0 - if hover > 0.0 || playing_here { 44.0 } else { 0.0 };
    let g = truncate_galley(ui, &e.title, theme::bold(14.0), pal.text, tw, &ui.painter().layout_no_wrap(e.title.clone(), theme::bold(14.0), pal.text));
    ui.painter().galley(Pos2::new(art.right() + 14.0, rect.center().y - g.size().y / 2.0), g, pal.text);
    let show = hover.max(if playing_here { 1.0 } else { 0.0 });
    let mut play_clicked = false;
    if show > 0.01 {
        let prect = Rect::from_center_size(rect.right_center() - Vec2::new(26.0, 0.0), Vec2::splat(36.0));
        let presp = ui.interact(prect, resp.id.with("play"), Sense::click());
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(prect));
        c.set_opacity(show);
        paint_play_button(&c, &pal, prect, &presp, playing_here, false);
        play_clicked = presp.clicked();
    }
    if play_clicked {
        if playing_here {
            app.act(Action::TogglePlay);
        } else if e.route == Route::Liked {
            let me = app.me().map(|m| m.id.clone()).unwrap_or_default();
            app.act(Action::Play(liked_play_request(app, &me, 0)));
        } else {
            app.act(Action::Play(PlayRequest::context(&e.uri)));
        }
    } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.act(Action::Nav(e.route.clone()));
    }
}

/// Liked Songs: play the collection context, falling back to explicit track URIs.
pub fn liked_play_request(app: &App, me_id: &str, start: usize) -> PlayRequest {
    let uris: Vec<String> = app
        .store
        .liked
        .as_ref()
        .map(|p| p.lock().items.iter().skip(start).take(200).filter_map(|i| i.track().map(|t| t.uri.clone())).collect())
        .unwrap_or_default();
    liked_request(me_id, uris)
}

/// The same from songs already at hand. Rows in the Liked Songs table use this: the page
/// holds the list while it draws, so asking for it again would wait forever.
pub fn liked_request(me_id: &str, uris: Vec<String>) -> PlayRequest {
    let first = uris.first().cloned();
    let mut req = PlayRequest { context_uri: Some(format!("spotify:user:{me_id}:collection")), ..Default::default() };
    if let Some(f) = &first {
        req.offset_uri = Some(f.clone());
    }
    req.fallback = Some(Box::new(PlayRequest::tracks(uris, 0)));
    req
}

/// A song shown as a card: its button plays and pauses, a click anywhere else always plays it.
fn song_click(app: &mut App, t: &Track, button: bool, open: bool, current: bool, play: impl FnOnce() -> PlayRequest) {
    if current && (button || (open && !app.player.shown_playing())) {
        app.act(Action::TogglePlay);
    } else if !current && (button || open) {
        if !app.free_mode() {
            app.player.clicked = Some(t.clone());
        }
        app.act(Action::Play(play()));
    }
}

/// A row of track cards (album art + title), playing the list from the clicked track.
fn track_cards(app: &mut App, ui: &mut Ui, tracks: &[Track], key: &str) {
    let n = shelf_count(ui, 168.0).min(tracks.len());
    let uris: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
    grid(ui, n, 168.0, |ui, i, w| {
        let t = &tracks[i];
        let current = app.player.current_uri() == t.uri;
        let playing = app.player.is_playing() && current;
        let out = card(app, ui, Id::unique((key, i, &t.uri)), t.image(300), &t.name, &t.artist_line(), false, w, playing);
        let again = out.response.double_clicked() || out.response.triple_clicked();
        song_click(app, t, out.play, out.open && !again, current, || PlayRequest::tracks(uris.clone(), i));
        let t2 = t.clone();
        out.response.context_menu(|ui| super::collection::track_menu(app, ui, &t2, None));
    });
}

// ---------------------------------------------------------------------------------------------
// Search

pub fn search(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    ui.add_space(6.0);
    if app.search_query.is_empty() {
        let recent = app.s.recent_searches.clone();
        if !recent.is_empty() {
            if section_title(ui, &pal, "Recent searches", Some("Clear")) {
                app.s.recent_searches.clear();
                app.dirty = true;
            }
            ui.horizontal_wrapped(|ui| {
                for q in &recent {
                    let r = chip(ui, &pal, q, false);
                    if r.clicked() {
                        app.search_live = q.clone();
                        app.search_query = q.clone();
                    }
                    r.context_menu(|ui| {
                        if menu_item(ui, icon::X, "Remove").clicked() {
                            app.s.recent_searches.retain(|x| x != q);
                            app.dirty = true;
                            ui.close();
                        }
                    });
                }
            });
        }
        // Genre tiles from the user's own top artists (Spotify retired its browse categories for apps).
        let genres: Vec<String> = app
            .store
            .top_artists
            .get(&TimeRange::Short)
            .and_then(|p| p.ready())
            .and_then(|r| r.as_ref().ok())
            .map(|p| {
                let mut g: Vec<String> = Vec::new();
                for a in &p.items {
                    for x in &a.genres {
                        if !g.contains(x) {
                            g.push(x.clone());
                        }
                    }
                }
                g.truncate(12);
                g
            })
            .unwrap_or_default();
        ensure_home(app, ui.ctx());
        if !genres.is_empty() {
            section_title(ui, &pal, "Your genres", None);
            grid(ui, genres.len(), 200.0, |ui, i, w| {
                let g = &genres[i];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 96.0), Sense::click());
                let hue = (i as f32 * 0.137 + 0.02) % 1.0;
                let c1: Color32 = egui::ecolor::Hsva::new(hue, 0.7, 0.62, 1.0).into();
                let c2: Color32 = egui::ecolor::Hsva::new((hue + 0.08) % 1.0, 0.8, 0.32, 1.0).into();
                let hover = anim(ui, resp.id.with("h"), resp.hovered());
                let r = rect.shrink(2.0 - hover * 2.0);
                theme::gradient_rounded(ui.ctx(), ui.painter(), r, 10, c1, c2, Vec2::new(1.0, 1.0));
                let title = title_case(g);
                ui.painter().text(r.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, title, theme::black(18.0), Color32::WHITE);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    let q = format!("genre:\"{g}\"");
                    app.search_live = q.clone();
                    app.search_query = q;
                }
            });
        } else if recent.is_empty() {
            empty_state(ui, &pal, icon::MAGNIFYING_GLASS, "Search Spotify", "Find songs, artists, albums, playlists and podcasts. You can also paste a Spotify link.");
        }
        return;
    }

    // Pasted Spotify link → open directly.
    if let Some((kind, id)) = parse_spotify_link(&app.search_query) {
        ui.add_space(20.0);
        let label = match kind.as_str() {
            "track" | "episode" => "Play this link",
            _ => "Open this link",
        };
        ui.label(RichText::new(format!("Spotify {kind} link")).font(theme::bold(20.0)).color(pal.text));
        ui.label(RichText::new("Tracking parameters like ?si= are removed before opening.").color(pal.text_dim));
        ui.add_space(12.0);
        if pill(ui, &pal, label, true).clicked() {
            match kind.as_str() {
                "album" => app.act(Action::Nav(Route::Album(id))),
                "artist" => app.act(Action::Nav(Route::Artist(id))),
                "playlist" => app.act(Action::Nav(Route::Playlist(id))),
                "show" => app.act(Action::Nav(Route::Show(id))),
                _ => app.act(Action::Play(PlayRequest::tracks(vec![format!("spotify:{kind}:{id}")], 0))),
            }
        }
        return;
    }

    ui.horizontal_wrapped(|ui| {
        for f in SearchFilter::ALL {
            if chip(ui, &pal, f.label(), app.search_filter == f).clicked() {
                app.search_filter = f;
            }
        }
    });
    ui.add_space(10.0);

    let key = format!("{}|{}", app.search_filter.types(), app.search_query);
    let state = app.store.search.get(&key).map(|p| p.ready().cloned());
    let results = match state {
        Some(Some(Ok(r))) => r,
        Some(Some(Err(e))) => {
            if error_state(ui, &pal, &e.to_string()) {
                app.store.search.remove(&key);
            }
            return;
        }
        _ => {
            skeleton_rows(ui, &pal, 6, 56.0);
            return;
        }
    };
    let tracks = results.tracks.as_ref().map(|p| p.items.clone()).unwrap_or_default();
    let artists: Vec<LibEntry> = results.artists.as_ref().map(|p| p.items.iter().map(artist_entry).collect()).unwrap_or_default();
    let albums: Vec<LibEntry> = results
        .albums
        .as_ref()
        .map(|p| {
            p.items
                .iter()
                .map(|a| LibEntry {
                    uri: a.uri.clone(),
                    route: Route::Album(a.id.clone()),
                    title: a.name.clone(),
                    subtitle: format!("{} • {}", a.year(), a.artists.first().map(|x| x.name.as_str()).unwrap_or("")),
                    image: pick_image(&a.images, 300).map(str::to_owned),
                    circle: false,
                    added: String::new(),
                    creator: String::new(),
                    owned: false,
                })
                .collect()
        })
        .unwrap_or_default();
    let playlists: Vec<LibEntry> = results
        .playlists
        .as_ref()
        .map(|p| {
            p.items
                .iter()
                .map(|pl| LibEntry {
                    uri: pl.uri.clone(),
                    route: Route::Playlist(pl.id.clone()),
                    title: pl.name.clone(),
                    subtitle: format!("By {}", pl.owner.name()),
                    image: pick_image(&pl.images, 300).map(str::to_owned),
                    circle: false,
                    added: String::new(),
                    creator: String::new(),
                    owned: false,
                })
                .collect()
        })
        .unwrap_or_default();
    let shows: Vec<LibEntry> = results
        .shows
        .as_ref()
        .map(|p| {
            p.items
                .iter()
                .map(|s| LibEntry {
                    uri: s.uri.clone(),
                    route: Route::Show(s.id.clone()),
                    title: s.name.clone(),
                    subtitle: if s.publisher.is_empty() { "Podcast".into() } else { s.publisher.clone() },
                    image: pick_image(&s.images, 300).map(str::to_owned),
                    circle: false,
                    added: String::new(),
                    creator: String::new(),
                    owned: false,
                })
                .collect()
        })
        .unwrap_or_default();
    let episodes = results.episodes.as_ref().map(|p| p.items.clone()).unwrap_or_default();

    let nothing = tracks.is_empty() && artists.is_empty() && albums.is_empty() && playlists.is_empty() && shows.is_empty() && episodes.is_empty();
    if nothing {
        empty_state(ui, &pal, icon::MAGNIFYING_GLASS, &format!("No results for “{}”", app.search_query), "Check the spelling, or try fewer or different keywords.");
        return;
    }
    // Record a search as "recent" once the user engages with results.
    let mut engaged = false;
    let uris: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
    match app.search_filter {
        SearchFilter::All => {
            let wide = ui.available_width() > 860.0;
            let top_w = if wide { 400.0 } else { ui.available_width() };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(top_w);
                    section_title(ui, &pal, "Top result", None);
                    engaged |= top_result(app, ui, &tracks, &artists, top_w);
                });
                if wide && !tracks.is_empty() {
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        section_title(ui, &pal, "Songs", None);
                        let rows: Vec<Row> = tracks.iter().take(4).enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
                        engaged |= track_table(app, ui, &rows, &ListCtx { uris: uris.clone(), compact: true, ..Default::default() });
                    });
                }
            });
            if !wide && !tracks.is_empty() {
                section_title(ui, &pal, "Songs", None);
                let rows: Vec<Row> = tracks.iter().take(5).enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
                engaged |= track_table(app, ui, &rows, &ListCtx { uris: uris.clone(), compact: true, ..Default::default() });
            }
            shelf(app, ui, "Artists", &artists, None);
            shelf(app, ui, "Albums", &albums, None);
            shelf(app, ui, "Playlists", &playlists, None);
            shelf(app, ui, "Podcasts", &shows, None);
        }
        SearchFilter::Songs => {
            let rows: Vec<Row> = tracks.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
            engaged |= track_table(app, ui, &rows, &ListCtx { uris, show_album: true, ..Default::default() });
        }
        SearchFilter::Podcasts => {
            shelf(app, ui, "Podcasts", &shows, None);
            if !episodes.is_empty() {
                section_title(ui, &pal, "Episodes", None);
                let rows: Vec<Row> = episodes.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
                let euris: Vec<String> = episodes.iter().map(|t| t.uri.clone()).collect();
                engaged |= track_table(app, ui, &rows, &ListCtx { uris: euris, ..Default::default() });
            }
        }
        f => {
            let list = match f {
                SearchFilter::Artists => &artists,
                SearchFilter::Albums => &albums,
                _ => &playlists,
            };
            grid(ui, list.len(), 168.0, |ui, i, w| card_entry(app, ui, &list[i], w));
        }
    }
    if engaged || ui.input(|i| i.pointer.any_click()) && ui.rect_contains_pointer(ui.max_rect()) {
        let q = app.search_query.clone();
        if app.s.recent_searches.first() != Some(&q) {
            app.s.push_recent_search(&q);
            app.dirty = true;
        }
    }
    app.page_tint = Some(pal.surface_hover);
}

fn top_result(app: &mut App, ui: &mut Ui, tracks: &[Track], artists: &[LibEntry], w: f32) -> bool {
    let pal = app.pal;
    let q = app.search_query.to_lowercase();
    let artist_first = artists.first().filter(|a| a.title.to_lowercase() == q || tracks.is_empty());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 200.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), ui.rect_contains_pointer(rect));
    ui.painter().rect_filled(rect, 10, theme::lerp_color(pal.surface, pal.surface_hover, hover));
    let art = Rect::from_min_size(rect.min + Vec2::new(20.0, 20.0), Vec2::splat(96.0));
    let (title, sub, uri, route, play): (String, String, String, Option<Route>, PlayRequest);
    if let Some(a) = artist_first {
        paint_art(app, ui, art, a.image.as_deref(), 48, icon::USER);
        title = a.title.clone();
        sub = "Artist".into();
        uri = a.uri.clone();
        route = Some(a.route.clone());
        play = PlayRequest::context(&a.uri);
    } else if let Some(t) = tracks.first() {
        paint_art(app, ui, art, t.image(300), app.s.art_corners.radius(96.0), icon::MUSIC_NOTES);
        title = t.name.clone();
        sub = format!("Song • {}", t.artist_line());
        uri = t.uri.clone();
        route = None;
        play = PlayRequest::tracks(vec![t.uri.clone()], 0);
    } else {
        return false;
    }
    let p = ui.painter();
    let g = truncate_galley(ui, &title, theme::black(28.0), pal.text, w - 40.0, &p.layout_no_wrap(title.clone(), theme::black(28.0), pal.text));
    p.galley(Pos2::new(rect.left() + 20.0, art.bottom() + 16.0), g, pal.text);
    p.text(Pos2::new(rect.left() + 20.0, art.bottom() + 58.0), Align2::LEFT_TOP, &sub, theme::medium(13.5), pal.text_dim);
    let playing = app.player.is_playing() && (app.player.current_uri() == uri || app.player.context_uri() == uri);
    let prect = Rect::from_center_size(rect.right_bottom() - Vec2::new(44.0, 44.0), Vec2::splat(50.0));
    let presp = ui.interact(prect, resp.id.with("play"), Sense::click());
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(prect));
    c.set_opacity(hover.max(if playing { 1.0 } else { 0.0 }));
    paint_play_button(&c, &pal, prect, &presp, playing, false);
    if let (None, Some(t)) = (&route, tracks.first()) {
        let open = resp.clicked() && !resp.double_clicked() && !resp.triple_clicked();
        song_click(app, t, presp.clicked(), open, app.player.current_uri() == uri, || play);
        resp.on_hover_cursor(CursorIcon::PointingHand);
        return presp.clicked() || open;
    }
    if presp.clicked() {
        app.act(if playing { Action::TogglePlay } else { Action::Play(play) });
        return true;
    }
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        if let Some(r) = route {
            app.act(Action::Nav(r));
        }
        return true;
    }
    false
}

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------------------------
// Your Library

/// Sort order and grid/list view for Your Library.
fn library_controls(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let grid_on = app.s.library_view == LibraryView::Grid;
    if icon_button(ui, &pal, icon::LIST_BULLETS, 18.0, !grid_on, "List view").clicked() {
        app.s.library_view = LibraryView::List;
        app.dirty = true;
    }
    if icon_button(ui, &pal, icon::SQUARES_FOUR, 18.0, grid_on, "Grid view").clicked() {
        app.s.library_view = LibraryView::Grid;
        app.dirty = true;
    }
    let before = app.s.library_sort;
    egui::ComboBox::from_id_salt("lib_sort")
        .selected_text(RichText::new(format!("{}  {}", icon::SORT_ASCENDING, app.s.library_sort.name())).color(pal.text_dim))
        .width(170.0)
        .show_ui(ui, |ui| {
            for s in LibrarySort::ALL {
                ui.selectable_value(&mut app.s.library_sort, s, s.name());
            }
        });
    if before != app.s.library_sort {
        app.dirty = true;
    }
}

pub fn library(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let phone = app.phone;
    ui.add_space(6.0);
    let mut buttons = |ui: &mut Ui| {
        if pill(ui, &pal, &format!("{}  New playlist", icon::PLUS), false).clicked() {
            app.act(Action::NewPlaylistWith(Vec::new()));
        }
        if pill(ui, &pal, &format!("{}  Import", icon::DOWNLOAD_SIMPLE), false).on_hover_text("Bring a playlist from another app into Spotify").clicked() {
            app.act(Action::OpenModal(Modal::import));
        }
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Your Library").font(theme::black(32.0)).color(pal.text));
        if !phone {
            ui.with_layout(Layout::right_to_left(Align::Center), &mut buttons);
        }
    });
    // A phone: the buttons go under the title.
    if phone {
        ui.add_space(8.0);
        ui.horizontal(&mut buttons);
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        for (tab, label) in [(LibTab::Playlists, "Playlists"), (LibTab::Albums, "Albums"), (LibTab::Artists, "Artists"), (LibTab::Podcasts, "Podcasts")] {
            if chip(ui, &pal, label, app.library_tab == tab).clicked() {
                app.library_tab = tab;
            }
        }
    });
    ui.add_space(8.0);
    if app.phone {
        // A phone: the search gets the full width, sorting and view go under it.
        // (The field adds 12 px of padding on each side.)
        search_field(ui, &pal, &mut app.library_filter, "Search in Your Library", ui.available_width() - 24.0, Id::unique("lib_filter"));
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| library_controls(app, ui));
    } else {
        ui.horizontal(|ui| {
            search_field(ui, &pal, &mut app.library_filter, "Search in Your Library", 240.0, Id::unique("lib_filter"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| library_controls(app, ui));
        });
    }
    ui.add_space(10.0);

    let (mut entries, loading, error) = library_entries(app, app.library_tab);
    sort_entries(app, &mut entries, app.s.library_sort);
    let f = app.library_filter.to_lowercase();
    if !f.is_empty() {
        entries.retain(|e| e.title.to_lowercase().contains(&f) || e.subtitle.to_lowercase().contains(&f));
    }
    if app.library_tab == LibTab::Playlists && (f.is_empty() || "liked songs".contains(&f)) {
        let me_id = app.me().map(|m| m.id.clone()).unwrap_or_default();
        let total = app.store.liked.as_ref().and_then(|p| p.lock().total).unwrap_or(0);
        entries.insert(
            0,
            LibEntry {
                uri: format!("spotify:user:{me_id}:collection"),
                route: Route::Liked,
                title: "Liked Songs".into(),
                subtitle: songs(total),
                image: None,
                circle: false,
                added: String::new(),
                creator: String::new(),
                owned: false,
            },
        );
    }
    if let Some(e) = error {
        if error_state(ui, &pal, &e) {
            app.act(Action::Refresh);
        }
        return;
    }
    if entries.is_empty() && !loading {
        let (title, body) = if !f.is_empty() {
            ("No matches", "Try a different name.")
        } else {
            match app.library_tab {
                LibTab::Albums => ("Save albums you love", "Albums you save on Spotify appear here."),
                LibTab::Artists => ("Follow your first artist", "Artists you follow appear here."),
                LibTab::Podcasts => ("Find podcasts to follow", "Shows you follow appear here."),
                LibTab::Playlists => ("Create your first playlist", "It's easy — click “New playlist”."),
            }
        };
        empty_state(ui, &pal, icon::BOOKS, title, body);
        return;
    }
    match app.s.library_view {
        LibraryView::Grid => grid(ui, entries.len(), 172.0, |ui, i, w| {
            if entries[i].route == Route::Liked {
                liked_card(app, ui, &entries[i], w);
            } else {
                card_entry(app, ui, &entries[i], w);
            }
        }),
        LibraryView::List => {
            for e in &entries {
                list_row(app, ui, e);
            }
        }
    }
    if loading {
        skeleton_rows(ui, &pal, 3, 56.0);
    }
}

fn liked_card(app: &mut App, ui: &mut Ui, e: &LibEntry, w: f32) {
    let pal = app.pal;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, w + 46.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().rect_filled(rect, 10, with_alpha(pal.surface, hover));
    let art = Rect::from_min_size(rect.min + Vec2::splat(10.0), Vec2::splat(w - 20.0));
    liked_art(ui.painter(), &pal, art, app.s.art_corners.radius(w));
    ui.painter().text(Pos2::new(rect.left() + 10.0, art.bottom() + 8.0), Align2::LEFT_TOP, "Liked Songs", theme::semibold(14.0), pal.text);
    ui.painter().text(Pos2::new(rect.left() + 10.0, art.bottom() + 28.0), Align2::LEFT_TOP, &e.subtitle, theme::regular(12.5), pal.text_dim);
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.act(Action::Nav(Route::Liked));
    }
}

fn list_row(app: &mut App, ui: &mut Ui, e: &LibEntry) {
    let pal = app.pal;
    let h = 64.0 * app.s.density.factor();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().rect_filled(rect, 8, with_alpha(pal.surface_hover, hover));
    let art = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::splat(h - 16.0));
    if e.route == Route::Liked {
        liked_art(ui.painter(), &pal, art, 6);
    } else {
        paint_art(app, ui, art, e.image.as_deref(), if e.circle { ((h - 16.0) / 2.0) as u8 } else { 6 }, icon::MUSIC_NOTES);
    }
    let playing = app.player.context_uri() == e.uri;
    let p = ui.painter();
    p.text(Pos2::new(art.right() + 14.0, rect.center().y - 10.0), Align2::LEFT_CENTER, &e.title, theme::semibold(15.0), if playing { pal.accent_mid() } else { pal.text });
    p.text(Pos2::new(art.right() + 14.0, rect.center().y + 11.0), Align2::LEFT_CENTER, &e.subtitle, theme::regular(13.0), pal.text_dim);
    if !e.added.is_empty() {
        p.text(rect.right_center() - Vec2::new(16.0, 0.0), Align2::RIGHT_CENTER, relative_date(&e.added), theme::regular(12.5), pal.text_faint);
    }
    if resp.clicked() {
        app.act(Action::Nav(e.route.clone()));
    }
    if resp.double_clicked() {
        app.act(Action::Play(PlayRequest::context(&e.uri)));
    }
    let pinned = app.s.pinned.contains(&e.uri);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .context_menu(|ui| super::shell::entry_menu(app, ui, &e.uri, &e.title, e.owned, &e.route, pinned));
}

// ---------------------------------------------------------------------------------------------
// Your Top

pub fn top(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let range = app.top_range;
    if let Some(sp) = app.sp.clone() {
        app.store.top_artists.entry(range).or_insert_with(|| {
            let s = sp.clone();
            spawn(ui.ctx(), move || s.top_artists(range))
        });
        app.store.top_tracks.entry(range).or_insert_with(|| {
            let s = sp.clone();
            spawn(ui.ctx(), move || s.top_tracks(range))
        });
    }
    app.page_tint = Some(pal.accent2);
    ui.add_space(6.0);
    ui.label(RichText::new("YOUR TOP").font(theme::bold(12.0)).color(pal.text_dim));
    ui.label(RichText::new("What you've been playing").font(theme::black(32.0)).color(pal.text));
    ui.label(RichText::new("Calculated by Spotify from your listening history.").color(pal.text_dim));
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        for r in [TimeRange::Short, TimeRange::Medium, TimeRange::Long] {
            if chip(ui, &pal, r.label(), app.top_range == r).clicked() {
                app.top_range = r;
            }
        }
    });

    section_title(ui, &pal, "Top artists", None);
    match app.store.top_artists.get(&range).map(|p| p.ready().cloned()) {
        Some(Some(Ok(page))) if !page.items.is_empty() => {
            let items: Vec<LibEntry> = page.items.iter().take(12).map(artist_entry).collect();
            grid(ui, items.len(), 160.0, |ui, i, w| {
                let start = ui.cursor().min;
                card_entry(app, ui, &items[i], w);
                let p = ui.painter();
                let badge = Rect::from_min_size(start + Vec2::new(14.0, 14.0), Vec2::new(30.0, 22.0));
                p.rect_filled(badge, 11, with_alpha(Color32::BLACK, 0.6));
                p.text(badge.center(), Align2::CENTER_CENTER, format!("{}", i + 1), theme::bold(12.0), Color32::WHITE);
            });
        }
        Some(Some(Ok(_))) => empty_state(ui, &pal, icon::CHART_BAR, "Not enough listening yet", "Keep listening — Spotify needs a little history to rank your favourites."),
        Some(Some(Err(e))) => {
            if error_state(ui, &pal, &e.to_string()) {
                app.store.top_artists.remove(&range);
            }
        }
        _ => skeleton_rows(ui, &pal, 2, 56.0),
    }

    match app.store.top_tracks.get(&range).map(|p| p.ready().cloned()) {
        Some(Some(Ok(page))) if !page.items.is_empty() => {
            let uris: Vec<String> = page.items.iter().map(|t| t.uri.clone()).collect();
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Top tracks").font(theme::bold(22.0)).color(pal.text));
                ui.add_space(10.0);
                if play_button(ui, &pal, 40.0, false, false).on_hover_text("Play your top tracks").clicked() {
                    app.act(Action::Play(PlayRequest::tracks(uris.clone(), 0)));
                }
            });
            ui.add_space(6.0);
            let rows: Vec<Row> = page.items.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
            track_table(app, ui, &rows, &ListCtx { uris, show_album: true, ..Default::default() });
        }
        Some(Some(Err(e)))
            if error_state(ui, &pal, &e.to_string()) => {
                app.store.top_tracks.remove(&range);
            }
        _ => {}
    }
}
