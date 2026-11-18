use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::config::AppConfig;
use uphold_core::logging;
use uphold_core::models::{AudioQuality, ThemeMode};
use crate::firebase::FirebaseSession;
use crate::theme::ThemePalette;
use crate::updater::{UpdatePhase, UpdateState, CURRENT_VERSION};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    ClearAudioCache,
    ClearArtworkCache,
    ClearAllCaches,
    CheckUpdates,
    DownloadUpdate,
    InstallUpdate,
    OpenReleaseNotes,
    CopyDiagnosticBundle,
    OpenLogsFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    All,
    Appearance,
    Playback,
    Storage,
    Updates,
    Logs,
    Account,
}

impl SettingsTab {
    fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Appearance => "Appearance",
            Self::Playback => "Playback",
            Self::Storage => "Storage & Cache",
            Self::Updates => "Updates",
            Self::Logs => "Logs & Crash",
            Self::Account => "Account",
        }
    }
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
    settings_action: &mut SettingsAction,
    cache_stats: (u64, u64),
    cache_status: Option<&str>,
    update_state: &UpdateState,
    log_dir: &std::path::Path,
    diagnostics_status: Option<&str>,
) {
    let full = ui.max_rect();
    ui.painter().rect_filled(
        full,
        0.0,
        if palette.is_liquid {
            Color32::from_rgba_unmultiplied(6, 9, 16, 160)
        } else if palette.is_apple {
            palette.bg_base
        } else {
            Color32::from_black_alpha(72)
        },
    );
    if !palette.is_apple {
        widgets::radial_glow(
            ui.painter(),
            pos2(full.min.x + full.width() * 0.3, full.min.y - 40.0),
            full.width().max(600.0) * 0.55,
            widgets::with_alpha(palette.accent, 14),
        );
    }

    let tab_id = egui::Id::new("settings_active_tab");
    let mut active_tab = ui
        .ctx()
        .data_mut(|d| d.get_temp::<SettingsTab>(tab_id).unwrap_or(SettingsTab::All));

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let is_mobile = ui.available_width() < 640.0;
        let pad = if is_mobile { 18.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(240.0);
        ui.add_space(if is_mobile { 18.0 } else { 28.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);
                ui.label(
                    egui::RichText::new("Settings")
                        .family(widgets::bold())
                        .size(if is_mobile { 26.0 } else { 30.0 })
                        .color(palette.text_primary),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Categorized preferences for appearance, playback, cache, updates, and diagnostics.")
                        .size(13.0)
                        .color(palette.text_secondary),
                );
                ui.add_space(12.0);

                let tabs = [
                    SettingsTab::All,
                    SettingsTab::Appearance,
                    SettingsTab::Playback,
                    SettingsTab::Storage,
                    SettingsTab::Updates,
                    SettingsTab::Logs,
                    SettingsTab::Account,
                ];
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for t in tabs {
                        let is_sel = active_tab == t;
                        let tw = ui.fonts(|f| {
                            f.layout_no_wrap(t.label().to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary)
                                .size()
                                .x
                        });
                        let (r, resp) = ui.allocate_exact_size(vec2(tw + 24.0, 30.0), Sense::click());
                        let fill = if is_sel {
                            palette.accent
                        } else if resp.hovered() {
                            palette.bg_hover
                        } else {
                            Color32::from_white_alpha(10)
                        };
                        ui.painter().rect_filled(r, 15.0, fill);
                        let tc = if is_sel {
                            if palette.is_liquid { Color32::from_rgb(10, 16, 30) } else { Color32::WHITE }
                        } else if resp.hovered() {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        };
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, t.label(), FontId::new(12.0, widgets::semibold()), tc);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            active_tab = t;
                        }
                    }
                });
            });
        });

        ui.ctx().data_mut(|d| d.insert_temp(tab_id, active_tab));
        ui.add_space(if is_mobile { 14.0 } else { 20.0 });

        let card_frame = egui::Frame::none()
            .fill(if palette.is_liquid {
                Color32::from_rgba_unmultiplied(12, 16, 28, 210)
            } else if palette.is_apple {
                palette.bg_card
            } else {
                Color32::from_rgba_unmultiplied(16, 18, 25, 230)
            })
            .stroke(Stroke::new(
                if palette.is_liquid { 1.15_f32 } else { 1.0_f32 },
                if palette.is_liquid {
                    Color32::from_rgba_unmultiplied(200, 240, 255, 64)
                } else {
                    palette.border
                },
            ))
            .rounding(if palette.is_liquid { 20.0 } else if palette.is_apple { 14.0 } else { 16.0 })
            .inner_margin(egui::Margin::symmetric(18.0, 16.0));

        let inner_w = (w - 36.0).max(200.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_max_width(w);

                if matches!(active_tab, SettingsTab::All | SettingsTab::Appearance) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Appearance & Themes", "Visual style, Apple redesign, and motion effects.", palette);

                        ui.label(egui::RichText::new("Theme Mode").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                        ui.add_space(6.0);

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

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for t in themes {
                                let is_sel = config.appearance.theme == t;
                                let text_w = ui.fonts(|f| {
                                    f.layout_no_wrap(t.label().to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary)
                                        .size()
                                        .x
                                });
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
                                let fill = if is_sel {
                                    palette.accent
                                } else if btn.hovered() {
                                    Color32::from_white_alpha(18)
                                } else {
                                    Color32::from_white_alpha(10)
                                };
                                if palette.is_liquid && !is_sel {
                                    widgets::glass_surface(ui.painter(), draw_rect, 16.0, btn.hovered(), true, fill, palette.border);
                                } else {
                                    ui.painter().rect_filled(draw_rect, 16.0, fill);
                                    if is_sel {
                                        ui.painter().rect_stroke(draw_rect, 16.0, Stroke::new(1.0_f32, palette.accent));
                                    }
                                }
                                let tc = if is_sel {
                                    if palette.is_liquid { Color32::from_rgb(10, 16, 30) } else { Color32::WHITE }
                                } else if btn.hovered() {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                };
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
                                        ui.label(egui::RichText::new("Custom Theme Colors").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let reset = ui.add(
                                                egui::Button::new(egui::RichText::new("Reset").size(11.5).color(palette.text_secondary))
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
                                    custom_color_row(ui, "Primary (Accent)", &mut config.appearance.custom_primary, Color32::from_rgb(139, 92, 246), palette, on_save_config);
                                    custom_color_row(ui, "Secondary (Cards & Surface)", &mut config.appearance.custom_secondary, Color32::from_rgb(24, 24, 34), palette, on_save_config);
                                    custom_color_row(ui, "Background", &mut config.appearance.custom_background, Color32::from_rgb(10, 10, 14), palette, on_save_config);
                                    custom_color_row(ui, "Text", &mut config.appearance.custom_text, Color32::from_rgb(244, 244, 246), palette, on_save_config);
                                });
                        }

                        ui.add_space(12.0);
                        toggle_row(ui, "anim_toggle", &mut config.appearance.animations_enabled, "Smooth UI Animations", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "blur_toggle", &mut config.appearance.blur_enabled, "Ambient Cover Aura Glow", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "compact_toggle", &mut config.appearance.compact_mode, "Compact Layout Density", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "vis_toggle", &mut config.appearance.show_visualizer, "Show Live Audio Visualizer", palette, on_save_config);
                    });
                    ui.add_space(14.0);
                }

                if matches!(active_tab, SettingsTab::All | SettingsTab::Playback) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Playback & Audio", "Streaming quality, timer display, queue behavior, and transitions.", palette);

                        ui.label(egui::RichText::new("Audio Quality").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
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
                                let q_len = ui.fonts(|f| {
                                    f.layout_no_wrap(label.to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary)
                                        .size()
                                        .x
                                }) + 26.0;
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
                        toggle_row(ui, "rem_time_toggle", &mut config.playback.show_remaining_time, "Show Time Left (-1:23) instead of Total Time", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "prev_3s_toggle", &mut config.playback.prev_restarts_after_3s, "Previous button restarts current song after 3s", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "gapless_toggle", &mut config.playback.gapless_playback, "Gapless Playback Engine", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "replaygain_toggle", &mut config.playback.replay_gain, "Volume Normalization (ReplayGain)", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "autoplay_toggle", &mut config.playback.autoplay_recommendations, "Autoplay Similar Tracks When Queue Ends", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "mono_toggle", &mut config.playback.mono_audio, "Mono Audio (Combine Left & Right Channels)", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "pause_mute_toggle", &mut config.playback.pause_on_mute, "Pause Playback Automatically When Muted", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "clear_q_toggle", &mut config.playback.clear_queue_on_new_song, "Clear Queue When Selecting a Single Song", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "resume_start_toggle", &mut config.general.resume_on_startup, "Remember Last Played Song on Startup", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "confirm_del_pl_toggle", &mut config.general.confirm_playlist_delete, "Confirm Before Deleting Playlists", palette, on_save_config);

                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Default Playback Speed").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for (spd, label) in [(0.75_f32, "0.75x"), (1.0, "1.0x"), (1.1, "1.1x"), (1.25, "1.25x"), (1.5, "1.5x")] {
                                let is_sel = (config.playback.default_speed - spd).abs() < 0.02;
                                let (btn_rect, btn) = ui.allocate_exact_size(vec2(58.0, 30.0), Sense::click());
                                let prs = ui.ctx().animate_bool_with_time(btn.id.with("prs"), btn.is_pointer_button_down_on(), 0.08);
                                widgets::click_ripple(ui, btn.id.with("rip"), btn_rect.center(), 18.0, palette.accent, btn.clicked());
                                let draw_rect = btn_rect.shrink(prs * 1.5);
                                let fill = if is_sel { palette.accent } else if btn.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(10) };
                                ui.painter().rect_filled(draw_rect, 15.0, fill);
                                let tc = if is_sel { Color32::WHITE } else if btn.hovered() { palette.text_primary } else { palette.text_secondary };
                                ui.painter().text(draw_rect.center(), Align2::CENTER_CENTER, label, FontId::new(12.0, widgets::semibold()), tc);
                                if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    config.playback.default_speed = spd;
                                    *on_save_config = true;
                                }
                            }
                        });

                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Crossfade").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for (secs, label) in [(0u32, "Off"), (2, "2s"), (4, "4s"), (6, "6s"), (8, "8s"), (12, "12s")] {
                                let is_sel = config.playback.crossfade_seconds == secs;
                                let (btn_rect, btn) = ui.allocate_exact_size(vec2(52.0, 30.0), Sense::click());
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
                        ui.set_width(inner_w);
                        section_header(
                            ui,
                            "Content & Explicit Filters",
                            "Control how profanity, slurs, and explicit songs are displayed or filtered.",
                            palette,
                        );
                        toggle_row(
                            ui,
                            "censor_words_toggle",
                            &mut config.playback.censor_bad_words,
                            "Censor Bad Words & Slurs (f*ck, sh*t)",
                            palette,
                            on_save_config,
                        );
                        divider(ui, inner_w);
                        toggle_row(
                            ui,
                            "block_explicit_toggle",
                            &mut config.playback.block_explicit_content,
                            "Block Explicit Content From Being Viewed or Played",
                            palette,
                            on_save_config,
                        );
                    });
                    ui.add_space(14.0);
                }

                if matches!(active_tab, SettingsTab::All | SettingsTab::Storage) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Storage & Cache", "Manage cached audio, artwork, local library scans, and Hi-Fi sources.", palette);

                        toggle_row(ui, "cache_keep_toggle", &mut config.storage.keep_downloaded_cache, "Keep downloaded songs in cache", palette, on_save_config);
                        ui.add_space(6.0);

                        let (audio_bytes, artwork_bytes) = cache_stats;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
                            ui.label(egui::RichText::new(format!("Audio Cache: {}", format_bytes(audio_bytes))).size(12.5).color(palette.text_secondary));
                            ui.label(egui::RichText::new(format!("Artwork Cache: {}", format_bytes(artwork_bytes))).size(12.5).color(palette.text_secondary));
                            ui.label(egui::RichText::new(format!("Max Limit: {} GB", config.storage.max_cache_gb)).family(widgets::semibold()).size(12.5).color(palette.accent));
                        });
                        ui.add_space(10.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_clear_audio_cache"),
                                "Clear Audio Cache",
                                vec2(146.0, 34.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::ClearAudioCache;
                            }
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_clear_art_cache"),
                                "Clear Artwork Cache",
                                vec2(154.0, 34.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::ClearArtworkCache;
                            }
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_clear_all_cache"),
                                "Clear All Cache",
                                vec2(132.0, 34.0),
                                10.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::ClearAllCaches;
                            }
                        });

                        if let Some(msg) = cache_status {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(msg).size(12.0).color(palette.accent));
                        }

                        ui.add_space(12.0);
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
                    ui.add_space(14.0);
                }

                if matches!(active_tab, SettingsTab::All | SettingsTab::Updates) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Updates & App", &format!("Installed version: v{} ({}/{})", CURRENT_VERSION, std::env::consts::OS, std::env::consts::ARCH), palette);

                        toggle_row(ui, "chk_upd_toggle", &mut config.general.check_updates, "Automatically check for updates on launch", palette, on_save_config);
                        divider(ui, inner_w);
                        toggle_row(ui, "auto_upd_toggle", &mut config.general.auto_update, "Download updates automatically in background", palette, on_save_config);

                        ui.add_space(10.0);
                        let status_line = match &update_state.phase {
                            UpdatePhase::Idle => "Ready to check for updates.".to_string(),
                            UpdatePhase::Checking => "Checking GitHub releases...".to_string(),
                            UpdatePhase::UpToDate => format!("UPHOLD v{} is up to date.", CURRENT_VERSION),
                            UpdatePhase::Available => format!(
                                "Update available: v{}",
                                update_state.latest_version.as_deref().unwrap_or("new")
                            ),
                            UpdatePhase::Downloading => format!(
                                "Downloading update... {:.0}%",
                                update_state.progress * 100.0
                            ),
                            UpdatePhase::ReadyToInstall => format!(
                                "Update v{} downloaded and ready to install.",
                                update_state.latest_version.as_deref().unwrap_or("new")
                            ),
                            UpdatePhase::Installing => "Applying update...".to_string(),
                            UpdatePhase::Error(err) => format!("Update status: {}", err),
                        };
                        ui.label(egui::RichText::new(status_line).size(12.5).color(palette.accent));
                        ui.add_space(8.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_check_updates"),
                                "Check for Updates",
                                vec2(150.0, 34.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                !matches!(update_state.phase, UpdatePhase::Checking | UpdatePhase::Downloading),
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::CheckUpdates;
                            }

                            if matches!(update_state.phase, UpdatePhase::Available) {
                                if widgets::pill_button(
                                    ui,
                                    ui.id().with("btn_dl_update"),
                                    "Download Update",
                                    vec2(146.0, 34.0),
                                    10.0,
                                    palette.accent,
                                    Color32::WHITE,
                                    Color32::WHITE,
                                    true,
                                    true,
                                )
                                .clicked()
                                {
                                    *settings_action = SettingsAction::DownloadUpdate;
                                }
                            } else if matches!(update_state.phase, UpdatePhase::ReadyToInstall) {
                                if widgets::pill_button(
                                    ui,
                                    ui.id().with("btn_install_update"),
                                    "Install & Restart",
                                    vec2(146.0, 34.0),
                                    10.0,
                                    palette.accent,
                                    Color32::WHITE,
                                    Color32::WHITE,
                                    true,
                                    true,
                                )
                                .clicked()
                                {
                                    *settings_action = SettingsAction::InstallUpdate;
                                }
                            }

                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_whats_new"),
                                "What's New",
                                vec2(114.0, 34.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::OpenReleaseNotes;
                            }
                        });

                        if !cfg!(target_os = "android") && !is_mobile {
                            ui.add_space(14.0);
                            divider(ui, inner_w);
                            ui.label(egui::RichText::new("Desktop Integrations").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                            ui.add_space(4.0);
                            toggle_row(ui, "tray_toggle", &mut config.general.minimize_to_tray, "Keep running in System Tray when closed", palette, on_save_config);
                            divider(ui, inner_w);
                            toggle_row(ui, "discord_toggle", &mut config.general.discord_rpc_enabled, "Discord Rich Presence", palette, on_save_config);
                        }
                    });
                    ui.add_space(14.0);
                }

                if matches!(active_tab, SettingsTab::All | SettingsTab::Logs) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Diagnostics & Logs", "Normal runtime logs and crash reports for troubleshooting.", palette);

                        toggle_row(ui, "dbg_log_toggle", &mut config.advanced.debug_logging, "Verbose Debug Logging", palette, on_save_config);
                        ui.add_space(8.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_copy_diag"),
                                "Copy Logs & Crash Report",
                                vec2(190.0, 34.0),
                                10.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::CopyDiagnosticBundle;
                            }
                            #[cfg(not(target_os = "android"))]
                            if widgets::pill_button(
                                ui,
                                ui.id().with("btn_open_logs"),
                                "Open Logs Folder",
                                vec2(146.0, 34.0),
                                10.0,
                                Color32::from_white_alpha(16),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                *settings_action = SettingsAction::OpenLogsFolder;
                            }
                        });

                        if let Some(msg) = diagnostics_status {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(msg).size(12.0).color(palette.accent));
                        }

                        ui.add_space(10.0);
                        let recent = logging::read_recent_logs(24);
                        let preview = if recent.is_empty() {
                            "No log lines recorded yet in this session.".to_string()
                        } else {
                            recent.join("\n")
                        };
                        egui::Frame::none()
                            .fill(Color32::from_black_alpha(95))
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(10.0)
                            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width((inner_w - 20.0).max(160.0));
                                egui::ScrollArea::vertical()
                                    .id_salt("settings_log_preview")
                                    .max_height(130.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(preview)
                                                .family(egui::FontFamily::Monospace)
                                                .size(11.0)
                                                .color(palette.text_secondary),
                                        );
                                    });
                            });

                        if let Some(crash) = logging::read_latest_crash(log_dir) {
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new("Latest Crash Report").family(widgets::semibold()).size(12.5).color(Color32::from_rgb(248, 113, 113)));
                            ui.add_space(4.0);
                            egui::Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(60, 14, 18, 120))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 113, 113, 80)))
                                .rounding(10.0)
                                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 20.0).max(160.0));
                                    egui::ScrollArea::vertical()
                                        .id_salt("settings_crash_preview")
                                        .max_height(120.0)
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(crash)
                                                    .family(egui::FontFamily::Monospace)
                                                    .size(11.0)
                                                    .color(palette.text_primary),
                                            );
                                        });
                                });
                        }
                    });
                    ui.add_space(14.0);
                }

                if matches!(active_tab, SettingsTab::All | SettingsTab::Account) {
                    card_frame.show(ui, |ui| {
                        ui.set_width(inner_w);
                        section_header(ui, "Account & Cloud Sync", "Automatically syncs playlists, liked songs, and player settings across devices.", palette);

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
                }
            });
        });

        ui.add_space(36.0);
    });
}

fn section_header(ui: &mut Ui, title: &str, subtitle: &str, palette: &ThemePalette) {
    ui.label(egui::RichText::new(title).family(widgets::bold()).size(16.0).color(palette.text_primary));
    ui.add_space(2.0);
    ui.label(egui::RichText::new(subtitle).size(12.0).color(palette.text_dim));
    ui.add_space(10.0);
}

fn divider(ui: &mut Ui, width: f32) {
    let y = ui.cursor().min.y + 4.0;
    ui.painter().line_segment(
        [pos2(ui.min_rect().min.x, y), pos2(ui.min_rect().min.x + width, y)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(12)),
    );
    ui.add_space(8.0);
}

fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.2} GB", bytes as f64 / GB)
    } else if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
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
    let text_max_w = (row_w - 58.0).max(120.0);
    let galley = ui.fonts(|f| {
        f.layout(
            label.to_string(),
            FontId::proportional(13.5),
            palette.text_primary,
            text_max_w,
        )
    });
    let row_h = (galley.size().y + 14.0).max(34.0);
    let (row_rect, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
    let t = ui.ctx().animate_bool_with_time(ui.id().with(id_salt), *value, 0.16);
    let bg_col = widgets::mix(Color32::from_white_alpha(28), palette.accent, t);

    let text_pos = pos2(row_rect.min.x, row_rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(text_pos, galley, palette.text_primary);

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
