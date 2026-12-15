use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::collections::HashSet;
use std::sync::Arc;
use uphold_core::models::{Playlist, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon, TrackAction};

const PAD: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum LibrarySort {
    #[default]
    Default,
    Title,
    Artist,
    Album,
    Duration,
}

impl LibrarySort {
    fn label(self) -> &'static str {
        match self {
            LibrarySort::Default => "Sort",
            LibrarySort::Title => "Title",
            LibrarySort::Artist => "Artist",
            LibrarySort::Album => "Album",
            LibrarySort::Duration => "Length",
        }
    }

    fn next(self) -> Self {
        match self {
            LibrarySort::Default => LibrarySort::Title,
            LibrarySort::Title => LibrarySort::Artist,
            LibrarySort::Artist => LibrarySort::Album,
            LibrarySort::Album => LibrarySort::Duration,
            LibrarySort::Duration => LibrarySort::Default,
        }
    }
}

fn is_track_offline(track: &Track, cached_ids: Option<&HashSet<String>>) -> bool {
    if track.is_local {
        return true;
    }
    if track.local_path.as_ref().is_some_and(|p| !p.is_empty()) {
        return true;
    }
    cached_ids.is_some_and(|set| set.contains(&track.id))
}

#[allow(clippy::too_many_arguments)]
pub fn render_library_view(
    ui: &mut Ui,
    title: &str,
    palette: &ThemePalette,
    tracks: &[Track],
    playlists: &[Playlist],
    covers: &CoverManager,
    current_track_id: Option<&str>,
    is_playing: bool,
    on_play_track: &mut Option<Track>,
    on_toggle_like: &mut Option<String>,
    on_rescan_local: &mut bool,
    on_track_action: &mut Option<TrackAction>,
    active_playlist: Option<&Playlist>,
    on_select_folder: &mut bool,
    on_preload_playlist: &mut bool,
) {
    let is_local_view = title == "Local Files" || title == "Local Music";
    let display_title: String = if active_playlist.is_some() {
        title.to_string()
    } else {
        match title {
            "Liked Songs" => crate::i18n::t("Liked Songs").to_string(),
            "Recently Played" => crate::i18n::t("Recently Played").to_string(),
            "Local Files" | "Local Music" => crate::i18n::t("Local Files").to_string(),
            "All Songs" => crate::i18n::t("All Songs").to_string(),
            "Songs" => crate::i18n::t("Songs").to_string(),
            "Playlists" => crate::i18n::t("Playlists").to_string(),
            "Artists" => crate::i18n::t("Artists").to_string(),
            "Albums" => crate::i18n::t("Albums").to_string(),
            other => other.to_string(),
        }
    };
    let time = ui.input(|i| i.time);
    let full = ui.max_rect();
    let pulse = (time * 1.2).sin() as f32 * 0.12 + 0.88;
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.2, full.min.y - 60.0),
        full.width().max(600.0) * 0.55 * pulse,
        widgets::with_alpha(palette.accent, (34.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 20.0 } else { PAD };
        let w = ui.available_width() - pad * 2.0;
        ui.add_space(if compact { 20.0 } else { 30.0 });

        let total: f64 = tracks.iter().map(|t| t.duration).sum();
        let mins = (total / 60.0).round() as u64;

        let cached_ids: Option<Arc<HashSet<String>>> = ui
            .ctx()
            .data(|d| d.get_temp(egui::Id::new("uphold_cached_track_ids")));
        let all_offline = !tracks.is_empty()
            && tracks.iter().all(|t| is_track_offline(t, cached_ids.as_deref()));

        let filter_state_id = ui.id().with((
            "lib_filter_state",
            title,
            active_playlist.map(|p| p.id.as_str()).unwrap_or(""),
        ));
        let (mut search_open, mut search_query, mut sort_mode) = ui.ctx().data_mut(|d| {
            d.get_temp::<(bool, String, LibrarySort)>(filter_state_id)
                .unwrap_or((false, String::new(), LibrarySort::Default))
        });
        let search_input_id = filter_state_id.with("input");
        let search_open_t = ui.ctx().animate_bool_with_time(
            filter_state_id.with("open_t"),
            search_open,
            0.20,
        );
        let mut just_opened_search = false;

        if compact {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    if let Some(pl) = active_playlist {
                        ui.horizontal(|ui| {
                            let (art_r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                            let custom_key = format!("playlist:{}", pl.id);
                            let collage = covers.collage_for_tracks(&pl.tracks);
                            if let Some(tex) = covers.get(&custom_key) {
                                widgets::artwork(ui, art_r, Some(tex), 12.0, palette.bg_card);
                            } else if !collage.is_empty() {
                                widgets::artwork_collage(ui, art_r, &collage, 12.0, palette.bg_card);
                            } else {
                                widgets::artwork(ui, art_r, None, 12.0, palette.bg_card);
                            }
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.add_space(10.0);
                                ui.label(egui::RichText::new(&display_title).family(widgets::bold()).size(24.0).color(palette.text_primary));
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("{} songs  ·  {} min", tracks.len(), mins)).size(13.0).color(palette.text_secondary));
                                    if all_offline {
                                        let (cr, cresp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                        widgets::paint_icon(ui.painter(), Rect::from_center_size(cr.center(), vec2(12.0, 12.0)), Icon::Check, palette.accent);
                                        cresp.on_hover_text("songs are downloaded and playable offline");
                                    }
                                });
                            });
                        });
                    } else {
                        ui.label(egui::RichText::new(&display_title).family(widgets::bold()).size(26.0).color(palette.text_primary));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("{} songs  ·  {} min", tracks.len(), mins)).size(13.0).color(palette.text_secondary));
                            if all_offline {
                                let (cr, cresp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                widgets::paint_icon(ui.painter(), Rect::from_center_size(cr.center(), vec2(12.0, 12.0)), Icon::Check, palette.accent);
                                cresp.on_hover_text("songs are downloaded and playable offline");
                            }
                        });
                    }
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let (play_rect, play) = ui.allocate_exact_size(vec2(104.0, 36.0), Sense::click());
                        let p_fb = widgets::button_feedback(ui, &play, play_rect.center(), 32.0, Color32::WHITE);
                        let dp = Rect::from_center_size(play_rect.center(), play_rect.size() * p_fb);
                        ui.painter().rect_filled(dp, dp.height() * 0.5, if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent });
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dp.min.x + 28.0 * p_fb, dp.center().y), vec2(12.0, 12.0) * p_fb), Icon::Play, Color32::WHITE);
                        ui.painter().text(pos2(dp.min.x + 44.0 * p_fb, dp.center().y), Align2::LEFT_CENTER, crate::i18n::t("Play"), FontId::new(13.5 * p_fb, widgets::semibold()), Color32::WHITE);
                        if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_play_track = tracks.first().cloned();
                        }
                        if active_playlist.is_some() && !tracks.is_empty() {
                            let (pre_rect, pre) = ui.allocate_exact_size(vec2(114.0, 36.0), Sense::click());
                            let pr_fb = widgets::button_feedback(ui, &pre, pre_rect.center(), 32.0, palette.accent);
                            let dpr = Rect::from_center_size(pre_rect.center(), pre_rect.size() * pr_fb);
                            ui.painter().rect_filled(dpr, dpr.height() * 0.5, palette.bg_surface);
                            ui.painter().rect_stroke(dpr, dpr.height() * 0.5, Stroke::new(1.0_f32, if pre.hovered() { palette.accent } else { palette.border }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dpr.min.x + 22.0 * pr_fb, dpr.center().y), vec2(13.0, 13.0) * pr_fb), Icon::Disc, palette.text_primary);
                            ui.painter().text(pos2(dpr.min.x + 38.0 * pr_fb, dpr.center().y), Align2::LEFT_CENTER, crate::i18n::t("Preload"), FontId::new(13.0 * pr_fb, widgets::semibold()), palette.text_primary);
                            if pre.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_preload_playlist = true;
                            }
                        }
                        if is_local_view {
                            let (sel_rect, sel) = ui.allocate_exact_size(vec2(128.0, 36.0), Sense::click());
                            let sf_fb = widgets::button_feedback(ui, &sel, sel_rect.center(), 34.0, palette.accent);
                            let dsf = Rect::from_center_size(sel_rect.center(), sel_rect.size() * sf_fb);
                            ui.painter().rect_filled(dsf, dsf.height() * 0.5, palette.bg_surface);
                            ui.painter().rect_stroke(dsf, dsf.height() * 0.5, Stroke::new(1.0_f32, if sel.hovered() { palette.accent } else { palette.border }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dsf.min.x + 22.0 * sf_fb, dsf.center().y), vec2(14.0, 14.0) * sf_fb), Icon::Folder, palette.text_primary);
                            ui.painter().text(pos2(dsf.min.x + 38.0 * sf_fb, dsf.center().y), Align2::LEFT_CENTER, crate::i18n::t("Select folder"), FontId::new(13.0 * sf_fb, widgets::semibold()), palette.text_primary);
                            if sel.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_select_folder = true;
                            }
                            let (scan_rect, scan) = ui.allocate_exact_size(vec2(126.0, 36.0), Sense::click());
                            let s_fb = widgets::button_feedback(ui, &scan, scan_rect.center(), 34.0, palette.accent);
                            let ds = Rect::from_center_size(scan_rect.center(), scan_rect.size() * s_fb);
                            ui.painter().rect_filled(ds, ds.height() * 0.5, palette.bg_surface);
                            ui.painter().rect_stroke(ds, ds.height() * 0.5, Stroke::new(1.0_f32, if scan.hovered() { palette.accent } else { palette.border }));
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ds.min.x + 22.0 * s_fb, ds.center().y), vec2(14.0, 14.0) * s_fb), Icon::Folder, palette.text_primary);
                            ui.painter().text(pos2(ds.min.x + 38.0 * s_fb, ds.center().y), Align2::LEFT_CENTER, crate::i18n::t("Rescan files"), FontId::new(13.0 * s_fb, widgets::semibold()), palette.text_primary);
                            if scan.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_rescan_local = true;
                            }
                        }
                        if !tracks.is_empty() {
                            let sort_active = sort_mode != LibrarySort::Default;
                            let (sr, sresp) = ui.allocate_exact_size(vec2(72.0, 36.0), Sense::click());
                            let s_fb = widgets::button_feedback(ui, &sresp, sr.center(), 24.0, palette.accent);
                            let dsr = Rect::from_center_size(sr.center(), sr.size() * s_fb);
                            if palette.is_liquid {
                                crate::liquid_glass::paint_liquid_group(
                                    ui.painter(),
                                    dsr,
                                    &[crate::liquid_glass::GlassPrim::pill(dsr)],
                                    0.0,
                                    sresp.hovered() || sort_active,
                                    if sresp.is_pointer_button_down_on() { 0.8 } else { 0.0 },
                                );
                                if sort_active {
                                    ui.painter().rect_filled(dsr, dsr.height() * 0.5, widgets::with_alpha(palette.accent, 36));
                                }
                            } else {
                                ui.painter().rect_filled(dsr, 18.0, palette.bg_surface);
                                ui.painter().rect_stroke(dsr, 18.0, Stroke::new(1.0_f32, if sort_active || sresp.hovered() { palette.accent } else { palette.border }));
                            }
                            ui.painter().text(dsr.center(), Align2::CENTER_CENTER, sort_mode.label(), FontId::new(12.5 * s_fb, widgets::semibold()), if sort_active { palette.accent } else { palette.text_primary });
                            if sresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click to cycle sort order").clicked() {
                                sort_mode = sort_mode.next();
                            }

                            let bar_w = 36.0 + (184.0 * search_open_t);
                            let (sbr, sbresp) = ui.allocate_exact_size(vec2(bar_w, 36.0), if search_open { Sense::hover() } else { Sense::click() });
                            if palette.is_liquid {
                                crate::liquid_glass::paint_liquid_group(
                                    ui.painter(),
                                    sbr,
                                    &[crate::liquid_glass::GlassPrim::pill(sbr)],
                                    0.0,
                                    search_open || sbresp.hovered(),
                                    0.0,
                                );
                            } else {
                                ui.painter().rect_filled(sbr, 18.0, if search_open { palette.bg_base } else { palette.bg_surface });
                                ui.painter().rect_stroke(sbr, 18.0, Stroke::new(1.0_f32, if search_open || sbresp.hovered() { palette.accent } else { palette.border }));
                            }
                            let icon_c = pos2(sbr.min.x + 18.0, sbr.center().y);
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(icon_c, vec2(14.0, 14.0)), Icon::Search, if search_open { palette.accent } else { palette.text_secondary });
                            if !search_open && sbresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Filter songs").clicked() {
                                search_open = true;
                                just_opened_search = true;
                            }
                            if search_open_t > 0.35 {
                                let edit_rect = Rect::from_min_max(pos2(sbr.min.x + 32.0, sbr.min.y + 4.0), pos2(sbr.max.x - 28.0, sbr.max.y - 4.0));
                                let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
                                let te = edit_ui.add(
                                    egui::TextEdit::singleline(&mut search_query)
                                        .id(search_input_id)
                                        .frame(false)
                                        .hint_text("Filter songs...")
                                        .desired_width(edit_rect.width().max(40.0)),
                                );
                                if just_opened_search {
                                    te.request_focus();
                                }
                                if te.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    search_query.clear();
                                    search_open = false;
                                }
                                let close_r = Rect::from_center_size(pos2(sbr.max.x - 16.0, sbr.center().y), vec2(22.0, 22.0));
                                let close_resp = ui.interact(close_r, filter_state_id.with("close_c"), Sense::click());
                                widgets::paint_icon(ui.painter(), Rect::from_center_size(close_r.center(), vec2(10.0, 10.0)), Icon::Close, if close_resp.hovered() { palette.text_primary } else { palette.text_dim });
                                if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    search_query.clear();
                                    search_open = false;
                                }
                            }
                        }
                    });
                });
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let header_h = if active_playlist.is_some() { 92.0 } else { 64.0 };
                let (rect, _) = ui.allocate_exact_size(vec2(w, header_h), Sense::hover());
                let text_x = if let Some(pl) = active_playlist {
                    let art_r = Rect::from_min_size(rect.min, vec2(88.0, 88.0));
                    let custom_key = format!("playlist:{}", pl.id);
                    let collage = covers.collage_for_tracks(&pl.tracks);
                    if let Some(tex) = covers.get(&custom_key) {
                        widgets::artwork(ui, art_r, Some(tex), 14.0, palette.bg_card);
                    } else if !collage.is_empty() {
                        widgets::artwork_collage(ui, art_r, &collage, 14.0, palette.bg_card);
                    } else {
                        widgets::artwork(ui, art_r, None, 14.0, palette.bg_card);
                    }
                    rect.min.x + 108.0
                } else {
                    rect.min.x
                };

                let title_y = if active_playlist.is_some() { rect.min.y + 30.0 } else { rect.min.y + 18.0 };
                let stats_y = if active_playlist.is_some() { rect.min.y + 62.0 } else { rect.min.y + 50.0 };
                let stats_str = format!("{} songs  ·  {} min", tracks.len(), mins);
                let stats_w = {
                    let painter = ui.painter();
                    painter.text(pos2(text_x, title_y), Align2::LEFT_CENTER, &display_title, FontId::new(30.0, widgets::bold()), palette.text_primary);
                    let galley = painter.layout_no_wrap(stats_str.clone(), FontId::proportional(13.5), palette.text_secondary);
                    let sw = galley.size().x;
                    painter.text(pos2(text_x, stats_y), Align2::LEFT_CENTER, stats_str, FontId::proportional(13.5), palette.text_secondary);
                    sw
                };
                if all_offline {
                    let chk_r = Rect::from_center_size(pos2(text_x + stats_w + 14.0, stats_y), vec2(18.0, 18.0));
                    let chk_resp = ui.interact(chk_r, filter_state_id.with("hdr_off_chk"), Sense::hover());
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(chk_r.center(), vec2(12.0, 12.0)), Icon::Check, palette.accent);
                    chk_resp.on_hover_text("songs are downloaded and playable offline");
                }

                let btn_y = rect.center().y - 19.0;
                let mut right_cursor = rect.max.x;

                if is_local_view {
                    let scan_rect = Rect::from_min_size(pos2(right_cursor - 136.0, btn_y), vec2(136.0, 38.0));
                    right_cursor = scan_rect.min.x - 10.0;
                    let scan = ui.interact(scan_rect, ui.id().with("lib_scan"), Sense::click());
                    let s_fb = widgets::button_feedback(ui, &scan, scan_rect.center(), 36.0, palette.accent);
                    let ds = Rect::from_center_size(scan_rect.center(), scan_rect.size() * s_fb);
                    ui.painter().rect_filled(ds, ds.height() * 0.5, palette.bg_surface);
                    ui.painter().rect_stroke(ds, ds.height() * 0.5, Stroke::new(1.0_f32, if scan.hovered() { palette.accent } else { palette.border }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ds.min.x + 26.0 * s_fb, ds.center().y), vec2(15.0, 15.0) * s_fb), Icon::Folder, palette.text_primary);
                    ui.painter().text(pos2(ds.min.x + 42.0 * s_fb, ds.center().y), Align2::LEFT_CENTER, crate::i18n::t("Rescan files"), FontId::new(13.5 * s_fb, widgets::semibold()), palette.text_primary);
                    if scan.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_rescan_local = true;
                    }

                    let sel_rect = Rect::from_min_size(pos2(right_cursor - 138.0, btn_y), vec2(138.0, 38.0));
                    right_cursor = sel_rect.min.x - 10.0;
                    let sel = ui.interact(sel_rect, ui.id().with("lib_select_folder"), Sense::click());
                    let sf_fb = widgets::button_feedback(ui, &sel, sel_rect.center(), 36.0, palette.accent);
                    let dsf = Rect::from_center_size(sel_rect.center(), sel_rect.size() * sf_fb);
                    ui.painter().rect_filled(dsf, dsf.height() * 0.5, palette.bg_surface);
                    ui.painter().rect_stroke(dsf, dsf.height() * 0.5, Stroke::new(1.0_f32, if sel.hovered() { palette.accent } else { palette.border }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dsf.min.x + 24.0 * sf_fb, dsf.center().y), vec2(15.0, 15.0) * sf_fb), Icon::Folder, palette.text_primary);
                    ui.painter().text(pos2(dsf.min.x + 40.0 * sf_fb, dsf.center().y), Align2::LEFT_CENTER, crate::i18n::t("Select folder"), FontId::new(13.5 * sf_fb, widgets::semibold()), palette.text_primary);
                    if sel.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_select_folder = true;
                    }
                } else if active_playlist.is_some() && !tracks.is_empty() {
                    let pre_rect = Rect::from_min_size(pos2(right_cursor - 120.0, btn_y), vec2(120.0, 38.0));
                    right_cursor = pre_rect.min.x - 10.0;
                    let pre = ui.interact(pre_rect, ui.id().with("lib_preload"), Sense::click());
                    let pr_fb = widgets::button_feedback(ui, &pre, pre_rect.center(), 36.0, palette.accent);
                    let dpr = Rect::from_center_size(pre_rect.center(), pre_rect.size() * pr_fb);
                    ui.painter().rect_filled(dpr, dpr.height() * 0.5, palette.bg_surface);
                    ui.painter().rect_stroke(dpr, dpr.height() * 0.5, Stroke::new(1.0_f32, if pre.hovered() { palette.accent } else { palette.border }));
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dpr.min.x + 24.0 * pr_fb, dpr.center().y), vec2(14.0, 14.0) * pr_fb), Icon::Disc, palette.text_primary);
                    ui.painter().text(pos2(dpr.min.x + 40.0 * pr_fb, dpr.center().y), Align2::LEFT_CENTER, crate::i18n::t("Preload"), FontId::new(13.5 * pr_fb, widgets::semibold()), palette.text_primary);
                    if pre.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_preload_playlist = true;
                    }
                }

                let play_rect = Rect::from_min_size(pos2(right_cursor - 112.0, btn_y), vec2(112.0, 38.0));
                right_cursor = play_rect.min.x - 10.0;
                let play = ui.interact(play_rect, ui.id().with("lib_play"), Sense::click());
                let p_fb = widgets::button_feedback(ui, &play, play_rect.center(), 34.0, Color32::WHITE);
                let dp = if palette.is_liquid {
                    let sq = crate::liquid_glass::spring_squash(ui, play.id.with("lg_sq"), play.is_pointer_button_down_on(), play.hovered());
                    let r = crate::liquid_glass::squash_rect(play_rect, sq);
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        r,
                        &[crate::liquid_glass::GlassPrim::pill(r)],
                        0.0,
                        play.hovered(),
                        sq.max(0.0),
                    );
                    ui.painter().rect_filled(r, r.height() * 0.5, widgets::with_alpha(palette.accent, if play.hovered() { 96 } else { 70 }));
                    r
                } else {
                    let r = Rect::from_center_size(play_rect.center(), play_rect.size() * p_fb);
                    ui.painter().rect_filled(r, r.height() * 0.5, if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent });
                    r
                };
                widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dp.min.x + 30.0 * p_fb, dp.center().y), vec2(12.0, 12.0) * p_fb), Icon::Play, Color32::WHITE);
                ui.painter().text(pos2(dp.min.x + 46.0 * p_fb, dp.center().y), Align2::LEFT_CENTER, crate::i18n::t("Play"), FontId::new(14.0 * p_fb, widgets::semibold()), Color32::WHITE);
                if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = tracks.first().cloned();
                }

                if !tracks.is_empty() {
                    let sort_active = sort_mode != LibrarySort::Default;
                    let sort_rect = Rect::from_min_size(pos2(right_cursor - 74.0, btn_y), vec2(74.0, 38.0));
                    right_cursor = sort_rect.min.x - 10.0;
                    let sort_resp = ui.interact(sort_rect, filter_state_id.with("sort_btn"), Sense::click());
                    let s_fb = widgets::button_feedback(ui, &sort_resp, sort_rect.center(), 28.0, palette.accent);
                    let ds = if palette.is_liquid {
                        let sq = crate::liquid_glass::spring_squash(ui, sort_resp.id.with("lg_sq"), sort_resp.is_pointer_button_down_on(), sort_resp.hovered());
                        let r = crate::liquid_glass::squash_rect(sort_rect, sq);
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            r,
                            &[crate::liquid_glass::GlassPrim::pill(r)],
                            0.0,
                            sort_resp.hovered() || sort_active,
                            sq.max(0.0),
                        );
                        if sort_active {
                            ui.painter().rect_filled(r, r.height() * 0.5, widgets::with_alpha(palette.accent, 34));
                        }
                        r
                    } else {
                        let r = Rect::from_center_size(sort_rect.center(), sort_rect.size() * s_fb);
                        ui.painter().rect_filled(r, r.height() * 0.5, palette.bg_surface);
                        ui.painter().rect_stroke(r, r.height() * 0.5, Stroke::new(1.0_f32, if sort_active || sort_resp.hovered() { palette.accent } else { palette.border }));
                        r
                    };
                    ui.painter().text(ds.center(), Align2::CENTER_CENTER, sort_mode.label(), FontId::new(13.0 * s_fb, widgets::semibold()), if sort_active { palette.accent } else { palette.text_primary });
                    if sort_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click to sort (Default / Title / Artist / Album / Length)").clicked() {
                        sort_mode = sort_mode.next();
                    }

                    let bar_w = 38.0 + (176.0 * search_open_t);
                    let sb_rect = Rect::from_min_size(pos2(right_cursor - bar_w, btn_y), vec2(bar_w, 38.0));
                    let sb_resp = ui.interact(sb_rect, filter_state_id.with("search_btn"), if search_open { Sense::hover() } else { Sense::click() });
                    if palette.is_liquid {
                        let sq = crate::liquid_glass::spring_squash(ui, sb_resp.id.with("lg_sq"), sb_resp.is_pointer_button_down_on(), sb_resp.hovered());
                        let r = if search_open { sb_rect } else { crate::liquid_glass::squash_rect(sb_rect, sq) };
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            r,
                            &[crate::liquid_glass::GlassPrim::pill(r)],
                            0.0,
                            search_open || sb_resp.hovered(),
                            if search_open { 0.0 } else { sq.max(0.0) },
                        );
                    } else {
                        ui.painter().rect_filled(sb_rect, 19.0, if search_open { palette.bg_base } else { palette.bg_surface });
                        ui.painter().rect_stroke(sb_rect, 19.0, Stroke::new(1.0_f32, if search_open || sb_resp.hovered() { palette.accent } else { palette.border }));
                    }
                    let icon_c = pos2(sb_rect.min.x + 19.0, sb_rect.center().y);
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(icon_c, vec2(15.0, 15.0)), Icon::Search, if search_open { palette.accent } else { palette.text_secondary });
                    if !search_open && sb_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Filter songs").clicked() {
                        search_open = true;
                        just_opened_search = true;
                    }
                    if search_open_t > 0.35 {
                        let edit_rect = Rect::from_min_max(pos2(sb_rect.min.x + 34.0, sb_rect.min.y + 5.0), pos2(sb_rect.max.x - 30.0, sb_rect.max.y - 5.0));
                        let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
                        let te = edit_ui.add(
                            egui::TextEdit::singleline(&mut search_query)
                                .id(search_input_id)
                                .frame(false)
                                .hint_text("Filter songs...")
                                .desired_width(edit_rect.width().max(40.0)),
                        );
                        if just_opened_search {
                            te.request_focus();
                        }
                        if te.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            search_query.clear();
                            search_open = false;
                        }
                        let close_r = Rect::from_center_size(pos2(sb_rect.max.x - 16.0, sb_rect.center().y), vec2(22.0, 22.0));
                        let close_resp = ui.interact(close_r, filter_state_id.with("close_d"), Sense::click());
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(close_r.center(), vec2(10.0, 10.0)), Icon::Close, if close_resp.hovered() { palette.text_primary } else { palette.text_dim });
                        if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            search_query.clear();
                            search_open = false;
                        }
                    }
                }
            });
        }

        ui.ctx().data_mut(|d| {
            d.insert_temp(filter_state_id, (search_open, search_query.clone(), sort_mode));
        });

        let q_lower = search_query.trim().to_lowercase();
        let is_filtered_or_sorted = !q_lower.is_empty() || sort_mode != LibrarySort::Default;
        let mut display_tracks: Vec<&Track> = if q_lower.is_empty() {
            tracks.iter().collect()
        } else {
            tracks
                .iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&q_lower)
                        || t.artist.to_lowercase().contains(&q_lower)
                        || t.album.as_deref().unwrap_or("").to_lowercase().contains(&q_lower)
                })
                .collect()
        };
        match sort_mode {
            LibrarySort::Default => {}
            LibrarySort::Title => display_tracks.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
            LibrarySort::Artist => display_tracks.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase())),
            LibrarySort::Album => display_tracks.sort_by(|a, b| {
                a.album.as_deref().unwrap_or("").to_lowercase().cmp(&b.album.as_deref().unwrap_or("").to_lowercase())
            }),
            LibrarySort::Duration => display_tracks.sort_by(|a, b| {
                a.duration.partial_cmp(&b.duration).unwrap_or(std::cmp::Ordering::Equal)
            }),
        }

        ui.add_space(if compact { 16.0 } else { 22.0 });

        let num_w = if compact { 28.0 } else { 36.0 };
        let art_w = 40.0;
        let right_w = if compact { 128.0 } else { 150.0 };
        let flex = (w - num_w - art_w - right_w - 28.0).max(120.0);
        let title_w = if compact { flex } else { flex * 0.55 };
        let album_w = if compact { 0.0 } else { flex * 0.45 - 16.0 };
        let x_num = pad + 8.0;
        let x_art = x_num + num_w;
        let x_title = x_art + art_w + 12.0;
        let x_album = x_title + title_w + 16.0;

        if !compact {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                let painter = ui.painter();
                let y = rect.center().y;
                let ox = rect.min.x - pad;
                let f = FontId::new(11.5, widgets::semibold());
                painter.text(pos2(ox + x_num, y), Align2::LEFT_CENTER, "#", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_title, y), Align2::LEFT_CENTER, "TITLE", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_album, y), Align2::LEFT_CENTER, "ALBUM", f.clone(), palette.text_dim);
                widgets::paint_icon(painter, Rect::from_center_size(pos2(rect.max.x - 24.0, y), vec2(13.0, 13.0)), Icon::Clock, palette.text_dim);
                painter.line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)], Stroke::new(1.0_f32, palette.border));
            });
            ui.add_space(if palette.is_liquid { 12.0 } else { 6.0 });
        }

        if tracks.is_empty() {
            let (empty_title, empty_desc) = match title {
                "Liked Songs" => (
                    "No liked songs yet",
                    "Click the heart icon on any track or in the player bar to save favorites here.",
                ),
                "Recently Played" => (
                    "Nothing played yet",
                    "Any track you play from Search, Explore, or your library shows up here automatically.",
                ),
                "Local Files" => (
                    "No local audio files found",
                    "Click Rescan files above to index MP3, FLAC, WAV, OGG, or M4A tracks from your music folder.",
                ),
                "Playlists" => (
                    "No playlists created yet",
                    "Click + next to Playlists in the sidebar, or import a playlist from Transfer.",
                ),
                "Artists" => (
                    "No artists in your library yet",
                    "Play, like, or import tracks to see your saved artists organized here.",
                ),
                _ => (
                    "This playlist is empty",
                    "Right-click any song in Search or Explore and choose Add to playlist to populate it.",
                ),
            };
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t(empty_title)).family(widgets::semibold()).size(17.0).color(palette.text_primary));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(crate::i18n::t(empty_desc)).size(13.5).color(palette.text_secondary));
            });
        }

        if !tracks.is_empty() && display_tracks.is_empty() {
            ui.add_space(36.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("No matching songs")).family(widgets::semibold()).size(16.0).color(palette.text_primary));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("{} \"{}\"", crate::i18n::t("No matching songs"), search_query.trim())).size(13.0).color(palette.text_secondary));
            });
        }

        let can_reorder = active_playlist.is_some() && display_tracks.len() > 1 && !is_filtered_or_sorted;
        let drag_idx_id = ui.id().with("pl_drag_from_idx");
        let hold_state_id = ui.id().with("pl_hold_state");
        let mut drag_from: Option<usize> = if can_reorder {
            ui.ctx().data_mut(|d| d.get_temp::<Option<usize>>(drag_idx_id).flatten())
        } else {
            None
        };
        let mut hold_state: Option<(usize, f64, egui::Pos2)> = if can_reorder {
            ui.ctx().data_mut(|d| d.get_temp::<Option<(usize, f64, egui::Pos2)>>(hold_state_id).flatten())
        } else {
            None
        };
        let mut drop_target: Option<usize> = None;
        let mut suppress_click = drag_from.is_some();

        let row_h = if compact {
            if widgets::is_compact_mode() { 54.0 } else { 64.0 }
        } else if widgets::is_compact_mode() {
            46.0
        } else if palette.is_liquid {
            60.0
        } else {
            56.0
        };
        let row_gap = if palette.is_liquid { 8.0 } else { 2.0 };
        let list_key = ui.id().with((
            "lib_prog_load",
            title,
            active_playlist.map(|p| p.id.as_str()).unwrap_or(""),
            display_tracks.len(),
        ));
        let (mut loaded_count, mut last_bump_t) = ui.ctx().data_mut(|d| {
            d.get_temp::<(usize, f64)>(list_key)
                .unwrap_or((16usize.min(display_tracks.len()), time))
        });
        let mut max_visible_idx: usize = 0;
        let mut visible_need_covers: Vec<Track> = Vec::new();
        let clip_rect = ui.clip_rect();

        for (idx, track) in display_tracks.iter().copied().enumerate() {
            let cur_y = ui.cursor().min.y;
            let is_dragged_row = drag_from == Some(idx);
            if !is_dragged_row && (cur_y + row_h < clip_rect.min.y - row_h * 2.5 || cur_y > clip_rect.max.y + row_h * 2.5) {
                ui.allocate_space(vec2(w + pad, row_h + row_gap));
                continue;
            }
            max_visible_idx = max_visible_idx.max(idx);

            if idx >= loaded_count {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, _) = ui.allocate_exact_size(vec2(w, row_h), Sense::hover());
                    let ox = rect.min.x - pad;
                    let y = rect.center().y;
                    let wave = ((time * 3.4 - (idx as f64) * 0.25).sin() * 0.5 + 0.5) as f32;
                    let skel_a = (16.0 + 18.0 * wave) as u8;
                    let skel_col = Color32::from_white_alpha(skel_a);
                    let skel_dim = Color32::from_white_alpha((skel_a as f32 * 0.65) as u8);

                    let art_sz = if compact { 46.0 } else { 42.0 };
                    let art = Rect::from_center_size(pos2(ox + x_art + art_w / 2.0, y), vec2(art_sz, art_sz));
                    ui.painter().rect_filled(art, if compact { 8.0 } else { 7.0 }, skel_col);

                    let t_w = (title_w * (0.48 + ((idx % 4) as f32) * 0.1)).min(title_w);
                    let a_w = (title_w * (0.28 + ((idx % 3) as f32) * 0.08)).min(title_w);
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(ox + x_title, y - 14.0), vec2(t_w, 12.0)),
                        6.0,
                        skel_col,
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(ox + x_title, y + 4.0), vec2(a_w, 10.0)),
                        5.0,
                        skel_dim,
                    );
                    if !compact {
                        ui.painter().rect_filled(
                            Rect::from_min_size(pos2(ox + x_album, y - 5.0), vec2((album_w * 0.55).max(40.0), 10.0)),
                            5.0,
                            skel_dim,
                        );
                    }
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(rect.max.x - 42.0, y - 5.0), vec2(30.0, 10.0)),
                        5.0,
                        skel_dim,
                    );
                });
                ui.add_space(row_gap);
                continue;
            }

            let cover_tex = covers.get_for_track(track);
            if cover_tex.is_none() && visible_need_covers.len() < 16 {
                visible_need_covers.push(track.clone());
            }

            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
                let ox = rect.min.x - pad;
                let y = rect.center().y;
                let hovered = resp.hovered();
                let is_current = current_track_id.map_or(false, |id| id == track.id);

                if can_reorder {
                    if drag_from.is_none() && resp.is_pointer_button_down_on() {
                        if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                            match hold_state {
                                Some((h_idx, start_t, start_pos)) if h_idx == idx => {
                                    if ptr.distance(start_pos) > 10.0 {
                                        hold_state = None;
                                    } else if time - start_t >= 0.5 {
                                        drag_from = Some(idx);
                                        hold_state = None;
                                        suppress_click = true;
                                        ui.ctx().data_mut(|d| d.insert_temp(drag_idx_id, drag_from));
                                    } else {
                                        ui.ctx().request_repaint();
                                    }
                                }
                                _ => {
                                    hold_state = Some((idx, time, ptr));
                                    ui.ctx().request_repaint();
                                }
                            }
                            ui.ctx().data_mut(|d| d.insert_temp(hold_state_id, hold_state));
                        }
                    }
                    if let Some(from) = drag_from {
                        if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                            if ptr.y >= rect.min.y && ptr.y <= rect.max.y {
                                drop_target = Some(idx);
                                if from != idx {
                                    let line_y = if idx < from { rect.min.y } else { rect.max.y };
                                    ui.painter().line_segment(
                                        [pos2(rect.min.x + 8.0, line_y), pos2(rect.max.x - 8.0, line_y)],
                                        Stroke::new(2.5_f32, palette.accent),
                                    );
                                }
                            }
                        }
                        if from == idx {
                            ui.painter().rect_filled(
                                rect,
                                if palette.is_liquid { 14.0 } else { 10.0 },
                                widgets::with_alpha(palette.accent, 28),
                            );
                            ui.painter().rect_stroke(
                                rect,
                                if palette.is_liquid { 14.0 } else { 10.0 },
                                Stroke::new(1.5_f32, widgets::with_alpha(palette.accent, 200)),
                            );
                        }
                    }
                }

                if is_current {
                    if palette.is_liquid {
                        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("row_sq"), resp.is_pointer_button_down_on(), hovered);
                        let dr = crate::liquid_glass::squash_rect(rect, sq);
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            dr,
                            &[crate::liquid_glass::GlassPrim::rounded(dr, 16.0)],
                            0.0,
                            true,
                            sq.max(0.0),
                        );
                        ui.painter().rect_filled(dr, 16.0, widgets::with_alpha(palette.accent, 22));
                    } else {
                        widgets::glass_surface(
                            ui.painter(),
                            rect,
                            10.0,
                            true,
                            false,
                            widgets::with_alpha(palette.accent, 24),
                            widgets::with_alpha(palette.accent, 64),
                        );
                    }
                    let bar = Rect::from_min_max(pos2(rect.min.x + 2.0, rect.min.y + 12.0), pos2(rect.min.x + 5.0, rect.max.y - 12.0));
                    ui.painter().rect_filled(bar, 2.0, palette.accent);
                } else if hovered {
                    if palette.is_liquid {
                        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("row_sq"), resp.is_pointer_button_down_on(), true);
                        let dr = crate::liquid_glass::squash_rect(rect, sq);
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            dr,
                            &[crate::liquid_glass::GlassPrim::rounded(dr, 16.0)],
                            0.0,
                            true,
                            sq.max(0.0),
                        );
                    } else {
                        widgets::glass_surface(
                            ui.painter(),
                            rect,
                            10.0,
                            true,
                            false,
                            Color32::from_white_alpha(10),
                            Color32::TRANSPARENT,
                        );
                    }
                } else if palette.is_liquid {
                    ui.painter().rect_filled(rect, 16.0, Color32::from_rgba_unmultiplied(12, 18, 36, 76));
                    ui.painter().rect_stroke(rect, 16.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(210, 236, 255, 28)));
                }

                if hovered {
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 5.0, y), vec2(11.0, 11.0)), Icon::Play, palette.text_primary);
                } else if is_current {
                    widgets::animated_equalizer(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 6.0, y), vec2(14.0, 14.0)), palette.accent, is_playing, time);
                } else {
                    ui.painter().text(pos2(ox + x_num, y), Align2::LEFT_CENTER, (idx + 1).to_string(), FontId::proportional(13.0), palette.text_dim);
                }

                let art_sz = if compact { 46.0 } else { 42.0 };
                let art = Rect::from_center_size(pos2(ox + x_art + art_w / 2.0, y), vec2(art_sz, art_sz));
                if cover_tex.is_some() {
                    widgets::artwork(ui, art, cover_tex, if compact { 8.0 } else { 7.0 }, palette.bg_card);
                } else {
                    let wave = ((time * 3.4 - (idx as f64) * 0.25).sin() * 0.5 + 0.5) as f32;
                    let skel_col = Color32::from_white_alpha((18.0 + 18.0 * wave) as u8);
                    ui.painter().rect_filled(art, if compact { 8.0 } else { 7.0 }, skel_col);
                }

                let painter = ui.painter();
                let title_col = if is_current { palette.accent } else { palette.text_primary };
                widgets::text_fit(painter, pos2(ox + x_title, y - 18.0), title_w, &track.title, FontId::new(14.0, widgets::semibold()), title_col);
                widgets::text_fit(painter, pos2(ox + x_title, y + 1.0), title_w, &track.artist, FontId::proportional(12.5), palette.text_secondary);
                if !compact {
                    widgets::text_fit(painter, pos2(ox + x_album, y - 9.0), album_w, track.album.as_deref().unwrap_or("—"), FontId::proportional(13.0), palette.text_secondary);
                }

                let mins = track.duration as u64 / 60;
                let secs = track.duration as u64 % 60;
                painter.text(
                    pos2(rect.max.x - 12.0, y),
                    Align2::RIGHT_CENTER,
                    format!("{}:{:02}", mins, secs),
                    FontId::proportional(13.0),
                    if is_current { palette.text_primary } else { palette.text_dim },
                );

                let active_pl_id = active_playlist.map(|p| p.id.as_str());
                let dots_c = pos2(rect.max.x - 62.0, y);
                let dots_clicked = widgets::track_dots_button_in_playlist(
                    ui,
                    dots_c,
                    ui.id().with(("lib_dots", idx)),
                    hovered,
                    compact,
                    palette.text_dim,
                    palette.text_primary,
                    track,
                    playlists,
                    active_pl_id,
                    on_track_action,
                );

                let heart_c = pos2(rect.max.x - 94.0, y);
                let heart_rect = Rect::from_center_size(heart_c, vec2(30.0, 30.0));
                let heart = ui.interact(heart_rect, ui.id().with(("lib_heart", idx)), Sense::click());
                let h_fb = widgets::button_feedback(ui, &heart, heart_c, 18.0, palette.accent);
                if track.liked || hovered || heart.hovered() || compact {
                    if heart.hovered() {
                        ui.painter().circle_filled(heart_c, 14.0 * h_fb, Color32::from_white_alpha(18));
                    }
                    let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                    let col = if track.liked { palette.accent } else if heart.hovered() { palette.text_primary } else { palette.text_dim };
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(heart_c, vec2(15.0, 15.0) * h_fb), icon, col);
                }
                if is_track_offline(track, cached_ids.as_deref()) {
                    let chk_c = pos2(rect.max.x - 122.0, y);
                    let chk_r = Rect::from_center_size(chk_c, vec2(20.0, 20.0));
                    let chk_resp = ui.interact(chk_r, ui.id().with(("lib_off_chk", idx)), Sense::hover());
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(chk_c, vec2(11.5, 11.5)),
                        Icon::Check,
                        widgets::with_alpha(palette.accent, if chk_resp.hovered() { 255 } else { 195 }),
                    );
                    chk_resp.on_hover_text("songs are downloaded and playable offline");
                }
                widgets::track_context_menu_in_playlist(&resp, track, playlists, active_pl_id, on_track_action);
                if heart.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_toggle_like = Some(track.id.clone());
                } else if !dots_clicked && !suppress_click && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = Some(track.clone());
                }
            });
            ui.add_space(row_gap);
        }

        if loaded_count < display_tracks.len() && max_visible_idx + 6 >= loaded_count {
            if time - last_bump_t >= 0.04 {
                loaded_count = (loaded_count + 8).min(display_tracks.len());
                last_bump_t = time;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(list_key, (loaded_count, last_bump_t));
            if !visible_need_covers.is_empty() {
                d.insert_temp(egui::Id::new("uphold_visible_cover_tracks"), visible_need_covers);
            }
        });

        if can_reorder {
            if ui.input(|i| i.pointer.any_released() || !i.pointer.any_down()) {
                if let Some(from) = drag_from {
                    if let (Some(to), Some(pl)) = (drop_target, active_playlist) {
                        if from != to {
                            *on_track_action = Some(TrackAction::ReorderInPlaylist(pl.id.clone(), from, to));
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(drag_idx_id, Option::<usize>::None));
                }
                if hold_state.is_some() {
                    ui.ctx().data_mut(|d| d.insert_temp(hold_state_id, Option::<(usize, f64, egui::Pos2)>::None));
                }
            }
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}
