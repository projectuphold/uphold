use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use std::f32::consts::TAU;
use uphold_audio::{AudioEngine, PlaybackState};
use uphold_core::models::{
    CustomEqStyle, CustomPlayerBg, CustomPlayerLayout, CustomPlayerStyle, LyricsData,
    PlayerAppearance, Track,
};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::sheets;
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::theme::ThemePalette;
use crate::views::fullscreen::{
    layout_word_synced_lyric, paint_blurred_lyric_text_collected, wrap_lyric_for_max_size,
    FullscreenMode, ResolvedPlayerStyle,
};
use crate::widgets;

#[derive(Default)]
pub struct NowPlayingResult {
    pub toggle_like: Option<String>,
    pub prev_next: Option<bool>,
    pub open_artist: Option<String>,
    pub open_lyric_picker: bool,
    pub import_lyrics: bool,
    pub open_audio_picker: bool,
    pub open_queue: bool,
    pub open_audio_fx: bool,
    pub open_more_track: Option<Track>,
    pub toggle_remaining_time: bool,
    pub save_appearance: bool,
}

fn mobile_lyric_blur(dist: usize, strength: f32) -> f32 {
    if dist == 0 || strength <= 0.01 {
        return 0.0;
    }
    let s = strength.clamp(0.1, 1.3);
    match dist {
        1 => 1.75 * s,
        2 => 3.5 * s,
        _ => (5.2 * s).min(5.6),
    }
}

fn mobile_movable_circle_btn(
    ui: &mut Ui,
    screen: Rect,
    safe_t: f32,
    safe_b: f32,
    key: &str,
    default_center: egui::Pos2,
    icon: MobIcon,
    fg_primary: Color32,
    t: &MobileTheme,
) -> bool {
    let min_x = screen.min.x + PAD_X + 19.0;
    let max_x = (screen.max.x - PAD_X - 19.0).max(min_x + 1.0);
    let min_y = screen.min.y + safe_t + 22.0;
    let max_y = (screen.max.y - safe_b - 22.0).max(min_y + 1.0);

    let pos_id = Id::new(("mob3_btn_pos_v2", key));
    let moved_id = Id::new(("mob3_btn_drag_px", key));
    let def_nx = ((default_center.x - screen.min.x) / screen.width().max(1.0)).clamp(0.04, 0.96);
    let def_ny = ((default_center.y - screen.min.y) / screen.height().max(1.0)).clamp(0.04, 0.96);
    let mut norm: [f32; 2] = ui
        .ctx()
        .data_mut(|d| d.get_persisted(pos_id).unwrap_or([def_nx, def_ny]));
    let mut drag_px: f32 = ui.ctx().data_mut(|d| d.get_temp(moved_id).unwrap_or(0.0));

    let center = pos2(
        (screen.min.x + norm[0] * screen.width()).clamp(min_x, max_x),
        (screen.min.y + norm[1] * screen.height()).clamp(min_y, max_y),
    );
    let r = Rect::from_center_size(center, vec2(40.0, 40.0));
    let resp = ui.interact(r, Id::new(("mob3_btn_hit", key)), Sense::click_and_drag());

    if resp.dragged() {
        let delta = resp.drag_delta();
        drag_px += delta.length();
        let nx = ((center.x + delta.x - screen.min.x) / screen.width().max(1.0))
            .clamp((min_x - screen.min.x) / screen.width().max(1.0), (max_x - screen.min.x) / screen.width().max(1.0));
        let ny = ((center.y + delta.y - screen.min.y) / screen.height().max(1.0))
            .clamp((min_y - screen.min.y) / screen.height().max(1.0), (max_y - screen.min.y) / screen.height().max(1.0));
        norm = [nx, ny];
        ui.ctx().data_mut(|d| {
            d.insert_persisted(pos_id, norm);
            d.insert_temp(moved_id, drag_px);
        });
        ui.ctx().request_repaint();
    } else if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.insert_temp(moved_id, 0.0_f32));
    }

    let p = ui.painter();
    let vis_center = pos2(
        (screen.min.x + norm[0] * screen.width()).clamp(min_x, max_x),
        (screen.min.y + norm[1] * screen.height()).clamp(min_y, max_y),
    );
    if t.is_liquid {
        let vr = Rect::from_center_size(vis_center, vec2(38.0, 38.0));
        crate::liquid_glass::paint_liquid_group(
            p,
            vr,
            &[crate::liquid_glass::GlassPrim::circle(vis_center, 19.0)],
            0.0,
            resp.hovered() || resp.is_pointer_button_down_on(),
            if resp.is_pointer_button_down_on() { 0.4 } else { 0.0 },
        );
    } else {
        p.circle_filled(vis_center, 18.5, Color32::from_white_alpha(if resp.hovered() { 34 } else { 22 }));
        p.circle_stroke(vis_center, 18.5, Stroke::new(1.0_f32, Color32::from_white_alpha(40)));
    }
    icons::draw(p, vis_center, 17.0, icon, fg_primary);
    resp.clicked() && drag_px < 7.0
}

fn paint_mobile_bar_surface(
    p: &egui::Painter,
    rect: Rect,
    bar_style: uphold_core::models::CustomBarStyle,
    t: &MobileTheme,
) {
    match bar_style {
        uphold_core::models::CustomBarStyle::FloatingPill => {
            if t.is_liquid {
                let mat = crate::liquid_glass::LiquidGlassMaterial::dock();
                crate::liquid_glass::paint_liquid_glass(
                    p,
                    rect,
                    &[crate::liquid_glass::GlassPrim::rounded(rect, 28.0)],
                    0.0,
                    &mat,
                    false,
                    0.0,
                );
            } else {
                let frost = if t.is_light {
                    Color32::from_rgba_unmultiplied(245, 247, 252, 206)
                } else {
                    Color32::from_rgba_unmultiplied(12, 16, 28, 174)
                };
                p.rect_filled(rect, 28.0, frost);
                p.rect_stroke(rect, 28.0, Stroke::new(1.0_f32, Color32::from_white_alpha(44)));
            }
        }
        uphold_core::models::CustomBarStyle::Docked => {
            if t.is_liquid {
                let mat = crate::liquid_glass::LiquidGlassMaterial::dock();
                crate::liquid_glass::paint_liquid_glass(
                    p,
                    rect,
                    &[crate::liquid_glass::GlassPrim::rounded(rect, 0.0)],
                    0.0,
                    &mat,
                    false,
                    0.0,
                );
            } else {
                p.rect_filled(
                    rect,
                    0.0,
                    if t.is_light {
                        Color32::from_rgba_unmultiplied(245, 246, 250, 232)
                    } else {
                        Color32::from_rgba_unmultiplied(10, 12, 18, 212)
                    },
                );
                p.line_segment(
                    [pos2(rect.min.x, rect.min.y), pos2(rect.max.x, rect.min.y)],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
                );
            }
        }
        uphold_core::models::CustomBarStyle::Minimal => {
            p.line_segment(
                [pos2(rect.min.x + 16.0, rect.min.y), pos2(rect.max.x - 16.0, rect.min.y)],
                Stroke::new(1.0_f32, Color32::from_white_alpha(34)),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_now_playing(
    ui: &mut Ui,
    palette: &ThemePalette,
    t: &MobileTheme,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    covers: &CoverManager,
    is_fullscreen: &mut bool,
    mode: &mut FullscreenMode,
    appearance: &mut PlayerAppearance,
    custom_style: &CustomPlayerStyle,
    lyric_distance_blur: bool,
    show_remaining_time: bool,
    show_visualizer: bool,
    audio_fx_active: bool,
    lyric_offset_sec: &mut f64,
) -> NowPlayingResult {
    let mut out = NowPlayingResult::default();
    let status = audio.status();
    let screen = ui.max_rect();
    let p_owned = ui.painter().clone();
    let p = &p_owned;
    let resolved = ResolvedPlayerStyle::resolve(*appearance, custom_style, lyric_distance_blur);

    let art_col = status
        .current_track
        .as_ref()
        .map(|tr| covers.color_for_track(tr))
        .unwrap_or(t.accent);
    let art_tex = status.current_track.as_ref().and_then(|tr| covers.get_hd_for_track(tr));

    let (top_bg, bot_bg, fg_primary, fg_secondary, fg_muted) = if t.is_light && resolved.background != CustomPlayerBg::CoverWash && resolved.background != CustomPlayerBg::DeepSolid {
        (
            widgets::mix(t.canvas, art_col, 0.22),
            widgets::mix(t.canvas, art_col, 0.04),
            t.text_primary,
            t.text_secondary,
            t.text_muted,
        )
    } else {
        let top = match resolved.background {
            CustomPlayerBg::DeepSolid => widgets::mix(Color32::from_rgb(8, 8, 12), art_col, 0.08),
            CustomPlayerBg::AccentGradient => widgets::mix(Color32::from_rgb(10, 12, 18), art_col, 0.44),
            _ => widgets::mix(Color32::from_rgb(12, 12, 16), art_col, 0.34),
        };
        (
            top,
            Color32::from_rgb(7, 7, 10),
            Color32::WHITE,
            Color32::from_white_alpha(178),
            Color32::from_white_alpha(118),
        )
    };

    if !crate::views::fullscreen::paint_blurred_video_snippet_bg(p, screen) {
        tokens::paint_vertical_gradient(p, screen, top_bg, bot_bg);
        if resolved.background == CustomPlayerBg::CoverWash {
            if let Some(tex) = art_tex {
                let sz = tex.size_vec2();
                let aspect_img = (sz.x / sz.y.max(1.0)).max(0.01);
                let aspect_scr = (screen.width() / screen.height().max(1.0)).max(0.01);
                let uv = if aspect_img > aspect_scr {
                    let frac = (aspect_scr / aspect_img).clamp(0.1, 1.0);
                    let m = (1.0 - frac) * 0.5;
                    Rect::from_min_max(pos2(m, 0.0), pos2(1.0 - m, 1.0))
                } else {
                    let frac = (aspect_img / aspect_scr).clamp(0.1, 1.0);
                    let m = (1.0 - frac) * 0.5;
                    Rect::from_min_max(pos2(0.0, m), pos2(1.0, 1.0 - m))
                };
                p.image(tex.id(), screen, uv, Color32::from_white_alpha(72));
                p.rect_filled(screen, 0.0, Color32::from_black_alpha(145));
            }
        }
    }

    let safe_t = tokens::top_safe_inset();
    let safe_b = tokens::bottom_safe_inset();
    let inner_w = (screen.width() - PAD_X * 2.0).max(240.0);

    let vol_open_id = Id::new("mob3_np_vol");
    let opts_open_id = Id::new("mob3_np_opts");
    let mut vol_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(vol_open_id).unwrap_or(false));
    let mut opts_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(opts_open_id).unwrap_or(false));

    let is_playing = status.state == PlaybackState::Playing;
    let time = ui.input(|i| i.time);
    let cur_track_id = status.current_track.as_ref().map(|tr| tr.id.clone()).unwrap_or_default();

    if *appearance == PlayerAppearance::Custom {
        let mut arc_clear_y = safe_t + 16.0;
        if custom_style.show_cover {
            if custom_style.cover_shape == uphold_core::models::CustomCoverShape::CornerArc {
                let left_drop = (screen.height().min(screen.width() * 1.65) * 0.38 * resolved.cover_scale).clamp(160.0, screen.height() * 0.78);
                let rise = (screen.height() * 0.14).clamp(64.0, (left_drop * 0.36).max(68.0));
                let max_bar = (screen.width() * 0.088).clamp(24.0, 38.0);
                arc_clear_y = screen.min.y + left_drop + max_bar + 8.0;
                crate::views::fullscreen::paint_sweeping_arc_cover_and_eq(
                    p,
                    screen,
                    left_drop,
                    rise,
                    art_tex,
                    art_col,
                    t.surface_1,
                    &status.spectrum_bands,
                    is_playing,
                    time,
                    28,
                    max_bar,
                    custom_style.show_eq && resolved.equalizer != CustomEqStyle::None,
                );
            } else {
                let base_unit = screen.width().min(screen.height() * 0.72);
                let csz = (base_unit * 0.52 * resolved.cover_scale).clamp(72.0, base_unit * 1.05);
                let cx = screen.min.x + screen.width() * custom_style.cover_pos[0].clamp(0.06, 0.94);
                let cy = screen.min.y + screen.height() * custom_style.cover_pos[1].clamp(0.08, 0.86);
                let cr = Rect::from_center_size(pos2(cx, cy), vec2(csz, csz));
                let rnd = resolved.cover_rounding(csz);
                if custom_style.show_eq && resolved.equalizer == CustomEqStyle::Halo {
                    widgets::cover_equalizer_halo(p, cr, rnd, art_col, &status.spectrum_bands, is_playing, time);
                } else if custom_style.show_eq && resolved.equalizer == CustomEqStyle::Radial {
                    let vr = csz * 0.5;
                    for i in 0..28usize {
                        let ang = (i as f32 / 28.0) * TAU + (time as f32 * 0.22);
                        let b = status.spectrum_bands.get(i % status.spectrum_bands.len().max(1)).copied().unwrap_or(0.0);
                        let amp = if is_playing { 4.0 + b * 22.0 } else { 3.0 };
                        let p0 = cr.center() + vec2(ang.cos(), ang.sin()) * (vr + 4.0);
                        let p1 = cr.center() + vec2(ang.cos(), ang.sin()) * (vr + 4.0 + amp);
                        p.line_segment([p0, p1], Stroke::new(2.0_f32, widgets::with_alpha(art_col, (75.0 + b * 150.0) as u8)));
                    }
                }
                tokens::paint_artwork(ui, cr, art_tex, rnd, MobIcon::Disc, t);
            }
        }

        let pill_h = 128.0;
        let bar_cy = (screen.min.y + screen.height() * custom_style.bar_y.clamp(0.14, 0.90))
            .clamp(safe_t + 72.0, screen.max.y - safe_b - pill_h * 0.5 - 10.0);
        let pill_w = match custom_style.bar_style {
            uphold_core::models::CustomBarStyle::Docked => screen.width(),
            _ => inner_w,
        };
        let pill_r = Rect::from_center_size(pos2(screen.center().x, bar_cy), vec2(pill_w, pill_h));

        if custom_style.show_title {
            if let Some(ref tr) = status.current_track {
                let tsc = custom_style.title_scale.clamp(0.60, 2.00);
                let tx = screen.min.x + screen.width() * custom_style.title_pos[0].clamp(0.08, 0.92);
                let ty = screen.min.y + screen.height() * custom_style.title_pos[1].clamp(0.08, 0.88);
                let tw = (screen.width() - PAD_X * 2.0).max(160.0);
                let title_vis = uphold_core::text_shape::shape_for_display(&tr.title);
                let artist_vis = uphold_core::text_shape::shape_for_display(&tr.artist);
                let (align, x_anchor) = if custom_style.center_title {
                    (Align2::CENTER_CENTER, tx)
                } else {
                    (Align2::LEFT_CENTER, (tx - tw * 0.5).max(screen.min.x + PAD_X))
                };
                p.text(
                    pos2(x_anchor, ty - 9.0 * tsc),
                    align,
                    title_vis.as_ref(),
                    FontId::new(19.0 * tsc, widgets::bold()),
                    fg_primary,
                );
                p.text(
                    pos2(x_anchor, ty + 12.0 * tsc),
                    align,
                    artist_vis.as_ref(),
                    FontId::new(13.5 * tsc, widgets::semibold()),
                    fg_secondary,
                );
            }
        }

        if custom_style.show_lyrics {
            let is_portrait_arc = screen.height() > screen.width()
                && custom_style.show_cover
                && custom_style.cover_shape == uphold_core::models::CustomCoverShape::CornerArc;
            let lw = if is_portrait_arc {
                inner_w
            } else {
                (screen.width() * custom_style.lyrics_width.clamp(0.35, 0.96)).min(inner_w).max(160.0)
            };
            let mut bounds = screen.shrink2(vec2(12.0, safe_t + 16.0));
            bounds.min.y = bounds.min.y.max(arc_clear_y + 4.0).min(pill_r.min.y - 110.0);
            bounds.max.y = bounds.max.y.min(pill_r.min.y - 8.0);
            let lyr_r = if is_portrait_arc {
                bounds
            } else {
                let lh = ((screen.height() * 0.34).max(160.0)).min(bounds.height().max(110.0));
                let raw_lx = if screen.height() > screen.width() && custom_style.lyrics_pos[0] > 0.56 {
                    0.50
                } else {
                    custom_style.lyrics_pos[0].clamp(0.10, 0.90)
                };
                let lx = (screen.min.x + screen.width() * raw_lx)
                    .clamp(bounds.min.x + lw * 0.5, (bounds.max.x - lw * 0.5).max(bounds.min.x + lw * 0.5));
                let ly = (screen.min.y + screen.height() * custom_style.lyrics_pos[1].clamp(0.16, 0.80))
                    .clamp(bounds.min.y + lh * 0.5, (bounds.max.y - lh * 0.5).max(bounds.min.y + lh * 0.5));
                Rect::from_center_size(pos2(lx, ly), vec2(lw, lh)).intersect(bounds)
            };
            let _ = bar_cy;
            let eff_pos = (status.position_sec + *lyric_offset_sec).max(0.0);
            let active_idx = if lyrics.synced { lyrics.lines.iter().rposition(|l| eff_pos >= l.time_sec) } else { None };
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(lyr_r), |ui| {
                ui.set_clip_rect(lyr_r);
                if lyrics.found && !lyrics.lines.is_empty() {
                    let slider_dragging = ui.ctx().data(|d| d.get_temp::<bool>(Id::new("uphold_slider_drag")).unwrap_or(false));
                    egui::ScrollArea::vertical()
                        .id_salt(("mob3_cf_lyrics_scroll", cur_track_id.as_str()))
                        .drag_to_scroll(!slider_dragging)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(16.0);
                            let w_in = (lyr_r.width() - 28.0).max(120.0);
                            let halign = if custom_style.center_lyrics { egui::Align::Center } else { egui::Align::LEFT };
                            let lsc = custom_style.lyrics_scale.clamp(0.60, 1.80);
                            let focus_idx = active_idx.or_else(|| {
                                if lyrics.synced {
                                    lyrics.lines.iter().position(|l| !l.text.trim().is_empty())
                                } else {
                                    None
                                }
                            });
                            let mut blur_batch: Vec<(Rect, f32)> = Vec::new();
                        let mut active_guard_rect: Option<Rect> = None;
                        for (idx, line) in lyrics.lines.iter().enumerate() {
                                if line.text.trim().is_empty() {
                                    ui.add_space(10.0);
                                    continue;
                                }
                                let is_act = active_idx == Some(idx);
                                let dist = focus_idx.map(|a| (idx as isize - a as isize).unsigned_abs()).unwrap_or(0);
                                let line_age = (eff_pos - line.time_sec).max(0.0) as f32;
                                let (anim_dy, anim_sc) = crate::views::fullscreen::lyric_anim_y_and_scale(
                                    custom_style.lyric_anim,
                                    is_act && lyrics.synced,
                                    line_age,
                                    time,
                                );
                                let fsz = (if is_act || (active_idx.is_none() && dist == 0) { 25.0 * anim_sc } else { 21.5 }) * lsc;
                                let font = FontId::new(fsz, widgets::bold());
                                let wrapped = wrap_lyric_for_max_size(ui.painter(), &line.text, fsz, widgets::bold(), w_in);
                                if is_act && lyrics.synced {
                                    let next_t = lyrics.lines.get(idx + 1).map(|n| n.time_sec);
                                    let g = layout_word_synced_lyric(ui.painter(), line, next_t, &wrapped, font, false, 255, eff_pos, halign);
                                    let (lr, resp) = ui.allocate_exact_size(vec2(w_in, g.size().y + 10.0), Sense::click());
                                    active_guard_rect = Some(lr);
                                    if ui.is_rect_visible(lr) {
                                        crate::views::fullscreen::paint_active_lyric_galley(ui.painter(), pos2(if custom_style.center_lyrics { lr.center().x } else { lr.min.x }, lr.min.y + 5.0 + anim_dy), g, Color32::WHITE);
                                    }
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                    if resp.clicked() { audio.seek((line.time_sec - *lyric_offset_sec).max(0.0)); }
                                } else {
                                    let a = if !lyrics.synced { 225 } else { match dist { 0 => 225, 1 => 96, 2 => 64, _ => 38 } };
                                    let col = Color32::from_rgba_unmultiplied(fg_primary.r(), fg_primary.g(), fg_primary.b(), a);
                                    let meas = ui.painter().layout(wrapped.clone(), font.clone(), col, f32::INFINITY);
                                    let (lr, resp) = ui.allocate_exact_size(vec2(w_in, meas.size().y + 10.0), Sense::click());
                                    if ui.is_rect_visible(lr) {
                                        let gx = if custom_style.center_lyrics { lr.center().x } else { lr.min.x + 12.0 };
                                        let blur_r = if !lyrics.synced { 0.0 } else { crate::views::fullscreen::lyric_blur_for_distance(dist as f32, resolved.lyric_blur_strength) };
                                        let edge_f = crate::views::fullscreen::vertical_clip_fade(lr.min.y + 5.0, lr.min.y + 5.0 + meas.size().y, ui.clip_rect());
                                        if edge_f > 0.02 {
                                            let eff_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), ((col.a() as f32) * edge_f).round().clamp(0.0, 255.0) as u8);
                                            paint_blurred_lyric_text_collected(ui.painter(), pos2(gx, lr.min.y + 5.0), &wrapped, font, eff_col, halign, blur_r, &mut blur_batch);
                                        }
                                    }
                                    if resp.clicked() && lyrics.synced { audio.seek((line.time_sec - *lyric_offset_sec).max(0.0)); }
                                }
                            }
                            if let Some(guard) = active_guard_rect {
                                let g_pad = guard.expand2(vec2(0.0, 3.0));
                                blur_batch.retain_mut(|(br, _)| {
                                    if br.min.y < g_pad.max.y && br.max.y > g_pad.min.y {
                                        if br.center().y < g_pad.center().y {
                                            br.max.y = g_pad.min.y;
                                        } else {
                                            br.min.y = g_pad.max.y;
                                        }
                                    }
                                    br.height() >= 6.0 && br.width() >= 6.0
                                });
                            }
                            let blur_p = ui.painter().with_clip_rect(lyr_r.shrink2(vec2(0.0, 2.0)));
                            crate::liquid_glass::paint_backdrop_blur_batch(&blur_p, &blur_batch);
                            ui.add_space(48.0);
                        });
                }
            });
        }

        paint_mobile_bar_surface(p, pill_r, custom_style.bar_style, t);
        let cy = pill_r.min.y + 68.0;
        let cx = pill_r.center().x;
        let scrub_r = Rect::from_min_size(pos2(pill_r.min.x + 18.0, pill_r.min.y + 8.0), vec2(pill_r.width() - 36.0, 16.0));
        let prog = if status.duration_sec > 0.0 { (status.position_sec / status.duration_sec).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let rail = Rect::from_center_size(scrub_r.center(), vec2(scrub_r.width(), 3.5));
        p.rect_filled(rail, 2.0, Color32::from_white_alpha(44));
        p.rect_filled(Rect::from_min_size(rail.min, vec2(rail.width() * prog, 3.5)), 2.0, fg_primary);
        let elap = tokens::format_time(status.position_sec);
        let right_t = if show_remaining_time && status.duration_sec > 0.0 {
            format!("-{}", tokens::format_time((status.duration_sec - status.position_sec).max(0.0)))
        } else {
            tokens::format_time(status.duration_sec)
        };
        let time_y = scrub_r.max.y + 6.0;
        p.text(pos2(scrub_r.min.x, time_y), Align2::LEFT_CENTER, &elap, FontId::new(11.0, widgets::semibold()), fg_secondary);
        p.text(pos2(scrub_r.max.x, time_y), Align2::RIGHT_CENTER, &right_t, FontId::new(11.0, widgets::semibold()), fg_secondary);
        let cf_scrub_resp = ui.interact(scrub_r, Id::new("mob3_cf_scrub"), Sense::click_and_drag());
        if cf_scrub_resp.dragged() {
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_slider_drag"), true));
        }
        if let Some(ptr) = cf_scrub_resp.interact_pointer_pos() {
            if status.duration_sec > 0.0 {
                let np = ((ptr.x - scrub_r.min.x) / scrub_r.width().max(1.0)).clamp(0.0, 1.0);
                audio.seek(np as f64 * status.duration_sec);
            }
        }
        let shuf_r = Rect::from_center_size(pos2(pill_r.min.x + 28.0, cy), vec2(38.0, 38.0));
        let prev_r = Rect::from_center_size(pos2(cx - 58.0, cy), vec2(44.0, 44.0));
        let play_r = Rect::from_center_size(pos2(cx, cy), vec2(46.0, 46.0));
        let next_r = Rect::from_center_size(pos2(cx + 58.0, cy), vec2(44.0, 44.0));
        let rep_r = Rect::from_center_size(pos2(pill_r.max.x - 28.0, cy), vec2(38.0, 38.0));
        icons::draw(p, shuf_r.center(), 17.0, MobIcon::Shuffle, if audio.is_shuffle() { t.accent } else { fg_secondary });
        icons::draw(p, prev_r.center(), 20.0, MobIcon::Prev, fg_primary);
        p.circle_filled(play_r.center(), 22.0, fg_primary);
        icons::draw(p, play_r.center(), 19.0, if is_playing { MobIcon::Pause } else { MobIcon::Play }, bot_bg);
        icons::draw(p, next_r.center(), 20.0, MobIcon::Next, fg_primary);
        icons::draw(p, rep_r.center(), 17.0, MobIcon::Repeat, if audio.is_repeat() { t.accent } else { fg_secondary });
        if ui.interact(shuf_r, Id::new("mob3_cf_shuf"), Sense::click()).clicked() { audio.toggle_shuffle(); }
        if ui.interact(prev_r, Id::new("mob3_cf_prev"), Sense::click()).clicked() { out.prev_next = Some(false); }
        if ui.interact(play_r, Id::new("mob3_cf_play"), Sense::click()).clicked() { audio.toggle_play(); }
        if ui.interact(next_r, Id::new("mob3_cf_next"), Sense::click()).clicked() { out.prev_next = Some(true); }
        if ui.interact(rep_r, Id::new("mob3_cf_rep"), Sense::click()).clicked() { audio.toggle_repeat(); }

        let uy = pill_r.max.y - 18.0;
        let like_r = Rect::from_center_size(pos2(cx - 96.0, uy), vec2(36.0, 28.0));
        let spk_r = Rect::from_center_size(pos2(cx - 32.0, uy), vec2(36.0, 28.0));
        let fx_r = Rect::from_center_size(pos2(cx + 32.0, uy), vec2(36.0, 28.0));
        let q_r = Rect::from_center_size(pos2(cx + 96.0, uy), vec2(36.0, 28.0));
        let liked = status.current_track.as_ref().map(|tr| tr.liked).unwrap_or(false);
        icons::draw(p, like_r.center(), 16.0, if liked { MobIcon::HeartSolid } else { MobIcon::Heart }, if liked { t.accent } else { fg_secondary });
        icons::draw(p, spk_r.center(), 16.0, MobIcon::Disc, fg_secondary);
        icons::draw(p, fx_r.center(), 16.0, MobIcon::Console, if audio_fx_active { t.accent } else { fg_secondary });
        icons::draw(p, q_r.center(), 16.0, MobIcon::Queue, fg_secondary);
        if ui.interact(like_r, Id::new("mob3_cf_like"), Sense::click()).clicked() {
            if let Some(ref tr) = status.current_track { out.toggle_like = Some(tr.id.clone()); }
        }
        if ui.interact(spk_r, Id::new("mob3_cf_spk"), Sense::click()).clicked() { ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_req_open_cast"), true)); }
        if ui.interact(fx_r, Id::new("mob3_cf_fx"), Sense::click()).clicked() { out.open_audio_fx = true; }
        if ui.interact(q_r, Id::new("mob3_cf_q"), Sense::click()).clicked() { out.open_queue = true; }

        let top_btn_x = screen.max.x - PAD_X - 20.0;
        if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "cf_more", pos2(top_btn_x, safe_t + 32.0), MobIcon::Dots, fg_primary, t) {
            opts_open = true;
        }
        if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "cf_down", pos2(top_btn_x, safe_t + 80.0), MobIcon::Down, fg_primary, t) {
            *is_fullscreen = false;
        }

        render_mobile_np_options_sheet(ui.ctx(), &mut opts_open, t, appearance, &mut out, is_fullscreen, &status, lyric_offset_sec);
        ui.ctx().data_mut(|d| d.insert_temp(opts_open_id, opts_open));
        return out;
    }

    if resolved.layout == CustomPlayerLayout::CornerArc {
        let max_bar = (screen.width() * 0.088).clamp(24.0, 38.0);
        let bottom_reserved = 46.0 + 14.0 + 120.0 + 114.0 + safe_b;
        let max_left_drop = (screen.height() - bottom_reserved - max_bar).max(200.0);
        let left_drop = (screen.height() * 0.37 * resolved.cover_scale).clamp(185.0, max_left_drop);
        let rise = (screen.height() * 0.13).clamp(58.0, (left_drop * 0.36).max(62.0));
        crate::views::fullscreen::paint_sweeping_arc_cover_and_eq(
            p,
            screen,
            left_drop,
            rise,
            art_tex,
            art_col,
            t.surface_1,
            &status.spectrum_bands,
            is_playing,
            time,
            30,
            max_bar,
            resolved.equalizer != CustomEqStyle::None,
        );
        if is_playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }

        let meta_y = (screen.min.y + left_drop + max_bar + 4.0).max(safe_t + 96.0);
        let mut lyr_top = meta_y + 6.0;
        if let Some(ref tr) = status.current_track {
            let meta_r = Rect::from_min_size(pos2(screen.min.x + PAD_X, meta_y), vec2(inner_w, 46.0));
            let like_r = Rect::from_min_size(pos2(meta_r.max.x - 38.0, meta_r.center().y - 19.0), vec2(38.0, 38.0));
            let meta_w = (like_r.min.x - meta_r.min.x - 10.0).max(120.0);
            tokens::draw_marquee(ui, pos2(meta_r.min.x, meta_r.min.y + 11.0), meta_w, &tr.title, FontId::new(20.0, widgets::bold()), fg_primary);
            tokens::draw_marquee(ui, pos2(meta_r.min.x, meta_r.min.y + 34.0), meta_w, &tr.artist, FontId::proportional(14.0), fg_secondary);
            icons::draw(
                p,
                like_r.center(),
                20.0,
                if tr.liked { MobIcon::HeartSolid } else { MobIcon::Heart },
                if tr.liked { t.accent } else { fg_secondary },
            );
            if ui.interact(like_r, Id::new("mob3_ca_like"), Sense::click()).clicked() {
                out.toggle_like = Some(tr.id.clone());
            }
            lyr_top = meta_r.max.y + 10.0;
        }

        let bar_collapsed_id = Id::new("mob3_ca_bar_collapsed");
        let mut bar_collapsed: bool = ui.ctx().data_mut(|d| d.get_temp(bar_collapsed_id).unwrap_or(false));
        let col_t = ui.ctx().animate_bool_with_time(Id::new("mob3_ca_bar_col_t"), bar_collapsed, t.anim_time(0.24));
        let full_h = 104.0_f32;
        let min_h = 40.0_f32;
        let cur_h = full_h + (min_h - full_h) * col_t;
        let bar_x0 = match resolved.bar_style {
            uphold_core::models::CustomBarStyle::Docked => screen.min.x,
            _ => screen.min.x + PAD_X,
        };
        let bar_x1 = match resolved.bar_style {
            uphold_core::models::CustomBarStyle::Docked => screen.max.x,
            _ => screen.max.x - PAD_X,
        };
        let pill_r = Rect::from_min_max(
            pos2(bar_x0, screen.max.y - safe_b - cur_h - 10.0),
            pos2(bar_x1, screen.max.y - safe_b - 10.0),
        );
        let lyr_r = Rect::from_min_max(
            pos2(screen.min.x + PAD_X, lyr_top),
            pos2(screen.max.x - PAD_X, (pill_r.min.y - 8.0).max(lyr_top + 70.0)),
        );

        let eff_pos = (status.position_sec + *lyric_offset_sec).max(0.0);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(lyr_r), |ui| {
            ui.set_clip_rect(lyr_r);
            if !lyrics.found || lyrics.lines.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::t("No lyrics available for this track."))
                            .family(widgets::semibold())
                            .size(15.5)
                            .color(fg_secondary),
                    );
                });
            } else {
                let active_idx = if lyrics.synced {
                    lyrics.lines.iter().rposition(|l| eff_pos >= l.time_sec)
                } else {
                    None
                };
                let focus_idx = active_idx.or_else(|| {
                    if lyrics.synced {
                        lyrics.lines.iter().position(|l| !l.text.trim().is_empty())
                    } else {
                        None
                    }
                });
                let lyr_full_h = (screen.max.y - safe_b - full_h - 10.0 - 10.0 - lyr_top).max(110.0);
                let base_sz = (lyr_full_h / 11.4).clamp(16.5, 20.5);
                let active_sz = base_sz + 2.5;
                let slider_dragging = ui.ctx().data(|d| d.get_temp::<bool>(Id::new("uphold_slider_drag")).unwrap_or(false));
                egui::ScrollArea::vertical()
                    .id_salt(("mob3_ca_lyrics_scroll", cur_track_id.as_str()))
                    .drag_to_scroll(!slider_dragging)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let lw = (lyr_r.width() - 28.0).max(160.0);
                        let mut blur_batch: Vec<(Rect, f32)> = Vec::new();
                        let mut active_guard_rect: Option<Rect> = None;
                        let target_focus = focus_idx.unwrap_or(0) as f32;
                        let smooth_focus = ui.ctx().animate_value_with_time(
                            Id::new(("mob3_ca_smooth_idx", cur_track_id.as_str())),
                            target_focus,
                            t.anim_time(0.28),
                        );
                        if (smooth_focus - target_focus).abs() > 0.01 {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
                        }
                        for (idx, line) in lyrics.lines.iter().enumerate() {
                            let is_act = active_idx == Some(idx);
                            let cont_dist = (idx as f32 - smooth_focus).abs();
                            let dist = focus_idx.map(|a| (idx as isize - a as isize).unsigned_abs()).unwrap_or(0);
                            if line.text.trim().is_empty() {
                                ui.add_space(if is_act { 18.0 } else { 10.0 });
                                continue;
                            }
                            let next_t = lyrics
                                .lines
                                .get(idx + 1)
                                .map(|n| n.time_sec)
                                .or_else(|| (status.duration_sec > line.time_sec).then_some(status.duration_sec));
                            let focus_w = (1.0 - cont_dist.min(1.0)).clamp(0.0, 1.0);
                            let font_size = base_sz + (active_sz - base_sz) * focus_w;
                            let font = FontId::new(font_size, widgets::bold());
                            let halign = if resolved.center_lyrics { egui::Align::Center } else { egui::Align::LEFT };
                            let wrapped = wrap_lyric_for_max_size(ui.painter(), &line.text, active_sz, widgets::bold(), lw);
                            if is_act && lyrics.synced {
                                let galley = layout_word_synced_lyric(ui.painter(), line, next_t, &wrapped, font, false, 255, eff_pos, halign);
                                let (lr, resp) = ui.allocate_exact_size(vec2(lw, galley.size().y + 6.0), Sense::click());
                                active_guard_rect = Some(lr);
                                if ui.is_rect_visible(lr) {
                                    let gx = if resolved.center_lyrics { lr.center().x } else { lr.min.x };
                                    crate::views::fullscreen::paint_active_lyric_galley(ui.painter(), pos2(gx, lr.min.y + 3.0), galley, Color32::WHITE);
                                }
                                resp.scroll_to_me(Some(egui::Align::Center));
                                if resp.clicked() {
                                    audio.seek((line.time_sec - *lyric_offset_sec).max(0.0));
                                }
                            } else {
                                let a = if !lyrics.synced || (active_idx.is_none() && focus_idx == Some(idx)) {
                                    245
                                } else if active_idx.map(|a| idx < a).unwrap_or(false) {
                                    let past_t = (cont_dist.min(3.0) / 3.0).clamp(0.0, 1.0);
                                    (210.0 - past_t * 105.0).round() as u8
                                } else {
                                    let up_t = (cont_dist.min(3.0) / 3.0).clamp(0.0, 1.0);
                                    (235.0 - up_t * 190.0).round() as u8
                                };
                                let col = Color32::from_rgba_unmultiplied(fg_primary.r(), fg_primary.g(), fg_primary.b(), a);
                                let meas = ui.painter().layout(wrapped.clone(), font.clone(), col, f32::INFINITY);
                                let (lr, resp) = ui.allocate_exact_size(vec2(lw, meas.size().y + 12.0), Sense::click());
                                if ui.is_rect_visible(lr) {
                                    let gx = if resolved.center_lyrics { lr.center().x } else { lr.min.x + 12.0 };
                                    let blur_r = if !lyrics.synced { 0.0 } else { crate::views::fullscreen::lyric_blur_for_distance(cont_dist, resolved.lyric_blur_strength) };
                                    let edge_f = crate::views::fullscreen::vertical_clip_fade(lr.min.y + 6.0, lr.min.y + 6.0 + meas.size().y, ui.clip_rect());
                                    if edge_f > 0.02 {
                                        let eff_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), ((col.a() as f32) * edge_f).round().clamp(0.0, 255.0) as u8);
                                        paint_blurred_lyric_text_collected(ui.painter(), pos2(gx, lr.min.y + 6.0), &wrapped, font, eff_col, halign, blur_r, &mut blur_batch);
                                    }
                                }
                                if resp.clicked() && lyrics.synced {
                                    audio.seek((line.time_sec - *lyric_offset_sec).max(0.0));
                                }
                            }
                            ui.add_space(7.0);
                        }
                        if let Some(guard) = active_guard_rect {
                            let g_pad = guard.expand2(vec2(0.0, 3.0));
                            blur_batch.retain_mut(|(br, _)| {
                                if br.min.y < g_pad.max.y && br.max.y > g_pad.min.y {
                                    if br.center().y < g_pad.center().y {
                                        br.max.y = g_pad.min.y;
                                    } else {
                                        br.min.y = g_pad.max.y;
                                    }
                                }
                                br.height() >= 6.0 && br.width() >= 6.0
                            });
                        }
                        let clip_top = pill_r.min.y.min(ui.clip_rect().max.y);
                        let safe_clip = Rect::from_min_max(ui.clip_rect().min, pos2(ui.clip_rect().max.x, clip_top));
                        let blur_p = ui.painter().with_clip_rect(safe_clip);
                        crate::liquid_glass::paint_backdrop_blur_batch(&blur_p, &blur_batch);
                        ui.add_space(130.0);
                    });
            }
        });

        let ca_fade_h = 56.0;
        let ca_fade_bot = widgets::mix(top_bg, bot_bg, (pill_r.min.y - screen.min.y) / screen.height().max(1.0));
        tokens::paint_vertical_gradient(
            p,
            Rect::from_min_max(pos2(screen.min.x, (pill_r.min.y - ca_fade_h).max(screen.min.y)), pos2(screen.max.x, pill_r.min.y)),
            Color32::TRANSPARENT,
            ca_fade_bot,
        );

        paint_mobile_bar_surface(p, pill_r, resolved.bar_style, t);

        let grip_r = Rect::from_min_size(pill_r.min, vec2(pill_r.width(), if bar_collapsed { cur_h } else { 20.0 }));
        let grip_drag_id = Id::new("mob3_ca_grip_dy");
        let mut grip_dy: f32 = ui.ctx().data_mut(|d| d.get_temp(grip_drag_id).unwrap_or(0.0));
        let grip_resp = ui.interact(grip_r, Id::new("mob3_ca_bar_grip"), Sense::click_and_drag());
        if grip_resp.dragged() {
            grip_dy += grip_resp.drag_delta().y;
            ui.ctx().data_mut(|d| d.insert_temp(grip_drag_id, grip_dy));
        } else if grip_resp.drag_stopped() {
            if !bar_collapsed && grip_dy > 18.0 {
                bar_collapsed = true;
            } else if bar_collapsed && grip_dy < -14.0 {
                bar_collapsed = false;
            }
            ui.ctx().data_mut(|d| d.insert_temp(grip_drag_id, 0.0_f32));
        } else if bar_collapsed && grip_resp.clicked() {
            bar_collapsed = false;
        }
        p.rect_filled(
            Rect::from_center_size(pos2(pill_r.center().x, pill_r.min.y + 8.0), vec2(34.0, 3.5)),
            1.75,
            fg_muted,
        );

        if col_t < 0.45 {
            let scrub_y = pill_r.min.y + 24.0;
            let elap = tokens::format_time(status.position_sec);
            let right_t = if show_remaining_time && status.duration_sec > 0.0 {
                format!("-{}", tokens::format_time((status.duration_sec - status.position_sec).max(0.0)))
            } else {
                tokens::format_time(status.duration_sec)
            };
            p.text(pos2(pill_r.min.x + 18.0, scrub_y), Align2::LEFT_CENTER, &elap, FontId::new(11.0, widgets::semibold()), fg_secondary);
            p.text(pos2(pill_r.max.x - 18.0, scrub_y), Align2::RIGHT_CENTER, &right_t, FontId::new(11.0, widgets::semibold()), fg_secondary);
            let scrub_r = Rect::from_center_size(pos2(pill_r.center().x, scrub_y), vec2((pill_r.width() - 118.0).max(80.0), 18.0));
            let mut prog = if status.duration_sec > 0.0 {
                (status.position_sec / status.duration_sec).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let sresp = ui.interact(scrub_r, Id::new("mob3_ca_scrub"), Sense::click_and_drag());
            if sresp.clicked() || sresp.dragged() {
                if let Some(ptr) = sresp.interact_pointer_pos() {
                    prog = ((ptr.x - scrub_r.min.x) / scrub_r.width().max(1.0)).clamp(0.0, 1.0);
                    if status.duration_sec > 0.0 {
                        audio.seek(prog as f64 * status.duration_sec);
                    }
                }
            }
            let rail = Rect::from_center_size(scrub_r.center(), vec2(scrub_r.width(), 3.5));
            p.rect_filled(rail, 2.0, Color32::from_white_alpha(44));
            if prog > 0.002 {
                p.rect_filled(Rect::from_min_size(rail.min, vec2(rail.width() * prog, 3.5)), 2.0, fg_primary);
            }
            p.circle_filled(pos2(rail.min.x + rail.width() * prog, rail.center().y), 4.5, fg_primary);

            let cy = pill_r.max.y - 34.0;
            let cx = pill_r.center().x;
            let span = (pill_r.width() - 44.0).clamp(240.0, 340.0);
            let step_x = span / 6.0;
            let spk_r = Rect::from_center_size(pos2(cx - step_x * 3.0, cy), vec2(34.0, 34.0));
            let shuf_r = Rect::from_center_size(pos2(cx - step_x * 2.0, cy), vec2(34.0, 34.0));
            let prev_r = Rect::from_center_size(pos2(cx - step_x * 1.0, cy), vec2(38.0, 38.0));
            let play_r = Rect::from_center_size(pos2(cx, cy), vec2(44.0, 44.0));
            let next_r = Rect::from_center_size(pos2(cx + step_x * 1.0, cy), vec2(38.0, 38.0));
            let rep_r = Rect::from_center_size(pos2(cx + step_x * 2.0, cy), vec2(34.0, 34.0));
            let mic_r = Rect::from_center_size(pos2(cx + step_x * 3.0, cy), vec2(34.0, 34.0));

            icons::draw(p, spk_r.center(), 17.0, MobIcon::Speaker, fg_secondary);
            icons::draw(p, shuf_r.center(), 16.5, MobIcon::Shuffle, if audio.is_shuffle() { t.accent } else { fg_secondary });
            if audio.is_shuffle() {
                p.rect_filled(Rect::from_center_size(pos2(shuf_r.center().x, shuf_r.max.y - 2.0), vec2(12.0, 2.2)), 1.1, t.accent);
            }
            icons::draw(p, prev_r.center(), 19.5, MobIcon::Prev, fg_primary);
            p.circle_filled(play_r.center(), 21.0, fg_primary);
            icons::draw(p, play_r.center(), 18.5, if is_playing { MobIcon::Pause } else { MobIcon::Play }, bot_bg);
            icons::draw(p, next_r.center(), 19.5, MobIcon::Next, fg_primary);
            icons::draw(p, rep_r.center(), 16.5, MobIcon::Repeat, if audio.is_repeat() { t.accent } else { fg_secondary });
            if audio.is_repeat() {
                p.rect_filled(Rect::from_center_size(pos2(rep_r.center().x, rep_r.max.y - 2.0), vec2(12.0, 2.2)), 1.1, t.accent);
            }
            let karaoke_on = audio.is_karaoke();
            icons::draw(p, mic_r.center(), 16.5, MobIcon::Mic, if karaoke_on { t.accent } else { fg_secondary });
            if karaoke_on {
                p.rect_filled(Rect::from_center_size(pos2(mic_r.center().x, mic_r.max.y - 2.0), vec2(12.0, 2.2)), 1.1, t.accent);
            }

            if ui.interact(spk_r, Id::new("mob3_ca_spk"), Sense::click()).clicked() { out.open_audio_picker = true; }
            if ui.interact(shuf_r, Id::new("mob3_ca_shuf"), Sense::click()).clicked() { audio.toggle_shuffle(); }
            if ui.interact(prev_r, Id::new("mob3_ca_prev"), Sense::click()).clicked() { out.prev_next = Some(false); }
            if ui.interact(play_r, Id::new("mob3_ca_play"), Sense::click()).clicked() { audio.toggle_play(); }
            if ui.interact(next_r, Id::new("mob3_ca_next"), Sense::click()).clicked() { out.prev_next = Some(true); }
            if ui.interact(rep_r, Id::new("mob3_ca_rep"), Sense::click()).clicked() { audio.toggle_repeat(); }
            if ui.interact(mic_r, Id::new("mob3_ca_mic"), Sense::click()).clicked() { audio.set_karaoke(!karaoke_on); }
        } else {
            let lbl = status
                .current_track
                .as_ref()
                .map(|tr| tr.title.as_str())
                .unwrap_or("Show Player");
            tokens::draw_marquee(ui, pos2(pill_r.min.x + 18.0, pill_r.center().y + 3.0), (pill_r.width() - 80.0).max(80.0), lbl, FontId::new(12.5, widgets::semibold()), fg_primary);
            let mini_p = Rect::from_center_size(pos2(pill_r.max.x - 24.0, pill_r.center().y), vec2(32.0, 32.0));
            icons::draw(p, mini_p.center(), 16.0, if is_playing { MobIcon::Pause } else { MobIcon::Play }, fg_primary);
            if ui.interact(mini_p, Id::new("mob3_ca_mini_play"), Sense::click()).clicked() {
                audio.toggle_play();
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(bar_collapsed_id, bar_collapsed));

        let top_btn_x = screen.max.x - PAD_X - 20.0;
        if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "ca_more", pos2(top_btn_x, safe_t + 30.0), MobIcon::Dots, fg_primary, t) {
            opts_open = true;
        }
        if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "ca_down", pos2(top_btn_x, safe_t + 78.0), MobIcon::Down, fg_primary, t) {
            *is_fullscreen = false;
        }

        render_mobile_np_options_sheet(
            ui.ctx(),
            &mut opts_open,
            t,
            appearance,
            &mut out,
            is_fullscreen,
            &status,
            lyric_offset_sec,
        );
        ui.ctx().data_mut(|d| d.insert_temp(opts_open_id, opts_open));
        return out;
    }

    let handle_r = Rect::from_min_size(pos2(screen.min.x, screen.min.y + safe_t), vec2(screen.width(), 24.0));
    let hresp = ui.interact(handle_r, Id::new("mob3_np_drag"), Sense::drag());
    p.rect_filled(
        Rect::from_center_size(pos2(screen.center().x, safe_t + 10.0), vec2(38.0, 4.0)),
        2.0,
        fg_muted,
    );
    if hresp.drag_stopped() && hresp.drag_delta().y > 6.0 {
        *is_fullscreen = false;
    }

    let hdr_y = safe_t + 22.0;
    let hdr_r = Rect::from_min_size(pos2(screen.min.x + PAD_X - 8.0, hdr_y), vec2(inner_w + 16.0, 44.0));
    if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "np_down", pos2(hdr_r.min.x + 22.0, hdr_r.center().y), MobIcon::Down, fg_primary, t) {
        *is_fullscreen = false;
    }
    if mobile_movable_circle_btn(ui, screen, safe_t, safe_b, "np_more", pos2(hdr_r.max.x - 22.0, hdr_r.center().y), MobIcon::Dots, fg_primary, t) {
        opts_open = true;
    }

    let sw_w = 156.0;
    let sw_r = Rect::from_center_size(hdr_r.center(), vec2(sw_w, 32.0));
    let sw_bg = if t.is_light { Color32::from_rgba_unmultiplied(0, 0, 0, 14) } else { Color32::from_white_alpha(18) };
    p.rect_filled(sw_r, 11.0, sw_bg);

    let is_lyrics = *mode == FullscreenMode::Lyrics;
    let pill_t = ui.ctx().animate_bool_with_time(Id::new("mob3_np_mode_t"), is_lyrics, t.anim_time(0.22));
    let target_t = if is_lyrics { 1.0_f32 } else { 0.0_f32 };
    let stretch = ((target_t - pill_t).abs() * 1.8).clamp(0.0, 1.0);
    if (target_t - pill_t).abs() > 0.01 {
        ui.ctx().request_repaint();
    }
    let half_w = (sw_w - 6.0) * 0.5;
    let base_cx = sw_r.min.x + 3.0 + half_w * 0.5 + pill_t * half_w;
    let ind_r = Rect::from_center_size(
        pos2(base_cx, sw_r.center().y),
        vec2(half_w + stretch * 14.0, (26.0 - stretch * 3.0).max(18.0)),
    );
    tokens::paint_gliding_glass_pill(p, ind_r, t, stretch);

    let left_m = Rect::from_min_size(sw_r.min, vec2(sw_w * 0.5, 32.0));
    let right_m = Rect::from_min_size(pos2(sw_r.center().x, sw_r.min.y), vec2(sw_w * 0.5, 32.0));
    if ui.interact(left_m, Id::new("mob3_np_m_art"), Sense::click()).clicked() {
        *mode = FullscreenMode::Vinyl;
    }
    if ui.interact(right_m, Id::new("mob3_np_m_lyr"), Sense::click()).clicked() {
        *mode = FullscreenMode::Lyrics;
    }
    p.text(
        left_m.center(),
        Align2::CENTER_CENTER,
        "Artwork",
        FontId::new(12.5, widgets::semibold()),
        if !is_lyrics { fg_primary } else { fg_secondary },
    );
    p.text(
        right_m.center(),
        Align2::CENTER_CENTER,
        "Lyrics",
        FontId::new(12.5, widgets::semibold()),
        if is_lyrics { fg_primary } else { fg_secondary },
    );

    let util_h = 44.0;
    let vol_h = if vol_open { 40.0 } else { 0.0 };
    let transport_h = 74.0;
    let scrub_h = 44.0;
    let meta_h = if is_lyrics { 0.0 } else { 62.0 };
    let bottom_block_h = meta_h + scrub_h + transport_h + vol_h + util_h + 26.0;
    let stage_top = hdr_r.max.y + 10.0;
    let stage_bottom = (screen.max.y - safe_b - bottom_block_h).max(stage_top + 140.0);
    let stage_rect = Rect::from_min_max(
        pos2(screen.min.x + PAD_X, stage_top),
        pos2(screen.max.x - PAD_X, stage_bottom),
    );

    if is_lyrics {
        let mut lyr_top = stage_rect.min.y;
        if let Some(ref tr) = status.current_track {
            let mini_r = Rect::from_min_size(pos2(stage_rect.min.x, lyr_top), vec2(inner_w, 50.0));
            let ar = Rect::from_min_size(pos2(mini_r.min.x, mini_r.center().y - 21.0), vec2(42.0, 42.0));
            let mini_rnd = if resolved.layout == CustomPlayerLayout::Vinyl { 21.0 } else { resolved.cover_rounding(42.0).min(12.0) };
            tokens::paint_artwork(ui, ar, covers.get_for_track(tr), mini_rnd, MobIcon::Note, t);
            let like_r = Rect::from_min_size(pos2(mini_r.max.x - 42.0, mini_r.center().y - 21.0), vec2(42.0, 42.0));
            let tx = ar.max.x + 12.0;
            let tw = (like_r.min.x - tx - 8.0).max(80.0);
            tokens::draw_marquee(ui, pos2(tx, mini_r.center().y - 9.0), tw, &tr.title, FontId::new(15.0, widgets::bold()), fg_primary);
            tokens::draw_marquee(ui, pos2(tx, mini_r.center().y + 9.5), tw, &tr.artist, FontId::proportional(12.5), fg_secondary);
            let lresp = ui.interact(like_r, Id::new("mob3_npl_like"), Sense::click());
            icons::draw(p, like_r.center(), 19.0, if tr.liked { MobIcon::HeartSolid } else { MobIcon::Heart }, if tr.liked { t.accent } else { fg_secondary });
            if lresp.clicked() {
                out.toggle_like = Some(tr.id.clone());
            }
            lyr_top = mini_r.max.y + 10.0;
        }

        let lyrics_r = Rect::from_min_max(pos2(stage_rect.min.x, lyr_top), stage_rect.max);
        let eff_pos = (status.position_sec + *lyric_offset_sec).max(0.0);

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(lyrics_r), |ui| {
            ui.set_clip_rect(lyrics_r);
            if !lyrics.found || lyrics.lines.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::t("No lyrics available for this track."))
                            .family(widgets::semibold())
                            .size(16.0)
                            .color(fg_secondary),
                    );
                });
            } else {
                let active_idx = if lyrics.synced {
                    lyrics.lines.iter().rposition(|l| eff_pos >= l.time_sec)
                } else {
                    None
                };

                let slider_dragging = ui.ctx().data(|d| d.get_temp::<bool>(Id::new("uphold_slider_drag")).unwrap_or(false));
                egui::ScrollArea::vertical()
                    .id_salt(("mob3_np_lyrics_scroll", cur_track_id.as_str()))
                    .drag_to_scroll(!slider_dragging)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(48.0);
                        let lw = (lyrics_r.width() - 28.0).max(160.0);
                        let halign = if resolved.center_lyrics { egui::Align::Center } else { egui::Align::LEFT };
                        let focus_idx = active_idx.or_else(|| {
                            if lyrics.synced {
                                lyrics.lines.iter().position(|l| !l.text.trim().is_empty())
                            } else {
                                None
                            }
                        });
                        let mut blur_batch: Vec<(Rect, f32)> = Vec::new();
                        let mut active_guard_rect: Option<Rect> = None;
                        for (idx, line) in lyrics.lines.iter().enumerate() {
                            let is_act = active_idx == Some(idx);
                            let dist = focus_idx.map(|a| (idx as isize - a as isize).unsigned_abs()).unwrap_or(0);
                            if line.text.trim().is_empty() {
                                if is_act {
                                    let (dr, _) = ui.allocate_exact_size(vec2(lw, 32.0), Sense::hover());
                                    let tm = ui.input(|i| i.time) as f32;
                                    let start_x = if resolved.center_lyrics { dr.center().x - 16.0 } else { dr.min.x + 8.0 };
                                    for d in 0..3 {
                                        let a = (110.0 + ((tm * 3.0 - d as f32 * 0.7).sin() * 0.5 + 0.5) * 145.0) as u8;
                                        ui.painter().circle_filled(
                                            pos2(start_x + d as f32 * 16.0, dr.center().y),
                                            4.0,
                                            Color32::from_rgba_unmultiplied(fg_primary.r(), fg_primary.g(), fg_primary.b(), a),
                                        );
                                    }
                                } else {
                                    ui.add_space(14.0);
                                }
                                continue;
                            }

                            let next_t = lyrics
                                .lines
                                .get(idx + 1)
                                .map(|n| n.time_sec)
                                .or_else(|| (status.duration_sec > line.time_sec).then_some(status.duration_sec));

                            let font_size = if is_act { 24.5 } else { 20.5 };
                            let font = FontId::new(font_size, widgets::bold());
                            let wrapped = wrap_lyric_for_max_size(ui.painter(), &line.text, font_size, widgets::bold(), lw);
                            if is_act && lyrics.synced {
                                let _ = palette;
                                let galley = layout_word_synced_lyric(
                                    ui.painter(),
                                    line,
                                    next_t,
                                    &wrapped,
                                    font,
                                    t.is_light && resolved.background != CustomPlayerBg::CoverWash && resolved.background != CustomPlayerBg::DeepSolid,
                                    255,
                                    eff_pos,
                                    halign,
                                );
                                let (lr, resp) = ui.allocate_exact_size(vec2(lw, galley.size().y + 12.0), Sense::click());
                                active_guard_rect = Some(lr);
                                if ui.is_rect_visible(lr) {
                                    let gx = if resolved.center_lyrics { lr.center().x } else { lr.min.x };
                                    crate::views::fullscreen::paint_active_lyric_galley(ui.painter(), pos2(gx, lr.min.y + 6.0), galley, Color32::WHITE);
                                }
                                resp.scroll_to_me(Some(egui::Align::Center));
                                if resp.clicked() {
                                    audio.seek((line.time_sec - *lyric_offset_sec).max(0.0));
                                }
                            } else {
                                let col = if !lyrics.synced {
                                    fg_primary
                                } else if active_idx.map(|a| idx < a).unwrap_or(false) {
                                    Color32::from_rgba_unmultiplied(fg_primary.r(), fg_primary.g(), fg_primary.b(), 115)
                                } else {
                                    let a = match dist {
                                        0 => 228,
                                        1 => 96,
                                        2 => 64,
                                        _ => 38,
                                    };
                                    Color32::from_rgba_unmultiplied(fg_primary.r(), fg_primary.g(), fg_primary.b(), a)
                                };
                                let meas = ui.painter().layout(wrapped.clone(), font.clone(), col, f32::INFINITY);
                                let (lr, resp) = ui.allocate_exact_size(vec2(lw, meas.size().y + 12.0), Sense::click());
                                if ui.is_rect_visible(lr) {
                                    let gx = if resolved.center_lyrics { lr.center().x } else { lr.min.x + 12.0 };
                                    let blur_r = if !lyrics.synced {
                                        0.0
                                    } else {
                                        mobile_lyric_blur(dist, resolved.lyric_blur_strength)
                                    };
                                    let edge_f = crate::views::fullscreen::vertical_clip_fade(lr.min.y + 6.0, lr.min.y + 6.0 + meas.size().y, ui.clip_rect());
                                    if edge_f > 0.02 {
                                        let eff_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), ((col.a() as f32) * edge_f).round().clamp(0.0, 255.0) as u8);
                                        paint_blurred_lyric_text_collected(ui.painter(), pos2(gx, lr.min.y + 6.0), &wrapped, font, eff_col, halign, blur_r, &mut blur_batch);
                                    }
                                }
                                if resp.clicked() && lyrics.synced {
                                    audio.seek((line.time_sec - *lyric_offset_sec).max(0.0));
                                }
                            }
                            ui.add_space(6.0);
                        }
                        if let Some(guard) = active_guard_rect {
                            let g_pad = guard.expand2(vec2(0.0, 3.0));
                            blur_batch.retain_mut(|(br, _)| {
                                if br.min.y < g_pad.max.y && br.max.y > g_pad.min.y {
                                    if br.center().y < g_pad.center().y {
                                        br.max.y = g_pad.min.y;
                                    } else {
                                        br.min.y = g_pad.max.y;
                                    }
                                }
                                br.height() >= 6.0 && br.width() >= 6.0
                            });
                        }
                        let blur_p = ui.painter().with_clip_rect(lyrics_r.shrink2(vec2(0.0, 2.0)));
                        crate::liquid_glass::paint_backdrop_blur_batch(&blur_p, &blur_batch);
                        ui.add_space(96.0);
                    });
            }
        });

        let fade_h = 74.0;
        let top_mix = widgets::mix(top_bg, bot_bg, (lyrics_r.min.y - screen.min.y) / screen.height().max(1.0));
        let bot_mix = widgets::mix(top_bg, bot_bg, (lyrics_r.max.y - screen.min.y) / screen.height().max(1.0));
        tokens::paint_vertical_gradient(
            p,
            Rect::from_min_size(lyrics_r.min, vec2(lyrics_r.width(), fade_h)),
            top_mix,
            Color32::TRANSPARENT,
        );
        tokens::paint_vertical_gradient(
            p,
            Rect::from_min_max(pos2(lyrics_r.min.x, lyrics_r.max.y - fade_h), lyrics_r.max),
            Color32::TRANSPARENT,
            bot_mix,
        );
    } else {
        let play_sc = ui.ctx().animate_bool_with_time(Id::new("mob3_art_sc"), is_playing, t.anim_time(0.28));
        let drag_id = Id::new("mob3_art_drag");
        let mut drag_v: egui::Vec2 = ui.ctx().data_mut(|d| d.get_temp(drag_id).unwrap_or(egui::Vec2::ZERO));

        let show_bottom_wave = (show_visualizer || resolved.waveform_deck)
            && resolved.layout != CustomPlayerLayout::Vinyl
            && resolved.layout != CustomPlayerLayout::Poster
            && resolved.layout != CustomPlayerLayout::Minimal
            && resolved.equalizer != CustomEqStyle::None;
        let vis_space = if show_bottom_wave { 32.0 } else { 0.0 };
        let max_art = ((stage_rect.width()).min(stage_rect.height() - vis_space - 12.0) * resolved.cover_scale).clamp(170.0, 340.0);
        let art_sz = max_art * (0.94 + 0.06 * play_sc);
        let art_center = pos2(
            stage_rect.center().x + (drag_v.x * 0.35).clamp(-48.0, 48.0),
            stage_rect.center().y - vis_space * 0.5 + (drag_v.y * 0.25).clamp(0.0, 44.0),
        );
        let art_r = Rect::from_center_size(art_center, vec2(art_sz, art_sz));

        if resolved.layout == CustomPlayerLayout::Vinyl {
            let vr = art_sz * 0.44;
            if is_playing && resolved.equalizer != CustomEqStyle::None {
                for i in 0..32usize {
                    let ang = (i as f32 / 32.0) * TAU + (time as f32 * 0.22);
                    let b = status.spectrum_bands.get(i % status.spectrum_bands.len().max(1)).copied().unwrap_or(0.0);
                    let amp = 4.0 + b * 20.0;
                    let p0 = art_center + vec2(ang.cos(), ang.sin()) * (vr + 4.0);
                    let p1 = art_center + vec2(ang.cos(), ang.sin()) * (vr + 4.0 + amp);
                    p.line_segment([p0, p1], Stroke::new(2.0_f32, widgets::with_alpha(art_col, (70.0 + b * 150.0) as u8)));
                }
            }
            p.circle_filled(art_center + vec2(0.0, 10.0), vr, Color32::from_black_alpha(120));
            p.circle_filled(art_center, vr, Color32::from_rgb(14, 15, 19));
            p.circle_stroke(art_center, vr, Stroke::new(1.5_f32, Color32::from_white_alpha(34)));
            for g in [0.88_f32, 0.78, 0.68, 0.58] {
                p.circle_stroke(art_center, vr * g, Stroke::new(0.7_f32, Color32::from_white_alpha(16)));
            }
            let lbl_r = vr * 0.42;
            let lbl_rect = Rect::from_center_size(art_center, vec2(lbl_r * 2.0, lbl_r * 2.0));
            tokens::paint_artwork(ui, lbl_rect, art_tex, lbl_r, MobIcon::Disc, t);
            p.circle_filled(art_center, 6.0, bot_bg);
            p.circle_stroke(art_center, 6.0, Stroke::new(1.0_f32, Color32::from_white_alpha(60)));
        } else {
            let cov_round = resolved.cover_rounding(art_sz);
            if resolved.layout != CustomPlayerLayout::Minimal {
                p.rect_filled(
                    art_r.translate(vec2(0.0, 12.0)),
                    cov_round + 2.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if t.is_light { 34 } else { 130 }),
                );
            }
            if !show_bottom_wave && resolved.equalizer == CustomEqStyle::Halo {
                widgets::cover_equalizer_halo(p, art_r, cov_round, art_col, &status.spectrum_bands, is_playing, time);
            }
            tokens::paint_artwork(ui, art_r, art_tex, cov_round, MobIcon::Disc, t);
        }

        let aresp = ui.interact(art_r, Id::new("mob3_np_art"), Sense::drag());
        if aresp.dragged() {
            drag_v += aresp.drag_delta();
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, drag_v));
            ui.ctx().request_repaint();
        } else if aresp.drag_stopped() {
            if drag_v.y > 76.0 && drag_v.y > drag_v.x.abs() {
                *is_fullscreen = false;
            } else if drag_v.x < -56.0 {
                out.prev_next = Some(true);
            } else if drag_v.x > 56.0 {
                out.prev_next = Some(false);
            }
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, egui::Vec2::ZERO));
        } else if drag_v.length() > 0.1 {
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, egui::Vec2::ZERO));
        }

        if show_bottom_wave {
            let bars = 28usize;
            let vw = (art_sz * 0.88).min(inner_w);
            let vy = art_r.max.y + 18.0;
            let step = vw / bars as f32;
            let start_x = stage_rect.center().x - vw * 0.5;
            let wave_col = widgets::mix(fg_primary, art_col, 0.38);
            for b in 0..bars {
                let raw = status.spectrum_bands.get(b % status.spectrum_bands.len().max(1)).copied().unwrap_or(0.0);
                let h = if is_playing { (3.0 + raw.clamp(0.0, 1.0) * 16.0).min(18.0) } else { 2.5 };
                let x = start_x + (b as f32 + 0.5) * step;
                p.rect_filled(
                    Rect::from_center_size(pos2(x, vy), vec2((step * 0.42).clamp(2.0, 3.2), h)),
                    1.5,
                    widgets::with_alpha(wave_col, if is_playing { 195 } else { 70 }),
                );
            }
            if is_playing {
                ui.ctx().request_repaint();
            }
        }
    }

    let mut y = stage_bottom + 8.0;

    if !is_lyrics {
        let meta_r = Rect::from_min_size(pos2(screen.min.x + PAD_X, y), vec2(inner_w, meta_h));
        let like_r = Rect::from_min_size(pos2(meta_r.max.x - 44.0, meta_r.center().y - 22.0), vec2(44.0, 44.0));
        let tw = (like_r.min.x - meta_r.min.x - 10.0).max(120.0);

        if let Some(ref tr) = status.current_track {
            tokens::draw_marquee(
                ui,
                pos2(meta_r.min.x, meta_r.min.y + 17.0),
                tw,
                &tr.title,
                FontId::new(23.0, widgets::bold()),
                fg_primary,
            );

            let art_btn_r = Rect::from_min_size(pos2(meta_r.min.x, meta_r.min.y + 32.0), vec2(tw, 28.0));
            let art_resp = ui.interact(art_btn_r, Id::new("mob3_np_art_link"), Sense::click());
            tokens::draw_marquee(
                ui,
                pos2(meta_r.min.x, art_btn_r.center().y),
                tw,
                &tr.artist,
                FontId::new(15.0, widgets::semibold()),
                fg_secondary,
            );
            if art_resp.clicked() {
                out.open_artist = Some(tr.artist.clone());
                *is_fullscreen = false;
            }

            let lresp = ui.interact(like_r, Id::new("mob3_np_like"), Sense::click());
            let lsc = tokens::press_scale(ui, Id::new("mob3_np_lsc"), lresp.is_pointer_button_down_on(), t);
            icons::draw(
                p,
                like_r.center(),
                22.0 * lsc,
                if tr.liked { MobIcon::HeartSolid } else { MobIcon::Heart },
                if tr.liked { t.accent } else { fg_secondary },
            );
            if lresp.clicked() {
                out.toggle_like = Some(tr.id.clone());
            }
        } else {
            p.text(pos2(meta_r.min.x, meta_r.center().y), Align2::LEFT_CENTER, "Nothing Playing", FontId::new(20.0, widgets::bold()), fg_secondary);
        }
        y += meta_h + 4.0;
    }

    let scrub_r = Rect::from_min_size(pos2(screen.min.x + PAD_X, y), vec2(inner_w, 26.0));
    let mut prog = if status.duration_sec > 0.0 {
        (status.position_sec / status.duration_sec).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let sresp = ui.interact(scrub_r, Id::new("mob3_np_scrub"), Sense::click_and_drag());
    let dragging = sresp.dragged() || sresp.is_pointer_button_down_on();
    if sresp.clicked() || sresp.dragged() {
        if let Some(ptr) = sresp.interact_pointer_pos() {
            prog = ((ptr.x - scrub_r.min.x) / scrub_r.width().max(1.0)).clamp(0.0, 1.0);
            if status.duration_sec > 0.0 {
                audio.seek(prog as f64 * status.duration_sec);
            }
        }
    }
    let bar_h = ui.ctx().animate_bool_with_time(Id::new("mob3_scrub_h"), dragging, t.anim_time(0.12));
    let th = 3.5 + bar_h * 2.8;
    let rail = Rect::from_center_size(scrub_r.center(), vec2(scrub_r.width(), th));
    let track_bg = if t.is_light { Color32::from_rgba_unmultiplied(0, 0, 0, 30) } else { Color32::from_white_alpha(46) };
    p.rect_filled(rail, th * 0.5, track_bg);
    if prog > 0.002 {
        let filled = Rect::from_min_size(rail.min, vec2(rail.width() * prog, th));
        p.rect_filled(filled, th * 0.5, fg_primary);
    }
    if dragging {
        p.circle_filled(pos2(rail.min.x + rail.width() * prog, rail.center().y), 6.5, fg_primary);
    }

    let time_y = scrub_r.max.y + 9.0;
    p.text(
        pos2(scrub_r.min.x, time_y),
        Align2::LEFT_CENTER,
        tokens::format_time(status.position_sec),
        FontId::proportional(11.5),
        fg_muted,
    );
    let right_time = if show_remaining_time && status.duration_sec > 0.0 {
        format!("-{}", tokens::format_time((status.duration_sec - status.position_sec).max(0.0)))
    } else {
        tokens::format_time(status.duration_sec)
    };
    let tr_rect = Rect::from_min_size(pos2(scrub_r.max.x - 64.0, time_y - 12.0), vec2(64.0, 24.0));
    if ui.interact(tr_rect, Id::new("mob3_np_rem"), Sense::click()).clicked() {
        out.toggle_remaining_time = true;
    }
    p.text(pos2(scrub_r.max.x, time_y), Align2::RIGHT_CENTER, right_time, FontId::proportional(11.5), fg_muted);

    y += scrub_h + 6.0;

    let trans_r = Rect::from_min_size(pos2(screen.min.x + PAD_X, y), vec2(inner_w, transport_h));
    let cx = trans_r.center().x;
    let cy = trans_r.center().y;

    let shuf_r = Rect::from_center_size(pos2(trans_r.min.x + 22.0, cy), vec2(44.0, 44.0));
    let prev_r = Rect::from_center_size(pos2(cx - 82.0, cy), vec2(52.0, 52.0));
    let play_r = Rect::from_center_size(pos2(cx, cy), vec2(70.0, 70.0));
    let next_r = Rect::from_center_size(pos2(cx + 82.0, cy), vec2(52.0, 52.0));
    let rep_r = Rect::from_center_size(pos2(trans_r.max.x - 22.0, cy), vec2(44.0, 44.0));

    let shuf_resp = ui.interact(shuf_r, Id::new("mob3_np_shuf"), Sense::click());
    let prev_resp = ui.interact(prev_r, Id::new("mob3_np_prev"), Sense::click());
    let play_resp = ui.interact(play_r, Id::new("mob3_np_play"), Sense::click());
    let next_resp = ui.interact(next_r, Id::new("mob3_np_next"), Sense::click());
    let rep_resp = ui.interact(rep_r, Id::new("mob3_np_rep"), Sense::click());

    let shuf_on = audio.is_shuffle();
    icons::draw(p, shuf_r.center(), 19.0, MobIcon::Shuffle, if shuf_on { t.accent } else { fg_secondary });
    if shuf_on {
        p.circle_filled(pos2(shuf_r.center().x, shuf_r.max.y - 4.0), 2.3, t.accent);
    }
    if shuf_resp.clicked() {
        audio.toggle_shuffle();
    }

    let psc_prev = tokens::press_scale(ui, Id::new("mob3_np_ps"), prev_resp.is_pointer_button_down_on(), t);
    icons::draw(p, prev_r.center(), 24.0 * psc_prev, MobIcon::Prev, fg_primary);
    if prev_resp.clicked() {
        out.prev_next = Some(false);
    }

    let morph = ui.ctx().animate_bool_with_time(Id::new("mob3_play_morph"), is_playing, t.anim_time(0.22));
    let psc = tokens::press_scale(ui, Id::new("mob3_np_pp"), play_resp.is_pointer_button_down_on(), t);
    let draw_play = Rect::from_center_size(play_r.center(), play_r.size() * psc);
    let play_round = 20.0 + morph * 15.0;
    p.rect_filled(draw_play, play_round, fg_primary);
    icons::draw(
        p,
        draw_play.center(),
        25.0 * psc,
        if is_playing { MobIcon::Pause } else { MobIcon::Play },
        bot_bg,
    );
    if play_resp.clicked() {
        audio.toggle_play();
    }

    let psc_next = tokens::press_scale(ui, Id::new("mob3_np_ns"), next_resp.is_pointer_button_down_on(), t);
    icons::draw(p, next_r.center(), 24.0 * psc_next, MobIcon::Next, fg_primary);
    if next_resp.clicked() {
        out.prev_next = Some(true);
    }

    let rep_on = audio.is_repeat();
    icons::draw(p, rep_r.center(), 19.0, MobIcon::Repeat, if rep_on { t.accent } else { fg_secondary });
    if rep_on {
        p.circle_filled(pos2(rep_r.center().x, rep_r.max.y - 4.0), 2.3, t.accent);
    }
    if rep_resp.clicked() {
        audio.toggle_repeat();
    }

    y += transport_h + 6.0;

    let is_muted = status.volume <= 0.001;
    if vol_open {
        let vr = Rect::from_min_size(pos2(screen.min.x + PAD_X, y), vec2(inner_w, 34.0));
        let mute_r = Rect::from_min_size(vr.min, vec2(34.0, 34.0));
        if ui.interact(mute_r, Id::new("mob3_np_mute"), Sense::click()).clicked() {
            audio.toggle_mute();
        }
        icons::draw(p, mute_r.center(), 16.5, if is_muted { MobIcon::SpeakerMute } else { MobIcon::Speaker }, fg_secondary);
        let slider_r = Rect::from_min_max(pos2(mute_r.max.x + 10.0, vr.min.y), pos2(vr.max.x - 42.0, vr.max.y));
        let vresp = ui.interact(slider_r, Id::new("mob3_np_vsl"), Sense::click_and_drag());
        let mut vol = status.volume.clamp(0.0, 1.0);
        if vresp.dragged() {
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_slider_drag"), true));
        }
        if vresp.clicked() || vresp.dragged() {
            if let Some(ptr) = vresp.interact_pointer_pos() {
                vol = ((ptr.x - slider_r.min.x) / slider_r.width().max(1.0)).clamp(0.0, 1.0);
                audio.set_volume(vol);
            }
        }
        let vrail = Rect::from_center_size(slider_r.center(), vec2(slider_r.width(), 4.0));
        p.rect_filled(vrail, 2.0, track_bg);
        p.rect_filled(Rect::from_min_size(vrail.min, vec2(vrail.width() * vol, 4.0)), 2.0, fg_primary);
        p.text(
            pos2(vr.max.x, vr.center().y),
            Align2::RIGHT_CENTER,
            format!("{}%", (vol * 100.0).round() as u32),
            FontId::proportional(11.5),
            fg_muted,
        );
        y += vol_h;
    }

    let util_r = Rect::from_min_size(pos2(screen.min.x + PAD_X, y), vec2(inner_w, util_h));
    let cols = 5.0;
    let cw = util_r.width() / cols;
    let items = [
        (MobIcon::Lyrics, is_lyrics),
        (MobIcon::Console, audio_fx_active),
        (MobIcon::Disc, false),
        (MobIcon::Queue, false),
        (if is_muted { MobIcon::SpeakerMute } else { MobIcon::Speaker }, vol_open),
    ];
    for (i, &(ic, act)) in items.iter().enumerate() {
        let r = Rect::from_center_size(pos2(util_r.min.x + (i as f32 + 0.5) * cw, util_r.center().y), vec2(44.0, 42.0));
        let resp = ui.interact(r, Id::new(("mob3_np_u", i)), Sense::click());
        if act {
            p.rect_filled(r.shrink(3.0), 12.0, if t.is_light { t.accent_soft } else { Color32::from_white_alpha(26) });
        }
        icons::draw(p, r.center(), 18.5, ic, if act { t.accent } else { fg_secondary });
        if resp.clicked() {
            match i {
                0 => *mode = if is_lyrics { FullscreenMode::Vinyl } else { FullscreenMode::Lyrics },
                1 => out.open_audio_fx = true,
                2 => ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_req_open_cast"), true)),
                3 => out.open_queue = true,
                _ => vol_open = !vol_open,
            }
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(vol_open_id, vol_open));

    render_mobile_np_options_sheet(
        ui.ctx(),
        &mut opts_open,
        t,
        appearance,
        &mut out,
        is_fullscreen,
        &status,
        lyric_offset_sec,
    );

    ui.ctx().data_mut(|d| d.insert_temp(opts_open_id, opts_open));
    out
}

#[allow(clippy::too_many_arguments)]
fn render_mobile_np_options_sheet(
    ctx: &egui::Context,
    opts_open: &mut bool,
    t: &MobileTheme,
    _appearance: &mut PlayerAppearance,
    out: &mut NowPlayingResult,
    is_fullscreen: &mut bool,
    status: &uphold_audio::AudioStatus,
    lyric_offset_sec: &mut f64,
) {
    sheets::render_bottom_sheet(ctx, "np_opts_sheet", opts_open, 0.64, t, |ui, w, close| {
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            ui.label(egui::RichText::new(crate::i18n::t("Track & Lyrics Options")).family(widgets::bold()).size(20.0).color(t.text_primary));
        });
        ui.add_space(14.0);

        tokens::eyebrow(ui, "Lyric sync offset", t);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let bw = ((w - 16.0) / 3.0).max(80.0);
            if tokens::secondary_button(ui, "m3lo_m", "-0.5s", None, bw, 40.0, t).clicked() {
                *lyric_offset_sec = (*lyric_offset_sec - 0.5).clamp(-15.0, 15.0);
            }
            ui.add_space(8.0);
            let lbl = if lyric_offset_sec.abs() < 0.05 {
                "Reset (0s)".to_string()
            } else {
                format!("{:+.1}s", *lyric_offset_sec)
            };
            if tokens::primary_button(ui, "m3lo_r", &lbl, None, bw, 40.0, t).clicked() {
                *lyric_offset_sec = 0.0;
            }
            ui.add_space(8.0);
            if tokens::secondary_button(ui, "m3lo_p", "+0.5s", None, bw, 40.0, t).clicked() {
                *lyric_offset_sec = (*lyric_offset_sec + 0.5).clamp(-15.0, 15.0);
            }
        });

        ui.add_space(12.0);
        if sheets::sheet_action_row(ui, "m3no_wlyr", w, MobIcon::Lyrics, crate::i18n::t("Wrong Lyrics?"), Some("Pick an alternate match from LRCLIB"), t.text_primary, t) {
            out.open_lyric_picker = true;
            *close = true;
        }
        if sheets::sheet_action_row(ui, "m3no_ilyr", w, MobIcon::Folder, crate::i18n::t("Import Lyrics"), Some("Pick a .lrc file from device"), t.text_primary, t) {
            out.import_lyrics = true;
            *close = true;
        }
        let rom_sub = if crate::views::fullscreen::active_romanize() {
            "Currently ON — tap to hide"
        } else {
            "Show Latin pronunciation for non-Latin lyrics"
        };
        if sheets::sheet_action_row(ui, "m3no_rom", w, MobIcon::Lyrics, "Read-Along Romanization", Some(rom_sub), t.text_primary, t) {
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_req_toggle_romanize"), true));
            *close = true;
        }
        if sheets::sheet_action_row(ui, "m3no_mv", w, MobIcon::Play, crate::i18n::t("Video Snippet"), Some(crate::i18n::t("Loop a softly blurred motion snippet behind lyrics")), t.text_primary, t) {
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_req_toggle_mv"), true));
            *close = true;
        }
        let shared_audio = AudioEngine::shared();
        let kar_sub = if shared_audio.is_karaoke() {
            "Currently ON — vocals reduced"
        } else {
            "Reduce vocals so you can sing along"
        };
        if sheets::sheet_action_row(ui, "m3no_kar", w, MobIcon::Mic, crate::i18n::t("Karaoke Mode"), Some(kar_sub), t.text_primary, t) {
            shared_audio.set_karaoke(!shared_audio.is_karaoke());
            *close = true;
        }
        if sheets::sheet_action_row(ui, "m3no_cast", w, MobIcon::Console, crate::i18n::t("Audio Output & Speakers"), Some("Switch Bluetooth/Speaker or cast to DLNA/AirPlay"), t.text_primary, t) {
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_req_open_cast"), true));
            *close = true;
        }
        if sheets::sheet_action_row(ui, "m3no_waud", w, MobIcon::Console, "Wrong Audio Source?", Some("Re-pick the streaming audio source"), t.text_primary, t) {
            out.open_audio_picker = true;
            *close = true;
        }
        if let Some(ref tr) = status.current_track {
            if sheets::sheet_action_row(ui, "m3no_art", w, MobIcon::Mic, "View Artist", Some(&tr.artist), t.text_primary, t) {
                out.open_artist = Some(tr.artist.clone());
                *is_fullscreen = false;
                *close = true;
            }
            if sheets::sheet_action_row(ui, "m3no_pl", w, MobIcon::Plus, "Add to Playlist & More", None, t.text_primary, t) {
                out.open_more_track = Some(tr.clone());
                *close = true;
            }
            if sheets::sheet_action_row(ui, "m3no_cp", w, MobIcon::Note, "Copy Track Info", None, t.text_primary, t) {
                ui.ctx().copy_text(format!("{} - {}", tr.artist, tr.title));
                *close = true;
            }
        }
    });
}
