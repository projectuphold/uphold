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

thread_local! {
    static GL_RENDERER: RefCell<Option<Option<LiquidGlassGl>>> = const { RefCell::new(None) };
}

struct LiquidGlassGl {
    program: glow::Program,
    vao: glow::VertexArray,
    _vbo: glow::Buffer,
    backdrop_tex: glow::Texture,
    tex_w: i32,
    tex_h: i32,
    u_copy_origin: Option<glow::UniformLocation>,
    u_copy_size: Option<glow::UniformLocation>,
    u_uv_max: Option<glow::UniformLocation>,
    u_ppp: Option<glow::UniformLocation>,
    u_prim_count: Option<glow::UniformLocation>,
    u_prims: Option<glow::UniformLocation>,
    u_radii: Option<glow::UniformLocation>,
    u_smin_k: Option<glow::UniformLocation>,
    u_hovered: Option<glow::UniformLocation>,
    u_press: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
}

const VERT_BODY: &str = r#"
layout(location = 0) in vec2 a_pos;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const FRAG_BODY: &str = r#"
uniform sampler2D u_tex;
uniform vec2 u_copy_origin;
uniform vec2 u_copy_size;
uniform vec2 u_uv_max;
uniform float u_ppp;
uniform int u_prim_count;
uniform vec4 u_prims[8];
uniform float u_radii[8];
uniform float u_smin_k;
uniform float u_hovered;
uniform float u_press;

out vec4 o_color;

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
    vec3 acc = vec3(0.0);
    const float GOLDEN = 2.39996323;
    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));
    for (int i = 0; i < 8; i++) {
        float fi = float(i);
        float r = sqrt((fi + 0.5) / 8.0) * blur_px;
        float a = fi * GOLDEN;
        vec2 offset = vec2(cos(a), sin(a)) * r * px_to_uv;
        vec2 uv = clamp(base_uv + offset, vec2(0.002), max(u_uv_max - vec2(0.002), vec2(0.004)));
        acc += texture(u_tex, uv).rgb;
    }
    return acc / 8.0;
}

void main() {
    vec2 p = gl_FragCoord.xy;
    float d = map_sdf(p);

    if (d > 14.0 * u_ppp) {
        discard;
    }

    if (d > 0.0) {
        float sh = exp(-d / (5.2 * u_ppp)) * (0.28 + 0.08 * u_hovered);
        o_color = vec4(0.0, 0.0, 0.05, sh);
        return;
    }

    float bezel = 13.0 * u_ppp;
    float edge = clamp(-d / bezel, 0.0, 1.0);
    float rim_curve = 1.0 - edge;
    float slope = rim_curve / max(sqrt(max(1.0 - rim_curve * rim_curve, 0.04)), 0.2);
    slope = clamp(slope, 0.0, 2.2);

    float eps = max(1.0, u_ppp);
    vec2 grad = vec2(
        map_sdf(p + vec2(eps, 0.0)) - map_sdf(p - vec2(eps, 0.0)),
        map_sdf(p + vec2(0.0, eps)) - map_sdf(p - vec2(0.0, eps))
    );
    float glen = length(grad);
    vec2 n2 = (glen > 1e-4) ? (grad / glen) : vec2(0.0);

    vec3 N = normalize(vec3(-n2 * slope * 0.85, 1.0));
    vec3 I = vec3(0.0, 0.0, -1.0);

    vec2 r_ref = refract(I, N, 1.0 / 1.48).xy;
    vec2 g_ref = refract(I, N, 1.0 / 1.50).xy;
    vec2 b_ref = refract(I, N, 1.0 / 1.52).xy;

    float disp_px = (14.0 + 6.0 * u_press) * u_ppp;
    vec2 base_uv = (p - u_copy_origin) / max(u_copy_size, vec2(1.0));
    vec2 px_to_uv = 1.0 / max(u_copy_size, vec2(1.0));

    float blur_px = (4.5 + 3.5 * rim_curve) * u_ppp;
    vec3 refracted = sample_spiral_blur(base_uv + g_ref * disp_px * px_to_uv, blur_px);
    if (rim_curve > 0.02) {
        vec2 uv_lim = max(u_uv_max - vec2(0.002), vec2(0.004));
        vec2 r_uv = clamp(base_uv + r_ref * disp_px * px_to_uv, vec2(0.002), uv_lim);
        vec2 b_uv = clamp(base_uv + b_ref * disp_px * px_to_uv, vec2(0.002), uv_lim);
        refracted.r = mix(refracted.r, texture(u_tex, r_uv).r, 0.55);
        refracted.b = mix(refracted.b, texture(u_tex, b_uv).b, 0.55);
    }

    float lum = dot(refracted, vec3(0.2126, 0.7152, 0.0722));
    vec3 dark_tint = vec3(0.14, 0.22, 0.38);
    vec3 light_tint = vec3(0.05, 0.07, 0.14);
    float adaptive_amt = mix(0.16, 0.34, smoothstep(0.35, 0.80, lum));
    vec3 glass_col = mix(refracted, mix(dark_tint, light_tint, smoothstep(0.25, 0.75, lum)), adaptive_amt);

    float fresnel = pow(1.0 - max(dot(-I, N), 0.0), 4.0);
    float key_light = pow(max(dot(N.xy, normalize(vec2(-0.65, 0.76))), 0.0), 2.5);
    float bot_light = pow(max(dot(N.xy, normalize(vec2(0.65, -0.76))), 0.0), 3.0);

    vec3 rim_spec = vec3(0.88, 0.96, 1.0) * (fresnel * 0.75 + key_light * rim_curve * (0.42 + 0.18 * u_hovered));
    vec3 bot_spec = vec3(0.82, 0.74, 1.0) * (bot_light * rim_curve * 0.22);
    vec3 center_sheen = vec3(0.80, 0.90, 1.0) * (0.04 + 0.05 * u_hovered + 0.05 * max(u_press, 0.0));

    vec3 final_rgb = glass_col + rim_spec + bot_spec + center_sheen;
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

        unsafe {
            let program = gl.create_program().ok()?;
            let vs = compile_shader(gl, glow::VERTEX_SHADER, &vs_src)?;
            let fs = compile_shader(gl, glow::FRAGMENT_SHADER, &fs_src)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            if !linked {
                log::error!("LiquidGlass link error: {}", gl.get_program_info_log(program));
            }
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !linked {
                gl.delete_program(program);
                return None;
            }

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

            let backdrop_tex = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(backdrop_tex));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);

            Some(Self {
                u_copy_origin: gl.get_uniform_location(program, "u_copy_origin"),
                u_copy_size: gl.get_uniform_location(program, "u_copy_size"),
                u_uv_max: gl.get_uniform_location(program, "u_uv_max"),
                u_ppp: gl.get_uniform_location(program, "u_ppp"),
                u_prim_count: gl.get_uniform_location(program, "u_prim_count"),
                u_prims: gl.get_uniform_location(program, "u_prims"),
                u_radii: gl.get_uniform_location(program, "u_radii"),
                u_smin_k: gl.get_uniform_location(program, "u_smin_k"),
                u_hovered: gl.get_uniform_location(program, "u_hovered"),
                u_press: gl.get_uniform_location(program, "u_press"),
                u_tex: gl.get_uniform_location(program, "u_tex"),
                program,
                vao,
                _vbo: vbo,
                backdrop_tex,
                tex_w: 0,
                tex_h: 0,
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

        let pad = (28.0 * ppp).ceil() as i32;
        let copy_x = (clip.left_px - pad).max(0);
        let copy_y = (clip.from_bottom_px - pad).max(0);
        let copy_r = (clip.left_px + clip.width_px + pad).min(screen_w);
        let copy_t = (clip.from_bottom_px + clip.height_px + pad).min(screen_h);
        let copy_w = (copy_r - copy_x).max(1);
        let copy_h = (copy_t - copy_y).max(1);

        let mut gl_prims = [[0.0_f32; 4]; MAX_PRIMS];
        let mut gl_radii = [0.0_f32; MAX_PRIMS];
        for i in 0..count {
            gl_prims[i][0] = prims[i][0] * ppp;
            gl_prims[i][1] = screen_h as f32 - prims[i][1] * ppp;
            gl_prims[i][2] = prims[i][2] * ppp;
            gl_prims[i][3] = prims[i][3] * ppp;
            gl_radii[i] = radii[i] * ppp;
        }

        unsafe {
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

            gl.use_program(Some(self.program));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);

            if let Some(loc) = &self.u_tex {
                gl.uniform_1_i32(Some(loc), 0);
            }
            if let Some(loc) = &self.u_copy_origin {
                gl.uniform_2_f32(Some(loc), copy_x as f32, copy_y as f32);
            }
            if let Some(loc) = &self.u_copy_size {
                gl.uniform_2_f32(Some(loc), self.tex_w as f32, self.tex_h as f32);
            }
            if let Some(loc) = &self.u_uv_max {
                gl.uniform_2_f32(Some(loc), copy_w as f32 / self.tex_w as f32, copy_h as f32 / self.tex_h as f32);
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
                gl.uniform_1_f32(Some(loc), hovered);
            }
            if let Some(loc) = &self.u_press {
                gl.uniform_1_f32(Some(loc), press);
            }

            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

            gl.bind_vertex_array(None);
            gl.use_program(None);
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
