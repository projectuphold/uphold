use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::time::Instant;
use uphold_audio::{AudioEffect, AudioEngine, EqPreset, EQ_LABELS};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerMode {
    Off,
    EndOfTrack,
    Until(Instant),
}

pub fn render_queue_drawer(
    ui: &mut Ui,
    audio: &mut AudioEngine,
    palette: &ThemePalette,
    covers: &CoverManager,
    open: &mut bool,
    on_play_queue_idx: &mut Option<usize>,
    on_save_queue_as_playlist: &mut bool,
) {
    let rect = ui.max_rect();
    if palette.is_liquid {
        let glass_rect = rect.shrink2(vec2(6.0, 8.0));
        let pop_mat = crate::liquid_glass::LiquidGlassMaterial::popover();
        crate::liquid_glass::paint_liquid_glass(
            ui.painter(),
            glass_rect,
            &[crate::liquid_glass::GlassPrim::rounded(glass_rect, 20.0)],
            0.0,
            &pop_mat,
            false,
            0.0,
        );
    } else {
        ui.painter().rect_filled(rect, 0.0, palette.bg_surface);
        ui.painter().line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0_f32, palette.border));
    }

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(
            egui::RichText::new(crate::i18n::t("Up Next"))
                .family(widgets::bold())
                .size(16.0)
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(14.0);
            if widgets::icon_button(ui, Icon::Close, 28.0, palette.text_secondary, palette.text_primary).clicked() {
                *open = false;
            }
            let has_queue = !audio.queue().is_empty();
            if has_queue && ui.small_button("Clear").clicked() {
                audio.clear_queue();
            }
            if has_queue
                && ui
                    .small_button(crate::i18n::t("Save"))
                    .on_hover_text("Save Queue as Playlist")
                    .clicked()
            {
                *on_save_queue_as_playlist = true;
            }
        });
    });

    ui.add_space(10.0);

    let status = audio.status();
    if let Some(ref cur) = status.current_track {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(egui::RichText::new(crate::i18n::t("NOW PLAYING")).family(widgets::bold()).size(10.5).color(palette.text_dim));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = rect.width() - 32.0;
            let (row, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            if palette.is_liquid {
                widgets::glass_surface(ui.painter(), row, 14.0, true, true, palette.bg_card, palette.border);
            } else {
                ui.painter().rect_filled(row, 10.0, widgets::with_alpha(palette.accent, 28));
                ui.painter().rect_stroke(row, 10.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 80)));
            }
            let art = Rect::from_min_size(pos2(row.min.x + 8.0, row.min.y + 7.0), vec2(34.0, 34.0));
            widgets::artwork(ui, art, covers.get_for_track(cur), 6.0, palette.bg_card);
            let tx = art.max.x + 10.0;
            let tw = (row.max.x - tx - 10.0).max(40.0);
            widgets::text_fit(ui.painter(), pos2(tx, row.center().y - 16.0), tw, &cur.title, FontId::new(13.0, widgets::semibold()), palette.text_primary);
            widgets::text_fit(ui.painter(), pos2(tx, row.center().y + 1.0), tw, &cur.artist, FontId::proportional(11.5), palette.text_secondary);
        });
        ui.add_space(14.0);
    } else {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(egui::RichText::new(crate::i18n::t("NOW PLAYING")).family(widgets::bold()).size(10.5).color(palette.text_dim));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = rect.width() - 32.0;
            let (row, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            widgets::glass_surface(
                ui.painter(),
                row,
                if palette.is_liquid { 14.0 } else { 10.0 },
                false,
                palette.is_liquid,
                Color32::from_white_alpha(8),
                palette.border,
            );
            ui.painter().text(
                pos2(row.min.x + 12.0, row.center().y - 8.0),
                Align2::LEFT_CENTER,
                "Nothing playing yet",
                FontId::new(12.5, widgets::semibold()),
                palette.text_secondary,
            );
            ui.painter().text(
                pos2(row.min.x + 12.0, row.center().y + 9.0),
                Align2::LEFT_CENTER,
                "Pick any song to start the queue",
                FontId::proportional(11.0),
                palette.text_dim,
            );
        });
        ui.add_space(14.0);
    }

    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let q_len = audio.queue().len();
        ui.label(
            egui::RichText::new(format!("QUEUE ({})", q_len))
                .family(widgets::bold())
                .size(10.5)
                .color(palette.text_dim),
        );
    });
    ui.add_space(6.0);

    let queue_items: Vec<_> = audio.queue().to_vec();
    if queue_items.is_empty() {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(crate::i18n::t("Queue is empty")).size(13.5).color(palette.text_secondary));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(crate::i18n::t("Right-click any song to add it here")).size(11.5).color(palette.text_dim));
        });
        return;
    }

    let mut remove_idx: Option<usize> = None;
    let mut move_op: Option<(usize, usize)> = None;

    egui::ScrollArea::vertical()
        .id_salt("queue_drawer_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = rect.width() - 28.0;
            for (i, track) in queue_items.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    let (row, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
                    let hov = resp.hovered();
                    if palette.is_liquid {
                        if hov {
                            let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("q_sq"), resp.is_pointer_button_down_on(), true);
                            let dr = crate::liquid_glass::squash_rect(row, sq);
                            crate::liquid_glass::paint_liquid_group(
                                ui.painter(),
                                dr,
                                &[crate::liquid_glass::GlassPrim::rounded(dr, 12.0)],
                                0.0,
                                true,
                                sq.max(0.0),
                            );
                        }
                    } else if hov {
                        ui.painter().rect_filled(row, 8.0, Color32::from_white_alpha(12));
                    }
                    let art = Rect::from_min_size(pos2(row.min.x + 6.0, row.min.y + 6.0), vec2(32.0, 32.0));
                    widgets::artwork(ui, art, covers.get_for_track(track), 5.0, palette.bg_card);
                    let tx = art.max.x + 10.0;
                    let tw = (row.max.x - tx - 58.0).max(40.0);
                    widgets::text_fit(ui.painter(), pos2(tx, row.center().y - 15.0), tw, &track.title, FontId::proportional(12.5), palette.text_primary);
                    widgets::text_fit(ui.painter(), pos2(tx, row.center().y + 1.0), tw, &track.artist, FontId::proportional(11.0), palette.text_dim);

                    if resp.clicked() {
                        *on_play_queue_idx = Some(i);
                    }

                    let up_rect = Rect::from_center_size(pos2(row.max.x - 44.0, row.center().y), vec2(18.0, 22.0));
                    let dn_rect = Rect::from_center_size(pos2(row.max.x - 26.0, row.center().y), vec2(18.0, 22.0));
                    let rm_rect = Rect::from_center_size(pos2(row.max.x - 10.0, row.center().y), vec2(18.0, 22.0));

                    if i > 0 {
                        let r = ui.interact(up_rect, ui.id().with(("q_up", i)), Sense::click());
                        ui.painter().text(up_rect.center(), Align2::CENTER_CENTER, "↑", FontId::proportional(11.0), if r.hovered() { palette.text_primary } else { palette.text_dim });
                        if r.clicked() {
                            move_op = Some((i, i - 1));
                        }
                    }
                    if i + 1 < queue_items.len() {
                        let r = ui.interact(dn_rect, ui.id().with(("q_dn", i)), Sense::click());
                        ui.painter().text(dn_rect.center(), Align2::CENTER_CENTER, "↓", FontId::proportional(11.0), if r.hovered() { palette.text_primary } else { palette.text_dim });
                        if r.clicked() {
                            move_op = Some((i, i + 1));
                        }
                    }
                    let r_rm = ui.interact(rm_rect, ui.id().with(("q_rm", i)), Sense::click());
                    ui.painter().text(rm_rect.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(11.0), if r_rm.hovered() { palette.accent } else { palette.text_dim });
                    if r_rm.clicked() {
                        remove_idx = Some(i);
                    }
                });
            }
            ui.add_space(12.0);
        });

    if let Some((from, to)) = move_op {
        audio.move_queue_item(from, to);
    }
    if let Some(idx) = remove_idx {
        audio.remove_queue_at(idx);
    }
}

fn fx_chip_width(ui: &egui::Ui, label: &str, active: bool) -> f32 {
    let font = FontId::new(11.5, if active { widgets::semibold() } else { egui::FontFamily::Proportional });
    let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, Color32::WHITE).size().x);
    text_w + 18.0
}

fn render_wrapped_chips<T: Copy>(
    ui: &mut egui::Ui,
    max_w: f32,
    items: &[(T, &str, bool)],
    id_prefix: &str,
    palette: &ThemePalette,
) -> Option<T> {
    let gap = 6.0_f32;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur_row: Vec<usize> = Vec::new();
    let mut cur_w = 0.0_f32;

    for (idx, &(_, label, active)) in items.iter().enumerate() {
        let cw = fx_chip_width(ui, label, active);
        let add = if cur_row.is_empty() { cw } else { gap + cw };
        if !cur_row.is_empty() && cur_w + add > max_w {
            rows.push(std::mem::take(&mut cur_row));
            cur_w = cw;
            cur_row.push(idx);
        } else {
            cur_w += add;
            cur_row.push(idx);
        }
    }
    if !cur_row.is_empty() {
        rows.push(cur_row);
    }

    let mut clicked_val = None;
    for (r_i, row) in rows.into_iter().enumerate() {
        if r_i > 0 {
            ui.add_space(5.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
            for idx in row {
                let (val, label, active) = items[idx];
                if fx_chip(ui, (id_prefix, idx, label), label, active, palette).clicked() {
                    clicked_val = Some(val);
                }
            }
        });
    }
    clicked_val
}

fn fx_chip(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    active: bool,
    palette: &ThemePalette,
) -> egui::Response {
    ui.push_id(id_salt, |ui| {
        let font = FontId::new(11.5, if active { widgets::semibold() } else { egui::FontFamily::Proportional });
        let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE).size().x);
        let sz = vec2(text_w + 18.0, 24.0);
        let (rect, resp) = ui.allocate_exact_size(sz, Sense::click());
        let fb = widgets::button_feedback(ui, &resp, rect.center(), 18.0, palette.accent);
        let drect = Rect::from_center_size(rect.center(), rect.size() * fb);
        let bg = if active {
            widgets::with_alpha(palette.accent, 210)
        } else if resp.hovered() {
            Color32::from_white_alpha(26)
        } else {
            Color32::from_white_alpha(12)
        };
        let fg = if active { Color32::WHITE } else if resp.hovered() { palette.text_primary } else { palette.text_secondary };
        ui.painter().rect_filled(drect, 12.0 * fb, bg);
        if active {
            ui.painter().rect_stroke(drect, 12.0 * fb, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 255)));
        }
        ui.painter().text(drect.center(), Align2::CENTER_CENTER, label, font, fg);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

pub fn render_audio_fx_window(
    ctx: &egui::Context,
    audio: &mut AudioEngine,
    palette: &ThemePalette,
    open: &mut bool,
    sleep_timer: &mut SleepTimerMode,
) {
    let open_t = ctx.animate_bool_with_time(egui::Id::new("audio_studio_open_anim"), *open, 0.16);
    if !*open && open_t <= 0.01 {
        return;
    }

    let screen = ctx.screen_rect();
    let is_mobile = screen.width() < 540.0;
    let pad = if is_mobile { 14.0 } else { 16.0 };
    let panel_w = if is_mobile {
        (screen.width() - 24.0).clamp(240.0, 390.0)
    } else {
        (screen.width() - 36.0).clamp(280.0, 412.0)
    };
    let panel_h = if is_mobile {
        (screen.height() - 140.0).clamp(280.0, 560.0)
    } else {
        (screen.height() - 120.0).clamp(280.0, 560.0)
    };
    let base_rect = if is_mobile {
        Rect::from_center_size(screen.center(), vec2(panel_w, panel_h))
    } else {
        let x = (screen.max.x - panel_w - 18.0).max(screen.min.x + 14.0);
        let y = (screen.max.y - panel_h - 94.0).max(screen.min.y + 14.0);
        Rect::from_min_size(pos2(x, y), vec2(panel_w, panel_h))
    };
    let anim_scale = 0.94 + 0.06 * open_t;
    let slide_y = (1.0 - open_t) * 14.0;
    let panel_rect = Rect::from_center_size(
        pos2(base_rect.center().x, base_rect.center().y + slide_y),
        base_rect.size() * anim_scale,
    );
    let inner_w = (panel_rect.width() - pad * 2.0).max(200.0);
    let scroll_w = (inner_w - 16.0).max(180.0);

    egui::Area::new(egui::Id::new("audio_studio_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let scrim_resp = ui.allocate_rect(screen, Sense::click());
            if is_mobile {
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((145.0 * open_t) as u8));
            }
            if *open && scrim_resp.clicked() {
                if let Some(ptr) = ctx.pointer_interact_pos() {
                    if !panel_rect.contains(ptr) {
                        *open = false;
                    }
                }
            }

            let p = ui.painter();
            let rounding = if palette.is_liquid { 22.0 } else { 16.0 };
            if palette.is_liquid {
                let mat = crate::liquid_glass::LiquidGlassMaterial::panel();
                crate::liquid_glass::paint_liquid_glass(
                    p,
                    panel_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(panel_rect, rounding)],
                    0.0,
                    &mat,
                    false,
                    0.0,
                );
                p.rect_filled(panel_rect, rounding, Color32::from_rgba_unmultiplied(12, 18, 36, (150.0 * open_t) as u8));
            } else {
                p.rect_filled(panel_rect.translate(vec2(0.0, 8.0)), rounding, Color32::from_black_alpha((110.0 * open_t) as u8));
                p.rect_filled(panel_rect, rounding, widgets::with_alpha(palette.bg_card, (246.0 * open_t) as u8));
                p.rect_stroke(
                    panel_rect,
                    rounding,
                    Stroke::new(1.0_f32, widgets::with_alpha(palette.border_light, (140.0 * open_t) as u8)),
                );
            }

            let content_rect = panel_rect.shrink(pad);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            child.set_clip_rect(panel_rect);

            child.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.label(
                    egui::RichText::new("Audio Studio")
                        .family(widgets::bold())
                        .size(16.0)
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (cr, cresp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    let fb = widgets::button_feedback(ui, &cresp, cr.center(), 16.0, palette.accent);
                    if cresp.hovered() {
                        ui.painter().circle_filled(cr.center(), 13.0 * fb, Color32::from_white_alpha(22));
                    }
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(cr.center(), vec2(12.0, 12.0) * fb),
                        Icon::Close,
                        palette.text_secondary,
                    );
                    if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *open = false;
                    }
                });
            });
            child.add_space(6.0);
            let (div_r, _) = child.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
            child.painter().rect_filled(div_r, 0.0, palette.border);
            child.add_space(8.0);

            egui::ScrollArea::vertical()
                .id_salt("audio_studio_scroll")
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.set_width(scroll_w);
                    ui.set_max_width(scroll_w);
                    ui.spacing_mut().slider_width = (scroll_w - 8.0).max(150.0);
                    let cur_fx = audio.eq_snapshot().effect;
                    let card_bg = Color32::from_white_alpha(8);
                    let card_r = if palette.is_liquid { 14.0 } else { 10.0 };

                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .rounding(card_r)
                        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            let cw = (scroll_w - 24.0).max(160.0);
                            ui.set_width(cw);
                            ui.horizontal(|ui| {
                                ui.set_width(cw);
                                ui.label(egui::RichText::new("Audio Effects").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new(cur_fx.name()).family(widgets::semibold()).size(11.5).color(palette.accent));
                                });
                            });
                            ui.add_space(6.0);
                            let fx_items: Vec<(AudioEffect, &str, bool)> = AudioEffect::ALL
                                .iter()
                                .map(|&fx| (fx, fx.name(), cur_fx == fx))
                                .collect();
                            if let Some(chosen_fx) = render_wrapped_chips(ui, cw, &fx_items, "fx_effect", palette) {
                                audio.set_audio_effect(chosen_fx);
                            }
                        });

                    ui.add_space(10.0);

                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .rounding(card_r)
                        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            let cw = (scroll_w - 24.0).max(160.0);
                            ui.set_width(cw);
                            ui.horizontal(|ui| {
                                ui.set_width(cw);
                                ui.label(egui::RichText::new("Sleep Timer").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let status_text = match *sleep_timer {
                                        SleepTimerMode::Off => "Off".to_string(),
                                        SleepTimerMode::EndOfTrack => "End of track".to_string(),
                                        SleepTimerMode::Until(t) => {
                                            let rem = t.saturating_duration_since(Instant::now()).as_secs();
                                            format!("{}:{:02}", rem / 60, rem % 60)
                                        }
                                    };
                                    ui.label(egui::RichText::new(status_text).family(widgets::semibold()).size(11.5).color(palette.accent));
                                });
                            });
                            ui.add_space(6.0);
                            let sleep_items = [
                                (0u64, "Off", *sleep_timer == SleepTimerMode::Off),
                                (15, "15m", false),
                                (30, "30m", false),
                                (45, "45m", false),
                                (60, "60m", false),
                                (999, "End", *sleep_timer == SleepTimerMode::EndOfTrack),
                            ];
                            if let Some(sel) = render_wrapped_chips(ui, cw, &sleep_items, "sleep_chip", palette) {
                                *sleep_timer = match sel {
                                    0 => SleepTimerMode::Off,
                                    999 => SleepTimerMode::EndOfTrack,
                                    mins => SleepTimerMode::Until(Instant::now() + std::time::Duration::from_secs(mins * 60)),
                                };
                            }
                        });

                    ui.add_space(10.0);

                    let mut spd = audio.speed();
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .rounding(card_r)
                        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            let cw = (scroll_w - 24.0).max(160.0);
                            ui.set_width(cw);
                            ui.horizontal(|ui| {
                                ui.set_width(cw);
                                ui.label(egui::RichText::new("Playback Speed").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new(format!("{:.2}x", spd)).family(widgets::semibold()).size(11.5).color(palette.accent));
                                });
                            });
                            ui.add_space(6.0);
                            let spd_items = [
                                (0.85f32, "0.85x", (spd - 0.85).abs() < 0.01),
                                (1.0, "1.0x", (spd - 1.0).abs() < 0.01),
                                (1.15, "1.15x", (spd - 1.15).abs() < 0.01),
                                (1.25, "1.25x", (spd - 1.25).abs() < 0.01),
                                (1.5, "1.5x", (spd - 1.5).abs() < 0.01),
                            ];
                            if let Some(val) = render_wrapped_chips(ui, cw, &spd_items, "spd_chip", palette) {
                                audio.set_speed(val);
                                spd = val;
                            }
                            ui.add_space(4.0);
                            let spd_frac = ((spd - 0.5) / 1.25).clamp(0.0, 1.0);
                            if let Some(nf) = widgets::seek_bar(ui, cw, spd_frac, palette.accent, Color32::from_white_alpha(26)) {
                                let new_spd = ((0.5 + nf * 1.25) * 20.0).round() / 20.0;
                                audio.set_speed(new_spd.clamp(0.5, 1.75));
                            }
                        });

                    ui.add_space(10.0);

                    let eq = audio.eq_snapshot();
                    let eq_on = eq.enabled;
                    ui.horizontal(|ui| {
                        ui.set_width(scroll_w);
                        ui.label(egui::RichText::new("Equalizer").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (tr, tresp) = ui.allocate_exact_size(vec2(38.0, 20.0), Sense::click());
                            let t_anim = ui.ctx().animate_bool_with_time(tresp.id.with("eq_sw"), eq_on, 0.14);
                            ui.painter().rect_filled(tr, 10.0, widgets::mix(Color32::from_white_alpha(26), palette.accent, t_anim));
                            let kx = tr.min.x + 10.0 + 18.0 * t_anim;
                            ui.painter().circle_filled(pos2(kx, tr.center().y), 7.5, Color32::WHITE);
                            if tresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                audio.set_eq_enabled(!eq_on);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    let preset_items: Vec<(EqPreset, &str, bool)> = EqPreset::ALL
                        .iter()
                        .map(|&preset| (preset, preset.name(), eq.preset == preset))
                        .collect();
                    if let Some(chosen_preset) = render_wrapped_chips(ui, scroll_w, &preset_items, "eq_preset", palette) {
                        audio.set_eq_preset(chosen_preset);
                    }
                    ui.add_space(8.0);

                    let avail_w = (scroll_w - 14.0).max(170.0);
                    let gap_w = if avail_w < 290.0 { 2.5_f32 } else { 4.0_f32 };
                    let band_w = ((avail_w - gap_w * 9.0) / 10.0).clamp(16.0, 28.0);
                    let fader_h = 86.0_f32;
                    let total_w = band_w * 10.0 + gap_w * 9.0;
                    let (eq_box, _) = ui.allocate_exact_size(vec2(total_w, fader_h + 36.0), Sense::hover());

                    let deck = eq_box.expand2(vec2(6.0, 2.0));
                    widgets::glass_surface(
                        ui.painter(),
                        deck,
                        if palette.is_liquid { 14.0 } else { 10.0 },
                        false,
                        palette.is_liquid,
                        Color32::from_white_alpha(7),
                        palette.border,
                    );

                    let fader_top = eq_box.min.y + 16.0;
                    let fader_bot = fader_top + fader_h;
                    let fader_mid = (fader_top + fader_bot) * 0.5;
                    for (y, alpha) in [
                        (fader_top + fader_h * 0.25, 10u8),
                        (fader_mid, 24u8),
                        (fader_top + fader_h * 0.75, 10u8),
                    ] {
                        ui.painter().line_segment(
                            [pos2(deck.min.x + 8.0, y), pos2(deck.max.x - 8.0, y)],
                            Stroke::new(1.0_f32, Color32::from_white_alpha(alpha)),
                        );
                    }

                    let active_col = if eq.enabled { palette.accent } else { palette.text_dim };
                    let mut curve_pts: Vec<egui::Pos2> = Vec::with_capacity(10);
                    for (i, _) in EQ_LABELS.iter().enumerate() {
                        let db = eq.bands_db[i];
                        let bx = eq_box.min.x + i as f32 * (band_w + gap_w);
                        let frac = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
                        curve_pts.push(pos2(bx + band_w * 0.5, fader_bot - frac * fader_h));
                    }
                    if curve_pts.len() >= 2 {
                        ui.painter().add(egui::Shape::line(
                            curve_pts.clone(),
                            Stroke::new(5.0_f32, widgets::with_alpha(active_col, 26)),
                        ));
                        ui.painter().add(egui::Shape::line(
                            curve_pts,
                            Stroke::new(1.8_f32, widgets::with_alpha(active_col, 150)),
                        ));
                    }

                    for (i, label) in EQ_LABELS.iter().enumerate() {
                        let db = eq.bands_db[i];
                        let bx = eq_box.min.x + i as f32 * (band_w + gap_w);
                        let fader_rect = Rect::from_min_size(pos2(bx, fader_top), vec2(band_w, fader_h));
                        let resp = ui.interact(fader_rect, ui.id().with(("eq_fader", i)), Sense::click_and_drag());

                        let frac = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
                        let cx = fader_rect.center().x;
                        let knob_y = fader_bot - frac * fader_h;

                        let slot = Rect::from_center_size(pos2(cx, fader_mid), vec2(4.0, fader_h));
                        ui.painter().rect_filled(slot, 2.0, Color32::from_black_alpha(110));

                        let fill_top = knob_y.min(fader_mid);
                        let fill_bot = knob_y.max(fader_mid);
                        if (fill_bot - fill_top) > 1.0 {
                            let active_rect = Rect::from_min_max(pos2(cx - 2.0, fill_top), pos2(cx + 2.0, fill_bot));
                            ui.painter().rect_filled(active_rect, 2.0, active_col);
                        }

                        let hov = resp.hovered() || resp.dragged();
                        let cap_size = if hov { vec2(14.0, 8.0) } else { vec2(12.0, 6.5) };
                        let cap = Rect::from_center_size(pos2(cx, knob_y), cap_size);
                        if hov {
                            widgets::radial_glow(ui.painter(), cap.center(), 12.0, widgets::with_alpha(active_col, 65));
                        }
                        ui.painter().rect_filled(cap, 3.5, Color32::WHITE);
                        ui.painter().rect_stroke(cap, 3.5, Stroke::new(1.0_f32, widgets::with_alpha(active_col, 160)));

                        ui.painter().text(
                            pos2(cx, eq_box.min.y + 7.0),
                            Align2::CENTER_CENTER,
                            format!("{:+.0}", db),
                            FontId::proportional(9.5),
                            if hov { palette.text_primary } else { palette.text_dim },
                        );
                        ui.painter().text(
                            pos2(cx, fader_bot + 11.0),
                            Align2::CENTER_CENTER,
                            *label,
                            FontId::proportional(9.5),
                            if hov { palette.text_primary } else { palette.text_secondary },
                        );

                        if resp.double_clicked() {
                            audio.set_eq_band(i, 0.0);
                        } else if resp.clicked() || resp.dragged() {
                            if let Some(p) = resp.interact_pointer_pos() {
                                let new_frac = ((fader_bot - p.y) / fader_h).clamp(0.0, 1.0);
                                let new_db = (new_frac * 24.0 - 12.0).round();
                                audio.set_eq_band(i, new_db);
                            }
                        }
                        if hov {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                    }
                    ui.add_space(20.0);
                });
        });
}
