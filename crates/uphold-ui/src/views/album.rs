use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};
use uphold_core::models::{Album, Playlist, Track};

use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon, TrackAction};

#[allow(clippy::too_many_arguments)]
pub fn render_album_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    album: &Album,
    is_loading: bool,
    playlists: &[Playlist],
    covers: &CoverManager,
    currently_playing_id: Option<&str>,
    is_playing: bool,
    on_back: &mut bool,
    on_play_track: &mut Option<Track>,
    on_play_all: &mut Option<(Vec<Track>, bool)>,
    on_toggle_like: &mut Option<String>,
    on_track_action: &mut Option<TrackAction>,
    on_open_artist: &mut Option<String>,
) {
    let w_avail = ui.available_width();
    let compact = w_avail < 640.0;
    let pad = if compact { 16.0 } else { 32.0 };
    let w = (w_avail - pad * 2.0).max(200.0);

    egui::ScrollArea::vertical().id_salt("album_detail_scroll").show(ui, |ui| {
        ui.add_space(if compact { 12.0 } else { 20.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            let back_resp = ui.add(
                egui::Button::new(
                    egui::RichText::new(crate::i18n::t("← Back"))
                        .size(13.0)
                        .family(widgets::semibold())
                        .color(palette.text_secondary),
                )
                .fill(palette.bg_card)
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_white_alpha(20)))
                .rounding(16.0),
            );
            if back_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_back = true;
            }
        });

        ui.add_space(16.0);

        let art_sz = if compact { 120.0_f32 } else { 172.0_f32 };
        ui.horizontal(|ui| {
            ui.add_space(pad);
            let (art_rect, _) = ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::hover());
            let collage = covers.collage_for_tracks(&album.tracks);
            if let Some((m_id, m_sz)) = crate::apple_motion::current_album_motion(&album.title, &album.artist) {
                widgets::artwork_tex_id(ui, art_rect, m_id, m_sz, 12.0);
            } else if let Some(tex) = covers.get_for_album(album) {
                widgets::artwork(ui, art_rect, Some(tex), 12.0, palette.bg_card);
            } else if !collage.is_empty() {
                widgets::artwork_collage(ui, art_rect, &collage, 12.0, palette.bg_card);
            } else {
                widgets::artwork(ui, art_rect, None, 12.0, palette.bg_card);
            }

            ui.add_space(if compact { 14.0 } else { 24.0 });
            ui.vertical(|ui| {
                ui.add_space(if compact { 4.0 } else { 14.0 });
                let badge = if album.year.is_some() { "ALBUM" } else { "COLLECTION" };
                ui.label(
                    egui::RichText::new(badge)
                        .size(10.5)
                        .family(widgets::semibold())
                        .color(palette.accent),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&album.title)
                            .family(widgets::bold())
                            .size(if compact { 20.0 } else { 28.0 })
                            .color(palette.text_primary),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                let artist_resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&album.artist)
                            .family(widgets::semibold())
                            .size(if compact { 13.5 } else { 15.0 })
                            .color(palette.text_secondary),
                    )
                    .sense(Sense::click()),
                );
                if artist_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_open_artist = Some(album.artist.clone());
                }

                let track_cnt = album.tracks.len().max(album.track_count);
                let meta = match album.year {
                    Some(y) if track_cnt > 0 => format!("{} • {} songs", y, track_cnt),
                    Some(y) => y.to_string(),
                    None if track_cnt > 0 => format!("{} songs", track_cnt),
                    None => String::new(),
                };
                if !meta.is_empty() {
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(meta).size(12.0).color(palette.text_dim));
                }

                if !album.tracks.is_empty() {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let play_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new(crate::i18n::t("▶  Play All"))
                                    .size(13.0)
                                    .family(widgets::semibold())
                                    .color(Color32::WHITE),
                            )
                            .fill(palette.accent)
                            .rounding(18.0)
                            .min_size(vec2(106.0, 34.0)),
                        );
                        if play_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_play_all = Some((album.tracks.clone(), false));
                        }

                        ui.add_space(8.0);
                        let shuf_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new(crate::i18n::t("Shuffle"))
                                    .size(13.0)
                                    .family(widgets::semibold())
                                    .color(palette.text_primary),
                            )
                            .fill(palette.bg_card)
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_white_alpha(24)))
                            .rounding(18.0)
                            .min_size(vec2(88.0, 34.0)),
                        );
                        if shuf_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_play_all = Some((album.tracks.clone(), true));
                        }
                    });
                }
            });
        });

        ui.add_space(24.0);

        if is_loading && album.tracks.is_empty() {
            let (viz_r, _) = ui.allocate_exact_size(vec2(w_avail, 84.0), Sense::hover());
            widgets::render_visualizer_loader(ui.painter(), viz_r.center(), palette.accent, ui.input(|i| i.time), 0.85);
            ui.ctx().request_repaint();
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Loading album tracks...").size(12.5).color(palette.text_secondary));
            });
            return;
        }

        if album.tracks.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(egui::RichText::new("No tracks found for this album.").size(13.5).color(palette.text_secondary));
            });
            return;
        }

        for (idx, track) in album.tracks.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let row_h = if compact {
                    if widgets::is_compact_mode() { 48.0 } else { 58.0 }
                } else if widgets::is_compact_mode() {
                    44.0
                } else {
                    52.0
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
                let is_cur = currently_playing_id == Some(track.id.as_str());
                let hovered = resp.hovered();

                if hovered || is_cur {
                    let bg = if is_cur {
                        widgets::with_alpha(palette.accent, 22)
                    } else {
                        palette.bg_hover
                    };
                    ui.painter().rect_filled(rect, 8.0, bg);
                }

                let painter = ui.painter();
                let cy = rect.center().y;
                if is_cur && is_playing {
                    let eq = Rect::from_center_size(pos2(rect.min.x + 18.0, cy), vec2(14.0, 14.0));
                    widgets::animated_equalizer(painter, eq, palette.accent, true, ui.input(|i| i.time));
                } else {
                    painter.text(
                        pos2(rect.min.x + 18.0, cy),
                        Align2::CENTER_CENTER,
                        format!("{}", idx + 1),
                        FontId::proportional(12.5),
                        if is_cur { palette.accent } else { palette.text_dim },
                    );
                }

                let art_r = Rect::from_center_size(pos2(rect.min.x + 52.0, cy), vec2(38.0, 38.0));
                widgets::artwork(ui, art_r, covers.get_for_track(track), 6.0, palette.bg_card);

                let tx = art_r.max.x + 12.0;
                let right_w = 88.0_f32;
                let tw = (rect.max.x - right_w - tx).max(90.0);
                widgets::text_fit(
                    ui.painter(),
                    pos2(tx, cy - 16.0),
                    tw,
                    &track.title,
                    FontId::new(13.5, widgets::semibold()),
                    if is_cur { palette.accent } else { palette.text_primary },
                );
                widgets::text_fit(
                    ui.painter(),
                    pos2(tx, cy + 3.0),
                    tw,
                    &track.artist,
                    FontId::proportional(12.0),
                    palette.text_secondary,
                );

                let mins = track.duration as u64 / 60;
                let secs = track.duration as u64 % 60;
                let dur_str = format!("{}:{:02}", mins, secs);
                ui.painter().text(
                    pos2(rect.max.x - 42.0, cy),
                    Align2::RIGHT_CENTER,
                    dur_str,
                    FontId::proportional(12.0),
                    palette.text_dim,
                );

                let h_r = Rect::from_center_size(pos2(rect.max.x - 20.0, cy), vec2(28.0, 28.0));
                let h_resp = ui.interact(h_r, ui.id().with(("alb_trk_like", idx, &track.id)), Sense::click());
                let h_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                let h_col = if track.liked { palette.accent } else { palette.text_dim };
                widgets::paint_icon(ui.painter(), Rect::from_center_size(h_r.center(), vec2(15.0, 15.0)), h_icon, h_col);
                if h_resp.clicked() {
                    *on_toggle_like = Some(track.id.clone());
                }

                widgets::track_context_menu(&resp, track, playlists, on_track_action);

                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !h_resp.hovered() {
                    *on_play_track = Some(track.clone());
                }
            });
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}
