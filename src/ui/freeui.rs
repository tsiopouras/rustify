//! Free mode screens: local library, Audius search (full songs), local playlists.

use super::collection::{track_table, ListCtx, Row};
use super::widgets::*;
use crate::api::{PlayRequest, Track};
use crate::app::*;
use crate::data::spawn;
use crate::free::{self, FreeTrack};
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align, Color32, Id, Layout, RichText, Ui, Vec2};
use egui_phosphor::regular as icon;

/// Where Free mode's songs come from right now, for labels: "Audius and YouTube", "YouTube", …
fn sources() -> &'static str {
    match (free::audius_on(), crate::ytdlp::ready()) {
        (true, true) => "Audius and YouTube",
        (false, true) => "YouTube",
        (true, false) => "Audius",
        (false, false) => "your own files",
    }
}

fn tracks(list: &[FreeTrack]) -> Vec<Track> {
    list.iter().map(FreeTrack::to_track).collect()
}

fn mode_banner(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    egui::Frame::new().fill(pal.surface).corner_radius(12).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(icon::SPARKLE).size(18.0).color(pal.accent_mid()));
            ui.label(RichText::new("Free mode").font(theme::bold(14.0)).color(pal.text));
            ui.label(RichText::new(format!("Full-length songs from {} · playlists saved on this {}.", sources(), if app.phone { "phone" } else { "computer" })).color(pal.text_dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if link_label(ui, &pal, "Use Spotify instead", theme::semibold(12.5), pal.accent_mid()).clicked() {
                    app.act(Action::Nav(Route::Settings));
                }
            });
        });
    });
}

pub fn home(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(app.tint);
    ui.add_space(8.0);
    ui.label(RichText::new("Welcome to Rustify").font(theme::black(32.0)).color(pal.text));
    ui.add_space(10.0);
    mode_banner(app, ui);
    ui.add_space(12.0);
    super::stats::rewind_banner(app, ui, false);
    ui.horizontal_wrapped(|ui| {
        if pill(ui, &pal, &format!("{}  Import a playlist", icon::DOWNLOAD_SIMPLE), true).clicked() {
            app.act(Action::OpenModal(Modal::import));
        }
        if pill(ui, &pal, &format!("{}  New playlist", icon::PLUS), false).clicked() {
            app.act(Action::NewPlaylistWith(Vec::new()));
        }
        if pill(ui, &pal, &format!("{}  Search", icon::MAGNIFYING_GLASS), false).clicked() {
            app.act(Action::Nav(Route::Search));
        }
    });

    if !app.free_lib.playlists.is_empty() || !app.free_lib.liked.is_empty() {
        section_title(ui, &pal, "Your playlists", None);
        library_grid(app, ui, true);
    }

    // Trending full-length songs on Audius (when Audius is on).
    if free::audius_on() && !app.s.market.has(crate::market::Ext::QuietHome) {
        if app.free_trending.is_none() {
            let shield = app.shield.clone();
            app.free_trending = Some(spawn(ui.ctx(), move || free::audius_trending(&shield)));
        }
        section_title(ui, &pal, "Trending on Audius — full songs", None);
        match app.free_trending.as_ref().map(|p| p.ready().cloned()) {
            Some(Some(Ok(list))) => {
                app.register_free(&list);
                let list: Vec<FreeTrack> = list.into_iter().take(30).collect();
                let ts = tracks(&list);
                let rows: Vec<Row> = ts.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
                let uris = ts.iter().map(|t| t.uri.clone()).collect();
                track_table(app, ui, &rows, &ListCtx { uris, show_album: false, ..Default::default() });
            }
            Some(Some(Err(e))) => {
                if error_state(ui, &pal, &e) {
                    app.free_trending = None;
                }
            }
            _ => skeleton_rows(ui, &pal, 5, 56.0),
        }
    }
}

/// Liked Songs + local playlists as cards.
fn library_grid(app: &mut App, ui: &mut Ui, include_liked: bool) {
    let mut items: Vec<(String, Route, String, String, Option<String>)> = Vec::new();
    if include_liked {
        items.push(("local:liked".into(), Route::Liked, "Liked Songs".into(), songs(app.free_lib.liked.len()), None));
    }
    for p in &app.free_lib.playlists {
        items.push((p.uri(), Route::Playlist(format!("local:{}", p.id)), p.name.clone(), songs(p.tracks.len()), p.image()));
    }
    grid(ui, items.len(), 168.0, |ui, i, w| {
        let (uri, route, title, sub, img) = &items[i];
        let playing = app.player.is_playing() && app.player.context_uri() == uri;
        let out = card(app, ui, Id::unique(("free_card", uri)), img.as_deref(), title, sub, false, w, playing);
        if out.open {
            app.act(Action::Nav(route.clone()));
        }
        if out.play {
            app.act(if playing { Action::TogglePlay } else { Action::Play(PlayRequest::context(uri)) });
        }
    });
}

pub fn search(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    app.page_tint = Some(pal.surface_hover);
    ui.add_space(6.0);
    if app.search_query.is_empty() {
        empty_state(ui, &pal, icon::MAGNIFYING_GLASS, "Search free music", &format!("Full-length songs from {}.", sources()));
        return;
    }
    let Some(res) = app.free_results.get(&app.search_query).and_then(|p| p.ready()).cloned() else {
        skeleton_rows(ui, &pal, 6, 56.0);
        return;
    };
    let list = match res {
        Ok(l) => l,
        Err(e) => {
            if error_state(ui, &pal, &e) {
                app.free_results.remove(&app.search_query);
            }
            return;
        }
    };
    // (With only YouTube on, the error itself is shown.)
    if crate::pclink::unreachable() {
        ui.add(egui::Label::new(RichText::new(format!("{}  {} Showing Audius only.", icon::WARNING, crate::pclink::NOT_FOUND)).size(13.0).color(pal.text_dim)).wrap());
        ui.add_space(4.0);
        if pill(ui, &pal, "Try again", false).clicked() {
            crate::pclink::retry();
            app.free_results.remove(&app.search_query);
        }
        ui.add_space(10.0);
    }
    if list.is_empty() {
        empty_state(ui, &pal, icon::MAGNIFYING_GLASS, &format!("No results for “{}”", app.search_query), &format!("Try different words — Free mode searches {}.", sources()));
        return;
    }
    app.register_free(&list);
    section_title(ui, &pal, &format!("Full songs · {}", sources()), None);
    let ts = tracks(&list);
    let rows: Vec<Row> = ts.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
    let uris = ts.iter().map(|t| t.uri.clone()).collect();
    track_table(app, ui, &rows, &ListCtx { uris, show_album: true, ..Default::default() });
}

pub fn library(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let phone = app.phone;
    ui.add_space(6.0);
    let mut buttons = |ui: &mut Ui| {
        if pill(ui, &pal, &format!("{}  New playlist", icon::PLUS), false).clicked() {
            app.act(Action::NewPlaylistWith(Vec::new()));
        }
        if pill(ui, &pal, &format!("{}  Import", icon::DOWNLOAD_SIMPLE), true).clicked() {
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
    library_grid(app, ui, true);
    if app.free_lib.playlists.is_empty() {
        empty_state(ui, &pal, icon::PLAYLIST, "No playlists yet", "Import one from Spotify, Deezer, Apple Music, YouTube… or create your own.");
    }
}

/// Liked Songs (`id == None`) or a local playlist.
pub fn collection(app: &mut App, ui: &mut Ui, id: Option<&str>) {
    let pal = app.pal;
    let (name, desc, list, uri) = match id {
        None => ("Liked Songs".to_string(), String::new(), app.free_lib.liked.clone(), "local:liked".to_string()),
        Some("files") => ("Your files".to_string(), app.s.music_folders.join(" · "), app.local_files.clone(), "local:playlist:files".to_string()),
        Some(id) => match app.free_lib.playlist(id) {
            Some(p) => (p.name.clone(), p.description.clone(), p.tracks.clone(), p.uri()),
            None => {
                empty_state(ui, &pal, icon::PLAYLIST, "Playlist not found", "It may have been deleted.");
                return;
            }
        },
    };
    app.register_free(&list);
    let art = list.iter().find_map(|t| t.cover(true));
    if let Some(u) = &art {
        if let Some(c) = app.color_for(ui.ctx(), u) {
            app.page_tint = Some(c);
        }
    }
    ui.add_space(12.0);
    // A phone: the cover centred on top, the title under it (like Spotify playlists).
    let phone = app.phone;
    let size = if phone { (ui.available_width() * 0.62).min(240.0) } else { 200.0 };
    let layout = if phone { Layout::top_down(Align::Center) } else { Layout::left_to_right(Align::Min) };
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), size), layout, |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        ui.painter().rect_filled(rect.translate(Vec2::new(0.0, 10.0)).shrink(6.0), 12, Color32::from_black_alpha(110));
        if id.is_none() {
            super::shell::liked_art(ui.painter(), &pal, rect, 10);
        } else {
            paint_art(app, ui, rect, list.iter().find_map(|t| t.cover(false)).as_deref(), 10, icon::PLAYLIST);
        }
        ui.add_space(if phone { 16.0 } else { 22.0 });
        ui.vertical(|ui| {
            if !phone {
                ui.add_space(50.0);
            }
            ui.label(RichText::new(if phone { "Playlist · on this phone" } else { "Playlist · on this computer" }).font(theme::semibold(13.0)).color(pal.text));
            ui.add(egui::Label::new(RichText::new(&name).font(theme::black(match (phone, name.chars().count() > 22) { (true, true) => 24.0, (true, false) => 32.0, (false, true) => 40.0, (false, false) => 56.0 })).color(pal.text)).wrap());
            if !desc.is_empty() {
                ui.label(RichText::new(&desc).color(pal.text_dim));
            }
            ui.label(RichText::new(songs(list.len())).color(pal.text_dim));
        });
    });
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let here = app.player.context_uri() == uri;
        if play_button(ui, &pal, 56.0, here && app.player.shown_playing(), false).clicked() {
            app.act(if here { Action::TogglePlay } else { Action::Play(PlayRequest::context(&uri)) });
        }
        if icon_button(ui, &pal, icon::SHUFFLE, 24.0, false, "Shuffle play").clicked() {
            app.act(Action::Play(PlayRequest { shuffle: Some(true), ..PlayRequest::context(&uri) }));
        }
        // Streamed songs can be saved for offline listening.
        let streamed: Vec<crate::free::FreeTrack> = list.iter().filter(|t| t.source != crate::free::Source::Local).cloned().collect();
        if !streamed.is_empty() {
            // Checking files touches the disk: refresh every couple of seconds, not every frame.
            let saved_id = Id::unique(("offline_saved", uri.clone()));
            let now = ui.input(|i| i.time);
            let saved = match ui.ctx().data(|d| d.get_temp::<(f64, usize)>(saved_id)) {
                Some((at, n)) if now - at < 2.0 => n,
                _ => {
                    let n = streamed.iter().filter(|t| crate::free::is_offline(t)).count();
                    ui.ctx().data_mut(|d| d.insert_temp(saved_id, (now, n)));
                    n
                }
            };
            let label = match &app.offline_job {
                Some((d, total, _)) => format!("{}  Saving {}/{}…", icon::CLOUD_ARROW_DOWN, d.load(std::sync::atomic::Ordering::Relaxed), total),
                None if saved == streamed.len() => format!("{}  Saved for offline", icon::CHECK_CIRCLE),
                None => format!("{}  Save for offline", icon::CLOUD_ARROW_DOWN),
            };
            if app.offline_job.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            if pill(ui, &pal, &label, false).clicked() && app.offline_job.is_none() && saved < streamed.len() {
                let ctx = ui.ctx().clone();
                app.save_offline(&ctx, streamed);
            }
        }
        if let Some(id) = id.filter(|i| *i != "files") {
            let more = icon_button(ui, &pal, icon::DOTS_THREE, 24.0, false, "More options");
            let (id, name2) = (id.to_string(), name.clone());
            egui::Popup::menu(&more).show(|ui| {
                if menu_item(ui, icon::PENCIL_SIMPLE, "Edit details").clicked() {
                    app.act(Action::EditPlaylist(id.clone()));
                    ui.close();
                }
                if menu_item(ui, icon::TRASH, "Delete playlist").clicked() {
                    app.act(Action::ConfirmRemove(format!("local:playlist:{id}"), name2.clone()));
                    ui.close();
                }
            });
        }
        if !phone {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                search_field(ui, &pal, &mut app.collection_filter, "Search in list", 200.0, Id::unique("free_coll_filter"));
            });
        }
    });
    if phone {
        ui.add_space(8.0);
        search_field(ui, &pal, &mut app.collection_filter, "Search in list", ui.available_width() - 26.0, Id::unique("free_coll_filter"));
    }
    ui.add_space(12.0);
    if list.is_empty() {
        empty_state(ui, &pal, icon::MUSIC_NOTES, "Nothing here yet", "Search for songs and use “Add to playlist”, or like them with the heart.");
        return;
    }
    let f = app.collection_filter.to_lowercase();
    let list: Vec<FreeTrack> = list.into_iter().filter(|t| !t.preview).collect();
    let ts = tracks(&list);
    let rows: Vec<Row> = ts
        .iter()
        .enumerate()
        .filter(|(_, t)| f.is_empty() || t.name.to_lowercase().contains(&f) || t.artist_line().to_lowercase().contains(&f))
        .map(|(i, t)| Row { track: t, added: None, index: i })
        .collect();
    let lctx = ListCtx {
        context_uri: Some(uri.clone()),
        playlist: id.map(|id| (id.to_string(), String::new(), name.clone())),
        show_album: true,
        ..Default::default()
    };
    track_table(app, ui, &rows, &lctx);
    let _ = with_alpha;
}

/// Free mode's artist page: your saved songs by them, then their songs found on YouTube / Audius.
pub fn artist(app: &mut App, ui: &mut Ui, name: &str) {
    let pal = app.pal;
    let key = format!("artist:{name}");
    if !app.free_results.contains_key(&key) {
        let shield = app.shield.clone();
        let q = name.to_string();
        app.free_results.insert(key.clone(), spawn(ui.ctx(), move || free::search(&shield, &q)));
    }
    let same = |t: &FreeTrack| free::normalize(&t.artist) == free::normalize(name);
    // Yours first: liked songs, playlists and files, each song once.
    let mut mine: Vec<FreeTrack> = Vec::new();
    for t in app.free_lib.liked.iter().chain(app.free_lib.playlists.iter().flat_map(|p| p.tracks.iter())).chain(app.local_files.iter()) {
        if same(t) && !t.preview && !mine.iter().any(|m| m.uri() == t.uri()) {
            mine.push(t.clone());
        }
    }
    let found: Option<Result<Vec<FreeTrack>, String>> = app.free_results.get(&key).and_then(|p| p.ready()).cloned();
    let more: Vec<FreeTrack> = match &found {
        Some(Ok(list)) => {
            // Their songs, best matches first; other artists' songs that mention them go last.
            let (mut theirs, rest): (Vec<FreeTrack>, Vec<FreeTrack>) = list.iter().filter(|t| !mine.iter().any(|m| m.uri() == t.uri())).cloned().partition(|t| same(t));
            theirs.extend(rest);
            theirs
        }
        _ => Vec::new(),
    };
    let all: Vec<FreeTrack> = mine.iter().chain(more.iter()).cloned().collect();
    app.register_free(&all);
    let art = all.iter().find_map(|t| t.cover(false));
    if let Some(u) = all.iter().find_map(|t| t.cover(true))
        && let Some(c) = app.color_for(ui.ctx(), &u) {
            app.page_tint = Some(c);
        }

    // Header: a round picture (their first cover), name, and play.
    ui.add_space(12.0);
    let phone = ui.available_width() < 560.0;
    let size = if phone { 120.0 } else { 180.0 };
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), size), Layout::left_to_right(Align::Center), |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        ui.painter().circle_filled(rect.center() + Vec2::new(0.0, 8.0), size / 2.0 - 4.0, Color32::from_black_alpha(100));
        paint_art(app, ui, rect, art.as_deref(), (size / 2.0) as u8, icon::USER);
        ui.add_space(22.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("Artist").font(theme::semibold(13.0)).color(pal.text));
            let fs = if name.chars().count() > 22 { 34.0 } else if phone { 36.0 } else { 56.0 };
            ui.add(egui::Label::new(RichText::new(name).font(theme::black(fs)).color(pal.text)).wrap());
            ui.label(RichText::new(format!("{} saved · more from {}", songs(mine.len()), sources())).color(pal.text_dim));
        });
    });
    ui.add_space(16.0);
    let uris: Vec<String> = all.iter().map(FreeTrack::uri).collect();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let here = !uris.is_empty() && uris.iter().any(|u| u == app.player.current_uri()) && app.player.context_uri().is_empty();
        if play_button(ui, &pal, 56.0, here && app.player.shown_playing(), false).clicked() && !uris.is_empty() {
            app.act(if here { Action::TogglePlay } else { Action::Play(PlayRequest { uris: uris.clone(), ..Default::default() }) });
        }
        if icon_button(ui, &pal, icon::SHUFFLE, 24.0, false, "Shuffle play").clicked() && !uris.is_empty() {
            app.act(Action::Play(PlayRequest { uris: uris.clone(), shuffle: Some(true), ..Default::default() }));
        }
    });
    ui.add_space(12.0);
    let table = |app: &mut App, ui: &mut Ui, list: &[FreeTrack]| {
        let ts = tracks(list);
        let rows: Vec<Row> = ts.iter().enumerate().map(|(i, t)| Row { track: t, added: None, index: i }).collect();
        track_table(app, ui, &rows, &ListCtx { uris: ts.iter().map(|t| t.uri.clone()).collect(), show_album: true, ..Default::default() });
    };
    if !mine.is_empty() {
        section_title(ui, &pal, "In your library", None);
        table(app, ui, &mine);
        ui.add_space(12.0);
    }
    section_title(ui, &pal, "Songs", None);
    match found {
        None => skeleton_rows(ui, &pal, 6, 56.0),
        Some(Err(e)) => {
            if error_state(ui, &pal, &e) {
                app.free_results.remove(&key);
            }
        }
        Some(Ok(_)) if more.is_empty() => {
            ui.label(RichText::new("Nothing more found for this artist.").color(pal.text_faint));
        }
        Some(Ok(_)) => table(app, ui, &more),
    }
}
