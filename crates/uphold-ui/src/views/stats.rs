use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};
use std::f32::consts::TAU;
use uphold_db::encore::{format_hour_label, EncoreReport};

const INK_BLACK: Color32 = Color32::from_rgb(11, 10, 9);
const INK_SURFACE: Color32 = Color32::from_rgb(19, 17, 15);
const WARM_WHITE: Color32 = Color32::from_rgb(245, 242, 236);
const WARM_MUTED: Color32 = Color32::from_rgb(168, 162, 152);
const WARM_DIM: Color32 = Color32::from_rgb(108, 103, 96);
const FALLBACK_ACCENT: Color32 = Color32::from_rgb(232, 93, 63);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoreScene {
    Intro,
    Scale,
    Repeat,
    Headliner,
    Records,
    Rhythm,
    RabbitHole,
    Keepsake,
}

impl EncoreScene {
    pub fn duration_sec(self) -> f32 {
        match self {
            Self::Intro => 4.0,
            Self::Scale => 6.0,
            Self::Repeat => 8.0,
            Self::Headliner => 7.0,
            Self::Records => 7.0,
            Self::Rhythm => 8.0,
            Self::RabbitHole => 7.0,
            Self::Keepsake => 8.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Intro => "Intro",
            Self::Scale => "The Scale",
            Self::Repeat => "The Repeat",
            Self::Headliner => "The Headliner",
            Self::Records => "The Records",
            Self::Rhythm => "The Rhythm",
            Self::RabbitHole => "The Rabbit Hole",
            Self::Keepsake => "The Keepsake",
        }
    }
}

pub fn build_active_scenes(report: &EncoreReport) -> Vec<EncoreScene> {
    let mut scenes = vec![EncoreScene::Intro];
    if report.total_listening_sec > 0.5 || report.total_qualified_plays > 0 {
        scenes.push(EncoreScene::Scale);
    }
    if !report.top_tracks.is_empty() {
        scenes.push(EncoreScene::Repeat);
    }
    if !report.top_artists.is_empty() {
        scenes.push(EncoreScene::Headliner);
    }
    if !report.top_albums.is_empty() || !report.top_playlists.is_empty() {
        scenes.push(EncoreScene::Records);
    }
    if report.monthly_seconds.iter().any(|&s| s > 0.0) {
        scenes.push(EncoreScene::Rhythm);
    }
    if report.unique_artists > 0 || report.most_replayed_day.is_some() {
        scenes.push(EncoreScene::RabbitHole);
    }
    scenes.push(EncoreScene::Keepsake);
    scenes
}

#[derive(Debug, Clone)]
pub struct EncoreExportOptions {
    pub show_minutes: bool,
    pub show_plays: bool,
    pub show_top_track: bool,
    pub show_top_artist: bool,
    pub show_top_album: bool,
    pub show_streak_hour: bool,
    pub include_playlist_names: bool,
    pub include_username: bool,
    pub include_private_artwork: bool,
}

impl Default for EncoreExportOptions {
    fn default() -> Self {
        Self {
            show_minutes: true,
            show_plays: true,
            show_top_track: true,
            show_top_artist: true,
            show_top_album: true,
            show_streak_hour: true,
            include_playlist_names: false,
            include_username: false,
            include_private_artwork: false,
        }
    }
}

#[derive(Clone)]
struct EncorePlayerState {
    started_cinematic: bool,
    playing: bool,
    scene_idx: usize,
    scene_elapsed: f32,
    show_all_stats: bool,
    show_export_modal: bool,
    export_opts: EncoreExportOptions,
    export_status: Option<String>,
    preview_dirty: bool,
    preview_tex: Option<egui::TextureHandle>,
    preview_png_bytes: Option<Vec<u8>>,
}

impl Default for EncorePlayerState {
    fn default() -> Self {
        Self {
            started_cinematic: false,
            playing: true,
            scene_idx: 0,
            scene_elapsed: 0.0,
            show_all_stats: false,
            show_export_modal: false,
            export_opts: EncoreExportOptions::default(),
            export_status: None,
            preview_dirty: true,
            preview_tex: None,
            preview_png_bytes: None,
        }
    }
}

pub fn release_encore_resources(ctx: &egui::Context) {
    let id = egui::Id::new("uphold_encore_vinyl_state");
    ctx.data_mut(|d| {
        d.remove::<EncorePlayerState>(id);
    });
}

pub struct EncoreViewActions {
    pub select_year: Option<i32>,
    pub open_settings: bool,
    pub exit_encore: bool,
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

fn fmt_minutes(sec: f64) -> String {
    let mins = (sec / 60.0).round() as u64;
    if mins >= 1000 {
        let s = mins.to_string();
        let mut out = String::new();
        for (i, ch) in s.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        out.chars().rev().collect()
    } else {
        mins.to_string()
    }
}

fn fmt_duration_hm(sec: f64) -> String {
    let total_m = (sec / 60.0).round() as u64;
    let h = total_m / 60;
    let m = total_m % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

fn sample_vivid_accent(report: &EncoreReport, covers: &CoverManager) -> Color32 {
    let fallback_track = uphold_core::models::Track {
        id: report
            .top_tracks
            .first()
            .map(|t| t.track_id.clone())
            .unwrap_or_default(),
        title: String::new(),
        artist: String::new(),
        album: None,
        duration: 0.0,
        artwork_url: report.top_album_artwork_url.clone(),
        stream_url: None,
        local_path: None,
        is_local: false,
        liked: false,
        play_count: 0,
        source: String::new(),
    };
    if report.top_album_artwork_url.is_some() || !fallback_track.id.is_empty() {
        let c = covers.color_for_track(&fallback_track);
        let max_c = c.r().max(c.g()).max(c.b());
        let min_c = c.r().min(c.g()).min(c.b());
        if max_c >= 90 && (max_c - min_c) >= 24 {
            return c;
        }
    }
    FALLBACK_ACCENT
}

fn paint_vinyl_grooves(
    painter: &egui::Painter,
    center: Pos2,
    max_radius: f32,
    accent: Color32,
    progress: f32,
    spin_angle: f32,
    ring_count: usize,
) {
    let p = painter;
    let radial_steps = 12;
    for i in 0..radial_steps {
        let a = spin_angle * 0.25 + (i as f32 / radial_steps as f32) * TAU;
        let inner = center + vec2(a.cos(), a.sin()) * (max_radius * 0.16);
        let outer = center + vec2(a.cos(), a.sin()) * (max_radius * 0.98);
        p.line_segment([inner, outer], Stroke::new(0.8, Color32::from_white_alpha(9)));
    }

    for i in 0..ring_count {
        let frac = (i as f32 + 1.0) / ring_count as f32;
        let r = max_radius * (0.18 + 0.80 * frac);
        let alpha = if i % 4 == 0 { 26 } else { 13 };
        let col = if i == ring_count / 2 {
            widgets::with_alpha(accent, (75.0 * progress.clamp(0.2, 1.0)) as u8)
        } else {
            Color32::from_white_alpha(alpha)
        };
        p.circle_stroke(center, r, Stroke::new(if i % 4 == 0 { 1.1 } else { 0.7 }, col));
    }

    let trace_r = max_radius * (0.28 + 0.62 * progress.clamp(0.0, 1.0));
    let arc_pts = 48usize;
    let start_a = spin_angle;
    let span = TAU * progress.clamp(0.05, 1.0);
    let mut pts = Vec::with_capacity(arc_pts + 1);
    for k in 0..=arc_pts {
        let a = start_a + (k as f32 / arc_pts as f32) * span;
        pts.push(center + vec2(a.cos(), a.sin()) * trace_r);
    }
    p.add(egui::Shape::line(pts, Stroke::new(1.6, widgets::with_alpha(accent, 215))));
    p.circle_filled(center, (max_radius * 0.045).max(4.0), accent);
    p.circle_filled(center, (max_radius * 0.018).max(2.0), INK_BLACK);
}

#[allow(clippy::too_many_arguments)]
pub fn render_encore_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    report: Option<&EncoreReport>,
    is_loading: bool,
    collect_listening_stats: bool,
    animations_enabled: bool,
    user_name: &str,
    covers: &CoverManager,
    bottom_clearance: f32,
) -> EncoreViewActions {
    let mut actions = EncoreViewActions {
        select_year: None,
        open_settings: false,
        exit_encore: false,
    };

    let state_id = egui::Id::new("uphold_encore_vinyl_state");
    let mut st = ui
        .ctx()
        .data_mut(|d| d.get_temp::<EncorePlayerState>(state_id).unwrap_or_default());

    let avail = ui.available_rect_before_wrap();
    let stage_rect = Rect::from_min_max(
        avail.min,
        pos2(avail.max.x, (avail.max.y - bottom_clearance).max(avail.min.y + 240.0)),
    );
    ui.painter().rect_filled(stage_rect, 0.0, INK_BLACK);

    if is_loading && report.is_none() {
        ui.allocate_ui_at_rect(stage_rect, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new("Pressing your year onto vinyl...").size(16.0).color(WARM_MUTED));
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
        return actions;
    }

    let Some(rep) = report else {
        ui.allocate_ui_at_rect(stage_rect, |ui| {
            render_no_history_screen(ui, collect_listening_stats, &mut actions, palette);
        });
        ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
        return actions;
    };

    let has_any_data = rep.total_listening_sec > 0.5 || rep.total_qualified_plays > 0;
    if !has_any_data && rep.available_years.is_empty() {
        ui.allocate_ui_at_rect(stage_rect, |ui| {
            render_no_history_screen(ui, collect_listening_stats, &mut actions, palette);
        });
        ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
        return actions;
    }

    let accent = sample_vivid_accent(rep, covers);
    let scenes = build_active_scenes(rep);
    if st.scene_idx >= scenes.len() {
        st.scene_idx = 0;
        st.scene_elapsed = 0.0;
    }

    // Keyboard shortcuts
    let (k_space, k_left, k_right, k_esc, k_r) = ui.input(|i| {
        (
            i.key_pressed(Key::Space),
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::R),
        )
    });
    if k_esc {
        if st.show_export_modal {
            st.show_export_modal = false;
        } else if st.show_all_stats {
            st.show_all_stats = false;
        } else if st.started_cinematic {
            st.started_cinematic = false;
        } else {
            actions.exit_encore = true;
        }
    }
    if st.started_cinematic && !st.show_all_stats && !st.show_export_modal {
        if k_space {
            st.playing = !st.playing;
        }
        if k_left {
            st.scene_idx = st.scene_idx.saturating_sub(1);
            st.scene_elapsed = 0.0;
        }
        if k_right {
            if st.scene_idx + 1 < scenes.len() {
                st.scene_idx += 1;
                st.scene_elapsed = 0.0;
            }
        }
        if k_r {
            st.scene_idx = 0;
            st.scene_elapsed = 0.0;
            st.playing = true;
        }
    }

    // Advance timeline
    let current_scene = scenes[st.scene_idx];
    let is_last_scene = st.scene_idx + 1 == scenes.len();
    if st.started_cinematic && st.playing && !st.show_all_stats && !st.show_export_modal {
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
        st.scene_elapsed += dt;
        let dur = current_scene.duration_sec();
        if st.scene_elapsed >= dur {
            if !is_last_scene {
                st.scene_idx += 1;
                st.scene_elapsed = 0.0;
            } else {
                st.scene_elapsed = dur;
                st.playing = false;
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(if animations_enabled { 24 } else { 150 }));
    }

    if st.show_export_modal {
        render_export_modal(ui, stage_rect, rep, &mut st, accent, user_name, covers);
    } else if st.show_all_stats {
        render_all_stats_view(ui, stage_rect, rep, &mut st, accent, user_name, covers, &mut actions);
    } else if !st.started_cinematic {
        render_encore_launcher(ui, stage_rect, rep, &mut st, accent, animations_enabled, &mut actions);
    } else {
        render_cinematic_scene(
            ui,
            stage_rect,
            rep,
            &scenes,
            &mut st,
            accent,
            animations_enabled,
            user_name,
            covers,
            &mut actions,
        );
    }

    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
    actions
}

fn render_no_history_screen(
    ui: &mut Ui,
    collect_listening_stats: bool,
    actions: &mut EncoreViewActions,
    palette: &ThemePalette,
) {
    let r = ui.available_rect_before_wrap();
    paint_vinyl_grooves(ui.painter(), r.center(), r.width().min(r.height()) * 0.34, FALLBACK_ACCENT, 0.25, 0.4, 14);
    ui.vertical_centered(|ui| {
        ui.add_space((r.height() * 0.32).max(60.0));
        ui.label(egui::RichText::new("UPHOLD ENCORE").size(12.0).color(FALLBACK_ACCENT));
        ui.add_space(10.0);
        ui.label(egui::RichText::new("No listening grooves recorded yet.").family(widgets::bold()).size(28.0).color(WARM_WHITE));
        ui.add_space(10.0);
        let msg = if collect_listening_stats {
            "Play tracks for at least 30 seconds (or half a short track) to press your year into vinyl."
        } else {
            "Listening history is currently turned off in Settings -> Account & Sync."
        };
        ui.label(egui::RichText::new(msg).size(14.0).color(WARM_MUTED));
        ui.add_space(22.0);
        if ui
            .add(
                egui::Button::new(egui::RichText::new("Review History Setting").size(13.5).color(INK_BLACK))
                    .fill(WARM_WHITE)
                    .rounding(20.0)
                    .min_size(vec2(190.0, 38.0)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            actions.open_settings = true;
        }
        let _ = palette;
    });
}

fn render_encore_launcher(
    ui: &mut Ui,
    rect: Rect,
    rep: &EncoreReport,
    st: &mut EncorePlayerState,
    accent: Color32,
    animations_enabled: bool,
    actions: &mut EncoreViewActions,
) {
    let time = if animations_enabled { ui.input(|i| i.time) as f32 } else { 0.0 };
    let groove_r = rect.width().min(rect.height()) * 0.38;
    paint_vinyl_grooves(ui.painter(), rect.center(), groove_r, accent, 0.88, time * 0.12, 18);

    ui.allocate_ui_at_rect(rect.shrink(28.0), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((rect.height() * 0.16).max(36.0));
            let badge = if rep.is_year_to_date {
                format!("{} · YEAR TO DATE", rep.year)
            } else {
                format!("{} · FULL YEAR", rep.year)
            };
            ui.label(egui::RichText::new(badge).size(12.0).strong().color(accent));
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Your year, on record.")
                    .family(widgets::bold())
                    .size(44.0)
                    .color(WARM_WHITE),
            );
            ui.add_space(8.0);
            if let Some(since) = rep.recorded_since {
                ui.label(
                    egui::RichText::new(format!("Based on listening recorded since {}", since.format("%b %d, %Y")))
                        .size(13.0)
                        .color(WARM_MUTED),
                );
            } else {
                ui.label(
                    egui::RichText::new("45-second vinyl recap · local only · playback stays uninterrupted")
                        .size(13.0)
                        .color(WARM_MUTED),
                );
            }

            if rep.available_years.len() > 1 {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let total_w = rep.available_years.len() as f32 * 66.0;
                    ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
                    for &yr in &rep.available_years {
                        let active = yr == rep.year;
                        let btn = egui::Button::new(
                            egui::RichText::new(yr.to_string())
                                .size(12.5)
                                .color(if active { INK_BLACK } else { WARM_WHITE }),
                        )
                        .fill(if active { accent } else { INK_SURFACE })
                        .rounding(14.0)
                        .min_size(vec2(58.0, 28.0));
                        if ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !active {
                            actions.select_year = Some(yr);
                        }
                    }
                });
            }

            ui.add_space(28.0);
            let is_narrow = rect.width() < 460.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                if !is_narrow {
                    let row_w = 420.0_f32.min(ui.available_width());
                    ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Play Encore").family(widgets::bold()).size(14.0).color(INK_BLACK))
                            .fill(WARM_WHITE)
                            .rounding(22.0)
                            .min_size(vec2(142.0, 42.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    st.started_cinematic = true;
                    st.playing = true;
                    st.scene_idx = 0;
                    st.scene_elapsed = 0.0;
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("View All Stats").size(13.5).color(WARM_WHITE))
                            .fill(INK_SURFACE)
                            .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(38)))
                            .rounding(22.0)
                            .min_size(vec2(126.0, 42.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    st.show_all_stats = true;
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Export Card").size(13.5).color(accent))
                            .fill(INK_SURFACE)
                            .stroke(Stroke::new(1.0_f32, widgets::with_alpha(accent, 110)))
                            .rounding(22.0)
                            .min_size(vec2(118.0, 42.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    st.show_export_modal = true;
                    st.preview_dirty = true;
                }
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_cinematic_scene(
    ui: &mut Ui,
    rect: Rect,
    rep: &EncoreReport,
    scenes: &[EncoreScene],
    st: &mut EncorePlayerState,
    accent: Color32,
    animations_enabled: bool,
    user_name: &str,
    covers: &CoverManager,
    actions: &mut EncoreViewActions,
) {
    let scene = scenes[st.scene_idx];
    let dur = scene.duration_sec();
    let raw_p = if animations_enabled {
        (st.scene_elapsed / dur).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let p_ease = 0.25 + 0.75 * ease_out_cubic(raw_p * 1.45);
    let time = if animations_enabled { ui.input(|i| i.time) as f32 } else { 0.0 };

    // Top progress bar
    let top_pad = 22.0;
    let bar_w = (rect.width() - 80.0).max(200.0);
    let seg_gap = 6.0;
    let seg_w = (bar_w - seg_gap * (scenes.len().saturating_sub(1)) as f32) / scenes.len().max(1) as f32;
    let bar_x0 = rect.center().x - bar_w * 0.5;
    let bar_y = rect.min.y + top_pad;
    for (i, sc) in scenes.iter().enumerate() {
        let sx = bar_x0 + i as f32 * (seg_w + seg_gap);
        let sr = Rect::from_min_size(pos2(sx, bar_y), vec2(seg_w, 3.5));
        ui.painter().rect_filled(sr, 2.0, Color32::from_white_alpha(32));
        let fill_f = if i < st.scene_idx {
            1.0
        } else if i == st.scene_idx {
            raw_p
        } else {
            0.0
        };
        if fill_f > 0.0 {
            let fr = Rect::from_min_size(sr.min, vec2(sr.width() * fill_f, sr.height()));
            ui.painter().rect_filled(fr, 2.0, accent);
        }
        let hit = sr.expand2(vec2(0.0, 8.0));
        if ui
            .interact(hit, ui.id().with(("enc_seg", i)), Sense::click())
            .on_hover_text(sc.label())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            st.scene_idx = i;
            st.scene_elapsed = 0.0;
        }
    }

    // Background groove motif
    let groove_center = match scene {
        EncoreScene::Intro | EncoreScene::Keepsake => rect.center(),
        EncoreScene::Headliner => pos2(rect.max.x - rect.width() * 0.25, rect.center().y),
        _ => pos2(rect.center().x, rect.center().y + 12.0),
    };
    paint_vinyl_grooves(
        ui.painter(),
        groove_center,
        rect.width().min(rect.height()) * 0.42,
        accent,
        raw_p,
        if st.playing && animations_enabled { time * 0.16 } else { 0.35 },
        16,
    );

    let content_rect = Rect::from_min_max(
        pos2(rect.min.x + 36.0, rect.min.y + 44.0),
        pos2(rect.max.x - 36.0, rect.max.y - 72.0),
    );
    let painter = ui.painter().with_clip_rect(content_rect);
    let cx = content_rect.center().x;
    let cy = content_rect.center().y;

    match scene {
        EncoreScene::Intro => {
            painter.text(
                pos2(cx, cy - 68.0),
                Align2::CENTER_CENTER,
                if rep.is_year_to_date { "YEAR TO DATE" } else { "ENCORE" },
                FontId::new(12.5, widgets::bold()),
                accent,
            );
            painter.text(
                pos2(cx, cy - 12.0),
                Align2::CENTER_CENTER,
                rep.year.to_string(),
                FontId::new(88.0, widgets::bold()),
                widgets::with_alpha(WARM_WHITE, (255.0 * p_ease) as u8),
            );
            painter.text(
                pos2(cx, cy + 54.0),
                Align2::CENTER_CENTER,
                "Your year, on record.",
                FontId::new(22.0, widgets::semibold()),
                widgets::with_alpha(WARM_MUTED, (255.0 * p_ease) as u8),
            );
        }
        EncoreScene::Scale => {
            let mins_str = fmt_minutes(rep.total_listening_sec);
            painter.text(
                pos2(cx, cy - 92.0),
                Align2::CENTER_CENTER,
                "TIME PRESSED TO VINYL",
                FontId::new(12.0, widgets::bold()),
                accent,
            );
            painter.text(
                pos2(cx, cy - 18.0),
                Align2::CENTER_CENTER,
                mins_str,
                FontId::new(84.0, widgets::bold()),
                WARM_WHITE,
            );
            painter.text(
                pos2(cx, cy + 38.0),
                Align2::CENTER_CENTER,
                "minutes listened",
                FontId::new(18.0, widgets::semibold()),
                WARM_MUTED,
            );
            painter.text(
                pos2(cx, cy + 84.0),
                Align2::CENTER_CENTER,
                format!(
                    "{} qualified plays  ·  {} active days",
                    rep.total_qualified_plays, rep.active_days
                ),
                FontId::new(14.0, egui::FontFamily::Proportional),
                WARM_DIM,
            );
        }
        EncoreScene::Repeat => {
            painter.text(
                pos2(cx, content_rect.min.y + 18.0),
                Align2::CENTER_CENTER,
                "THE REPEAT · TOP TRACKS",
                FontId::new(12.0, widgets::bold()),
                accent,
            );
            let n = rep.top_tracks.len().min(5);
            let row_h = 56.0_f32;
            let total_h = n as f32 * row_h;
            let y0 = cy - total_h * 0.5 + 16.0;
            // Reveal 5 -> 1 so #1 lands last
            for rev_i in 0..n {
                let idx = n - 1 - rev_i;
                let tr = &rep.top_tracks[idx];
                let reveal_start = rev_i as f32 * 0.14;
                let local_t = ((raw_p - reveal_start) / 0.25).clamp(0.0, 1.0);
                let alpha = (ease_out_cubic(local_t) * 255.0) as u8;
                let slide_x = if animations_enabled { (1.0 - ease_out_cubic(local_t)) * 32.0 } else { 0.0 };
                let y = y0 + idx as f32 * row_h;
                let is_one = idx == 0;
                let row_w = content_rect.width().min(540.0);
                let rx = cx - row_w * 0.5 + slide_x;
                if is_one {
                    painter.rect_filled(
                        Rect::from_min_size(pos2(rx - 10.0, y - 24.0), vec2(row_w + 20.0, 50.0)),
                        10.0,
                        widgets::with_alpha(accent, (alpha as f32 * 0.18) as u8),
                    );
                }
                painter.text(
                    pos2(rx + 8.0, y),
                    Align2::LEFT_CENTER,
                    format!("#{}", idx + 1),
                    FontId::new(if is_one { 20.0 } else { 14.5 }, widgets::bold()),
                    if is_one { widgets::with_alpha(accent, alpha) } else { widgets::with_alpha(WARM_DIM, alpha) },
                );
                let thumb_r = Rect::from_center_size(pos2(rx + 60.0, y), vec2(36.0, 36.0));
                let tr_stub = uphold_core::models::Track {
                    id: tr.track_id.clone(),
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: None,
                    duration: 0.0,
                    artwork_url: tr.artwork_url.clone(),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 0,
                    source: String::new(),
                };
                if let Some(tex) = covers.get_for_track(&tr_stub) {
                    widgets::artwork(ui, thumb_r, Some(tex), 6.0, INK_SURFACE);
                } else {
                    painter.rect_filled(thumb_r, 6.0, INK_SURFACE);
                }
                let label = format!("{} — {}", tr.title, tr.artist);
                let max_ch = if row_w < 380.0 { 22 } else { 36 };
                let shown: String = if label.chars().count() > max_ch {
                    format!("{}…", label.chars().take(max_ch - 1).collect::<String>())
                } else {
                    label
                };
                painter.text(
                    pos2(rx + 90.0, y),
                    Align2::LEFT_CENTER,
                    shown,
                    FontId::new(if is_one { 16.5 } else { 14.0 }, widgets::semibold()),
                    widgets::with_alpha(WARM_WHITE, alpha),
                );
                painter.text(
                    pos2(rx + row_w - 8.0, y),
                    Align2::RIGHT_CENTER,
                    format!("{} plays", tr.qualified_plays),
                    FontId::new(13.0, egui::FontFamily::Proportional),
                    widgets::with_alpha(WARM_MUTED, alpha),
                );
            }
        }
        EncoreScene::Headliner => {
            if let Some(top_art) = rep.top_artists.first() {
                let primary = uphold_core::primary_artist_name(&top_art.artist);
                let pic_r = Rect::from_center_size(pos2(cx, cy - 82.0), vec2(118.0, 118.0));
                if let Some(tex) = covers.get_for_artist_name(primary, &[]) {
                    widgets::artwork(ui, pic_r, Some(tex), 59.0, INK_SURFACE);
                    ui.painter().rect_stroke(pic_r, 59.0, Stroke::new(2.0_f32, accent));
                } else {
                    painter.circle_filled(pic_r.center(), 58.0, INK_SURFACE);
                    painter.circle_stroke(pic_r.center(), 58.0, Stroke::new(2.0_f32, accent));
                }
                painter.text(
                    pos2(cx, cy + 2.0),
                    Align2::CENTER_CENTER,
                    "THE HEADLINER",
                    FontId::new(12.0, widgets::bold()),
                    accent,
                );
                let fs = if top_art.artist.chars().count() > 18 { 34.0 } else { 48.0 };
                painter.text(
                    pos2(cx, cy + 46.0),
                    Align2::CENTER_CENTER,
                    &top_art.artist,
                    FontId::new(fs, widgets::bold()),
                    WARM_WHITE,
                );
                let share_str = rep
                    .top_artist_share_pct
                    .map(|s| format!("{:.0}% of attributable listening time  ·  {}", s, fmt_duration_hm(top_art.listening_sec)))
                    .unwrap_or_else(|| fmt_duration_hm(top_art.listening_sec));
                painter.text(
                    pos2(cx, cy + 92.0),
                    Align2::CENTER_CENTER,
                    share_str,
                    FontId::new(15.5, widgets::semibold()),
                    WARM_MUTED,
                );
            }
        }
        EncoreScene::Records => {
            let show_playlists = raw_p > 0.55 && !rep.top_playlists.is_empty();
            if !show_playlists && !rep.top_albums.is_empty() {
                painter.text(
                    pos2(cx, content_rect.min.y + 22.0),
                    Align2::CENTER_CENTER,
                    "THE RECORDS · TOP ALBUMS BY TIME",
                    FontId::new(12.0, widgets::bold()),
                    accent,
                );
                let order = [1usize, 0, 2];
                let win_sz = (content_rect.width() * 0.32).clamp(84.0, 148.0);
                let side_sz = (win_sz * 0.70).clamp(62.0, 104.0);
                let dx_step = (content_rect.width() * 0.31).clamp(84.0, 155.0);
                for pos_i in 0..3 {
                    let alb_idx = order[pos_i];
                    if let Some(alb) = rep.top_albums.get(alb_idx) {
                        let is_win = alb_idx == 0;
                        let sz = if is_win { win_sz } else { side_sz };
                        let dx = match pos_i {
                            0 => -dx_step,
                            2 => dx_step,
                            _ => 0.0,
                        };
                        let box_r = Rect::from_center_size(pos2(cx + dx, cy - 18.0), vec2(sz, sz));
                        let stub = uphold_core::models::Track {
                            id: format!("enc-alb-{}", alb.album_key),
                            title: alb.title.clone(),
                            artist: alb.artist.clone(),
                            album: Some(alb.title.clone()),
                            duration: 0.0,
                            artwork_url: alb.artwork_url.clone(),
                            stream_url: None,
                            local_path: None,
                            is_local: false,
                            liked: false,
                            play_count: 0,
                            source: String::new(),
                        };
                        if let Some(tex) = covers.get_for_track(&stub) {
                            widgets::artwork(ui, box_r, Some(tex), 8.0, INK_SURFACE);
                        } else {
                            painter.rect_filled(box_r, 8.0, INK_SURFACE);
                        }
                        ui.painter().rect_stroke(box_r, 8.0, Stroke::new(if is_win { 2.0_f32 } else { 1.0_f32 }, if is_win { accent } else { Color32::from_white_alpha(40) }));
                        let max_alb_c = if content_rect.width() < 400.0 { 11 } else { 20 };
                        let alb_lbl: String = if alb.title.chars().count() > max_alb_c {
                            format!("{}…", alb.title.chars().take(max_alb_c - 1).collect::<String>())
                        } else {
                            alb.title.clone()
                        };
                        painter.text(
                            pos2(box_r.center().x, box_r.max.y + 18.0),
                            Align2::CENTER_CENTER,
                            alb_lbl,
                            FontId::new(if is_win { 13.5 } else { 11.5 }, widgets::semibold()),
                            WARM_WHITE,
                        );
                        painter.text(
                            pos2(box_r.center().x, box_r.max.y + 36.0),
                            Align2::CENTER_CENTER,
                            fmt_duration_hm(alb.listening_sec),
                            FontId::new(11.0, egui::FontFamily::Proportional),
                            WARM_MUTED,
                        );
                    }
                }
            } else if !rep.top_playlists.is_empty() {
                painter.text(
                    pos2(cx, content_rect.min.y + 22.0),
                    Align2::CENTER_CENTER,
                    "TOP PLAYLISTS BY QUEUE TIME",
                    FontId::new(12.0, widgets::bold()),
                    accent,
                );
                let lx = (cx - 180.0).max(content_rect.min.x + 8.0);
                let rx = (cx + 180.0).min(content_rect.max.x - 8.0);
                for (i, pl) in rep.top_playlists.iter().take(5).enumerate() {
                    let y = cy - 70.0 + i as f32 * 42.0;
                    painter.text(pos2(lx, y), Align2::LEFT_CENTER, format!("#{}  {}", i + 1, pl.name), FontId::new(15.0, widgets::semibold()), WARM_WHITE);
                    painter.text(pos2(rx, y), Align2::RIGHT_CENTER, fmt_duration_hm(pl.listening_sec), FontId::new(13.5, egui::FontFamily::Proportional), accent);
                }
            }
        }
        EncoreScene::Rhythm => {
            painter.text(
                pos2(cx, content_rect.min.y + 18.0),
                Align2::CENTER_CENTER,
                "THE RHYTHM · MONTHLY LISTENING",
                FontId::new(12.0, widgets::bold()),
                accent,
            );
            let chart_w = content_rect.width().min(620.0);
            let chart_h = (content_rect.height() * 0.44).clamp(140.0, 220.0);
            let chart_r = Rect::from_center_size(pos2(cx, cy - 10.0), vec2(chart_w, chart_h));
            let max_s = rep.monthly_seconds.iter().copied().fold(1.0_f64, f64::max);
            let months = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];
            let col_w = chart_r.width() / 12.0;
            let top_m_idx = rep.top_month.map(|(m, _)| m as usize - 1);
            painter.line_segment([chart_r.left_bottom(), chart_r.right_bottom()], Stroke::new(1.0, Color32::from_white_alpha(40)));
            painter.text(pos2(chart_r.min.x, chart_r.min.y - 12.0), Align2::LEFT_CENTER, fmt_duration_hm(max_s), FontId::new(10.5, egui::FontFamily::Proportional), WARM_DIM);
            for (i, &sec) in rep.monthly_seconds.iter().enumerate() {
                let frac = (sec / max_s) as f32 * p_ease;
                let bh = (chart_r.height() - 24.0) * frac;
                let bx = chart_r.min.x + i as f32 * col_w + col_w * 0.22;
                let bw = col_w * 0.56;
                let br = Rect::from_min_max(pos2(bx, chart_r.max.y - bh.max(2.0)), pos2(bx + bw, chart_r.max.y));
                let is_top = top_m_idx == Some(i);
                painter.rect_filled(br, 3.0, if is_top { accent } else { Color32::from_white_alpha(90) });
                painter.text(pos2(br.center().x, chart_r.max.y + 14.0), Align2::CENTER_CENTER, months[i], FontId::new(11.0, widgets::semibold()), if is_top { accent } else { WARM_MUTED });
            }
            let peak_str = rep.peak_hour.map(|(h, _)| format!("Peak hour: {}", format_hour_label(h))).unwrap_or_default();
            let streak_str = if rep.longest_streak_days > 0 { format!("Longest streak: {} days", rep.longest_streak_days) } else { String::new() };
            painter.text(
                pos2(cx, chart_r.max.y + 44.0),
                Align2::CENTER_CENTER,
                format!("{peak_str}   ·   {streak_str}"),
                FontId::new(14.0, widgets::semibold()),
                WARM_WHITE,
            );
        }
        EncoreScene::RabbitHole => {
            painter.text(
                pos2(cx, cy - 82.0),
                Align2::CENTER_CENTER,
                "THE RABBIT HOLE",
                FontId::new(12.0, widgets::bold()),
                accent,
            );
            let label = if rep.history_began_this_year {
                format!("{} artists first heard in UPHOLD", rep.first_time_artists_count)
            } else {
                format!("{} new artists discovered", rep.first_time_artists_count)
            };
            painter.text(
                pos2(cx, cy - 28.0),
                Align2::CENTER_CENTER,
                format!("{} unique tracks  ·  {} artists", rep.unique_tracks_played, rep.unique_artists),
                FontId::new(28.0, widgets::bold()),
                WARM_WHITE,
            );
            painter.text(
                pos2(cx, cy + 16.0),
                Align2::CENTER_CENTER,
                label,
                FontId::new(16.0, widgets::semibold()),
                WARM_MUTED,
            );
            if let Some(ref mrd) = rep.most_replayed_day {
                let mrd_r = Rect::from_center_size(pos2(cx, cy + 68.0), vec2(74.0, 74.0));
                let mrd_stub = uphold_core::models::Track {
                    id: mrd.track_id.clone(),
                    title: mrd.title.clone(),
                    artist: mrd.artist.clone(),
                    album: None,
                    duration: 0.0,
                    artwork_url: mrd.artwork_url.clone(),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 0,
                    source: String::new(),
                };
                if let Some(tex) = covers.get_for_track(&mrd_stub) {
                    widgets::artwork(ui, mrd_r, Some(tex), 10.0, INK_SURFACE);
                }
                painter.text(
                    pos2(cx, cy + 124.0),
                    Align2::CENTER_CENTER,
                    format!("You played {} {} times on {}", mrd.title, mrd.plays, mrd.date.format("%b %d")),
                    FontId::new(15.5, widgets::semibold()),
                    accent,
                );
            }
        }
        EncoreScene::Keepsake => {
            let sw = content_rect.width().min(560.0);
            let sh = content_rect.height().min(372.0);
            let sleeve_r = Rect::from_center_size(pos2(cx, cy - 8.0), vec2(sw, sh));
            painter.rect_filled(sleeve_r, 14.0, INK_SURFACE);
            painter.rect_stroke(sleeve_r, 14.0, Stroke::new(1.5_f32, accent));

            let pad = 22.0_f32;
            let disp_name = if user_name.trim().is_empty() { "Listener" } else { user_name.trim() };
            painter.text(
                pos2(sleeve_r.min.x + pad, sleeve_r.min.y + 22.0),
                Align2::LEFT_CENTER,
                format!("UPHOLD ENCORE · {}", rep.year),
                FontId::new(11.5, widgets::bold()),
                accent,
            );
            painter.text(
                pos2(sleeve_r.max.x - pad, sleeve_r.min.y + 22.0),
                Align2::RIGHT_CENTER,
                disp_name,
                FontId::new(12.0, widgets::semibold()),
                WARM_MUTED,
            );

            let top_y = sleeve_r.min.y + 46.0;
            let cov_sz = 76.0_f32;
            let cov_r = Rect::from_min_size(pos2(sleeve_r.min.x + pad, top_y), vec2(cov_sz, cov_sz));
            if let Some(tr0) = rep.top_tracks.first() {
                let stub = uphold_core::models::Track {
                    id: tr0.track_id.clone(),
                    title: tr0.title.clone(),
                    artist: tr0.artist.clone(),
                    album: None,
                    duration: 0.0,
                    artwork_url: rep.top_album_artwork_url.clone().or_else(|| tr0.artwork_url.clone()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 0,
                    source: String::new(),
                };
                widgets::artwork(ui, cov_r, covers.get_for_track(&stub), 8.0, INK_BLACK);
            } else {
                widgets::artwork(ui, cov_r, None, 8.0, INK_BLACK);
            }

            let meta_x = cov_r.max.x + 16.0;
            painter.text(
                pos2(meta_x, top_y + 18.0),
                Align2::LEFT_CENTER,
                format!("{}  ·  {} min", fmt_duration_hm(rep.total_listening_sec), fmt_minutes(rep.total_listening_sec)),
                FontId::new(22.0, widgets::bold()),
                WARM_WHITE,
            );
            let top_al = rep.top_albums.first().map(|a| a.title.as_str()).unwrap_or("—");
            painter.text(
                pos2(meta_x, top_y + 46.0),
                Align2::LEFT_CENTER,
                format!("Top Album: {top_al}"),
                FontId::new(13.0, widgets::semibold()),
                WARM_MUTED,
            );
            painter.text(
                pos2(meta_x, top_y + 66.0),
                Align2::LEFT_CENTER,
                format!("{} qualified plays  ·  {} active days", rep.total_qualified_plays, rep.active_days),
                FontId::new(11.5, egui::FontFamily::Proportional),
                WARM_DIM,
            );

            let div_y = cov_r.max.y + 16.0;
            painter.line_segment(
                [pos2(sleeve_r.min.x + pad, div_y), pos2(sleeve_r.max.x - pad, div_y)],
                Stroke::new(1.0_f32, Color32::from_white_alpha(20)),
            );

            let cols_y = div_y + 18.0;
            let col_w = (sw - pad * 3.0) * 0.5;
            let left_x = sleeve_r.min.x + pad;
            let right_x = left_x + col_w + pad;

            painter.text(pos2(left_x, cols_y), Align2::LEFT_CENTER, "TOP 5 SONGS", FontId::new(10.5, widgets::bold()), accent);
            painter.text(pos2(right_x, cols_y), Align2::LEFT_CENTER, "TOP 5 ARTISTS", FontId::new(10.5, widgets::bold()), accent);

            let trunc = |s: &str, max_c: usize| -> String {
                if s.chars().count() > max_c {
                    format!("{}…", s.chars().take(max_c - 1).collect::<String>())
                } else {
                    s.to_string()
                }
            };

            for i in 0..5 {
                let ry = cols_y + 24.0 + i as f32 * 34.0;
                if let Some(tr) = rep.top_tracks.get(i) {
                    painter.text(
                        pos2(left_x, ry),
                        Align2::LEFT_CENTER,
                        format!("{}. {}", i + 1, trunc(&tr.title, 20)),
                        FontId::new(12.5, widgets::semibold()),
                        WARM_WHITE,
                    );
                    painter.text(
                        pos2(left_x + col_w, ry),
                        Align2::RIGHT_CENTER,
                        format!("{}×", tr.qualified_plays),
                        FontId::new(11.5, egui::FontFamily::Proportional),
                        WARM_MUTED,
                    );
                }
                if let Some(ar) = rep.top_artists.get(i) {
                    painter.text(
                        pos2(right_x, ry),
                        Align2::LEFT_CENTER,
                        format!("{}. {}", i + 1, trunc(&ar.artist, 18)),
                        FontId::new(12.5, widgets::semibold()),
                        WARM_WHITE,
                    );
                    painter.text(
                        pos2(right_x + col_w, ry),
                        Align2::RIGHT_CENTER,
                        fmt_duration_hm(ar.listening_sec),
                        FontId::new(11.5, egui::FontFamily::Proportional),
                        WARM_MUTED,
                    );
                }
            }
        }
    }

    // Bottom transport & keepsake actions
    let is_compact = rect.width() < 520.0;
    let ctrl_h = if is_compact { 78.0 } else { 46.0 };
    let ctrl_rect = Rect::from_min_max(pos2(rect.min.x + 16.0, rect.max.y - ctrl_h - 10.0), pos2(rect.max.x - 16.0, rect.max.y - 10.0));
    ui.allocate_ui_at_rect(ctrl_rect, |ui| {
        if is_compact {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("Prev").rounding(14.0)).clicked() {
                        st.scene_idx = st.scene_idx.saturating_sub(1);
                        st.scene_elapsed = 0.0;
                    }
                    if ui.add(egui::Button::new(if st.playing { "Pause" } else { "Play" }).rounding(14.0)).clicked() {
                        st.playing = !st.playing;
                    }
                    if ui.add(egui::Button::new("Next").rounding(14.0)).clicked() && st.scene_idx + 1 < scenes.len() {
                        st.scene_idx += 1;
                        st.scene_elapsed = 0.0;
                    }
                    if ui.add(egui::Button::new("Replay").rounding(14.0)).clicked() {
                        st.scene_idx = 0;
                        st.scene_elapsed = 0.0;
                        st.playing = true;
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("View All Stats").rounding(14.0)).clicked() {
                        st.show_all_stats = true;
                    }
                    if ui.add(egui::Button::new(egui::RichText::new("Export Card").color(INK_BLACK)).fill(accent).rounding(14.0)).clicked() {
                        st.show_export_modal = true;
                        st.preview_dirty = true;
                    }
                    if ui.add(egui::Button::new("Exit").rounding(14.0)).clicked() {
                        st.started_cinematic = false;
                        actions.exit_encore = true;
                    }
                });
            });
        } else {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("Prev").rounding(14.0)).clicked() {
                    st.scene_idx = st.scene_idx.saturating_sub(1);
                    st.scene_elapsed = 0.0;
                }
                if ui.add(egui::Button::new(if st.playing { "Pause" } else { "Play" }).rounding(14.0)).clicked() {
                    st.playing = !st.playing;
                }
                if ui.add(egui::Button::new("Next").rounding(14.0)).clicked() && st.scene_idx + 1 < scenes.len() {
                    st.scene_idx += 1;
                    st.scene_elapsed = 0.0;
                }
                if ui.add(egui::Button::new("Replay").rounding(14.0)).clicked() {
                    st.scene_idx = 0;
                    st.scene_elapsed = 0.0;
                    st.playing = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Exit").rounding(14.0)).clicked() {
                        st.started_cinematic = false;
                        actions.exit_encore = true;
                    }
                    if ui.add(egui::Button::new(egui::RichText::new("Export Card").color(INK_BLACK)).fill(accent).rounding(14.0)).clicked() {
                        st.show_export_modal = true;
                        st.preview_dirty = true;
                    }
                    if ui.add(egui::Button::new("View All Stats").rounding(14.0)).clicked() {
                        st.show_all_stats = true;
                    }
                });
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_all_stats_view(
    ui: &mut Ui,
    rect: Rect,
    rep: &EncoreReport,
    st: &mut EncorePlayerState,
    accent: Color32,
    user_name: &str,
    covers: &CoverManager,
    actions: &mut EncoreViewActions,
) {
    ui.allocate_ui_at_rect(rect.shrink(24.0), |ui| {
        ui.horizontal(|ui| {
            let disp_name = if user_name.trim().is_empty() { "Listener" } else { user_name.trim() };
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(format!("UPHOLD ENCORE · {} REPORT", rep.year)).family(widgets::bold()).size(19.0).color(WARM_WHITE));
                ui.label(egui::RichText::new(format!("Prepared for {disp_name}")).size(12.0).color(WARM_MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("Back to Recap").rounding(14.0)).clicked() {
                    st.show_all_stats = false;
                }
                if ui.add(egui::Button::new(egui::RichText::new("Export 1080×1920 PNG").color(INK_BLACK)).fill(accent).rounding(14.0)).clicked() {
                    st.show_export_modal = true;
                    st.preview_dirty = true;
                }
            });
        });
        ui.add_space(14.0);

        egui::ScrollArea::vertical().id_salt("encore_all_stats_scroll").show(ui, |ui| {
            let avail_w = ui.available_width().max(300.0);
            let kpi_cols = if avail_w >= 680.0 { 4 } else { 2 };
            let gap = 12.0_f32;
            let kpi_w = ((avail_w - gap * (kpi_cols as f32 - 1.0)) / kpi_cols as f32).floor();
            let kpis = [
                ("TOTAL PLAYTIME", fmt_duration_hm(rep.total_listening_sec), format!("{} minutes", fmt_minutes(rep.total_listening_sec))),
                ("QUALIFIED PLAYS", rep.total_qualified_plays.to_string(), format!("{} unique tracks", rep.unique_tracks_played)),
                ("ACTIVE DAYS", rep.active_days.to_string(), format!("{} day best streak", rep.longest_streak_days)),
                (
                    "PEAK RHYTHM",
                    rep.peak_hour.map(|(h, _)| format_hour_label(h)).unwrap_or_else(|| "—".to_string()),
                    rep.top_month.map(|(m, s)| format!("Top month #{m} ({})", fmt_duration_hm(s))).unwrap_or_else(|| format!("{} artists", rep.unique_artists)),
                ),
            ];
            for chunk in kpis.chunks(kpi_cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    for (lbl, val, sub) in chunk {
                        let (r, _) = ui.allocate_exact_size(vec2(kpi_w, 86.0), Sense::hover());
                        ui.painter().rect_filled(r, 12.0, INK_SURFACE);
                        ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
                        ui.painter().text(pos2(r.min.x + 14.0, r.min.y + 18.0), Align2::LEFT_CENTER, *lbl, FontId::new(10.0, widgets::bold()), accent);
                        ui.painter().text(pos2(r.min.x + 14.0, r.min.y + 44.0), Align2::LEFT_CENTER, val, FontId::new(22.0, widgets::bold()), WARM_WHITE);
                        ui.painter().text(pos2(r.min.x + 14.0, r.min.y + 68.0), Align2::LEFT_CENTER, sub, FontId::new(11.5, egui::FontFamily::Proportional), WARM_MUTED);
                    }
                });
                ui.add_space(gap);
            }

            let two_col = avail_w >= 680.0;
            let card_w = if two_col { ((avail_w - gap) * 0.5).floor() } else { avail_w };

            let draw_songs_card = |ui: &mut Ui, cw: f32| {
                let card_h = 54.0 + (rep.top_tracks.len().max(1) as f32) * 52.0;
                let (r, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
                ui.painter().rect_filled(r, 12.0, INK_SURFACE);
                ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
                ui.painter().text(pos2(r.min.x + 16.0, r.min.y + 22.0), Align2::LEFT_CENTER, "TOP 5 SONGS", FontId::new(11.5, widgets::bold()), accent);
                let max_p = rep.top_tracks.first().map(|t| t.qualified_plays.max(1)).unwrap_or(1) as f32;
                for (i, t) in rep.top_tracks.iter().enumerate() {
                    let y = r.min.y + 58.0 + i as f32 * 52.0;
                    let cov_r = Rect::from_center_size(pos2(r.min.x + 34.0, y), vec2(34.0, 34.0));
                    let stub = uphold_core::models::Track {
                        id: t.track_id.clone(),
                        title: t.title.clone(),
                        artist: t.artist.clone(),
                        album: None,
                        duration: 0.0,
                        artwork_url: t.artwork_url.clone(),
                        stream_url: None,
                        local_path: None,
                        is_local: false,
                        liked: false,
                        play_count: 0,
                        source: String::new(),
                    };
                    widgets::artwork(ui, cov_r, covers.get_for_track(&stub), 6.0, INK_BLACK);
                    ui.painter().text(pos2(r.min.x + 62.0, y - 8.0), Align2::LEFT_CENTER, format!("{}. {}", i + 1, t.title), FontId::new(13.0, widgets::semibold()), WARM_WHITE);
                    ui.painter().text(pos2(r.min.x + 62.0, y + 9.0), Align2::LEFT_CENTER, &t.artist, FontId::new(11.0, egui::FontFamily::Proportional), WARM_MUTED);
                    ui.painter().text(pos2(r.max.x - 16.0, y - 6.0), Align2::RIGHT_CENTER, format!("{} plays", t.qualified_plays), FontId::new(12.0, widgets::semibold()), WARM_WHITE);
                    let bar_w = (cw - 80.0).max(60.0) * (t.qualified_plays as f32 / max_p);
                    ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x + 62.0, y + 18.0), vec2(bar_w * 0.45, 2.5)), 1.5, accent);
                }
            };

            let draw_artists_card = |ui: &mut Ui, cw: f32| {
                let card_h = 54.0 + (rep.top_artists.len().max(1) as f32) * 52.0;
                let (r, _) = ui.allocate_exact_size(vec2(cw, card_h), Sense::hover());
                ui.painter().rect_filled(r, 12.0, INK_SURFACE);
                ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
                ui.painter().text(pos2(r.min.x + 16.0, r.min.y + 22.0), Align2::LEFT_CENTER, "TOP 5 ARTISTS", FontId::new(11.5, widgets::bold()), accent);
                let max_s = rep.top_artists.first().map(|a| a.listening_sec.max(1.0)).unwrap_or(1.0) as f32;
                for (i, a) in rep.top_artists.iter().enumerate() {
                    let y = r.min.y + 58.0 + i as f32 * 52.0;
                    let pic_r = Rect::from_center_size(pos2(r.min.x + 34.0, y), vec2(34.0, 34.0));
                    let primary = uphold_core::primary_artist_name(&a.artist);
                    widgets::artwork(ui, pic_r, covers.get_for_artist_name(primary, &[]), 17.0, INK_BLACK);
                    ui.painter().text(pos2(r.min.x + 62.0, y - 4.0), Align2::LEFT_CENTER, format!("{}. {}", i + 1, a.artist), FontId::new(13.0, widgets::semibold()), WARM_WHITE);
                    ui.painter().text(pos2(r.max.x - 16.0, y - 4.0), Align2::RIGHT_CENTER, fmt_duration_hm(a.listening_sec), FontId::new(12.0, widgets::semibold()), WARM_WHITE);
                    let bar_w = (cw - 80.0).max(60.0) * (a.listening_sec as f32 / max_s);
                    ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x + 62.0, y + 12.0), vec2(bar_w * 0.45, 2.5)), 1.5, accent);
                }
            };

            if two_col {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    draw_songs_card(ui, card_w);
                    draw_artists_card(ui, card_w);
                });
            } else {
                draw_songs_card(ui, card_w);
                ui.add_space(gap);
                draw_artists_card(ui, card_w);
            }

            ui.add_space(gap);
            if !rep.top_albums.is_empty() || !rep.top_playlists.is_empty() {
                let rows = rep.top_albums.len().max(rep.top_playlists.len()).max(1);
                let card_h = 54.0 + rows as f32 * 48.0;
                let (r, _) = ui.allocate_exact_size(vec2(avail_w, card_h), Sense::hover());
                ui.painter().rect_filled(r, 12.0, INK_SURFACE);
                ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
                ui.painter().text(pos2(r.min.x + 16.0, r.min.y + 22.0), Align2::LEFT_CENTER, "TOP ALBUMS & PLAYLISTS", FontId::new(11.5, widgets::bold()), accent);
                let mid_x = r.min.x + avail_w * 0.5 + 8.0;
                for (i, al) in rep.top_albums.iter().enumerate() {
                    let y = r.min.y + 56.0 + i as f32 * 48.0;
                    let cov_r = Rect::from_center_size(pos2(r.min.x + 34.0, y), vec2(32.0, 32.0));
                    let stub = uphold_core::models::Track {
                        id: format!("enc-alb-{}", al.album_key),
                        title: al.title.clone(),
                        artist: al.artist.clone(),
                        album: Some(al.title.clone()),
                        duration: 0.0,
                        artwork_url: al.artwork_url.clone(),
                        stream_url: None,
                        local_path: None,
                        is_local: false,
                        liked: false,
                        play_count: 0,
                        source: String::new(),
                    };
                    widgets::artwork(ui, cov_r, covers.get_for_track(&stub), 6.0, INK_BLACK);
                    ui.painter().text(pos2(r.min.x + 60.0, y), Align2::LEFT_CENTER, format!("{}. {} — {}", i + 1, al.title, fmt_duration_hm(al.listening_sec)), FontId::new(12.5, widgets::semibold()), WARM_WHITE);
                }
                for (i, pl) in rep.top_playlists.iter().enumerate() {
                    let y = r.min.y + 56.0 + i as f32 * 48.0;
                    ui.painter().text(pos2(mid_x, y), Align2::LEFT_CENTER, format!("Playlist #{}: {} ({})", i + 1, pl.name, fmt_duration_hm(pl.listening_sec)), FontId::new(12.5, egui::FontFamily::Proportional), WARM_MUTED);
                }
            }

            if let Some(ref mrd) = rep.most_replayed_day {
                ui.add_space(gap);
                let (r, _) = ui.allocate_exact_size(vec2(avail_w, 56.0), Sense::hover());
                ui.painter().rect_filled(r, 12.0, INK_SURFACE);
                ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0_f32, widgets::with_alpha(accent, 90)));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("You played {} {} times on {}", mrd.title, mrd.plays, mrd.date.format("%b %d, %Y")),
                    FontId::new(13.5, widgets::semibold()),
                    accent,
                );
            }
            ui.add_space(24.0);
        });
    });
}

fn render_export_modal(
    ui: &mut Ui,
    rect: Rect,
    rep: &EncoreReport,
    st: &mut EncorePlayerState,
    accent: Color32,
    user_name: &str,
    covers: &CoverManager,
) {
    if st.preview_dirty {
        st.preview_dirty = false;
        let cover_img = if st.export_opts.include_private_artwork {
            load_top_cover_rgba(rep, covers)
        } else {
            None
        };
        let rgba = render_encore_share_card_rgba(rep, &st.export_opts, accent, user_name, cover_img.as_ref());
        let mut png_bytes = Vec::new();
        let dyn_img = image::DynamicImage::ImageRgba8(rgba.clone());
        let _ = dyn_img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png);
        st.preview_png_bytes = Some(png_bytes);

        let thumb = image::imageops::resize(&rgba, 270, 480, image::imageops::FilterType::Triangle);
        let color_img = egui::ColorImage::from_rgba_unmultiplied([270, 480], thumb.as_raw());
        st.preview_tex = Some(ui.ctx().load_texture("encore_export_preview", color_img, egui::TextureOptions::LINEAR));
    }

    let _ = rect;
    let sr = ui.ctx().screen_rect();
    egui::Area::new(egui::Id::new("encore_export_fullscreen"))
        .order(egui::Order::Foreground)
        .fixed_pos(sr.min)
        .show(ui.ctx(), |ui| {
            ui.set_min_size(sr.size());
            ui.painter().rect_filled(sr, 0.0, Color32::from_rgba_unmultiplied(8, 7, 6, 248));
            let inner = sr.shrink(if sr.width() < 520.0 { 16.0 } else { 32.0 });
            ui.allocate_ui_at_rect(inner, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Export Encore Card (1080×1920)").family(widgets::bold()).size(if sr.width() < 520.0 { 15.0 } else { 18.0 }).color(WARM_WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Close").rounding(14.0)).clicked() {
                            st.show_export_modal = false;
                            st.preview_tex = None;
                        }
                    });
                });
                ui.add_space(12.0);
                let stacked = sr.width() < 640.0;
                let prev_h = if stacked {
                    (inner.height() * 0.44).clamp(220.0, 420.0)
                } else {
                    (inner.height() - 60.0).clamp(320.0, 820.0)
                };
                let prev_w = (prev_h * (1080.0 / 1920.0)).round();
                egui::ScrollArea::vertical().id_salt("encore_export_modal_scroll").show(ui, |ui| {
                    let render_opts = |ui: &mut Ui, st: &mut EncorePlayerState| {
                        ui.label(egui::RichText::new("Visible Stats").family(widgets::semibold()).size(14.0).color(WARM_WHITE));
                        let mut changed = false;
                        changed |= ui.checkbox(&mut st.export_opts.show_minutes, "Minutes listened").changed();
                        changed |= ui.checkbox(&mut st.export_opts.show_plays, "Qualified plays").changed();
                        changed |= ui.checkbox(&mut st.export_opts.show_top_track, "Top 5 songs").changed();
                        changed |= ui.checkbox(&mut st.export_opts.show_top_artist, "Top 5 artists").changed();
                        changed |= ui.checkbox(&mut st.export_opts.show_top_album, "Top album").changed();
                        changed |= ui.checkbox(&mut st.export_opts.show_streak_hour, "Streak & peak hour").changed();
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Privacy (Excluded by Default)").family(widgets::semibold()).size(14.0).color(accent));
                        changed |= ui.checkbox(&mut st.export_opts.include_playlist_names, "Include personal playlist names").changed();
                        changed |= ui.checkbox(&mut st.export_opts.include_username, "Include username").changed();
                        changed |= ui.checkbox(&mut st.export_opts.include_private_artwork, "Include artwork (uses abstract vinyl art when off)").changed();
                        if changed {
                            st.preview_dirty = true;
                        }
                        ui.add_space(18.0);
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Save 1080×1920 PNG").family(widgets::bold()).color(INK_BLACK))
                                    .fill(accent)
                                    .rounding(18.0)
                                    .min_size(vec2(200.0, 42.0)),
                            )
                            .clicked()
                        {
                            if let Some(ref bytes) = st.preview_png_bytes {
                                #[cfg(not(target_os = "android"))]
                                {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_file_name(format!("uphold-encore-{}.png", rep.year))
                                        .add_filter("PNG Image", &["png"])
                                        .save_file()
                                    {
                                        match std::fs::write(&path, bytes) {
                                            Ok(_) => st.export_status = Some(format!("Saved to {}", path.display())),
                                            Err(e) => st.export_status = Some(format!("Save failed: {e}")),
                                        }
                                    }
                                }
                                #[cfg(target_os = "android")]
                                {
                                    let _ = bytes;
                                    st.export_status = Some("PNG rendered (Android file picker not available)".to_string());
                                }
                            }
                        }
                        if let Some(ref msg) = st.export_status {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(msg).size(12.0).color(WARM_MUTED));
                        }
                    };
                    if stacked {
                        ui.vertical_centered(|ui| {
                            if let Some(ref tex) = st.preview_tex {
                                ui.image((tex.id(), vec2(prev_w, prev_h)));
                            }
                        });
                        ui.add_space(16.0);
                        ui.vertical(|ui| render_opts(ui, st));
                    } else {
                        ui.horizontal(|ui| {
                            if let Some(ref tex) = st.preview_tex {
                                ui.image((tex.id(), vec2(prev_w, prev_h)));
                            }
                            ui.add_space(28.0);
                            ui.vertical(|ui| render_opts(ui, st));
                        });
                    }
                });
            });
        });
}

fn load_top_cover_rgba(_rep: &EncoreReport, _covers: &CoverManager) -> Option<image::RgbaImage> {
    None
}

pub fn render_encore_share_card_rgba(
    rep: &EncoreReport,
    opts: &EncoreExportOptions,
    accent: Color32,
    user_name: &str,
    cover_art: Option<&image::RgbaImage>,
) -> image::RgbaImage {
    let w = 1080u32;
    let h = 1920u32;
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([11, 10, 9, 255]));

    let cx = 540.0_f32;
    let cy = 500.0_f32;
    let ar = accent.r() as f32;
    let ag = accent.g() as f32;
    let ab = accent.b() as f32;

    // Draw concentric vinyl grooves + radial accent glow
    for y in 0..h {
        let dy = y as f32 - cy;
        for x in 0..w {
            let dx = x as f32 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 460.0 {
                let ring = ((dist * 0.22).sin() * 0.5 + 0.5).powf(6.0);
                let glow = (1.0 - (dist / 460.0)).powf(2.4) * 0.16;
                let p = img.get_pixel_mut(x, y);
                let add_w = ring * 18.0;
                p[0] = (p[0] as f32 + add_w + ar * glow).min(255.0) as u8;
                p[1] = (p[1] as f32 + add_w + ag * glow).min(255.0) as u8;
                p[2] = (p[2] as f32 + add_w + ab * glow).min(255.0) as u8;
            }
        }
    }

    // Center artwork or original abstract vinyl sleeve center
    if let Some(art) = cover_art {
        let resized = image::imageops::resize(art, 420, 420, image::imageops::FilterType::Lanczos3);
        image::imageops::overlay(&mut img, &resized, 540 - 210, 500 - 210);
    } else {
        for y in (500 - 150)..=(500 + 150) {
            let dy = y as f32 - cy;
            for x in (540 - 150)..=(540 + 150) {
                let dx = x as f32 - cx;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= 145.0 && d >= 28.0 {
                    let p = img.get_pixel_mut(x, y);
                    p[0] = accent.r();
                    p[1] = accent.g();
                    p[2] = accent.b();
                } else if d < 28.0 {
                    let p = img.get_pixel_mut(x, y);
                    *p = image::Rgba([11, 10, 9, 255]);
                }
            }
        }
    }

    let font_bold = FontRef::try_from_slice(include_bytes!("../../assets/fonts/PlusJakartaSans-Bold.ttf")).unwrap();
    let font_reg = FontRef::try_from_slice(include_bytes!("../../assets/fonts/PlusJakartaSans-Regular.ttf")).unwrap();

    draw_text(&mut img, &font_bold, 32.0, 96.0, 110.0, &format!("UPHOLD ENCORE · {}", rep.year), [accent.r(), accent.g(), accent.b()]);
    if opts.include_username && !user_name.trim().is_empty() {
        draw_text(&mut img, &font_reg, 28.0, 96.0, 156.0, user_name, [168, 162, 152]);
    }

    let mut y_cursor = 1010.0_f32;
    if opts.show_minutes {
        draw_text(&mut img, &font_bold, 102.0, 96.0, y_cursor, &format!("{} MIN", fmt_minutes(rep.total_listening_sec)), [245, 242, 236]);
        y_cursor += 64.0;
    }
    if opts.show_plays {
        draw_text(&mut img, &font_reg, 30.0, 96.0, y_cursor, &format!("{} qualified plays · {} active days", rep.total_qualified_plays, rep.active_days), [168, 162, 152]);
        y_cursor += 54.0;
    }
    if opts.show_top_album {
        if let Some(al) = rep.top_albums.first() {
            draw_text(&mut img, &font_bold, 34.0, 96.0, y_cursor, &format!("TOP ALBUM  ·  {}", al.title), [245, 242, 236]);
            y_cursor += 62.0;
        }
    }

    let trunc_card = |s: &str, max_c: usize| -> String {
        if s.chars().count() > max_c {
            format!("{}…", s.chars().take(max_c - 1).collect::<String>())
        } else {
            s.to_string()
        }
    };

    if opts.show_top_track || opts.show_top_artist {
        let col_top_y = y_cursor + 12.0;
        if opts.show_top_track {
            draw_text(&mut img, &font_bold, 24.0, 96.0, col_top_y, "TOP 5 SONGS", [accent.r(), accent.g(), accent.b()]);
            for (i, tr) in rep.top_tracks.iter().take(5).enumerate() {
                draw_text(&mut img, &font_bold, 28.0, 96.0, col_top_y + 46.0 + i as f32 * 52.0, &format!("{}. {}", i + 1, trunc_card(&tr.title, 20)), [245, 242, 236]);
            }
        }
        if opts.show_top_artist {
            let ax = if opts.show_top_track { 560.0 } else { 96.0 };
            draw_text(&mut img, &font_bold, 24.0, ax, col_top_y, "TOP 5 ARTISTS", [accent.r(), accent.g(), accent.b()]);
            for (i, ar_s) in rep.top_artists.iter().take(5).enumerate() {
                draw_text(&mut img, &font_bold, 28.0, ax, col_top_y + 46.0 + i as f32 * 52.0, &format!("{}. {}", i + 1, trunc_card(&ar_s.artist, 18)), [245, 242, 236]);
            }
        }
        y_cursor = col_top_y + 318.0;
    }

    if opts.include_playlist_names {
        if let Some(pl) = rep.top_playlists.first() {
            draw_text(&mut img, &font_reg, 28.0, 96.0, y_cursor, &format!("TOP PLAYLIST  ·  {}", pl.name), [168, 162, 152]);
            y_cursor += 46.0;
        }
    }
    if opts.show_streak_hour {
        let pk = rep.peak_hour.map(|(h, _)| format_hour_label(h)).unwrap_or_else(|| "—".to_string());
        draw_text(&mut img, &font_reg, 28.0, 96.0, y_cursor, &format!("Longest streak: {} days · Peak hour: {}", rep.longest_streak_days, pk), [168, 162, 152]);
    }

    draw_text(&mut img, &font_reg, 24.0, 96.0, 1840.0, "YOUR YEAR, PRESSED INTO VINYL", [108, 103, 96]);
    img
}

fn draw_text(img: &mut image::RgbaImage, font: &FontRef, px_size: f32, x0: f32, y_baseline: f32, text: &str, rgb: [u8; 3]) {
    let scale = PxScale::from(px_size);
    let scaled = font.as_scaled(scale);
    let mut pen_x = x0;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    let (w, h) = (img.width() as i32, img.height() as i32);
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(pen_x, y_baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && px < w && py >= 0 && py < h {
                    let a = cov.clamp(0.0, 1.0);
                    let dst = img.get_pixel_mut(px as u32, py as u32);
                    dst[0] = (dst[0] as f32 * (1.0 - a) + rgb[0] as f32 * a) as u8;
                    dst[1] = (dst[1] as f32 * (1.0 - a) + rgb[1] as f32 * a) as u8;
                    dst[2] = (dst[2] as f32 * (1.0 - a) + rgb[2] as f32 * a) as u8;
                }
            });
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uphold_db::encore::{EncoreAlbumStat, EncoreArtistStat, EncorePlaylistStat, EncoreTrackStat};

    fn sample_report() -> EncoreReport {
        EncoreReport {
            year: 2026,
            available_years: vec![2026],
            is_year_to_date: true,
            recorded_since: None,
            history_began_this_year: true,
            total_listening_sec: 12450.0,
            total_qualified_plays: 42,
            unique_tracks_played: 15,
            top_tracks: vec![EncoreTrackStat {
                track_id: "t1".into(),
                title: "夜に駆ける (Very Long Japanese & English Title)".into(),
                artist: "YOASOBI".into(),
                artwork_url: None,
                qualified_plays: 12,
                listening_sec: 3200.0,
            }],
            top_artists: vec![EncoreArtistStat {
                artist: "YOASOBI".into(),
                listening_sec: 4800.0,
                qualified_plays: 16,
            }],
            top_albums: vec![EncoreAlbumStat {
                album_key: "a1".into(),
                title: "THE BOOK".into(),
                artist: "YOASOBI".into(),
                artwork_url: None,
                listening_sec: 4100.0,
            }],
            top_playlists: vec![EncorePlaylistStat {
                playlist_id: "p1".into(),
                name: "Private Crush Mix".into(),
                listening_sec: 1800.0,
            }],
            active_days: 14,
            longest_streak_days: 5,
            monthly_seconds: [0.0, 2000.0, 10450.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            top_month: Some((3, 10450.0)),
            peak_hour: Some((22, 5000.0)),
            unique_artists: 8,
            first_time_artists_count: 8,
            most_replayed_day: None,
            top_artist_share_pct: Some(38.5),
            top_genres: vec![("J-Pop".into(), 4800.0)],
            top_album_artwork_url: None,
        }
    }

    #[test]
    fn test_share_card_1080x1920_png_and_scenes() {
        let rep = sample_report();
        let scenes = build_active_scenes(&rep);
        assert_eq!(scenes.first().copied(), Some(EncoreScene::Intro));
        assert_eq!(scenes.last().copied(), Some(EncoreScene::Keepsake));

        let opts = EncoreExportOptions::default();
        assert!(!opts.include_playlist_names);
        assert!(!opts.include_username);
        assert!(!opts.include_private_artwork);

        let img = render_encore_share_card_rgba(&rep, &opts, FALLBACK_ACCENT, "SecretUser", None);
        assert_eq!(img.dimensions(), (1080, 1920));
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        assert!(buf.starts_with(&[137, 80, 78, 71]));
    }
}
