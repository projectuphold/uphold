use egui::{Color32, FontFamily, FontId, Rounding, Stroke, TextStyle};
use uphold_core::config::AppearanceConfig;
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
    pub is_apple: bool,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    Color32::from_rgba_unmultiplied(
        (ar as f32 + (br as f32 - ar as f32) * t).round() as u8,
        (ag as f32 + (bg as f32 - ag as f32) * t).round() as u8,
        (ab as f32 + (bb as f32 - ab as f32) * t).round() as u8,
        (aa as f32 + (ba as f32 - aa as f32) * t).round() as u8,
    )
}

pub fn parse_hex_color(hex: &str, fallback: Color32) -> Color32 {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else { return fallback; };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else { return fallback; };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else { return fallback; };
    Color32::from_rgb(r, g, b)
}

pub fn format_hex_color(c: Color32) -> String {
    let [r, g, b, _] = c.to_array();
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

pub struct CuratedCustomTheme {
    pub name: &'static str,
    pub primary: &'static str,
    pub accent_2: &'static str,
    pub secondary: &'static str,
    pub surface: &'static str,
    pub background: &'static str,
    pub text: &'static str,
    pub rounding: f32,
    pub glass_opacity: f32,
    pub bg_style: uphold_core::models::CustomBgStyle,
}

pub const CURATED_CUSTOM_THEMES: &[CuratedCustomTheme] = &[
    CuratedCustomTheme {
        name: "Tokyo Night",
        primary: "#7AA2F7",
        accent_2: "#BB9AF7",
        secondary: "#1F2335",
        surface: "#1A1B26",
        background: "#13141C",
        text: "#C0CAF5",
        rounding: 14.0,
        glass_opacity: 0.82,
        bg_style: uphold_core::models::CustomBgStyle::Aurora,
    },
    CuratedCustomTheme {
        name: "Nord Frost",
        primary: "#88C0D0",
        accent_2: "#81A1C1",
        secondary: "#2E3440",
        surface: "#242933",
        background: "#1C2028",
        text: "#ECEFF4",
        rounding: 12.0,
        glass_opacity: 0.86,
        bg_style: uphold_core::models::CustomBgStyle::RadialMesh,
    },
    CuratedCustomTheme {
        name: "Rose Pine",
        primary: "#EBBCBA",
        accent_2: "#C4A7E7",
        secondary: "#26233A",
        surface: "#1F1D2E",
        background: "#191724",
        text: "#E0DEF4",
        rounding: 16.0,
        glass_opacity: 0.80,
        bg_style: uphold_core::models::CustomBgStyle::Liquid,
    },
    CuratedCustomTheme {
        name: "Emerald Noir",
        primary: "#34D399",
        accent_2: "#2DD4BF",
        secondary: "#13221D",
        surface: "#0D1915",
        background: "#070E0C",
        text: "#ECFDF5",
        rounding: 10.0,
        glass_opacity: 0.90,
        bg_style: uphold_core::models::CustomBgStyle::Solid,
    },
];

impl ThemePalette {
    pub fn is_light(&self) -> bool {
        (0.299 * self.bg_base.r() as f32 + 0.587 * self.bg_base.g() as f32 + 0.114 * self.bg_base.b() as f32) > 140.0
    }

    pub fn fg_alpha(&self, a: u8) -> Color32 {
        if self.is_light() {
            Color32::from_black_alpha(a)
        } else {
            Color32::from_white_alpha(a)
        }
    }

    pub fn contrast_fg(&self, bg: Color32) -> Color32 {
        let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
        if lum > 150.0 {
            Color32::from_rgb(12, 12, 16)
        } else {
            Color32::WHITE
        }
    }

    pub fn from_config(appearance: &AppearanceConfig) -> Self {
        let mut pal = if appearance.theme == ThemeMode::Custom {
            let accent = parse_hex_color(&appearance.custom_primary, Color32::from_rgb(139, 92, 246));
            let accent_2 = parse_hex_color(&appearance.custom_accent_2, Color32::from_rgb(56, 189, 248));
            let secondary = parse_hex_color(&appearance.custom_secondary, Color32::from_rgb(24, 24, 34));
            let base = parse_hex_color(&appearance.custom_background, Color32::from_rgb(10, 10, 14));
            let surface_raw = parse_hex_color(&appearance.custom_surface, mix_color(base, secondary, 0.55));
            let text_primary = parse_hex_color(&appearance.custom_text, Color32::from_rgb(244, 244, 246));

            let [br, bg, bb, _] = base.to_array();
            let is_light = (0.299 * br as f32 + 0.587 * bg as f32 + 0.114 * bb as f32) > 140.0;
            let [ar, ag, ab, _] = accent.to_array();
            let glass = appearance.custom_glass_opacity.clamp(0.45, 1.0);
            let is_liquid_custom = appearance.custom_bg_style == uphold_core::models::CustomBgStyle::Liquid;
            let surf_a = if is_liquid_custom {
                (glass * 215.0).round().clamp(115.0, 245.0) as u8
            } else {
                (glass * 255.0).round().clamp(140.0, 255.0) as u8
            };
            let surface = Color32::from_rgba_unmultiplied(surface_raw.r(), surface_raw.g(), surface_raw.b(), surf_a);
            let card = Color32::from_rgba_unmultiplied(secondary.r(), secondary.g(), secondary.b(), surf_a);
            let hover = if is_light {
                mix_color(secondary, Color32::BLACK, 0.08)
            } else {
                mix_color(secondary, accent_2, 0.12)
            };
            let border = if is_light { rgba(0, 0, 0, 22) } else { rgba(255, 255, 255, if is_liquid_custom { 44 } else { 18 }) };
            let border_light = if is_light { rgba(0, 0, 0, 42) } else { rgba(accent_2.r(), accent_2.g(), accent_2.b(), 72) };

            Self {
                bg_base: base,
                bg_surface: surface,
                bg_card: card,
                bg_hover: hover,
                border,
                border_light,
                accent,
                accent_glow: rgba(ar, ag, ab, 68),
                text_primary,
                text_secondary: mix_color(text_primary, base, 0.35),
                text_dim: mix_color(text_primary, base, 0.58),
                player_bg: Color32::from_rgba_unmultiplied(
                    mix_color(base, surface_raw, 0.55).r(),
                    mix_color(base, surface_raw, 0.55).g(),
                    mix_color(base, surface_raw, 0.55).b(),
                    surf_a,
                ),
                corner_radius: appearance.custom_rounding.clamp(4.0, 24.0),
                is_liquid: is_liquid_custom,
                is_apple: false,
            }
        } else {
            Self::for_mode(appearance.theme)
        };
        if let Some(force_liquid) = appearance.liquid_glass_override {
            pal.is_liquid = force_liquid;
            if force_liquid {
                let a_surf = pal.bg_surface.a().min(198);
                let a_card = pal.bg_card.a().min(192);
                let a_bar = pal.player_bg.a().min(196);
                pal.bg_surface = Color32::from_rgba_unmultiplied(pal.bg_surface.r(), pal.bg_surface.g(), pal.bg_surface.b(), a_surf);
                pal.bg_card = Color32::from_rgba_unmultiplied(pal.bg_card.r(), pal.bg_card.g(), pal.bg_card.b(), a_card);
                pal.player_bg = Color32::from_rgba_unmultiplied(pal.player_bg.r(), pal.player_bg.g(), pal.player_bg.b(), a_bar);
            }
        }
        pal
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        if mode == ThemeMode::Apple {
            let accent = Color32::from_rgb(250, 36, 60);
            return Self {
                bg_base: Color32::from_rgb(28, 28, 30),
                bg_surface: rgba(36, 36, 40, 240),
                bg_card: Color32::from_rgb(44, 44, 46),
                bg_hover: Color32::from_rgb(58, 58, 60),
                border: rgba(255, 255, 255, 24),
                border_light: rgba(255, 255, 255, 44),
                accent,
                accent_glow: rgba(250, 36, 60, 44),
                text_primary: Color32::from_rgb(255, 255, 255),
                text_secondary: Color32::from_rgb(174, 174, 178),
                text_dim: Color32::from_rgb(142, 142, 147),
                player_bg: rgba(38, 38, 42, 242),
                corner_radius: 12.0,
                is_liquid: false,
                is_apple: true,
            };
        }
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
                is_apple: false,
            };
        }
        if matches!(mode, ThemeMode::Daylight | ThemeMode::Ivory | ThemeMode::Blossom) {
            let (accent, base, surface, card, hover, text_pri, text_sec, text_d) = match mode {
                ThemeMode::Daylight => (
                    Color32::from_rgb(10, 132, 255),
                    Color32::from_rgb(245, 246, 250),
                    Color32::from_rgb(238, 240, 246),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(228, 232, 242),
                    Color32::from_rgb(17, 24, 39),
                    Color32::from_rgb(75, 85, 99),
                    Color32::from_rgb(138, 146, 160),
                ),
                ThemeMode::Ivory => (
                    Color32::from_rgb(217, 119, 6),
                    Color32::from_rgb(250, 246, 238),
                    Color32::from_rgb(244, 238, 227),
                    Color32::from_rgb(255, 253, 249),
                    Color32::from_rgb(236, 228, 214),
                    Color32::from_rgb(31, 26, 20),
                    Color32::from_rgb(92, 83, 70),
                    Color32::from_rgb(148, 138, 124),
                ),
                _ => (
                    Color32::from_rgb(225, 29, 72),
                    Color32::from_rgb(253, 242, 245),
                    Color32::from_rgb(249, 232, 238),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(244, 222, 230),
                    Color32::from_rgb(31, 18, 24),
                    Color32::from_rgb(107, 76, 89),
                    Color32::from_rgb(158, 128, 141),
                ),
            };
            let [ar, ag, ab, _] = accent.to_array();
            return Self {
                bg_base: base,
                bg_surface: surface,
                bg_card: card,
                bg_hover: hover,
                border: rgba(0, 0, 0, 18),
                border_light: rgba(0, 0, 0, 34),
                accent,
                accent_glow: rgba(ar, ag, ab, 48),
                text_primary: text_pri,
                text_secondary: text_sec,
                text_dim: text_d,
                player_bg: mix_color(base, card, 0.7),
                corner_radius: 14.0,
                is_liquid: false,
                is_apple: false,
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
            is_apple: false,
        }
    }
}

pub fn apply_style(ctx: &egui::Context, p: &ThemePalette, compact: bool, animations: bool) {
    let mut style = (*ctx.style()).clone();
    style.animation_time = if animations { 1.0 / 12.0 } else { 0.0 };
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Name("bold".into()))),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();

    if compact {
        style.spacing.item_spacing = egui::vec2(6.0, 3.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.5);
        style.spacing.interact_size.y = 24.0;
    } else if p.is_liquid {
        style.spacing.item_spacing = egui::vec2(12.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 9.0);
        style.spacing.interact_size.y = 34.0;
    } else {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.interact_size.y = 30.0;
    }
    style.spacing.scroll = egui::style::ScrollStyle::floating();

    let v = &mut style.visuals;
    let is_light = (0.299 * p.bg_base.r() as f32 + 0.587 * p.bg_base.g() as f32 + 0.114 * p.bg_base.b() as f32) > 140.0;
    v.dark_mode = !is_light;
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

    let r = Rounding::same(if p.is_liquid { 14.0 } else if p.is_apple { 10.0 } else { 8.0 });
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
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.hovered.rounding = r;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.bg_hover;
    v.widgets.active.weak_bg_fill = p.bg_hover;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.active.rounding = r;
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;
    ctx.set_style(style);
}
