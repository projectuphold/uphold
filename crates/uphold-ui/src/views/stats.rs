use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::models::Track;
use uphold_db::ListeningStats;
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets;

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    Color32::from_rgba_unmultiplied(
        (ar as f32 + (br as f32 - ar as f32) * t).round() as u8,
        (ag as f32 + (bg as f32 - ag as f32) * t).round() as u8,
        (ab as f32 + (bb as f32 - ab as f32) * t).round() as u8,
        (aa as f32 + (ba as f32 - aa as f32) * t).round() as u8,
    )
}

fn is_light_palette(palette: &ThemePalette) -> bool {
    let [r, g, b, _] = palette.bg_card.to_array();
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) > 140.0
}

fn shift_accent(c: Color32, deg: f32, lum_delta: f32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let rad = deg.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let k: f32 = 1.0 / 3.0;
    let s = k.sqrt();
    let m00 = cos_a + (1.0 - cos_a) * k;
    let m01 = k * (1.0 - cos_a) - s * sin_a;
    let m02 = k * (1.0 - cos_a) + s * sin_a;
    let m10 = k * (1.0 - cos_a) + s * sin_a;
    let m11 = cos_a + k * (1.0 - cos_a);
    let m12 = k * (1.0 - cos_a) - s * sin_a;
    let m20 = k * (1.0 - cos_a) - s * sin_a;
    let m21 = k * (1.0 - cos_a) + s * sin_a;
    let m22 = cos_a + k * (1.0 - cos_a);
    let nr = (rf * m00 + gf * m01 + bf * m02 + lum_delta).clamp(0.0, 1.0);
    let ng = (rf * m10 + gf * m11 + bf * m12 + lum_delta).clamp(0.0, 1.0);
    let nb = (rf * m20 + gf * m21 + bf * m22 + lum_delta).clamp(0.0, 1.0);
    Color32::from_rgb((nr * 255.0) as u8, (ng * 255.0) as u8, (nb * 255.0) as u8)
}

fn slide_gradient(palette: &ThemePalette, slide_idx: usize) -> (Color32, Color32, Color32) {
    let light = is_light_palette(palette);
    let base = palette.bg_card;
    let surf = palette.bg_surface;
    let acc = palette.accent;
    let (hue_a, hue_b, lum_b) = match slide_idx {
        0 => (0.0, 22.0, 0.04),
        1 => (-18.0, 16.0, 0.02),
        2 => (16.0, -22.0, 0.05),
        3 => (-12.0, 28.0, -0.02),
        4 => (28.0, -18.0, 0.03),
        _ => (24.0, -14.0, 0.04),
    };
    let acc_a = shift_accent(acc, hue_a, 0.0);
    let acc_b = shift_accent(acc, hue_b, lum_b);
    if light {
        (mix_color(base, acc_a, 0.12), mix_color(surf, acc_b, 0.16), acc_b)
    } else {
        (mix_color(base, acc_a, 0.22), mix_color(surf, acc_b, 0.26), acc_b)
    }
}

fn format_duration_mmss(secs: f64) -> String {
    let s = secs.round().max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn format_peak_hour(hour: Option<u8>) -> (String, &'static str) {
    let Some(h) = hour else {
        return ("Anytime".to_string(), "Balanced Listener");
    };
    let (h12, ampm) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    let vibe = match h {
        0..=4 => "Late-Night Owl",
        5..=8 => "Early Bird",
        9..=11 => "Morning Groove",
        12..=16 => "Afternoon Flow",
        17..=20 => "Golden Hour",
        _ => "Night Listener",
    };
    (format!("{} {}", h12, ampm), vibe)
}

fn find_album_cover<'a>(
    album: &str,
    artist: &str,
    covers: &'a CoverManager,
    library_tracks: &[Track],
) -> Option<&'a egui::TextureHandle> {
    if let Some(tr) = library_tracks.iter().find(|t| {
        t.album.as_deref().map(|a| a.eq_ignore_ascii_case(album)).unwrap_or(false)
            && t.artist.eq_ignore_ascii_case(artist)
    }) {
        if let Some(tex) = covers.get_for_track(tr) {
            return Some(tex);
        }
    }
    covers.get_for_artist_name(artist, library_tracks)
}

fn listening_identity(stats: &ListeningStats) -> (&'static str, &'static str) {
    let top_plays = stats.top_tracks.first().map(|t| t.play_count).unwrap_or(0) as u64;
    let avg_plays = if stats.unique_tracks > 0 {
        stats.total_plays as f32 / stats.unique_tracks as f32
    } else {
        1.0
    };
    if top_plays >= 10 && avg_plays >= 3.0 {
        ("Obsessive Replay Architect", "When a track hits right, you lock it in and run it back.")
    } else if stats.unique_artists >= 15 {
        ("Sonic Explorer", "Always crate-digging across artists, moods, and fresh sounds.")
    } else {
        ("Curated Vibe Keeper", "Intentional rotation—no skips, pure hand-picked favorites.")
    }
}

fn draw_artist_avatar(
    ui: &mut Ui,
    rect: Rect,
    name: &str,
    covers: &CoverManager,
    library_tracks: &[Track],
    palette: &ThemePalette,
) {
    let rounding = rect.width() * 0.5;
    if let Some(tex) = covers.get_for_artist_name(name, library_tracks) {
        widgets::artwork(ui, rect, Some(tex), rounding, palette.bg_card);
    } else {
        ui.painter().circle_filled(rect.center(), rounding, widgets::with_alpha(palette.accent, 65));
        let initial = name.trim().chars().next().unwrap_or('♪').to_uppercase().to_string();
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial,
            FontId::new((rect.width() * 0.44).clamp(11.0, 20.0), widgets::bold()),
            palette.text_primary,
        );
    }
    ui.painter().circle_stroke(rect.center(), rounding, Stroke::new(1.0_f32, palette.border_light));
}

#[allow(clippy::too_many_arguments)]
pub fn render_encore_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    library_tracks: &[Track],
    covers: &CoverManager,
    exporting_card: bool,
    bottom_clearance: f32,
    on_play_track: &mut Option<Track>,
    on_open_artist: &mut Option<String>,
) -> Option<Rect> {
    let mut save_card_rect: Option<Rect> = None;
    let time = ui.input(|i| i.time);
    let slide_id = ui.id().with("encore_slide_idx");
    let anim_start_id = ui.id().with("encore_anim_start");
    let last_seen_id = ui.id().with("encore_last_seen");
    let auto_id = ui.id().with("encore_auto_play");
    let overview_id = ui.id().with("encore_overview");

    const TOTAL_SLIDES: usize = 6;
    const SLIDE_DUR: f64 = 6.5;

    let (mut slide_idx, mut anim_start, mut auto_play, mut show_overview) = ui.ctx().data_mut(|d| {
        let last_seen: Option<f64> = d.get_temp(last_seen_id);
        let freshly_entered = last_seen.map(|t| (time - t) > 1.5 || time < t).unwrap_or(true);
        let mut s_idx: usize = d.get_temp(slide_id).unwrap_or(0);
        if s_idx >= TOTAL_SLIDES {
            s_idx = 0;
        }
        let a_start: f64 = if freshly_entered {
            s_idx = 0;
            d.insert_temp(slide_id, s_idx);
            d.insert_temp(anim_start_id, time);
            time
        } else if let Some(t) = d.get_temp::<f64>(anim_start_id) {
            if time < t {
                d.insert_temp(anim_start_id, time);
                time
            } else {
                t
            }
        } else {
            d.insert_temp(anim_start_id, time);
            time
        };
        d.insert_temp(last_seen_id, time);
        let a_play: bool = d.get_temp(auto_id).unwrap_or(true);
        let ov: bool = d.get_temp(overview_id).unwrap_or(false);
        (s_idx, a_start, a_play, ov)
    });

    let avail = ui.available_rect_before_wrap();
    let is_compact = avail.width() < 600.0;
    let h_pad = if is_compact { 14.0 } else { 20.0 };
    let light = is_light_palette(palette);

    if stats.total_plays == 0 {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t("Your UPHOLD Encore"))
                        .family(widgets::bold())
                        .size(if is_compact { 22.0 } else { 28.0 })
                        .color(palette.text_primary),
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Play a few songs first and your listening story will appear here.")
                        .size(14.0)
                        .color(palette.text_secondary),
                );
            });
            ui.add_space(bottom_clearance + 24.0);
        });
        return None;
    }

    if !show_overview && auto_play && !exporting_card {
        let elapsed = time - anim_start;
        if elapsed >= SLIDE_DUR {
            slide_idx = (slide_idx + 1) % TOTAL_SLIDES;
            anim_start = time;
            ui.ctx().data_mut(|d| {
                d.insert_temp(slide_id, slide_idx);
                d.insert_temp(anim_start_id, anim_start);
            });
        }
        ui.ctx().request_repaint();
    }

    let elapsed = (time - anim_start).max(0.0) as f32;
    let enter_t = (elapsed / 0.55).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - enter_t).powi(3);
    if enter_t < 0.999 {
        ui.ctx().request_repaint();
    }

    let mut save_clicked = false;
    let pulse = (time * 1.3).sin() as f32 * 0.12 + 0.88;
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.25, full.min.y - 40.0),
        full.width().max(600.0) * 0.6 * pulse,
        widgets::with_alpha(palette.accent, (if light { 26.0 } else { 46.0 } * pulse) as u8),
    );

    let cur_w = ui.available_width().max(260.0);
    ui.add_space(if is_compact { 4.0 } else { 12.0 });
    if is_compact {
        ui.horizontal(|ui| {
            ui.add_space(h_pad);
            ui.horizontal(|ui| {
                ui.set_width((cur_w - h_pad * 2.0).max(200.0));
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t("Encore"))
                        .family(widgets::bold())
                        .size(21.0)
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode_label = if show_overview { "Story" } else { "Summary" };
                    if widgets::pill_button(
                        ui,
                        ui.id().with("encore_mode_btn"),
                        mode_label,
                        vec2(76.0, 28.0),
                        14.0,
                        palette.bg_card,
                        palette.text_primary,
                        palette.accent,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        show_overview = !show_overview;
                        anim_start = time;
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(overview_id, show_overview);
                            d.insert_temp(anim_start_id, anim_start);
                        });
                    }
                    if !show_overview {
                        if slide_idx == TOTAL_SLIDES - 1 {
                            if widgets::pill_button(
                                ui,
                                ui.id().with("encore_save_png_btn"),
                                "Save",
                                vec2(56.0, 28.0),
                                14.0,
                                palette.bg_card,
                                palette.text_primary,
                                palette.accent,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                save_clicked = true;
                            }
                        }
                        let auto_label = if auto_play { "Pause" } else { "Auto" };
                        if widgets::pill_button(
                            ui,
                            ui.id().with("encore_auto_btn"),
                            auto_label,
                            vec2(62.0, 28.0),
                            14.0,
                            widgets::with_alpha(palette.accent, 215),
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                        {
                            auto_play = !auto_play;
                            anim_start = time;
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(auto_id, auto_play);
                                d.insert_temp(anim_start_id, anim_start);
                            });
                        }
                    }
                });
            });
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_space(h_pad);
            ui.horizontal(|ui| {
                ui.set_width((cur_w - h_pad * 2.0).max(200.0));
                ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                ui.label(
                    egui::RichText::new("UPHOLD Encore")
                        .family(widgets::bold())
                        .size(26.0)
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode_label = if show_overview { "Story Mode" } else { "Full Summary" };
                    if widgets::pill_button(
                        ui,
                        ui.id().with("encore_mode_btn"),
                        mode_label,
                        vec2(108.0, 30.0),
                        15.0,
                        palette.bg_card,
                        palette.text_primary,
                        palette.accent,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        show_overview = !show_overview;
                        anim_start = time;
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(overview_id, show_overview);
                            d.insert_temp(anim_start_id, anim_start);
                        });
                    }
                    if !show_overview {
                        if slide_idx == TOTAL_SLIDES - 1 {
                            if widgets::pill_button(
                                ui,
                                ui.id().with("encore_save_png_btn"),
                                "Save PNG",
                                vec2(92.0, 30.0),
                                15.0,
                                palette.bg_card,
                                palette.text_primary,
                                palette.accent,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                save_clicked = true;
                            }
                        }
                        let auto_label = if auto_play { "Pause Story" } else { "Play Story" };
                        if widgets::pill_button(
                            ui,
                            ui.id().with("encore_auto_btn"),
                            auto_label,
                            vec2(98.0, 30.0),
                            15.0,
                            widgets::with_alpha(palette.accent, 210),
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                        {
                            auto_play = !auto_play;
                            anim_start = time;
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(auto_id, auto_play);
                                d.insert_temp(anim_start_id, anim_start);
                            });
                        }
                    }
                });
            });
        });
    }

    ui.add_space(if is_compact { 6.0 } else { 10.0 });

    if show_overview {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            render_overview_grid(
                ui,
                palette,
                stats,
                library_tracks,
                covers,
                is_compact,
                h_pad,
                on_play_track,
                on_open_artist,
            );
            ui.add_space(bottom_clearance + 28.0);
        });
        return None;
    }

    let max_w = (cur_w - h_pad * 2.0).max(250.0);
    let card_w = if is_compact {
        max_w
    } else {
        (max_w * 0.96).clamp(250.0, 1440.0).min(max_w)
    };
    let visible_bottom = avail.max.y - bottom_clearance;
    let rem_h = (visible_bottom - ui.cursor().min.y - 10.0).max(280.0);
    let (card_h, top_pad) = if is_compact {
        (rem_h.clamp(290.0, 680.0), 2.0)
    } else {
        let ch = (rem_h * 0.96).clamp(380.0, 880.0).min(rem_h);
        let tp = ((rem_h - ch) * 0.35).max(2.0);
        (ch, tp)
    };
    let scale = ((card_h / 520.0).min(card_w / 620.0)).clamp(0.72, 1.45);
    let rounding = palette.corner_radius.max(16.0);

    ui.add_space(top_pad);

    ui.horizontal(|ui| {
        let pad = ((ui.available_width() - card_w) * 0.5).max(h_pad);
        ui.add_space(pad);
        let (card_rect, _) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::hover());
        if save_clicked {
            save_card_rect = Some(card_rect);
        }
        let p = ui.painter().with_clip_rect(card_rect);

        let (c1, c2, orb2_col) = slide_gradient(palette, slide_idx);
        widgets::rounded_gradient(&p, card_rect, rounding, c1, c2);

        let orb_alpha = if light { 38 } else { 70 };
        let orb1_x = card_rect.min.x + card_rect.width() * (0.25 + 0.12 * (time as f32 * 0.6).sin());
        let orb1_y = card_rect.min.y + card_rect.height() * (0.30 + 0.10 * (time as f32 * 0.45).cos());
        widgets::radial_glow(&p, pos2(orb1_x, orb1_y), card_w * 0.36, widgets::with_alpha(palette.accent, orb_alpha));

        let orb2_x = card_rect.min.x + card_rect.width() * (0.78 - 0.10 * (time as f32 * 0.5).cos());
        let orb2_y = card_rect.min.y + card_rect.height() * (0.72 + 0.08 * (time as f32 * 0.7).sin());
        widgets::radial_glow(&p, pos2(orb2_x, orb2_y), card_w * 0.32, widgets::with_alpha(orb2_col, orb_alpha));

        if !exporting_card && !stats.top_tracks.is_empty() {
            ui.ctx().request_repaint();
            let mosaic_p = p.with_clip_rect(card_rect);
            let slots = [
                (0.14_f32, 0.22_f32, 0.45_f32, 54.0_f32),
                (0.86_f32, 0.24_f32, -0.38_f32, 48.0_f32),
                (0.16_f32, 0.78_f32, 0.52_f32, 50.0_f32),
                (0.84_f32, 0.76_f32, -0.44_f32, 56.0_f32),
            ];
            for (i, (fx, fy, spd, base_sz)) in slots.iter().enumerate() {
                if let Some(tr) = stats.top_tracks.get(i % stats.top_tracks.len()) {
                    if let Some(tex) = covers.get_for_track(tr) {
                        let sz = base_sz * scale * (0.85 + 0.15 * ease);
                        let dx = (time as f32 * *spd + i as f32 * 1.4).sin() * 14.0 * scale;
                        let dy = (time as f32 * (*spd * 0.8) + i as f32 * 0.9).cos() * 12.0 * scale;
                        let cr = Rect::from_center_size(
                            pos2(card_rect.min.x + card_rect.width() * fx + dx, card_rect.min.y + card_rect.height() * fy + dy),
                            vec2(sz, sz),
                        );
                        mosaic_p.image(
                            tex.id(),
                            cr,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::from_white_alpha(if light { 26 } else { 34 }),
                        );
                    }
                }
            }
            let ring_r = card_w.min(card_h) * (0.34 + 0.03 * (time as f32 * 1.4).sin());
            mosaic_p.circle_stroke(card_rect.center(), ring_r, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 22)));
            mosaic_p.circle_stroke(card_rect.center(), ring_r * 1.24, Stroke::new(1.0_f32, widgets::with_alpha(orb2_col, 16)));
        }

        p.rect_stroke(card_rect, rounding, Stroke::new(1.2_f32, palette.border_light));

        if !exporting_card {
            let bar_pad = (22.0 * scale).max(14.0);
            let bar_gap = 6.0;
            let bar_w = ((card_w - bar_pad * 2.0 - bar_gap * (TOTAL_SLIDES as f32 - 1.0)) / TOTAL_SLIDES as f32).max(12.0);
            let track_col = if light {
                widgets::with_alpha(palette.text_primary, 45)
            } else {
                Color32::from_white_alpha(45)
            };
            let fill_col = if light { palette.accent } else { Color32::WHITE };

            for i in 0..TOTAL_SLIDES {
                let bx = card_rect.min.x + bar_pad + i as f32 * (bar_w + bar_gap);
                let br = Rect::from_min_size(pos2(bx, card_rect.min.y + 15.0), vec2(bar_w, 3.5));
                p.rect_filled(br, 2.0, track_col);
                let fill_frac = if i < slide_idx {
                    1.0
                } else if i == slide_idx {
                    if auto_play { (elapsed / SLIDE_DUR as f32).clamp(0.0, 1.0) } else { 1.0 }
                } else {
                    0.0
                };
                if fill_frac > 0.0 {
                    p.rect_filled(
                        Rect::from_min_size(br.min, vec2(bar_w * fill_frac, 3.5)),
                        2.0,
                        fill_col,
                    );
                }
                let seg_resp = ui.interact(br.expand2(vec2(0.0, 8.0)), ui.id().with(("encore_seg", i)), Sense::click());
                if seg_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    slide_idx = i;
                    anim_start = time;
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(slide_id, slide_idx);
                        d.insert_temp(anim_start_id, anim_start);
                    });
                }
            }
        }

        let inner_pad = (24.0 * scale).clamp(14.0, 36.0);
        let top_inset = if exporting_card { 22.0 } else { 30.0 };
        let content_rect = Rect::from_min_max(
            pos2(card_rect.min.x + inner_pad, card_rect.min.y + top_inset),
            pos2(card_rect.max.x - inner_pad, card_rect.max.y - 50.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        match slide_idx {
            0 => render_slide_totals(&mut child, palette, stats, covers, ease, scale, light),
            1 => render_slide_top_one(&mut child, palette, stats, covers, ease, scale, light, on_play_track),
            2 => render_slide_artists(&mut child, palette, stats, library_tracks, covers, ease, scale, light, on_open_artist),
            3 => render_slide_tracks(&mut child, palette, stats, covers, ease, scale, light, on_play_track),
            4 => render_slide_deep_insights(&mut child, palette, stats, library_tracks, covers, ease, scale, light),
            _ => render_slide_overall_poster(&mut child, palette, stats, library_tracks, covers, ease, scale, light, on_play_track, on_open_artist),
        }

        let nav_y = card_rect.max.y - 24.0;
        if exporting_card {
            p.text(
                pos2(card_rect.center().x, nav_y),
                Align2::CENTER_CENTER,
                "UPHOLD ENCORE  ·  upld.top",
                FontId::new((13.0 * scale).clamp(11.0, 16.0), widgets::semibold()),
                palette.text_secondary,
            );
        } else {
            let nav_w = (84.0 * scale).clamp(68.0, 108.0);
            let nav_inset = nav_w * 0.5 + inner_pad;
            let prev_rect = Rect::from_center_size(pos2(card_rect.min.x + nav_inset, nav_y), vec2(nav_w, 30.0));
            let next_rect = Rect::from_center_size(pos2(card_rect.max.x - nav_inset, nav_y), vec2(nav_w, 30.0));
            let prev_r = ui.interact(prev_rect, ui.id().with("encore_prev"), Sense::click());
            let next_r = ui.interact(next_rect, ui.id().with("encore_next"), Sense::click());

            let btn_idle = if light {
                widgets::with_alpha(palette.text_primary, 18)
            } else {
                Color32::from_white_alpha(22)
            };
            let btn_hover = if light {
                widgets::with_alpha(palette.text_primary, 36)
            } else {
                Color32::from_white_alpha(45)
            };
            p.rect_filled(prev_rect, 15.0, if prev_r.hovered() { btn_hover } else { btn_idle });
            p.rect_filled(next_rect, 15.0, if next_r.hovered() { btn_hover } else { btn_idle });
            p.text(prev_rect.center(), Align2::CENTER_CENTER, "← Prev", FontId::new(12.0, widgets::semibold()), palette.text_primary);
            p.text(next_rect.center(), Align2::CENTER_CENTER, "Next →", FontId::new(12.0, widgets::semibold()), palette.text_primary);
            p.text(
                pos2(card_rect.center().x, nav_y),
                Align2::CENTER_CENTER,
                format!("{} / {}", slide_idx + 1, TOTAL_SLIDES),
                FontId::proportional(12.0),
                palette.text_secondary,
            );
            if prev_r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                slide_idx = if slide_idx == 0 { TOTAL_SLIDES - 1 } else { slide_idx - 1 };
                anim_start = time;
                ui.ctx().data_mut(|d| {
                    d.insert_temp(slide_id, slide_idx);
                    d.insert_temp(anim_start_id, anim_start);
                });
            }
            if next_r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                slide_idx = (slide_idx + 1) % TOTAL_SLIDES;
                anim_start = time;
                ui.ctx().data_mut(|d| {
                    d.insert_temp(slide_id, slide_idx);
                    d.insert_temp(anim_start_id, anim_start);
                });
            }
        }
    });
    save_card_rect
}

fn render_slide_totals(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
) {
    let target_mins = stats.total_minutes.round().max(1.0);
    let mins = (target_mins * ease as f64).round() as u64;
    let plays = ((stats.total_plays as f32) * ease).round() as u64;
    let time = ui.input(|i| i.time) as f32;
    let avail_h = ui.available_height();
    ui.add_space(((avail_h - 290.0 * scale) * 0.36).max(8.0));
    ui.vertical_centered(|ui| {
        let strip_count = stats.top_tracks.len().min(4);
        if strip_count > 0 {
            let cov_sz = (40.0 * scale).clamp(28.0, 52.0);
            let step = cov_sz * 0.72;
            let total_strip_w = cov_sz + step * (strip_count.saturating_sub(1) as f32);
            let (strip_r, _) = ui.allocate_exact_size(vec2(total_strip_w, cov_sz + 8.0), Sense::hover());
            for (idx, tr) in stats.top_tracks.iter().take(strip_count).enumerate() {
                let bob = ((time * 2.2 + idx as f32 * 0.9).sin()) * 3.0 * scale;
                let cr = Rect::from_min_size(
                    pos2(strip_r.min.x + idx as f32 * step, strip_r.min.y + 4.0 + bob),
                    vec2(cov_sz, cov_sz),
                );
                ui.painter().rect_filled(cr.expand(1.5), 9.0, palette.bg_base);
                widgets::artwork(ui, cr, covers.get_for_track(tr), 8.0, palette.bg_card);
            }
            ui.add_space(10.0 * scale);
        }
        let (persona_title, _) = listening_identity(stats);
        ui.label(
            egui::RichText::new(format!("YOUR LISTENING ERA  ·  {}", persona_title.to_uppercase()))
                .family(widgets::semibold())
                .size((12.5 * scale).clamp(10.5, 15.5))
                .color(palette.accent),
        );
        ui.add_space(10.0 * scale);
        ui.label(
            egui::RichText::new(format!("{}", mins.max(1)))
                .family(widgets::bold())
                .size((76.0 * scale).clamp(44.0, 108.0))
                .color(palette.text_primary),
        );
        let sub_line = if stats.total_hours >= 1.0 {
            format!("minutes of music ({:.1} hrs)", stats.total_hours)
        } else {
            "minutes of music played".to_string()
        };
        ui.label(
            egui::RichText::new(sub_line)
                .family(widgets::semibold())
                .size((18.0 * scale).clamp(13.5, 24.0))
                .color(palette.text_primary),
        );
        ui.add_space(16.0 * scale);
        ui.label(
            egui::RichText::new(format!(
                "{} total plays  ·  {} tracks  ·  {} artists",
                plays, stats.unique_tracks, stats.unique_artists
            ))
            .size((13.5 * scale).clamp(11.0, 17.5))
            .color(palette.text_secondary),
        );
        ui.add_space(14.0 * scale);
        let pill_bg = if light {
            widgets::with_alpha(palette.bg_base, 170)
        } else {
            widgets::with_alpha(palette.bg_base, 125)
        };
        let discovery_pct = if stats.total_plays > 0 {
            ((stats.unique_tracks as f32 / stats.total_plays as f32) * 100.0).clamp(1.0, 100.0).round() as u32
        } else {
            100
        };
        let top_art_share = stats
            .top_artists
            .first()
            .filter(|_| stats.total_plays > 0)
            .map(|a| ((a.1 as f32 / stats.total_plays as f32) * 100.0).round() as u32)
            .unwrap_or(0);
        let pills = [
            format!("Replay {:.1}x", stats.avg_plays_per_track.max(1.0)),
            format!("Discovery {}%", discovery_pct),
            if top_art_share > 0 {
                format!("Top Artist {}%", top_art_share)
            } else {
                format!("Avg {}", format_duration_mmss(stats.avg_track_duration_sec))
            },
            format!("{} liked", stats.liked_count),
        ];
        let font_sz = (11.5 * scale).clamp(10.0, 14.0);
        let font = FontId::new(font_sz, widgets::semibold());
        let gap = 8.0;
        let pad_x = 20.0;
        let pill_widths: Vec<f32> = pills
            .iter()
            .map(|txt| ui.painter().layout_no_wrap(txt.clone(), font.clone(), palette.text_primary).size().x + pad_x)
            .collect();
        let total_pills_w: f32 = pill_widths.iter().sum::<f32>() + gap * (pills.len().saturating_sub(1) as f32);
        let row_h = (font_sz + 14.0).clamp(24.0, 34.0);
        ui.horizontal(|ui| {
            let lead = ((ui.available_width() - total_pills_w) * 0.5).max(0.0);
            if lead > 0.5 {
                ui.add_space(lead);
            }
            ui.spacing_mut().item_spacing.x = gap;
            for (txt, pw) in pills.iter().zip(pill_widths.iter()) {
                let (r, _) = ui.allocate_exact_size(vec2(*pw, row_h), Sense::hover());
                ui.painter().rect_filled(r, 12.0, pill_bg);
                ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, palette.border_light));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, txt, font.clone(), palette.text_primary);
            }
        });
    });
}

fn render_slide_top_one(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
    on_play_track: &mut Option<Track>,
) {
    let Some(top) = stats.top_tracks.first() else {
        ui.add_space(40.0 * scale);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("No top track yet").size(15.0).color(palette.text_secondary));
        });
        return;
    };
    let avail_h = ui.available_height();
    let art_sz = (158.0 * scale).clamp(84.0, (avail_h * 0.39).clamp(92.0, 230.0)) * (0.85 + 0.15 * ease);
    ui.add_space(((avail_h - art_sz - 160.0 * scale) * 0.36).max(4.0));
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(crate::i18n::t("YOUR #1 OBSESSION"))
                .family(widgets::semibold())
                .size((13.0 * scale).clamp(11.0, 16.0))
                .color(palette.accent),
        );
        ui.add_space(10.0 * scale);
        let (art_r, _) = ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::hover());
        let time = ui.input(|i| i.time) as f32;
        let vinyl_c = pos2(art_r.max.x + art_sz * 0.14 * ease, art_r.center().y);
        let vinyl_r = art_sz * 0.44;
        ui.painter().circle_filled(vinyl_c, vinyl_r, Color32::from_rgb(16, 17, 22));
        ui.painter().circle_stroke(vinyl_c, vinyl_r, Stroke::new(1.5_f32, Color32::from_white_alpha(38)));
        ui.painter().circle_stroke(vinyl_c, vinyl_r * 0.70, Stroke::new(1.0_f32, Color32::from_white_alpha(20)));
        ui.painter().circle_filled(vinyl_c, vinyl_r * 0.24, palette.accent);
        let spin_ang = time * 1.4;
        let groove_pt = pos2(vinyl_c.x + vinyl_r * 0.82 * spin_ang.cos(), vinyl_c.y + vinyl_r * 0.82 * spin_ang.sin());
        ui.painter().circle_filled(groove_pt, 2.2, Color32::from_white_alpha(130));
        widgets::radial_glow(
            ui.painter(),
            art_r.center(),
            art_sz * 0.72,
            widgets::with_alpha(palette.accent, if light { 55 } else { 90 }),
        );
        widgets::artwork(ui, art_r, covers.get_for_track(top), 16.0, palette.bg_card);
        ui.add_space(12.0 * scale);

        let max_title_w = (ui.available_width() - 16.0).max(120.0);
        let title_str = uphold_core::content_filter::maybe_censor(&top.title);
        let title_sz = (22.0 * scale).clamp(15.5, 30.0);
        let (t_rect, _) = ui.allocate_exact_size(vec2(max_title_w, title_sz + 8.0), Sense::hover());
        let mut t_galley = ui.painter().layout_no_wrap(
            title_str.as_ref().to_owned(),
            FontId::new(title_sz, widgets::bold()),
            palette.text_primary,
        );
        if t_galley.size().x > max_title_w {
            let mut chars: Vec<char> = title_str.chars().collect();
            while !chars.is_empty() {
                chars.pop();
                let s = chars.iter().collect::<String>().trim_end().to_owned() + "…";
                t_galley = ui.painter().layout_no_wrap(s, FontId::new(title_sz, widgets::bold()), palette.text_primary);
                if t_galley.size().x <= max_title_w {
                    break;
                }
            }
        }
        let tx = t_rect.center().x - t_galley.size().x * 0.5;
        ui.painter().galley(pos2(tx, t_rect.min.y), t_galley, palette.text_primary);

        ui.label(
            egui::RichText::new(uphold_core::content_filter::maybe_censor(&top.artist))
                .size((14.0 * scale).clamp(11.5, 18.0))
                .color(palette.text_secondary),
        );
        ui.add_space(5.0 * scale);
        let top_mins = (top.duration.max(30.0) * top.play_count as f64 / 60.0).round().max(1.0);
        let share_pct = if stats.total_plays > 0 {
            ((top.play_count as f32 / stats.total_plays as f32) * 100.0).round() as u32
        } else {
            0
        };
        ui.label(
            egui::RichText::new(format!("Played {} times  ·  {:.0}m listened  ·  {}% of plays", top.play_count, top_mins, share_pct))
                .family(widgets::semibold())
                .size((13.5 * scale).clamp(11.5, 17.0))
                .color(palette.accent),
        );
        ui.add_space(10.0 * scale);
        let btn_bg = if light { palette.accent } else { Color32::WHITE };
        let btn_fg = if light { Color32::WHITE } else { Color32::from_rgb(16, 16, 20) };
        if widgets::pill_button(
            ui,
            ui.id().with("encore_play_top1"),
            "▶  Play #1 Track",
            vec2((146.0 * scale).clamp(124.0, 180.0), (34.0 * scale).clamp(28.0, 42.0)),
            18.0,
            btn_bg,
            btn_fg,
            palette.accent,
            true,
            true,
        )
        .clicked()
        {
            *on_play_track = Some(top.clone());
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_slide_artists(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    library_tracks: &[Track],
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
    on_open_artist: &mut Option<String>,
) {
    ui.add_space(4.0 * scale);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(crate::i18n::t("YOUR TOP ARTISTS"))
                .family(widgets::semibold())
                .size((13.0 * scale).clamp(11.0, 16.0))
                .color(palette.accent),
        );
        if stats.top_artist_share_pct >= 1.0 {
            if let Some((top_name, _, _)) = stats.top_artists.first() {
                ui.label(
                    egui::RichText::new(format!(
                        "{} leads with {:.0}% of your plays",
                        top_name, stats.top_artist_share_pct
                    ))
                    .size((11.5 * scale).clamp(10.0, 14.0))
                    .color(palette.text_secondary),
                );
            }
        }
    });
    ui.add_space(10.0 * scale);

    if stats.top_artists.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("No artist stats yet").size(14.0).color(palette.text_secondary));
        });
        return;
    }

    let count = stats.top_artists.len().max(1) as f32;
    let avail_h = ui.available_height().max(150.0);
    let spacing_y = (6.0 * scale).clamp(3.0, 10.0);
    let row_h = ((avail_h - spacing_y * (count - 1.0)) / count).clamp(32.0, 92.0);
    ui.spacing_mut().item_spacing.y = spacing_y;
    let art_sz = (row_h - 12.0).clamp(24.0, 56.0);

    let max_plays = stats.top_artists.first().map(|a| a.1.max(1)).unwrap_or(1) as f32;
    for (idx, (name, plays, mins)) in stats.top_artists.iter().enumerate() {
        let w = ui.available_width();
        let (row, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
        let bar_box = row.shrink2(vec2(0.0, 3.0));
        let frac = ((*plays as f32 / max_plays) * ease).clamp(0.08, 1.0);
        let bar_r = Rect::from_min_size(bar_box.min, vec2(bar_box.width() * frac, bar_box.height()));
        let alpha = if idx == 0 {
            if light { 75 } else { 95 }
        } else if light {
            34
        } else {
            42
        };
        ui.painter().rect_filled(bar_r, 12.0, widgets::with_alpha(palette.accent, alpha));
        if resp.hovered() {
            ui.painter().rect_stroke(bar_box, 12.0, Stroke::new(1.1_f32, palette.border_light));
        }

        let av_r = Rect::from_min_size(pos2(row.min.x + 10.0, row.center().y - art_sz * 0.5), vec2(art_sz, art_sz));
        draw_artist_avatar(ui, av_r, name, covers, library_tracks, palette);

        let stats_text = format!("{} plays · {:.0}m", plays, mins);
        let stats_font = FontId::proportional((12.5 * scale).clamp(10.5, 15.0));
        let stats_galley = ui.painter().layout_no_wrap(stats_text, stats_font, palette.text_secondary);
        let stats_w = stats_galley.size().x;
        let stats_y = row.center().y - stats_galley.size().y * 0.5;
        ui.painter().galley(pos2(row.max.x - 14.0 - stats_w, stats_y), stats_galley, palette.text_secondary);

        let name_x = av_r.max.x + 12.0;
        let name_font = FontId::new((14.5 * scale).clamp(12.0, 18.0), widgets::bold());
        let name_str = format!("#{}  {}", idx + 1, name);
        let max_name_w = (row.max.x - name_x - stats_w - 24.0).max(40.0);
        let name_h = ui.painter().layout_no_wrap("Ay".to_string(), name_font.clone(), palette.text_primary).size().y;
        widgets::text_fit(
            ui.painter(),
            pos2(name_x, row.center().y - name_h * 0.5),
            max_name_w,
            &name_str,
            name_font,
            palette.text_primary,
        );

        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on_open_artist = Some(name.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_slide_tracks(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
    on_play_track: &mut Option<Track>,
) {
    ui.add_space(6.0 * scale);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("YOUR TOP TRACKS")
                .family(widgets::semibold())
                .size((13.0 * scale).clamp(11.0, 16.0))
                .color(palette.accent),
        );
    });
    ui.add_space(12.0 * scale);

    if stats.top_tracks.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("No track stats yet").size(14.0).color(palette.text_secondary));
        });
        return;
    }

    let count = stats.top_tracks.len().max(1) as f32;
    let avail_h = ui.available_height().max(150.0);
    let spacing_y = (6.0 * scale).clamp(3.0, 10.0);
    let row_h = ((avail_h - spacing_y * (count - 1.0)) / count).clamp(32.0, 92.0);
    ui.spacing_mut().item_spacing.y = spacing_y;
    let art_sz = (row_h - 12.0).clamp(24.0, 58.0);
    let fade_alpha = (ease * 255.0).clamp(0.0, 255.0) as u8;
    let title_col = widgets::with_alpha(palette.text_primary, fade_alpha);
    let sub_col = widgets::with_alpha(palette.text_secondary, fade_alpha);
    let hover_bg = if light {
        widgets::with_alpha(palette.text_primary, 14)
    } else {
        Color32::from_white_alpha(24)
    };

    for (idx, tr) in stats.top_tracks.iter().enumerate() {
        let w = ui.available_width();
        let (row, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(row, 10.0, hover_bg);
        }
        let art_r = Rect::from_min_size(pos2(row.min.x + 8.0, row.center().y - art_sz * 0.5), vec2(art_sz, art_sz));
        widgets::artwork(ui, art_r, covers.get_for_track(tr), 8.0, palette.bg_card);

        let badge_text = format!("{}x", tr.play_count);
        let badge_font = FontId::new((13.0 * scale).clamp(11.0, 16.0), widgets::bold());
        let badge_galley = p.layout_no_wrap(badge_text, badge_font, palette.accent);
        let badge_w = badge_galley.size().x;
        let badge_y = row.center().y - badge_galley.size().y * 0.5;
        p.galley(pos2(row.max.x - 12.0 - badge_w, badge_y), badge_galley, palette.accent);

        let title_x = art_r.max.x + 12.0;
        let max_tw = (row.max.x - title_x - badge_w - 22.0).max(40.0);
        let title_font = FontId::new((14.0 * scale).clamp(11.5, 17.5), widgets::semibold());
        let sub_font = FontId::proportional((12.0 * scale).clamp(10.0, 14.5));
        let title_h = p.layout_no_wrap("Ay".to_string(), title_font.clone(), title_col).size().y;
        let sub_h = p.layout_no_wrap("Ay".to_string(), sub_font.clone(), sub_col).size().y;
        let total_text_h = title_h + sub_h + 2.0;
        let text_top = row.center().y - total_text_h * 0.5;

        widgets::text_fit(
            p,
            pos2(title_x, text_top),
            max_tw,
            &format!("#{}  {}", idx + 1, tr.title),
            title_font,
            title_col,
        );
        widgets::text_fit(
            p,
            pos2(title_x, text_top + title_h + 2.0),
            max_tw,
            &tr.artist,
            sub_font,
            sub_col,
        );

        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on_play_track = Some(tr.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_slide_deep_insights(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    library_tracks: &[Track],
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
) {
    let total_w = ui.available_width();
    let stacked = total_w < 500.0;
    let tile_bg = if light {
        widgets::with_alpha(palette.bg_base, 175)
    } else {
        widgets::with_alpha(palette.bg_base, 130)
    };
    let fade_a = (ease * 255.0).clamp(0.0, 255.0) as u8;

    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("YOUR LISTENING DNA")
                .family(widgets::semibold())
                .size((12.5 * scale).clamp(10.5, 15.5))
                .color(palette.accent),
        );
    });
    ui.add_space((8.0 * scale).clamp(5.0, 12.0));

    let (peak_lbl, peak_vibe) = format_peak_hour(stats.peak_hour);
    let streak_val = if stats.current_streak_days > 0 {
        format!("{}d streak", stats.current_streak_days)
    } else if stats.active_days > 0 {
        format!("{} days", stats.active_days)
    } else {
        format!("{} tracks", stats.library_tracks_count)
    };
    let streak_sub = if stats.plays_last_7_days > 0 {
        format!("{} plays (7d)", stats.plays_last_7_days)
    } else if let Some(day) = &stats.most_active_weekday {
        format!("Top day: {}", day)
    } else {
        "In your library".to_string()
    };

    let tiles = [
        (peak_lbl, peak_vibe.to_string(), "PEAK HOUR"),
        (streak_val, streak_sub, "MOMENTUM"),
        (
            format!("{:.0}%", stats.top_artist_share_pct),
            format!("{:.1}x replay rate", stats.avg_plays_per_track.max(1.0)),
            "LOYALTY",
        ),
        (
            format!("{} liked", stats.liked_count),
            format!("{} playlists · {}", stats.playlist_count, format_duration_mmss(stats.avg_track_duration_sec)),
            "COLLECTION",
        ),
    ];

    let cols = if stacked { 2 } else { 4 };
    let gap = 8.0;
    let tile_w = ((total_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
    let tile_h = (64.0 * scale).clamp(54.0, 82.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for (val, sub, lbl) in &tiles {
            let (r, _) = ui.allocate_exact_size(vec2(tile_w, tile_h), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 12.0, tile_bg);
            p.rect_stroke(r, 12.0, Stroke::new(1.0_f32, palette.border_light));
            p.text(
                pos2(r.min.x + 10.0, r.min.y + 13.0),
                Align2::LEFT_CENTER,
                lbl,
                FontId::new((9.0 * scale).clamp(8.5, 11.0), widgets::semibold()),
                palette.accent,
            );
            widgets::text_fit(
                p,
                pos2(r.min.x + 10.0, r.center().y - 5.0),
                (r.width() - 18.0).max(40.0),
                val,
                FontId::new((15.5 * scale).clamp(13.0, 21.0), widgets::bold()),
                widgets::with_alpha(palette.text_primary, fade_a),
            );
            widgets::text_fit(
                p,
                pos2(r.min.x + 10.0, r.max.y - 16.0),
                (r.width() - 18.0).max(40.0),
                sub,
                FontId::proportional((10.5 * scale).clamp(9.5, 12.5)),
                palette.text_secondary,
            );
        }
    });

    ui.add_space((10.0 * scale).clamp(6.0, 14.0));

    let rem_h = ui.available_height().max(90.0);
    let (box_r, _) = ui.allocate_exact_size(vec2(total_w, rem_h), Sense::hover());
    ui.painter().rect_filled(box_r, 14.0, tile_bg);
    ui.painter().rect_stroke(box_r, 14.0, Stroke::new(1.0_f32, palette.border_light));
    let inner = box_r.shrink2(vec2(12.0, 10.0));
    let mut box_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    box_ui.label(
        egui::RichText::new("TOP ALBUMS IN ROTATION")
            .family(widgets::semibold())
            .size((11.0 * scale).clamp(10.0, 13.5))
            .color(palette.accent),
    );
    box_ui.add_space(4.0);

    if stats.top_albums.is_empty() {
        box_ui.add_space(10.0);
        box_ui.label(
            egui::RichText::new("Play tracks with album metadata to unlock your top albums.")
                .size(12.5)
                .color(palette.text_secondary),
        );
        return;
    }

    let max_show = if stacked { 3 } else { 4 };
    let show_count = stats.top_albums.len().min(max_show);
    box_ui.spacing_mut().item_spacing.y = 3.0;
    let row_h = ((box_ui.available_height() - 3.0 * (show_count as f32 - 1.0)) / show_count.max(1) as f32).clamp(26.0, 62.0);
    let cov_sz = (row_h - 6.0).clamp(22.0, 46.0);

    for (idx, (album, artist, plays, mins, _)) in stats.top_albums.iter().take(show_count).enumerate() {
        let (r, _) = box_ui.allocate_exact_size(vec2(inner.width(), row_h), Sense::hover());
        let art_r = Rect::from_min_size(pos2(r.min.x + 2.0, r.center().y - cov_sz * 0.5), vec2(cov_sz, cov_sz));
        let cov = find_album_cover(album, artist, covers, library_tracks);
        widgets::artwork(&mut box_ui, art_r, cov, 6.0, palette.bg_card);

        let right_txt = format!("{}x · {:.0}m", plays, mins);
        let rf = FontId::new((11.5 * scale).clamp(10.0, 13.5), widgets::semibold());
        let rg = box_ui.painter().layout_no_wrap(right_txt, rf, palette.accent);
        let rw = rg.size().x;
        box_ui.painter().galley(pos2(r.max.x - 4.0 - rw, r.center().y - rg.size().y * 0.5), rg, palette.accent);

        let tx = art_r.max.x + 10.0;
        let max_tw = (r.max.x - tx - rw - 12.0).max(40.0);
        let tf = FontId::new((12.5 * scale).clamp(11.0, 15.0), widgets::semibold());
        let sf = FontId::proportional((10.5 * scale).clamp(9.5, 13.0));
        let th = box_ui.painter().layout_no_wrap("Ay".to_string(), tf.clone(), palette.text_primary).size().y;
        let sh = box_ui.painter().layout_no_wrap("Ay".to_string(), sf.clone(), palette.text_secondary).size().y;
        let top_y = r.center().y - (th + sh + 1.0) * 0.5;
        widgets::text_fit(box_ui.painter(), pos2(tx, top_y), max_tw, &format!("{}. {}", idx + 1, album), tf, palette.text_primary);
        widgets::text_fit(box_ui.painter(), pos2(tx, top_y + th + 1.0), max_tw, artist, sf, palette.text_secondary);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_slide_overall_poster(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    library_tracks: &[Track],
    covers: &CoverManager,
    ease: f32,
    scale: f32,
    light: bool,
    on_play_track: &mut Option<Track>,
    on_open_artist: &mut Option<String>,
) {
    let (persona, desc) = listening_identity(stats);
    let total_w = ui.available_width();
    let stacked = total_w < 500.0;
    let tile_bg = if light {
        widgets::with_alpha(palette.bg_base, 170)
    } else {
        widgets::with_alpha(palette.bg_base, 125)
    };
    let hover_bg = if light {
        widgets::with_alpha(palette.text_primary, 14)
    } else {
        Color32::from_white_alpha(20)
    };

    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("YOUR LISTENING IDENTITY")
                .family(widgets::semibold())
                .size((11.5 * scale).clamp(10.0, 14.0))
                .color(palette.accent),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(persona)
                .family(widgets::bold())
                .size((24.0 * scale).clamp(18.0, 34.0))
                .color(widgets::with_alpha(palette.text_primary, (ease * 255.0) as u8)),
        );
        ui.label(
            egui::RichText::new(desc)
                .size((12.0 * scale).clamp(10.5, 14.5))
                .color(palette.text_secondary),
        );
    });

    ui.add_space((10.0 * scale).clamp(6.0, 14.0));

    let kpi_gap = 8.0;
    let kpi_w = ((total_w - kpi_gap * 3.0) / 4.0).max(52.0);
    let kpi_h = (52.0 * scale).clamp(44.0, 68.0);
    let kpis = [
        (format!("{:.0}", stats.total_minutes.max(1.0)), "MINUTES"),
        (format!("{}", stats.total_plays), "PLAYS"),
        (format!("{}", stats.unique_tracks), "TRACKS"),
        (format!("{}", stats.unique_artists), "ARTISTS"),
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = kpi_gap;
        for (val, label) in kpis {
            let (r, _) = ui.allocate_exact_size(vec2(kpi_w, kpi_h), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 12.0, tile_bg);
            p.rect_stroke(r, 12.0, Stroke::new(1.0_f32, palette.border_light));
            p.text(
                pos2(r.center().x, r.center().y - 7.0 * scale.min(1.2)),
                Align2::CENTER_CENTER,
                val,
                FontId::new((17.0 * scale).clamp(13.5, 24.0), widgets::bold()),
                palette.text_primary,
            );
            p.text(
                pos2(r.center().x, r.center().y + 11.0 * scale.min(1.2)),
                Align2::CENTER_CENTER,
                label,
                FontId::new((9.5 * scale).clamp(8.5, 11.5), widgets::semibold()),
                palette.accent,
            );
        }
    });

    ui.add_space((10.0 * scale).clamp(6.0, 14.0));

    let rem_h = ui.available_height().max(140.0);
    let col_gap = 12.0;
    let col_w = if stacked { total_w } else { ((total_w - col_gap) * 0.5).max(160.0) };
    let list_count = if stacked { 3 } else { 5 };
    let row_h = if stacked {
        ((rem_h * 0.5 - 26.0) / list_count as f32).clamp(24.0, 38.0)
    } else {
        ((rem_h - 34.0) / 5.0).clamp(32.0, 68.0)
    };
    let art_sz = (row_h - 10.0).clamp(22.0, 44.0);

    let render_artists_col = |ui: &mut Ui, on_open_artist: &mut Option<String>| {
        let (box_r, _) = ui.allocate_exact_size(vec2(col_w, if stacked { rem_h * 0.48 } else { rem_h }), Sense::hover());
        ui.painter().rect_filled(box_r, 14.0, tile_bg);
        ui.painter().rect_stroke(box_r, 14.0, Stroke::new(1.0_f32, palette.border_light));
        let inner = box_r.shrink2(vec2(12.0, 10.0));
        let mut col_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        col_ui.label(
            egui::RichText::new("TOP ARTISTS")
                .family(widgets::semibold())
                .size((11.0 * scale).clamp(10.0, 13.0))
                .color(palette.accent),
        );
        col_ui.add_space(4.0);
        col_ui.spacing_mut().item_spacing.y = 2.0;
        let actual_row_h = ((col_ui.available_height() - 2.0 * (list_count as f32 - 1.0)) / list_count as f32).clamp(24.0, 64.0);
        let av_sz = (actual_row_h - 8.0).clamp(20.0, 42.0);
        for (idx, (name, plays, _mins)) in stats.top_artists.iter().take(list_count).enumerate() {
            let (r, resp) = col_ui.allocate_exact_size(vec2(inner.width(), actual_row_h), Sense::click());
            if resp.hovered() {
                col_ui.painter().rect_filled(r, 8.0, hover_bg);
            }
            let av_r = Rect::from_min_size(pos2(r.min.x + 2.0, r.center().y - av_sz * 0.5), vec2(av_sz, av_sz));
            draw_artist_avatar(&mut col_ui, av_r, name, covers, library_tracks, palette);

            let badge_font = FontId::proportional((11.5 * scale).clamp(10.0, 13.5));
            let badge_g = col_ui.painter().layout_no_wrap(format!("{}x", plays), badge_font, palette.text_secondary);
            let bw = badge_g.size().x;
            col_ui.painter().galley(pos2(r.max.x - 4.0 - bw, r.center().y - badge_g.size().y * 0.5), badge_g, palette.text_secondary);

            let tx = av_r.max.x + 8.0;
            let nf = FontId::new((12.5 * scale).clamp(11.0, 15.0), widgets::semibold());
            let nh = col_ui.painter().layout_no_wrap("Ay".to_string(), nf.clone(), palette.text_primary).size().y;
            widgets::text_fit(
                col_ui.painter(),
                pos2(tx, r.center().y - nh * 0.5),
                (r.max.x - tx - bw - 12.0).max(36.0),
                &format!("{}. {}", idx + 1, name),
                nf,
                palette.text_primary,
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_open_artist = Some(name.clone());
            }
        }
    };

    let render_tracks_col = |ui: &mut Ui, on_play_track: &mut Option<Track>| {
        let (box_r, _) = ui.allocate_exact_size(vec2(col_w, if stacked { rem_h * 0.48 } else { rem_h }), Sense::hover());
        ui.painter().rect_filled(box_r, 14.0, tile_bg);
        ui.painter().rect_stroke(box_r, 14.0, Stroke::new(1.0_f32, palette.border_light));
        let inner = box_r.shrink2(vec2(12.0, 10.0));
        let mut col_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        col_ui.label(
            egui::RichText::new("TOP TRACKS")
                .family(widgets::semibold())
                .size((11.0 * scale).clamp(10.0, 13.0))
                .color(palette.accent),
        );
        col_ui.add_space(4.0);
        col_ui.spacing_mut().item_spacing.y = 2.0;
        let actual_row_h = ((col_ui.available_height() - 2.0 * (list_count as f32 - 1.0)) / list_count as f32).clamp(24.0, 64.0);
        let cov_sz = (actual_row_h - 8.0).clamp(20.0, art_sz);
        for (idx, tr) in stats.top_tracks.iter().take(list_count).enumerate() {
            let (r, resp) = col_ui.allocate_exact_size(vec2(inner.width(), actual_row_h), Sense::click());
            if resp.hovered() {
                col_ui.painter().rect_filled(r, 8.0, hover_bg);
            }
            let art_r = Rect::from_min_size(pos2(r.min.x + 2.0, r.center().y - cov_sz * 0.5), vec2(cov_sz, cov_sz));
            widgets::artwork(&mut col_ui, art_r, covers.get_for_track(tr), 5.0, palette.bg_card);

            let badge_font = FontId::new((11.5 * scale).clamp(10.0, 13.5), widgets::bold());
            let badge_g = col_ui.painter().layout_no_wrap(format!("{}x", tr.play_count), badge_font, palette.accent);
            let bw = badge_g.size().x;
            col_ui.painter().galley(pos2(r.max.x - 4.0 - bw, r.center().y - badge_g.size().y * 0.5), badge_g, palette.accent);

            let tx = art_r.max.x + 8.0;
            let max_tw = (r.max.x - tx - bw - 12.0).max(36.0);
            let tf = FontId::new((12.0 * scale).clamp(10.5, 14.5), widgets::semibold());
            let sf = FontId::proportional((10.5 * scale).clamp(9.5, 12.5));
            let th = col_ui.painter().layout_no_wrap("Ay".to_string(), tf.clone(), palette.text_primary).size().y;
            let sh = col_ui.painter().layout_no_wrap("Ay".to_string(), sf.clone(), palette.text_secondary).size().y;
            let top_y = r.center().y - (th + sh + 1.0) * 0.5;
            widgets::text_fit(col_ui.painter(), pos2(tx, top_y), max_tw, &format!("{}. {}", idx + 1, tr.title), tf, palette.text_primary);
            widgets::text_fit(col_ui.painter(), pos2(tx, top_y + th + 1.0), max_tw, &tr.artist, sf, palette.text_secondary);

            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_play_track = Some(tr.clone());
            }
        }
    };

    if stacked {
        render_artists_col(ui, on_open_artist);
        ui.add_space(8.0);
        render_tracks_col(ui, on_play_track);
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = col_gap;
            render_artists_col(ui, on_open_artist);
            render_tracks_col(ui, on_play_track);
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_overview_grid(
    ui: &mut Ui,
    palette: &ThemePalette,
    stats: &ListeningStats,
    library_tracks: &[Track],
    covers: &CoverManager,
    compact: bool,
    h_pad: f32,
    on_play_track: &mut Option<Track>,
    on_open_artist: &mut Option<String>,
) {
    let light = is_light_palette(palette);
    let hover_bg = if light {
        widgets::with_alpha(palette.text_primary, 14)
    } else {
        Color32::from_white_alpha(16)
    };
    let rounding = palette.corner_radius.max(14.0);
    let inner_w = (ui.available_width() - h_pad * 2.0).max(240.0);
    let stacked = compact || inner_w < 680.0;
    let (persona, desc) = listening_identity(stats);

    ui.horizontal(|ui| {
        ui.add_space(h_pad);
        ui.vertical(|ui| {
            ui.set_width(inner_w);

            // Hero Listening Identity + #1 Obsession Banner
            let hero_h = if stacked { 208.0 } else { 168.0 };
            let (hero_r, _) = ui.allocate_exact_size(vec2(inner_w, hero_h), Sense::hover());
            let (c1, c2, orb_c) = slide_gradient(palette, 4);
            let hp = ui.painter().with_clip_rect(hero_r);
            widgets::rounded_gradient(&hp, hero_r, rounding, c1, c2);
            widgets::radial_glow(&hp, pos2(hero_r.max.x - 90.0, hero_r.center().y), 170.0, widgets::with_alpha(orb_c, if light { 40 } else { 70 }));
            hp.rect_stroke(hero_r, rounding, Stroke::new(1.1_f32, palette.border_light));

            let hero_inner = hero_r.shrink2(vec2(22.0, 18.0));
            let mut hero_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(hero_inner)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            hero_ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("YOUR LISTENING IDENTITY")
                            .family(widgets::semibold())
                            .size(11.5)
                            .color(palette.accent),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(persona)
                            .family(widgets::bold())
                            .size(if stacked { 22.0 } else { 28.0 })
                            .color(palette.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(desc)
                            .size(13.0)
                            .color(palette.text_secondary),
                    );
                    if let Some(top) = stats.top_tracks.first() {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.set_width(hero_inner.width());
                            let art_r = Rect::from_min_size(ui.cursor().min, vec2(34.0, 34.0));
                            ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                            widgets::artwork(ui, art_r, covers.get_for_track(top), 6.0, palette.bg_card);
                            ui.add_space(8.0);
                            let btn_w = 78.0;
                            let text_max_w = (hero_inner.width() - 34.0 - 8.0 - btn_w - 22.0).max(80.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(text_max_w);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("#1  {}", uphold_core::content_filter::maybe_censor(&top.title)))
                                            .family(widgets::semibold())
                                            .size(13.0)
                                            .color(palette.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "{}  ·  {} plays",
                                            uphold_core::content_filter::maybe_censor(&top.artist),
                                            top.play_count
                                        ))
                                        .size(11.5)
                                        .color(palette.text_secondary),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::pill_button(
                                    ui,
                                    ui.id().with("overview_play_top1"),
                                    "▶ Play",
                                    vec2(btn_w, 28.0),
                                    14.0,
                                    palette.accent,
                                    Color32::WHITE,
                                    Color32::WHITE,
                                    true,
                                    true,
                                )
                                .clicked()
                                {
                                    *on_play_track = Some(top.clone());
                                }
                            });
                        });
                    }
                });
            });

            ui.add_space(14.0);

            // 8 KPI Bento Stat Cards
            let kpi_cols = if stacked { 2 } else { 4 };
            let kpi_gap = 12.0;
            let kpi_w = ((inner_w - kpi_gap * (kpi_cols as f32 - 1.0)) / kpi_cols as f32).max(110.0);
            let mins_val = if stats.total_hours >= 1.0 {
                format!("{:.0}m ({:.1}h)", stats.total_minutes.max(1.0), stats.total_hours)
            } else {
                format!("{:.0}", stats.total_minutes.max(1.0))
            };
            let (peak_lbl, _) = format_peak_hour(stats.peak_hour);
            let kpis = [
                (mins_val, "Listening Time"),
                (format!("{}", stats.total_plays), "Total Plays"),
                (format!("{}", stats.unique_tracks), "Unique Tracks"),
                (format!("{}", stats.unique_artists), "Unique Artists"),
                (format!("{:.1}x", stats.avg_plays_per_track.max(1.0)), "Replay Factor"),
                (format!("{:.0}%", stats.top_artist_share_pct), "Top Artist Loyalty"),
                (format_duration_mmss(stats.avg_track_duration_sec), "Avg Track Length"),
                (format!("{} · {} lists", stats.liked_count, stats.playlist_count), "Liked & Playlists"),
            ];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(kpi_gap, kpi_gap);
                for (val, lbl) in &kpis {
                    let (r, _) = ui.allocate_exact_size(vec2(kpi_w, 74.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, rounding, palette.bg_card);
                    p.rect_stroke(r, rounding, Stroke::new(1.0_f32, palette.border_light));
                    widgets::text_fit(
                        p,
                        pos2(r.min.x + 14.0, r.min.y + 16.0),
                        (r.width() - 28.0).max(50.0),
                        val,
                        FontId::new(21.0, widgets::bold()),
                        palette.text_primary,
                    );
                    p.text(
                        pos2(r.min.x + 14.0, r.max.y - 18.0),
                        Align2::LEFT_CENTER,
                        lbl,
                        FontId::new(11.5, widgets::semibold()),
                        palette.accent,
                    );
                }
            });

            if stats.active_days > 0 || stats.peak_hour.is_some() || stats.plays_last_7_days > 0 {
                ui.add_space(12.0);
                let habit_cols = if stacked { 2 } else { 4 };
                let habit_w = ((inner_w - kpi_gap * (habit_cols as f32 - 1.0)) / habit_cols as f32).max(110.0);
                let habits = [
                    (peak_lbl, "Peak Listening Hour"),
                    (
                        stats.most_active_weekday.clone().unwrap_or_else(|| "—".to_string()),
                        "Most Active Day",
                    ),
                    (
                        if stats.current_streak_days > 0 {
                            format!("{} days", stats.current_streak_days)
                        } else {
                            format!("{} active", stats.active_days)
                        },
                        if stats.current_streak_days > 0 { "Current Streak" } else { "Active Days" },
                    ),
                    (format!("{} plays", stats.plays_last_7_days), "Last 7 Days"),
                ];
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(kpi_gap, kpi_gap);
                    for (val, lbl) in &habits {
                        let (r, _) = ui.allocate_exact_size(vec2(habit_w, 64.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, rounding, palette.bg_surface);
                        p.rect_stroke(r, rounding, Stroke::new(1.0_f32, palette.border_light));
                        widgets::text_fit(
                            p,
                            pos2(r.min.x + 14.0, r.min.y + 13.0),
                            (r.width() - 28.0).max(50.0),
                            val,
                            FontId::new(17.5, widgets::bold()),
                            palette.text_primary,
                        );
                        p.text(
                            pos2(r.min.x + 14.0, r.max.y - 15.0),
                            Align2::LEFT_CENTER,
                            lbl,
                            FontId::new(11.0, widgets::semibold()),
                            palette.text_secondary,
                        );
                    }
                });
            }

            ui.add_space(16.0);

            // Two Styled Bento Cards: Top Artists & Top Tracks
            let render_artists_card = |ui: &mut Ui, card_w: f32, on_open_artist: &mut Option<String>| {
                egui::Frame::none()
                    .fill(palette.bg_card)
                    .rounding(rounding)
                    .stroke(Stroke::new(1.0_f32, palette.border_light))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        let cw = (card_w - 32.0).max(180.0);
                        ui.set_width(cw);
                        ui.label(egui::RichText::new("Top Artists").family(widgets::bold()).size(17.0).color(palette.text_primary));
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let max_plays = stats.top_artists.first().map(|a| a.1.max(1)).unwrap_or(1) as f32;
                        for (i, (name, plays, mins)) in stats.top_artists.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(cw, 50.0), Sense::click());
                            let bar_box = r.shrink2(vec2(0.0, 2.0));
                            let frac = (*plays as f32 / max_plays).clamp(0.10, 1.0);
                            let bar_r = Rect::from_min_size(bar_box.min, vec2(bar_box.width() * frac, bar_box.height()));
                            ui.painter().rect_filled(bar_r, 10.0, widgets::with_alpha(palette.accent, if i == 0 { 68 } else { 34 }));
                            if resp.hovered() {
                                ui.painter().rect_stroke(bar_box, 10.0, Stroke::new(1.0_f32, palette.border_light));
                            }
                            let av_r = Rect::from_min_size(pos2(r.min.x + 8.0, r.center().y - 17.0), vec2(34.0, 34.0));
                            draw_artist_avatar(ui, av_r, name, covers, library_tracks, palette);

                            let right_g = ui.painter().layout_no_wrap(
                                format!("{} plays · {:.0}m", plays, mins),
                                FontId::proportional(12.0),
                                palette.text_secondary,
                            );
                            let rw = right_g.size().x;
                            ui.painter().galley(pos2(r.max.x - 10.0 - rw, r.center().y - right_g.size().y * 0.5), right_g, palette.text_secondary);

                            let tx = av_r.max.x + 10.0;
                            let nf = FontId::new(13.5, widgets::semibold());
                            let nh = ui.painter().layout_no_wrap("Ay".to_string(), nf.clone(), palette.text_primary).size().y;
                            widgets::text_fit(
                                ui.painter(),
                                pos2(tx, r.center().y - nh * 0.5),
                                (r.max.x - tx - rw - 20.0).max(40.0),
                                &format!("#{}  {}", i + 1, name),
                                nf,
                                palette.text_primary,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_open_artist = Some(name.clone());
                            }
                        }
                    });
            };

            let render_tracks_card = |ui: &mut Ui, card_w: f32, on_play_track: &mut Option<Track>| {
                egui::Frame::none()
                    .fill(palette.bg_card)
                    .rounding(rounding)
                    .stroke(Stroke::new(1.0_f32, palette.border_light))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        let cw = (card_w - 32.0).max(180.0);
                        ui.set_width(cw);
                        ui.label(egui::RichText::new("Top Tracks").family(widgets::bold()).size(17.0).color(palette.text_primary));
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let max_plays = stats.top_tracks.first().map(|t| t.play_count.max(1)).unwrap_or(1) as f32;
                        for (i, tr) in stats.top_tracks.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(cw, 50.0), Sense::click());
                            let bar_box = r.shrink2(vec2(0.0, 2.0));
                            let frac = (tr.play_count as f32 / max_plays).clamp(0.10, 1.0);
                            let bar_r = Rect::from_min_size(bar_box.min, vec2(bar_box.width() * frac, bar_box.height()));
                            ui.painter().rect_filled(bar_r, 10.0, widgets::with_alpha(palette.accent, if i == 0 { 68 } else { 34 }));
                            if resp.hovered() {
                                ui.painter().rect_filled(bar_box, 10.0, hover_bg);
                                ui.painter().rect_stroke(bar_box, 10.0, Stroke::new(1.0_f32, palette.border_light));
                            }
                            let art = Rect::from_min_size(pos2(r.min.x + 8.0, r.center().y - 17.0), vec2(34.0, 34.0));
                            widgets::artwork(ui, art, covers.get_for_track(tr), 7.0, palette.bg_surface);

                            let badge_g = ui.painter().layout_no_wrap(
                                format!("{}x", tr.play_count),
                                FontId::new(12.0, widgets::bold()),
                                palette.accent,
                            );
                            let bw = badge_g.size().x;
                            let pill_r = Rect::from_center_size(
                                pos2(r.max.x - 10.0 - bw * 0.5 - 8.0, r.center().y),
                                vec2(bw + 16.0, 22.0),
                            );
                            ui.painter().rect_filled(pill_r, 11.0, widgets::with_alpha(palette.accent, 34));
                            ui.painter().galley(
                                pos2(pill_r.center().x - bw * 0.5, pill_r.center().y - badge_g.size().y * 0.5),
                                badge_g,
                                palette.accent,
                            );

                            let tx = art.max.x + 10.0;
                            let max_tw = (pill_r.min.x - tx - 10.0).max(40.0);
                            widgets::text_fit(
                                ui.painter(),
                                pos2(tx, r.center().y - 15.0),
                                max_tw,
                                &format!("#{}  {}", i + 1, tr.title),
                                FontId::new(13.5, widgets::semibold()),
                                palette.text_primary,
                            );
                            widgets::text_fit(
                                ui.painter(),
                                pos2(tx, r.center().y + 2.0),
                                max_tw,
                                &tr.artist,
                                FontId::proportional(11.5),
                                palette.text_secondary,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_play_track = Some(tr.clone());
                            }
                        }
                    });
            };

            if stacked {
                render_artists_card(ui, inner_w, on_open_artist);
                ui.add_space(14.0);
                render_tracks_card(ui, inner_w, on_play_track);
            } else {
                let col_gap = 16.0;
                let col_w = ((inner_w - col_gap) * 0.5).max(260.0);
                ui.columns(2, |cols| {
                    cols[0].spacing_mut().item_spacing = vec2(0.0, 0.0);
                    cols[1].spacing_mut().item_spacing = vec2(0.0, 0.0);
                    render_artists_card(&mut cols[0], col_w, on_open_artist);
                    render_tracks_card(&mut cols[1], col_w, on_play_track);
                });
            }

            if !stats.top_albums.is_empty() {
                ui.add_space(14.0);
                egui::Frame::none()
                    .fill(palette.bg_card)
                    .rounding(rounding)
                    .stroke(Stroke::new(1.0_f32, palette.border_light))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        let cw = (inner_w - 32.0).max(180.0);
                        ui.set_width(cw);
                        ui.label(egui::RichText::new("Top Albums").family(widgets::bold()).size(17.0).color(palette.text_primary));
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let max_plays = stats.top_albums.first().map(|a| a.2.max(1)).unwrap_or(1) as f32;
                        for (i, (album, artist, plays, mins, _)) in stats.top_albums.iter().enumerate() {
                            let (r, _) = ui.allocate_exact_size(vec2(cw, 50.0), Sense::hover());
                            let bar_box = r.shrink2(vec2(0.0, 2.0));
                            let frac = (*plays as f32 / max_plays).clamp(0.10, 1.0);
                            let bar_r = Rect::from_min_size(bar_box.min, vec2(bar_box.width() * frac, bar_box.height()));
                            ui.painter().rect_filled(bar_r, 10.0, widgets::with_alpha(palette.accent, if i == 0 { 64 } else { 30 }));

                            let art = Rect::from_min_size(pos2(r.min.x + 8.0, r.center().y - 17.0), vec2(34.0, 34.0));
                            let cov = find_album_cover(album, artist, covers, library_tracks);
                            widgets::artwork(ui, art, cov, 7.0, palette.bg_surface);

                            let right_g = ui.painter().layout_no_wrap(
                                format!("{} plays · {:.0}m", plays, mins),
                                FontId::proportional(12.0),
                                palette.text_secondary,
                            );
                            let rw = right_g.size().x;
                            ui.painter().galley(pos2(r.max.x - 10.0 - rw, r.center().y - right_g.size().y * 0.5), right_g, palette.text_secondary);

                            let tx = art.max.x + 10.0;
                            let max_tw = (r.max.x - tx - rw - 20.0).max(40.0);
                            widgets::text_fit(
                                ui.painter(),
                                pos2(tx, r.center().y - 15.0),
                                max_tw,
                                &format!("#{}  {}", i + 1, album),
                                FontId::new(13.5, widgets::semibold()),
                                palette.text_primary,
                            );
                            widgets::text_fit(
                                ui.painter(),
                                pos2(tx, r.center().y + 2.0),
                                max_tw,
                                artist,
                                FontId::proportional(11.5),
                                palette.text_secondary,
                            );
                        }
                    });
            }
        });
    });
}
