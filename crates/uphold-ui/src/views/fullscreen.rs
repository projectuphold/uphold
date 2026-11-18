use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use std::f32::consts::TAU;
use uphold_audio::{AudioEngine, PlaybackState};
use uphold_core::models::{LyricLine, LyricsData};
use crate::components::visualizer::render_mini_visualizer;
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenMode {
    Lyrics,
    Vinyl,
}

pub fn wrap_lyric_for_max_size(
    painter: &egui::Painter,
    text: &str,
    max_sz: f32,
    family: egui::FontFamily,
    wrap_w: f32,
) -> String {
    let galley = painter.layout(text.to_string(), FontId::new(max_sz, family), Color32::WHITE, wrap_w);
    if galley.rows.len() <= 1 {
        return text.to_string();
    }
    galley
        .rows
        .iter()
        .map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn lyric_anim_size(base_sz: f32, boost: f32, focus: f32) -> f32 {
    let raw_sz = base_sz + focus * boost;
    (raw_sz * 8.0).round() * 0.125
}

pub fn no_rewrap_lyric_size(
    _painter: &egui::Painter,
    _text: &str,
    base_sz: f32,
    boost: f32,
    focus: f32,
    _wrap_w: f32,
) -> f32 {
    lyric_anim_size(base_sz, boost, focus)
}

pub fn build_word_synced_job(
    line: &LyricLine,
    next_line_time: Option<f64>,
    wrapped: &str,
    font_id: FontId,
    is_light_bg: bool,
    base_alpha: u8,
    current_pos: f64,
    halign: egui::Align,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.halign = halign;

    let full_col = adaptive_fg(is_light_bg, base_alpha);
    let dim_alpha = ((base_alpha as f32) * 0.21).round().clamp(16.0, 255.0) as u8;
    let dim_col = adaptive_fg(is_light_bg, dim_alpha);

    let word_col = |t_start: f64, t_end: f64| -> Color32 {
        if current_pos < t_start {
            dim_col
        } else if current_pos >= t_end {
            full_col
        } else {
            let dur = (t_end - t_start).max(0.10);
            let p = ((current_pos - t_start) / (dur * 0.62).max(0.07)).clamp(0.0, 1.0) as f32;
            let s = p * p * (3.0 - 2.0 * p);
            let a = (dim_alpha as f32 + (base_alpha as f32 - dim_alpha as f32) * s)
                .round()
                .clamp(0.0, 255.0) as u8;
            adaptive_fg(is_light_bg, a)
        }
    };

    if !line.words.is_empty() {
        let mut wi = 0usize;
        let mut w_chars_left = line.words[0].text.chars().filter(|c| !c.is_whitespace()).count();
        while wi + 1 < line.words.len() && w_chars_left == 0 {
            wi += 1;
            w_chars_left = line.words[wi].text.chars().filter(|c| !c.is_whitespace()).count();
        }

        let default_line_end = next_line_time
            .filter(|&nt| nt > line.time_sec)
            .unwrap_or(line.time_sec + 3.5);

        let mut run = String::new();
        let mut run_col = full_col;
        let mut has_run = false;

        for ch in wrapped.chars() {
            let col = if ch.is_whitespace() {
                if has_run {
                    run_col
                } else {
                    dim_col
                }
            } else {
                while wi + 1 < line.words.len() && w_chars_left == 0 {
                    wi += 1;
                    w_chars_left = line.words[wi].text.chars().filter(|c| !c.is_whitespace()).count();
                }
                let w = &line.words[wi];
                let t_end = w.end_sec.unwrap_or_else(|| {
                    line.words.get(wi + 1).map(|nw| nw.time_sec).unwrap_or(default_line_end)
                });
                let c = word_col(w.time_sec, t_end.max(w.time_sec + 0.12));
                w_chars_left = w_chars_left.saturating_sub(1);
                c
            };

            if has_run && col != run_col {
                job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
                run.clear();
            }
            run.push(ch);
            run_col = col;
            has_run = true;
        }

        if !run.is_empty() {
            job.append(&run, 0.0, egui::TextFormat::simple(font_id, run_col));
        }
        return job;
    }

    let mut tokens: Vec<(String, bool)> = Vec::new();
    let mut cur = String::new();
    let mut cur_is_word = false;
    for ch in wrapped.chars() {
        let is_w = !ch.is_whitespace();
        if cur.is_empty() {
            cur_is_word = is_w;
            cur.push(ch);
        } else if is_w == cur_is_word {
            cur.push(ch);
        } else {
            tokens.push((std::mem::take(&mut cur), cur_is_word));
            cur_is_word = is_w;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push((cur, cur_is_word));
    }

    let word_weights: Vec<f64> = tokens
        .iter()
        .filter(|(_, is_w)| *is_w)
        .map(|(t, _)| t.chars().count().max(1) as f64 + 1.2)
        .collect();
    let total_w: f64 = word_weights.iter().sum::<f64>().max(1.0);
    let word_count = word_weights.len().max(1);
    let synth_dur = match next_line_time {
        Some(nt) if nt > line.time_sec => {
            (nt - line.time_sec).min((word_count as f64 * 0.42 + 0.35).max(0.75))
        }
        _ => (word_count as f64 * 0.42 + 0.50).clamp(1.0, 5.5),
    };

    let mut acc_w = 0.0;
    let mut wi = 0usize;
    let mut last_col = dim_col;
    for (tok, is_w) in tokens {
        let col = if is_w {
            let w = word_weights[wi];
            let t_start = line.time_sec + synth_dur * (acc_w / total_w);
            let t_end = line.time_sec + synth_dur * ((acc_w + w) / total_w);
            acc_w += w;
            wi += 1;
            let c = word_col(t_start, t_end.max(t_start + 0.14));
            last_col = c;
            c
        } else {
            last_col
        };
        job.append(&tok, 0.0, egui::TextFormat::simple(font_id.clone(), col));
    }

    job
}

pub fn layout_word_synced_lyric(
    painter: &egui::Painter,
    line: &LyricLine,
    next_line_time: Option<f64>,
    wrapped: &str,
    font_id: FontId,
    is_light_bg: bool,
    base_alpha: u8,
    current_pos: f64,
    halign: egui::Align,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_job(build_word_synced_job(
        line,
        next_line_time,
        wrapped,
        font_id,
        is_light_bg,
        base_alpha,
        current_pos,
        halign,
    ))
}

fn color_luminance(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

fn adaptive_fg(is_light: bool, alpha: u8) -> Color32 {
    if is_light {
        Color32::from_rgba_unmultiplied(16, 18, 24, alpha)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
    }
}

pub fn render_fullscreen_view(
    ui: &mut Ui,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    palette: &ThemePalette,
    covers: &CoverManager,
    is_fullscreen: &mut bool,
    mode: &mut FullscreenMode,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
) {
    let status = audio.status();
    let current_pos = status.position_sec;
    let is_playing = status.state == PlaybackState::Playing;

    let track_opt = status.current_track.as_ref();
    let tint = track_opt.map(|t| covers.color_for_track(t)).unwrap_or(palette.accent);
    let cover_pal = track_opt
        .map(|t| covers.palette_for_track(t))
        .unwrap_or([palette.accent; 4]);
    let cover_texture = track_opt.and_then(|t| covers.get_for_track(t));

    let screen_rect = ui.max_rect();
    let painter = ui.painter().clone();
    let time = ui.input(|i| i.time);
    let speed = if is_playing { 1.55 } else { 0.50 };
    let t = time * speed;

    let base_bg = widgets::mix(cover_pal[0], palette.bg_base, 0.72);
    painter.rect_filled(screen_rect, 0.0, base_bg);

    let orb_scale = screen_rect.width().max(screen_rect.height()) * 0.62;
    let orb_specs = [
        (0.25 + 0.26 * (t * 0.92).sin(), 0.30 + 0.24 * (t * 0.74).cos(), orb_scale * 1.05, widgets::mix(cover_pal[0], palette.bg_base, 0.35), 72u8),
        (0.75 + 0.25 * (t * 0.68 + 1.3).cos(), 0.28 + 0.26 * (t * 0.88 + 0.7).sin(), orb_scale * 0.98, widgets::mix(cover_pal[1], palette.bg_base, 0.35), 68u8),
        (0.30 + 0.28 * (t * 0.79 + 2.5).cos(), 0.74 + 0.22 * (t * 0.63 + 1.8).sin(), orb_scale * 1.08, widgets::mix(cover_pal[2], palette.bg_base, 0.35), 68u8),
        (0.74 + 0.24 * (t * 0.84 + 4.0).sin(), 0.70 + 0.25 * (t * 0.96 + 3.1).cos(), orb_scale * 1.02, widgets::mix(cover_pal[3], palette.bg_base, 0.35), 64u8),
        (0.50 + 0.22 * (t * 0.55 + 0.9).sin(), 0.50 + 0.24 * (t * 0.62 + 2.2).cos(), orb_scale * 0.92, widgets::mix(tint, palette.bg_base, 0.35), 52u8),
    ];
    for (fx, fy, rad, col, alpha) in orb_specs {
        let c = pos2(
            screen_rect.min.x + screen_rect.width() * fx as f32,
            screen_rect.min.y + screen_rect.height() * fy as f32,
        );
        widgets::radial_glow(&painter, c, rad, widgets::with_alpha(col, alpha));
    }

    painter.rect_filled(screen_rect, 0.0, Color32::from_black_alpha(96));
    let _ = color_luminance(base_bg);
    let is_light_bg = false;

    let fg_primary = adaptive_fg(is_light_bg, 255);
    let fg_secondary = adaptive_fg(is_light_bg, 195);
    let fg_dim = adaptive_fg(is_light_bg, 140);
    let track_rail = adaptive_fg(is_light_bg, 48);
    let play_icon_col = if is_light_bg { Color32::WHITE } else { Color32::from_rgb(14, 15, 20) };

    let is_compact = screen_rect.width() < 560.0;
    if is_compact {
        render_mobile_fullscreen(
            ui,
            screen_rect,
            palette,
            audio,
            track_opt,
            cover_texture,
            lyrics,
            mode,
            is_fullscreen,
            on_prev_next,
            on_toggle_like,
            &status,
            is_playing,
            current_pos,
            time,
            fg_primary,
            fg_secondary,
            fg_dim,
            track_rail,
            tint,
        );
        return;
    }
    let top_bar_w = if is_compact {
        (screen_rect.width() - 24.0).max(260.0)
    } else {
        (screen_rect.width() * 0.52).clamp(440.0, 720.0)
    };
    let top_bar_y = if is_compact {
        screen_rect.min.y + 44.0
    } else {
        screen_rect.min.y + (screen_rect.height() * 0.042).clamp(26.0, 46.0)
    };
    let top_bar_rect = Rect::from_center_size(
        pos2(screen_rect.center().x, top_bar_y),
        vec2(top_bar_w, 42.0),
    );

    let glass_bg = if is_light_bg {
        Color32::from_rgba_unmultiplied(255, 255, 255, 130)
    } else {
        Color32::from_rgba_unmultiplied(16, 18, 26, 140)
    };
    let glass_border = adaptive_fg(is_light_bg, 28);
    painter.rect_filled(top_bar_rect, 21.0, glass_bg);
    painter.rect_stroke(top_bar_rect, 21.0, Stroke::new(1.0_f32, glass_border));

    let logo_r = Rect::from_center_size(pos2(top_bar_rect.min.x + 24.0, top_bar_rect.center().y), vec2(22.0, 22.0));
    if let Some(logo) = covers.get_logo() {
        painter.image(
            logo.id(),
            logo_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            fg_primary,
        );
    }
    if !is_compact {
        painter.text(
            pos2(logo_r.max.x + 10.0, top_bar_rect.center().y),
            Align2::LEFT_CENTER,
            "UPHOLD",
            FontId::new(14.0, widgets::bold()),
            fg_primary,
        );
    }

    let switch_c = if is_compact {
        pos2(top_bar_rect.center().x - 10.0, top_bar_rect.center().y)
    } else {
        top_bar_rect.center()
    };
    let pill_w = if is_compact { 84.0 } else { 112.0 };
    let pill_offset = if is_compact { 46.0 } else { 60.0 };
    let l_rect = Rect::from_center_size(pos2(switch_c.x - pill_offset, switch_c.y), vec2(pill_w, 26.0));
    let l_resp = ui.interact(l_rect, ui.id().with("mode_lyrics"), Sense::click());
    let l_fb = widgets::button_feedback(ui, &l_resp, l_rect.center(), 26.0, fg_primary);
    let dl_rect = Rect::from_center_size(l_rect.center(), l_rect.size() * l_fb);
    let l_active = *mode == FullscreenMode::Lyrics;
    if l_active {
        painter.rect_filled(dl_rect, 13.0 * l_fb, fg_primary);
    } else if l_resp.hovered() {
        painter.rect_filled(dl_rect, 13.0 * l_fb, adaptive_fg(is_light_bg, 20));
    }
    let l_col = if l_active { play_icon_col } else { fg_secondary };
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(dl_rect.min.x + 16.0 * l_fb, dl_rect.center().y), vec2(12.0, 12.0) * l_fb), Icon::Lyrics, l_col);
    painter.text(
        pos2(dl_rect.min.x + 30.0 * l_fb, dl_rect.center().y),
        Align2::LEFT_CENTER,
        if is_compact { "Lyrics" } else { "Lyrics Stage" },
        FontId::new(11.5 * l_fb, widgets::semibold()),
        l_col,
    );
    if l_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *mode = FullscreenMode::Lyrics;
    }

    let v_rect = Rect::from_center_size(pos2(switch_c.x + pill_offset, switch_c.y), vec2(pill_w, 26.0));
    let v_resp = ui.interact(v_rect, ui.id().with("mode_vinyl"), Sense::click());
    let v_fb = widgets::button_feedback(ui, &v_resp, v_rect.center(), 26.0, fg_primary);
    let dv_rect = Rect::from_center_size(v_rect.center(), v_rect.size() * v_fb);
    let v_active = *mode == FullscreenMode::Vinyl;
    if v_active {
        painter.rect_filled(dv_rect, 13.0 * v_fb, fg_primary);
    } else if v_resp.hovered() {
        painter.rect_filled(dv_rect, 13.0 * v_fb, adaptive_fg(is_light_bg, 20));
    }
    let v_col = if v_active { play_icon_col } else { fg_secondary };
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(dv_rect.min.x + 16.0 * v_fb, dv_rect.center().y), vec2(12.0, 12.0) * v_fb), Icon::Disc, v_col);
    painter.text(
        pos2(dv_rect.min.x + 30.0 * v_fb, dv_rect.center().y),
        Align2::LEFT_CENTER,
        if is_compact { "Vinyl" } else { "Vinyl Focus" },
        FontId::new(11.5 * v_fb, widgets::semibold()),
        v_col,
    );
    if v_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *mode = FullscreenMode::Vinyl;
    }

    if !is_compact {
        let mon_rect = Rect::from_min_size(pos2(top_bar_rect.max.x - 114.0, top_bar_rect.center().y - 13.0), vec2(28.0, 26.0));
        let mon_resp = ui.interact(mon_rect, ui.id().with("fs_mon_btn"), Sense::click());
        let m_fb = widgets::button_feedback(ui, &mon_resp, mon_rect.center(), 20.0, fg_primary);
        let dmon_rect = Rect::from_center_size(mon_rect.center(), mon_rect.size() * m_fb);
        let mon_fill = if mon_resp.hovered() { adaptive_fg(is_light_bg, 32) } else { adaptive_fg(is_light_bg, 16) };
        painter.rect_filled(dmon_rect, 13.0 * m_fb, mon_fill);
        widgets::paint_icon(&painter, Rect::from_center_size(dmon_rect.center(), vec2(12.0, 12.0) * m_fb), Icon::Monitor, fg_primary);
        if mon_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Move to next monitor (Ctrl+M)").clicked() {
            *on_swap_monitor = true;
        }
    }

    let exit_rect = Rect::from_min_size(pos2(top_bar_rect.max.x - 76.0, top_bar_rect.center().y - 13.0), vec2(64.0, 26.0));
    let exit_resp = ui.interact(exit_rect, ui.id().with("fs_exit_btn"), Sense::click());
    let e_fb = widgets::button_feedback(ui, &exit_resp, exit_rect.center(), 24.0, fg_primary);
    let dexit_rect = Rect::from_center_size(exit_rect.center(), exit_rect.size() * e_fb);
    let exit_fill = if exit_resp.hovered() { adaptive_fg(is_light_bg, 32) } else { adaptive_fg(is_light_bg, 16) };
    painter.rect_filled(dexit_rect, 13.0 * e_fb, exit_fill);
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(dexit_rect.min.x + 18.0 * e_fb, dexit_rect.center().y), vec2(10.0, 10.0) * e_fb), Icon::Close, fg_primary);
    painter.text(pos2(dexit_rect.min.x + 32.0 * e_fb, dexit_rect.center().y), Align2::LEFT_CENTER, "Exit", FontId::new(11.5 * e_fb, widgets::semibold()), fg_primary);
    if exit_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *is_fullscreen = false;
    }

    let stage_top = top_bar_rect.max.y + 24.0;
    let stage_bottom = if *mode == FullscreenMode::Lyrics {
        screen_rect.max.y - 24.0
    } else {
        screen_rect.max.y - 110.0
    };
    let stage_h = stage_bottom - stage_top;

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);

    match mode {
        FullscreenMode::Lyrics => {
            let has_lyrics = !lyrics.lines.is_empty();
            let pad_x = if is_compact { 20.0 } else { (screen_rect.width() * 0.06).clamp(32.0, 120.0) };
            let stage_w = (screen_rect.width() - pad_x * 2.0).min(1360.0);
            let stage_x0 = screen_rect.center().x - stage_w * 0.5;

            let art_sz = if is_compact {
                (stage_w * 0.44).clamp(130.0, 180.0)
            } else if has_lyrics {
                (stage_h * 0.48).clamp(200.0, 440.0).min(stage_w * 0.36)
            } else {
                (stage_h * 0.56).clamp(240.0, 500.0).min(stage_w * 0.55)
            };
            let col_gap = (stage_w * 0.075).clamp(40.0, 108.0);
            let left_x = if is_compact {
                screen_rect.center().x - (stage_w.min(340.0)) * 0.5
            } else if has_lyrics {
                stage_x0
            } else {
                screen_rect.center().x - art_sz * 0.5
            };
            let left_col_w = if is_compact { stage_w.min(340.0) } else { art_sz };
            let right_x = if is_compact { stage_x0 } else { stage_x0 + art_sz + col_gap };
            let right_w = if is_compact { stage_w } else { (stage_x0 + stage_w - right_x).max(260.0) };

            let total_left_h = art_sz + 20.0 + 58.0 + 24.0 + 104.0;
            let left_top = if is_compact {
                stage_top
            } else {
                (stage_top + (stage_h - total_left_h).max(0.0) * 0.45).max(stage_top)
            };
            let left_rect = Rect::from_min_size(pos2(left_x, left_top), vec2(left_col_w, stage_h));
            let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));

            left_ui.vertical(|ui| {
                let mut art_rect = Rect::NOTHING;
                ui.horizontal(|ui| {
                    if is_compact {
                        ui.add_space(((left_col_w - art_sz) * 0.5).max(0.0));
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::hover());
                    art_rect = r;

                    for (exp, alpha) in [(16.0_f32, 14u8), (10.0, 20), (4.0, 28)] {
                        painter.rect_filled(art_rect.expand(exp), 20.0 + exp * 0.6, Color32::from_black_alpha(alpha));
                    }
                    widgets::cover_equalizer_halo(
                        &painter,
                        art_rect,
                        20.0,
                        tint,
                        &status.spectrum_bands,
                        is_playing,
                        time,
                    );
                    widgets::artwork(ui, art_rect, cover_texture, 20.0, palette.bg_card);
                });

                ui.add_space(20.0);

                let ctrl_w = if is_compact { left_col_w } else { art_sz };
                if let Some(track) = track_opt {
                    let tx_w = ctrl_w - 40.0;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            widgets::text_fit(
                                &painter,
                                ui.cursor().min,
                                tx_w,
                                &track.title,
                                FontId::new(24.0, widgets::bold()),
                                fg_primary,
                            );
                            ui.add_space(30.0);
                            let sub = match &track.album {
                                Some(a) if !a.is_empty() => format!("{}  ·  {}", track.artist, a),
                                _ => track.artist.clone(),
                            };
                            widgets::text_fit(
                                &painter,
                                ui.cursor().min,
                                tx_w,
                                &sub,
                                FontId::new(14.0, widgets::semibold()),
                                fg_secondary,
                            );
                        });

                        let heart_x = if is_compact { left_rect.min.x + ctrl_w - 14.0 } else { art_rect.max.x - 14.0 };
                        let heart_c = pos2(heart_x, ui.cursor().min.y + 16.0);
                        let heart_rect = Rect::from_center_size(heart_c, vec2(32.0, 32.0));
                        let heart = ui.interact(heart_rect, ui.id().with("fs_heart_btn"), Sense::click());
                        let h_fb = widgets::button_feedback(ui, &heart, heart_c, 20.0, fg_primary);
                        if heart.hovered() {
                            painter.circle_filled(heart_c, 15.0 * h_fb, adaptive_fg(is_light_bg, 22));
                        }
                        let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                        let col = if track.liked { fg_primary } else if heart.hovered() { fg_primary } else { fg_dim };
                        widgets::paint_icon(&painter, Rect::from_center_size(heart_c, vec2(18.0, 18.0) * h_fb), icon, col);
                        if heart.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_toggle_like = Some(track.id.clone());
                        }
                    });
                }

                ui.add_space(if is_compact { 18.0 } else { 28.0 });

                let player_h = if status.state == PlaybackState::Buffering { 150.0 } else { 132.0 };
                let (player_rect, _) = ui.allocate_exact_size(vec2(ctrl_w, player_h), Sense::hover());
                let lp = ui.painter().clone();

                let bar_rect = Rect::from_min_size(pos2(player_rect.min.x, player_rect.min.y + 4.0), vec2(ctrl_w, 16.0));
                let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar_rect));
                if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, ctrl_w, (pos / dur) as f32, fg_primary, track_rail, is_playing) {
                    audio.seek(f as f64 * dur);
                }

                lp.text(pos2(bar_rect.min.x, bar_rect.max.y + 5.0), Align2::LEFT_TOP, format_time(pos), FontId::proportional(11.0), fg_dim);
                lp.text(pos2(bar_rect.max.x, bar_rect.max.y + 5.0), Align2::RIGHT_TOP, format_time(dur), FontId::proportional(11.0), fg_dim);

                let ctrl_y = player_rect.min.y + 62.0;
                let cx = player_rect.center().x;

                if toggle_icon_at(ui, pos2(cx - 114.0, ctrl_y), 34.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, is_light_bg, "fs_left_shuffle").clicked() {
                    audio.toggle_shuffle();
                }
                if icon_at(ui, pos2(cx - 58.0, ctrl_y), 36.0, Icon::Prev, fg_primary, fg_primary, is_light_bg, "fs_left_prev").clicked() {
                    *on_prev_next = Some(false);
                }

                let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(50.0, 50.0));
                let play_resp = ui.interact(play_r, ui.id().with("fs_left_play"), Sense::click());
                let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("hov"), play_resp.hovered(), 0.14);
                let press_t = ui.ctx().animate_bool_with_time(play_resp.id.with("prs"), play_resp.is_pointer_button_down_on(), 0.08);
                let pr = 24.0 * (1.0 + 0.07 * hov_t - 0.14 * press_t);
                lp.circle_filled(play_r.center(), pr, fg_primary);
                widgets::click_ripple(ui, play_resp.id, play_r.center(), 24.0, fg_primary, play_resp.clicked());
                let p_icon = if is_playing { Icon::Pause } else { Icon::Play };
                let p_off = if is_playing { 0.0 } else { 2.0 };
                let isz = 18.0 * (1.0 + 0.06 * hov_t - 0.14 * press_t);
                widgets::paint_icon(&lp, Rect::from_center_size(play_r.center() + vec2(p_off, 0.0), vec2(isz, isz)), p_icon, play_icon_col);
                if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    audio.toggle_play();
                }

                if icon_at(ui, pos2(cx + 58.0, ctrl_y), 36.0, Icon::Next, fg_primary, fg_primary, is_light_bg, "fs_left_next").clicked() {
                    *on_prev_next = Some(true);
                }
                if toggle_icon_at(ui, pos2(cx + 114.0, ctrl_y), 34.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, is_light_bg, "fs_left_repeat").clicked() {
                    audio.toggle_repeat();
                }

                let vol_y = ctrl_y + 44.0;
                let vol_w = (art_sz * 0.62).clamp(150.0, 220.0);
                let vol_start_x = cx - vol_w * 0.5 + 14.0;
                let vol_rect = Rect::from_min_max(pos2(vol_start_x, vol_y - 9.0), pos2(vol_start_x + vol_w, vol_y + 9.0));
                let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
                let vol = if status.is_muted { 0.0 } else { status.volume };
                if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, fg_secondary, track_rail) {
                    audio.set_volume(v);
                }
                let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
                if icon_at(ui, pos2(vol_start_x - 18.0, vol_y), 30.0, vol_icon, fg_dim, fg_primary, is_light_bg, "fs_left_mute").clicked() {
                    audio.toggle_mute();
                }

                if status.state == PlaybackState::Buffering {
                    lp.text(
                        pos2(player_rect.center().x, player_rect.max.y - 6.0),
                        Align2::CENTER_CENTER,
                        "Streaming audio chunks...",
                        FontId::new(11.5, widgets::semibold()),
                        fg_secondary,
                    );
                }
            });

            if has_lyrics {
                let right_top = if is_compact { stage_top + art_sz + 185.0 } else { stage_top };
                let right_h = (stage_bottom - right_top).max(160.0);
                let right_rect = Rect::from_min_size(pos2(right_x, right_top), vec2(right_w, right_h));
                let right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
                let base_lyric_sz = if is_compact { 17.0 } else { (screen_rect.height() * 0.036).clamp(26.0, 42.0) };
                let active_lyric_boost = if is_compact { 3.5 } else { (screen_rect.height() * 0.011).clamp(6.0, 12.0) };
                let lyric_gap = if is_compact { 14.0 } else { (screen_rect.height() * 0.034).clamp(24.0, 40.0) };

                let mut active_idx = 0;
                for (idx, line) in lyrics.lines.iter().enumerate() {
                    if current_pos >= line.time_sec {
                        active_idx = idx;
                    } else {
                        break;
                    }
                }

                let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                let spring_id = ui.id().with("fs_smooth_lyric_idx_v2");
                let target_idx = active_idx as f32;
                let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
                let diff = target_idx - prev_smooth;
                let smooth_idx = if diff.abs() > 8.0 {
                    prev_smooth + diff * (1.0 - (-18.0 * dt).exp())
                } else {
                    prev_smooth + diff * (1.0 - (-9.5 * dt).exp())
                };
                ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));
                if (target_idx - smooth_idx).abs() > 0.002 {
                    ui.ctx().request_repaint();
                }

                let last_idx = lyrics.lines.len().saturating_sub(1);
                let center_i = (smooth_idx.round() as usize).min(last_idx);
                let win_start = center_i.saturating_sub(3);
                let win_end = (center_i + 4).min(last_idx);
                let sp = right_ui.painter().with_clip_rect(right_rect);
                let wrap_w = (right_w - 24.0).max(160.0);

                let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
                for idx in win_start..=win_end {
                    let trimmed = lyrics.lines[idx].text.trim();
                    let family = widgets::bold();
                    let h = if trimmed.is_empty() {
                        34.0
                    } else {
                        let max_sz = base_lyric_sz + active_lyric_boost;
                        let wrapped = wrap_lyric_for_max_size(&sp, trimmed, max_sz, family.clone(), wrap_w);
                        let g = sp.layout(wrapped, FontId::new(max_sz, family), fg_primary, f32::INFINITY);
                        g.size().y
                    };
                    heights.push(h);
                }

                let gap = lyric_gap;
                let mut y_offsets = vec![0.0_f32; heights.len()];
                for i in 1..heights.len() {
                    y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + gap;
                }

                let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, (heights.len().saturating_sub(1)) as f32);
                let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
                let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
                let frac = rel_smooth - lo as f32;
                let smooth_anchor_offset = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
                let anchor_y = right_rect.min.y + right_rect.height() * 0.38;

                for (local_i, idx) in (win_start..=win_end).enumerate() {
                    let dist = (idx as f32 - smooth_idx).abs();
                    let visibility = if dist <= 0.12 {
                        1.0
                    } else if dist <= 1.15 {
                        let t = ((dist - 0.12) / 1.03).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        1.0 - s * 0.62
                    } else if dist <= 2.25 {
                        let t = ((dist - 1.15) / 1.10).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        0.38 * (1.0 - s)
                    } else {
                        0.0
                    };
                    if visibility <= 0.01 {
                        continue;
                    }

                    let line = &lyrics.lines[idx];
                    let trimmed = line.text.trim();
                    let y = anchor_y + (y_offsets[local_i] - smooth_anchor_offset);
                    let h = heights[local_i];
                    let line_rect = Rect::from_min_size(pos2(right_rect.min.x, y), vec2(wrap_w, h.max(30.0)));

                    let resp = right_ui.interact(line_rect, ui.id().with(("fs_lyric_line", idx)), Sense::click());
                    let hover_boost = if resp.hovered() { 0.35 } else { 0.0 };
                    let alpha = ((visibility + hover_boost).clamp(0.0, 1.0) * 255.0) as u8;

                    if trimmed.is_empty() {
                        let dot_y = line_rect.center().y;
                        for d in 0..3 {
                            let dx = line_rect.min.x + 8.0 + d as f32 * 16.0;
                            let (rad, d_alpha) = if idx == active_idx {
                                let wave = ((time as f32 * 3.8 - d as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                                (4.2 + wave * 2.4, ((0.45 + wave * 0.55) * alpha as f32) as u8)
                            } else {
                                (3.4, (alpha as f32 * 0.65) as u8)
                            };
                            sp.circle_filled(pos2(dx, dot_y), rad, adaptive_fg(is_light_bg, d_alpha));
                        }
                    } else {
                        let raw = (1.0 - dist.min(1.0)).clamp(0.0, 1.0);
                        let focus = raw * raw * (3.0 - 2.0 * raw);
                        let family = widgets::bold();
                        let font_size = lyric_anim_size(base_lyric_sz, active_lyric_boost, focus);
                        let wrapped = wrap_lyric_for_max_size(&sp, trimmed, base_lyric_sz + active_lyric_boost, family.clone(), wrap_w);
                        let col = adaptive_fg(is_light_bg, alpha);
                        let f_id = FontId::new(font_size, family);
                        let galley = if idx == active_idx && current_pos >= line.time_sec {
                            if is_playing {
                                ui.ctx().request_repaint();
                            }
                            let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                            layout_word_synced_lyric(
                                &sp,
                                line,
                                next_t,
                                &wrapped,
                                f_id,
                                is_light_bg,
                                alpha,
                                current_pos,
                                egui::Align::LEFT,
                            )
                        } else {
                            sp.layout(wrapped, f_id, col, f32::INFINITY)
                        };
                        let g_pos = pos2(line_rect.min.x, line_rect.min.y + ((h - galley.size().y) * 0.5).max(0.0));
                        sp.galley(g_pos, galley, col);
                    }

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        audio.seek(line.time_sec);
                    }
                }
            }
        }

        FullscreenMode::Vinyl => {
            let center_x = screen_rect.center().x;
            let center_y = stage_top + stage_h * 0.44;

            let vinyl_radius = (stage_h * 0.30).clamp(130.0, 230.0);
            let vinyl_center = pos2(center_x, center_y);

            let energy = status.spectrum_bands.iter().sum::<f32>() / (status.spectrum_bands.len().max(1) as f32);
            if is_playing {
                for w_i in 0..3 {
                    let wave_phase = ((time * 0.55 + w_i as f64 * 0.33) % 1.0) as f32;
                    let wave_r = vinyl_radius + 10.0 + wave_phase * (82.0 + energy * 36.0);
                    let wave_a = ((1.0 - wave_phase).powf(1.4) * (55.0 + energy * 90.0)).clamp(0.0, 130.0) as u8;
                    painter.circle_stroke(vinyl_center, wave_r, Stroke::new(1.5_f32, widgets::with_alpha(tint, wave_a)));
                }
            }
            let ray_count = 48usize;
            for i in 0..ray_count {
                let ang = (i as f32 / ray_count as f32) * TAU + (time as f32 * 0.18);
                let band = status.spectrum_bands[i % status.spectrum_bands.len()];
                let amp = if is_playing { 6.0 + band * 44.0 } else { 3.0 };
                let p0 = vinyl_center + vec2(ang.cos(), ang.sin()) * (vinyl_radius + 6.0);
                let p1 = vinyl_center + vec2(ang.cos(), ang.sin()) * (vinyl_radius + 6.0 + amp);
                let ray_a = if is_playing { (40.0 + band * 140.0).clamp(30.0, 175.0) as u8 } else { 22 };
                painter.line_segment([p0, p1], Stroke::new(2.2_f32, widgets::with_alpha(tint, ray_a)));
            }

            painter.circle_filled(vinyl_center + vec2(0.0, 16.0), vinyl_radius, Color32::from_black_alpha(110));
            painter.circle_filled(vinyl_center, vinyl_radius, Color32::from_rgb(14, 15, 18));
            painter.circle_stroke(vinyl_center, vinyl_radius, Stroke::new(1.5_f32, Color32::from_white_alpha(30)));

            for r in [170.0, 160.0, 150.0, 140.0, 130.0, 120.0, 110.0, 100.0, 90.0, 80.0] {
                painter.circle_stroke(vinyl_center, r, Stroke::new(0.6_f32, Color32::from_white_alpha(12)));
            }

            let spin_ang = if is_playing { (time * 0.75) as f32 % TAU } else { 0.0 };
            for off in [0.0, 1.5, 3.14, 4.6] {
                let a = spin_ang + off;
                let arc_pts = (0..16).map(|i| {
                    let ang = a + (i as f32 / 16.0) * 0.4;
                    vinyl_center + vec2(ang.cos(), ang.sin()) * (135.0 + (i as f32 % 4.0) * 8.0)
                }).collect();
                painter.add(egui::Shape::line(arc_pts, Stroke::new(1.0_f32, Color32::from_white_alpha(25))));
            }

            let label_radius = 64.0_f32;
            let label_rect = Rect::from_center_size(vinyl_center, vec2(label_radius * 2.0, label_radius * 2.0));
            widgets::artwork(ui, label_rect, cover_texture, label_radius, palette.accent);
            painter.circle_stroke(vinyl_center, label_radius, Stroke::new(1.5_f32, Color32::from_white_alpha(45)));

            painter.circle_filled(vinyl_center, 8.0, palette.bg_base);
            painter.circle_stroke(vinyl_center, 8.0, Stroke::new(1.0_f32, Color32::from_white_alpha(50)));

            if let Some(track) = track_opt {
                let ty = vinyl_center.y + vinyl_radius + 28.0;
                painter.text(pos2(center_x, ty), Align2::CENTER_CENTER, &track.title, FontId::new(32.0, widgets::bold()), fg_primary);
                let sub = match &track.album {
                    Some(a) if !a.is_empty() => format!("{}  ·  {}", track.artist, a),
                    _ => track.artist.clone(),
                };
                painter.text(pos2(center_x, ty + 28.0), Align2::CENTER_CENTER, sub, FontId::new(15.0, widgets::semibold()), fg_secondary);

                let spec_w = 340.0;
                let spec_rect = Rect::from_center_size(pos2(center_x, ty + 60.0), vec2(spec_w, 20.0));
                let mut spec_ui = ui.new_child(egui::UiBuilder::new().max_rect(spec_rect));
                render_mini_visualizer(&mut spec_ui, &status.spectrum_bands, palette, vec2(spec_w, 20.0));
            }
        }
    }

    if *mode != FullscreenMode::Vinyl {
        return;
    }

    let dock_w = (screen_rect.width() - 80.0).clamp(480.0, 760.0);
    let dock_h = 92.0;
    let dock_rect = Rect::from_center_size(
        pos2(screen_rect.center().x, screen_rect.max.y - 60.0),
        vec2(dock_w, dock_h),
    );

    let seek_y = dock_rect.min.y + 14.0;
    let seek_w = dock_w - 150.0;
    let seek_rect = Rect::from_center_size(pos2(dock_rect.center().x, seek_y), vec2(seek_w, 18.0));

    painter.text(pos2(seek_rect.min.x - 12.0, seek_y), Align2::RIGHT_CENTER, format_time(pos), FontId::proportional(11.5), fg_dim);
    painter.text(pos2(seek_rect.max.x + 12.0, seek_y), Align2::LEFT_CENTER, format_time(dur), FontId::proportional(11.5), fg_dim);

    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, fg_primary, track_rail, is_playing) {
        audio.seek(f as f64 * dur);
    }

    let ctrl_y = dock_rect.min.y + 56.0;
    let cx = dock_rect.center().x;

    if toggle_icon_at(ui, pos2(cx - 96.0, ctrl_y), 32.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, is_light_bg, "fs_dock_shuffle").clicked() {
        audio.toggle_shuffle();
    }
    if icon_at(ui, pos2(cx - 50.0, ctrl_y), 34.0, Icon::Prev, fg_primary, fg_primary, is_light_bg, "fs_dock_prev").clicked() {
        *on_prev_next = Some(false);
    }

    let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(44.0, 44.0));
    let play_resp = ui.interact(play_r, ui.id().with("fs_dock_play"), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("hov"), play_resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(play_resp.id.with("prs"), play_resp.is_pointer_button_down_on(), 0.08);
    let r = 22.0 * (1.0 + 0.07 * hov_t - 0.14 * press_t);
    painter.circle_filled(play_r.center(), r, fg_primary);
    widgets::click_ripple(ui, play_resp.id, play_r.center(), 22.0, fg_primary, play_resp.clicked());
    let p_icon = if is_playing { Icon::Pause } else { Icon::Play };
    let p_off = if is_playing { 0.0 } else { 1.5 };
    let isz = 17.0 * (1.0 + 0.06 * hov_t - 0.14 * press_t);
    widgets::paint_icon(&painter, Rect::from_center_size(play_r.center() + vec2(p_off, 0.0), vec2(isz, isz)), p_icon, play_icon_col);
    if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        audio.toggle_play();
    }

    if icon_at(ui, pos2(cx + 50.0, ctrl_y), 34.0, Icon::Next, fg_primary, fg_primary, is_light_bg, "fs_dock_next").clicked() {
        *on_prev_next = Some(true);
    }
    if toggle_icon_at(ui, pos2(cx + 96.0, ctrl_y), 32.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, is_light_bg, "fs_dock_repeat").clicked() {
        audio.toggle_repeat();
    }

    if dock_rect.width() >= 500.0 {
        let vol_w = 90.0;
        let vol_x = dock_rect.max.x - 28.0;
        let vol_rect = Rect::from_min_max(pos2(vol_x - vol_w, ctrl_y - 8.0), pos2(vol_x, ctrl_y + 8.0));
        let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
        let vol = if status.is_muted { 0.0 } else { status.volume };
        if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, fg_secondary, track_rail) {
            audio.set_volume(v);
        }

        let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
        if icon_at(ui, pos2(vol_x - vol_w - 20.0, ctrl_y), 30.0, vol_icon, fg_dim, fg_primary, is_light_bg, "fs_dock_mute").clicked() {
            audio.toggle_mute();
        }
    }
}

fn icon_at(
    ui: &Ui,
    center: Pos2,
    size: f32,
    icon: Icon,
    color: Color32,
    hover: Color32,
    is_light_bg: bool,
    id: &str,
) -> egui::Response {
    let rect = Rect::from_center_size(center, vec2(size, size));
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("prs"), resp.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.08 * hov_t - 0.16 * press_t;
    if hov_t > 0.01 {
        ui.painter().circle_filled(center, size * 0.5 * scale, adaptive_fg(is_light_bg, (22.0 * hov_t) as u8));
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

#[allow(clippy::too_many_arguments)]
fn toggle_icon_at(
    ui: &Ui,
    center: Pos2,
    size: f32,
    icon: Icon,
    active: bool,
    fg_primary: Color32,
    fg_dim: Color32,
    is_light_bg: bool,
    id: &str,
) -> egui::Response {
    if active {
        ui.painter().circle_filled(center, size * 0.44, adaptive_fg(is_light_bg, 34));
    }
    let col = if active { fg_primary } else { fg_dim };
    let resp = icon_at(ui, center, size, icon, col, fg_primary, is_light_bg, id);
    if active {
        let bar = Rect::from_center_size(pos2(center.x, center.y + size * 0.44), vec2(14.0, 2.5));
        ui.painter().rect_filled(bar, 1.25, fg_primary);
    }
    resp
}

fn format_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{}:{:02}", mins, rem)
}

#[allow(clippy::too_many_arguments)]
fn render_mobile_fullscreen(
    ui: &mut Ui,
    screen_rect: Rect,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    cover_texture: Option<&egui::TextureHandle>,
    lyrics: &uphold_core::models::LyricsData,
    mode: &mut FullscreenMode,
    is_fullscreen: &mut bool,
    on_prev_next: &mut Option<bool>,
    on_toggle_like: &mut Option<String>,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    current_pos: f64,
    _time: f64,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    tint: Color32,
) {
    let painter = ui.painter().clone();
    let pad_x = 26.0;
    let content_w = (screen_rect.width() - pad_x * 2.0).max(220.0);

    let top_safe = if cfg!(target_os = "android") { 48.0 } else { 32.0 };
    let close_c = pos2(screen_rect.max.x - 28.0, screen_rect.min.y + top_safe);
    let close_resp = ui.interact(Rect::from_center_size(close_c, vec2(36.0, 36.0)), ui.id().with("mob_fs_close"), Sense::click());
    let c_fb = widgets::button_feedback(ui, &close_resp, close_c, 22.0, fg_primary);
    painter.circle_filled(close_c, 15.0 * c_fb, Color32::from_white_alpha(if close_resp.hovered() { 38 } else { 20 }));
    widgets::paint_icon(&painter, Rect::from_center_size(close_c, vec2(11.0, 11.0) * c_fb), Icon::Close, fg_primary);
    if close_resp.clicked() {
        *is_fullscreen = false;
    }

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);
    let rem = (dur - pos).max(0.0);

    let bottom_safe = if cfg!(target_os = "android") { 48.0 } else { 18.0 };
    let dock_h = 208.0;
    let dock_top = screen_rect.max.y - dock_h - bottom_safe;
    let stage_top = screen_rect.min.y + top_safe + 18.0;

    if *mode == FullscreenMode::Lyrics && !lyrics.lines.is_empty() {
        let hdr_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, stage_top), vec2(content_w, 60.0));
        let mini_art = Rect::from_min_size(hdr_rect.min, vec2(56.0, 56.0));
        painter.rect_filled(mini_art.translate(vec2(0.0, 3.0)), 10.0, Color32::from_black_alpha(70));
        widgets::cover_equalizer_halo(
            &painter,
            mini_art,
            10.0,
            tint,
            &status.spectrum_bands,
            is_playing,
            _time,
        );
        widgets::artwork(ui, mini_art, cover_texture, 10.0, palette.bg_card);

        if let Some(track) = track_opt {
            let tx = mini_art.max.x + 14.0;
            let heart_c = pos2(hdr_rect.max.x - 16.0, hdr_rect.center().y - 2.0);
            let tx_w = (heart_c.x - 24.0 - tx).max(100.0);
            widgets::text_fit(&painter, pos2(tx, hdr_rect.min.y + 10.0), tx_w, &track.title, FontId::new(17.0, widgets::bold()), fg_primary);
            widgets::text_fit(&painter, pos2(tx, hdr_rect.min.y + 32.0), tx_w, &track.artist, FontId::proportional(14.0), fg_secondary);

            let heart_resp = ui.interact(Rect::from_center_size(heart_c, vec2(36.0, 36.0)), ui.id().with("mob_fs_heart"), Sense::click());
            let h_fb = widgets::button_feedback(ui, &heart_resp, heart_c, 22.0, fg_primary);
            let h_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let h_col = if track.liked { fg_primary } else { fg_dim };
            widgets::paint_icon(&painter, Rect::from_center_size(heart_c, vec2(18.0, 18.0) * h_fb), h_icon, h_col);
            if heart_resp.clicked() {
                *on_toggle_like = Some(track.id.clone());
            }
        }

        let lyrics_top = hdr_rect.max.y + 18.0;
        let lyrics_h = (dock_top - lyrics_top - 12.0).max(160.0);
        let lyrics_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, lyrics_top), vec2(content_w, lyrics_h));
        let lyrics_ui = ui.new_child(egui::UiBuilder::new().max_rect(lyrics_rect));

        if lyrics.lines.is_empty() {
            painter.text(
                lyrics_rect.center(),
                Align2::CENTER_CENTER,
                "No synced lyrics available",
                FontId::new(16.0, widgets::semibold()),
                fg_dim,
            );
        } else {
            let base_sz = (content_w * 0.066).clamp(21.0, 26.0);
            let active_boost = 5.0;
            let gap = 22.0;

            let switch_pos = current_pos + if is_playing { 0.18 } else { 0.0 };
            let mut active_idx = 0;
            for (idx, line) in lyrics.lines.iter().enumerate() {
                if switch_pos >= line.time_sec {
                    active_idx = idx;
                } else {
                    break;
                }
            }

            let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
            let spring_id = ui.id().with("mob_fs_smooth_lyric");
            let target_idx = active_idx as f32;
            let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
            let diff = target_idx - prev_smooth;
            let smooth_idx = if diff.abs() > 8.0 {
                prev_smooth + diff * (1.0 - (-22.0 * dt).exp())
            } else {
                prev_smooth + diff * (1.0 - (-14.5 * dt).exp())
            };
            ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));
            if (target_idx - smooth_idx).abs() > 0.002 {
                ui.ctx().request_repaint();
            }

            let _arrival = (1.0 - (smooth_idx - target_idx).abs() * 2.4).clamp(0.0, 1.0);
            let last_idx = lyrics.lines.len().saturating_sub(1);
            let center_i = (smooth_idx.round() as usize).min(last_idx);
            let win_start = center_i.saturating_sub(2);
            let win_end = (center_i + 4).min(last_idx);
            let sp = lyrics_ui.painter().with_clip_rect(lyrics_rect);
            let wrap_w = (content_w - 8.0).max(180.0);

            let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
            for idx in win_start..=win_end {
                let trimmed = lyrics.lines[idx].text.trim();
                let family = widgets::bold();
                let h = if trimmed.is_empty() {
                    36.0
                } else {
                    let max_sz = base_sz + active_boost;
                    let wrapped = wrap_lyric_for_max_size(&sp, trimmed, max_sz, family.clone(), wrap_w);
                    sp.layout(wrapped, FontId::new(max_sz, family), fg_primary, f32::INFINITY).size().y
                };
                heights.push(h);
            }

            let mut y_offsets = vec![0.0_f32; heights.len()];
            for i in 1..heights.len() {
                y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + gap;
            }
            let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, (heights.len().saturating_sub(1)) as f32);
            let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
            let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
            let frac = rel_smooth - lo as f32;
            let smooth_anchor_offset = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
            let anchor_y = lyrics_rect.min.y + lyrics_rect.height() * 0.34;

            for (local_i, idx) in (win_start..=win_end).enumerate() {
                let dist = (idx as f32 - smooth_idx).abs();
                let visibility = if dist <= 0.12 {
                    1.0
                } else if dist <= 1.4 {
                    let t = ((dist - 0.12) / 1.28).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    1.0 - s * 0.52
                } else if dist <= 3.1 {
                    let t = ((dist - 1.4) / 1.7).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    0.48 * (1.0 - s)
                } else {
                    0.0
                };
                if visibility <= 0.01 {
                    continue;
                }

                let line = &lyrics.lines[idx];
                let trimmed = line.text.trim();
                let y = anchor_y + (y_offsets[local_i] - smooth_anchor_offset);
                let h = heights[local_i];
                let line_rect = Rect::from_min_size(pos2(lyrics_rect.min.x, y), vec2(wrap_w, h.max(30.0)));
                let resp = lyrics_ui.interact(line_rect, ui.id().with(("mob_fs_line", idx)), Sense::click());
                let alpha = (visibility.clamp(0.0, 1.0) * 255.0) as u8;

                if trimmed.is_empty() {
                    let dot_y = line_rect.center().y;
                    for d in 0..3 {
                        let dx = line_rect.min.x + 8.0 + d as f32 * 16.0;
                        let (rad, d_alpha) = if idx == active_idx && is_playing {
                            let wave = ((_time as f32 * 3.8 - d as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                            (4.4 + wave * 2.4, ((0.45 + wave * 0.55) * alpha as f32) as u8)
                        } else {
                            (3.8, alpha)
                        };
                        sp.circle_filled(pos2(dx, dot_y), rad, Color32::from_white_alpha(d_alpha));
                    }
                } else {
                    let raw = (1.0 - (dist / 0.72).min(1.0)).clamp(0.0, 1.0);
                    let focus = raw * raw * (3.0 - 2.0 * raw);
                    let family = widgets::bold();
                    let font_size = lyric_anim_size(base_sz, active_boost, focus);
                    let wrapped = wrap_lyric_for_max_size(&sp, trimmed, base_sz + active_boost, family.clone(), wrap_w);
                    let col = Color32::from_white_alpha(alpha);
                    let f_id = FontId::new(font_size, family);
                    let galley = if idx == active_idx && current_pos >= line.time_sec {
                        if is_playing {
                            ui.ctx().request_repaint();
                        }
                        let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                        layout_word_synced_lyric(
                            &sp,
                            line,
                            next_t,
                            &wrapped,
                            f_id,
                            false,
                            alpha,
                            current_pos,
                            egui::Align::LEFT,
                        )
                    } else {
                        sp.layout(wrapped, f_id, col, f32::INFINITY)
                    };
                    let g_pos = pos2(line_rect.min.x, line_rect.min.y + ((h - galley.size().y) * 0.5).max(0.0));
                    sp.galley(g_pos, galley, col);
                }

                if resp.clicked() {
                    audio.seek(line.time_sec);
                }
            }
        }
    } else {
        let avail_h = (dock_top - stage_top - 96.0).max(160.0);
        let art_sz = content_w.min(avail_h).clamp(180.0, 310.0);
        let art_rect = Rect::from_center_size(
            pos2(screen_rect.center().x, stage_top + avail_h * 0.5),
            vec2(art_sz, art_sz),
        );
        for (exp, alpha) in [(18.0_f32, 16u8), (10.0, 26), (4.0, 36)] {
            painter.rect_filled(art_rect.expand(exp), 18.0 + exp * 0.4, Color32::from_black_alpha(alpha));
        }
        widgets::cover_equalizer_halo(
            &painter,
            art_rect,
            16.0,
            tint,
            &status.spectrum_bands,
            is_playing,
            _time,
        );
        widgets::artwork(ui, art_rect, cover_texture, 16.0, palette.bg_card);

        if let Some(track) = track_opt {
            let info_y = dock_top - 72.0;
            let heart_c = pos2(screen_rect.max.x - pad_x - 14.0, info_y + 18.0);
            let tx_w = (heart_c.x - 24.0 - (screen_rect.min.x + pad_x)).max(120.0);
            widgets::text_fit(&painter, pos2(screen_rect.min.x + pad_x, info_y), tx_w, &track.title, FontId::new(21.0, widgets::bold()), fg_primary);
            let sub = match &track.album {
                Some(a) if !a.is_empty() => format!("{}  ·  {}", track.artist, a),
                _ => track.artist.clone(),
            };
            widgets::text_fit(&painter, pos2(screen_rect.min.x + pad_x, info_y + 28.0), tx_w, &sub, FontId::proportional(15.0), fg_secondary);

            let heart_resp = ui.interact(Rect::from_center_size(heart_c, vec2(36.0, 36.0)), ui.id().with("mob_np_heart"), Sense::click());
            let h_fb = widgets::button_feedback(ui, &heart_resp, heart_c, 22.0, fg_primary);
            let h_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let h_col = if track.liked { fg_primary } else { fg_dim };
            widgets::paint_icon(&painter, Rect::from_center_size(heart_c, vec2(20.0, 20.0) * h_fb), h_icon, h_col);
            if heart_resp.clicked() {
                *on_toggle_like = Some(track.id.clone());
            }
        }
    }

    let seek_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, dock_top), vec2(content_w, 28.0));
    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::seek_bar(&mut seek_ui, content_w, (pos / dur) as f32, Color32::from_white_alpha(230), track_rail) {
        audio.seek(f as f64 * dur);
    }

    let time_y = seek_rect.max.y + 2.0;
    painter.text(pos2(seek_rect.min.x, time_y), Align2::LEFT_TOP, format_time(pos), FontId::proportional(11.5), fg_dim);
    painter.text(pos2(seek_rect.max.x, time_y), Align2::RIGHT_TOP, format!("-{}", format_time(rem)), FontId::proportional(11.5), fg_dim);

    let ctrl_y = time_y + 48.0;
    let cx = screen_rect.center().x;
    if icon_at(ui, pos2(cx - 94.0, ctrl_y), 54.0, Icon::Prev, fg_primary, fg_primary, false, "mob_dock_prev").clicked() {
        *on_prev_next = Some(false);
    }
    let p_icon = if is_playing { Icon::Pause } else { Icon::Play };
    if icon_at(ui, pos2(cx, ctrl_y), 68.0, p_icon, fg_primary, fg_primary, false, "mob_dock_play").clicked() {
        audio.toggle_play();
    }
    if icon_at(ui, pos2(cx + 94.0, ctrl_y), 54.0, Icon::Next, fg_primary, fg_primary, false, "mob_dock_next").clicked() {
        *on_prev_next = Some(true);
    }

    let vol_y = ctrl_y + 50.0;
    let vol_w = (content_w - 64.0).max(140.0);
    let vol_rect = Rect::from_center_size(pos2(cx, vol_y), vec2(vol_w, 22.0));
    let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
    let vol = if status.is_muted { 0.0 } else { status.volume };
    if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, Color32::from_white_alpha(220), track_rail) {
        audio.set_volume(v);
    }
    let mute_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
    if icon_at(ui, pos2(vol_rect.min.x - 20.0, vol_y), 32.0, mute_icon, fg_dim, fg_primary, false, "mob_dock_mute").clicked() {
        audio.toggle_mute();
    }
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(vol_rect.max.x + 20.0, vol_y), vec2(15.0, 15.0)), Icon::Volume, fg_dim);

    let util_y = vol_y + 44.0;
    let lyr_c = pos2(cx - 104.0, util_y);
    let has_lyrics = !lyrics.lines.is_empty();
    let lyr_active = *mode == FullscreenMode::Lyrics && has_lyrics;
    let lyr_resp = ui.interact(Rect::from_center_size(lyr_c, vec2(48.0, 48.0)), ui.id().with("mob_dock_lyrics"), Sense::click());
    let lyr_scale = if has_lyrics {
        1.0 - 0.14 * ui.ctx().animate_bool_with_time(lyr_resp.id.with("prs"), lyr_resp.is_pointer_button_down_on(), 0.08)
    } else {
        1.0
    };
    if lyr_active {
        painter.circle_filled(lyr_c, 20.0 * lyr_scale, Color32::from_white_alpha(215));
    }
    if has_lyrics {
        widgets::click_ripple(ui, lyr_resp.id, lyr_c, 22.0, fg_primary, lyr_resp.clicked());
    }
    widgets::paint_icon(
        &painter,
        Rect::from_center_size(lyr_c, vec2(19.0 * lyr_scale, 19.0 * lyr_scale)),
        Icon::Lyrics,
        if lyr_active {
            Color32::from_rgb(18, 18, 22)
        } else if has_lyrics {
            fg_secondary
        } else {
            widgets::with_alpha(fg_dim, 90)
        },
    );
    if has_lyrics && lyr_resp.clicked() {
        *mode = if lyr_active { FullscreenMode::Vinyl } else { FullscreenMode::Lyrics };
    }

    if toggle_icon_at(ui, pos2(cx, util_y), 48.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, false, "mob_dock_shuffle").clicked() {
        audio.toggle_shuffle();
    }
    if toggle_icon_at(ui, pos2(cx + 104.0, util_y), 48.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, false, "mob_dock_repeat").clicked() {
        audio.toggle_repeat();
    }
}
