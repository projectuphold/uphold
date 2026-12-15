use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::views::library::render_library_view;
use crate::widgets::{self, Icon, TrackAction};
use egui::{self, Color32, FontId, Pos2, Rect, Sense, Ui, Vec2};
use uphold_core::models::{Playlist, Track};

pub enum PlaylistViewAction {
    None,
    Open(String),
    NewPlaylistModal,
    ImportPlaylist,
    Back,
    Create(String),
    Rename(String, String),
    ChangeCover(String),
    TogglePin(String),
    ToggleFavorite(String),
    Delete(String),
    PlayPlaylist(String),
    Preload(String),
    Export(String),
    Duplicate(String),
    RemoveDuplicates(String),
    Clear(String),
}

pub fn render_playlists_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    playlists: &[Playlist],
    selected_playlist_id: Option<&str>,
    covers: &CoverManager,
    cur_id: Option<&str>,
    is_playing: bool,
    on_play_track: &mut Option<Track>,
    on_toggle_like: &mut Option<String>,
    on_rescan_local: &mut bool,
    on_track_action: &mut Option<TrackAction>,
) -> PlaylistViewAction {
    let mut action = PlaylistViewAction::None;
    let is_mobile = ui.available_width() < 640.0;
    let pad_x = if is_mobile { 16.0 } else { 40.0 };

    let menu_pl_id_key = egui::Id::new("playlists_menu_target_id");
    let rename_target_key = egui::Id::new("playlists_rename_target_id");
    let rename_draft_key = egui::Id::new("playlists_rename_draft");
    let press_id_key = egui::Id::new("playlists_press_id");
    let press_start_key = egui::Id::new("playlists_press_start");
    let press_fired_key = egui::Id::new("playlists_press_fired");

    let mut menu_pl_id = ui.ctx().data_mut(|d| d.get_temp::<Option<String>>(menu_pl_id_key).flatten());
    let mut rename_target = ui.ctx().data_mut(|d| d.get_temp::<Option<String>>(rename_target_key).flatten());
    let mut rename_draft = ui.ctx().data_mut(|d| d.get_temp::<String>(rename_draft_key).unwrap_or_default());

    if let Some(sel_id) = selected_playlist_id {
        if let Some(pl) = playlists.iter().find(|p| p.id == sel_id) {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(pad_x);
                if widgets::pill_button(
                    ui,
                    ui.id().with("pl_back_btn"),
                    "← My playlists",
                    Vec2::new(118.0, 32.0),
                    16.0,
                    egui::Color32::from_white_alpha(16),
                    palette.text_primary,
                    palette.accent,
                    false,
                    true,
                )
                .clicked()
                {
                    action = PlaylistViewAction::Back;
                }
                ui.add_space(8.0);
                if !pl.tracks.is_empty()
                    && widgets::pill_button(
                        ui,
                        ui.id().with("pl_play_all_btn"),
                        "▶ Play All",
                        Vec2::new(96.0, 32.0),
                        16.0,
                        palette.accent,
                        Color32::WHITE,
                        Color32::WHITE,
                        true,
                        true,
                    )
                    .clicked()
                {
                    action = PlaylistViewAction::PlayPlaylist(pl.id.clone());
                }
                ui.add_space(8.0);
                if widgets::pill_button(
                    ui,
                    ui.id().with("pl_dots_btn"),
                    "•••",
                    Vec2::new(38.0, 32.0),
                    16.0,
                    egui::Color32::from_white_alpha(16),
                    palette.text_primary,
                    palette.accent,
                    false,
                    true,
                )
                .clicked()
                {
                    menu_pl_id = Some(pl.id.clone());
                }
            });

            let mut unused_folder = false;
            let mut preload_clicked = false;
            render_library_view(
                ui,
                &pl.title,
                palette,
                &pl.tracks,
                playlists,
                covers,
                cur_id,
                is_playing,
                on_play_track,
                on_toggle_like,
                on_rescan_local,
                on_track_action,
                Some(pl),
                &mut unused_folder,
                &mut preload_clicked,
            );
            if preload_clicked {
                action = PlaylistViewAction::Preload(pl.id.clone());
            }

            render_playlist_modals(
                ui,
                palette,
                playlists,
                covers,
                &mut menu_pl_id,
                &mut rename_target,
                &mut rename_draft,
                &mut action,
            );
            ui.ctx().data_mut(|d| {
                d.insert_temp(menu_pl_id_key, menu_pl_id);
                d.insert_temp(rename_target_key, rename_target);
                d.insert_temp(rename_draft_key, rename_draft);
            });
            return action;
        }
    }

    egui::ScrollArea::vertical()
        .id_salt("my_playlists_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(if is_mobile { 16.0 } else { 28.0 });
            ui.horizontal(|ui| {
                ui.add_space(pad_x);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::t("My playlists"))
                            .family(widgets::bold())
                            .size(if is_mobile { 26.0 } else { 32.0 })
                            .color(palette.text_primary),
                    );
                    let sub_hint = if is_mobile {
                        format!(
                            "{} playlist{} · Hold for options",
                            playlists.len(),
                            if playlists.len() == 1 { "" } else { "s" }
                        )
                    } else {
                        format!(
                            "{} playlist{} · Hold or right-click for options",
                            playlists.len(),
                            if playlists.len() == 1 { "" } else { "s" }
                        )
                    };
                    ui.label(
                        egui::RichText::new(sub_hint)
                            .size(12.5)
                            .color(palette.text_secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(pad_x);
                    if widgets::pill_button(
                        ui,
                        ui.id().with("pl_new_btn"),
                        "+ New Playlist",
                        Vec2::new(124.0, 34.0),
                        18.0,
                        palette.accent,
                        Color32::WHITE,
                        Color32::WHITE,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        action = PlaylistViewAction::NewPlaylistModal;
                    }
                });
            });

            ui.add_space(18.0);

            let avail_w = (ui.available_width() - pad_x * 2.0).max(200.0);
            let cols = if is_mobile {
                2usize
            } else {
                ((avail_w / 205.0).floor() as usize).clamp(2, 5)
            };
            let gap = if is_mobile { 14.0 } else { 20.0 };
            let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(120.0);
            let cover_sz = card_w - 20.0;
            let card_h = cover_sz + 64.0;

            if playlists.is_empty() {
                if is_mobile {
                    ui.horizontal(|ui| {
                        ui.add_space(pad_x);
                        if render_import_playlist_card(ui, palette, card_w, card_h, cover_sz) {
                            action = PlaylistViewAction::ImportPlaylist;
                        }
                    });
                    ui.add_space(120.0);
                    return;
                }
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    ui.label(
                        egui::RichText::new("No playlists yet. Tap + New Playlist to create one.")
                            .size(14.0)
                            .color(palette.text_secondary),
                    );
                });
                ui.add_space(100.0);
                return;
            }

            let mut active_press_id = ui.ctx().data_mut(|d| d.get_temp::<Option<String>>(press_id_key).flatten());
            let mut press_start = ui.ctx().data_mut(|d| d.get_temp::<f64>(press_start_key).unwrap_or(0.0));
            let mut press_fired = ui.ctx().data_mut(|d| d.get_temp::<bool>(press_fired_key).unwrap_or(false));
            let now = ui.input(|i| i.time);
            let pointer_down = ui.input(|i| i.pointer.primary_down());
            if !pointer_down {
                active_press_id = None;
                press_fired = false;
            }

            for row in playlists.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    for (ci, pl) in row.iter().enumerate() {
                        if ci > 0 {
                            ui.add_space(gap);
                        }
                        let (card_rect, resp) = ui.allocate_exact_size(
                            Vec2::new(card_w, card_h),
                            Sense::click(),
                        );
                        if resp.is_pointer_button_down_on() {
                            if active_press_id.as_deref() != Some(pl.id.as_str()) {
                                active_press_id = Some(pl.id.clone());
                                press_start = now;
                                press_fired = false;
                            } else if !press_fired && now - press_start >= 1.15 {
                                press_fired = true;
                                menu_pl_id = Some(pl.id.clone());
                            }
                            ui.ctx().request_repaint();
                        }
                        if resp.secondary_clicked() {
                            menu_pl_id = Some(pl.id.clone());
                        }
                        if resp.clicked() && !press_fired && menu_pl_id.is_none() {
                            action = PlaylistViewAction::Open(pl.id.clone());
                        }

                        let holding_this = active_press_id.as_deref() == Some(pl.id.as_str()) && pointer_down;
                        let elapsed = if holding_this { (now - press_start).max(0.0) } else { 0.0 };
                        let hold_active = holding_this && elapsed >= 0.35;
                        let hold_prog = if hold_active {
                            ((elapsed - 0.35) / 0.80).clamp(0.0, 1.0) as f32
                        } else {
                            0.0
                        };
                        let press_t = ui.ctx().animate_bool_with_time(
                            ui.id().with(("pl_card_prs", &pl.id)),
                            holding_this,
                            0.10,
                        );
                        let hovered = resp.hovered();
                        let draw_rect = card_rect.shrink(press_t * 3.0);
                        let bg = if hovered || hold_active {
                            palette.bg_hover
                        } else {
                            palette.bg_card
                        };
                        let p = ui.painter();
                        widgets::glass_surface(
                            p,
                            draw_rect,
                            if palette.is_liquid { 18.0 } else { 14.0 },
                            hovered || hold_active,
                            palette.is_liquid,
                            bg,
                            Color32::TRANSPARENT,
                        );
                        if !palette.is_liquid || hold_active {
                            let border_col = if hold_active {
                                widgets::mix(Color32::from_white_alpha(28), palette.accent, hold_prog)
                            } else {
                                Color32::from_white_alpha(if hovered { 34 } else { 14 })
                            };
                            p.rect_stroke(
                                draw_rect,
                                if palette.is_liquid { 18.0 } else { 14.0 },
                                egui::Stroke::new(if hold_active { 1.6_f32 } else { 1.0_f32 }, border_col),
                            );
                        }

                        let art_rect = Rect::from_min_size(
                            Pos2::new(draw_rect.min.x + 10.0, draw_rect.min.y + 10.0),
                            Vec2::splat((cover_sz - press_t * 6.0).max(60.0)),
                        );
                        let custom_key = format!("playlist:{}", pl.id);
                        let collage = covers.collage_for_tracks(&pl.tracks);
                        if let Some(tex) = covers.get(&custom_key) {
                            widgets::artwork(ui, art_rect, Some(tex), 10.0, palette.bg_surface);
                        } else if !collage.is_empty() {
                            widgets::artwork_collage(ui, art_rect, &collage, 10.0, palette.bg_surface);
                        } else {
                            widgets::artwork(ui, art_rect, None, 10.0, palette.bg_surface);
                        }
                        widgets::click_ripple(
                            ui,
                            ui.id().with(("pl_card_rip", &pl.id)),
                            draw_rect.center(),
                            18.0,
                            palette.accent,
                            resp.clicked() || (holding_this && hold_prog >= 1.0 && !press_fired),
                        );
                        if hold_active && hold_prog > 0.02 && !press_fired {
                            let ring_c = art_rect.center();
                            let ring_r = 18.0_f32;
                            let p2 = ui.painter();
                            p2.circle_filled(ring_c, ring_r + 5.0, Color32::from_black_alpha(150));
                            let segs = 24usize;
                            let max_seg = ((segs as f32) * hold_prog).ceil() as usize;
                            let mut arc_pts = Vec::with_capacity(max_seg + 1);
                            for s_i in 0..=max_seg {
                                let frac = (s_i as f32 / segs as f32).min(hold_prog);
                                let a = -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU;
                                arc_pts.push(Pos2::new(ring_c.x + ring_r * a.cos(), ring_c.y + ring_r * a.sin()));
                            }
                            if arc_pts.len() >= 2 {
                                p2.add(egui::Shape::line(arc_pts, egui::Stroke::new(3.0_f32, palette.accent)));
                            }
                        }
                        let p = ui.painter();

                        if pl.pinned || pl.favorited {
                            let badge_txt = match (pl.pinned, pl.favorited) {
                                (true, true) => "PIN · ♥",
                                (true, false) => "PIN",
                                (false, true) => "♥",
                                _ => "",
                            };
                            let pill_w = if pl.pinned && pl.favorited { 58.0 } else if pl.pinned { 36.0 } else { 24.0 };
                            let pill_r = Rect::from_min_size(
                                Pos2::new(art_rect.max.x - pill_w - 6.0, art_rect.min.y + 6.0),
                                Vec2::new(pill_w, 20.0),
                            );
                            p.rect_filled(pill_r, 10.0, Color32::from_black_alpha(180));
                            p.text(
                                pill_r.center(),
                                egui::Align2::CENTER_CENTER,
                                badge_txt,
                                FontId::new(10.0, widgets::bold()),
                                if pl.favorited { palette.accent } else { Color32::WHITE },
                            );
                        }

                        let dots_rect = Rect::from_min_size(
                            Pos2::new(card_rect.max.x - 32.0, art_rect.max.y + 10.0),
                            Vec2::new(24.0, 24.0),
                        );
                        let dots_resp = ui.interact(
                            dots_rect,
                            ui.id().with(("pl_card_dots", &pl.id)),
                            Sense::click(),
                        );
                        if dots_resp.hovered() {
                            p.circle_filled(dots_rect.center(), 12.0, Color32::from_white_alpha(24));
                        }
                        for dx in [-4.5_f32, 0.0, 4.5] {
                            p.circle_filled(
                                Pos2::new(dots_rect.center().x + dx, dots_rect.center().y),
                                1.6,
                                palette.text_secondary,
                            );
                        }
                        if dots_resp.clicked() {
                            menu_pl_id = Some(pl.id.clone());
                        }

                        let text_w = (card_w - 46.0).max(60.0);
                        widgets::text_fit(
                            p,
                            Pos2::new(card_rect.min.x + 12.0, art_rect.max.y + 16.0),
                            text_w,
                            &pl.title,
                            FontId::new(13.5, widgets::bold()),
                            palette.text_primary,
                        );
                        let count_label = format!(
                            "{} song{}",
                            pl.tracks.len(),
                            if pl.tracks.len() == 1 { "" } else { "s" }
                        );
                        widgets::text_fit(
                            p,
                            Pos2::new(card_rect.min.x + 12.0, art_rect.max.y + 36.0),
                            text_w,
                            &count_label,
                            FontId::proportional(11.5),
                            palette.text_secondary,
                        );
                    }
                    if is_mobile && row.len() < cols && playlists.last().map(|p| p.id.as_str()) == row.last().map(|p| p.id.as_str()) {
                        ui.add_space(gap);
                        if render_import_playlist_card(ui, palette, card_w, card_h, cover_sz) {
                            action = PlaylistViewAction::ImportPlaylist;
                        }
                    }
                });
                ui.add_space(gap);
            }

            if is_mobile && playlists.len() % cols == 0 {
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    if render_import_playlist_card(ui, palette, card_w, card_h, cover_sz) {
                        action = PlaylistViewAction::ImportPlaylist;
                    }
                });
                ui.add_space(gap);
            }

            ui.ctx().data_mut(|d| {
                d.insert_temp(press_id_key, active_press_id);
                d.insert_temp(press_start_key, press_start);
                d.insert_temp(press_fired_key, press_fired);
            });

            ui.add_space(if is_mobile { 120.0 } else if palette.is_liquid && !palette.is_apple { 108.0 } else { 90.0 });
        });

    render_playlist_modals(
        ui,
        palette,
        playlists,
        covers,
        &mut menu_pl_id,
        &mut rename_target,
        &mut rename_draft,
        &mut action,
    );

    ui.ctx().data_mut(|d| {
        d.insert_temp(menu_pl_id_key, menu_pl_id);
        d.insert_temp(rename_target_key, rename_target);
        d.insert_temp(rename_draft_key, rename_draft);
    });

    action
}

fn render_playlist_modals(
    ui: &mut Ui,
    palette: &ThemePalette,
    playlists: &[Playlist],
    covers: &CoverManager,
    menu_pl_id: &mut Option<String>,
    rename_target: &mut Option<String>,
    rename_draft: &mut String,
    action: &mut PlaylistViewAction,
) {
    let menu_anim = ui.ctx().animate_bool_with_time(
        egui::Id::new("playlist_menu_modal_anim"),
        menu_pl_id.is_some(),
        0.16,
    );
    if let Some(pid) = menu_pl_id.clone() {
        if let Some(pl) = playlists.iter().find(|p| p.id == pid) {
            let mut close = false;
            egui::Area::new(egui::Id::new("playlist_context_modal"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ui.ctx(), |ui| {
                    let screen = ui.ctx().screen_rect();
                    let bg_resp = ui.allocate_response(screen.size(), Sense::click());
                    let bg_alpha = (165.0 * menu_anim).clamp(0.0, 165.0) as u8;
                    ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(bg_alpha));
                    if bg_resp.clicked() {
                        close = true;
                    }

                    let modal_w = (screen.width() - 32.0).min(360.0);
                    let modal_h = (screen.height() - 48.0).clamp(320.0, 510.0);
                    let y_shift = (1.0 - menu_anim) * 18.0;
                    let modal_r = Rect::from_center_size(
                        Pos2::new(screen.center().x, screen.center().y + y_shift),
                        Vec2::new(modal_w, modal_h),
                    );
                    let p = ui.painter();
                    p.rect_filled(
                        modal_r.expand(6.0),
                        24.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, (70.0 * menu_anim) as u8),
                    );
                    p.rect_filled(modal_r, 20.0, palette.bg_surface);
                    p.rect_stroke(
                        modal_r,
                        20.0,
                        egui::Stroke::new(1.0_f32, Color32::from_white_alpha(26)),
                    );

                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(modal_r.shrink(18.0)));
                    child.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let (art_r, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                            let custom_key = format!("playlist:{}", pl.id);
                            let collage = covers.collage_for_tracks(&pl.tracks);
                            if let Some(tex) = covers.get(&custom_key) {
                                widgets::artwork(ui, art_r, Some(tex), 12.0, palette.bg_card);
                            } else if !collage.is_empty() {
                                widgets::artwork_collage(ui, art_r, &collage, 12.0, palette.bg_card);
                            } else {
                                widgets::artwork(ui, art_r, None, 12.0, palette.bg_card);
                            }
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(&pl.title)
                                        .family(widgets::bold())
                                        .size(16.5)
                                        .color(palette.text_primary),
                                );
                                let mut meta = format!(
                                    "{} song{}",
                                    pl.tracks.len(),
                                    if pl.tracks.len() == 1 { "" } else { "s" }
                                );
                                if pl.pinned {
                                    meta.push_str(" · Pinned");
                                }
                                if pl.favorited {
                                    meta.push_str(" · Favorited");
                                }
                                ui.label(
                                    egui::RichText::new(meta)
                                        .size(12.0)
                                        .color(palette.text_secondary),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (close_r, close_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                                let c_fb = widgets::button_feedback(ui, &close_resp, close_r.center(), 18.0, palette.text_primary);
                                let dclose = Rect::from_center_size(close_r.center(), close_r.size() * c_fb);
                                let c_bg = if close_resp.hovered() {
                                    Color32::from_white_alpha(28)
                                } else {
                                    Color32::from_white_alpha(12)
                                };
                                ui.painter().rect_filled(dclose, 15.0 * c_fb, c_bg);
                                widgets::paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(dclose.center(), Vec2::splat(12.0 * c_fb)),
                                    Icon::Close,
                                    palette.text_secondary,
                                );
                                if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    close = true;
                                }
                            });
                        });

                        ui.add_space(14.0);
                        let (div_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().rect_filled(div_r, 0.0, Color32::from_white_alpha(16));
                        ui.add_space(10.0);

                        egui::ScrollArea::vertical()
                            .id_salt("playlist_modal_actions_scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Play,
                                    "Play Playlist",
                                    Some("Start from the first track"),
                                    palette.accent,
                                    false,
                                ) {
                                    *action = PlaylistViewAction::PlayPlaylist(pl.id.clone());
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Disc,
                                    "Preload Playlist",
                                    Some("Cache all tracks for instant playback"),
                                    palette.accent,
                                    false,
                                ) {
                                    *action = PlaylistViewAction::Preload(pl.id.clone());
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Transfer,
                                    "Export Playlist",
                                    Some("Save to .uphold, .json, .m3u8, or .csv"),
                                    palette.text_primary,
                                    false,
                                ) {
                                    *action = PlaylistViewAction::Export(pl.id.clone());
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Disc,
                                    if pl.pinned { "Unpin Playlist" } else { "Pin to Top" },
                                    None,
                                    if pl.pinned { palette.accent } else { palette.text_primary },
                                    pl.pinned,
                                ) {
                                    *action = PlaylistViewAction::TogglePin(pl.id.clone());
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Heart,
                                    if pl.favorited { "Remove from Favorites" } else { "Favorite Playlist" },
                                    None,
                                    if pl.favorited { palette.accent } else { palette.text_primary },
                                    pl.favorited,
                                ) {
                                    *action = PlaylistViewAction::ToggleFavorite(pl.id.clone());
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if !cfg!(target_os = "android") {
                                    if action_row(
                                        ui,
                                        palette,
                                        Icon::Disc,
                                        "Change Cover Image",
                                        Some("Pick a custom PNG, JPG, or WebP cover"),
                                        palette.text_primary,
                                        false,
                                    ) {
                                        *action = PlaylistViewAction::ChangeCover(pl.id.clone());
                                        close = true;
                                    }
                                    ui.add_space(6.0);
                                }
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Note,
                                    "Rename Playlist",
                                    None,
                                    palette.text_primary,
                                    false,
                                ) {
                                    *rename_target = Some(pl.id.clone());
                                    *rename_draft = pl.title.clone();
                                    close = true;
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Plus,
                                    "Duplicate Playlist",
                                    Some("Create a copy with all tracks"),
                                    palette.text_primary,
                                    false,
                                ) {
                                    *action = PlaylistViewAction::Duplicate(pl.id.clone());
                                    close = true;
                                }
                                if !pl.tracks.is_empty() {
                                    ui.add_space(6.0);
                                    if action_row(
                                        ui,
                                        palette,
                                        Icon::Sparkles,
                                        "Remove Duplicate Songs",
                                        Some("Keep first copy of each song"),
                                        palette.text_primary,
                                        false,
                                    ) {
                                        *action = PlaylistViewAction::RemoveDuplicates(pl.id.clone());
                                        close = true;
                                    }
                                    ui.add_space(6.0);
                                    if action_row(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        "Clear All Songs",
                                        Some("Remove every track from this playlist"),
                                        Color32::from_rgb(245, 158, 11),
                                        false,
                                    ) {
                                        *action = PlaylistViewAction::Clear(pl.id.clone());
                                        close = true;
                                    }
                                }
                                ui.add_space(6.0);
                                if action_row(
                                    ui,
                                    palette,
                                    Icon::Close,
                                    "Delete Playlist",
                                    None,
                                    Color32::from_rgb(248, 113, 113),
                                    false,
                                ) {
                                    *action = PlaylistViewAction::Delete(pl.id.clone());
                                    close = true;
                                }
                            });
                    });
                });
            if close {
                *menu_pl_id = None;
            }
        } else {
            *menu_pl_id = None;
        }
    }

    if let Some(pid) = rename_target.clone() {
        let mut close_rename = false;
        egui::Area::new(egui::Id::new("playlist_rename_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                let screen = ui.ctx().screen_rect();
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(165));
                let modal_w = (screen.width() - 36.0).min(340.0);
                let modal_r = Rect::from_center_size(screen.center(), Vec2::new(modal_w, 172.0));
                ui.painter().rect_filled(modal_r, 20.0, palette.bg_surface);
                ui.painter().rect_stroke(
                    modal_r,
                    20.0,
                    egui::Stroke::new(1.0_f32, Color32::from_white_alpha(28)),
                );
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(modal_r.shrink(18.0)));
                child.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Rename Playlist")
                            .family(widgets::bold())
                            .size(17.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(12.0);
                    let mut enter = false;
                    egui::Frame::none()
                        .fill(palette.bg_card)
                        .rounding(12.0)
                        .stroke(egui::Stroke::new(1.0_f32, Color32::from_white_alpha(22)))
                        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                        .show(ui, |ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(rename_draft)
                                    .frame(false)
                                    .hint_text("Playlist name...")
                                    .desired_width(ui.available_width()),
                            );
                            enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let btn_w = ((ui.available_width() - 10.0) * 0.5).max(80.0);
                        if widgets::pill_button(
                            ui,
                            ui.id().with("pl_rename_cancel"),
                            "Cancel",
                            Vec2::new(btn_w, 38.0),
                            12.0,
                            Color32::from_white_alpha(14),
                            palette.text_secondary,
                            palette.accent,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            close_rename = true;
                        }
                        ui.add_space(10.0);
                        if (widgets::pill_button(
                            ui,
                            ui.id().with("pl_rename_save"),
                            "Save",
                            Vec2::new(btn_w, 38.0),
                            12.0,
                            palette.accent,
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                            || enter)
                            && !rename_draft.trim().is_empty()
                        {
                            *action = PlaylistViewAction::Rename(pid.clone(), rename_draft.trim().to_string());
                            close_rename = true;
                        }
                    });
                });
            });
        if close_rename {
            *rename_target = None;
        }
    }
}

fn action_row(
    ui: &mut Ui,
    palette: &ThemePalette,
    icon: Icon,
    label: &str,
    subtitle: Option<&str>,
    tint: Color32,
    active: bool,
) -> bool {
    let w = ui.available_width();
    let h = if subtitle.is_some() { 48.0 } else { 42.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let fill = if pressed {
        Color32::from_white_alpha(28)
    } else if active {
        widgets::with_alpha(palette.accent, 34)
    } else if hovered {
        palette.bg_hover
    } else {
        palette.bg_card
    };
    let p = ui.painter();
    widgets::glass_surface(
        p,
        rect,
        if palette.is_liquid { 14.0 } else { 12.0 },
        hovered || active,
        palette.is_liquid,
        fill,
        Color32::TRANSPARENT,
    );
    if active {
        p.rect_stroke(
            rect,
            if palette.is_liquid { 14.0 } else { 12.0 },
            egui::Stroke::new(1.2_f32, widgets::with_alpha(palette.accent, 130)),
        );
    }

    let badge = Rect::from_center_size(Pos2::new(rect.min.x + 22.0, rect.center().y), Vec2::splat(28.0));
    p.rect_filled(badge, 8.0, widgets::with_alpha(tint, 28));
    widgets::paint_icon(
        p,
        Rect::from_center_size(badge.center(), Vec2::splat(14.0)),
        icon,
        tint,
    );

    let text_x = badge.max.x + 12.0;
    if let Some(sub) = subtitle {
        p.text(
            Pos2::new(text_x, rect.center().y - 7.0),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(13.5, widgets::semibold()),
            tint,
        );
        p.text(
            Pos2::new(text_x, rect.center().y + 9.0),
            egui::Align2::LEFT_CENTER,
            sub,
            FontId::proportional(11.0),
            palette.text_secondary,
        );
    } else {
        p.text(
            Pos2::new(text_x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(13.5, widgets::semibold()),
            tint,
        );
    }

    let resp_id = resp.id;
    let clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    widgets::click_ripple(
        ui,
        resp_id.with("act_rip"),
        Pos2::new(badge.center().x, rect.center().y),
        12.0,
        tint,
        clicked,
    );
    clicked
}

pub fn playlist_icon_for(pl: &Playlist) -> Icon {
    if pl.pinned {
        Icon::Heart
    } else {
        Icon::Disc
    }
}

fn render_import_playlist_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    card_w: f32,
    card_h: f32,
    cover_sz: f32,
) -> bool {
    let (card_rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
    let hovered = resp.hovered();
    let press_t = ui.ctx().animate_bool_with_time(
        ui.id().with("pl_import_card_prs"),
        resp.is_pointer_button_down_on(),
        0.10,
    );
    let draw_rect = card_rect.shrink(press_t * 3.0);
    let bg = if hovered { palette.bg_hover } else { palette.bg_card };
    let p = ui.painter();
    widgets::glass_surface(
        p,
        draw_rect,
        if palette.is_liquid { 18.0 } else { 14.0 },
        hovered,
        palette.is_liquid,
        bg,
        Color32::TRANSPARENT,
    );
    if !palette.is_liquid {
        p.rect_stroke(
            draw_rect,
            14.0,
            egui::Stroke::new(1.0_f32, Color32::from_white_alpha(if hovered { 34 } else { 14 })),
        );
    }

    let art_rect = Rect::from_min_size(
        Pos2::new(draw_rect.min.x + 10.0, draw_rect.min.y + 10.0),
        Vec2::splat((cover_sz - press_t * 6.0).max(60.0)),
    );
    p.rect_filled(art_rect, 10.0, widgets::with_alpha(palette.accent, 22));
    p.rect_stroke(art_rect, 10.0, egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 75)));
    widgets::paint_icon(
        p,
        Rect::from_center_size(art_rect.center(), Vec2::splat((cover_sz * 0.34).clamp(24.0, 44.0))),
        Icon::Plus,
        palette.accent,
    );

    let text_w = (card_w - 24.0).max(60.0);
    widgets::text_fit(
        p,
        Pos2::new(card_rect.min.x + 12.0, art_rect.max.y + 16.0),
        text_w,
        "Import Playlist",
        FontId::new(13.5, widgets::bold()),
        palette.text_primary,
    );
    widgets::text_fit(
        p,
        Pos2::new(card_rect.min.x + 12.0, art_rect.max.y + 36.0),
        text_w,
        "Link or file",
        FontId::proportional(11.5),
        palette.text_secondary,
    );

    let clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    widgets::click_ripple(
        ui,
        ui.id().with("pl_import_card_rip"),
        draw_rect.center(),
        18.0,
        palette.accent,
        clicked,
    );
    clicked
}
