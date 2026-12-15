use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::config::LiquidGlassQuality;
use uphold_core::models::Track;

use crate::covers::CoverManager;
use crate::liquid_glass::{self, GlassPrim, LiquidGlassMaterial};
use crate::theme::ThemePalette;
use crate::widgets;

#[derive(Clone, Copy)]
struct LabState {
    phase: f32,
    moving: bool,
    capsule_offset: [f32; 2],
    mat: LiquidGlassMaterial,
}

impl Default for LabState {
    fn default() -> Self {
        let mut mat = LiquidGlassMaterial::dock();
        mat.thickness = 24.0;
        mat.curvature = 1.28;
        mat.ior = 1.48;
        mat.refraction_strength = 1.35;
        mat.roughness = 0.08;
        mat.transparency = 0.94;
        mat.chromatic_dispersion = 0.62;
        mat.fresnel_intensity = 1.05;
        mat.specular_intensity = 1.15;
        mat.tint = [0.92, 0.96, 1.0, 0.09];
        mat.adaptive_tint = false;
        Self {
            phase: 0.0,
            moving: true,
            capsule_offset: [0.0, 0.0],
            mat,
        }
    }
}

fn glass_slider_row(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    val: &mut f32,
    min: f32,
    max: f32,
    fmt_fn: impl Fn(f32) -> String,
    accent: Color32,
) {
    let fmt_val = fmt_fn(*val);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.0).color(Color32::from_gray(225)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(fmt_val)
                    .size(11.5)
                    .monospace()
                    .color(Color32::from_rgb(160, 224, 255)),
            );
        });
    });
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click_and_drag());
    let track = Rect::from_min_max(
        pos2(rect.min.x + 10.0, rect.center().y - 3.0),
        pos2(rect.max.x - 10.0, rect.center().y + 3.0),
    );
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0);
            *val = min + t * (max - min);
        }
    }
    let norm = ((*val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(track, 3.0, Color32::from_white_alpha(40));
    let fill = Rect::from_min_max(
        track.min,
        pos2(track.min.x + track.width() * norm, track.max.y),
    );
    p.rect_filled(fill, 3.0, accent);

    let thumb_x = track.min.x + track.width() * norm;
    let dragging = resp.dragged();
    let hovered = resp.hovered();
    let (scale, _) = liquid_glass::spring_step(
        ui,
        Id::new(id_salt).with("th_sc"),
        if dragging { 1.28 } else if hovered { 1.12 } else { 1.0 },
        420.0,
        22.0,
    );
    liquid_glass::paint_glass_slider_thumb(
        p,
        pos2(thumb_x, track.center().y),
        22.0 * scale,
        15.0 * scale,
        hovered,
        dragging,
    );
    ui.add_space(4.0);
}

pub fn render_glass_lab(
    ctx: &egui::Context,
    palette: &ThemePalette,
    covers: &CoverManager,
    tracks: &[Track],
    quality: &mut LiquidGlassQuality,
    on_save_config: &mut bool,
    open: &mut bool,
) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let state_id = Id::new("uphold_liquid_glass_lab_state");
    let mut st = ctx.data_mut(|d| d.get_temp::<LabState>(state_id).unwrap_or_default());
    if st.moving {
        st.phase = (st.phase + dt * 36.0) % 256.0;
        ctx.request_repaint();
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(Color32::from_rgb(8, 10, 18)))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();

            let panel_w = 300.0_f32.min(full.width() * 0.34);
            let stage = Rect::from_min_max(full.min, pos2(full.max.x - panel_w - 16.0, full.max.y));

            let bg_cols = [
                Color32::from_rgb(38, 66, 168),
                Color32::from_rgb(138, 52, 168),
                Color32::from_rgb(208, 66, 118),
                Color32::from_rgb(32, 146, 196),
            ];
            p.rect_filled(full, 0.0, Color32::from_rgb(14, 18, 34));
            let cell = 32.0_f32;
            let ox = st.phase % (cell * 2.0);
            let oy = (st.phase * 0.65) % (cell * 2.0);
            let cols = ((full.width() / cell).ceil() as i32) + 4;
            let rows = ((full.height() / cell).ceil() as i32) + 4;
            for r in -2..rows {
                for c in -2..cols {
                    let x = full.min.x + c as f32 * cell + ox;
                    let y = full.min.y + r as f32 * cell + oy;
                    let cr = Rect::from_min_size(pos2(x, y), vec2(cell, cell));
                    let tx = ((x - full.min.x) / full.width().max(1.0)).clamp(0.0, 1.0);
                    let ty = ((y - full.min.y) / full.height().max(1.0)).clamp(0.0, 1.0);
                    let top_c = widgets::mix(bg_cols[0], bg_cols[1], tx);
                    let bot_c = widgets::mix(bg_cols[3], bg_cols[2], tx);
                    let grad = widgets::mix(top_c, bot_c, ty);
                    let is_light = (r + c).rem_euclid(2) == 0;
                    let sq_col = if is_light {
                        widgets::mix(grad, Color32::WHITE, 0.24)
                    } else {
                        widgets::mix(grad, Color32::from_rgb(8, 10, 20), 0.42)
                    };
                    p.rect_filled(cr, 0.0, sq_col);
                    p.rect_stroke(cr, 0.0, Stroke::new(1.0_f32, Color32::from_white_alpha(62)));
                }
            }

            let art_y = stage.center().y - 115.0 + (st.phase * 0.045).sin() * 22.0;
            let art_x0 = stage.center().x - 270.0;
            let swatch_cols = [
                (Color32::from_rgb(255, 62, 108), Color32::from_rgb(255, 192, 56), "Neon Horizon"),
                (Color32::from_rgb(46, 212, 255), Color32::from_rgb(138, 86, 255), "Prism Waves"),
                (Color32::from_rgb(52, 232, 158), Color32::from_rgb(24, 102, 236), "Crystal Echo"),
            ];
            for i in 0..3 {
                let ar = Rect::from_min_size(pos2(art_x0 + i as f32 * 190.0, art_y), vec2(164.0, 164.0));
                let tex = tracks.get(i).and_then(|t| covers.get_for_track(t));
                if let Some(th) = tex {
                    widgets::artwork(ui, ar, Some(th), 18.0, swatch_cols[i].0);
                } else {
                    p.rect_filled(ar, 18.0, swatch_cols[i].0);
                    p.circle_filled(ar.center() + vec2(-28.0, -24.0), 46.0, swatch_cols[i].1);
                    p.circle_filled(ar.center() + vec2(32.0, 28.0), 38.0, Color32::from_white_alpha(200));
                    p.rect_filled(
                        Rect::from_center_size(ar.center(), vec2(118.0, 28.0)),
                        8.0,
                        Color32::from_black_alpha(150),
                    );
                    p.text(
                        ar.center(),
                        Align2::CENTER_CENTER,
                        swatch_cols[i].2,
                        FontId::new(14.0, widgets::semibold()),
                        Color32::WHITE,
                    );
                }
                p.rect_stroke(ar, 18.0, Stroke::new(1.5_f32, Color32::from_white_alpha(90)));
            }

            p.text(
                pos2(stage.center().x, stage.center().y + 88.0),
                Align2::CENTER_CENTER,
                "UPHOLD OPTICAL LIQUID GLASS",
                FontId::new(22.0, widgets::bold()),
                Color32::WHITE,
            );
            p.text(
                pos2(stage.center().x, stage.center().y + 116.0),
                Align2::CENTER_CENTER,
                "Drag the capsule over the moving grid, artwork, and text",
                FontId::proportional(14.0),
                Color32::from_white_alpha(230),
            );

            let cap_center = pos2(
                (stage.center().x + st.capsule_offset[0]).clamp(stage.min.x + 170.0, stage.max.x - 170.0),
                (stage.center().y + st.capsule_offset[1]).clamp(stage.min.y + 80.0, stage.max.y - 80.0),
            );
            let cap_rect = Rect::from_center_size(cap_center, vec2(330.0, 114.0));
            let cap_resp = ui.interact(cap_rect, Id::new("glass_lab_capsule"), Sense::click_and_drag());
            if cap_resp.dragged() {
                let d = cap_resp.drag_delta();
                st.capsule_offset[0] += d.x;
                st.capsule_offset[1] += d.y;
                ctx.request_repaint();
            }
            let cap_sq = liquid_glass::spring_squash_elastic(
                ui,
                Id::new("glass_lab_cap_sq"),
                cap_resp.is_pointer_button_down_on(),
                cap_resp.hovered(),
                st.mat.elasticity,
            );
            let draw_cap = liquid_glass::squash_rect(cap_rect, cap_sq);
            liquid_glass::paint_liquid_glass_with_quality(
                &p,
                draw_cap,
                &[GlassPrim::pill(draw_cap)],
                0.0,
                &st.mat,
                cap_resp.hovered(),
                if cap_resp.is_pointer_button_down_on() { 0.85 } else { 0.0 },
                *quality,
            );

            let orb_center = pos2(draw_cap.max.x - 56.0, draw_cap.center().y);
            let orb_r = 36.0;
            let orb_rect = Rect::from_center_size(orb_center, vec2(orb_r * 2.0, orb_r * 2.0));
            let orb_resp = ui.interact(orb_rect, Id::new("glass_lab_orb"), Sense::click());
            let orb_sq = liquid_glass::spring_squash_elastic(
                ui,
                Id::new("glass_lab_orb_sq"),
                orb_resp.is_pointer_button_down_on(),
                orb_resp.hovered(),
                1.3,
            );
            let mut orb_mat = LiquidGlassMaterial::lens();
            orb_mat.ior = st.mat.ior;
            orb_mat.chromatic_dispersion = st.mat.chromatic_dispersion.max(0.65);
            liquid_glass::paint_liquid_glass_with_quality(
                &p,
                orb_rect,
                &[GlassPrim::circle(orb_center, orb_r * (1.0 - orb_sq * 0.06))],
                0.0,
                &orb_mat,
                orb_resp.hovered(),
                if orb_resp.is_pointer_button_down_on() { 1.0 } else { 0.35 },
                *quality,
            );

            p.text(
                pos2(draw_cap.min.x + 121.0, draw_cap.center().y - 9.0),
                Align2::CENTER_CENTER,
                "Liquid Glass",
                FontId::new(20.0, widgets::bold()),
                Color32::from_black_alpha(150),
            );
            p.text(
                pos2(draw_cap.min.x + 120.0, draw_cap.center().y - 10.0),
                Align2::CENTER_CENTER,
                "Liquid Glass",
                FontId::new(20.0, widgets::bold()),
                Color32::WHITE,
            );
            p.text(
                pos2(draw_cap.min.x + 121.0, draw_cap.center().y + 15.0),
                Align2::CENTER_CENTER,
                format!("IOR {:.2} • {}", st.mat.ior, quality.label()),
                FontId::proportional(12.5),
                Color32::from_black_alpha(150),
            );
            p.text(
                pos2(draw_cap.min.x + 120.0, draw_cap.center().y + 14.0),
                Align2::CENTER_CENTER,
                format!("IOR {:.2} • {}", st.mat.ior, quality.label()),
                FontId::proportional(12.5),
                Color32::from_white_alpha(235),
            );
            widgets::paint_icon(
                &p,
                Rect::from_center_size(orb_center, vec2(22.0, 22.0)),
                widgets::Icon::Play,
                Color32::WHITE,
            );

            let insp_rect = Rect::from_min_max(
                pos2(full.max.x - panel_w - 14.0, full.min.y + 16.0),
                pos2(full.max.x - 14.0, full.max.y - 16.0),
            );
            let insp_mat = LiquidGlassMaterial::popover();
            liquid_glass::paint_liquid_glass_with_quality(
                &p,
                insp_rect,
                &[GlassPrim::rounded(insp_rect, 22.0)],
                0.0,
                &insp_mat,
                false,
                0.0,
                *quality,
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(insp_rect.shrink(16.0)), |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Optical Glass Lab")
                            .size(16.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(vec2(58.0, 26.0), Sense::click());
                        ui.painter().rect_filled(
                            cr,
                            13.0,
                            if cresp.hovered() { Color32::from_white_alpha(48) } else { Color32::from_white_alpha(26) },
                        );
                        ui.painter().text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            "Close",
                            FontId::new(12.0, widgets::semibold()),
                            Color32::WHITE,
                        );
                        if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *open = false;
                        }
                    });
                });

                let fps = (1.0 / dt.max(0.0001)).round() as u32;
                let gpu_ms = liquid_glass::measured_gpu_frame_ms();
                let eff_q = liquid_glass::effective_quality();
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} FPS  •  Render {:.1} ms  •  Active: {}",
                        fps,
                        gpu_ms,
                        eff_q.label()
                    ))
                    .size(11.5)
                    .monospace()
                    .color(Color32::from_rgb(130, 232, 195)),
                );

                ui.add_space(10.0);
                ui.label(egui::RichText::new("Quality Preset").size(12.0).color(Color32::from_gray(225)));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for q in [LiquidGlassQuality::Low, LiquidGlassQuality::Balanced, LiquidGlassQuality::Ultra] {
                        let sel = *quality == q;
                        let (qr, qresp) = ui.allocate_exact_size(vec2(82.0, 28.0), Sense::click());
                        ui.painter().rect_filled(
                            qr,
                            14.0,
                            if sel { palette.accent } else if qresp.hovered() { Color32::from_white_alpha(38) } else { Color32::from_white_alpha(20) },
                        );
                        ui.painter().text(
                            qr.center(),
                            Align2::CENTER_CENTER,
                            q.label(),
                            FontId::new(12.0, widgets::semibold()),
                            if sel { Color32::from_rgb(8, 12, 24) } else { Color32::WHITE },
                        );
                        if qresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && *quality != q {
                            *quality = q;
                            *on_save_config = true;
                        }
                    }
                });

                ui.add_space(10.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    glass_slider_row(ui, "gl_ior", "Refractive Index (IOR)", &mut st.mat.ior, 1.10, 1.80, |v| format!("{:.2}", v), palette.accent);
                    glass_slider_row(ui, "gl_thick", "Thickness", &mut st.mat.thickness, 4.0, 42.0, |v| format!("{:.0} px", v), palette.accent);
                    glass_slider_row(ui, "gl_curv", "Curvature", &mut st.mat.curvature, 0.30, 2.20, |v| format!("{:.2}", v), palette.accent);
                    glass_slider_row(ui, "gl_rstr", "Refraction Strength", &mut st.mat.refraction_strength, 0.0, 2.20, |v| format!("{:.2}", v), palette.accent);
                    glass_slider_row(ui, "gl_rough", "Roughness / Diffusion", &mut st.mat.roughness, 0.0, 1.0, |v| format!("{:.0}%", v * 100.0), palette.accent);
                    glass_slider_row(ui, "gl_disp", "Chromatic Dispersion", &mut st.mat.chromatic_dispersion, 0.0, 1.0, |v| format!("{:.0}%", v * 100.0), palette.accent);
                    glass_slider_row(ui, "gl_fres", "Fresnel Intensity", &mut st.mat.fresnel_intensity, 0.0, 2.0, |v| format!("{:.2}", v), palette.accent);
                    glass_slider_row(ui, "gl_spec", "Specular Intensity", &mut st.mat.specular_intensity, 0.0, 2.0, |v| format!("{:.2}", v), palette.accent);
                    glass_slider_row(ui, "gl_mag", "Lens Magnification", &mut st.mat.magnification, 0.0, 0.30, |v| format!("{:.0}%", v * 100.0), palette.accent);

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let (mr, mresp) = ui.allocate_exact_size(vec2(124.0, 30.0), Sense::click());
                        ui.painter().rect_filled(mr, 15.0, Color32::from_white_alpha(if mresp.hovered() { 44 } else { 24 }));
                        ui.painter().text(
                            mr.center(),
                            Align2::CENTER_CENTER,
                            if st.moving { "Pause Grid" } else { "Move Grid" },
                            FontId::new(12.0, widgets::semibold()),
                            Color32::WHITE,
                        );
                        if mresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            st.moving = !st.moving;
                        }

                        let (rr, rresp) = ui.allocate_exact_size(vec2(124.0, 30.0), Sense::click());
                        ui.painter().rect_filled(rr, 15.0, Color32::from_white_alpha(if rresp.hovered() { 44 } else { 24 }));
                        ui.painter().text(
                            rr.center(),
                            Align2::CENTER_CENTER,
                            "Reset Defaults",
                            FontId::new(12.0, widgets::semibold()),
                            Color32::WHITE,
                        );
                        if rresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            st = LabState::default();
                        }
                    });
                });
            });
        });

    ctx.data_mut(|d| d.insert_temp(state_id, st));
}
