use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::config::AppConfig;
use uphold_core::models::{AudioQuality, ThemeMode};
use crate::firebase::FirebaseSession;
use crate::theme::ThemePalette;
use crate::widgets;

const PAD: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthAction {
    None,
    SignIn,
    SignUp,
    SignOut,
    SyncCloud,
    ConfirmGuestSync,
    DismissGuestSync,
}

#[allow(clippy::too_many_arguments)]
pub fn render_settings_view(
    ui: &mut Ui,
    config: &mut AppConfig,
    palette: &ThemePalette,
    on_save_config: &mut bool,
    firebase_session: Option<&FirebaseSession>,
    auth_username: &mut String,
    auth_email: &mut String,
    auth_password: &mut String,
    auth_status: Option<&str>,
    auth_action: &mut AuthAction,
    pending_guest_sync: bool,
    guest_playlist_count: usize,
    on_rescan_local: &mut bool,
) {
    let full = ui.max_rect();
    ui.painter().rect_filled(
        full,
        0.0,
        if palette.is_liquid {
            Color32::from_rgba_unmultiplied(6, 9, 16, 160)
        } else {
            Color32::from_black_alpha(72)
        },
    );
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.3, full.min.y - 40.0),
        full.width().max(600.0) * 0.55,
        widgets::with_alpha(palette.accent, 14),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let is_mobile = ui.available_width() < 640.0;
        let pad = if is_mobile { 20.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(240.0);
        ui.add_space(if is_mobile { 20.0 } else { 30.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                ui.label(
                    egui::RichText::new("Settings & Audio")
                        .family(widgets::bold())
                        .size(if is_mobile { 26.0 } else { 30.0 })
                        .color(palette.text_primary),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Themes, lossless streaming quality, storage cache, and studio parameters.")
                        .size(13.5)
                        .color(palette.text_secondary),
                );
            });
        });

        ui.add_space(if is_mobile { 18.0 } else { 26.0 });

        let card_frame = egui::Frame::none()
            .fill(if palette.is_liquid {
                Color32::from_rgba_unmultiplied(12, 16, 28, 210)
            } else {
                Color32::from_rgba_unmultiplied(16, 18, 25, 230)
            })
            .stroke(Stroke::new(
                if palette.is_liquid { 1.15_f32 } else { 1.0_f32 },
                if palette.is_liquid {
                    Color32::from_rgba_unmultiplied(200, 240, 255, 64)
                } else {
                    Color32::from_white_alpha(26)
                },
            ))
            .rounding(if palette.is_liquid { 20.0 } else { 16.0 })
            .inner_margin(egui::Margin::symmetric(18.0, 16.0));

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                card_frame.show(ui, |ui| {
                    ui.set_width((w - 36.0).max(200.0));
                    ui.label(egui::RichText::new("Appearance & Themes").family(widgets::bold()).size(16.0).color(palette.text_primary));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Theme Mode").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                    ui.add_space(6.0);

                    let themes = [
                        ThemeMode::Graphite,
                        ThemeMode::Liquid,
                        ThemeMode::Aurora,
                        ThemeMode::Amoled,
                        ThemeMode::Synthwave,
                        ThemeMode::Pixel,
                        ThemeMode::Monochrome,
                        ThemeMode::Custom,
                    ];

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for t in themes {
                            let is_sel = config.appearance.theme == t;
                            let text_w = ui.fonts(|f| f.layout_no_wrap(t.label().to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary).size().x);
                            let t_len = text_w + 28.0;
                            let (btn_rect, btn) = ui.allocate_exact_size(vec2(t_len, 32.0), Sense::click());
                            let sq = if palette.is_liquid {
                                crate::liquid_glass::spring_squash(ui, btn.id.with("lg_sq"), btn.is_pointer_button_down_on(), btn.hovered())
                            } else {
                                ui.ctx().animate_bool_with_time(btn.id.with("prs"), btn.is_pointer_button_down_on(), 0.08)
                            };
                            widgets::click_ripple(ui, btn.id.with("rip"), btn_rect.center(), 18.0, palette.accent, btn.clicked());
                            let draw_rect = if palette.is_liquid {
                                crate::liquid_glass::squash_rect(btn_rect, sq)
                            } else {
                                btn_rect.shrink(sq * 1.5)
                            };
                            let fill = if is_sel { palette.accent } else if btn.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(10) };
                            if palette.is_liquid && !is_sel {
                                widgets::glass_surface(ui.painter(), draw_rect, 16.0, btn.hovered(), true, fill, palette.border);
                            } else {
                                ui.painter().rect_filled(draw_rect, 16.0, fill);
                                if is_sel {
                                    ui.painter().rect_stroke(draw_rect, 16.0, Stroke::new(1.0_f32, palette.accent));
                                }
                            }
                            let tc = if is_sel { if palette.is_liquid { Color32::from_rgb(10, 16, 30) } else { Color32::WHITE } } else if btn.hovered() { palette.text_primary } else { palette.text_secondary };
                            ui.painter().text(draw_rect.center(), Align2::CENTER_CENTER, t.label(), FontId::new(12.0, widgets::semibold()), tc);
                            if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                config.appearance.theme = t;
                                *on_save_config = true;
                            }
                        }
                    });

                    if config.appearance.theme == ThemeMode::Custom {
                        ui.add_space(14.0);
                        egui::Frame::none()
                            .fill(Color32::from_white_alpha(8))
                            .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(18)))
                            .rounding(12.0)
                            .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Custom Theme Colors")
                                            .family(widgets::semibold())
                                            .size(13.0)
                                            .color(palette.text_primary),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let reset = ui.add(
                                            egui::Button::new(
                                                egui::RichText::new("Reset")
                                                    .size(11.5)
                                                    .color(palette.text_secondary),
                                            )
                                            .fill(Color32::from_white_alpha(12))
                                            .rounding(8.0),
                                        );
                                        if reset.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            config.appearance.custom_primary = "#8B5CF6".to_string();
                                            config.appearance.custom_secondary = "#181822".to_string();
                                            config.appearance.custom_background = "#0A0A0E".to_string();
                                            config.appearance.custom_text = "#F4F4F6".to_string();
                                            *on_save_config = true;
                                        }
                                    });
                                });
                                ui.add_space(8.0);
                                custom_color_row(
                                    ui,
                                    "Primary (Accent)",
                                    &mut config.appearance.custom_primary,
                                    Color32::from_rgb(139, 92, 246),
                                    palette,
                                    on_save_config,
                                );
                                custom_color_row(
                                    ui,
                                    "Secondary (Cards & Surface)",
                                    &mut config.appearance.custom_secondary,
                                    Color32::from_rgb(24, 24, 34),
                                    palette,
                                    on_save_config,
                                );
                                custom_color_row(
                                    ui,
                                    "Background",
                                    &mut config.appearance.custom_background,
                                    Color32::from_rgb(10, 10, 14),
                                    palette,
                                    on_save_config,
                                );
                                custom_color_row(
                                    ui,
                                    "Text",
                                    &mut config.appearance.custom_text,
                                    Color32::from_rgb(244, 244, 246),
                                    palette,
                                    on_save_config,
                                );
                            });
                    }

                    ui.add_space(12.0);
                    toggle_row(ui, "anim_toggle", &mut config.appearance.animations_enabled, "Smooth UI Animations", palette, on_save_config);
                    ui.painter().line_segment(
                        [pos2(ui.min_rect().min.x, ui.cursor().min.y + 4.0), pos2(ui.min_rect().min.x + (w - 36.0).max(200.0), ui.cursor().min.y + 4.0)],
                        Stroke::new(1.0_f32, Color32::from_white_alpha(12)),
                    );
                    ui.add_space(8.0);
                    toggle_row(ui, "blur_toggle", &mut config.appearance.blur_enabled, "Ambient Cover Aura Glow", palette, on_save_config);
                });

                ui.add_space(14.0);

                card_frame.show(ui, |ui| {
                    ui.set_width((w - 36.0).max(200.0));
                    ui.label(egui::RichText::new("Audio Quality & Playback").family(widgets::bold()).size(16.0).color(palette.text_primary));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Lossless Level").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                    ui.add_space(6.0);

                    let qualities = [
                        (AudioQuality::Lossless, "Lossless (24-bit)"),
                        (AudioQuality::Master, "Master (FLAC 512k)"),
                        (AudioQuality::High, "High (320 kbps)"),
                        (AudioQuality::Standard, "Standard (160 kbps)"),
                    ];

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for (q, label) in qualities {
                            let is_sel = config.playback.audio_quality == q;
                            let q_len = label.len() as f32 * 6.8 + 24.0;
                            let (btn_rect, btn) = ui.allocate_exact_size(vec2(q_len, 32.0), Sense::click());
                            let prs = ui.ctx().animate_bool_with_time(btn.id.with("prs"), btn.is_pointer_button_down_on(), 0.08);
                            widgets::click_ripple(ui, btn.id.with("rip"), btn_rect.center(), 18.0, palette.accent, btn.clicked());
                            let draw_rect = btn_rect.shrink(prs * 1.5);
                            let fill = if is_sel { palette.accent } else if btn.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(10) };
                            ui.painter().rect_filled(draw_rect, 16.0, fill);
                            let tc = if is_sel { Color32::WHITE } else if btn.hovered() { palette.text_primary } else { palette.text_secondary };
                            ui.painter().text(draw_rect.center(), Align2::CENTER_CENTER, label, FontId::new(12.0, widgets::semibold()), tc);
                            if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                config.playback.audio_quality = q;
                                *on_save_config = true;
                            }
                        }
                    });

                    ui.add_space(12.0);
                    toggle_row(ui, "gapless_toggle", &mut config.playback.gapless_playback, "Gapless Playback Engine", palette, on_save_config);
                    ui.add_space(6.0);
                    toggle_row(ui, "replaygain_toggle", &mut config.playback.replay_gain, "Volume Normalization (ReplayGain)", palette, on_save_config);

                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Crossfade").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for (secs, label) in [(0u32, "Off"), (2, "2s"), (4, "4s"), (6, "6s"), (8, "8s")] {
                            let is_sel = config.playback.crossfade_seconds == secs;
                            let (btn_rect, btn) = ui.allocate_exact_size(vec2(54.0, 30.0), Sense::click());
                            let prs = ui.ctx().animate_bool_with_time(btn.id.with("prs"), btn.is_pointer_button_down_on(), 0.08);
                            widgets::click_ripple(ui, btn.id.with("rip"), btn_rect.center(), 18.0, palette.accent, btn.clicked());
                            let draw_rect = btn_rect.shrink(prs * 1.5);
                            let fill = if is_sel { palette.accent } else if btn.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(10) };
                            ui.painter().rect_filled(draw_rect, 15.0, fill);
                            let tc = if is_sel { Color32::WHITE } else if btn.hovered() { palette.text_primary } else { palette.text_secondary };
                            ui.painter().text(draw_rect.center(), Align2::CENTER_CENTER, label, FontId::new(12.0, widgets::semibold()), tc);
                            if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                config.playback.crossfade_seconds = secs;
                                *on_save_config = true;
                            }
                        }
                    });
                });

                ui.add_space(14.0);

                card_frame.show(ui, |ui| {
                    ui.set_width((w - 36.0).max(200.0));
                    ui.label(egui::RichText::new("Storage & Profile").family(widgets::bold()).size(16.0).color(palette.text_primary));
                    ui.add_space(8.0);
                    toggle_row(ui, "cache_keep_toggle", &mut config.storage.keep_downloaded_cache, "Keep downloaded songs in cache", palette, on_save_config);
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("Max Cache Limit: {} GB", config.storage.max_cache_gb)).family(widgets::semibold()).size(12.5).color(palette.accent));
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Display Name").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                    ui.add_space(4.0);
                    let (box_rect, _) = ui.allocate_exact_size(vec2((w - 40.0).min(280.0).max(160.0), 36.0), Sense::hover());
                    ui.painter().rect_filled(box_rect, 10.0, Color32::from_white_alpha(12));
                    let resp = ui.put(
                        box_rect.shrink2(vec2(12.0, 6.0)),
                        egui::TextEdit::singleline(&mut config.general.user_name)
                            .font(FontId::proportional(13.5))
                            .text_color(palette.text_primary)
                            .frame(false),
                    );
                    if resp.changed() {
                        *on_save_config = true;
                    }
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Lossless API URL (optional)").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                    ui.add_space(4.0);
                    let (api_rect, _) = ui.allocate_exact_size(vec2((w - 40.0).min(380.0).max(160.0), 36.0), Sense::hover());
                    ui.painter().rect_filled(api_rect, 10.0, Color32::from_white_alpha(12));
                    let api_resp = ui.put(
                        api_rect.shrink2(vec2(12.0, 6.0)),
                        egui::TextEdit::singleline(&mut config.advanced.lossless_api_url)
                            .hint_text("https://your-hifi-api.example")
                            .font(FontId::proportional(13.0))
                            .text_color(palette.text_primary)
                            .frame(false),
                    );
                    if api_resp.changed() {
                        *on_save_config = true;
                    }
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Tries .flac first on Lossless/Master, falls back to YouTube Music.").size(11.5).color(palette.text_dim));
                    ui.add_space(10.0);
                    if widgets::pill_button(
                        ui,
                        ui.id().with("settings_scan_music"),
                        "Scan Device Music",
                        vec2(160.0, 36.0),
                        10.0,
                        palette.accent,
                        Color32::WHITE,
                        Color32::WHITE,
                        true,
                        true,
                    )
                    .clicked()
                    {
                        *on_rescan_local = true;
                    }
                });

                if !cfg!(target_os = "android") && !is_mobile {
                    ui.add_space(14.0);
                    card_frame.show(ui, |ui| {
                        ui.set_width((w - 36.0).max(200.0));
                        ui.label(egui::RichText::new("Desktop Integrations").family(widgets::bold()).size(16.0).color(palette.text_primary));
                        ui.add_space(8.0);
                        toggle_row(ui, "tray_toggle", &mut config.general.minimize_to_tray, "Keep running in System Tray when closed", palette, on_save_config);
                        ui.add_space(6.0);
                        toggle_row(ui, "discord_toggle", &mut config.general.discord_rpc_enabled, "Discord Rich Presence", palette, on_save_config);
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Windows Media Keys & SMTC overlay are active automatically.").size(12.0).color(palette.text_dim));
                    });
                }

                ui.add_space(14.0);

                card_frame.show(ui, |ui| {
                    ui.set_width((w - 36.0).max(200.0));
                    ui.label(egui::RichText::new("Account & Cloud Sync").family(widgets::bold()).size(16.0).color(palette.text_primary));
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Sync your playlists and liked songs across devices.")
                            .size(12.5)
                            .color(palette.text_secondary),
                    );
                    ui.add_space(12.0);

                    if let Some(sess) = firebase_session {
                        let signed_label = match &sess.username {
                            Some(un) if !un.is_empty() => format!("Signed in as @{} ({})", un, sess.email),
                            _ => format!("Signed in as {}", sess.email),
                        };
                        ui.label(egui::RichText::new(signed_label).size(13.0).strong().color(palette.accent));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if widgets::pill_button(
                                ui,
                                ui.id().with("settings_sync_cloud"),
                                "Sync Cloud Library",
                                vec2(150.0, 36.0),
                                10.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                *auth_action = AuthAction::SyncCloud;
                            }
                            if widgets::pill_button(
                                ui,
                                ui.id().with("settings_sign_out"),
                                "Sign Out",
                                vec2(100.0, 36.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                *auth_action = AuthAction::SignOut;
                            }
                        });
                        if pending_guest_sync && guest_playlist_count > 0 {
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new(format!("Add {} local guest playlist(s) to your account?", guest_playlist_count)).size(12.5).color(palette.text_primary));
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                if widgets::pill_button(
                                    ui,
                                    ui.id().with("settings_guest_yes"),
                                    "Yes, Add",
                                    vec2(92.0, 32.0),
                                    10.0,
                                    palette.accent,
                                    Color32::WHITE,
                                    Color32::WHITE,
                                    true,
                                    true,
                                )
                                .clicked()
                                {
                                    *auth_action = AuthAction::ConfirmGuestSync;
                                }
                                if widgets::pill_button(
                                    ui,
                                    ui.id().with("settings_guest_skip"),
                                    "Skip",
                                    vec2(72.0, 32.0),
                                    10.0,
                                    Color32::from_white_alpha(12),
                                    palette.text_secondary,
                                    palette.accent,
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    *auth_action = AuthAction::DismissGuestSync;
                                }
                            });
                        }
                    } else {
                        let mode_id = egui::Id::new("auth_mode_register");
                        let tos_id = egui::Id::new("auth_agree_tos");
                        let age_id = egui::Id::new("auth_over_18");
                        let mut is_register = ui.ctx().data_mut(|d| d.get_temp::<bool>(mode_id).unwrap_or(false));
                        let mut agree_tos = ui.ctx().data_mut(|d| d.get_temp::<bool>(tos_id).unwrap_or(false));
                        let mut over_18 = ui.ctx().data_mut(|d| d.get_temp::<bool>(age_id).unwrap_or(false));

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                            if ui.selectable_label(!is_register, "Sign In").clicked() {
                                is_register = false;
                            }
                            if ui.selectable_label(is_register, "Register").clicked() {
                                is_register = true;
                            }
                        });
                        ui.add_space(10.0);

                        let input_w = (w - 40.0).min(280.0).max(160.0);
                        if is_register {
                            ui.label(egui::RichText::new("Username (unique)").family(widgets::semibold()).size(12.0).color(palette.text_secondary));
                            ui.add_space(4.0);
                            let (u_rect, _) = ui.allocate_exact_size(vec2(input_w, 36.0), Sense::hover());
                            ui.painter().rect_filled(u_rect, 10.0, Color32::from_white_alpha(12));
                            ui.put(u_rect.shrink2(vec2(12.0, 6.0)), egui::TextEdit::singleline(auth_username).hint_text("e.g. audiophile_99").text_color(palette.text_primary).frame(false));
                            ui.add_space(8.0);
                        }
                        ui.label(egui::RichText::new("Email").family(widgets::semibold()).size(12.0).color(palette.text_secondary));
                        ui.add_space(4.0);
                        let (e_rect, _) = ui.allocate_exact_size(vec2(input_w, 36.0), Sense::hover());
                        ui.painter().rect_filled(e_rect, 10.0, Color32::from_white_alpha(12));
                        ui.put(e_rect.shrink2(vec2(12.0, 6.0)), egui::TextEdit::singleline(auth_email).hint_text("you@example.com").text_color(palette.text_primary).frame(false));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Password").family(widgets::semibold()).size(12.0).color(palette.text_secondary));
                        ui.add_space(4.0);
                        let (p_rect, _) = ui.allocate_exact_size(vec2(input_w, 36.0), Sense::hover());
                        ui.painter().rect_filled(p_rect, 10.0, Color32::from_white_alpha(12));
                        ui.put(p_rect.shrink2(vec2(12.0, 6.0)), egui::TextEdit::singleline(auth_password).password(true).hint_text("••••••").text_color(palette.text_primary).frame(false));

                        if is_register {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.checkbox(&mut agree_tos, "You Agree to the");
                                ui.hyperlink_to(
                                    egui::RichText::new("terms of service")
                                        .color(palette.accent)
                                        .underline(),
                                    "https://upld.top/terms",
                                );
                            });
                            ui.checkbox(&mut over_18, "You are over the age of 18");
                            ui.add_space(10.0);
                            let can_reg = agree_tos && over_18;
                            if widgets::pill_button(
                                ui,
                                ui.id().with("settings_register_btn"),
                                "Register",
                                vec2(120.0, 36.0),
                                10.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                can_reg,
                            )
                            .clicked()
                            {
                                *auth_action = AuthAction::SignUp;
                            }
                        } else {
                            ui.add_space(12.0);
                            if widgets::pill_button(
                                ui,
                                ui.id().with("settings_signin_btn"),
                                "Sign In",
                                vec2(120.0, 36.0),
                                10.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                *auth_action = AuthAction::SignIn;
                            }
                        }

                        ui.ctx().data_mut(|d| {
                            d.insert_temp(mode_id, is_register);
                            d.insert_temp(tos_id, agree_tos);
                            d.insert_temp(age_id, over_18);
                        });
                    }

                    if let Some(status) = auth_status {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(status).size(12.0).color(palette.text_dim));
                    }
                });
            });
        });

        ui.add_space(36.0);
    });
}

fn toggle_row(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut bool,
    label: &str,
    palette: &ThemePalette,
    on_save_config: &mut bool,
) {
    let row_w = ui.available_width().max(200.0);
    let (row_rect, resp) = ui.allocate_exact_size(vec2(row_w, 34.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(ui.id().with(id_salt), *value, 0.16);
    let bg_col = widgets::mix(Color32::from_white_alpha(28), palette.accent, t);

    ui.painter().text(
        pos2(row_rect.min.x, row_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        palette.text_primary,
    );

    let sw_w = 44.0;
    let sw_h = 24.0;
    let sw_rect = Rect::from_center_size(pos2(row_rect.max.x - sw_w * 0.5, row_rect.center().y), vec2(sw_w, sw_h));
    let sw_fb = widgets::button_feedback(ui, &resp, sw_rect.center(), 22.0, palette.accent);
    let dsw = Rect::from_center_size(sw_rect.center(), sw_rect.size() * sw_fb);
    ui.painter().rect_filled(dsw, dsw.height() * 0.5, bg_col);
    let thumb_x = dsw.min.x + dsw.height() * 0.5 + t * (dsw.width() - dsw.height());
    ui.painter().circle_filled(pos2(thumb_x, dsw.center().y), 9.0 * sw_fb, Color32::WHITE);

    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = !*value;
        *on_save_config = true;
    }
}

fn custom_color_row(
    ui: &mut Ui,
    label: &str,
    hex_value: &mut String,
    fallback: Color32,
    palette: &ThemePalette,
    on_save_config: &mut bool,
) {
    let mut color = crate::theme::parse_hex_color(hex_value, fallback);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(palette.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed() {
                *hex_value = crate::theme::format_hex_color(color);
                *on_save_config = true;
            }
            ui.label(
                egui::RichText::new(hex_value.as_str())
                    .family(egui::FontFamily::Monospace)
                    .size(11.5)
                    .color(palette.text_dim),
            );
        });
    });
    ui.add_space(4.0);
}
