use egui::{Color32, FontFamily, FontId, Rounding, Stroke, TextStyle};
pub use uphold_core::models::ThemeMode;

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub bg_base: Color32,
    pub bg_surface: Color32,
    pub bg_card: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub border_light: Color32,
    pub accent: Color32,
    pub accent_glow: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_dim: Color32,
    pub player_bg: Color32,
    pub corner_radius: f32,
    pub is_liquid: bool,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl ThemePalette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        let is_liquid = mode == ThemeMode::Liquid;
        if is_liquid {
            let accent = Color32::from_rgb(100, 215, 255);
            return Self {
                bg_base: Color32::from_rgb(7, 10, 22),
                bg_surface: rgba(14, 20, 40, 155),
                bg_card: rgba(24, 34, 64, 128),
                bg_hover: rgba(42, 58, 100, 155),
                border: rgba(255, 255, 255, 48),
                border_light: rgba(200, 240, 255, 130),
                accent,
                accent_glow: rgba(100, 215, 255, 72),
                text_primary: Color32::from_rgb(245, 248, 255),
                text_secondary: Color32::from_rgb(184, 198, 224),
                text_dim: Color32::from_rgb(132, 148, 176),
                player_bg: rgba(14, 20, 42, 175),
                corner_radius: 18.0,
                is_liquid: true,
            };
        }
        let (accent, base, surface, card, hover) = match mode {
            ThemeMode::Aurora => (
                Color32::from_rgb(45, 212, 191),
                Color32::from_rgb(10, 14, 16),
                Color32::from_rgb(8, 11, 13),
                Color32::from_rgb(20, 26, 29),
                Color32::from_rgb(29, 37, 41),
            ),
            ThemeMode::Amoled => (
                Color32::from_rgb(167, 139, 250),
                Color32::from_rgb(0, 0, 0),
                Color32::from_rgb(0, 0, 0),
                Color32::from_rgb(16, 16, 18),
                Color32::from_rgb(26, 26, 30),
            ),
            ThemeMode::Synthwave => (
                Color32::from_rgb(244, 114, 182),
                Color32::from_rgb(17, 12, 24),
                Color32::from_rgb(13, 9, 19),
                Color32::from_rgb(29, 21, 40),
                Color32::from_rgb(40, 29, 54),
            ),
            ThemeMode::Monochrome => (
                Color32::from_rgb(235, 235, 240),
                Color32::from_rgb(14, 14, 15),
                Color32::from_rgb(10, 10, 11),
                Color32::from_rgb(24, 24, 26),
                Color32::from_rgb(34, 34, 37),
            ),
            _ => (
                Color32::from_rgb(157, 124, 255),
                Color32::from_rgb(9, 9, 12),
                Color32::from_rgb(12, 12, 16),
                Color32::from_rgb(19, 19, 26),
                Color32::from_rgb(28, 28, 38),
            ),
        };
        let [ar, ag, ab, _] = accent.to_array();
        Self {
            bg_base: base,
            bg_surface: surface,
            bg_card: card,
            bg_hover: hover,
            border: rgba(255, 255, 255, 14),
            border_light: rgba(255, 255, 255, 28),
            accent,
            accent_glow: rgba(ar, ag, ab, 60),
            text_primary: Color32::from_rgb(244, 244, 246),
            text_secondary: Color32::from_rgb(161, 161, 170),
            text_dim: Color32::from_rgb(107, 107, 118),
            player_bg: Color32::from_rgb(13, 13, 18),
            corner_radius: 12.0,
            is_liquid: false,
        }
    }
}

pub fn apply_style(ctx: &egui::Context, p: &ThemePalette) {
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Name("bold".into()))),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.scroll = egui::style::ScrollStyle::floating();

    let v = &mut style.visuals;
    v.dark_mode = true;
    v.panel_fill = p.bg_base;
    v.window_fill = p.bg_card;
    v.window_stroke = Stroke::new(if p.is_liquid { 1.2_f32 } else { 1.0_f32 }, if p.is_liquid { p.border_light } else { p.border });
    v.window_rounding = Rounding::same(if p.is_liquid { 20.0 } else { 14.0 });
    v.menu_rounding = Rounding::same(if p.is_liquid { 14.0 } else { 10.0 });
    v.extreme_bg_color = p.bg_card;
    v.faint_bg_color = p.bg_card;
    v.code_bg_color = p.bg_card;
    v.hyperlink_color = p.accent;
    let [ar, ag, ab, _] = p.accent.to_array();
    v.selection.bg_fill = rgba(ar, ag, ab, 90);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let r = Rounding::same(if p.is_liquid { 14.0 } else { 8.0 });
    v.widgets.noninteractive.bg_fill = p.bg_card;
    v.widgets.noninteractive.weak_bg_fill = p.bg_card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    v.widgets.noninteractive.rounding = r;

    v.widgets.inactive.bg_fill = p.bg_card;
    v.widgets.inactive.weak_bg_fill = p.bg_card;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.inactive.rounding = r;
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = p.bg_hover;
    v.widgets.hovered.weak_bg_fill = p.bg_hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.hovered.rounding = r;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.bg_hover;
    v.widgets.active.weak_bg_fill = p.bg_hover;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.active.rounding = r;
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;
    ctx.set_style(style);
}
