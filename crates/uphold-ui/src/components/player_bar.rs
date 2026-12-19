use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui};
use uphold_audio::{AudioEngine, PlaybackState};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

pub(crate) fn icon_at(ui: &Ui, center: Pos2, size: f32, icon: Icon, color: Color32, hover: Color32, id: &str) -> Response {
    let rect = Rect::from_center_size(center, vec2(size, size));
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("ia_hov"), resp.hovered(), 0.14);
    let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("ia_sq"), resp.is_pointer_button_down_on(), resp.hovered());
    let scale = 1.0 + 0.08 * hov_t - 0.14 * sq.max(0.0);
    if hov_t > 0.01 {
        let is_dark_fg = (0.299 * hover.r() as f32 + 0.587 * hover.g() as f32 + 0.114 * hover.b() as f32) < 128.0;
        let hov_fill = if is_dark_fg {
            Color32::from_black_alpha((16.0 * hov_t) as u8)
        } else {
            Color32::from_white_alpha((16.0 * hov_t) as u8)
        };
        ui.painter().circle_filled(center, size * 0.5 * scale, hov_fill);
    }
    widgets::click_ripple(ui, resp.id, center, size * 0.42, hover, resp.clicked());
    let (anim_t, step) = widgets::trigger_icon_anim(ui.ctx(), resp.id.with("ia_anim"), resp.clicked(), icon);
    widgets::paint_icon_anim(
        ui.painter(),
        Rect::from_center_size(center, vec2(size * 0.52 * scale, size * 0.52 * scale)),
        icon,
        widgets::mix(color, hover, hov_t),
        anim_t,
        step,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn clipped_text(ui: &Ui, pos: Pos2, max_w: f32, text: &str, font: FontId, color: Color32) {
    widgets::marquee_text(ui, pos, max_w, text, font, color);
}

pub fn render_player_bar(
    ui: &mut Ui,
    audio: &mut AudioEngine,
    palette: &ThemePalette,
    covers: &CoverManager,
    fullscreen_open: &mut bool,
    mini_player_open: &mut bool,
    lyrics_drawer_open: &mut bool,
    queue_drawer_open: &mut bool,
    audio_fx_open: &mut bool,
    sleep_timer_active: bool,
    show_remaining_time: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
    on_open_artist: &mut Option<String>,
) {
    let status = audio.status();
    let is_playing = status.state == PlaybackState::Playing;
    let bar = ui.max_rect();
    let painter = ui.painter().clone();

    let cy = bar.center().y;
    if !palette.is_liquid {
        painter.rect_filled(bar, 0.0, palette.player_bg);
    }
    if let Some(ref track) = status.current_track {
        if !palette.is_apple && !palette.is_liquid {
            let glow = covers.color_for_track(track);
            widgets::radial_glow(
                &painter.with_clip_rect(bar),
                pos2(bar.min.x + 110.0, cy),
                340.0,
                widgets::with_alpha(glow, 22),
            );
        }
    }
    if palette.is_liquid {
        let dock = bar.shrink2(vec2(10.0, 6.0));
        let dock_r = dock.height() * 0.5;
        let dock_mat = crate::liquid_glass::LiquidGlassMaterial::dock();
        crate::liquid_glass::paint_liquid_glass(
            &painter,
            dock,
            &[crate::liquid_glass::GlassPrim::rounded(dock, dock_r)],
            0.0,
            &dock_mat,
            false,
            0.0,
        );
    } else {
        painter.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
    }

    let side_w = if bar.width() < 860.0 {
        (bar.width() * 0.25).clamp(175.0, 240.0)
    } else {
        (bar.width() * 0.28).clamp(220.0, 320.0)
    };

    let art_sz = if palette.is_liquid { 48.0 } else { 52.0 };
    let art_x = if palette.is_liquid { bar.min.x + 28.0 + art_sz * 0.5 } else { bar.min.x + 18.0 + 27.0 };
    let art_r = if palette.is_liquid { 12.0 } else { 8.0 };
    let art = Rect::from_center_size(pos2(art_x, cy), vec2(art_sz, art_sz));
    let text_x = art.max.x + 12.0;
    let text_w = (side_w - (text_x - bar.min.x) - 38.0).clamp(64.0, 186.0);

    match &status.current_track {
        Some(track) => {
            if !palette.is_liquid {
                widgets::cover_equalizer_halo(
                    &painter,
                    art,
                    art_r,
                    covers.color_for_track(track),
                    &status.spectrum_bands,
                    is_playing,
                    ui.input(|i| i.time),
                );
            }
            widgets::artwork(ui, art, covers.get_for_track(track), art_r, palette.bg_card);
            painter.rect_stroke(art, art_r, Stroke::new(1.0_f32, Color32::from_white_alpha(if palette.is_liquid { 16 } else { 28 })));
            let art_resp = ui.interact(art, ui.id().with("pb_art_fs"), Sense::click());
            if art_resp.hovered() {
                painter.rect_filled(art, 8.0, Color32::from_black_alpha(80));
                widgets::paint_icon(&painter, Rect::from_center_size(art.center(), vec2(18.0, 18.0)), Icon::Fullscreen, Color32::WHITE);
            }
            if art_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open Fullscreen").clicked() {
                *fullscreen_open = true;
            }
            if is_playing {
                let eq_badge = Rect::from_min_size(pos2(art.max.x - 16.0, art.max.y - 14.0), vec2(14.0, 12.0));
                painter.rect_filled(eq_badge.expand(2.0), 3.0, Color32::from_black_alpha(180));
                widgets::animated_equalizer(&painter, eq_badge, palette.accent, true, ui.input(|i| i.time));
            }
            clipped_text(ui, pos2(text_x, cy - 19.0), text_w, &track.title, FontId::new(14.0, widgets::semibold()), palette.text_primary);
            let artist_rect = Rect::from_min_size(pos2(text_x, cy + 1.0), vec2(text_w, 18.0));
            let artist_resp = ui.interact(artist_rect, ui.id().with("pb_artist_open"), Sense::click());
            let artist_col = if artist_resp.hovered() {
                palette.accent
            } else if palette.is_liquid {
                Color32::from_white_alpha(208)
            } else {
                palette.text_secondary
            };
            clipped_text(ui, pos2(text_x, cy + 2.0), text_w, &track.artist, FontId::proportional(12.5), artist_col);
            if artist_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("View Artist").clicked() {
                *on_open_artist = Some(track.artist.clone());
            }
            let heart_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let heart_col = if track.liked {
                if palette.is_light() { palette.text_primary } else { Color32::WHITE }
            } else {
                palette.text_dim
            };
            if icon_at(ui, pos2(text_x + text_w + 20.0, cy), 30.0, heart_icon, heart_col, palette.text_primary, "pb_like")
                .on_hover_text("Like")
                .clicked()
            {
                *on_toggle_like = Some(track.id.clone());
            }
        }
        None => {
            painter.rect_filled(art, 6.0, palette.bg_card);
            widgets::paint_icon(&painter, Rect::from_center_size(art.center(), vec2(20.0, 20.0)), Icon::Note, palette.text_dim);
            painter.text(pos2(text_x, cy - 9.0), Align2::LEFT_CENTER, "Not playing", FontId::new(14.0, widgets::semibold()), palette.text_primary);
            painter.text(pos2(text_x, cy + 10.0), Align2::LEFT_CENTER, "Pick something to listen to", FontId::proportional(12.5), palette.text_dim);
        }
    }

    let is_compact_bar = bar.width() < 900.0;
    let show_vol_slider = bar.width() >= 720.0;
    let icon_step = if is_compact_bar { 28.0 } else { 34.0 };
    let vol_w = if !show_vol_slider {
        0.0
    } else if is_compact_bar {
        56.0
    } else {
        88.0
    };
    let right_margin = if palette.is_liquid { 34.0 } else { 24.0 };
    let right_cluster_w = right_margin
        + if !is_compact_bar { icon_step * 2.0 } else { 0.0 }
        + 22.0
        + vol_w
        + if show_vol_slider { 20.0 } else { 8.0 }
        + icon_step * 4.0;
    let left_edge_limit = bar.min.x + side_w + 6.0;
    let right_edge_limit = (bar.max.x - right_cluster_w - 18.0).max(left_edge_limit + 160.0);
    let mid_avail = (right_edge_limit - left_edge_limit).max(160.0);
    let transport_half_w = if mid_avail < 236.0 { 88.0 } else { 108.0 };
    let inner_step = if mid_avail < 236.0 { 40.0 } else { 48.0 };
    let outer_step = if mid_avail < 236.0 { 74.0 } else { 92.0 };
    let cx = bar
        .center()
        .x
        .clamp(left_edge_limit + transport_half_w, right_edge_limit - transport_half_w);
    let center_w = mid_avail.clamp(160.0, 620.0);
    let controls_y = cy - 12.0;

    let shuf_c = pos2(cx - outer_step, controls_y);
    let prev_c = pos2(cx - inner_step, controls_y);
    let play_c = pos2(cx, controls_y);
    let next_c = pos2(cx + inner_step, controls_y);
    let rep_c = pos2(cx + outer_step, controls_y);

    let shuf_resp = ui.interact(Rect::from_center_size(shuf_c, vec2(32.0, 32.0)), ui.id().with("pb_shuffle"), Sense::click());
    let prev_resp = ui.interact(Rect::from_center_size(prev_c, vec2(34.0, 34.0)), ui.id().with("pb_prev"), Sense::click());
    let play_resp = ui.interact(Rect::from_center_size(play_c, vec2(38.0, 38.0)), ui.id().with("pb_play"), Sense::click());
    let next_resp = ui.interact(Rect::from_center_size(next_c, vec2(34.0, 34.0)), ui.id().with("pb_next"), Sense::click());
    let rep_resp = ui.interact(Rect::from_center_size(rep_c, vec2(32.0, 32.0)), ui.id().with("pb_repeat"), Sense::click());

    let shuf_sq = crate::liquid_glass::spring_squash(ui, shuf_resp.id.with("sq"), shuf_resp.is_pointer_button_down_on(), shuf_resp.hovered());
    let prev_sq = crate::liquid_glass::spring_squash(ui, prev_resp.id.with("sq"), prev_resp.is_pointer_button_down_on(), prev_resp.hovered());
    let play_sq = crate::liquid_glass::spring_squash(ui, play_resp.id.with("sq"), play_resp.is_pointer_button_down_on(), play_resp.hovered());
    let next_sq = crate::liquid_glass::spring_squash(ui, next_resp.id.with("sq"), next_resp.is_pointer_button_down_on(), next_resp.hovered());
    let rep_sq = crate::liquid_glass::spring_squash(ui, rep_resp.id.with("sq"), rep_resp.is_pointer_button_down_on(), rep_resp.hovered());

    let shuf_on = audio.is_shuffle();
    let shuffle_col = if shuf_on { palette.accent } else { palette.text_secondary };
    let shuf_hov = ui.ctx().animate_bool_with_time(shuf_resp.id.with("hov"), shuf_resp.hovered(), 0.14);
    let shuf_s = 1.0 + 0.08 * shuf_hov - 0.12 * shuf_sq.max(0.0);
    if shuf_hov > 0.01 {
        painter.circle_filled(shuf_c, 16.0 * shuf_s, Color32::from_white_alpha((18.0 * shuf_hov) as u8));
    }
    widgets::click_ripple(ui, shuf_resp.id, shuf_c, 14.0, palette.accent, shuf_resp.clicked());
    let shuf_id = shuf_resp.id;
    let shuf_clicked = shuf_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Shuffle").clicked();
    let (shuf_at, shuf_step) = widgets::trigger_icon_anim(ui.ctx(), shuf_id.with("anim"), shuf_clicked, Icon::Shuffle);
    widgets::paint_icon_anim(&painter, Rect::from_center_size(shuf_c, vec2(16.6 * shuf_s, 16.6 * shuf_s)), Icon::Shuffle, widgets::mix(shuffle_col, palette.text_primary, shuf_hov), shuf_at, shuf_step);
    if shuf_clicked {
        audio.toggle_shuffle();
    }
    if shuf_on {
        let bar = Rect::from_center_size(pos2(shuf_c.x, controls_y + 13.5), vec2(14.0, 2.5));
        painter.rect_filled(bar, 1.25, palette.accent);
    }

    let prev_hov = ui.ctx().animate_bool_with_time(prev_resp.id.with("hov"), prev_resp.hovered(), 0.14);
    let prev_s = 1.0 + 0.08 * prev_hov - 0.12 * prev_sq.max(0.0);
    if prev_hov > 0.01 {
        painter.circle_filled(prev_c, 17.0 * prev_s, palette.fg_alpha((18.0 * prev_hov) as u8));
    }
    widgets::click_ripple(ui, prev_resp.id, prev_c, 15.0, palette.text_primary, prev_resp.clicked());
    let prev_id = prev_resp.id;
    let prev_clicked = prev_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Previous").clicked();
    let (prev_at, prev_step) = widgets::trigger_icon_anim(ui.ctx(), prev_id.with("anim"), prev_clicked, Icon::Prev);
    widgets::paint_icon_anim(&painter, Rect::from_center_size(prev_c, vec2(17.7 * prev_s, 17.7 * prev_s)), Icon::Prev, widgets::mix(palette.text_primary, palette.accent, prev_hov * 0.25), prev_at, prev_step);
    if prev_clicked {
        *on_prev_next = Some(false);
    }

    {
        let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("pb_hov"), play_resp.hovered(), 0.14);
        let r = if palette.is_liquid { 16.5 } else { 18.5 } * (1.0 + 0.07 * hov_t - 0.12 * play_sq.max(0.0));
        if !palette.is_apple && !palette.is_liquid {
            widgets::radial_glow(&painter, play_c, 28.0 + 6.0 * hov_t, widgets::with_alpha(palette.accent, (32.0 + 28.0 * hov_t) as u8));
        }
        painter.circle_filled(play_c, r, palette.text_primary);
        widgets::click_ripple(ui, play_resp.id, play_c, 18.5, palette.accent, play_resp.clicked());
        let t_raw = ui.ctx().animate_bool_with_time(play_resp.id.with("pb_morph"), is_playing, 0.22);
        let pause_t = 1.0 - (1.0 - t_raw.clamp(0.0, 1.0)).powi(3);
        let isz = 16.5 * (1.0 + 0.06 * hov_t - 0.12 * play_sq.max(0.0));
        widgets::paint_play_pause_morph(&painter, Rect::from_center_size(play_c, vec2(isz, isz)), pause_t, palette.contrast_fg(palette.text_primary));
        if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            audio.toggle_play();
        }
    }

    let next_hov = ui.ctx().animate_bool_with_time(next_resp.id.with("hov"), next_resp.hovered(), 0.14);
    let next_s = 1.0 + 0.08 * next_hov - 0.12 * next_sq.max(0.0);
    if next_hov > 0.01 {
        painter.circle_filled(next_c, 17.0 * next_s, palette.fg_alpha((18.0 * next_hov) as u8));
    }
    widgets::click_ripple(ui, next_resp.id, next_c, 15.0, palette.text_primary, next_resp.clicked());
    let next_id = next_resp.id;
    let next_clicked = next_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Next").clicked();
    let (next_at, next_step) = widgets::trigger_icon_anim(ui.ctx(), next_id.with("anim"), next_clicked, Icon::Next);
    widgets::paint_icon_anim(&painter, Rect::from_center_size(next_c, vec2(17.7 * next_s, 17.7 * next_s)), Icon::Next, widgets::mix(palette.text_primary, palette.accent, next_hov * 0.25), next_at, next_step);
    if next_clicked {
        *on_prev_next = Some(true);
    }

    let rep_on = audio.is_repeat();
    let rep_col = if rep_on { palette.accent } else { palette.text_secondary };
    let rep_hov = ui.ctx().animate_bool_with_time(rep_resp.id.with("hov"), rep_resp.hovered(), 0.14);
    let rep_s = 1.0 + 0.08 * rep_hov - 0.12 * rep_sq.max(0.0);
    if rep_hov > 0.01 {
        painter.circle_filled(rep_c, 16.0 * rep_s, palette.fg_alpha((18.0 * rep_hov) as u8));
    }
    widgets::click_ripple(ui, rep_resp.id, rep_c, 14.0, palette.accent, rep_resp.clicked());
    let rep_id = rep_resp.id;
    let rep_clicked = rep_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Repeat").clicked();
    let (rep_at, rep_step) = widgets::trigger_icon_anim(ui.ctx(), rep_id.with("anim"), rep_clicked, Icon::Repeat);
    widgets::paint_icon_anim(&painter, Rect::from_center_size(rep_c, vec2(16.6 * rep_s, 16.6 * rep_s)), Icon::Repeat, widgets::mix(rep_col, palette.text_primary, rep_hov), rep_at, rep_step);
    if rep_clicked {
        audio.toggle_repeat();
    }
    if rep_on {
        let bar = Rect::from_center_size(pos2(rep_c.x, controls_y + 13.5), vec2(14.0, 2.5));
        painter.rect_filled(bar, 1.25, palette.accent);
    }

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);
    let seek_y = cy + 23.0;
    let time_w = 44.0;
    let seek_w = (center_w - time_w * 2.0 - 16.0).max(80.0);
    let seek_rect = Rect::from_center_size(pos2(cx, seek_y), vec2(seek_w, 28.0));
    let time_col = if palette.is_liquid { Color32::from_white_alpha(190) } else { palette.text_dim };
    painter.text(pos2(seek_rect.min.x - 10.0, seek_y), Align2::RIGHT_CENTER, format_time(pos), FontId::proportional(11.5), time_col);
    let right_label = if *show_remaining_time {
        format!("-{}", format_time((dur - pos).max(0.0)))
    } else {
        format_time(dur)
    };
    let right_time_rect = Rect::from_min_size(pos2(seek_rect.max.x + 6.0, seek_y - 10.0), vec2(46.0, 20.0));
    let right_time_resp = ui.interact(right_time_rect, ui.id().with("pb_time_toggle"), Sense::click());
    let right_time_col = if right_time_resp.hovered() { palette.text_primary } else { time_col };
    painter.text(pos2(seek_rect.max.x + 10.0, seek_y), Align2::LEFT_CENTER, right_label, FontId::proportional(11.5), right_time_col);
    if right_time_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Click to toggle remaining / total time")
        .clicked()
    {
        *show_remaining_time = !*show_remaining_time;
    }
    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    let seek_res = if palette.is_apple {
        widgets::seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, palette.accent, Color32::from_white_alpha(34))
    } else {
        widgets::wavy_seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, palette.accent, Color32::from_white_alpha(30), is_playing)
    };
    if let Some(f) = seek_res {
        audio.seek(f as f64 * dur);
    }

    let right_btn_sz = if palette.is_liquid { 28.0 } else { 32.0 };
    let mut x = bar.max.x - right_margin;
    if icon_at(ui, pos2(x, cy), right_btn_sz, Icon::Fullscreen, palette.text_secondary, palette.text_primary, "pb_fs").on_hover_text("Full screen").clicked() {
        *fullscreen_open = true;
    }
    if !is_compact_bar {
        if crate::platform::monitor_count() > 1 {
            x -= icon_step;
            if icon_at(ui, pos2(x, cy), 32.0, Icon::Monitor, palette.text_secondary, palette.text_primary, "pb_mon").on_hover_text("Move to next monitor (Ctrl+M)").clicked() {
                *on_swap_monitor = true;
            }
        }
        x -= icon_step;
        if *mini_player_open {
            painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
        }
        if icon_at(ui, pos2(x, cy), 32.0, Icon::Mini, if *mini_player_open { palette.accent } else { palette.text_secondary }, palette.text_primary, "pb_mini").on_hover_text("Mini player").clicked() {
            *mini_player_open = !*mini_player_open;
        }
    }
    if show_vol_slider {
        x -= 22.0;
        let vol_rect = Rect::from_min_max(pos2(x - vol_w, cy - 14.0), pos2(x, cy + 14.0));
        let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
        let vol = if status.is_muted { 0.0 } else { status.volume };
        let vol_col = if status.is_muted || status.volume <= 0.01 { palette.text_dim } else { palette.accent };
        if let Some(v) = widgets::volume_bar(&mut vol_ui, vol_w, vol, vol_col, palette.fg_alpha(32)) {
            audio.set_volume(v);
        }
        x -= vol_w + 20.0;
    } else {
        x -= icon_step;
    }
    let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
    if icon_at(ui, pos2(x, cy), 32.0, vol_icon, palette.text_secondary, palette.text_primary, "pb_mute").on_hover_text("Mute").clicked() {
        audio.toggle_mute();
    }
    x -= icon_step;
    let custom_out = audio.selected_output_device().is_some();
    if custom_out {
        painter.circle_filled(pos2(x, cy), 14.0, widgets::with_alpha(palette.accent, 34));
    }
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Speaker, if custom_out { palette.accent } else { palette.text_secondary }, palette.accent, "pb_spk")
        .on_hover_text(crate::i18n::t("Audio Output & Speakers"))
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_open_cast"), true));
    }
    x -= icon_step;
    if *lyrics_drawer_open {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    let lyr_col = if *lyrics_drawer_open { palette.accent } else { palette.text_secondary };
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Lyrics, lyr_col, palette.text_primary, "pb_lyrics").on_hover_text("Lyrics").clicked() {
        *lyrics_drawer_open = !*lyrics_drawer_open;
    }
    x -= icon_step;
    if *queue_drawer_open {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    let q_col = if *queue_drawer_open { palette.accent } else { palette.text_secondary };
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Queue, q_col, palette.text_primary, "pb_queue").on_hover_text("Up Next Queue").clicked() {
        *queue_drawer_open = !*queue_drawer_open;
    }
    x -= icon_step;
    let eq_active = *audio_fx_open || audio.eq_snapshot().enabled || (audio.speed() - 1.0).abs() > 0.01 || sleep_timer_active;
    if eq_active {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    let fx_col = if eq_active { palette.accent } else { palette.text_secondary };
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Sliders, fx_col, palette.text_primary, "pb_fx").on_hover_text("Equalizer, Speed & Sleep Timer").clicked() {
        *audio_fx_open = !*audio_fx_open;
    }
}

pub(crate) fn format_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

#[allow(clippy::too_many_arguments)]
pub fn render_apple_top_player_bar(
    ui: &mut Ui,
    audio: &mut AudioEngine,
    palette: &ThemePalette,
    covers: &CoverManager,
    fullscreen_open: &mut bool,
    mini_player_open: &mut bool,
    lyrics_drawer_open: &mut bool,
    queue_drawer_open: &mut bool,
    audio_fx_open: &mut bool,
    sleep_timer_active: bool,
    show_remaining_time: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    _on_swap_monitor: &mut bool,
    on_open_artist: &mut Option<String>,
) {
    let status = audio.status();
    let is_playing = status.state == PlaybackState::Playing;
    let bar = ui.max_rect();
    let painter = ui.painter().clone();
    let cy = bar.center().y;

    painter.rect_filled(bar, 0.0, palette.player_bg);
    painter.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0_f32, palette.border));

    let left_x = bar.min.x + 18.0;
    let shuf_on = audio.is_shuffle();
    if icon_at(ui, pos2(left_x + 12.0, cy), 28.0, Icon::Shuffle, if shuf_on { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_shuf")
        .on_hover_text("Shuffle").clicked()
    {
        audio.toggle_shuffle();
    }
    if icon_at(ui, pos2(left_x + 44.0, cy), 30.0, Icon::Prev, palette.text_primary, Color32::WHITE, "ap_prev")
        .on_hover_text("Previous").clicked()
    {
        *on_prev_next = Some(false);
    }
    let play_icon = if is_playing { Icon::Pause } else { Icon::Play };
    if icon_at(ui, pos2(left_x + 78.0, cy), 34.0, play_icon, Color32::WHITE, Color32::WHITE, "ap_play")
        .on_hover_text(if is_playing { "Pause" } else { "Play" }).clicked()
    {
        audio.toggle_play();
    }
    if icon_at(ui, pos2(left_x + 112.0, cy), 30.0, Icon::Next, palette.text_primary, Color32::WHITE, "ap_next")
        .on_hover_text("Next").clicked()
    {
        *on_prev_next = Some(true);
    }
    let rep_on = audio.is_repeat();
    if icon_at(ui, pos2(left_x + 144.0, cy), 28.0, Icon::Repeat, if rep_on { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_rep")
        .on_hover_text("Repeat").clicked()
    {
        audio.toggle_repeat();
    }

    let lcd_w = (bar.width() * 0.38).clamp(220.0, 440.0);
    let lcd_rect = Rect::from_center_size(pos2(bar.center().x, cy), vec2(lcd_w, 46.0));
    painter.rect_filled(lcd_rect, 8.0, Color32::from_rgb(52, 52, 56));
    painter.rect_stroke(lcd_rect, 8.0, Stroke::new(1.0_f32, palette.border));

    let art_rect = Rect::from_min_size(pos2(lcd_rect.min.x + 4.0, lcd_rect.min.y + 4.0), vec2(38.0, 38.0));
    match &status.current_track {
        Some(track) => {
            widgets::artwork(ui, art_rect, covers.get_for_track(track), 5.0, palette.bg_card);
            let art_resp = ui.interact(art_rect, ui.id().with("ap_art_fs"), Sense::click());
            if art_resp.hovered() {
                painter.rect_filled(art_rect, 5.0, Color32::from_black_alpha(90));
                widgets::paint_icon(&painter, Rect::from_center_size(art_rect.center(), vec2(15.0, 15.0)), Icon::Fullscreen, Color32::WHITE);
            }
            if art_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open Fullscreen").clicked() {
                *fullscreen_open = true;
            }

            let text_left = art_rect.max.x + 10.0;
            let text_right = lcd_rect.max.x - 34.0;
            let text_w = (text_right - text_left).max(60.0);

            clipped_text(
                ui,
                pos2(text_left, lcd_rect.min.y + 5.0),
                text_w,
                &track.title,
                FontId::new(12.5, widgets::semibold()),
                palette.text_primary,
            );
            let sub = if let Some(ref alb) = track.album {
                if !alb.trim().is_empty() {
                    format!("{} — {}", track.artist, alb)
                } else {
                    track.artist.clone()
                }
            } else {
                track.artist.clone()
            };
            let artist_rect = Rect::from_min_size(pos2(text_left, lcd_rect.min.y + 21.0), vec2(text_w, 14.0));
            let artist_resp = ui.interact(artist_rect, ui.id().with("ap_artist_open"), Sense::click());
            clipped_text(
                ui,
                pos2(text_left, lcd_rect.min.y + 21.0),
                text_w,
                &sub,
                FontId::proportional(11.0),
                if artist_resp.hovered() { palette.accent } else { palette.text_secondary },
            );
            if artist_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_open_artist = Some(track.artist.clone());
            }

            let heart_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let heart_col = if track.liked {
                if palette.is_light() { palette.text_primary } else { Color32::WHITE }
            } else {
                palette.text_dim
            };
            if icon_at(ui, pos2(lcd_rect.max.x - 18.0, lcd_rect.center().y - 3.0), 24.0, heart_icon, heart_col, palette.text_primary, "ap_like")
                .on_hover_text("Favorite")
                .clicked()
            {
                *on_toggle_like = Some(track.id.clone());
            }

            let dur = status.duration_sec.max(1.0);
            let pos = status.position_sec.clamp(0.0, dur);
            let scrub_x0 = art_rect.max.x + 8.0;
            let scrub_x1 = lcd_rect.max.x - 8.0;
            let scrub_w = (scrub_x1 - scrub_x0).max(40.0);
            let scrub_rect = Rect::from_min_max(pos2(scrub_x0, lcd_rect.max.y - 7.0), pos2(scrub_x1, lcd_rect.max.y - 1.0));
            let scrub_resp = ui.interact(scrub_rect.expand2(vec2(0.0, 3.0)), ui.id().with("ap_scrub"), Sense::click_and_drag());
            let frac = (pos / dur) as f32;
            let track_bar = Rect::from_min_size(pos2(scrub_x0, lcd_rect.max.y - 4.0), vec2(scrub_w, 2.5));
            painter.rect_filled(track_bar, 1.25, Color32::from_white_alpha(28));
            painter.rect_filled(Rect::from_min_size(track_bar.min, vec2(scrub_w * frac, 2.5)), 1.25, palette.accent);
            if (scrub_resp.clicked() || scrub_resp.dragged()) && scrub_resp.interact_pointer_pos().is_some() {
                if let Some(p) = scrub_resp.interact_pointer_pos() {
                    let f = ((p.x - scrub_x0) / scrub_w).clamp(0.0, 1.0);
                    audio.seek(f as f64 * dur);
                }
            }

            if bar.width() >= 960.0 {
                let right_label = if *show_remaining_time {
                    format!("-{}", format_time((dur - pos).max(0.0)))
                } else {
                    format_time(dur)
                };
                let t_rect = Rect::from_min_size(pos2(lcd_rect.max.x + 6.0, cy - 10.0), vec2(42.0, 20.0));
                let t_resp = ui.interact(t_rect, ui.id().with("ap_time_toggle"), Sense::click());
                painter.text(
                    pos2(lcd_rect.max.x + 8.0, cy),
                    Align2::LEFT_CENTER,
                    right_label,
                    FontId::proportional(11.0),
                    if t_resp.hovered() { palette.text_primary } else { palette.text_dim },
                );
                if t_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click to toggle remaining / total time").clicked() {
                    *show_remaining_time = !*show_remaining_time;
                }
            }
        }
        None => {
            painter.rect_filled(art_rect, 5.0, palette.bg_card);
            widgets::paint_icon(&painter, Rect::from_center_size(art_rect.center(), vec2(16.0, 16.0)), Icon::Note, palette.text_dim);
            painter.text(
                pos2(lcd_rect.center().x + 16.0, lcd_rect.center().y),
                Align2::CENTER_CENTER,
                "Not Playing",
                FontId::new(12.5, widgets::semibold()),
                palette.text_dim,
            );
        }
    }

    let is_compact = bar.width() < 920.0;
    let mut x = bar.max.x - 22.0;
    if icon_at(ui, pos2(x, cy), 28.0, Icon::Fullscreen, palette.text_secondary, palette.text_primary, "ap_fs")
        .on_hover_text("Full screen").clicked()
    {
        *fullscreen_open = true;
    }
    if !is_compact {
        x -= 30.0;
        if icon_at(ui, pos2(x, cy), 28.0, Icon::Mini, if *mini_player_open { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_mini")
            .on_hover_text("Mini player").clicked()
        {
            *mini_player_open = !*mini_player_open;
        }
    }
    x -= 30.0;
    if icon_at(ui, pos2(x, cy), 28.0, Icon::Queue, if *queue_drawer_open { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_queue")
        .on_hover_text("Playing Next").clicked()
    {
        *queue_drawer_open = !*queue_drawer_open;
    }
    x -= 30.0;
    if icon_at(ui, pos2(x, cy), 28.0, Icon::Lyrics, if *lyrics_drawer_open { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_lyrics")
        .on_hover_text("Lyrics").clicked()
    {
        *lyrics_drawer_open = !*lyrics_drawer_open;
    }
    x -= 30.0;
    let eq_active = *audio_fx_open || audio.eq_snapshot().enabled || (audio.speed() - 1.0).abs() > 0.01 || sleep_timer_active;
    if icon_at(ui, pos2(x, cy), 28.0, Icon::Sliders, if eq_active { palette.accent } else { palette.text_secondary }, palette.text_primary, "ap_fx")
        .on_hover_text("Equalizer & Speed").clicked()
    {
        *audio_fx_open = !*audio_fx_open;
    }
    if bar.width() >= 820.0 {
        x -= 20.0;
        let vol_w = if is_compact { 56.0 } else { 76.0 };
        let vol_rect = Rect::from_min_max(pos2(x - vol_w, cy - 14.0), pos2(x, cy + 14.0));
        let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
        let vol = if status.is_muted { 0.0 } else { status.volume };
        let vol_col = if status.is_muted || status.volume <= 0.01 { palette.text_dim } else { palette.text_secondary };
        if let Some(v) = widgets::volume_bar(&mut vol_ui, vol_w, vol, vol_col, palette.fg_alpha(32)) {
            audio.set_volume(v);
        }
        x -= vol_w + 18.0;
        let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
        if icon_at(ui, pos2(x, cy), 28.0, vol_icon, palette.text_secondary, palette.text_primary, "ap_mute")
            .on_hover_text("Mute").clicked()
        {
            audio.toggle_mute();
        }
        x -= 28.0;
        let custom_out = audio.selected_output_device().is_some();
        if icon_at(ui, pos2(x, cy), 28.0, Icon::Speaker, if custom_out { palette.accent } else { palette.text_secondary }, palette.accent, "ap_spk")
            .on_hover_text(crate::i18n::t("Audio Output & Speakers"))
            .clicked()
        {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_open_cast"), true));
        }
    }
}
