use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::updater::CURRENT_VERSION;
use crate::widgets::{self, Icon};

const DEPS: &[(&str, &str, &str)] = &[
    ("egui", "Immediate-mode GPU UI library in Rust", "https://github.com/emilk/egui"),
    ("windows-rs (Win32 & D3D11)", "Native Windows windowing & Direct3D 11 shader pipeline", "https://github.com/microsoft/windows-rs"),
    ("rodio & symphonia", "Native cross-platform audio decoding & playback", "https://github.com/RustAudio/rodio"),
    ("rusqlite", "Embedded local SQLite music library & Encore stats", "https://github.com/rusqlite/rusqlite"),
    ("ureq", "Lightweight synchronous HTTP & TLS client", "https://github.com/algesten/ureq"),
    ("image", "PNG, JPEG, and WebP artwork decoding", "https://github.com/image-rs/image"),
    ("yt-dlp & QuickJS", "Media stream resolution & lightweight JS runtime", "https://github.com/yt-dlp/yt-dlp"),
    ("lrc.red", "Word-synced TTML & community lyrics", "https://lrc.red"),
    ("LRCLIB", "Open community synced & word-by-word lyrics", "https://lrclib.net"),
    ("iTunes & Deezer APIs", "Track metadata & high-resolution cover art", "https://developers.deezer.com"),
    ("Firebase", "Cross-device library, playlist & settings sync", "https://firebase.google.com"),
    ("souvlaki & tray-icon", "Native OS media controls & system tray", "https://github.com/Sinono3/souvlaki"),
    ("discord-rich-presence", "Live Discord Now Playing status integration", "https://github.com/vionya/discord-rich-presence"),
    ("rfd", "Native OS file & folder picker dialogs", "https://github.com/PolyMeilex/rfd"),
    ("Plus Jakarta Sans & Pixelify Sans", "Display, UI, and Pixel theme typography", "https://fonts.google.com"),
];

pub fn render_credits_view(ui: &mut Ui, palette: &ThemePalette, covers: &CoverManager) {
    let time = ui.input(|i| i.time);
    let full = ui.max_rect();
    let pulse = (time * 1.1).sin() as f32 * 0.12 + 0.88;
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.22, full.min.y - 40.0),
        full.width().max(540.0) * 0.55 * pulse,
        widgets::with_alpha(palette.accent, (38.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 560.0;
        let pad = if compact { 18.0 } else { 40.0 };
        let w = (ui.available_width() - pad * 2.0).max(240.0);

        ui.add_space(if compact { 18.0 } else { 30.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_width(w);

                // Hero card
                let hero_h = if compact { 116.0 } else { 108.0 };
                let (hero_r, _) = ui.allocate_exact_size(vec2(w, hero_h), Sense::hover());
                if palette.is_liquid {
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        hero_r,
                        &[crate::liquid_glass::GlassPrim::rounded(hero_r, 22.0)],
                        0.0,
                        true,
                        0.0,
                    );
                    ui.painter().rect_filled(hero_r, 22.0, Color32::from_rgba_unmultiplied(10, 14, 28, 68));
                } else {
                    widgets::glass_surface(
                        ui.painter(),
                        hero_r,
                        16.0,
                        true,
                        false,
                        palette.bg_card,
                        palette.border_light,
                    );
                }
                let logo_sz = 56.0;
                let logo_r = Rect::from_min_size(
                    pos2(hero_r.min.x + 22.0, hero_r.center().y - logo_sz * 0.5),
                    vec2(logo_sz, logo_sz),
                );
                if let Some(tex) = covers.get_logo() {
                    widgets::artwork(ui, logo_r, Some(tex), 14.0, palette.bg_surface);
                } else {
                    widgets::artwork(ui, logo_r, None, 14.0, palette.bg_surface);
                }
                let tx = logo_r.max.x + 18.0;
                ui.painter().text(
                    pos2(tx, hero_r.center().y - 16.0),
                    Align2::LEFT_CENTER,
                    "UPHOLD",
                    FontId::new(26.0, widgets::bold()),
                    palette.text_primary,
                );
                let ver_label = format!("v{}", CURRENT_VERSION);
                let ver_r = Rect::from_min_size(pos2(tx + 114.0, hero_r.center().y - 26.0), vec2(56.0, 22.0));
                ui.painter().rect_filled(
                    ver_r,
                    11.0,
                    if palette.is_liquid { Color32::from_rgba_unmultiplied(12, 20, 42, 175) } else { widgets::with_alpha(palette.accent, 36) },
                );
                ui.painter().text(
                    ver_r.center(),
                    Align2::CENTER_CENTER,
                    ver_label,
                    FontId::new(11.5, widgets::semibold()),
                    if palette.is_liquid { Color32::from_rgb(215, 245, 255) } else { palette.accent },
                );
                widgets::text_fit(
                    ui.painter(),
                    pos2(tx, hero_r.center().y + 4.0),
                    (hero_r.max.x - tx - 18.0).max(80.0),
                    crate::i18n::t("Lightweight native cross-platform music player built in Rust"),
                    FontId::proportional(13.0),
                    palette.text_secondary,
                );

                ui.add_space(if palette.is_liquid { 22.0 } else { 18.0 });

                // Creator + Project Family cards
                let render_creator = |ui: &mut Ui, cw: f32| {
                    let (r, _) = ui.allocate_exact_size(vec2(cw, 136.0), Sense::hover());
                    if palette.is_liquid {
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            r,
                            &[crate::liquid_glass::GlassPrim::rounded(r, 20.0)],
                            0.0,
                            false,
                            0.0,
                        );
                        ui.painter().rect_filled(r, 20.0, Color32::from_rgba_unmultiplied(10, 14, 28, 66));
                    } else {
                        widgets::glass_surface(ui.painter(), r, 14.0, false, false, palette.bg_card, palette.border);
                    }
                    ui.painter().text(pos2(r.min.x + 20.0, r.min.y + 24.0), Align2::LEFT_CENTER, crate::i18n::t("CREATOR"), FontId::new(10.5, widgets::bold()), palette.accent);
                    ui.painter().text(pos2(r.min.x + 20.0, r.min.y + 50.0), Align2::LEFT_CENTER, "4blocksdown", FontId::new(19.0, widgets::bold()), palette.text_primary);
                    widgets::text_fit(ui.painter(), pos2(r.min.x + 20.0, r.min.y + 66.0), (cw - 40.0).max(80.0), crate::i18n::t("Design, architecture & development"), FontId::proportional(12.5), palette.text_secondary);
                    let btn_r = Rect::from_min_size(pos2(r.min.x + 20.0, r.max.y - 42.0), vec2(162.0, 30.0));
                    let resp = ui.interact(btn_r, ui.id().with("cred_github_btn"), Sense::click());
                    let fb = widgets::button_feedback(ui, &resp, btn_r.center(), 24.0, palette.accent);
                    let dr = Rect::from_center_size(btn_r.center(), btn_r.size() * fb);
                    ui.painter().rect_filled(
                        dr,
                        15.0,
                        if resp.hovered() {
                            widgets::with_alpha(palette.accent, 230)
                        } else if palette.is_liquid {
                            Color32::from_rgba_unmultiplied(14, 24, 48, 165)
                        } else {
                            widgets::with_alpha(palette.accent, 38)
                        },
                    );
                    ui.painter().text(
                        dr.center(),
                        Align2::CENTER_CENTER,
                        "github.com/4blocksdown",
                        FontId::new(11.5, widgets::semibold()),
                        if resp.hovered() || palette.is_liquid { Color32::WHITE } else { palette.accent },
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/4blocksdown"));
                    }
                };

                let render_family = |ui: &mut Ui, cw: f32| {
                    let (r, _) = ui.allocate_exact_size(vec2(cw, 136.0), Sense::hover());
                    if palette.is_liquid {
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            r,
                            &[crate::liquid_glass::GlassPrim::rounded(r, 20.0)],
                            0.0,
                            false,
                            0.0,
                        );
                        ui.painter().rect_filled(r, 20.0, Color32::from_rgba_unmultiplied(10, 14, 28, 66));
                    } else {
                        widgets::glass_surface(ui.painter(), r, 14.0, false, false, palette.bg_card, palette.border);
                    }
                    ui.painter().text(pos2(r.min.x + 20.0, r.min.y + 24.0), Align2::LEFT_CENTER, crate::i18n::t("THE UPHOLD PROJECT FAMILY"), FontId::new(10.5, widgets::bold()), palette.accent);
                    ui.painter().text(pos2(r.min.x + 20.0, r.min.y + 50.0), Align2::LEFT_CENTER, "upld.top", FontId::new(19.0, widgets::bold()), palette.text_primary);
                    widgets::text_fit(ui.painter(), pos2(r.min.x + 20.0, r.min.y + 66.0), (cw - 40.0).max(80.0), "Desktop · Android · Android Auto · Encore", FontId::proportional(12.5), palette.text_secondary);
                    let btn_r = Rect::from_min_size(pos2(r.min.x + 20.0, r.max.y - 42.0), vec2(128.0, 30.0));
                    let resp = ui.interact(btn_r, ui.id().with("cred_web_btn"), Sense::click());
                    let fb = widgets::button_feedback(ui, &resp, btn_r.center(), 24.0, palette.accent);
                    let dr = Rect::from_center_size(btn_r.center(), btn_r.size() * fb);
                    ui.painter().rect_filled(
                        dr,
                        15.0,
                        if resp.hovered() {
                            widgets::with_alpha(palette.accent, 230)
                        } else if palette.is_liquid {
                            Color32::from_rgba_unmultiplied(14, 24, 48, 165)
                        } else {
                            widgets::with_alpha(palette.accent, 38)
                        },
                    );
                    ui.painter().text(
                        dr.center(),
                        Align2::CENTER_CENTER,
                        crate::i18n::t("Visit upld.top"),
                        FontId::new(11.5, widgets::semibold()),
                        if resp.hovered() || palette.is_liquid { Color32::WHITE } else { palette.accent },
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://upld.top"));
                    }
                };

                if compact {
                    render_creator(ui, w);
                    ui.add_space(14.0);
                    render_family(ui, w);
                } else {
                    let gap = if palette.is_liquid { 18.0 } else { 14.0 };
                    let half = (w - gap) * 0.5;
                    ui.horizontal(|ui| {
                        render_creator(ui, half);
                        ui.add_space(gap);
                        render_family(ui, half);
                    });
                }

                ui.add_space(26.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t("Open-Source Dependencies & Services"))
                        .family(widgets::bold())
                        .size(16.5)
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t("Every active library and community service powering this build of UPHOLD."))
                        .size(12.5)
                        .color(palette.text_secondary),
                );
                ui.add_space(14.0);

                let cols = if compact { 1 } else { 2 };
                let gap = if palette.is_liquid { 14.0 } else { 10.0 };
                let col_w = if cols == 2 { (w - gap) * 0.5 } else { w };
                for chunk in DEPS.chunks(cols) {
                    ui.horizontal(|ui| {
                        for (ci, &(name, desc, url)) in chunk.iter().enumerate() {
                            if ci > 0 {
                                ui.add_space(gap);
                            }
                            let (r, resp) = ui.allocate_exact_size(vec2(col_w, 68.0), Sense::click());
                            let dr = if palette.is_liquid {
                                let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("dep_sq"), resp.is_pointer_button_down_on(), resp.hovered());
                                let rr = crate::liquid_glass::squash_rect(r, sq);
                                crate::liquid_glass::paint_liquid_group(
                                    ui.painter(),
                                    rr,
                                    &[crate::liquid_glass::GlassPrim::rounded(rr, 16.0)],
                                    0.0,
                                    resp.hovered(),
                                    sq.max(0.0),
                                );
                                ui.painter().rect_filled(rr, 16.0, Color32::from_rgba_unmultiplied(10, 14, 28, if resp.hovered() { 48 } else { 72 }));
                                rr
                            } else {
                                let fb = widgets::button_feedback(ui, &resp, r.center(), 24.0, palette.accent);
                                let rr = Rect::from_center_size(r.center(), r.size() * fb);
                                widgets::glass_surface(
                                    ui.painter(),
                                    rr,
                                    12.0,
                                    resp.hovered(),
                                    false,
                                    if resp.hovered() { palette.bg_hover } else { palette.bg_card },
                                    if resp.hovered() { widgets::with_alpha(palette.accent, 120) } else { palette.border },
                                );
                                rr
                            };
                            widgets::text_fit(
                                ui.painter(),
                                pos2(dr.min.x + 16.0, dr.min.y + 13.0),
                                (col_w - 46.0).max(60.0),
                                name,
                                FontId::new(13.5, widgets::semibold()),
                                if resp.hovered() { palette.accent } else { palette.text_primary },
                            );
                            widgets::text_fit(
                                ui.painter(),
                                pos2(dr.min.x + 16.0, dr.min.y + 35.0),
                                (col_w - 32.0).max(60.0),
                                desc,
                                FontId::proportional(11.5),
                                palette.text_secondary,
                            );
                            widgets::paint_icon(
                                ui.painter(),
                                Rect::from_center_size(pos2(dr.max.x - 18.0, dr.min.y + 21.0), vec2(11.0, 11.0)),
                                Icon::Fullscreen,
                                if resp.hovered() { palette.accent } else { palette.text_dim },
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                    });
                    ui.add_space(gap);
                }

                ui.add_space(40.0);
            });
        });
    });
}
