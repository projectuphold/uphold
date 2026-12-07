use egui::{pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Response, Sense, Stroke, TextureHandle, Ui};
use uphold_core::models::{Playlist, Track};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::theme::ThemePalette;
use crate::widgets;

pub const PAD_X: f32 = 20.0;
pub const DOCK_H: f32 = 58.0;
pub const MINI_H: f32 = 60.0;
pub const DOCK_INSET_X: f32 = 18.0;
pub const DOCK_BOTTOM_GAP: f32 = 10.0;
pub const MINI_DOCK_GAP: f32 = 8.0;
pub const TOUCH_MIN: f32 = 44.0;

pub fn top_safe_inset() -> f32 {
    #[cfg(target_os = "android")]
    {
        38.0
    }
    #[cfg(not(target_os = "android"))]
    {
        12.0
    }
}

pub fn bottom_safe_inset() -> f32 {
    #[cfg(target_os = "android")]
    {
        56.0
    }
    #[cfg(not(target_os = "android"))]
    {
        14.0
    }
}

pub fn bottom_content_clearance(has_mini_player: bool) -> f32 {
    bottom_safe_inset()
        + DOCK_BOTTOM_GAP
        + DOCK_H
        + if has_mini_player {
            MINI_DOCK_GAP + MINI_H + 22.0
        } else {
            24.0
        }
}

#[derive(Clone, Copy)]
pub struct MobileTheme {
    pub is_light: bool,
    pub is_liquid: bool,
    pub is_apple: bool,
    pub animations: bool,
    pub canvas: Color32,
    pub bg_surface: Color32,
    pub surface_1: Color32,
    pub surface_2: Color32,
    pub surface_elevated: Color32,
    pub surface_pressed: Color32,
    pub hairline: Color32,
    pub border_subtle: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub scrim: Color32,
}

impl MobileTheme {
    pub fn from_palette(p: &ThemePalette, animations: bool) -> Self {
        let bg_lum = (0.299 * p.bg_base.r() as f32
            + 0.587 * p.bg_base.g() as f32
            + 0.114 * p.bg_base.b() as f32)
            / 255.0;
        let is_light = bg_lum > 0.55;

        let acc_lum = (0.299 * p.accent.r() as f32
            + 0.587 * p.accent.g() as f32
            + 0.114 * p.accent.b() as f32)
            / 255.0;
        let on_accent = if acc_lum > 0.62 {
            Color32::from_rgb(14, 14, 18)
        } else {
            Color32::WHITE
        };

        let surface_1 = if p.is_liquid {
            Color32::from_rgba_unmultiplied(20, 30, 56, 118)
        } else if p.is_apple {
            p.bg_card
        } else if is_light {
            widgets::mix(p.bg_base, Color32::BLACK, 0.045)
        } else {
            p.bg_surface
        };
        let surface_2 = if p.is_liquid {
            Color32::from_rgba_unmultiplied(30, 44, 80, 146)
        } else if is_light {
            widgets::mix(p.bg_base, Color32::BLACK, 0.085)
        } else {
            p.bg_card
        };
        let surface_elevated = if p.is_liquid {
            Color32::from_rgba_unmultiplied(22, 32, 60, 210)
        } else if is_light {
            Color32::from_rgb(252, 252, 254)
        } else {
            widgets::mix(p.bg_card, Color32::WHITE, 0.06)
        };
        let surface_pressed = if is_light {
            widgets::mix(p.bg_base, Color32::BLACK, 0.14)
        } else {
            p.bg_hover
        };
        let hairline = if is_light {
            Color32::from_rgba_unmultiplied(0, 0, 0, 18)
        } else {
            p.border
        };
        let border_subtle = if p.is_liquid {
            Color32::from_rgba_unmultiplied(255, 255, 255, 58)
        } else if is_light {
            Color32::from_rgba_unmultiplied(0, 0, 0, 28)
        } else {
            p.border_light
        };

        Self {
            is_light,
            is_liquid: p.is_liquid,
            is_apple: p.is_apple,
            animations,
            canvas: p.bg_base,
            bg_surface: p.bg_surface,
            surface_1,
            surface_2,
            surface_elevated,
            surface_pressed,
            hairline,
            border_subtle,
            text_primary: p.text_primary,
            text_secondary: p.text_secondary,
            text_muted: p.text_dim,
            accent: p.accent,
            accent_soft: widgets::with_alpha(p.accent, if is_light { 24 } else { 36 }),
            on_accent,
            danger: Color32::from_rgb(239, 68, 68),
            scrim: Color32::from_rgba_unmultiplied(0, 0, 0, if is_light { 112 } else { 172 }),
        }
    }

    pub fn dock_bg(&self) -> Color32 {
        if self.is_liquid {
            Color32::from_rgba_unmultiplied(14, 22, 46, 130)
        } else if self.is_light {
            Color32::from_rgb(245, 245, 248)
        } else {
            widgets::mix(self.bg_surface, Color32::WHITE, 0.06)
        }
    }

    pub fn anim_time(&self, secs: f32) -> f32 {
        if self.animations {
            secs
        } else {
            0.001
        }
    }
}

pub fn request_track_covers(ctx: &egui::Context, mut tracks: Vec<Track>) {
    if tracks.is_empty() {
        return;
    }
    let key = Id::new("uphold_visible_cover_tracks");
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<Track>>(key).append(&mut tracks);
    });
}

pub fn format_time(secs: f64) -> String {
    let s = secs.max(0.0).floor() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn paint_vertical_gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::epaint::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    p.add(egui::Shape::mesh(mesh));
}

pub fn paint_rounded_vertical_gradient(
    p: &egui::Painter,
    rect: Rect,
    top_r: f32,
    bot_r: f32,
    top: Color32,
    bottom: Color32,
) {
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let hw = rect.width() * 0.5;
    let hh = rect.height() * 0.5;
    let tr = top_r.clamp(0.0, hw.min(hh));
    let br = bot_r.clamp(0.0, hw.min(hh));
    if tr < 0.5 && br < 0.5 {
        paint_vertical_gradient(p, rect, top, bottom);
        return;
    }

    let h = rect.height().max(1.0);
    let mut ring = Vec::with_capacity(40);
    let mut push_arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32| {
        if r < 0.5 {
            ring.push(pos2(cx, cy));
            return;
        }
        let steps = 8usize;
        for s in 0..=steps {
            let a = a0 + (a1 - a0) * (s as f32 / steps as f32);
            ring.push(pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    };
    let pi = std::f32::consts::PI;
    let fpi2 = std::f32::consts::FRAC_PI_2;
    push_arc(rect.min.x + tr, rect.min.y + tr, tr, pi, 3.0 * fpi2);
    push_arc(rect.max.x - tr, rect.min.y + tr, tr, 3.0 * fpi2, std::f32::consts::TAU);
    push_arc(rect.max.x - br, rect.max.y - br, br, 0.0, fpi2);
    push_arc(rect.min.x + br, rect.max.y - br, br, fpi2, pi);

    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.center(), widgets::mix(top, bottom, 0.5));
    for pt in &ring {
        let frac = ((pt.y - rect.min.y) / h).clamp(0.0, 1.0);
        mesh.colored_vertex(*pt, widgets::mix(top, bottom, frac));
    }
    let n = ring.len() as u32;
    for i in 0..n {
        let next = if i + 1 < n { i + 2 } else { 1 };
        mesh.add_triangle(0, i + 1, next);
    }
    p.add(egui::Shape::mesh(mesh));
}

pub fn paint_gliding_glass_pill(
    p: &egui::Painter,
    rect: Rect,
    t: &MobileTheme,
    stretch_amt: f32,
) {
    let r = (rect.height() * 0.5).min(rect.width() * 0.5).max(4.0);
    let m = stretch_amt.clamp(0.0, 1.0);
    if t.is_liquid {
        if m > 0.04 {
            p.rect_filled(
                rect.translate(vec2(0.0, 3.0)),
                r + 2.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (95.0 * m) as u8),
            );
            crate::liquid_glass::paint_liquid_group(
                p,
                rect,
                &[crate::liquid_glass::GlassPrim::pill(rect)],
                0.0,
                true,
                m,
            );
            p.rect_filled(rect, r, Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * m) as u8));
            let inner_top = rect.shrink(1.6).translate(vec2(0.0, -0.4));
            let inner_bot = rect.shrink(1.6).translate(vec2(0.0, 0.4));
            p.rect_stroke(
                inner_top,
                (r - 1.6).max(2.0),
                Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(92, 224, 255, (140.0 * m) as u8)),
            );
            p.rect_stroke(
                inner_bot,
                (r - 1.6).max(2.0),
                Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(255, 175, 115, (115.0 * m) as u8)),
            );
            p.rect_stroke(
                rect,
                r,
                Stroke::new(1.4_f32, Color32::from_white_alpha((195.0 * m) as u8)),
            );
        } else {
            let idle_fill = if t.is_light {
                Color32::from_rgba_unmultiplied(0, 0, 0, 14)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
            };
            p.rect_filled(rect, r, idle_fill);
            p.rect_stroke(
                rect.shrink(0.6),
                (r - 0.6).max(2.0),
                Stroke::new(0.85_f32, Color32::from_white_alpha(38)),
            );
        }
    } else {
        let fill = if t.is_light {
            Color32::from_rgba_unmultiplied(255, 255, 255, 225)
        } else {
            Color32::from_rgba_unmultiplied(44, 46, 54, (190.0 + 35.0 * m) as u8)
        };
        p.rect_filled(rect, r, fill);
        if m > 0.05 {
            p.rect_stroke(rect, r, Stroke::new(1.1_f32, Color32::from_white_alpha((70.0 * m) as u8)));
        } else {
            p.rect_stroke(rect, r, Stroke::new(0.9_f32, t.border_subtle));
        }
    }
}

pub fn aspect_fill_uv(tex_size: egui::Vec2, target_size: egui::Vec2) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || target_size.x <= 0.0 || target_size.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let dst_aspect = target_size.x / target_size.y;
    if (tex_aspect - dst_aspect).abs() < 0.005 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    if tex_aspect > dst_aspect {
        let keep_w = (dst_aspect / tex_aspect).clamp(0.01, 1.0);
        let pad_x = (1.0 - keep_w) * 0.5;
        Rect::from_min_max(pos2(pad_x, 0.0), pos2(1.0 - pad_x, 1.0))
    } else {
        let keep_h = (tex_aspect / dst_aspect).clamp(0.01, 1.0);
        let pad_y = (1.0 - keep_h) * 0.5;
        Rect::from_min_max(pos2(0.0, pad_y), pos2(1.0, 1.0 - pad_y))
    }
}

pub fn paint_artwork(
    ui: &Ui,
    rect: Rect,
    cover: Option<&TextureHandle>,
    rounding: f32,
    fallback_icon: MobIcon,
    t: &MobileTheme,
) {
    if let Some(tex) = cover {
        let uv = aspect_fill_uv(tex.size_vec2(), rect.size());
        egui::Image::from_texture((tex.id(), rect.size()))
            .uv(uv)
            .rounding(rounding)
            .paint_at(ui, rect);
        ui.painter()
            .rect_stroke(rect, rounding, Stroke::new(0.8_f32, t.hairline));
    } else {
        ui.painter().rect_filled(rect, rounding, t.surface_2);
        icons::draw(
            ui.painter(),
            rect.center(),
            (rect.width().min(rect.height()) * 0.34).clamp(14.0, 44.0),
            fallback_icon,
            t.text_muted,
        );
    }
}

pub fn paint_collage(
    ui: &Ui,
    rect: Rect,
    collage: &[&TextureHandle],
    rounding: f32,
    t: &MobileTheme,
) {
    if collage.len() >= 4 {
        let hw = rect.width() * 0.5;
        let hh = rect.height() * 0.5;
        let rects = [
            Rect::from_min_size(rect.min, vec2(hw, hh)),
            Rect::from_min_size(pos2(rect.min.x + hw, rect.min.y), vec2(hw, hh)),
            Rect::from_min_size(pos2(rect.min.x, rect.min.y + hh), vec2(hw, hh)),
            Rect::from_min_size(pos2(rect.min.x + hw, rect.min.y + hh), vec2(hw, hh)),
        ];
        let roundings = [
            egui::Rounding { nw: rounding, ne: 0.0, sw: 0.0, se: 0.0 },
            egui::Rounding { nw: 0.0, ne: rounding, sw: 0.0, se: 0.0 },
            egui::Rounding { nw: 0.0, ne: 0.0, sw: rounding, se: 0.0 },
            egui::Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: rounding },
        ];
        for i in 0..4 {
            egui::Image::from_texture((collage[i].id(), rects[i].size()))
                .rounding(roundings[i])
                .paint_at(ui, rects[i]);
        }
        ui.painter()
            .rect_stroke(rect, rounding, Stroke::new(0.8_f32, t.hairline));
    } else {
        paint_artwork(ui, rect, collage.first().copied(), rounding, MobIcon::Crate, t);
    }
}

pub fn paint_playlist_artwork(
    ui: &Ui,
    rect: Rect,
    pl: &Playlist,
    covers: &CoverManager,
    rounding: f32,
    t: &MobileTheme,
) {
    if let Some(tex) = covers.get_for_playlist(pl) {
        paint_artwork(ui, rect, Some(tex), rounding, MobIcon::Crate, t);
    } else {
        let col = covers.collage_for_tracks(&pl.tracks);
        if col.len() >= 4 {
            paint_collage(ui, rect, &col, rounding, t);
        } else {
            paint_artwork(ui, rect, col.first().copied(), rounding, MobIcon::Crate, t);
        }
    }
}

pub fn draw_text_fit(
    ui: &Ui,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let row_h = ui.fonts(|f| f.row_height(&font));
    let filtered = uphold_core::content_filter::maybe_censor(text);
    let mut s = filtered.as_ref().to_owned();
    let mut galley = ui.painter().layout_no_wrap(s.clone(), font.clone(), color);
    if galley.size().x > max_w {
        let mut chars: Vec<char> = filtered.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            s = chars.iter().collect::<String>().trim_end().to_owned() + "…";
            galley = ui.painter().layout_no_wrap(s.clone(), font.clone(), color);
            if galley.size().x <= max_w {
                break;
            }
        }
    }
    let gw = galley.size().x;
    let gh = galley.size().y.max(row_h);
    let x = match align.x() {
        egui::Align::LEFT => pos.x,
        egui::Align::Center => pos.x - gw * 0.5,
        egui::Align::RIGHT => pos.x - gw,
    };
    let y = match align.y() {
        egui::Align::TOP => pos.y,
        egui::Align::Center => pos.y - gh * 0.5,
        egui::Align::BOTTOM => pos.y - gh,
    };
    ui.painter().galley(pos2(x, y), galley, color);
}

pub fn draw_marquee(
    ui: &Ui,
    pos_left_center: Pos2,
    max_w: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let h = ui.fonts(|f| f.row_height(&font));
    widgets::marquee_text(
        ui,
        pos2(pos_left_center.x, pos_left_center.y - h * 0.5),
        max_w,
        text,
        font,
        color,
    );
}

pub fn press_scale(ui: &Ui, id: Id, pressed: bool, t: &MobileTheme) -> f32 {
    let p = ui.ctx().animate_bool_with_time(id.with("mp"), pressed, t.anim_time(0.08));
    1.0 - p * 0.045
}

pub fn action_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    label: &str,
    icon: Option<MobIcon>,
    width: f32,
    height: f32,
    primary: bool,
    t: &MobileTheme,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let sc = press_scale(ui, Id::new(id), resp.is_pointer_button_down_on(), t);
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * sc);

    let bg = if primary {
        if resp.is_pointer_button_down_on() {
            widgets::mix(t.accent, Color32::BLACK, 0.14)
        } else {
            t.accent
        }
    } else if resp.is_pointer_button_down_on() {
        t.surface_pressed
    } else {
        t.surface_2
    };
    let fg = if primary { t.on_accent } else { t.text_primary };

    ui.painter().rect_filled(draw_r, 12.0, bg);
    if !primary {
        ui.painter().rect_stroke(draw_r, 12.0, Stroke::new(1.0_f32, t.hairline));
    }

    let font = FontId::new(14.0, widgets::semibold());
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font, fg));
    let ic_w = if icon.is_some() { 18.0 } else { 0.0 };
    let total_w = ic_w + galley.size().x;
    let start_x = draw_r.center().x - total_w * 0.5;
    if let Some(ic) = icon {
        icons::draw(ui.painter(), pos2(start_x + 7.0, draw_r.center().y), 14.0, ic, fg);
    }
    ui.painter().galley(
        pos2(start_x + ic_w, draw_r.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    resp
}

pub fn primary_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    label: &str,
    icon: Option<MobIcon>,
    width: f32,
    height: f32,
    t: &MobileTheme,
) -> Response {
    action_button(ui, id, label, icon, width, height, true, t)
}

pub fn secondary_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    label: &str,
    icon: Option<MobIcon>,
    width: f32,
    height: f32,
    t: &MobileTheme,
) -> Response {
    action_button(ui, id, label, icon, width, height, false, t)
}

pub fn eyebrow(ui: &mut Ui, label: &str, t: &MobileTheme) {
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        ui.label(
            egui::RichText::new(label.to_uppercase())
                .family(widgets::bold())
                .size(10.5)
                .extra_letter_spacing(1.2)
                .color(t.text_muted),
        );
    });
}

pub fn section_heading(ui: &mut Ui, title: &str, action: Option<&str>, t: &MobileTheme) -> bool {
    let mut clicked = false;
    let w = (ui.available_width() - PAD_X * 2.0).max(120.0);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        ui.painter().text(
            pos2(r.min.x, r.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::new(19.0, widgets::bold()),
            t.text_primary,
        );
        if let Some(lbl) = action {
            let act_r = Rect::from_min_max(pos2(r.max.x - 84.0, r.min.y - 6.0), pos2(r.max.x + 6.0, r.max.y + 6.0));
            let resp = ui.interact(act_r, Id::new(("mob3_sec", title, lbl)), Sense::click());
            let col = if resp.is_pointer_button_down_on() {
                t.text_primary
            } else {
                t.accent
            };
            ui.painter().text(
                pos2(r.max.x, r.center().y),
                Align2::RIGHT_CENTER,
                lbl,
                FontId::new(13.0, widgets::semibold()),
                col,
            );
            if resp.clicked() {
                clicked = true;
            }
        }
    });
    ui.add_space(10.0);
    clicked
}

pub fn page_header_back(
    ui: &mut Ui,
    back_label: &str,
    right_icon: Option<MobIcon>,
    t: &MobileTheme,
) -> (bool, bool) {
    let mut go_back = false;
    let mut right_clicked = false;
    let w = (ui.available_width() - PAD_X * 2.0).max(160.0);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X - 8.0);
        let (r, _) = ui.allocate_exact_size(vec2(w + 16.0, 44.0), Sense::hover());
        let back_r = Rect::from_min_size(r.min, vec2(144.0, 44.0));
        let bresp = ui.interact(back_r, Id::new(("mob3_back", back_label)), Sense::click());
        let fg = if bresp.is_pointer_button_down_on() {
            t.text_secondary
        } else {
            t.text_primary
        };
        icons::draw(ui.painter(), pos2(back_r.min.x + 18.0, back_r.center().y), 18.0, MobIcon::Back, fg);
        ui.painter().text(
            pos2(back_r.min.x + 38.0, back_r.center().y),
            Align2::LEFT_CENTER,
            back_label,
            FontId::new(14.5, widgets::semibold()),
            fg,
        );
        if bresp.clicked() {
            go_back = true;
        }
        if let Some(ric) = right_icon {
            let rr = Rect::from_min_size(pos2(r.max.x - 44.0, r.min.y), vec2(44.0, 44.0));
            let rresp = ui.interact(rr, Id::new(("mob3_hdr_r", back_label)), Sense::click());
            if rresp.is_pointer_button_down_on() {
                ui.painter().rect_filled(rr.shrink(3.0), 12.0, t.surface_pressed);
            }
            icons::draw(ui.painter(), rr.center(), 18.0, ric, t.text_primary);
            if rresp.clicked() {
                right_clicked = true;
            }
        }
    });
    ui.add_space(6.0);
    (go_back, right_clicked)
}

pub fn centered_text_edit(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    hint: &str,
    font_size: f32,
    password: bool,
    t: &MobileTheme,
) -> Response {
    let font = FontId::proportional(font_size);
    let row_h = ui.fonts(|f| f.row_height(&font));
    let edit_h = (row_h + 2.0).min(rect.height());
    let edit_r = Rect::from_min_size(
        pos2(rect.min.x, rect.center().y - edit_h * 0.5),
        vec2(rect.width().max(24.0), edit_h),
    );
    let mut edit = egui::TextEdit::singleline(text)
        .hint_text(egui::RichText::new(hint).color(t.text_muted))
        .text_color(t.text_primary)
        .font(font)
        .frame(false)
        .margin(egui::Margin::ZERO)
        .vertical_align(egui::Align::Center)
        .desired_width(edit_r.width());
    if password {
        edit = edit.password(true);
    }
    ui.put(edit_r, edit)
}

pub fn underline_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    items: &[(T, &str)],
    active: &mut T,
    t: &MobileTheme,
) {
    let w = (ui.available_width() - PAD_X * 2.0).max(200.0);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (bar_r, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
        ui.painter().line_segment(
            [pos2(bar_r.min.x, bar_r.max.y - 0.5), pos2(bar_r.max.x, bar_r.max.y - 0.5)],
            Stroke::new(1.0_f32, t.hairline),
        );

        let font = FontId::new(13.5, widgets::semibold());
        let widths: Vec<f32> = items
            .iter()
            .map(|(_, lbl)| ui.fonts(|f| f.layout_no_wrap((*lbl).to_string(), font.clone(), t.text_primary).size().x))
            .collect();
        let total_text: f32 = widths.iter().sum();
        let gaps = (items.len().saturating_sub(1)).max(1) as f32;
        let gap = ((w - total_text) / gaps).clamp(12.0, 32.0);

        let mut x = bar_r.min.x;
        let mut active_span: Option<(f32, f32)> = None;
        for (i, &(val, lbl)) in items.iter().enumerate() {
            let tw = widths[i];
            let slot = Rect::from_min_max(pos2(x - 4.0, bar_r.min.y), pos2(x + tw + 4.0, bar_r.max.y));
            let resp = ui.interact(slot, Id::new((id, i)), Sense::click());
            let is_act = *active == val;
            if is_act {
                active_span = Some((x, tw));
            }
            let col = if is_act { t.text_primary } else { t.text_muted };
            ui.painter().text(
                pos2(x + tw * 0.5, bar_r.center().y - 1.0),
                Align2::CENTER_CENTER,
                lbl,
                font.clone(),
                col,
            );
            if resp.clicked() {
                *active = val;
            }
            x += tw + gap;
        }

        if let Some((tx, tw)) = active_span {
            let ax = ui.ctx().animate_value_with_time(Id::new((id, "ax")), tx, t.anim_time(0.18));
            let aw = ui.ctx().animate_value_with_time(Id::new((id, "aw")), tw, t.anim_time(0.18));
            let ind = Rect::from_min_size(pos2(ax, bar_r.max.y - 2.5), vec2(aw, 2.5));
            ui.painter().rect_filled(ind, 1.25, t.accent);
        }
    });
}

pub struct TrackRowResult {
    pub play_clicked: bool,
    pub more_clicked: bool,
    pub row_rect: Rect,
}

#[allow(clippy::too_many_arguments)]
pub fn mobile_track_row(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    width: f32,
    title: &str,
    subtitle: &str,
    cover: Option<&TextureHandle>,
    is_current: bool,
    is_playing: bool,
    is_liked: bool,
    show_divider: bool,
    t: &MobileTheme,
) -> TrackRowResult {
    let row_h = 64.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
    let id_val = Id::new(id);

    let more_r = Rect::from_min_size(pos2(rect.max.x - 42.0, rect.min.y + (row_h - 44.0) * 0.5), vec2(42.0, 44.0));
    let main_r = Rect::from_min_max(rect.min, pos2(more_r.min.x, rect.max.y));

    let main_resp = ui.interact(main_r, id_val.with("m"), Sense::click());
    let more_resp = ui.interact(more_r, id_val.with("o"), Sense::click());

    if main_resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 10.0, t.surface_1);
    }

    if is_current {
        let bar = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 14.0), vec2(3.0, 28.0));
        ui.painter().rect_filled(bar, 1.5, t.accent);
    }

    let art_s = 48.0;
    let art_x = rect.min.x + if is_current { 10.0 } else { 0.0 };
    let art_r = Rect::from_min_size(pos2(art_x, rect.center().y - art_s * 0.5), vec2(art_s, art_s));
    paint_artwork(ui, art_r, cover, 9.0, MobIcon::Note, t);

    if is_current && is_playing {
        ui.painter().rect_filled(art_r, 9.0, Color32::from_rgba_unmultiplied(0, 0, 0, 130));
        let tm = ui.input(|i| i.time) as f32;
        for b in 0..4 {
            let phase = tm * 6.0 + b as f32 * 1.15;
            let h = 4.0 + (phase.sin() * 0.5 + 0.5) * 14.0;
            let bx = art_r.center().x - 9.0 + b as f32 * 6.0;
            ui.painter().rect_filled(
                Rect::from_center_size(pos2(bx, art_r.center().y), vec2(2.8, h)),
                1.4,
                Color32::WHITE,
            );
        }
        ui.ctx().request_repaint();
    }

    let tx = art_r.max.x + 13.0;
    let tw = (more_r.min.x - tx - 6.0).max(60.0);
    let title_col = if is_current { t.accent } else { t.text_primary };
    draw_text_fit(
        ui,
        pos2(tx, rect.center().y - 9.5),
        Align2::LEFT_CENTER,
        title,
        FontId::new(14.5, widgets::semibold()),
        title_col,
        tw,
    );

    let full_sub = if is_liked {
        format!("♥  {}", subtitle)
    } else {
        subtitle.to_string()
    };
    draw_text_fit(
        ui,
        pos2(tx, rect.center().y + 10.5),
        Align2::LEFT_CENTER,
        &full_sub,
        FontId::proportional(12.5),
        t.text_secondary,
        tw,
    );

    if more_resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(more_r.shrink(5.0), 10.0, t.surface_pressed);
    }
    icons::draw(ui.painter(), more_r.center(), 16.0, MobIcon::Dots, t.text_muted);

    if show_divider {
        ui.painter().line_segment(
            [pos2(tx, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)],
            Stroke::new(1.0_f32, t.hairline),
        );
    }

    TrackRowResult {
        play_clicked: main_resp.clicked(),
        more_clicked: more_resp.clicked(),
        row_rect: rect,
    }
}

pub fn cover_tile(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    size: f32,
    title: &str,
    subtitle: &str,
    eyebrow_text: Option<&str>,
    cover: Option<&TextureHandle>,
    collage: &[&TextureHandle],
    t: &MobileTheme,
) -> Response {
    let extra_h = if eyebrow_text.is_some() { 58.0 } else { 44.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size + extra_h), Sense::click());
    let sc = press_scale(ui, Id::new(id), resp.is_pointer_button_down_on(), t);
    let art_size = size * sc;
    let art_r = Rect::from_center_size(
        pos2(rect.center().x, rect.min.y + size * 0.5),
        vec2(art_size, art_size),
    );
    if !collage.is_empty() && cover.is_none() {
        paint_collage(ui, art_r, collage, 12.0, t);
    } else {
        paint_artwork(ui, art_r, cover, 12.0, MobIcon::Disc, t);
    }

    let mut y = rect.min.y + size + 9.0;
    if let Some(eb) = eyebrow_text {
        draw_text_fit(
            ui,
            pos2(rect.min.x, y),
            Align2::LEFT_TOP,
            &eb.to_uppercase(),
            FontId::new(9.5, widgets::bold()),
            t.accent,
            size,
        );
        y += 14.0;
    }
    draw_text_fit(
        ui,
        pos2(rect.min.x, y),
        Align2::LEFT_TOP,
        title,
        FontId::new(13.5, widgets::semibold()),
        t.text_primary,
        size,
    );
    draw_text_fit(
        ui,
        pos2(rect.min.x, y + 18.0),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(12.0),
        t.text_secondary,
        size,
    );
    resp
}
