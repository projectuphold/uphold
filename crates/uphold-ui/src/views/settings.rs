use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui, Vec2};
use uphold_core::config::AppConfig;
use uphold_core::logging;
use uphold_core::models::{
    AudioQuality, AudioSourceProvider, LyricColorMode, LyricsProvider, MetadataSourceProvider,
    PlayerAppearance, ThemeMode,
};
use crate::firebase::FirebaseSession;
use crate::theme::ThemePalette;
use crate::updater::{UpdatePhase, UpdateState, CURRENT_VERSION};
use crate::widgets::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthAction {
    None,
    SignIn,
    SignUp,
    SignOut,
    SyncCloud,
    ConfirmGuestSync,
    DismissGuestSync,
    ChangePassword,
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
enum SettingsCategory {
    Appearance,
    NowPlaying,
    Lyrics,
    Playback,
    AudioAmbience,
    Sources,
    Filters,
    LanguageProfile,
    Storage,
    Performance,
    Account,
    Updates,
}

impl SettingsCategory {
    const ALL: [Self; 12] = [
        Self::Appearance,
        Self::NowPlaying,
        Self::Lyrics,
        Self::Playback,
        Self::AudioAmbience,
        Self::Sources,
        Self::Filters,
        Self::LanguageProfile,
        Self::Storage,
        Self::Performance,
        Self::Account,
        Self::Updates,
    ];

    fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::NowPlaying => 1,
            Self::Lyrics => 2,
            Self::Playback => 3,
            Self::AudioAmbience => 4,
            Self::Sources => 5,
            Self::Filters => 6,
            Self::LanguageProfile => 7,
            Self::Storage => 8,
            Self::Performance => 9,
            Self::Account => 10,
            Self::Updates => 11,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => crate::i18n::t("Theme & Colors"),
            Self::NowPlaying => crate::i18n::t("Now Playing & Canvas"),
            Self::Lyrics => crate::i18n::t("Lyrics & Translation"),
            Self::Playback => crate::i18n::t("Playback Engine"),
            Self::AudioAmbience => crate::i18n::t("Audio, EQ & Ambience"),
            Self::Sources => crate::i18n::t("Media Sources"),
            Self::Filters => crate::i18n::t("Content Filters"),
            Self::LanguageProfile => crate::i18n::t("Language & Profile"),
            Self::Storage => crate::i18n::t("Storage & Cache"),
            Self::Performance => crate::i18n::t("Performance & Eco"),
            Self::Account => crate::i18n::t("Account & Sync"),
            Self::Updates => crate::i18n::t("Updates & Logs"),
        }
    }

    fn short_label(self) -> &'static str {
        self.label()
    }

    fn subtitle(self) -> &'static str {
        let s = match self {
            Self::Appearance => "Themes, Custom Palette Studio, glass opacity, and motion.",
            Self::NowPlaying => "Stage layouts, Video Snippet, custom image/video background, and Adaptive Lyrics.",
            Self::Lyrics => "Lyrics provider priority, read-along romanization, and depth blur.",
            Self::Playback => "Streaming fidelity, speed, crossfade, gapless, and queue rules.",
            Self::AudioAmbience => "Reverb room ambience, mono downmix, and speaker routing.",
            Self::Sources => "Choose audio, covers, album, and lyrics providers with rate-limit controls.",
            Self::Filters => "Profanity masking and explicit track protection.",
            Self::LanguageProfile => "Interface language, display name, Hi-Fi endpoint, and library scan.",
            Self::Storage => "Offline audio cache, artwork footprint, and size caps.",
            Self::Performance => "Max UI frame rate, Simple Mode, Eco Mode, RAM & CPU limits.",
            Self::Account => "Cross-device cloud sync, profile credentials, and Encore privacy.",
            Self::Updates => "App updates, tray, Discord Rich Presence, Dynamic Island, and logs.",
        };
        crate::i18n::td(s)
    }

    fn icon(self) -> Icon {
        match self {
            Self::Appearance => Icon::Sparkles,
            Self::NowPlaying => Icon::Disc,
            Self::Lyrics => Icon::Lyrics,
            Self::Playback => Icon::Play,
            Self::AudioAmbience => Icon::Sliders,
            Self::Sources => Icon::Transfer,
            Self::Filters => Icon::Shield,
            Self::LanguageProfile => Icon::Globe,
            Self::Storage => Icon::Folder,
            Self::Performance => Icon::Stats,
            Self::Account => Icon::User,
            Self::Updates => Icon::Download,
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            Self::Appearance => "theme liquid glass apple graphite aurora amoled synthwave pixel monochrome custom color palette animation blur glow compact",
            Self::NowPlaying => "now playing stage custom player video snippet background image video canvas adaptive lyrics visualizer",
            Self::Lyrics => "lyrics provider lrclib betterlyrics binilyrics lyrics.ovh romanization romaji kanjis depth blur",
            Self::Playback => "audio quality lossless master flac speed crossfade gapless instant replaygain volume queue resume",
            Self::AudioAmbience => "reverb ambience echo concert cathedral mono mute eq speaker",
            Self::Sources => "source provider audio stream covers albums search itunes deezer musicbrainz youtube rate limit",
            Self::Filters => "censor explicit profanity filter block clean",
            Self::LanguageProfile => "language english japanese korean spanish french german chinese arabic display name lossless api local music scan",
            Self::Storage => "cache audio artwork storage limit gb folder",
            Self::Performance => "fps framerate frame rate simple eco mode ram memory cpu limiter hud performance",
            Self::Account => "account login sign in register sign out firebase cloud sync privacy encore stats history",
            Self::Updates => "update version release notes tray minimize discord rpc dynamic island desktop logs crash report debug",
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
    if !palette.is_liquid && !palette.is_apple {
        ui.painter().rect_filled(full, 0.0, Color32::from_black_alpha(64));
    }
    if !palette.is_apple {
        let time = ui.input(|i| i.time);
        let pulse = (time * 0.9).sin() as f32 * 0.1 + 0.9;
        widgets::radial_glow(
            ui.painter(),
            pos2(full.min.x + full.width() * 0.28, full.min.y - 30.0),
            full.width().max(620.0) * 0.52 * pulse,
            widgets::with_alpha(palette.accent, if palette.is_liquid { 26 } else { 18 }),
        );
    }

    let cat_id = egui::Id::new("settings_v2_category");
    let search_id = egui::Id::new("settings_v2_search");
    let mut active_cat = ui
        .ctx()
        .data_mut(|d| d.get_temp::<SettingsCategory>(cat_id).unwrap_or(SettingsCategory::Appearance));
    let mut query = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());

    let avail_w = ui.available_width();
    let is_compact = avail_w < 620.0;
    let q_lower = query.trim().to_lowercase();
    let searching = !q_lower.is_empty();

    if is_compact {
        egui::ScrollArea::vertical()
            .id_salt("settings_v2_compact_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let pad = if palette.is_liquid { 20.0 } else { 16.0 };
                let w = (ui.available_width() - pad * 2.0).max(240.0);
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(crate::i18n::t("Settings"))
                                    .family(widgets::bold())
                                    .size(26.0)
                                    .color(palette.text_primary),
                            );
                            ui.add_space(8.0);
                            version_badge(ui, palette);
                        });
                        ui.add_space(10.0);
                        search_input_box(ui, w, &mut query, palette);
                        ui.add_space(12.0);
                        if !searching {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                for cat in SettingsCategory::ALL {
                                    let sel = active_cat == cat;
                                    let tw = ui.fonts(|f| {
                                        f.layout_no_wrap(cat.short_label().to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary)
                                            .size()
                                            .x
                                    });
                                    let (r, resp) = ui.allocate_exact_size(vec2(tw + 26.0, 32.0), Sense::click());
                                    paint_pill_tab(ui, r, &resp, sel, cat.short_label(), palette);
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        active_cat = cat;
                                    }
                                }
                            });
                            ui.add_space(16.0);
                        }
                        render_settings_body(
                            ui,
                            w,
                            true,
                            active_cat,
                            &q_lower,
                            config,
                            palette,
                            on_save_config,
                            firebase_session,
                            auth_username,
                            auth_email,
                            auth_password,
                            auth_status,
                            auth_action,
                            pending_guest_sync,
                            guest_playlist_count,
                            on_rescan_local,
                            settings_action,
                            cache_stats,
                            cache_status,
                            update_state,
                            log_dir,
                            diagnostics_status,
                        );
                        ui.add_space(40.0);
                    });
                });
            });
    } else {
        let outer_pad = if palette.is_liquid { 20.0 } else { 18.0 };
        let rail_w = if avail_w < 840.0 { 196.0_f32 } else { 222.0_f32 };
        let col_gap = if palette.is_liquid { 22.0 } else { 18.0 };
        let avail_h = ui.available_height().max(320.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(outer_pad);

            // Left floating category rail
            let rail_rect = Rect::from_min_size(
                pos2(ui.cursor().min.x, ui.cursor().min.y + outer_pad),
                vec2(rail_w, (avail_h - outer_pad * 2.0).max(280.0)),
            );
            ui.allocate_exact_size(vec2(rail_w, avail_h), Sense::hover());

            if palette.is_liquid {
                crate::liquid_glass::paint_liquid_group(
                    ui.painter(),
                    rail_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(rail_rect, 22.0)],
                    0.0,
                    false,
                    0.0,
                );
                let rail_tint = if palette.is_light() { 150 } else { 82 };
                ui.painter().rect_filled(rail_rect, 22.0, widgets::with_alpha(palette.bg_surface, rail_tint));
            } else {
                let rail_fill = if palette.is_apple {
                    palette.bg_card
                } else {
                    widgets::mix(palette.bg_base, palette.bg_card, 0.72)
                };
                ui.painter().rect_filled(rail_rect, 18.0, rail_fill);
                ui.painter().rect_stroke(rail_rect, 18.0, Stroke::new(1.0_f32, palette.border));
            }

            let rail_inner = rail_rect.shrink2(vec2(14.0, 16.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rail_inner), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(rail_inner.width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::t("Settings"))
                                .family(widgets::bold())
                                .size(22.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            version_badge(ui, palette);
                        });
                    });
                    ui.add_space(12.0);
                    search_input_box(ui, rail_inner.width(), &mut query, palette);
                    ui.add_space(14.0);

                    let nav_h = (rail_inner.max.y - ui.cursor().min.y - 60.0).max(160.0);
                    egui::ScrollArea::vertical()
                        .id_salt("settings_v2_rail_scroll")
                        .max_height(nav_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let nav_top_y = ui.cursor().min.y;
                            let item_h = 34.0_f32;
                            let item_gap = if palette.is_liquid { 4.0 } else { 3.0 };
                            let target_y = nav_top_y + active_cat.index() as f32 * (item_h + item_gap);
                            let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                            let pill_y_id = egui::Id::new("settings_v2_rail_pill_y");
                            let cur_y = ui.ctx().data_mut(|d| d.get_temp::<f32>(pill_y_id).unwrap_or(target_y));
                            let anim_y = cur_y + (target_y - cur_y) * (1.0 - (-16.0 * dt).exp());
                            ui.ctx().data_mut(|d| d.insert_temp(pill_y_id, anim_y));
                            let vel_y = (target_y - anim_y).abs();
                            if vel_y > 0.3 {
                                ui.ctx().request_repaint();
                            }
                            let stretch_y = (vel_y / (item_h * 1.4)).clamp(0.0, 1.0);

                            if !searching {
                                let ind_rect = Rect::from_center_size(
                                    pos2(rail_inner.min.x + rail_inner.width() * 0.5, anim_y + item_h * 0.5),
                                    vec2(rail_inner.width(), item_h + stretch_y * 4.0),
                                );
                                if palette.is_liquid {
                                    crate::liquid_glass::paint_liquid_group(
                                        ui.painter(),
                                        ind_rect,
                                        &[crate::liquid_glass::GlassPrim::rounded(ind_rect, 14.0)],
                                        0.0,
                                        false,
                                        stretch_y * 0.45,
                                    );
                                } else {
                                    ui.painter().rect_filled(ind_rect, 10.0, widgets::with_alpha(palette.accent, 42));
                                }
                            }

                            for cat in SettingsCategory::ALL {
                                let is_sel = !searching && active_cat == cat;
                                let (r, resp) = ui.allocate_exact_size(vec2(rail_inner.width(), item_h), Sense::click());
                                let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered() && !is_sel, 0.14);
                                if hov_t > 0.01 {
                                    ui.painter().rect_filled(
                                        r,
                                        if palette.is_liquid { 12.0 } else { 10.0 },
                                        Color32::from_white_alpha((16.0 * hov_t) as u8),
                                    );
                                }
                                let icon_col = if is_sel {
                                    palette.accent
                                } else if resp.hovered() {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                };
                                let text_col = if is_sel || resp.hovered() {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                };
                                widgets::paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(pos2(r.min.x + 20.0, r.center().y), vec2(14.0, 14.0)),
                                    cat.icon(),
                                    icon_col,
                                );
                                widgets::text_fit(
                                    ui.painter(),
                                    pos2(r.min.x + 38.0, r.center().y - 7.5),
                                    (r.width() - 44.0).max(60.0),
                                    cat.label(),
                                    FontId::new(12.5, if is_sel { widgets::semibold() } else { egui::FontFamily::Proportional }),
                                    text_col,
                                );
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    active_cat = cat;
                                    query.clear();
                                }
                                ui.add_space(item_gap);
                            }
                        });

                    // Bottom account mini status pill inside the left rail
                    let rem_h = (rail_inner.max.y - ui.cursor().min.y - 54.0).max(0.0);
                    if rem_h > 8.0 {
                        ui.add_space(rem_h);
                    }
                    let (foot_r, foot_resp) = ui.allocate_exact_size(vec2(rail_inner.width(), 48.0), Sense::click());
                    ui.painter().rect_filled(
                        foot_r,
                        14.0,
                        if foot_resp.hovered() {
                            Color32::from_white_alpha(18)
                        } else {
                            Color32::from_white_alpha(9)
                        },
                    );
                    let (acc_title, initial) = if let Some(s) = firebase_session {
                        let handle = crate::firebase::display_handle(s, &config.general.user_name);
                        let ch = handle
                            .trim_start_matches('@')
                            .chars()
                            .next()
                            .unwrap_or('U')
                            .to_ascii_uppercase()
                            .to_string();
                        (handle, ch)
                    } else {
                        let ch = config
                            .general
                            .user_name
                            .chars()
                            .next()
                            .unwrap_or('G')
                            .to_ascii_uppercase()
                            .to_string();
                        (config.general.user_name.clone(), ch)
                    };
                    let av_c = pos2(foot_r.min.x + 22.0, foot_r.center().y);
                    ui.painter().circle_filled(av_c, 13.0, widgets::with_alpha(palette.accent, 52));
                    ui.painter().text(av_c, Align2::CENTER_CENTER, initial, FontId::new(12.0, widgets::bold()), Color32::WHITE);
                    let acc_sub = if firebase_session.is_some() {
                        crate::i18n::t("Cloud Sync active").to_string()
                    } else {
                        crate::i18n::t("Local guest mode").to_string()
                    };
                    widgets::text_fit(
                        ui.painter(),
                        pos2(foot_r.min.x + 42.0, foot_r.min.y + 8.0),
                        (foot_r.width() - 50.0).max(40.0),
                        &acc_title,
                        FontId::new(12.0, widgets::semibold()),
                        palette.text_primary,
                    );
                    widgets::text_fit(
                        ui.painter(),
                        pos2(foot_r.min.x + 42.0, foot_r.min.y + 25.0),
                        (foot_r.width() - 50.0).max(40.0),
                        &acc_sub,
                        FontId::proportional(10.5),
                        palette.text_dim,
                    );
                    if foot_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        active_cat = SettingsCategory::Account;
                        query.clear();
                    }
                });
            });

            ui.add_space(col_gap);

            // Right scrollable content stage
            let stage_w = (avail_w - outer_pad * 2.0 - rail_w - col_gap).max(320.0);
            let content_w = stage_w.min(760.0);
            let left_center_pad = ((stage_w - content_w) * 0.35).max(0.0);

            ui.vertical(|ui| {
                ui.set_width(stage_w + outer_pad);
                ui.set_min_height(avail_h);
                egui::ScrollArea::vertical()
                    .id_salt("settings_v2_content_scroll")
                    .max_height(avail_h)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.add_space(outer_pad + 4.0);
                        ui.horizontal(|ui| {
                            ui.add_space(left_center_pad);
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                render_settings_body(
                                    ui,
                                    content_w,
                                    false,
                                    active_cat,
                                    &q_lower,
                                    config,
                                    palette,
                                    on_save_config,
                                    firebase_session,
                                    auth_username,
                                    auth_email,
                                    auth_password,
                                    auth_status,
                                    auth_action,
                                    pending_guest_sync,
                                    guest_playlist_count,
                                    on_rescan_local,
                                    settings_action,
                                    cache_stats,
                                    cache_status,
                                    update_state,
                                    log_dir,
                                    diagnostics_status,
                                );
                                ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
                            });
                        });
                    });
            });
        });
    }

    ui.ctx().data_mut(|d| {
        d.insert_temp(cat_id, active_cat);
        d.insert_temp(search_id, query);
    });
}

#[allow(clippy::too_many_arguments)]
fn render_settings_body(
    ui: &mut Ui,
    w: f32,
    _is_compact: bool,
    active_cat: SettingsCategory,
    q_lower: &str,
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
    let searching = !q_lower.is_empty();
    let show_cat = |cat: SettingsCategory| -> bool {
        if searching {
            cat.label().to_lowercase().contains(q_lower)
                || cat.subtitle().to_lowercase().contains(q_lower)
                || cat.keywords().contains(q_lower)
        } else {
            active_cat == cat
        }
    };

    if searching {
        ui.label(
            egui::RichText::new(format!("Search results for \"{}\"", q_lower))
                .family(widgets::bold())
                .size(20.0)
                .color(palette.text_primary),
        );
        ui.add_space(14.0);
    } else {
        ui.horizontal(|ui| {
            let (ic_r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            if palette.is_liquid {
                crate::liquid_glass::paint_liquid_group(
                    ui.painter(),
                    ic_r,
                    &[crate::liquid_glass::GlassPrim::rounded(ic_r, 11.0)],
                    0.0,
                    false,
                    0.0,
                );
            } else {
                ui.painter().rect_filled(ic_r, 10.0, widgets::with_alpha(palette.accent, 28));
            }
            widgets::paint_icon(ui.painter(), Rect::from_center_size(ic_r.center(), vec2(17.0, 17.0)), active_cat.icon(), palette.accent);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(active_cat.label())
                        .family(widgets::bold())
                        .size(22.0)
                        .color(palette.text_primary),
                );
                ui.label(
                    egui::RichText::new(active_cat.subtitle())
                        .size(12.5)
                        .color(palette.text_secondary),
                );
            });
        });
        ui.add_space(if palette.is_liquid { 22.0 } else { 18.0 });
    }

    let card_gap = if palette.is_liquid { 20.0 } else { 16.0 };
    let mut rendered_any = false;

    // 1. APPEARANCE
    if show_cat(SettingsCategory::Appearance) {
        rendered_any = true;
        settings_card(ui, w, "card_themes", palette, |ui, iw| {
            card_heading(ui, "Theme Gallery", "Switch the entire visual surface language instantaneously.", palette);

            let themes = [
                ThemeMode::Apple,
                ThemeMode::Graphite,
                ThemeMode::Liquid,
                ThemeMode::Aurora,
                ThemeMode::Amoled,
                ThemeMode::Synthwave,
                ThemeMode::Pixel,
                ThemeMode::Monochrome,
                ThemeMode::Daylight,
                ThemeMode::Ivory,
                ThemeMode::Blossom,
                ThemeMode::Custom,
            ];

            let cols = if iw < 420.0 { 2 } else { 3 };
            let gap = if palette.is_liquid { 12.0 } else { 10.0 };
            let tile_w = ((iw - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(110.0);
            let tile_h = 84.0_f32;

            for chunk in themes.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (ci, &t) in chunk.iter().enumerate() {
                        if ci > 0 {
                            ui.add_space(gap);
                        }
                        let is_sel = config.appearance.theme == t;
                        let (r, resp) = ui.allocate_exact_size(vec2(tile_w, tile_h), Sense::click());
                        let draw_r = if palette.is_liquid {
                            let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("sw_sq"), resp.is_pointer_button_down_on(), resp.hovered());
                            crate::liquid_glass::squash_rect(r, sq)
                        } else {
                            let fb = widgets::button_feedback(ui, &resp, r.center(), 24.0, palette.accent);
                            Rect::from_center_size(r.center(), r.size() * fb)
                        };
                        let preview = ThemePalette::from_config(&uphold_core::config::AppearanceConfig {
                            theme: t,
                            custom_primary: config.appearance.custom_primary.clone(),
                            custom_secondary: config.appearance.custom_secondary.clone(),
                            custom_background: config.appearance.custom_background.clone(),
                            custom_text: config.appearance.custom_text.clone(),
                            ..config.appearance.clone()
                        });
                        paint_theme_swatch(ui, draw_r, t, &preview, is_sel, resp.hovered(), palette);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            config.appearance.theme = t;
                            *on_save_config = true;
                        }
                    }
                });
                ui.add_space(gap);
            }

            ui.add_space(4.0);
            let mut liq_on = config.appearance.liquid_glass_override.unwrap_or_else(|| ThemePalette::for_mode(config.appearance.theme).is_liquid);
            let mut liq_changed = false;
            toggle_row_rich(
                ui,
                "theme_liquid_glass_override",
                &mut liq_on,
                "Liquid Glass Effect",
                "Toggle optical glass refraction and frosted surfaces on any theme.",
                palette,
                &mut liq_changed,
            );
            if liq_changed {
                config.appearance.liquid_glass_override = Some(liq_on);
                *on_save_config = true;
            }
            ui.add_space(6.0);

            if config.appearance.theme == ThemeMode::Custom {
                ui.add_space(8.0);
                sub_panel(ui, iw, palette, |ui, sw| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::t("Custom Palette Studio")).family(widgets::semibold()).size(13.5).color(palette.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::feature_widgets::glass_action_btn(
                                ui,
                                ui.id().with("btn_reset_custom_theme"),
                                crate::i18n::t("Reset Defaults"),
                                vec2(116.0, 28.0),
                                false,
                                true,
                                palette,
                            )
                            .clicked()
                            {
                                config.appearance.custom_primary = "#8B5CF6".to_string();
                                config.appearance.custom_secondary = "#181822".to_string();
                                config.appearance.custom_background = "#0A0A0E".to_string();
                                config.appearance.custom_text = "#F4F4F6".to_string();
                                config.appearance.custom_surface = "#14141D".to_string();
                                config.appearance.custom_accent_2 = "#38BDF8".to_string();
                                *on_save_config = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let base_themes = [
                        (ThemeMode::Liquid, "Liquid"),
                        (ThemeMode::Apple, "Apple"),
                        (ThemeMode::Amoled, "AMOLED"),
                        (ThemeMode::Graphite, "Graphite"),
                        (ThemeMode::Aurora, "Aurora"),
                        (ThemeMode::Synthwave, "Synthwave"),
                        (ThemeMode::Daylight, "Daylight"),
                        (ThemeMode::Ivory, "Ivory"),
                        (ThemeMode::Blossom, "Blossom"),
                    ];
                    let base_id = ui.id().with("custom_theme_base_mode");
                    let mut base_mode = ui.ctx().data_mut(|d| d.get_temp::<ThemeMode>(base_id).unwrap_or(ThemeMode::Graphite));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::t("Base Theme")).size(11.5).color(palette.text_dim));
                        if widgets::animated_dropdown(ui, "custom_theme_base_dd", &mut base_mode, &base_themes, 150.0, palette) {
                            ui.ctx().data_mut(|d| d.insert_temp(base_id, base_mode));
                            let bp = ThemePalette::for_mode(base_mode);
                            let hex = |c: Color32| format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                            config.appearance.custom_primary = hex(bp.accent);
                            config.appearance.custom_accent_2 = hex(bp.accent);
                            config.appearance.custom_secondary = hex(bp.bg_card);
                            config.appearance.custom_surface = hex(bp.bg_surface);
                            config.appearance.custom_background = hex(bp.bg_base);
                            config.appearance.custom_text = hex(bp.text_primary);
                            config.appearance.custom_rounding = bp.corner_radius;
                            config.appearance.custom_bg_style = if bp.is_liquid {
                                uphold_core::models::CustomBgStyle::Liquid
                            } else {
                                uphold_core::models::CustomBgStyle::Solid
                            };
                            *on_save_config = true;
                        }
                    });
                    ui.add_space(10.0);
                    if sw >= 420.0 {
                        let half = ((sw - 10.0) * 0.5).floor();
                        ui.horizontal(|ui| {
                            crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Primary Accent"), &mut config.appearance.custom_primary, Color32::from_rgb(139, 92, 246), palette, on_save_config);
                            ui.add_space(10.0);
                            crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Surface & Cards"), &mut config.appearance.custom_secondary, Color32::from_rgb(24, 24, 34), palette, on_save_config);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Canvas Background"), &mut config.appearance.custom_background, Color32::from_rgb(10, 10, 14), palette, on_save_config);
                            ui.add_space(10.0);
                            crate::feature_widgets::color_token_card(ui, half, crate::i18n::t("Primary Text"), &mut config.appearance.custom_text, Color32::from_rgb(244, 244, 246), palette, on_save_config);
                        });
                        ui.add_space(6.0);
                    } else {
                        custom_color_row(ui, crate::i18n::t("Primary Accent"), &mut config.appearance.custom_primary, Color32::from_rgb(139, 92, 246), palette, on_save_config);
                        custom_color_row(ui, crate::i18n::t("Surface & Cards"), &mut config.appearance.custom_secondary, Color32::from_rgb(24, 24, 34), palette, on_save_config);
                        custom_color_row(ui, crate::i18n::t("Canvas Background"), &mut config.appearance.custom_background, Color32::from_rgb(10, 10, 14), palette, on_save_config);
                        custom_color_row(ui, crate::i18n::t("Primary Text"), &mut config.appearance.custom_text, Color32::from_rgb(244, 244, 246), palette, on_save_config);
                    }
                    crate::feature_widgets::render_extra_custom_theme_controls(ui, config, palette, on_save_config);
                    ui.add_space(6.0);
                    crate::views::fullscreen::render_custom_theme_presets(
                        ui,
                        &mut config.appearance.custom_primary,
                        &mut config.appearance.custom_secondary,
                        &mut config.appearance.custom_background,
                        &mut config.appearance.custom_text,
                        &mut config.appearance.saved_custom_themes,
                        palette,
                        sw,
                        on_save_config,
                    );
                });
            }
        });
        ui.add_space(card_gap);

        settings_card(ui, w, "card_theme_motion", palette, |ui, iw| {
            card_heading(ui, "Surface & Motion Polish", "Fine-tune glow atmosphere, animations, and card density.", palette);
            toggle_row_perf(ui, "disable_glow_toggle", &mut config.appearance.disable_ambient_glow, crate::i18n::t("Disable Ambient Glow"), "Turns off radial backdrop glow wash across views.", "Saves GPU", Color32::from_rgb(52, 211, 153), palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "wavy_prog_toggle",
                &mut config.appearance.wavy_progress_bar,
                "Wavy Progress Bar",
                "Animate the player progress bar with a gentle wave during playback.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_perf(ui, "anim_toggle", &mut config.appearance.animations_enabled, crate::i18n::t("Smooth UI Animations"), "Spring hover physics, sliding dropdowns, and ripple feedback.", "Med GPU", Color32::from_rgb(251, 191, 36), palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "wavy_prog_toggle",
                &mut config.appearance.wavy_progress_bar,
                "Wavy Progress Bar",
                "Animate the player progress bar with a gentle wave during playback.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_perf(ui, "blur_toggle", &mut config.appearance.blur_enabled, crate::i18n::t("Ambient Cover Tint"), "Softly blooms album artwork hues behind the player and cards.", "Med GPU", Color32::from_rgb(251, 191, 36), palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "compact_toggle", &mut config.appearance.compact_mode, crate::i18n::t("Compact Density"), "Tightens track row heights to display more songs per screen.", palette, on_save_config);
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::NowPlaying) {
        rendered_any = true;
        settings_card(ui, w, "card_now_playing", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Now Playing Stage"), crate::i18n::t("Choose the fullscreen & lyrics player layout."), palette);
            let cols = if iw < 420.0 { 1 } else { 2 };
            let gap = if palette.is_liquid { 12.0 } else { 10.0 };
            let tile_w = ((iw - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(150.0);

            for chunk in PlayerAppearance::ALL.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (ci, &pa) in chunk.iter().enumerate() {
                        if ci > 0 {
                            ui.add_space(gap);
                        }
                        let is_sel = config.appearance.player_appearance == pa;
                        let (r, resp) = ui.allocate_exact_size(vec2(tile_w, 60.0), Sense::click());
                        let dr = if palette.is_liquid {
                            let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("pa_sq"), resp.is_pointer_button_down_on(), resp.hovered());
                            let rr = crate::liquid_glass::squash_rect(r, sq);
                            if is_sel || resp.hovered() {
                                crate::liquid_glass::paint_liquid_group(
                                    ui.painter(),
                                    rr,
                                    &[crate::liquid_glass::GlassPrim::rounded(rr, 15.0)],
                                    0.0,
                                    is_sel,
                                    sq.max(0.0),
                                );
                            } else {
                                let tile_a = if palette.is_light() { 150 } else { 72 };
                                ui.painter().rect_filled(rr, 15.0, widgets::with_alpha(palette.bg_card, tile_a));
                                ui.painter().rect_stroke(rr, 15.0, Stroke::new(1.0_f32, palette.fg_alpha(32)));
                            }
                            if is_sel {
                                ui.painter().rect_filled(rr, 15.0, widgets::with_alpha(palette.accent, 34));
                                ui.painter().rect_stroke(rr, 15.0, Stroke::new(1.5_f32, palette.accent));
                            }
                            rr
                        } else {
                            let fb = widgets::button_feedback(ui, &resp, r.center(), 20.0, palette.accent);
                            let rr = Rect::from_center_size(r.center(), r.size() * fb);
                            ui.painter().rect_filled(
                                rr,
                                12.0,
                                if is_sel {
                                    widgets::with_alpha(palette.accent, 28)
                                } else if resp.hovered() {
                                    Color32::from_white_alpha(14)
                                } else {
                                    Color32::from_white_alpha(7)
                                },
                            );
                            ui.painter().rect_stroke(
                                rr,
                                12.0,
                                Stroke::new(if is_sel { 1.5_f32 } else { 1.0_f32 }, if is_sel { palette.accent } else { palette.border }),
                            );
                            rr
                        };

                        let dot_c = pos2(dr.min.x + 18.0, dr.center().y);
                        ui.painter().circle_stroke(dot_c, 7.0, Stroke::new(1.5_f32, if is_sel { palette.accent } else { palette.text_dim }));
                        if is_sel {
                            ui.painter().circle_filled(dot_c, 4.0, palette.accent);
                        }
                        widgets::text_fit(
                            ui.painter(),
                            pos2(dr.min.x + 34.0, dr.min.y + 11.0),
                            (dr.width() - 44.0).max(60.0),
                            pa.label(),
                            FontId::new(13.0, widgets::semibold()),
                            if is_sel { palette.text_primary } else { palette.text_secondary },
                        );
                        widgets::text_fit(
                            ui.painter(),
                            pos2(dr.min.x + 34.0, dr.min.y + 30.0),
                            (dr.width() - 44.0).max(60.0),
                            pa.subtitle(),
                            FontId::proportional(11.0),
                            palette.text_dim,
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            config.appearance.player_appearance = pa;
                            *on_save_config = true;
                        }
                    }
                });
                ui.add_space(gap);
            }

            if config.appearance.player_appearance == PlayerAppearance::Custom {
                ui.add_space(8.0);
                sub_panel(ui, iw, palette, |ui, sw| {
                    crate::views::fullscreen::render_custom_player_editor(
                        ui,
                        &mut config.appearance.custom_player,
                        &mut config.appearance.saved_custom_players,
                        palette,
                        sw,
                        false,
                        on_save_config,
                    );
                });
            }
            ui.add_space(12.0);
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "wavy_prog_toggle",
                &mut config.appearance.wavy_progress_bar,
                "Wavy Progress Bar",
                "Animate the player progress bar with a gentle wave during playback.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_perf(
                ui,
                "video_snippet_toggle",
                &mut config.appearance.video_snippet,
                crate::i18n::t("Video Snippet"),
                crate::i18n::t("Loop a softly blurred motion snippet behind lyrics"),
                "High GPU",
                Color32::from_rgb(248, 113, 113),
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            ui.horizontal(|ui| {
                ui.set_width(iw);
                ui.vertical(|ui| {
                    ui.set_max_width((iw - 190.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::t("Custom Fullscreen Background")).family(widgets::semibold()).size(13.0).color(palette.text_primary));
                        perf_badge(ui, "Med GPU", Color32::from_rgb(251, 191, 36));
                    });
                    let cur_bg = if config.appearance.custom_fullscreen_bg_path.trim().is_empty() {
                        crate::i18n::t("None (uses theme/snippet backdrop)").to_string()
                    } else {
                        std::path::Path::new(&config.appearance.custom_fullscreen_bg_path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&config.appearance.custom_fullscreen_bg_path)
                            .to_string()
                    };
                    ui.label(egui::RichText::new(format!("{} ({})", cur_bg, crate::i18n::t("Images & videos accepted"))).size(11.5).color(palette.text_dim));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !config.appearance.custom_fullscreen_bg_path.trim().is_empty()
                        && action_pill(ui, "custom_fs_bg_clear", crate::i18n::t("Clear"), 74.0, false, true, palette)
                    {
                        config.appearance.custom_fullscreen_bg_path.clear();
                        *on_save_config = true;
                    }
                    #[cfg(not(target_os = "android"))]
                    if action_pill(ui, "custom_fs_bg_pick", crate::i18n::t("Choose File"), 108.0, true, true, palette) {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Images & Videos", &["png", "jpg", "jpeg", "webp", "bmp", "mp4", "mov", "webm", "mkv", "gif"])
                            .pick_file()
                        {
                            config.appearance.custom_fullscreen_bg_path = p.to_string_lossy().to_string();
                            *on_save_config = true;
                        }
                    }
                });
            });
            ui.add_space(4.0);
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "wavy_prog_toggle",
                &mut config.appearance.wavy_progress_bar,
                "Wavy Progress Bar",
                "Animate the player progress bar with a gentle wave during playback.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_perf(
                ui,
                "vis_toggle",
                &mut config.appearance.show_visualizer,
                crate::i18n::t("Live Audio Waveform"),
                "Real-time spectrum bars synced to active audio playback.",
                "Low",
                Color32::from_rgb(52, 211, 153),
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            let lyric_opts: [(LyricColorMode, &str); 3] = [
                (LyricColorMode::ALL[0], LyricColorMode::ALL[0].label()),
                (LyricColorMode::ALL[1], LyricColorMode::ALL[1].label()),
                (LyricColorMode::ALL[2], LyricColorMode::ALL[2].label()),
            ];
            dropdown_row(
                ui,
                iw,
                crate::i18n::t("Adaptive Lyrics Appearance"),
                "Tint active lyric lines dynamically from album artwork or keep pure contrast.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_lyrics_dd",
                        &mut config.appearance.lyric_color_mode,
                        &lyric_opts,
                        156.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::Lyrics) {
        rendered_any = true;
        settings_card(ui, w, "card_lyrics_provider", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Lyrics & Translation"), crate::i18n::t("Choose preferred source for synced & word-timed lyrics"), palette);
            let prov_opts: Vec<(LyricsProvider, &str)> = LyricsProvider::ALL
                .iter()
                .map(|&p| (p, crate::i18n::t(p.label())))
                .collect();
            dropdown_row(
                ui,
                iw,
                crate::i18n::t("Lyrics Provider"),
                crate::i18n::t("Choose preferred source for synced & word-timed lyrics"),
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_lyrics_provider_dd",
                        &mut config.playback.lyrics_provider,
                        &prov_opts,
                        190.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "romanize_lyrics_toggle", &mut config.playback.romanize_lyrics, crate::i18n::t("Read-Along Lyrics Romanization"), "Show Latin-alphabet pronunciation beneath Japanese, Korean, Cyrillic, Greek, and Arabic lyrics.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "wavy_prog_toggle",
                &mut config.appearance.wavy_progress_bar,
                "Wavy Progress Bar",
                "Animate the player progress bar with a gentle wave during playback.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_perf(
                ui,
                "lyr_blur_toggle",
                &mut config.appearance.lyric_distance_blur,
                crate::i18n::t("Lyrics Depth Blur"),
                "Softens distant lines in fullscreen lyrics for sharper focus.",
                "High GPU",
                Color32::from_rgb(248, 113, 113),
                palette,
                on_save_config,
            );
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::Sources) {
        rendered_any = true;
        settings_card(ui, w, "card_media_sources", palette, |ui, iw| {
            card_heading(
                ui,
                crate::i18n::t("Media Sources & Providers"),
                crate::i18n::t("Choose where audio streams, covers, albums, and lyrics are fetched from."),
                palette,
            );
            let warn_r = ui.allocate_exact_size(vec2(iw, 48.0), Sense::hover()).0;
            ui.painter().rect_filled(warn_r, 12.0, Color32::from_rgba_unmultiplied(245, 158, 11, 26));
            ui.painter().rect_stroke(warn_r, 12.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 158, 11, 115)));
            ui.painter().with_clip_rect(warn_r.shrink(10.0)).text(
                pos2(warn_r.min.x + 12.0, warn_r.center().y),
                Align2::LEFT_CENTER,
                crate::i18n::t("Rate-limit notice: Locking a single provider increases rate-limit risk, which can cause covers, albums, or lyrics to fail loading."),
                FontId::proportional(11.5),
                Color32::from_rgb(253, 224, 140),
            );
            ui.add_space(10.0);

            let audio_opts: Vec<(AudioSourceProvider, &str)> = AudioSourceProvider::ALL
                .iter()
                .map(|&p| (p, crate::i18n::t(p.label())))
                .collect();
            dropdown_row(
                ui,
                iw,
                crate::i18n::t("Audio Stream Source"),
                crate::i18n::t("Select where playback audio streams are resolved."),
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_audio_source_dd",
                        &mut config.playback.audio_source_provider,
                        &audio_opts,
                        196.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);

            let meta_opts: Vec<(MetadataSourceProvider, &str)> = MetadataSourceProvider::ALL
                .iter()
                .map(|&p| (p, crate::i18n::t(p.label())))
                .collect();
            dropdown_row(
                ui,
                iw,
                crate::i18n::t("Covers, Albums & Search Source"),
                crate::i18n::t("Select preferred artwork, album tracklist, and artist catalog provider."),
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_meta_source_dd",
                        &mut config.playback.metadata_source_provider,
                        &meta_opts,
                        196.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);

            let lyr_opts: Vec<(LyricsProvider, &str)> = LyricsProvider::ALL
                .iter()
                .map(|&p| (p, crate::i18n::t(p.label())))
                .collect();
            dropdown_row(
                ui,
                iw,
                crate::i18n::t("Lyrics Source"),
                crate::i18n::t("Select primary lyrics service (Auto uses lrc.red first and falls back to LRCLIB)."),
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_src_lyrics_dd",
                        &mut config.playback.lyrics_provider,
                        &lyr_opts,
                        196.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_width(iw);
                ui.vertical(|ui| {
                    ui.set_max_width((iw - 140.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("lrc.red (Primary)")
                                .family(widgets::semibold())
                                .size(12.5)
                                .color(palette.text_primary),
                        );
                        ui.hyperlink_to(
                            egui::RichText::new("lrc.red").size(11.5).color(palette.accent),
                            "https://lrc.red",
                        );
                    });
                    ui.label(
                        egui::RichText::new("Word-synced TTML lyrics with broad syllable coverage.")
                            .size(11.0)
                            .color(palette.text_secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_lrcred = config.playback.lyrics_provider == LyricsProvider::LrcRed
                        || config.playback.lyrics_provider == LyricsProvider::Auto;
                    if action_pill(
                        ui,
                        "btn_src_lrcred",
                        if config.playback.lyrics_provider == LyricsProvider::LrcRed { "Selected" } else { "Use lrc.red" },
                        110.0,
                        is_lrcred,
                        true,
                        palette,
                    ) {
                        config.playback.lyrics_provider = LyricsProvider::LrcRed;
                        *on_save_config = true;
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_width(iw);
                ui.vertical(|ui| {
                    ui.set_max_width((iw - 140.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("LRCLIB (Fallback)")
                                .family(widgets::semibold())
                                .size(12.5)
                                .color(palette.text_primary),
                        );
                        ui.hyperlink_to(
                            egui::RichText::new("lrclib.net").size(11.5).color(palette.accent),
                            "https://lrclib.net",
                        );
                    });
                    ui.label(
                        egui::RichText::new("Open synced LRC database used as fallback when lrc.red has no match.")
                            .size(11.0)
                            .color(palette.text_secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_lrclib = config.playback.lyrics_provider == LyricsProvider::Lrclib;
                    if action_pill(
                        ui,
                        "btn_src_lrclib",
                        if is_lrclib { "Selected" } else { "Use LRCLIB" },
                        110.0,
                        is_lrclib,
                        true,
                        palette,
                    ) {
                        config.playback.lyrics_provider = LyricsProvider::Lrclib;
                        *on_save_config = true;
                    }
                });
            });
            row_divider(ui, iw, palette);

            let cookies_path = config
                .storage
                .cache_dir
                .parent()
                .unwrap_or(&config.storage.cache_dir)
                .join("cookies.txt");
            let cookies_active = cookies_path.exists()
                && std::fs::metadata(&cookies_path).map(|m| m.len() > 20).unwrap_or(false);
            ui.horizontal(|ui| {
                ui.set_width(iw);
                ui.vertical(|ui| {
                    ui.set_max_width((iw - 290.0).max(120.0));
                    ui.label(
                        egui::RichText::new("YouTube Sign-In & Cookies")
                            .family(widgets::semibold())
                            .size(13.0)
                            .color(palette.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(if cookies_active {
                            "Signed in (cookies.txt active for yt-dlp)"
                        } else {
                            "Optional — bypasses YouTube bot checks when signed in (falls back to SoundCloud/JioSaavn/Audius otherwise)"
                        })
                        .size(11.5)
                        .color(if cookies_active { palette.accent } else { palette.text_secondary }),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    #[cfg(not(target_os = "android"))]
                    {
                        if cookies_active {
                            if widgets::pill_button(
                                ui,
                                ui.id().with("yt_cookies_clear_btn"),
                                "Clear",
                                vec2(66.0, 30.0),
                                15.0,
                                Color32::from_white_alpha(18),
                                palette.text_primary,
                                palette.accent,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                let _ = std::fs::remove_file(&cookies_path);
                            }
                            ui.add_space(6.0);
                        }
                        if widgets::pill_button(
                            ui,
                            ui.id().with("yt_cookies_import_btn"),
                            "cookies.txt",
                            vec2(92.0, 30.0),
                            15.0,
                            Color32::from_white_alpha(18),
                            palette.text_primary,
                            palette.accent,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            if let Some(chosen) = rfd::FileDialog::new()
                                .add_filter("Cookies", &["txt"])
                                .pick_file()
                            {
                                if let Some(parent) = cookies_path.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                let _ = std::fs::copy(&chosen, &cookies_path);
                            }
                        }
                        ui.add_space(6.0);
                        if widgets::pill_button(
                            ui,
                            ui.id().with("yt_signin_btn"),
                            "Sign in to YouTube",
                            vec2(138.0, 30.0),
                            15.0,
                            palette.accent,
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                        {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(egui::Id::new("uphold_yt_signin_launched"), true);
                            });
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = std::process::Command::new(exe)
                                    .arg("--yt-signin")
                                    .arg(&cookies_path)
                                    .spawn();
                            }
                        }
                    }
                });
            });
            if !cookies_active
                && ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("uphold_yt_signin_launched")).unwrap_or(false))
            {
                ui.add_space(6.0);
                ui.allocate_ui(vec2(iw, 0.0), |ui| {
                    ui.set_max_width(iw);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Note: Google may block embedded WebView sign-in ('This browser or app may not be secure'). Public tracks still play via yt-dlp and built-in fallbacks; if YouTube requires verification, use the cookies.txt button to import cookies from your browser.",
                            )
                            .size(11.0)
                            .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                });
            }
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::Performance) {
        rendered_any = true;
        settings_card(ui, w, "card_perf_visuals", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Performance & Eco"), "Tune frame pacing, Simple Mode, and hardware limits.", palette);

            const FPS_OPTIONS: &[(u32, &str)] = &[
                (15, "15 FPS"),
                (24, "24 FPS"),
                (30, "30 FPS"),
                (45, "45 FPS"),
                (60, "60 FPS"),
                (90, "90 FPS"),
                (120, "120 FPS"),
                (144, "144 FPS"),
                (165, "165 FPS"),
                (240, "240 FPS"),
                (0, "Unlimited"),
            ];
            dropdown_row(
                ui,
                iw,
                "Max UI Frame Rate",
                "Target refresh ceiling for animations and scrolling (Eco Mode overrides to 20 FPS).",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_fps_dd",
                        &mut config.appearance.target_fps,
                        FPS_OPTIONS,
                        136.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            const ISLAND_FPS_OPTIONS: &[(u32, &str)] = &[
                (5, "5 FPS"),
                (10, "10 FPS"),
                (15, "15 FPS"),
                (20, "20 FPS"),
                (30, "30 FPS"),
                (45, "45 FPS"),
                (60, "60 FPS"),
                (90, "90 FPS"),
                (120, "120 FPS"),
            ];
            dropdown_row(
                ui,
                iw,
                "Dynamic Island Frame Rate",
                "Sets the refresh rate ceiling for the floating Dynamic Island widget.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_island_fps_dd",
                        &mut config.appearance.island_fps,
                        ISLAND_FPS_OPTIONS,
                        136.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "settings_v2_vsync_toggle",
                &mut config.appearance.vsync,
                crate::i18n::t("VSync (Display Sync)"),
                crate::i18n::t("Locks presentation to your monitor's vertical refresh to eliminate tearing and stabilize frame pacing."),
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);

            const RAM_OPTIONS: &[(u32, &str)] = &[
                (0, "Auto (Unlim)"),
                (32, "32 MB"),
                (48, "48 MB"),
                (64, "64 MB"),
                (96, "96 MB"),
                (128, "128 MB"),
                (256, "256 MB"),
                (512, "512 MB"),
                (1024, "1 GB"),
                (2048, "2 GB"),
            ];
            dropdown_row(
                ui,
                iw,
                "RAM Memory Limiter",
                "Caps cover texture cache, SQLite page cache, and artwork decode footprint.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_ram_dd",
                        &mut config.appearance.ram_limit_mb,
                        RAM_OPTIONS,
                        136.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);

            const CPU_OPTIONS: &[(u32, &str)] = &[
                (25, "25% (Saver)"),
                (50, "50% (Balanced)"),
                (75, "75% (High)"),
                (100, "100% (Max)"),
            ];
            dropdown_row(
                ui,
                iw,
                "CPU Usage Limiter",
                "Throttles background artwork workers and duty-cycles only when process CPU% exceeds this ceiling.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_cpu_dd",
                        &mut config.appearance.cpu_limit_pct,
                        CPU_OPTIONS,
                        136.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            const GPU_OPTIONS: &[(u32, &str)] = &[
                (10, "10% (Ultra)"),
                (15, "15% (Low)"),
                (25, "25% (Saver)"),
                (50, "50% (Balanced)"),
                (75, "75% (High)"),
                (100, "100% (Max)"),
            ];
            dropdown_row(
                ui,
                iw,
                "GPU Usage Limiter",
                "Caps GPU utilization using live Windows GPU telemetry and adaptive frame pacing.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_gpu_dd",
                        &mut config.appearance.gpu_limit_pct,
                        GPU_OPTIONS,
                        136.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);

            const GLASS_QUAL_OPTIONS: &[(uphold_core::config::LiquidGlassQuality, &str)] = &[
                (uphold_core::config::LiquidGlassQuality::Low, "Low (Fastest)"),
                (uphold_core::config::LiquidGlassQuality::Balanced, "Balanced (Default)"),
                (uphold_core::config::LiquidGlassQuality::Ultra, "Ultra (High Detail)"),
            ];
            dropdown_row(
                ui,
                iw,
                "Liquid Glass Quality",
                "Controls optical refraction, chromatic dispersion, and separable background diffusion (adapts automatically under heavy GPU load).",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_glass_qual_dd",
                        &mut config.appearance.liquid_glass_quality,
                        GLASS_QUAL_OPTIONS,
                        152.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            dropdown_row(
                ui,
                iw,
                "Optical Glass Lab",
                "Interactive test scene with a live refractive glass capsule over a moving checkerboard, artwork, and text.",
                palette,
                |ui| {
                    let (br, bresp) = ui.allocate_exact_size(vec2(136.0, 30.0), Sense::click());
                    let bg = if bresp.hovered() {
                        widgets::mix(palette.accent, Color32::WHITE, 0.14)
                    } else {
                        palette.accent
                    };
                    ui.painter().rect_filled(br, 10.0, bg);
                    ui.painter().text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        "Open Glass Lab",
                        FontId::new(12.5, widgets::semibold()),
                        if palette.is_liquid { Color32::from_rgb(8, 12, 24) } else { Color32::WHITE },
                    );
                    if bresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_open_glass_lab"), true));
                    }
                },
            );
            row_divider(ui, iw, palette);

            toggle_row_rich(
                ui,
                "simple_mode_toggle",
                &mut config.appearance.simple_mode,
                crate::i18n::t("Simple Mode"),
                "Shrinks artwork texture RAM budget for ultra-lightweight desktop usage.",
                palette,
                on_save_config,
            );
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "eco_mode_toggle",
                &mut config.appearance.eco_mode,
                crate::i18n::t("Low Power / Eco Mode"),
                "Caps UI rendering to 20 FPS to minimize GPU & battery draw.",
                palette,
                on_save_config,
            );
        });
        ui.add_space(card_gap);

        settings_card(ui, w, "card_experimental_features", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Experimental"), "Early features under active tuning — toggle off anytime if unneeded.", palette);
            toggle_row_rich(
                ui,
                "exp_apple_motion_toggle",
                &mut config.appearance.experimental_apple_motion,
                crate::i18n::t("Apple Music Motion Covers & Artist Banners"),
                "Experimental — streams animated album covers and artist editorial video banners + wordmark logos on desktop (requires ffmpeg).",
                palette,
                on_save_config,
            );
        });
        ui.add_space(card_gap);
    }

    // PLAYBACK ENGINE
    if show_cat(SettingsCategory::Playback) {
        rendered_any = true;
        settings_card(ui, w, "card_audio_fidelity", palette, |ui, iw| {
            card_heading(ui, "Audio Fidelity & Transitions", "Control streaming resolution, speed, and track blending.", palette);

            const QUALITY_OPTS: &[(AudioQuality, &str)] = &[
                (AudioQuality::Lossless, "Lossless (24-bit)"),
                (AudioQuality::Master, "Master (FLAC 512k)"),
                (AudioQuality::High, "High (320 kbps)"),
                (AudioQuality::Standard, "Standard (160 kbps)"),
            ];
            dropdown_row(
                ui,
                iw,
                "Streaming Quality",
                "Preferred source bitrate when streaming or caching online tracks.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_quality_dd",
                        &mut config.playback.audio_quality,
                        QUALITY_OPTS,
                        178.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);

            ui.add_space(4.0);
            ui.label(egui::RichText::new("Default Playback Speed").family(widgets::semibold()).size(13.0).color(palette.text_primary));
            ui.label(egui::RichText::new("Base tempo applied when starting tracks.").size(11.5).color(palette.text_dim));
            ui.add_space(8.0);
            const SPEEDS: &[(f32, &str)] = &[
                (0.75, "0.75x"),
                (1.0, "1.0x"),
                (1.1, "1.1x"),
                (1.25, "1.25x"),
                (1.5, "1.5x"),
            ];
            let speed_idx = SPEEDS
                .iter()
                .position(|(s, _)| (config.playback.default_speed - *s).abs() < 0.02)
                .unwrap_or(1);
            if let Some(new_idx) = widgets::animated_segmented_bar(ui, "settings_v2_speed_seg", iw.min(360.0), SPEEDS.iter().map(|(_, l)| *l).collect::<Vec<_>>().as_slice(), speed_idx, palette) {
                config.playback.default_speed = SPEEDS[new_idx].0;
                *on_save_config = true;
            }

            ui.add_space(14.0);
            row_divider(ui, iw, palette);
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Crossfade").family(widgets::semibold()).size(13.0).color(palette.text_primary));
            ui.label(egui::RichText::new("Smooth overlap duration between consecutive tracks.").size(11.5).color(palette.text_dim));
            ui.add_space(8.0);
            const XFADES: &[(u32, &str)] = &[
                (0, "Off"),
                (2, "2s"),
                (4, "4s"),
                (6, "6s"),
                (8, "8s"),
                (12, "12s"),
            ];
            let xf_idx = XFADES
                .iter()
                .position(|(s, _)| config.playback.crossfade_seconds == *s)
                .unwrap_or(0);
            if let Some(new_idx) = widgets::animated_segmented_bar(ui, "settings_v2_xfade_seg", iw.min(390.0), XFADES.iter().map(|(_, l)| *l).collect::<Vec<_>>().as_slice(), xf_idx, palette) {
                config.playback.crossfade_seconds = XFADES[new_idx].0;
                *on_save_config = true;
            }
        });
        ui.add_space(card_gap);

        settings_card(ui, w, "card_playback_engine", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Playback Engine & Queue"), "Fine-tune transport controls, normalization, and session behavior.", palette);
            toggle_row_rich(ui, "gapless_toggle", &mut config.playback.gapless_playback, crate::i18n::t("Gapless Playback Engine"), "Eliminate silence gaps between seamless album tracks.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "instant_play_toggle", &mut config.playback.instant_playback, crate::i18n::t("Instant Playback Streaming"), "Start playing tracks immediately while the audio finishes caching in the background.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "replaygain_toggle", &mut config.playback.replay_gain, crate::i18n::t("Volume Normalization"), "Balance loudness automatically across differently mastered tracks.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "autoplay_toggle", &mut config.playback.autoplay_recommendations, crate::i18n::t("Autoplay Similar Tracks"), "Keep music flowing with curated recommendations when the queue finishes.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "rem_time_toggle", &mut config.playback.show_remaining_time, "Show Remaining Time (-1:23)", "Display countdown time left instead of total track duration.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "prev_3s_toggle", &mut config.playback.prev_restarts_after_3s, "Previous Restarts Song After 3s", "Jump to 0:00 on the current song before skipping backward.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "clear_q_toggle", &mut config.playback.clear_queue_on_new_song, "Clear Queue on Single Song Pick", "Replace pending tracks when clicking a standalone song.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "resume_start_toggle", &mut config.general.resume_on_startup, "Remember Last Track on Startup", "Restore your previous playing song and position on launch.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "autoplay_local_toggle", &mut config.general.autoplay_local_files, "Autoplay Local Files on Startup", "Allow local audio files to resume automatically when launching UPHOLD.", palette, on_save_config);
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::AudioAmbience) {
        rendered_any = true;
        settings_card(ui, w, "card_reverb_ambience", palette, |ui, _iw| {
            let shared_audio = uphold_audio::AudioEngine::shared();
            crate::feature_widgets::render_reverb_ambience_card(ui, config, &shared_audio, palette, on_save_config);
        });
        ui.add_space(card_gap);
        settings_card(ui, w, "card_audio_routing", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Audio, EQ & Ambience"), "Configure mono downmix and mute transport behavior.", palette);
            toggle_row_rich(ui, "mono_toggle", &mut config.playback.mono_audio, crate::i18n::t("Mono Audio"), "Combine left and right stereo channels equally.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "pause_mute_toggle", &mut config.playback.pause_on_mute, crate::i18n::t("Pause When Muted"), "Halt playback when volume is muted.", palette, on_save_config);
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::Filters) {
        rendered_any = true;
        settings_card(ui, w, "card_content_filters", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Content Filters"), "Control how profanity and explicit tracks appear across your library.", palette);
            toggle_row_rich(ui, "censor_words_toggle", &mut config.playback.censor_bad_words, crate::i18n::t("Censor Bad Words & Slurs"), "Masks profanity in titles and lyrics (e.g. f*ck, sh*t).", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "block_explicit_toggle", &mut config.playback.block_explicit_content, crate::i18n::t("Block Explicit Content"), "Prevent explicit tracks from being viewed or played.", palette, on_save_config);
        });
        ui.add_space(card_gap);
    }

    // 3. STORAGE & CACHE
    if show_cat(SettingsCategory::Storage) {
        rendered_any = true;
        settings_card(ui, w, "card_storage_meter", palette, |ui, iw| {
            card_heading(ui, "Cache Footprint", "Monitor offline audio & artwork storage usage and set size caps.", palette);

            let (audio_bytes, artwork_bytes) = cache_stats;
            let total_bytes = audio_bytes.saturating_add(artwork_bytes);
            let max_bytes: f64 = if config.storage.max_cache_gb == 0 {
                (total_bytes as f64 * 1.4).max(1024.0 * 1024.0 * 1024.0)
            } else {
                (config.storage.max_cache_gb as f64) * 1024.0 * 1024.0 * 1024.0
            };
            let audio_frac = (audio_bytes as f64 / max_bytes).clamp(0.0, 1.0) as f32;
            let art_frac = (artwork_bytes as f64 / max_bytes).clamp(0.0, (1.0 - audio_frac) as f64) as f32;

            // Segmented storage bar
            let (bar_r, _) = ui.allocate_exact_size(vec2(iw, 12.0), Sense::hover());
            ui.painter().rect_filled(bar_r, 6.0, Color32::from_white_alpha(16));
            if audio_frac > 0.002 {
                let aw = (bar_r.width() * audio_frac).max(8.0).min(bar_r.width());
                ui.painter().rect_filled(Rect::from_min_size(bar_r.min, vec2(aw, bar_r.height())), 6.0, palette.accent);
            }
            if art_frac > 0.002 {
                let start_x = bar_r.min.x + bar_r.width() * audio_frac;
                let gw = (bar_r.width() * art_frac).max(6.0).min(bar_r.max.x - start_x);
                if gw > 1.0 {
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(start_x, bar_r.min.y), vec2(gw, bar_r.height())),
                        6.0,
                        Color32::from_rgb(56, 189, 248),
                    );
                }
            }
            ui.add_space(12.0);

            // Legend metrics
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(iw);
                ui.spacing_mut().item_spacing = vec2(18.0, 8.0);
                storage_metric_chip(ui, palette.accent, "Audio Cache", &format_bytes(audio_bytes), palette);
                storage_metric_chip(ui, Color32::from_rgb(56, 189, 248), "Artwork Cache", &format_bytes(artwork_bytes), palette);
                storage_metric_chip(
                    ui,
                    palette.text_secondary,
                    "Limit",
                    &if config.storage.max_cache_gb == 0 {
                        "Unlimited".to_string()
                    } else {
                        format!("{} GB", config.storage.max_cache_gb)
                    },
                    palette,
                );
            });

            ui.add_space(14.0);
            row_divider(ui, iw, palette);

            const CACHE_LIMITS: &[(u32, &str)] = &[
                (1, "1 GB"),
                (2, "2 GB"),
                (5, "5 GB"),
                (10, "10 GB"),
                (25, "25 GB"),
                (0, "Unlimited"),
            ];
            dropdown_row(
                ui,
                iw,
                "Maximum Cache Limit",
                "Automatically trims oldest cached streams once this disk budget is exceeded.",
                palette,
                |ui| {
                    if widgets::animated_dropdown(
                        ui,
                        "settings_v2_cache_dd",
                        &mut config.storage.max_cache_gb,
                        CACHE_LIMITS,
                        132.0,
                        palette,
                    ) {
                        *on_save_config = true;
                    }
                },
            );
            row_divider(ui, iw, palette);
            toggle_row_rich(
                ui,
                "cache_keep_toggle",
                &mut config.storage.keep_downloaded_cache,
                "Keep Downloaded Songs in Cache",
                "Retains played and preloaded audio files on disk for instant offline playback.",
                palette,
                on_save_config,
            );
            ui.add_space(12.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                if action_pill(ui, "btn_clear_audio_cache", "Clear Audio Cache", 148.0, false, true, palette) {
                    *settings_action = SettingsAction::ClearAudioCache;
                }
                if action_pill(ui, "btn_clear_art_cache", "Clear Artwork Cache", 156.0, false, true, palette) {
                    *settings_action = SettingsAction::ClearArtworkCache;
                }
                if action_pill(ui, "btn_clear_all_cache", "Clear All Cache", 136.0, true, true, palette) {
                    *settings_action = SettingsAction::ClearAllCaches;
                }
            });

            if let Some(msg) = cache_status {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(msg).size(12.0).color(palette.accent));
            }
        });
        ui.add_space(card_gap);
    }

    if show_cat(SettingsCategory::LanguageProfile) {
        rendered_any = true;
        settings_card(ui, w, "card_profile_sources", palette, |ui, iw| {
            card_heading(ui, crate::i18n::t("Language & Profile"), "Personalize interface language, greeting, Hi-Fi sources, or local music.", palette);
            crate::feature_widgets::render_language_card(ui, config, palette, on_save_config);
            ui.add_space(12.0);
            if glass_text_field(ui, iw.min(340.0), crate::i18n::t("Display Name"), "Your name", &mut config.general.user_name, false, palette) {
                *on_save_config = true;
            }
            ui.add_space(12.0);
            if glass_text_field(ui, iw.min(440.0), "Lossless API URL (optional)", "https://your-hifi-api.example", &mut config.advanced.lossless_api_url, false, palette) {
                *on_save_config = true;
            }
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Tries .flac first on Lossless/Master quality, then falls back seamlessly to YouTube Music.").size(11.5).color(palette.text_dim));
            ui.add_space(12.0);
            if action_pill(ui, "settings_scan_music", "Scan Device Music", 168.0, true, true, palette) {
                *on_rescan_local = true;
            }
        });
        ui.add_space(card_gap);
    }

    // 4. UPDATES & DESKTOP
    if show_cat(SettingsCategory::Updates) {
        rendered_any = true;
        settings_card(ui, w, "card_updates", palette, |ui, iw| {
            card_heading(
                ui,
                "App Updates",
                &format!("Installed UPHOLD v{} ({}/{})", CURRENT_VERSION, std::env::consts::OS, std::env::consts::ARCH),
                palette,
            );

            let status_line = match &update_state.phase {
                UpdatePhase::Idle => "Ready to check for releases.".to_string(),
                UpdatePhase::Checking => "Checking GitHub releases...".to_string(),
                UpdatePhase::UpToDate => format!("UPHOLD v{} is up to date.", CURRENT_VERSION),
                UpdatePhase::Available => format!("Update available: v{}", update_state.latest_version.as_deref().unwrap_or("new")),
                UpdatePhase::Downloading => format!("Downloading update... {:.0}%", update_state.progress * 100.0),
                UpdatePhase::ReadyToInstall => format!("Update v{} ready to install.", update_state.latest_version.as_deref().unwrap_or("new")),
                UpdatePhase::Installing => "Applying update...".to_string(),
                UpdatePhase::Error(err) => format!("Update status: {}", err),
            };
            let (st_r, _) = ui.allocate_exact_size(vec2(iw, 38.0), Sense::hover());
            ui.painter().rect_filled(st_r, 11.0, widgets::with_alpha(palette.accent, 22));
            ui.painter().rect_stroke(st_r, 11.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 64)));
            ui.painter().circle_filled(pos2(st_r.min.x + 16.0, st_r.center().y), 4.0, palette.accent);
            widgets::text_fit(
                ui.painter(),
                pos2(st_r.min.x + 28.0, st_r.center().y - 8.0),
                (st_r.width() - 38.0).max(80.0),
                &status_line,
                FontId::new(12.5, widgets::semibold()),
                palette.text_primary,
            );

            if matches!(update_state.phase, UpdatePhase::Downloading) {
                ui.add_space(8.0);
                let (pr, _) = ui.allocate_exact_size(vec2(iw, 6.0), Sense::hover());
                ui.painter().rect_filled(pr, 3.0, Color32::from_white_alpha(18));
                ui.painter().rect_filled(
                    Rect::from_min_size(pr.min, vec2(pr.width() * update_state.progress.clamp(0.0, 1.0), pr.height())),
                    3.0,
                    palette.accent,
                );
            }

            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                let can_check = !matches!(update_state.phase, UpdatePhase::Checking | UpdatePhase::Downloading);
                if action_pill(ui, "btn_check_updates", "Check for Updates", 156.0, false, can_check, palette) {
                    *settings_action = SettingsAction::CheckUpdates;
                }
                if matches!(update_state.phase, UpdatePhase::Available) {
                    if action_pill(ui, "btn_dl_update", "Download Update", 150.0, true, true, palette) {
                        *settings_action = SettingsAction::DownloadUpdate;
                    }
                } else if matches!(update_state.phase, UpdatePhase::ReadyToInstall) {
                    if action_pill(ui, "btn_install_update", "Install & Restart", 150.0, true, true, palette) {
                        *settings_action = SettingsAction::InstallUpdate;
                    }
                }
                if action_pill(ui, "btn_whats_new", "What's New", 118.0, false, true, palette) {
                    *settings_action = SettingsAction::OpenReleaseNotes;
                }
            });

            ui.add_space(12.0);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "chk_upd_toggle", &mut config.general.check_updates, "Check for Updates on Launch", "Quietly checks GitHub Releases when UPHOLD opens.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "auto_upd_toggle", &mut config.general.auto_update, "Download Updates Automatically", "Fetches new installers in the background when available.", palette, on_save_config);
        });
        ui.add_space(card_gap);

        if !cfg!(target_os = "android") {
            settings_card(ui, w, "card_desktop_integrations", palette, |ui, iw| {
                card_heading(ui, "Desktop Integrations", "Native OS tray behavior, Discord presence, and floating Dynamic Island.", palette);
                toggle_row_rich(ui, "tray_toggle", &mut config.general.minimize_to_tray, "Keep Running in System Tray", "Minimizes UPHOLD to the tray instead of exiting when clicking Close.", palette, on_save_config);
                row_divider(ui, iw, palette);
                toggle_row_rich(ui, "discord_toggle", &mut config.general.discord_rpc_enabled, "Discord Rich Presence", "Shares your currently playing track and album cover on Discord.", palette, on_save_config);
                row_divider(ui, iw, palette);
                toggle_row_rich(ui, "dynamic_island_toggle", &mut config.general.dynamic_island_enabled, "Dynamic Island Overlay", "Top-center floating pill showing live playback controls above apps.", palette, on_save_config);
            });
            ui.add_space(card_gap);
        }
    }

    // 5. ACCOUNT & SYNC
    if show_cat(SettingsCategory::Account) {
        rendered_any = true;
        settings_card(ui, w, "card_account_sync", palette, |ui, iw| {
            card_heading(ui, "Account & Cloud Sync", "Keep playlists, liked tracks, and preferences aligned across all devices.", palette);

            // Live rate-limit guard pill
            let quota_str = crate::firebase::quota_protection_summary();
            let (qr, _) = ui.allocate_exact_size(vec2(iw, 34.0), Sense::hover());
            ui.painter().rect_filled(qr, 10.0, Color32::from_white_alpha(10));
            ui.painter().rect_stroke(qr, 10.0, Stroke::new(1.0_f32, palette.border));
            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(qr.min.x + 18.0, qr.center().y), vec2(13.0, 13.0)), Icon::Shield, palette.accent);
            widgets::text_fit(
                ui.painter(),
                pos2(qr.min.x + 32.0, qr.center().y - 7.5),
                (qr.width() - 42.0).max(80.0),
                &quota_str,
                FontId::new(11.5, widgets::semibold()),
                palette.text_secondary,
            );
            ui.add_space(14.0);

            if let Some(sess) = firebase_session {
                let (prof_r, _) = ui.allocate_exact_size(vec2(iw, 64.0), Sense::hover());
                ui.painter().rect_filled(prof_r, 14.0, widgets::with_alpha(palette.accent, 22));
                ui.painter().rect_stroke(prof_r, 14.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 74)));
                let av = pos2(prof_r.min.x + 32.0, prof_r.center().y);
                ui.painter().circle_filled(av, 20.0, widgets::with_alpha(palette.accent, 64));
                let name_line = crate::firebase::display_handle(sess, &config.general.user_name);
                let masked_email = crate::firebase::censor_email(&sess.email);
                let init = name_line
                    .trim_start_matches('@')
                    .chars()
                    .next()
                    .unwrap_or('U')
                    .to_ascii_uppercase()
                    .to_string();
                ui.painter().text(av, Align2::CENTER_CENTER, init, FontId::new(16.0, widgets::bold()), Color32::WHITE);
                ui.painter().text(pos2(prof_r.min.x + 62.0, prof_r.center().y - 9.0), Align2::LEFT_CENTER, &name_line, FontId::new(15.0, widgets::bold()), palette.text_primary);
                ui.painter().text(pos2(prof_r.min.x + 62.0, prof_r.center().y + 10.0), Align2::LEFT_CENTER, &masked_email, FontId::proportional(12.0), palette.text_secondary);

                let pw_open_id = egui::Id::new("settings_pw_change_open");
                let mut pw_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(pw_open_id).unwrap_or(false));

                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                    if action_pill(ui, "settings_sync_cloud", "Sync Cloud Library", 162.0, true, true, palette) {
                        *auth_action = AuthAction::SyncCloud;
                    }
                    if action_pill(ui, "settings_pw_toggle", if pw_open { "Cancel" } else { "Change Password" }, 144.0, false, true, palette) {
                        pw_open = !pw_open;
                        ui.ctx().data_mut(|d| d.insert_temp(pw_open_id, pw_open));
                    }
                    if action_pill(ui, "settings_sign_out", "Sign Out", 104.0, false, true, palette) {
                        *auth_action = AuthAction::SignOut;
                    }
                });

                if pw_open {
                    let pw_new_id = egui::Id::new("settings_pw_new_val");
                    let pw_conf_id = egui::Id::new("settings_pw_conf_val");
                    let pw_err_id = egui::Id::new("settings_pw_local_err");
                    let mut new_pw = ui.ctx().data_mut(|d| d.get_temp::<String>(pw_new_id).unwrap_or_default());
                    let mut conf_pw = ui.ctx().data_mut(|d| d.get_temp::<String>(pw_conf_id).unwrap_or_default());
                    let mut local_err = ui.ctx().data_mut(|d| d.get_temp::<String>(pw_err_id).unwrap_or_default());

                    ui.add_space(12.0);
                    sub_panel(ui, iw, palette, |ui, piw| {
                        ui.label(egui::RichText::new("Update Account Password").family(widgets::semibold()).size(13.0).color(palette.text_primary));
                        ui.add_space(8.0);
                        let fw = piw.min(340.0);
                        glass_text_field(ui, fw, "New Password", "At least 6 characters", &mut new_pw, true, palette);
                        ui.add_space(8.0);
                        glass_text_field(ui, fw, "Confirm New Password", "Repeat new password", &mut conf_pw, true, palette);
                        if !local_err.is_empty() {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(&local_err).size(11.5).color(Color32::from_rgb(248, 113, 113)));
                        }
                        ui.add_space(10.0);
                        let valid_pw = new_pw.len() >= 6 && new_pw == conf_pw;
                        if action_pill(ui, "settings_pw_submit", "Save New Password", 162.0, true, valid_pw, palette) {
                            if new_pw.len() < 6 {
                                local_err = "Password must be at least 6 characters.".to_string();
                            } else if new_pw != conf_pw {
                                local_err = "Passwords do not match.".to_string();
                            } else {
                                local_err.clear();
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(egui::Id::new("settings_pending_new_password"), new_pw.clone());
                                    d.insert_temp(pw_open_id, false);
                                });
                                new_pw.clear();
                                conf_pw.clear();
                                *auth_action = AuthAction::ChangePassword;
                            }
                        }
                    });
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(pw_new_id, new_pw);
                        d.insert_temp(pw_conf_id, conf_pw);
                        d.insert_temp(pw_err_id, local_err);
                    });
                }

                if pending_guest_sync && guest_playlist_count > 0 {
                    ui.add_space(14.0);
                    sub_panel(ui, iw, palette, |ui, _| {
                        ui.label(
                            egui::RichText::new(format!("Import {} local guest playlist(s) to your account?", guest_playlist_count))
                                .family(widgets::semibold())
                                .size(13.0)
                                .color(palette.text_primary),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if action_pill(ui, "settings_guest_yes", "Yes, Merge", 112.0, true, true, palette) {
                                *auth_action = AuthAction::ConfirmGuestSync;
                            }
                            if action_pill(ui, "settings_guest_skip", "Skip", 78.0, false, true, palette) {
                                *auth_action = AuthAction::DismissGuestSync;
                            }
                        });
                    });
                }
            } else {
                let mode_id = egui::Id::new("auth_mode_register");
                let tos_id = egui::Id::new("auth_agree_tos");
                let age_id = egui::Id::new("auth_over_18");
                let mut is_register = ui.ctx().data_mut(|d| d.get_temp::<bool>(mode_id).unwrap_or(false));
                let mut agree_tos = ui.ctx().data_mut(|d| d.get_temp::<bool>(tos_id).unwrap_or(false));
                let mut over_18 = ui.ctx().data_mut(|d| d.get_temp::<bool>(age_id).unwrap_or(false));

                if let Some(new_mode) = widgets::animated_segmented_bar(
                    ui,
                    "settings_v2_auth_seg",
                    220.0,
                    &["Sign In", "Register"],
                    if is_register { 1 } else { 0 },
                    palette,
                ) {
                    is_register = new_mode == 1;
                }
                ui.add_space(14.0);

                let input_w = iw.min(340.0);
                if is_register {
                    glass_text_field(ui, input_w, "Username (unique)", "e.g. audiophile_99", auth_username, false, palette);
                    ui.add_space(10.0);
                }
                glass_text_field(ui, input_w, "Email", "you@example.com", auth_email, false, palette);
                ui.add_space(10.0);
                glass_text_field(ui, input_w, "Password", "••••••", auth_password, true, palette);

                if is_register {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.checkbox(&mut agree_tos, "I agree to the");
                        ui.hyperlink_to(
                            egui::RichText::new("Terms of Service").color(palette.accent).underline(),
                            "https://upld.top/terms",
                        );
                    });
                    ui.checkbox(&mut over_18, "I am over the age of 18");
                    ui.add_space(12.0);
                    let can_reg = agree_tos && over_18;
                    if action_pill(ui, "settings_register_btn", "Create Account", 146.0, true, can_reg, palette) {
                        *auth_action = AuthAction::SignUp;
                    }
                } else {
                    ui.add_space(14.0);
                    if action_pill(ui, "settings_signin_btn", "Sign In", 124.0, true, true, palette) {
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
                ui.add_space(10.0);
                ui.label(egui::RichText::new(status).size(12.0).color(palette.accent));
            }
        });
        ui.add_space(card_gap);

        settings_card(ui, w, "card_privacy", palette, |ui, iw| {
            card_heading(ui, "Data & Privacy", "Choose what listening telemetry is stored locally or synced.", palette);
            toggle_row_rich(ui, "collect_stats_toggle", &mut config.general.collect_listening_stats, crate::i18n::t("Record Listening Stats & History"), "Powers UPHOLD Encore insights and your Recently Played shelf.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "sync_stats_toggle", &mut config.general.sync_listening_stats, crate::i18n::t("Sync Play Counts to Cloud"), "Merges Encore play counts across desktop and mobile devices.", palette, on_save_config);
        });
        ui.add_space(card_gap);
    }

    // UPDATES & LOGS
    if show_cat(SettingsCategory::Updates) {
        rendered_any = true;
        settings_card(ui, w, "card_diagnostics", palette, |ui, iw| {
            card_heading(ui, "Diagnostics & Logs", "Inspect live session logs or export a diagnostic bundle for bug reports.", palette);
            toggle_row_rich(ui, "dbg_log_toggle", &mut config.advanced.debug_logging, "Verbose Debug Logging", "Writes detailed playback, cache, and network traces to disk.", palette, on_save_config);
            row_divider(ui, iw, palette);
            toggle_row_rich(ui, "fps_hud_toggle", &mut config.advanced.show_fps_overlay, "Performance & Frame-Time HUD", "Shows a live FPS and frame-time diagnostic badge in the top corner.", palette, on_save_config);
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                if action_pill(ui, "btn_copy_diag", "Copy Logs & Crash Report", 196.0, true, true, palette) {
                    *settings_action = SettingsAction::CopyDiagnosticBundle;
                }
                #[cfg(not(target_os = "android"))]
                if action_pill(ui, "btn_open_logs", "Open Logs Folder", 150.0, false, true, palette) {
                    *settings_action = SettingsAction::OpenLogsFolder;
                }
            });

            if let Some(msg) = diagnostics_status {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(msg).size(12.0).color(palette.accent));
            }

            ui.add_space(12.0);
            let recent = logging::read_recent_logs(28);
            let preview = if recent.is_empty() {
                "No log lines recorded yet in this session.".to_string()
            } else {
                recent.join("\n")
            };
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(6, 8, 14, 175))
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(12.0)
                .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width((iw - 24.0).max(160.0));
                    egui::ScrollArea::vertical()
                        .id_salt("settings_v2_log_preview")
                        .max_height(150.0)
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
                ui.add_space(12.0);
                ui.label(egui::RichText::new("Latest Crash Report").family(widgets::semibold()).size(12.5).color(Color32::from_rgb(248, 113, 113)));
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(60, 14, 18, 130))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 113, 113, 95)))
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.set_width((iw - 24.0).max(160.0));
                        egui::ScrollArea::vertical()
                            .id_salt("settings_v2_crash_preview")
                            .max_height(130.0)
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
    }

    if searching && !rendered_any {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("No matching settings").family(widgets::semibold()).size(16.0).color(palette.text_primary));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Try searching for theme, frame rate, quality, cache, or cloud sync.").size(12.5).color(palette.text_dim));
        });
    }
}

fn settings_card(
    ui: &mut Ui,
    width: f32,
    id_salt: &str,
    palette: &ThemePalette,
    content: impl FnOnce(&mut Ui, f32),
) {
    let pad_x = if palette.is_liquid { 22.0 } else { 20.0 };
    let pad_y = if palette.is_liquid { 20.0 } else { 18.0 };
    let inner_w = (width - pad_x * 2.0).max(180.0);
    let h_key = ui.id().with(("scard_h", id_salt));
    let prev_h: f32 = ui.ctx().data_mut(|d| d.get_temp::<f32>(h_key).unwrap_or(160.0));

    let fill = if palette.is_liquid {
        Color32::TRANSPARENT
    } else if palette.is_apple {
        palette.bg_card
    } else {
        widgets::mix(palette.bg_base, palette.bg_card, 0.84)
    };
    let rounding = if palette.is_liquid { 22.0 } else if palette.is_apple { 14.0 } else { 16.0 };

    let frame_resp = egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::NONE)
        .rounding(rounding)
        .inner_margin(egui::Margin::symmetric(pad_x, pad_y))
        .show(ui, |ui| {
            if palette.is_liquid {
                let origin = ui.cursor().min - vec2(pad_x, pad_y);
                let bg_r = Rect::from_min_size(origin, vec2(width, prev_h));
                crate::liquid_glass::paint_liquid_group(
                    ui.painter(),
                    bg_r,
                    &[crate::liquid_glass::GlassPrim::rounded(bg_r, rounding)],
                    0.0,
                    false,
                    0.0,
                );
                let card_tint = if palette.is_light() { 155 } else { 72 };
                ui.painter().rect_filled(bg_r, rounding, widgets::with_alpha(palette.bg_card, card_tint));
            }
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            content(ui, inner_w);
        });
    ui.ctx().data_mut(|d| d.insert_temp(h_key, frame_resp.response.rect.height()));
}

fn sub_panel(ui: &mut Ui, width: f32, palette: &ThemePalette, content: impl FnOnce(&mut Ui, f32)) {
    let pad = 14.0;
    let sw = (width - pad * 2.0).max(140.0);
    egui::Frame::none()
        .fill(if palette.is_liquid {
            widgets::with_alpha(palette.bg_card, if palette.is_light() { 160 } else { 96 })
        } else {
            palette.fg_alpha(12)
        })
        .stroke(Stroke::NONE)
        .rounding(14.0)
        .inner_margin(egui::Margin::same(pad))
        .show(ui, |ui| {
            ui.set_width(sw);
            content(ui, sw);
        });
}

fn card_heading(ui: &mut Ui, title: &str, subtitle: &str, palette: &ThemePalette) {
    let title = crate::i18n::td(title);
    let subtitle = crate::i18n::td(subtitle);
    ui.label(egui::RichText::new(title).family(widgets::bold()).size(15.5).color(palette.text_primary));
    ui.add_space(2.0);
    ui.label(egui::RichText::new(subtitle).size(12.0).color(palette.text_dim));
    ui.add_space(14.0);
}

fn version_badge(ui: &mut Ui, palette: &ThemePalette) {
    let lbl = format!("v{}", CURRENT_VERSION);
    let tw = ui.fonts(|f| f.layout_no_wrap(lbl.clone(), FontId::new(11.0, widgets::semibold()), palette.accent).size().x);
    let (r, _) = ui.allocate_exact_size(vec2(tw + 16.0, 22.0), Sense::hover());
    let fill = widgets::with_alpha(palette.accent, if palette.is_light() { 32 } else { 38 });
    let tc = palette.accent;
    ui.painter().rect_filled(r, 11.0, fill);
    ui.painter().rect_stroke(r, 11.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 110)));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(11.0, widgets::semibold()), tc);
}

fn search_input_box(ui: &mut Ui, width: f32, query: &mut String, palette: &ThemePalette) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            r,
            &[crate::liquid_glass::GlassPrim::pill(r)],
            0.0,
            false,
            0.0,
        );
        let srch_tint = if palette.is_light() { 160 } else { 70 };
        ui.painter().rect_filled(r, 18.0, widgets::with_alpha(palette.bg_card, srch_tint));
    } else {
        ui.painter().rect_filled(r, 12.0, palette.fg_alpha(12));
        ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, palette.border));
    }
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(r.min.x + 17.0, r.center().y), vec2(13.5, 13.5)),
        Icon::Search,
        palette.text_dim,
    );
    let edit_r = Rect::from_min_max(pos2(r.min.x + 32.0, r.min.y + 6.0), pos2(r.max.x - 28.0, r.max.y - 6.0));
    ui.put(
        edit_r,
        egui::TextEdit::singleline(query)
            .hint_text(egui::RichText::new(crate::i18n::t("Search settings...")).color(palette.text_dim))
            .text_color(palette.text_primary)
            .font(FontId::proportional(12.5))
            .frame(false),
    );
    if !query.is_empty() {
        let cr = Rect::from_center_size(pos2(r.max.x - 16.0, r.center().y), vec2(20.0, 20.0));
        let cresp = ui.interact(cr, ui.id().with("settings_search_clear"), Sense::click());
        widgets::paint_icon(ui.painter(), Rect::from_center_size(cr.center(), vec2(10.0, 10.0)), Icon::Close, if cresp.hovered() { palette.text_primary } else { palette.text_dim });
        if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            query.clear();
        }
    }
}

fn paint_pill_tab(ui: &mut Ui, r: Rect, resp: &egui::Response, sel: bool, label: &str, palette: &ThemePalette) {
    let dr = if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("pt_sq"), resp.is_pointer_button_down_on(), resp.hovered());
        let rr = crate::liquid_glass::squash_rect(r, sq);
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            rr,
            &[crate::liquid_glass::GlassPrim::pill(rr)],
            0.0,
            sel || resp.hovered(),
            sq.max(0.0),
        );
        if sel {
            ui.painter().rect_filled(rr, rr.height() * 0.5, widgets::with_alpha(palette.accent, 68));
        }
        rr
    } else {
        let fb = widgets::button_feedback(ui, resp, r.center(), 16.0, palette.accent);
        let rr = Rect::from_center_size(r.center(), r.size() * fb);
        ui.painter().rect_filled(
            rr,
            rr.height() * 0.5,
            if sel { palette.accent } else if resp.hovered() { palette.bg_hover } else { Color32::from_white_alpha(12) },
        );
        rr
    };
    let tc = if sel {
        Color32::WHITE
    } else if resp.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, FontId::new(12.0, widgets::semibold()), tc);
}

fn paint_theme_swatch(
    ui: &mut Ui,
    r: Rect,
    mode: ThemeMode,
    preview: &ThemePalette,
    selected: bool,
    hovered: bool,
    active_palette: &ThemePalette,
) {
    let rounding = if active_palette.is_liquid { 16.0 } else { 13.0 };
    if active_palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            r,
            &[crate::liquid_glass::GlassPrim::rounded(r, rounding)],
            0.0,
            selected || hovered,
            0.0,
        );
    }

    // Miniature UI canvas preview (strictly clipped inside canvas_r)
    let canvas_r = Rect::from_min_max(pos2(r.min.x + 6.0, r.min.y + 6.0), pos2(r.max.x - 6.0, r.max.y - 26.0));
    let bg_fill = if mode == ThemeMode::Liquid {
        Color32::from_rgb(22, 46, 98)
    } else {
        preview.bg_base
    };
    ui.painter().rect_filled(canvas_r, 8.0, bg_fill);
    let clip_p = ui.painter().with_clip_rect(canvas_r.shrink(1.0));
    if mode == ThemeMode::Liquid {
        widgets::radial_glow(&clip_p, pos2(canvas_r.min.x + canvas_r.width() * 0.25, canvas_r.min.y + 12.0), 42.0, Color32::from_rgba_unmultiplied(64, 200, 255, 115));
        widgets::radial_glow(&clip_p, pos2(canvas_r.max.x - 18.0, canvas_r.max.y - 6.0), 44.0, Color32::from_rgba_unmultiplied(166, 92, 255, 115));
    } else if mode == ThemeMode::Aurora {
        widgets::radial_glow(&clip_p, pos2(canvas_r.min.x + 22.0, canvas_r.min.y + 12.0), 38.0, Color32::from_rgba_unmultiplied(56, 224, 168, 92));
        widgets::radial_glow(&clip_p, pos2(canvas_r.max.x - 18.0, canvas_r.max.y - 6.0), 38.0, Color32::from_rgba_unmultiplied(128, 90, 245, 92));
    } else if mode == ThemeMode::Synthwave {
        widgets::radial_glow(&clip_p, pos2(canvas_r.max.x - 20.0, canvas_r.min.y + 10.0), 38.0, Color32::from_rgba_unmultiplied(244, 63, 148, 86));
    }

    // Mini sidebar + card inside preview
    let side_r = Rect::from_min_max(pos2(canvas_r.min.x + 4.0, canvas_r.min.y + 4.0), pos2(canvas_r.min.x + 22.0, canvas_r.max.y - 4.0));
    ui.painter().rect_filled(side_r, 4.0, widgets::with_alpha(preview.bg_surface, 210));
    let pill_r = Rect::from_min_size(pos2(side_r.min.x + 3.0, side_r.min.y + 5.0), vec2(12.0, 4.0));
    ui.painter().rect_filled(pill_r, 2.0, preview.accent);

    let card_r = Rect::from_min_max(pos2(side_r.max.x + 5.0, canvas_r.min.y + 6.0), pos2(canvas_r.max.x - 6.0, canvas_r.max.y - 6.0));
    ui.painter().rect_filled(
        card_r,
        5.0,
        if mode == ThemeMode::Liquid {
            Color32::from_rgba_unmultiplied(220, 242, 255, 42)
        } else {
            widgets::with_alpha(preview.bg_card, 230)
        },
    );
    if mode == ThemeMode::Liquid {
        ui.painter().rect_stroke(card_r, 5.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 245, 255, 130)));
    }
    ui.painter().rect_filled(Rect::from_min_size(pos2(card_r.min.x + 6.0, card_r.min.y + 6.0), vec2(26.0, 5.0)), 2.5, preview.text_primary);
    ui.painter().rect_filled(Rect::from_min_size(pos2(card_r.min.x + 6.0, card_r.min.y + 15.0), vec2(18.0, 4.0)), 2.0, widgets::with_alpha(preview.text_secondary, 160));
    ui.painter().circle_filled(pos2(card_r.max.x - 10.0, card_r.center().y), 6.0, preview.accent);

    // Outer frame border & label strip
    if !active_palette.is_liquid {
        ui.painter().rect_stroke(
            r,
            rounding,
            Stroke::new(
                if selected { 1.8_f32 } else { 1.0_f32 },
                if selected { active_palette.accent } else if hovered { active_palette.border_light } else { active_palette.border },
            ),
        );
    } else if selected {
        ui.painter().rect_stroke(r, rounding, Stroke::new(1.8_f32, active_palette.accent));
    }

    let label_y = r.max.y - 13.0;
    ui.painter().text(
        pos2(r.min.x + 10.0, label_y),
        Align2::LEFT_CENTER,
        mode.label(),
        FontId::new(12.0, widgets::semibold()),
        if selected { active_palette.accent } else { active_palette.text_primary },
    );
    if selected {
        let chk_c = pos2(r.max.x - 14.0, label_y);
        ui.painter().circle_filled(chk_c, 7.5, active_palette.accent);
        widgets::paint_icon(ui.painter(), Rect::from_center_size(chk_c, vec2(9.0, 9.0)), Icon::Check, Color32::WHITE);
    }
}

fn dropdown_row(
    ui: &mut Ui,
    width: f32,
    title: &str,
    desc: &str,
    palette: &ThemePalette,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.vertical(|ui| {
            ui.set_max_width((width - 196.0).max(120.0));
            ui.label(egui::RichText::new(title).family(widgets::semibold()).size(13.0).color(palette.text_primary));
            ui.label(egui::RichText::new(desc).size(11.5).color(palette.text_dim));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            control(ui);
        });
    });
    ui.add_space(4.0);
}

fn perf_badge(ui: &mut Ui, label: &str, col: Color32) {
    let lbl = crate::i18n::td(label);
    let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(10.0, widgets::semibold()), col).size().x);
    let (r, _) = ui.allocate_exact_size(vec2(tw + 12.0, 17.0), Sense::hover());
    ui.painter().rect_filled(r, 8.5, widgets::with_alpha(col, 26));
    ui.painter().rect_stroke(r, 8.5, Stroke::new(1.0_f32, widgets::with_alpha(col, 95)));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::new(10.0, widgets::semibold()), col);
}

#[allow(clippy::too_many_arguments)]
fn toggle_row_perf(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut bool,
    title: &str,
    desc: &str,
    badge_label: &str,
    badge_col: Color32,
    palette: &ThemePalette,
    on_save_config: &mut bool,
) {
    let title = crate::i18n::td(title);
    let desc = crate::i18n::td(desc);
    let row_w = ui.available_width().max(200.0);
    let text_max_w = (row_w - 64.0).max(120.0);
    let title_g = ui.fonts(|f| f.layout(title.to_string(), FontId::new(13.0, widgets::semibold()), palette.text_primary, (text_max_w - 86.0).max(80.0)));
    let desc_g = ui.fonts(|f| f.layout(desc.to_string(), FontId::proportional(11.5), palette.text_dim, text_max_w));
    let content_h = title_g.size().y + 2.0 + desc_g.size().y;
    let row_h = (content_h + 14.0).max(44.0);

    let (row_rect, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("tr_hov"), resp.hovered(), 0.12);
    if hov_t > 0.01 {
        ui.painter().rect_filled(row_rect.expand2(vec2(6.0, 0.0)), 10.0, Color32::from_white_alpha((10.0 * hov_t) as u8));
    }

    let top_y = row_rect.center().y - content_h * 0.5;
    ui.painter().galley(pos2(row_rect.min.x, top_y), title_g.clone(), palette.text_primary);
    let badge_lbl = crate::i18n::td(badge_label);
    let bw = ui.fonts(|f| f.layout_no_wrap(badge_lbl.to_string(), FontId::new(10.0, widgets::semibold()), badge_col).size().x) + 12.0;
    let bx = (row_rect.min.x + title_g.size().x + 8.0).min(row_rect.max.x - 56.0 - bw);
    let badge_r = Rect::from_min_size(pos2(bx, top_y + (title_g.size().y - 16.0) * 0.5), vec2(bw, 16.0));
    ui.painter().rect_filled(badge_r, 8.0, widgets::with_alpha(badge_col, 26));
    ui.painter().rect_stroke(badge_r, 8.0, Stroke::new(1.0_f32, widgets::with_alpha(badge_col, 95)));
    ui.painter().text(badge_r.center(), Align2::CENTER_CENTER, badge_lbl, FontId::new(10.0, widgets::semibold()), badge_col);
    ui.painter().galley(pos2(row_rect.min.x, top_y + title_g.size().y + 2.0), desc_g, palette.text_dim);

    let t = ui.ctx().animate_bool_with_time(ui.id().with(id_salt), *value, 0.16);
    let sw_w = 46.0;
    let sw_h = 25.0;
    let sw_rect = Rect::from_center_size(pos2(row_rect.max.x - sw_w * 0.5, row_rect.center().y), vec2(sw_w, sw_h));
    let sw_fb = widgets::button_feedback(ui, &resp, sw_rect.center(), 22.0, palette.accent);
    let dsw = Rect::from_center_size(sw_rect.center(), sw_rect.size() * sw_fb);
    let bg_col = widgets::mix(Color32::from_white_alpha(28), palette.accent, t);
    ui.painter().rect_filled(dsw, dsw.height() * 0.5, bg_col);
    if palette.is_liquid {
        ui.painter().rect_stroke(dsw, dsw.height() * 0.5, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 245, 255, 80)));
    }
    let thumb_x = dsw.min.x + dsw.height() * 0.5 + t * (dsw.width() - dsw.height());
    ui.painter().circle_filled(pos2(thumb_x, dsw.center().y), 9.5 * sw_fb, Color32::WHITE);

    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = !*value;
        *on_save_config = true;
    }
}

fn toggle_row_rich(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut bool,
    title: &str,
    desc: &str,
    palette: &ThemePalette,
    on_save_config: &mut bool,
) {
    let title = crate::i18n::td(title);
    let desc = crate::i18n::td(desc);
    let row_w = ui.available_width().max(200.0);
    let text_max_w = (row_w - 64.0).max(120.0);
    let title_g = ui.fonts(|f| f.layout(title.to_string(), FontId::new(13.0, widgets::semibold()), palette.text_primary, text_max_w));
    let desc_g = ui.fonts(|f| f.layout(desc.to_string(), FontId::proportional(11.5), palette.text_dim, text_max_w));
    let content_h = title_g.size().y + 2.0 + desc_g.size().y;
    let row_h = (content_h + 14.0).max(44.0);

    let (row_rect, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("tr_hov"), resp.hovered(), 0.12);
    if hov_t > 0.01 {
        ui.painter().rect_filled(row_rect.expand2(vec2(6.0, 0.0)), 10.0, Color32::from_white_alpha((10.0 * hov_t) as u8));
    }

    let top_y = row_rect.center().y - content_h * 0.5;
    ui.painter().galley(pos2(row_rect.min.x, top_y), title_g.clone(), palette.text_primary);
    ui.painter().galley(pos2(row_rect.min.x, top_y + title_g.size().y + 2.0), desc_g, palette.text_dim);

    let t = ui.ctx().animate_bool_with_time(ui.id().with(id_salt), *value, 0.16);
    let sw_w = 46.0;
    let sw_h = 25.0;
    let sw_rect = Rect::from_center_size(pos2(row_rect.max.x - sw_w * 0.5, row_rect.center().y), vec2(sw_w, sw_h));
    let sw_fb = widgets::button_feedback(ui, &resp, sw_rect.center(), 22.0, palette.accent);
    let dsw = Rect::from_center_size(sw_rect.center(), sw_rect.size() * sw_fb);
    let bg_col = widgets::mix(Color32::from_white_alpha(28), palette.accent, t);
    ui.painter().rect_filled(dsw, dsw.height() * 0.5, bg_col);
    if palette.is_liquid {
        ui.painter().rect_stroke(dsw, dsw.height() * 0.5, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 245, 255, 80)));
    }
    let thumb_x = dsw.min.x + dsw.height() * 0.5 + t * (dsw.width() - dsw.height());
    ui.painter().circle_filled(pos2(thumb_x, dsw.center().y), 9.5 * sw_fb, Color32::WHITE);

    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = !*value;
        *on_save_config = true;
    }
}

fn action_pill(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    width: f32,
    primary: bool,
    enabled: bool,
    palette: &ThemePalette,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 36.0), if enabled { Sense::click() } else { Sense::hover() });
    let dr = if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with((id_salt, "sq")), enabled && resp.is_pointer_button_down_on(), enabled && resp.hovered());
        let rr = crate::liquid_glass::squash_rect(r, sq);
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            rr,
            &[crate::liquid_glass::GlassPrim::pill(rr)],
            0.0,
            enabled && (resp.hovered() || primary),
            sq.max(0.0),
        );
        if primary {
            ui.painter().rect_filled(rr, rr.height() * 0.5, widgets::with_alpha(palette.accent, if !enabled { 28 } else if resp.hovered() { 96 } else { 70 }));
        }
        rr
    } else {
        let fb = if enabled { widgets::button_feedback(ui, &resp, r.center(), 24.0, palette.accent) } else { 1.0 };
        let rr = Rect::from_center_size(r.center(), r.size() * fb);
        let bg = if !enabled {
            Color32::from_white_alpha(10)
        } else if primary {
            if resp.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.14) } else { palette.accent }
        } else if resp.hovered() {
            Color32::from_white_alpha(24)
        } else {
            Color32::from_white_alpha(14)
        };
        ui.painter().rect_filled(rr, 12.0, bg);
        if !primary {
            ui.painter().rect_stroke(rr, 12.0, Stroke::new(1.0_f32, if resp.hovered() && enabled { palette.accent } else { palette.border }));
        }
        rr
    };
    let tc = if !enabled {
        palette.text_dim
    } else if primary {
        Color32::WHITE
    } else {
        palette.text_primary
    };
    ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, FontId::new(12.5, widgets::semibold()), tc);
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn glass_text_field(
    ui: &mut Ui,
    width: f32,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
    palette: &ThemePalette,
) -> bool {
    ui.label(egui::RichText::new(label).family(widgets::semibold()).size(12.0).color(palette.text_secondary));
    ui.add_space(5.0);
    let (r, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            r,
            &[crate::liquid_glass::GlassPrim::rounded(r, 12.0)],
            0.0,
            false,
            0.0,
        );
        let inp_tint = if palette.is_light() { 160 } else { 72 };
        ui.painter().rect_filled(r, 12.0, widgets::with_alpha(palette.bg_card, inp_tint));
    } else {
        ui.painter().rect_filled(r, 11.0, palette.fg_alpha(12));
        ui.painter().rect_stroke(r, 11.0, Stroke::new(1.0_f32, palette.border));
    }
    let resp = ui.put(
        r.shrink2(vec2(12.0, 7.0)),
        egui::TextEdit::singleline(value)
            .password(password)
            .hint_text(egui::RichText::new(hint).color(palette.text_dim))
            .font(FontId::proportional(13.0))
            .text_color(palette.text_primary)
            .frame(false),
    );
    resp.changed()
}

fn storage_metric_chip(ui: &mut Ui, dot: Color32, label: &str, value: &str, palette: &ThemePalette) {
    ui.horizontal(|ui| {
        let (dr, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dr.center(), 4.0, dot);
        ui.label(egui::RichText::new(format!("{}:", label)).size(12.0).color(palette.text_secondary));
        ui.label(egui::RichText::new(value).family(widgets::semibold()).size(12.0).color(palette.text_primary));
    });
}

fn row_divider(ui: &mut Ui, width: f32, palette: &ThemePalette) {
    let y = ui.cursor().min.y + 5.0;
    let col = if palette.is_liquid {
        Color32::from_rgba_unmultiplied(210, 238, 255, 24)
    } else {
        Color32::from_white_alpha(12)
    };
    ui.painter().line_segment([pos2(ui.min_rect().min.x, y), pos2(ui.min_rect().min.x + width, y)], Stroke::new(1.0_f32, col));
    ui.add_space(10.0);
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
        ui.label(egui::RichText::new(label).size(12.5).color(palette.text_primary));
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
