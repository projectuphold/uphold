use std::collections::BTreeMap;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Artist, Playlist, Track};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::sheets;
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::mobile::LibrarySection;
use crate::views::playlists::PlaylistViewAction;
use crate::widgets::{self, TrackAction};

#[derive(Default)]
pub struct LibraryHubResult {
    pub play_track: Option<Track>,
    pub shuffle_tracks: Option<Vec<Track>>,
    pub open_artist: Option<String>,
    pub open_album: Option<Album>,
    pub open_liked: bool,
    pub open_recent: bool,
    pub open_local: bool,
    pub open_transfer: bool,
    pub open_encore: bool,
    pub open_settings: bool,
    pub open_credits: bool,
    pub playlist_action: Option<PlaylistViewAction>,
}

fn render_virtual_track_list(
    ui: &mut Ui,
    id_prefix: &str,
    w: f32,
    tracks: &[Track],
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    reorder_playlist_id: Option<&str>,
    t: &MobileTheme,
    on_play_track: &mut Option<Track>,
    on_track_action: &mut Option<TrackAction>,
) {
    let row_h = 64.0;
    let total = tracks.len();
    let mut vis_tracks: Vec<Track> = Vec::new();
    let drag_key = Id::new(("mob3_pl_drag", id_prefix));
    let mut drag_src: Option<usize> = ui.ctx().data_mut(|d| d.get_temp(drag_key).flatten());
    let mut drop_target: Option<usize> = None;

    for (idx, tr) in tracks.iter().enumerate() {
        let mut play_clicked = false;
        let mut more_clicked = false;
        let mut row_rect = Rect::NOTHING;

        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let is_cur = current_track_id == Some(tr.id.as_str());
            let sub = format!("{} · {}", tr.artist, tokens::format_time(tr.duration));
            let res = tokens::mobile_track_row(
                ui,
                (id_prefix, idx, &tr.id),
                w,
                &tr.title,
                &sub,
                covers.get_for_track(tr),
                is_cur,
                is_playing,
                tr.liked,
                idx + 1 < total,
                t,
            );
            play_clicked = res.play_clicked;
            more_clicked = res.more_clicked;
            row_rect = res.row_rect;
        });

        if ui.clip_rect().intersects(row_rect.expand(row_h * 3.0)) && covers.get_for_track(tr).is_none() {
            vis_tracks.push(tr.clone());
        }

        if let Some(pid) = reorder_playlist_id {
            let drag_zone = Rect::from_min_size(row_rect.min, vec2(48.0, row_h));
            let dr = ui.interact(drag_zone, Id::new(("mob3_drg", pid, idx)), Sense::drag());
            if dr.drag_started() {
                drag_src = Some(idx);
            }
            if drag_src.is_some() {
                if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                    if row_rect.contains(ptr) {
                        drop_target = Some(idx);
                        ui.painter().line_segment(
                            [row_rect.left_top(), row_rect.right_top()],
                            Stroke::new(2.0_f32, t.accent),
                        );
                    }
                }
            }
        }

        if more_clicked {
            sheets::open_track_sheet(ui.ctx(), tr.clone());
        } else if play_clicked {
            *on_play_track = Some(tr.clone());
        }
    }

    if let (Some(pid), Some(src)) = (reorder_playlist_id, drag_src) {
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(dst) = drop_target {
                if src != dst {
                    *on_track_action = Some(TrackAction::ReorderInPlaylist(pid.to_string(), src, dst));
                }
            }
            drag_src = None;
        }
        ui.ctx().data_mut(|d| d.insert_temp(drag_key, drag_src));
    }

    tokens::request_track_covers(ui.ctx(), vis_tracks);
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_library_hub(
    ui: &mut Ui,
    t: &MobileTheme,
    section: &mut LibrarySection,
    library: &[Track],
    recent_count: usize,
    liked_count: usize,
    local_count: usize,
    playlists: &[Playlist],
    artists: &[Artist],
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    has_active_track: bool,
) -> LibraryHubResult {
    let mut out = LibraryHubResult::default();
    let w = (ui.available_width() - PAD_X * 2.0).max(220.0);

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (hdr, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
        ui.painter().text(
            pos2(hdr.min.x, hdr.center().y),
            Align2::LEFT_CENTER,
            "Library",
            FontId::new(30.0, widgets::bold()),
            t.text_primary,
        );
        let set_r = Rect::from_min_size(pos2(hdr.max.x - 42.0, hdr.min.y), vec2(42.0, 44.0));
        let add_r = Rect::from_min_size(pos2(set_r.min.x - 46.0, hdr.min.y), vec2(42.0, 44.0));

        let aresp = ui.interact(add_r, Id::new("mob3_lib_add"), Sense::click());
        let sresp = ui.interact(set_r, Id::new("mob3_lib_set"), Sense::click());
        if aresp.is_pointer_button_down_on() {
            ui.painter().rect_filled(add_r.shrink(4.0), 12.0, t.surface_pressed);
        }
        if sresp.is_pointer_button_down_on() {
            ui.painter().rect_filled(set_r.shrink(4.0), 12.0, t.surface_pressed);
        }
        icons::draw(ui.painter(), add_r.center(), 19.0, MobIcon::Plus, t.text_primary);
        icons::draw(ui.painter(), set_r.center(), 19.0, MobIcon::Tune, t.text_primary);
        if aresp.clicked() {
            out.playlist_action = Some(PlaylistViewAction::NewPlaylistModal);
        }
        if sresp.clicked() {
            out.open_settings = true;
        }
    });

    ui.add_space(8.0);
    tokens::underline_tabs(
        ui,
        "mob3_lib_tabs",
        &[
            (LibrarySection::Collections, "Overview"),
            (LibrarySection::Songs, "Songs"),
            (LibrarySection::Playlists, "Playlists"),
            (LibrarySection::Artists, "Artists"),
            (LibrarySection::Albums, "Albums"),
        ],
        section,
        t,
    );
    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("mob3_lib_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            ui.add_space(10.0);

            match *section {
                LibrarySection::Collections => {
                    let gap = 10.0;
                    let cw = ((w - gap) * 0.5).max(110.0);
                    let cards = [
                        ("Liked Songs", format!("{} songs", liked_count), MobIcon::HeartSolid, true),
                        ("Recently Played", format!("{} played", recent_count), MobIcon::Clock, false),
                        ("Local Files", format!("{} files", local_count), MobIcon::Folder, false),
                        ("UPHOLD Encore", "Listening story".to_string(), MobIcon::Encore, false),
                    ];

                    for row in 0..2 {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for c in 0..2 {
                                let i = row * 2 + c;
                                let (title, sub, ic, tinted) = &cards[i];
                                let (r, resp) = ui.allocate_exact_size(vec2(cw, 82.0), Sense::click());
                                let sc = tokens::press_scale(ui, Id::new(("mob3_lcard", i)), resp.is_pointer_button_down_on(), t);
                                let dr = Rect::from_center_size(r.center(), r.size() * sc);
                                let bg = if *tinted {
                                    widgets::mix(t.surface_1, t.accent, if t.is_light { 0.14 } else { 0.24 })
                                } else if resp.is_pointer_button_down_on() {
                                    t.surface_pressed
                                } else {
                                    t.surface_1
                                };
                                ui.painter().rect_filled(dr, 14.0, bg);
                                icons::draw(
                                    ui.painter(),
                                    pos2(dr.min.x + 20.0, dr.min.y + 22.0),
                                    18.0,
                                    *ic,
                                    if *tinted { t.accent } else { t.text_primary },
                                );
                                tokens::draw_text_fit(
                                    ui,
                                    pos2(dr.min.x + 14.0, dr.max.y - 30.0),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::new(14.5, widgets::semibold()),
                                    t.text_primary,
                                    cw - 24.0,
                                );
                                tokens::draw_text_fit(
                                    ui,
                                    pos2(dr.min.x + 14.0, dr.max.y - 13.0),
                                    Align2::LEFT_CENTER,
                                    sub,
                                    FontId::proportional(11.5),
                                    t.text_secondary,
                                    cw - 24.0,
                                );
                                if resp.clicked() {
                                    match i {
                                        0 => out.open_liked = true,
                                        1 => out.open_recent = true,
                                        2 => out.open_local = true,
                                        _ => out.open_encore = true,
                                    }
                                }
                                if c == 0 {
                                    ui.add_space(gap);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }

                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
                        ui.painter().rect_filled(r, 14.0, if resp.is_pointer_button_down_on() { t.surface_pressed } else { t.surface_1 });
                        icons::draw(ui.painter(), pos2(r.min.x + 22.0, r.center().y), 17.5, MobIcon::Import, t.accent);
                        ui.painter().text(pos2(r.min.x + 48.0, r.center().y - 7.5), Align2::LEFT_CENTER, "Import Playlist", FontId::new(14.0, widgets::semibold()), t.text_primary);
                        ui.painter().text(pos2(r.min.x + 48.0, r.center().y + 9.0), Align2::LEFT_CENTER, "Spotify, Apple Music, YouTube or file", FontId::proportional(11.5), t.text_secondary);
                        icons::draw(ui.painter(), pos2(r.max.x - 16.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                        if resp.clicked() {
                            out.open_transfer = true;
                        }
                    });

                    ui.add_space(24.0);
                    if tokens::section_heading(ui, "Playlists", Some("New"), t) {
                        out.playlist_action = Some(PlaylistViewAction::NewPlaylistModal);
                    }

                    if playlists.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.label(egui::RichText::new("No playlists yet. Tap New to create one.").size(13.5).color(t.text_secondary));
                        });
                    } else {
                        let card_w = ((w - 14.0) * 0.5).max(120.0);
                        for chunk in playlists.chunks(2) {
                            ui.horizontal(|ui| {
                                ui.add_space(PAD_X);
                                for (c, pl) in chunk.iter().enumerate() {
                                    let sub = format!("{} songs", pl.tracks.len());
                                    let col = covers.collage_for_tracks(&pl.tracks);
                                    if tokens::cover_tile(ui, ("mob3_ov_pl", &pl.id), card_w, &pl.title, &sub, None, covers.get_for_playlist(pl), &col, t).clicked() {
                                        out.playlist_action = Some(PlaylistViewAction::Open(pl.id.clone()));
                                    }
                                    if c == 0 {
                                        ui.add_space(14.0);
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }
                    }
                }
                LibrarySection::Songs => {
                    if !library.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            let bw = ((w - 10.0) * 0.5).max(110.0);
                            if tokens::primary_button(ui, "m3ls_play", "Play All", Some(MobIcon::Play), bw, 42.0, t).clicked() {
                                out.play_track = library.first().cloned();
                            }
                            ui.add_space(10.0);
                            if tokens::secondary_button(ui, "m3ls_shuf", "Shuffle", Some(MobIcon::Shuffle), bw, 42.0, t).clicked() {
                                out.shuffle_tracks = Some(library.to_vec());
                            }
                        });
                        ui.add_space(12.0);
                    }
                    let mut unused_act = None;
                    render_virtual_track_list(
                        ui,
                        "m3lib_songs",
                        w,
                        library,
                        covers,
                        current_track_id,
                        is_playing,
                        None,
                        t,
                        &mut out.play_track,
                        &mut unused_act,
                    );
                }
                LibrarySection::Playlists => {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let bw = ((w - 10.0) * 0.5).max(110.0);
                        if tokens::primary_button(ui, "m3lp_new", "New Playlist", Some(MobIcon::Plus), bw, 42.0, t).clicked() {
                            out.playlist_action = Some(PlaylistViewAction::NewPlaylistModal);
                        }
                        ui.add_space(10.0);
                        if tokens::secondary_button(ui, "m3lp_imp", "Import", Some(MobIcon::Import), bw, 42.0, t).clicked() {
                            out.open_transfer = true;
                        }
                    });
                    ui.add_space(16.0);
                    let card_w = ((w - 14.0) * 0.5).max(120.0);
                    for chunk in playlists.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (c, pl) in chunk.iter().enumerate() {
                                let sub = format!("{} songs", pl.tracks.len());
                                let col = covers.collage_for_tracks(&pl.tracks);
                                if tokens::cover_tile(ui, ("mob3_plg", &pl.id), card_w, &pl.title, &sub, None, covers.get_for_playlist(pl), &col, t).clicked() {
                                    out.playlist_action = Some(PlaylistViewAction::Open(pl.id.clone()));
                                }
                                if c == 0 {
                                    ui.add_space(14.0);
                                }
                            }
                        });
                        ui.add_space(10.0);
                    }
                }
                LibrarySection::Artists => {
                    let card_w = ((w - 16.0) * 0.5).max(120.0);
                    for chunk in artists.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (c, art) in chunk.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(vec2(card_w, card_w + 42.0), Sense::click());
                                let sc = tokens::press_scale(ui, Id::new(("mob3_artg", &art.id)), resp.is_pointer_button_down_on(), t);
                                let sz = card_w * sc;
                                let av_r = Rect::from_center_size(pos2(r.center().x, r.min.y + card_w * 0.5), vec2(sz, sz));
                                tokens::paint_artwork(ui, av_r, covers.get_for_artist(art), sz * 0.5, MobIcon::Mic, t);
                                tokens::draw_text_fit(
                                    ui,
                                    pos2(r.center().x, r.min.y + card_w + 14.0),
                                    Align2::CENTER_CENTER,
                                    &art.name,
                                    FontId::new(14.0, widgets::semibold()),
                                    t.text_primary,
                                    card_w,
                                );
                                let sub = format!("{} tracks", art.top_tracks.len().max(1));
                                ui.painter().text(
                                    pos2(r.center().x, r.min.y + card_w + 31.0),
                                    Align2::CENTER_CENTER,
                                    sub,
                                    FontId::proportional(11.5),
                                    t.text_secondary,
                                );
                                if resp.clicked() {
                                    out.open_artist = Some(art.name.clone());
                                }
                                if c == 0 {
                                    ui.add_space(16.0);
                                }
                            }
                        });
                        ui.add_space(12.0);
                    }
                }
                LibrarySection::Albums => {
                    let mut by_album: BTreeMap<String, Vec<Track>> = BTreeMap::new();
                    for tr in library {
                        let key = tr
                            .album
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Singles")
                            .to_string();
                        by_album.entry(key).or_default().push(tr.clone());
                    }
                    let albums: Vec<Album> = by_album
                        .into_iter()
                        .map(|(title, tracks)| {
                            let artist = tracks.first().map(|t| t.artist.clone()).unwrap_or_default();
                            let art = tracks.first().and_then(|t| t.artwork_url.clone());
                            let track_count = tracks.len();
                            Album {
                                id: format!("lib-alb-{}", title.to_lowercase().replace(' ', "-")),
                                title,
                                artist,
                                artwork_url: art,
                                year: None,
                                track_count,
                                tracks,
                            }
                        })
                        .collect();

                    let card_w = ((w - 14.0) * 0.5).max(120.0);
                    let mut album_vis: Vec<Track> = Vec::new();
                    for chunk in albums.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (c, alb) in chunk.iter().enumerate() {
                                let cov = covers.get_for_album(alb).or_else(|| alb.tracks.first().and_then(|tr| covers.get_for_track(tr)));
                                let resp = tokens::cover_tile(ui, ("mob3_albg", &alb.id), card_w, &alb.title, &alb.artist, None, cov, &[], t);
                                if cov.is_none() && ui.clip_rect().intersects(resp.rect.expand(160.0)) {
                                    if let Some(first) = alb.tracks.first() {
                                        album_vis.push(first.clone());
                                    }
                                }
                                if resp.clicked() {
                                    out.open_album = Some(alb.clone());
                                }
                                if c == 0 {
                                    ui.add_space(14.0);
                                }
                            }
                        });
                        ui.add_space(10.0);
                    }
                    tokens::request_track_covers(ui.ctx(), album_vis);
                }
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });

    out
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_collection_view(
    ui: &mut Ui,
    t: &MobileTheme,
    title: &str,
    tracks: &[Track],
    _playlists: &[Playlist],
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    playlist_opt: Option<&Playlist>,
    is_local_view: bool,
    has_active_track: bool,
    on_back: &mut bool,
    on_play_track: &mut Option<Track>,
    on_shuffle_tracks: &mut Option<Vec<Track>>,
    on_rescan_local: &mut bool,
    on_track_action: &mut Option<TrackAction>,
    on_playlist_action: &mut Option<PlaylistViewAction>,
) {
    let pl_opts_id = Id::new("mob3_pl_opts_open");
    let rename_id = Id::new("mob3_pl_rename_buf");
    let mut pl_opts_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(pl_opts_id).unwrap_or(false));
    let mut rename_buf: String = ui.ctx().data_mut(|d| d.get_temp(rename_id).unwrap_or_default());

    let ambient = tracks
        .first()
        .map(|tr| covers.color_for_track(tr))
        .unwrap_or(t.accent);

    egui::ScrollArea::vertical()
        .id_salt(("mob3_coll_scroll", title))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            let top_r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 240.0));
            tokens::paint_vertical_gradient(
                ui.painter(),
                top_r,
                widgets::with_alpha(ambient, if t.is_light { 34 } else { 58 }),
                Color32::TRANSPARENT,
            );

            let right_ic = if playlist_opt.is_some() { Some(MobIcon::Dots) } else { None };
            let (back, right) = tokens::page_header_back(ui, "Library", right_ic, t);
            if back {
                *on_back = true;
            }
            if right {
                if let Some(pl) = playlist_opt {
                    rename_buf = pl.title.clone();
                }
                pl_opts_open = true;
            }

            ui.vertical_centered(|ui| {
                let art_sz = 184.0;
                let (ar, _) = ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::hover());
                if let Some(pl) = playlist_opt {
                    tokens::paint_playlist_artwork(ui, ar, pl, covers, 16.0, t);
                } else {
                    let cov = tracks.first().and_then(|tr| covers.get_for_track(tr));
                    tokens::paint_artwork(ui, ar, cov, 16.0, MobIcon::Crate, t);
                }

                ui.add_space(16.0);
                ui.label(egui::RichText::new(title).family(widgets::bold()).size(24.0).color(t.text_primary));
                let mins = (tracks.iter().map(|tr| tr.duration).sum::<f64>() / 60.0).round() as u64;
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("{} songs · {} min", tracks.len(), mins))
                        .size(13.0)
                        .color(t.text_secondary),
                );
            });

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                let bw = ((w - 10.0) * 0.5).max(110.0);
                if tokens::primary_button(ui, ("m3c_play", title), "Play All", Some(MobIcon::Play), bw, 44.0, t).clicked() {
                    if let Some(pl) = playlist_opt {
                        *on_playlist_action = Some(PlaylistViewAction::PlayPlaylist(pl.id.clone()));
                    } else if let Some(first) = tracks.first() {
                        *on_play_track = Some(first.clone());
                    }
                }
                ui.add_space(10.0);
                if let Some(pl) = playlist_opt {
                    if tokens::secondary_button(ui, ("m3c_pre", &pl.id), "Preload", Some(MobIcon::Download), bw, 44.0, t).clicked() {
                        *on_playlist_action = Some(PlaylistViewAction::Preload(pl.id.clone()));
                    }
                } else if is_local_view {
                    if tokens::secondary_button(ui, "m3c_scan", "Rescan", Some(MobIcon::Folder), bw, 44.0, t).clicked() {
                        *on_rescan_local = true;
                    }
                } else if tokens::secondary_button(ui, ("m3c_shuf", title), "Shuffle", Some(MobIcon::Shuffle), bw, 44.0, t).clicked() {
                    *on_shuffle_tracks = Some(tracks.to_vec());
                }
            });

            ui.add_space(18.0);
            if tracks.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("No tracks here yet.").size(14.0).color(t.text_secondary));
                });
            } else {
                render_virtual_track_list(
                    ui,
                    title,
                    w,
                    tracks,
                    covers,
                    current_track_id,
                    is_playing,
                    playlist_opt.map(|p| p.id.as_str()),
                    t,
                    on_play_track,
                    on_track_action,
                );
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });

    if let Some(pl) = playlist_opt {
        sheets::render_bottom_sheet(ui.ctx(), "pl_opts_sheet", &mut pl_opts_open, 0.56, t, |ui, w, close| {
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.label(egui::RichText::new(&pl.title).family(widgets::bold()).size(20.0).color(t.text_primary));
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                let (ir, _) = ui.allocate_exact_size(vec2((w - 84.0).max(120.0), 42.0), Sense::hover());
                ui.painter().rect_filled(ir, 11.0, t.surface_2);
                let er = Rect::from_min_max(pos2(ir.min.x + 12.0, ir.min.y), pos2(ir.max.x - 12.0, ir.max.y));
                tokens::centered_text_edit(ui, er, &mut rename_buf, "Rename playlist", 14.0, false, t);
                ui.add_space(8.0);
                if tokens::primary_button(ui, "m3plr_go", "Save", None, 76.0, 42.0, t).clicked() {
                    let clean = rename_buf.trim().to_string();
                    if !clean.is_empty() {
                        *on_playlist_action = Some(PlaylistViewAction::Rename(pl.id.clone(), clean));
                        *close = true;
                    }
                }
            });
            ui.add_space(10.0);
            if sheets::sheet_action_row(ui, "m3plo_shuf", w, MobIcon::Shuffle, "Shuffle Playlist", None, t.text_primary, t) {
                *on_shuffle_tracks = Some(pl.tracks.clone());
                *close = true;
            }
            if sheets::sheet_action_row(ui, "m3plo_pre", w, MobIcon::Download, "Preload Offline Cache", None, t.text_primary, t) {
                *on_playlist_action = Some(PlaylistViewAction::Preload(pl.id.clone()));
                *close = true;
            }
            if sheets::sheet_action_row(ui, "m3plo_pin", w, MobIcon::Spark, if pl.pinned { "Unpin Playlist" } else { "Pin Playlist" }, None, t.text_primary, t) {
                *on_playlist_action = Some(PlaylistViewAction::TogglePin(pl.id.clone()));
                *close = true;
            }
            if sheets::sheet_action_row(ui, "m3plo_del", w, MobIcon::Trash, "Delete Playlist", None, t.danger, t) {
                *on_playlist_action = Some(PlaylistViewAction::Delete(pl.id.clone()));
                *close = true;
            }
        });
    }

    ui.ctx().data_mut(|d| {
        d.insert_temp(pl_opts_id, pl_opts_open);
        d.insert_temp(rename_id, rename_buf);
    });
}
