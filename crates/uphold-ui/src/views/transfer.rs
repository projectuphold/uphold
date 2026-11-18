use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::path::PathBuf;
use uphold_core::models::Track;
use uphold_transfer::{TransferEngine, TransferSession};
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

pub fn render_transfer_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    transfer_url: &mut String,
    transfer_session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.4, full.min.y - 40.0),
        full.width().max(600.0) * 0.55,
        widgets::with_alpha(palette.accent, 34),
    );

    let selected_file_id = egui::Id::new("transfer_selected_file_path");
    let mut selected_file: Option<PathBuf> = ui.ctx().data_mut(|d| d.get_temp(selected_file_id).flatten());
    if let Some(picked_str) = uphold_core::media_bridge::pop_picked_playlist_file() {
        let picked = PathBuf::from(picked_str);
        selected_file = Some(picked.clone());
        trigger_file_import(&picked, transfer_session, status_message, existing_library);
    }

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let is_mobile = ui.available_width() < 640.0;
        let pad = if is_mobile { 20.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(260.0);
        ui.add_space(if is_mobile { 28.0 } else { 28.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Playlist Transfer")
                            .family(widgets::bold())
                            .size(if is_mobile { 22.5 } else { 28.0 })
                            .color(palette.text_primary),
                    );
                    ui.add_space(8.0);
                    let (badge_rect, _) = ui.allocate_exact_size(vec2(98.0, 22.0), Sense::hover());
                    ui.painter().rect_filled(badge_rect, 11.0, Color32::from_white_alpha(14));
                    ui.painter().text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        "LINK & FILE",
                        FontId::new(9.5, widgets::semibold()),
                        palette.accent,
                    );
                });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Import a public playlist link or load an exported playlist file (.uphold, .json, .m3u, .csv).")
                        .size(if is_mobile { 12.5 } else { 13.5 })
                        .color(palette.text_secondary),
                );
            });
        });

        ui.add_space(22.0);

        let side_by_side = w >= 660.0;
        let gap = 24.0;
        let card_w = if side_by_side { (w - gap) * 0.5 } else { w };
        let card_h = if is_mobile {
            if transfer_session.is_some() {
                244.0
            } else {
                320.0
            }
        } else {
            (ui.available_height() - 120.0).clamp(360.0, 440.0)
        };

        if side_by_side {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (row_rect, _) = ui.allocate_exact_size(vec2(w, card_h), Sense::hover());
                let left_rect = Rect::from_min_size(row_rect.min, vec2(card_w, card_h));
                let right_rect = Rect::from_min_size(pos2(row_rect.max.x - card_w, row_rect.min.y), vec2(card_w, card_h));
                let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
                render_paste_link_card(&mut left_ui, palette, card_w, card_h, transfer_url, transfer_session, is_fetching, status_message, existing_library, on_commit_transfer);
                let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
                render_load_file_card(&mut right_ui, palette, card_w, card_h, &mut selected_file, transfer_session, status_message, existing_library, on_commit_transfer);
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                render_paste_link_card(ui, palette, card_w, card_h, transfer_url, transfer_session, is_fetching, status_message, existing_library, on_commit_transfer);
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                render_load_file_card(ui, palette, card_w, card_h, &mut selected_file, transfer_session, status_message, existing_library, on_commit_transfer);
            });
        }

        if let Some(msg) = status_message {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, 8.0, Color32::from_white_alpha(10));
                widgets::paint_icon(painter, Rect::from_center_size(pos2(rect.min.x + 18.0, rect.center().y), vec2(12.0, 12.0)), Icon::Note, palette.accent);
                widgets::text_fit(
                    painter,
                    pos2(rect.min.x + 34.0, rect.center().y - 7.5),
                    (w - 46.0).max(120.0),
                    msg,
                    FontId::new(12.5, widgets::semibold()),
                    palette.accent,
                );
            });
        }

        ui.add_space(20.0);

        if let Some(session) = transfer_session {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let stack_banner = is_mobile || w < 540.0;
                let banner_h = if stack_banner { 132.0 } else { 88.0 };
                let (card_rect, _) = ui.allocate_exact_size(vec2(w, banner_h), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect_filled(card_rect, 14.0, palette.bg_surface);
                painter.rect_stroke(card_rect, 14.0, Stroke::new(1.0_f32, palette.border_light));

                let info = format!(
                    "Source: {}  ·  {} tracks ready to import",
                    session.platform.label(),
                    session.total_count()
                );

                let save_rect = if stack_banner {
                    let tx_w = (w - 36.0).max(120.0);
                    widgets::text_fit(
                        &painter,
                        pos2(card_rect.min.x + 18.0, card_rect.min.y + 16.0),
                        tx_w,
                        &session.playlist_title,
                        FontId::new(19.5, widgets::bold()),
                        palette.text_primary,
                    );
                    widgets::text_fit(
                        &painter,
                        pos2(card_rect.min.x + 18.0, card_rect.min.y + 44.0),
                        tx_w,
                        &info,
                        FontId::proportional(12.5),
                        palette.text_secondary,
                    );
                    Rect::from_min_size(
                        pos2(card_rect.min.x + 18.0, card_rect.max.y - 52.0),
                        vec2(tx_w, 38.0),
                    )
                } else {
                    let tx_w = (w - 236.0).max(140.0);
                    widgets::text_fit(
                        &painter,
                        pos2(card_rect.min.x + 24.0, card_rect.min.y + 18.0),
                        tx_w,
                        &session.playlist_title,
                        FontId::new(22.0, widgets::bold()),
                        palette.text_primary,
                    );
                    widgets::text_fit(
                        &painter,
                        pos2(card_rect.min.x + 24.0, card_rect.min.y + 50.0),
                        tx_w,
                        &info,
                        FontId::proportional(13.0),
                        palette.text_secondary,
                    );
                    Rect::from_min_size(
                        pos2(card_rect.max.x - 200.0, card_rect.center().y - 20.0),
                        vec2(180.0, 40.0),
                    )
                };

                let save = ui.interact(save_rect, ui.id().with("transfer_save"), Sense::click());
                let s_fb = widgets::button_feedback(ui, &save, save_rect.center(), 36.0, Color32::WHITE);
                let dsave = Rect::from_center_size(save_rect.center(), save_rect.size() * s_fb);
                let save_bg = if save.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent };
                painter.rect_filled(dsave, 19.0 * s_fb, save_bg);
                let label_x = if stack_banner {
                    dsave.center().x - 46.0 * s_fb
                } else {
                    dsave.min.x + 42.0 * s_fb
                };
                widgets::paint_icon(
                    &painter,
                    Rect::from_center_size(pos2(label_x - 16.0 * s_fb, dsave.center().y), vec2(12.0, 12.0) * s_fb),
                    Icon::Plus,
                    Color32::WHITE,
                );
                painter.text(
                    pos2(label_x, dsave.center().y),
                    Align2::LEFT_CENTER,
                    "Save to Library",
                    FontId::new(13.5 * s_fb, widgets::semibold()),
                    Color32::WHITE,
                );
                if save.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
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
            });

            ui.add_space(20.0);

            let check_w = 34.0;
            let flex = (w - check_w - if is_mobile { 20.0 } else { 40.0 }).max(180.0);
            let imp_w = if is_mobile { flex } else { flex * 0.56 };
            let match_w = if is_mobile { 0.0 } else { flex * 0.44 - 16.0 };
            let x_check = pad + 12.0;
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

            ui.add_space(6.0);

            for (idx, item) in session.items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
                    let ox = rect.min.x - pad;
                    let y = rect.center().y;
                    let painter = ui.painter().clone();

                    if resp.hovered() {
                        painter.rect_filled(rect, 8.0, Color32::from_white_alpha(10));
                    }

                    let check_box_rect = Rect::from_center_size(pos2(ox + x_check + 8.0, y), vec2(20.0, 20.0));
                    let check_inter = ui.interact(check_box_rect, ui.id().with(("tr_check", idx)), Sense::click());
                    let chk_bg = if item.is_confirmed { palette.accent } else { Color32::from_white_alpha(14) };
                    painter.rect_filled(check_box_rect, 5.0, chk_bg);
                    painter.rect_stroke(check_box_rect, 5.0, Stroke::new(1.0_f32, if item.is_confirmed { palette.accent } else { palette.border }));
                    if item.is_confirmed {
                        painter.text(check_box_rect.center(), Align2::CENTER_CENTER, "✓", FontId::new(12.0, widgets::bold()), Color32::WHITE);
                    }
                    if check_inter.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        item.is_confirmed = !item.is_confirmed;
                    }

                    widgets::text_fit(&painter, pos2(ox + x_imp, y - 16.0), imp_w, &item.imported.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                    widgets::text_fit(&painter, pos2(ox + x_imp, y + 2.0), imp_w, &item.imported.artist, FontId::proportional(12.0), palette.text_secondary);

                    if !is_mobile {
                        let album_label = item
                            .imported
                            .album
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Stream Ready");
                        widgets::text_fit(&painter, pos2(ox + x_match, y - 8.0), match_w, album_label, FontId::proportional(12.5), palette.text_secondary);
                    }
                });
            }
            ui.add_space(20.0);
        }

        ui.add_space(48.0);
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
    cw: f32,
    card_h: f32,
    transfer_url: &mut String,
    transfer_session: &mut Option<TransferSession>,
    is_fetching: &mut bool,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
    let painter = ui.painter().clone();
    widgets::glass_surface(
        &painter,
        rect,
        if palette.is_liquid { 18.0 } else { 14.0 },
        false,
        palette.is_liquid,
        palette.bg_card,
        palette.border_light,
    );

    painter.text(
        pos2(rect.min.x + 22.0, rect.min.y + 28.0),
        Align2::LEFT_CENTER,
        "Paste Link",
        FontId::new(17.0, widgets::bold()),
        palette.text_primary,
    );

    let input_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.min.y + 52.0), vec2(cw - 44.0, 42.0));
    painter.rect_filled(input_rect, 12.0, Color32::from_white_alpha(10));
    painter.rect_stroke(input_rect, 12.0, Stroke::new(1.0_f32, palette.border));
    widgets::paint_icon(
        &painter,
        Rect::from_center_size(pos2(input_rect.min.x + 20.0, input_rect.center().y), vec2(16.0, 16.0)),
        Icon::Transfer,
        palette.accent,
    );

    let paste_w = 54.0;
    let paste_rect = Rect::from_min_max(
        pos2(input_rect.max.x - paste_w - 6.0, input_rect.min.y + 6.0),
        pos2(input_rect.max.x - 6.0, input_rect.max.y - 6.0),
    );
    let edit_rect = Rect::from_min_max(
        pos2(input_rect.min.x + 38.0, input_rect.min.y + 7.0),
        pos2(paste_rect.min.x - 6.0, input_rect.max.y - 7.0),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(transfer_url)
            .hint_text(egui::RichText::new("Paste playlist URL...").color(palette.text_dim))
            .text_color(palette.text_primary)
            .font(FontId::proportional(13.0))
            .frame(false),
    );
    let paste_btn = ui.interact(paste_rect, ui.id().with("transfer_paste_btn"), Sense::click());
    painter.rect_filled(
        paste_rect,
        8.0,
        Color32::from_white_alpha(if paste_btn.hovered() { 26 } else { 14 }),
    );
    painter.text(
        paste_rect.center(),
        Align2::CENTER_CENTER,
        "Paste",
        FontId::new(11.5, widgets::semibold()),
        palette.text_primary,
    );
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

    let add_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.max.y - 54.0), vec2(cw - 44.0, 38.0));
    let info_rect = Rect::from_min_max(
        pos2(rect.min.x + 22.0, input_rect.max.y + 14.0),
        pos2(rect.max.x - 22.0, add_rect.min.y - 14.0),
    );
    painter.rect_filled(info_rect, 12.0, Color32::from_white_alpha(6));
    painter.rect_stroke(info_rect, 12.0, Stroke::new(1.0_f32, palette.border));

    let info_painter = painter.with_clip_rect(info_rect.shrink(4.0));
    if let Some(session) = transfer_session.as_ref() {
        widgets::text_fit(
            &info_painter,
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 14.0),
            info_rect.width() - 32.0,
            &session.playlist_title,
            FontId::new(15.0, widgets::bold()),
            palette.text_primary,
        );
        widgets::text_fit(
            &info_painter,
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 38.0),
            info_rect.width() - 32.0,
            &format!("{} · {} tracks ready", session.platform.label(), session.total_count()),
            FontId::proportional(12.5),
            palette.accent,
        );
    } else {
        info_painter.text(
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 18.0),
            Align2::LEFT_CENTER,
            "How Link Import works",
            FontId::new(13.0, widgets::bold()),
            palette.text_primary,
        );
        let steps = [
            "1. Paste a public Spotify, Apple Music, or YouTube link.",
            "2. Review or uncheck extracted tracks below.",
            "3. Tap Import, then Save to Library.",
        ];
        let step_w = (info_rect.width() - 32.0).max(100.0);
        let mut step_y = info_rect.min.y + 34.0;
        for step in &steps {
            let galley = info_painter.layout(
                (*step).to_string(),
                FontId::proportional(12.0),
                palette.text_secondary,
                step_w,
            );
            let gh = galley.size().y;
            info_painter.galley(pos2(info_rect.min.x + 16.0, step_y), galley, palette.text_secondary);
            step_y += gh + 6.0;
        }
    }

    let has_url = !transfer_url.trim().is_empty();
    let can_act = transfer_session.is_some() || has_url;
    let btn_label = if transfer_session.is_some() { "Add" } else { "Import" };
    let add_btn = ui.interact(add_rect, ui.id().with("transfer_link_add_btn"), Sense::click());
    let add_bg = if can_act {
        if add_btn.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent }
    } else {
        Color32::from_white_alpha(12)
    };
    let add_fg = if can_act { Color32::WHITE } else { palette.text_dim };
    painter.rect_filled(add_rect, 11.0, add_bg);
    painter.text(add_rect.center(), Align2::CENTER_CENTER, btn_label, FontId::new(13.5, widgets::semibold()), add_fg);
    if can_act && add_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(session) = transfer_session.as_ref() {
            commit_session(session, on_commit_transfer);
        } else {
            trigger_import(transfer_url, transfer_session, is_fetching, status_message, existing_library);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_load_file_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    cw: f32,
    card_h: f32,
    sel_file: &mut Option<PathBuf>,
    transfer_session: &mut Option<TransferSession>,
    status_message: &mut Option<String>,
    existing_library: &[Track],
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
    let painter = ui.painter().clone();
    widgets::glass_surface(
        &painter,
        rect,
        if palette.is_liquid { 18.0 } else { 14.0 },
        false,
        palette.is_liquid,
        palette.bg_card,
        palette.border_light,
    );

    painter.text(
        pos2(rect.min.x + 22.0, rect.min.y + 28.0),
        Align2::LEFT_CENTER,
        "Import File",
        FontId::new(17.0, widgets::bold()),
        palette.text_primary,
    );

    let pick_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.min.y + 52.0), vec2(cw - 44.0, 42.0));
    let pick = ui.interact(pick_rect, ui.id().with("transfer_select_file_btn"), Sense::click());
    let pf_fb = widgets::button_feedback(ui, &pick, pick_rect.center(), 32.0, palette.accent);
    let dpick = Rect::from_center_size(pick_rect.center(), pick_rect.size() * pf_fb);
    painter.rect_filled(
        dpick,
        12.0 * pf_fb,
        Color32::from_white_alpha(if pick.hovered() { 18 } else { 10 }),
    );
    painter.rect_stroke(dpick, 12.0 * pf_fb, Stroke::new(1.0_f32, palette.border_light));
    widgets::paint_icon(
        &painter,
        Rect::from_center_size(pos2(dpick.min.x + 20.0 * pf_fb, dpick.center().y), vec2(16.0, 16.0) * pf_fb),
        Icon::Folder,
        palette.accent,
    );
    let file_label = sel_file
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Select file (.uphold, .json, .m3u, .csv)");
    widgets::text_fit(
        &painter,
        pos2(dpick.min.x + 38.0 * pf_fb, dpick.center().y - 7.0),
        cw - 94.0,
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

    let add_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.max.y - 54.0), vec2(cw - 44.0, 38.0));
    let info_rect = Rect::from_min_max(
        pos2(rect.min.x + 22.0, pick_rect.max.y + 14.0),
        pos2(rect.max.x - 22.0, add_rect.min.y - 14.0),
    );
    painter.rect_filled(info_rect, 12.0, Color32::from_white_alpha(6));
    painter.rect_stroke(info_rect, 12.0, Stroke::new(1.0_f32, palette.border));

    let info_painter = painter.with_clip_rect(info_rect.shrink(4.0));
    if let Some(session) = transfer_session.as_ref() {
        widgets::text_fit(
            &info_painter,
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 14.0),
            info_rect.width() - 32.0,
            &session.playlist_title,
            FontId::new(15.0, widgets::bold()),
            palette.text_primary,
        );
        widgets::text_fit(
            &info_painter,
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 38.0),
            info_rect.width() - 32.0,
            &format!("{} tracks loaded", session.total_count()),
            FontId::proportional(12.5),
            palette.accent,
        );
    } else {
        info_painter.text(
            pos2(info_rect.min.x + 16.0, info_rect.min.y + 18.0),
            Align2::LEFT_CENTER,
            "Supported file formats",
            FontId::new(13.0, widgets::bold()),
            palette.text_primary,
        );
        let steps = [
            "• .uphold and .json UPHOLD playlist exports",
            "• .m3u / .m3u8 standard playlist files",
            "• .csv tracklists exported from streaming apps",
        ];
        let step_w = (info_rect.width() - 32.0).max(100.0);
        let mut step_y = info_rect.min.y + 34.0;
        for step in &steps {
            let galley = info_painter.layout(
                (*step).to_string(),
                FontId::proportional(12.0),
                palette.text_secondary,
                step_w,
            );
            let gh = galley.size().y;
            info_painter.galley(pos2(info_rect.min.x + 16.0, step_y), galley, palette.text_secondary);
            step_y += gh + 6.0;
        }
    }

    let can_add = transfer_session.is_some();
    let add_btn = ui.interact(add_rect, ui.id().with("transfer_file_add_btn"), Sense::click());
    let add_bg = if can_add {
        if add_btn.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent }
    } else {
        Color32::from_white_alpha(12)
    };
    let add_fg = if can_add { Color32::WHITE } else { palette.text_dim };
    painter.rect_filled(add_rect, 11.0, add_bg);
    painter.text(add_rect.center(), Align2::CENTER_CENTER, "Add", FontId::new(13.5, widgets::semibold()), add_fg);
    if can_add && add_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(session) = transfer_session.as_ref() {
            commit_session(session, on_commit_transfer);
        }
    }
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
            *status = Some(format!("Successfully imported {} tracks from {}!", s.total_count(), platform.label()));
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
