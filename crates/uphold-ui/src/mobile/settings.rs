use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::config::AppConfig;
use uphold_core::logging;
use uphold_core::models::{AudioQuality, ThemeMode};
use crate::firebase::FirebaseSession;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::mobile::MobileSettingsPage;
use crate::theme::ThemePalette;
use crate::updater::{UpdatePhase, UpdateState, CURRENT_VERSION};
use crate::views::settings::{AuthAction, SettingsAction};
use crate::widgets;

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

fn page_title(ui: &mut Ui, title: &str, t: &MobileTheme) {
    let title = crate::i18n::td(title);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        ui.label(
            egui::RichText::new(title)
                .family(widgets::bold())
                .size(28.0)
                .color(t.text_primary),
        );
    });
    ui.add_space(16.0);
}

fn row_divider(ui: &mut Ui, inset_x: f32, w: f32, t: &MobileTheme) {
    ui.horizontal(|ui| {
        ui.add_space(PAD_X + inset_x);
        let (r, _) = ui.allocate_exact_size(vec2((w - inset_x).max(40.0), 1.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, t.hairline);
    });
}

fn category_row(
    ui: &mut Ui,
    w: f32,
    icon: MobIcon,
    title: &str,
    subtitle: &str,
    divider: bool,
    t: &MobileTheme,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (r, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
        if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(r, 12.0, t.surface_1);
        }
        let icon_c = pos2(r.min.x + 14.0, r.center().y);
        icons::draw(ui.painter(), icon_c, 19.0, icon, t.accent);

        let tx = r.min.x + 44.0;
        let tw = (r.max.x - tx - 26.0).max(100.0);
        tokens::draw_text_fit(
            ui,
            pos2(tx, r.center().y - 9.0),
            Align2::LEFT_CENTER,
            title,
            FontId::new(15.5, widgets::semibold()),
            t.text_primary,
            tw,
        );
        tokens::draw_text_fit(
            ui,
            pos2(tx, r.center().y + 10.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(12.5),
            t.text_secondary,
            tw,
        );
        icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);

        if divider {
            ui.painter().line_segment(
                [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                Stroke::new(1.0_f32, t.hairline),
            );
        }
        if resp.clicked() {
            clicked = true;
        }
    });
    clicked
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(
    ui: &mut Ui,
    id: &str,
    w: f32,
    title: &str,
    subtitle: Option<&str>,
    value: &mut bool,
    divider: bool,
    t: &MobileTheme,
    on_save: &mut bool,
) {
    let title = crate::i18n::td(title);
    let subtitle = subtitle.map(crate::i18n::td);
    let text_w = (w - 64.0).max(120.0);
    let title_g = ui.fonts(|f| f.layout(title.to_string(), FontId::new(15.0, widgets::semibold()), t.text_primary, text_w));
    let sub_g = subtitle.map(|s| ui.fonts(|f| f.layout(s.to_string(), FontId::proportional(12.5), t.text_secondary, text_w)));
    let text_h = title_g.size().y + sub_g.as_ref().map(|g| g.size().y + 3.0).unwrap_or(0.0);
    let row_h = (text_h + 24.0).max(56.0);

    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
        let sw_t = ui.ctx().animate_bool_with_time(Id::new(("mob3_sw", id)), *value, t.anim_time(0.16));

        let ty = rect.center().y - text_h * 0.5;
        let th = title_g.size().y;
        ui.painter().galley(pos2(rect.min.x, ty), title_g, t.text_primary);
        if let Some(sg) = sub_g {
            ui.painter().galley(pos2(rect.min.x, ty + th + 3.0), sg, t.text_secondary);
        }

        let sw_w = 46.0;
        let sw_h = 26.0;
        let sw_r = Rect::from_center_size(pos2(rect.max.x - sw_w * 0.5, rect.center().y), vec2(sw_w, sw_h));
        let track_off = if t.is_light { Color32::from_rgba_unmultiplied(0, 0, 0, 36) } else { Color32::from_white_alpha(36) };
        ui.painter().rect_filled(sw_r, sw_h * 0.5, widgets::mix(track_off, t.accent, sw_t));
        let knob_x = sw_r.min.x + sw_h * 0.5 + sw_t * (sw_w - sw_h);
        ui.painter().circle_filled(pos2(knob_x, sw_r.center().y), 10.0, Color32::WHITE);

        if divider {
            ui.painter().line_segment(
                [pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)],
                Stroke::new(1.0_f32, t.hairline),
            );
        }
        if resp.clicked() {
            *value = !*value;
            *on_save = true;
        }
    });
}

fn text_field(ui: &mut Ui, w: f32, label: &str, value: &mut String, hint: &str, password: bool, t: &MobileTheme) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.label(egui::RichText::new(label).family(widgets::semibold()).size(12.5).color(t.text_secondary));
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, 46.0), Sense::hover());
            ui.painter().rect_filled(r, 12.0, t.surface_1);
            ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, t.border_subtle));
            let er = Rect::from_min_max(pos2(r.min.x + 14.0, r.min.y), pos2(r.max.x - 14.0, r.max.y));
            changed = tokens::centered_text_edit(ui, er, value, hint, 14.5, password, t).changed();
        });
    });
    changed
}

fn custom_color_row(
    ui: &mut Ui,
    w: f32,
    label: &str,
    hex_value: &mut String,
    fallback: Color32,
    divider: bool,
    t: &MobileTheme,
    on_save: &mut bool,
) {
    let mut color = crate::theme::parse_hex_color(hex_value, fallback);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        ui.allocate_ui(vec2(w, 46.0), |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(egui::RichText::new(label).size(14.5).color(t.text_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed() {
                        *hex_value = crate::theme::format_hex_color(color);
                        *on_save = true;
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(hex_value.as_str()).family(egui::FontFamily::Monospace).size(12.0).color(t.text_muted));
                });
            });
        });
    });
    if divider {
        row_divider(ui, 0.0, w, t);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_settings(
    ui: &mut Ui,
    t: &MobileTheme,
    page: &mut MobileSettingsPage,
    config: &mut AppConfig,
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
    has_active_track: bool,
    on_exit: &mut bool,
    on_open_credits: &mut bool,
) {
    let back_lbl = if *page == MobileSettingsPage::Root {
        crate::i18n::t("Done")
    } else {
        crate::i18n::t("Settings")
    };
    let (pinned_back, _) = tokens::page_header_back(ui, back_lbl, None, t);
    if pinned_back {
        if *page == MobileSettingsPage::Root {
            *on_exit = true;
        } else {
            *page = MobileSettingsPage::Root;
        }
    }

    let slider_dragging = ui.ctx().data(|d| d.get_temp::<bool>(Id::new("uphold_slider_drag")).unwrap_or(false));
    egui::ScrollArea::vertical()
        .id_salt(("mob3_settings_scroll", *page))
        .drag_to_scroll(!slider_dragging)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);

            match *page {
                MobileSettingsPage::Root => {
                    page_title(ui, crate::i18n::t("Settings"), t);

                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
                        ui.painter().rect_filled(r, 16.0, if resp.is_pointer_button_down_on() { t.surface_pressed } else { t.surface_1 });
                        let av_r = Rect::from_min_size(pos2(r.min.x + 14.0, r.center().y - 23.0), vec2(46.0, 46.0));
                        ui.painter().rect_filled(av_r, 14.0, t.accent_soft);
                        icons::draw(ui.painter(), av_r.center(), 20.0, MobIcon::User, t.accent);

                        let tx = av_r.max.x + 14.0;
                        let tw = (r.max.x - tx - 28.0).max(100.0);
                        if let Some(sess) = firebase_session {
                            let name = crate::firebase::display_handle(sess, &config.general.user_name);
                            let sub = format!("Cloud sync · {}", crate::firebase::censor_email(&sess.email));
                            tokens::draw_text_fit(ui, pos2(tx, r.center().y - 9.0), Align2::LEFT_CENTER, &name, FontId::new(16.0, widgets::bold()), t.text_primary, tw);
                            tokens::draw_text_fit(ui, pos2(tx, r.center().y + 10.0), Align2::LEFT_CENTER, &sub, FontId::proportional(12.5), t.text_secondary, tw);
                        } else {
                            tokens::draw_text_fit(ui, pos2(tx, r.center().y - 9.0), Align2::LEFT_CENTER, "Sign in to UPHOLD", FontId::new(16.0, widgets::bold()), t.text_primary, tw);
                            tokens::draw_text_fit(ui, pos2(tx, r.center().y + 10.0), Align2::LEFT_CENTER, "Sync library, playlists & settings", FontId::proportional(12.5), t.text_secondary, tw);
                        }
                        icons::draw(ui.painter(), pos2(r.max.x - 16.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                        if resp.clicked() {
                            *page = MobileSettingsPage::Account;
                        }
                    });

                    ui.add_space(26.0);
                    tokens::eyebrow(ui, "Preferences", t);
                    ui.add_space(6.0);

                    let theme_sub = format!("{} theme", config.appearance.theme.label());
                    let stage_sub = format!(
                        "{}{}",
                        config.appearance.player_appearance.label(),
                        if config.appearance.video_snippet { " · Video Snippet" } else { "" }
                    );
                    let lyr_sub = format!(
                        "{}{}",
                        config.playback.lyrics_provider.label(),
                        if config.playback.romanize_lyrics { " · Romaji" } else { "" }
                    );
                    let play_sub = format!("{:?} · Crossfade {}s", config.playback.audio_quality, config.playback.crossfade_seconds);
                    let rev_sub = crate::i18n::t(config.playback.reverb_preset.label());
                    let content_sub = if config.playback.censor_bad_words || config.playback.block_explicit_content { "Filters active" } else { crate::i18n::t("Off") };
                    let lang_sub = format!("{} · {}", crate::i18n::language_label(&config.general.language), config.general.user_name);
                    let cache_sub = format!("{} cached", format_bytes(cache_stats.0 + cache_stats.1));
                    let perf_sub = if config.appearance.simple_mode {
                        "Simple Mode"
                    } else if config.appearance.eco_mode {
                        "Low Power / Eco"
                    } else {
                        "Standard"
                    };

                    if category_row(ui, w, MobIcon::Spark, crate::i18n::t("Theme & Colors"), &theme_sub, true, t) {
                        *page = MobileSettingsPage::Appearance;
                    }
                    if category_row(ui, w, MobIcon::Play, crate::i18n::t("Now Playing & Canvas"), &stage_sub, true, t) {
                        *page = MobileSettingsPage::NowPlaying;
                    }
                    if category_row(ui, w, MobIcon::Lyrics, crate::i18n::t("Lyrics & Translation"), &lyr_sub, true, t) {
                        *page = MobileSettingsPage::Lyrics;
                    }
                    if category_row(ui, w, MobIcon::Console, crate::i18n::t("Playback Engine"), &play_sub, true, t) {
                        *page = MobileSettingsPage::Playback;
                    }
                    if category_row(ui, w, MobIcon::Tune, crate::i18n::t("Audio, EQ & Ambience"), rev_sub, true, t) {
                        *page = MobileSettingsPage::AudioAmbience;
                    }
                    if category_row(ui, w, MobIcon::Shield, crate::i18n::t("Content Filters"), content_sub, true, t) {
                        *page = MobileSettingsPage::Content;
                    }
                    if category_row(ui, w, MobIcon::User, crate::i18n::t("Language & Profile"), &lang_sub, true, t) {
                        *page = MobileSettingsPage::LanguageProfile;
                    }
                    if category_row(ui, w, MobIcon::Folder, crate::i18n::t("Storage & Cache"), &cache_sub, true, t) {
                        *page = MobileSettingsPage::Storage;
                    }
                    if category_row(ui, w, MobIcon::Spark, crate::i18n::t("Performance & Eco"), perf_sub, false, t) {
                        *page = MobileSettingsPage::Performance;
                    }

                    ui.add_space(26.0);
                    tokens::eyebrow(ui, "System", t);
                    ui.add_space(6.0);

                    let ver_sub = format!("v{} · Logs & crash reports", CURRENT_VERSION);
                    let priv_sub = if config.general.collect_listening_stats { "Encore stats enabled" } else { "Minimal data mode" };

                    if category_row(ui, w, MobIcon::Download, crate::i18n::t("Updates & Logs"), &ver_sub, true, t) {
                        *page = MobileSettingsPage::Updates;
                    }
                    if category_row(ui, w, MobIcon::Encore, crate::i18n::t("Data & Privacy"), priv_sub, true, t) {
                        *page = MobileSettingsPage::Privacy;
                    }
                    if category_row(ui, w, MobIcon::Info, crate::i18n::t("About & Credits"), "UPHOLD project & open-source licenses", true, t) {
                        *on_open_credits = true;
                    }
                    if category_row(ui, w, MobIcon::Heart, "$ Donate", "Support UPHOLD on ko-fi.com/4pixels", false, t) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://ko-fi.com/4pixels"));
                    }
                }

                MobileSettingsPage::Appearance => {
                    page_title(ui, crate::i18n::t("Theme & Colors"), t);

                    tokens::eyebrow(ui, "Theme", t);
                    ui.add_space(10.0);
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
                    let gap = 10.0;
                    let col_w = (w - gap) * 0.5;
                    for row in themes.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (ci, &mode) in row.iter().enumerate() {
                                if ci > 0 {
                                    ui.add_space(gap);
                                }
                                let sel = config.appearance.theme == mode;
                                let preview = ThemePalette::for_mode(mode);
                                let (r, resp) = ui.allocate_exact_size(vec2(col_w, 72.0), Sense::click());
                                let sc = tokens::press_scale(ui, resp.id, resp.is_pointer_button_down_on(), t);
                                let dr = Rect::from_center_size(r.center(), r.size() * sc);
                                ui.painter().rect_filled(dr, 14.0, if sel { t.accent_soft } else { t.surface_1 });
                                if sel {
                                    ui.painter().rect_stroke(dr, 14.0, Stroke::new(1.6_f32, preview.accent));
                                } else {
                                    ui.painter().rect_stroke(dr, 14.0, Stroke::new(1.0_f32, t.border_subtle));
                                }

                                let sw_r = Rect::from_min_size(pos2(dr.min.x + 8.0, dr.min.y + 8.0), vec2(dr.width() - 16.0, 34.0));
                                ui.painter().rect_filled(sw_r, 8.0, preview.bg_base);
                                if preview.is_liquid {
                                    let p_clip = ui.painter().with_clip_rect(sw_r);
                                    p_clip.circle_filled(pos2(sw_r.min.x + sw_r.width() * 0.25, sw_r.min.y + 12.0), 22.0, Color32::from_rgba_unmultiplied(56, 189, 248, 88));
                                    p_clip.circle_filled(pos2(sw_r.max.x - sw_r.width() * 0.22, sw_r.max.y - 6.0), 22.0, Color32::from_rgba_unmultiplied(168, 85, 247, 88));
                                } else if matches!(mode, ThemeMode::Aurora | ThemeMode::Synthwave) {
                                    let p_clip = ui.painter().with_clip_rect(sw_r);
                                    p_clip.circle_filled(pos2(sw_r.min.x + sw_r.width() * 0.30, sw_r.center().y), 20.0, widgets::with_alpha(preview.accent, 65));
                                }
                                let mini_side = Rect::from_min_size(pos2(sw_r.min.x + 4.0, sw_r.min.y + 4.0), vec2(18.0, sw_r.height() - 8.0));
                                ui.painter().rect_filled(mini_side, 4.0, preview.bg_surface);
                                ui.painter().rect_filled(Rect::from_min_size(pos2(mini_side.min.x + 3.0, mini_side.min.y + 4.0), vec2(12.0, 4.0)), 2.0, preview.accent);
                                ui.painter().rect_filled(Rect::from_min_size(pos2(mini_side.max.x + 5.0, sw_r.min.y + 6.0), vec2(26.0, 5.0)), 2.5, preview.text_primary);
                                ui.painter().rect_filled(Rect::from_min_size(pos2(mini_side.max.x + 5.0, sw_r.min.y + 15.0), vec2(18.0, 4.0)), 2.0, preview.text_dim);
                                ui.painter().circle_filled(pos2(sw_r.max.x - 10.0, sw_r.max.y - 10.0), 5.0, preview.accent);

                                ui.painter().text(
                                    pos2(dr.min.x + 10.0, dr.max.y - 15.0),
                                    Align2::LEFT_CENTER,
                                    mode.label(),
                                    FontId::new(13.0, if sel { widgets::bold() } else { widgets::semibold() }),
                                    if sel { t.text_primary } else { t.text_secondary },
                                );
                                if resp.clicked() {
                                    config.appearance.theme = mode;
                                    *on_save_config = true;
                                }
                            }
                        });
                        ui.add_space(gap);
                    }

                    if config.appearance.theme == ThemeMode::Custom {
                        ui.add_space(18.0);
                        tokens::eyebrow(ui, crate::i18n::t("Custom Palette Studio"), t);
                        ui.add_space(8.0);
                        let pal = ThemePalette::from_config(&config.appearance);
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                let half = ((w - 10.0) * 0.5).floor();
                                if w >= 330.0 {
                                    ui.horizontal(|ui| {
                                        crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Primary Accent"), &mut config.appearance.custom_primary, Color32::from_rgb(139, 92, 246), &pal, on_save_config);
                                        ui.add_space(10.0);
                                        crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Surface & Cards"), &mut config.appearance.custom_secondary, Color32::from_rgb(24, 24, 34), &pal, on_save_config);
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Canvas Background"), &mut config.appearance.custom_background, Color32::from_rgb(10, 10, 14), &pal, on_save_config);
                                        ui.add_space(10.0);
                                        crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Primary Text"), &mut config.appearance.custom_text, Color32::from_rgb(244, 244, 246), &pal, on_save_config);
                                    });
                                } else {
                                    custom_color_row(ui, w, crate::i18n::t("Primary Accent"), &mut config.appearance.custom_primary, Color32::from_rgb(139, 92, 246), true, t, on_save_config);
                                    custom_color_row(ui, w, crate::i18n::t("Surface & Cards"), &mut config.appearance.custom_secondary, Color32::from_rgb(24, 24, 34), true, t, on_save_config);
                                    custom_color_row(ui, w, crate::i18n::t("Canvas Background"), &mut config.appearance.custom_background, Color32::from_rgb(10, 10, 14), true, t, on_save_config);
                                    custom_color_row(ui, w, crate::i18n::t("Primary Text"), &mut config.appearance.custom_text, Color32::from_rgb(244, 244, 246), false, t, on_save_config);
                                }
                                ui.add_space(8.0);
                                crate::feature_widgets::render_extra_custom_theme_controls(ui, config, &pal, on_save_config);
                                ui.add_space(8.0);
                                if tokens::secondary_button(ui, "m3_cust_rst", crate::i18n::t("Reset Defaults"), None, w, 40.0, t).clicked() {
                                    config.appearance.custom_primary = "#8B5CF6".to_string();
                                    config.appearance.custom_secondary = "#181822".to_string();
                                    config.appearance.custom_background = "#0A0A0E".to_string();
                                    config.appearance.custom_text = "#F4F4F6".to_string();
                                    *on_save_config = true;
                                }
                                ui.add_space(8.0);
                                crate::views::fullscreen::render_custom_theme_presets(
                                    ui,
                                    &mut config.appearance.custom_primary,
                                    &mut config.appearance.custom_secondary,
                                    &mut config.appearance.custom_background,
                                    &mut config.appearance.custom_text,
                                    &mut config.appearance.saved_custom_themes,
                                    &pal,
                                    w,
                                    on_save_config,
                                );
                            });
                        });
                    }

                    ui.add_space(18.0);
                    tokens::eyebrow(ui, "Effects & motion", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "no_glow", w, crate::i18n::t("Disable Ambient Glow"), Some("Turns off animated background orbs"), &mut config.appearance.disable_ambient_glow, true, t, on_save_config);
                    toggle_row(ui, "anim", w, crate::i18n::t("Smooth UI Animations"), Some("Transitions and tactile feedback"), &mut config.appearance.animations_enabled, true, t, on_save_config);
                    toggle_row(ui, "blur", w, crate::i18n::t("Ambient Cover Tint"), Some("Artwork color atmosphere"), &mut config.appearance.blur_enabled, true, t, on_save_config);
                    toggle_row(ui, "compact", w, crate::i18n::t("Compact Density"), None, &mut config.appearance.compact_mode, false, t, on_save_config);
                }

                MobileSettingsPage::NowPlaying => {
                    page_title(ui, crate::i18n::t("Now Playing & Canvas"), t);
                    tokens::eyebrow(ui, crate::i18n::t("Now Playing Stage"), t);
                    ui.add_space(10.0);
                    let gap = 10.0;
                    let col_w = (w - gap) * 0.5;
                    let pa_all = uphold_core::models::PlayerAppearance::ALL;
                    for row in pa_all.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (ci, &pa) in row.iter().enumerate() {
                                if ci > 0 {
                                    ui.add_space(gap);
                                }
                                let sel = config.appearance.player_appearance == pa;
                                let (r, resp) = ui.allocate_exact_size(vec2(col_w, 56.0), Sense::click());
                                let sc = tokens::press_scale(ui, resp.id, resp.is_pointer_button_down_on(), t);
                                let dr = Rect::from_center_size(r.center(), r.size() * sc);
                                ui.painter().rect_filled(dr, 12.0, if sel { t.accent_soft } else { t.surface_1 });
                                if sel {
                                    ui.painter().rect_stroke(dr, 12.0, Stroke::new(1.5_f32, t.accent));
                                }
                                tokens::draw_text_fit(
                                    ui,
                                    pos2(dr.min.x + 12.0, dr.center().y - 8.0),
                                    Align2::LEFT_CENTER,
                                    pa.label(),
                                    FontId::new(13.5, if sel { widgets::bold() } else { widgets::semibold() }),
                                    if sel { t.text_primary } else { t.text_secondary },
                                    dr.width() - 24.0,
                                );
                                tokens::draw_text_fit(
                                    ui,
                                    pos2(dr.min.x + 12.0, dr.center().y + 10.0),
                                    Align2::LEFT_CENTER,
                                    pa.subtitle(),
                                    FontId::proportional(10.5),
                                    t.text_muted,
                                    dr.width() - 24.0,
                                );
                                if resp.clicked() {
                                    config.appearance.player_appearance = pa;
                                    *on_save_config = true;
                                }
                            }
                        });
                        ui.add_space(gap);
                    }

                    if config.appearance.player_appearance == uphold_core::models::PlayerAppearance::Custom {
                        ui.add_space(12.0);
                        let pal = ThemePalette::from_config(&config.appearance);
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                crate::views::fullscreen::render_custom_player_editor(
                                    ui,
                                    &mut config.appearance.custom_player,
                                    &mut config.appearance.saved_custom_players,
                                    &pal,
                                    w,
                                    true,
                                    on_save_config,
                                );
                            });
                        });
                    }

                    ui.add_space(12.0);
                    toggle_row(
                        ui,
                        "video_snippet",
                        w,
                        crate::i18n::t("Video Snippet"),
                        Some(crate::i18n::t("Loop a softly blurred motion snippet behind lyrics")),
                        &mut config.appearance.video_snippet,
                        true,
                        t,
                        on_save_config,
                    );
                    toggle_row(
                        ui,
                        "vis",
                        w,
                        crate::i18n::t("Live Audio Waveform"),
                        Some("Real-time acoustic bar in Now Playing"),
                        &mut config.appearance.show_visualizer,
                        true,
                        t,
                        on_save_config,
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.label(egui::RichText::new(crate::i18n::t("Adaptive Lyrics Appearance")).size(13.5).family(widgets::semibold()).color(t.text_primary));
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                for mode in uphold_core::models::LyricColorMode::ALL {
                                    let active = config.appearance.lyric_color_mode == *mode;
                                    let lbl = mode.label();
                                    let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(12.0, widgets::semibold()), t.text_primary).size().x);
                                    let (r, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 32.0), Sense::click());
                                    ui.painter().rect_filled(r, 16.0, if active { t.accent } else { t.surface_2 });
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(12.0, widgets::semibold()), if active { Color32::WHITE } else { t.text_secondary });
                                    if resp.clicked() {
                                        config.appearance.lyric_color_mode = *mode;
                                        *on_save_config = true;
                                    }
                                }
                            });
                        });
                    });
                }

                MobileSettingsPage::Lyrics => {
                    page_title(ui, crate::i18n::t("Lyrics & Translation"), t);
                    let pal = ThemePalette::from_config(&config.appearance);
                    tokens::eyebrow(ui, crate::i18n::t("Lyrics Provider"), t);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.label(
                                egui::RichText::new(crate::i18n::t("Choose preferred source for synced & word-timed lyrics"))
                                    .size(12.5)
                                    .color(t.text_secondary),
                            );
                            ui.add_space(8.0);
                            let prov_opts: Vec<(uphold_core::models::LyricsProvider, &str)> = uphold_core::models::LyricsProvider::ALL
                                .iter()
                                .map(|&p| (p, crate::i18n::t(p.label())))
                                .collect();
                            if widgets::animated_dropdown(
                                ui,
                                "mob3_lyrics_provider_dd",
                                &mut config.playback.lyrics_provider,
                                &prov_opts,
                                w.min(280.0),
                                &pal,
                            ) {
                                *on_save_config = true;
                            }
                        });
                    });
                    ui.add_space(16.0);
                    toggle_row(ui, "romanize", w, crate::i18n::t("Read-Along Lyrics Romanization"), Some("Show Latin pronunciation under non-Latin lyrics"), &mut config.playback.romanize_lyrics, true, t, on_save_config);
                    toggle_row(ui, "lyr_blur", w, crate::i18n::t("Lyrics Depth Blur"), Some("Softly blur lyrics farther from the active line"), &mut config.appearance.lyric_distance_blur, false, t, on_save_config);
                }

                MobileSettingsPage::Performance => {
                    page_title(ui, crate::i18n::t("Performance & Eco"), t);
                    tokens::eyebrow(ui, "Optimization & performance", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "simple_mode", w, crate::i18n::t("Simple Mode"), Some("Ultra-lightweight: disables blur/glows, shrinks RAM & cache"), &mut config.appearance.simple_mode, true, t, on_save_config);
                    toggle_row(ui, "eco", w, crate::i18n::t("Low Power / Eco Mode"), Some("Cap FPS & reduce GPU work to save battery"), &mut config.appearance.eco_mode, true, t, on_save_config);
                    toggle_row(ui, "fpshud", w, "Performance & Frame-Time HUD", Some("Live FPS and frame time pill in top corner"), &mut config.advanced.show_fps_overlay, true, t, on_save_config);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.label(egui::RichText::new("RAM Memory Limiter").size(13.5).family(widgets::semibold()).color(t.text_primary));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                for (mb, lbl) in [(0u32, "Auto"), (128, "128 MB"), (256, "256 MB"), (512, "512 MB"), (1024, "1 GB")] {
                                    let active = config.appearance.ram_limit_mb == mb;
                                    let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(12.0, widgets::semibold()), t.text_primary).size().x);
                                    let (r, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 30.0), Sense::click());
                                    ui.painter().rect_filled(r, 15.0, if active { t.accent } else { t.surface_2 });
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(12.0, widgets::semibold()), if active { Color32::WHITE } else { t.text_secondary });
                                    if resp.clicked() {
                                        config.appearance.ram_limit_mb = mb;
                                        *on_save_config = true;
                                    }
                                }
                            });
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new("CPU Usage Limiter").size(13.5).family(widgets::semibold()).color(t.text_primary));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                for (pct, lbl) in [(25u32, "25%"), (50, "50%"), (75, "75%"), (100, "100%")] {
                                    let active = config.appearance.cpu_limit_pct == pct;
                                    let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(12.0, widgets::semibold()), t.text_primary).size().x);
                                    let (r, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 30.0), Sense::click());
                                    ui.painter().rect_filled(r, 15.0, if active { t.accent } else { t.surface_2 });
                                    ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(12.0, widgets::semibold()), if active { Color32::WHITE } else { t.text_secondary });
                                    if resp.clicked() {
                                        config.appearance.cpu_limit_pct = pct;
                                        *on_save_config = true;
                                    }
                                }
                            });
                        });
                    });
                }

                MobileSettingsPage::Playback => {
                    page_title(ui, crate::i18n::t("Playback Engine"), t);

                    tokens::eyebrow(ui, "Audio quality", t);
                    ui.add_space(6.0);
                    let qualities = [
                        (AudioQuality::Lossless, "Lossless", "24-bit studio FLAC when available"),
                        (AudioQuality::Master, "Master", "FLAC 512 kbps high-res stream"),
                        (AudioQuality::High, "High", "320 kbps crisp audio"),
                        (AudioQuality::Standard, "Standard", "160 kbps data-saving stream"),
                    ];
                    for (i, (q, title, desc)) in qualities.into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            let sel = config.playback.audio_quality == q;
                            let (r, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
                            if resp.is_pointer_button_down_on() {
                                ui.painter().rect_filled(r, 10.0, t.surface_1);
                            }
                            tokens::draw_text_fit(ui, pos2(r.min.x, r.center().y - 9.0), Align2::LEFT_CENTER, title, FontId::new(15.5, widgets::semibold()), if sel { t.accent } else { t.text_primary }, w - 34.0);
                            tokens::draw_text_fit(ui, pos2(r.min.x, r.center().y + 10.0), Align2::LEFT_CENTER, desc, FontId::proportional(12.5), t.text_secondary, w - 34.0);
                            if sel {
                                icons::draw(ui.painter(), pos2(r.max.x - 12.0, r.center().y), 17.0, MobIcon::Check, t.accent);
                            }
                            if i < 3 {
                                ui.painter().line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, t.hairline));
                            }
                            if resp.clicked() {
                                config.playback.audio_quality = q;
                                *on_save_config = true;
                            }
                        });
                    }

                    ui.add_space(22.0);
                    tokens::eyebrow(ui, "Default playback speed", t);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let speeds = [(0.75_f32, "0.75x"), (1.0, "1.0x"), (1.1, "1.1x"), (1.25, "1.25x"), (1.5, "1.5x")];
                        let sw = ((w - 24.0) / 5.0).max(46.0);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (spd, lbl) in speeds {
                            let sel = (config.playback.default_speed - spd).abs() < 0.02;
                            let (r, resp) = ui.allocate_exact_size(vec2(sw, 36.0), Sense::click());
                            ui.painter().rect_filled(r, 9.0, if sel { t.accent } else { t.surface_1 });
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(12.5, widgets::semibold()), if sel { t.on_accent } else { t.text_secondary });
                            if resp.clicked() {
                                config.playback.default_speed = spd;
                                *on_save_config = true;
                            }
                        }
                    });

                    ui.add_space(20.0);
                    tokens::eyebrow(ui, "Crossfade", t);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let fades = [(0u32, "Off"), (2, "2s"), (4, "4s"), (6, "6s"), (8, "8s"), (12, "12s")];
                        let fw = ((w - 30.0) / 6.0).max(40.0);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (secs, lbl) in fades {
                            let sel = config.playback.crossfade_seconds == secs;
                            let (r, resp) = ui.allocate_exact_size(vec2(fw, 36.0), Sense::click());
                            ui.painter().rect_filled(r, 9.0, if sel { t.accent } else { t.surface_1 });
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(12.5, widgets::semibold()), if sel { t.on_accent } else { t.text_secondary });
                            if resp.clicked() {
                                config.playback.crossfade_seconds = secs;
                                *on_save_config = true;
                            }
                        }
                    });

                    ui.add_space(20.0);
                    tokens::eyebrow(ui, "Engine & controls", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "rem", w, "Show Time Left", Some("Display remaining time (-1:23) instead of total"), &mut config.playback.show_remaining_time, true, t, on_save_config);
                    toggle_row(ui, "prev3", w, "Previous Restarts After 3s", None, &mut config.playback.prev_restarts_after_3s, true, t, on_save_config);
                    toggle_row(ui, "gapless", w, crate::i18n::t("Gapless Playback Engine"), Some("Zero-gap transitions between album tracks"), &mut config.playback.gapless_playback, true, t, on_save_config);
                    toggle_row(ui, "instant", w, crate::i18n::t("Instant Playback Streaming"), Some("Start playing immediately while caching in background"), &mut config.playback.instant_playback, true, t, on_save_config);
                    toggle_row(ui, "rg", w, crate::i18n::t("Volume Normalization"), Some("ReplayGain consistent loudness"), &mut config.playback.replay_gain, true, t, on_save_config);

                    ui.add_space(20.0);
                    tokens::eyebrow(ui, "Queue & library behavior", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "auto", w, crate::i18n::t("Autoplay Similar Tracks"), Some("Continue listening when the queue finishes"), &mut config.playback.autoplay_recommendations, true, t, on_save_config);
                    toggle_row(ui, "clearq", w, "Clear Queue on New Song", None, &mut config.playback.clear_queue_on_new_song, true, t, on_save_config);
                    toggle_row(ui, "resume", w, "Remember Last Played Song", Some("Restore playback position on launch"), &mut config.general.resume_on_startup, true, t, on_save_config);
                    toggle_row(ui, "confdel", w, "Confirm Playlist Deletion", None, &mut config.general.confirm_playlist_delete, false, t, on_save_config);
                }

                MobileSettingsPage::AudioAmbience => {
                    page_title(ui, crate::i18n::t("Audio, EQ & Ambience"), t);
                    toggle_row(ui, "mono", w, crate::i18n::t("Mono Audio"), Some("Combine left and right stereo channels"), &mut config.playback.mono_audio, true, t, on_save_config);
                    toggle_row(ui, "pmute", w, crate::i18n::t("Pause When Muted"), None, &mut config.playback.pause_on_mute, true, t, on_save_config);
                    ui.add_space(16.0);
                    tokens::eyebrow(ui, crate::i18n::t("Reverb & Ambience"), t);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            let pal = ThemePalette::from_config(&config.appearance);
                            let shared_audio = uphold_audio::AudioEngine::shared();
                            crate::feature_widgets::render_reverb_ambience_card(ui, config, &shared_audio, &pal, on_save_config);
                        });
                    });
                }

                MobileSettingsPage::Content => {
                    page_title(ui, crate::i18n::t("Content Filters"), t);
                    toggle_row(ui, "censor", w, crate::i18n::t("Censor Bad Words & Slurs"), Some("Masks profanity in song titles and lyrics"), &mut config.playback.censor_bad_words, true, t, on_save_config);
                    toggle_row(ui, "blockexp", w, crate::i18n::t("Block Explicit Content"), Some("Hides explicit tracks and prevents playback"), &mut config.playback.block_explicit_content, false, t, on_save_config);
                }

                MobileSettingsPage::LanguageProfile => {
                    page_title(ui, crate::i18n::t("Language & Profile"), t);
                    tokens::eyebrow(ui, crate::i18n::t("Language"), t);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            let pal = ThemePalette::from_config(&config.appearance);
                            crate::feature_widgets::render_language_card(ui, config, &pal, on_save_config);
                        });
                    });
                    ui.add_space(18.0);
                    if text_field(ui, w, crate::i18n::t("Display Name"), &mut config.general.user_name, "Listener", false, t) {
                        *on_save_config = true;
                    }
                    ui.add_space(14.0);
                    if text_field(ui, w, "Lossless API URL (optional)", &mut config.advanced.lossless_api_url, "https://your-hifi-api.example", false, t) {
                        *on_save_config = true;
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.label(egui::RichText::new("Tries .flac first on Lossless/Master, then falls back to YouTube Music.").size(12.0).color(t.text_muted));
                            ui.add_space(14.0);
                            if tokens::primary_button(ui, "m3s_scan", "Scan Device Music", Some(MobIcon::Folder), w, 44.0, t).clicked() {
                                *on_rescan_local = true;
                            }
                        });
                    });
                }

                MobileSettingsPage::Storage => {
                    page_title(ui, crate::i18n::t("Storage & Cache"), t);

                    tokens::eyebrow(ui, "Cache management", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "keepc", w, "Keep Downloaded Cache", Some("Store streamed tracks locally for replay"), &mut config.storage.keep_downloaded_cache, true, t, on_save_config);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("Audio: {}", format_bytes(cache_stats.0))).size(13.0).color(t.text_secondary));
                                ui.add_space(14.0);
                                ui.label(egui::RichText::new(format!("Artwork: {}", format_bytes(cache_stats.1))).size(13.0).color(t.text_secondary));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new(format!("Max {} GB", config.storage.max_cache_gb)).family(widgets::semibold()).size(13.0).color(t.accent));
                                });
                            });
                            ui.add_space(12.0);
                            let half = ((w - 10.0) * 0.5).max(100.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if tokens::secondary_button(ui, "m3s_clr_aud", "Clear Audio", None, half, 42.0, t).clicked() {
                                    *settings_action = SettingsAction::ClearAudioCache;
                                }
                                if tokens::secondary_button(ui, "m3s_clr_art", "Clear Artwork", None, half, 42.0, t).clicked() {
                                    *settings_action = SettingsAction::ClearArtworkCache;
                                }
                            });
                            ui.add_space(8.0);
                            if tokens::primary_button(ui, "m3s_clr_all", "Clear All Cache", None, w, 44.0, t).clicked() {
                                *settings_action = SettingsAction::ClearAllCaches;
                            }
                            if let Some(msg) = cache_status {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(msg).size(12.5).color(t.accent));
                            }
                        });
                    });
                }

                MobileSettingsPage::Updates => {
                    page_title(ui, "Updates & Diagnostics", t);

                    tokens::eyebrow(ui, "App updates", t);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.label(
                            egui::RichText::new(format!("Installed: v{} ({}/{})", CURRENT_VERSION, std::env::consts::OS, std::env::consts::ARCH))
                                .family(widgets::semibold())
                                .size(13.5)
                                .color(t.text_secondary),
                        );
                    });
                    ui.add_space(6.0);
                    toggle_row(ui, "chkupd", w, "Check Updates on Launch", None, &mut config.general.check_updates, true, t, on_save_config);
                    toggle_row(ui, "autoupd", w, "Download Updates Automatically", None, &mut config.general.auto_update, false, t, on_save_config);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            let status_line = match &update_state.phase {
                                UpdatePhase::Idle => "Ready to check for updates.".to_string(),
                                UpdatePhase::Checking => "Checking releases...".to_string(),
                                UpdatePhase::UpToDate => format!("UPHOLD v{} is up to date.", CURRENT_VERSION),
                                UpdatePhase::Available => format!("Update available: v{}", update_state.latest_version.as_deref().unwrap_or("new")),
                                UpdatePhase::Downloading => format!("Downloading update... {:.0}%", update_state.progress * 100.0),
                                UpdatePhase::ReadyToInstall => format!("Update v{} ready to install.", update_state.latest_version.as_deref().unwrap_or("new")),
                                UpdatePhase::Installing => "Applying update...".to_string(),
                                UpdatePhase::Error(err) => format!("Status: {}", err),
                            };
                            ui.label(egui::RichText::new(status_line).size(13.0).color(t.accent));
                            ui.add_space(10.0);
                            let half = ((w - 10.0) * 0.5).max(100.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if tokens::secondary_button(ui, "m3s_chk", "Check Updates", None, half, 42.0, t).clicked() {
                                    *settings_action = SettingsAction::CheckUpdates;
                                }
                                if tokens::secondary_button(ui, "m3s_wn", "What's New", None, half, 42.0, t).clicked() {
                                    *settings_action = SettingsAction::OpenReleaseNotes;
                                }
                            });
                            if matches!(update_state.phase, UpdatePhase::Available) {
                                ui.add_space(8.0);
                                if tokens::primary_button(ui, "m3s_dl", "Download Update", Some(MobIcon::Download), w, 44.0, t).clicked() {
                                    *settings_action = SettingsAction::DownloadUpdate;
                                }
                            } else if matches!(update_state.phase, UpdatePhase::ReadyToInstall) {
                                ui.add_space(8.0);
                                if tokens::primary_button(ui, "m3s_ins", "Install & Restart", None, w, 44.0, t).clicked() {
                                    *settings_action = SettingsAction::InstallUpdate;
                                }
                            }
                        });
                    });

                    ui.add_space(24.0);
                    tokens::eyebrow(ui, "Logs & crash reports", t);
                    ui.add_space(6.0);
                    toggle_row(ui, "dbglog", w, "Verbose Debug Logging", None, &mut config.advanced.debug_logging, true, t, on_save_config);
                    toggle_row(ui, "fpshud", w, "Performance & Frame-Time HUD", Some("Live FPS and frame time pill in top corner"), &mut config.advanced.show_fps_overlay, false, t, on_save_config);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            if tokens::primary_button(ui, "m3s_copylog", "Copy Logs & Crash Report", None, w, 42.0, t).clicked() {
                                *settings_action = SettingsAction::CopyDiagnosticBundle;
                            }
                            if let Some(msg) = diagnostics_status {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(msg).size(12.5).color(t.accent));
                            }
                            ui.add_space(10.0);
                            let recent = logging::read_recent_logs(24);
                            let preview = if recent.is_empty() {
                                "No log lines recorded yet in this session.".to_string()
                            } else {
                                recent.join("\n")
                            };
                            egui::Frame::none()
                                .fill(t.surface_1)
                                .rounding(12.0)
                                .inner_margin(egui::Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width((w - 24.0).max(160.0));
                                    egui::ScrollArea::vertical().id_salt("mob3_log_prev").max_height(130.0).show(ui, |ui| {
                                        ui.label(egui::RichText::new(preview).family(egui::FontFamily::Monospace).size(11.0).color(t.text_secondary));
                                    });
                                });
                            if let Some(crash) = logging::read_latest_crash(log_dir) {
                                ui.add_space(10.0);
                                ui.label(egui::RichText::new("Latest Crash Report").family(widgets::semibold()).size(13.0).color(t.danger));
                                ui.add_space(4.0);
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(60, 14, 18, 120))
                                    .rounding(12.0)
                                    .inner_margin(egui::Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width((w - 24.0).max(160.0));
                                        egui::ScrollArea::vertical().id_salt("mob3_crash_prev").max_height(110.0).show(ui, |ui| {
                                            ui.label(egui::RichText::new(crash).family(egui::FontFamily::Monospace).size(11.0).color(t.text_primary));
                                        });
                                    });
                            }
                        });
                    });
                }

                MobileSettingsPage::Privacy => {
                    page_title(ui, "Data & Privacy", t);

                    toggle_row(ui, "col_stats", w, "Record Listening Stats & History", Some("Powers UPHOLD Encore and Recently Played"), &mut config.general.collect_listening_stats, true, t, on_save_config);
                    toggle_row(ui, "sync_stats", w, "Sync Play Counts to Cloud", Some("Shares Encore stats across your signed-in devices"), &mut config.general.sync_listening_stats, false, t, on_save_config);
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.label(egui::RichText::new("Turn these off to keep UPHOLD strictly minimal, or use the app completely signed out.").size(12.5).color(t.text_muted));
                        });
                    });
                }

                MobileSettingsPage::Account => {
                    page_title(ui, "Account & Sync", t);

                    if let Some(sess) = firebase_session {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                let handle = crate::firebase::display_handle(sess, &config.general.user_name);
                                let masked_email = crate::firebase::censor_email(&sess.email);
                                ui.label(egui::RichText::new(handle).family(widgets::bold()).size(18.0).color(t.text_primary));
                                ui.add_space(2.0);
                                ui.label(egui::RichText::new(masked_email).size(13.5).color(t.text_secondary));
                                ui.add_space(18.0);
                                if tokens::primary_button(ui, "m3s_sync", "Sync Cloud Library", Some(MobIcon::Import), w, 44.0, t).clicked() {
                                    *auth_action = AuthAction::SyncCloud;
                                }
                                ui.add_space(10.0);
                                let pw_open_id = Id::new("m3s_pw_change_open");
                                let mut pw_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(pw_open_id).unwrap_or(false));
                                if tokens::secondary_button(ui, "m3s_pw_tog", if pw_open { "Cancel Password Change" } else { "Change Password" }, None, w, 42.0, t).clicked() {
                                    pw_open = !pw_open;
                                    ui.ctx().data_mut(|d| d.insert_temp(pw_open_id, pw_open));
                                }
                                if pw_open {
                                    let pw_new_id = Id::new("m3s_pw_new_val");
                                    let pw_conf_id = Id::new("m3s_pw_conf_val");
                                    let mut new_pw = ui.ctx().data_mut(|d| d.get_temp::<String>(pw_new_id).unwrap_or_default());
                                    let mut conf_pw = ui.ctx().data_mut(|d| d.get_temp::<String>(pw_conf_id).unwrap_or_default());
                                    ui.add_space(10.0);
                                    text_field(ui, w, "New Password", &mut new_pw, "At least 6 characters", true, t);
                                    ui.add_space(8.0);
                                    text_field(ui, w, "Confirm Password", &mut conf_pw, "Repeat password", true, t);
                                    ui.add_space(8.0);
                                    let valid = new_pw.len() >= 6 && new_pw == conf_pw;
                                    if valid {
                                        if tokens::primary_button(ui, "m3s_pw_save", "Save New Password", None, w, 42.0, t).clicked() {
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp(Id::new("settings_pending_new_password"), new_pw.clone());
                                                d.insert_temp(pw_open_id, false);
                                            });
                                            new_pw.clear();
                                            conf_pw.clear();
                                            *auth_action = AuthAction::ChangePassword;
                                        }
                                    } else {
                                        let _ = tokens::secondary_button(ui, "m3s_pw_save_d", "Save New Password", None, w, 42.0, t);
                                    }
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(pw_new_id, new_pw);
                                        d.insert_temp(pw_conf_id, conf_pw);
                                    });
                                }
                                ui.add_space(10.0);
                                if tokens::secondary_button(ui, "m3s_out", "Sign Out", None, w, 42.0, t).clicked() {
                                    *auth_action = AuthAction::SignOut;
                                }
                                if pending_guest_sync && guest_playlist_count > 0 {
                                    ui.add_space(18.0);
                                    ui.label(egui::RichText::new(format!("Upload {} local guest playlist(s) to your account?", guest_playlist_count)).size(13.5).color(t.text_primary));
                                    ui.add_space(10.0);
                                    let half = ((w - 10.0) * 0.5).max(100.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        if tokens::primary_button(ui, "m3s_gy", "Yes, Upload", None, half, 40.0, t).clicked() {
                                            *auth_action = AuthAction::ConfirmGuestSync;
                                        }
                                        if tokens::secondary_button(ui, "m3s_gn", "Skip", None, half, 40.0, t).clicked() {
                                            *auth_action = AuthAction::DismissGuestSync;
                                        }
                                    });
                                }
                            });
                        });
                    } else {
                        let mode_id = Id::new("auth_mode_register");
                        let tos_id = Id::new("auth_agree_tos");
                        let age_id = Id::new("auth_over_18");
                        let mut is_register = ui.ctx().data_mut(|d| d.get_temp::<bool>(mode_id).unwrap_or(false));
                        let mut agree_tos = ui.ctx().data_mut(|d| d.get_temp::<bool>(tos_id).unwrap_or(false));
                        let mut over_18 = ui.ctx().data_mut(|d| d.get_temp::<bool>(age_id).unwrap_or(false));

                        tokens::underline_tabs(ui, "mob3_auth_tabs", &[(false, "Sign In"), (true, "Register")], &mut is_register, t);
                        ui.add_space(18.0);

                        if is_register {
                            text_field(ui, w, "Username", auth_username, "audiophile_99", false, t);
                            ui.add_space(12.0);
                        }
                        text_field(ui, w, "Email", auth_email, "you@example.com", false, t);
                        ui.add_space(12.0);
                        text_field(ui, w, "Password", auth_password, "••••••", true, t);

                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                if is_register {
                                    ui.add_space(12.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.checkbox(&mut agree_tos, "I agree to the");
                                        ui.hyperlink_to(egui::RichText::new("Terms of Service").color(t.accent).underline(), "https://upld.top/terms");
                                    });
                                    ui.checkbox(&mut over_18, "I am over 18 years old");
                                    ui.add_space(14.0);
                                    if agree_tos && over_18 {
                                        if tokens::primary_button(ui, "m3s_reg", "Create Account", None, w, 46.0, t).clicked() {
                                            *auth_action = AuthAction::SignUp;
                                        }
                                    } else {
                                        let _ = tokens::secondary_button(ui, "m3s_reg_d", "Create Account", None, w, 46.0, t);
                                    }
                                } else {
                                    ui.add_space(16.0);
                                    if tokens::primary_button(ui, "m3s_si", "Sign In", None, w, 46.0, t).clicked() {
                                        *auth_action = AuthAction::SignIn;
                                    }
                                }
                            });
                        });

                        ui.ctx().data_mut(|d| {
                            d.insert_temp(mode_id, is_register);
                            d.insert_temp(tos_id, agree_tos);
                            d.insert_temp(age_id, over_18);
                        });
                    }

                    if let Some(status) = auth_status {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            ui.label(egui::RichText::new(status).size(12.5).color(t.accent));
                        });
                    }
                }
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track) + 32.0);
        });
}
