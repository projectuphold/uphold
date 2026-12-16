use std::path::PathBuf;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Artist, Track};
use uphold_transfer::{TransferEngine, TransferSession};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::sheets;
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::updater::CURRENT_VERSION;
use crate::widgets;

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_artist_detail(
    ui: &mut Ui,
    t: &MobileTheme,
    artist: &Artist,
    is_loading: bool,
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    has_active_track: bool,
    on_back: &mut bool,
    on_play_track: &mut Option<Track>,
    on_play_all: &mut Option<Vec<Track>>,
    on_shuffle_all: &mut Option<Vec<Track>>,
    on_open_album: &mut Option<Album>,
) {
    let (motion_banner, motion_logo) = crate::apple_motion::current_artist_motion(&artist.name);
    let (motion_ambient, motion_accent) = crate::apple_motion::current_artist_colors(&artist.name);
    let ambient = motion_ambient.unwrap_or_else(|| {
        artist
            .top_tracks
            .first()
            .map(|tr| covers.color_for_track(tr))
            .unwrap_or(t.accent)
    });
    let hero_accent = motion_accent.unwrap_or(t.accent);
    let mut hero_t = t.clone();
    hero_t.accent = hero_accent;
    let page_bg = if t.is_light {
        widgets::mix(t.canvas, ambient, 0.14)
    } else {
        widgets::mix(t.canvas, ambient, 0.24)
    };
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, page_bg);
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.25, full.min.y + full.height() * 0.18),
        full.width().max(380.0) * 0.72,
        widgets::with_alpha(hero_accent, if t.is_light { 38 } else { 62 }),
    );
    widgets::radial_glow(
        ui.painter(),
        pos2(full.max.x - full.width() * 0.20, full.max.y - full.height() * 0.15),
        full.width().max(380.0) * 0.65,
        widgets::with_alpha(ambient, if t.is_light { 28 } else { 44 }),
    );

    egui::ScrollArea::vertical()
        .id_salt(("mob3_art_scroll", &artist.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            if let Some((b_id, b_sz)) = motion_banner {
                let hero_w = ui.available_width().max(260.0);
                let hero_h = 280.0;
                let (rect, _) = ui.allocate_exact_size(vec2(hero_w, hero_h), Sense::hover());
                let uv = tokens::aspect_fill_uv(b_sz, rect.size());
                egui::Image::from_texture((b_id, rect.size())).uv(uv).paint_at(ui, rect);
                let p = ui.painter();
                let fade_start = rect.min.y + hero_h * 0.36;
                let stops: [(f32, u8); 4] = [
                    (fade_start, 0),
                    (fade_start + (rect.max.y - fade_start) * 0.35, 58),
                    (fade_start + (rect.max.y - fade_start) * 0.72, 175),
                    (rect.max.y + 1.0, 250),
                ];
                let mut mesh = egui::Mesh::default();
                for (idx, &(y, a)) in stops.iter().enumerate() {
                    let c = Color32::from_rgba_unmultiplied(page_bg.r(), page_bg.g(), page_bg.b(), a);
                    mesh.colored_vertex(pos2(rect.min.x, y), c);
                    mesh.colored_vertex(pos2(rect.max.x, y), c);
                    if idx > 0 {
                        let b = (idx as u32 - 1) * 2;
                        mesh.add_triangle(b, b + 1, b + 2);
                        mesh.add_triangle(b + 1, b + 3, b + 2);
                    }
                }
                p.add(egui::Shape::mesh(mesh));

                let back_r = Rect::from_min_size(pos2(rect.min.x + PAD_X, rect.min.y + tokens::top_safe_inset() + 6.0), vec2(74.0, 30.0));
                let back_resp = ui.interact(back_r, ui.id().with("m3_art_back"), Sense::click());
                p.rect_filled(back_r, 15.0, Color32::from_rgba_unmultiplied(12, 14, 22, if back_resp.hovered() { 185 } else { 135 }));
                p.rect_stroke(back_r, 15.0, Stroke::new(1.0_f32, Color32::from_white_alpha(40)));
                p.text(back_r.center(), Align2::CENTER_CENTER, "<  Back", FontId::new(12.5, widgets::semibold()), Color32::WHITE);
                if back_resp.clicked() {
                    *on_back = true;
                }

                let cx = rect.center().x;
                if let Some((l_id, l_sz)) = motion_logo {
                    let max_lw = (hero_w * 0.64).clamp(150.0, 290.0);
                    let max_lh = 74.0;
                    let aspect = (l_sz.x / l_sz.y.max(1.0)).max(0.2);
                    let (lw, lh) = if max_lw / max_lh > aspect {
                        (max_lh * aspect, max_lh)
                    } else {
                        (max_lw, max_lw / aspect)
                    };
                    let logo_r = Rect::from_center_size(pos2(cx, rect.max.y - 34.0 - lh * 0.5), vec2(lw, lh));
                    egui::Image::from_texture((l_id, l_sz)).paint_at(ui, logo_r);
                } else {
                    p.text(
                        pos2(cx, rect.max.y - 44.0),
                        Align2::CENTER_CENTER,
                        &artist.name,
                        FontId::new(28.0, widgets::bold()),
                        Color32::WHITE,
                    );
                }
                let sub_txt = if let Some(ml) = artist.monthly_listeners {
                    format!(
                        "{}  ·  {} · {}",
                        crate::views::artist::format_monthly_listeners(ml),
                        artist.top_tracks.len(),
                        artist.albums.len()
                    )
                } else {
                    format!("{} · {}", artist.top_tracks.len(), artist.albums.len())
                };
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(sub_txt).size(13.0).color(t.text_secondary));
                });
            } else {
                let (back, _) = tokens::page_header_back(ui, "Back", None, t);
                if back {
                    *on_back = true;
                }

                ui.vertical_centered(|ui| {
                    let sz = 148.0;
                    let (ar, _) = ui.allocate_exact_size(vec2(sz, sz), Sense::hover());
                    tokens::paint_artwork(ui, ar, covers.get_for_artist(artist), sz * 0.5, MobIcon::Mic, t);
                    ui.add_space(14.0);
                    if let Some((l_id, l_sz)) = motion_logo {
                        let max_lw = (w * 0.68).clamp(150.0, 280.0);
                        let max_lh = 66.0;
                        let aspect = (l_sz.x / l_sz.y.max(1.0)).max(0.2);
                        let (lw, lh) = if max_lw / max_lh > aspect {
                            (max_lh * aspect, max_lh)
                        } else {
                            (max_lw, max_lw / aspect)
                        };
                        let (lr, _) = ui.allocate_exact_size(vec2(lw, lh), Sense::hover());
                        egui::Image::from_texture((l_id, l_sz)).paint_at(ui, lr);
                    } else {
                        ui.label(egui::RichText::new(&artist.name).family(widgets::bold()).size(26.0).color(t.text_primary));
                    }
                    ui.add_space(4.0);
                    let sub_txt = if let Some(ml) = artist.monthly_listeners {
                        format!(
                            "{}  ·  {} · {}",
                            crate::views::artist::format_monthly_listeners(ml),
                            artist.top_tracks.len(),
                            artist.albums.len()
                        )
                    } else {
                        format!("{} · {}", artist.top_tracks.len(), artist.albums.len())
                    };
                    ui.label(
                        egui::RichText::new(sub_txt)
                            .size(13.0)
                            .color(t.text_secondary),
                    );
                });
            }

            if !artist.top_tracks.is_empty() {
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    let bw = ((w - 10.0) * 0.5).max(110.0);
                    if tokens::primary_button(ui, "m3ad_play", crate::i18n::t("Play All"), Some(MobIcon::Play), bw, 44.0, &hero_t).clicked() {
                        *on_play_all = Some(artist.top_tracks.clone());
                    }
                    ui.add_space(10.0);
                    if tokens::secondary_button(ui, "m3ad_shuf", crate::i18n::t("Shuffle"), Some(MobIcon::Shuffle), bw, 44.0, t).clicked() {
                        *on_shuffle_all = Some(artist.top_tracks.clone());
                    }
                });
            }

            if is_loading && artist.top_tracks.is_empty() {
                ui.add_space(28.0);
                let (vr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
                widgets::render_visualizer_loader(ui.painter(), vr.center(), t.accent, ui.input(|i| i.time), 0.72);
                ui.ctx().request_repaint();
            }

            if !artist.top_tracks.is_empty() {
                ui.add_space(24.0);
                tokens::section_heading(ui, crate::i18n::t("Top Songs"), None, t);
                for (i, tr) in artist.top_tracks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let is_cur = current_track_id == Some(tr.id.as_str());
                        let sub = format!("{} · {}", tr.album.as_deref().unwrap_or(&artist.name), tokens::format_time(tr.duration));
                        let row = tokens::mobile_track_row(
                            ui,
                            ("m3ad_tr", i, &tr.id),
                            w,
                            &tr.title,
                            &sub,
                            covers.get_for_track(tr),
                            is_cur,
                            is_playing,
                            tr.liked,
                            i + 1 < artist.top_tracks.len(),
                            t,
                        );
                        if row.more_clicked {
                            sheets::open_track_sheet(ui.ctx(), tr.clone());
                        } else if row.play_clicked {
                            *on_play_track = Some(tr.clone());
                        }
                    });
                }
            }

            if !artist.albums.is_empty() {
                ui.add_space(24.0);
                tokens::section_heading(ui, crate::i18n::t("Albums & Releases"), None, t);
                egui::ScrollArea::horizontal()
                    .id_salt(("mob3_art_alb", &artist.id))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (i, alb) in artist.albums.iter().enumerate() {
                                let yr = alb.year.map(|y| y.to_string()).unwrap_or_else(|| "Album".to_string());
                                if tokens::cover_tile(ui, ("m3ad_alb", i, &alb.id), 144.0, &alb.title, &yr, None, covers.get_for_album(alb), &[], t).clicked() {
                                    *on_open_album = Some(alb.clone());
                                }
                                ui.add_space(12.0);
                            }
                            ui.add_space(PAD_X - 12.0);
                        });
                    });
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_album_detail(
    ui: &mut Ui,
    t: &MobileTheme,
    album: &Album,
    is_loading: bool,
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    has_active_track: bool,
    on_back: &mut bool,
    on_play_track: &mut Option<Track>,
    on_play_all: &mut Option<(Vec<Track>, bool)>,
    on_open_artist: &mut Option<String>,
) {
    let ambient = album
        .tracks
        .first()
        .map(|tr| covers.color_for_track(tr))
        .unwrap_or(t.accent);

    egui::ScrollArea::vertical()
        .id_salt(("mob3_alb_scroll", &album.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            let top_r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 260.0));
            tokens::paint_vertical_gradient(
                ui.painter(),
                top_r,
                widgets::with_alpha(ambient, if t.is_light { 36 } else { 62 }),
                Color32::TRANSPARENT,
            );

            let (back, _) = tokens::page_header_back(ui, "Back", None, t);
            if back {
                *on_back = true;
            }

            ui.vertical_centered(|ui| {
                let sz = 204.0;
                let (ar, _) = ui.allocate_exact_size(vec2(sz, sz), Sense::hover());
                let cov = covers.get_for_album(album).or_else(|| album.tracks.first().and_then(|tr| covers.get_for_track(tr)));
                tokens::paint_artwork(ui, ar, cov, 18.0, MobIcon::Disc, t);

                ui.add_space(16.0);
                ui.label(egui::RichText::new(&album.title).family(widgets::bold()).size(24.0).color(t.text_primary));
                ui.add_space(4.0);
                let art_lbl = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&album.artist)
                            .family(widgets::semibold())
                            .size(15.0)
                            .color(t.accent),
                    )
                    .sense(Sense::click()),
                );
                if art_lbl.clicked() {
                    *on_open_artist = Some(album.artist.clone());
                }
                ui.add_space(4.0);
                let meta = match album.year {
                    Some(y) => format!("{} · {} tracks", y, album.tracks.len()),
                    None => format!("{} tracks", album.tracks.len()),
                };
                ui.label(egui::RichText::new(meta).size(12.5).color(t.text_secondary));
            });

            if !album.tracks.is_empty() {
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    let bw = ((w - 10.0) * 0.5).max(110.0);
                    if tokens::primary_button(ui, "m3alb_play", "Play All", Some(MobIcon::Play), bw, 44.0, t).clicked() {
                        *on_play_all = Some((album.tracks.clone(), false));
                    }
                    ui.add_space(10.0);
                    if tokens::secondary_button(ui, "m3alb_shuf", "Shuffle", Some(MobIcon::Shuffle), bw, 44.0, t).clicked() {
                        *on_play_all = Some((album.tracks.clone(), true));
                    }
                });
            }

            ui.add_space(20.0);

            if is_loading && album.tracks.is_empty() {
                let (vr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
                widgets::render_visualizer_loader(ui.painter(), vr.center(), t.accent, ui.input(|i| i.time), 0.72);
                ui.ctx().request_repaint();
            } else if album.tracks.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("No tracks found for this release.").size(13.5).color(t.text_secondary));
                });
            } else {
                for (i, tr) in album.tracks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let is_cur = current_track_id == Some(tr.id.as_str());
                        let sub = format!("{} · {}", tr.artist, tokens::format_time(tr.duration));
                        let row = tokens::mobile_track_row(
                            ui,
                            ("m3alb_tr", i, &tr.id),
                            w,
                            &tr.title,
                            &sub,
                            covers.get_for_track(tr),
                            is_cur,
                            is_playing,
                            tr.liked,
                            i + 1 < album.tracks.len(),
                            t,
                        );
                        if row.more_clicked {
                            sheets::open_track_sheet(ui.ctx(), tr.clone());
                        } else if row.play_clicked {
                            *on_play_track = Some(tr.clone());
                        }
                    });
                }
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_transfer(
    ui: &mut Ui,
    t: &MobileTheme,
    covers: &CoverManager,
    transfer_url: &mut String,
    transfer_session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    has_active_track: bool,
    on_back: &mut bool,
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let mode_id = Id::new("mob3_tr_mode_file");
    let sel_file_id = Id::new("mob3_tr_sel_file");
    let mut mode_file = ui.ctx().data_mut(|d| d.get_temp::<bool>(mode_id).unwrap_or(false));
    let mut selected_file: Option<PathBuf> = ui.ctx().data_mut(|d| d.get_temp(sel_file_id).flatten());

    if let Some(picked_str) = uphold_core::media_bridge::pop_picked_playlist_file() {
        let picked = PathBuf::from(picked_str);
        selected_file = Some(picked.clone());
        let name = picked.file_name().and_then(|s| s.to_str()).unwrap_or("playlist.uphold");
        match std::fs::read_to_string(&picked) {
            Ok(content) => match TransferEngine::parse_playlist_file(name, &content, existing_library) {
                Ok(s) => {
                    *status_message = Some(format!("Loaded {} tracks from {}", s.total_count(), name));
                    *transfer_session = Some(s);
                }
                Err(e) => *status_message = Some(format!("Import error: {}", e)),
            },
            Err(e) => *status_message = Some(format!("Could not read file: {}", e)),
        }
    }

    egui::ScrollArea::vertical()
        .id_salt("mob3_transfer_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            let (back, _) = tokens::page_header_back(ui, "Library", None, t);
            if back {
                *on_back = true;
            }

            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.label(egui::RichText::new("Import Playlist").family(widgets::bold()).size(28.0).color(t.text_primary));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Bring playlists from Spotify, Apple Music, Amazon Music, Deezer, TIDAL, YouTube, SoundCloud, or files.").size(13.0).color(t.text_secondary));
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for kind in [
                            widgets::PlatformBadge::Spotify,
                            widgets::PlatformBadge::AppleMusic,
                            widgets::PlatformBadge::AmazonMusic,
                            widgets::PlatformBadge::Deezer,
                            widgets::PlatformBadge::Tidal,
                            widgets::PlatformBadge::YouTube,
                            widgets::PlatformBadge::SoundCloud,
                            widgets::PlatformBadge::Bandcamp,
                            widgets::PlatformBadge::Audiomack,
                            widgets::PlatformBadge::Qobuz,
                        ] {
                            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            ui.painter().rect_filled(r, 7.0, t.surface_1);
                            widgets::paint_platform_logo(ui, r.shrink(3.0), kind, covers);
                        }
                    });
                });
            });

            ui.add_space(16.0);
            tokens::underline_tabs(
                ui,
                "mob3_tr_tabs",
                &[(false, "From Link"), (true, "From File")],
                &mut mode_file,
                t,
            );

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    if !mode_file {
                        ui.label(egui::RichText::new("PUBLIC PLAYLIST URL").family(widgets::bold()).size(10.5).extra_letter_spacing(1.1).color(t.text_muted));
                        ui.add_space(10.0);
                        let (ir, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
                        ui.painter().rect_filled(ir, 12.0, t.surface_1);
                        ui.painter().rect_stroke(ir, 12.0, Stroke::new(1.0_f32, t.border_subtle));
                        let paste_r = Rect::from_min_size(pos2(ir.max.x - 66.0, ir.min.y + 6.0), vec2(60.0, 36.0));
                        let edit_r = Rect::from_min_max(pos2(ir.min.x + 14.0, ir.min.y), pos2(paste_r.min.x - 8.0, ir.max.y));
                        let resp = tokens::centered_text_edit(ui, edit_r, transfer_url, "Paste link...", 14.5, false, t);
                        let pbtn = ui.interact(paste_r, Id::new("m3tr_paste"), Sense::click());
                        ui.painter().rect_filled(paste_r, 9.0, t.surface_2);
                        ui.painter().text(paste_r.center(), Align2::CENTER_CENTER, "Paste", FontId::new(12.5, widgets::semibold()), t.text_primary);
                        if pbtn.clicked() {
                            if let Some(clip) = uphold_core::media_bridge::read_android_clipboard() {
                                *transfer_url = clip.trim().to_string();
                            } else {
                                resp.request_focus();
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                            }
                        }
                        ui.add_space(14.0);
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if tokens::primary_button(ui, "m3tr_go", "Fetch Playlist", Some(MobIcon::Import), w, 44.0, t).clicked() || enter {
                            let clean = transfer_url.trim();
                            if clean.is_empty() {
                                *status_message = Some("Paste a public playlist link first.".to_string());
                            } else {
                                let _ = &is_fetching;
                                match TransferEngine::parse_url_with_artwork(clean) {
                                    Ok((title, art, platform, tracks)) => {
                                        let mut s = TransferEngine::match_tracks(&title, clean, platform, &tracks, existing_library);
                                        s.playlist_artwork_url = art;
                                        *status_message = Some(format!("Imported {} tracks from {}", s.total_count(), platform.label()));
                                        *transfer_session = Some(s);
                                    }
                                    Err(e) => *status_message = Some(format!("Transfer error: {}", e)),
                                }
                            }
                        }
                    } else {
                        ui.label(egui::RichText::new("EXPORTED FILE").family(widgets::bold()).size(10.5).extra_letter_spacing(1.1).color(t.text_muted));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Supports .uphold, .json, .m3u, .m3u8, and .csv").size(12.5).color(t.text_secondary));
                        ui.add_space(12.0);
                        let lbl = selected_file.as_ref().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("Choose File from Device");
                        if tokens::primary_button(ui, "m3tr_pick", lbl, Some(MobIcon::Folder), w, 46.0, t).clicked() {
                            #[cfg(target_os = "android")]
                            {
                                uphold_core::media_bridge::request_android_file_pick();
                            }
                            #[cfg(not(target_os = "android"))]
                            {
                                if let Some(picked) = rfd::FileDialog::new()
                                    .add_filter("Playlist files", &["uphold", "json", "m3u", "m3u8", "csv"])
                                    .pick_file()
                                {
                                    selected_file = Some(picked.clone());
                                    let name = picked.file_name().and_then(|s| s.to_str()).unwrap_or("playlist.uphold");
                                    match std::fs::read_to_string(&picked) {
                                        Ok(content) => match TransferEngine::parse_playlist_file(name, &content, existing_library) {
                                            Ok(s) => {
                                                *status_message = Some(format!("Loaded {} tracks from {}", s.total_count(), name));
                                                *transfer_session = Some(s);
                                            }
                                            Err(e) => *status_message = Some(format!("Import error: {}", e)),
                                        },
                                        Err(e) => *status_message = Some(format!("Could not read file: {}", e)),
                                    }
                                }
                            }
                        }
                    }

                    if let Some(msg) = status_message.as_deref() {
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(msg).size(12.5).color(t.accent));
                    }
                });
            });

            if let Some(session) = transfer_session.as_ref() {
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.label(egui::RichText::new(&session.playlist_title).family(widgets::bold()).size(18.0).color(t.text_primary));
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!("{} · {} tracks ready", session.platform.label(), session.total_count()))
                                .size(12.5)
                                .color(t.text_secondary),
                        );
                        ui.add_space(12.0);
                        if tokens::primary_button(ui, "m3tr_commit", "Save to Library", Some(MobIcon::Check), w, 44.0, t).clicked() {
                            let tracks: Vec<Track> = session.items.iter().filter_map(|it| it.matched_track.clone()).collect();
                            *on_commit_transfer = Some((session.playlist_title.clone(), session.playlist_artwork_url.clone(), tracks));
                        }
                    });
                });
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(mode_id, mode_file);
        d.insert_temp(sel_file_id, selected_file);
    });
}

pub fn render_mobile_credits(
    ui: &mut Ui,
    t: &MobileTheme,
    covers: &CoverManager,
    has_active_track: bool,
    on_back: &mut bool,
) {
    egui::ScrollArea::vertical()
        .id_salt("mob3_credits_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            let (back, _) = tokens::page_header_back(ui, "Settings", None, t);
            if back {
                *on_back = true;
            }

            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                if let Some(logo) = covers.get_logo() {
                    let lsz = logo.size_vec2();
                    let asp = (lsz.x / lsz.y.max(1.0)).max(0.2);
                    let lw = (64.0 * asp).min(64.0);
                    let lh = lw / asp;
                    let (lr, _) = ui.allocate_exact_size(vec2(lw, lh), Sense::hover());
                    egui::Image::from_texture((logo.id(), lr.size())).paint_at(ui, lr);
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("UPHOLD")
                        .family(widgets::bold())
                        .size(26.0)
                        .extra_letter_spacing(3.0)
                        .color(t.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("Version {} · Built in Rust", CURRENT_VERSION))
                        .size(13.0)
                        .color(t.accent),
                );
            });

            ui.add_space(28.0);
            tokens::eyebrow(ui, "Project", t);
            ui.add_space(6.0);

            let project_links = [
                ("Creator · 4blocksdown", "github.com/4blocksdown", "https://github.com/4blocksdown"),
                ("The UPHOLD Project Family", "upld.top · Desktop, Android & Encore", "https://upld.top"),
            ];
            for (i, (title, sub, url)) in project_links.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                    if resp.is_pointer_button_down_on() {
                        ui.painter().rect_filled(r, 10.0, t.surface_1);
                    }
                    ui.painter().text(pos2(r.min.x, r.center().y - 9.0), Align2::LEFT_CENTER, *title, FontId::new(15.0, widgets::semibold()), t.text_primary);
                    ui.painter().text(pos2(r.min.x, r.center().y + 10.0), Align2::LEFT_CENTER, *sub, FontId::proportional(12.5), t.text_secondary);
                    icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                    if i + 1 < project_links.len() {
                        ui.painter().line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, t.hairline));
                    }
                    if resp.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(*url));
                    }
                });
            }

            ui.add_space(24.0);
            tokens::eyebrow(ui, "Open-source & services", t);
            ui.add_space(6.0);

            let deps = [
                ("egui & eframe", "Immediate-mode GPU UI in Rust", "https://github.com/emilk/egui"),
                ("rodio & symphonia", "Native audio decoding & playback", "https://github.com/RustAudio/rodio"),
                ("rusqlite", "Embedded SQLite library & Encore stats", "https://github.com/rusqlite/rusqlite"),
                ("yt-dlp & QuickJS", "Media resolution & runtime", "https://github.com/yt-dlp/yt-dlp"),
                ("lrc.red", "Word-synced TTML lyrics", "https://lrc.red"),
                ("LRCLIB", "Community synchronized lyrics", "https://lrclib.net"),
                ("Firebase", "Cross-device cloud library sync", "https://firebase.google.com"),
                ("Plus Jakarta Sans", "Editorial typography", "https://fonts.google.com/specimen/Plus+Jakarta+Sans"),
            ];
            for (i, (name, desc, url)) in deps.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
                    if resp.is_pointer_button_down_on() {
                        ui.painter().rect_filled(r, 10.0, t.surface_1);
                    }
                    ui.painter().text(pos2(r.min.x, r.center().y - 8.5), Align2::LEFT_CENTER, *name, FontId::new(14.5, widgets::semibold()), t.text_primary);
                    ui.painter().text(pos2(r.min.x, r.center().y + 9.5), Align2::LEFT_CENTER, *desc, FontId::proportional(12.0), t.text_secondary);
                    icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 13.5, MobIcon::Forward, t.text_muted);
                    if i + 1 < deps.len() {
                        ui.painter().line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, t.hairline));
                    }
                    if resp.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(*url));
                    }
                });
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });
}
