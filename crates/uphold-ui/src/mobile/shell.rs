use egui::{pos2, vec2, Align2, Color32, Context, FontId, Id, Order, Rect, Sense, Stroke};
use uphold_audio::{AudioEngine, PlaybackState};
use crate::components::sidebar::NavView;
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::tokens::{
    self, MobileTheme, DOCK_BOTTOM_GAP, DOCK_H, DOCK_INSET_X, MINI_DOCK_GAP, MINI_H,
};
use crate::mobile::MobileTab;
use crate::widgets;

#[derive(Default)]
pub struct ShellResult {
    pub select_tab: Option<MobileTab>,
    pub open_now_playing: bool,
    pub open_queue: bool,
    pub prev_next: Option<bool>,
}

pub fn render_bottom_chrome(
    ctx: &Context,
    current_view: NavView,
    audio: &mut AudioEngine,
    covers: &CoverManager,
    t: &MobileTheme,
) -> ShellResult {
    let active_tab = match current_view {
        NavView::Home => MobileTab::Listen,
        NavView::Explore => MobileTab::Explore,
        NavView::Search => MobileTab::Search,
        _ => MobileTab::Library,
    };
    let mut out = ShellResult::default();
    let screen = ctx.screen_rect();
    let safe_b = tokens::bottom_safe_inset();
    let status = audio.status();
    let has_track = status.current_track.is_some();

    let dock_w = (screen.width() - DOCK_INSET_X * 2.0).max(240.0);
    let dock_rect = Rect::from_min_size(
        pos2(screen.min.x + DOCK_INSET_X, screen.max.y - safe_b - DOCK_BOTTOM_GAP - DOCK_H),
        vec2(dock_w, DOCK_H),
    );
    let mini_rect = Rect::from_min_size(
        pos2(screen.min.x + DOCK_INSET_X, dock_rect.min.y - MINI_DOCK_GAP - MINI_H),
        vec2(dock_w, MINI_H),
    );

    let full_band_top = if has_track {
        mini_rect.min.y - 26.0
    } else {
        dock_rect.min.y - 26.0
    };
    let overlay_rect = Rect::from_min_max(pos2(screen.min.x, full_band_top), screen.max);

    egui::Area::new(Id::new("mob3_floating_shell"))
        .order(Order::Middle)
        .fixed_pos(overlay_rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(overlay_rect.size());
            ui.set_max_size(overlay_rect.size());

            let p = ui.painter();

            let solid_y = if has_track {
                mini_rect.center().y
            } else {
                dock_rect.center().y
            };
            let fade_target = if t.is_liquid {
                Color32::from_rgba_unmultiplied(10, 14, 28, 72)
            } else {
                t.canvas
            };
            tokens::paint_vertical_gradient(
                p,
                Rect::from_min_max(
                    pos2(screen.min.x, full_band_top),
                    pos2(screen.max.x, solid_y),
                ),
                Color32::TRANSPARENT,
                fade_target,
            );
            p.rect_filled(
                Rect::from_min_max(pos2(screen.min.x, solid_y), screen.max),
                0.0,
                fade_target,
            );

            if let Some(ref track) = status.current_track {
                let art_col = covers.color_for_track(track);
                let drag_id = Id::new("mob3_mini_drag");
                let mut drag_vec: egui::Vec2 =
                    ctx.data_mut(|d| d.get_temp(drag_id).unwrap_or(egui::Vec2::ZERO));

                let swipe_x = drag_vec.x.clamp(-36.0, 36.0);
                let draw_mini = mini_rect.translate(vec2(swipe_x * 0.42, (drag_vec.y * 0.25).clamp(-14.0, 0.0)));

                if t.is_liquid {
                    p.rect_filled(
                        draw_mini.translate(vec2(0.0, 5.0)),
                        19.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if t.is_light { 24 } else { 115 }),
                    );
                    crate::liquid_glass::paint_liquid_group(
                        p,
                        draw_mini,
                        &[crate::liquid_glass::GlassPrim::rounded(draw_mini, 18.0)],
                        0.0,
                        false,
                        0.0,
                    );
                    let smoked = if t.is_light {
                        Color32::from_rgba_unmultiplied(245, 247, 252, 188)
                    } else {
                        Color32::from_rgba_unmultiplied(16, 18, 26, 152)
                    };
                    p.rect_filled(draw_mini, 18.0, smoked);
                    p.rect_stroke(draw_mini, 18.0, Stroke::new(0.95_f32, Color32::from_white_alpha(44)));
                } else {
                    p.rect_filled(
                        draw_mini.translate(vec2(0.0, 5.0)),
                        19.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if t.is_light { 24 } else { 115 }),
                    );

                    let base = t.dock_bg();
                    let tinted = widgets::mix(base, art_col, if t.is_light { 0.09 } else { 0.20 });
                    p.rect_filled(draw_mini, 18.0, tinted);
                    p.rect_stroke(draw_mini, 18.0, Stroke::new(1.0_f32, t.border_subtle));
                }

                let next_r = Rect::from_min_size(pos2(draw_mini.max.x - 42.0, draw_mini.min.y + 8.0), vec2(36.0, 44.0));
                let play_r = Rect::from_min_size(pos2(next_r.min.x - 44.0, draw_mini.min.y + 8.0), vec2(42.0, 44.0));
                let body_r = Rect::from_min_max(draw_mini.min, pos2(play_r.min.x - 2.0, draw_mini.max.y));

                let body_resp = ui.interact(body_r, Id::new("mob3_mini_body"), Sense::click_and_drag());
                let play_resp = ui.interact(play_r, Id::new("mob3_mini_play"), Sense::click());
                let next_resp = ui.interact(next_r, Id::new("mob3_mini_next"), Sense::click());

                if body_resp.dragged() {
                    drag_vec += body_resp.drag_delta();
                    ctx.data_mut(|d| d.insert_temp(drag_id, drag_vec));
                    ctx.request_repaint();
                } else if body_resp.drag_stopped() {
                    if drag_vec.y < -28.0 && drag_vec.y.abs() > drag_vec.x.abs() {
                        out.open_now_playing = true;
                    } else if drag_vec.x < -46.0 {
                        out.prev_next = Some(true);
                    } else if drag_vec.x > 46.0 {
                        out.prev_next = Some(false);
                    }
                    ctx.data_mut(|d| d.insert_temp(drag_id, egui::Vec2::ZERO));
                } else if drag_vec.length() > 0.1 {
                    ctx.data_mut(|d| d.insert_temp(drag_id, egui::Vec2::ZERO));
                }

                if body_resp.clicked() {
                    out.open_now_playing = true;
                }

                let art_r = Rect::from_min_size(pos2(draw_mini.min.x + 9.0, draw_mini.center().y - 21.0), vec2(42.0, 42.0));
                tokens::paint_artwork(ui, art_r, covers.get_for_track(track), 10.0, MobIcon::Note, t);

                let tx = art_r.max.x + 11.0;
                let tw = (play_r.min.x - tx - 6.0).max(54.0);
                tokens::draw_marquee(
                    ui,
                    pos2(tx, draw_mini.center().y - 9.0),
                    tw,
                    &track.title,
                    FontId::new(13.5, widgets::semibold()),
                    t.text_primary,
                );
                tokens::draw_marquee(
                    ui,
                    pos2(tx, draw_mini.center().y + 9.5),
                    tw,
                    &track.artist,
                    FontId::proportional(11.5),
                    t.text_secondary,
                );

                let is_playing = status.state == PlaybackState::Playing;
                let psc = tokens::press_scale(ui, Id::new("mob3_mp_btn"), play_resp.is_pointer_button_down_on(), t);
                let pbtn_r = Rect::from_center_size(play_r.center(), vec2(36.0 * psc, 36.0 * psc));
                let btn_round = if is_playing { 18.0 } else { 11.0 };
                p.rect_filled(pbtn_r, btn_round, t.text_primary);
                icons::draw(
                    p,
                    pbtn_r.center(),
                    14.5 * psc,
                    if is_playing { MobIcon::Pause } else { MobIcon::Play },
                    t.canvas,
                );
                if play_resp.clicked() {
                    audio.toggle_play();
                }

                let nsc = tokens::press_scale(ui, Id::new("mob3_mn_btn"), next_resp.is_pointer_button_down_on(), t);
                icons::draw(p, next_r.center(), 15.5 * nsc, MobIcon::Next, t.text_primary);
                if next_resp.clicked() {
                    out.prev_next = Some(true);
                }

                let prog = if status.duration_sec > 0.0 {
                    (status.position_sec / status.duration_sec).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let bar_y = draw_mini.max.y - 2.5;
                let bar_x0 = draw_mini.min.x + 14.0;
                let bar_w = (draw_mini.width() - 28.0).max(20.0);
                p.rect_filled(
                    Rect::from_min_size(pos2(bar_x0, bar_y), vec2(bar_w, 2.0)),
                    1.0,
                    t.hairline,
                );
                if prog > 0.002 {
                    p.rect_filled(
                        Rect::from_min_size(pos2(bar_x0, bar_y), vec2(bar_w * prog, 2.0)),
                        1.0,
                        t.accent,
                    );
                }
            }

            let dock_r = dock_rect.height() * 0.5;
            if t.is_liquid {
                p.rect_filled(
                    dock_rect.translate(vec2(0.0, 5.0)),
                    dock_r,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 115),
                );
                crate::liquid_glass::paint_liquid_group(
                    p,
                    dock_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(dock_rect, dock_r)],
                    0.0,
                    false,
                    0.0,
                );
                let smoked = if t.is_light {
                    Color32::from_rgba_unmultiplied(245, 247, 252, 188)
                } else {
                    Color32::from_rgba_unmultiplied(16, 18, 26, 152)
                };
                p.rect_filled(dock_rect, dock_r, smoked);
                p.rect_stroke(dock_rect, dock_r, Stroke::new(0.95_f32, Color32::from_white_alpha(44)));
            } else {
                p.rect_filled(
                    dock_rect.translate(vec2(0.0, 6.0)),
                    dock_r,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if t.is_light { 22 } else { 130 }),
                );
                p.rect_filled(dock_rect, dock_r, t.dock_bg());
                p.rect_stroke(dock_rect, dock_r, Stroke::new(1.0_f32, t.border_subtle));
            }

            let tabs = [
                (MobileTab::Listen, crate::i18n::t("Home"), MobIcon::Stage, MobIcon::StageSolid),
                (MobileTab::Explore, crate::i18n::t("Discover"), MobIcon::Radar, MobIcon::RadarSolid),
                (MobileTab::Search, crate::i18n::t("Search"), MobIcon::Lens, MobIcon::LensSolid),
                (MobileTab::Library, crate::i18n::t("Library"), MobIcon::Crate, MobIcon::CrateSolid),
            ];
            let slot_w = dock_rect.width() / tabs.len() as f32;
            let active_idx = tabs.iter().position(|(tab, _, _, _)| *tab == active_tab).unwrap_or(0);

            let drag_resp = ui.interact(dock_rect, Id::new("mob3_dock_scrub"), Sense::click_and_drag());
            let is_interacting = drag_resp.is_pointer_button_down_on() || drag_resp.dragged();
            let mut desired_cx = dock_rect.min.x + (active_idx as f32 + 0.5) * slot_w;
            if is_interacting {
                if let Some(px) = drag_resp.interact_pointer_pos() {
                    let clamped_x = px.x.clamp(dock_rect.min.x + slot_w * 0.5, dock_rect.max.x - slot_w * 0.5);
                    desired_cx = clamped_x;
                    let hovered_idx = (((px.x - dock_rect.min.x) / slot_w).floor() as isize)
                        .clamp(0, (tabs.len() as isize) - 1) as usize;
                    if hovered_idx != active_idx {
                        out.select_tab = Some(tabs[hovered_idx].0);
                    }
                }
            } else if drag_resp.clicked() {
                if let Some(px) = drag_resp.interact_pointer_pos() {
                    let clicked_idx = (((px.x - dock_rect.min.x) / slot_w).floor() as isize)
                        .clamp(0, (tabs.len() as isize) - 1) as usize;
                    out.select_tab = Some(tabs[clicked_idx].0);
                }
            }

            let init_id = Id::new("mob3_dock_cx_init");
            let was_init = ctx.data_mut(|d| {
                let b = d.get_temp::<bool>(init_id).unwrap_or(false);
                if !b {
                    d.insert_temp(init_id, true);
                }
                b
            });
            let cx_raw = if is_interacting {
                ctx.animate_value_with_time(Id::new("mob3_dock_cx"), desired_cx, 0.05)
            } else {
                ctx.animate_value_with_time(Id::new("mob3_dock_cx"), desired_cx, t.anim_time(0.24))
            };
            let anim_cx = if was_init { cx_raw } else { desired_cx };
            let vel = if was_init { (desired_cx - anim_cx).abs() } else { 0.0 };
            let sliding = is_interacting || vel > 1.2;
            let morph_t = ctx.animate_bool_with_time(Id::new("mob3_dock_morph"), sliding, 0.14);
            if vel > 0.4 || morph_t > 0.01 || is_interacting {
                ctx.request_repaint();
            }
            let stretch = (morph_t.max((vel / (slot_w * 0.6)).clamp(0.0, 1.0))).clamp(0.0, 1.0);

            let pill_w = (slot_w - 6.0) + stretch * 16.0;
            let pill_h = (dock_rect.height() - 6.0) + morph_t * 20.0;
            let pill_rect = Rect::from_center_size(pos2(anim_cx, dock_rect.center().y), vec2(pill_w, pill_h));
            let pill_amt = morph_t.max(stretch * 0.85);
            if pill_amt <= 0.04 {
                tokens::paint_gliding_glass_pill(p, pill_rect, t, pill_amt);
            }

            for (i, &(tab, label, ic_off, ic_on)) in tabs.iter().enumerate() {
                let slot = Rect::from_min_size(pos2(dock_rect.min.x + i as f32 * slot_w, dock_rect.min.y), vec2(slot_w, dock_rect.height()));
                let is_act = tab == active_tab;
                let dist_to_pill = ((slot.center().x - anim_cx).abs() / slot_w.max(1.0)).clamp(0.0, 1.0);
                let lens_focus = ((1.0 - dist_to_pill) * morph_t).clamp(0.0, 1.0);
                let icon_scale = 1.0 + lens_focus * 0.24;
                let col = if is_act || lens_focus > 0.45 { t.accent } else { Color32::from_rgba_unmultiplied(t.text_primary.r(), t.text_primary.g(), t.text_primary.b(), 230) };
                icons::draw(
                    p,
                    pos2(slot.center().x, slot.min.y + 21.0),
                    19.5 * icon_scale,
                    if is_act || lens_focus > 0.45 { ic_on } else { ic_off },
                    col,
                );
                p.text(
                    pos2(slot.center().x, slot.min.y + 41.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::new(10.0 * (1.0 + lens_focus * 0.14), if is_act || lens_focus > 0.45 { widgets::semibold() } else { egui::FontFamily::Proportional }),
                    col,
                );
            }
            if pill_amt > 0.04 {
                tokens::paint_gliding_glass_pill(p, pill_rect, t, pill_amt);
            }
        });

    out
}
