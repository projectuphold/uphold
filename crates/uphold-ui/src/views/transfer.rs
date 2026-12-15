use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::path::PathBuf;
use uphold_core::models::Track;
use uphold_transfer::{TransferEngine, TransferSession};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon, PlatformBadge};

const PAD: f32 = 40.0;

#[allow(clippy::too_many_arguments)]
pub fn render_transfer_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    covers: &CoverManager,
    transfer_url: &mut String,
    transfer_session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let full = ui.max_rect();
    let time = ui.input(|i| i.time);
    let pulse = (time * 1.1).sin() as f32 * 0.1 + 0.9;
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.38, full.min.y - 40.0),
        full.width().max(600.0) * 0.54 * pulse,
        widgets::with_alpha(palette.accent, (32.0 * pulse) as u8),
    );

    let selected_file_id = egui::Id::new("transfer_selected_file_path");
    let mut selected_file: Option<PathBuf> = ui.ctx().data_mut(|d| d.get_temp(selected_file_id).flatten());
    if let Some(picked_str) = uphold_core::media_bridge::pop_picked_playlist_file() {
        let picked = PathBuf::from(picked_str);
        selected_file = Some(picked.clone());
        trigger_file_import(&picked, transfer_session, status_message, existing_library);
    }

    let detected_platform = PlatformBadge::from_url(transfer_url);

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let is_mobile = ui.available_width() < 640.0;
        let pad = if is_mobile { 20.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(260.0);
        ui.add_space(28.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Import Playlist")
                            .family(widgets::bold())
                            .size(if is_mobile { 24.0 } else { 28.0 })
                            .color(palette.text_primary),
                    );
                    ui.add_space(10.0);
                    let (badge_rect, _) = ui.allocate_exact_size(vec2(96.0, 24.0), Sense::hover());
                    let badge_bg = if palette.is_liquid {
                        Color32::from_rgba_unmultiplied(12, 20, 42, 165)
                    } else {
                        widgets::with_alpha(palette.accent, 30)
                    };
                    let badge_fg = if palette.is_liquid {
                        Color32::from_rgb(215, 245, 255)
                    } else {
                        palette.accent
                    };
                    ui.painter().rect_filled(badge_rect, 12.0, badge_bg);
                    ui.painter().rect_stroke(badge_rect, 12.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 110)));
                    ui.painter().text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        "LINK & FILE",
                        FontId::new(10.0, widgets::semibold()),
                        badge_fg,
                    );
                });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Bring playlists from Spotify, Apple Music, Amazon Music, Deezer, TIDAL, YouTube, SoundCloud, Bandcamp, Audiomack, Qobuz, or local files.")
                        .size(if is_mobile { 12.5 } else { 13.5 })
                        .color(palette.text_secondary),
                );
                ui.add_space(14.0);

                // Supported platforms bar with official app logos
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for kind in [
                        PlatformBadge::Spotify,
                        PlatformBadge::AppleMusic,
                        PlatformBadge::AmazonMusic,
                        PlatformBadge::Deezer,
                        PlatformBadge::Tidal,
                        PlatformBadge::YouTube,
                        PlatformBadge::SoundCloud,
                        PlatformBadge::Bandcamp,
                        PlatformBadge::Audiomack,
                        PlatformBadge::Qobuz,
                        PlatformBadge::File,
                    ] {
                        let highlighted = detected_platform == Some(kind);
                        let lbl = if kind == PlatformBadge::File {
                            ".uphold / .m3u / .csv"
                        } else {
                            kind.label()
                        };
                        let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(11.5, widgets::semibold()), palette.text_primary).size().x);
                        let (r, _) = ui.allocate_exact_size(vec2(tw + 38.0, 30.0), Sense::hover());
                        if palette.is_liquid {
                            crate::liquid_glass::paint_liquid_group(
                                ui.painter(),
                                r,
                                &[crate::liquid_glass::GlassPrim::pill(r)],
                                0.0,
                                highlighted,
                                0.0,
                            );
                            ui.painter().rect_filled(
                                r,
                                15.0,
                                if highlighted {
                                    widgets::with_alpha(kind.brand_color(), 78)
                                } else {
                                    Color32::from_rgba_unmultiplied(10, 14, 28, 76)
                                },
                            );
                        } else {
                            ui.painter().rect_filled(
                                r,
                                15.0,
                                if highlighted {
                                    widgets::with_alpha(kind.brand_color(), 42)
                                } else {
                                    Color32::from_white_alpha(10)
                                },
                            );
                            ui.painter().rect_stroke(
                                r,
                                15.0,
                                Stroke::new(1.0_f32, if highlighted { kind.brand_color() } else { palette.border }),
                            );
                        }
                        let icon_r = Rect::from_center_size(pos2(r.min.x + 16.0, r.center().y), vec2(17.0, 17.0));
                        widgets::paint_platform_logo(ui, icon_r, kind, covers);
                        ui.painter().text(
                            pos2(r.min.x + 30.0, r.center().y),
                            Align2::LEFT_CENTER,
                            lbl,
                            FontId::new(11.5, widgets::semibold()),
                            if highlighted { Color32::WHITE } else { palette.text_primary },
                        );
                    }
                });
            });
        });

        ui.add_space(20.0);

        let side_by_side = w >= 680.0;
        let gap = if palette.is_liquid { 20.0 } else { 18.0 };
        let card_w = if side_by_side { (w - gap) * 0.5 } else { w };
        let card_h = if is_mobile { 268.0 } else { 276.0 };

        if side_by_side {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (row_rect, _) = ui.allocate_exact_size(vec2(w, card_h), Sense::hover());
                let left_rect = Rect::from_min_size(row_rect.min, vec2(card_w, card_h));
                let right_rect = Rect::from_min_size(pos2(row_rect.max.x - card_w, row_rect.min.y), vec2(card_w, card_h));
                let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
                render_paste_link_card(&mut left_ui, palette, covers, card_w, card_h, transfer_url, detected_platform, transfer_session, is_fetching, status_message, existing_library, on_commit_transfer);
                let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
                render_load_file_card(&mut right_ui, palette, covers, card_w, card_h, &mut selected_file, transfer_session, status_message, existing_library, on_commit_transfer);
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                render_paste_link_card(ui, palette, covers, card_w, card_h, transfer_url, detected_platform, transfer_session, is_fetching, status_message, existing_library, on_commit_transfer);
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                render_load_file_card(ui, palette, covers, card_w, card_h, &mut selected_file, transfer_session, status_message, existing_library, on_commit_transfer);
            });
        }

        if let Some(msg) = status_message {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                if palette.is_liquid {
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        rect,
                        &[crate::liquid_glass::GlassPrim::rounded(rect, 12.0)],
                        0.0,
                        false,
                        0.0,
                    );
                    ui.painter().rect_filled(rect, 12.0, Color32::from_rgba_unmultiplied(10, 14, 28, 120));
                } else {
                    ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha(12));
                    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0_f32, palette.border));
                }
                widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(rect.min.x + 18.0, rect.center().y), vec2(13.0, 13.0)), Icon::Note, palette.accent);
                widgets::text_fit(
                    ui.painter(),
                    pos2(rect.min.x + 34.0, rect.center().y - 7.5),
                    (w - 48.0).max(120.0),
                    msg,
                    FontId::new(12.5, widgets::semibold()),
                    palette.text_primary,
                );
            });
        }

        ui.add_space(20.0);

        if let Some(session) = transfer_session {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let stack_banner = is_mobile || w < 560.0;
                let banner_h = if stack_banner { 138.0 } else { 92.0 };
                let (card_rect, _) = ui.allocate_exact_size(vec2(w, banner_h), Sense::hover());
                if palette.is_liquid {
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        card_rect,
                        &[crate::liquid_glass::GlassPrim::rounded(card_rect, 18.0)],
                        0.0,
                        true,
                        0.0,
                    );
                    ui.painter().rect_filled(card_rect, 18.0, Color32::from_rgba_unmultiplied(10, 14, 28, 92));
                } else {
                    ui.painter().rect_filled(card_rect, 14.0, palette.bg_surface);
                    ui.painter().rect_stroke(card_rect, 14.0, Stroke::new(1.0_f32, palette.border_light));
                }

                let selected_cnt = session.items.iter().filter(|i| i.is_confirmed).count();
                let info = format!(
                    "Source: {}  ·  {}/{} tracks selected",
                    session.platform.label(),
                    selected_cnt,
                    session.total_count()
                );

                let save_rect = if stack_banner {
                    let tx_w = (w - 36.0).max(120.0);
                    widgets::text_fit(
                        ui.painter(),
                        pos2(card_rect.min.x + 18.0, card_rect.min.y + 16.0),
                        tx_w,
                        &session.playlist_title,
                        FontId::new(19.5, widgets::bold()),
                        palette.text_primary,
                    );
                    widgets::text_fit(
                        ui.painter(),
                        pos2(card_rect.min.x + 18.0, card_rect.min.y + 44.0),
                        tx_w,
                        &info,
                        FontId::proportional(12.5),
                        palette.text_secondary,
                    );
                    Rect::from_min_size(pos2(card_rect.min.x + 18.0, card_rect.max.y - 52.0), vec2(tx_w, 38.0))
                } else {
                    let tx_w = (w - 252.0).max(140.0);
                    widgets::text_fit(
                        ui.painter(),
                        pos2(card_rect.min.x + 24.0, card_rect.min.y + 18.0),
                        tx_w,
                        &session.playlist_title,
                        FontId::new(22.0, widgets::bold()),
                        palette.text_primary,
                    );
                    widgets::text_fit(
                        ui.painter(),
                        pos2(card_rect.min.x + 24.0, card_rect.min.y + 50.0),
                        tx_w,
                        &info,
                        FontId::proportional(13.0),
                        palette.text_secondary,
                    );
                    Rect::from_min_size(pos2(card_rect.max.x - 214.0, card_rect.center().y - 20.0), vec2(192.0, 40.0))
                };

                let save = ui.interact(save_rect, ui.id().with("transfer_save"), Sense::click());
                let s_fb = widgets::button_feedback(ui, &save, save_rect.center(), 36.0, Color32::WHITE);
                let dsave = Rect::from_center_size(save_rect.center(), save_rect.size() * s_fb);
                let save_bg = if save.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.14) } else { palette.accent };
                ui.painter().rect_filled(dsave, 20.0 * s_fb, save_bg);
                ui.painter().text(
                    dsave.center(),
                    Align2::CENTER_CENTER,
                    "Continue · Save Playlist",
                    FontId::new(13.0 * s_fb, widgets::semibold()),
                    Color32::WHITE,
                );
                if save.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    commit_session(session, on_commit_transfer);
                }
            });

            ui.add_space(18.0);

            let check_w = 34.0;
            let flex = (w - check_w - if is_mobile { 20.0 } else { 40.0 }).max(180.0);
            let imp_w = if is_mobile { flex } else { flex * 0.56 };
            let match_w = if is_mobile { 0.0 } else { flex * 0.44 - 16.0 };
            let x_check = pad + 14.0;
            let x_imp = x_check + check_w + 10.0;
            let x_match = x_imp + imp_w + 16.0;

            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                let painter = ui.painter();
                let y = rect.center().y;
                let ox = rect.min.x - pad;
                let f = FontId::new(11.0, widgets::semibold());
                painter.text(pos2(ox + x_check, y), Align2::LEFT_CENTER, "SYNC", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_imp, y), Align2::LEFT_CENTER, "TRACK", f.clone(), palette.text_dim);
                if !is_mobile {
                    painter.text(pos2(ox + x_match, y), Align2::LEFT_CENTER, "ALBUM / SOURCE", f, palette.text_dim);
                }
                painter.line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)], Stroke::new(1.0_f32, palette.border));
            });

            ui.add_space(8.0);

            let row_gap = if palette.is_liquid { 6.0 } else { 2.0 };
            for (idx, item) in session.items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
                    let ox = rect.min.x - pad;
                    let y = rect.center().y;

                    if palette.is_liquid {
                        if resp.hovered() {
                            crate::liquid_glass::paint_liquid_group(
                                ui.painter(),
                                rect,
                                &[crate::liquid_glass::GlassPrim::rounded(rect, 14.0)],
                                0.0,
                                true,
                                0.0,
                            );
                        } else {
                            ui.painter().rect_filled(rect, 14.0, Color32::from_rgba_unmultiplied(12, 18, 36, 72));
                            ui.painter().rect_stroke(rect, 14.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(210, 236, 255, 28)));
                        }
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha(10));
                    }

                    let check_box_rect = Rect::from_center_size(pos2(ox + x_check + 8.0, y), vec2(20.0, 20.0));
                    let check_inter = ui.interact(check_box_rect, ui.id().with(("tr_check", idx)), Sense::click());
                    let chk_bg = if item.is_confirmed { palette.accent } else { Color32::from_white_alpha(16) };
                    ui.painter().rect_filled(check_box_rect, 6.0, chk_bg);
                    ui.painter().rect_stroke(check_box_rect, 6.0, Stroke::new(1.0_f32, if item.is_confirmed { palette.accent } else { palette.border }));
                    if item.is_confirmed {
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(check_box_rect.center(), vec2(11.0, 11.0)), Icon::Check, Color32::WHITE);
                    }
                    if check_inter.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        item.is_confirmed = !item.is_confirmed;
                    }

                    widgets::text_fit(ui.painter(), pos2(ox + x_imp, y - 16.0), imp_w, &item.imported.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                    widgets::text_fit(ui.painter(), pos2(ox + x_imp, y + 2.0), imp_w, &item.imported.artist, FontId::proportional(12.0), palette.text_secondary);

                    if !is_mobile {
                        let album_label = item
                            .imported
                            .album
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Stream Ready");
                        widgets::text_fit(ui.painter(), pos2(ox + x_match, y - 8.0), match_w, album_label, FontId::proportional(12.5), palette.text_secondary);
                    }
                });
                ui.add_space(row_gap);
            }
            ui.add_space(20.0);
        } else {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_max_width(w);
                    ui.label(
                        egui::RichText::new("Supported Sources & Link Formats")
                            .family(widgets::bold())
                            .size(16.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Public playlists from any of these platforms can be imported directly—just copy the share link and paste it above.")
                            .size(12.5)
                            .color(palette.text_secondary),
                    );
                    ui.add_space(14.0);

                    let guides = [
                        (PlatformBadge::Spotify, "Spotify Playlists", "open.spotify.com/playlist/...", "Extracts tracklist & album artwork automatically."),
                        (PlatformBadge::AppleMusic, "Apple Music", "music.apple.com/.../playlist/...", "Supports public Apple Music curated & user playlists."),
                        (PlatformBadge::AmazonMusic, "Amazon Music", "music.amazon.com/playlists/...", "Imports public Amazon Music playlists and albums."),
                        (PlatformBadge::Deezer, "Deezer Playlists", "deezer.com/playlist/...", "Fetches full Deezer playlists, albums & durations."),
                        (PlatformBadge::Tidal, "TIDAL Collections", "tidal.com/browse/playlist/...", "Resolves public TIDAL playlists & album releases."),
                        (PlatformBadge::YouTube, "YouTube & YT Music", "youtube.com/playlist?list=...", "Resolves full playlists & mixes via native yt-dlp."),
                        (PlatformBadge::SoundCloud, "SoundCloud Sets", "soundcloud.com/user/sets/...", "Imports public SoundCloud sets and repost collections."),
                        (PlatformBadge::Bandcamp, "Bandcamp Releases", "*.bandcamp.com/album/...", "Reads Bandcamp album releases directly via metadata."),
                        (PlatformBadge::Audiomack, "Audiomack Playlists", "audiomack.com/.../playlist/...", "Imports Audiomack mixes and curated playlists."),
                        (PlatformBadge::Qobuz, "Qobuz Playlists", "open.qobuz.com/playlist/...", "Reads public Qobuz playlists and album pages."),
                    ];
                    let cols = if is_mobile { 1 } else { 2 };
                    let g_gap = if palette.is_liquid { 16.0 } else { 14.0 };
                    let gw = if cols == 2 { (w - g_gap) * 0.5 } else { w };
                    for chunk in guides.chunks(cols) {
                        ui.horizontal(|ui| {
                            for (ci, &(kind, title, fmt, desc)) in chunk.iter().enumerate() {
                                if ci > 0 {
                                    ui.add_space(g_gap);
                                }
                                let (gr, _) = ui.allocate_exact_size(vec2(gw, 92.0), Sense::hover());
                                if palette.is_liquid {
                                    crate::liquid_glass::paint_liquid_group(
                                        ui.painter(),
                                        gr,
                                        &[crate::liquid_glass::GlassPrim::rounded(gr, 16.0)],
                                        0.0,
                                        false,
                                        0.0,
                                    );
                                    ui.painter().rect_filled(gr, 16.0, Color32::from_rgba_unmultiplied(10, 14, 28, 72));
                                } else {
                                    widgets::glass_surface(ui.painter(), gr, 14.0, false, false, palette.bg_card, palette.border);
                                }
                                widgets::paint_platform_logo(
                                    ui,
                                    Rect::from_center_size(pos2(gr.min.x + 26.0, gr.min.y + 28.0), vec2(22.0, 22.0)),
                                    kind,
                                    covers,
                                );
                                widgets::text_fit(ui.painter(), pos2(gr.min.x + 46.0, gr.min.y + 13.0), (gw - 62.0).max(80.0), title, FontId::new(14.0, widgets::bold()), palette.text_primary);
                                widgets::text_fit(ui.painter(), pos2(gr.min.x + 46.0, gr.min.y + 33.0), (gw - 62.0).max(80.0), fmt, FontId::new(11.5, egui::FontFamily::Monospace), palette.accent);
                                widgets::text_fit(ui.painter(), pos2(gr.min.x + 18.0, gr.min.y + 60.0), (gw - 36.0).max(80.0), desc, FontId::proportional(12.0), palette.text_secondary);
                            }
                        });
                        ui.add_space(g_gap);
                    }
                });
            });
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });

    ui.ctx().data_mut(|d| d.insert_temp(selected_file_id, selected_file));
}

fn commit_session(
    session: &TransferSession,
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let confirmed_tracks: Vec<Track> = session
        .items
        .iter()
        .filter(|i| i.is_confirmed)
        .filter_map(|i| i.matched_track.clone())
        .collect();
    *on_commit_transfer = Some((
        session.playlist_title.clone(),
        session.playlist_artwork_url.clone(),
        confirmed_tracks,
    ));
}

#[allow(clippy::too_many_arguments)]
fn render_paste_link_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    covers: &CoverManager,
    cw: f32,
    card_h: f32,
    transfer_url: &mut String,
    detected: Option<PlatformBadge>,
    transfer_session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
    paint_transfer_card_bg(ui, rect, palette);

    // Card header + detected platform pill
    ui.painter().text(
        pos2(rect.min.x + 22.0, rect.min.y + 28.0),
        Align2::LEFT_CENTER,
        "Import from Link",
        FontId::new(17.0, widgets::bold()),
        palette.text_primary,
    );
    if let Some(kind) = detected {
        let lbl = kind.label();
        let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(11.0, widgets::semibold()), Color32::WHITE).size().x);
        let pill_w = (tw + 38.0).max(96.0);
        let pill_r = Rect::from_min_size(pos2(rect.max.x - pill_w - 22.0, rect.min.y + 15.0), vec2(pill_w, 26.0));
        ui.painter().rect_filled(pill_r, 13.0, widgets::with_alpha(kind.brand_color(), 48));
        ui.painter().rect_stroke(pill_r, 13.0, Stroke::new(1.0_f32, kind.brand_color()));
        widgets::paint_platform_logo(ui, Rect::from_center_size(pos2(pill_r.min.x + 15.0, pill_r.center().y), vec2(15.0, 15.0)), kind, covers);
        ui.painter().text(pos2(pill_r.min.x + 28.0, pill_r.center().y), Align2::LEFT_CENTER, lbl, FontId::new(11.0, widgets::semibold()), Color32::WHITE);
    }

    // URL input box
    let input_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.min.y + 56.0), vec2(cw - 44.0, 44.0));
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            input_rect,
            &[crate::liquid_glass::GlassPrim::rounded(input_rect, 13.0)],
            0.0,
            false,
            0.0,
        );
        ui.painter().rect_filled(input_rect, 13.0, Color32::from_rgba_unmultiplied(10, 14, 28, 92));
    } else {
        ui.painter().rect_filled(input_rect, 12.0, Color32::from_white_alpha(12));
        ui.painter().rect_stroke(input_rect, 12.0, Stroke::new(1.0_f32, palette.border));
    }
    if let Some(kind) = detected {
        widgets::paint_platform_logo(
            ui,
            Rect::from_center_size(pos2(input_rect.min.x + 20.0, input_rect.center().y), vec2(18.0, 18.0)),
            kind,
            covers,
        );
    } else {
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(input_rect.min.x + 20.0, input_rect.center().y), vec2(16.0, 16.0)),
            Icon::Transfer,
            palette.accent,
        );
    }

    let paste_w = 58.0;
    let paste_rect = Rect::from_min_max(
        pos2(input_rect.max.x - paste_w - 6.0, input_rect.min.y + 7.0),
        pos2(input_rect.max.x - 6.0, input_rect.max.y - 7.0),
    );
    let edit_rect = Rect::from_min_max(
        pos2(input_rect.min.x + 38.0, input_rect.min.y + 9.0),
        pos2(paste_rect.min.x - 6.0, input_rect.max.y - 9.0),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(transfer_url)
            .hint_text(egui::RichText::new("Paste Spotify, Apple, Amazon, Deezer, TIDAL, YouTube... URL").color(palette.text_dim))
            .text_color(palette.text_primary)
            .font(FontId::proportional(13.0))
            .frame(false),
    );
    let paste_btn = ui.interact(paste_rect, ui.id().with("transfer_paste_btn"), Sense::click());
    ui.painter().rect_filled(
        paste_rect,
        9.0,
        if palette.is_liquid {
            Color32::from_rgba_unmultiplied(12, 20, 42, if paste_btn.hovered() { 200 } else { 155 })
        } else {
            Color32::from_white_alpha(if paste_btn.hovered() { 28 } else { 16 })
        },
    );
    ui.painter().text(paste_rect.center(), Align2::CENTER_CENTER, "Paste", FontId::new(11.5, widgets::semibold()), Color32::WHITE);
    if paste_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(clip) = uphold_core::media_bridge::read_android_clipboard() {
            *transfer_url = clip.trim().to_string();
        } else {
            resp.request_focus();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
    }
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        trigger_import(transfer_url, transfer_session, is_fetching, status_message, existing_library);
    }

    // Middle summary / instructions
    let info_rect = Rect::from_min_max(
        pos2(rect.min.x + 22.0, input_rect.max.y + 14.0),
        pos2(rect.max.x - 22.0, rect.max.y - 68.0),
    );
    ui.painter().rect_filled(
        info_rect,
        12.0,
        if palette.is_liquid { Color32::from_rgba_unmultiplied(8, 12, 24, 96) } else { Color32::from_white_alpha(7) },
    );
    ui.painter().rect_stroke(info_rect, 12.0, Stroke::new(1.0_f32, palette.border));

    let info_p = ui.painter().with_clip_rect(info_rect.shrink(4.0));
    if let Some(session) = transfer_session.as_ref() {
        widgets::text_fit(
            &info_p,
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 14.0),
            info_rect.width() - 28.0,
            &session.playlist_title,
            FontId::new(15.0, widgets::bold()),
            palette.text_primary,
        );
        widgets::text_fit(
            &info_p,
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 38.0),
            info_rect.width() - 28.0,
            &format!("{} · {} tracks fetched — ready to save", session.platform.label(), session.total_count()),
            FontId::proportional(12.5),
            palette.accent,
        );
    } else {
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 18.0),
            Align2::LEFT_CENTER,
            "Supported public playlist links",
            FontId::new(12.5, widgets::bold()),
            palette.text_primary,
        );
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 42.0),
            Align2::LEFT_CENTER,
            "1. Paste any public playlist URL above",
            FontId::proportional(12.0),
            palette.text_secondary,
        );
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 62.0),
            Align2::LEFT_CENTER,
            "2. Click Fetch Playlist, review tracks, then Continue",
            FontId::proportional(12.0),
            palette.text_secondary,
        );
    }

    // Bottom action button
    let btn_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.max.y - 54.0), vec2(cw - 44.0, 38.0));
    let has_url = !transfer_url.trim().is_empty();
    let url_changed = transfer_session
        .as_ref()
        .map(|s| s.source_url.trim() != transfer_url.trim())
        .unwrap_or(false);
    let ready_to_save = transfer_session.is_some() && !url_changed;
    let can_act = !*is_fetching && (ready_to_save || has_url);
    let btn_label = if *is_fetching {
        "Fetching..."
    } else if ready_to_save {
        "Continue · Save Playlist"
    } else {
        "Fetch Playlist"
    };
    let btn = ui.interact(btn_rect, ui.id().with("transfer_link_add_btn"), Sense::click());
    paint_card_action_btn(ui, btn_rect, &btn, btn_label, can_act, palette);
    if can_act && btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if ready_to_save {
            if let Some(session) = transfer_session.as_ref() {
                commit_session(session, on_commit_transfer);
            }
        } else {
            trigger_import(transfer_url, transfer_session, is_fetching, status_message, existing_library);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_load_file_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    covers: &CoverManager,
    cw: f32,
    card_h: f32,
    sel_file: &mut Option<PathBuf>,
    transfer_session: &mut Option<TransferSession>,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
    paint_transfer_card_bg(ui, rect, palette);

    ui.painter().text(
        pos2(rect.min.x + 22.0, rect.min.y + 28.0),
        Align2::LEFT_CENTER,
        "Import from File",
        FontId::new(17.0, widgets::bold()),
        palette.text_primary,
    );

    let pick_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.min.y + 56.0), vec2(cw - 44.0, 44.0));
    let pick = ui.interact(pick_rect, ui.id().with("transfer_select_file_btn"), Sense::click());
    let pf_fb = widgets::button_feedback(ui, &pick, pick_rect.center(), 32.0, palette.accent);
    let dpick = Rect::from_center_size(pick_rect.center(), pick_rect.size() * pf_fb);
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            dpick,
            &[crate::liquid_glass::GlassPrim::rounded(dpick, 13.0)],
            0.0,
            pick.hovered(),
            0.0,
        );
        ui.painter().rect_filled(dpick, 13.0, Color32::from_rgba_unmultiplied(10, 14, 28, if pick.hovered() { 70 } else { 96 }));
    } else {
        ui.painter().rect_filled(dpick, 12.0, Color32::from_white_alpha(if pick.hovered() { 20 } else { 12 }));
        ui.painter().rect_stroke(dpick, 12.0, Stroke::new(1.0_f32, palette.border_light));
    }
    widgets::paint_platform_logo(
        ui,
        Rect::from_center_size(pos2(dpick.min.x + 22.0 * pf_fb, dpick.center().y), vec2(18.0, 18.0) * pf_fb),
        PlatformBadge::File,
        covers,
    );
    let file_label = sel_file
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Choose playlist file (.uphold, .json, .m3u, .csv)");
    widgets::text_fit(
        ui.painter(),
        pos2(dpick.min.x + 40.0 * pf_fb, dpick.center().y - 7.5),
        (cw - 94.0).max(80.0),
        file_label,
        FontId::new(13.0 * pf_fb, widgets::semibold()),
        if sel_file.is_some() { palette.text_primary } else { palette.text_secondary },
    );
    if pick.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(picked) = pick_playlist_file() {
            *sel_file = Some(picked.clone());
            trigger_file_import(&picked, transfer_session, status_message, existing_library);
        }
    }

    let info_rect = Rect::from_min_max(
        pos2(rect.min.x + 22.0, pick_rect.max.y + 14.0),
        pos2(rect.max.x - 22.0, rect.max.y - 68.0),
    );
    ui.painter().rect_filled(
        info_rect,
        12.0,
        if palette.is_liquid { Color32::from_rgba_unmultiplied(8, 12, 24, 96) } else { Color32::from_white_alpha(7) },
    );
    ui.painter().rect_stroke(info_rect, 12.0, Stroke::new(1.0_f32, palette.border));

    let info_p = ui.painter().with_clip_rect(info_rect.shrink(4.0));
    if let Some(session) = transfer_session.as_ref() {
        widgets::text_fit(
            &info_p,
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 14.0),
            info_rect.width() - 28.0,
            &session.playlist_title,
            FontId::new(15.0, widgets::bold()),
            palette.text_primary,
        );
        widgets::text_fit(
            &info_p,
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 38.0),
            info_rect.width() - 28.0,
            &format!("{} tracks loaded — ready to save", session.total_count()),
            FontId::proportional(12.5),
            palette.accent,
        );
    } else {
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 18.0),
            Align2::LEFT_CENTER,
            "Supported file formats",
            FontId::new(12.5, widgets::bold()),
            palette.text_primary,
        );
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 42.0),
            Align2::LEFT_CENTER,
            "• .uphold & .json UPHOLD playlist exports",
            FontId::proportional(12.0),
            palette.text_secondary,
        );
        info_p.text(
            pos2(info_rect.min.x + 14.0, info_rect.min.y + 62.0),
            Align2::LEFT_CENTER,
            "• .m3u / .m3u8 & .csv tracklists from streaming apps",
            FontId::proportional(12.0),
            palette.text_secondary,
        );
    }

    let add_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.max.y - 54.0), vec2(cw - 44.0, 38.0));
    let can_add = transfer_session.is_some();
    let add_btn = ui.interact(add_rect, ui.id().with("transfer_file_add_btn"), Sense::click());
    paint_card_action_btn(ui, add_rect, &add_btn, if can_add { "Continue · Save Playlist" } else { "Select a file above" }, can_add, palette);
    if can_add && add_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(session) = transfer_session.as_ref() {
            commit_session(session, on_commit_transfer);
        }
    }
}

fn paint_transfer_card_bg(ui: &Ui, rect: Rect, palette: &ThemePalette) {
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            rect,
            &[crate::liquid_glass::GlassPrim::rounded(rect, 20.0)],
            0.0,
            false,
            0.0,
        );
        ui.painter().rect_filled(rect, 20.0, Color32::from_rgba_unmultiplied(10, 14, 28, 76));
    } else {
        widgets::glass_surface(ui.painter(), rect, 16.0, false, false, palette.bg_card, palette.border_light);
    }
}

fn paint_card_action_btn(ui: &Ui, rect: Rect, resp: &egui::Response, label: &str, enabled: bool, palette: &ThemePalette) {
    let fb = if enabled { widgets::button_feedback(ui, resp, rect.center(), 28.0, palette.accent) } else { 1.0 };
    let dr = Rect::from_center_size(rect.center(), rect.size() * fb);
    let bg = if enabled {
        if resp.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.14) } else { palette.accent }
    } else if palette.is_liquid {
        Color32::from_rgba_unmultiplied(12, 18, 36, 110)
    } else {
        Color32::from_white_alpha(12)
    };
    ui.painter().rect_filled(dr, 12.0, bg);
    if !enabled {
        ui.painter().rect_stroke(dr, 12.0, Stroke::new(1.0_f32, palette.border));
    }
    ui.painter().text(
        dr.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.5 * fb, widgets::semibold()),
        if enabled { Color32::WHITE } else { palette.text_dim },
    );
}

#[cfg(not(target_os = "android"))]
fn pick_playlist_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Playlist files", &["uphold", "json", "m3u", "m3u8", "csv"])
        .pick_file()
}

#[cfg(target_os = "android")]
fn pick_playlist_file() -> Option<PathBuf> {
    uphold_core::media_bridge::request_android_file_pick();
    None
}

fn trigger_import(
    url: &str,
    session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status: &mut Option<String>,
    library: &[Track],
) {
    let clean = url.trim();
    if clean.is_empty() {
        *status = Some("Please paste a valid playlist URL link".to_string());
        return;
    }

    *is_fetching = true;
    *status = Some("Extracting metadata and audio streams from link...".to_string());

    match TransferEngine::parse_url_with_artwork(clean) {
        Ok((title, artwork_url, platform, tracks)) => {
            let mut s = TransferEngine::match_tracks(&title, clean, platform, &tracks, library);
            s.playlist_artwork_url = artwork_url;
            *status = Some(format!("Fetched {} tracks from {}!", s.total_count(), platform.label()));
            *session = Some(s);
        }
        Err(e) => {
            *status = Some(format!("Transfer error: {}", e));
        }
    }
    *is_fetching = false;
}

fn trigger_file_import(
    path: &PathBuf,
    session: &mut Option<TransferSession>,
    status: &mut Option<String>,
    library: &[Track],
) {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("playlist.uphold");
    match std::fs::read_to_string(path) {
        Ok(content) => match TransferEngine::parse_playlist_file(name, &content, library) {
            Ok(s) => {
                *status = Some(format!("Loaded {} tracks from {}!", s.total_count(), name));
                *session = Some(s);
            }
            Err(e) => {
                *status = Some(format!("Import error: {}", e));
            }
        },
        Err(e) => {
            *status = Some(format!("Could not read file: {}", e));
        }
    }
}
