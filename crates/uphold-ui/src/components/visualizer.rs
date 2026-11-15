use egui::{Color32, Pos2, Rect, Ui, Vec2};
use crate::theme::ThemePalette;

pub fn render_mini_visualizer(ui: &mut Ui, bands: &[f32; 24], palette: &ThemePalette, size: Vec2) {
    let (rect, _response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();

    let num_bars = 16;
    let bar_width = (rect.width() / num_bars as f32).max(2.0);
    let gap = 1.5;

    for i in 0..num_bars {
        let val = bands[i % 24].clamp(0.05, 1.0);
        let bar_h = (rect.height() * val).max(3.0);
        let x = rect.min.x + i as f32 * bar_width;
        let y = rect.max.y - bar_h;

        let bar_rect = Rect::from_min_max(
            Pos2::new(x, y),
            Pos2::new((x + bar_width - gap).max(x + 1.0), rect.max.y),
        );

        let alpha = ((val * 0.7 + 0.3) * 255.0) as u8;
        let mut color = palette.accent;
        color = Color32::from_rgba_premultiplied(color.r(), color.g(), color.b(), alpha);

        painter.rect_filled(bar_rect, 2.0, color);
    }
}

pub fn render_hero_visualizer(ui: &mut Ui, bands: &[f32; 24], palette: &ThemePalette, height: f32) {
    let avail_width = ui.available_width();
    let (rect, _response) = ui.allocate_exact_size(Vec2::new(avail_width, height), egui::Sense::hover());
    let painter = ui.painter();

    let num_bars = 48;
    let bar_width = (rect.width() / num_bars as f32).max(3.0);
    let gap = 2.0;

    for i in 0..num_bars {
        let band_idx = i % 24;
        let val = bands[band_idx].clamp(0.08, 1.0);
        let bar_h = (rect.height() * val).max(4.0);
        let x = rect.min.x + i as f32 * bar_width;
        let y = rect.max.y - bar_h;

        let bar_rect = Rect::from_min_max(
            Pos2::new(x, y),
            Pos2::new((x + bar_width - gap).max(x + 1.0), rect.max.y),
        );

        let progress = i as f32 / num_bars as f32;
        let r = (palette.accent.r() as f32 * (1.0 - progress * 0.3)) as u8;
        let g = (palette.accent.g() as f32 * (0.8 + progress * 0.2)) as u8;
        let b = palette.accent.b();
        let col = Color32::from_rgb(r, g, b);

        painter.rect_filled(bar_rect, 3.0, col);
    }
}
