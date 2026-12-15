use eframe::egui::{self, vec2, Color32, Pos2, Rect, Ui};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use uphold_core::config::LiquidGlassQuality;

pub const MAX_PRIMS: usize = 8;

static BASE_QUALITY: AtomicU8 = AtomicU8::new(1);
static ADAPTIVE_DROP: AtomicU8 = AtomicU8::new(0);
static LAST_GPU_MS_X10: AtomicU32 = AtomicU32::new(0);
static POINTER_X_BITS: AtomicU32 = AtomicU32::new(0);
static POINTER_Y_BITS: AtomicU32 = AtomicU32::new(0);
static POINTER_VALID: AtomicU8 = AtomicU8::new(0);
static ART_TINT_RGB: AtomicU32 = AtomicU32::new(0);
static ART_TINT_VALID: AtomicU8 = AtomicU8::new(0);
static LIQUID_THEME_ACTIVE: AtomicU8 = AtomicU8::new(0);
static OVER_BUDGET_FRAMES: AtomicU32 = AtomicU32::new(0);
static UNDER_BUDGET_FRAMES: AtomicU32 = AtomicU32::new(0);

pub fn set_liquid_theme_active(active: bool) {
    LIQUID_THEME_ACTIVE.store(if active { 1 } else { 0 }, Ordering::Relaxed);
}

pub fn is_liquid_theme_active() -> bool {
    LIQUID_THEME_ACTIVE.load(Ordering::Relaxed) != 0
}

pub fn begin_frame_glass(
    quality: LiquidGlassQuality,
    pointer_pos: Option<Pos2>,
    artwork_rgb: Option<Color32>,
) {
    BASE_QUALITY.store(quality.as_u8(), Ordering::Relaxed);
    if let Some(p) = pointer_pos {
        POINTER_X_BITS.store(p.x.to_bits(), Ordering::Relaxed);
        POINTER_Y_BITS.store(p.y.to_bits(), Ordering::Relaxed);
        POINTER_VALID.store(1, Ordering::Relaxed);
    } else {
        POINTER_VALID.store(0, Ordering::Relaxed);
    }
    if let Some(c) = artwork_rgb {
        let packed = ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32);
        ART_TINT_RGB.store(packed, Ordering::Relaxed);
        ART_TINT_VALID.store(1, Ordering::Relaxed);
    } else {
        ART_TINT_VALID.store(0, Ordering::Relaxed);
    }
}

pub fn report_gpu_frame_ms(ms: f32) {
    let x10 = (ms.clamp(0.0, 999.9) * 10.0).round() as u32;
    let prev = LAST_GPU_MS_X10.load(Ordering::Relaxed);
    let ema = if prev == 0 { x10 } else { (prev * 7 + x10) / 8 };
    LAST_GPU_MS_X10.store(ema, Ordering::Relaxed);

    let ema_ms = ema as f32 * 0.1;
    let cur_drop = ADAPTIVE_DROP.load(Ordering::Relaxed);
    if ema_ms > 15.5 {
        let over = OVER_BUDGET_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
        UNDER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
        if over >= 45 && cur_drop < 2 {
            ADAPTIVE_DROP.store(cur_drop + 1, Ordering::Relaxed);
            OVER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
        }
    } else if ema_ms < 9.5 && cur_drop > 0 {
        let under = UNDER_BUDGET_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
        OVER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
        if under >= 120 {
            ADAPTIVE_DROP.store(cur_drop.saturating_sub(1), Ordering::Relaxed);
            UNDER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
        }
    } else {
        OVER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
        UNDER_BUDGET_FRAMES.store(0, Ordering::Relaxed);
    }
}

pub fn measured_gpu_frame_ms() -> f32 {
    LAST_GPU_MS_X10.load(Ordering::Relaxed) as f32 * 0.1
}

pub fn effective_quality() -> LiquidGlassQuality {
    let base = BASE_QUALITY.load(Ordering::Relaxed);
    let drop = ADAPTIVE_DROP.load(Ordering::Relaxed);
    LiquidGlassQuality::from_u8(base.saturating_sub(drop))
}

pub fn configured_quality() -> LiquidGlassQuality {
    LiquidGlassQuality::from_u8(BASE_QUALITY.load(Ordering::Relaxed))
}

pub fn current_pointer_pos() -> Option<Pos2> {
    if POINTER_VALID.load(Ordering::Relaxed) != 0 {
        Some(Pos2::new(
            f32::from_bits(POINTER_X_BITS.load(Ordering::Relaxed)),
            f32::from_bits(POINTER_Y_BITS.load(Ordering::Relaxed)),
        ))
    } else {
        None
    }
}

pub fn current_artwork_tint() -> Option<Color32> {
    if ART_TINT_VALID.load(Ordering::Relaxed) != 0 {
        let p = ART_TINT_RGB.load(Ordering::Relaxed);
        Some(Color32::from_rgb(
            ((p >> 16) & 0xFF) as u8,
            ((p >> 8) & 0xFF) as u8,
            (p & 0xFF) as u8,
        ))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassOpKind {
    Material,
    BackdropBlur,
    AmbientBackdrop,
}

#[derive(Clone, Copy, Debug)]
pub struct GlassPrim {
    pub rect: Rect,
    pub radius: f32,
    pub is_circle: bool,
}

impl GlassPrim {
    pub fn rounded(rect: Rect, radius: f32) -> Self {
        Self {
            rect,
            radius,
            is_circle: false,
        }
    }

    pub fn pill(rect: Rect) -> Self {
        Self {
            rect,
            radius: rect.height().min(rect.width()) * 0.5,
            is_circle: false,
        }
    }

    pub fn circle(center: Pos2, radius: f32) -> Self {
        Self {
            rect: Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
            radius,
            is_circle: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LiquidGlassMaterial {
    pub thickness: f32,
    pub curvature: f32,
    pub ior: f32,
    pub refraction_strength: f32,
    pub roughness: f32,
    pub transparency: f32,
    pub tint: [f32; 4],
    pub chromatic_dispersion: f32,
    pub fresnel_intensity: f32,
    pub specular_intensity: f32,
    pub light_dir: [f32; 2],
    pub elasticity: f32,
    pub magnification: f32,
    pub adaptive_tint: bool,
}

impl Default for LiquidGlassMaterial {
    fn default() -> Self {
        Self::panel()
    }
}

impl LiquidGlassMaterial {
    pub fn panel() -> Self {
        Self {
            thickness: 16.0,
            curvature: 1.05,
            ior: 1.48,
            refraction_strength: 1.0,
            roughness: 0.68,
            transparency: 0.92,
            tint: [0.0, 0.0, 0.0, 0.0],
            chromatic_dispersion: 0.22,
            fresnel_intensity: 0.88,
            specular_intensity: 0.82,
            light_dir: [-0.74, -0.67],
            elasticity: 1.0,
            magnification: 0.0,
            adaptive_tint: false,
        }
    }

    pub fn dock() -> Self {
        Self {
            thickness: 17.5,
            curvature: 1.12,
            ior: 1.48,
            refraction_strength: 1.15,
            roughness: 0.82,
            transparency: 0.93,
            tint: [0.0, 0.0, 0.0, 0.0],
            chromatic_dispersion: 0.28,
            fresnel_intensity: 0.95,
            specular_intensity: 0.88,
            light_dir: [-0.74, -0.67],
            elasticity: 1.1,
            magnification: 0.0,
            adaptive_tint: false,
        }
    }

    pub fn control() -> Self {
        Self {
            thickness: 13.0,
            curvature: 1.08,
            ior: 1.48,
            refraction_strength: 1.0,
            roughness: 0.56,
            transparency: 0.93,
            tint: [0.0, 0.0, 0.0, 0.0],
            chromatic_dispersion: 0.26,
            fresnel_intensity: 0.92,
            specular_intensity: 0.90,
            light_dir: [-0.74, -0.67],
            elasticity: 1.15,
            magnification: 0.0,
            adaptive_tint: false,
        }
    }

    pub fn lens() -> Self {
        Self {
            thickness: 14.0,
            curvature: 1.18,
            ior: 1.48,
            refraction_strength: 1.10,
            roughness: 0.02,
            transparency: 0.98,
            tint: [0.0, 0.0, 0.0, 0.0],
            chromatic_dispersion: 0.36,
            fresnel_intensity: 1.10,
            specular_intensity: 1.15,
            light_dir: [-0.70, -0.71],
            elasticity: 1.25,
            magnification: 0.10,
            adaptive_tint: false,
        }
    }

    pub fn slider_thumb() -> Self {
        Self {
            thickness: 11.0,
            curvature: 1.22,
            ior: 1.49,
            refraction_strength: 1.15,
            roughness: 0.02,
            transparency: 0.98,
            tint: [0.0, 0.0, 0.0, 0.0],
            chromatic_dispersion: 0.40,
            fresnel_intensity: 1.15,
            specular_intensity: 1.20,
            light_dir: [-0.70, -0.71],
            elasticity: 1.3,
            magnification: 0.11,
            adaptive_tint: false,
        }
    }

    pub fn popover() -> Self {
        Self {
            thickness: 17.0,
            curvature: 1.08,
            ior: 1.48,
            refraction_strength: 1.05,
            roughness: 0.84,
            transparency: 0.90,
            tint: [0.04, 0.04, 0.05, 0.24],
            chromatic_dispersion: 0.24,
            fresnel_intensity: 0.92,
            specular_intensity: 0.88,
            light_dir: [-0.74, -0.67],
            elasticity: 1.0,
            magnification: 0.0,
            adaptive_tint: false,
        }
    }

    pub fn with_tint(mut self, col: Color32, alpha: f32) -> Self {
        self.tint = [
            col.r() as f32 / 255.0,
            col.g() as f32 / 255.0,
            col.b() as f32 / 255.0,
            alpha.clamp(0.0, 0.95),
        ];
        self.adaptive_tint = false;
        self
    }

    pub fn with_roughness(mut self, r: f32) -> Self {
        self.roughness = r.clamp(0.0, 1.0);
        self
    }

    pub fn with_ior(mut self, ior: f32) -> Self {
        self.ior = ior.clamp(1.05, 2.0);
        self
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SpringState {
    pub pos: f32,
    pub vel: f32,
}

pub fn spring_step(
    ui: &Ui,
    id: egui::Id,
    target: f32,
    stiffness: f32,
    damping: f32,
) -> (f32, f32) {
    if !crate::widgets::animations_enabled() {
        return (target, 0.0);
    }
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let init_id = id.with("_inited");
    let was_inited = ui.ctx().data_mut(|d| {
        let v = d.get_temp::<bool>(init_id).unwrap_or(false);
        if !v {
            d.insert_temp(init_id, true);
        }
        v
    });
    let mut state = ui.ctx().data_mut(|d| {
        d.get_temp::<SpringState>(id).unwrap_or(SpringState {
            pos: if was_inited { 0.0 } else { target },
            vel: 0.0,
        })
    });
    if !was_inited {
        state.pos = target;
        state.vel = 0.0;
    } else {
        let steps = ((dt / 0.008).ceil() as u32).clamp(1, 6);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let accel = stiffness * (target - state.pos) - damping * state.vel;
            state.vel += accel * h;
            state.pos += state.vel * h;
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
    if (target - state.pos).abs() > 0.002 || state.vel.abs() > 0.02 {
        ui.ctx().request_repaint();
    } else {
        state.pos = target;
        state.vel = 0.0;
        ui.ctx().data_mut(|d| d.insert_temp(id, state));
    }
    (state.pos, state.vel)
}

pub fn spring_squash(ui: &Ui, id: egui::Id, pressed: bool, hovered: bool) -> f32 {
    spring_squash_elastic(ui, id, pressed, hovered, 1.0)
}

pub fn spring_squash_elastic(
    ui: &Ui,
    id: egui::Id,
    pressed: bool,
    hovered: bool,
    elasticity: f32,
) -> f32 {
    if !crate::widgets::animations_enabled() {
        return 0.0;
    }
    let target = if pressed {
        1.0
    } else if hovered {
        -0.28
    } else {
        0.0
    };
    let e = elasticity.clamp(0.5, 2.0);
    let (pos, _) = spring_step(ui, id, target, 460.0 * e, 20.0 * e.sqrt());
    pos
}

pub fn squash_rect(rect: Rect, squash: f32) -> Rect {
    let dx = rect.width() * 0.026 * squash;
    let dy = rect.height() * 0.042 * squash;
    Rect::from_center_size(
        rect.center(),
        vec2((rect.width() + dx).max(4.0), (rect.height() - dy).max(4.0)),
    )
}

pub fn paint_liquid_glass(
    painter: &egui::Painter,
    bounds: Rect,
    prims: &[GlassPrim],
    smin_k: f32,
    material: &LiquidGlassMaterial,
    hovered: bool,
    press_amt: f32,
) {
    paint_liquid_glass_with_quality(
        painter,
        bounds,
        prims,
        smin_k,
        material,
        hovered,
        press_amt,
        effective_quality(),
    );
}

pub fn paint_liquid_glass_with_quality(
    painter: &egui::Painter,
    bounds: Rect,
    prims: &[GlassPrim],
    smin_k: f32,
    material: &LiquidGlassMaterial,
    hovered: bool,
    press_amt: f32,
    quality: LiquidGlassQuality,
) {
    if prims.is_empty() || bounds.width() < 2.0 || bounds.height() < 2.0 {
        return;
    }

    let mut prim_arr = [[0.0_f32; 4]; MAX_PRIMS];
    let mut radii_arr = [0.0_f32; MAX_PRIMS];
    let count = prims.len().min(MAX_PRIMS);
    for (i, p) in prims.iter().take(count).enumerate() {
        let r = p
            .radius
            .min(p.rect.width() * 0.5)
            .min(p.rect.height() * 0.5)
            .max(1.0);
        prim_arr[i] = [
            p.rect.center().x,
            p.rect.center().y,
            (p.rect.width() * 0.5).max(1.0),
            (p.rect.height() * 0.5).max(1.0),
        ];
        radii_arr[i] = if p.is_circle { -r } else { r };
    }

    let mut mat = *material;
    if mat.adaptive_tint {
        if let Some(art) = current_artwork_tint() {
            let mix = 0.22;
            mat.tint[0] = mat.tint[0] * (1.0 - mix) + (art.r() as f32 / 255.0) * mix;
            mat.tint[1] = mat.tint[1] * (1.0 - mix) + (art.g() as f32 / 255.0) * mix;
            mat.tint[2] = mat.tint[2] * (1.0 - mix) + (art.b() as f32 / 255.0) * mix;
        }
    }
    let (pointer, pointer_active) = match current_pointer_pos() {
        Some(pt) => ([pt.x, pt.y], 1.0_f32),
        None => ([bounds.center().x, bounds.min.y], 0.0_f32),
    };
    let hover_f = if hovered { 1.0_f32 } else { 0.0_f32 };
    let qual = quality.as_u8();
    let cb_rect = bounds.expand(20.0);

    let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
        let gl = glow_painter.gl();
        GL_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
            if let Some(renderer) = renderer_opt.as_mut() {
                renderer.draw(
                    gl,
                    &info,
                    GlassOpKind::Material,
                    qual,
                    count,
                    &prim_arr,
                    &radii_arr,
                    smin_k,
                    hover_f,
                    press_amt,
                    0.0,
                    pointer,
                    pointer_active,
                    &mat,
                );
            }
        });
    });

    painter.add(egui::PaintCallback {
        rect: cb_rect,
        callback: Arc::new(cb),
    });
}

pub fn paint_liquid_group(
    painter: &egui::Painter,
    bounds: Rect,
    prims: &[GlassPrim],
    smin_k: f32,
    hovered: bool,
    press_amt: f32,
) {
    let mat = if press_amt > 0.35 && bounds.height() < 96.0 {
        LiquidGlassMaterial::lens()
    } else if bounds.width() > 260.0 && bounds.height() > 120.0 {
        LiquidGlassMaterial::panel()
    } else {
        LiquidGlassMaterial::control()
    };
    paint_liquid_glass(painter, bounds, prims, smin_k, &mat, hovered, press_amt);
}

pub fn paint_glass_slider_thumb(
    painter: &egui::Painter,
    center: Pos2,
    width: f32,
    height: f32,
    hovered: bool,
    dragging: bool,
) {
    let rect = Rect::from_center_size(center, vec2(width, height));
    let mut mat = LiquidGlassMaterial::slider_thumb();
    if dragging {
        mat.magnification = 0.14;
        mat.chromatic_dispersion = 0.46;
        mat.refraction_strength = 1.25;
    }
    paint_liquid_glass(
        painter,
        rect,
        &[GlassPrim::pill(rect)],
        0.0,
        &mat,
        hovered || dragging,
        if dragging { 1.0 } else { 0.0 },
    );
}

pub fn paint_backdrop_blur(painter: &egui::Painter, bounds: Rect, blur_radius: f32) {
    paint_backdrop_blur_batch(painter, &[(bounds, blur_radius)]);
}

pub fn paint_backdrop_blur_rounded(
    painter: &egui::Painter,
    bounds: Rect,
    blur_radius: f32,
    corner_radius: f32,
) {
    if bounds.width() < 2.0 || bounds.height() < 2.0 || blur_radius <= 0.35 {
        return;
    }
    let mut prim_arr = [[0.0_f32; 4]; MAX_PRIMS];
    let mut radii_arr = [0.0_f32; MAX_PRIMS];
    prim_arr[0] = [
        bounds.center().x,
        bounds.center().y,
        (bounds.width() * 0.5).max(1.0),
        (bounds.height() * 0.5).max(1.0),
    ];
    radii_arr[0] = blur_radius.clamp(0.5, 18.0);
    let qual = effective_quality().as_u8();
    let corner = corner_radius.clamp(0.0, 48.0);
    let mat = LiquidGlassMaterial::panel();
    let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
        let gl = glow_painter.gl();
        GL_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
            if let Some(renderer) = renderer_opt.as_mut() {
                renderer.draw(
                    gl,
                    &info,
                    GlassOpKind::BackdropBlur,
                    qual,
                    1,
                    &prim_arr,
                    &radii_arr,
                    0.0,
                    0.0,
                    0.0,
                    corner,
                    [0.0, 0.0],
                    0.0,
                    &mat,
                );
            }
        });
    });
    painter.add(egui::PaintCallback {
        rect: bounds,
        callback: Arc::new(cb),
    });
}

pub fn paint_backdrop_blur_batch(painter: &egui::Painter, items: &[(Rect, f32)]) {
    let valid: Vec<(Rect, f32)> = items
        .iter()
        .copied()
        .filter(|(r, rad)| r.width() >= 2.0 && r.height() >= 2.0 && *rad > 0.35)
        .collect();
    if valid.is_empty() {
        return;
    }
    let qual = effective_quality().as_u8();
    let mat = LiquidGlassMaterial::panel();
    for chunk in valid.chunks(MAX_PRIMS) {
        let count = chunk.len();
        let mut prim_arr = [[0.0_f32; 4]; MAX_PRIMS];
        let mut radii_arr = [0.0_f32; MAX_PRIMS];
        let mut union_rect = chunk[0].0;
        for (i, (r, rad)) in chunk.iter().enumerate() {
            union_rect = union_rect.union(*r);
            prim_arr[i] = [
                r.center().x,
                r.center().y,
                (r.width() * 0.5).max(1.0),
                (r.height() * 0.5).max(1.0),
            ];
            radii_arr[i] = rad.clamp(0.5, 18.0);
        }
        let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
            let gl = glow_painter.gl();
            GL_RENDERER.with(|cell| {
                let mut slot = cell.borrow_mut();
                let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
                if let Some(renderer) = renderer_opt.as_mut() {
                    renderer.draw(
                        gl,
                        &info,
                        GlassOpKind::BackdropBlur,
                        qual,
                        count,
                        &prim_arr,
                        &radii_arr,
                        0.0,
                        0.0,
                        0.0,
                        8.0,
                        [0.0, 0.0],
                        0.0,
                        &mat,
                    );
                }
            });
        });
        painter.add(egui::PaintCallback {
            rect: union_rect,
            callback: Arc::new(cb),
        });
    }
}

pub fn paint_liquid_backdrop_gpu(
    painter: &egui::Painter,
    rect: Rect,
    time: f64,
    accent_glow: Option<[u8; 3]>,
) {
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let mut prim_arr = [[0.0_f32; 4]; MAX_PRIMS];
    let mut radii_arr = [0.0_f32; MAX_PRIMS];
    let [r, g, b] = accent_glow.unwrap_or([0, 0, 0]);
    prim_arr[0] = [
        time as f32,
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
    ];
    prim_arr[1] = [rect.min.x, rect.min.y, rect.width(), rect.height()];
    radii_arr[0] = if accent_glow.is_some() { 1.0 } else { 0.0 };
    let qual = effective_quality().as_u8();
    let mat = LiquidGlassMaterial::panel();
    let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
        let gl = glow_painter.gl();
        GL_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
            if let Some(renderer) = renderer_opt.as_mut() {
                renderer.draw(
                    gl,
                    &info,
                    GlassOpKind::AmbientBackdrop,
                    qual,
                    2,
                    &prim_arr,
                    &radii_arr,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    [0.0, 0.0],
                    0.0,
                    &mat,
                );
            }
        });
    });
    painter.add(egui::PaintCallback {
        rect,
        callback: Arc::new(cb),
    });
}

thread_local! {
    static GL_RENDERER: RefCell<Option<Option<LiquidGlassGl>>> = const { RefCell::new(None) };
}

struct LiquidGlassGl {
    program: glow::Program,
    blur_down_prog: glow::Program,
    blur_hv_prog: glow::Program,
    vao: glow::VertexArray,
    _vbo: glow::Buffer,
    backdrop_tex: glow::Texture,
    tex_w: i32,
    tex_h: i32,
    blur_tex_a: glow::Texture,
    blur_fbo_a: glow::Framebuffer,
    blur_tex_b: glow::Texture,
    blur_fbo_b: glow::Framebuffer,
    blur_cap_w: i32,
    blur_cap_h: i32,
    u_copy_origin: Option<glow::UniformLocation>,
    u_copy_size: Option<glow::UniformLocation>,
    u_copy_used: Option<glow::UniformLocation>,
    u_uv_max: Option<glow::UniformLocation>,
    u_blur_uv_max: Option<glow::UniformLocation>,
    u_ppp: Option<glow::UniformLocation>,
    u_prim_count: Option<glow::UniformLocation>,
    u_prims: Option<glow::UniformLocation>,
    u_radii: Option<glow::UniformLocation>,
    u_smin_k: Option<glow::UniformLocation>,
    u_hovered: Option<glow::UniformLocation>,
    u_press: Option<glow::UniformLocation>,
    u_mode_quality: Option<glow::UniformLocation>,
    u_pointer_px: Option<glow::UniformLocation>,
    u_pointer_active: Option<glow::UniformLocation>,
    u_blur_corner: Option<glow::UniformLocation>,
    u_mat_opt0: Option<glow::UniformLocation>,
    u_mat_opt1: Option<glow::UniformLocation>,
    u_mat_opt2: Option<glow::UniformLocation>,
    u_mat_tint: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_blur_tex: Option<glow::UniformLocation>,
    bd_tex: Option<glow::UniformLocation>,
    bd_dst_size: Option<glow::UniformLocation>,
    bd_src_uv_max: Option<glow::UniformLocation>,
    bd_inv_src: Option<glow::UniformLocation>,
    hv_tex: Option<glow::UniformLocation>,
    hv_dst_size: Option<glow::UniformLocation>,
    hv_uv_max: Option<glow::UniformLocation>,
    hv_dir: Option<glow::UniformLocation>,
}

const VERT_BODY: &str = r#"
layout(location = 0) in vec2 a_pos;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const BLUR_DOWN_FRAG: &str = r#"
uniform sampler2D u_src_tex;
uniform vec2 u_dst_size;
uniform vec2 u_src_uv_max;
uniform vec2 u_inv_src;
out vec4 o_color;
void main() {
    vec2 uv = (gl_FragCoord.xy / max(u_dst_size, vec2(1.0))) * u_src_uv_max;
    vec2 d = u_inv_src * 0.85;
    vec2 lo = vec2(0.001);
    vec2 hi = max(u_src_uv_max - vec2(0.001), vec2(0.002));
    vec3 c = texture(u_src_tex, clamp(uv + vec2(-d.x, -d.y), lo, hi)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2( d.x, -d.y), lo, hi)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2(-d.x,  d.y), lo, hi)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2( d.x,  d.y), lo, hi)).rgb;
    o_color = vec4(c * 0.25, 1.0);
}
"#;

const BLUR_HV_FRAG: &str = r#"
uniform sampler2D u_src_tex;
uniform vec2 u_dst_size;
uniform vec2 u_uv_max;
uniform vec2 u_dir;
out vec4 o_color;
void main() {
    vec2 uv = (gl_FragCoord.xy / max(u_dst_size, vec2(1.0))) * u_uv_max;
    vec2 lo = vec2(0.001);
    vec2 hi = max(u_uv_max - vec2(0.001), vec2(0.002));
    float offs[5] = float[5](0.0, 1.38, 2.78, 4.22, 5.75);
    float wts[5]  = float[5](0.19, 0.16, 0.12, 0.08, 0.045);
    vec3 acc = texture(u_src_tex, clamp(uv, lo, hi)).rgb * wts[0];
    for (int k = 1; k < 5; k++) {
        vec2 o = u_dir * offs[k];
        acc += texture(u_src_tex, clamp(uv + o, lo, hi)).rgb * wts[k];
        acc += texture(u_src_tex, clamp(uv - o, lo, hi)).rgb * wts[k];
    }
    o_color = vec4(acc, 1.0);
}
"#;

const FRAG_BODY: &str = r#"
uniform sampler2D u_tex;
uniform sampler2D u_blur_tex;
uniform vec2 u_copy_origin;
uniform vec2 u_copy_size;
uniform vec2 u_copy_used;
uniform vec2 u_uv_max;
uniform vec2 u_blur_uv_max;
uniform float u_ppp;
uniform int u_prim_count;
uniform vec4 u_prims[8];
uniform float u_radii[8];
uniform float u_smin_k;
uniform float u_hovered;
uniform float u_press;
uniform float u_mode_quality;
uniform vec2 u_pointer_px;
uniform float u_pointer_active;
uniform float u_blur_corner;
uniform vec4 u_mat_opt0;
uniform vec4 u_mat_opt1;
uniform vec4 u_mat_opt2;
uniform vec4 u_mat_tint;

out vec4 o_color;

float ign_glass(vec2 p) {
    return fract(52.9829189 * fract(0.06711056 * p.x + 0.00583715 * p.y));
}

float sdRoundedBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

float sdCircle(vec2 p, float r) {
    return length(p) - r;
}

float smin(float a, float b, float k) {
    if (k <= 0.001) return min(a, b);
    float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

float map_sdf(vec2 p) {
    if (u_prim_count <= 1) {
        vec4 pr = u_prims[0];
        float rad = u_radii[0];
        return (rad < 0.0) ? sdCircle(p - pr.xy, -rad) : sdRoundedBox(p - pr.xy, pr.zw, rad);
    }
    float d = 1e6;
    for (int i = 0; i < 8; i++) {
        if (i >= u_prim_count) break;
        vec4 pr = u_prims[i];
        float rad = u_radii[i];
        float di = (rad < 0.0)
            ? sdCircle(p - pr.xy, -rad)
            : sdRoundedBox(p - pr.xy, pr.zw, rad);
        d = (i == 0) ? di : smin(d, di, u_smin_k);
    }
    return d;
}

vec2 clamp_sharp_uv(vec2 uv) {
    return clamp(uv, vec2(0.001), max(u_uv_max - vec2(0.001), vec2(0.002)));
}

vec2 clamp_blur_uv(vec2 uv) {
    return clamp(uv, vec2(0.001), max(u_blur_uv_max - vec2(0.001), vec2(0.002)));
}

void main() {
    vec2 p = gl_FragCoord.xy;
    int mq = int(u_mode_quality + 0.5);
    int kind = mq / 4;
    int quality = mq - kind * 4;

    if (kind == 2) {
        float t = u_prims[0].x * 0.36;
        vec3 act_col = u_prims[0].yzw;
        float has_act = u_radii[0];
        vec2 rmin = u_prims[1].xy;
        vec2 rsize = max(u_prims[1].zw, vec2(320.0, 480.0));
        vec2 pt = vec2(p.x, u_hovered - p.y);
        float uv_y = clamp((pt.y - rmin.y) / rsize.y, 0.0, 1.0);
        float max_d = max(rsize.x, rsize.y);
        float inv_d2 = 1.0 / max(max_d * max_d, 1.0);

        vec3 bg = mix(vec3(10.0, 15.0, 32.0) / 255.0, vec3(6.0, 9.0, 20.0) / 255.0, uv_y);

        vec2 c1 = rmin + rsize * vec2(0.16 + 0.065 * sin(t), 0.16 + 0.055 * cos(t * 0.8));
        vec2 c2 = rmin + rsize * vec2(0.84 + 0.055 * cos(t * 1.1), 0.26 + 0.055 * sin(t));
        vec2 c3 = rmin + rsize * vec2(0.24 + 0.065 * cos(t * 0.9), 0.72 + 0.055 * sin(t * 1.2));
        vec2 c4 = rmin + rsize * vec2(0.80 + 0.055 * sin(t), 0.80 + 0.055 * cos(t * 0.7));
        vec2 c5 = rmin + rsize * vec2(0.52 + 0.055 * cos(t * 0.6), 0.44 + 0.055 * sin(t));

        vec2 d1 = pt - c1;
        vec2 d2 = pt - c2;
        vec2 d3 = pt - c3;
        vec2 d4 = pt - c4;
        vec2 d5 = pt - c5;

        float q1 = max(0.0, 1.0 - dot(d1, d1) * (inv_d2 / 0.2304));
        float q2 = max(0.0, 1.0 - dot(d2, d2) * (inv_d2 / 0.2025));
        float q3 = max(0.0, 1.0 - dot(d3, d3) * (inv_d2 / 0.1936));
        float q4 = max(0.0, 1.0 - dot(d4, d4) * (inv_d2 / 0.1764));
        float q5 = max(0.0, 1.0 - dot(d5, d5) * (inv_d2 / 0.1296));

        bg += (vec3(46.0, 188.0, 255.0) * (68.0 / 65025.0)) * (q1 * q1 * q1);
        bg += (vec3(150.0, 98.0, 255.0) * (62.0 / 65025.0)) * (q2 * q2 * q2);
        bg += (vec3(228.0, 86.0, 182.0) * (48.0 / 65025.0)) * (q3 * q3 * q3);
        bg += (vec3(64.0, 148.0, 255.0) * (56.0 / 65025.0)) * (q4 * q4 * q4);
        bg += (vec3(140.0, 210.0, 255.0) * (28.0 / 65025.0)) * (q5 * q5 * q5);

        if (has_act > 0.5) {
            vec2 ac = rmin + vec2(rsize.x * 0.5, rsize.y - 60.0 * u_ppp);
            float ar = max(rsize.x, 600.0 * u_ppp) * 0.45;
            vec2 da = pt - ac;
            float qa = max(0.0, 1.0 - dot(da, da) / max(ar * ar, 1.0));
            bg += act_col * ((48.0 / 255.0) * qa * qa * qa);
        }

        float inv_ppp = 1.0 / max(u_ppp, 1.0);
        float lx = (pt.x - rmin.x) * inv_ppp;
        vec4 base_y = rmin.y + rsize.y * vec4(0.18, 0.40, 0.62, 0.84);
        vec4 amp = vec4(32.0, 42.0, 52.0, 62.0) * u_ppp;
        vec4 freq = vec4(0.0034, 0.0041, 0.0048, 0.0055);
        vec4 ph = t * vec4(0.65, 0.79, 0.93, 1.07) + vec4(0.0, 1.6, 3.2, 4.8);
        vec4 xph = lx * freq + ph;
        vec4 ry = base_y + sin(xph) * amp + cos(xph * 1.8 - ph * 1.4) * (amp * 0.36);
        vec4 dy = abs(pt.y - ry) * inv_ppp;
        vec4 dy2 = dy * dy;
        vec4 w_wide = max(vec4(0.0), vec4(1.0) - dy2 * (1.0 / 480.0));
        vec4 w_core = max(vec4(0.0), vec4(1.0) - dy2 * (1.0 / 28.0));
        vec4 band_w = (w_wide * w_wide) * 0.075 + (w_core * w_core) * 0.055;
        bg += (vec3(110.0, 215.0, 255.0) / 255.0) * band_w.x;
        bg += (vec3(170.0, 132.0, 255.0) / 255.0) * band_w.y;
        bg += (vec3(238.0, 118.0, 200.0) / 255.0) * band_w.z;
        bg += (vec3(130.0, 195.0, 255.0) / 255.0) * band_w.w;

        float grain = (ign_glass(p) - 0.5) * (1.25 / 255.0);
        o_color = vec4(clamp(bg + grain, 0.0, 1.0), 1.0);
        return;
    }

    if (kind == 1) {
        float best_d = 1e6;
        float best_rad = u_radii[0];
        float corner = max(u_blur_corner, 1.0) * u_ppp;
        for (int i = 0; i < 8; i++) {
            if (i >= u_prim_count) break;
            vec4 pr = u_prims[i];
            float cr = min(corner, min(pr.z, pr.w));
            float di = sdRoundedBox(p - pr.xy, pr.zw, cr);
            if (di < best_d) {
                best_d = di;
                best_rad = u_radii[i];
            }
        }
        if (best_d > 0.0) {
            discard;
        }
        vec2 uv_sharp = clamp_sharp_uv((p - u_copy_origin) / max(u_copy_size, vec2(1.0)));
        vec2 uv_blur = clamp_blur_uv(((p - u_copy_origin) / max(u_copy_used, vec2(1.0))) * u_blur_uv_max);
        vec3 sharp_col = texture(u_tex, uv_sharp).rgb;
        vec3 blur_col = texture(u_blur_tex, uv_blur).rgb;
        float edge_aa = smoothstep(0.0, 12.0 * u_ppp, -best_d);
        float blur_amt = smoothstep(0.18 * u_ppp, 2.0 * u_ppp, best_rad) * edge_aa;
        o_color = vec4(mix(sharp_col, blur_col, blur_amt), edge_aa);
        return;
    }

    float d = map_sdf(p);

    if (d > 18.0 * u_ppp) {
        discard;
    }

    if (d > 0.0) {
        float d_sh = map_sdf(p + vec2(0.0, 3.2 * u_ppp));
        float sh_env = exp(-max(d_sh, 0.0) / (6.8 * u_ppp));
        float top_fade = clamp((u_prims[0].y - p.y) / max(u_prims[0].w, 1.0) * 0.55 + 0.58, 0.0, 1.0);
        float sh = sh_env * top_fade * (0.28 + 0.05 * u_hovered + 0.05 * max(u_press, 0.0));
        o_color = vec4(0.0, 0.0, 0.0, sh);
        return;
    }

    float thickness = max(u_mat_opt0.x, 2.0);
    float curvature = clamp(u_mat_opt0.y, 0.2, 3.0);
    float ior = clamp(u_mat_opt0.z, 1.05, 2.0);
    float refr_str = max(u_mat_opt0.w, 0.0);
    float roughness = clamp(u_mat_opt1.x, 0.0, 1.0);
    float transparency = clamp(u_mat_opt1.y, 0.0, 1.0);
    float dispersion = clamp(u_mat_opt1.z, 0.0, 1.0);
    float fresnel_int = max(u_mat_opt1.w, 0.0);
    float spec_int = max(u_mat_opt2.x, 0.0);
    vec2 base_light = u_mat_opt2.yz;
    float magnification = clamp(u_mat_opt2.w, 0.0, 0.35);

    float min_half = (u_radii[0] < 0.0) ? -u_radii[0] : min(u_prims[0].z, u_prims[0].w);
    float bezel = min(max(thickness * curvature * u_ppp, 6.0 * u_ppp), max(min_half * 0.42, 4.0 * u_ppp));
    float u = clamp(-d / bezel, 0.0, 1.0);
    float om = 1.0 - u;
    float om2 = om * om;
    float slope = om2 * (1.28 * curvature);

    vec3 N = vec3(0.0, 0.0, 1.0);
    vec2 n2 = vec2(0.0);
    vec2 refr_px = vec2(0.0);
    vec3 I = vec3(0.0, 0.0, -1.0);

    if (om > 0.002) {
        float eps = max(1.0, u_ppp);
        vec2 grad = vec2(
            map_sdf(p + vec2(eps, 0.0)) - map_sdf(p - vec2(eps, 0.0)),
            map_sdf(p + vec2(0.0, eps)) - map_sdf(p - vec2(0.0, eps))
        );
        float glen = length(grad);
        n2 = (glen > 1e-4) ? (grad / glen) : vec2(0.0);
        N = normalize(vec3(n2 * slope, 1.0));
        vec3 T = refract(I, N, 1.0 / ior);
        float slab_depth = thickness * (0.72 + 0.28 * (1.0 - om2)) * (1.0 + 0.10 * max(u_press, 0.0));
        vec2 raw_refr = (T.xy / max(-T.z, 0.35)) * (slab_depth * refr_str * 1.10) * u_ppp;
        float max_refr = bezel * 0.34;
        float rlen = length(raw_refr);
        if (rlen > 1e-4) {
            float soft_r = max_refr * tanh(rlen / max(max_refr, 1.0));
            refr_px = raw_refr * (soft_r / rlen);
        }
    }

    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));
    vec2 base_px = p - u_copy_origin;
    if (magnification > 0.001) {
        vec2 half_ext = max(u_prims[0].zw, vec2(1.0));
        vec2 rel = (p - u_prims[0].xy) / half_ext;
        float r2 = clamp(dot(rel, rel), 0.0, 1.0);
        float mag_pull = magnification * (1.0 - 0.42 * r2);
        base_px -= rel * half_ext * mag_pull;
    }

    vec2 base_uv = base_px * px_to_uv;
    vec2 refr_uv_off = refr_px * px_to_uv;
    vec2 uv_g = clamp_sharp_uv(base_uv + refr_uv_off);

    vec3 sharp_col;
    if (quality >= 1 && dispersion > 0.01 && om > 0.04) {
        float disp_edge = dispersion * om2 * (1.0 + 0.25 * max(u_press, 0.0));
        vec2 uv_r = clamp_sharp_uv(base_uv + refr_uv_off * (1.0 - 0.16 * disp_edge));
        vec2 uv_b = clamp_sharp_uv(base_uv + refr_uv_off * (1.0 + 0.18 * disp_edge));
        sharp_col.r = texture(u_tex, uv_r).r;
        sharp_col.g = texture(u_tex, uv_g).g;
        sharp_col.b = texture(u_tex, uv_b).b;
    } else {
        sharp_col = texture(u_tex, uv_g).rgb;
    }

    vec3 diff_col = sharp_col;
    vec3 refracted = sharp_col;
    if (quality >= 1 && roughness > 0.04) {
        vec2 blur_scale = u_blur_uv_max / max(u_copy_used, vec2(1.0));
        vec2 blur_uv = clamp_blur_uv((base_px + refr_px) * blur_scale);
        vec2 bo = blur_scale * ((quality >= 2 ? 1.5 : 2.1) * u_ppp);
        diff_col = (
            texture(u_blur_tex, clamp_blur_uv(blur_uv + vec2(-bo.x, -bo.y))).rgb
          + texture(u_blur_tex, clamp_blur_uv(blur_uv + vec2( bo.x, -bo.y))).rgb
          + texture(u_blur_tex, clamp_blur_uv(blur_uv + vec2(-bo.x,  bo.y))).rgb
          + texture(u_blur_tex, clamp_blur_uv(blur_uv + vec2( bo.x,  bo.y))).rgb
        ) * 0.25;
        if (dispersion > 0.05 && om > 0.06) {
            float disp_b = dispersion * om2 * 0.15;
            diff_col.r = texture(u_blur_tex, clamp_blur_uv((base_px + refr_px * (1.0 - disp_b)) * blur_scale)).r;
            diff_col.b = texture(u_blur_tex, clamp_blur_uv((base_px + refr_px * (1.0 + disp_b)) * blur_scale)).b;
        }
        float hf_detail = clamp(length(sharp_col - diff_col) * 1.9, 0.0, 1.0);
        float center_rough = clamp(roughness + hf_detail * 0.26 * (1.0 - om), 0.0, 1.0);
        float rim_clarity = (om2 * om2) * 0.56;
        float eff_rough = clamp(center_rough * (1.0 - rim_clarity), 0.0, 1.0);
        refracted = mix(sharp_col, diff_col, eff_rough);
    }

    float bg_lum = dot(diff_col, vec3(0.2126, 0.7152, 0.0722));
    vec3 body_col = clamp(mix(vec3(bg_lum), refracted, 1.0 + 0.16 * (1.0 - roughness * 0.3)), 0.0, 1.0);

    float frost_w = smoothstep(0.06, 0.32, roughness);
    float dark_lift = smoothstep(0.16, 0.0, bg_lum) * 0.078 * (1.0 - om * 0.45) * frost_w;
    float bright_t = smoothstep(0.30, 0.94, bg_lum);
    float lum_atten = mix(1.0, 0.56, bright_t * (0.65 + 0.35 * roughness) * frost_w);
    body_col = body_col * lum_atten + vec3(dark_lift);
    body_col = mix(body_col, vec3(0.14, 0.14, 0.16), bright_t * 0.16 * frost_w);

    if (u_mat_tint.a > 0.001) {
        float tint_mix = u_mat_tint.a * (1.1 - transparency * 0.5);
        body_col = mix(body_col, u_mat_tint.rgb, clamp(tint_mix, 0.0, 1.0));
    }

    float meniscus = om2 * (1.0 - smoothstep(0.88, 1.0, om) * 0.45);
    float rim_depth = meniscus * (0.20 + 0.14 * smoothstep(0.35, 0.90, bg_lum));
    body_col *= (1.0 - rim_depth);

    float f0_raw = (ior - 1.0) / (ior + 1.0);
    float f0 = f0_raw * f0_raw;
    float ndv = clamp(N.z, 0.0, 1.0);
    float inv_ndv = 1.0 - ndv;
    float inv_ndv2 = inv_ndv * inv_ndv;
    float fresnel = (f0 + (1.0 - f0) * (inv_ndv2 * inv_ndv2 * inv_ndv)) * fresnel_int;

    vec2 l_dir = normalize(base_light);
    float ptr_glow = 0.0;
    if (u_pointer_active > 0.5) {
        vec2 to_ptr = u_pointer_px - p;
        float ptr_dist = length(to_ptr);
        float ptr_w = exp(-ptr_dist / (250.0 * u_ppp));
        vec2 ptr_dir = to_ptr / max(ptr_dist, 1.0);
        l_dir = normalize(mix(l_dir, ptr_dir, 0.68 * ptr_w));
        ptr_glow = ptr_w * (0.045 + 0.055 * u_hovered) * om;
    }

    float key_d = max(dot(N.xy, l_dir), 0.0);
    float opp_d = max(dot(N.xy, -l_dir), 0.0);
    float cap_curve = 0.42 + 0.58 * abs(n2.x);
    float key_spec = ((key_d > 1e-4) ? pow(key_d, 3.2) : 0.0) * cap_curve;
    float opp_spec = ((opp_d > 1e-4) ? pow(opp_d, 4.0) : 0.0) * cap_curve;

    vec3 env_refl = mix(clamp(refracted * 1.35 + 0.20, 0.0, 1.0), vec3(1.0), 0.66);

    float edge_hairline = smoothstep(1.25 * u_ppp, 0.0, -d);
    float dir_rim = key_spec * 0.95 + opp_spec * 0.36;
    float top_sheen = max(n2.y, 0.0) * 0.045;

    vec3 spec_col = env_refl * (key_spec * om2 * 0.22 * spec_int)
                  + env_refl * (opp_spec * om2 * 0.09 * spec_int);
    vec3 rim_col = env_refl * (edge_hairline * (0.015 + top_sheen + dir_rim * 0.34) * spec_int);
    vec3 fres_col = env_refl * (fresnel * (0.03 + 0.32 * dir_rim + 0.05 * u_hovered));

    vec3 sheen = env_refl * (ptr_glow + 0.012 * u_hovered + 0.018 * max(u_press, 0.0));
    float grain = (ign_glass(p) - 0.5) * (0.65 / 255.0);

    vec3 final_rgb = clamp(body_col + spec_col + rim_col + fres_col + sheen + grain, 0.0, 1.0);
    float aa = clamp(-d / max(u_ppp, 1.0), 0.0, 1.0);
    o_color = vec4(final_rgb, aa);
}
"#;

impl LiquidGlassGl {
    fn new(gl: &glow::Context) -> Option<Self> {
        let (v_hdr, f_hdr) = if cfg!(target_os = "android") {
            ("#version 300 es\n", "#version 300 es\nprecision highp float;\n")
        } else {
            ("#version 330 core\n", "#version 330 core\n")
        };

        let vs_src = format!("{v_hdr}{VERT_BODY}");
        let fs_src = format!("{f_hdr}{FRAG_BODY}");
        let bd_src = format!("{f_hdr}{BLUR_DOWN_FRAG}");
        let bhv_src = format!("{f_hdr}{BLUR_HV_FRAG}");

        unsafe {
            let link_prog = |fs_code: &str| -> Option<glow::Program> {
                let prog = gl.create_program().ok()?;
                let vs = compile_shader(gl, glow::VERTEX_SHADER, &vs_src)?;
                let fs = compile_shader(gl, glow::FRAGMENT_SHADER, fs_code)?;
                gl.attach_shader(prog, vs);
                gl.attach_shader(prog, fs);
                gl.link_program(prog);
                let ok = gl.get_program_link_status(prog);
                if !ok {
                    log::error!("LiquidGlass link error: {}", gl.get_program_info_log(prog));
                }
                gl.delete_shader(vs);
                gl.delete_shader(fs);
                if !ok {
                    gl.delete_program(prog);
                    return None;
                }
                Some(prog)
            };

            let program = link_prog(&fs_src)?;
            let blur_down_prog = link_prog(&bd_src)?;
            let blur_hv_prog = link_prog(&bhv_src)?;

            let vao = gl.create_vertex_array().ok()?;
            let vbo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let quad: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            let bytes = std::slice::from_raw_parts(quad.as_ptr() as *const u8, std::mem::size_of_val(&quad));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_vertex_array(None);

            let make_lin_tex = || -> Option<glow::Texture> {
                let t = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                gl.bind_texture(glow::TEXTURE_2D, None);
                Some(t)
            };

            let backdrop_tex = make_lin_tex()?;
            let blur_tex_a = make_lin_tex()?;
            let blur_tex_b = make_lin_tex()?;
            let blur_fbo_a = gl.create_framebuffer().ok()?;
            let blur_fbo_b = gl.create_framebuffer().ok()?;

            Some(Self {
                u_copy_origin: gl.get_uniform_location(program, "u_copy_origin"),
                u_copy_size: gl.get_uniform_location(program, "u_copy_size"),
                u_copy_used: gl.get_uniform_location(program, "u_copy_used"),
                u_uv_max: gl.get_uniform_location(program, "u_uv_max"),
                u_blur_uv_max: gl.get_uniform_location(program, "u_blur_uv_max"),
                u_ppp: gl.get_uniform_location(program, "u_ppp"),
                u_prim_count: gl.get_uniform_location(program, "u_prim_count"),
                u_prims: gl.get_uniform_location(program, "u_prims"),
                u_radii: gl.get_uniform_location(program, "u_radii"),
                u_smin_k: gl.get_uniform_location(program, "u_smin_k"),
                u_hovered: gl.get_uniform_location(program, "u_hovered"),
                u_press: gl.get_uniform_location(program, "u_press"),
                u_mode_quality: gl.get_uniform_location(program, "u_mode_quality"),
                u_pointer_px: gl.get_uniform_location(program, "u_pointer_px"),
                u_pointer_active: gl.get_uniform_location(program, "u_pointer_active"),
                u_blur_corner: gl.get_uniform_location(program, "u_blur_corner"),
                u_mat_opt0: gl.get_uniform_location(program, "u_mat_opt0"),
                u_mat_opt1: gl.get_uniform_location(program, "u_mat_opt1"),
                u_mat_opt2: gl.get_uniform_location(program, "u_mat_opt2"),
                u_mat_tint: gl.get_uniform_location(program, "u_mat_tint"),
                u_tex: gl.get_uniform_location(program, "u_tex"),
                u_blur_tex: gl.get_uniform_location(program, "u_blur_tex"),
                bd_tex: gl.get_uniform_location(blur_down_prog, "u_src_tex"),
                bd_dst_size: gl.get_uniform_location(blur_down_prog, "u_dst_size"),
                bd_src_uv_max: gl.get_uniform_location(blur_down_prog, "u_src_uv_max"),
                bd_inv_src: gl.get_uniform_location(blur_down_prog, "u_inv_src"),
                hv_tex: gl.get_uniform_location(blur_hv_prog, "u_src_tex"),
                hv_dst_size: gl.get_uniform_location(blur_hv_prog, "u_dst_size"),
                hv_uv_max: gl.get_uniform_location(blur_hv_prog, "u_uv_max"),
                hv_dir: gl.get_uniform_location(blur_hv_prog, "u_dir"),
                program,
                blur_down_prog,
                blur_hv_prog,
                vao,
                _vbo: vbo,
                backdrop_tex,
                tex_w: 0,
                tex_h: 0,
                blur_tex_a,
                blur_fbo_a,
                blur_tex_b,
                blur_fbo_b,
                blur_cap_w: 0,
                blur_cap_h: 0,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        gl: &glow::Context,
        info: &egui::PaintCallbackInfo,
        kind: GlassOpKind,
        quality: u8,
        count: usize,
        prims: &[[f32; 4]; MAX_PRIMS],
        radii: &[f32; MAX_PRIMS],
        smin_k: f32,
        hovered: f32,
        press: f32,
        blur_corner: f32,
        pointer: [f32; 2],
        pointer_active: f32,
        mat: &LiquidGlassMaterial,
    ) {
        let ppp = info.pixels_per_point;
        let screen_w = info.screen_size_px[0] as i32;
        let screen_h = info.screen_size_px[1] as i32;
        let clip = info.clip_rect_in_pixels();
        if screen_w <= 1 || screen_h <= 1 || clip.width_px <= 0 || clip.height_px <= 0 {
            return;
        }

        let is_gpu_backdrop = kind == GlassOpKind::AmbientBackdrop;
        let is_lyric_blur = kind == GlassOpKind::BackdropBlur;
        let need_diffusion = is_lyric_blur
            || (kind == GlassOpKind::Material && quality >= 1 && mat.roughness > 0.04);

        let mut gl_prims = [[0.0_f32; 4]; MAX_PRIMS];
        let mut gl_radii = [0.0_f32; MAX_PRIMS];
        let mut eff_hovered = hovered;
        if is_gpu_backdrop {
            gl_prims[0] = prims[0];
            gl_prims[1] = [
                prims[1][0] * ppp,
                prims[1][1] * ppp,
                prims[1][2] * ppp,
                prims[1][3] * ppp,
            ];
            gl_radii[0] = radii[0];
            eff_hovered = screen_h as f32;
        } else {
            for i in 0..count {
                gl_prims[i][0] = prims[i][0] * ppp;
                gl_prims[i][1] = screen_h as f32 - prims[i][1] * ppp;
                gl_prims[i][2] = prims[i][2] * ppp;
                gl_prims[i][3] = prims[i][3] * ppp;
                gl_radii[i] = radii[i] * ppp;
            }
        }

        let kind_id = match kind {
            GlassOpKind::Material => 0,
            GlassOpKind::BackdropBlur => 1,
            GlassOpKind::AmbientBackdrop => 2,
        };
        let mode_quality = (kind_id * 4 + (quality.min(2) as i32)) as f32;

        unsafe {
            let mut copy_x = 0i32;
            let mut copy_y = 0i32;
            let mut copy_w = 1i32;
            let mut copy_h = 1i32;
            let mut blur_w = 1i32;
            let mut blur_h = 1i32;

            if !is_gpu_backdrop {
                let pad = if is_lyric_blur {
                    (28.0 * ppp).ceil() as i32
                } else {
                    ((mat.thickness * mat.refraction_strength * 1.4).clamp(16.0, 48.0) * ppp).ceil() as i32
                };
                copy_x = (clip.left_px - pad).max(0);
                copy_y = (clip.from_bottom_px - pad).max(0);
                let copy_r = (clip.left_px + clip.width_px + pad).min(screen_w);
                let copy_t = (clip.from_bottom_px + clip.height_px + pad).min(screen_h);
                copy_w = (copy_r - copy_x).max(1);
                copy_h = (copy_t - copy_y).max(1);

                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.backdrop_tex));
                if copy_w > self.tex_w || copy_h > self.tex_h {
                    self.tex_w = copy_w.max(self.tex_w);
                    self.tex_h = copy_h.max(self.tex_h);
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        glow::RGBA8 as i32,
                        self.tex_w,
                        self.tex_h,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        None,
                    );
                }
                gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, copy_x, copy_y, copy_w, copy_h);

                if need_diffusion {
                    let div = if is_lyric_blur || quality >= 2 { 2 } else { 4 };
                    blur_w = ((copy_w + div - 1) / div).max(1);
                    blur_h = ((copy_h + div - 1) / div).max(1);
                    let prev_fbo_id = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                    let prev_fbo = std::num::NonZeroU32::new(prev_fbo_id as u32).map(glow::NativeFramebuffer);
                    let mut prev_vp = [0i32; 4];
                    gl.get_parameter_i32_slice(glow::VIEWPORT, &mut prev_vp);
                    let scissor_on = gl.is_enabled(glow::SCISSOR_TEST);

                    if blur_w > self.blur_cap_w || blur_h > self.blur_cap_h {
                        self.blur_cap_w = blur_w.max(self.blur_cap_w);
                        self.blur_cap_h = blur_h.max(self.blur_cap_h);
                        for (tex, fbo) in [(self.blur_tex_a, self.blur_fbo_a), (self.blur_tex_b, self.blur_fbo_b)] {
                            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                            gl.tex_image_2d(
                                glow::TEXTURE_2D,
                                0,
                                glow::RGBA8 as i32,
                                self.blur_cap_w,
                                self.blur_cap_h,
                                0,
                                glow::RGBA,
                                glow::UNSIGNED_BYTE,
                                None,
                            );
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                            gl.framebuffer_texture_2d(
                                glow::FRAMEBUFFER,
                                glow::COLOR_ATTACHMENT0,
                                glow::TEXTURE_2D,
                                Some(tex),
                                0,
                            );
                        }
                    }

                    gl.disable(glow::SCISSOR_TEST);
                    gl.disable(glow::BLEND);
                    gl.viewport(0, 0, blur_w, blur_h);
                    gl.bind_vertex_array(Some(self.vao));

                    let src_uv_max = [copy_w as f32 / self.tex_w as f32, copy_h as f32 / self.tex_h as f32];
                    let blur_uv_max = [blur_w as f32 / self.blur_cap_w as f32, blur_h as f32 / self.blur_cap_h as f32];

                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_a));
                    gl.use_program(Some(self.blur_down_prog));
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.backdrop_tex));
                    if let Some(l) = &self.bd_tex { gl.uniform_1_i32(Some(l), 0); }
                    if let Some(l) = &self.bd_dst_size { gl.uniform_2_f32(Some(l), blur_w as f32, blur_h as f32); }
                    if let Some(l) = &self.bd_src_uv_max { gl.uniform_2_f32(Some(l), src_uv_max[0], src_uv_max[1]); }
                    if let Some(l) = &self.bd_inv_src { gl.uniform_2_f32(Some(l), 1.0 / self.tex_w as f32, 1.0 / self.tex_h as f32); }
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                    let dpi_scale = (ppp / 1.25).clamp(1.0, 2.4);
                    let spread = if is_lyric_blur {
                        1.0 * dpi_scale
                    } else {
                        ((0.55 + mat.roughness * 0.95) * dpi_scale).clamp(0.45, 2.8)
                    };
                    let passes = if !is_lyric_blur && mat.roughness >= 0.45 { 2 } else { 1 };
                    gl.use_program(Some(self.blur_hv_prog));
                    if let Some(l) = &self.hv_tex { gl.uniform_1_i32(Some(l), 0); }
                    if let Some(l) = &self.hv_dst_size { gl.uniform_2_f32(Some(l), blur_w as f32, blur_h as f32); }
                    if let Some(l) = &self.hv_uv_max { gl.uniform_2_f32(Some(l), blur_uv_max[0], blur_uv_max[1]); }
                    for pass_i in 0..passes {
                        let sp = if pass_i == 0 { spread } else { spread * 0.62 };
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_b));
                        gl.bind_texture(glow::TEXTURE_2D, Some(self.blur_tex_a));
                        if let Some(l) = &self.hv_dir { gl.uniform_2_f32(Some(l), sp / self.blur_cap_w as f32, 0.0); }
                        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_a));
                        gl.bind_texture(glow::TEXTURE_2D, Some(self.blur_tex_b));
                        if let Some(l) = &self.hv_dir { gl.uniform_2_f32(Some(l), 0.0, sp / self.blur_cap_h as f32); }
                        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    }

                    gl.bind_framebuffer(glow::FRAMEBUFFER, prev_fbo);
                    gl.viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
                    if scissor_on {
                        gl.enable(glow::SCISSOR_TEST);
                    }
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.backdrop_tex));
                    gl.active_texture(glow::TEXTURE1);
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.blur_tex_a));
                }
            }

            gl.use_program(Some(self.program));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);

            if let Some(loc) = &self.u_tex { gl.uniform_1_i32(Some(loc), 0); }
            if let Some(loc) = &self.u_blur_tex { gl.uniform_1_i32(Some(loc), 1); }
            if let Some(loc) = &self.u_copy_origin { gl.uniform_2_f32(Some(loc), copy_x as f32, copy_y as f32); }
            if let Some(loc) = &self.u_copy_size { gl.uniform_2_f32(Some(loc), self.tex_w.max(1) as f32, self.tex_h.max(1) as f32); }
            if let Some(loc) = &self.u_copy_used { gl.uniform_2_f32(Some(loc), copy_w.max(1) as f32, copy_h.max(1) as f32); }
            if let Some(loc) = &self.u_uv_max { gl.uniform_2_f32(Some(loc), copy_w as f32 / self.tex_w.max(1) as f32, copy_h as f32 / self.tex_h.max(1) as f32); }
            if let Some(loc) = &self.u_blur_uv_max { gl.uniform_2_f32(Some(loc), blur_w as f32 / self.blur_cap_w.max(1) as f32, blur_h as f32 / self.blur_cap_h.max(1) as f32); }
            if let Some(loc) = &self.u_ppp { gl.uniform_1_f32(Some(loc), ppp); }
            if let Some(loc) = &self.u_prim_count { gl.uniform_1_i32(Some(loc), count as i32); }
            if let Some(loc) = &self.u_prims {
                let flat: &[f32] = std::slice::from_raw_parts(gl_prims.as_ptr() as *const f32, MAX_PRIMS * 4);
                gl.uniform_4_f32_slice(Some(loc), flat);
            }
            if let Some(loc) = &self.u_radii { gl.uniform_1_f32_slice(Some(loc), &gl_radii); }
            if let Some(loc) = &self.u_smin_k { gl.uniform_1_f32(Some(loc), smin_k * ppp); }
            if let Some(loc) = &self.u_hovered { gl.uniform_1_f32(Some(loc), eff_hovered); }
            if let Some(loc) = &self.u_press { gl.uniform_1_f32(Some(loc), press); }
            if let Some(loc) = &self.u_mode_quality { gl.uniform_1_f32(Some(loc), mode_quality); }
            if let Some(loc) = &self.u_pointer_px {
                gl.uniform_2_f32(Some(loc), pointer[0] * ppp, screen_h as f32 - pointer[1] * ppp);
            }
            if let Some(loc) = &self.u_pointer_active { gl.uniform_1_f32(Some(loc), pointer_active); }
            if let Some(loc) = &self.u_blur_corner { gl.uniform_1_f32(Some(loc), blur_corner); }
            if let Some(loc) = &self.u_mat_opt0 {
                gl.uniform_4_f32(Some(loc), mat.thickness, mat.curvature, mat.ior, mat.refraction_strength);
            }
            if let Some(loc) = &self.u_mat_opt1 {
                gl.uniform_4_f32(Some(loc), mat.roughness, mat.transparency, mat.chromatic_dispersion, mat.fresnel_intensity);
            }
            if let Some(loc) = &self.u_mat_opt2 {
                gl.uniform_4_f32(Some(loc), mat.specular_intensity, mat.light_dir[0], -mat.light_dir[1], mat.magnification);
            }
            if let Some(loc) = &self.u_mat_tint {
                gl.uniform_4_f32(Some(loc), mat.tint[0], mat.tint[1], mat.tint[2], mat.tint[3]);
            }

            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.blend_func_separate(
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE_MINUS_DST_ALPHA,
                glow::ONE,
            );
        }
    }
}

unsafe fn compile_shader(gl: &glow::Context, shader_type: u32, src: &str) -> Option<glow::Shader> {
    let shader = gl.create_shader(shader_type).ok()?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        log::error!("LiquidGlass shader compile error: {}", gl.get_shader_info_log(shader));
        gl.delete_shader(shader);
        return None;
    }
    Some(shader)
}
