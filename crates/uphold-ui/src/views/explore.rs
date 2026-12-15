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

#[allow(clippy::too_many_arguments)]
pub fn render_explore_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    tracks: &[Track],
    featured_releases: &[Album],
    trending_tracks: &[Track],
    top_picks: &[Track],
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
                    egui::RichText::new(crate::i18n::t("Explore"))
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
            if palette.is_liquid {
                crate::liquid_glass::paint_liquid_group(
                    painter,
                    rect,
                    &[crate::liquid_glass::GlassPrim::rounded(rect, 22.0)],
                    0.0,
                    false,
                    0.0,
                );
                painter.rect_filled(rect, 22.0, Color32::from_rgba_unmultiplied(108, 60, 210, 36));
            } else {
                widgets::rounded_gradient(painter, rect, 18.0, left, right);
                painter.rect_stroke(rect, 18.0, Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
            }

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
                let (draw_play, tc) = if palette.is_liquid {
                    let sq = crate::liquid_glass::spring_squash(ui, play.id.with("sq"), play.is_pointer_button_down_on(), play.hovered());
                    let dp = crate::liquid_glass::squash_rect(play_rect, sq);
                    crate::liquid_glass::paint_liquid_group(
                        painter,
                        dp,
                        &[crate::liquid_glass::GlassPrim::rounded(dp, 19.0)],
                        0.0,
                        play.hovered(),
                        sq.max(0.0),
                    );
                    (dp, Color32::WHITE)
                } else {
                    let fb = widgets::button_feedback(ui, &play, play_rect.center(), 30.0, Color32::WHITE);
                    let dp = Rect::from_center_size(play_rect.center(), play_rect.size() * fb);
                    let bg = if play.hovered() { Color32::from_rgb(240, 240, 245) } else { Color32::WHITE };
                    painter.rect_filled(dp, 19.0, bg);
                    (dp, Color32::from_rgb(12, 12, 14))
                };
                widgets::paint_icon(painter, Rect::from_center_size(pos2(draw_play.min.x + 28.0, draw_play.center().y), vec2(12.0, 12.0)), Icon::Play, if palette.is_liquid { palette.accent } else { tc });
                painter.text(pos2(draw_play.min.x + 44.0, draw_play.center().y), Align2::LEFT_CENTER, "Listen Now", FontId::new(13.5, widgets::semibold()), tc);
                if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_play_track = tracks.first().cloned();
                }
            }
        });

        ui.add_space(if compact { 24.0 } else { 34.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.label(egui::RichText::new(crate::i18n::t("Sonic Moods & Genres")).family(widgets::bold()).size(20.0).color(palette.text_primary));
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
        let gap = if compact { 14.0 } else if palette.is_liquid { 22.0 } else { 16.0 };
        let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;

        for chunk in genres.chunks(cols) {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                for (i, genre) in chunk.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, if compact { 92.0 } else { 114.0 }), Sense::click());
                    let painter = ui.painter();
                    let hovered = resp.hovered();

                    let draw_rect = if palette.is_liquid {
                        let sq = crate::liquid_glass::spring_squash(ui, resp.id.with("mood_sq"), resp.is_pointer_button_down_on(), hovered);
                        let dr = crate::liquid_glass::squash_rect(rect, sq);
                        crate::liquid_glass::paint_liquid_group(
                            painter,
                            dr,
                            &[crate::liquid_glass::GlassPrim::rounded(dr, 18.0)],
                            0.0,
                            hovered,
                            sq.max(0.0),
                        );
                        painter.rect_filled(dr, 18.0, widgets::with_alpha(genre.left_col, if hovered { 54 } else { 36 }));
                        dr
                    } else {
                        let fb = widgets::button_feedback(ui, &resp, rect.center(), 42.0, genre.left_col);
                        let dr = Rect::from_center_size(rect.center(), rect.size() * (0.98 + 0.02 * fb));
                        let l = widgets::mix(genre.left_col, Color32::BLACK, if hovered { 0.25 } else { 0.35 });
                        let r = widgets::mix(genre.right_col, Color32::BLACK, if hovered { 0.45 } else { 0.55 });
                        widgets::rounded_gradient(painter, dr, 14.0, l, r);
                        painter.rect_stroke(dr, 14.0, Stroke::new(1.0_f32, Color32::from_white_alpha(if hovered { 28 } else { 12 })));
                        dr
                    };

                    let matched_track = tracks
                        .iter()
                        .chain(top_picks.iter())
                        .chain(trending_tracks.iter())
                        .find(|t| {
                            !genre.matcher.is_empty()
                                && (t.title.to_lowercase().contains(genre.matcher)
                                    || t.artist.to_lowercase().contains(genre.matcher))
                        })
                        .or_else(|| top_picks.get(i))
                        .or_else(|| trending_tracks.get(i))
                        .or_else(|| tracks.get(i));
                    let art_tex = matched_track.and_then(|t| covers.get_for_track(t));
                    let _ = genre.cover;
                    let art_sz = 68.0;
                    let art_rect = Rect::from_center_size(pos2(draw_rect.max.x - art_sz / 2.0 - 14.0, draw_rect.center().y), vec2(art_sz, art_sz));
                    painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 8.0, Color32::from_black_alpha(70));
                    widgets::artwork(ui, art_rect, art_tex, 8.0, palette.bg_card);

                    let tx = draw_rect.min.x + 18.0;
                    let text_w = art_rect.min.x - tx - 12.0;
                    widgets::text_fit(painter, pos2(tx, draw_rect.min.y + 24.0), text_w, genre.title, FontId::new(16.0, widgets::bold()), Color32::WHITE);
                    widgets::text_fit(painter, pos2(tx, draw_rect.min.y + 54.0), text_w, genre.tagline, FontId::proportional(12.0), Color32::from_white_alpha(190));

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if let Some(t) = matched_track.cloned().or_else(|| tracks.first().cloned()) {
                            *on_play_track = Some(t);
                        }
                    }
                }
            });
            ui.add_space(gap);
        }

        ui.add_space(20.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.label(egui::RichText::new("Featured New Releases").family(widgets::bold()).size(20.0).color(palette.text_primary));
        });
        ui.add_space(14.0);

        if featured_releases.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(egui::RichText::new("Fetching new releases...").size(13.0).color(palette.text_secondary));
            });
        } else {
            let rel_cols = if compact { 2 } else { 4 };
            let rel_gap = if compact { 12.0 } else { 20.0 };
            let rel_w = if compact {
                (w - rel_gap) * 0.5
            } else {
                ((w - rel_gap * 3.0) / 4.0).min(170.0)
            };
            for chunk in featured_releases.iter().take(8).collect::<Vec<_>>().chunks(rel_cols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for (i, alb) in chunk.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(rel_gap);
                        }
                        let (rect, resp) = ui.allocate_exact_size(vec2(rel_w, rel_w + 54.0), Sense::click());
                        let art_rect = Rect::from_min_size(rect.min, vec2(rel_w, rel_w));
                        let painter = ui.painter();

                        if resp.hovered() {
                            painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 10.0, Color32::from_black_alpha(80));
                        }
                        widgets::artwork(ui, art_rect, covers.get_for_album(alb), 10.0, palette.bg_card);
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

                        let sub = match alb.year {
                            Some(y) if y > 0 => format!("{}  ·  {}", alb.artist, y),
                            _ => alb.artist.clone(),
                        };
                        let ty = art_rect.max.y + 10.0;
                        widgets::text_fit(painter, pos2(rect.min.x, ty), rel_w, &alb.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                        widgets::text_fit(painter, pos2(rect.min.x, ty + 20.0), rel_w, &sub, FontId::proportional(12.0), palette.text_secondary);

                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_open_album = Some((*alb).clone());
                        }
                    }
                });
                ui.add_space(if compact { 14.0 } else { 6.0 });
            }
        }

        if !trending_tracks.is_empty() {
            ui.add_space(26.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(egui::RichText::new("Trending Charts").family(widgets::bold()).size(20.0).color(palette.text_primary));
            });
            ui.add_space(12.0);
            for (idx, tr) in trending_tracks.iter().take(10).enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (row_r, row_resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
                    if row_resp.hovered() {
                        ui.painter().rect_filled(row_r, 10.0, palette.bg_hover);
                    }
                    let art_r = Rect::from_min_size(pos2(row_r.min.x + 36.0, row_r.center().y - 19.0), vec2(38.0, 38.0));
                    widgets::artwork(ui, art_r, covers.get_for_track(tr), 6.0, palette.bg_card);
                    let p = ui.painter();
                    p.text(pos2(row_r.min.x + 12.0, row_r.center().y), Align2::LEFT_CENTER, format!("{:02}", idx + 1), FontId::new(12.5, widgets::bold()), palette.text_dim);
                    let tx = art_r.max.x + 12.0;
                    let tw = (row_r.max.x - tx - 24.0).max(80.0);
                    widgets::text_fit(p, pos2(tx, row_r.min.y + 10.0), tw, &tr.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                    widgets::text_fit(p, pos2(tx, row_r.min.y + 29.0), tw, &tr.artist, FontId::proportional(12.0), palette.text_secondary);
                    if row_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_play_track = Some(tr.clone());
                    }
                });
            }
        }

        ui.add_space(28.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            let card_pad = if compact { 16.0 } else { 22.0 };
            let ai_rect_id = ui.id().with("explore_ai_card_rect");
            let prev_rect: Option<Rect> = ui.ctx().data_mut(|d| d.get_temp(ai_rect_id));
            let frame_resp = egui::Frame::none()
                .fill(if palette.is_liquid { Color32::TRANSPARENT } else { palette.bg_card })
                .stroke(if palette.is_liquid { Stroke::NONE } else { Stroke::new(1.0_f32, palette.border_light) })
                .rounding(if palette.is_liquid { 20.0 } else { 14.0 })
                .inner_margin(egui::Margin::same(card_pad))
                .show(ui, |ui| {
                    if palette.is_liquid {
                        let est_h = prev_rect.map(|r| r.height()).unwrap_or(if compact { 126.0 } else { 88.0 });
                        let origin = ui.cursor().min - vec2(card_pad, card_pad);
                        let bg_r = Rect::from_min_size(origin, vec2(w, est_h));
                        crate::liquid_glass::paint_liquid_group(
                            ui.painter(),
                            bg_r,
                            &[crate::liquid_glass::GlassPrim::rounded(bg_r, 20.0)],
                            0.0,
                            false,
                            0.0,
                        );
                    }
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
            ui.ctx().data_mut(|d| d.insert_temp(ai_rect_id, frame_resp.response.rect));
        });

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}
