use crate::cast::{CastManager, CastProtocol};
use crate::firebase::ListenRoomState;
use crate::music_video::MusicVideoPlayer;
use crate::theme::{format_hex_color, parse_hex_color, ThemePalette, CURATED_CUSTOM_THEMES};
use crate::widgets::{self, Icon};
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Order, Rect, RichText, Sense, Stroke, Ui};
use uphold_audio::AudioEngine;
use uphold_core::config::AppConfig;
use uphold_core::models::{CustomBgStyle, ReverbPreset, ThemeMode, Track};

pub struct ListenTogetherUiState {
    pub active_room: Option<ListenRoomState>,
    pub is_host: bool,
    pub join_code_input: String,
    pub status_msg: Option<String>,
    pub last_sync_time: f64,
    pub busy: bool,
    pub socket: Option<crate::listen_sync::ListenSocketHandle>,
    pub last_sent_track_id: String,
    pub last_sent_playing: bool,
    pub expected_track_id: String,
    pub applying_room_sync: bool,
    pub pending_listen_seek: Option<(String, f64)>,
}

impl Default for ListenTogetherUiState {
    fn default() -> Self {
        Self {
            active_room: None,
            is_host: false,
            join_code_input: String::new(),
            status_msg: None,
            last_sync_time: 0.0,
            busy: false,
            socket: None,
            last_sent_track_id: String::new(),
            last_sent_playing: false,
            expected_track_id: String::new(),
            applying_room_sync: false,
            pending_listen_seek: None,
        }
    }
}

pub enum ListenTogetherAction {
    None,
    CreateRoom,
    JoinRoom(String),
    LeaveRoom,
}

pub fn glass_pill_chip(
    ui: &mut Ui,
    id: Id,
    label: &str,
    active: bool,
    accent: Color32,
    palette: &ThemePalette,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::new(12.0, if active { widgets::semibold() } else { egui::FontFamily::Proportional }),
        palette.text_primary,
    );
    let w = (galley.size().x + 26.0).clamp(64.0, 220.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let fb = widgets::button_feedback(ui, &resp, rect.center(), 18.0, accent);
    let dr = Rect::from_center_size(rect.center(), rect.size() * fb);
    let hov_t = ui.ctx().animate_bool_with_time(id.with("hov"), resp.hovered(), 0.14);

    let fill = if active {
        widgets::mix(palette.bg_card, accent, if palette.is_liquid { 0.34 } else { 0.28 })
    } else if palette.is_liquid {
        widgets::mix(Color32::from_white_alpha(14), accent, 0.12 * hov_t)
    } else {
        widgets::mix(palette.bg_card, palette.bg_hover, hov_t)
    };
    let border = if active {
        accent
    } else if resp.hovered() {
        widgets::with_alpha(accent, 145)
    } else {
        palette.border
    };
    let r = (dr.height() * 0.5).max(8.0);
    ui.painter().rect_filled(dr, r, fill);
    ui.painter().rect_stroke(dr, r, Stroke::new(if active { 1.3_f32 } else { 1.0_f32 }, border));
    let fg = if active {
        Color32::WHITE
    } else {
        widgets::mix(palette.text_secondary, palette.text_primary, hov_t)
    };
    ui.painter().text(
        dr.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.0 * fb, if active { widgets::semibold() } else { egui::FontFamily::Proportional }),
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn glass_action_btn(
    ui: &mut Ui,
    id: Id,
    label: &str,
    size: egui::Vec2,
    primary: bool,
    enabled: bool,
    palette: &ThemePalette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let fb = if enabled {
        widgets::button_feedback(ui, &resp, rect.center(), 24.0, palette.accent)
    } else {
        1.0
    };
    let dr = Rect::from_center_size(rect.center(), rect.size() * fb);
    let hov_t = if enabled {
        ui.ctx().animate_bool_with_time(id.with("hov"), resp.hovered(), 0.14)
    } else {
        0.0
    };
    let r = (palette.corner_radius.min(dr.height() * 0.5)).clamp(8.0, dr.height() * 0.5);
    if !enabled {
        ui.painter().rect_filled(dr, r, widgets::with_alpha(palette.bg_card, 140));
        ui.painter().rect_stroke(dr, r, Stroke::new(1.0_f32, palette.border));
        ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, FontId::new(12.5, widgets::semibold()), palette.text_dim);
        return resp;
    }
    if primary {
        let base_c = widgets::mix(palette.accent, Color32::WHITE, 0.14 * hov_t);
        ui.painter().rect_filled(dr, r, base_c);
        ui.painter().rect_stroke(dr, r, Stroke::new(1.0_f32, Color32::from_white_alpha(65)));
        ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, FontId::new(12.5 * fb, widgets::semibold()), Color32::WHITE);
    } else {
        let fill = if palette.is_liquid {
            widgets::mix(Color32::from_white_alpha(18), palette.accent, 0.15 * hov_t)
        } else {
            widgets::mix(palette.bg_card, palette.bg_hover, hov_t)
        };
        ui.painter().rect_filled(dr, r, fill);
        ui.painter().rect_stroke(dr, r, Stroke::new(1.0_f32, if resp.hovered() { palette.border_light } else { palette.border }));
        ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, FontId::new(12.5 * fb, widgets::semibold()), palette.text_primary);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn glass_slider_row(
    ui: &mut Ui,
    id: Id,
    label: &str,
    value: &mut f32,
    min_v: f32,
    max_v: f32,
    suffix: &str,
    palette: &ThemePalette,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width().max(200.0);
    let badge_text = format!("{:.0}{}", *value, suffix);
    ui.horizontal(|ui| {
        ui.set_width(total_w);
        ui.label(RichText::new(label).family(widgets::semibold()).size(12.5).color(palette.text_primary));
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (badge_r, _) = ui.allocate_exact_size(vec2(52.0, 22.0), Sense::hover());
            ui.painter().rect_filled(badge_r, 11.0, widgets::with_alpha(palette.accent, 28));
            ui.painter().text(
                badge_r.center(),
                Align2::CENTER_CENTER,
                badge_text,
                FontId::new(11.5, widgets::semibold()),
                palette.accent,
            );

            ui.add_space(10.0);
            let track_w = (ui.available_width() - 6.0).max(80.0);
            let (sr, sresp) = ui.allocate_exact_size(vec2(track_w, 28.0), Sense::click_and_drag());
            let mut frac = ((*value - min_v) / (max_v - min_v).max(0.0001)).clamp(0.0, 1.0);
            if sresp.dragged() {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new("uphold_slider_drag"), true));
            }
            if sresp.clicked() || sresp.dragged() {
                if let Some(pos) = sresp.interact_pointer_pos() {
                    frac = ((pos.x - sr.min.x) / sr.width().max(1.0)).clamp(0.0, 1.0);
                    *value = min_v + frac * (max_v - min_v);
                    changed = true;
                }
            }

            let act_t = ui.ctx().animate_bool_with_time(
                id.with("act"),
                sresp.hovered() || sresp.dragged(),
                0.12,
            );
            let p = ui.painter();
            let rail_h = 6.0 + 1.5 * act_t;
            let rail = Rect::from_center_size(sr.center(), vec2(sr.width(), rail_h));
            p.rect_filled(rail, rail_h * 0.5, Color32::from_white_alpha(28));
            let fill_w = (rail.width() * frac).max(rail_h);
            let fill_r = Rect::from_min_size(rail.min, vec2(fill_w, rail_h));
            let fill_col = widgets::mix(palette.accent, Color32::WHITE, 0.14 * act_t);
            p.rect_filled(fill_r, rail_h * 0.5, fill_col);

            let kx = (rail.min.x + rail.width() * frac).clamp(rail.min.x + 6.0, rail.max.x - 6.0);
            let kpos = pos2(kx, rail.center().y);
            if act_t > 0.01 {
                p.circle_filled(kpos, 13.0 * act_t, widgets::with_alpha(palette.accent, (64.0 * act_t) as u8));
            }
            let rad = 7.5 + 2.0 * act_t;
            p.circle_filled(kpos, rad, Color32::WHITE);
            p.circle_stroke(kpos, rad, Stroke::new(1.5_f32, palette.accent));
            sresp.on_hover_cursor(egui::CursorIcon::PointingHand);
        });
    });
    ui.add_space(4.0);
    changed
}

pub fn color_token_card(
    ui: &mut Ui,
    width: f32,
    label: &str,
    hex_value: &mut String,
    fallback: Color32,
    palette: &ThemePalette,
    on_save: &mut bool,
) {
    ui.allocate_ui(vec2(width, 46.0), |ui| {
        let mut color = parse_hex_color(hex_value, fallback);
        let (card_r, _) = ui.allocate_exact_size(vec2(width, 46.0), Sense::hover());
        let bg = if palette.is_liquid {
            Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        } else {
            Color32::from_white_alpha(10)
        };
        ui.painter().rect_filled(card_r, 12.0, bg);
        ui.painter().rect_stroke(card_r, 12.0, Stroke::new(1.0_f32, palette.border));

        let sw_r = Rect::from_min_size(pos2(card_r.min.x + 8.0, card_r.center().y - 13.0), vec2(32.0, 26.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(sw_r), |ui| {
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                *hex_value = format_hex_color(color);
                *on_save = true;
            }
        });

        let tx = sw_r.max.x + 10.0;
        let tw = (card_r.max.x - tx - 8.0).max(40.0);
        widgets::text_fit(
            ui.painter(),
            pos2(tx, card_r.center().y - 13.0),
            tw,
            label,
            FontId::new(12.0, widgets::semibold()),
            palette.text_primary,
        );
        widgets::text_fit(
            ui.painter(),
            pos2(tx, card_r.center().y + 3.0),
            tw,
            hex_value.as_str(),
            FontId::new(10.5, egui::FontFamily::Monospace),
            palette.text_dim,
        );
    });
}

fn clean_color_row(
    ui: &mut Ui,
    label: &str,
    hex_value: &mut String,
    fallback: Color32,
    palette: &ThemePalette,
    on_save: &mut bool,
) {
    let w = ui.available_width().max(180.0);
    color_token_card(ui, w, label, hex_value, fallback, palette, on_save);
    ui.add_space(6.0);
}

pub fn render_reverb_ambience_card(
    ui: &mut Ui,
    config: &mut AppConfig,
    audio: &AudioEngine,
    palette: &ThemePalette,
    on_save: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("Reverb & Ambience"))
                    .family(widgets::semibold())
                    .size(15.0)
                    .color(palette.text_primary),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(config.playback.reverb_preset.subtitle())
                    .size(12.0)
                    .color(palette.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let preview_lbl = crate::i18n::t("Test Echo");
            if glass_action_btn(
                ui,
                ui.id().with("rev_test_echo"),
                preview_lbl,
                vec2(98.0, 30.0),
                false,
                true,
                palette,
            )
            .clicked()
            {
                let preset = if config.playback.reverb_preset == ReverbPreset::Off {
                    ReverbPreset::ConcertHall
                } else {
                    config.playback.reverb_preset
                };
                let mix = config.playback.reverb_mix.max(preset.default_mix());
                audio.play_reverb_test_pulse(preset, mix);
            }
        });
    });
    ui.add_space(10.0);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for preset in ReverbPreset::ALL {
            let active = config.playback.reverb_preset == preset;
            if glass_pill_chip(ui, ui.id().with(("rev_chip", preset.label())), crate::i18n::t(preset.label()), active, palette.accent, palette).clicked() {
                config.playback.reverb_preset = preset;
                config.playback.reverb_mix = preset.default_mix();
                audio.set_reverb(preset, config.playback.reverb_mix);
                *on_save = true;
            }
        }
    });

    ui.add_space(10.0);
    paint_reverb_room_preview(
        ui,
        config.playback.reverb_preset,
        config.playback.reverb_mix,
        palette,
    );

    if config.playback.reverb_preset != ReverbPreset::Off {
        ui.add_space(10.0);
        let mut pct = (config.playback.reverb_mix * 100.0).round();
        if glass_slider_row(
            ui,
            ui.id().with("rev_mix_sl"),
            crate::i18n::t("Ambience Mix"),
            &mut pct,
            5.0,
            85.0,
            "%",
            palette,
        ) {
            config.playback.reverb_mix = (pct / 100.0).clamp(0.0, 0.85);
            audio.set_reverb(config.playback.reverb_preset, config.playback.reverb_mix);
            *on_save = true;
        }
    }
}

pub fn paint_reverb_room_preview(
    ui: &mut Ui,
    preset: ReverbPreset,
    mix: f32,
    palette: &ThemePalette,
) {
    let w = ui.available_width().max(220.0);
    let h = 166.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);

    p.rect_filled(rect, 14.0, widgets::with_alpha(palette.bg_base, 220));
    p.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, palette.border));

    let time = ui.input(|i| i.time) as f32;
    let room_sz = preset.room_size();
    let fb = preset.feedback();
    let damp = preset.damping();

    let pad_x = (1.0 - room_sz) * (w * 0.14) + 18.0;
    let room_r = Rect::from_min_max(
        pos2(rect.min.x + pad_x, rect.min.y + 12.0),
        pos2(rect.max.x - pad_x, rect.min.y + 94.0),
    );

    let wall_col = if preset == ReverbPreset::Off {
        widgets::with_alpha(palette.text_dim, 85)
    } else {
        widgets::with_alpha(palette.accent, 140)
    };
    let room_fill = if preset == ReverbPreset::Off {
        widgets::with_alpha(palette.bg_card, 65)
    } else {
        widgets::with_alpha(palette.accent, (12.0 + mix * 24.0) as u8)
    };
    let room_round = match preset {
        ReverbPreset::ConcertHall | ReverbPreset::Cathedral => 16.0,
        ReverbPreset::Studio => 4.0,
        _ => 8.0,
    };
    p.rect_filled(room_r, room_round, room_fill);
    p.rect_stroke(room_r, room_round, Stroke::new(1.2_f32, wall_col));

    let src = pos2(room_r.min.x + 24.0, room_r.center().y);
    let ear = pos2(room_r.max.x - 24.0, room_r.center().y);
    let far_wall_x = room_r.max.x - 2.0;

    p.circle_filled(src, 5.5, palette.accent);
    p.circle_stroke(ear, 5.5, Stroke::new(1.5_f32, palette.text_primary));
    p.circle_filled(ear, 2.0, palette.text_primary);
    p.line_segment(
        [src + vec2(8.0, 0.0), ear - vec2(8.0, 0.0)],
        Stroke::new(1.3_f32, widgets::with_alpha(palette.text_primary, 130)),
    );

    if preset != ReverbPreset::Off && mix > 0.02 {
        let cycle = (time * (0.64 - room_sz * 0.22)).fract();
        let travel_span = (far_wall_x - src.x).max(40.0);
        let t_hit_far = 0.56_f32;
        let side_dist = (room_r.height() * 0.5).max(16.0);
        let t_hit_side = (t_hit_far * (side_dist / travel_span)).clamp(0.14, t_hit_far - 0.08);

        // Outgoing direct wavefront expands cleanly until hitting walls
        let out_prog = (cycle / t_hit_far).clamp(0.0, 1.0);
        let out_r = 6.0 + out_prog * (travel_span - 6.0);
        if cycle < 0.78 {
            let fade = if cycle < t_hit_far {
                1.0
            } else {
                (1.0 - (cycle - t_hit_far) / (0.78 - t_hit_far)).clamp(0.0, 1.0)
            };
            let a = (fade * 200.0).clamp(8.0, 210.0) as u8;
            p.circle_stroke(src, out_r, Stroke::new(1.5_f32, widgets::with_alpha(palette.accent, a)));
        }

        let echo_col = widgets::mix(palette.accent, Color32::from_rgb(120, 235, 255), 0.45);
        // Ceiling/floor early reflections spawn ONLY after the outgoing wave hits top/bottom walls
        if cycle >= t_hit_side {
            let side_u = ((cycle - t_hit_side) / (1.0 - t_hit_side)).clamp(0.0, 1.0);
            let top_b = pos2(src.x + travel_span * 0.36, room_r.min.y + 2.0);
            let bot_b = pos2(src.x + travel_span * 0.36, room_r.max.y - 2.0);
            let secondary_r = 3.0 + side_u * (room_r.height() * 0.92);
            let sec_a = ((1.0 - side_u) * 95.0 * fb).clamp(4.0, 110.0) as u8;
            p.circle_stroke(top_b, secondary_r, Stroke::new(1.0_f32, widgets::with_alpha(echo_col, sec_a)));
            p.circle_stroke(bot_b, secondary_r, Stroke::new(1.0_f32, widgets::with_alpha(echo_col, sec_a)));
        }

        // Far wall bounce ripples back ONLY AFTER the wavefront actually reaches far_wall_x
        if cycle >= t_hit_far {
            let ret_u = ((cycle - t_hit_far) / (1.0 - t_hit_far)).clamp(0.0, 1.0);
            let bounce_origin = pos2(far_wall_x, room_r.center().y);
            let ret_r = 4.0 + ret_u * (travel_span * (0.72 + fb * 0.40));
            let echo_a = ((1.0 - ret_u) * (115.0 + mix * 140.0) * (1.0 - damp * 0.35)).clamp(8.0, 215.0) as u8;
            p.circle_stroke(bounce_origin, ret_r, Stroke::new(1.4_f32, widgets::with_alpha(echo_col, echo_a)));
        }

        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    // Echo impulse timeline at bottom: Direct sound peak + decaying echo returns coming back
    let ir_r = Rect::from_min_max(pos2(rect.min.x + 14.0, room_r.max.y + 8.0), pos2(rect.max.x - 14.0, rect.max.y - 22.0));
    p.rect_filled(ir_r, 6.0, Color32::from_white_alpha(8));
    let baseline_y = ir_r.max.y - 3.0;
    let spikes = 18usize;
    let max_bar_h = (ir_r.height() - 6.0).max(8.0);
    for i in 0..spikes {
        let u = i as f32 / (spikes - 1) as f32;
        let x = ir_r.min.x + 10.0 + u * (ir_r.width() - 20.0);
        let amp = if i == 0 {
            1.0
        } else if preset == ReverbPreset::Off || mix <= 0.02 {
            0.0
        } else {
            let gap_scale = 0.55 + fb * 0.55;
            let echo_env = ((-u * (3.2 - fb * 2.1)) / gap_scale).exp();
            let ripple = if i % 2 == 1 { 0.85 } else { 0.62 };
            (echo_env * mix * 1.45 * ripple).clamp(0.0, 0.92)
        };
        let bh = (amp * max_bar_h).max(if i == 0 { 8.0 } else { 0.0 });
        let col = if i == 0 {
            palette.text_primary
        } else {
            Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), (90.0 + amp * 165.0) as u8)
        };
        if bh > 0.5 {
            p.line_segment([pos2(x, baseline_y), pos2(x, baseline_y - bh)], Stroke::new(3.0_f32, col));
        }
    }

    let rt60 = match preset {
        ReverbPreset::Off => "Direct dry signal • 0s echo",
        ReverbPreset::SmallRoom => "0.5s tight early reflections",
        ReverbPreset::Studio => "0.7s controlled booth decay",
        ReverbPreset::BigEmptyRoom => "1.8s distinct slapback echoes returning",
        ReverbPreset::ConcertHall => "2.6s wide stereo auditorium bloom",
        ReverbPreset::Cathedral => "4.5s deep lingering spatial wash",
    };
    p.text(
        pos2(rect.min.x + 14.0, rect.max.y - 10.0),
        Align2::LEFT_CENTER,
        rt60,
        FontId::new(10.5, egui::FontFamily::Proportional),
        palette.text_secondary,
    );
    p.text(
        pos2(rect.max.x - 14.0, rect.max.y - 10.0),
        Align2::RIGHT_CENTER,
        if preset == ReverbPreset::Off { "Dry".to_string() } else { format!("Mix {}%", (mix * 100.0).round() as i32) },
        FontId::new(10.5, widgets::semibold()),
        palette.accent,
    );
}

pub fn render_language_card(
    ui: &mut Ui,
    config: &mut AppConfig,
    palette: &ThemePalette,
    on_save: &mut bool,
) {
    ui.label(
        RichText::new(crate::i18n::t("Language"))
            .family(widgets::semibold())
            .size(13.0)
            .color(palette.text_primary),
    );
    ui.add_space(6.0);
    let opts = crate::i18n::language_dropdown_options();
    let mut lang_idx = crate::i18n::language_index(&config.general.language);
    let dd_w = ui.available_width().clamp(180.0, 280.0);
    if widgets::animated_dropdown(ui, "settings_language_dd", &mut lang_idx, &opts, dd_w, palette) {
        if let Some(info) = crate::i18n::LANGUAGES.get(lang_idx) {
            config.general.language = info.code.to_string();
            crate::i18n::set_active_language(info.code);
            *on_save = true;
        }
    }
}

pub fn render_extra_custom_theme_controls(
    ui: &mut Ui,
    config: &mut AppConfig,
    palette: &ThemePalette,
    on_save: &mut bool,
) {
    let surf_fb = Color32::from_rgb(20, 20, 29);
    let acc2_fb = Color32::from_rgb(56, 189, 248);
    let aw = ui.available_width().max(200.0);
    if aw >= 420.0 {
        let half = ((aw - 10.0) * 0.5).floor();
        ui.horizontal(|ui| {
            color_token_card(ui, half, crate::i18n::t("Sub-Surface Fill"), &mut config.appearance.custom_surface, surf_fb, palette, on_save);
            ui.add_space(10.0);
            color_token_card(ui, half, crate::i18n::t("Secondary Accent"), &mut config.appearance.custom_accent_2, acc2_fb, palette, on_save);
        });
        ui.add_space(6.0);
    } else {
        clean_color_row(ui, crate::i18n::t("Sub-Surface Fill"), &mut config.appearance.custom_surface, surf_fb, palette, on_save);
        clean_color_row(ui, crate::i18n::t("Secondary Accent"), &mut config.appearance.custom_accent_2, acc2_fb, palette, on_save);
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new(crate::i18n::t("Quick Presets"))
            .family(widgets::semibold())
            .size(12.0)
            .color(palette.text_secondary),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for preset in CURATED_CUSTOM_THEMES {
            let sw = parse_hex_color(preset.primary, palette.accent);
            let active = config.appearance.custom_primary.eq_ignore_ascii_case(preset.primary)
                && config.appearance.custom_background.eq_ignore_ascii_case(preset.background);
            if glass_pill_chip(ui, ui.id().with(("th_preset", preset.name)), preset.name, active, sw, palette).clicked() {
                config.appearance.theme = ThemeMode::Custom;
                config.appearance.custom_primary = preset.primary.to_string();
                config.appearance.custom_accent_2 = preset.accent_2.to_string();
                config.appearance.custom_secondary = preset.secondary.to_string();
                config.appearance.custom_surface = preset.surface.to_string();
                config.appearance.custom_background = preset.background.to_string();
                config.appearance.custom_text = preset.text.to_string();
                config.appearance.custom_rounding = preset.rounding;
                config.appearance.custom_glass_opacity = preset.glass_opacity;
                config.appearance.custom_bg_style = preset.bg_style;
                *on_save = true;
            }
        }
    });

    ui.add_space(8.0);
    if glass_slider_row(
        ui,
        ui.id().with("cust_round_sl"),
        crate::i18n::t("Corner Radius"),
        &mut config.appearance.custom_rounding,
        4.0,
        24.0,
        "px",
        palette,
    ) {
        *on_save = true;
    }
    let mut glass_pct = (config.appearance.custom_glass_opacity * 100.0).round();
    if glass_slider_row(
        ui,
        ui.id().with("cust_glass_sl"),
        crate::i18n::t("Glass Opacity"),
        &mut glass_pct,
        45.0,
        100.0,
        "%",
        palette,
    ) {
        config.appearance.custom_glass_opacity = (glass_pct / 100.0).clamp(0.45, 1.0);
        *on_save = true;
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new(crate::i18n::t("Backdrop"))
            .family(widgets::semibold())
            .size(12.0)
            .color(palette.text_secondary),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for style in CustomBgStyle::ALL {
            let active = config.appearance.custom_bg_style == style;
            if glass_pill_chip(ui, ui.id().with(("bg_st", style.label())), style.label(), active, palette.accent, palette).clicked() {
                config.appearance.custom_bg_style = style;
                *on_save = true;
            }
        }
    });
}

pub fn render_cast_speakers_modal(
    ctx: &egui::Context,
    open: &mut bool,
    cast: &mut CastManager,
    audio: &AudioEngine,
    palette: &ThemePalette,
) {
    if !*open {
        return;
    }
    let screen = ctx.screen_rect();
    let w = (screen.width() - 32.0).clamp(280.0, 460.0);

    egui::Area::new(Id::new("cast_speakers_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(165));
            if resp.clicked() {
                *open = false;
            }
        });

    egui::Area::new(Id::new("cast_speakers_dialog"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let fill = if palette.is_liquid {
                Color32::from_rgba_unmultiplied(14, 20, 38, 224)
            } else {
                palette.bg_surface
            };
            egui::Frame::none()
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, palette.border_light))
                .rounding(20.0)
                .inner_margin(egui::Margin::same(20.0))
                .show(ui, |ui| {
                    ui.set_width(w - 40.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("Audio Output & Speakers"))
                                .family(widgets::bold())
                                .size(17.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (cr, cresp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            ui.painter().circle_filled(
                                cr.center(),
                                13.0,
                                if cresp.hovered() { Color32::from_white_alpha(32) } else { Color32::from_white_alpha(16) },
                            );
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(cr.center(), vec2(12.0, 12.0)), widgets::Icon::Close, palette.text_primary);
                            if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *open = false;
                            }
                            let scan_label = if cast.is_scanning() { crate::i18n::t("Scanning...") } else { crate::i18n::t("Scan LAN") };
                            if glass_action_btn(ui, ui.id().with("cast_scan"), scan_label, vec2(88.0, 28.0), false, !cast.is_scanning(), palette).clicked() {
                                cast.start_scan();
                            }
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("Local & Bluetooth Devices"))
                                .family(widgets::semibold())
                                .size(12.5)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if glass_action_btn(ui, ui.id().with("out_refresh"), crate::i18n::t("Refresh"), vec2(74.0, 24.0), false, true, palette).clicked() {
                                let fresh = audio.list_output_devices();
                                ctx.data_mut(|d| d.insert_temp(Id::new("uphold_cached_audio_outputs"), fresh));
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let outputs: Vec<String> = ctx.data_mut(|d| {
                        if let Some(cached) = d.get_temp::<Vec<String>>(Id::new("uphold_cached_audio_outputs")) {
                            cached
                        } else {
                            let fresh = audio.list_output_devices();
                            d.insert_temp(Id::new("uphold_cached_audio_outputs"), fresh.clone());
                            fresh
                        }
                    });
                    let active_out = audio.selected_output_device();
                    let mut sel_idx: usize = active_out
                        .as_deref()
                        .and_then(|cur| outputs.iter().position(|d| d == cur).map(|i| i + 1))
                        .unwrap_or(0);
                    let mut opts: Vec<(usize, &str)> = Vec::with_capacity(outputs.len() + 1);
                    opts.push((0, crate::i18n::t("System Default")));
                    for (idx, dev_name) in outputs.iter().enumerate() {
                        opts.push((idx + 1, dev_name.as_str()));
                    }
                    if widgets::animated_dropdown(ui, "audio_out_dd", &mut sel_idx, &opts, (w - 40.0).max(200.0), palette) {
                        if sel_idx == 0 {
                            match audio.set_output_device(None) {
                                Ok(()) => cast.status_msg = Some("Switched to System Default output.".to_string()),
                                Err(e) => cast.status_msg = Some(e),
                            }
                        } else if let Some(dev_name) = outputs.get(sel_idx - 1) {
                            match audio.set_output_device(Some(dev_name.clone())) {
                                Ok(()) => cast.status_msg = Some(format!("Switched output to {}", dev_name)),
                                Err(e) => cast.status_msg = Some(e),
                            }
                        }
                    }

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(crate::i18n::t("Network Speakers (DLNA / Chromecast / AirPlay)"))
                            .family(widgets::semibold())
                            .size(12.5)
                            .color(palette.text_primary),
                    );
                    if let Some(ref msg) = cast.status_msg {
                        ui.add_space(6.0);
                        ui.label(RichText::new(msg).size(11.5).color(palette.accent));
                    }
                    ui.add_space(8.0);

                    let devices = cast.devices_snapshot();
                    let status = audio.status();
                    if devices.is_empty() {
                        ui.label(
                            RichText::new(if cast.is_scanning() {
                                crate::i18n::t("Listening for nearby speakers...")
                            } else {
                                crate::i18n::t("No network speakers found yet. Ensure speakers are on the same Wi-Fi and tap Scan LAN.")
                            })
                            .size(12.0)
                            .color(palette.text_dim),
                        );
                    } else {
                        for (idx, dev) in devices.into_iter().enumerate() {
                            let is_active = cast.active_device.as_ref().map(|a| a.id == dev.id).unwrap_or(false);
                            egui::Frame::none()
                                .fill(if is_active { widgets::with_alpha(palette.accent, 28) } else { palette.bg_card })
                                .stroke(Stroke::new(1.0_f32, if is_active { palette.accent } else { palette.border }))
                                .rounding(12.0)
                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&dev.name).family(widgets::semibold()).size(13.0).color(palette.text_primary));
                                            ui.label(RichText::new(format!("{} • {}", dev.protocol.label(), dev.host)).size(11.0).color(palette.text_secondary));
                                        });
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if is_active {
                                                if glass_action_btn(ui, ui.id().with(("stop_cast", idx)), "Stop", vec2(66.0, 28.0), false, true, palette).clicked() {
                                                    cast.stop_casting();
                                                }
                                            } else {
                                                let lbl = match dev.protocol {
                                                    CastProtocol::Dlna => crate::i18n::t("Cast"),
                                                    _ => crate::i18n::t("Connect"),
                                                };
                                                if glass_action_btn(ui, ui.id().with(("do_cast", idx)), lbl, vec2(74.0, 28.0), true, true, palette).clicked() {
                                                    let title = status.current_track.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| "UPHOLD".to_string());
                                                    let artist = status.current_track.as_ref().map(|t| t.artist.clone()).unwrap_or_default();
                                                    cast.cast_file(dev.clone(), audio.current_file_path(), &title, &artist);
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }

                    if cast.is_scanning() {
                        ctx.request_repaint_after(std::time::Duration::from_millis(120));
                    }
                });
        });
}

pub fn render_listen_together_card_contents(
    ui: &mut Ui,
    lt: &mut ListenTogetherUiState,
    _signed_in: bool,
    palette: &ThemePalette,
    compact: bool,
) -> ListenTogetherAction {
    let mut action = ListenTogetherAction::None;
    let card_fill = if palette.is_liquid {
        Color32::from_rgba_unmultiplied(18, 24, 46, 175)
    } else {
        palette.bg_card
    };

    if let Some(ref room) = lt.active_room {
        egui::Frame::none()
            .fill(card_fill)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(18.0)
            .inner_margin(egui::Margin::same(if compact { 16.0 } else { 22.0 }))
            .show(ui, |ui| {
                let iw = ui.available_width().max(200.0);
                ui.set_width(iw);
                egui::Frame::none()
                    .fill(widgets::with_alpha(palette.accent, 24))
                    .stroke(Stroke::new(1.0_f32, palette.accent))
                    .rounding(14.0)
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{} {}", crate::i18n::t("Code").to_uppercase(), room.code))
                                    .family(widgets::bold())
                                    .size(20.0)
                                    .color(palette.text_primary),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if glass_action_btn(ui, ui.id().with("lt_copy"), "Copy", vec2(84.0, 32.0), false, true, palette).clicked() {
                                    ui.ctx().copy_text(room.code.clone());
                                    lt.status_msg = Some("Room code copied!".to_string());
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if lt.is_host {
                                format!("Hosting as {} — track changes & pauses sync live", room.host_name)
                            } else {
                                format!("Listening with {} — switching songs leaves room", room.host_name)
                            })
                            .size(12.5)
                            .color(palette.text_secondary),
                        );
                        if !room.track_title.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!("{} — {}", room.track_title, room.track_artist))
                                    .family(widgets::semibold())
                                    .size(13.5)
                                    .color(palette.accent),
                            );
                        }
                    });
                ui.add_space(12.0);
                if glass_action_btn(ui, ui.id().with("lt_leave"), crate::i18n::t("Leave Room"), vec2(138.0, 36.0), false, true, palette).clicked() {
                    action = ListenTogetherAction::LeaveRoom;
                }
                if let Some(ref msg) = lt.status_msg {
                    ui.add_space(10.0);
                    ui.label(RichText::new(msg).size(12.0).color(palette.accent));
                }
            });
        return action;
    }

    let total_w = ui.available_width().max(220.0);
    let two_col = !compact && total_w >= 500.0;
    let gap = 18.0;
    let panel_w = if two_col { ((total_w - gap) * 0.5).floor() } else { total_w };
    let pad_in = if compact { 18.0 } else { 24.0 };
    let panel_min_h = if two_col { 230.0 } else { 188.0 };

    let render_create_panel = |ui: &mut Ui, act: &mut ListenTogetherAction, lt: &mut ListenTogetherUiState| {
        ui.allocate_ui_with_layout(vec2(panel_w, panel_min_h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
            egui::Frame::none()
                .fill(card_fill)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(20.0)
                .inner_margin(egui::Margin::same(pad_in))
                .show(ui, |ui| {
                    let iw = (panel_w - pad_in * 2.0).max(160.0);
                    ui.set_width(iw);
                    ui.set_max_width(iw);
                    ui.set_min_height(panel_min_h - pad_in * 2.0);
                    ui.label(
                        RichText::new(crate::i18n::t("Create Room"))
                            .family(widgets::bold())
                            .size(18.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::i18n::t("Host a synchronized listening room so friends hear every track & pause together in real time."))
                                .size(12.5)
                                .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                    let rem = (panel_min_h - pad_in * 2.0 - 134.0).max(18.0);
                    ui.add_space(rem);
                    if glass_action_btn(
                        ui,
                        ui.id().with("lt_create"),
                        crate::i18n::t("Create"),
                        vec2(iw, 42.0),
                        true,
                        !lt.busy,
                        palette,
                    )
                    .clicked()
                    {
                        *act = ListenTogetherAction::CreateRoom;
                    }
                });
        });
    };

    let render_join_panel = |ui: &mut Ui, act: &mut ListenTogetherAction, lt: &mut ListenTogetherUiState| {
        ui.allocate_ui_with_layout(vec2(panel_w, panel_min_h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
            egui::Frame::none()
                .fill(card_fill)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(20.0)
                .inner_margin(egui::Margin::same(pad_in))
                .show(ui, |ui| {
                    let iw = (panel_w - pad_in * 2.0).max(160.0);
                    ui.set_width(iw);
                    ui.set_max_width(iw);
                    ui.set_min_height(panel_min_h - pad_in * 2.0);
                    ui.label(
                        RichText::new(crate::i18n::t("Join Room"))
                            .family(widgets::bold())
                            .size(18.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::i18n::t("Enter a room code shared by a friend to listen along automatically in real time."))
                                .size(12.5)
                                .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                    let rem = (panel_min_h - pad_in * 2.0 - 134.0).max(18.0);
                    ui.add_space(rem);

                    let (pill_r, _) = ui.allocate_exact_size(vec2(iw, 42.0), Sense::hover());
                    ui.painter().rect_filled(pill_r, 21.0, Color32::from_white_alpha(12));
                    ui.painter().rect_stroke(pill_r, 21.0, Stroke::new(1.0_f32, palette.border_light));

                    let check_sz = 32.0;
                    let check_r = Rect::from_min_size(
                        pos2(pill_r.max.x - check_sz - 5.0, pill_r.center().y - check_sz * 0.5),
                        vec2(check_sz, check_sz),
                    );
                    let text_r = Rect::from_min_max(
                        pos2(pill_r.min.x + 14.0, pill_r.min.y + 8.0),
                        pos2(check_r.min.x - 8.0, pill_r.max.y - 8.0),
                    );
                    let mut enter_pressed = false;
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(text_r), |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut lt.join_code_input)
                                .hint_text(RichText::new(crate::i18n::t("Code")).color(palette.text_dim))
                                .font(FontId::new(13.5, widgets::semibold()))
                                .text_color(palette.text_primary)
                                .frame(false)
                                .desired_width(text_r.width()),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_pressed = true;
                        }
                    });
                    let upper = lt.join_code_input.to_ascii_uppercase();
                    if upper != lt.join_code_input {
                        lt.join_code_input = upper;
                    }
                    let can_join = !lt.busy && lt.join_code_input.trim().len() >= 4;
                    let cresp = ui.interact(check_r, ui.id().with("lt_join_check"), Sense::click());
                    let bg = if can_join {
                        if cresp.hovered() {
                            widgets::mix(palette.accent, Color32::WHITE, 0.16)
                        } else {
                            palette.accent
                        }
                    } else {
                        Color32::from_white_alpha(20)
                    };
                    ui.painter().circle_filled(check_r.center(), check_sz * 0.5, bg);
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(check_r.center(), vec2(15.0, 15.0)),
                        Icon::Check,
                        if can_join { Color32::WHITE } else { palette.text_dim },
                    );
                    if can_join && (cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || enter_pressed) {
                        *act = ListenTogetherAction::JoinRoom(lt.join_code_input.trim().to_uppercase());
                    }
                });
        });
    };

    if two_col {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            render_create_panel(ui, &mut action, lt);
            ui.add_space(gap);
            render_join_panel(ui, &mut action, lt);
        });
    } else {
        render_create_panel(ui, &mut action, lt);
        ui.add_space(12.0);
        render_join_panel(ui, &mut action, lt);
    }

    if let Some(ref msg) = lt.status_msg {
        ui.add_space(12.0);
        ui.label(RichText::new(msg).size(12.5).color(palette.accent));
    }
    action
}

pub fn render_listen_together_view(
    ui: &mut Ui,
    lt: &mut ListenTogetherUiState,
    signed_in: bool,
    palette: &ThemePalette,
) -> ListenTogetherAction {
    let mut action = ListenTogetherAction::None;
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.35, full.min.y + 40.0),
        full.width().max(540.0) * 0.55,
        widgets::with_alpha(palette.accent, 34),
    );
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 560.0;
        let pad = if compact { 18.0 } else { 40.0 };
        let w = (ui.available_width() - pad * 2.0).max(220.0);
        ui.add_space(if compact { 18.0 } else { 34.0 });
        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    widgets::paint_icon(ui.painter(), ir, Icon::Users, palette.accent);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(crate::i18n::t("Listen Together"))
                            .family(widgets::bold())
                            .size(if compact { 26.0 } else { 32.0 })
                            .color(palette.text_primary),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(crate::i18n::t("Host or join a live synchronized listening room"))
                        .size(13.5)
                        .color(palette.text_secondary),
                );
                ui.add_space(20.0);
                action = render_listen_together_card_contents(ui, lt, signed_in, palette, compact);

                if lt.active_room.is_none() {
                    ui.add_space(22.0);
                    let cols = if compact { 1 } else { 3 };
                    let gap = 14.0;
                    let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                    let features = [
                        (Icon::Disc, "Real-Time Sync", "Host playback, seeks, and track skips stay tightly synchronized for everyone in the room."),
                        (Icon::Queue, "Smart Preloading", "Upcoming queue tracks are automatically pre-buffered so transitions play without dead air."),
                        (Icon::Play, "Instant Playback", "Songs start streaming right away while the rest of the audio loads cleanly in the background."),
                    ];
                    if cols == 1 {
                        for (ic, title, desc) in features {
                            let (cr, _) = ui.allocate_exact_size(vec2(cw, 96.0), Sense::hover());
                            widgets::glass_surface(ui.painter(), cr, if palette.is_liquid { 16.0 } else { 12.0 }, false, palette.is_liquid, palette.bg_card, palette.border);
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(cr.min.x + 24.0, cr.min.y + 26.0), vec2(16.0, 16.0)), ic, palette.accent);
                            ui.painter().text(pos2(cr.min.x + 42.0, cr.min.y + 26.0), Align2::LEFT_CENTER, title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                            let mut job = egui::text::LayoutJob::simple(desc.to_string(), FontId::proportional(12.0), palette.text_secondary, (cw - 32.0).max(80.0));
                            job.wrap.max_width = (cw - 32.0).max(80.0);
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(pos2(cr.min.x + 16.0, cr.min.y + 44.0), g, palette.text_secondary);
                            ui.add_space(10.0);
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (ic, title, desc) in features {
                                let (cr, _) = ui.allocate_exact_size(vec2(cw, 114.0), Sense::hover());
                                widgets::glass_surface(ui.painter(), cr, if palette.is_liquid { 16.0 } else { 12.0 }, false, palette.is_liquid, palette.bg_card, palette.border);
                                widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(cr.min.x + 24.0, cr.min.y + 26.0), vec2(16.0, 16.0)), ic, palette.accent);
                                ui.painter().text(pos2(cr.min.x + 42.0, cr.min.y + 26.0), Align2::LEFT_CENTER, title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                                let mut job = egui::text::LayoutJob::simple(desc.to_string(), FontId::proportional(12.0), palette.text_secondary, (cw - 32.0).max(80.0));
                                job.wrap.max_width = (cw - 32.0).max(80.0);
                                let g = ui.painter().layout_job(job);
                                ui.painter().galley(pos2(cr.min.x + 16.0, cr.min.y + 46.0), g, palette.text_secondary);
                            }
                        });
                    }
                    ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 36.0 });
                }
            });
        });
    });
    action
}

pub fn render_music_video_overlay(
    ui: &mut Ui,
    rect: Rect,
    mv: &mut MusicVideoPlayer,
    track: &Track,
    palette: &ThemePalette,
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 16.0, Color32::from_rgba_unmultiplied(8, 10, 18, 236));
    p.rect_stroke(rect, 16.0, Stroke::new(1.0_f32, palette.border_light));

    let inner = rect.shrink(14.0);
    let header_r = Rect::from_min_max(inner.min, pos2(inner.max.x, inner.min.y + 32.0));
    let video_r = Rect::from_min_max(pos2(inner.min.x, header_r.max.y + 8.0), inner.max);

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(header_r), |ui| {
        ui.horizontal(|ui| {
            let heading = mv.info.as_ref().map(|i| i.title.as_str()).unwrap_or(&track.title);
            ui.label(
                RichText::new(format!("{} • {}", crate::i18n::t("Music Video"), heading))
                    .family(widgets::semibold())
                    .size(13.0)
                    .color(Color32::WHITE),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if glass_action_btn(ui, ui.id().with("mv_close"), "✕", vec2(30.0, 26.0), false, true, palette).clicked() {
                    mv.disable();
                }
                if let Some(ref info) = mv.info {
                    if glass_action_btn(ui, ui.id().with("mv_open"), "Open in Browser", vec2(118.0, 26.0), false, true, palette).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&info.watch_url));
                    }
                }
            });
        });
    });

    if let Some(ref tex) = mv.texture {
        let aspect = 16.0 / 9.0;
        let vw = video_r.width().min(video_r.height() * aspect);
        let vh = vw / aspect;
        let fit = Rect::from_center_size(video_r.center(), vec2(vw, vh));
        p.image(tex.id(), fit, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    } else if mv.loading {
        p.text(video_r.center(), Align2::CENTER_CENTER, "Finding official music video...", FontId::new(14.0, egui::FontFamily::Proportional), palette.text_secondary);
    } else if let Some(ref err) = mv.error {
        p.text(video_r.center(), Align2::CENTER_CENTER, err, FontId::new(13.0, egui::FontFamily::Proportional), palette.text_secondary);
    } else if let Some(ref info) = mv.info {
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(video_r), |ui| {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(&info.title).family(widgets::semibold()).size(15.0).color(Color32::WHITE));
                    ui.add_space(10.0);
                    if glass_action_btn(ui, ui.id().with("mv_watch"), "Watch Official Music Video", vec2(210.0, 38.0), true, true, palette).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&info.watch_url));
                    }
                });
            });
        });
    }
}
