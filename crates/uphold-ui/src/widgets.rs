use egui::epaint::Mesh;
use egui::{pos2, vec2, Color32, FontFamily, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, TextureHandle, Ui, Vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Heart,
    HeartFilled,
    Volume,
    Mute,
    Lyrics,
    Queue,
    Mini,
    Fullscreen,
    Close,
    Home,
    Search,
    Explore,
    Note,
    Clock,
    Mic,
    Disc,
    Folder,
    Transfer,
    Plus,
    Gear,
    ChevronDown,
    Sliders,
    Monitor,
}

#[derive(Clone, Debug)]
pub enum TrackAction {
    PlayNow(uphold_core::models::Track),
    PlayNext(uphold_core::models::Track),
    AddToQueue(uphold_core::models::Track),
    ToggleLike(String),
    ViewArtist(String),
    AddToPlaylist {
        track: uphold_core::models::Track,
        playlist_id: String,
    },
}

fn render_track_menu_items(
    ui: &mut Ui,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    out_action: &mut Option<TrackAction>,
) {
    ui.set_min_width(200.0);
    if ui.button("▶  Play Now").clicked() {
        *out_action = Some(TrackAction::PlayNow(track.clone()));
        ui.close_menu();
    }
    if ui.button("⏭  Play Next").clicked() {
        *out_action = Some(TrackAction::PlayNext(track.clone()));
        ui.close_menu();
    }
    if ui.button("☰  Add to Queue").clicked() {
        *out_action = Some(TrackAction::AddToQueue(track.clone()));
        ui.close_menu();
    }
    ui.separator();
    let like_label = if track.liked { "♥  Remove from Liked" } else { "♡  Add to Liked" };
    if ui.button(like_label).clicked() {
        *out_action = Some(TrackAction::ToggleLike(track.id.clone()));
        ui.close_menu();
    }
    if ui.button("🎤  View Artist").clicked() {
        *out_action = Some(TrackAction::ViewArtist(track.artist.clone()));
        ui.close_menu();
    }
    if !playlists.is_empty() {
        ui.separator();
        ui.label(egui::RichText::new("Add to Playlist").size(11.0).color(Color32::from_gray(160)));
        for pl in playlists {
            if ui.button(format!("＋  {}", pl.title)).clicked() {
                *out_action = Some(TrackAction::AddToPlaylist {
                    track: track.clone(),
                    playlist_id: pl.id.clone(),
                });
                ui.close_menu();
            }
        }
    }
    ui.separator();
    if ui.button("📋  Copy Track Info").clicked() {
        ui.ctx().copy_text(format!("{} - {}", track.artist, track.title));
        ui.close_menu();
    }
}

pub fn track_context_menu(
    resp: &Response,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    out_action: &mut Option<TrackAction>,
) {
    resp.context_menu(|ui| {
        render_track_menu_items(ui, track, playlists, out_action);
    });
}

pub fn button_feedback(
    ui: &Ui,
    resp: &Response,
    center: Pos2,
    max_r: f32,
    ripple_col: Color32,
) -> f32 {
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("btn_prs"), resp.is_pointer_button_down_on(), 0.08);
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("btn_hov"), resp.hovered(), 0.14);
    click_ripple(ui, resp.id.with("btn_rip"), center, max_r, ripple_col, resp.clicked());
    if (press_t > 0.005 && press_t < 0.995) || (hov_t > 0.005 && hov_t < 0.995) {
        ui.ctx().request_repaint();
    }
    1.0 + 0.04 * hov_t - 0.08 * press_t
}

pub fn pill_button(
    ui: &mut Ui,
    _id: egui::Id,
    label: &str,
    min_size: Vec2,
    rounding: f32,
    fill: Color32,
    text_color: Color32,
    ripple_col: Color32,
    bold_text: bool,
    enabled: bool,
) -> Response {
    let font = egui::FontId::new(13.0, if bold_text { semibold() } else { egui::FontFamily::Proportional });
    let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), text_color).size().x);
    let sz = vec2((text_w + 26.0).max(min_size.x), min_size.y);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(sz, sense);
    let fb = if enabled {
        button_feedback(ui, &resp, rect.center(), sz.y.max(28.0), ripple_col)
    } else {
        1.0
    };
    let drect = Rect::from_center_size(rect.center(), rect.size() * fb);
    let bg = if !enabled {
        with_alpha(fill, 95)
    } else if resp.hovered() {
        mix(fill, Color32::WHITE, 0.14)
    } else {
        fill
    };
    let tc = if enabled { text_color } else { with_alpha(text_color, 130) };
    ui.painter().rect_filled(drect, rounding * fb, bg);
    ui.painter().text(
        drect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(13.0 * fb, if bold_text { semibold() } else { egui::FontFamily::Proportional }),
        tc,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[allow(clippy::too_many_arguments)]
pub fn track_dots_button(
    ui: &mut Ui,
    center: Pos2,
    id: egui::Id,
    row_hovered: bool,
    always_visible: bool,
    dim_col: Color32,
    hover_col: Color32,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    out_action: &mut Option<TrackAction>,
) -> bool {
    let rect = Rect::from_center_size(center, vec2(30.0, 30.0));
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let fb_scale = button_feedback(ui, &resp, center, 18.0, hover_col);
    let popup_id = id.with("dots_popup");
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));

    if always_visible || row_hovered || resp.hovered() || is_open {
        if resp.hovered() || is_open {
            ui.painter().circle_filled(center, 14.0 * fb_scale, Color32::from_white_alpha(20));
        }
        let col = if resp.hovered() || is_open { hover_col } else { dim_col };
        for dx in [-4.5_f32, 0.0, 4.5] {
            ui.painter().circle_filled(pos2(center.x + dx * fb_scale, center.y), 1.6 * fb_scale, col);
        }
    }

    let clicked = resp.clicked();
    if clicked {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            render_track_menu_items(ui, track, playlists, out_action);
        },
    );

    clicked
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn paint_uphold_logo(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let cx = rect.center().x;
    let cy = rect.center().y;
    let stroke = Stroke::new((s * 0.085).clamp(1.5, 3.0), color);

    let head_c = pos2(cx - s * 0.14, cy + s * 0.24);
    let head_r = s * 0.17;
    painter.circle_stroke(head_c, head_r, stroke);

    let stem_x = head_c.x + head_r * 0.92;
    let stem_bot = head_c.y;
    let stem_top = cy - s * 0.36;
    painter.line_segment([pos2(stem_x, stem_bot), pos2(stem_x, stem_top)], stroke);

    let arrow_w = s * 0.18;
    let arrow_h = s * 0.16;
    painter.line_segment(
        [pos2(stem_x - arrow_w, stem_top + arrow_h), pos2(stem_x, stem_top)],
        stroke,
    );
    painter.line_segment(
        [pos2(stem_x + arrow_w, stem_top + arrow_h), pos2(stem_x, stem_top)],
        stroke,
    );

    let flag_pts = [
        pos2(stem_x, stem_top + s * 0.16),
        pos2(stem_x + s * 0.18, stem_top + s * 0.22),
        pos2(stem_x + s * 0.26, stem_top + s * 0.36),
        pos2(stem_x + s * 0.20, stem_top + s * 0.48),
    ];
    painter.add(Shape::line(flag_pts.to_vec(), stroke));
}

pub fn install_fonts(ctx: &egui::Context) {
    install_fonts_for_theme(ctx, false);
}

pub fn install_fonts_for_theme(ctx: &egui::Context, pixel: bool) {
    let mut fonts = egui::FontDefinitions::default();
    if pixel {
        fonts.font_data.insert(
            "pixel_reg".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-Regular.ttf")),
        );
        fonts.font_data.insert(
            "pixel_semi".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-SemiBold.ttf")),
        );
        fonts.font_data.insert(
            "pixel_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-Bold.ttf")),
        );
    } else {
        fonts.font_data.insert(
            "jakarta_reg".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf")),
        );
        fonts.font_data.insert(
            "jakarta_semi".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf")),
        );
        fonts.font_data.insert(
            "jakarta_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf")),
        );
    }

    let mut load = |key: &str, file: &str| -> bool {
        match std::fs::read(format!("C:\\Windows\\Fonts\\{}", file)) {
            Ok(bytes) => {
                fonts.font_data.insert(key.to_owned(), egui::FontData::from_owned(bytes));
                true
            }
            Err(_) => false,
        }
    };
    let has_sym = load("segoe_sym", "seguisym.ttf");
    let has_emoji = load("segoe_emoji", "seguiemj.ttf");

    let base: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut fallbacks = Vec::new();
    if has_sym {
        fallbacks.push("segoe_sym".to_owned());
    }
    if has_emoji {
        fallbacks.push("segoe_emoji".to_owned());
    }

    let build = |primary: &str| -> Vec<String> {
        let mut v = vec![primary.to_owned()];
        v.extend(base.iter().cloned());
        v.extend(fallbacks.iter().cloned());
        v
    };

    if pixel {
        fonts.families.insert(FontFamily::Proportional, build("pixel_reg"));
        fonts.families.insert(semibold(), build("pixel_semi"));
        fonts.families.insert(bold(), build("pixel_bold"));
    } else {
        fonts.families.insert(FontFamily::Proportional, build("jakarta_reg"));
        fonts.families.insert(semibold(), build("jakarta_semi"));
        fonts.families.insert(bold(), build("jakarta_bold"));
    }
    ctx.set_fonts(fonts);
}

pub fn radial_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let mut mesh = Mesh::default();
    let segments = 72;
    let rings = 24;
    mesh.colored_vertex(center, color);
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    for ring in 1..=rings {
        let t = ring as f32 / rings as f32;
        let falloff = (1.0 - t * t).powf(2.2);
        let c = Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * falloff) as u8);
        for s in 0..segments {
            let ang = s as f32 / segments as f32 * TAU;
            mesh.colored_vertex(center + vec2(ang.cos(), ang.sin()) * radius * t, c);
        }
    }
    for s in 0..segments {
        let n = (s + 1) % segments;
        mesh.add_triangle(0, 1 + s as u32, 1 + n as u32);
    }
    for ring in 1..rings {
        let inner = 1 + (ring - 1) * segments;
        let outer = 1 + ring * segments;
        for s in 0..segments {
            let n = (s + 1) % segments;
            let (a0, a1) = ((inner + s) as u32, (inner + n) as u32);
            let (b0, b1) = ((outer + s) as u32, (outer + n) as u32);
            mesh.add_triangle(a0, b0, b1);
            mesh.add_triangle(a0, b1, a1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

pub fn horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn rounded_gradient(painter: &Painter, rect: Rect, radius: f32, left: Color32, right: Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.max.x - r, rect.min.y + r), -PI / 2.0),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), PI / 2.0),
        (pos2(rect.min.x + r, rect.min.y + r), PI),
    ];
    let color_at = |x: f32| mix(left, right, ((x - rect.min.x) / rect.width()).clamp(0.0, 1.0));
    let mut mesh = Mesh::default();
    let c = rect.center();
    mesh.colored_vertex(c, color_at(c.x));
    let steps = 10;
    for (center, start) in corners {
        for i in 0..=steps {
            let a = start + (PI / 2.0) * i as f32 / steps as f32;
            let pt = center + vec2(a.cos(), a.sin()) * r;
            mesh.colored_vertex(pt, color_at(pt.x));
        }
    }
    let n = (mesh.vertices.len() - 1) as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn text_fit(painter: &Painter, pos: Pos2, max_w: f32, text: &str, font: egui::FontId, color: Color32) -> f32 {
    let filtered = uphold_core::content_filter::maybe_censor(text);
    let mut s = filtered.as_ref().to_owned();
    let mut galley = painter.layout_no_wrap(s.clone(), font.clone(), color);
    if galley.size().x > max_w {
        let mut chars: Vec<char> = filtered.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            s = chars.iter().collect::<String>().trim_end().to_owned() + "…";
            galley = painter.layout_no_wrap(s.clone(), font.clone(), color);
            if galley.size().x <= max_w {
                break;
            }
        }
    }
    let h = galley.size().y;
    painter.galley(pos, galley, color);
    h
}

pub fn artwork(ui: &Ui, rect: Rect, tex: Option<&TextureHandle>, rounding: f32, placeholder: Color32) {
    match tex {
        Some(t) => {
            let t_sz = t.size_vec2();
            let uv = if t_sz.x > 0.0 && t_sz.y > 0.0 && rect.width() > 0.0 && rect.height() > 0.0 {
                let tex_aspect = t_sz.x / t_sz.y;
                let dst_aspect = rect.width() / rect.height();
                if (tex_aspect - dst_aspect).abs() > 0.01 {
                    if tex_aspect > dst_aspect {
                        let w = dst_aspect / tex_aspect;
                        let x0 = (1.0 - w) * 0.5;
                        Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
                    } else {
                        let h = tex_aspect / dst_aspect;
                        let y0 = (1.0 - h) * 0.5;
                        Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
                    }
                } else {
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
                }
            } else {
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
            };
            egui::Image::new(egui::load::SizedTexture::from_handle(t))
                .uv(uv)
                .rounding(rounding)
                .paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, rounding, placeholder);
            let icon_sz = (rect.width().min(rect.height()) * 0.34).clamp(12.0, 42.0);
            paint_icon(
                ui.painter(),
                Rect::from_center_size(rect.center(), vec2(icon_sz, icon_sz)),
                Icon::Note,
                Color32::from_white_alpha(48),
            );
        }
    }
}

pub fn artwork_collage(
    ui: &Ui,
    rect: Rect,
    textures: &[&TextureHandle],
    rounding: f32,
    placeholder: Color32,
) {
    if textures.is_empty() {
        artwork(ui, rect, None, rounding, placeholder);
        return;
    }
    if textures.len() < 4 {
        artwork(ui, rect, Some(textures[0]), rounding, placeholder);
        return;
    }
    let half_w = (rect.width() - 1.5).max(2.0) * 0.5;
    let half_h = (rect.height() - 1.5).max(2.0) * 0.5;
    let cells = [
        (
            Rect::from_min_size(rect.min, vec2(half_w, half_h)),
            egui::Rounding { nw: rounding, ne: 0.0, sw: 0.0, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x + half_w + 1.5, rect.min.y), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: rounding, sw: 0.0, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x, rect.min.y + half_h + 1.5), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: 0.0, sw: rounding, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x + half_w + 1.5, rect.min.y + half_h + 1.5), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: rounding },
        ),
    ];
    ui.painter().rect_filled(rect, rounding, placeholder);
    for (idx, (cell_r, cell_round)) in cells.iter().enumerate() {
        egui::Image::new(egui::load::SizedTexture::from_handle(textures[idx]))
            .rounding(*cell_round)
            .paint_at(ui, *cell_r);
    }
}

pub fn click_ripple(ui: &Ui, id: egui::Id, center: Pos2, base_r: f32, color: Color32, clicked: bool) {
    let now = ui.input(|i| i.time);
    let key = id.with("ripple_t");
    if clicked {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
    }
    if let Some(t0) = ui.ctx().data_mut(|d| d.get_temp::<f64>(key)) {
        let elapsed = (now - t0) as f32;
        let dur = 0.34;
        if elapsed >= 0.0 && elapsed < dur {
            let p = elapsed / dur;
            let ease = 1.0 - (1.0 - p).powi(3);
            let r = base_r + ease * 14.0;
            let alpha = ((1.0 - p) * 140.0) as u8;
            ui.painter().circle_stroke(center, r, Stroke::new(1.5_f32, with_alpha(color, alpha)));
            ui.ctx().request_repaint();
        }
    }
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, hover: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("ib_hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("ib_prs"), resp.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.08 * hov_t - 0.16 * press_t;
    let col = mix(color, hover, hov_t);
    if hov_t > 0.01 {
        ui.painter().circle_filled(rect.center(), size * 0.5 * scale, Color32::from_white_alpha((16.0 * hov_t) as u8));
    }
    click_ripple(ui, resp.id, rect.center(), size * 0.42, hover, resp.clicked());
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.56 * scale));
    paint_icon(ui.painter(), inner, icon, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn play_button(ui: &mut Ui, size: f32, playing: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("pb_hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("pb_prs"), resp.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.07 * hov_t - 0.14 * press_t;
    ui.painter().circle_filled(rect.center(), size * 0.5 * scale, Color32::WHITE);
    click_ripple(ui, resp.id, rect.center(), size * 0.5, Color32::WHITE, resp.clicked());
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.42 * scale));
    let icon = if playing { Icon::Pause } else { Icon::Play };
    let inner = if playing { inner } else { inner.translate(vec2(size * 0.03 * scale, 0.0)) };
    paint_icon(ui.painter(), inner, icon, Color32::from_rgb(12, 12, 14));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn wavy_seek_bar(ui: &mut Ui, width: f32, frac: f32, fill: Color32, track: Color32, is_playing: bool) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("wsb_hov"), active, 0.14);
    let drag_id = resp.id.with("wsb_drag_f");
    let mut display_f = frac.clamp(0.0, 1.0);
    let mut out = None;
    if resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            let df = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, df));
            display_f = df;
        }
    } else if resp.drag_stopped() {
        let df = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(df) = df {
            out = Some(df);
            display_f = df;
        } else if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            display_f = cf;
        }
    } else if resp.clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            display_f = cf;
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
    }

    let fill_w = width * display_f;
    let cy = rect.center().y;

    // only draw track on unfilled side so it doesn't show behind the wave
    let bg_h = 3.0 + hov_t * 1.2;
    let rem_w = (width - fill_w).max(0.0);
    if rem_w > 1.0 {
        let rem_bar = Rect::from_min_size(pos2(rect.min.x + fill_w, cy - bg_h * 0.5), vec2(rem_w, bg_h));
        ui.painter().rect_filled(rem_bar, bg_h * 0.5, track);
    }

    if fill_w > 1.0 {
        let time = ui.input(|i| i.time) as f32;
        let amp = if is_playing { 2.2 + hov_t * 0.7 } else { 0.5 };
        let phase = if is_playing { time * 1.6 } else { 0.0 };
        let steps = ((fill_w / 3.0).ceil() as usize).clamp(2, 220);
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = rect.min.x + fill_w * t;
            let env = (t * PI).sin().powf(0.35);
            let y = cy + (x * 0.09 - phase).sin() * amp * env;
            pts.push(pos2(x, y));
        }
        let stroke_w = 2.6 + hov_t * 1.0;
        ui.painter().add(Shape::line(pts, Stroke::new(stroke_w, fill)));
    }

    let knob_r = 3.5 + hov_t * 3.0;
    ui.painter().circle_filled(pos2(rect.min.x + fill_w, cy), knob_r, Color32::WHITE);

    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    out
}

pub fn seek_bar(ui: &mut Ui, width: f32, frac: f32, fill: Color32, track: Color32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let drag_id = resp.id.with("sb_drag_f");
    let mut f = frac.clamp(0.0, 1.0);
    let mut out = None;
    if resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            let df = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, df));
            f = df;
        }
    } else if resp.drag_stopped() {
        let df = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(df) = df {
            out = Some(df);
            f = df;
        } else if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            f = cf;
        }
    } else if resp.clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            f = cf;
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
    }

    let h = if active { 6.0 } else { 4.5 };
    let bar = Rect::from_center_size(rect.center(), vec2(width, h));
    ui.painter().rect_filled(bar, h * 0.5, track);
    let filled = Rect::from_min_size(bar.min, vec2(width * f, h));
    ui.painter().rect_filled(filled, h * 0.5, fill);
    if active {
        ui.painter().circle_filled(pos2(bar.min.x + width * f, bar.center().y), 7.5, Color32::WHITE);
    }
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    out
}

pub fn animated_equalizer(painter: &Painter, rect: Rect, color: Color32, is_playing: bool, time: f64) {
    let bars = 4;
    let gap = 2.0_f32;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
    for i in 0..bars {
        let x = rect.min.x + i as f32 * (bar_w + gap);
        let h_frac = if is_playing {
            let speed = 4.5 + i as f64 * 1.8;
            let phase = i as f64 * 1.35;
            ((time * speed + phase).sin().abs() as f32 * 0.75 + 0.25).clamp(0.2, 1.0)
        } else {
            0.25
        };
        let h = rect.height() * h_frac;
        let bar_rect = Rect::from_min_max(pos2(x, rect.max.y - h), pos2(x + bar_w, rect.max.y));
        painter.rect_filled(bar_rect, bar_w * 0.5, color);
    }
}

fn p(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.min.x + r.width() * x, r.min.y + r.height() * y)
}

fn poly(painter: &Painter, r: Rect, pts: &[(f32, f32)], stroke: Stroke) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(r, x, y)).collect();
    painter.add(Shape::line(v, stroke));
}

fn fill(painter: &Painter, r: Rect, pts: &[(f32, f32)], c: Color32) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(r, x, y)).collect();
    painter.add(Shape::convex_polygon(v, c, Stroke::NONE));
}

fn arc(painter: &Painter, center: Pos2, radius: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = 24;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

fn heart_points(r: Rect) -> Vec<Pos2> {
    (0..48)
        .map(|i| {
            let t = i as f32 / 48.0 * TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            pos2(r.center().x + x / 34.0 * r.width(), r.center().y - y / 34.0 * r.height() + r.height() * 0.04)
        })
        .collect()
}

pub fn paint_icon(painter: &Painter, r: Rect, icon: Icon, c: Color32) {
    let w = (r.width() / 11.0).max(1.3);
    let s = Stroke::new(w, c);
    match icon {
        Icon::Play => fill(painter, r, &[(0.18, 0.08), (0.92, 0.5), (0.18, 0.92)], c),
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(r, 0.18, 0.1), p(r, 0.4, 0.9)), w * 0.6, c);
            painter.rect_filled(Rect::from_min_max(p(r, 0.6, 0.1), p(r, 0.82, 0.9)), w * 0.6, c);
        }
        Icon::Next => {
            fill(painter, r, &[(0.12, 0.14), (0.7, 0.5), (0.12, 0.86)], c);
            painter.rect_filled(Rect::from_min_max(p(r, 0.74, 0.14), p(r, 0.88, 0.86)), w * 0.4, c);
        }
        Icon::Prev => {
            fill(painter, r, &[(0.88, 0.14), (0.3, 0.5), (0.88, 0.86)], c);
            painter.rect_filled(Rect::from_min_max(p(r, 0.12, 0.14), p(r, 0.26, 0.86)), w * 0.4, c);
        }
        Icon::Shuffle => {
            poly(painter, r, &[(0.05, 0.28), (0.3, 0.28), (0.66, 0.72), (0.92, 0.72)], s);
            poly(painter, r, &[(0.05, 0.72), (0.3, 0.72), (0.66, 0.28), (0.92, 0.28)], s);
            poly(painter, r, &[(0.8, 0.16), (0.94, 0.28), (0.8, 0.4)], s);
            poly(painter, r, &[(0.8, 0.6), (0.94, 0.72), (0.8, 0.84)], s);
        }
        Icon::Repeat => {
            poly(painter, r, &[(0.1, 0.56), (0.1, 0.3), (0.88, 0.3)], s);
            poly(painter, r, &[(0.76, 0.17), (0.9, 0.3), (0.76, 0.43)], s);
            poly(painter, r, &[(0.9, 0.44), (0.9, 0.7), (0.12, 0.7)], s);
            poly(painter, r, &[(0.24, 0.57), (0.1, 0.7), (0.24, 0.83)], s);
        }
        Icon::Heart => {
            painter.add(Shape::closed_line(heart_points(r), s));
        }
        Icon::HeartFilled => {
            let pts = heart_points(r);
            let mut mesh = Mesh::default();
            mesh.colored_vertex(pos2(r.center().x, r.center().y), c);
            for pt in &pts {
                mesh.colored_vertex(*pt, c);
            }
            let n = pts.len() as u32;
            for i in 0..n {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
            }
            painter.add(Shape::mesh(mesh));
        }
        Icon::Volume | Icon::Mute => {
            painter.rect_filled(Rect::from_min_max(p(r, 0.06, 0.36), p(r, 0.26, 0.64)), 1.0, c);
            fill(painter, r, &[(0.24, 0.36), (0.5, 0.12), (0.5, 0.88), (0.24, 0.64)], c);
            if icon == Icon::Volume {
                let center = p(r, 0.5, 0.5);
                arc(painter, center, r.width() * 0.2, -PI / 3.5, PI / 3.5, s);
                arc(painter, center, r.width() * 0.38, -PI / 3.2, PI / 3.2, s);
            } else {
                poly(painter, r, &[(0.64, 0.34), (0.94, 0.66)], s);
                poly(painter, r, &[(0.94, 0.34), (0.64, 0.66)], s);
            }
        }
        Icon::Lyrics => {
            painter.rect_stroke(Rect::from_min_max(p(r, 0.08, 0.12), p(r, 0.92, 0.76)), w * 1.5, s);
            poly(painter, r, &[(0.28, 0.76), (0.22, 0.94), (0.46, 0.76)], s);
            poly(painter, r, &[(0.26, 0.36), (0.74, 0.36)], s);
            poly(painter, r, &[(0.26, 0.54), (0.58, 0.54)], s);
        }
        Icon::Queue => {
            poly(painter, r, &[(0.08, 0.22), (0.92, 0.22)], s);
            poly(painter, r, &[(0.08, 0.5), (0.92, 0.5)], s);
            poly(painter, r, &[(0.08, 0.78), (0.56, 0.78)], s);
            fill(painter, r, &[(0.7, 0.66), (0.94, 0.8), (0.7, 0.94)], c);
        }
        Icon::Mini => {
            painter.rect_stroke(Rect::from_min_max(p(r, 0.06, 0.14), p(r, 0.94, 0.86)), w, s);
            painter.rect_filled(Rect::from_min_max(p(r, 0.5, 0.5), p(r, 0.84, 0.76)), w * 0.6, c);
        }
        Icon::Monitor => {
            painter.rect_stroke(Rect::from_min_max(p(r, 0.08, 0.12), p(r, 0.92, 0.72)), w, s);
            poly(painter, r, &[(0.5, 0.72), (0.5, 0.88)], s);
            poly(painter, r, &[(0.3, 0.88), (0.7, 0.88)], s);
            poly(painter, r, &[(0.36, 0.42), (0.64, 0.42)], s);
            poly(painter, r, &[(0.54, 0.30), (0.66, 0.42), (0.54, 0.54)], s);
        }
        Icon::Fullscreen => {
            poly(painter, r, &[(0.08, 0.36), (0.08, 0.08), (0.36, 0.08)], s);
            poly(painter, r, &[(0.64, 0.08), (0.92, 0.08), (0.92, 0.36)], s);
            poly(painter, r, &[(0.92, 0.64), (0.92, 0.92), (0.64, 0.92)], s);
            poly(painter, r, &[(0.36, 0.92), (0.08, 0.92), (0.08, 0.64)], s);
        }
        Icon::Close => {
            poly(painter, r, &[(0.15, 0.15), (0.85, 0.85)], s);
            poly(painter, r, &[(0.85, 0.15), (0.15, 0.85)], s);
        }
        Icon::ChevronDown => poly(painter, r, &[(0.18, 0.36), (0.5, 0.68), (0.82, 0.36)], s),
        Icon::Sliders => {
            poly(painter, r, &[(0.2, 0.14), (0.2, 0.86)], s);
            poly(painter, r, &[(0.5, 0.14), (0.5, 0.86)], s);
            poly(painter, r, &[(0.8, 0.14), (0.8, 0.86)], s);
            painter.circle_filled(p(r, 0.2, 0.34), w * 1.1, c);
            painter.circle_filled(p(r, 0.5, 0.68), w * 1.1, c);
            painter.circle_filled(p(r, 0.8, 0.42), w * 1.1, c);
        }
        Icon::Home => {
            poly(painter, r, &[(0.1, 0.46), (0.5, 0.1), (0.9, 0.46)], s);
            poly(painter, r, &[(0.2, 0.38), (0.2, 0.9), (0.4, 0.9), (0.4, 0.64), (0.6, 0.64), (0.6, 0.9), (0.8, 0.9), (0.8, 0.38)], s);
        }
        Icon::Search => {
            painter.circle_stroke(p(r, 0.42, 0.42), r.width() * 0.3, s);
            poly(painter, r, &[(0.64, 0.64), (0.92, 0.92)], s);
        }
        Icon::Explore => {
            painter.circle_stroke(r.center(), r.width() * 0.44, s);
            fill(painter, r, &[(0.66, 0.34), (0.56, 0.56), (0.34, 0.66), (0.44, 0.44)], c);
        }
        Icon::Note => {
            painter.circle_filled(p(r, 0.3, 0.76), r.width() * 0.15, c);
            poly(painter, r, &[(0.44, 0.76), (0.44, 0.1), (0.82, 0.24)], s);
        }
        Icon::Clock => {
            painter.circle_stroke(r.center(), r.width() * 0.44, s);
            poly(painter, r, &[(0.5, 0.24), (0.5, 0.5), (0.7, 0.62)], s);
        }
        Icon::Mic => {
            painter.rect_stroke(Rect::from_min_max(p(r, 0.34, 0.06), p(r, 0.66, 0.6)), r.width() * 0.16, s);
            arc(painter, p(r, 0.5, 0.44), r.width() * 0.3, 0.0, PI, s);
            poly(painter, r, &[(0.5, 0.74), (0.5, 0.94)], s);
        }
        Icon::Disc => {
            painter.circle_stroke(r.center(), r.width() * 0.44, s);
            painter.circle_filled(r.center(), r.width() * 0.1, c);
        }
        Icon::Folder => {
            poly(painter, r, &[(0.06, 0.84), (0.06, 0.16), (0.38, 0.16), (0.48, 0.28), (0.94, 0.28), (0.94, 0.84), (0.06, 0.84)], s);
        }
        Icon::Transfer => {
            poly(painter, r, &[(0.1, 0.32), (0.86, 0.32)], s);
            poly(painter, r, &[(0.7, 0.16), (0.88, 0.32), (0.7, 0.48)], s);
            poly(painter, r, &[(0.9, 0.68), (0.14, 0.68)], s);
            poly(painter, r, &[(0.3, 0.52), (0.12, 0.68), (0.3, 0.84)], s);
        }
        Icon::Plus => {
            poly(painter, r, &[(0.5, 0.12), (0.5, 0.88)], s);
            poly(painter, r, &[(0.12, 0.5), (0.88, 0.5)], s);
        }
        Icon::Gear => {
            painter.circle_stroke(r.center(), r.width() * 0.28, s);
            painter.circle_filled(r.center(), r.width() * 0.08, c);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([r.center() + d * r.width() * 0.32, r.center() + d * r.width() * 0.46], Stroke::new(w * 1.4, c));
            }
        }
    }
}

fn ease_quint(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn render_visualizer_loader(
    painter: &egui::Painter,
    center: Pos2,
    accent: Color32,
    time: f64,
    scale: f32,
) {
    let cycle_secs = 3.6_f64;
    let t = ((time % cycle_secs) / cycle_secs) as f32;

    let line_morph = if t < 0.22 {
        0.0
    } else if t < 0.40 {
        ease_quint((t - 0.22) / 0.18)
    } else if t < 0.80 {
        1.0
    } else {
        1.0 - ease_quint((t - 0.80) / 0.20)
    };

    let beat_env = if (0.40..0.80).contains(&t) {
        let local = (t - 0.40) / 0.40;
        let beat_idx_f = local * 3.0;
        let sub = beat_idx_f.fract();
        let pulse = (sub * std::f32::consts::PI).sin().powf(1.6);
        let beat_scale = match beat_idx_f.floor() as i32 {
            0 => 0.85,
            1 => 1.15,
            _ => 0.95,
        };
        pulse * beat_scale
    } else {
        0.0
    };

    let n = 48usize;
    let radius = 24.0_f32 * scale;
    let half_w = 68.0_f32 * scale;
    let spin = (time as f32) * 3.4;

    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let angle = -std::f32::consts::FRAC_PI_2 + u * TAU + spin * (1.0 - line_morph);
        let cx = center.x + radius * angle.cos();
        let cy = center.y + radius * angle.sin();

        let sx = u * 2.0 - 1.0;
        let lx = center.x + sx * half_w;
        let window = (-sx * sx * 4.5).exp();
        let wave = (sx * 11.0 - (time as f32) * 9.0).cos() * 0.65
            + (sx * 21.0 + (time as f32) * 12.0).sin() * 0.35;
        let amp = 22.0 * scale * beat_env * window * wave;
        let ly = center.y + amp * line_morph;

        let px = cx + (lx - cx) * line_morph;
        let py = cy + (ly - cy) * line_morph;
        pts.push(pos2(px, py));
    }

    let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
    let core = Color32::from_rgb(236, 233, 254);

    if line_morph < 0.99 {
        let ring_alpha = ((1.0 - line_morph) * 36.0) as u8;
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(2.0_f32 * scale, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), ring_alpha)),
        );
    }

    painter.add(egui::Shape::line(pts.clone(), Stroke::new(6.5_f32 * scale, glow)));
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.8_f32 * scale, accent)));
    painter.add(egui::Shape::line(pts, Stroke::new(1.3_f32 * scale, core)));

    if line_morph < 0.35 {
        let head_angle = -std::f32::consts::FRAC_PI_2 + spin;
        let hx = center.x + radius * head_angle.cos();
        let hy = center.y + radius * head_angle.sin();
        let dot_a = ((1.0 - line_morph / 0.35) * 255.0) as u8;
        painter.circle_filled(
            pos2(hx, hy),
            3.6 * scale,
            Color32::from_rgba_unmultiplied(245, 243, 255, dot_a),
        );
    }
}

fn rounded_rect_sample(rect: Rect, rounding: f32, u: f32) -> (Pos2, Vec2) {
    let rad = rounding.min(rect.width() * 0.5).min(rect.height() * 0.5).max(1.0);
    let hw = (rect.width() - 2.0 * rad).max(0.0);
    let hh = (rect.height() - 2.0 * rad).max(0.0);
    let arc = std::f32::consts::FRAC_PI_2 * rad;
    let perim = (2.0 * (hw + hh) + 4.0 * arc).max(1.0);
    let mut d = u.rem_euclid(1.0) * perim;

    if d < hw {
        return (pos2(rect.min.x + rad + d, rect.min.y), vec2(0.0, -1.0));
    }
    d -= hw;
    if d < arc {
        let a = -std::f32::consts::FRAC_PI_2 + d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.max.x - rad, rect.min.y + rad) + n * rad, n);
    }
    d -= arc;
    if d < hh {
        return (pos2(rect.max.x, rect.min.y + rad + d), vec2(1.0, 0.0));
    }
    d -= hh;
    if d < arc {
        let a = d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.max.x - rad, rect.max.y - rad) + n * rad, n);
    }
    d -= arc;
    if d < hw {
        return (pos2(rect.max.x - rad - d, rect.max.y), vec2(0.0, 1.0));
    }
    d -= hw;
    if d < arc {
        let a = std::f32::consts::FRAC_PI_2 + d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.min.x + rad, rect.max.y - rad) + n * rad, n);
    }
    d -= arc;
    if d < hh {
        return (pos2(rect.min.x, rect.max.y - rad - d), vec2(-1.0, 0.0));
    }
    d -= hh;
    let a = std::f32::consts::PI + (d / rad).min(std::f32::consts::FRAC_PI_2);
    let n = vec2(a.cos(), a.sin());
    (pos2(rect.min.x + rad, rect.min.y + rad) + n * rad, n)
}

pub fn cover_equalizer_halo(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    accent: Color32,
    spectrum: &[f32],
    is_playing: bool,
    _time: f64,
) {
    let min_dim = rect.width().min(rect.height());
    let bass = if spectrum.is_empty() || !is_playing {
        0.0
    } else {
        let n = spectrum.len().min(5);
        spectrum[..n].iter().sum::<f32>() / n as f32
    };

    let lum = (0.2126 * accent.r() as f32 + 0.7152 * accent.g() as f32 + 0.0722 * accent.b() as f32) / 255.0;
    let bright_outline = if lum < 0.62 {
        mix(accent, Color32::WHITE, ((0.64 - lum) * 1.15).clamp(0.28, 0.58))
    } else {
        mix(accent, Color32::WHITE, 0.22)
    };

    let scale = (min_dim / 220.0).clamp(0.26, 1.15);
    let gap = 1.4 + 1.4 * scale;
    let max_disp = 17.0 * scale;
    let ring_rect = rect.expand(gap);
    let ring_rounding = rounding + gap;
    let sample_count: usize = if min_dim < 90.0 { 64 } else { 112 };
    let half = sample_count / 2;
    let mut raw_amps = vec![0.0_f32; sample_count];

    if is_playing && !spectrum.is_empty() {
        let last_band = spectrum.len() - 1;
        for (i, slot) in raw_amps.iter_mut().enumerate() {
            let mir = if i < half { i } else { sample_count - 1 - i };
            let band_t = mir as f32 / (half.max(1) as f32);
            let f_idx = band_t * last_band as f32;
            let lo = (f_idx.floor() as usize).min(last_band);
            let hi = (lo + 1).min(last_band);
            let frac = f_idx - lo as f32;
            let val = spectrum[lo] + (spectrum[hi] - spectrum[lo]) * frac;
            let tilt = 1.0 + band_t * 0.65;
            *slot = (val * tilt).clamp(0.0, 1.0);
        }
    }

    let mut pts = Vec::with_capacity(sample_count);
    let mut avg_amp = 0.0_f32;
    for i in 0..sample_count {
        let prev = raw_amps[(i + sample_count - 1) % sample_count];
        let curr = raw_amps[i];
        let next = raw_amps[(i + 1) % sample_count];
        let smooth_amp = prev * 0.25 + curr * 0.5 + next * 0.25;
        avg_amp += smooth_amp;

        let u = i as f32 / sample_count as f32;
        let (p, n) = rounded_rect_sample(ring_rect, ring_rounding, u);
        let corner_t = (n.x.abs() * n.y.abs() * 2.0).clamp(0.0, 1.0);
        let corner_damp = 1.0 - corner_t * 0.25;
        let disp = if is_playing {
            scale + smooth_amp * max_disp * corner_damp
        } else {
            scale
        };
        pts.push(p + n * disp);
    }
    avg_amp /= sample_count as f32;

    let glow_w = (6.0 * scale).max(2.6);
    let core_w = (2.2 * scale).max(1.4);
    let base_w = (1.2 * scale).max(0.9);

    let (glow_a, core_a, base_a) = if is_playing {
        (
            (32.0 + (avg_amp + bass) * 58.0).clamp(28.0, 115.0) as u8,
            (135.0 + (avg_amp + bass) * 95.0).clamp(130.0, 240.0) as u8,
            95_u8,
        )
    } else {
        (32_u8, 145_u8, 72_u8)
    };
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(glow_w, with_alpha(accent, glow_a))));
    painter.add(Shape::closed_line(pts, Stroke::new(core_w, with_alpha(bright_outline, core_a))));
    painter.rect_stroke(
        ring_rect,
        ring_rounding,
        Stroke::new(base_w, with_alpha(bright_outline, base_a)),
    );
}

pub fn paint_liquid_backdrop(painter: &egui::Painter, rect: Rect, time: f64) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(8, 12, 26));
    let t = time as f32 * 0.22;
    let w = rect.width().max(320.0);
    let h = rect.height().max(480.0);
    let max_d = w.max(h);

    let c1 = pos2(rect.min.x + w * (0.16 + 0.05 * t.sin()), rect.min.y + h * (0.15 + 0.04 * (t * 0.8).cos()));
    let c2 = pos2(rect.min.x + w * (0.85 + 0.04 * (t * 1.1).cos()), rect.min.y + h * (0.28 + 0.05 * t.sin()));
    let c3 = pos2(rect.min.x + w * (0.24 + 0.05 * (t * 0.9).cos()), rect.min.y + h * (0.68 + 0.04 * (t * 1.2).sin()));
    let c4 = pos2(rect.min.x + w * (0.80 + 0.04 * t.sin()), rect.min.y + h * (0.82 + 0.04 * (t * 0.7).cos()));
    let c5 = pos2(rect.min.x + w * (0.50 + 0.04 * (t * 0.6).cos()), rect.min.y + h * (0.45 + 0.04 * t.sin()));

    let clipped = painter.with_clip_rect(rect);
    radial_glow(&clipped, c1, max_d * 0.48, Color32::from_rgba_unmultiplied(34, 185, 250, 44));
    radial_glow(&clipped, c2, max_d * 0.45, Color32::from_rgba_unmultiplied(147, 92, 248, 42));
    radial_glow(&clipped, c3, max_d * 0.46, Color32::from_rgba_unmultiplied(236, 72, 160, 34));
    radial_glow(&clipped, c4, max_d * 0.42, Color32::from_rgba_unmultiplied(59, 140, 248, 38));
    radial_glow(&clipped, c5, max_d * 0.40, Color32::from_rgba_unmultiplied(56, 189, 248, 22));
}

pub fn glass_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    hovered: bool,
    is_liquid: bool,
    bg_fallback: Color32,
    border_fallback: Color32,
) {
    if !is_liquid {
        painter.rect_filled(rect, radius, bg_fallback);
        if border_fallback.a() > 0 {
            painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, border_fallback));
        }
        return;
    }

    crate::liquid_glass::paint_liquid_group(
        painter,
        rect,
        &[crate::liquid_glass::GlassPrim::rounded(rect, radius)],
        0.0,
        hovered,
        0.0,
    );
}
