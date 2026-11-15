use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Playlist, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon, TrackAction};

const PAD: f32 = 40.0;

#[allow(clippy::too_many_arguments)]
pub fn render_library_view(
    ui: &mut Ui,
    title: &str,
    palette: &ThemePalette,
    tracks: &[Track],
    playlists: &[Playlist],
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    on_play_track: &mut Option<Track>,
    on_toggle_like: &mut Option<String>,
    on_rescan_local: &mut bool,
    on_track_action: &mut Option<TrackAction>,
    active_playlist: Option<&Playlist>,
    on_select_folder: &mut bool,
    on_preload_playlist: &mut bool,
) {
    let is_local_view = title == "Local Files" || title == "Local Music";
    let time = ui.input(|i| i.time);
    let full = ui.max_rect();
    let pulse = (time * 1.2).sin() as f32 * 0.12 + 0.88;
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.2, full.min.y - 60.0),
        full.width().max(600.0) * 0.55 * pulse,
        widgets::with_alpha(palette.accent, (34.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 20.0 } else { PAD };
        let w = ui.available_width() - pad * 2.0;
        ui.add_space(if compact { 20.0 } else { 30.0 });

        let total: f64 = tracks.iter().map(|t| t.duration).sum();
        let mins = (total / 60.0).round() as u64;

        if compact {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    if let Some(pl) = active_playlist {
                        ui.horizontal(|ui| {
                            let (art_r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                            let custom_key = format!("playlist:{}", pl.id);
                            let collage = covers.collage_for_tracks(&pl.tracks);
                            if let Some(tex) = covers.get(&custom_key) {
                                widgets::artwork(ui, art_r, Some(tex), 12.0, palette.bg_card);
                            } else if !collage.is_empty() {
                                widgets::artwork_collage(ui, art_r, &collage, 12.0, palette.bg_card);
                            } else {
                                widgets::artwork(ui, art_r, None, 12.0, palette.bg_card);
                            }
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.add_space(10.0);
                                ui.label(egui::RichText::new(title).family(widgets::bold()).size(24.0).color(palette.text_primary));
                                ui.label(egui::RichText::new(format!("{} songs  ·  {} min", tracks.len(), mins)).size(13.0).color(palette.text_secondary));
                            });
                        });
                    } else {
                        ui.label(egui::RichText::new(title).family(widgets::bold()).size(26.0).color(palette.text_primary));
                        ui.label(egui::RichText::new(format!("{} songs  ·  {} min", tracks.len(), mins)).size(13.0).color(palette.text_secondary));
                    }
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let (play_rect, play) = ui.allocate_exact_size(vec2(104.0, 36.0), Sense::click());
                        let p_fb = widgets::button_feedback(ui, &play, play_rect.center(), 32.0, Color32::WHITE);
                        let dp = Rect::from_center_size(play_rect.center(), play_rect.size() * p_fb);
                        ui.painter().rect_filled(dp, dp.height() * 0.5, if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent });
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dp.min.x + 28.0 * p_fb, dp.center().y), vec2(12.0, 12.0) * p_fb), Icon::Play, Color32::WHITE);
                        ui.painter().text(pos2(dp.min.x + 44.0 * p_fb, dp.center().y), Align2::LEFT_CENTER, "Play", FontId::new(13.5 * p_fb, widgets::semibold()), Color32::WHITE);
                        if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_play_track = tracks.first().cloned();
                        }
                        if active_playlist.is_some() && !tracks.is_empty() {
                            let (pre_rect, pre) = ui.allocate_exact_size(vec2(114.0, 36.0), Sense::click());
                            let pr_fb = widgets::button_feedback(ui, &pre, pre_rect.center(), 32.0, palette.accent);
                            let dpr = Rect::from_center_size(pre_rect.center(), pre_rect.size() * pr_fb);
                            ui.painter().rect_filled(dpr, dpr.height() * 0.5, Color32::from_white_alpha(if pre.hovered() { 26 } else { 14 }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dpr.min.x + 22.0 * pr_fb, dpr.center().y), vec2(13.0, 13.0) * pr_fb), Icon::Disc, palette.text_primary);
                            ui.painter().text(pos2(dpr.min.x + 38.0 * pr_fb, dpr.center().y), Align2::LEFT_CENTER, "Preload", FontId::new(13.0 * pr_fb, widgets::semibold()), palette.text_primary);
                            if pre.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_preload_playlist = true;
                            }
                        }
                        if is_local_view {
                            let (sel_rect, sel) = ui.allocate_exact_size(vec2(128.0, 36.0), Sense::click());
                            let sf_fb = widgets::button_feedback(ui, &sel, sel_rect.center(), 34.0, palette.accent);
                            let dsf = Rect::from_center_size(sel_rect.center(), sel_rect.size() * sf_fb);
                            ui.painter().rect_filled(dsf, dsf.height() * 0.5, Color32::from_white_alpha(if sel.hovered() { 26 } else { 14 }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dsf.min.x + 22.0 * sf_fb, dsf.center().y), vec2(14.0, 14.0) * sf_fb), Icon::Folder, palette.text_primary);
                            ui.painter().text(pos2(dsf.min.x + 38.0 * sf_fb, dsf.center().y), Align2::LEFT_CENTER, "Select folder", FontId::new(13.0 * sf_fb, widgets::semibold()), palette.text_primary);
                            if sel.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_select_folder = true;
                            }
                            let (scan_rect, scan) = ui.allocate_exact_size(vec2(126.0, 36.0), Sense::click());
                            let s_fb = widgets::button_feedback(ui, &scan, scan_rect.center(), 34.0, palette.accent);
                            let ds = Rect::from_center_size(scan_rect.center(), scan_rect.size() * s_fb);
                            ui.painter().rect_filled(ds, ds.height() * 0.5, Color32::from_white_alpha(if scan.hovered() { 26 } else { 14 }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ds.min.x + 22.0 * s_fb, ds.center().y), vec2(14.0, 14.0) * s_fb), Icon::Folder, palette.text_primary);
                            ui.painter().text(pos2(ds.min.x + 38.0 * s_fb, ds.center().y), Align2::LEFT_CENTER, "Rescan files", FontId::new(13.0 * s_fb, widgets::semibold()), palette.text_primary);
                            if scan.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_rescan_local = true;
                            }
                        }
                    });
                });
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let header_h = if active_playlist.is_some() { 92.0 } else { 64.0 };
                let (rect, _) = ui.allocate_exact_size(vec2(w, header_h), Sense::hover());
                let text_x = if let Some(pl) = active_playlist {
                    let art_r = Rect::from_min_size(rect.min, vec2(88.0, 88.0));
                    let custom_key = format!("playlist:{}", pl.id);
                    let collage = covers.collage_for_tracks(&pl.tracks);
                    if let Some(tex) = covers.get(&custom_key) {
                        widgets::artwork(ui, art_r, Some(tex), 14.0, palette.bg_card);
                    } else if !collage.is_empty() {
                        widgets::artwork_collage(ui, art_r, &collage, 14.0, palette.bg_card);
                    } else {
                        widgets::artwork(ui, art_r, None, 14.0, palette.bg_card);
                    }
                    rect.min.x + 108.0
                } else {
                    rect.min.x
                };

                let title_y = if active_playlist.is_some() { rect.min.y + 30.0 } else { rect.min.y + 18.0 };
                let stats_y = if active_playlist.is_some() { rect.min.y + 62.0 } else { rect.min.y + 50.0 };
                {
                    let painter = ui.painter();
                    painter.text(pos2(text_x, title_y), Align2::LEFT_CENTER, title, FontId::new(30.0, widgets::bold()), palette.text_primary);
                    painter.text(
                        pos2(text_x, stats_y),
                        Align2::LEFT_CENTER,
                        format!("{} songs  ·  {} min", tracks.len(), mins),
                        FontId::proportional(13.5),
                        palette.text_secondary,
                    );
                }

                let btn_y = rect.center().y - 19.0;
                let mut right_cursor = rect.max.x;

                if is_local_view {
                    let scan_rect = Rect::from_min_size(pos2(right_cursor - 136.0, btn_y), vec2(136.0, 38.0));
                    right_cursor = scan_rect.min.x - 10.0;
                    let scan = ui.interact(scan_rect, ui.id().with("lib_scan"), Sense::click());
                    let s_fb = widgets::button_feedback(ui, &scan, scan_rect.center(), 36.0, palette.accent);
                    let ds = Rect::from_center_size(scan_rect.center(), scan_rect.size() * s_fb);
                    ui.painter().rect_filled(ds, ds.height() * 0.5, Color32::from_white_alpha(if scan.hovered() { 26 } else { 14 }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ds.min.x + 26.0 * s_fb, ds.center().y), vec2(15.0, 15.0) * s_fb), Icon::Folder, palette.text_primary);
                    ui.painter().text(pos2(ds.min.x + 42.0 * s_fb, ds.center().y), Align2::LEFT_CENTER, "Rescan files", FontId::new(13.5 * s_fb, widgets::semibold()), palette.text_primary);
                    if scan.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_rescan_local = true;
                    }

                    let sel_rect = Rect::from_min_size(pos2(right_cursor - 138.0, btn_y), vec2(138.0, 38.0));
                    right_cursor = sel_rect.min.x - 10.0;
                    let sel = ui.interact(sel_rect, ui.id().with("lib_select_folder"), Sense::click());
                    let sf_fb = widgets::button_feedback(ui, &sel, sel_rect.center(), 36.0, palette.accent);
                    let dsf = Rect::from_center_size(sel_rect.center(), sel_rect.size() * sf_fb);
                    ui.painter().rect_filled(dsf, dsf.height() * 0.5, Color32::from_white_alpha(if sel.hovered() { 26 } else { 14 }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dsf.min.x + 24.0 * sf_fb, dsf.center().y), vec2(15.0, 15.0) * sf_fb), Icon::Folder, palette.text_primary);
                    ui.painter().text(pos2(dsf.min.x + 40.0 * sf_fb, dsf.center().y), Align2::LEFT_CENTER, "Select folder", FontId::new(13.5 * sf_fb, widgets::semibold()), palette.text_primary);
                    if sel.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_select_folder = true;
                    }
                } else if active_playlist.is_some() && !tracks.is_empty() {
                    let pre_rect = Rect::from_min_size(pos2(right_cursor - 120.0, btn_y), vec2(120.0, 38.0));
                    right_cursor = pre_rect.min.x - 10.0;
                    let pre = ui.interact(pre_rect, ui.id().with("lib_preload"), Sense::click());
                    let pr_fb = widgets::button_feedback(ui, &pre, pre_rect.center(), 36.0, palette.accent);
                    let dpr = Rect::from_center_size(pre_rect.center(), pre_rect.size() * pr_fb);
                    ui.painter().rect_filled(dpr, dpr.height() * 0.5, Color32::from_white_alpha(if pre.hovered() { 26 } else { 14 }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dpr.min.x + 24.0 * pr_fb, dpr.center().y), vec2(14.0, 14.0) * pr_fb), Icon::Disc, palette.text_primary);
                    ui.painter().text(pos2(dpr.min.x + 40.0 * pr_fb, dpr.center().y), Align2::LEFT_CENTER, "Preload", FontId::new(13.5 * pr_fb, widgets::semibold()), palette.text_primary);
                    if pre.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_preload_playlist = true;
                    }
                }

                let play_rect = Rect::from_min_size(pos2(right_cursor - 112.0, btn_y), vec2(112.0, 38.0));
                let play = ui.interact(play_rect, ui.id().with("lib_play"), Sense::click());
                let p_fb = widgets::button_feedback(ui, &play, play_rect.center(), 34.0, Color32::WHITE);
                let dp = Rect::from_center_size(play_rect.center(), play_rect.size() * p_fb);
                ui.painter().rect_filled(dp, dp.height() * 0.5, if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent });
                widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dp.min.x + 30.0 * p_fb, dp.center().y), vec2(12.0, 12.0) * p_fb), Icon::Play, Color32::WHITE);
                ui.painter().text(pos2(dp.min.x + 46.0 * p_fb, dp.center().y), Align2::LEFT_CENTER, "Play", FontId::new(14.0 * p_fb, widgets::semibold()), Color32::WHITE);
                if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = tracks.first().cloned();
                }
            });
        }

        ui.add_space(if compact { 16.0 } else { 22.0 });

        let num_w = if compact { 28.0 } else { 36.0 };
        let art_w = 40.0;
        let right_w = if compact { 118.0 } else { 136.0 };
        let flex = (w - num_w - art_w - right_w - 28.0).max(120.0);
        let title_w = if compact { flex } else { flex * 0.55 };
        let album_w = if compact { 0.0 } else { flex * 0.45 - 16.0 };
        let x_num = pad + 8.0;
        let x_art = x_num + num_w;
        let x_title = x_art + art_w + 12.0;
        let x_album = x_title + title_w + 16.0;

        if !compact {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                let painter = ui.painter();
                let y = rect.center().y;
                let ox = rect.min.x - pad;
                let f = FontId::new(11.5, widgets::semibold());
                painter.text(pos2(ox + x_num, y), Align2::LEFT_CENTER, "#", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_title, y), Align2::LEFT_CENTER, "TITLE", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_album, y), Align2::LEFT_CENTER, "ALBUM", f.clone(), palette.text_dim);
                widgets::paint_icon(painter, Rect::from_center_size(pos2(rect.max.x - 24.0, y), vec2(13.0, 13.0)), Icon::Clock, palette.text_dim);
                painter.line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)], Stroke::new(1.0_f32, palette.border));
            });
            ui.add_space(6.0);
        }

        if tracks.is_empty() {
            let (empty_title, empty_desc) = match title {
                "Liked Songs" => (
                    "No liked songs yet",
                    "Click the heart icon on any track or in the player bar to save favorites here.",
                ),
                "Recently Played" => (
                    "Nothing played yet",
                    "Any track you play from Search, Explore, or your library shows up here automatically.",
                ),
                "Local Files" => (
                    "No local audio files found",
                    "Click Rescan files above to index MP3, FLAC, WAV, OGG, or M4A tracks from your music folder.",
                ),
                "Playlists" => (
                    "No playlists created yet",
                    "Click + next to Playlists in the sidebar, or import a playlist from Transfer.",
                ),
                "Artists" => (
                    "No artists in your library yet",
                    "Play, like, or import tracks to see your saved artists organized here.",
                ),
                _ => (
                    "This playlist is empty",
                    "Right-click any song in Search or Explore and choose Add to playlist to populate it.",
                ),
            };
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(empty_title).family(widgets::semibold()).size(17.0).color(palette.text_primary));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(empty_desc).size(13.5).color(palette.text_secondary));
            });
        }

        for (idx, track) in tracks.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, if compact { 64.0 } else { 56.0 }), Sense::click());
                let ox = rect.min.x - pad;
                let y = rect.center().y;
                let hovered = resp.hovered();
                let is_current = current_track_id.map_or(false, |id| id == track.id);

                if is_current {
                    widgets::glass_surface(
                        ui.painter(),
                        rect,
                        if palette.is_liquid { 14.0 } else { 10.0 },
                        true,
                        palette.is_liquid,
                        widgets::with_alpha(palette.accent, 24),
                        widgets::with_alpha(palette.accent, 64),
                    );
                    let bar = Rect::from_min_max(pos2(rect.min.x, rect.min.y + 12.0), pos2(rect.min.x + 3.0, rect.max.y - 12.0));
                    ui.painter().rect_filled(bar, 2.0, palette.accent);
                } else if hovered {
                    widgets::glass_surface(
                        ui.painter(),
                        rect,
                        if palette.is_liquid { 14.0 } else { 10.0 },
                        true,
                        palette.is_liquid,
                        Color32::from_white_alpha(10),
                        Color32::TRANSPARENT,
                    );
                } else if palette.is_liquid {
                    widgets::glass_surface(ui.painter(), rect, 14.0, false, true, Color32::TRANSPARENT, Color32::TRANSPARENT);
                }

                if hovered {
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 5.0, y), vec2(11.0, 11.0)), Icon::Play, palette.text_primary);
                } else if is_current {
                    widgets::animated_equalizer(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 6.0, y), vec2(14.0, 14.0)), palette.accent, is_playing, time);
                } else {
                    ui.painter().text(pos2(ox + x_num, y), Align2::LEFT_CENTER, (idx + 1).to_string(), FontId::proportional(13.0), palette.text_dim);
                }

                let art_sz = if compact { 46.0 } else { 42.0 };
                let art = Rect::from_center_size(pos2(ox + x_art + art_w / 2.0, y), vec2(art_sz, art_sz));
                widgets::artwork(ui, art, covers.get_for_track(track), if compact { 8.0 } else { 7.0 }, palette.bg_card);

                let painter = ui.painter();
                let title_col = if is_current { palette.accent } else { palette.text_primary };
                widgets::text_fit(painter, pos2(ox + x_title, y - 18.0), title_w, &track.title, FontId::new(14.0, widgets::semibold()), title_col);
                widgets::text_fit(painter, pos2(ox + x_title, y + 1.0), title_w, &track.artist, FontId::proportional(12.5), palette.text_secondary);
                if !compact {
                    widgets::text_fit(painter, pos2(ox + x_album, y - 9.0), album_w, track.album.as_deref().unwrap_or("—"), FontId::proportional(13.0), palette.text_secondary);
                }

                let mins = track.duration as u64 / 60;
                let secs = track.duration as u64 % 60;
                painter.text(pos2(rect.max.x - 12.0, y), Align2::RIGHT_CENTER, format!("{}:{:02}", mins, secs), FontId::proportional(13.0), palette.text_dim);

                let dots_c = pos2(rect.max.x - 62.0, y);
                let dots_clicked = widgets::track_dots_button(
                    ui,
                    dots_c,
                    ui.id().with(("lib_dots", idx)),
                    hovered,
                    compact,
                    palette.text_dim,
                    palette.text_primary,
                    track,
                    playlists,
                    on_track_action,
                );

                let heart_c = pos2(rect.max.x - 94.0, y);
                let heart_rect = Rect::from_center_size(heart_c, vec2(30.0, 30.0));
                let heart = ui.interact(heart_rect, ui.id().with(("lib_heart", idx)), Sense::click());
                let h_fb = widgets::button_feedback(ui, &heart, heart_c, 18.0, palette.accent);
                if track.liked || hovered || heart.hovered() || compact {
                    if heart.hovered() {
                        ui.painter().circle_filled(heart_c, 14.0 * h_fb, Color32::from_white_alpha(18));
                    }
                    let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                    let col = if track.liked { palette.accent } else if heart.hovered() { palette.text_primary } else { palette.text_dim };
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(heart_c, vec2(15.0, 15.0) * h_fb), icon, col);
                }
                widgets::track_context_menu(&resp, track, playlists, on_track_action);
                if heart.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_toggle_like = Some(track.id.clone());
                } else if !dots_clicked && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = Some(track.clone());
                }
            });
        }

        ui.add_space(48.0);
    });
}
