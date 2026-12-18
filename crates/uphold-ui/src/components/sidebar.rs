use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavView {
    Home,
    Explore,
    ListenTogether,
    Search,
    Library,
    RecentlyPlayed,
    LikedSongs,
    Playlists,
    Artists,
    ArtistDetail,
    Albums,
    AlbumDetail,
    LocalMusic,
    PlaylistTransfer,
    Encore,
    Settings,
    Credits,
}

pub fn render_sidebar(
    ui: &mut Ui,
    current_view: &mut NavView,
    search_query: &mut String,
    covers: &CoverManager,
    palette: &ThemePalette,
    _user_name: &str,
    liked_count: usize,
    local_count: usize,
    playlists: &[uphold_core::models::Playlist],
    selected_playlist_id: &mut Option<String>,
    on_create_playlist: &mut bool,
    on_submit_search: &mut bool,
) {
    let full = ui.max_rect();
    let artist_amb = ui.ctx().data(|d| d.get_temp::<Option<Color32>>(egui::Id::new("uphold_active_artist_ambient"))).flatten();
    if palette.is_liquid {
        let glass_shell = full.shrink2(vec2(6.0, 8.0));
        let sb_mat = crate::liquid_glass::LiquidGlassMaterial::panel();
        crate::liquid_glass::paint_liquid_glass(
            ui.painter(),
            glass_shell,
            &[crate::liquid_glass::GlassPrim::rounded(glass_shell, 20.0)],
            0.0,
            &sb_mat,
            false,
            0.0,
        );
        if let Some(amb) = artist_amb {
            let tint = widgets::mix(Color32::from_rgb(8, 10, 14), amb, 0.22);
            ui.painter().rect_filled(
                glass_shell,
                20.0,
                Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 205),
            );
        }
    } else {
        if palette.is_apple {
            ui.painter().rect_filled(full, 0.0, palette.bg_surface);
        }
        ui.painter().line_segment([full.right_top(), full.right_bottom()], Stroke::new(1.0_f32, palette.border));
    }

    let pad = 14.0;
    let inner_w = full.width() - pad * 2.0;

    ui.add_space(20.0);

    ui.horizontal(|ui| {
        ui.add_space(pad + 4.0);
        let (logo_rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        if let Some(logo) = covers.get_logo() {
            ui.painter().image(
                logo.id(),
                logo_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("UPHOLD")
                .family(widgets::bold())
                .size(16.0)
                .extra_letter_spacing(2.4)
                .color(palette.text_primary),
        );
    });

    ui.add_space(18.0);

    ui.horizontal(|ui| {
        ui.add_space(pad);
        let (rect, _) = ui.allocate_exact_size(vec2(inner_w, 36.0), Sense::hover());
        widgets::glass_surface(
            ui.painter(),
            rect,
            if palette.is_liquid { 14.0 } else { 10.0 },
            false,
            palette.is_liquid,
            palette.bg_card,
            palette.border,
        );
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(rect.min.x + 17.0, rect.center().y), vec2(13.0, 13.0)),
            Icon::Search,
            palette.text_dim,
        );
        let sb_font = FontId::proportional(13.0);
        let sb_row_h = ui.fonts(|f| f.row_height(&sb_font));
        let edit_rect = Rect::from_min_max(
            pos2(rect.min.x + 32.0, rect.center().y - sb_row_h * 0.5),
            pos2(rect.max.x - 48.0, rect.center().y + sb_row_h * 0.5),
        );
        let resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(search_query)
                .hint_text(egui::RichText::new(crate::i18n::t("Search music...")).color(palette.text_dim))
                .text_color(palette.text_primary)
                .font(sb_font)
                .frame(false),
        );
        let kbd_rect = Rect::from_center_size(pos2(rect.max.x - 24.0, rect.center().y), vec2(36.0, 18.0));
        ui.painter().rect_filled(
            kbd_rect,
            5.0,
            if palette.is_liquid { Color32::from_rgba_unmultiplied(12, 18, 34, 88) } else { Color32::from_white_alpha(12) },
        );
        ui.painter().text(
            kbd_rect.center(),
            Align2::CENTER_CENTER,
            "Ctrl K",
            FontId::proportional(9.5),
            if palette.is_liquid { palette.text_secondary } else { palette.text_dim },
        );
        let enter_pressed = (resp.lost_focus() || resp.has_focus())
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if resp.changed() || resp.gained_focus() || enter_pressed {
            *current_view = NavView::Search;
        }
        if enter_pressed && !search_query.trim().is_empty() {
            *on_submit_search = true;
        }
    });

    ui.add_space(10.0);
    let footer_h = 176.0;
    let scroll_max_h = (full.max.y - ui.cursor().min.y - footer_h - 6.0).max(60.0);
    let thumbs = ["night_drive", "your_essentials", "currents", "alt_ctrl", "dracula"];

    egui::ScrollArea::vertical()
        .id_salt("sidebar_full_scroll")
        .max_height(scroll_max_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let origin_y = ui.cursor().min.y;
            let pill_id = egui::Id::new("sidebar_glass_pill_rel_y");
            let target_pill_id = egui::Id::new("sidebar_glass_target_rel_y");
            let hover_pill_id = egui::Id::new("sidebar_glass_hover_rel");
            let frame_nr = ui.ctx().cumulative_pass_nr();
            let target_rel_opt = ui.ctx().data_mut(|d| d.get_temp::<f32>(target_pill_id));
            let hover_opt = ui.ctx().data_mut(|d| d.get_temp::<(u64, f32, f32)>(hover_pill_id));
            let in_scroll_nav = !matches!(*current_view, NavView::Settings | NavView::Credits);
            if in_scroll_nav {
            if let Some(target_rel) = target_rel_opt {
                let (next_rel, rel_vel) = crate::liquid_glass::spring_step(
                    ui,
                    pill_id,
                    target_rel,
                    360.0,
                    26.0,
                );
                let stretch_y = (rel_vel.abs() / 520.0).clamp(0.0, 1.0) * 6.0;
                let pill_rect = Rect::from_min_size(
                    pos2(full.min.x + pad, origin_y + next_rel - stretch_y * 0.5),
                    vec2(inner_w, 35.0 + stretch_y),
                );
                let pill_r = if palette.is_liquid { 14.0 } else { 10.0 };
                if palette.is_liquid {
                    let mut prims = vec![crate::liquid_glass::GlassPrim::rounded(pill_rect, pill_r)];
                    let mut bounds = pill_rect;
                    let mut any_hov = false;
                    if let Some((h_frame, h_rel_y, h_sq)) = hover_opt {
                        if frame_nr <= h_frame + 1 && (h_rel_y - next_rel).abs() > 2.0 {
                            let h_raw = Rect::from_min_size(pos2(full.min.x + pad, origin_y + h_rel_y), vec2(inner_w, 35.0));
                            let h_rect = crate::liquid_glass::squash_rect(h_raw, h_sq);
                            bounds = bounds.union(h_rect);
                            prims.push(crate::liquid_glass::GlassPrim::rounded(h_rect, pill_r));
                            any_hov = true;
                        }
                    }
                    let mut ind_mat = crate::liquid_glass::LiquidGlassMaterial::control();
                    ind_mat.chromatic_dispersion = 0.32;
                    ind_mat.roughness = 0.24;
                    ind_mat.tint = [1.0, 1.0, 1.0, 0.06];
                    crate::liquid_glass::paint_liquid_glass(
                        ui.painter(),
                        bounds,
                        &prims,
                        18.0,
                        &ind_mat,
                        any_hov,
                        (stretch_y / 6.0).clamp(0.0, 0.8),
                    );
                } else {
                    ui.painter().rect_filled(pill_rect, pill_r, widgets::with_alpha(palette.accent, 42));
                    ui.painter().rect_stroke(
                        pill_rect,
                        pill_r,
                        Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 90)),
                    );
                    let bar = Rect::from_min_max(
                        pos2(pill_rect.min.x + 1.0, pill_rect.min.y + 8.0),
                        pos2(pill_rect.min.x + 4.0, pill_rect.max.y - 8.0),
                    );
                    ui.painter().rect_filled(bar, 2.0, palette.accent);
                }
            }
            }

            section(ui, crate::i18n::t("DISCOVER"), palette, pad);
            nav_item(ui, Icon::Home, crate::i18n::t("Home"), NavView::Home, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Explore, crate::i18n::t("Explore"), NavView::Explore, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Users, crate::i18n::t("Listen Together"), NavView::ListenTogether, current_view, palette, None, pad, inner_w, origin_y);

            section(ui, crate::i18n::t("YOUR LIBRARY"), palette, pad);
            nav_item(ui, Icon::Clock, crate::i18n::t("Recently Played"), NavView::RecentlyPlayed, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Stats, "Encore", NavView::Encore, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Note, crate::i18n::t("Songs"), NavView::Library, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Mic, crate::i18n::t("Artists"), NavView::Artists, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Disc, crate::i18n::t("Albums"), NavView::Albums, current_view, palette, None, pad, inner_w, origin_y);
            nav_item(ui, Icon::Heart, crate::i18n::t("Liked Songs"), NavView::LikedSongs, current_view, palette, Some(liked_count), pad, inner_w, origin_y);
            nav_item(ui, Icon::Folder, crate::i18n::t("Local Files"), NavView::LocalMusic, current_view, palette, Some(local_count), pad, inner_w, origin_y);
            nav_item(ui, Icon::Transfer, crate::i18n::t("Import Playlist"), NavView::PlaylistTransfer, current_view, palette, None, pad, inner_w, origin_y);

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(pad + 10.0);
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(crate::i18n::t("Playlists"))
                                .family(widgets::semibold())
                                .size(12.0)
                                .color(if *current_view == NavView::Playlists && selected_playlist_id.is_none() {
                                    palette.accent
                                } else {
                                    palette.text_dim
                                }),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *selected_playlist_id = None;
                    *current_view = NavView::Playlists;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(pad);
                    if widgets::icon_button(ui, Icon::Plus, 22.0, palette.text_dim, palette.text_primary)
                        .on_hover_text(crate::i18n::t("New Playlist"))
                        .clicked()
                    {
                        *on_create_playlist = true;
                    }
                });
            });
            ui.add_space(2.0);

            if playlists.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, resp) = ui.allocate_exact_size(vec2(inner_w, 48.0), Sense::click());
                    let hov_t = ui.ctx().animate_bool_with_time(ui.id().with("pl_empty_hov"), resp.hovered(), 0.14);
                    ui.painter().rect_filled(rect, 8.0, Color32::from_white_alpha((6.0 + 8.0 * hov_t) as u8));
                    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0_f32, palette.border));
                    ui.painter().text(
                        pos2(rect.min.x + 10.0, rect.min.y + 16.0),
                        Align2::LEFT_CENTER,
                        crate::i18n::t("No playlists yet"),
                        FontId::new(12.0, widgets::semibold()),
                        palette.text_secondary,
                    );
                    ui.painter().text(
                        pos2(rect.min.x + 10.0, rect.min.y + 33.0),
                        Align2::LEFT_CENTER,
                        crate::i18n::t("Click + to create one"),
                        FontId::proportional(11.0),
                        palette.text_dim,
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_create_playlist = true;
                    }
                });
            }

            for (i, pl) in playlists.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, resp) = ui.allocate_exact_size(vec2(inner_w, 36.0), Sense::click());
                    let hov_t = ui.ctx().animate_bool_with_time(ui.id().with(("pl_hov", &pl.id)), resp.hovered(), 0.14);
                    let is_pl_active = *current_view == NavView::Playlists
                        && selected_playlist_id.as_deref() == Some(pl.id.as_str());
                    if is_pl_active {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("sidebar_glass_target_rel_y"), rect.min.y - origin_y));
                    } else if palette.is_liquid && resp.hovered() {
                        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("lg_sq"), resp.is_pointer_button_down_on(), true);
                        let fnr = ui.ctx().cumulative_pass_nr();
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("sidebar_glass_hover_rel"), (fnr, rect.min.y - origin_y, sq)));
                    } else if !palette.is_liquid && hov_t > 0.01 {
                        ui.painter().rect_filled(rect, 8.0, Color32::from_white_alpha((10.0 * hov_t) as u8));
                    }
                    let thumb = Rect::from_min_size(pos2(rect.min.x + 8.0, rect.min.y + 5.0), vec2(26.0, 26.0));
                    let pl_tex = covers.get_for_playlist(pl).or_else(|| covers.get(thumbs[i % thumbs.len()]));
                    widgets::artwork(ui, thumb, pl_tex, 5.0, palette.bg_card);
                    let col = if is_pl_active {
                        palette.text_primary
                    } else {
                        widgets::mix(palette.text_secondary, palette.text_primary, hov_t)
                    };
                    let galley = ui.painter().layout_no_wrap(
                        pl.title.clone(),
                        FontId::proportional(13.5),
                        col,
                    );
                    let clip = Rect::from_min_max(pos2(thumb.max.x + 10.0, rect.min.y), pos2(rect.max.x - 8.0, rect.max.y));
                    ui.painter().with_clip_rect(clip).galley(
                        pos2(clip.min.x, rect.center().y - galley.size().y / 2.0),
                        galley,
                        col,
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *selected_playlist_id = Some(pl.id.clone());
                        *current_view = NavView::Playlists;
                    }
                });
            }
            ui.add_space(10.0);
        });

    let profile_rect = Rect::from_min_max(pos2(full.min.x + pad, full.max.y - 176.0), pos2(full.max.x - pad, full.max.y - 140.0));
    let bottom = Rect::from_min_max(pos2(full.min.x + pad, full.max.y - 134.0), pos2(full.max.x - pad, full.max.y - 98.0));
    let credits_rect = Rect::from_min_max(pos2(full.min.x + pad, full.max.y - 94.0), pos2(full.max.x - pad, full.max.y - 58.0));
    let donate_rect = Rect::from_min_max(pos2(full.min.x + pad, full.max.y - 54.0), pos2(full.max.x - pad, full.max.y - 18.0));
    if !palette.is_liquid {
        ui.painter().line_segment(
            [pos2(full.min.x, profile_rect.min.y - 6.0), pos2(full.max.x - 1.0, profile_rect.min.y - 6.0)],
            Stroke::new(1.0_f32, palette.border),
        );
    }
    let display_name = if _user_name.trim().is_empty() {
        crate::i18n::t("Guest")
    } else {
        _user_name.trim()
    };
    let avatar_c = pos2(profile_rect.min.x + 20.0, profile_rect.center().y);
    ui.painter().circle_filled(avatar_c, 12.0, Color32::from_white_alpha(20));
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(avatar_c, vec2(13.5, 13.5)),
        Icon::User,
        palette.text_primary,
    );
    let name_clip = Rect::from_min_max(
        pos2(profile_rect.min.x + 40.0, profile_rect.min.y),
        pos2(profile_rect.max.x - 8.0, profile_rect.max.y),
    );
    let name_galley = ui.painter().layout_no_wrap(
        display_name.to_string(),
        FontId::new(13.0, widgets::semibold()),
        palette.text_primary,
    );
    ui.painter().with_clip_rect(name_clip).galley(
        pos2(name_clip.min.x, profile_rect.center().y - name_galley.size().y / 2.0),
        name_galley,
        palette.text_primary,
    );
    let settings_resp = ui.interact(bottom, ui.id().with("settings_footer_btn"), Sense::click());
    let active = *current_view == NavView::Settings;
    let act_t = ui.ctx().animate_bool_with_time(ui.id().with("nav_act_settings"), active, 0.16);
    let hov_t = ui.ctx().animate_bool_with_time(ui.id().with("nav_hov_settings"), settings_resp.hovered(), 0.14);
    if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, settings_resp.id.with("lg_sq"), settings_resp.is_pointer_button_down_on(), settings_resp.hovered());
        let draw_bottom = crate::liquid_glass::squash_rect(bottom, sq);
        if active || settings_resp.hovered() {
            crate::liquid_glass::paint_liquid_group(
                ui.painter(),
                draw_bottom,
                &[crate::liquid_glass::GlassPrim::rounded(draw_bottom, 14.0)],
                0.0,
                settings_resp.hovered(),
                sq.max(0.0),
            );
        }
    } else if act_t > 0.01 {
        ui.painter().rect_filled(bottom, 9.0, widgets::with_alpha(palette.accent, (34.0 * act_t) as u8));
    } else if hov_t > 0.01 {
        ui.painter().rect_filled(bottom, 9.0, Color32::from_white_alpha((10.0 * hov_t) as u8));
    }
    let icon_col = widgets::mix(widgets::mix(palette.text_secondary, palette.text_primary, hov_t), palette.accent, act_t);
    let text_col = widgets::mix(palette.text_secondary, palette.text_primary, hov_t.max(act_t));
    let settings_id = settings_resp.id;
    let settings_clicked = settings_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    let (s_anim_t, s_step) = widgets::trigger_icon_anim(ui.ctx(), settings_id.with("anim"), settings_clicked, Icon::Gear);
    widgets::paint_icon_anim(
        ui.painter(),
        Rect::from_center_size(pos2(bottom.min.x + 20.0, bottom.center().y), vec2(16.0, 16.0)),
        Icon::Gear,
        icon_col,
        s_anim_t,
        s_step,
    );
    ui.painter().text(
        pos2(bottom.min.x + 40.0, bottom.center().y),
        Align2::LEFT_CENTER,
        crate::i18n::t("Settings"),
        FontId::new(13.5, if active { widgets::semibold() } else { egui::FontFamily::Proportional }),
        text_col,
    );
    if settings_clicked {
        *current_view = NavView::Settings;
    }

    let credits_resp = ui.interact(credits_rect, ui.id().with("credits_footer_btn"), Sense::click());
    let c_active = *current_view == NavView::Credits;
    let c_act_t = ui.ctx().animate_bool_with_time(ui.id().with("nav_act_credits"), c_active, 0.16);
    let c_hov_t = ui.ctx().animate_bool_with_time(ui.id().with("nav_hov_credits"), credits_resp.hovered(), 0.14);
    if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, credits_resp.id.with("lg_sq"), credits_resp.is_pointer_button_down_on(), credits_resp.hovered());
        let draw_cr = crate::liquid_glass::squash_rect(credits_rect, sq);
        if c_active || credits_resp.hovered() {
            crate::liquid_glass::paint_liquid_group(
                ui.painter(),
                draw_cr,
                &[crate::liquid_glass::GlassPrim::rounded(draw_cr, 14.0)],
                0.0,
                credits_resp.hovered(),
                sq.max(0.0),
            );
        }
    } else if c_act_t > 0.01 {
        ui.painter().rect_filled(credits_rect, 9.0, widgets::with_alpha(palette.accent, (34.0 * c_act_t) as u8));
    } else if c_hov_t > 0.01 {
        ui.painter().rect_filled(credits_rect, 9.0, Color32::from_white_alpha((10.0 * c_hov_t) as u8));
    }
    let c_icon_col = widgets::mix(widgets::mix(palette.text_secondary, palette.text_primary, c_hov_t), palette.accent, c_act_t);
    let c_text_col = widgets::mix(palette.text_secondary, palette.text_primary, c_hov_t.max(c_act_t));
    let credits_id = credits_resp.id;
    let credits_clicked = credits_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    let (c_anim_t, c_step) = widgets::trigger_icon_anim(ui.ctx(), credits_id.with("anim"), credits_clicked, Icon::Info);
    widgets::paint_icon_anim(
        ui.painter(),
        Rect::from_center_size(pos2(credits_rect.min.x + 20.0, credits_rect.center().y), vec2(15.5, 15.5)),
        Icon::Info,
        c_icon_col,
        c_anim_t,
        c_step,
    );
    ui.painter().text(
        pos2(credits_rect.min.x + 40.0, credits_rect.center().y),
        Align2::LEFT_CENTER,
        crate::i18n::t("Credits"),
        FontId::new(13.5, if c_active { widgets::semibold() } else { egui::FontFamily::Proportional }),
        c_text_col,
    );
    if credits_clicked {
        *current_view = NavView::Credits;
    }

    let donate_resp = ui.interact(donate_rect, ui.id().with("donate_footer_btn"), Sense::click());
    let d_hov_t = ui.ctx().animate_bool_with_time(ui.id().with("nav_hov_donate"), donate_resp.hovered(), 0.14);
    if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, donate_resp.id.with("lg_sq"), donate_resp.is_pointer_button_down_on(), donate_resp.hovered());
        let draw_dn = crate::liquid_glass::squash_rect(donate_rect, sq);
        if donate_resp.hovered() {
            crate::liquid_glass::paint_liquid_group(
                ui.painter(),
                draw_dn,
                &[crate::liquid_glass::GlassPrim::rounded(draw_dn, 14.0)],
                0.0,
                true,
                sq.max(0.0),
            );
        }
    } else if d_hov_t > 0.01 {
        ui.painter().rect_filled(donate_rect, 9.0, Color32::from_white_alpha((10.0 * d_hov_t) as u8));
    }
    let d_icon_col = widgets::mix(palette.text_secondary, palette.accent, d_hov_t);
    let d_text_col = widgets::mix(palette.text_secondary, palette.text_primary, d_hov_t);
    ui.painter().text(
        pos2(donate_rect.min.x + 20.0, donate_rect.center().y),
        Align2::CENTER_CENTER,
        "$",
        FontId::new(15.5, widgets::bold()),
        d_icon_col,
    );
    ui.painter().text(
        pos2(donate_rect.min.x + 40.0, donate_rect.center().y),
        Align2::LEFT_CENTER,
        crate::i18n::t("Donate"),
        FontId::new(13.5, egui::FontFamily::Proportional),
        d_text_col,
    );
    if donate_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://ko-fi.com/4pixels"));
    }
}

fn section(ui: &mut Ui, text: &str, palette: &ThemePalette, pad: f32) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(pad + 10.0);
        ui.label(
            egui::RichText::new(text)
                .family(widgets::bold())
                .size(10.5)
                .extra_letter_spacing(1.1)
                .color(palette.text_dim),
        );
    });
    ui.add_space(3.0);
}

#[allow(clippy::too_many_arguments)]
fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    view: NavView,
    current_view: &mut NavView,
    palette: &ThemePalette,
    badge: Option<usize>,
    pad: f32,
    width: f32,
    scroll_origin_y: f32,
) {
    let active = *current_view == view;
    ui.horizontal(|ui| {
        ui.add_space(pad);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 35.0), Sense::click());
        let hovered = resp.hovered();
        let act_t = ui.ctx().animate_bool_with_time(ui.id().with(("nav_act", label)), active, 0.16);
        let hov_t = ui.ctx().animate_bool_with_time(ui.id().with(("nav_hov", label)), hovered, 0.14);
        let prs_t = ui.ctx().animate_bool_with_time(ui.id().with(("nav_prs", label)), resp.is_pointer_button_down_on(), 0.08);
        widgets::click_ripple(ui, resp.id.with("rip"), pos2(rect.min.x + 20.0, rect.center().y), 14.0, palette.accent, resp.clicked());

        if active {
            let target_pill_id = egui::Id::new("sidebar_glass_target_rel_y");
            ui.ctx().data_mut(|d| d.insert_temp(target_pill_id, rect.min.y - scroll_origin_y));
        } else if palette.is_liquid && hovered {
            let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("lg_sq"), resp.is_pointer_button_down_on(), true);
            let fnr = ui.ctx().cumulative_pass_nr();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("sidebar_glass_hover_rel"), (fnr, rect.min.y - scroll_origin_y, sq)));
        } else if !palette.is_liquid && hov_t > 0.01 {
            ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha((12.0 * hov_t) as u8));
        }

        let icon_col = widgets::mix(widgets::mix(palette.text_secondary, palette.text_primary, hov_t), Color32::WHITE, act_t);
        let text_col = widgets::mix(palette.text_secondary, palette.text_primary, hov_t.max(act_t));
        let shift_x = hov_t * 2.0 * (1.0 - act_t);
        let icon_s = 1.0 - 0.10 * prs_t;
        let resp_id = resp.id;
        let nav_clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        let (anim_t, step) = widgets::trigger_icon_anim(ui.ctx(), resp_id.with("nav_anim"), nav_clicked, icon);
        widgets::paint_icon_anim(
            ui.painter(),
            Rect::from_center_size(pos2(rect.min.x + 20.0 + shift_x, rect.center().y), vec2(16.0 * icon_s, 16.0 * icon_s)),
            icon,
            icon_col,
            anim_t,
            step,
        );
        let family = if active { widgets::semibold() } else { egui::FontFamily::Proportional };
        ui.painter().text(
            pos2(rect.min.x + 40.0 + shift_x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(13.5, family),
            text_col,
        );
        if let Some(n) = badge {
            if n > 0 {
                ui.painter().text(
                    pos2(rect.max.x - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    n.to_string(),
                    FontId::proportional(11.5),
                    palette.text_dim,
                );
            }
        }
        if nav_clicked {
            *current_view = view;
        }
    });
}
