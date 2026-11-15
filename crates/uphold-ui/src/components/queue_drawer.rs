use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::time::Instant;
use uphold_audio::{AudioEngine, EqPreset, EQ_LABELS};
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
) {
    let rect = ui.max_rect();
    if palette.is_liquid {
        let glass_rect = rect.shrink2(vec2(6.0, 8.0));
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            glass_rect,
            &[crate::liquid_glass::GlassPrim::rounded(glass_rect, 20.0)],
            0.0,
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
            egui::RichText::new("Up Next")
                .family(widgets::bold())
                .size(16.0)
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(14.0);
            if widgets::icon_button(ui, Icon::Close, 28.0, palette.text_secondary, palette.text_primary).clicked() {
                *open = false;
            }
            if !audio.queue().is_empty() && ui.small_button("Clear").clicked() {
                audio.clear_queue();
            }
        });
    });

    ui.add_space(10.0);

    let status = audio.status();
    if let Some(ref cur) = status.current_track {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(egui::RichText::new("NOW PLAYING").family(widgets::bold()).size(10.5).color(palette.text_dim));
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
            ui.label(egui::RichText::new("NOW PLAYING").family(widgets::bold()).size(10.5).color(palette.text_dim));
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
            ui.label(egui::RichText::new("Queue is empty").size(13.5).color(palette.text_secondary));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Right-click any song to add it here").size(11.5).color(palette.text_dim));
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

pub fn render_audio_fx_window(
    ctx: &egui::Context,
    audio: &mut AudioEngine,
    palette: &ThemePalette,
    open: &mut bool,
    sleep_timer: &mut SleepTimerMode,
) {
    if !*open {
        return;
    }

    let mut is_open = *open;
    egui::Window::new("Audio Studio")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(vec2(356.0, 340.0))
        .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-18.0, -94.0))
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(if palette.is_liquid { Color32::from_rgba_unmultiplied(16, 24, 48, 210) } else { palette.bg_card })
                .stroke(Stroke::new(if palette.is_liquid { 1.2_f32 } else { 1.0_f32 }, palette.border_light))
                .rounding(if palette.is_liquid { 20.0 } else { 14.0 })
                .inner_margin(16.0),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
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
                    ui.label(egui::RichText::new(status_text).size(11.5).color(palette.accent));
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                if ui.selectable_label(*sleep_timer == SleepTimerMode::Off, "Off").clicked() {
                    *sleep_timer = SleepTimerMode::Off;
                }
                for mins in [15u64, 30, 45, 60] {
                    if ui.small_button(format!("{}m", mins)).clicked() {
                        *sleep_timer = SleepTimerMode::Until(Instant::now() + std::time::Duration::from_secs(mins * 60));
                    }
                }
                if ui.selectable_label(*sleep_timer == SleepTimerMode::EndOfTrack, "End").clicked() {
                    *sleep_timer = SleepTimerMode::EndOfTrack;
                }
            });

            ui.add_space(10.0);

            let mut spd = audio.speed();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Speed").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{:.2}x", spd)).size(11.5).color(palette.accent));
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (label, val) in [("0.85x", 0.85f32), ("1.0x", 1.0), ("1.15x", 1.15), ("1.25x", 1.25), ("1.5x", 1.5)] {
                    if ui.selectable_label((spd - val).abs() < 0.01, label).clicked() {
                        audio.set_speed(val);
                    }
                }
            });
            if ui.add(egui::Slider::new(&mut spd, 0.5..=1.75).step_by(0.05).show_value(false)).changed() {
                audio.set_speed(spd);
            }

            ui.add_space(10.0);

            let eq = audio.eq_snapshot();
            let mut eq_on = eq.enabled;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Equalizer").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.checkbox(&mut eq_on, "On").changed() {
                        audio.set_eq_enabled(eq_on);
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for preset in EqPreset::ALL {
                    if ui.selectable_label(eq.preset == preset, preset.name()).clicked() {
                        audio.set_eq_preset(preset);
                    }
                }
            });
            ui.add_space(8.0);

            let band_w = 28.0_f32;
            let fader_h = 86.0_f32;
            let total_w = band_w * 10.0 + 4.0 * 9.0;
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
                let bx = eq_box.min.x + i as f32 * (band_w + 4.0);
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
                let bx = eq_box.min.x + i as f32 * (band_w + 4.0);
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
        });

    *open = is_open;
}
