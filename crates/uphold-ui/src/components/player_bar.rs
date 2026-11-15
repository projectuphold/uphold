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
        ui.painter().circle_filled(center, size * 0.5 * scale, Color32::from_white_alpha((16.0 * hov_t) as u8));
    }
    widgets::click_ripple(ui, resp.id, center, size * 0.42, hover, resp.clicked());
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(center, vec2(size * 0.52 * scale, size * 0.52 * scale)),
        icon,
        widgets::mix(color, hover, hov_t),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn clipped_text(ui: &Ui, pos: Pos2, max_w: f32, text: &str, font: FontId, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let clip = Rect::from_min_size(pos2(pos.x, pos.y - 2.0), vec2(max_w, galley.size().y + 4.0));
    ui.painter().with_clip_rect(clip).galley(pos, galley, color);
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
        let glow = covers.color_for_track(track);
        widgets::radial_glow(
            &painter.with_clip_rect(bar),
            pos2(bar.min.x + 110.0, cy),
            340.0,
            widgets::with_alpha(glow, if palette.is_liquid { 30 } else { 22 }),
        );
    }
    if palette.is_liquid {
        let dock = bar.shrink2(vec2(10.0, 6.0));
        crate::liquid_glass::paint_liquid_group(
            &painter,
            dock,
            &[crate::liquid_glass::GlassPrim::rounded(dock, 22.0)],
            0.0,
            false,
            0.0,
        );
    } else {
        painter.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
    }

    let side_w = (bar.width() * 0.28).clamp(220.0, 320.0);

    let art = Rect::from_center_size(pos2(bar.min.x + 20.0 + 28.0, cy), vec2(54.0, 54.0));
    let text_x = art.max.x + 14.0;
    let text_w = (side_w - (text_x - bar.min.x) - 44.0).clamp(90.0, 178.0);

    match &status.current_track {
        Some(track) => {
            widgets::cover_equalizer_halo(
                &painter,
                art,
                8.0,
                covers.color_for_track(track),
                &status.spectrum_bands,
                is_playing,
                ui.input(|i| i.time),
            );
            widgets::artwork(ui, art, covers.get_for_track(track), 8.0, palette.bg_card);
            painter.rect_stroke(art, 8.0, Stroke::new(1.0_f32, Color32::from_white_alpha(28)));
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
            let artist_col = if artist_resp.hovered() { palette.accent } else { palette.text_secondary };
            clipped_text(ui, pos2(text_x, cy + 2.0), text_w, &track.artist, FontId::proportional(12.5), artist_col);
            if artist_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("View Artist").clicked() {
                *on_open_artist = Some(track.artist.clone());
            }
            let heart_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let heart_col = if track.liked { palette.accent } else { palette.text_dim };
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

    let center_w = (bar.width() - side_w * 2.0 - 40.0).clamp(260.0, 620.0);
    let cx = bar.center().x;
    let controls_y = cy - 12.0;

    let shuf_c = pos2(cx - 92.0, controls_y);
    let prev_c = pos2(cx - 48.0, controls_y);
    let play_c = pos2(cx, controls_y);
    let next_c = pos2(cx + 48.0, controls_y);
    let rep_c = pos2(cx + 92.0, controls_y);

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

    if palette.is_liquid {
        let caps_bounds = Rect::from_center_size(play_c, vec2(224.0, 44.0));
        let any_hov = shuf_resp.hovered() || prev_resp.hovered() || play_resp.hovered() || next_resp.hovered() || rep_resp.hovered();
        let max_prs = shuf_sq.max(prev_sq).max(play_sq).max(next_sq).max(rep_sq).max(0.0);
        crate::liquid_glass::paint_liquid_group(
            &painter,
            caps_bounds,
            &[
                crate::liquid_glass::GlassPrim::circle(shuf_c, 15.0 * (1.0 - 0.08 * shuf_sq)),
                crate::liquid_glass::GlassPrim::circle(prev_c, 16.0 * (1.0 - 0.08 * prev_sq)),
                crate::liquid_glass::GlassPrim::circle(play_c, 20.0 * (1.0 - 0.08 * play_sq)),
                crate::liquid_glass::GlassPrim::circle(next_c, 16.0 * (1.0 - 0.08 * next_sq)),
                crate::liquid_glass::GlassPrim::circle(rep_c, 15.0 * (1.0 - 0.08 * rep_sq)),
            ],
            14.0,
            any_hov,
            max_prs,
        );
    }

    let shuf_on = audio.is_shuffle();
    let shuffle_col = if shuf_on { palette.accent } else { palette.text_secondary };
    let shuf_hov = ui.ctx().animate_bool_with_time(shuf_resp.id.with("hov"), shuf_resp.hovered(), 0.14);
    let shuf_s = 1.0 + 0.08 * shuf_hov - 0.12 * shuf_sq.max(0.0);
    if shuf_on {
        painter.circle_filled(shuf_c, 15.0 * shuf_s, widgets::with_alpha(palette.accent, 30));
    } else if !palette.is_liquid && shuf_hov > 0.01 {
        painter.circle_filled(shuf_c, 16.0 * shuf_s, Color32::from_white_alpha((16.0 * shuf_hov) as u8));
    }
    widgets::click_ripple(ui, shuf_resp.id, shuf_c, 14.0, palette.accent, shuf_resp.clicked());
    widgets::paint_icon(&painter, Rect::from_center_size(shuf_c, vec2(16.6 * shuf_s, 16.6 * shuf_s)), Icon::Shuffle, widgets::mix(shuffle_col, palette.text_primary, shuf_hov));
    if shuf_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Shuffle").clicked() {
        audio.toggle_shuffle();
    }
    if shuf_on {
        let bar = Rect::from_center_size(pos2(shuf_c.x, controls_y + 13.5), vec2(14.0, 2.5));
        painter.rect_filled(bar, 1.25, palette.accent);
    }

    let prev_hov = ui.ctx().animate_bool_with_time(prev_resp.id.with("hov"), prev_resp.hovered(), 0.14);
    let prev_s = 1.0 + 0.08 * prev_hov - 0.12 * prev_sq.max(0.0);
    if !palette.is_liquid && prev_hov > 0.01 {
        painter.circle_filled(prev_c, 17.0 * prev_s, Color32::from_white_alpha((16.0 * prev_hov) as u8));
    }
    widgets::click_ripple(ui, prev_resp.id, prev_c, 15.0, Color32::WHITE, prev_resp.clicked());
    widgets::paint_icon(&painter, Rect::from_center_size(prev_c, vec2(17.7 * prev_s, 17.7 * prev_s)), Icon::Prev, widgets::mix(palette.text_primary, Color32::WHITE, prev_hov));
    if prev_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Previous").clicked() {
        *on_prev_next = Some(false);
    }

    {
        let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("pb_hov"), play_resp.hovered(), 0.14);
        let r = if palette.is_liquid { 16.5 } else { 18.5 } * (1.0 + 0.07 * hov_t - 0.12 * play_sq.max(0.0));
        widgets::radial_glow(&painter, play_c, 28.0 + 6.0 * hov_t, widgets::with_alpha(palette.accent, (32.0 + 28.0 * hov_t) as u8));
        painter.circle_filled(play_c, r, Color32::WHITE);
        widgets::click_ripple(ui, play_resp.id, play_c, 18.5, palette.accent, play_resp.clicked());
        let icon = if is_playing { Icon::Pause } else { Icon::Play };
        let off = if is_playing { 0.0 } else { 1.5 };
        let isz = 14.5 * (1.0 + 0.06 * hov_t - 0.12 * play_sq.max(0.0));
        widgets::paint_icon(&painter, Rect::from_center_size(play_c + vec2(off, 0.0), vec2(isz, isz)), icon, Color32::from_rgb(10, 10, 12));
        if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            audio.toggle_play();
        }
    }

    let next_hov = ui.ctx().animate_bool_with_time(next_resp.id.with("hov"), next_resp.hovered(), 0.14);
    let next_s = 1.0 + 0.08 * next_hov - 0.12 * next_sq.max(0.0);
    if !palette.is_liquid && next_hov > 0.01 {
        painter.circle_filled(next_c, 17.0 * next_s, Color32::from_white_alpha((16.0 * next_hov) as u8));
    }
    widgets::click_ripple(ui, next_resp.id, next_c, 15.0, Color32::WHITE, next_resp.clicked());
    widgets::paint_icon(&painter, Rect::from_center_size(next_c, vec2(17.7 * next_s, 17.7 * next_s)), Icon::Next, widgets::mix(palette.text_primary, Color32::WHITE, next_hov));
    if next_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Next").clicked() {
        *on_prev_next = Some(true);
    }

    let rep_on = audio.is_repeat();
    let rep_col = if rep_on { palette.accent } else { palette.text_secondary };
    let rep_hov = ui.ctx().animate_bool_with_time(rep_resp.id.with("hov"), rep_resp.hovered(), 0.14);
    let rep_s = 1.0 + 0.08 * rep_hov - 0.12 * rep_sq.max(0.0);
    if rep_on {
        painter.circle_filled(rep_c, 15.0 * rep_s, widgets::with_alpha(palette.accent, 30));
    } else if !palette.is_liquid && rep_hov > 0.01 {
        painter.circle_filled(rep_c, 16.0 * rep_s, Color32::from_white_alpha((16.0 * rep_hov) as u8));
    }
    widgets::click_ripple(ui, rep_resp.id, rep_c, 14.0, palette.accent, rep_resp.clicked());
    widgets::paint_icon(&painter, Rect::from_center_size(rep_c, vec2(16.6 * rep_s, 16.6 * rep_s)), Icon::Repeat, widgets::mix(rep_col, palette.text_primary, rep_hov));
    if rep_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Repeat").clicked() {
        audio.toggle_repeat();
    }
    if rep_on {
        let bar = Rect::from_center_size(pos2(rep_c.x, controls_y + 13.5), vec2(14.0, 2.5));
        painter.rect_filled(bar, 1.25, palette.accent);
    }

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);
    let seek_y = cy + 22.0;
    let time_w = 40.0;
    let seek_w = center_w - time_w * 2.0 - 16.0;
    let seek_rect = Rect::from_center_size(pos2(cx, seek_y), vec2(seek_w, 16.0));
    painter.text(pos2(seek_rect.min.x - 10.0, seek_y), Align2::RIGHT_CENTER, format_time(pos), FontId::proportional(11.5), palette.text_dim);
    painter.text(pos2(seek_rect.max.x + 10.0, seek_y), Align2::LEFT_CENTER, format_time(dur), FontId::proportional(11.5), palette.text_dim);
    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, palette.accent, Color32::from_white_alpha(30), is_playing) {
        audio.seek(f as f64 * dur);
    }

    let mut x = bar.max.x - 26.0;
    if icon_at(ui, pos2(x, cy), 32.0, Icon::Fullscreen, palette.text_secondary, palette.text_primary, "pb_fs").on_hover_text("Full screen").clicked() {
        *fullscreen_open = true;
    }
    x -= 36.0;
    if icon_at(ui, pos2(x, cy), 32.0, Icon::Monitor, palette.text_secondary, palette.text_primary, "pb_mon").on_hover_text("Move to next monitor (Ctrl+M)").clicked() {
        *on_swap_monitor = true;
    }
    x -= 36.0;
    if *mini_player_open {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    if icon_at(ui, pos2(x, cy), 32.0, Icon::Mini, if *mini_player_open { palette.accent } else { palette.text_secondary }, palette.text_primary, "pb_mini").on_hover_text("Mini player").clicked() {
        *mini_player_open = !*mini_player_open;
    }
    x -= 24.0;
    let vol_w = 88.0;
    let vol_rect = Rect::from_min_max(pos2(x - vol_w, cy - 8.0), pos2(x, cy + 8.0));
    let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
    let vol = if status.is_muted { 0.0 } else { status.volume };
    let vol_col = if status.is_muted || status.volume <= 0.01 { palette.text_dim } else { palette.accent };
    if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, vol_col, Color32::from_white_alpha(28)) {
        audio.set_volume(v);
    }
    x -= vol_w + 20.0;
    let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
    if icon_at(ui, pos2(x, cy), 32.0, vol_icon, palette.text_secondary, palette.text_primary, "pb_mute").on_hover_text("Mute").clicked() {
        audio.toggle_mute();
    }
    x -= 36.0;
    if *lyrics_drawer_open {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    let lyr_col = if *lyrics_drawer_open { palette.accent } else { palette.text_secondary };
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Lyrics, lyr_col, palette.text_primary, "pb_lyrics").on_hover_text("Lyrics").clicked() {
        *lyrics_drawer_open = !*lyrics_drawer_open;
    }
    x -= 34.0;
    if *queue_drawer_open {
        painter.circle_filled(pos2(x, cy), 15.0, widgets::with_alpha(palette.accent, 34));
    }
    let q_col = if *queue_drawer_open { palette.accent } else { palette.text_secondary };
    if icon_at(ui, pos2(x, cy), 30.0, Icon::Queue, q_col, palette.text_primary, "pb_queue").on_hover_text("Up Next Queue").clicked() {
        *queue_drawer_open = !*queue_drawer_open;
    }
    x -= 34.0;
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
