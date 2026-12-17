//! Dialogs: playlists, confirmations, devices, sleep timer, command palette, shortcuts.

use super::nowplaying::device_list;
use super::widgets::*;
use crate::api::*;
use crate::app::*;
use crate::data::{spawn, Pager};
use crate::player::SleepTimer;
use crate::theme::{self, with_alpha};
use eframe::egui::{self, Align, Color32, CursorIcon, Frame, Id, Key, Layout, Margin, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;
use std::time::{Duration, Instant};

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut modal) = app.modal.take() else { return };
    let pal = app.pal;
    let mut keep = true;
    let resp = egui::Modal::new(Id::unique("modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(Frame::new().fill(pal.elevated).corner_radius(14).inner_margin(Margin::same(24)).stroke(egui::Stroke::new(1.0, pal.border)))
        .show(ctx, |ui| {
            ui.set_width(match modal {
                Modal::Palette { .. } => 560.0,
                Modal::Shortcuts => 520.0,
                _ => 440.0,
            });
            keep = body(app, ui, &mut modal);
        });
    if resp.should_close() && !matches!(modal, Modal::CreatePlaylist { busy: Some(_), .. } | Modal::EditPlaylist { busy: Some(_), .. } | Modal::ConfirmRemove { busy: Some(_), .. }) {
        keep = false;
    }
    if keep && app.modal.is_none() {
        app.modal = Some(modal);
    }
}

fn title(ui: &mut Ui, pal: &theme::Palette, t: &str) {
    ui.label(RichText::new(t).font(theme::bold(22.0)).color(pal.text));
    ui.add_space(12.0);
}

fn buttons(ui: &mut Ui, pal: &theme::Palette, primary: &str, enabled: bool, busy: bool) -> (bool, bool) {
    let mut out = (false, false);
    ui.add_space(16.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if busy {
            ui.spinner();
            ui.label(RichText::new("Saving to Spotify…").color(pal.text_dim));
            return;
        }
        ui.add_enabled_ui(enabled, |ui| out.0 = pill(ui, pal, primary, true).clicked());
        ui.add_space(8.0);
        out.1 = pill(ui, pal, "Cancel", false).clicked();
    });
    out
}

/// Returns false to close.
fn body(app: &mut App, ui: &mut Ui, modal: &mut Modal) -> bool {
    let pal = app.pal;
    let Some(sp) = app.sp.clone() else { return false };
    match modal {
        Modal::CreatePlaylist { name, description, public, add, busy } => {
            title(ui, &pal, if add.is_empty() { "Create playlist" } else { "New playlist" });
            let r = text_field(ui, &pal, name, "My playlist", false);
            if busy.is_none() && name.is_empty() {
                r.request_focus();
            }
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Add an optional description", true);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                switch(ui, &pal, public);
                ui.label(RichText::new(if *public { "Public — appears on your profile" } else { "Private — only you can see it" }).color(pal.text_dim));
            });
            if !add.is_empty() {
                ui.label(RichText::new(format!("{} song{} will be added.", add.len(), if add.len() == 1 { "" } else { "s" })).color(pal.text_faint));
            }
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(pl) => {
                            let id = pl.id.clone();
                            app.store.playlists = Some(Pager::start(&sp, ui.ctx(), "/me/playlists?limit=50".into(), None));
                            app.toast(format!("Created “{}”", pl.name), ToastKind::Success);
                            app.act(Action::Nav(Route::Playlist(id)));
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't create the playlist. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let submit = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let (ok, cancel) = buttons(ui, &pal, "Create", !name.trim().is_empty(), busy.is_some());
            if cancel {
                return false;
            }
            if (ok || submit) && !name.trim().is_empty() && busy.is_none() {
                let (n, d, p, uris, s) = (name.trim().to_string(), description.clone(), *public, add.clone(), sp.clone());
                *busy = Some(spawn(ui.ctx(), move || {
                    let pl = s.create_playlist(&n, &d, p)?;
                    if !uris.is_empty() {
                        s.add_to_playlist(&pl.id, &uris)?;
                    }
                    Ok(pl)
                }));
            }
            true
        }
        Modal::EditPlaylist { id, name, description, public, busy } => {
            title(ui, &pal, "Edit details");
            text_field(ui, &pal, name, "Name", false);
            ui.add_space(8.0);
            text_field(ui, &pal, description, "Description", true);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                switch(ui, &pal, public);
                ui.label(RichText::new(if *public { "Public" } else { "Private" }).color(pal.text_dim));
            });
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(()) => {
                            app.store.playlist.remove(id.as_str());
                            app.store.playlists = Some(Pager::start(&sp, ui.ctx(), "/me/playlists?limit=50".into(), None));
                            app.toast("Playlist updated", ToastKind::Success);
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't save changes. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let (ok, cancel) = buttons(ui, &pal, "Save", !name.trim().is_empty(), busy.is_some());
            if cancel {
                return false;
            }
            if ok && busy.is_none() {
                let (i, n, d, p, s) = (id.clone(), name.trim().to_string(), description.clone(), *public, sp.clone());
                *busy = Some(spawn(ui.ctx(), move || s.update_playlist(&i, &n, &d, p)));
            }
            true
        }
        Modal::AddToPlaylist { uris, filter } => {
            title(ui, &pal, "Add to playlist");
            search_field(ui, &pal, filter, "Find a playlist", ui.available_width() - 30.0, Id::unique("atp_filter"));
            ui.add_space(8.0);
            let f = filter.to_lowercase();
            let own: Vec<Playlist> = app
                .store
                .playlists
                .as_ref()
                .map(|p| p.lock().items.iter().filter(|pl| app.owns(pl) && pl.name.to_lowercase().contains(&f)).cloned().collect())
                .unwrap_or_default();
            let mut close = false;
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if row(app, ui, None, &format!("{}  New playlist", icon::PLUS), "") {
                    app.act(Action::NewPlaylistWith(uris.clone()));
                    close = true;
                }
                for pl in &own {
                    let img = pick_image(&pl.images, 64).map(str::to_owned);
                    if row(app, ui, img.as_deref(), &pl.name, &format!("{} songs", pl.total())) {
                        app.act(Action::AddToPlaylist { playlist_id: pl.id.clone(), playlist_name: pl.name.clone(), uris: uris.clone() });
                        close = true;
                    }
                }
            });
            if close {
                return false;
            }
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            !cancel
        }
        Modal::ConfirmRemove { uri, name, busy } => {
            let kind = uri.split(':').nth(1).unwrap_or("");
            let owned_playlist = kind == "playlist"
                && app.store.playlists.as_ref().is_some_and(|p| p.lock().items.iter().any(|pl| pl.uri == *uri && app.me().is_some_and(|m| m.id == pl.owner.id)));
            title(ui, &pal, if owned_playlist { "Delete playlist?" } else if kind == "artist" { "Unfollow artist?" } else { "Remove from Your Library?" });
            let text = if owned_playlist {
                format!("This removes “{name}” from Your Library. Spotify lets you recover deleted playlists for 90 days from your account page.")
            } else {
                format!("“{name}” will be removed from Your Library on Spotify.")
            };
            ui.add(egui::Label::new(RichText::new(text).color(pal.text_dim)).wrap());
            if let Some(p) = busy
                && let Some(r) = p.ready() {
                    match r {
                        Ok(()) => {
                            app.store.saved.insert(uri.clone(), false);
                            let s2 = sp.clone();
                            let ctx = ui.ctx().clone();
                            match kind {
                                "playlist" => app.store.playlists = Some(Pager::start(&s2, &ctx, "/me/playlists?limit=50".into(), None)),
                                "album" => app.store.albums = Some(Pager::start(&s2, &ctx, "/me/albums?limit=50".into(), None)),
                                "artist" => app.store.artists = Some(Pager::start(&s2, &ctx, "/me/following?type=artist&limit=50".into(), Some("artists"))),
                                "show" => app.store.shows = Some(Pager::start(&s2, &ctx, "/me/shows?limit=50".into(), None)),
                                _ => {}
                            }
                            app.s.pinned.retain(|p| p != uri);
                            app.toast(format!("Removed “{name}”"), ToastKind::Success);
                            if matches!(&app.route, Route::Playlist(id) if uri.ends_with(id.as_str())) {
                                app.act(Action::Nav(Route::Library));
                            }
                            return false;
                        }
                        Err(e) => {
                            app.toast(format!("Couldn't remove it. {e}"), ToastKind::Error);
                            *busy = None;
                        }
                    }
                }
            let (ok, cancel) = buttons(ui, &pal, if owned_playlist { "Delete" } else { "Remove" }, true, busy.is_some());
            if cancel {
                return false;
            }
            if ok && busy.is_none() {
                let (u, s) = (uri.clone(), sp.clone());
                *busy = Some(spawn(ui.ctx(), move || s.library_remove(&[u])));
            }
            true
        }
        Modal::Devices => {
            device_list(app, ui);
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            let picked = app.actions.iter().any(|a| matches!(a, Action::Transfer(_)));
            !cancel && !picked
        }
        Modal::SleepTimer => {
            title(ui, &pal, "Sleep timer");
            ui.label(RichText::new("Pause playback after…").color(pal.text_dim));
            ui.add_space(10.0);
            let mut choice: Option<Option<SleepTimer>> = None;
            ui.horizontal_wrapped(|ui| {
                for m in [5u64, 15, 30, 45, 60, 90] {
                    if chip(ui, &pal, &format!("{m} min"), false).clicked() {
                        choice = Some(Some(SleepTimer::At(Instant::now() + Duration::from_secs(m * 60))));
                    }
                }
                if chip(ui, &pal, "End of track", false).clicked() {
                    let uri = app.player.current_uri().to_string();
                    choice = Some((!uri.is_empty()).then_some(SleepTimer::EndOfTrack(uri)));
                }
            });
            if app.player.sleep.is_some() {
                ui.add_space(10.0);
                ui.label(RichText::new(super::shell::sleep_label(app)).color(pal.accent_mid()));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            ui.add_space(6.0);
            let (off, cancel) = buttons(ui, &pal, "Turn off", app.player.sleep.is_some(), false);
            if off {
                app.player.sleep = None;
                app.toast("Sleep timer off", ToastKind::Info);
                return false;
            }
            if let Some(c) = choice {
                app.player.sleep = c;
                let label = super::shell::sleep_label(app);
                app.toast(label, ToastKind::Success);
                return false;
            }
            !cancel
        }
        Modal::Shortcuts => {
            title(ui, &pal, "Keyboard shortcuts");
            let rows = [
                ("Space", "Play / pause"),
                ("Ctrl →  /  Ctrl ←", "Next / previous"),
                ("Shift →  /  Shift ←", "Seek forward / back"),
                ("Ctrl ↑  /  Ctrl ↓", "Volume up / down"),
                ("M", "Mute / unmute"),
                ("Ctrl S", "Shuffle"),
                ("Ctrl R", "Repeat"),
                ("Ctrl Shift L", "Like the current song"),
                ("L  /  Q", "Lyrics / queue panel"),
                ("F", "Full-screen lyrics"),
                ("Ctrl K", "Quick jump"),
                ("Ctrl L  or  /", "Search"),
                ("Alt ←  /  Alt →", "Back / forward"),
                ("Ctrl M", "Mini player"),
                ("F11", "Full screen"),
                ("Ctrl +  /  Ctrl −  /  Ctrl 0", "Interface size"),
                ("Ctrl ,", "Settings"),
                ("Media keys", "Play/pause, next, previous (global)"),
            ];
            egui::Grid::new("shortcuts").num_columns(2).spacing(Vec2::new(24.0, 8.0)).show(ui, |ui| {
                for (k, v) in rows {
                    Frame::new().fill(pal.surface_hover).corner_radius(6).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.label(RichText::new(k).font(theme::semibold(12.5)).color(pal.text));
                    });
                    ui.label(RichText::new(v).color(pal.text_dim));
                    ui.end_row();
                }
            });
            let (_, cancel) = buttons(ui, &pal, "Done", false, false);
            !cancel
        }
        Modal::Palette { query, selected } => palette(app, ui, query, selected),
    }
}

fn row(app: &mut App, ui: &mut Ui, img: Option<&str>, title: &str, sub: &str) -> bool {
    let pal = app.pal;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
    let hover = anim(ui, resp.id.with("h"), resp.hovered());
    ui.painter().rect_filled(rect, 8, with_alpha(pal.text, 0.07 * hover));
    let art = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::splat(40.0));
    if img.is_some() || !sub.is_empty() {
        paint_art(app, ui, art, img, 4, icon::MUSIC_NOTES);
    }
    let x = if img.is_some() || !sub.is_empty() { art.right() + 12.0 } else { rect.left() + 12.0 };
    ui.painter().text(egui::pos2(x, rect.center().y - if sub.is_empty() { 0.0 } else { 8.0 }), egui::Align2::LEFT_CENTER, title, theme::semibold(14.0), pal.text);
    if !sub.is_empty() {
        ui.painter().text(egui::pos2(x, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, sub, theme::regular(12.0), pal.text_dim);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

// ---------------------------------------------------------------------------------------------
// Command palette

struct Entry {
    glyph: &'static str,
    label: String,
    hint: &'static str,
    action: Action,
}

/// Subsequence fuzzy score (higher is better), None if no match.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let t = text.to_lowercase();
    let q = query.to_lowercase();
    if let Some(i) = t.find(&q) {
        return Some(1000 - i as i32 * 3 - (t.len() as i32 - q.len() as i32));
    }
    let mut score = 0;
    let mut last = 0usize;
    let mut chars = t.char_indices();
    for qc in q.chars() {
        let (i, _) = chars.by_ref().find(|(_, c)| *c == qc)?;
        score += if i == last + 1 { 8 } else { 1 };
        last = i;
    }
    Some(score)
}

fn palette(app: &mut App, ui: &mut Ui, query: &mut String, selected: &mut usize) -> bool {
    let pal = app.pal;
    let r = search_field(ui, &pal, query, "Jump to a page, playlist, artist or action…", ui.available_width() - 30.0, Id::unique("palette_q"));
    r.request_focus();
    ui.add_space(8.0);
    let mut entries: Vec<Entry> = vec![
        Entry { glyph: icon::HOUSE, label: "Home".into(), hint: "Page", action: Action::Nav(Route::Home) },
        Entry { glyph: icon::MAGNIFYING_GLASS, label: "Search".into(), hint: "Page", action: Action::Nav(Route::Search) },
        Entry { glyph: icon::BOOKS, label: "Your Library".into(), hint: "Page", action: Action::Nav(Route::Library) },
        Entry { glyph: icon::HEART, label: "Liked Songs".into(), hint: "Playlist", action: Action::Nav(Route::Liked) },
        Entry { glyph: icon::CHART_BAR, label: "Your Top".into(), hint: "Page", action: Action::Nav(Route::Top) },
        Entry { glyph: icon::SHIELD_CHECK, label: "Shield".into(), hint: "Page", action: Action::Nav(Route::Shield) },
        Entry { glyph: icon::GEAR, label: "Settings".into(), hint: "Page", action: Action::Nav(Route::Settings) },
        Entry { glyph: icon::INFO, label: "About Rustify".into(), hint: "Page", action: Action::Nav(Route::About) },
        Entry { glyph: icon::PLAY, label: "Play / Pause".into(), hint: "Space", action: Action::TogglePlay },
        Entry { glyph: icon::SKIP_FORWARD, label: "Next track".into(), hint: "Ctrl →", action: Action::Next },
        Entry { glyph: icon::SKIP_BACK, label: "Previous track".into(), hint: "Ctrl ←", action: Action::Prev },
        Entry { glyph: icon::SHUFFLE, label: "Toggle shuffle".into(), hint: "Ctrl S", action: Action::ToggleShuffle },
        Entry { glyph: icon::REPEAT, label: "Cycle repeat".into(), hint: "Ctrl R", action: Action::CycleRepeat },
        Entry { glyph: icon::MICROPHONE_STAGE, label: "Full-screen lyrics".into(), hint: "F", action: Action::SetOverlay(Overlay::Lyrics) },
        Entry { glyph: icon::ARROWS_OUT_SIMPLE, label: "Expanded Now Playing".into(), hint: "Action", action: Action::SetOverlay(Overlay::NowPlaying) },
        Entry { glyph: icon::QUEUE, label: "Show queue".into(), hint: "Q", action: Action::ToggleSide(Side::Queue) },
        Entry { glyph: icon::PICTURE_IN_PICTURE, label: "Mini player".into(), hint: "Ctrl M", action: Action::Mini(true) },
        Entry { glyph: icon::DEVICES, label: "Choose device".into(), hint: "Action", action: Action::OpenModal(|| Modal::Devices) },
        Entry { glyph: icon::MOON_STARS, label: "Sleep timer".into(), hint: "Action", action: Action::OpenModal(|| Modal::SleepTimer) },
        Entry { glyph: icon::PLUS, label: "Create playlist".into(), hint: "Action", action: Action::NewPlaylistWith(Vec::new()) },
        Entry { glyph: icon::KEYBOARD, label: "Keyboard shortcuts".into(), hint: "?", action: Action::OpenModal(|| Modal::Shortcuts) },
        Entry { glyph: icon::SIGN_OUT, label: "Log out".into(), hint: "Action", action: Action::SignOut },
    ];
    for tab in [LibTab::Playlists, LibTab::Albums, LibTab::Artists, LibTab::Podcasts] {
        let (items, _, _) = super::shell::library_entries(app, tab);
        let (glyph, hint) = match tab {
            LibTab::Playlists => (icon::PLAYLIST, "Playlist"),
            LibTab::Albums => (icon::VINYL_RECORD, "Album"),
            LibTab::Artists => (icon::USER, "Artist"),
            LibTab::Podcasts => (icon::MICROPHONE, "Podcast"),
        };
        for e in items {
            entries.push(Entry { glyph, label: e.title, hint, action: Action::Nav(e.route) });
        }
    }
    let mut scored: Vec<(i32, Entry)> = entries.into_iter().filter_map(|e| fuzzy(query, &e.label).map(|s| (s, e))).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.truncate(9);
    if scored.is_empty() {
        ui.label(RichText::new("No matches").color(pal.text_dim));
    }
    *selected = (*selected).min(scored.len().saturating_sub(1));
    let (down, up, enter, esc) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, Key::Enter),
            i.consume_key(egui::Modifiers::NONE, Key::Escape),
        )
    });
    if down {
        *selected = (*selected + 1).min(scored.len().saturating_sub(1));
    }
    if up {
        *selected = selected.saturating_sub(1);
    }
    let mut run = None;
    for (i, (_, e)) in scored.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
        if resp.hovered() && ui.input(|i| i.pointer.delta().length_sq() > 0.0) {
            *selected = i;
        }
        let sel = *selected == i;
        let p = ui.painter();
        if sel {
            p.rect_filled(rect, 8, with_alpha(pal.accent, 0.16));
        }
        p.text(rect.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, e.glyph, theme::regular(18.0), if sel { pal.accent_mid() } else { pal.text_dim });
        p.text(rect.left_center() + Vec2::new(44.0, 0.0), egui::Align2::LEFT_CENTER, &e.label, theme::medium(14.0), pal.text);
        p.text(rect.right_center() - Vec2::new(14.0, 0.0), egui::Align2::RIGHT_CENTER, e.hint, theme::regular(12.0), pal.text_faint);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            run = Some(i);
        }
    }
    if enter && !scored.is_empty() {
        run = Some(*selected);
    }
    if let Some(i) = run {
        let action = scored[i].1.action.clone();
        app.act(action);
        return false;
    }
    !esc
}

#[cfg(test)]
mod tests {
    use super::fuzzy;

    #[test]
    fn fuzzy_ranks_substrings_first() {
        assert!(fuzzy("lik", "Liked Songs").unwrap() > fuzzy("lsg", "Liked Songs").unwrap());
        assert!(fuzzy("xyz", "Liked Songs").is_none());
        assert_eq!(fuzzy("", "anything"), Some(0));
    }
}
