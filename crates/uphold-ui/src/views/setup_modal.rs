use egui::{pos2, vec2, Align2, Color32, FontId, Id, Order, RichText, Sense, Stroke, TextureHandle};
use uphold_core::config::AppConfig;
use uphold_core::models::ThemeMode;
use crate::theme::ThemePalette;
use crate::widgets;

pub fn render_setup_modal(
    ctx: &egui::Context,
    config: &mut AppConfig,
    palette: &ThemePalette,
    logo_texture: Option<&TextureHandle>,
    on_finish_setup: &mut bool,
) {
    let screen_rect = ctx.screen_rect();
    let compact = screen_rect.width() < 540.0;
    let modal_w = (screen_rect.width() - 32.0).clamp(280.0, 500.0);
    let pad = if compact { 20.0 } else { 28.0 };
    let inner_w = modal_w - pad * 2.0;

    egui::Area::new(Id::new("setup_modal_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen_rect.size(), Sense::click());
            ui.painter().rect_filled(
                screen_rect,
                0.0,
                Color32::from_rgba_premultiplied(5, 7, 12, 210),
            );
        });

    egui::Area::new(Id::new("setup_modal_dialog"))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let max_h = (screen_rect.height() - 36.0).max(320.0);
            let card_bg = if palette.is_liquid {
                Color32::from_rgba_unmultiplied(14, 20, 38, 224)
            } else {
                palette.bg_surface
            };
            let card_border = if palette.is_liquid {
                Color32::from_rgba_unmultiplied(195, 236, 255, 78)
            } else {
                palette.border_light
            };
            let rounding = if palette.is_liquid { 24.0 } else { 20.0 };

            let frame = egui::Frame::none()
                .fill(card_bg)
                .stroke(Stroke::new(1.1_f32, card_border))
                .rounding(rounding)
                .shadow(egui::epaint::Shadow {
                    offset: vec2(0.0, 16.0),
                    blur: 36.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(165),
                })
                .inner_margin(egui::Margin::same(pad));

            frame.show(ui, |ui| {
                ui.set_width(inner_w);
                ui.set_max_height(max_h - pad * 2.0);
                let card_rect = ui.max_rect().expand(pad);
                widgets::radial_glow(
                    &ui.painter().with_clip_rect(card_rect),
                    pos2(card_rect.center().x, card_rect.min.y + 36.0),
                    modal_w * 0.7,
                    widgets::with_alpha(palette.accent, 34),
                );

                egui::ScrollArea::vertical()
                    .id_salt("setup_modal_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let logo_sz = if compact { 52.0 } else { 58.0 };
                            let (logo_rect, _) = ui.allocate_exact_size(vec2(logo_sz, logo_sz), Sense::hover());
                            if let Some(tex) = logo_texture {
                                widgets::artwork(ui, logo_rect, Some(tex), 14.0, palette.bg_card);
                            } else {
                                ui.painter().rect_filled(logo_rect, 14.0, palette.bg_card);
                                widgets::paint_uphold_logo(ui.painter(), logo_rect.shrink(12.0), palette.accent);
                            }
                            ui.painter().rect_stroke(
                                logo_rect,
                                14.0,
                                Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 110)),
                            );
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.add_space(2.0);
                                let lang = config.general.language.clone();
                                ui.label(
                                    RichText::new(crate::i18n::tr(&lang, "Welcome to UPHOLD"))
                                        .family(widgets::bold())
                                        .size(if compact { 21.0 } else { 24.0 })
                                        .color(palette.text_primary),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(crate::i18n::tr(&config.general.language, "Lossless playback, synced lyrics, and cloud playlists."))
                                        .size(12.5)
                                        .color(palette.text_secondary),
                                );
                            });
                        });

                        ui.add_space(16.0);
                        let lang_label = crate::i18n::tr(&config.general.language, "LANGUAGE");
                        ui.label(
                            RichText::new(lang_label)
                                .family(widgets::semibold())
                                .size(11.0)
                                .color(palette.text_dim),
                        );
                        ui.add_space(6.0);
                        let opts = crate::i18n::language_dropdown_options();
                        let mut lang_idx = crate::i18n::language_index(&config.general.language);
                        if widgets::animated_dropdown(ui, "setup_language_dd", &mut lang_idx, &opts, inner_w, palette) {
                            if let Some(info) = crate::i18n::LANGUAGES.get(lang_idx) {
                                config.general.language = info.code.to_string();
                                crate::i18n::set_active_language(info.code);
                            }
                        }

                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(crate::i18n::tr(&config.general.language, "DISPLAY NAME"))
                                .family(widgets::semibold())
                                .size(11.0)
                                .color(palette.text_dim),
                        );
                        ui.add_space(6.0);

                        let (input_rect, _) = ui.allocate_exact_size(vec2(inner_w, 42.0), Sense::hover());
                        let edit_id = Id::new("setup_name_input");
                        let has_focus = ui.memory(|m| m.has_focus(edit_id));
                        let border_col = if has_focus {
                            palette.accent
                        } else {
                            palette.border_light
                        };
                        ui.painter().rect_filled(
                            input_rect,
                            12.0,
                            if palette.is_liquid {
                                Color32::from_rgba_unmultiplied(10, 16, 30, 180)
                            } else {
                                palette.bg_card
                            },
                        );
                        ui.painter().rect_stroke(
                            input_rect,
                            12.0,
                            Stroke::new(if has_focus { 1.5_f32 } else { 1.0_f32 }, border_col),
                        );
                        let edit_rect = input_rect.shrink2(vec2(14.0, 10.0));
                        let hint_txt = crate::i18n::tr(&config.general.language, "Enter your name (e.g. Audiophile)");
                        let edit_resp = ui.put(
                            edit_rect,
                            egui::TextEdit::singleline(&mut config.general.user_name)
                                .id(edit_id)
                                .hint_text(RichText::new(hint_txt).color(palette.text_dim))
                                .text_color(palette.text_primary)
                                .font(FontId::proportional(14.0))
                                .frame(false),
                        );

                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("CHOOSE YOUR THEME")
                                .family(widgets::semibold())
                                .size(11.0)
                                .color(palette.text_dim),
                        );
                        ui.add_space(8.0);

                        let themes = [
                            ThemeMode::Apple,
                            ThemeMode::Graphite,
                            ThemeMode::Liquid,
                            ThemeMode::Aurora,
                            ThemeMode::Amoled,
                            ThemeMode::Synthwave,
                            ThemeMode::Pixel,
                            ThemeMode::Monochrome,
                            ThemeMode::Custom,
                        ];
                        let gap = 8.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(gap, gap);
                            for &t in &themes {
                                let is_sel = config.appearance.theme == t;
                                let preview = ThemePalette::for_mode(t);
                                let label_w = ui.fonts(|f| {
                                    f.layout_no_wrap(
                                        t.label().to_string(),
                                        FontId::new(12.5, widgets::semibold()),
                                        palette.text_primary,
                                    )
                                    .size()
                                    .x
                                });
                                let tile_w = (label_w + 42.0).max(96.0);
                                let (rect, resp) = ui.allocate_exact_size(vec2(tile_w, 36.0), Sense::click());
                                let t_fb = widgets::button_feedback(ui, &resp, rect.center(), 24.0, palette.accent);
                                let drect = egui::Rect::from_center_size(rect.center(), rect.size() * t_fb);
                                let fill = if is_sel {
                                    widgets::with_alpha(palette.accent, 38)
                                } else if resp.hovered() {
                                    palette.bg_hover
                                } else {
                                    palette.bg_card
                                };
                                let stroke_col = if is_sel {
                                    palette.accent
                                } else if resp.hovered() {
                                    palette.border_light
                                } else {
                                    palette.border
                                };
                                ui.painter().rect_filled(drect, 11.0 * t_fb, fill);
                                ui.painter().rect_stroke(
                                    drect,
                                    11.0 * t_fb,
                                    Stroke::new(if is_sel { 1.5_f32 } else { 1.0_f32 }, stroke_col),
                                );

                                let dot_c = pos2(drect.min.x + 16.0 * t_fb, drect.center().y);
                                ui.painter().circle_filled(dot_c, 7.0 * t_fb, preview.bg_base);
                                ui.painter().circle_filled(dot_c, 4.5 * t_fb, preview.accent);
                                ui.painter().circle_stroke(dot_c, 7.0 * t_fb, Stroke::new(1.0_f32, Color32::from_white_alpha(55)));

                                ui.painter().text(
                                    pos2(drect.min.x + 30.0 * t_fb, drect.center().y),
                                    Align2::LEFT_CENTER,
                                    t.label(),
                                    FontId::new(12.0 * t_fb, if is_sel { widgets::semibold() } else { egui::FontFamily::Proportional }),
                                    if is_sel { palette.text_primary } else { palette.text_secondary },
                                );

                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    config.appearance.theme = t;
                                }
                            }
                        });

                        ui.add_space(if compact { 18.0 } else { 22.0 });

                        let (btn_rect, btn_resp) = ui.allocate_exact_size(vec2(inner_w, 44.0), Sense::click());
                        let b_fb = widgets::button_feedback(ui, &btn_resp, btn_rect.center(), 42.0, Color32::WHITE);
                        let dbtn = egui::Rect::from_center_size(btn_rect.center(), btn_rect.size() * b_fb);
                        let btn_bg = if btn_resp.hovered() {
                            widgets::mix(palette.accent, Color32::WHITE, 0.12)
                        } else {
                            palette.accent
                        };
                        ui.painter().rect_filled(dbtn, 22.0 * b_fb, btn_bg);
                        let btn_text_col = if palette.is_liquid {
                            Color32::from_rgb(10, 16, 30)
                        } else {
                            Color32::WHITE
                        };
                        ui.painter().text(
                            dbtn.center(),
                            Align2::CENTER_CENTER,
                            crate::i18n::tr(&config.general.language, "Start Listening"),
                            FontId::new(15.0 * b_fb, widgets::semibold()),
                            btn_text_col,
                        );

                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("You can change themes, audio quality, and cloud sync anytime in Settings.")
                                    .size(11.5)
                                    .color(palette.text_dim),
                            );
                        });

                        let enter_pressed = edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || enter_pressed {
                            if config.general.user_name.trim().is_empty() {
                                config.general.user_name = "Audiophile".to_string();
                            }
                            config.general.first_run_completed = true;
                            *on_finish_setup = true;
                        }
                    });
            });
        });
}
