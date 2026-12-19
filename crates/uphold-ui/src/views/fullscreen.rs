use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use std::f32::consts::{FRAC_PI_2, TAU};
use uphold_audio::{AudioEngine, PlaybackState};
use uphold_core::models::{
    CustomBarStyle, CustomCoverShape, CustomEqStyle, CustomPlayerBg, CustomPlayerLayout,
    CustomPlayerStyle, LyricLine, LyricsData, PlayerAppearance,
};
use crate::components::visualizer::render_mini_visualizer;
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenMode {
    Lyrics,
    Vinyl,
}

#[derive(Debug, Clone, Copy)]
pub struct ResolvedPlayerStyle {
    pub layout: CustomPlayerLayout,
    pub cover_shape: CustomCoverShape,
    pub background: CustomPlayerBg,
    pub equalizer: CustomEqStyle,
    pub bar_style: CustomBarStyle,
    pub bar_show_title: bool,
    pub lyric_blur_strength: f32,
    pub cover_scale: f32,
    pub center_lyrics: bool,
    pub waveform_deck: bool,
}

impl ResolvedPlayerStyle {
    pub fn resolve(
        appearance: PlayerAppearance,
        custom: &CustomPlayerStyle,
        lyric_distance_blur: bool,
    ) -> Self {
        let base_blur = if lyric_distance_blur { 0.65 } else { 0.0 };
        match appearance {
            PlayerAppearance::Classic => Self {
                layout: CustomPlayerLayout::Classic,
                cover_shape: CustomCoverShape::Rounded,
                background: CustomPlayerBg::AmbientGlow,
                equalizer: CustomEqStyle::Halo,
                bar_style: CustomBarStyle::FloatingPill,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 1.0,
                center_lyrics: false,
                waveform_deck: false,
            },
            PlayerAppearance::CornerArc => Self {
                layout: CustomPlayerLayout::CornerArc,
                cover_shape: CustomCoverShape::Rounded,
                background: CustomPlayerBg::AmbientGlow,
                equalizer: CustomEqStyle::Radial,
                bar_style: CustomBarStyle::FloatingPill,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 1.0,
                center_lyrics: false,
                waveform_deck: false,
            },
            PlayerAppearance::Poster => Self {
                layout: CustomPlayerLayout::Poster,
                cover_shape: CustomCoverShape::Rounded,
                background: CustomPlayerBg::CoverWash,
                equalizer: CustomEqStyle::None,
                bar_style: CustomBarStyle::FloatingPill,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 1.12,
                center_lyrics: true,
                waveform_deck: false,
            },
            PlayerAppearance::Vinyl => Self {
                layout: CustomPlayerLayout::Vinyl,
                cover_shape: CustomCoverShape::Circle,
                background: CustomPlayerBg::AmbientGlow,
                equalizer: CustomEqStyle::Radial,
                bar_style: CustomBarStyle::FloatingPill,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 1.0,
                center_lyrics: true,
                waveform_deck: false,
            },
            PlayerAppearance::Minimal => Self {
                layout: CustomPlayerLayout::Minimal,
                cover_shape: CustomCoverShape::Square,
                background: CustomPlayerBg::DeepSolid,
                equalizer: CustomEqStyle::None,
                bar_style: CustomBarStyle::Minimal,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 0.94,
                center_lyrics: true,
                waveform_deck: false,
            },
            PlayerAppearance::Waveform => Self {
                layout: CustomPlayerLayout::Classic,
                cover_shape: CustomCoverShape::Square,
                background: CustomPlayerBg::AccentGradient,
                equalizer: CustomEqStyle::Bars,
                bar_style: CustomBarStyle::Docked,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 0.96,
                center_lyrics: false,
                waveform_deck: true,
            },
            PlayerAppearance::AuroraStage => Self {
                layout: CustomPlayerLayout::Classic,
                cover_shape: CustomCoverShape::Circle,
                background: CustomPlayerBg::AmbientGlow,
                equalizer: CustomEqStyle::Radial,
                bar_style: CustomBarStyle::FloatingPill,
                bar_show_title: true,
                lyric_blur_strength: base_blur,
                cover_scale: 1.08,
                center_lyrics: true,
                waveform_deck: true,
            },
            PlayerAppearance::Custom => Self {
                layout: custom.layout,
                cover_shape: custom.cover_shape,
                background: custom.background,
                equalizer: custom.equalizer,
                bar_style: custom.bar_style,
                bar_show_title: custom.bar_show_title,
                lyric_blur_strength: if lyric_distance_blur {
                    custom.lyric_blur_strength.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                cover_scale: custom.cover_scale.clamp(0.35, 2.20),
                center_lyrics: custom.center_lyrics,
                waveform_deck: custom.equalizer == CustomEqStyle::Bars,
            },
        }
    }

    pub fn cover_rounding(&self, size: f32) -> f32 {
        match self.cover_shape {
            CustomCoverShape::Rounded => (size * 0.08).clamp(12.0, 22.0),
            CustomCoverShape::Square => 4.0,
            CustomCoverShape::Circle | CustomCoverShape::CornerArc => size * 0.5,
        }
    }
}

pub fn lyric_blur_for_distance(dist: f32, blur_strength: f32) -> f32 {
    if blur_strength <= 0.01 || dist <= 0.65 {
        return 0.0;
    }
    let t = ((dist - 0.65) / 2.2).clamp(0.0, 1.0);
    let ease = t * t * (3.0 - 2.0 * t);
    (ease * 10.5 * blur_strength).clamp(0.0, 12.0 * blur_strength)
}

fn append_gradient_text(
    job: &mut egui::text::LayoutJob,
    text: &str,
    font_id: &FontId,
    ca: Color32,
    cb: Color32,
    alpha_scale: f32,
    premultiplied: bool,
) {
    let make_col = |frac: f32| -> Color32 {
        let base = widgets::mix(ca, cb, frac.clamp(0.0, 1.0));
        if premultiplied {
            let pr = (base.r() as f32 * alpha_scale).round().clamp(1.0, 255.0) as u8;
            let pg = (base.g() as f32 * alpha_scale).round().clamp(1.0, 255.0) as u8;
            let pb = (base.b() as f32 * alpha_scale).round().clamp(1.0, 255.0) as u8;
            let pa = (255.0 * alpha_scale).round().clamp(1.0, 255.0) as u8;
            Color32::from_rgba_premultiplied(pr, pg, pb, pa)
        } else {
            let a = (255.0 * alpha_scale).round().clamp(0.0, 255.0) as u8;
            Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a)
        }
    };
    let mut tokens: Vec<(String, bool)> = Vec::new();
    let mut cur = String::new();
    let mut cur_is_w = false;
    for ch in text.chars() {
        let is_w = !ch.is_whitespace();
        if cur.is_empty() {
            cur_is_w = is_w;
            cur.push(ch);
        } else if is_w == cur_is_w {
            cur.push(ch);
        } else {
            tokens.push((std::mem::take(&mut cur), cur_is_w));
            cur_is_w = is_w;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push((cur, cur_is_w));
    }
    let word_count = tokens.iter().filter(|(_, w)| *w).count().max(1);
    let mut wi = 0usize;
    let mut last_col = make_col(0.5);
    for (tok, is_w) in tokens {
        let col = if is_w {
            let frac = if word_count <= 1 { 0.5 } else { wi as f32 / (word_count - 1) as f32 };
            wi += 1;
            let c = make_col(frac);
            last_col = c;
            c
        } else {
            last_col
        };
        job.append(&tok, 0.0, egui::TextFormat::simple(font_id.clone(), col));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_blurred_lyric_text(
    painter: &egui::Painter,
    pos: Pos2,
    wrapped: &str,
    font_id: FontId,
    color: Color32,
    halign: egui::Align,
    blur_radius: f32,
) {
    let mut batch = Vec::new();
    paint_blurred_lyric_text_collected(painter, pos, wrapped, font_id, color, halign, blur_radius, &mut batch);
    crate::liquid_glass::paint_backdrop_blur_batch(painter, &batch);
}

pub fn vertical_clip_fade(top: f32, bottom: f32, bounds: Rect) -> f32 {
    let margin = 10.0;
    let fade = 38.0;
    let top_t = ((top - (bounds.min.y + margin)) / fade).clamp(0.0, 1.0);
    let bot_t = (((bounds.max.y - margin) - bottom) / fade).clamp(0.0, 1.0);
    let t = top_t.min(bot_t);
    t * t * (3.0 - 2.0 * t)
}

#[allow(clippy::too_many_arguments)]
pub fn paint_blurred_lyric_text_collected(
    painter: &egui::Painter,
    pos: Pos2,
    wrapped: &str,
    font_id: FontId,
    color: Color32,
    halign: egui::Align,
    blur_radius: f32,
    blur_batch: &mut Vec<(Rect, f32)>,
) {
    let display = uphold_core::text_shape::shape_for_display(wrapped);
    let tint = ACTIVE_LYRIC_TINT.lock().ok().and_then(|g| *g);
    let base_a = color.a();
    let draw_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), base_a);
    let a_frac = (base_a as f32 / 255.0).clamp(0.0, 1.0);

    let mut job = egui::text::LayoutJob::default();
    job.halign = halign;
    let use_tint = tint.filter(|_| !(active_lyric_anim() == uphold_core::models::LyricAnimPreset::LightUp && color.a() < 180));
    if let Some((ca, cb)) = use_tint {
        append_gradient_text(&mut job, display.as_ref(), &font_id, ca, cb, a_frac, false);
    } else {
        job.append(display.as_ref(), 0.0, egui::TextFormat::simple(font_id, draw_col));
    }
    let galley = painter.layout_job(job);
    let local_rect = galley.rect;
    painter.galley(pos, galley, draw_col);

    if blur_radius > 0.35 && local_rect.width() > 2.0 && local_rect.height() > 2.0 {
        let pad_x = (blur_radius * 2.0 + 14.0).clamp(16.0, 30.0);
        let pad_y = (blur_radius * 1.4 + 8.0).clamp(10.0, 18.0);
        let blur_rect = Rect::from_min_max(
            pos2(pos.x + local_rect.min.x - pad_x, pos.y + local_rect.min.y - pad_y),
            pos2(pos.x + local_rect.max.x + pad_x, pos.y + local_rect.max.y + pad_y),
        );
        blur_batch.push((blur_rect, blur_radius));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_quarter_circle_cover_and_eq(
    painter: &egui::Painter,
    origin: Pos2,
    radius: f32,
    cover_tex: Option<&egui::TextureHandle>,
    accent: Color32,
    bg_card: Color32,
    spectrum: &[f32],
    is_playing: bool,
    time: f64,
    bar_count: usize,
    max_bar_len: f32,
    show_eq: bool,
) {
    let segs = 48usize;
    widgets::radial_glow(
        painter,
        origin + vec2(radius * 0.45, radius * 0.45),
        radius * 1.15,
        widgets::with_alpha(accent, 42),
    );

    if show_eq && bar_count > 0 {
        let len = spectrum.len().max(1);
        for i in 0..bar_count {
            let t = (i as f32 + 0.5) / bar_count as f32;
            let ang = 0.035 + t * (FRAC_PI_2 - 0.07);
            let dir = vec2(ang.cos(), ang.sin());
            let raw = spectrum.get(i % len).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let wave = if is_playing {
                ((time as f32 * 4.2 + i as f32 * 0.45).sin() * 0.5 + 0.5) * 0.22
            } else {
                0.0
            };
            let amp = if is_playing {
                (7.0 + (raw * 0.85 + wave) * max_bar_len).min(max_bar_len + 10.0)
            } else {
                6.0 + (i % 3) as f32 * 2.5
            };
            let p0 = origin + dir * (radius + 4.0);
            let p1 = origin + dir * (radius + 4.0 + amp);
            let alpha = if is_playing {
                (115.0 + raw * 140.0).clamp(90.0, 245.0) as u8
            } else {
                95
            };
            let col = widgets::mix(accent, Color32::WHITE, (0.35 + raw * 0.5).clamp(0.0, 0.85));
            painter.line_segment([p0, p1], Stroke::new(2.6_f32, widgets::with_alpha(col, alpha)));
        }
    }

    if let Some(tex) = cover_tex {
        let mut mesh = egui::Mesh::with_texture(tex.id());
        mesh.vertices.push(egui::epaint::Vertex {
            pos: origin,
            uv: pos2(0.0, 0.0),
            color: Color32::WHITE,
        });
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            let cx = ang.cos();
            let sy = ang.sin();
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(origin.x + cx * radius, origin.y + sy * radius),
                uv: pos2(cx, sy),
                color: Color32::WHITE,
            });
        }
        for i in 1..=segs as u32 {
            mesh.indices.extend_from_slice(&[0, i, i + 1]);
        }
        painter.add(egui::Shape::mesh(mesh));
    } else {
        let mut pts = Vec::with_capacity(segs + 2);
        pts.push(origin);
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            pts.push(pos2(origin.x + ang.cos() * radius, origin.y + ang.sin() * radius));
        }
        painter.add(egui::Shape::convex_polygon(pts, bg_card, Stroke::NONE));
    }

    let rim_pts: Vec<Pos2> = (0..=segs)
        .map(|i| {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            pos2(origin.x + ang.cos() * radius, origin.y + ang.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(
        rim_pts,
        Stroke::new(2.0_f32, Color32::from_white_alpha(90)),
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn paint_sweeping_arc_cover_and_eq(
    painter: &egui::Painter,
    screen: Rect,
    left_drop: f32,
    rise: f32,
    cover_tex: Option<&egui::TextureHandle>,
    accent: Color32,
    bg_card: Color32,
    spectrum: &[f32],
    is_playing: bool,
    time: f64,
    bar_count: usize,
    max_bar_len: f32,
    show_eq: bool,
) {
    let w = screen.width().max(1.0);
    let rise = rise.clamp(24.0, (left_drop - 32.0).max(24.0));
    let r = (w * w + rise * rise) / (2.0 * rise);
    let center = pos2(screen.min.x, screen.min.y + left_drop - r);
    let clip = painter.with_clip_rect(screen);

    widgets::radial_glow(
        &clip,
        pos2(screen.center().x, screen.min.y + left_drop * 0.72),
        w * 1.05,
        widgets::with_alpha(accent, 54),
    );

    let segs = 64usize;
    let side = w.max(left_drop).max(1.0);
    let uv_rect = Rect::from_center_size(
        pos2(screen.min.x + w * 0.5, screen.min.y + left_drop * 0.5),
        vec2(side, side),
    );
    let uv_at = |p: Pos2| {
        pos2(
            ((p.x - uv_rect.min.x) / side).clamp(0.0, 1.0),
            ((p.y - uv_rect.min.y) / side).clamp(0.0, 1.0),
        )
    };

    let mut arc_pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let dx = w * (i as f32 / segs as f32);
        let x = screen.min.x + dx;
        let arc_y = (center.y + (r * r - dx * dx).max(0.0).sqrt()).min(screen.max.y);
        arc_pts.push(pos2(x, arc_y));
    }

    if let Some(tex) = cover_tex {
        let mut mesh = egui::Mesh::with_texture(tex.id());
        for &bot in &arc_pts {
            let top = pos2(bot.x, screen.min.y);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: top,
                uv: uv_at(top),
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: bot,
                uv: uv_at(bot),
                color: Color32::WHITE,
            });
        }
        for i in 0..segs as u32 {
            let b = i * 2;
            mesh.indices.extend_from_slice(&[b, b + 1, b + 3, b, b + 3, b + 2]);
        }
        clip.add(egui::Shape::mesh(mesh));
    } else {
        let mut poly = Vec::with_capacity(segs + 3);
        poly.push(pos2(screen.max.x, screen.min.y));
        poly.push(screen.min);
        poly.extend_from_slice(&arc_pts);
        clip.add(egui::Shape::convex_polygon(poly, bg_card, Stroke::NONE));
    }

    let top_scrim = Rect::from_min_size(screen.min, vec2(w, 46.0));
    let mut scrim = egui::Mesh::default();
    scrim.colored_vertex(top_scrim.left_top(), Color32::from_black_alpha(72));
    scrim.colored_vertex(top_scrim.right_top(), Color32::from_black_alpha(72));
    scrim.colored_vertex(top_scrim.right_bottom(), Color32::TRANSPARENT);
    scrim.colored_vertex(top_scrim.left_bottom(), Color32::TRANSPARENT);
    scrim.add_triangle(0, 1, 2);
    scrim.add_triangle(0, 2, 3);
    clip.add(egui::Shape::mesh(scrim));

    clip.add(egui::Shape::line(
        arc_pts,
        Stroke::new(2.0_f32, Color32::from_white_alpha(86)),
    ));

    if show_eq && bar_count > 0 {
        let ang_start = (r - rise).atan2(w);
        let len = spectrum.len().max(1);
        for i in 0..bar_count {
            let t = (i as f32 + 0.5) / bar_count as f32;
            let ang = ang_start + 0.02 + t * (FRAC_PI_2 - ang_start - 0.04);
            let dir = vec2(ang.cos(), ang.sin());
            let raw = spectrum.get(i % len).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let wave = if is_playing {
                ((time as f32 * 4.2 + i as f32 * 0.45).sin() * 0.5 + 0.5) * 0.22
            } else {
                0.0
            };
            let amp = if is_playing {
                (9.0 + (raw * 0.85 + wave) * max_bar_len).min(max_bar_len + 12.0)
            } else {
                10.0 + ((i % 3) as f32) * 3.0
            };
            let p0 = center + dir * (r + 8.0);
            let p1 = center + dir * (r + 8.0 + amp);
            let alpha = if is_playing {
                (120.0 + raw * 135.0).clamp(95.0, 248.0) as u8
            } else {
                110
            };
            let col = widgets::mix(accent, Color32::WHITE, (0.55 + raw * 0.4).clamp(0.0, 0.92));
            clip.line_segment([p0, p1], Stroke::new(3.0_f32, widgets::with_alpha(col, alpha)));
        }
    }
}

pub fn wrap_lyric_for_max_size(
    painter: &egui::Painter,
    text: &str,
    max_sz: f32,
    family: egui::FontFamily,
    wrap_w: f32,
) -> String {
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::sync::{Mutex, OnceLock};

    static WRAP_CACHE: OnceLock<Mutex<HashMap<(u64, u32, u32, bool), String>>> = OnceLock::new();
    let cache = WRAP_CACHE.get_or_init(|| Mutex::new(HashMap::with_capacity(256)));

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let key = (
        hasher.finish(),
        (max_sz * 10.0).round().max(1.0) as u32,
        wrap_w.round().max(1.0) as u32,
        family == widgets::bold(),
    );

    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return cached.clone();
        }
    }

    let galley = painter.layout(text.to_string(), FontId::new(max_sz, family), Color32::WHITE, wrap_w);
    let result = if galley.rows.len() <= 1 {
        text.to_string()
    } else {
        galley
            .rows
            .iter()
            .map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 512 {
            guard.clear();
        }
        guard.insert(key, result.clone());
    }
    result
}

pub fn quantize_font_size(sz: f32) -> f32 {
    (sz * 2.0).round().max(2.0) * 0.5
}

pub fn lyric_anim_size(base_sz: f32, boost: f32, focus: f32) -> f32 {
    quantize_font_size(base_sz + focus * boost)
}

pub fn no_rewrap_lyric_size(
    _painter: &egui::Painter,
    _text: &str,
    base_sz: f32,
    boost: f32,
    focus: f32,
    _wrap_w: f32,
) -> f32 {
    lyric_anim_size(base_sz, boost, focus)
}

static ACTIVE_LYRIC_TINT: std::sync::Mutex<Option<(Color32, Color32)>> = std::sync::Mutex::new(None);
static ACTIVE_LYRIC_ANIM: std::sync::Mutex<uphold_core::models::LyricAnimPreset> =
    std::sync::Mutex::new(uphold_core::models::LyricAnimPreset::Smooth);
static ACTIVE_ROMANIZE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ACTIVE_VIDEO_SNIPPET_TEX: std::sync::Mutex<Option<(egui::TextureId, egui::Vec2)>> = std::sync::Mutex::new(None);

pub fn set_active_video_snippet_texture(tex: Option<(egui::TextureId, egui::Vec2)>) {
    if let Ok(mut g) = ACTIVE_VIDEO_SNIPPET_TEX.lock() {
        *g = tex;
    }
}

pub fn paint_blurred_video_snippet_bg(painter: &egui::Painter, rect: Rect) -> bool {
    let tex_opt = ACTIVE_VIDEO_SNIPPET_TEX.lock().ok().and_then(|g| *g);
    let Some((tex_id, sz)) = tex_opt else {
        return false;
    };
    let aspect_img = (sz.x / sz.y.max(1.0)).max(0.01);
    let aspect_scr = (rect.width() / rect.height().max(1.0)).max(0.01);
    let uv = if aspect_img > aspect_scr {
        let frac = (aspect_scr / aspect_img).clamp(0.1, 1.0);
        let m = (1.0 - frac) * 0.5;
        Rect::from_min_max(pos2(m, 0.0), pos2(1.0 - m, 1.0))
    } else {
        let frac = (aspect_img / aspect_scr).clamp(0.1, 1.0);
        let m = (1.0 - frac) * 0.5;
        Rect::from_min_max(pos2(0.0, m), pos2(1.0, 1.0 - m))
    };
    painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 7, 10));
    painter.image(tex_id, rect, uv, Color32::from_white_alpha(205));
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(108));
    true
}

pub fn set_active_lyric_tint(tint: Option<(Color32, Color32)>) {
    if let Ok(mut g) = ACTIVE_LYRIC_TINT.lock() {
        *g = tint;
    }
}

pub fn set_active_lyric_anim(anim: uphold_core::models::LyricAnimPreset) {
    if let Ok(mut g) = ACTIVE_LYRIC_ANIM.lock() {
        *g = anim;
    }
}

pub fn active_lyric_anim() -> uphold_core::models::LyricAnimPreset {
    ACTIVE_LYRIC_ANIM
        .lock()
        .map(|g| *g)
        .unwrap_or(uphold_core::models::LyricAnimPreset::Smooth)
}

pub fn set_active_romanize(enabled: bool) {
    ACTIVE_ROMANIZE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub fn active_romanize() -> bool {
    ACTIVE_ROMANIZE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn lyric_anim_y_and_scale(
    preset: uphold_core::models::LyricAnimPreset,
    is_active: bool,
    line_age_sec: f32,
    time: f64,
) -> (f32, f32) {
    use uphold_core::models::LyricAnimPreset;
    if !is_active {
        return (0.0, 1.0);
    }
    match preset {
        LyricAnimPreset::Smooth => (0.0, 1.0),
        LyricAnimPreset::Bounce => {
            let t = line_age_sec.clamp(0.0, 0.55);
            let bounce = (t * std::f32::consts::PI * 3.0).sin() * (-t * 6.5).exp();
            (-bounce * 9.5, 1.0)
        }
        LyricAnimPreset::Typewriter => (0.0, 1.02),
        LyricAnimPreset::Wave => {
            let y = ((time as f32) * 2.8).sin() * 3.5;
            (y, 1.02)
        }
        LyricAnimPreset::Spotlight => (0.0, 1.14),
        LyricAnimPreset::LightUp => {
            let t = line_age_sec.clamp(0.0, 0.45);
            let lift = (t / 0.45).min(1.0);
            (-1.8 * lift, 1.0 + 0.04 * lift)
        }
    }
}

pub fn lyric_tint_for_mode(
    mode: uphold_core::models::LyricColorMode,
    pal: [Color32; 4],
    is_light_bg: bool,
) -> Option<(Color32, Color32)> {
    use uphold_core::models::LyricColorMode;
    if mode == LyricColorMode::Default {
        return None;
    }
    let lift_readable = |c: Color32| -> Color32 {
        if is_light_bg {
            Color32::from_rgb(
                (c.r() as f32 * 0.55).clamp(18.0, 120.0) as u8,
                (c.g() as f32 * 0.55).clamp(18.0, 120.0) as u8,
                (c.b() as f32 * 0.55).clamp(22.0, 130.0) as u8,
            )
        } else {
            let max_ch = c.r().max(c.g()).max(c.b()).max(1) as f32;
            let boost = (238.0 / max_ch).clamp(1.0, 2.8);
            let br = (c.r() as f32 * boost).min(255.0);
            let bg = (c.g() as f32 * boost).min(255.0);
            let bb = (c.b() as f32 * boost).min(255.0);
            let boosted = Color32::from_rgb(br.round() as u8, bg.round() as u8, bb.round() as u8);
            let lum = color_luminance(boosted);
            let white_mix = if lum < 0.55 { 0.48 } else { 0.24 };
            widgets::mix(boosted, Color32::WHITE, white_mix)
        }
    };
    let mut best_a = pal[0];
    let mut best_b = pal[3];
    let mut max_sat = -1.0f32;
    for c in pal {
        let sat = (c.r().max(c.g()).max(c.b()) as f32) - (c.r().min(c.g()).min(c.b()) as f32);
        if sat > max_sat {
            max_sat = sat;
            best_a = c;
        }
    }
    let mut max_diff = -1.0f32;
    for c in pal {
        let diff = (c.r() as f32 - best_a.r() as f32).abs()
            + (c.g() as f32 - best_a.g() as f32).abs()
            + (c.b() as f32 - best_a.b() as f32).abs();
        if diff > max_diff {
            max_diff = diff;
            best_b = c;
        }
    }
    let a = lift_readable(best_a);
    let b = if max_diff < 36.0 {
        let comp = Color32::from_rgb(255u8.saturating_sub(best_a.r() / 2), 255u8.saturating_sub(best_a.g() / 2), 255u8.saturating_sub(best_a.b() / 2));
        widgets::mix(a, comp, 0.35)
    } else {
        lift_readable(best_b)
    };
    match mode {
        LyricColorMode::Default => None,
        LyricColorMode::ArtworkColor => Some((a, a)),
        LyricColorMode::ArtworkGradient => Some((a, b)),
    }
}

pub fn build_word_synced_job(
    line: &LyricLine,
    next_line_time: Option<f64>,
    wrapped: &str,
    font_id: FontId,
    is_light_bg: bool,
    base_alpha: u8,
    current_pos: f64,
    halign: egui::Align,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.halign = halign;

    let tint = ACTIVE_LYRIC_TINT.lock().ok().and_then(|g| *g);
    let dim_factor = if tint.is_some() { 0.52 } else { 0.48 };
    let dim_alpha = ((base_alpha as f32) * dim_factor).round().clamp(48.0, 165.0) as u8;
    let color_at = |frac: f32, alpha: u8| -> Color32 {
        if let Some((ca, cb)) = tint {
            let m = widgets::mix(ca, cb, frac.clamp(0.0, 1.0));
            let lifted = if is_light_bg {
                let lum = 0.299 * m.r() as f32 + 0.587 * m.g() as f32 + 0.114 * m.b() as f32;
                if lum > 155.0 { widgets::mix(m, Color32::from_rgb(18, 22, 30), 0.55) } else { m }
            } else {
                widgets::mix(m, Color32::WHITE, 0.28)
            };
            Color32::from_rgba_unmultiplied(lifted.r(), lifted.g(), lifted.b(), alpha)
        } else {
            adaptive_fg(is_light_bg, alpha)
        }
    };
    let unlit_base = if is_light_bg {
        Color32::from_rgba_unmultiplied(128, 128, 132, base_alpha)
    } else {
        adaptive_fg(false, dim_alpha)
    };
    let full_col = color_at(0.5, base_alpha);
    let dim_col = unlit_base;

    let sweep_char_col = |t_start: f64, t_end: f64, char_idx: usize, total_chars: usize, frac: f32| -> Color32 {
        let anim_preset = active_lyric_anim();
        let pre_a = if anim_preset == uphold_core::models::LyricAnimPreset::Typewriter {
            (dim_alpha / 3).max(6)
        } else if anim_preset == uphold_core::models::LyricAnimPreset::LightUp {
            base_alpha
        } else if is_light_bg {
            base_alpha
        } else {
            dim_alpha
        };
        let dark_unlit = if is_light_bg {
            Color32::from_rgba_unmultiplied(128, 128, 132, base_alpha)
        } else {
            Color32::from_rgba_unmultiplied(16, 18, 26, 148)
        };
        let unlit_col = if is_light_bg {
            Color32::from_rgba_unmultiplied(128, 128, 132, pre_a)
        } else {
            adaptive_fg(false, pre_a)
        };
        if current_pos <= t_start {
            if anim_preset == uphold_core::models::LyricAnimPreset::LightUp {
                dark_unlit
            } else {
                unlit_col
            }
        } else if current_pos >= t_end {
            if anim_preset == uphold_core::models::LyricAnimPreset::LightUp {
                let base = color_at(frac, base_alpha);
                widgets::mix(base, Color32::WHITE, if is_light_bg { 0.0 } else { 0.22 })
            } else {
                color_at(frac, base_alpha)
            }
        } else {
            let dur = (t_end - t_start).max(0.08);
            let word_u = ((current_pos - t_start) / dur).clamp(0.0, 1.0);
            let k = total_chars.max(1) as f64;
            let c_norm = (char_idx.min(total_chars.saturating_sub(1)) as f64 + 0.5) / k;
            let half_w = if anim_preset == uphold_core::models::LyricAnimPreset::Typewriter {
                (0.45 / k).clamp(0.06, 0.18)
            } else if total_chars >= 12 {
                0.24
            } else if anim_preset == uphold_core::models::LyricAnimPreset::LightUp {
                (1.6 / k).clamp(0.28, 0.65)
            } else {
                (1.4 / k).clamp(0.24, 0.55)
            };
            let front = -half_w + word_u * (1.0 + 2.0 * half_w);
            let p = ((front - c_norm + half_w) / (2.0 * half_w)).clamp(0.0, 1.0) as f32;
            let s = p * p * (3.0 - 2.0 * p);
            let s_perc = s * (0.30 + 0.70 * s);
            let a = (pre_a as f32 + (base_alpha as f32 - pre_a as f32) * s_perc)
                .round()
                .clamp(0.0, 255.0) as u8;
            if anim_preset == uphold_core::models::LyricAnimPreset::LightUp && !is_light_bg {
                let target_col = widgets::mix(color_at(frac, base_alpha), Color32::WHITE, 0.22);
                let flash = (1.0 - (p - 0.55).abs() * 2.2).clamp(0.0, 1.0);
                let blended = widgets::mix(dark_unlit, target_col, s_perc);
                let lit = widgets::mix(blended, Color32::WHITE, 0.22 * flash);
                Color32::from_rgba_unmultiplied(lit.r(), lit.g(), lit.b(), a)
            } else {
                widgets::mix(unlit_col, color_at(frac, base_alpha), s_perc)
            }
        }
    };
    let word_col = |t_start: f64, t_end: f64| -> Color32 { sweep_char_col(t_start, t_end, 0, 1, 0.5) };

    if uphold_core::text_shape::is_rtl_text(wrapped) {
        let lines_vec: Vec<Vec<&str>> = wrapped
            .split('\n')
            .map(|l| l.split_whitespace().collect())
            .collect();
        let flat_weights: Vec<f64> = lines_vec
            .iter()
            .flat_map(|ws| ws.iter())
            .map(|w| (w.chars().count().max(1) as f64).powf(0.85) + 0.55)
            .collect();
        let total_w: f64 = flat_weights.iter().sum::<f64>().max(1.0);
        let word_count = flat_weights.len().max(1);
        let default_line_end = next_line_time
            .filter(|&nt| nt > line.time_sec)
            .unwrap_or(line.time_sec + 3.5);
        let synth_dur = match next_line_time {
            Some(nt) if nt > line.time_sec => {
                let gap = nt - line.time_sec;
                if gap <= 6.5 {
                    (gap * 0.90).max(0.28)
                } else {
                    (word_count as f64 * 0.52 + 0.60).clamp(1.2, 5.2)
                }
            }
            _ => (word_count as f64 * 0.48 + 0.60).clamp(1.0, 5.2),
        };

        let mut acc_w = 0.0;
        let mut wi = 0usize;
        let mut line_colored: Vec<Vec<(String, Color32)>> = Vec::with_capacity(lines_vec.len());
        for ws in &lines_vec {
            let mut row = Vec::with_capacity(ws.len());
            for &w_str in ws {
                let col = if let Some(lw) = line.words.get(wi) {
                    let t_end = lw.end_sec.unwrap_or_else(|| {
                        line.words.get(wi + 1).map(|nw| nw.time_sec).unwrap_or(default_line_end)
                    });
                    word_col(lw.time_sec, t_end.max(lw.time_sec + 0.12))
                } else {
                    let wt = flat_weights.get(wi).copied().unwrap_or(2.0);
                    let t_start = line.time_sec + synth_dur * (acc_w / total_w);
                    let t_end = line.time_sec + synth_dur * ((acc_w + wt) / total_w);
                    acc_w += wt;
                    word_col(t_start, t_end.max(t_start + 0.14))
                };
                wi += 1;
                let shaped = uphold_core::text_shape::shape_word_visual(w_str).into_owned();
                row.push((shaped, col));
            }
            line_colored.push(row);
        }

        for (li, row) in line_colored.iter().enumerate() {
            if li > 0 {
                job.append("\n", 0.0, egui::TextFormat::simple(font_id.clone(), dim_col));
            }
            for (ri, (word_vis, col)) in row.iter().rev().enumerate() {
                if ri > 0 {
                    job.append(" ", 0.0, egui::TextFormat::simple(font_id.clone(), *col));
                }
                job.append(word_vis, 0.0, egui::TextFormat::simple(font_id.clone(), *col));
            }
        }
        return job;
    }

    if !line.words.is_empty() {
        let mut wi = 0usize;
        let mut w_total_chars = line.words[0].text.chars().filter(|c| !c.is_whitespace()).count().max(1);
        let mut w_chars_left = line.words[0].text.chars().filter(|c| !c.is_whitespace()).count();
        while wi + 1 < line.words.len() && w_chars_left == 0 {
            wi += 1;
            let cnt = line.words[wi].text.chars().filter(|c| !c.is_whitespace()).count();
            w_total_chars = cnt.max(1);
            w_chars_left = cnt;
        }

        let default_line_end = next_line_time
            .filter(|&nt| nt > line.time_sec)
            .unwrap_or(line.time_sec + 3.5);
        let mut norm_times: Vec<(f64, f64)> = Vec::with_capacity(line.words.len());
        let mut mono_cursor = line.time_sec;
        for (i, w) in line.words.iter().enumerate() {
            let t0 = if w.time_sec >= mono_cursor - 0.04 {
                w.time_sec.max(mono_cursor)
            } else {
                mono_cursor
            };
            let raw_end = w.end_sec.unwrap_or_else(|| {
                line.words.get(i + 1).map(|nw| nw.time_sec).unwrap_or(default_line_end)
            });
            let t1 = raw_end.max(t0 + 0.12);
            mono_cursor = t0;
            norm_times.push((t0, t1));
        }

        let mut run = String::new();
        let mut run_col = full_col;
        let mut has_run = false;

        for ch in wrapped.chars() {
            let col = if ch.is_whitespace() {
                if has_run {
                    run_col
                } else {
                    dim_col
                }
            } else {
                while wi + 1 < line.words.len() && w_chars_left == 0 {
                    wi += 1;
                    let cnt = line.words[wi].text.chars().filter(|c| !c.is_whitespace()).count();
                    w_total_chars = cnt.max(1);
                    w_chars_left = cnt;
                }
                let (t_start, t_end) = norm_times[wi];
                let frac = if line.words.len() <= 1 { 0.5 } else { wi as f32 / (line.words.len() - 1) as f32 };
                let char_idx = w_total_chars.saturating_sub(w_chars_left);
                let c = sweep_char_col(t_start, t_end, char_idx, w_total_chars, frac);
                w_chars_left = w_chars_left.saturating_sub(1);
                c
            };

            if has_run && col != run_col {
                job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
                run.clear();
            }
            run.push(ch);
            run_col = col;
            has_run = true;
        }

        if !run.is_empty() {
            job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
        }
        if active_romanize() && !ACTIVE_SUPPRESS_ROMANIZE.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(rom) = line.romaji.clone().or_else(|| uphold_core::romanize::romanize_line(&line.text)) {
                let rom_sz = (font_id.size * 0.40).clamp(11.0, 15.5);
                let rom_col = adaptive_fg(is_light_bg, ((base_alpha as f32) * 0.62).round().clamp(36.0, 195.0) as u8);
                job.append("\n", 0.0, egui::TextFormat::simple(FontId::new(2.0, egui::FontFamily::Proportional), rom_col));
                job.append(&rom, 0.0, egui::TextFormat::simple(FontId::new(rom_sz, egui::FontFamily::Proportional), rom_col));
            }
        }
        return job;
    }

    let mut tokens: Vec<(String, bool)> = Vec::new();
    let mut cur = String::new();
    let mut cur_is_word = false;
    for ch in wrapped.chars() {
        let is_w = !ch.is_whitespace();
        if cur.is_empty() {
            cur_is_word = is_w;
            cur.push(ch);
        } else if is_w == cur_is_word {
            cur.push(ch);
        } else {
            tokens.push((std::mem::take(&mut cur), cur_is_word));
            cur_is_word = is_w;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push((cur, cur_is_word));
    }

    let word_weights: Vec<f64> = tokens
        .iter()
        .filter(|(_, is_w)| *is_w)
        .map(|(t, _)| (t.chars().count().max(1) as f64).powf(0.85) + 0.55)
        .collect();
    let total_w: f64 = word_weights.iter().sum::<f64>().max(1.0);
    let word_count = word_weights.len().max(1);
    let synth_dur = match next_line_time {
        Some(nt) if nt > line.time_sec => {
            let gap = nt - line.time_sec;
            if gap <= 9.0 {
                (gap * 0.92).max(0.26)
            } else {
                (word_count as f64 * 0.52 + 0.60).clamp(1.2, 6.5)
            }
        }
        _ => (word_count as f64 * 0.48 + 0.60).clamp(1.0, 5.2),
    };

    let total_line_chars: usize = tokens
        .iter()
        .filter(|(_, is_w)| *is_w)
        .map(|(t, _)| t.chars().count().max(1))
        .sum::<usize>()
        .max(1);
    let line_end = line.time_sec + synth_dur.max(0.18);
    let use_woosh = active_lyric_anim() != uphold_core::models::LyricAnimPreset::Typewriter;

    let mut acc_w = 0.0;
    let mut wi = 0usize;
    let mut global_ci = 0usize;
    let mut run = String::new();
    let mut run_col = dim_col;
    let mut has_run = false;
    for (tok, is_w) in tokens {
        if is_w {
            let w = word_weights[wi];
            let frac = if word_count <= 1 { 0.5 } else { wi as f32 / (word_count - 1) as f32 };
            let t_start = line.time_sec + synth_dur * (acc_w / total_w);
            let t_end = line.time_sec + synth_dur * ((acc_w + w) / total_w);
            acc_w += w;
            wi += 1;
            let tot_chars = tok.chars().count().max(1);
            for (ci, ch) in tok.chars().enumerate() {
                let col = if use_woosh {
                    sweep_char_col(line.time_sec, line_end, global_ci, total_line_chars, frac)
                } else {
                    sweep_char_col(t_start, t_end.max(t_start + 0.14), ci, tot_chars, frac)
                };
                global_ci += 1;
                if has_run && col != run_col {
                    job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
                    run.clear();
                }
                run.push(ch);
                run_col = col;
                has_run = true;
            }
        } else {
            let space_col = if has_run { run_col } else { dim_col };
            if has_run && space_col != run_col {
                job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
                run.clear();
            }
            run.push_str(&tok);
            run_col = space_col;
            has_run = true;
        }
    }
    if !run.is_empty() {
        job.append(&run, 0.0, egui::TextFormat::simple(font_id.clone(), run_col));
    }

    if active_romanize() && !ACTIVE_SUPPRESS_ROMANIZE.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(rom) = line.romaji.clone().or_else(|| uphold_core::romanize::romanize_line(&line.text)) {
            let rom_sz = (font_id.size * 0.40).clamp(11.0, 15.5);
            let rom_col = adaptive_fg(is_light_bg, ((base_alpha as f32) * 0.62).round().clamp(36.0, 195.0) as u8);
            job.append("\n", 0.0, egui::TextFormat::simple(FontId::new(2.0, egui::FontFamily::Proportional), rom_col));
            job.append(&rom, 0.0, egui::TextFormat::simple(FontId::new(rom_sz, egui::FontFamily::Proportional), rom_col));
        }
    }

    job
}

pub fn paint_active_lyric_galley(
    painter: &egui::Painter,
    pos: Pos2,
    galley: std::sync::Arc<egui::Galley>,
    fallback_col: Color32,
) {
    painter.galley(pos, galley, fallback_col);
}

pub fn layout_word_synced_lyric(
    painter: &egui::Painter,
    line: &LyricLine,
    next_line_time: Option<f64>,
    wrapped: &str,
    font_id: FontId,
    is_light_bg: bool,
    base_alpha: u8,
    current_pos: f64,
    halign: egui::Align,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_job(build_word_synced_job(
        line,
        next_line_time,
        wrapped,
        font_id,
        is_light_bg,
        base_alpha,
        current_pos,
        halign,
    ))
}

static ACTIVE_SUPPRESS_ROMANIZE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn is_companion_romaji_line(lyrics: &LyricsData, idx: usize) -> bool {
    if idx == 0 {
        return false;
    }
    let prev = lyrics.lines.get(idx - 1).map(|l| l.text.trim()).unwrap_or("");
    let curr = lyrics.lines.get(idx).map(|l| l.text.trim()).unwrap_or("");
    !prev.is_empty()
        && !curr.is_empty()
        && uphold_core::romanize::has_non_latin(prev)
        && !uphold_core::romanize::has_non_latin(curr)
}

fn line_has_companion_next(lyrics: &LyricsData, idx: usize) -> bool {
    lyrics
        .lines
        .get(idx + 1)
        .map(|nxt| {
            let cur = lyrics.lines[idx].text.trim();
            let n = nxt.text.trim();
            !cur.is_empty()
                && !n.is_empty()
                && uphold_core::romanize::has_non_latin(cur)
                && !uphold_core::romanize::has_non_latin(n)
        })
        .unwrap_or(false)
}

fn color_luminance(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

fn adaptive_fg(is_light: bool, alpha: u8) -> Color32 {
    if is_light {
        Color32::from_rgba_unmultiplied(16, 18, 24, alpha)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_fullscreen_top_controls(
    ui: &mut Ui,
    top_right_anchor: Pos2,
    is_light_bg: bool,
    palette: &ThemePalette,
    audio: &AudioEngine,
    is_fullscreen: &mut bool,
    on_swap_monitor: &mut bool,
    show_monitor: bool,
    id_prefix: &str,
) {
    let p = ui.painter().clone();
    let fg_primary = adaptive_fg(is_light_bg, 244);
    let fg_muted = adaptive_fg(is_light_bg, 195);
    let karaoke_on = audio.is_karaoke();

    let h = 36.0;
    let btn_sz = 28.0;
    let gap = 6.0;
    let pad = 4.0;
    let show_monitor = show_monitor && crate::platform::monitor_count() > 1;
    let count = if show_monitor { 3.0 } else { 2.0 };
    let total_w = pad * 2.0 + count * btn_sz + (count - 1.0) * gap;
    let dock_r = Rect::from_min_size(
        pos2(top_right_anchor.x - total_w, top_right_anchor.y - h * 0.5),
        vec2(total_w, h),
    );

    if palette.is_liquid {
        let dock_mat = crate::liquid_glass::LiquidGlassMaterial::dock();
        crate::liquid_glass::paint_liquid_glass(
            &p,
            dock_r,
            &[crate::liquid_glass::GlassPrim::pill(dock_r)],
            0.0,
            &dock_mat,
            false,
            0.0,
        );
    } else {
        let dock_fill = if is_light_bg {
            widgets::with_alpha(palette.bg_surface, 210)
        } else {
            widgets::with_alpha(palette.bg_surface, 224)
        };
        let dock_stroke = palette.border_light;
        p.rect_filled(dock_r.translate(vec2(0.0, 2.0)), h * 0.5, Color32::from_black_alpha(48));
        p.rect_filled(dock_r, h * 0.5, dock_fill);
        p.rect_stroke(dock_r, h * 0.5, Stroke::new(1.0_f32, dock_stroke));
    }

    let mut x = dock_r.min.x + pad + btn_sz * 0.5;
    let cy = dock_r.center().y;

    let k_c = pos2(x, cy);
    let k_r = Rect::from_center_size(k_c, vec2(btn_sz, btn_sz));
    let k_resp = ui.interact(k_r, ui.id().with((id_prefix, "karaoke")), Sense::click());
    let k_fb = widgets::button_feedback(ui, &k_resp, k_c, 16.0, palette.accent);
    let k_fill = if karaoke_on {
        widgets::with_alpha(palette.accent, 225)
    } else if k_resp.hovered() {
        adaptive_fg(is_light_bg, 28)
    } else {
        Color32::TRANSPARENT
    };
    p.circle_filled(k_c, btn_sz * 0.5 * k_fb, k_fill);
    let k_fg = if karaoke_on { Color32::WHITE } else if k_resp.hovered() { fg_primary } else { fg_muted };
    let k_id = k_resp.id;
    let k_clicked = k_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if karaoke_on { "Karaoke Mode: ON" } else { "Karaoke Mode (reduce vocals)" })
        .clicked();
    let (k_at, k_step) = widgets::trigger_icon_anim(ui.ctx(), k_id.with("anim"), k_clicked, Icon::Mic);
    widgets::paint_icon_anim(&p, Rect::from_center_size(k_c, vec2(13.5, 13.5) * k_fb), Icon::Mic, k_fg, k_at, k_step);
    if k_clicked {
        audio.set_karaoke(!karaoke_on);
    }
    x += btn_sz + gap;

    if show_monitor {
        let m_c = pos2(x, cy);
        let m_r = Rect::from_center_size(m_c, vec2(btn_sz, btn_sz));
        let m_resp = ui.interact(m_r, ui.id().with((id_prefix, "mon")), Sense::click());
        let m_fb = widgets::button_feedback(ui, &m_resp, m_c, 16.0, palette.accent);
        if m_resp.hovered() {
            p.circle_filled(m_c, btn_sz * 0.5 * m_fb, adaptive_fg(is_light_bg, 28));
        }
        let m_id = m_resp.id;
        let m_hovered = m_resp.hovered();
        let m_clicked = m_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Switch display (Ctrl+M)")
            .clicked();
        let (m_at, m_step) = widgets::trigger_icon_anim(ui.ctx(), m_id.with("anim"), m_clicked, Icon::Monitor);
        widgets::paint_icon_anim(&p, Rect::from_center_size(m_c, vec2(13.5, 13.5) * m_fb), Icon::Monitor, if m_hovered { fg_primary } else { fg_muted }, m_at, m_step);
        if m_clicked {
            *on_swap_monitor = true;
        }
        x += btn_sz + gap;
    }

    let e_c = pos2(x, cy);
    let e_r = Rect::from_center_size(e_c, vec2(btn_sz, btn_sz));
    let e_resp = ui.interact(e_r, ui.id().with((id_prefix, "exit")), Sense::click());
    let e_fb = widgets::button_feedback(ui, &e_resp, e_c, 16.0, Color32::from_rgb(239, 68, 68));
    let e_fill = if e_resp.hovered() {
        Color32::from_rgba_unmultiplied(239, 68, 68, 195)
    } else {
        adaptive_fg(is_light_bg, 18)
    };
    p.circle_filled(e_c, btn_sz * 0.5 * e_fb, e_fill);
    let e_fg = if e_resp.hovered() { Color32::WHITE } else { fg_primary };
    let e_id = e_resp.id;
    let e_clicked = e_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Exit fullscreen (Esc)")
        .clicked();
    let (e_at, e_step) = widgets::trigger_icon_anim(ui.ctx(), e_id.with("anim"), e_clicked, Icon::Close);
    widgets::paint_icon_anim(&p, Rect::from_center_size(e_c, vec2(11.5, 11.5) * e_fb), Icon::Close, e_fg, e_at, e_step);
    if e_clicked {
        *is_fullscreen = false;
    }
}

pub fn render_fullscreen_view(
    ui: &mut Ui,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    palette: &ThemePalette,
    covers: &CoverManager,
    is_fullscreen: &mut bool,
    mode: &mut FullscreenMode,
    appearance: &mut PlayerAppearance,
    custom_style: &CustomPlayerStyle,
    lyric_distance_blur: bool,
    on_save_appearance: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let status = audio.status();
    let current_pos = (status.position_sec + *lyric_offset_sec).max(0.0);
    let is_playing = status.state == PlaybackState::Playing;
    let resolved = ResolvedPlayerStyle::resolve(*appearance, custom_style, lyric_distance_blur);

    let track_opt = status.current_track.as_ref();
    let tint = track_opt.map(|t| covers.color_for_track(t)).unwrap_or(palette.accent);
    let cover_pal = track_opt
        .map(|t| covers.palette_for_track(t))
        .unwrap_or([palette.accent; 4]);
    let cover_texture = track_opt.and_then(|t| covers.get_hd_for_track(t));

    let screen_rect = ui.max_rect();
    let painter = ui.painter().clone();
    let time = ui.input(|i| i.time);
    let speed = if is_playing { 1.55 } else { 0.50 };
    let t = time * speed;

    if !paint_blurred_video_snippet_bg(&painter, screen_rect) {
    match resolved.background {
        CustomPlayerBg::DeepSolid => {
            let deep = widgets::mix(Color32::from_rgb(7, 8, 12), cover_pal[0], 0.08);
            painter.rect_filled(screen_rect, 0.0, deep);
        }
        CustomPlayerBg::CoverWash => {
            let base_bg = widgets::mix(cover_pal[0], Color32::from_rgb(6, 7, 11), 0.86);
            painter.rect_filled(screen_rect, 0.0, base_bg);
            if let Some(tex) = cover_texture {
                let sz = tex.size_vec2();
                let aspect_img = (sz.x / sz.y.max(1.0)).max(0.01);
                let aspect_scr = (screen_rect.width() / screen_rect.height().max(1.0)).max(0.01);
                let uv = if aspect_img > aspect_scr {
                    let frac = (aspect_scr / aspect_img).clamp(0.1, 1.0);
                    let m = (1.0 - frac) * 0.5;
                    Rect::from_min_max(pos2(m, 0.0), pos2(1.0 - m, 1.0))
                } else {
                    let frac = (aspect_img / aspect_scr).clamp(0.1, 1.0);
                    let m = (1.0 - frac) * 0.5;
                    Rect::from_min_max(pos2(0.0, m), pos2(1.0, 1.0 - m))
                };
                painter.image(tex.id(), screen_rect, uv, Color32::from_white_alpha(38));
            }
            widgets::radial_glow(&painter, screen_rect.center(), screen_rect.width().max(screen_rect.height()) * 0.65, widgets::with_alpha(cover_pal[1], 32));
        }
        CustomPlayerBg::AccentGradient => {
            let top_c = widgets::mix(Color32::from_rgb(10, 12, 18), tint, 0.34);
            let bot_c = Color32::from_rgb(7, 8, 12);
            widgets::rounded_gradient(&painter, screen_rect, 0.0, top_c, bot_c);
            widgets::radial_glow(&painter, pos2(screen_rect.max.x * 0.8, screen_rect.min.y + 120.0), screen_rect.width() * 0.45, widgets::with_alpha(tint, 44));
        }
        CustomPlayerBg::AmbientGlow => {
            let base_bg = widgets::mix(cover_pal[0], palette.bg_base, 0.82);
            painter.rect_filled(screen_rect, 0.0, base_bg);
            let orb_scale = screen_rect.width().max(screen_rect.height()) * 0.62;
            let orb_specs = [
                (0.28 + 0.20 * (t * 0.82).sin(), 0.32 + 0.18 * (t * 0.68).cos(), orb_scale, widgets::mix(cover_pal[0], palette.bg_base, 0.42), 52u8),
                (0.72 + 0.20 * (t * 0.64 + 1.4).cos(), 0.66 + 0.18 * (t * 0.72 + 0.8).sin(), orb_scale * 0.96, widgets::mix(cover_pal[1], palette.bg_base, 0.42), 48u8),
            ];
            for (fx, fy, rad, col, alpha) in orb_specs {
                let c = pos2(
                    screen_rect.min.x + screen_rect.width() * fx as f32,
                    screen_rect.min.y + screen_rect.height() * fy as f32,
                );
                widgets::radial_glow(&painter, c, rad, widgets::with_alpha(col, alpha));
            }
        }
    }
    }

    let is_light_bg = color_luminance(palette.bg_base) > 0.52;

    let fg_primary = adaptive_fg(is_light_bg, 255);
    let fg_secondary = adaptive_fg(is_light_bg, 195);
    let fg_dim = adaptive_fg(is_light_bg, 140);
    let track_rail = adaptive_fg(is_light_bg, 48);
    let play_icon_col = if is_light_bg { Color32::WHITE } else { Color32::from_rgb(14, 15, 20) };

    let is_compact = screen_rect.width() < 560.0;
    if is_compact {
        render_mobile_fullscreen(
            ui,
            screen_rect,
            palette,
            audio,
            track_opt,
            cover_texture,
            lyrics,
            mode,
            is_fullscreen,
            on_prev_next,
            on_toggle_like,
            &status,
            is_playing,
            current_pos,
            time,
            fg_primary,
            fg_secondary,
            fg_dim,
            track_rail,
            tint,
            lyric_offset_sec,
            on_open_lyric_picker,
            on_import_lyrics,
            on_open_audio_picker,
        );
        return;
    }

    if *appearance == PlayerAppearance::Custom {
        render_desktop_custom_freeform(
            ui,
            screen_rect,
            palette,
            audio,
            track_opt,
            cover_texture,
            lyrics,
            custom_style,
            &resolved,
            is_fullscreen,
            on_toggle_like,
            on_prev_next,
            on_swap_monitor,
            &status,
            is_playing,
            current_pos,
            time,
            fg_primary,
            fg_secondary,
            fg_dim,
            track_rail,
            play_icon_col,
            tint,
            lyric_offset_sec,
            on_open_lyric_picker,
            on_import_lyrics,
            on_open_audio_picker,
        );
        return;
    }

    if resolved.layout == CustomPlayerLayout::CornerArc {
        render_desktop_corner_arc(
            ui,
            screen_rect,
            palette,
            audio,
            track_opt,
            cover_texture,
            lyrics,
            appearance,
            &resolved,
            is_fullscreen,
            on_save_appearance,
            on_toggle_like,
            on_prev_next,
            on_swap_monitor,
            &status,
            is_playing,
            current_pos,
            time,
            fg_primary,
            fg_secondary,
            fg_dim,
            track_rail,
            play_icon_col,
            tint,
            lyric_offset_sec,
            on_open_lyric_picker,
            on_import_lyrics,
            on_open_audio_picker,
        );
        return;
    }

    if matches!(resolved.layout, CustomPlayerLayout::Poster | CustomPlayerLayout::Minimal) {
        render_desktop_editorial_layout(
            ui,
            screen_rect,
            palette,
            audio,
            track_opt,
            cover_texture,
            lyrics,
            appearance,
            &resolved,
            is_fullscreen,
            on_save_appearance,
            on_toggle_like,
            on_prev_next,
            on_swap_monitor,
            &status,
            is_playing,
            current_pos,
            time,
            fg_primary,
            fg_secondary,
            fg_dim,
            track_rail,
            play_icon_col,
            tint,
            lyric_offset_sec,
            on_open_lyric_picker,
            on_import_lyrics,
            on_open_audio_picker,
        );
        return;
    }

    let prev_pa_id = ui.id().with("fs_prev_player_appearance");
    let prev_pa = ui.ctx().data_mut(|d| d.get_temp::<PlayerAppearance>(prev_pa_id));
    if prev_pa != Some(*appearance) {
        ui.ctx().data_mut(|d| d.insert_temp(prev_pa_id, *appearance));
        if resolved.layout == CustomPlayerLayout::Vinyl {
            *mode = FullscreenMode::Vinyl;
        } else {
            *mode = FullscreenMode::Lyrics;
        }
    }
    if resolved.layout == CustomPlayerLayout::Vinyl {
        *mode = FullscreenMode::Vinyl;
    } else if *appearance == PlayerAppearance::Waveform {
        *mode = FullscreenMode::Lyrics;
    }
    let top_bar_w = if is_compact {
        (screen_rect.width() - 24.0).max(260.0)
    } else {
        (screen_rect.width() * 0.52).clamp(440.0, 720.0)
    };
    let top_bar_y = if is_compact {
        screen_rect.min.y + 44.0
    } else {
        screen_rect.min.y + (screen_rect.height() * 0.042).clamp(26.0, 46.0)
    };
    let top_bar_rect = Rect::from_center_size(
        pos2(screen_rect.center().x, top_bar_y),
        vec2(top_bar_w, 42.0),
    );

    let glass_bg = if is_light_bg {
        Color32::from_rgba_unmultiplied(255, 255, 255, 130)
    } else {
        Color32::from_rgba_unmultiplied(16, 18, 26, 140)
    };
    let glass_border = adaptive_fg(is_light_bg, 28);
    painter.rect_filled(top_bar_rect, 21.0, glass_bg);
    painter.rect_stroke(top_bar_rect, 21.0, Stroke::new(1.0_f32, glass_border));

    let logo_r = Rect::from_center_size(pos2(top_bar_rect.min.x + 24.0, top_bar_rect.center().y), vec2(22.0, 22.0));
    if let Some(logo) = covers.get_logo() {
        painter.image(
            logo.id(),
            logo_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            fg_primary,
        );
    }
    if !is_compact {
        painter.text(
            pos2(logo_r.max.x + 10.0, top_bar_rect.center().y),
            Align2::LEFT_CENTER,
            "UPHOLD",
            FontId::new(14.0, widgets::bold()),
            fg_primary,
        );
    }

    let switch_c = if is_compact {
        pos2(top_bar_rect.center().x - 10.0, top_bar_rect.center().y)
    } else {
        top_bar_rect.center()
    };
    let pill_w = if is_compact { 84.0 } else { 112.0 };
    let pill_offset = if is_compact { 46.0 } else { 60.0 };
    let l_rect = Rect::from_center_size(pos2(switch_c.x - pill_offset, switch_c.y), vec2(pill_w, 26.0));
    let l_resp = ui.interact(l_rect, ui.id().with("mode_lyrics"), Sense::click());
    let l_fb = widgets::button_feedback(ui, &l_resp, l_rect.center(), 26.0, fg_primary);
    let dl_rect = Rect::from_center_size(l_rect.center(), l_rect.size() * l_fb);
    let l_active = *mode == FullscreenMode::Lyrics;
    if l_active {
        painter.rect_filled(dl_rect, 13.0 * l_fb, fg_primary);
    } else if l_resp.hovered() {
        painter.rect_filled(dl_rect, 13.0 * l_fb, adaptive_fg(is_light_bg, 20));
    }
    let l_col = if l_active { play_icon_col } else { fg_secondary };
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(dl_rect.min.x + 16.0 * l_fb, dl_rect.center().y), vec2(12.0, 12.0) * l_fb), Icon::Lyrics, l_col);
    painter.text(
        pos2(dl_rect.min.x + 30.0 * l_fb, dl_rect.center().y),
        Align2::LEFT_CENTER,
        if is_compact { "Lyrics" } else { "Lyrics Stage" },
        FontId::new(11.5 * l_fb, widgets::semibold()),
        l_col,
    );
    if l_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *mode = FullscreenMode::Lyrics;
    }

    let v_rect = Rect::from_center_size(pos2(switch_c.x + pill_offset, switch_c.y), vec2(pill_w, 26.0));
    let v_resp = ui.interact(v_rect, ui.id().with("mode_vinyl"), Sense::click());
    let v_fb = widgets::button_feedback(ui, &v_resp, v_rect.center(), 26.0, fg_primary);
    let dv_rect = Rect::from_center_size(v_rect.center(), v_rect.size() * v_fb);
    let v_active = *mode == FullscreenMode::Vinyl;
    if v_active {
        painter.rect_filled(dv_rect, 13.0 * v_fb, fg_primary);
    } else if v_resp.hovered() {
        painter.rect_filled(dv_rect, 13.0 * v_fb, adaptive_fg(is_light_bg, 20));
    }
    let v_col = if v_active { play_icon_col } else { fg_secondary };
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(dv_rect.min.x + 16.0 * v_fb, dv_rect.center().y), vec2(12.0, 12.0) * v_fb), Icon::Disc, v_col);
    painter.text(
        pos2(dv_rect.min.x + 30.0 * v_fb, dv_rect.center().y),
        Align2::LEFT_CENTER,
        if is_compact { "Vinyl" } else { "Vinyl Focus" },
        FontId::new(11.5 * v_fb, widgets::semibold()),
        v_col,
    );
    if v_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *mode = FullscreenMode::Vinyl;
    }

    let _ = (appearance, on_save_appearance);
    render_fullscreen_top_controls(
        ui,
        pos2(top_bar_rect.max.x - 10.0, top_bar_rect.center().y),
        is_light_bg,
        palette,
        audio,
        is_fullscreen,
        on_swap_monitor,
        !is_compact,
        "classic",
    );

    let stage_top = top_bar_rect.max.y + 24.0;
    let stage_bottom = if *mode == FullscreenMode::Lyrics {
        screen_rect.max.y - 24.0
    } else {
        screen_rect.max.y - 110.0
    };
    let stage_h = stage_bottom - stage_top;

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);

    match mode {
        FullscreenMode::Lyrics => {
            let has_lyrics = !lyrics.lines.is_empty();
            let pad_x = if is_compact { 20.0 } else { (screen_rect.width() * 0.06).clamp(32.0, 120.0) };
            let stage_w = (screen_rect.width() - pad_x * 2.0).min(1360.0);
            let stage_x0 = screen_rect.center().x - stage_w * 0.5;

            let art_sz = if is_compact {
                (stage_w * 0.44).clamp(130.0, 180.0)
            } else if has_lyrics {
                (stage_h * 0.48).clamp(200.0, 440.0).min(stage_w * 0.36)
            } else {
                (stage_h * 0.56).clamp(240.0, 500.0).min(stage_w * 0.55)
            };
            let col_gap = (stage_w * 0.075).clamp(40.0, 108.0);
            let left_x = if is_compact {
                screen_rect.center().x - (stage_w.min(340.0)) * 0.5
            } else if has_lyrics {
                stage_x0
            } else {
                screen_rect.center().x - art_sz * 0.5
            };
            let left_col_w = if is_compact { stage_w.min(340.0) } else { art_sz };
            let right_x = if is_compact { stage_x0 } else { stage_x0 + art_sz + col_gap };
            let right_w = if is_compact { stage_w } else { (stage_x0 + stage_w - right_x).max(260.0) };

            let total_left_h = art_sz + 20.0 + 58.0 + 24.0 + 104.0;
            let left_top = if is_compact {
                stage_top
            } else {
                (stage_top + (stage_h - total_left_h).max(0.0) * 0.45).max(stage_top)
            };
            let left_rect = Rect::from_min_size(pos2(left_x, left_top), vec2(left_col_w, stage_h));
            let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));

            left_ui.vertical(|ui| {
                let mut art_rect = Rect::NOTHING;
                ui.horizontal(|ui| {
                    if is_compact {
                        ui.add_space(((left_col_w - art_sz) * 0.5).max(0.0));
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::hover());
                    art_rect = r;

                    let cov_round = resolved.cover_rounding(art_sz);
                    for (exp, alpha) in [(16.0_f32, 14u8), (10.0, 20), (4.0, 28)] {
                        painter.rect_filled(art_rect.expand(exp), cov_round + exp * 0.6, Color32::from_black_alpha(alpha));
                    }
                    if resolved.equalizer == CustomEqStyle::Halo {
                        widgets::cover_equalizer_halo(
                            &painter,
                            art_rect,
                            cov_round,
                            tint,
                            &status.spectrum_bands,
                            is_playing,
                            time,
                        );
                    }
                    if let Some((m_id, m_sz)) = track_opt.and_then(|tr| {
                        let alb = tr.album.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&tr.title);
                        crate::apple_motion::current_album_motion(alb, &tr.artist)
                    }) {
                        widgets::artwork_tex_id(ui, art_rect, m_id, m_sz, cov_round);
                    } else {
                        widgets::artwork(ui, art_rect, cover_texture, cov_round, palette.bg_card);
                    }
                });

                if resolved.waveform_deck {
                    ui.add_space(12.0);
                    let spec_rect = ui.allocate_exact_size(vec2(art_sz, 28.0), Sense::hover()).0;
                    let mut spec_ui = ui.new_child(egui::UiBuilder::new().max_rect(spec_rect));
                    render_mini_visualizer(&mut spec_ui, &status.spectrum_bands, palette, vec2(art_sz, 28.0));
                }

                ui.add_space(20.0);

                let ctrl_w = if is_compact { left_col_w } else { art_sz };
                if let Some(track) = track_opt {
                    let tx_w = ctrl_w - 40.0;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            widgets::marquee_text(
                                ui,
                                ui.cursor().min,
                                tx_w,
                                &track.title,
                                FontId::new(24.0, widgets::bold()),
                                fg_primary,
                            );
                            ui.add_space(30.0);
                            let sub = match &track.album {
                                Some(a) if !a.is_empty() => format!("{}  Â·  {}", track.artist, a),
                                _ => track.artist.clone(),
                            };
                            widgets::marquee_text(
                                ui,
                                ui.cursor().min,
                                tx_w,
                                &sub,
                                FontId::new(14.0, widgets::semibold()),
                                fg_secondary,
                            );
                        });

                        let heart_x = if is_compact { left_rect.min.x + ctrl_w - 14.0 } else { art_rect.max.x - 14.0 };
                        let heart_c = pos2(heart_x, ui.cursor().min.y + 16.0);
                        let heart_rect = Rect::from_center_size(heart_c, vec2(32.0, 32.0));
                        let heart = ui.interact(heart_rect, ui.id().with("fs_heart_btn"), Sense::click());
                        let h_fb = widgets::button_feedback(ui, &heart, heart_c, 20.0, fg_primary);
                        if heart.hovered() {
                            painter.circle_filled(heart_c, 15.0 * h_fb, adaptive_fg(is_light_bg, 22));
                        }
                        let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                        let col = if track.liked { fg_primary } else if heart.hovered() { fg_primary } else { fg_dim };
                        let heart_id = heart.id;
                        let heart_clicked = heart.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                        let (h_at, h_step) = widgets::trigger_icon_anim(ui.ctx(), heart_id.with("anim"), heart_clicked, icon);
                        widgets::paint_icon_anim(&painter, Rect::from_center_size(heart_c, vec2(18.0, 18.0) * h_fb), icon, col, h_at, h_step);
                        if heart_clicked {
                            *on_toggle_like = Some(track.id.clone());
                        }
                    });
                }

                ui.add_space(if is_compact { 18.0 } else { 28.0 });

                let player_h = if status.state == PlaybackState::Buffering { 150.0 } else { 132.0 };
                let (player_rect, _) = ui.allocate_exact_size(vec2(ctrl_w, player_h), Sense::hover());
                let lp = ui.painter().clone();

                let bar_rect = Rect::from_min_size(pos2(player_rect.min.x, player_rect.min.y + 4.0), vec2(ctrl_w, 16.0));
                let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar_rect));
                if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, ctrl_w, (pos / dur) as f32, fg_primary, track_rail, is_playing) {
                    audio.seek(f as f64 * dur);
                }

                lp.text(pos2(bar_rect.min.x, bar_rect.max.y + 5.0), Align2::LEFT_TOP, format_time(pos), FontId::proportional(11.0), fg_dim);
                lp.text(pos2(bar_rect.max.x, bar_rect.max.y + 5.0), Align2::RIGHT_TOP, format_time(dur), FontId::proportional(11.0), fg_dim);

                let ctrl_y = player_rect.min.y + 62.0;
                let cx = player_rect.center().x;

                if toggle_icon_at(ui, pos2(cx - 114.0, ctrl_y), 34.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, is_light_bg, "fs_left_shuffle").clicked() {
                    audio.toggle_shuffle();
                }
                if icon_at(ui, pos2(cx - 58.0, ctrl_y), 36.0, Icon::Prev, fg_primary, fg_primary, is_light_bg, "fs_left_prev").clicked() {
                    *on_prev_next = Some(false);
                }

                let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(50.0, 50.0));
                let play_resp = ui.interact(play_r, ui.id().with("fs_left_play"), Sense::click());
                let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("hov"), play_resp.hovered(), 0.14);
                let press_t = ui.ctx().animate_bool_with_time(play_resp.id.with("prs"), play_resp.is_pointer_button_down_on(), 0.08);
                let pr = 24.0 * (1.0 + 0.07 * hov_t - 0.14 * press_t);
                lp.circle_filled(play_r.center(), pr, fg_primary);
                widgets::click_ripple(ui, play_resp.id, play_r.center(), 24.0, fg_primary, play_resp.clicked());
                let t_raw = ui.ctx().animate_bool_with_time(play_resp.id.with("fs_lp_morph"), is_playing, 0.22);
                let pause_t = 1.0 - (1.0 - t_raw.clamp(0.0, 1.0)).powi(3);
                let isz = 20.0 * (1.0 + 0.06 * hov_t - 0.14 * press_t);
                widgets::paint_play_pause_morph(&lp, Rect::from_center_size(play_r.center(), vec2(isz, isz)), pause_t, play_icon_col);
                if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    audio.toggle_play();
                }

                if icon_at(ui, pos2(cx + 58.0, ctrl_y), 36.0, Icon::Next, fg_primary, fg_primary, is_light_bg, "fs_left_next").clicked() {
                    *on_prev_next = Some(true);
                }
                if toggle_icon_at(ui, pos2(cx + 114.0, ctrl_y), 34.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, is_light_bg, "fs_left_repeat").clicked() {
                    audio.toggle_repeat();
                }

                let vol_y = ctrl_y + 44.0;
                let vol_w = (art_sz * 0.62).clamp(150.0, 220.0);
                let vol_start_x = cx - vol_w * 0.5 + 14.0;
                let vol_rect = Rect::from_min_max(pos2(vol_start_x, vol_y - 14.0), pos2(vol_start_x + vol_w, vol_y + 14.0));
                let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
                let vol = if status.is_muted { 0.0 } else { status.volume };
                if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, fg_secondary, track_rail) {
                    audio.set_volume(v);
                }
                let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
                if icon_at(ui, pos2(vol_start_x - 18.0, vol_y), 30.0, vol_icon, fg_dim, fg_primary, is_light_bg, "fs_left_mute").clicked() {
                    audio.toggle_mute();
                }

                if status.state == PlaybackState::Buffering {
                    lp.text(
                        pos2(player_rect.center().x, player_rect.max.y - 6.0),
                        Align2::CENTER_CENTER,
                        "Streaming audio chunks...",
                        FontId::new(11.5, widgets::semibold()),
                        fg_secondary,
                    );
                }
            });

            if has_lyrics {
                let right_top = if is_compact { stage_top + art_sz + 185.0 } else { stage_top };
                let right_h = (stage_bottom - right_top).max(160.0);
                let right_rect = Rect::from_min_size(pos2(right_x, right_top), vec2(right_w, right_h));
                let right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
                let base_lyric_sz = if is_compact { 17.0 } else { (screen_rect.height() * 0.036).clamp(26.0, 42.0) };
                let active_lyric_boost = if is_compact { 3.5 } else { (screen_rect.height() * 0.011).clamp(6.0, 12.0) };
                let lyric_gap = if is_compact { 14.0 } else { (screen_rect.height() * 0.034).clamp(24.0, 40.0) };

                let mut active_idx = 0;
                for (idx, line) in lyrics.lines.iter().enumerate() {
                    if current_pos >= line.time_sec {
                        active_idx = idx;
                    } else {
                        break;
                    }
                }

                let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                let spring_id = ui.id().with("fs_smooth_lyric_idx_v2");
                let target_idx = active_idx as f32;
                let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
                let diff = target_idx - prev_smooth;
                let smooth_idx = if diff.abs() > 8.0 {
                    prev_smooth + diff * (1.0 - (-18.0 * dt).exp())
                } else {
                    prev_smooth + diff * (1.0 - (-9.5 * dt).exp())
                };
                ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));

                let last_idx = lyrics.lines.len().saturating_sub(1);
                let center_i = (smooth_idx.round() as usize).min(last_idx);
                let win_start = center_i.saturating_sub(3);
                let win_end = (center_i + 4).min(last_idx);
                let sp = right_ui.painter().with_clip_rect(right_rect.expand2(vec2(24.0, 0.0)));
                let text_pad_x = 26.0;
                let wrap_w = (right_w - text_pad_x * 2.0).max(160.0);

                let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
                for idx in win_start..=win_end {
                    let trimmed = lyrics.lines[idx].text.trim();
                    let family = widgets::bold();
                    let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
                    let h = if trimmed.is_empty() {
                        34.0
                    } else {
                        let max_sz = if is_comp {
                            ((base_lyric_sz + active_lyric_boost) * 0.44).clamp(11.5, 16.5)
                        } else {
                            base_lyric_sz + active_lyric_boost
                        };
                        let wrapped = wrap_lyric_for_max_size(&sp, trimmed, max_sz, family.clone(), wrap_w);
                        let g = sp.layout(wrapped, FontId::new(max_sz, family), fg_primary, f32::INFINITY);
                        g.size().y
                    };
                    heights.push(h);
                }

                let gap = lyric_gap;
                let mut y_offsets = vec![0.0_f32; heights.len()];
                for (i, idx) in (win_start..=win_end).enumerate().skip(1) {
                    let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
                    let eff_gap = if is_comp { 3.0 } else { gap };
                    y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + eff_gap;
                }

                let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, (heights.len().saturating_sub(1)) as f32);
                let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
                let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
                let frac = rel_smooth - lo as f32;
                let smooth_anchor_offset = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
                let anchor_y = right_rect.min.y + right_rect.height() * 0.38;
                let mut blur_batch: Vec<(Rect, f32)> = Vec::new();
                let mut active_guard_rect: Option<Rect> = None;

                for (local_i, idx) in (win_start..=win_end).enumerate() {
                    let is_comp_active_pair = active_romanize()
                        && is_companion_romaji_line(lyrics, idx)
                        && idx > 0
                        && (idx - 1) == active_idx;
                    let raw_dist = (idx as f32 - smooth_idx).abs();
                    let dist = if is_comp_active_pair { 0.0 } else { raw_dist };
                    let visibility = if dist <= 0.12 {
                        if is_comp_active_pair { 0.86 } else { 1.0 }
                    } else if dist <= 1.15 {
                        let t = ((dist - 0.12) / 1.03).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        1.0 - s * 0.74
                    } else if dist <= 2.25 {
                        let t = ((dist - 1.15) / 1.10).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        0.26 * (1.0 - s)
                    } else {
                        0.0
                    };
                    if visibility <= 0.01 {
                        continue;
                    }

                    let line = &lyrics.lines[idx];
                    let trimmed = line.text.trim();
                    let y = anchor_y + (y_offsets[local_i] - smooth_anchor_offset);
                    let h = heights[local_i];
                    let line_rect = Rect::from_min_size(pos2(right_rect.min.x + text_pad_x, y), vec2(wrap_w, h.max(30.0)));

                    let resp = right_ui.interact(line_rect, ui.id().with(("fs_lyric_line", idx)), Sense::click());
                    let hover_boost = if resp.hovered() { 0.35 } else { 0.0 };
                    let alpha = ((visibility + hover_boost).clamp(0.0, 1.0) * 255.0) as u8;

                    if trimmed.is_empty() {
                        let dot_y = line_rect.center().y;
                        for d in 0..3 {
                            let dx = line_rect.min.x + 8.0 + d as f32 * 16.0;
                            let (rad, d_alpha) = if idx == active_idx {
                                let wave = ((time as f32 * 3.8 - d as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                                (4.2 + wave * 2.4, ((0.45 + wave * 0.55) * alpha as f32) as u8)
                            } else {
                                (3.4, (alpha as f32 * 0.65) as u8)
                            };
                            sp.circle_filled(pos2(dx, dot_y), rad, adaptive_fg(is_light_bg, d_alpha));
                        }
                    } else {
                        let raw = (1.0 - dist.min(1.0)).clamp(0.0, 1.0);
                        let focus = raw * raw * (3.0 - 2.0 * raw);
                        let family = widgets::bold();
                        let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
                        let font_size = if is_comp {
                            (lyric_anim_size(base_lyric_sz, active_lyric_boost, focus) * 0.44).clamp(11.5, 16.5)
                        } else {
                            lyric_anim_size(base_lyric_sz, active_lyric_boost, focus)
                        };
                        let max_wrap_sz = if is_comp {
                            ((base_lyric_sz + active_lyric_boost) * 0.44).clamp(11.5, 16.5)
                        } else {
                            base_lyric_sz + active_lyric_boost
                        };
                        let wrapped = wrap_lyric_for_max_size(&sp, trimmed, max_wrap_sz, family.clone(), wrap_w);
                        let col = adaptive_fg(is_light_bg, alpha);
                        let f_id = FontId::new(font_size, family);
                        if idx == active_idx && current_pos >= line.time_sec {
                            ACTIVE_SUPPRESS_ROMANIZE.store(line_has_companion_next(lyrics, idx), std::sync::atomic::Ordering::Relaxed);
                            let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                            let galley = layout_word_synced_lyric(
                                &sp,
                                line,
                                next_t,
                                &wrapped,
                                f_id,
                                is_light_bg,
                                alpha,
                                current_pos,
                                egui::Align::LEFT,
                            );
                            ACTIVE_SUPPRESS_ROMANIZE.store(false, std::sync::atomic::Ordering::Relaxed);
                            let g_pos = pos2(line_rect.min.x, line_rect.min.y + ((h - galley.size().y) * 0.5).max(0.0));
                            let g_rect = Rect::from_min_size(g_pos, galley.size());
                            active_guard_rect = Some(match active_guard_rect {
                                Some(prev) => prev.union(g_rect),
                                None => g_rect,
                            });
                            paint_active_lyric_galley(&sp, g_pos, galley, col);
                        } else {
                            let blur_r = if resp.hovered() || is_comp_active_pair {
                                0.0
                            } else {
                                lyric_blur_for_distance(dist, resolved.lyric_blur_strength)
                            };
                            let meas = sp.layout(wrapped.clone(), f_id.clone(), col, f32::INFINITY);
                            let g_pos = pos2(line_rect.min.x, line_rect.min.y + ((h - meas.size().y) * 0.5).max(0.0));
                            let g_rect = Rect::from_min_size(g_pos, meas.size());
                            if is_comp_active_pair {
                                active_guard_rect = Some(match active_guard_rect {
                                    Some(prev) => prev.union(g_rect),
                                    None => g_rect,
                                });
                            }
                            let edge_f = vertical_clip_fade(g_pos.y, g_pos.y + meas.size().y, right_rect);
                            if edge_f > 0.02 {
                                let eff_col = if active_lyric_anim() == uphold_core::models::LyricAnimPreset::LightUp && idx > active_idx {
                                    let a_dark = ((142.0 * edge_f).round().clamp(0.0, 255.0)) as u8;
                                    if is_light_bg { Color32::from_rgba_unmultiplied(140, 146, 158, a_dark) } else { Color32::from_rgba_unmultiplied(16, 18, 26, a_dark) }
                                } else {
                                    adaptive_fg(is_light_bg, ((alpha as f32) * edge_f).round().clamp(0.0, 255.0) as u8)
                                };
                                paint_blurred_lyric_text_collected(&sp, g_pos, &wrapped, f_id, eff_col, egui::Align::LEFT, blur_r, &mut blur_batch);
                            }
                        }
                    }

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        audio.seek(line.time_sec);
                    }
                }
                if let Some(guard) = active_guard_rect {
                    let g_pad = guard.expand2(vec2(0.0, 3.0));
                    blur_batch.retain_mut(|(br, _)| {
                        if br.min.y < g_pad.max.y && br.max.y > g_pad.min.y {
                            if br.center().y < g_pad.center().y {
                                br.max.y = g_pad.min.y;
                            } else {
                                br.min.y = g_pad.max.y;
                            }
                        }
                        br.height() >= 6.0 && br.width() >= 6.0
                    });
                }
                crate::liquid_glass::paint_backdrop_blur_batch(&sp, &blur_batch);
                if lyrics.source == "lrc.red" && win_end == last_idx {
                    let end_y = anchor_y + (y_offsets.last().copied().unwrap_or(0.0) + heights.last().copied().unwrap_or(0.0) + 18.0 - smooth_anchor_offset);
                    if end_y >= right_rect.min.y && end_y <= right_rect.max.y - 20.0 {
                        let credit_rect = Rect::from_min_size(
                            pos2(right_rect.min.x + text_pad_x, end_y),
                            vec2(wrap_w, 22.0),
                        );
                        let mut credit_ui = ui.new_child(egui::UiBuilder::new().max_rect(credit_rect));
                        credit_ui.hyperlink_to(
                            egui::RichText::new("Lyrics by lrc.red").size(12.0).color(fg_dim),
                            "https://lrc.red",
                        );
                    }
                }
            }
        }

        FullscreenMode::Vinyl => {
            let center_x = screen_rect.center().x;
            let center_y = stage_top + stage_h * 0.44;

            let vinyl_radius = (stage_h * 0.30).clamp(130.0, 230.0);
            let vinyl_center = pos2(center_x, center_y);

            let energy = status.spectrum_bands.iter().sum::<f32>() / (status.spectrum_bands.len().max(1) as f32);
            if is_playing {
                for w_i in 0..3 {
                    let wave_phase = ((time * 0.55 + w_i as f64 * 0.33) % 1.0) as f32;
                    let wave_r = vinyl_radius + 10.0 + wave_phase * (82.0 + energy * 36.0);
                    let wave_a = ((1.0 - wave_phase).powf(1.4) * (55.0 + energy * 90.0)).clamp(0.0, 130.0) as u8;
                    painter.circle_stroke(vinyl_center, wave_r, Stroke::new(1.5_f32, widgets::with_alpha(tint, wave_a)));
                }
            }
            let ray_count = 48usize;
            for i in 0..ray_count {
                let ang = (i as f32 / ray_count as f32) * TAU + (time as f32 * 0.18);
                let band = status.spectrum_bands[i % status.spectrum_bands.len()];
                let amp = if is_playing { 6.0 + band * 44.0 } else { 3.0 };
                let p0 = vinyl_center + vec2(ang.cos(), ang.sin()) * (vinyl_radius + 6.0);
                let p1 = vinyl_center + vec2(ang.cos(), ang.sin()) * (vinyl_radius + 6.0 + amp);
                let ray_a = if is_playing { (40.0 + band * 140.0).clamp(30.0, 175.0) as u8 } else { 22 };
                painter.line_segment([p0, p1], Stroke::new(2.2_f32, widgets::with_alpha(tint, ray_a)));
            }

            painter.circle_filled(vinyl_center + vec2(0.0, 16.0), vinyl_radius, Color32::from_black_alpha(110));
            painter.circle_filled(vinyl_center, vinyl_radius, Color32::from_rgb(14, 15, 18));
            painter.circle_stroke(vinyl_center, vinyl_radius, Stroke::new(1.5_f32, Color32::from_white_alpha(30)));

            for r in [170.0, 160.0, 150.0, 140.0, 130.0, 120.0, 110.0, 100.0, 90.0, 80.0] {
                painter.circle_stroke(vinyl_center, r, Stroke::new(0.6_f32, Color32::from_white_alpha(12)));
            }

            let spin_ang = if is_playing { (time * 0.75) as f32 % TAU } else { 0.0 };
            for off in [0.0, 1.5, 3.14, 4.6] {
                let a = spin_ang + off;
                let arc_pts = (0..16).map(|i| {
                    let ang = a + (i as f32 / 16.0) * 0.4;
                    vinyl_center + vec2(ang.cos(), ang.sin()) * (135.0 + (i as f32 % 4.0) * 8.0)
                }).collect();
                painter.add(egui::Shape::line(arc_pts, Stroke::new(1.0_f32, Color32::from_white_alpha(25))));
            }

            let label_radius = 64.0_f32;
            let label_rect = Rect::from_center_size(vinyl_center, vec2(label_radius * 2.0, label_radius * 2.0));
            widgets::artwork(ui, label_rect, cover_texture, label_radius, palette.accent);
            painter.circle_stroke(vinyl_center, label_radius, Stroke::new(1.5_f32, Color32::from_white_alpha(45)));

            painter.circle_filled(vinyl_center, 8.0, palette.bg_base);
            painter.circle_stroke(vinyl_center, 8.0, Stroke::new(1.0_f32, Color32::from_white_alpha(50)));

            if let Some(track) = track_opt {
                let ty = vinyl_center.y + vinyl_radius + 28.0;
                painter.text(pos2(center_x, ty), Align2::CENTER_CENTER, &track.title, FontId::new(32.0, widgets::bold()), fg_primary);
                let sub = match &track.album {
                    Some(a) if !a.is_empty() => format!("{}  Â·  {}", track.artist, a),
                    _ => track.artist.clone(),
                };
                painter.text(pos2(center_x, ty + 28.0), Align2::CENTER_CENTER, sub, FontId::new(15.0, widgets::semibold()), fg_secondary);

                let spec_w = 340.0;
                let spec_rect = Rect::from_center_size(pos2(center_x, ty + 60.0), vec2(spec_w, 20.0));
                let mut spec_ui = ui.new_child(egui::UiBuilder::new().max_rect(spec_rect));
                render_mini_visualizer(&mut spec_ui, &status.spectrum_bands, palette, vec2(spec_w, 20.0));
            }
        }
    }

    if *mode != FullscreenMode::Vinyl {
        return;
    }

    let dock_w = (screen_rect.width() - 80.0).clamp(480.0, 760.0);
    let dock_h = 92.0;
    let dock_rect = Rect::from_center_size(
        pos2(screen_rect.center().x, screen_rect.max.y - 60.0),
        vec2(dock_w, dock_h),
    );

    let seek_y = dock_rect.min.y + 14.0;
    let seek_w = dock_w - 150.0;
    let seek_rect = Rect::from_center_size(pos2(dock_rect.center().x, seek_y), vec2(seek_w, 28.0));

    painter.text(pos2(seek_rect.min.x - 12.0, seek_y), Align2::RIGHT_CENTER, format_time(pos), FontId::proportional(11.5), fg_dim);
    painter.text(pos2(seek_rect.max.x + 12.0, seek_y), Align2::LEFT_CENTER, format_time(dur), FontId::proportional(11.5), fg_dim);

    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, fg_primary, track_rail, is_playing) {
        audio.seek(f as f64 * dur);
    }

    let ctrl_y = dock_rect.min.y + 56.0;
    let cx = dock_rect.center().x;

    if toggle_icon_at(ui, pos2(cx - 96.0, ctrl_y), 32.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, is_light_bg, "fs_dock_shuffle").clicked() {
        audio.toggle_shuffle();
    }
    if icon_at(ui, pos2(cx - 50.0, ctrl_y), 34.0, Icon::Prev, fg_primary, fg_primary, is_light_bg, "fs_dock_prev").clicked() {
        *on_prev_next = Some(false);
    }

    let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(44.0, 44.0));
    let play_resp = ui.interact(play_r, ui.id().with("fs_dock_play"), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(play_resp.id.with("hov"), play_resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(play_resp.id.with("prs"), play_resp.is_pointer_button_down_on(), 0.08);
    let r = 22.0 * (1.0 + 0.07 * hov_t - 0.14 * press_t);
    painter.circle_filled(play_r.center(), r, fg_primary);
    widgets::click_ripple(ui, play_resp.id, play_r.center(), 22.0, fg_primary, play_resp.clicked());
    let t_raw = ui.ctx().animate_bool_with_time(play_resp.id.with("fs_dk_morph"), is_playing, 0.22);
    let pause_t = 1.0 - (1.0 - t_raw.clamp(0.0, 1.0)).powi(3);
    let isz = 19.0 * (1.0 + 0.06 * hov_t - 0.14 * press_t);
    widgets::paint_play_pause_morph(&painter, Rect::from_center_size(play_r.center(), vec2(isz, isz)), pause_t, play_icon_col);
    if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        audio.toggle_play();
    }

    if icon_at(ui, pos2(cx + 50.0, ctrl_y), 34.0, Icon::Next, fg_primary, fg_primary, is_light_bg, "fs_dock_next").clicked() {
        *on_prev_next = Some(true);
    }
    if toggle_icon_at(ui, pos2(cx + 96.0, ctrl_y), 32.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, is_light_bg, "fs_dock_repeat").clicked() {
        audio.toggle_repeat();
    }

    if dock_rect.width() >= 500.0 {
        let vol_w = 90.0;
        let vol_x = dock_rect.max.x - 28.0;
        let vol_rect = Rect::from_min_max(pos2(vol_x - vol_w, ctrl_y - 14.0), pos2(vol_x, ctrl_y + 14.0));
        let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
        let vol = if status.is_muted { 0.0 } else { status.volume };
        if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, fg_secondary, track_rail) {
            audio.set_volume(v);
        }

        let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
        if icon_at(ui, pos2(vol_x - vol_w - 20.0, ctrl_y), 30.0, vol_icon, fg_dim, fg_primary, is_light_bg, "fs_dock_mute").clicked() {
            audio.toggle_mute();
        }
        if icon_at(ui, pos2(vol_x - vol_w - 50.0, ctrl_y), 30.0, Icon::Speaker, fg_dim, palette.accent, is_light_bg, "fs_dock_spk")
            .on_hover_text("Audio Output & Speakers")
            .clicked()
        {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_open_cast"), true));
        }
    }
    render_fullscreen_tools_pill(
        ui,
        Rect::from_min_size(pos2(screen_rect.max.x - 492.0, screen_rect.max.y - 36.0), vec2(472.0, 26.0)),
        palette,
        fg_primary,
        is_light_bg,
        lyric_offset_sec,
        on_open_lyric_picker,
        on_import_lyrics,
        on_open_audio_picker,
    );
}

fn render_fullscreen_tools_pill(
    ui: &mut Ui,
    rect: Rect,
    palette: &ThemePalette,
    fg_primary: Color32,
    is_light_bg: bool,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        let chip = |ui: &mut Ui, id_s: &str, label: &str| -> egui::Response {
            let font = FontId::new(11.0, widgets::semibold());
            let tw = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), fg_primary).size().x);
            let (r, resp) = ui.allocate_exact_size(vec2(tw + 14.0, 22.0), Sense::click());
            let fb = widgets::button_feedback(ui, &resp, r.center(), 14.0, palette.accent);
            let dr = Rect::from_center_size(r.center(), r.size() * fb);
            let fill = if resp.hovered() { adaptive_fg(is_light_bg, 38) } else { adaptive_fg(is_light_bg, 18) };
            ui.painter().rect_filled(dr, 11.0 * fb, fill);
            ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, font, fg_primary);
            let _ = id_s;
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        };
        if chip(ui, "fs_nudge_m", "-0.5s").on_hover_text("Delay lyrics 0.5s").clicked() {
            *lyric_offset_sec = (*lyric_offset_sec - 0.5).clamp(-15.0, 15.0);
        }
        let off_lbl = if lyric_offset_sec.abs() < 0.05 {
            "Sync 0s".to_string()
        } else {
            format!("{:+.1}s", *lyric_offset_sec)
        };
        if chip(ui, "fs_nudge_r", &off_lbl).on_hover_text("Reset lyric timing offset").clicked() {
            *lyric_offset_sec = 0.0;
        }
        if chip(ui, "fs_nudge_p", "+0.5s").on_hover_text("Advance lyrics 0.5s").clicked() {
            *lyric_offset_sec = (*lyric_offset_sec + 0.5).clamp(-15.0, 15.0);
        }
        if chip(ui, "fs_pick_lyr", crate::i18n::t("Wrong lyrics?")).clicked() {
            *on_open_lyric_picker = true;
        }
        if chip(ui, "fs_imp_lyr", crate::i18n::t("Import Lyrics")).clicked() {
            *on_import_lyrics = true;
        }
        if chip(ui, "fs_pick_aud", crate::i18n::t("Wrong audio?")).clicked() {
            *on_open_audio_picker = true;
        }
        if chip(ui, "fs_spk_chip", crate::i18n::t("Speakers")).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_open_cast"), true));
        }
    });
}

fn icon_at(
    ui: &Ui,
    center: Pos2,
    size: f32,
    icon: Icon,
    color: Color32,
    hover: Color32,
    is_light_bg: bool,
    id: &str,
) -> egui::Response {
    let rect = Rect::from_center_size(center, vec2(size, size));
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("prs"), resp.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.08 * hov_t - 0.16 * press_t;
    if hov_t > 0.01 {
        ui.painter().circle_filled(center, size * 0.5 * scale, adaptive_fg(is_light_bg, (22.0 * hov_t) as u8));
    }
    widgets::click_ripple(ui, resp.id, center, size * 0.42, hover, resp.clicked());
    let (anim_t, step) = widgets::trigger_icon_anim(ui.ctx(), resp.id.with("anim"), resp.clicked(), icon);
    widgets::paint_icon_anim(
        ui.painter(),
        Rect::from_center_size(center, vec2(size * 0.52 * scale, size * 0.52 * scale)),
        icon,
        widgets::mix(color, hover, hov_t),
        anim_t,
        step,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn toggle_icon_at(
    ui: &Ui,
    center: Pos2,
    size: f32,
    icon: Icon,
    active: bool,
    fg_primary: Color32,
    fg_dim: Color32,
    is_light_bg: bool,
    id: &str,
) -> egui::Response {
    let col = if active { fg_primary } else { fg_dim };
    let resp = icon_at(ui, center, size, icon, col, fg_primary, is_light_bg, id);
    if active {
        let bar = Rect::from_center_size(pos2(center.x, center.y + size * 0.42), vec2(14.0, 2.5));
        ui.painter().rect_filled(bar, 1.25, fg_primary);
    }
    resp
}

fn format_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{}:{:02}", mins, rem)
}

#[allow(clippy::too_many_arguments)]
fn render_mobile_fullscreen(
    ui: &mut Ui,
    screen_rect: Rect,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    cover_texture: Option<&egui::TextureHandle>,
    lyrics: &uphold_core::models::LyricsData,
    mode: &mut FullscreenMode,
    is_fullscreen: &mut bool,
    on_prev_next: &mut Option<bool>,
    on_toggle_like: &mut Option<String>,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    current_pos: f64,
    _time: f64,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    tint: Color32,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let painter = ui.painter().clone();
    let pad_x = 26.0;
    let content_w = (screen_rect.width() - pad_x * 2.0).max(220.0);
    let tools_menu_id = ui.id().with("mob_fs_tools_menu_open");
    let mut tools_open: bool = ui.ctx().data_mut(|d| d.get_temp(tools_menu_id).unwrap_or(false));
    let mut dots_anchor_pos = pos2(screen_rect.max.x - pad_x - 52.0, screen_rect.min.y + 110.0);

    let top_safe = if cfg!(target_os = "android") { 48.0 } else { 32.0 };
    let close_c = pos2(screen_rect.max.x - 28.0, screen_rect.min.y + top_safe);
    let close_resp = ui.interact(Rect::from_center_size(close_c, vec2(36.0, 36.0)), ui.id().with("mob_fs_close"), Sense::click());
    let c_fb = widgets::button_feedback(ui, &close_resp, close_c, 22.0, fg_primary);
    painter.circle_filled(close_c, 15.0 * c_fb, Color32::from_white_alpha(if close_resp.hovered() { 38 } else { 20 }));
    widgets::paint_icon(&painter, Rect::from_center_size(close_c, vec2(11.0, 11.0) * c_fb), Icon::Close, fg_primary);
    if close_resp.clicked() {
        *is_fullscreen = false;
    }

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);
    let rem = (dur - pos).max(0.0);

    let bottom_safe = if cfg!(target_os = "android") { 48.0 } else { 18.0 };
    let dock_h = 208.0;
    let dock_top = screen_rect.max.y - dock_h - bottom_safe;
    let stage_top = screen_rect.min.y + top_safe + 18.0;

    if *mode == FullscreenMode::Lyrics && !lyrics.lines.is_empty() {
        let hdr_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, stage_top), vec2(content_w, 60.0));
        let mini_art = Rect::from_min_size(hdr_rect.min, vec2(56.0, 56.0));
        painter.rect_filled(mini_art.translate(vec2(0.0, 3.0)), 10.0, Color32::from_black_alpha(70));
        widgets::cover_equalizer_halo(
            &painter,
            mini_art,
            10.0,
            tint,
            &status.spectrum_bands,
            is_playing,
            _time,
        );
        widgets::artwork(ui, mini_art, cover_texture, 10.0, palette.bg_card);

        if let Some(track) = track_opt {
            let tx = mini_art.max.x + 14.0;
            let heart_c = pos2(hdr_rect.max.x - 16.0, hdr_rect.center().y - 2.0);
            let dots_c = pos2(heart_c.x - 38.0, heart_c.y);
            dots_anchor_pos = dots_c;
            let tx_w = (dots_c.x - 22.0 - tx).max(80.0);
            widgets::text_fit(&painter, pos2(tx, hdr_rect.min.y + 10.0), tx_w, &track.title, FontId::new(17.0, widgets::bold()), fg_primary);
            widgets::text_fit(&painter, pos2(tx, hdr_rect.min.y + 32.0), tx_w, &track.artist, FontId::proportional(14.0), fg_secondary);

            let dots_resp = ui.interact(Rect::from_center_size(dots_c, vec2(34.0, 34.0)), ui.id().with("mob_fs_dots"), Sense::click());
            let d_fb = widgets::button_feedback(ui, &dots_resp, dots_c, 20.0, fg_primary);
            if tools_open || dots_resp.hovered() {
                painter.circle_filled(dots_c, 15.0 * d_fb, Color32::from_white_alpha(28));
            }
            for dx in [-5.0, 0.0, 5.0] {
                painter.circle_filled(pos2(dots_c.x + dx * d_fb, dots_c.y), 1.8 * d_fb, if tools_open { palette.accent } else { fg_dim });
            }
            if dots_resp.clicked() {
                tools_open = !tools_open;
                ui.ctx().data_mut(|d| d.insert_temp(tools_menu_id, tools_open));
            }

            let heart_resp = ui.interact(Rect::from_center_size(heart_c, vec2(36.0, 36.0)), ui.id().with("mob_fs_heart"), Sense::click());
            let h_fb = widgets::button_feedback(ui, &heart_resp, heart_c, 22.0, fg_primary);
            let h_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let h_col = if track.liked { fg_primary } else { fg_dim };
            widgets::paint_icon(&painter, Rect::from_center_size(heart_c, vec2(18.0, 18.0) * h_fb), h_icon, h_col);
            if heart_resp.clicked() {
                *on_toggle_like = Some(track.id.clone());
            }
        }

        let lyrics_top = hdr_rect.max.y + 18.0;
        let lyrics_h = (dock_top - lyrics_top - 12.0).max(160.0);
        let lyrics_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, lyrics_top), vec2(content_w, lyrics_h));
        let mut lyrics_ui = ui.new_child(egui::UiBuilder::new().max_rect(lyrics_rect));

        if lyrics.lines.is_empty() {
            painter.text(
                lyrics_rect.center(),
                Align2::CENTER_CENTER,
                "No synced lyrics available",
                FontId::new(16.0, widgets::semibold()),
                fg_dim,
            );
        } else {
            let base_sz = (content_w * 0.066).clamp(21.0, 26.0);
            let active_boost = 5.0;
            let gap = 22.0;

            let switch_pos = current_pos + if is_playing { 0.18 } else { 0.0 };
            let mut active_idx = 0;
            for (idx, line) in lyrics.lines.iter().enumerate() {
                if switch_pos >= line.time_sec {
                    active_idx = idx;
                } else {
                    break;
                }
            }

            let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
            let spring_id = ui.id().with("mob_fs_smooth_lyric");
            let target_idx = active_idx as f32;
            let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
            let diff = target_idx - prev_smooth;
            let smooth_idx = if diff.abs() > 8.0 {
                prev_smooth + diff * (1.0 - (-22.0 * dt).exp())
            } else {
                prev_smooth + diff * (1.0 - (-14.5 * dt).exp())
            };
            ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));

            let _arrival = (1.0 - (smooth_idx - target_idx).abs() * 2.4).clamp(0.0, 1.0);
            let last_idx = lyrics.lines.len().saturating_sub(1);
            let center_i = (smooth_idx.round() as usize).min(last_idx);
            let win_start = center_i.saturating_sub(2);
            let win_end = (center_i + 4).min(last_idx);
            let sp = lyrics_ui.painter().with_clip_rect(lyrics_rect);
            let wrap_w = (content_w - 8.0).max(180.0);

            let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
            for idx in win_start..=win_end {
                let trimmed = lyrics.lines[idx].text.trim();
                let family = widgets::bold();
                let h = if trimmed.is_empty() {
                    36.0
                } else {
                    let max_sz = base_sz + active_boost;
                    let wrapped = wrap_lyric_for_max_size(&sp, trimmed, max_sz, family.clone(), wrap_w);
                    sp.layout(wrapped, FontId::new(max_sz, family), fg_primary, f32::INFINITY).size().y
                };
                heights.push(h);
            }

            let mut y_offsets = vec![0.0_f32; heights.len()];
            for i in 1..heights.len() {
                y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + gap;
            }
            let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, (heights.len().saturating_sub(1)) as f32);
            let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
            let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
            let frac = rel_smooth - lo as f32;
            let smooth_anchor_offset = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
            let anchor_y = lyrics_rect.min.y + lyrics_rect.height() * 0.34;

            for (local_i, idx) in (win_start..=win_end).enumerate() {
                let dist = (idx as f32 - smooth_idx).abs();
                let visibility = if dist <= 0.12 {
                    1.0
                } else if dist <= 1.4 {
                    let t = ((dist - 0.12) / 1.28).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    1.0 - s * 0.52
                } else if dist <= 3.1 {
                    let t = ((dist - 1.4) / 1.7).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    0.48 * (1.0 - s)
                } else {
                    0.0
                };
                if visibility <= 0.01 {
                    continue;
                }

                let line = &lyrics.lines[idx];
                let trimmed = line.text.trim();
                let y = anchor_y + (y_offsets[local_i] - smooth_anchor_offset);
                let h = heights[local_i];
                let line_rect = Rect::from_min_size(pos2(lyrics_rect.min.x, y), vec2(wrap_w, h.max(30.0)));
                let resp = lyrics_ui.interact(line_rect, ui.id().with(("mob_fs_line", idx)), Sense::click());
                let alpha = (visibility.clamp(0.0, 1.0) * 255.0) as u8;

                if trimmed.is_empty() {
                    let dot_y = line_rect.center().y;
                    for d in 0..3 {
                        let dx = line_rect.min.x + 8.0 + d as f32 * 16.0;
                        let (rad, d_alpha) = if idx == active_idx && is_playing {
                            let wave = ((_time as f32 * 3.8 - d as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                            (4.4 + wave * 2.4, ((0.45 + wave * 0.55) * alpha as f32) as u8)
                        } else {
                            (3.8, alpha)
                        };
                        sp.circle_filled(pos2(dx, dot_y), rad, Color32::from_white_alpha(d_alpha));
                    }
                } else {
                    let raw = (1.0 - (dist / 0.72).min(1.0)).clamp(0.0, 1.0);
                    let focus = raw * raw * (3.0 - 2.0 * raw);
                    let family = widgets::bold();
                    let font_size = lyric_anim_size(base_sz, active_boost, focus);
                    let wrapped = wrap_lyric_for_max_size(&sp, trimmed, base_sz + active_boost, family.clone(), wrap_w);
                    let col = Color32::from_white_alpha(alpha);
                    let f_id = FontId::new(font_size, family);
                    let galley = if idx == active_idx && current_pos >= line.time_sec {
                        let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                        layout_word_synced_lyric(
                            &sp,
                            line,
                            next_t,
                            &wrapped,
                            f_id,
                            false,
                            alpha,
                            current_pos,
                            egui::Align::LEFT,
                        )
                    } else {
                        sp.layout(wrapped, f_id, col, f32::INFINITY)
                    };
                    let g_pos = pos2(line_rect.min.x, line_rect.min.y + ((h - galley.size().y) * 0.5).max(0.0));
                    if idx == active_idx && current_pos >= line.time_sec {
                        paint_active_lyric_galley(&sp, g_pos, galley, col);
                    } else {
                        sp.galley(g_pos, galley, col);
                    }
                }

                if resp.clicked() {
                    audio.seek(line.time_sec);
                }
            }
            if lyrics.source == "lrc.red" && win_end == last_idx {
                let end_y = anchor_y + (y_offsets.last().copied().unwrap_or(0.0) + heights.last().copied().unwrap_or(0.0) + 16.0 - smooth_anchor_offset);
                if end_y >= lyrics_rect.min.y && end_y <= lyrics_rect.max.y - 20.0 {
                    let credit_rect = Rect::from_min_size(
                        pos2(lyrics_rect.min.x, end_y),
                        vec2(wrap_w, 22.0),
                    );
                    let mut credit_ui = lyrics_ui.new_child(egui::UiBuilder::new().max_rect(credit_rect));
                    credit_ui.hyperlink_to(
                        egui::RichText::new("Lyrics by lrc.red").size(12.0).color(fg_dim),
                        "https://lrc.red",
                    );
                }
            }
        }
    } else {
        let avail_h = (dock_top - stage_top - 96.0).max(160.0);
        let art_sz = content_w.min(avail_h).clamp(180.0, 310.0);
        let art_rect = Rect::from_center_size(
            pos2(screen_rect.center().x, stage_top + avail_h * 0.5),
            vec2(art_sz, art_sz),
        );
        for (exp, alpha) in [(18.0_f32, 16u8), (10.0, 26), (4.0, 36)] {
            painter.rect_filled(art_rect.expand(exp), 18.0 + exp * 0.4, Color32::from_black_alpha(alpha));
        }
        widgets::cover_equalizer_halo(
            &painter,
            art_rect,
            16.0,
            tint,
            &status.spectrum_bands,
            is_playing,
            _time,
        );
        widgets::artwork(ui, art_rect, cover_texture, 16.0, palette.bg_card);

        if let Some(track) = track_opt {
            let info_y = dock_top - 72.0;
            let heart_c = pos2(screen_rect.max.x - pad_x - 14.0, info_y + 18.0);
            let dots_c = pos2(heart_c.x - 38.0, heart_c.y);
            dots_anchor_pos = dots_c;
            let tx_w = (dots_c.x - 22.0 - (screen_rect.min.x + pad_x)).max(100.0);
            widgets::text_fit(&painter, pos2(screen_rect.min.x + pad_x, info_y), tx_w, &track.title, FontId::new(21.0, widgets::bold()), fg_primary);
            let sub = match &track.album {
                Some(a) if !a.is_empty() => format!("{}  Â·  {}", track.artist, a),
                _ => track.artist.clone(),
            };
            widgets::text_fit(&painter, pos2(screen_rect.min.x + pad_x, info_y + 28.0), tx_w, &sub, FontId::proportional(15.0), fg_secondary);

            let dots_resp = ui.interact(Rect::from_center_size(dots_c, vec2(34.0, 34.0)), ui.id().with("mob_np_dots"), Sense::click());
            let d_fb = widgets::button_feedback(ui, &dots_resp, dots_c, 20.0, fg_primary);
            if tools_open || dots_resp.hovered() {
                painter.circle_filled(dots_c, 15.0 * d_fb, Color32::from_white_alpha(28));
            }
            for dx in [-5.0, 0.0, 5.0] {
                painter.circle_filled(pos2(dots_c.x + dx * d_fb, dots_c.y), 1.9 * d_fb, if tools_open { palette.accent } else { fg_dim });
            }
            if dots_resp.clicked() {
                tools_open = !tools_open;
                ui.ctx().data_mut(|d| d.insert_temp(tools_menu_id, tools_open));
            }

            let heart_resp = ui.interact(Rect::from_center_size(heart_c, vec2(36.0, 36.0)), ui.id().with("mob_np_heart"), Sense::click());
            let h_fb = widgets::button_feedback(ui, &heart_resp, heart_c, 22.0, fg_primary);
            let h_icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
            let h_col = if track.liked { fg_primary } else { fg_dim };
            widgets::paint_icon(&painter, Rect::from_center_size(heart_c, vec2(20.0, 20.0) * h_fb), h_icon, h_col);
            if heart_resp.clicked() {
                *on_toggle_like = Some(track.id.clone());
            }
        }
    }

    let open_t = ui.ctx().animate_bool_with_time(ui.id().with("mob_fs_tools_anim"), tools_open, 0.16);
    if tools_open || open_t > 0.01 {
        let mut close_now = false;
        let menu_w = (screen_rect.width() - 36.0).clamp(220.0, 272.0);
        let menu_h = 216.0;
        let open_below = dots_anchor_pos.y < screen_rect.center().y;
        let anchor_x = (dots_anchor_pos.x + 20.0 - menu_w).clamp(screen_rect.min.x + 14.0, screen_rect.max.x - menu_w - 14.0);
        let target_y = if open_below {
            (dots_anchor_pos.y + 22.0).min(screen_rect.max.y - menu_h - 16.0)
        } else {
            (dots_anchor_pos.y - menu_h - 22.0).max(screen_rect.min.y + 16.0)
        };
        let slide = (1.0 - open_t) * if open_below { -10.0 } else { 10.0 };
        let scale = 0.94 + 0.06 * open_t;
        let base_r = Rect::from_min_size(pos2(anchor_x, target_y + slide), vec2(menu_w, menu_h));
        let drop_r = Rect::from_center_size(base_r.center(), base_r.size() * scale);

        egui::Area::new(ui.id().with("mob_fs_tools_dropdown"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let scrim = ui.allocate_rect(screen_rect, Sense::click());
                let outside_tap = tools_open
                    && open_t > 0.25
                    && (scrim.clicked() || ui.input(|i| i.pointer.any_pressed()))
                    && ui
                        .ctx()
                        .pointer_interact_pos()
                        .map_or(false, |ptr| !drop_r.contains(ptr));
                if outside_tap {
                    close_now = true;
                }
                let p = ui.painter();
                p.rect_filled(drop_r, 16.0, widgets::with_alpha(palette.bg_card, (248.0 * open_t) as u8));
                p.rect_stroke(drop_r, 16.0, Stroke::new(1.1_f32, widgets::with_alpha(palette.border_light, (255.0 * open_t) as u8)));

                let inner = drop_r.shrink(14.0);
                let iw = inner.width().max(180.0);
                let chip_bg = if palette.bg_card.r() > 140 {
                    widgets::with_alpha(palette.text_primary, 16)
                } else {
                    Color32::from_white_alpha(22)
                };
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                child.set_clip_rect(drop_r);
                child.spacing_mut().item_spacing.y = 8.0;
                child.label(egui::RichText::new(crate::i18n::t("Lyric Sync Offset")).family(widgets::semibold()).size(12.0).color(palette.text_secondary));
                child.allocate_ui_with_layout(
                    vec2(iw, 34.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let bw = ((iw - 12.0) / 3.0).max(56.0);
                        if widgets::pill_button(ui, ui.id().with("mob_sync_m"), "-0.5s", vec2(bw, 32.0), 11.0, chip_bg, palette.text_primary, palette.accent, false, true).clicked() {
                            *lyric_offset_sec = (*lyric_offset_sec - 0.5).clamp(-15.0, 15.0);
                        }
                        let off_lbl = if lyric_offset_sec.abs() < 0.05 { "Sync 0s".to_string() } else { format!("{:+.1}s", *lyric_offset_sec) };
                        if widgets::pill_button(ui, ui.id().with("mob_sync_r"), &off_lbl, vec2(bw, 32.0), 11.0, widgets::with_alpha(palette.accent, 215), Color32::WHITE, Color32::WHITE, true, true).clicked() {
                            *lyric_offset_sec = 0.0;
                        }
                        if widgets::pill_button(ui, ui.id().with("mob_sync_p"), "+0.5s", vec2(bw, 32.0), 11.0, chip_bg, palette.text_primary, palette.accent, false, true).clicked() {
                            *lyric_offset_sec = (*lyric_offset_sec + 0.5).clamp(-15.0, 15.0);
                        }
                    },
                );
                let cid = child.id();
                if widgets::pill_button(&mut child, cid.with("mob_wrong_lyr"), crate::i18n::t("Wrong lyrics? Switch source"), vec2(iw, 36.0), 11.0, chip_bg, palette.text_primary, palette.accent, false, true).clicked() {
                    *on_open_lyric_picker = true;
                    close_now = true;
                }
                if widgets::pill_button(&mut child, cid.with("mob_imp_lyr"), crate::i18n::t("Import Lyrics (.lrc)"), vec2(iw, 36.0), 11.0, chip_bg, palette.text_primary, palette.accent, false, true).clicked() {
                    *on_import_lyrics = true;
                    close_now = true;
                }
                if widgets::pill_button(&mut child, cid.with("mob_wrong_aud"), crate::i18n::t("Wrong audio? Re-pick source"), vec2(iw, 36.0), 11.0, chip_bg, palette.text_primary, palette.accent, false, true).clicked() {
                    *on_open_audio_picker = true;
                    close_now = true;
                }
            });
        if close_now {
            ui.ctx().data_mut(|d| d.insert_temp(tools_menu_id, false));
        }
    }

    let seek_rect = Rect::from_min_size(pos2(screen_rect.min.x + pad_x, dock_top), vec2(content_w, 28.0));
    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::seek_bar(&mut seek_ui, content_w, (pos / dur) as f32, Color32::from_white_alpha(230), track_rail) {
        audio.seek(f as f64 * dur);
    }

    let time_y = seek_rect.max.y + 2.0;
    painter.text(pos2(seek_rect.min.x, time_y), Align2::LEFT_TOP, format_time(pos), FontId::proportional(11.5), fg_dim);
    painter.text(pos2(seek_rect.max.x, time_y), Align2::RIGHT_TOP, format!("-{}", format_time(rem)), FontId::proportional(11.5), fg_dim);

    let ctrl_y = time_y + 48.0;
    let cx = screen_rect.center().x;
    if icon_at(ui, pos2(cx - 94.0, ctrl_y), 54.0, Icon::Prev, fg_primary, fg_primary, false, "mob_dock_prev").clicked() {
        *on_prev_next = Some(false);
    }
    let mob_play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(68.0, 68.0));
    let mob_play_resp = ui.interact(mob_play_r, ui.id().with("mob_dock_play"), Sense::click());
    let mp_hov = ui.ctx().animate_bool_with_time(mob_play_resp.id.with("hov"), mob_play_resp.hovered(), 0.14);
    let mp_prs = ui.ctx().animate_bool_with_time(mob_play_resp.id.with("prs"), mob_play_resp.is_pointer_button_down_on(), 0.08);
    let mp_scale = 1.0 + 0.06 * mp_hov - 0.14 * mp_prs;
    let mp_t_raw = ui.ctx().animate_bool_with_time(mob_play_resp.id.with("morph"), is_playing, 0.22);
    let mp_pause_t = 1.0 - (1.0 - mp_t_raw.clamp(0.0, 1.0)).powi(3);
    widgets::click_ripple(ui, mob_play_resp.id, mob_play_r.center(), 30.0, fg_primary, mob_play_resp.clicked());
    widgets::paint_play_pause_morph(
        ui.painter(),
        Rect::from_center_size(mob_play_r.center(), vec2(36.0 * mp_scale, 36.0 * mp_scale)),
        mp_pause_t,
        fg_primary,
    );
    if mob_play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        audio.toggle_play();
    }
    if icon_at(ui, pos2(cx + 94.0, ctrl_y), 54.0, Icon::Next, fg_primary, fg_primary, false, "mob_dock_next").clicked() {
        *on_prev_next = Some(true);
    }

    let vol_y = ctrl_y + 50.0;
    let vol_w = (content_w - 64.0).max(140.0);
    let vol_rect = Rect::from_center_size(pos2(cx, vol_y), vec2(vol_w, 28.0));
    let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
    let vol = if status.is_muted { 0.0 } else { status.volume };
    if let Some(v) = widgets::seek_bar(&mut vol_ui, vol_w, vol, Color32::from_white_alpha(220), track_rail) {
        audio.set_volume(v);
    }
    let mute_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
    if icon_at(ui, pos2(vol_rect.min.x - 20.0, vol_y), 32.0, mute_icon, fg_dim, fg_primary, false, "mob_dock_mute").clicked() {
        audio.toggle_mute();
    }
    widgets::paint_icon(&painter, Rect::from_center_size(pos2(vol_rect.max.x + 20.0, vol_y), vec2(15.0, 15.0)), Icon::Volume, fg_dim);

    let util_y = vol_y + 44.0;
    let lyr_c = pos2(cx - 104.0, util_y);
    let has_lyrics = !lyrics.lines.is_empty();
    let lyr_active = *mode == FullscreenMode::Lyrics && has_lyrics;
    let lyr_resp = ui.interact(Rect::from_center_size(lyr_c, vec2(48.0, 48.0)), ui.id().with("mob_dock_lyrics"), Sense::click());
    let lyr_scale = if has_lyrics {
        1.0 - 0.14 * ui.ctx().animate_bool_with_time(lyr_resp.id.with("prs"), lyr_resp.is_pointer_button_down_on(), 0.08)
    } else {
        1.0
    };
    if lyr_active {
        painter.circle_filled(lyr_c, 20.0 * lyr_scale, Color32::from_white_alpha(215));
    }
    if has_lyrics {
        widgets::click_ripple(ui, lyr_resp.id, lyr_c, 22.0, fg_primary, lyr_resp.clicked());
    }
    widgets::paint_icon(
        &painter,
        Rect::from_center_size(lyr_c, vec2(19.0 * lyr_scale, 19.0 * lyr_scale)),
        Icon::Lyrics,
        if lyr_active {
            Color32::from_rgb(18, 18, 22)
        } else if has_lyrics {
            fg_secondary
        } else {
            widgets::with_alpha(fg_dim, 90)
        },
    );
    if has_lyrics && lyr_resp.clicked() {
        *mode = if lyr_active { FullscreenMode::Vinyl } else { FullscreenMode::Lyrics };
    }

    if toggle_icon_at(ui, pos2(cx, util_y), 48.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, false, "mob_dock_shuffle").clicked() {
        audio.toggle_shuffle();
    }
    if toggle_icon_at(ui, pos2(cx + 104.0, util_y), 48.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, false, "mob_dock_repeat").clicked() {
        audio.toggle_repeat();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_desktop_synced_lyrics(
    ui: &mut Ui,
    rect: Rect,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    current_pos: f64,
    _is_playing: bool,
    time: f64,
    _fg_primary: Color32,
    fg_secondary: Color32,
    is_light_bg: bool,
    blur_strength: f32,
    centered: bool,
    id_salt: &str,
) {
    let sp = ui.painter().with_clip_rect(rect.expand2(vec2(28.0, 0.0)));
    let text_pad_x = 30.0;
    let text_rect = rect.shrink2(vec2(text_pad_x, 0.0));
    if lyrics.lines.is_empty() {
        sp.text(
            rect.center(),
            Align2::CENTER_CENTER,
            crate::i18n::t("No lyrics available for this track."),
            FontId::new(18.0, widgets::semibold()),
            fg_secondary,
        );
        return;
    }

    let base_lyric_sz = (rect.height() * 0.068).clamp(32.0, 48.0);
    let active_lyric_boost = (rect.height() * 0.016).clamp(8.0, 14.0);
    let lyric_gap = (rect.height() * 0.052).clamp(24.0, 42.0);

    let mut active_idx = 0usize;
    for (idx, line) in lyrics.lines.iter().enumerate() {
        if current_pos >= line.time_sec {
            active_idx = idx;
        } else {
            break;
        }
    }

    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let spring_id = ui.id().with((id_salt, "smooth_idx"));
    let target_idx = active_idx as f32;
    let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
    let diff = target_idx - prev_smooth;
    let smooth_idx = if diff.abs() > 8.0 {
        prev_smooth + diff * (1.0 - (-18.0 * dt).exp())
    } else {
        prev_smooth + diff * (1.0 - (-9.5 * dt).exp())
    };
    ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));

    let last_idx = lyrics.lines.len().saturating_sub(1);
    let center_i = (smooth_idx.round() as usize).min(last_idx);
    let win_start = center_i.saturating_sub(4);
    let win_end = (center_i + 5).min(last_idx);
    let wrap_w = text_rect.width().max(160.0);

    let anim_preset = active_lyric_anim();
    let spotlight_scale = if anim_preset == uphold_core::models::LyricAnimPreset::Spotlight { 1.14 } else { 1.0 };
    let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
    let mut wrapped_lines = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
    for idx in win_start..=win_end {
        let trimmed = lyrics.lines[idx].text.trim();
        let family = widgets::bold();
        let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
        let (h, wrapped) = if trimmed.is_empty() {
            (30.0, String::new())
        } else {
            let max_sz = if is_comp {
                ((base_lyric_sz + active_lyric_boost) * 0.44).clamp(11.5, 16.5)
            } else {
                (base_lyric_sz + active_lyric_boost) * spotlight_scale
            };
            let w_str = wrap_lyric_for_max_size(&sp, trimmed, max_sz, family.clone(), (wrap_w - 8.0).max(140.0));
            let rows = w_str.bytes().filter(|&b| b == b'\n').count() + 1;
            let row_h = sp.fonts(|f| f.row_height(&FontId::new(max_sz, family)));
            (rows as f32 * row_h, w_str)
        };
        heights.push(h);
        wrapped_lines.push(wrapped);
    }
    let mut blur_batch: Vec<(Rect, f32)> = Vec::new();

    let mut y_offsets = vec![0.0_f32; heights.len()];
    for (i, idx) in (win_start..=win_end).enumerate().skip(1) {
        let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
        let eff_gap = if is_comp { 3.0 } else { lyric_gap };
        y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + eff_gap;
    }

    let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, heights.len().saturating_sub(1) as f32);
    let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
    let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
    let frac = rel_smooth - lo as f32;
    let smooth_anchor = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
    let anchor_y = rect.min.y + (rect.height() - 104.0).max(160.0) * 0.42;
    let child_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));

    for (local_i, idx) in (win_start..=win_end).enumerate() {
        let dist = (idx as f32 - smooth_idx).abs();
        let visibility = if dist <= 0.12 {
            1.0
        } else if dist <= 1.25 {
            let t = ((dist - 0.12) / 1.13).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            1.0 - s * 0.56
        } else if dist <= 3.8 {
            let t = ((dist - 1.25) / 2.55).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            0.44 * (1.0 - s * 0.68)
        } else {
            0.0
        };
        if visibility <= 0.02 {
            continue;
        }

        let line = &lyrics.lines[idx];
        let trimmed = line.text.trim();
        let y = anchor_y + (y_offsets[local_i] - smooth_anchor);
        let h = heights[local_i];
        let line_rect = Rect::from_min_size(pos2(text_rect.min.x, y), vec2(wrap_w, h.max(28.0)));
        if line_rect.max.y < rect.min.y - 20.0 || line_rect.min.y > rect.max.y + 20.0 {
            continue;
        }

        let resp = child_ui.interact(line_rect, ui.id().with((id_salt, "line", idx)), Sense::click());
        let hover_boost = if resp.hovered() { 0.35 } else { 0.0 };
        let alpha = ((visibility + hover_boost).clamp(0.0, 1.0) * 255.0) as u8;

        if trimmed.is_empty() {
            let dot_y = line_rect.center().y;
            let start_x = if centered { line_rect.center().x - 16.0 } else { line_rect.min.x + 8.0 };
            for d in 0..3 {
                let dx = start_x + d as f32 * 16.0;
                let (rad, d_alpha) = if idx == active_idx {
                    let wave = ((time as f32 * 3.8 - d as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                    (4.2 + wave * 2.4, ((0.45 + wave * 0.55) * alpha as f32) as u8)
                } else {
                    (3.4, (alpha as f32 * 0.65) as u8)
                };
                sp.circle_filled(pos2(dx, dot_y), rad, adaptive_fg(is_light_bg, d_alpha));
            }
        } else {
            let raw = (1.0 - dist.min(1.0)).clamp(0.0, 1.0);
            let focus = raw * raw * (3.0 - 2.0 * raw);
            let family = widgets::bold();
            let anim_preset = active_lyric_anim();
            let is_act_line = idx == active_idx && current_pos >= line.time_sec;
            let line_age = (current_pos - line.time_sec).max(0.0) as f32;
            let (anim_dy, anim_sc) = lyric_anim_y_and_scale(anim_preset, is_act_line, line_age, time);
            let is_comp = active_romanize() && is_companion_romaji_line(lyrics, idx);
            let font_size = if is_comp {
                quantize_font_size((lyric_anim_size(base_lyric_sz, active_lyric_boost, focus) * anim_sc * 0.44).clamp(11.5, 16.5))
            } else {
                quantize_font_size(lyric_anim_size(base_lyric_sz, active_lyric_boost, focus) * anim_sc)
            };
            let wrapped = &wrapped_lines[local_i];
            let col = adaptive_fg(is_light_bg, alpha);
            let f_id = FontId::new(font_size, family);
            let halign = if centered { egui::Align::Center } else { egui::Align::LEFT };
            let gx = if centered {
                line_rect.center().x
            } else {
                line_rect.min.x
            };
            if is_act_line {
                if anim_preset == uphold_core::models::LyricAnimPreset::Bounce && line_age < 0.56 {
                    ui.ctx().request_repaint();
                }
                ACTIVE_SUPPRESS_ROMANIZE.store(line_has_companion_next(lyrics, idx), std::sync::atomic::Ordering::Relaxed);
                let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                let galley = layout_word_synced_lyric(&sp, line, next_t, wrapped, f_id, is_light_bg, alpha, current_pos, halign);
                ACTIVE_SUPPRESS_ROMANIZE.store(false, std::sync::atomic::Ordering::Relaxed);
                let g_x = if centered {
                    let half = galley.size().x * 0.5;
                    gx.clamp(text_rect.min.x + half, (text_rect.max.x - half).max(text_rect.min.x + half))
                } else {
                    gx.min((text_rect.max.x - galley.size().x).max(text_rect.min.x))
                };
                let g_pos = pos2(g_x, line_rect.min.y + ((h - galley.size().y) * 0.5).max(0.0) + anim_dy);
                paint_active_lyric_galley(&sp, g_pos, galley, col);
            } else {
                let blur_r = if resp.hovered() { 0.0 } else { lyric_blur_for_distance(dist, blur_strength) };
                let meas = sp.layout(wrapped.clone(), f_id.clone(), col, f32::INFINITY);
                let g_pos = pos2(gx, line_rect.min.y + ((h - meas.size().y) * 0.5).max(0.0));
                let edge_f = vertical_clip_fade(g_pos.y, g_pos.y + meas.size().y, rect);
                if edge_f > 0.02 {
                    let eff_col = if anim_preset == uphold_core::models::LyricAnimPreset::LightUp && idx >= active_idx {
                        let a_dark = ((alpha as f32) * edge_f).round().clamp(0.0, 255.0) as u8;
                        if is_light_bg { Color32::from_rgba_unmultiplied(128, 128, 132, a_dark) } else { Color32::from_rgba_unmultiplied(16, 18, 26, a_dark.min(148)) }
                    } else if is_light_bg && idx >= active_idx {
                        Color32::from_rgba_unmultiplied(128, 128, 132, ((alpha as f32) * edge_f).round().clamp(0.0, 255.0) as u8)
                    } else {
                        adaptive_fg(is_light_bg, ((alpha as f32) * edge_f).round().clamp(0.0, 255.0) as u8)
                    };
                    paint_blurred_lyric_text_collected(&sp, g_pos, wrapped, f_id, eff_col, halign, blur_r, &mut blur_batch);
                }
            }
        }

        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            audio.seek(line.time_sec);
        }
    }
    crate::liquid_glass::paint_backdrop_blur_batch(&sp, &blur_batch);
    if lyrics.source == "lrc.red" && win_end == last_idx {
        let end_y = anchor_y + (y_offsets.last().copied().unwrap_or(0.0) + heights.last().copied().unwrap_or(0.0) + 16.0 - smooth_anchor);
        if end_y >= rect.min.y && end_y <= rect.max.y - 20.0 {
            let credit_rect = Rect::from_min_size(
                pos2(text_rect.min.x, end_y),
                vec2(text_rect.width(), 22.0),
            );
            let mut credit_ui = ui.new_child(egui::UiBuilder::new().max_rect(credit_rect));
            if centered {
                credit_ui.centered_and_justified(|ui| {
                    ui.hyperlink_to(
                        egui::RichText::new("Lyrics by lrc.red").size(12.0).color(adaptive_fg(is_light_bg, 150)),
                        "https://lrc.red",
                    );
                });
            } else {
                credit_ui.hyperlink_to(
                    egui::RichText::new("Lyrics by lrc.red").size(12.0).color(adaptive_fg(is_light_bg, 150)),
                    "https://lrc.red",
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_desktop_floating_player_bar(
    ui: &mut Ui,
    bar_rect: Rect,
    bar_style: CustomBarStyle,
    show_bar_title: bool,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    play_icon_col: Color32,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let p = ui.painter().clone();
    let screen_w = ui.ctx().screen_rect().width();
    let is_full_dock = bar_style == CustomBarStyle::Docked && bar_rect.width() >= screen_w - 4.0;
    let rounding = match bar_style {
        CustomBarStyle::FloatingPill => bar_rect.height() * 0.5,
        CustomBarStyle::Docked => if is_full_dock { 0.0 } else { 14.0 },
        CustomBarStyle::Minimal => 0.0,
    };
    match bar_style {
        CustomBarStyle::FloatingPill => {
            if palette.is_liquid || !palette.is_apple {
                let dock_mat = crate::liquid_glass::LiquidGlassMaterial::dock();
                crate::liquid_glass::paint_liquid_glass(
                    &p,
                    bar_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(bar_rect, rounding)],
                    0.0,
                    &dock_mat,
                    false,
                    0.0,
                );
            } else {
                p.rect_filled(bar_rect, rounding, Color32::from_white_alpha(12));
                p.rect_stroke(bar_rect, rounding, Stroke::new(1.0_f32, Color32::from_white_alpha(30)));
            }
        }
        CustomBarStyle::Docked => {
            if palette.is_liquid {
                let dock_mat = crate::liquid_glass::LiquidGlassMaterial::dock();
                crate::liquid_glass::paint_liquid_glass(
                    &p,
                    bar_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(bar_rect, rounding)],
                    0.0,
                    &dock_mat,
                    false,
                    0.0,
                );
            } else {
                p.rect_filled(bar_rect, rounding, Color32::from_rgba_unmultiplied(10, 12, 18, 228));
                p.line_segment(
                    [pos2(bar_rect.min.x, bar_rect.min.y), pos2(bar_rect.max.x, bar_rect.min.y)],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(34)),
                );
            }
        }
        CustomBarStyle::Minimal => {
            p.line_segment(
                [pos2(bar_rect.min.x + 12.0, bar_rect.min.y), pos2(bar_rect.max.x - 12.0, bar_rect.min.y)],
                Stroke::new(1.0_f32, Color32::from_white_alpha(30)),
            );
        }
    }

    let cy = bar_rect.center().y;
    let left_w = (bar_rect.width() * 0.27).clamp(150.0, 290.0);
    if show_bar_title {
        if let Some(tr) = track_opt {
            let tx = bar_rect.min.x + 26.0;
            let tw = (left_w - 60.0).max(80.0);
            widgets::text_fit(&p, pos2(tx, cy - 15.0), tw, &tr.title, FontId::new(15.0, widgets::bold()), fg_primary);
            widgets::text_fit(&p, pos2(tx, cy + 3.0), tw, &tr.artist, FontId::proportional(12.5), fg_secondary);
            let hc = pos2(tx + tw + 16.0, cy);
            let hresp = ui.interact(Rect::from_center_size(hc, vec2(30.0, 30.0)), ui.id().with("bar_like"), Sense::click());
            widgets::paint_icon(
                &p,
                Rect::from_center_size(hc, vec2(16.0, 16.0)),
                if tr.liked { Icon::HeartFilled } else { Icon::Heart },
                if tr.liked { fg_primary } else { fg_dim },
            );
            if hresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_toggle_like = Some(tr.id.clone());
            }
        }
    }

    let cx = bar_rect.center().x;
    let ctrl_y = bar_rect.min.y + 30.0;
    if toggle_icon_at(ui, pos2(cx - 92.0, ctrl_y), 28.0, Icon::Shuffle, audio.is_shuffle(), fg_primary, fg_dim, false, "pill_shuf").clicked() {
        audio.toggle_shuffle();
    }
    if icon_at(ui, pos2(cx - 46.0, ctrl_y), 30.0, Icon::Prev, fg_primary, fg_primary, false, "pill_prev").clicked() {
        *on_prev_next = Some(false);
    }
    let play_r = Rect::from_center_size(pos2(cx, ctrl_y), vec2(36.0, 36.0));
    let play_resp = ui.interact(play_r, ui.id().with("pill_play"), Sense::click());
    let t_raw = ui.ctx().animate_bool_with_time(play_resp.id.with("pill_morph"), is_playing, 0.22);
    let pause_t = 1.0 - (1.0 - t_raw.clamp(0.0, 1.0)).powi(3);
    p.circle_filled(play_r.center(), 18.0, fg_primary);
    widgets::paint_play_pause_morph(
        &p,
        Rect::from_center_size(play_r.center(), vec2(15.5, 15.5)),
        pause_t,
        play_icon_col,
    );
    if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        audio.toggle_play();
    }
    if icon_at(ui, pos2(cx + 46.0, ctrl_y), 30.0, Icon::Next, fg_primary, fg_primary, false, "pill_next").clicked() {
        *on_prev_next = Some(true);
    }
    if toggle_icon_at(ui, pos2(cx + 92.0, ctrl_y), 28.0, Icon::Repeat, audio.is_repeat(), fg_primary, fg_dim, false, "pill_rep").clicked() {
        audio.toggle_repeat();
    }

    let dur = status.duration_sec.max(1.0);
    let pos = status.position_sec.clamp(0.0, dur);
    let seek_w = (bar_rect.width() * 0.36).clamp(190.0, 460.0);
    let seek_y = bar_rect.max.y - 16.0;
    let seek_rect = Rect::from_center_size(pos2(cx, seek_y), vec2(seek_w, 28.0));
    p.text(pos2(seek_rect.min.x - 10.0, seek_y), Align2::RIGHT_CENTER, format_time(pos), FontId::proportional(11.0), fg_dim);
    p.text(pos2(seek_rect.max.x + 10.0, seek_y), Align2::LEFT_CENTER, format_time(dur), FontId::proportional(11.0), fg_dim);
    let mut seek_ui = ui.new_child(egui::UiBuilder::new().max_rect(seek_rect));
    if let Some(f) = widgets::wavy_seek_bar(&mut seek_ui, seek_w, (pos / dur) as f32, fg_primary, track_rail, is_playing) {
        audio.seek(f as f64 * dur);
    }

    let tools_id = ui.id().with("bar_tools_open");
    let mut tools_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(tools_id).unwrap_or(false));
    let more_c = pos2(bar_rect.max.x - 28.0, cy);
    let more_r = Rect::from_center_size(more_c, vec2(28.0, 28.0));
    let more_resp = ui.interact(more_r, ui.id().with("bar_more_btn"), Sense::click());
    if more_resp.hovered() || tools_open {
        p.circle_filled(more_c, 13.0, Color32::from_white_alpha(26));
    }
    for dx in [-4.5_f32, 0.0, 4.5] {
        p.circle_filled(pos2(more_c.x + dx, more_c.y), 1.6, fg_secondary);
    }
    if more_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Lyrics & audio options").clicked() {
        tools_open = !tools_open;
    }

    let vol_w = 88.0;
    let vol_x = more_r.min.x - 18.0;
    let vol_rect = Rect::from_min_max(pos2(vol_x - vol_w, cy - 14.0), pos2(vol_x, cy + 14.0));
    let mut vol_ui = ui.new_child(egui::UiBuilder::new().max_rect(vol_rect));
    let vol = if status.is_muted { 0.0 } else { status.volume };
    if let Some(v) = widgets::volume_bar(&mut vol_ui, vol_w, vol, palette.accent, track_rail) {
        audio.set_volume(v);
    }
    let vol_icon = if status.is_muted || status.volume <= 0.01 { Icon::Mute } else { Icon::Volume };
    if icon_at(ui, pos2(vol_x - vol_w - 18.0, cy), 28.0, vol_icon, fg_dim, fg_primary, false, "pill_mute").clicked() {
        audio.toggle_mute();
    }
    if icon_at(ui, pos2(vol_x - vol_w - 48.0, cy), 28.0, Icon::Speaker, fg_dim, palette.accent, false, "pill_speakers")
        .on_hover_text(crate::i18n::t("Audio Output & Speakers"))
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_open_cast"), true));
    }

    if tools_open {
        let actions: [(Icon, &str, u8); 5] = [
            (Icon::Lyrics, crate::i18n::t("Wrong lyrics? Switch source"), 0u8),
            (Icon::Folder, crate::i18n::t("Import Lyrics (.lrc)"), 1u8),
            (Icon::Note, crate::i18n::t("Wrong audio? Re-pick source"), 2u8),
            (Icon::Lyrics, if active_romanize() { crate::i18n::t("Read-Along Romanization: ON") } else { crate::i18n::t("Read-Along Romanization: OFF") }, 3u8),
            (Icon::Play, crate::i18n::t("Video Snippet"), 4u8),
        ];
        let pop_w = 268.0_f32;
        let pop_h = (108.0 + actions.len() as f32 * 36.0 + 16.0).min((ui.ctx().screen_rect().height() - 130.0).max(220.0));
        let anchor_y = (bar_rect.min.y - pop_h - 12.0).max(ui.ctx().screen_rect().min.y + 16.0);
        let anchor = pos2(bar_rect.max.x - pop_w - 8.0, anchor_y);
        let pop_rect = Rect::from_min_size(anchor, vec2(pop_w, pop_h));
        egui::Area::new(ui.id().with("bar_tools_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(pop_rect.min)
            .show(ui.ctx(), |ui| {
                if palette.is_liquid {
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        pop_rect,
                        &[crate::liquid_glass::GlassPrim::rounded(pop_rect, 18.0)],
                        0.0,
                        true,
                        0.0,
                    );
                    ui.painter().rect_filled(pop_rect, 18.0, Color32::from_rgba_unmultiplied(10, 14, 28, 165));
                } else {
                    ui.painter().rect_filled(pop_rect.translate(vec2(0.0, 6.0)), 16.0, Color32::from_black_alpha(120));
                    ui.painter().rect_filled(pop_rect, 16.0, Color32::from_rgba_unmultiplied(18, 20, 28, 245));
                    ui.painter().rect_stroke(pop_rect, 16.0, Stroke::new(1.0_f32, Color32::from_white_alpha(34)));
                }

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(pop_rect.shrink2(vec2(14.0, 12.0))), |ui| {
                    let iw = pop_w - 28.0;
                    ui.vertical(|ui| {
                        ui.set_width(iw);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(crate::i18n::t("Lyrics Timing")).family(widgets::semibold()).size(12.5).color(fg_primary));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let off_lbl = if lyric_offset_sec.abs() < 0.05 {
                                    "0.0s".to_string()
                                } else {
                                    format!("{:+.1}s", *lyric_offset_sec)
                                };
                                ui.label(egui::RichText::new(off_lbl).family(widgets::semibold()).size(11.5).color(palette.accent));
                            });
                        });
                        ui.add_space(6.0);

                        // Stepper pill bar
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            let seg_w = (iw - 12.0) / 3.0;
                            for (lbl, step_kind) in [("-0.5s", -1), (crate::i18n::t("Reset"), 0), ("+0.5s", 1)] {
                                let (sr, sresp) = ui.allocate_exact_size(vec2(seg_w, 28.0), Sense::click());
                                ui.painter().rect_filled(
                                    sr,
                                    9.0,
                                    if sresp.hovered() { Color32::from_white_alpha(32) } else { Color32::from_white_alpha(14) },
                                );
                                ui.painter().text(sr.center(), Align2::CENTER_CENTER, lbl, FontId::new(11.5, widgets::semibold()), fg_primary);
                                if sresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    match step_kind {
                                        -1 => *lyric_offset_sec = (*lyric_offset_sec - 0.5).clamp(-15.0, 15.0),
                                        1 => *lyric_offset_sec = (*lyric_offset_sec + 0.5).clamp(-15.0, 15.0),
                                        _ => *lyric_offset_sec = 0.0,
                                    }
                                }
                            }
                        });

                        ui.add_space(10.0);
                        let (dr, _) = ui.allocate_exact_size(vec2(iw, 1.0), Sense::hover());
                        ui.painter().line_segment([dr.left_center(), dr.right_center()], Stroke::new(1.0_f32, Color32::from_white_alpha(22)));
                        ui.add_space(8.0);

                        for (icon, title, act) in actions {
                            let (rr, rresp) = ui.allocate_exact_size(vec2(iw, 32.0), Sense::click());
                            if rresp.hovered() {
                                ui.painter().rect_filled(rr, 9.0, Color32::from_white_alpha(22));
                            }
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(rr.min.x + 14.0, rr.center().y), vec2(13.5, 13.5)), icon, if rresp.hovered() { palette.accent } else { fg_secondary });
                            ui.painter().text(pos2(rr.min.x + 30.0, rr.center().y), Align2::LEFT_CENTER, title, FontId::new(12.0, widgets::semibold()), fg_primary);
                            if rresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                match act {
                                    0 => *on_open_lyric_picker = true,
                                    1 => *on_import_lyrics = true,
                                    2 => *on_open_audio_picker = true,
                                    3 => ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_toggle_romanize"), true)),
                                    _ => ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_req_toggle_mv"), true)),
                                }
                                tools_open = false;
                            }
                            ui.add_space(4.0);
                        }
                    });
                });
            });
    }
    ui.ctx().data_mut(|d| d.insert_temp(tools_id, tools_open));
}

#[allow(clippy::too_many_arguments)]
fn render_desktop_corner_arc(
    ui: &mut Ui,
    screen_rect: Rect,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    cover_texture: Option<&egui::TextureHandle>,
    lyrics: &LyricsData,
    _appearance: &mut PlayerAppearance,
    resolved: &ResolvedPlayerStyle,
    is_fullscreen: &mut bool,
    _on_save_appearance: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    current_pos: f64,
    time: f64,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    play_icon_col: Color32,
    tint: Color32,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let p = ui.painter().clone();
    let radius = ((screen_rect.height() * 0.90).min(screen_rect.width() * 0.62) * resolved.cover_scale).clamp(360.0, screen_rect.height() * 0.96);
    let max_bar = (radius * 0.14).clamp(34.0, 74.0);
    paint_quarter_circle_cover_and_eq(
        &p,
        screen_rect.min,
        radius,
        cover_texture,
        tint,
        palette.bg_card,
        &status.spectrum_bands,
        is_playing,
        time,
        42,
        max_bar,
        resolved.equalizer != CustomEqStyle::None,
    );
    if is_playing {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    let top_y = screen_rect.min.y + 28.0;
    let is_light_bg = color_luminance(palette.bg_base) > 0.52;
    render_fullscreen_top_controls(
        ui,
        pos2(screen_rect.max.x - 18.0, top_y),
        is_light_bg,
        palette,
        audio,
        is_fullscreen,
        on_swap_monitor,
        true,
        "ca",
    );

    let bar_h = 82.0;
    let bar_pad_x = (screen_rect.width() * 0.045).clamp(24.0, 72.0);
    let bar_rect = Rect::from_min_max(
        pos2(screen_rect.min.x + bar_pad_x, screen_rect.max.y - bar_h - 14.0),
        pos2(screen_rect.max.x - bar_pad_x, screen_rect.max.y - 14.0),
    );

    let lyr_x0 = (screen_rect.min.x + radius + max_bar * 0.55 + 32.0).min(screen_rect.max.x - bar_pad_x - 420.0);
    let lyr_rect = Rect::from_min_max(
        pos2(lyr_x0, screen_rect.min.y + 60.0),
        pos2(screen_rect.max.x - bar_pad_x, bar_rect.min.y - 6.0),
    );
    render_desktop_synced_lyrics(
        ui,
        lyr_rect,
        audio,
        lyrics,
        current_pos,
        is_playing,
        time,
        fg_primary,
        fg_secondary,
        is_light_bg,
        resolved.lyric_blur_strength,
        resolved.center_lyrics,
        "ca_desktop_lyrics",
    );

    render_desktop_floating_player_bar(
        ui,
        bar_rect,
        resolved.bar_style,
        true,
        palette,
        audio,
        track_opt,
        status,
        is_playing,
        fg_primary,
        fg_secondary,
        fg_dim,
        track_rail,
        play_icon_col,
        on_toggle_like,
        on_prev_next,
        lyric_offset_sec,
        on_open_lyric_picker,
        on_import_lyrics,
        on_open_audio_picker,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_desktop_editorial_layout(
    ui: &mut Ui,
    screen_rect: Rect,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    cover_texture: Option<&egui::TextureHandle>,
    lyrics: &LyricsData,
    _appearance: &mut PlayerAppearance,
    resolved: &ResolvedPlayerStyle,
    is_fullscreen: &mut bool,
    _on_save_appearance: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    current_pos: f64,
    time: f64,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    play_icon_col: Color32,
    tint: Color32,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let p = ui.painter().clone();
    let is_minimal = resolved.layout == CustomPlayerLayout::Minimal;
    let top_y = screen_rect.min.y + 28.0;
    render_fullscreen_top_controls(
        ui,
        pos2(screen_rect.max.x - 18.0, top_y),
        color_luminance(palette.bg_base) > 0.52,
        palette,
        audio,
        is_fullscreen,
        on_swap_monitor,
        true,
        "ed",
    );

    let bar_h = 82.0;
    let bar_pad_x = (screen_rect.width() * 0.06).clamp(32.0, 96.0);
    let bar_rect = Rect::from_min_max(
        pos2(screen_rect.min.x + bar_pad_x, screen_rect.max.y - bar_h - 22.0),
        pos2(screen_rect.max.x - bar_pad_x, screen_rect.max.y - 22.0),
    );

    let stage_r = Rect::from_min_max(
        pos2(screen_rect.min.x + bar_pad_x, screen_rect.min.y + 64.0),
        pos2(screen_rect.max.x - bar_pad_x, bar_rect.min.y - 20.0),
    );

    let has_lyrics = !lyrics.lines.is_empty();
    if is_minimal {
        let cov_sz = ((stage_r.height() * 0.24).clamp(110.0, 175.0) * resolved.cover_scale).clamp(96.0, 210.0);
        let top_block_h = cov_sz + 56.0;
        let cov_r = Rect::from_center_size(pos2(stage_r.center().x, stage_r.min.y + cov_sz * 0.5 + 8.0), vec2(cov_sz, cov_sz));
        let cov_round = resolved.cover_rounding(cov_sz);
        if let Some((m_id, m_sz)) = track_opt.and_then(|tr| {
            let alb = tr.album.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&tr.title);
            crate::apple_motion::current_album_motion(alb, &tr.artist)
        }) {
            widgets::artwork_tex_id(ui, cov_r, m_id, m_sz, cov_round);
        } else {
            widgets::artwork(ui, cov_r, cover_texture, cov_round, palette.bg_card);
        }
        if let Some(tr) = track_opt {
            p.text(pos2(stage_r.center().x, cov_r.max.y + 18.0), Align2::CENTER_CENTER, &tr.title, FontId::new(20.0, widgets::bold()), fg_primary);
            p.text(pos2(stage_r.center().x, cov_r.max.y + 40.0), Align2::CENTER_CENTER, &tr.artist, FontId::new(13.5, widgets::semibold()), fg_secondary);
        }
        if has_lyrics {
            let lyr_r = Rect::from_min_max(
                pos2(stage_r.min.x + stage_r.width() * 0.12, stage_r.min.y + top_block_h + 12.0),
                pos2(stage_r.max.x - stage_r.width() * 0.12, screen_rect.max.y - 12.0),
            );
            render_desktop_synced_lyrics(
                ui,
                lyr_r,
                audio,
                lyrics,
                current_pos,
                is_playing,
                time,
                fg_primary,
                fg_secondary,
                color_luminance(palette.bg_base) > 0.52,
                resolved.lyric_blur_strength,
                true,
                "min_desktop_lyrics",
            );
        }
    } else {
        let art_sz = ((stage_r.height() * 0.68).min(stage_r.width() * if has_lyrics { 0.36 } else { 0.48 }) * resolved.cover_scale).clamp(220.0, 480.0);
        let art_center = if has_lyrics {
            pos2(stage_r.min.x + art_sz * 0.5 + 16.0, stage_r.center().y - 16.0)
        } else {
            pos2(stage_r.center().x, stage_r.center().y - 28.0)
        };
        let art_r = Rect::from_center_size(art_center, vec2(art_sz, art_sz));
        let cov_round = resolved.cover_rounding(art_sz);
        p.rect_filled(art_r.expand(10.0), cov_round + 6.0, Color32::from_black_alpha(64));
        if resolved.equalizer == CustomEqStyle::Halo {
            widgets::cover_equalizer_halo(&p, art_r, cov_round, tint, &status.spectrum_bands, is_playing, time);
        }
        if let Some((m_id, m_sz)) = track_opt.and_then(|tr| {
            let alb = tr.album.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&tr.title);
            crate::apple_motion::current_album_motion(alb, &tr.artist)
        }) {
            widgets::artwork_tex_id(ui, art_r, m_id, m_sz, cov_round);
        } else {
            widgets::artwork(ui, art_r, cover_texture, cov_round, palette.bg_card);
        }
        if let Some(tr) = track_opt {
            p.text(pos2(art_r.center().x, art_r.max.y + 24.0), Align2::CENTER_CENTER, &tr.title, FontId::new(24.0, widgets::bold()), fg_primary);
            p.text(pos2(art_r.center().x, art_r.max.y + 50.0), Align2::CENTER_CENTER, &tr.artist, FontId::new(15.0, widgets::semibold()), fg_secondary);
        }
        if has_lyrics {
            let lyr_r = Rect::from_min_max(
                pos2(art_r.max.x + 56.0, stage_r.min.y),
                pos2(stage_r.max.x, screen_rect.max.y - 12.0),
            );
            render_desktop_synced_lyrics(
                ui,
                lyr_r,
                audio,
                lyrics,
                current_pos,
                is_playing,
                time,
                fg_primary,
                fg_secondary,
                color_luminance(palette.bg_base) > 0.52,
                resolved.lyric_blur_strength,
                resolved.center_lyrics,
                "poster_desktop_lyrics",
            );
        }
    }

    render_desktop_floating_player_bar(
        ui,
        bar_rect,
        resolved.bar_style,
        true,
        palette,
        audio,
        track_opt,
        status,
        is_playing,
        fg_primary,
        fg_secondary,
        fg_dim,
        track_rail,
        play_icon_col,
        on_toggle_like,
        on_prev_next,
        lyric_offset_sec,
        on_open_lyric_picker,
        on_import_lyrics,
        on_open_audio_picker,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_desktop_custom_freeform(
    ui: &mut Ui,
    screen_rect: Rect,
    palette: &ThemePalette,
    audio: &mut AudioEngine,
    track_opt: Option<&uphold_core::models::Track>,
    cover_texture: Option<&egui::TextureHandle>,
    lyrics: &LyricsData,
    custom: &CustomPlayerStyle,
    resolved: &ResolvedPlayerStyle,
    is_fullscreen: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
    status: &uphold_audio::AudioStatus,
    is_playing: bool,
    current_pos: f64,
    time: f64,
    fg_primary: Color32,
    fg_secondary: Color32,
    fg_dim: Color32,
    track_rail: Color32,
    play_icon_col: Color32,
    tint: Color32,
    lyric_offset_sec: &mut f64,
    on_open_lyric_picker: &mut bool,
    on_import_lyrics: &mut bool,
    on_open_audio_picker: &mut bool,
) {
    let p = ui.painter().clone();
    let top_y = screen_rect.min.y + 28.0;
    render_fullscreen_top_controls(
        ui,
        pos2(screen_rect.max.x - 18.0, top_y),
        color_luminance(palette.bg_base) > 0.52,
        palette,
        audio,
        is_fullscreen,
        on_swap_monitor,
        true,
        "cf",
    );

    if custom.show_cover {
        if custom.cover_shape == CustomCoverShape::CornerArc {
            let max_rad = screen_rect.height().max(screen_rect.width()) * 1.35;
            let radius = ((screen_rect.height() * 0.62).min(screen_rect.width() * 0.44) * resolved.cover_scale).clamp(220.0, max_rad);
            let max_bar = (radius * 0.14).clamp(28.0, 78.0);
            paint_quarter_circle_cover_and_eq(
                &p,
                screen_rect.min,
                radius,
                cover_texture,
                tint,
                palette.bg_card,
                &status.spectrum_bands,
                is_playing,
                time,
                40,
                max_bar,
                custom.show_eq && resolved.equalizer != CustomEqStyle::None,
            );
        } else {
            let max_art = screen_rect.height().min(screen_rect.width()) * 1.10;
            let art_sz = ((screen_rect.height() * 0.42).min(screen_rect.width() * 0.34) * resolved.cover_scale).clamp(80.0, max_art);
            let cx = screen_rect.min.x + screen_rect.width() * custom.cover_pos[0].clamp(0.04, 0.96);
            let cy = screen_rect.min.y + screen_rect.height() * custom.cover_pos[1].clamp(0.06, 0.92);
            let art_r = Rect::from_center_size(pos2(cx, cy), vec2(art_sz, art_sz));
            let cov_round = resolved.cover_rounding(art_sz);
            if custom.show_eq && resolved.equalizer == CustomEqStyle::Halo {
                widgets::cover_equalizer_halo(&p, art_r, cov_round, tint, &status.spectrum_bands, is_playing, time);
            } else if custom.show_eq && resolved.equalizer == CustomEqStyle::Radial {
                let rr = art_sz * 0.5;
                for i in 0..40usize {
                    let ang = (i as f32 / 40.0) * TAU + (time as f32 * 0.18);
                    let b = status.spectrum_bands[i % status.spectrum_bands.len()];
                    let amp = if is_playing { 6.0 + b * 34.0 } else { 4.0 };
                    let p0 = art_r.center() + vec2(ang.cos(), ang.sin()) * (rr + 6.0);
                    let p1 = art_r.center() + vec2(ang.cos(), ang.sin()) * (rr + 6.0 + amp);
                    p.line_segment([p0, p1], Stroke::new(2.2_f32, widgets::with_alpha(tint, (70.0 + b * 150.0) as u8)));
                }
            }
            p.rect_filled(art_r.expand(8.0), cov_round + 5.0, Color32::from_black_alpha(60));
            if let Some((m_id, m_sz)) = track_opt.and_then(|tr| {
            let alb = tr.album.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&tr.title);
            crate::apple_motion::current_album_motion(alb, &tr.artist)
        }) {
            widgets::artwork_tex_id(ui, art_r, m_id, m_sz, cov_round);
        } else {
            widgets::artwork(ui, art_r, cover_texture, cov_round, palette.bg_card);
        }
            if custom.show_eq && resolved.equalizer == CustomEqStyle::Bars {
                let spec_r = Rect::from_min_size(pos2(art_r.min.x, art_r.max.y + 12.0), vec2(art_sz, 24.0));
                let mut spec_ui = ui.new_child(egui::UiBuilder::new().max_rect(spec_r));
                render_mini_visualizer(&mut spec_ui, &status.spectrum_bands, palette, vec2(art_sz, 24.0));
            }
        }
    }

    if custom.show_title {
        if let Some(tr) = track_opt {
            let tsc = custom.title_scale.clamp(0.60, 2.00);
            let tx = screen_rect.min.x + screen_rect.width() * custom.title_pos[0].clamp(0.06, 0.94);
            let ty = screen_rect.min.y + screen_rect.height() * custom.title_pos[1].clamp(0.08, 0.88);
            let title_vis = uphold_core::text_shape::shape_for_display(&tr.title);
            let artist_vis = uphold_core::text_shape::shape_for_display(&tr.artist);
            let align = if custom.center_title { Align2::CENTER_CENTER } else { Align2::LEFT_CENTER };
            p.text(
                pos2(tx, ty - 11.0 * tsc),
                align,
                title_vis.as_ref(),
                FontId::new(quantize_font_size(24.0 * tsc), widgets::bold()),
                fg_primary,
            );
            p.text(
                pos2(tx, ty + 14.0 * tsc),
                align,
                artist_vis.as_ref(),
                FontId::new(quantize_font_size(15.0 * tsc), widgets::semibold()),
                fg_secondary,
            );
        }
    }

    if custom.show_lyrics {
        let lw = (screen_rect.width() * custom.lyrics_width.clamp(0.28, 0.86)).max(240.0);
        let lh = (screen_rect.height() * 0.64).max(240.0);
        let lx = screen_rect.min.x + screen_rect.width() * custom.lyrics_pos[0].clamp(0.18, 0.82);
        let ly = screen_rect.min.y + screen_rect.height() * custom.lyrics_pos[1].clamp(0.20, 0.72);
        let lyr_rect = Rect::from_center_size(pos2(lx, ly), vec2(lw, lh)).intersect(screen_rect.shrink2(vec2(24.0, 56.0)));
        render_desktop_synced_lyrics(
            ui,
            lyr_rect,
            audio,
            lyrics,
            current_pos,
            is_playing,
            time,
            fg_primary,
            fg_secondary,
            color_luminance(palette.bg_base) > 0.52,
            resolved.lyric_blur_strength,
            custom.center_lyrics,
            "cf_desktop_lyrics",
        );
    }

    let (bar_rect, edge_margin) = match resolved.bar_style {
        CustomBarStyle::FloatingPill => {
            let bh = 82.0;
            let px = (screen_rect.width() * 0.045).clamp(24.0, 72.0);
            let cy = (screen_rect.min.y + screen_rect.height() * custom.bar_y.clamp(0.14, 0.94))
                .clamp(screen_rect.min.y + 72.0, screen_rect.max.y - bh * 0.5 - 16.0);
            (Rect::from_center_size(pos2(screen_rect.center().x, cy), vec2(screen_rect.width() - px * 2.0, bh)), 0.0)
        }
        CustomBarStyle::Docked => {
            let bh = 86.0;
            let raw_y = custom.bar_y.clamp(0.14, 0.96);
            let cy = if raw_y >= 0.86 {
                screen_rect.max.y - bh * 0.5
            } else {
                (screen_rect.min.y + screen_rect.height() * raw_y).clamp(screen_rect.min.y + 72.0, screen_rect.max.y - bh * 0.5)
            };
            (Rect::from_center_size(pos2(screen_rect.center().x, cy), vec2(screen_rect.width(), bh)), 0.0)
        }
        CustomBarStyle::Minimal => {
            let bh = 74.0;
            let px = (screen_rect.width() * 0.045).clamp(24.0, 72.0);
            let cy = (screen_rect.min.y + screen_rect.height() * custom.bar_y.clamp(0.14, 0.94))
                .clamp(screen_rect.min.y + 72.0, screen_rect.max.y - bh * 0.5 - 12.0);
            (Rect::from_center_size(pos2(screen_rect.center().x, cy), vec2(screen_rect.width() - px * 2.0, bh)), 0.0)
        }
    };
    let _ = edge_margin;
    render_desktop_floating_player_bar(
        ui,
        bar_rect,
        resolved.bar_style,
        resolved.bar_show_title,
        palette,
        audio,
        track_opt,
        status,
        is_playing,
        fg_primary,
        fg_secondary,
        fg_dim,
        track_rail,
        play_icon_col,
        on_toggle_like,
        on_prev_next,
        lyric_offset_sec,
        on_open_lyric_picker,
        on_import_lyrics,
        on_open_audio_picker,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomEditorSelection {
    Canvas,
    Cover,
    Title,
    Lyrics,
    PlayerBar,
}

pub fn render_custom_player_editor(
    ui: &mut Ui,
    cp: &mut CustomPlayerStyle,
    saved_players: &mut Vec<uphold_core::models::SavedCustomPlayer>,
    palette: &ThemePalette,
    width: f32,
    is_mobile: bool,
    on_save: &mut bool,
) {
    let sel_id = ui.id().with("custom_player_editor_sel");
    let mut sel = ui
        .ctx()
        .data_mut(|d| d.get_temp::<CustomEditorSelection>(sel_id).unwrap_or(CustomEditorSelection::Cover));

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(crate::i18n::t("Interactive Custom Player Studio"))
                .family(widgets::bold())
                .size(13.5)
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(egui::RichText::new(crate::i18n::t("Reset")).size(11.5).color(palette.text_secondary))
                        .fill(Color32::from_white_alpha(14))
                        .rounding(8.0),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *cp = CustomPlayerStyle::default();
                *on_save = true;
            }
        });
    });
    ui.label(
        egui::RichText::new("Drag Cover, Title, Lyrics, or Player Bar to move them. Click any element to edit it.")
            .size(11.5)
            .color(palette.text_secondary),
    );
    ui.add_space(6.0);
    let stage_presets = [
        (PlayerAppearance::Classic, "Classic"),
        (PlayerAppearance::CornerArc, "Corner Arc"),
        (PlayerAppearance::Poster, "Poster"),
        (PlayerAppearance::Vinyl, "Vinyl"),
        (PlayerAppearance::Minimal, "Minimal"),
        (PlayerAppearance::Waveform, "Waveform"),
        (PlayerAppearance::AuroraStage, "Aurora"),
    ];
    let stage_idx_id = ui.id().with("cp_base_stage_idx");
    let mut base_stage = ui.ctx().data_mut(|d| d.get_temp::<PlayerAppearance>(stage_idx_id).unwrap_or(PlayerAppearance::Classic));
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(crate::i18n::t("Base Stage")).size(11.5).color(palette.text_dim));
        if widgets::animated_dropdown(ui, "cp_base_stage_dd", &mut base_stage, &stage_presets, 150.0, palette) {
            ui.ctx().data_mut(|d| d.insert_temp(stage_idx_id, base_stage));
            let r = ResolvedPlayerStyle::resolve(base_stage, cp, true);
            cp.layout = r.layout;
            cp.cover_shape = match base_stage {
                PlayerAppearance::CornerArc => CustomCoverShape::CornerArc,
                _ => r.cover_shape,
            };
            cp.background = r.background;
            cp.equalizer = r.equalizer;
            cp.show_eq = r.equalizer != CustomEqStyle::None;
            cp.bar_style = r.bar_style;
            cp.bar_show_title = r.bar_show_title;
            cp.cover_scale = r.cover_scale;
            cp.center_lyrics = r.center_lyrics;
            if base_stage == PlayerAppearance::CornerArc {
                cp.lyrics_pos = [0.64, 0.44];
                cp.title_pos = [0.64, 0.16];
            } else {
                cp.cover_pos = [0.30, 0.44];
                cp.lyrics_pos = [0.68, 0.46];
                cp.title_pos = [0.30, 0.72];
            }
            *on_save = true;
        }
    });
    ui.add_space(8.0);

    let app_sr = ui.ctx().screen_rect();
    let app_aspect = (app_sr.height() / app_sr.width().max(1.0)).clamp(0.42, 1.85);
    let (canvas_w, canvas_h) = if is_mobile {
        let cw = (width * 0.62).clamp(180.0, 236.0);
        (cw, (cw * app_aspect.max(1.25)).clamp(280.0, 420.0))
    } else {
        let cw = width.clamp(240.0, 680.0);
        (cw, (cw * app_aspect).clamp(200.0, 380.0))
    };
    let mut canvas_r = Rect::NOTHING;
    let mut canvas_clicked = false;
    ui.horizontal(|ui| {
        if is_mobile {
            let pad = ((width - canvas_w) * 0.5).max(0.0);
            ui.add_space(pad);
        }
        let (cr, resp) = ui.allocate_exact_size(vec2(canvas_w, canvas_h), Sense::click());
        canvas_r = cr;
        canvas_clicked = resp.clicked();
    });
    let p = ui.painter().with_clip_rect(canvas_r);

    match cp.background {
        CustomPlayerBg::DeepSolid => {
            p.rect_filled(canvas_r, if is_mobile { 22.0 } else { 14.0 }, Color32::from_rgb(10, 11, 16));
        }
        CustomPlayerBg::CoverWash => {
            widgets::rounded_gradient(&p, canvas_r, if is_mobile { 22.0 } else { 14.0 }, widgets::mix(palette.accent, Color32::from_rgb(20, 18, 28), 0.55), Color32::from_rgb(10, 11, 16));
        }
        CustomPlayerBg::AccentGradient => {
            widgets::rounded_gradient(&p, canvas_r, if is_mobile { 22.0 } else { 14.0 }, widgets::mix(Color32::from_rgb(14, 16, 24), palette.accent, 0.42), Color32::from_rgb(8, 9, 14));
        }
        CustomPlayerBg::AmbientGlow => {
            p.rect_filled(canvas_r, if is_mobile { 22.0 } else { 14.0 }, Color32::from_rgb(14, 15, 22));
            widgets::radial_glow(&p, pos2(canvas_r.min.x + canvas_w * 0.28, canvas_r.min.y + canvas_h * 0.35), canvas_w * 0.48, widgets::with_alpha(palette.accent, 65));
            widgets::radial_glow(&p, pos2(canvas_r.min.x + canvas_w * 0.78, canvas_r.min.y + canvas_h * 0.65), canvas_w * 0.42, widgets::with_alpha(palette.accent, 45));
        }
    }
    p.rect_stroke(
        canvas_r,
        if is_mobile { 22.0 } else { 14.0 },
        Stroke::new(if sel == CustomEditorSelection::Canvas { 2.0_f32 } else { 1.0_f32 }, if sel == CustomEditorSelection::Canvas { palette.accent } else { Color32::from_white_alpha(36) }),
    );
    if canvas_clicked {
        sel = CustomEditorSelection::Canvas;
    }

    if is_mobile {
        let btn_y = canvas_r.min.y + 18.0;
        let more_c = pos2(canvas_r.max.x - 18.0, btn_y);
        let down_c = pos2(more_c.x - 24.0, btn_y);
        p.circle_filled(more_c, 9.0, Color32::from_white_alpha(26));
        p.circle_filled(down_c, 9.0, Color32::from_white_alpha(26));
        for dx in [-2.6_f32, 0.0, 2.6] {
            p.circle_filled(pos2(more_c.x + dx, more_c.y), 1.0, Color32::WHITE);
        }
        p.line_segment([pos2(down_c.x - 3.2, down_c.y - 1.4), pos2(down_c.x, down_c.y + 2.0)], Stroke::new(1.3_f32, Color32::WHITE));
        p.line_segment([pos2(down_c.x, down_c.y + 2.0), pos2(down_c.x + 3.2, down_c.y - 1.4)], Stroke::new(1.3_f32, Color32::WHITE));
    }

    if cp.show_cover {
        if cp.cover_shape == CustomCoverShape::CornerArc {
            let rad = if is_mobile {
                (canvas_w * 0.42 * cp.cover_scale).clamp(24.0, canvas_w.max(canvas_h) * 1.25)
            } else {
                ((canvas_h * 0.62).min(canvas_w * 0.44) * cp.cover_scale).clamp(24.0, canvas_h.max(canvas_w) * 1.35)
            };
            let max_bar = (rad * 0.14).clamp(5.0, 20.0);
            paint_quarter_circle_cover_and_eq(
                &p,
                canvas_r.min,
                rad,
                None,
                palette.accent,
                widgets::mix(palette.accent, Color32::from_rgb(38, 36, 52), 0.55),
                &[0.5, 0.8, 0.4, 0.9, 0.6, 0.7, 0.3, 0.85],
                true,
                1.0,
                22,
                max_bar,
                cp.show_eq && cp.equalizer != CustomEqStyle::None,
            );
            let hit = Rect::from_min_size(canvas_r.min, vec2(rad, rad));
            let cresp = ui.interact(hit, ui.id().with("ed_cov_arc"), Sense::click());
            if sel == CustomEditorSelection::Cover {
                p.text(pos2(canvas_r.min.x + rad * 0.42, canvas_r.min.y + rad * 0.42), Align2::CENTER_CENTER, "COVER", FontId::new(10.5, widgets::bold()), Color32::WHITE);
            }
            if cresp.clicked() {
                sel = CustomEditorSelection::Cover;
            }
        } else {
            let csz = if is_mobile {
                (canvas_w * 0.46 * cp.cover_scale).clamp(24.0, canvas_w.min(canvas_h) * 1.05)
            } else {
                ((canvas_h * 0.42).min(canvas_w * 0.34) * cp.cover_scale).clamp(20.0, canvas_h.min(canvas_w) * 1.05)
            };
            let cx = canvas_r.min.x + canvas_w * cp.cover_pos[0].clamp(0.06, 0.94);
            let cy = canvas_r.min.y + canvas_h * cp.cover_pos[1].clamp(0.08, 0.86);
            let cr = Rect::from_center_size(pos2(cx, cy), vec2(csz, csz));
            let rnd = match cp.cover_shape {
                CustomCoverShape::Rounded => (csz * 0.08).clamp(4.0, 12.0),
                CustomCoverShape::Square => 2.0,
                CustomCoverShape::Circle | CustomCoverShape::CornerArc => csz * 0.5,
            };
            p.rect_filled(cr, rnd, widgets::mix(palette.accent, Color32::from_rgb(42, 40, 58), 0.45));
            p.rect_stroke(cr, rnd, Stroke::new(if sel == CustomEditorSelection::Cover { 2.0_f32 } else { 1.0_f32 }, if sel == CustomEditorSelection::Cover { Color32::WHITE } else { Color32::from_white_alpha(60) }));
            p.text(cr.center(), Align2::CENTER_CENTER, "Cover", FontId::new((csz * 0.14).clamp(8.5, 14.0), widgets::bold()), Color32::WHITE);
            let cresp = ui.interact(cr, ui.id().with("ed_cov_drag"), Sense::click_and_drag());
            if cresp.clicked() || cresp.dragged() {
                sel = CustomEditorSelection::Cover;
            }
            if cresp.dragged() {
                let d = cresp.drag_delta();
                cp.cover_pos[0] = (cp.cover_pos[0] + d.x / canvas_w).clamp(0.06, 0.94);
                cp.cover_pos[1] = (cp.cover_pos[1] + d.y / canvas_h).clamp(0.08, 0.86);
                *on_save = true;
            }
        }
    }

    let canvas_ratio = if is_mobile { (canvas_w / 390.0).clamp(0.28, 1.0) } else { (canvas_h / 780.0).clamp(0.26, 1.0) };

    if cp.show_title {
        let tsc = cp.title_scale.clamp(0.60, 2.00);
        let tw = (canvas_w * if is_mobile { 0.72 } else { 0.36 }).max(90.0);
        let t_font_sz = (24.0 * canvas_ratio * tsc).clamp(7.0, 26.0);
        let a_font_sz = (15.0 * canvas_ratio * tsc).clamp(5.5, 17.0);
        let th = (t_font_sz + a_font_sz + 14.0).clamp(22.0, 60.0);
        let tx = canvas_r.min.x + canvas_w * cp.title_pos[0].clamp(0.08, 0.92);
        let ty = canvas_r.min.y + canvas_h * cp.title_pos[1].clamp(0.08, 0.88);
        let tr = Rect::from_center_size(pos2(tx, ty), vec2(tw, th)).intersect(canvas_r.shrink(4.0));
        p.rect_filled(tr, 6.0, Color32::from_white_alpha(if sel == CustomEditorSelection::Title { 22 } else { 10 }));
        if sel == CustomEditorSelection::Title {
            p.rect_stroke(tr, 6.0, Stroke::new(1.5_f32, palette.accent));
        }
        let (x_a, al) = if cp.center_title {
            (tr.center().x, Align2::CENTER_CENTER)
        } else {
            (tr.min.x + 8.0, Align2::LEFT_CENTER)
        };
        p.text(pos2(x_a, tr.center().y - a_font_sz * 0.48), al, "Song Title", FontId::new(t_font_sz, widgets::bold()), Color32::WHITE);
        p.text(pos2(x_a, tr.center().y + t_font_sz * 0.48), al, "Artist Name", FontId::new(a_font_sz, widgets::semibold()), Color32::from_white_alpha(175));
        let tresp = ui.interact(tr, ui.id().with("ed_title_drag"), Sense::click_and_drag());
        if tresp.clicked() || tresp.dragged() {
            sel = CustomEditorSelection::Title;
        }
        if tresp.dragged() {
            let d = tresp.drag_delta();
            cp.title_pos[0] = (cp.title_pos[0] + d.x / canvas_w).clamp(0.08, 0.92);
            cp.title_pos[1] = (cp.title_pos[1] + d.y / canvas_h).clamp(0.08, 0.88);
            *on_save = true;
        }
    }

    if cp.show_lyrics {
        let lsc = cp.lyrics_scale.clamp(0.60, 1.80);
        let lw = if is_mobile {
            (canvas_w * cp.lyrics_width.clamp(0.25, 0.96)).max(76.0)
        } else {
            (canvas_w * cp.lyrics_width.clamp(0.20, 0.96)).max(84.0)
        };
        let lh = if is_mobile {
            (canvas_h * 0.34).max(54.0)
        } else {
            (canvas_h * 0.64).max(60.0)
        };
        let lx = canvas_r.min.x + canvas_w * cp.lyrics_pos[0].clamp(0.08, 0.92);
        let ly = canvas_r.min.y + canvas_h * cp.lyrics_pos[1].clamp(0.12, 0.84);
        let lr = Rect::from_center_size(pos2(lx, ly), vec2(lw, lh)).intersect(canvas_r.shrink(6.0));
        p.rect_filled(lr, 8.0, Color32::from_white_alpha(if sel == CustomEditorSelection::Lyrics { 20 } else { 8 }));
        if sel == CustomEditorSelection::Lyrics {
            p.rect_stroke(lr, 8.0, Stroke::new(1.5_f32, palette.accent));
        }
        let ed_time = ui.input(|i| i.time);
        let cycle_age = (ed_time % 2.4) as f32;
        let (act_dy, act_sc) = lyric_anim_y_and_scale(cp.lyric_anim, true, cycle_age, ed_time);
        let neighbor_a = if cp.lyric_anim == uphold_core::models::LyricAnimPreset::Spotlight { 55u8 } else { 105u8 };
        let active_sample = if cp.lyric_anim == uphold_core::models::LyricAnimPreset::Typewriter {
            let full = "Active synced line";
            let chars_n = (((cycle_age / 1.6).clamp(0.15, 1.0)) * full.len() as f32).round() as usize;
            &full[..chars_n.min(full.len())]
        } else {
            "Active synced line"
        };
        let base_p_sz = ((if is_mobile { 22.0 } else { 32.0 }) * canvas_ratio * lsc).clamp(6.5, 24.0);
        let act_p_sz = ((if is_mobile { 26.0 } else { 40.0 }) * canvas_ratio * lsc * act_sc).clamp(8.0, 28.0);
        let sample_lines = [
            ("Previous lyric", neighbor_a, base_p_sz, 0.0_f32),
            (active_sample, 255u8, act_p_sz, act_dy * canvas_ratio),
            ("Blurred next line", neighbor_a, base_p_sz, 0.0_f32),
        ];
        for (i, (txt, a, sz, dy)) in sample_lines.iter().enumerate() {
            let yy = lr.min.y + lr.height() * (0.24 + i as f32 * 0.26) + *dy;
            let (xx, al) = if cp.center_lyrics {
                (lr.center().x, Align2::CENTER_CENTER)
            } else {
                (lr.min.x + 10.0, Align2::LEFT_CENTER)
            };
            if i == 1 && cp.lyric_anim == uphold_core::models::LyricAnimPreset::LightUp {
                let glow_c = Color32::from_rgba_unmultiplied(palette.accent.r(), palette.accent.g(), palette.accent.b(), 65);
                for (dx, dy) in [(-1.8, 0.0), (1.8, 0.0), (0.0, -1.8), (0.0, 1.8)] {
                    p.text(pos2(xx + dx, yy + dy), al, *txt, FontId::new(*sz, widgets::bold()), glow_c);
                }
            }
            p.text(pos2(xx, yy), al, *txt, FontId::new(*sz, widgets::bold()), Color32::from_rgba_unmultiplied(255, 255, 255, *a));
        }
        if cp.lyric_anim != uphold_core::models::LyricAnimPreset::Smooth {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        let lresp = ui.interact(lr, ui.id().with("ed_lyr_drag"), Sense::click_and_drag());
        if lresp.clicked() || lresp.dragged() {
            sel = CustomEditorSelection::Lyrics;
        }
        if lresp.dragged() {
            let d = lresp.drag_delta();
            cp.lyrics_pos[0] = (cp.lyrics_pos[0] + d.x / canvas_w).clamp(0.08, 0.92);
            cp.lyrics_pos[1] = (cp.lyrics_pos[1] + d.y / canvas_h).clamp(0.12, 0.84);
            *on_save = true;
        }
    }

    let bh = match cp.bar_style {
        CustomBarStyle::Docked => (86.0 * canvas_ratio).clamp(24.0, 36.0),
        CustomBarStyle::Minimal => (74.0 * canvas_ratio).clamp(20.0, 30.0),
        CustomBarStyle::FloatingPill => (82.0 * canvas_ratio).clamp(22.0, 34.0),
    };
    let by = if cp.bar_style == CustomBarStyle::Docked && cp.bar_y >= 0.86 {
        canvas_r.max.y - bh * 0.5
    } else {
        (canvas_r.min.y + canvas_h * cp.bar_y.clamp(0.14, 0.94)).clamp(canvas_r.min.y + 24.0, canvas_r.max.y - bh * 0.5 - 4.0)
    };
    let bw = match cp.bar_style {
        CustomBarStyle::Docked => canvas_w,
        _ => canvas_w - (canvas_w * 0.09).clamp(16.0, 36.0),
    };
    let br = Rect::from_center_size(pos2(canvas_r.center().x, by), vec2(bw, bh));
    let bar_rnd = match cp.bar_style {
        CustomBarStyle::FloatingPill => bh * 0.5,
        CustomBarStyle::Docked => if cp.bar_y >= 0.86 { 0.0 } else { 8.0 },
        CustomBarStyle::Minimal => 0.0,
    };
    match cp.bar_style {
        CustomBarStyle::FloatingPill => {
            p.rect_filled(br, bar_rnd, Color32::from_white_alpha(20));
            p.rect_stroke(br, bar_rnd, Stroke::new(if sel == CustomEditorSelection::PlayerBar { 1.8_f32 } else { 1.0_f32 }, if sel == CustomEditorSelection::PlayerBar { palette.accent } else { Color32::from_white_alpha(48) }));
        }
        CustomBarStyle::Docked => {
            p.rect_filled(br, bar_rnd, Color32::from_rgba_unmultiplied(10, 12, 18, 224));
            p.line_segment([pos2(br.min.x, br.min.y), pos2(br.max.x, br.min.y)], Stroke::new(if sel == CustomEditorSelection::PlayerBar { 2.0_f32 } else { 1.0_f32 }, if sel == CustomEditorSelection::PlayerBar { palette.accent } else { Color32::from_white_alpha(48) }));
        }
        CustomBarStyle::Minimal => {
            p.line_segment([pos2(br.min.x, br.min.y), pos2(br.max.x, br.min.y)], Stroke::new(if sel == CustomEditorSelection::PlayerBar { 2.0_f32 } else { 1.0_f32 }, if sel == CustomEditorSelection::PlayerBar { palette.accent } else { Color32::from_white_alpha(38) }));
        }
    }
    if cp.bar_show_title {
        p.text(pos2(br.min.x + 12.0, br.center().y), Align2::LEFT_CENTER, "Title · Artist", FontId::new(8.0, widgets::semibold()), Color32::from_white_alpha(190));
    } else {
        p.text(pos2(br.min.x + 12.0, br.center().y), Align2::LEFT_CENTER, "1:24", FontId::new(8.0, widgets::semibold()), Color32::from_white_alpha(150));
    }
    p.text(br.center(), Align2::CENTER_CENTER, "<<  PLAY  >>", FontId::new(9.5, widgets::semibold()), Color32::WHITE);
    p.text(pos2(br.max.x - 12.0, br.center().y), Align2::RIGHT_CENTER, "3:45", FontId::new(8.0, widgets::semibold()), Color32::from_white_alpha(150));
    let bresp = ui.interact(br, ui.id().with("ed_bar_drag"), Sense::click_and_drag());
    if bresp.clicked() || bresp.dragged() {
        sel = CustomEditorSelection::PlayerBar;
    }
    if bresp.dragged() {
        let d = bresp.drag_delta();
        cp.bar_y = (cp.bar_y + d.y / canvas_h).clamp(0.14, 0.92);
        *on_save = true;
    }

    ui.add_space(12.0);
    // Clean element selector bar
    let seg_items = [
        (CustomEditorSelection::Cover, crate::i18n::t("Cover")),
        (CustomEditorSelection::Title, crate::i18n::t("Title")),
        (CustomEditorSelection::Lyrics, crate::i18n::t("Lyrics")),
        (CustomEditorSelection::PlayerBar, crate::i18n::t("Player Bar")),
        (CustomEditorSelection::Canvas, crate::i18n::t("Backdrop")),
    ];
    let cur_seg = seg_items.iter().position(|(k, _)| *k == sel).unwrap_or(0);
    let seg_labels: Vec<&str> = seg_items.iter().map(|(_, l)| *l).collect();
    if let Some(new_idx) = widgets::animated_segmented_bar(ui, "custom_player_sel_seg", width.clamp(240.0, 500.0), &seg_labels, cur_seg, palette) {
        sel = seg_items[new_idx].0;
    }
    ui.add_space(12.0);

    match sel {
        CustomEditorSelection::Cover => {
            if ui.checkbox(&mut cp.show_cover, crate::i18n::t("Show Album Cover")).changed() {
                *on_save = true;
            }
            ui.add_space(8.0);
            let shape_opts: Vec<(CustomCoverShape, &str)> = CustomCoverShape::ALL.iter().map(|&v| (v, v.label())).collect();
            let eq_opts: Vec<(CustomEqStyle, &str)> = CustomEqStyle::ALL.iter().map(|&v| (v, v.label())).collect();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(crate::i18n::t("Cover Shape")).size(11.5).color(palette.text_dim));
                    ui.add_space(4.0);
                    if widgets::animated_dropdown(ui, "cp_shape_dd", &mut cp.cover_shape, &shape_opts, 152.0, palette) {
                        *on_save = true;
                    }
                });
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(crate::i18n::t("Equalizer")).size(11.5).color(palette.text_dim));
                    ui.add_space(4.0);
                    if widgets::animated_dropdown(ui, "cp_eq_dd", &mut cp.equalizer, &eq_opts, 158.0, palette) {
                        cp.show_eq = cp.equalizer != CustomEqStyle::None;
                        *on_save = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Cover Size")).size(12.0).color(palette.text_secondary));
                if ui.add(egui::Slider::new(&mut cp.cover_scale, 0.35..=2.20)).changed() {
                    *on_save = true;
                }
            });
        }
        CustomEditorSelection::Title => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
                if ui.checkbox(&mut cp.show_title, crate::i18n::t("Show Stage Title & Artist")).changed() {
                    *on_save = true;
                }
                if ui.checkbox(&mut cp.center_title, crate::i18n::t("Center Align Title")).changed() {
                    *on_save = true;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Title Size")).size(12.0).color(palette.text_secondary));
                if ui.add(egui::Slider::new(&mut cp.title_scale, 0.60..=2.00)).changed() {
                    *on_save = true;
                }
            });
        }
        CustomEditorSelection::Lyrics => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
                if ui.checkbox(&mut cp.show_lyrics, crate::i18n::t("Show Synced Lyrics")).changed() {
                    *on_save = true;
                }
                if ui.checkbox(&mut cp.center_lyrics, crate::i18n::t("Center Align Lyrics")).changed() {
                    *on_save = true;
                }
            });
            ui.add_space(8.0);
            let anim_opts: Vec<(uphold_core::models::LyricAnimPreset, &str)> = uphold_core::models::LyricAnimPreset::ALL
                .iter()
                .map(|&v| (v, v.label()))
                .collect();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Animation")).size(12.0).color(palette.text_secondary));
                ui.add_space(8.0);
                if widgets::animated_dropdown(ui, "cp_lyr_anim_dd", &mut cp.lyric_anim, &anim_opts, 152.0, palette) {
                    *on_save = true;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Distance Blur")).size(12.0).color(palette.text_secondary));
                if ui.add(egui::Slider::new(&mut cp.lyric_blur_strength, 0.0..=1.0)).changed() {
                    *on_save = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Lyrics Width")).size(12.0).color(palette.text_secondary));
                if ui.add(egui::Slider::new(&mut cp.lyrics_width, 0.20..=0.98)).changed() {
                    *on_save = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Lyrics Size")).size(12.0).color(palette.text_secondary));
                if ui.add(egui::Slider::new(&mut cp.lyrics_scale, 0.60..=1.80)).changed() {
                    *on_save = true;
                }
            });
        }
        CustomEditorSelection::PlayerBar => {
            let bar_opts: Vec<(CustomBarStyle, &str)> = CustomBarStyle::ALL.iter().map(|&v| (v, v.label())).collect();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(crate::i18n::t("Bar Style")).size(12.0).color(palette.text_secondary));
                    ui.add_space(8.0);
                    if widgets::animated_dropdown(ui, "cp_bar_dd", &mut cp.bar_style, &bar_opts, 160.0, palette) {
                        *on_save = true;
                    }
                });
                if ui.checkbox(&mut cp.bar_show_title, crate::i18n::t("Show Title & Artist on Bar")).changed() {
                    *on_save = true;
                }
            });
        }
        CustomEditorSelection::Canvas => {
            let bg_opts: Vec<(CustomPlayerBg, &str)> = CustomPlayerBg::ALL.iter().map(|&v| (v, v.label())).collect();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::i18n::t("Backdrop")).size(12.0).color(palette.text_secondary));
                ui.add_space(8.0);
                if widgets::animated_dropdown(ui, "cp_bg_dd", &mut cp.background, &bg_opts, 168.0, palette) {
                    *on_save = true;
                }
            });
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(sel_id, sel));

    ui.add_space(12.0);
    let name_id = ui.id().with("cp_save_name");
    let import_id = ui.id().with("cp_import_json");
    let show_imp_id = ui.id().with("cp_show_import");
    let status_id = ui.id().with("cp_io_status");
    let mut save_name: String = ui.ctx().data_mut(|d| d.get_temp(name_id).unwrap_or_default());
    let mut import_buf: String = ui.ctx().data_mut(|d| d.get_temp(import_id).unwrap_or_default());
    let mut show_import: bool = ui.ctx().data_mut(|d| d.get_temp(show_imp_id).unwrap_or(false));
    let mut io_status: String = ui.ctx().data_mut(|d| d.get_temp(status_id).unwrap_or_default());

    let card_fill = if palette.is_liquid {
        Color32::TRANSPARENT
    } else {
        widgets::mix(palette.bg_base, palette.bg_surface, 0.45)
    };
    let input_fill = if palette.is_liquid {
        Color32::from_rgba_unmultiplied(10, 15, 30, 88)
    } else {
        palette.bg_base
    };
    let border_col = palette.border;
    let inner_w = (width - 28.0).max(160.0);

    let deck_rect_id = ui.id().with("cp_deck_rect");
    let prev_deck_h: f32 = ui.ctx().data_mut(|d| d.get_temp::<f32>(deck_rect_id).unwrap_or(114.0));
    let frame_resp = egui::Frame::none()
        .fill(card_fill)
        .stroke(if palette.is_liquid { Stroke::NONE } else { Stroke::new(1.0_f32, border_col) })
        .rounding(egui::Rounding::same(if palette.is_liquid { 18.0 } else { 12.0 }))
        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
        .show(ui, |ui| {
            if palette.is_liquid {
                let origin = ui.cursor().min - vec2(16.0, 14.0);
                let est = Rect::from_min_size(origin, vec2(width, prev_deck_h));
                crate::liquid_glass::paint_liquid_group(
                    ui.painter(),
                    est,
                    &[crate::liquid_glass::GlassPrim::rounded(est, 18.0)],
                    0.0,
                    false,
                    0.0,
                );
            }
            ui.set_width(inner_w);

            let (save_clicked, enter_save) = deck_input_and_save_row(
                ui,
                inner_w,
                &mut save_name,
                "Preset name...",
                "Save",
                input_fill,
                border_col,
                palette,
                "cp_save_btn",
            );
            if save_clicked || enter_save {
                let nm = if save_name.trim().is_empty() {
                    format!("Custom {}", saved_players.len() + 1)
                } else {
                    save_name.trim().to_string()
                };
                if let Some(ex) = saved_players.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&nm)) {
                    ex.style = cp.clone();
                } else {
                    saved_players.push(uphold_core::models::SavedCustomPlayer { name: nm.clone(), style: cp.clone() });
                }
                save_name.clear();
                *on_save = true;
                io_status = format!("Saved \"{}\"", nm);
            }

            ui.add_space(10.0);
            let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
            ui.painter().line_segment([div_r.left_center(), div_r.right_center()], Stroke::new(1.0_f32, border_col));
            ui.add_space(10.0);

            let mut do_export = false;
            let mut do_import = false;
            let mut del_idx: Option<usize> = None;

            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width((inner_w - 138.0).max(80.0));
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    if saved_players.is_empty() {
                        ui.label(
                            egui::RichText::new("No saved players yet")
                                .size(11.5)
                                .color(palette.text_dim),
                        );
                    } else {
                        for (idx, preset) in saved_players.iter().enumerate() {
                            let lbl = preset.name.as_str();
                            let active = preset.style == *cp;
                            let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), FontId::new(11.5, widgets::semibold()), palette.text_primary).size().x);
                            let (r, resp) = ui.allocate_exact_size(vec2(tw + 36.0, 28.0), Sense::click());
                            let fill = if active {
                                widgets::mix(palette.bg_surface, palette.accent, 0.22)
                            } else if resp.hovered() {
                                palette.bg_card
                            } else {
                                palette.bg_surface
                            };
                            let stroke = if active { palette.accent } else { border_col };
                            ui.painter().rect_filled(r, 14.0, fill);
                            ui.painter().rect_stroke(r, 14.0, Stroke::new(1.0_f32, stroke));
                            ui.painter().text(pos2(r.min.x + 12.0, r.center().y), Align2::LEFT_CENTER, lbl, FontId::new(11.5, widgets::semibold()), if active { Color32::WHITE } else { palette.text_primary });
                            let x_r = Rect::from_center_size(pos2(r.max.x - 12.0, r.center().y), vec2(16.0, 16.0));
                            let x_resp = ui.interact(x_r, ui.id().with(("cp_del", idx)), Sense::click());
                            ui.painter().text(x_r.center(), Align2::CENTER_CENTER, "x", FontId::new(10.0, widgets::bold()), if x_resp.hovered() { Color32::from_rgb(245, 92, 92) } else { palette.text_dim });
                            if x_resp.clicked() {
                                del_idx = Some(idx);
                            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *cp = preset.style.clone();
                                *on_save = true;
                                io_status = format!("Loaded \"{}\"", preset.name);
                            }
                        }
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                    if deck_ghost_link(ui, "Import", false, palette, "cp_imp_lnk") {
                        do_import = true;
                    }
                    if deck_ghost_link(ui, "Export", true, palette, "cp_exp_lnk") {
                        do_export = true;
                    }
                });
            });

            if let Some(di) = del_idx {
                saved_players.remove(di);
                *on_save = true;
            }
            if do_export {
                let payload = uphold_core::models::SavedCustomPlayer {
                    name: if save_name.trim().is_empty() { "Custom Player".to_string() } else { save_name.trim().to_string() },
                    style: cp.clone(),
                };
                if let Ok(json) = serde_json::to_string_pretty(&payload) {
                    ui.ctx().copy_text(json.clone());
                    #[cfg(not(target_os = "android"))]
                    {
                        if let Some(path) = rfd::FileDialog::new().set_file_name("uphold-player.json").add_filter("JSON", &["json"]).save_file() {
                            let _ = std::fs::write(&path, &json);
                        }
                    }
                    io_status = "Exported JSON (copied to clipboard)".to_string();
                }
            }
            if do_import {
                #[cfg(not(target_os = "android"))]
                {
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                        if let Ok(txt) = std::fs::read_to_string(&path) {
                            if let Ok(imp) = serde_json::from_str::<uphold_core::models::SavedCustomPlayer>(&txt) {
                                *cp = imp.style.clone();
                                saved_players.push(imp.clone());
                                *on_save = true;
                                io_status = format!("Imported \"{}\"", imp.name);
                            } else if let Ok(st) = serde_json::from_str::<CustomPlayerStyle>(&txt) {
                                *cp = st.clone();
                                saved_players.push(uphold_core::models::SavedCustomPlayer { name: format!("Imported {}", saved_players.len() + 1), style: st });
                                *on_save = true;
                                io_status = "Imported custom player".to_string();
                            } else {
                                io_status = "Invalid player JSON file".to_string();
                            }
                        }
                    } else {
                        show_import = !show_import;
                    }
                }
                #[cfg(target_os = "android")]
                {
                    show_import = !show_import;
                }
            }

            if show_import {
                ui.add_space(10.0);
                let (apply_clicked, apply_enter) = deck_input_and_save_row(
                    ui,
                    inner_w,
                    &mut import_buf,
                    "Paste player JSON...",
                    "Apply",
                    input_fill,
                    border_col,
                    palette,
                    "cp_apply_btn",
                );
                if apply_clicked || apply_enter {
                    if let Ok(imp) = serde_json::from_str::<uphold_core::models::SavedCustomPlayer>(import_buf.trim()) {
                        *cp = imp.style.clone();
                        saved_players.push(imp.clone());
                        *on_save = true;
                        import_buf.clear();
                        show_import = false;
                        io_status = format!("Imported \"{}\"", imp.name);
                    } else if let Ok(st) = serde_json::from_str::<CustomPlayerStyle>(import_buf.trim()) {
                        *cp = st.clone();
                        saved_players.push(uphold_core::models::SavedCustomPlayer { name: format!("Imported {}", saved_players.len() + 1), style: st });
                        *on_save = true;
                        import_buf.clear();
                        show_import = false;
                        io_status = "Imported custom player".to_string();
                    } else {
                        io_status = "Invalid JSON".to_string();
                    }
                }
            }
            if !io_status.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&io_status).size(11.0).color(palette.accent));
            }
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(deck_rect_id, frame_resp.response.rect.height());
        d.insert_temp(name_id, save_name);
        d.insert_temp(import_id, import_buf);
        d.insert_temp(show_imp_id, show_import);
        d.insert_temp(status_id, io_status);
    });
}

#[allow(clippy::too_many_arguments)]
fn deck_input_and_save_row(
    ui: &mut Ui,
    total_w: f32,
    text: &mut String,
    hint: &str,
    btn_label: &str,
    input_fill: Color32,
    border_col: Color32,
    palette: &ThemePalette,
    id_salt: &str,
) -> (bool, bool) {
    let row_h = 34.0;
    let btn_w = 72.0;
    let gap = 10.0;
    let (row_r, _) = ui.allocate_exact_size(vec2(total_w, row_h), Sense::hover());
    let btn_r = Rect::from_min_max(pos2(row_r.max.x - btn_w, row_r.min.y), row_r.max);
    let inp_r = Rect::from_min_max(row_r.min, pos2((btn_r.min.x - gap).max(row_r.min.x + 40.0), row_r.max.y));

    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            inp_r,
            &[crate::liquid_glass::GlassPrim::rounded(inp_r, 12.0)],
            0.0,
            false,
            0.0,
        );
    } else {
        ui.painter().rect_filled(inp_r, 8.0, input_fill);
        ui.painter().rect_stroke(inp_r, 8.0, Stroke::new(1.0_f32, border_col));
    }

    let font = FontId::proportional(12.5);
    let text_h = ui.fonts(|f| f.row_height(&font));
    let edit_r = Rect::from_min_max(
        pos2(inp_r.min.x + 12.0, inp_r.center().y - text_h * 0.5),
        pos2(inp_r.max.x - 10.0, inp_r.center().y + text_h * 0.5),
    );
    let edit_resp = ui.put(
        edit_r,
        egui::TextEdit::singleline(text)
            .hint_text(egui::RichText::new(hint).color(palette.text_dim))
            .text_color(palette.text_primary)
            .font(font)
            .frame(false),
    );
    let enter_pressed = (edit_resp.lost_focus() || edit_resp.has_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Enter));

    let btn_resp = ui.interact(btn_r, ui.id().with(id_salt), Sense::click());
    let draw_btn = if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, btn_resp.id.with("sq"), btn_resp.is_pointer_button_down_on(), btn_resp.hovered());
        let dr = crate::liquid_glass::squash_rect(btn_r, sq);
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            dr,
            &[crate::liquid_glass::GlassPrim::rounded(dr, 12.0)],
            0.0,
            btn_resp.hovered(),
            sq.max(0.0),
        );
        ui.painter().rect_filled(dr, 12.0, widgets::with_alpha(palette.accent, if btn_resp.hovered() { 92 } else { 64 }));
        dr
    } else {
        let fb = widgets::button_feedback(ui, &btn_resp, btn_r.center(), 24.0, Color32::WHITE);
        let dr = Rect::from_center_size(btn_r.center(), btn_r.size() * fb);
        let bg = if btn_resp.is_pointer_button_down_on() {
            widgets::mix(palette.accent, Color32::BLACK, 0.18)
        } else if btn_resp.hovered() {
            widgets::mix(palette.accent, Color32::WHITE, 0.12)
        } else {
            palette.accent
        };
        ui.painter().rect_filled(dr, 8.0, bg);
        dr
    };
    ui.painter().text(
        draw_btn.center(),
        Align2::CENTER_CENTER,
        btn_label,
        FontId::new(12.0, widgets::semibold()),
        Color32::WHITE,
    );
    (btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), enter_pressed)
}

fn deck_ghost_link(ui: &mut Ui, label: &str, is_up: bool, palette: &ThemePalette, _id_salt: &str) -> bool {
    let font = FontId::new(11.5, widgets::semibold());
    let tw = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), palette.text_secondary).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 26.0), Sense::click());
    let col = if resp.hovered() { palette.text_primary } else { palette.text_secondary };
    let ax = rect.min.x + 6.0;
    let ay = rect.center().y;
    let st = Stroke::new(1.3_f32, col);
    ui.painter().line_segment([pos2(ax, ay - 4.0), pos2(ax, ay + 4.0)], st);
    if is_up {
        ui.painter().line_segment([pos2(ax - 3.0, ay - 1.0), pos2(ax, ay - 4.0)], st);
        ui.painter().line_segment([pos2(ax + 3.0, ay - 1.0), pos2(ax, ay - 4.0)], st);
    } else {
        ui.painter().line_segment([pos2(ax - 3.0, ay + 1.0), pos2(ax, ay + 4.0)], st);
        ui.painter().line_segment([pos2(ax + 3.0, ay + 1.0), pos2(ax, ay + 4.0)], st);
    }
    ui.painter().text(pos2(rect.min.x + 15.0, ay), Align2::LEFT_CENTER, label, font, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[allow(clippy::too_many_arguments)]
pub fn render_custom_theme_presets(
    ui: &mut Ui,
    custom_primary: &mut String,
    custom_secondary: &mut String,
    custom_background: &mut String,
    custom_text: &mut String,
    saved_themes: &mut Vec<uphold_core::models::SavedCustomTheme>,
    palette: &ThemePalette,
    width: f32,
    on_save: &mut bool,
) {
    ui.add_space(10.0);
    let name_id = ui.id().with("ct_save_name");
    let import_id = ui.id().with("ct_import_json");
    let show_imp_id = ui.id().with("ct_show_import");
    let status_id = ui.id().with("ct_io_status");
    let mut save_name: String = ui.ctx().data_mut(|d| d.get_temp(name_id).unwrap_or_default());
    let mut import_buf: String = ui.ctx().data_mut(|d| d.get_temp(import_id).unwrap_or_default());
    let mut show_import: bool = ui.ctx().data_mut(|d| d.get_temp(show_imp_id).unwrap_or(false));
    let mut io_status: String = ui.ctx().data_mut(|d| d.get_temp(status_id).unwrap_or_default());

    let card_fill = if palette.is_liquid {
        Color32::TRANSPARENT
    } else {
        widgets::mix(palette.bg_base, palette.bg_surface, 0.45)
    };
    let input_fill = if palette.is_liquid {
        Color32::from_rgba_unmultiplied(10, 15, 30, 88)
    } else {
        palette.bg_base
    };
    let border_col = palette.border;
    let inner_w = (width - 28.0).max(160.0);

    let deck_rect_id = ui.id().with("ct_deck_rect");
    let prev_deck_h: f32 = ui.ctx().data_mut(|d| d.get_temp::<f32>(deck_rect_id).unwrap_or(114.0));
    let frame_resp = egui::Frame::none()
        .fill(card_fill)
        .stroke(if palette.is_liquid { Stroke::NONE } else { Stroke::new(1.0_f32, border_col) })
        .rounding(egui::Rounding::same(if palette.is_liquid { 18.0 } else { 12.0 }))
        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
        .show(ui, |ui| {
            if palette.is_liquid {
                let origin = ui.cursor().min - vec2(16.0, 14.0);
                let est = Rect::from_min_size(origin, vec2(width, prev_deck_h));
                crate::liquid_glass::paint_liquid_group(
                    ui.painter(),
                    est,
                    &[crate::liquid_glass::GlassPrim::rounded(est, 18.0)],
                    0.0,
                    false,
                    0.0,
                );
            }
            ui.set_width(inner_w);

            let (save_clicked, enter_save) = deck_input_and_save_row(
                ui,
                inner_w,
                &mut save_name,
                "Theme name...",
                "Save",
                input_fill,
                border_col,
                palette,
                "ct_save_btn",
            );
            if save_clicked || enter_save {
                let nm = if save_name.trim().is_empty() {
                    format!("Theme {}", saved_themes.len() + 1)
                } else {
                    save_name.trim().to_string()
                };
                let entry = uphold_core::models::SavedCustomTheme {
                    name: nm.clone(),
                    primary: custom_primary.clone(),
                    secondary: custom_secondary.clone(),
                    background: custom_background.clone(),
                    text: custom_text.clone(),
                    surface: String::new(),
                    accent_2: String::new(),
                    rounding: 12.0,
                    glass_opacity: 0.78,
                    bg_style: uphold_core::models::CustomBgStyle::Solid,
                };
                if let Some(ex) = saved_themes.iter_mut().find(|t| t.name.eq_ignore_ascii_case(&nm)) {
                    *ex = entry;
                } else {
                    saved_themes.push(entry);
                }
                save_name.clear();
                *on_save = true;
                io_status = format!("Saved \"{}\"", nm);
            }

            ui.add_space(10.0);
            let (div_r, _) = ui.allocate_exact_size(vec2(inner_w, 1.0), Sense::hover());
            ui.painter().line_segment([div_r.left_center(), div_r.right_center()], Stroke::new(1.0_f32, border_col));
            ui.add_space(10.0);

            let mut do_export = false;
            let mut do_import = false;
            let mut del_idx: Option<usize> = None;

            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width((inner_w - 138.0).max(80.0));
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    if saved_themes.is_empty() {
                        ui.label(
                            egui::RichText::new("No saved themes yet")
                                .size(11.5)
                                .color(palette.text_dim),
                        );
                    } else {
                        for (idx, th) in saved_themes.iter().enumerate() {
                            let active = th.primary == *custom_primary && th.background == *custom_background;
                            let tw = ui.fonts(|f| f.layout_no_wrap(th.name.clone(), FontId::new(11.5, widgets::semibold()), palette.text_primary).size().x);
                            let (r, resp) = ui.allocate_exact_size(vec2(tw + 48.0, 28.0), Sense::click());
                            let fill = if active {
                                widgets::mix(palette.bg_surface, palette.accent, 0.22)
                            } else if resp.hovered() {
                                palette.bg_card
                            } else {
                                palette.bg_surface
                            };
                            let stroke = if active { palette.accent } else { border_col };
                            ui.painter().rect_filled(r, 14.0, fill);
                            ui.painter().rect_stroke(r, 14.0, Stroke::new(1.0_f32, stroke));
                            let dot_c = crate::theme::parse_hex_color(&th.primary, palette.accent);
                            ui.painter().circle_filled(pos2(r.min.x + 13.0, r.center().y), 4.5, dot_c);
                            ui.painter().text(pos2(r.min.x + 23.0, r.center().y), Align2::LEFT_CENTER, &th.name, FontId::new(11.5, widgets::semibold()), if active { Color32::WHITE } else { palette.text_primary });
                            let x_r = Rect::from_center_size(pos2(r.max.x - 12.0, r.center().y), vec2(16.0, 16.0));
                            let x_resp = ui.interact(x_r, ui.id().with(("ct_del", idx)), Sense::click());
                            ui.painter().text(x_r.center(), Align2::CENTER_CENTER, "x", FontId::new(10.0, widgets::bold()), if x_resp.hovered() { Color32::from_rgb(245, 92, 92) } else { palette.text_dim });
                            if x_resp.clicked() {
                                del_idx = Some(idx);
                            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *custom_primary = th.primary.clone();
                                *custom_secondary = th.secondary.clone();
                                *custom_background = th.background.clone();
                                *custom_text = th.text.clone();
                                *on_save = true;
                                io_status = format!("Applied \"{}\"", th.name);
                            }
                        }
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                    if deck_ghost_link(ui, "Import", false, palette, "ct_imp_lnk") {
                        do_import = true;
                    }
                    if deck_ghost_link(ui, "Export", true, palette, "ct_exp_lnk") {
                        do_export = true;
                    }
                });
            });

            if let Some(di) = del_idx {
                saved_themes.remove(di);
                *on_save = true;
            }
            if do_export {
                let entry = uphold_core::models::SavedCustomTheme {
                    name: if save_name.trim().is_empty() { "Custom Theme".to_string() } else { save_name.trim().to_string() },
                    primary: custom_primary.clone(),
                    secondary: custom_secondary.clone(),
                    background: custom_background.clone(),
                    text: custom_text.clone(),
                    surface: String::new(),
                    accent_2: String::new(),
                    rounding: 12.0,
                    glass_opacity: 0.78,
                    bg_style: uphold_core::models::CustomBgStyle::Solid,
                };
                if let Ok(json) = serde_json::to_string_pretty(&entry) {
                    ui.ctx().copy_text(json.clone());
                    #[cfg(not(target_os = "android"))]
                    {
                        if let Some(path) = rfd::FileDialog::new().set_file_name("uphold-theme.json").add_filter("JSON", &["json"]).save_file() {
                            let _ = std::fs::write(&path, &json);
                        }
                    }
                    io_status = "Exported theme JSON (copied to clipboard)".to_string();
                }
            }
            if do_import {
                #[cfg(not(target_os = "android"))]
                {
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                        if let Ok(txt) = std::fs::read_to_string(&path) {
                            if let Ok(imp) = serde_json::from_str::<uphold_core::models::SavedCustomTheme>(&txt) {
                                *custom_primary = imp.primary.clone();
                                *custom_secondary = imp.secondary.clone();
                                *custom_background = imp.background.clone();
                                *custom_text = imp.text.clone();
                                saved_themes.push(imp.clone());
                                *on_save = true;
                                io_status = format!("Imported \"{}\"", imp.name);
                            } else {
                                io_status = "Invalid theme JSON file".to_string();
                            }
                        }
                    } else {
                        show_import = !show_import;
                    }
                }
                #[cfg(target_os = "android")]
                {
                    show_import = !show_import;
                }
            }

            if show_import {
                ui.add_space(10.0);
                let (apply_clicked, apply_enter) = deck_input_and_save_row(
                    ui,
                    inner_w,
                    &mut import_buf,
                    "Paste theme JSON...",
                    "Apply",
                    input_fill,
                    border_col,
                    palette,
                    "ct_apply_btn",
                );
                if apply_clicked || apply_enter {
                    if let Ok(imp) = serde_json::from_str::<uphold_core::models::SavedCustomTheme>(import_buf.trim()) {
                        *custom_primary = imp.primary.clone();
                        *custom_secondary = imp.secondary.clone();
                        *custom_background = imp.background.clone();
                        *custom_text = imp.text.clone();
                        saved_themes.push(imp.clone());
                        *on_save = true;
                        import_buf.clear();
                        show_import = false;
                        io_status = format!("Imported \"{}\"", imp.name);
                    } else {
                        io_status = "Invalid theme JSON".to_string();
                    }
                }
            }
            if !io_status.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&io_status).size(11.0).color(palette.accent));
            }
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(deck_rect_id, frame_resp.response.rect.height());
        d.insert_temp(name_id, save_name);
        d.insert_temp(import_id, import_buf);
        d.insert_temp(show_imp_id, show_import);
        d.insert_temp(status_id, io_status);
    });
}
