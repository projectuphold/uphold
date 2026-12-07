use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke, TextureHandle, Ui};
use uphold_audio::{AudioStatus, PlaybackState};
use uphold_core::models::LyricsData;
use crate::theme::ThemePalette;
use crate::views::fullscreen::layout_word_synced_lyric;
use crate::widgets::{self, Icon};

const OUTLINE_LOGO_BYTES: &[u8] = include_bytes!("../../../../assets/brand/uphold_logo_outline.png");

pub const ISLAND_WINDOW_TITLE: &str = "UPHOLD Island";
pub const MINIMAL_W: f32 = 256.0;
pub const MINIMAL_H: f32 = 36.0;
pub const PEEK_W: f32 = 358.0;
pub const PEEK_H: f32 = 64.0;
pub const EXPANDED_W: f32 = 488.0;
pub const EXPANDED_H: f32 = 236.0;
pub const ISLAND_TOP_MARGIN: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IslandPhase {
    #[default]
    Minimal,
    Peek,
    Expanded,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DynamicIslandAction {
    None,
    ExpandFull,
    TogglePlay,
    Prev,
    Next,
    Seek(f64),
    SetVolume(f32),
    ToggleMute,
    ToggleRepeat,
    ToggleShuffle,
    ToggleLike,
    TogglePinBig,
    OpenMainWindow,
    CloseIsland,
}

#[derive(Default)]
pub struct DynamicIslandState {
    pub phase: IslandPhase,
    pub pinned_expanded: bool,
    pub peek_until: f64,
    pub last_hover_time: f64,
    pub last_track_id: Option<String>,
    pub was_playing: bool,
    pub lyric_scroll_y: f32,
    pub accent_bar_y: f32,
    pub accent_bar_h: f32,
    pub eq_levels: [f32; 4],
    pub last_lyric_track_id: Option<String>,
    pub last_win_size: (i32, i32),
    pub last_win_pos: (i32, i32),
    pub last_rgn_key: (i32, i32, i32),
    pub topmost_frames: u8,
    pub last_topmost_pulse: f64,
    pub was_open: bool,
    pub outline_logo: Option<TextureHandle>,
    pub grad_rgb: [[f32; 3]; 3],
    pub grad_inited: bool,
    pub cached_monitor_w_px: f32,
    pub cached_monitor_left_px: f32,
    pub cached_monitor_top_px: f32,
    pub cached_monitor_w_at: f64,
}

pub struct IslandDeferredShared {
    pub state: DynamicIslandState,
    pub status: Option<AudioStatus>,
    pub cover: Option<TextureHandle>,
    pub art_palette: Option<[Color32; 4]>,
    pub lyrics: LyricsData,
    pub lyric_offset: f64,
    pub palette: Option<ThemePalette>,
    pub cur_liked: bool,
    pub is_repeat: bool,
    pub is_shuffle: bool,
    pub simple_mode: bool,
    pub hidden_to_tray: bool,
    pub monitor_left: f32,
    pub monitor_top: f32,
    pub monitor_w: f32,
    pub pending_action: DynamicIslandAction,
}

impl Default for IslandDeferredShared {
    fn default() -> Self {
        Self {
            state: DynamicIslandState::default(),
            status: None,
            cover: None,
            art_palette: None,
            lyrics: LyricsData::default(),
            lyric_offset: 0.0,
            palette: None,
            cur_liked: false,
            is_repeat: false,
            is_shuffle: false,
            simple_mode: false,
            hidden_to_tray: false,
            monitor_left: 0.0,
            monitor_top: 0.0,
            monitor_w: 1920.0,
            pending_action: DynamicIslandAction::None,
        }
    }
}

impl DynamicIslandState {
    pub fn ensure_outline_logo(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        if self.outline_logo.is_none() {
            if let Ok(img) = image::load_from_memory(OUTLINE_LOGO_BYTES) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                self.outline_logo = Some(ctx.load_texture(
                    "uphold_island_outline_logo",
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        self.outline_logo.as_ref()
    }
}

pub fn island_dims_for_phase(phase_f: f32) -> (f32, f32, f32) {
    let p = phase_f.clamp(0.0, 2.0);
    if p <= 1.0 {
        let w = MINIMAL_W + (PEEK_W - MINIMAL_W) * p;
        let h = MINIMAL_H + (PEEK_H - MINIMAL_H) * p;
        let r = 18.0 + 6.0 * p;
        (w.round(), h.round(), r)
    } else {
        let t = p - 1.0;
        let w = PEEK_W + (EXPANDED_W - PEEK_W) * t;
        let h = PEEK_H + (EXPANDED_H - PEEK_H) * t;
        let r = 24.0 + 4.0 * t;
        (w.round(), h.round(), r)
    }
}

fn clamp_island_bg_color(c: Color32, base: Color32) -> [f32; 3] {
    let r = c.r() as f32;
    let g = c.g() as f32;
    let b = c.b() as f32;
    let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
    let scale = if lum > 0.28 {
        0.24 / lum.max(0.001)
    } else if lum < 0.05 {
        0.09 / lum.max(0.02)
    } else {
        0.72
    };
    let nr = (r * scale).clamp(12.0, 62.0);
    let ng = (g * scale).clamp(12.0, 62.0);
    let nb = (b * scale).clamp(16.0, 68.0);
    let mix_t = 0.76;
    [
        base.r() as f32 * (1.0 - mix_t) + nr * mix_t,
        base.g() as f32 * (1.0 - mix_t) + ng * mix_t,
        base.b() as f32 * (1.0 - mix_t) + nb * mix_t,
    ]
}

fn vivid_island_accent(pal: [Color32; 4], fallback: Color32) -> [f32; 3] {
    let mut best = fallback;
    let mut best_sat = -1.0f32;
    for c in pal {
        let mx = c.r().max(c.g()).max(c.b()) as f32;
        let mn = c.r().min(c.g()).min(c.b()) as f32;
        let sat = (mx - mn) + mx * 0.2;
        if sat > best_sat {
            best_sat = sat;
            best = c;
        }
    }
    if best_sat < 26.0 {
        return [fallback.r() as f32, fallback.g() as f32, fallback.b() as f32];
    }
    let lum = (0.2126 * best.r() as f32 + 0.7152 * best.g() as f32 + 0.0722 * best.b() as f32) / 255.0;
    let lift = if lum < 0.45 { (0.58 / lum.max(0.12)).min(2.2) } else { 1.0 };
    [
        (best.r() as f32 * lift).clamp(80.0, 250.0),
        (best.g() as f32 * lift).clamp(80.0, 250.0),
        (best.b() as f32 * lift).clamp(88.0, 255.0),
    ]
}

fn paint_island_gradient(painter: &egui::Painter, rect: Rect, rounding: f32, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    let r = rounding.min(rect.width() * 0.5).min(rect.height() * 0.5).max(0.0);
    let corner_steps = 8usize;
    let mut ring: Vec<egui::Pos2> = Vec::with_capacity((corner_steps + 1) * 4);
    let corners = [
        (pos2(rect.max.x - r, rect.min.y + r), -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0_f32, std::f32::consts::FRAC_PI_2),
        (pos2(rect.min.x + r, rect.max.y - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (pos2(rect.min.x + r, rect.min.y + r), std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    for (c, a0, a1) in corners {
        for i in 0..=corner_steps {
            let t = i as f32 / corner_steps as f32;
            let ang = a0 + (a1 - a0) * t;
            ring.push(pos2(c.x + ang.cos() * r, c.y + ang.sin() * r));
        }
    }
    let w = rect.width().max(1.0);
    let sample_col = |x: f32| -> Color32 {
        let u = ((x - rect.min.x) / w).clamp(0.0, 1.0);
        widgets::mix(left, right, u)
    };
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: sample_col(center.x),
    });
    for pt in &ring {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *pt,
            uv: egui::epaint::WHITE_UV,
            color: sample_col(pt.x),
        });
    }
    let count = ring.len() as u32;
    for i in 0..count {
        let next = (i + 1) % count;
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + next]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[allow(clippy::too_many_arguments)]
pub fn render_island_ui(
    ui: &mut Ui,
    status: &AudioStatus,
    cover: Option<&TextureHandle>,
    outline_logo: Option<&TextureHandle>,
    art_palette: Option<[Color32; 4]>,
    simple_mode: bool,
    grad_rgb: &mut [[f32; 3]; 3],
    grad_inited: &mut bool,
    lyrics: &LyricsData,
    lyric_offset_sec: f64,
    lyric_scroll_y: &mut f32,
    accent_bar_y: &mut f32,
    accent_bar_h: &mut f32,
    eq_levels: &mut [f32; 4],
    is_liked: bool,
    is_repeat: bool,
    is_shuffle: bool,
    pinned_big: bool,
    palette: &ThemePalette,
    phase_f: f32,
) -> (DynamicIslandAction, bool) {
    let mut action = DynamicIslandAction::None;
    let rect = ui.max_rect();
    let p = ui.painter();
    let is_playing = status.state == PlaybackState::Playing;
    let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.1);
    update_eq_levels(eq_levels, &status.spectrum_bands, is_playing, dt);

    let (_, _, radius) = island_dims_for_phase(phase_f);
    let rounding = Rounding::same(radius);

    let bg_fill = if palette.is_apple {
        Color32::from_rgb(18, 18, 22)
    } else if palette.is_liquid {
        Color32::from_rgb(11, 13, 21)
    } else {
        Color32::from_rgb(10, 10, 14)
    };

    let target_rgb = if let (false, Some(ap)) = (simple_mode, art_palette) {
        [
            clamp_island_bg_color(ap[0], bg_fill),
            clamp_island_bg_color(ap[3], bg_fill),
            vivid_island_accent(ap, palette.accent),
        ]
    } else {
        [
            [bg_fill.r() as f32, bg_fill.g() as f32, bg_fill.b() as f32],
            [bg_fill.r() as f32, bg_fill.g() as f32, bg_fill.b() as f32],
            [palette.accent.r() as f32, palette.accent.g() as f32, palette.accent.b() as f32],
        ]
    };
    if !*grad_inited {
        *grad_rgb = target_rgb;
        *grad_inited = true;
    } else {
        let lerp_t = (dt * 4.8).clamp(0.0, 1.0);
        for slot in 0..3 {
            for ch in 0..3 {
                grad_rgb[slot][ch] += (target_rgb[slot][ch] - grad_rgb[slot][ch]) * lerp_t;
            }
        }
    }
    let grad_left = Color32::from_rgb(grad_rgb[0][0] as u8, grad_rgb[0][1] as u8, grad_rgb[0][2] as u8);
    let grad_right = Color32::from_rgb(grad_rgb[1][0] as u8, grad_rgb[1][1] as u8, grad_rgb[1][2] as u8);
    let adaptive_accent = Color32::from_rgb(grad_rgb[2][0] as u8, grad_rgb[2][1] as u8, grad_rgb[2][2] as u8);

    let mut island_palette = palette.clone();
    if !simple_mode && art_palette.is_some() {
        island_palette.accent = adaptive_accent;
    }

    let border_col = if is_playing {
        Color32::from_rgba_unmultiplied(
            island_palette.accent.r(),
            island_palette.accent.g(),
            island_palette.accent.b(),
            (84.0 + 40.0 * (phase_f * 0.5).clamp(0.0, 1.0)) as u8,
        )
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 32)
    };

    let inner_r = rect.shrink(1.5);
    let inner_rad = (radius - 1.5).max(8.0);
    if simple_mode || art_palette.is_none() {
        p.rect_filled(inner_r, egui::Rounding::same(inner_rad), bg_fill);
    } else {
        paint_island_gradient(p, inner_r, inner_rad, grad_left, grad_right);
    }
    p.rect_stroke(inner_r, egui::Rounding::same(inner_rad), Stroke::new(1.0_f32, Color32::from_white_alpha(26)));

    let hovered = ui.rect_contains_pointer(rect);
    let palette = &island_palette;

    if phase_f < 0.45 {
        render_minimal(ui, rect, status, cover, outline_logo, eq_levels, palette, is_playing, &mut action);
    } else if phase_f < 1.45 {
        let a = if phase_f < 1.0 {
            ((phase_f - 0.45) / 0.55).clamp(0.0, 1.0)
        } else {
            (1.0 - (phase_f - 1.0) / 0.45).clamp(0.0, 1.0)
        };
        render_peek(ui, rect, status, cover, eq_levels, palette, is_playing, a.max(0.25), &mut action);
    } else {
        let a = ((phase_f - 1.45) / 0.55).clamp(0.0, 1.0);
        render_expanded(
            ui,
            rect,
            status,
            cover,
            lyrics,
            lyric_offset_sec,
            lyric_scroll_y,
            accent_bar_y,
            accent_bar_h,
            eq_levels,
            is_liked,
            is_repeat,
            is_shuffle,
            pinned_big,
            palette,
            is_playing,
            a,
            &mut action,
        );
    }

    (action, hovered)
}

#[allow(clippy::too_many_arguments)]
fn render_minimal(
    ui: &mut Ui,
    r: Rect,
    status: &AudioStatus,
    cover: Option<&TextureHandle>,
    outline_logo: Option<&TextureHandle>,
    eq_levels: &[f32; 4],
    palette: &ThemePalette,
    is_playing: bool,
    action: &mut DynamicIslandAction,
) {
    let p = ui.painter().clone();
    let art_size = 22.0;
    let art_rect = Rect::from_min_size(pos2(r.min.x + 8.0, r.center().y - art_size * 0.5), vec2(art_size, art_size));
    widgets::artwork(
        ui,
        art_rect,
        cover,
        6.5,
        Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), 52),
    );
    if cover.is_none() {
        if let Some(logo) = outline_logo {
            p.image(
                logo.id(),
                art_rect.shrink(2.0),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            widgets::paint_icon(
                &p,
                Rect::from_center_size(art_rect.center(), vec2(12.0, 12.0)),
                Icon::Note,
                palette.accent,
            );
        }
    }

    let right_w = 24.0;
    let right_left = r.max.x - right_w - 10.0;
    if is_playing {
        draw_eq_bars(
            &p,
            right_left,
            r.center().y,
            eq_levels,
            true,
            palette.accent,
            Color32::from_rgb(160, 166, 182),
            12.0,
        );
    } else if let Some(logo) = outline_logo {
        let logo_r = Rect::from_center_size(pos2(r.max.x - 19.0, r.center().y), vec2(19.0, 19.0));
        p.image(
            logo.id(),
            logo_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        draw_eq_bars(
            &p,
            right_left,
            r.center().y,
            eq_levels,
            false,
            palette.accent,
            Color32::from_rgb(160, 166, 182),
            12.0,
        );
    }

    let text_left = art_rect.max.x + 9.0;
    let text_max_w = (right_left - text_left - 8.0).max(20.0);
    let label = match &status.current_track {
        Some(t) => format!("{} - {}", t.title, t.artist),
        None => "UPHOLD".to_string(),
    };
    widgets::marquee_text(
        ui,
        pos2(text_left, r.center().y - 7.5),
        text_max_w,
        &label,
        FontId::new(11.5, widgets::semibold()),
        Color32::from_rgb(244, 246, 252),
    );

    let resp = ui.interact(r, ui.id().with("island_minimal_click"), Sense::click());
    if resp.clicked() {
        *action = DynamicIslandAction::ExpandFull;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_peek(
    ui: &mut Ui,
    r: Rect,
    status: &AudioStatus,
    cover: Option<&TextureHandle>,
    eq_levels: &[f32; 4],
    palette: &ThemePalette,
    is_playing: bool,
    alpha: f32,
    action: &mut DynamicIslandAction,
) {
    let p = ui.painter().clone();
    let fg = Color32::from_rgba_unmultiplied(245, 247, 252, (255.0 * alpha) as u8);
    let dim = Color32::from_rgba_unmultiplied(156, 162, 180, (235.0 * alpha) as u8);

    let art_size = 40.0;
    let art_rect = Rect::from_min_size(pos2(r.min.x + 12.0, r.center().y - art_size * 0.5), vec2(art_size, art_size));
    widgets::artwork(
        ui,
        art_rect,
        cover,
        10.0,
        Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), 56),
    );
    if cover.is_none() {
        widgets::paint_icon(
            &p,
            Rect::from_center_size(art_rect.center(), vec2(18.0, 18.0)),
            Icon::Note,
            palette.accent,
        );
    }

    let top_y = r.min.y + 19.0;
    let close_rect = Rect::from_center_size(pos2(r.max.x - 19.0, top_y), vec2(20.0, 20.0));
    let close_resp = ui.interact(close_rect, ui.id().with("island_peek_close"), Sense::click());
    let close_scale = feedback_scale(ui, close_resp.id, close_resp.hovered(), close_resp.is_pointer_button_down_on());
    if close_resp.hovered() {
        p.circle_filled(close_rect.center(), 9.5 * close_scale, Color32::from_rgba_unmultiplied(244, 63, 94, 48));
    }
    widgets::paint_icon(
        &p,
        Rect::from_center_size(close_rect.center(), vec2(8.8 * close_scale, 8.8 * close_scale)),
        Icon::Close,
        if close_resp.hovered() { Color32::from_rgb(251, 113, 133) } else { dim },
    );
    if close_resp.clicked() {
        *action = DynamicIslandAction::CloseIsland;
    }

    let eq_right = close_rect.min.x - 8.0;
    let eq_left = eq_right - 22.0;
    draw_eq_bars(&p, eq_left, top_y, eq_levels, is_playing, palette.accent, dim, 12.0);

    let text_left = art_rect.max.x + 10.0;
    let text_max_w = (eq_left - text_left - 8.0).max(20.0);
    let (title, artist) = match &status.current_track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("UPHOLD", "Click to expand"),
    };
    widgets::marquee_text(
        ui,
        pos2(text_left, r.min.y + 8.0),
        text_max_w,
        title,
        FontId::new(12.5, widgets::semibold()),
        fg,
    );
    widgets::marquee_text(
        ui,
        pos2(text_left, r.min.y + 24.0),
        text_max_w,
        artist,
        FontId::new(10.5, FontFamily::Proportional),
        dim,
    );

    let bar_y = r.max.y - 12.0;
    let dur = status.duration_sec.max(0.0);
    let pos = status.position_sec.clamp(0.0, dur.max(1.0));
    let frac = if dur > 0.01 { (pos / dur) as f32 } else { 0.0 };

    p.text(
        pos2(text_left, bar_y),
        Align2::LEFT_CENTER,
        fmt_time(pos),
        FontId::new(9.5, FontFamily::Proportional),
        dim,
    );
    p.text(
        pos2(r.max.x - 14.0, bar_y),
        Align2::RIGHT_CENTER,
        fmt_time(dur),
        FontId::new(9.5, FontFamily::Proportional),
        dim,
    );

    let track_l = text_left + 30.0;
    let track_r = r.max.x - 44.0;
    if track_r > track_l + 20.0 {
        let bar_rect = Rect::from_min_max(pos2(track_l, bar_y - 1.5), pos2(track_r, bar_y + 1.5));
        p.rect_filled(bar_rect, 1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 32));
        let fill_w = (bar_rect.width() * frac).max(0.0);
        if fill_w > 0.5 {
            p.rect_filled(
                Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_rect.height())),
                1.5,
                palette.accent,
            );
        }
    }

    let body_r = Rect::from_min_max(r.min, pos2(close_rect.min.x - 2.0, r.max.y));
    let resp = ui.interact(body_r, ui.id().with("island_peek_click"), Sense::click());
    if resp.clicked() {
        *action = DynamicIslandAction::ExpandFull;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_expanded(
    ui: &mut Ui,
    r: Rect,
    status: &AudioStatus,
    cover: Option<&TextureHandle>,
    lyrics: &LyricsData,
    lyric_offset_sec: f64,
    lyric_scroll_y: &mut f32,
    accent_bar_y: &mut f32,
    accent_bar_h: &mut f32,
    eq_levels: &[f32; 4],
    is_liked: bool,
    is_repeat: bool,
    is_shuffle: bool,
    pinned_big: bool,
    palette: &ThemePalette,
    is_playing: bool,
    alpha: f32,
    action: &mut DynamicIslandAction,
) {
    let p = ui.painter().clone();
    let fg = Color32::from_rgba_unmultiplied(245, 247, 252, (255.0 * alpha) as u8);
    let dim = Color32::from_rgba_unmultiplied(165, 172, 188, (235.0 * alpha) as u8);

    let left_col_x = r.min.x + 18.0;
    let art_size = 94.0;
    let art_rect = Rect::from_min_size(pos2(left_col_x, r.min.y + 18.0), vec2(art_size, art_size));
    let art_resp = ui.interact(art_rect, ui.id().with("island_art_open"), Sense::click());
    let art_scale = feedback_scale(ui, art_resp.id, art_resp.hovered(), art_resp.is_pointer_button_down_on());
    let draw_art_r = Rect::from_center_size(art_rect.center(), art_rect.size() * art_scale);
    widgets::artwork(
        ui,
        draw_art_r,
        cover,
        15.0,
        Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), 56),
    );
    if cover.is_none() {
        widgets::paint_icon(
            &p,
            Rect::from_center_size(draw_art_r.center(), vec2(34.0, 34.0)),
            Icon::Note,
            palette.accent,
        );
    }
    if art_resp.clicked() {
        *action = DynamicIslandAction::OpenMainWindow;
    }

    let (title, artist) = match &status.current_track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("Nothing Playing", "Open UPHOLD"),
    };

    widgets::marquee_text(
        ui,
        pos2(left_col_x, art_rect.max.y + 10.0),
        art_size + 8.0,
        title,
        FontId::new(13.0, widgets::semibold()),
        fg,
    );
    widgets::marquee_text(
        ui,
        pos2(left_col_x, art_rect.max.y + 28.0),
        art_size + 8.0,
        artist,
        FontId::new(11.0, FontFamily::Proportional),
        dim,
    );

    let btn_y = r.min.y + 22.0;
    let close_rect = Rect::from_center_size(pos2(r.max.x - 22.0, btn_y), vec2(24.0, 24.0));
    let close_resp = ui.interact(close_rect, ui.id().with("island_close"), Sense::click());
    let close_s = feedback_scale(ui, close_resp.id, close_resp.hovered(), close_resp.is_pointer_button_down_on());
    if close_resp.hovered() {
        p.circle_filled(close_rect.center(), 12.0 * close_s, Color32::from_rgba_unmultiplied(244, 63, 94, 48));
    }
    widgets::paint_icon(
        &p,
        Rect::from_center_size(close_rect.center(), vec2(10.5 * close_s, 10.5 * close_s)),
        Icon::Close,
        if close_resp.hovered() { Color32::from_rgb(251, 113, 133) } else { dim },
    );
    if close_resp.clicked() {
        *action = DynamicIslandAction::CloseIsland;
    }

    let pin_rect = Rect::from_center_size(pos2(r.max.x - 50.0, btn_y), vec2(24.0, 24.0));
    let pin_resp = ui.interact(pin_rect, ui.id().with("island_pin"), Sense::click());
    let pin_s = feedback_scale(ui, pin_resp.id, pin_resp.hovered(), pin_resp.is_pointer_button_down_on());
    if pinned_big {
        p.circle_filled(
            pin_rect.center(),
            12.0 * pin_s,
            Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), 60),
        );
    } else if pin_resp.hovered() {
        p.circle_filled(pin_rect.center(), 12.0 * pin_s, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    }
    draw_pin_icon(&p, pin_rect.center(), pin_s, if pinned_big { palette.accent } else { dim });
    widgets::click_ripple(ui, pin_resp.id, pin_rect.center(), 12.0, palette.accent, pin_resp.clicked());
    if pin_resp.clicked() {
        *action = DynamicIslandAction::TogglePinBig;
    }

    let open_rect = Rect::from_center_size(pos2(r.max.x - 78.0, btn_y), vec2(24.0, 24.0));
    let open_resp = ui.interact(open_rect, ui.id().with("island_open"), Sense::click());
    let open_s = feedback_scale(ui, open_resp.id, open_resp.hovered(), open_resp.is_pointer_button_down_on());
    if open_resp.hovered() {
        p.circle_filled(open_rect.center(), 12.0 * open_s, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    }
    widgets::paint_icon(&p, Rect::from_center_size(open_rect.center(), vec2(11.0 * open_s, 11.0 * open_s)), Icon::Fullscreen, dim);
    if open_resp.clicked() {
        *action = DynamicIslandAction::OpenMainWindow;
    }

    let like_rect = Rect::from_center_size(pos2(r.max.x - 106.0, btn_y), vec2(24.0, 24.0));
    let like_resp = ui.interact(like_rect, ui.id().with("island_like"), Sense::click());
    let like_s = feedback_scale(ui, like_resp.id, like_resp.hovered(), like_resp.is_pointer_button_down_on());
    if like_resp.hovered() {
        p.circle_filled(like_rect.center(), 12.0 * like_s, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    }
    widgets::paint_icon(
        &p,
        Rect::from_center_size(like_rect.center(), vec2(12.0 * like_s, 12.0 * like_s)),
        if is_liked { Icon::HeartFilled } else { Icon::Heart },
        if is_liked { palette.accent } else { dim },
    );
    widgets::click_ripple(ui, like_resp.id, like_rect.center(), 12.0, palette.accent, like_resp.clicked());
    if like_resp.clicked() && status.current_track.is_some() {
        *action = DynamicIslandAction::ToggleLike;
    }

    let lyr_rect = Rect::from_min_max(pos2(art_rect.max.x + 18.0, r.min.y + 38.0), pos2(r.max.x - 18.0, r.min.y + 164.0));
    render_wrapped_word_lyrics(
        ui,
        lyr_rect,
        status,
        lyrics,
        lyric_offset_sec,
        lyric_scroll_y,
        accent_bar_y,
        accent_bar_h,
        palette,
        alpha,
        action,
    );

    let bar_y = r.min.y + 178.0;
    let bar_left = r.min.x + 50.0;
    let bar_right = r.max.x - 50.0;
    let bar_rect = Rect::from_min_max(pos2(bar_left, bar_y - 2.0), pos2(bar_right, bar_y + 2.0));
    let bar_hit = bar_rect.expand2(vec2(0.0, 7.0));
    let bar_resp = ui.interact(bar_hit, ui.id().with("island_seek"), Sense::click_and_drag());

    let dur = status.duration_sec.max(0.0);
    let pos = status.position_sec.clamp(0.0, dur.max(1.0));
    let frac = if dur > 0.01 { (pos / dur) as f32 } else { 0.0 };

    let bar_h = if bar_resp.hovered() || bar_resp.dragged() { 5.0 } else { 4.0 };
    let draw_bar = Rect::from_center_size(bar_rect.center(), vec2(bar_rect.width(), bar_h));
    p.rect_filled(draw_bar, bar_h * 0.5, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
    let fill_w = (draw_bar.width() * frac).max(0.0);
    if fill_w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(draw_bar.min, vec2(fill_w, draw_bar.height())),
            bar_h * 0.5,
            palette.accent,
        );
    }
    if bar_resp.hovered() || bar_resp.dragged() {
        p.circle_filled(pos2(draw_bar.min.x + fill_w, bar_y), 5.0, fg);
    }
    if (bar_resp.clicked() || bar_resp.dragged()) && dur > 0.01 {
        if let Some(ptr) = bar_resp.interact_pointer_pos() {
            let t = ((ptr.x - draw_bar.min.x) / draw_bar.width()).clamp(0.0, 1.0) as f64;
            *action = DynamicIslandAction::Seek(t * dur);
        }
    }

    p.text(
        pos2(r.min.x + 18.0, bar_y),
        Align2::LEFT_CENTER,
        fmt_time(pos),
        FontId::new(10.0, FontFamily::Proportional),
        dim,
    );
    p.text(
        pos2(r.max.x - 18.0, bar_y),
        Align2::RIGHT_CENTER,
        fmt_time(dur),
        FontId::new(10.0, FontFamily::Proportional),
        dim,
    );

    let ctrl_y = r.min.y + 208.0;
    let cx = r.center().x + 12.0;

    let vol_icon_r = Rect::from_center_size(pos2(r.min.x + 26.0, ctrl_y), vec2(24.0, 24.0));
    let vol_icon_resp = ui.interact(vol_icon_r, ui.id().with("island_mute"), Sense::click());
    let vol_s = feedback_scale(ui, vol_icon_resp.id, vol_icon_resp.hovered(), vol_icon_resp.is_pointer_button_down_on());
    if vol_icon_resp.hovered() {
        p.circle_filled(vol_icon_r.center(), 12.0 * vol_s, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    }
    let eff_vol = status.volume.clamp(0.0, 1.0);
    widgets::paint_icon(
        &p,
        Rect::from_center_size(vol_icon_r.center(), vec2(12.5 * vol_s, 12.5 * vol_s)),
        if eff_vol <= 0.001 { Icon::Mute } else { Icon::Volume },
        if vol_icon_resp.hovered() { fg } else { dim },
    );
    if vol_icon_resp.clicked() {
        *action = DynamicIslandAction::ToggleMute;
    }

    let vol_bar_r = Rect::from_min_max(pos2(r.min.x + 42.0, ctrl_y - 2.0), pos2(r.min.x + 102.0, ctrl_y + 2.0));
    let vol_hit = vol_bar_r.expand2(vec2(2.0, 8.0));
    let vol_resp = ui.interact(vol_hit, ui.id().with("island_vol"), Sense::click_and_drag());
    p.rect_filled(vol_bar_r, 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
    let vf = (vol_bar_r.width() * eff_vol).max(0.0);
    if vf > 0.5 {
        p.rect_filled(Rect::from_min_size(vol_bar_r.min, vec2(vf, vol_bar_r.height())), 2.0, palette.accent);
    }
    if vol_resp.hovered() || vol_resp.dragged() {
        p.circle_filled(pos2(vol_bar_r.min.x + vf, ctrl_y), 4.5, fg);
        p.text(
            pos2(vol_bar_r.center().x, ctrl_y - 13.0),
            Align2::CENTER_CENTER,
            format!("{}%", (eff_vol * 100.0).round() as u32),
            FontId::new(9.5, widgets::semibold()),
            fg,
        );
    }
    if vol_resp.clicked() || vol_resp.dragged() {
        if let Some(ptr) = vol_resp.interact_pointer_pos() {
            let v = ((ptr.x - vol_bar_r.min.x) / vol_bar_r.width()).clamp(0.0, 1.0);
            *action = DynamicIslandAction::SetVolume(v);
        }
    }

    let rep_r = Rect::from_center_size(pos2(cx - 88.0, ctrl_y), vec2(28.0, 28.0));
    let rep_resp = ui.interact(rep_r, ui.id().with("island_repeat"), Sense::click());
    let rep_s = feedback_scale(ui, rep_resp.id, rep_resp.hovered(), rep_resp.is_pointer_button_down_on());
    if rep_resp.hovered() {
        p.circle_filled(rep_r.center(), 13.0 * rep_s, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    }
    widgets::paint_icon(
        &p,
        Rect::from_center_size(rep_r.center(), vec2(12.5 * rep_s, 12.5 * rep_s)),
        Icon::Repeat,
        if is_repeat { palette.accent } else { dim },
    );
    widgets::click_ripple(ui, rep_resp.id, rep_r.center(), 13.0, palette.accent, rep_resp.clicked());
    if rep_resp.clicked() {
        *action = DynamicIslandAction::ToggleRepeat;
    }

    let prev_r = Rect::from_center_size(pos2(cx - 46.0, ctrl_y), vec2(30.0, 28.0));
    let prev_resp = ui.interact(prev_r, ui.id().with("island_prev"), Sense::click());
    let prev_s = feedback_scale(ui, prev_resp.id, prev_resp.hovered(), prev_resp.is_pointer_button_down_on());
    if prev_resp.hovered() {
        p.circle_filled(prev_r.center(), 14.0 * prev_s, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    }
    widgets::paint_icon(&p, Rect::from_center_size(prev_r.center(), vec2(13.5 * prev_s, 13.5 * prev_s)), Icon::Prev, fg);
    if prev_resp.clicked() {
        *action = DynamicIslandAction::Prev;
    }

    let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(34.0, 34.0));
    let play_resp = ui.interact(play_r, ui.id().with("island_play"), Sense::click());
    let play_s = feedback_scale(ui, play_resp.id, play_resp.hovered(), play_resp.is_pointer_button_down_on());
    let play_bg = if play_resp.hovered() {
        Color32::from_rgba_unmultiplied(
            palette.accent.r().saturating_add(18),
            palette.accent.g().saturating_add(18),
            palette.accent.b().saturating_add(18),
            255,
        )
    } else {
        palette.accent
    };
    p.circle_filled(play_r.center(), 15.5 * play_s, play_bg);
    widgets::paint_icon(
        &p,
        Rect::from_center_size(play_r.center(), vec2(13.0 * play_s, 13.0 * play_s)),
        if is_playing { Icon::Pause } else { Icon::Play },
        Color32::WHITE,
    );
    widgets::click_ripple(ui, play_resp.id, play_r.center(), 15.5, palette.accent, play_resp.clicked());
    if play_resp.clicked() {
        *action = DynamicIslandAction::TogglePlay;
    }

    let next_r = Rect::from_center_size(pos2(cx + 46.0, ctrl_y), vec2(30.0, 28.0));
    let next_resp = ui.interact(next_r, ui.id().with("island_next"), Sense::click());
    let next_s = feedback_scale(ui, next_resp.id, next_resp.hovered(), next_resp.is_pointer_button_down_on());
    if next_resp.hovered() {
        p.circle_filled(next_r.center(), 14.0 * next_s, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    }
    widgets::paint_icon(&p, Rect::from_center_size(next_r.center(), vec2(13.5 * next_s, 13.5 * next_s)), Icon::Next, fg);
    if next_resp.clicked() {
        *action = DynamicIslandAction::Next;
    }

    let shuf_r = Rect::from_center_size(pos2(cx + 88.0, ctrl_y), vec2(28.0, 28.0));
    let shuf_resp = ui.interact(shuf_r, ui.id().with("island_shuffle"), Sense::click());
    let shuf_s = feedback_scale(ui, shuf_resp.id, shuf_resp.hovered(), shuf_resp.is_pointer_button_down_on());
    if shuf_resp.hovered() {
        p.circle_filled(shuf_r.center(), 13.0 * shuf_s, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    }
    widgets::paint_icon(
        &p,
        Rect::from_center_size(shuf_r.center(), vec2(12.5 * shuf_s, 12.5 * shuf_s)),
        Icon::Shuffle,
        if is_shuffle { palette.accent } else { dim },
    );
    widgets::click_ripple(ui, shuf_resp.id, shuf_r.center(), 13.0, palette.accent, shuf_resp.clicked());
    if shuf_resp.clicked() {
        *action = DynamicIslandAction::ToggleShuffle;
    }

    draw_eq_bars(&p, r.max.x - 40.0, ctrl_y, eq_levels, is_playing, palette.accent, dim, 13.0);
}

fn wrap_lyric_text(painter: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    let mut out = String::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", cur, word)
        };
        let w = painter.layout_no_wrap(cand.clone(), font.clone(), Color32::WHITE).size().x;
        if !cur.is_empty() && w > max_w {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&cur);
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&cur);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_wrapped_word_lyrics(
    ui: &mut Ui,
    rect: Rect,
    status: &AudioStatus,
    lyrics: &LyricsData,
    lyric_offset_sec: f64,
    lyric_scroll_y: &mut f32,
    accent_bar_y: &mut f32,
    accent_bar_h: &mut f32,
    palette: &ThemePalette,
    alpha: f32,
    action: &mut DynamicIslandAction,
) {
    let p = ui.painter_at(rect);
    let has_lyrics = status.current_track.is_some()
        && lyrics.found
        && !lyrics.lines.is_empty()
        && lyrics.source != "sample";

    if !has_lyrics {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            if status.current_track.is_some() {
                "Instrumental / No synced lyrics"
            } else {
                "Play a track to see live lyrics"
            },
            FontId::new(12.5, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(150, 158, 176, (175.0 * alpha) as u8),
        );
        return;
    }

    let t_sec = status.position_sec + lyric_offset_sec;
    let mut active_idx = 0usize;
    for (i, line) in lyrics.lines.iter().enumerate() {
        if line.time_sec <= t_sec + 0.12 {
            active_idx = i;
        } else {
            break;
        }
    }

    let max_w = (rect.width() - 16.0).max(80.0);
    let end = (active_idx + 5).min(lyrics.lines.len());
    let draw_start = active_idx.saturating_sub(3);

    let show_rom = crate::views::fullscreen::active_romanize();
    let mut prepared: Vec<(usize, String, Option<String>, FontId, f32, f32)> = Vec::new();
    let mut y_cursor = 0.0_f32;
    let mut active_target_y = 0.0_f32;
    let mut active_block_h = 19.0_f32;

    for i in 0..end {
        let is_active = i == active_idx;
        let filtered = uphold_core::content_filter::maybe_censor(&lyrics.lines[i].text);
        let trimmed = filtered.trim();
        if trimmed.is_empty() {
            continue;
        }
        let font = if is_active {
            FontId::new(14.0, widgets::bold())
        } else {
            FontId::new(12.2, widgets::semibold())
        };
        let wrapped = wrap_lyric_text(&p, trimmed, font.clone(), max_w);
        let measure = p.layout(wrapped.clone(), font.clone(), Color32::WHITE, f32::INFINITY);
        let rom_line = if show_rom {
            lyrics.lines[i]
                .romaji
                .clone()
                .or_else(|| uphold_core::romanize::romanize_line(trimmed))
                .map(|r| wrap_lyric_text(&p, r.trim(), FontId::new(10.5, FontFamily::Proportional), max_w))
                .filter(|r| !r.is_empty())
        } else {
            None
        };
        let rom_h = rom_line
            .as_ref()
            .map(|r| p.layout(r.clone(), FontId::new(10.5, FontFamily::Proportional), Color32::WHITE, f32::INFINITY).size().y + 3.0)
            .unwrap_or(0.0);
        let block_h = measure.size().y.max(17.0) + rom_h;
        if is_active {
            active_target_y = y_cursor;
            active_block_h = block_h;
        }
        if i >= draw_start {
            prepared.push((i, wrapped, rom_line, font, y_cursor, block_h));
        }
        y_cursor += block_h + 9.0;
    }

    if prepared.is_empty()
        || lyrics
            .lines
            .get(active_idx)
            .map(|l| l.text.trim().is_empty())
            .unwrap_or(true)
    {
        *accent_bar_h = 0.0;
        return;
    }

    if prepared.is_empty()
        || lyrics
            .lines
            .get(active_idx)
            .map(|l| l.text.trim().is_empty())
            .unwrap_or(true)
    {
        *accent_bar_h = 0.0;
        return;
    }

    let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.1);
    let smooth_scroll = 1.0 - (-9.0 * dt).exp();
    if (*lyric_scroll_y - active_target_y).abs() > 260.0 {
        *lyric_scroll_y = active_target_y;
    } else {
        *lyric_scroll_y += (active_target_y - *lyric_scroll_y) * smooth_scroll;
    }

    let anchor_y = rect.min.y + 28.0;
    let target_bar_y = anchor_y + (active_target_y - *lyric_scroll_y);
    let smooth_bar = 1.0 - (-13.0 * dt).exp();
    if *accent_bar_h <= 1.0 || (*accent_bar_y - target_bar_y).abs() > 140.0 {
        *accent_bar_y = target_bar_y;
        *accent_bar_h = active_block_h;
    } else {
        *accent_bar_y += (target_bar_y - *accent_bar_y) * smooth_bar;
        *accent_bar_h += (active_block_h - *accent_bar_h) * smooth_bar;
    }

    let bar_center = *accent_bar_y + *accent_bar_h * 0.5;
    let bar_fade = ((bar_center - rect.min.y) / 16.0).clamp(0.0, 1.0)
        * ((rect.max.y - bar_center) / 16.0).clamp(0.0, 1.0);
    if bar_fade > 0.03 {
        let pill_bar = Rect::from_min_max(
            pos2(rect.min.x + 1.0, *accent_bar_y + 2.0),
            pos2(rect.min.x + 4.0, *accent_bar_y + (*accent_bar_h - 2.0).max(8.0)),
        );
        p.rect_filled(
            pill_bar,
            1.5,
            Color32::from_rgba_unmultiplied(
                palette.accent.r(),
                palette.accent.g(),
                palette.accent.b(),
                (235.0 * bar_fade * alpha) as u8,
            ),
        );
    }

    for (line_idx, wrapped, rom_line, font, rel_y, block_h) in prepared {
        let is_active = line_idx == active_idx;
        let top_y = anchor_y + (rel_y - *lyric_scroll_y);

        if top_y + block_h < rect.min.y - 12.0 || top_y > rect.max.y + 12.0 {
            continue;
        }

        let center_y = top_y + block_h * 0.5;
        let edge_fade = ((center_y - rect.min.y) / 18.0).clamp(0.0, 1.0)
            * ((rect.max.y - center_y) / 18.0).clamp(0.0, 1.0);
        let base_alpha_f = (edge_fade * alpha).clamp(0.0, 1.0);
        if base_alpha_f < 0.03 {
            continue;
        }

        let block_r = Rect::from_min_max(pos2(rect.min.x, top_y - 2.0), pos2(rect.max.x, top_y + block_h + 2.0));
        let lresp = ui.interact(block_r, ui.id().with(("island_wlyr", line_idx)), Sense::click());

        let base_alpha = (255.0 * base_alpha_f) as u8;
        let dim_col = if lresp.hovered() {
            Color32::from_rgba_unmultiplied(235, 238, 248, (230.0 * base_alpha_f) as u8)
        } else {
            Color32::from_rgba_unmultiplied(166, 174, 194, (145.0 * base_alpha_f) as u8)
        };

        if is_active {
            let next_t = lyrics.lines.get(line_idx + 1).map(|l| l.time_sec);
            let galley = layout_word_synced_lyric(
                &p,
                &lyrics.lines[line_idx],
                next_t,
                &wrapped,
                font,
                false,
                base_alpha,
                t_sec,
                egui::Align::LEFT,
            );
            p.galley(pos2(rect.min.x + 11.0, top_y), galley, Color32::WHITE);
        } else {
            let galley = p.layout(wrapped, font, dim_col, f32::INFINITY);
            let main_h = galley.size().y;
            p.galley(pos2(rect.min.x + 11.0, top_y), galley, dim_col);
            if let Some(rom) = rom_line {
                let rom_col = Color32::from_rgba_unmultiplied(166, 174, 194, (110.0 * base_alpha_f) as u8);
                let rom_g = p.layout(rom, FontId::new(10.5, FontFamily::Proportional), rom_col, f32::INFINITY);
                p.galley(pos2(rect.min.x + 11.0, top_y + main_h + 2.0), rom_g, rom_col);
            }
        }

        if lresp.clicked() {
            *action = DynamicIslandAction::Seek(lyrics.lines[line_idx].time_sec);
        }
    }
}

fn update_eq_levels(levels: &mut [f32; 4], bands: &[f32; 24], is_playing: bool, dt: f32) {
    let ranges = [(0usize, 5usize), (5, 11), (11, 17), (17, 24)];
    let weights = [1.05_f32, 1.12, 1.20, 1.32];
    for (i, &(a, b)) in ranges.iter().enumerate() {
        let target = if is_playing {
            let mut sum = 0.0_f32;
            let mut peak = 0.0_f32;
            for &v in &bands[a..b] {
                sum += v;
                if v > peak {
                    peak = v;
                }
            }
            let avg = sum / ((b - a) as f32);
            let raw = (peak * 0.78 + avg * 0.22) * weights[i];
            let gated = ((raw - 0.14).max(0.0) / 0.86).clamp(0.0, 1.0);
            gated.powf(1.95)
        } else {
            0.0
        };
        let speed = if target > levels[i] { 40.0 } else { 14.0 };
        let k = 1.0 - (-speed * dt).exp();
        levels[i] += (target - levels[i]) * k;
    }
}

fn feedback_scale(ui: &Ui, id: egui::Id, hovered: bool, pressed: bool) -> f32 {
    let target = if pressed {
        0.88
    } else if hovered {
        1.08
    } else {
        1.0
    };
    ui.ctx().animate_value_with_time(id.with("fb_scale"), target, 0.10)
}

fn draw_eq_bars(
    p: &egui::Painter,
    left_x: f32,
    center_y: f32,
    eq_levels: &[f32; 4],
    is_playing: bool,
    active_col: Color32,
    idle_col: Color32,
    max_h: f32,
) {
    for (i, &lvl) in eq_levels.iter().enumerate() {
        let h = if is_playing {
            3.2 + lvl.clamp(0.0, 1.0) * (max_h - 3.2)
        } else {
            3.2
        };
        let bar = Rect::from_center_size(pos2(left_x + (i as f32) * 5.5 + 1.4, center_y), vec2(2.8, h));
        p.rect_filled(bar, 1.4, if is_playing { active_col } else { idle_col });
    }
}

fn draw_pin_icon(p: &egui::Painter, c: egui::Pos2, scale: f32, col: Color32) {
    let st = Stroke::new(1.5_f32, col);
    let s = scale;
    p.line_segment([pos2(c.x - 3.8 * s, c.y - 4.5 * s), pos2(c.x + 3.8 * s, c.y - 4.5 * s)], st);
    p.line_segment([pos2(c.x - 2.6 * s, c.y - 4.5 * s), pos2(c.x - 2.6 * s, c.y + 0.5 * s)], st);
    p.line_segment([pos2(c.x + 2.6 * s, c.y - 4.5 * s), pos2(c.x + 2.6 * s, c.y + 0.5 * s)], st);
    p.line_segment([pos2(c.x - 4.5 * s, c.y + 0.8 * s), pos2(c.x + 4.5 * s, c.y + 0.8 * s)], st);
    p.line_segment([pos2(c.x, c.y + 0.8 * s), pos2(c.x, c.y + 5.2 * s)], st);
}

fn fmt_time(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
