use eframe::egui::{self, vec2, Pos2, Rect, Ui};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::Arc;

const MAX_PRIMS: usize = 8;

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
struct SpringState {
    pos: f32,
    vel: f32,
}

impl Default for SpringState {
    fn default() -> Self {
        Self { pos: 0.0, vel: 0.0 }
    }
}

pub fn spring_squash(ui: &Ui, id: egui::Id, pressed: bool, hovered: bool) -> f32 {
    let target = if pressed {
        1.0
    } else if hovered {
        -0.25
    } else {
        0.0
    };
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.033);
    let mut state = ui.ctx().data_mut(|d| d.get_temp::<SpringState>(id).unwrap_or_default());
    let stiffness = 420.0_f32;
    let damping = 18.0_f32;
    let accel = stiffness * (target - state.pos) - damping * state.vel;
    state.vel += accel * dt;
    state.pos += state.vel * dt;
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
    if (target - state.pos).abs() > 0.002 || state.vel.abs() > 0.015 {
        ui.ctx().request_repaint();
    }
    state.pos
}

pub fn squash_rect(rect: Rect, squash: f32) -> Rect {
    let dx = rect.width() * 0.022 * squash;
    let dy = rect.height() * 0.035 * squash;
    Rect::from_center_size(
        rect.center(),
        vec2((rect.width() + dx).max(4.0), (rect.height() - dy).max(4.0)),
    )
}

pub fn paint_liquid_group(
    painter: &egui::Painter,
    bounds: Rect,
    prims: &[GlassPrim],
    smin_k: f32,
    hovered: bool,
    press_amt: f32,
) {
    if prims.is_empty() || bounds.width() < 2.0 || bounds.height() < 2.0 {
        return;
    }

    let mut prim_arr = [[0.0_f32; 4]; MAX_PRIMS];
    let mut radii_arr = [0.0_f32; MAX_PRIMS];
    let count = prims.len().min(MAX_PRIMS);
    for (i, p) in prims.iter().take(count).enumerate() {
        let r = p.radius.min(p.rect.width() * 0.5).min(p.rect.height() * 0.5).max(1.0);
        prim_arr[i] = [
            p.rect.center().x,
            p.rect.center().y,
            (p.rect.width() * 0.5).max(1.0),
            (p.rect.height() * 0.5).max(1.0),
        ];
        radii_arr[i] = if p.is_circle { -r } else { r };
    }

    let cb_rect = bounds.expand(18.0);
    let hover_f = if hovered { 1.0_f32 } else { 0.0_f32 };

    let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
        let gl = glow_painter.gl();
        GL_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
            if let Some(renderer) = renderer_opt.as_mut() {
                renderer.draw(
                    gl,
                    &info,
                    count,
                    &prim_arr,
                    &radii_arr,
                    smin_k,
                    hover_f,
                    press_amt,
                );
            }
        });
    });

    painter.add(egui::PaintCallback {
        rect: cb_rect,
        callback: Arc::new(cb),
    });
}

pub fn paint_backdrop_blur(painter: &egui::Painter, bounds: Rect, blur_radius: f32) {
    paint_backdrop_blur_batch(painter, &[(bounds, blur_radius)]);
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
                    renderer.draw(gl, &info, count, &prim_arr, &radii_arr, -1.0, 0.0, 0.0);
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
    prim_arr[0] = [time as f32, r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    prim_arr[1] = [rect.min.x, rect.min.y, rect.width(), rect.height()];
    radii_arr[0] = if accent_glow.is_some() { 1.0 } else { 0.0 };
    let cb = egui_glow::CallbackFn::new(move |info, glow_painter| {
        let gl = glow_painter.gl();
        GL_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let renderer_opt = slot.get_or_insert_with(|| LiquidGlassGl::new(gl));
            if let Some(renderer) = renderer_opt.as_mut() {
                renderer.draw(gl, &info, 2, &prim_arr, &radii_arr, -100.0, 0.0, 0.0);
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
    u_uv_max: Option<glow::UniformLocation>,
    u_blur_uv_max: Option<glow::UniformLocation>,
    u_copy_used: Option<glow::UniformLocation>,
    u_ppp: Option<glow::UniformLocation>,
    u_prim_count: Option<glow::UniformLocation>,
    u_prims: Option<glow::UniformLocation>,
    u_radii: Option<glow::UniformLocation>,
    u_smin_k: Option<glow::UniformLocation>,
    u_hovered: Option<glow::UniformLocation>,
    u_press: Option<glow::UniformLocation>,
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
    vec2 d = u_inv_src;
    vec2 lim = max(u_src_uv_max - vec2(0.001), vec2(0.002));
    vec3 c = texture(u_src_tex, clamp(uv + vec2(-d.x, -d.y), vec2(0.001), lim)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2( d.x, -d.y), vec2(0.001), lim)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2(-d.x,  d.y), vec2(0.001), lim)).rgb;
    c += texture(u_src_tex, clamp(uv + vec2( d.x,  d.y), vec2(0.001), lim)).rgb;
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
    vec2 lim = max(u_uv_max - vec2(0.001), vec2(0.002));
    const float offs[5] = float[5](0.0, 1.4, 3.3, 5.2, 7.1);
    const float wts[5]  = float[5](0.2068, 0.1854, 0.1255, 0.0628, 0.0229);
    vec3 acc = texture(u_src_tex, clamp(uv, vec2(0.001), lim)).rgb * wts[0];
    for (int k = 1; k < 5; k++) {
        vec2 o = u_dir * offs[k];
        acc += texture(u_src_tex, clamp(uv + o, vec2(0.001), lim)).rgb * wts[k];
        acc += texture(u_src_tex, clamp(uv - o, vec2(0.001), lim)).rgb * wts[k];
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

vec3 sample_spiral_blur(vec2 base_uv, float blur_px) {
    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));
    vec2 uv_lim = max(u_uv_max - vec2(0.002), vec2(0.004));
    vec2 r1 = (blur_px * 0.42) * px_to_uv;
    vec2 r2 = (blur_px * 0.85) * px_to_uv;
    vec3 c = texture(u_tex, clamp(base_uv, vec2(0.002), uv_lim)).rgb * 0.26;
    c += texture(u_tex, clamp(base_uv + vec2( r1.x,  0.0), vec2(0.002), uv_lim)).rgb * 0.14;
    c += texture(u_tex, clamp(base_uv + vec2(-0.5 * r1.x,  0.866 * r1.y), vec2(0.002), uv_lim)).rgb * 0.14;
    c += texture(u_tex, clamp(base_uv + vec2(-0.5 * r1.x, -0.866 * r1.y), vec2(0.002), uv_lim)).rgb * 0.14;
    c += texture(u_tex, clamp(base_uv + vec2( 0.866 * r2.x,  0.5 * r2.y), vec2(0.002), uv_lim)).rgb * 0.1067;
    c += texture(u_tex, clamp(base_uv + vec2(-0.866 * r2.x,  0.5 * r2.y), vec2(0.002), uv_lim)).rgb * 0.1067;
    c += texture(u_tex, clamp(base_uv + vec2( 0.0, -r2.y), vec2(0.002), uv_lim)).rgb * 0.1066;
    return c;
}

vec3 sample_fast_frost(vec2 base_uv, float blur_px) {
    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));
    vec2 uv_lim = max(u_uv_max - vec2(0.002), vec2(0.004));
    vec2 d = (blur_px * 0.58) * px_to_uv;
    vec3 c = texture(u_tex, clamp(base_uv, vec2(0.002), uv_lim)).rgb * 0.32;
    c += texture(u_tex, clamp(base_uv + vec2( d.x,  d.y), vec2(0.002), uv_lim)).rgb * 0.17;
    c += texture(u_tex, clamp(base_uv + vec2(-d.x,  d.y), vec2(0.002), uv_lim)).rgb * 0.17;
    c += texture(u_tex, clamp(base_uv + vec2( d.x, -d.y), vec2(0.002), uv_lim)).rgb * 0.17;
    c += texture(u_tex, clamp(base_uv + vec2(-d.x, -d.y), vec2(0.002), uv_lim)).rgb * 0.17;
    return c;
}

void main() {
    vec2 p = gl_FragCoord.xy;

    if (u_smin_k < -40.0) {
        float t = u_prims[0].x * 0.36;
        vec3 act_col = u_prims[0].yzw;
        float has_act = u_radii[0];
        vec2 rmin = u_prims[1].xy;
        vec2 rsize = max(u_prims[1].zw, vec2(320.0, 480.0));
        vec2 top_left_p = vec2(p.x, u_hovered - p.y);
        float uv_y = clamp((top_left_p.y - rmin.y) / rsize.y, 0.0, 1.0);
        float max_d = max(rsize.x, rsize.y);
        float inv_d2 = 1.0 / max(max_d * max_d, 1.0);

        vec3 bg = mix(vec3(10.0, 15.0, 32.0) / 255.0, vec3(6.0, 9.0, 20.0) / 255.0, uv_y);

        vec2 c1 = rmin + rsize * vec2(0.16 + 0.065 * sin(t), 0.16 + 0.055 * cos(t * 0.8));
        vec2 c2 = rmin + rsize * vec2(0.84 + 0.055 * cos(t * 1.1), 0.26 + 0.055 * sin(t));
        vec2 c3 = rmin + rsize * vec2(0.24 + 0.065 * cos(t * 0.9), 0.72 + 0.055 * sin(t * 1.2));
        vec2 c4 = rmin + rsize * vec2(0.80 + 0.055 * sin(t), 0.80 + 0.055 * cos(t * 0.7));
        vec2 c5 = rmin + rsize * vec2(0.52 + 0.055 * cos(t * 0.6), 0.44 + 0.055 * sin(t));

        vec2 d1 = top_left_p - c1;
        vec2 d2 = top_left_p - c2;
        vec2 d3 = top_left_p - c3;
        vec2 d4 = top_left_p - c4;
        vec2 d5 = top_left_p - c5;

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
            vec2 da = top_left_p - ac;
            float qa = max(0.0, 1.0 - dot(da, da) / max(ar * ar, 1.0));
            bg += act_col * ((48.0 / 255.0) * qa * qa * qa);
        }

        float inv_ppp = 1.0 / max(u_ppp, 1.0);
        float lx = (top_left_p.x - rmin.x) * inv_ppp;
        vec4 base_y = vec4(rmin.y) + vec4(rsize.y) * vec4(0.18, 0.40, 0.62, 0.84);
        vec4 amp = vec4(32.0, 42.0, 52.0, 62.0) * u_ppp;
        vec4 freq = vec4(0.0034, 0.0041, 0.0048, 0.0055);
        vec4 ph = vec4(t) * vec4(0.65, 0.79, 0.93, 1.07) + vec4(0.0, 1.6, 3.2, 4.8);
        vec4 xph = vec4(lx) * freq + ph;
        vec4 ry = base_y + sin(xph) * amp + cos(xph * 1.8 - ph * 1.4) * (amp * 0.36);
        vec4 dy = abs(vec4(top_left_p.y) - ry) * inv_ppp;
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

    if (u_smin_k < -0.1) {
        float best_d = 1e6;
        float best_rad = u_radii[0];
        float corner = 8.0 * u_ppp;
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
        vec2 uv_sharp = clamp((p - u_copy_origin) / max(u_copy_size, vec2(1.0)), vec2(0.001), max(u_uv_max - vec2(0.001), vec2(0.002)));
        vec2 uv_blur = clamp(((p - u_copy_origin) / max(u_copy_used, vec2(1.0))) * u_blur_uv_max, vec2(0.001), max(u_blur_uv_max - vec2(0.001), vec2(0.002)));
        vec3 sharp_col = texture(u_tex, uv_sharp).rgb;
        vec3 blur_col = texture(u_blur_tex, uv_blur).rgb;
        float blur_amt = smoothstep(0.18 * u_ppp, 1.35 * u_ppp, best_rad);
        float edge_aa = smoothstep(0.0, 8.0 * u_ppp, -best_d);
        vec3 out_rgb = mix(sharp_col, blur_col, blur_amt);
        o_color = vec4(out_rgb, edge_aa);
        return;
    }

    float d = map_sdf(p);

    if (d > 16.0 * u_ppp) {
        discard;
    }

    if (d > 0.0) {
        float sh = exp(-d / (6.0 * u_ppp)) * (0.26 + 0.08 * u_hovered);
        o_color = vec4(0.0, 0.0, 0.03, sh);
        return;
    }

    float bezel = 20.0 * u_ppp;
    float edge = clamp(-d / bezel, 0.0, 1.0);
    float rim_curve = 1.0 - edge;
    float slope = rim_curve / max(sqrt(max(1.0 - rim_curve * rim_curve, 0.03)), 0.18);
    slope = clamp(slope, 0.0, 2.5);

    vec3 N = vec3(0.0, 0.0, 1.0);
    vec2 g_ref = vec2(0.0);
    if (rim_curve > 0.002) {
        float eps = max(1.0, u_ppp);
        vec2 grad = vec2(
            map_sdf(p + vec2(eps, 0.0)) - map_sdf(p - vec2(eps, 0.0)),
            map_sdf(p + vec2(0.0, eps)) - map_sdf(p - vec2(0.0, eps))
        );
        float glen = length(grad);
        vec2 n2 = (glen > 1e-4) ? (grad / glen) : vec2(0.0);
        N = normalize(vec3(-n2 * slope * 0.92, 1.0));
        g_ref = refract(vec3(0.0, 0.0, -1.0), N, 1.0 / 1.48).xy;
    }
    vec3 I = vec3(0.0, 0.0, -1.0);

    float disp_px = (7.5 + 3.5 * u_press) * u_ppp;
    vec2 base_uv = (p - u_copy_origin) / max(u_copy_size, vec2(1.0));
    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));

    if (u_press > 0.04) {
        vec2 rel = (p - u_prims[0].xy) / max(u_prims[0].zw, vec2(1.0));
        float r2 = clamp(dot(rel, rel), 0.0, 1.0);
        base_uv -= (rel * u_prims[0].zw * (0.14 * u_press * (1.0 - r2 * 0.55))) * px_to_uv;
    }

    float blur_px = (4.5 + 2.8 * rim_curve) * (1.0 - 0.65 * clamp(u_press, 0.0, 1.0)) * u_ppp;
    vec2 ref_uv = base_uv + g_ref * disp_px * px_to_uv;
    vec3 refracted = (rim_curve > 0.002)
        ? sample_spiral_blur(ref_uv, blur_px)
        : sample_fast_frost(base_uv, blur_px);
    if (u_press > 0.04 && rim_curve > 0.25) {
        vec2 ca_off = g_ref * (2.2 * u_press * rim_curve) * px_to_uv;
        refracted.r = sample_fast_frost(ref_uv + ca_off, blur_px * 0.5).r;
        refracted.b = sample_fast_frost(ref_uv - ca_off, blur_px * 0.5).b;
    }

    float lum = dot(refracted, vec3(0.2126, 0.7152, 0.0722));
    vec3 frost_tint = vec3(0.95, 0.97, 1.0);
    vec3 safe_dim = vec3(0.14, 0.16, 0.22);
    vec3 neutral_glass = clamp(refracted + frost_tint * (0.045 * (1.0 - 0.6 * clamp(u_press, 0.0, 1.0))), 0.0, 1.0);
    float hi_protect = smoothstep(0.62, 0.96, lum) * 0.24 * (1.0 - 0.75 * clamp(u_press, 0.0, 1.0));
    vec3 glass_col = mix(neutral_glass, safe_dim, hi_protect);

    float fresnel = pow(1.0 - max(dot(-I, N), 0.0), 3.6);
    float key_light = pow(max(dot(N.xy, normalize(vec2(-0.68, 0.73))), 0.0), 2.8);
    float rim_light = pow(max(dot(N.xy, normalize(vec2(0.68, -0.73))), 0.0), 3.0);

    float outer_lip = smoothstep(2.0 * u_ppp, 0.0, -d);
    float lip_dir = 0.28 + 0.72 * max(key_light, rim_light * 0.72);

    vec3 prism = vec3(0.98, 0.99, 1.0) * (key_light * rim_curve * (0.28 + 0.14 * u_hovered))
               + vec3(0.92, 0.96, 1.0) * (rim_light * rim_curve * 0.20);
    vec3 lip_spec = vec3(0.98, 0.99, 1.0) * (outer_lip * lip_dir * (0.52 + 0.16 * u_hovered));
    vec3 fres_spec = vec3(0.95, 0.97, 1.0) * (fresnel * 0.36);
    vec3 sheen = vec3(0.94, 0.96, 1.0) * (0.02 + 0.04 * u_hovered + 0.035 * max(u_press, 0.0));

    vec3 final_rgb = clamp(glass_col + prism + lip_spec + fres_spec + sheen, 0.0, 1.0);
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
        count: usize,
        prims: &[[f32; 4]; MAX_PRIMS],
        radii: &[f32; MAX_PRIMS],
        smin_k: f32,
        hovered: f32,
        press: f32,
    ) {
        let ppp = info.pixels_per_point;
        let screen_w = info.screen_size_px[0] as i32;
        let screen_h = info.screen_size_px[1] as i32;
        let clip = info.clip_rect_in_pixels();
        if screen_w <= 1 || screen_h <= 1 || clip.width_px <= 0 || clip.height_px <= 0 {
            return;
        }

        let is_gpu_backdrop = smin_k < -40.0;
        let is_lyric_blur = !is_gpu_backdrop && smin_k < -0.1;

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

        unsafe {
            let mut copy_x = 0i32;
            let mut copy_y = 0i32;
            let mut copy_w = 1i32;
            let mut copy_h = 1i32;
            let mut blur_w = 1i32;
            let mut blur_h = 1i32;

            if !is_gpu_backdrop {
                let pad = (64.0 * ppp).ceil() as i32;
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

                if is_lyric_blur {
                    blur_w = ((copy_w + 1) / 2).max(1);
                    blur_h = ((copy_h + 1) / 2).max(1);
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

                    // Pass 1: Downsample backdrop_tex -> blur_tex_a
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_a));
                    gl.use_program(Some(self.blur_down_prog));
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.backdrop_tex));
                    if let Some(l) = &self.bd_tex { gl.uniform_1_i32(Some(l), 0); }
                    if let Some(l) = &self.bd_dst_size { gl.uniform_2_f32(Some(l), blur_w as f32, blur_h as f32); }
                    if let Some(l) = &self.bd_src_uv_max { gl.uniform_2_f32(Some(l), src_uv_max[0], src_uv_max[1]); }
                    if let Some(l) = &self.bd_inv_src { gl.uniform_2_f32(Some(l), 1.0 / self.tex_w as f32, 1.0 / self.tex_h as f32); }
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                    // Pass 2: Horizontal 9-tap separable blur_tex_a -> blur_tex_b
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_b));
                    gl.use_program(Some(self.blur_hv_prog));
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.blur_tex_a));
                    if let Some(l) = &self.hv_tex { gl.uniform_1_i32(Some(l), 0); }
                    if let Some(l) = &self.hv_dst_size { gl.uniform_2_f32(Some(l), blur_w as f32, blur_h as f32); }
                    if let Some(l) = &self.hv_uv_max { gl.uniform_2_f32(Some(l), blur_uv_max[0], blur_uv_max[1]); }
                    if let Some(l) = &self.hv_dir { gl.uniform_2_f32(Some(l), 1.0 / self.blur_cap_w as f32, 0.0); }
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                    // Pass 3: Vertical 9-tap separable blur_tex_b -> blur_tex_a
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.blur_fbo_a));
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.blur_tex_b));
                    if let Some(l) = &self.hv_dir { gl.uniform_2_f32(Some(l), 0.0, 1.0 / self.blur_cap_h as f32); }
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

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

            if let Some(loc) = &self.u_tex {
                gl.uniform_1_i32(Some(loc), 0);
            }
            if let Some(loc) = &self.u_blur_tex {
                gl.uniform_1_i32(Some(loc), 1);
            }
            if let Some(loc) = &self.u_copy_origin {
                gl.uniform_2_f32(Some(loc), copy_x as f32, copy_y as f32);
            }
            if let Some(loc) = &self.u_copy_size {
                gl.uniform_2_f32(Some(loc), self.tex_w.max(1) as f32, self.tex_h.max(1) as f32);
            }
            if let Some(loc) = &self.u_copy_used {
                gl.uniform_2_f32(Some(loc), copy_w.max(1) as f32, copy_h.max(1) as f32);
            }
            if let Some(loc) = &self.u_uv_max {
                gl.uniform_2_f32(Some(loc), copy_w as f32 / self.tex_w.max(1) as f32, copy_h as f32 / self.tex_h.max(1) as f32);
            }
            if let Some(loc) = &self.u_blur_uv_max {
                gl.uniform_2_f32(Some(loc), blur_w as f32 / self.blur_cap_w.max(1) as f32, blur_h as f32 / self.blur_cap_h.max(1) as f32);
            }
            if let Some(loc) = &self.u_ppp {
                gl.uniform_1_f32(Some(loc), ppp);
            }
            if let Some(loc) = &self.u_prim_count {
                gl.uniform_1_i32(Some(loc), count as i32);
            }
            if let Some(loc) = &self.u_prims {
                let flat: &[f32] = std::slice::from_raw_parts(gl_prims.as_ptr() as *const f32, MAX_PRIMS * 4);
                gl.uniform_4_f32_slice(Some(loc), flat);
            }
            if let Some(loc) = &self.u_radii {
                gl.uniform_1_f32_slice(Some(loc), &gl_radii);
            }
            if let Some(loc) = &self.u_smin_k {
                gl.uniform_1_f32(Some(loc), smin_k * ppp);
            }
            if let Some(loc) = &self.u_hovered {
                gl.uniform_1_f32(Some(loc), eff_hovered);
            }
            if let Some(loc) = &self.u_press {
                gl.uniform_1_f32(Some(loc), press);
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
