use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Track};
use crate::covers::CoverManager;
use crate::firebase::AiSuggestion;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

struct GenreMood<'a> {
    title: &'a str,
    tagline: &'a str,
    left_col: Color32,
    right_col: Color32,
    matcher: &'a str,
    cover: &'a str,
}

pub fn render_explore_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    tracks: &[Track],
    covers: &CoverManager,
    ai_suggestions: &[AiSuggestion],
    ai_status: Option<&str>,
    on_trigger_ai: &mut bool,
    on_play_track: &mut Option<Track>,
    on_open_album: &mut Option<Album>,
) {
    let time = ui.input(|i| i.time);
    let pulse = (time * 1.3).sin() as f32 * 0.12 + 0.88;
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.45, full.min.y - 40.0),
        full.width().max(600.0) * 0.6 * pulse,
        widgets::with_alpha(palette.accent, (38.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 16.0 } else { PAD };
        let w = ui.available_width() - pad * 2.0;
        ui.add_space(if compact { 16.0 } else { 30.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Explore")
                        .family(widgets::bold())
                        .size(if compact { 26.0 } else { 32.0 })
                        .color(palette.text_primary),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Curated sonic environments, discographies, and global radar.")
                        .size(13.5)
                        .color(palette.text_secondary),
                );
            });
        });

        ui.add_space(if compact { 18.0 } else { 26.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            let h = if compact { 176.0 } else { 210.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            let painter = ui.painter();

            let left = Color32::from_rgb(112, 52, 218);
            let right = Color32::from_rgb(26, 28, 40);
            widgets::rounded_gradient(painter, rect, 18.0, left, right);
            painter.rect_stroke(rect, 18.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));

            if compact {
                let art_w = 92.0;
                let art_rect = Rect::from_min_size(pos2(rect.min.x + 16.0, rect.min.y + 16.0), vec2(art_w, art_w));
                painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 10.0, Color32::from_black_alpha(80));
                widgets::artwork(ui, art_rect, covers.get("your_essentials"), 10.0, palette.bg_card);

                let tx = art_rect.max.x + 14.0;
                let max_w = (rect.max.x - tx - 14.0).max(80.0);
                painter.text(pos2(tx, rect.min.y + 26.0), Align2::LEFT_CENTER, "GLOBAL SPOTLIGHT", FontId::new(10.5, widgets::semibold()), Color32::from_white_alpha(180));
                widgets::text_fit(painter, pos2(tx, rect.min.y + 42.0), max_w, "Audiophile Master", FontId::new(20.0, widgets::bold()), Color32::WHITE);
                widgets::text_fit(painter, pos2(tx, rect.min.y + 72.0), max_w, "Uncompressed lossless clarity", FontId::proportional(12.5), Color32::from_white_alpha(190));

                let play_rect = Rect::from_min_size(pos2(rect.min.x + 16.0, rect.max.y - 50.0), vec2(134.0, 36.0));
                let play = ui.interact(play_rect, ui.id().with("exp_hero_play"), Sense::click());
                let bg = if play.hovered() { Color32::from_rgb(240, 240, 245) } else { Color32::WHITE };
                painter.rect_filled(play_rect, 18.0, bg);
                widgets::paint_icon(painter, Rect::from_center_size(pos2(play_rect.min.x + 26.0, play_rect.center().y), vec2(12.0, 12.0)), Icon::Play, Color32::from_rgb(12, 12, 14));
                painter.text(pos2(play_rect.min.x + 42.0, play_rect.center().y), Align2::LEFT_CENTER, "Listen Now", FontId::new(13.5, widgets::semibold()), Color32::from_rgb(12, 12, 14));
                if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = tracks.first().cloned();
                }
            } else {
                let art_w = h - 44.0;
                let art_rect = Rect::from_min_size(pos2(rect.min.x + 22.0, rect.min.y + 22.0), vec2(art_w, art_w));
                painter.rect_filled(art_rect.translate(vec2(0.0, 6.0)), 12.0, Color32::from_black_alpha(80));
                widgets::artwork(ui, art_rect, covers.get("your_essentials"), 12.0, palette.bg_card);

                let tx = art_rect.max.x + 28.0;
                let max_w = rect.max.x - tx - 30.0;
                painter.text(pos2(tx, rect.min.y + 36.0), Align2::LEFT_CENTER, "GLOBAL SPOTLIGHT", FontId::new(11.0, widgets::semibold()), Color32::from_white_alpha(170));
                widgets::text_fit(painter, pos2(tx, rect.min.y + 58.0), max_w, "Audiophile Master Collection", FontId::new(28.0, widgets::bold()), Color32::WHITE);
                widgets::text_fit(painter, pos2(tx, rect.min.y + 98.0), max_w, "Experience uncompressed lossless clarity curated specifically for high-end studio monitoring.", FontId::proportional(13.5), Color32::from_white_alpha(190));

                let play_rect = Rect::from_min_size(pos2(tx, rect.max.y - 58.0), vec2(136.0, 38.0));
                let play = ui.interact(play_rect, ui.id().with("exp_hero_play"), Sense::click());
                let bg = if play.hovered() { Color32::from_rgb(240, 240, 245) } else { Color32::WHITE };
                painter.rect_filled(play_rect, 19.0, bg);
                widgets::paint_icon(painter, Rect::from_center_size(pos2(play_rect.min.x + 28.0, play_rect.center().y), vec2(12.0, 12.0)), Icon::Play, Color32::from_rgb(12, 12, 14));
                painter.text(pos2(play_rect.min.x + 44.0, play_rect.center().y), Align2::LEFT_CENTER, "Listen Now", FontId::new(13.5, widgets::semibold()), Color32::from_rgb(12, 12, 14));
                if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = tracks.first().cloned();
                }
            }
        });

        ui.add_space(if compact { 24.0 } else { 34.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.label(egui::RichText::new("Sonic Moods & Genres").family(widgets::bold()).size(20.0).color(palette.text_primary));
        });
        ui.add_space(14.0);

        let genres = [
            GenreMood {
                title: "Darkwave & Synth",
                tagline: "Late night neon analog synthesizers",
                left_col: Color32::from_rgb(168, 85, 247),
                right_col: Color32::from_rgb(59, 130, 246),
                matcher: "m83",
                cover: "night_drive",
            },
            GenreMood {
                title: "Alternative & Indie",
                tagline: "The Neighbourhood, Tame Impala, Fontaines",
                left_col: Color32::from_rgb(236, 72, 153),
                right_col: Color32::from_rgb(139, 92, 246),
                matcher: "neighbourhood",
                cover: "wiped_out",
            },
            GenreMood {
                title: "Studio Pure Ambient",
                tagline: "Deep focus and meditative textures",
                left_col: Color32::from_rgb(16, 185, 129),
                right_col: Color32::from_rgb(6, 182, 212),
                matcher: "currents",
                cover: "currents",
            },
            GenreMood {
                title: "French Touch & Disco",
                tagline: "Daft Punk, Justice, and electronic disco",
                left_col: Color32::from_rgb(245, 158, 11),
                right_col: Color32::from_rgb(239, 68, 68),
                matcher: "daft punk",
                cover: "random_access_memories",
            },
            GenreMood {
                title: "ALT CTRL 2026",
                tagline: "Tomorrow's soundscape today",
                left_col: Color32::from_rgb(34, 197, 94),
                right_col: Color32::from_rgb(16, 185, 129),
                matcher: "dracula",
                cover: "alt_ctrl",
            },
            GenreMood {
                title: "Essential Master Cuts",
                tagline: "Lossless reference tracks for headphones",
                left_col: Color32::from_rgb(99, 102, 241),
                right_col: Color32::from_rgb(168, 85, 247),
                matcher: "",
                cover: "your_essentials",
            },
        ];

        let cols = if w > 900.0 { 3 } else if compact { 1 } else { 2 };
        let gap = if compact { 12.0 } else { 16.0 };
        let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;

        for chunk in genres.chunks(cols) {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                for (i, genre) in chunk.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, if compact { 92.0 } else { 110.0 }), Sense::click());
                    let painter = ui.painter();
                    let hovered = resp.hovered();

                    let l = widgets::mix(genre.left_col, Color32::BLACK, if hovered { 0.25 } else { 0.35 });
                    let r = widgets::mix(genre.right_col, Color32::BLACK, if hovered { 0.45 } else { 0.55 });
                    widgets::rounded_gradient(painter, rect, 14.0, l, r);
                    painter.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, Color32::from_white_alpha(if hovered { 28 } else { 12 })));

                    let art_sz = 68.0;
                    let art_rect = Rect::from_center_size(pos2(rect.max.x - art_sz / 2.0 - 14.0, rect.center().y), vec2(art_sz, art_sz));
                    painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 8.0, Color32::from_black_alpha(70));
                    widgets::artwork(ui, art_rect, covers.get(genre.cover), 8.0, palette.bg_card);

                    let tx = rect.min.x + 18.0;
                    let text_w = art_rect.min.x - tx - 12.0;
                    widgets::text_fit(painter, pos2(tx, rect.min.y + 24.0), text_w, genre.title, FontId::new(16.0, widgets::bold()), Color32::WHITE);
                    widgets::text_fit(painter, pos2(tx, rect.min.y + 54.0), text_w, genre.tagline, FontId::proportional(12.0), Color32::from_white_alpha(180));

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let m = genre.matcher;
                        let found = tracks
                            .iter()
                            .find(|t| !m.is_empty() && (t.title.to_lowercase().contains(m) || t.artist.to_lowercase().contains(m)))
                            .or(tracks.first());
                        if let Some(t) = found {
                            *on_play_track = Some(t.clone());
                        }
                    }
                }
            });
            ui.add_space(gap);
        }

        ui.add_space(20.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.label(egui::RichText::new("Featured Studio Releases").family(widgets::bold()).size(20.0).color(palette.text_primary));
        });
        ui.add_space(14.0);

        let releases = [
            ("Currents", "Tame Impala  ·  Album", "currents", "let it happen"),
            ("Random Access Memories", "Daft Punk  ·  Studio Master", "random_access_memories", "get lucky"),
            ("Wiped Out!", "The Neighbourhood  ·  Lossless", "wiped_out", "sweater weather"),
            ("Night Drive", "M83  ·  Original Master", "night_drive", "midnight city"),
        ];

        let rel_cols = if compact { 2 } else { 4 };
        let rel_gap = if compact { 12.0 } else { 20.0 };
        let rel_w = if compact {
            (w - rel_gap) * 0.5
        } else {
            ((w - rel_gap * 3.0) / 4.0).min(170.0)
        };
        for chunk in releases.chunks(rel_cols) {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                for (i, (title, sub, cover_key, match_term)) in chunk.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(rel_gap);
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(rel_w, rel_w + 54.0), Sense::click());
                    let art_rect = Rect::from_min_size(rect.min, vec2(rel_w, rel_w));
                    let painter = ui.painter();

                    if resp.hovered() {
                        painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 10.0, Color32::from_black_alpha(80));
                    }
                    widgets::artwork(ui, art_rect, covers.get(cover_key), 10.0, palette.bg_card);
                    if palette.is_liquid {
                        painter.rect_stroke(
                            art_rect,
                            10.0,
                            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(210, 242, 255, if resp.hovered() { 165 } else { 85 })),
                        );
                    }

                    if resp.hovered() {
                        let btn_center = pos2(art_rect.max.x - 26.0, art_rect.max.y - 26.0);
                        painter.circle_filled(btn_center, 18.0, Color32::WHITE);
                        widgets::paint_icon(painter, Rect::from_center_size(btn_center + vec2(1.0, 0.0), vec2(12.0, 12.0)), Icon::Play, Color32::from_rgb(12, 12, 14));
                    }

                    let ty = art_rect.max.y + 10.0;
                    widgets::text_fit(painter, pos2(rect.min.x, ty), rel_w, title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                    widgets::text_fit(painter, pos2(rect.min.x, ty + 20.0), rel_w, sub, FontId::proportional(12.0), palette.text_secondary);

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        let artist_name = sub.split("  ·  ").next().unwrap_or(sub).trim().to_string();
                        let matched_tracks: Vec<Track> = tracks
                            .iter()
                            .filter(|t| {
                                t.title.to_lowercase().contains(match_term)
                                    || t.artist.to_lowercase().contains(&artist_name.to_lowercase())
                                    || t.album.as_deref().map(|a| a.to_lowercase().contains(&title.to_lowercase())).unwrap_or(false)
                            })
                            .cloned()
                            .collect();
                        *on_open_album = Some(Album {
                            id: format!("explore-{}", cover_key),
                            title: (*title).to_string(),
                            artist: artist_name,
                            year: None,
                            artwork_url: matched_tracks.first().and_then(|t| t.artwork_url.clone()),
                            track_count: matched_tracks.len(),
                            tracks: matched_tracks,
                        });
                    }
                }
            });
            ui.add_space(if compact { 14.0 } else { 0.0 });
        }

        ui.add_space(28.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            let card_pad = if compact { 16.0 } else { 22.0 };
            egui::Frame::none()
                .fill(palette.bg_card)
                .stroke(Stroke::new(1.0_f32, palette.border_light))
                .rounding(14.0)
                .inner_margin(egui::Margin::same(card_pad))
                .show(ui, |ui| {
                    ui.set_width((w - card_pad * 2.0).max(200.0));
                    if compact {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("AI Song Suggestions").family(widgets::bold()).size(17.0).color(palette.text_primary));
                            ui.add(egui::Label::new(egui::RichText::new("Personalized track recommendations generated from your listening library.").size(12.5).color(palette.text_secondary)).wrap());
                            ui.add_space(12.0);
                            let btn = widgets::pill_button(
                                ui,
                                ui.id().with("explore_ai_compact"),
                                "Suggest Songs",
                                vec2(140.0, 34.0),
                                8.0,
                                palette.accent,
                                Color32::WHITE,
                                Color32::WHITE,
                                true,
                                true,
                            );
                            if btn.clicked() {
                                *on_trigger_ai = true;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("AI Song Suggestions").family(widgets::bold()).size(18.0).color(palette.text_primary));
                                ui.label(egui::RichText::new("Personalized track recommendations generated from your listening library.").size(12.5).color(palette.text_secondary));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = widgets::pill_button(
                                    ui,
                                    ui.id().with("explore_ai_desktop"),
                                    "Suggest Songs",
                                    vec2(140.0, 34.0),
                                    8.0,
                                    palette.accent,
                                    Color32::WHITE,
                                    Color32::WHITE,
                                    true,
                                    true,
                                );
                                if btn.clicked() {
                                    *on_trigger_ai = true;
                                }
                            });
                        });
                    }

                    if let Some(status) = ai_status {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(status).size(12.0).color(palette.text_dim));
                    }

                    if !ai_suggestions.is_empty() {
                        ui.add_space(12.0);
                        for (idx, sug) in ai_suggestions.iter().enumerate() {
                            let (row_r, row_resp) = ui.allocate_exact_size(vec2((w - 60.0).max(220.0), 46.0), Sense::click());
                            if row_resp.hovered() {
                                ui.painter().rect_filled(row_r, 8.0, palette.bg_hover);
                            }
                            let p = ui.painter();
                            p.text(pos2(row_r.min.x + 12.0, row_r.center().y), Align2::LEFT_CENTER, format!("{}", idx + 1), FontId::proportional(12.5), palette.text_dim);
                            p.text(pos2(row_r.min.x + 38.0, row_r.min.y + 15.0), Align2::LEFT_CENTER, &sug.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                            p.text(pos2(row_r.min.x + 38.0, row_r.min.y + 32.0), Align2::LEFT_CENTER, format!("{}  ·  {}", sug.artist, sug.reason), FontId::proportional(11.5), palette.text_secondary);

                            if row_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                let mut tr = Track::new(format!("ai_{}", idx), sug.title.clone(), sug.artist.clone());
                                tr.album = Some("AI Discovery".to_string());
                                tr.duration = 210.0;
                                tr.stream_url = Some(uphold_ytdlp::music_search_url(&format!("{} {}", sug.artist, sug.title)));
                                tr.source = "youtube".to_string();
                                *on_play_track = Some(tr);
                            }
                        }
                    }
                });
        });

        ui.add_space(48.0);
    });
}
