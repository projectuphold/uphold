use chrono::Timelike;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Ui};
use uphold_core::models::{Album, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

struct Pick<'a> {
    badge: &'a str,
    title: &'a str,
    subtitle: &'a str,
    cover: &'a str,
    matcher: &'a str,
}

pub fn render_home_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    user_name: &str,
    liked_count: usize,
    recently_played: &[Track],
    featured_tracks: &[Track],
    covers: &CoverManager,
    on_play_track: &mut Option<Track>,
    on_open_album: &mut Option<Album>,
    on_toggle_fullscreen: &mut bool,
) {
    let hero_track = recently_played.first().or(featured_tracks.first()).cloned();
    let tint = hero_track
        .as_ref()
        .map(|t| covers.color_for_track(t))
        .unwrap_or(palette.accent);

    let time = ui.input(|i| i.time);
    let pulse = (time * 1.3).sin() as f32 * 0.12 + 0.88;
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.25, full.min.y - 40.0),
        full.width().max(600.0) * 0.6 * pulse,
        widgets::with_alpha(tint, (46.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let pad = if ui.available_width() < 540.0 { 20.0 } else { PAD };
            let content_w = (ui.available_width() - pad * 2.0).max(200.0);
            ui.add_space(if pad < 24.0 { 20.0 } else { 30.0 });

            let hour = chrono::Local::now().hour();
            let greeting = match hour {
                5..=11 => "Good morning",
                12..=17 => "Good afternoon",
                _ => "Good evening",
            };
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}, {}", greeting, user_name))
                            .family(widgets::bold())
                            .size(if pad < 24.0 { 24.0 } else { 30.0 })
                            .color(palette.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new("Here's what's been on repeat lately.")
                            .size(13.5)
                            .color(palette.text_secondary),
                    );
                });
            });

            ui.add_space(if pad < 24.0 { 18.0 } else { 24.0 });

            if let Some(track) = &hero_track {
                hero(ui, palette, covers, track, tint, pad, content_w, on_play_track, on_toggle_fullscreen);
                ui.add_space(if pad < 24.0 { 24.0 } else { 36.0 });
            }

            section_header(ui, palette, pad, "Top picks for you");
            let picks = [
                Pick { badge: "Made for you", title: "Your Essentials", subtitle: "The Neighbourhood, Tame Impala, Daft Punk", cover: "your_essentials", matcher: "" },
                Pick { badge: "New release", title: "Dracula", subtitle: "Tame Impala", cover: "dracula", matcher: "dracula" },
                Pick { badge: "We recommend", title: "ALT CTRL 2026", subtitle: "The best of alternative", cover: "alt_ctrl", matcher: "neighbourhood" },
                Pick { badge: "Featured album", title: "Random Access Memories", subtitle: "Daft Punk", cover: "random_access_memories", matcher: "daft punk" },
                Pick { badge: "Mix", title: "Night Drive", subtitle: "M83, Kavinsky and more", cover: "night_drive", matcher: "m83" },
                Pick { badge: "Album", title: "Currents", subtitle: "Tame Impala", cover: "currents", matcher: "let it happen" },
            ];
            let card_gap = if pad < 24.0 { 14.0 } else { 20.0 };
            let (cols, card_w) = grid_dims(content_w, if pad < 24.0 { 140.0 } else { 170.0 }, 230.0, card_gap);
            let essentials_collage = covers.collage_for_tracks(featured_tracks);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                for (i, pick) in picks.iter().take(cols).enumerate() {
                    if i > 0 {
                        ui.add_space(card_gap);
                    }
                    let m = pick.matcher;
                    let matched_tex = if !m.is_empty() {
                        featured_tracks
                            .iter()
                            .find(|t| t.title.to_lowercase().contains(m) || t.artist.to_lowercase().contains(m))
                            .and_then(|t| covers.get_for_track(t))
                    } else {
                        None
                    };
                    let tex = matched_tex.or_else(|| covers.get(pick.cover));
                    let collage = if pick.cover == "your_essentials" && !essentials_collage.is_empty() {
                        essentials_collage.as_slice()
                    } else {
                        &[]
                    };
                    let resp = cover_card_with_collage(ui, palette, card_w, tex, collage, Some(pick.badge), pick.title, pick.subtitle);
                    if resp.clicked() {
                        let matching: Vec<Track> = if m.is_empty() {
                            featured_tracks.to_vec()
                        } else {
                            featured_tracks
                                .iter()
                                .filter(|t| {
                                    t.title.to_lowercase().contains(m)
                                        || t.artist.to_lowercase().contains(m)
                                        || t.album.as_deref().unwrap_or("").to_lowercase().contains(m)
                                })
                                .cloned()
                                .collect()
                        };
                        let art_url = matching.first().and_then(|t| t.artwork_url.clone());
                        *on_open_album = Some(Album {
                            id: format!("pick_{}", pick.cover),
                            title: pick.title.to_string(),
                            artist: pick.subtitle.to_string(),
                            year: None,
                            artwork_url: art_url,
                            track_count: matching.len(),
                            tracks: matching,
                        });
                    }
                }
            });

            ui.add_space(if pad < 24.0 { 26.0 } else { 36.0 });
            section_header(ui, palette, pad, "Quick picks");
            let qcols = if content_w > 980.0 { 3 } else if content_w < 460.0 { 1 } else { 2 };
            let gap = if pad < 24.0 { 10.0 } else { 14.0 };
            let pill_w = (content_w - gap * (qcols as f32 - 1.0)) / qcols as f32;
            let liked_label = format!("{} songs", liked_count);
            let mut items: Vec<(String, String, Option<Track>, bool)> = vec![(
                "Liked Songs".to_owned(),
                liked_label,
                featured_tracks.iter().find(|t| t.liked).cloned().or(featured_tracks.first().cloned()),
                true,
            )];
            for t in featured_tracks.iter().take((qcols * 2).max(4) - 1) {
                items.push((t.title.clone(), t.artist.clone(), Some(t.clone()), false));
            }
            for row in items.chunks(qcols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for (i, (title, sub, track, is_liked)) in row.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(gap);
                        }
                        let tex = track.as_ref().and_then(|t| covers.get_for_track(t));
                        let resp = quick_pill(ui, palette, pill_w, title, sub, tex, *is_liked);
                        if resp.clicked() {
                            if let Some(t) = track {
                                *on_play_track = Some(t.clone());
                            }
                        }
                    }
                });
                ui.add_space(gap - 4.0);
            }

            if !recently_played.is_empty() {
                ui.add_space(30.0);
                section_header(ui, palette, pad, "Recently played");
                let (cols, card_w) = grid_dims(content_w, if pad < 24.0 { 140.0 } else { 150.0 }, 200.0, card_gap);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for (i, t) in recently_played.iter().take(cols).enumerate() {
                        if i > 0 {
                            ui.add_space(card_gap);
                        }
                        let resp = cover_card(ui, palette, card_w, covers.get_for_track(t), None, &t.title, &t.artist);
                        if resp.clicked() {
                            *on_play_track = Some(t.clone());
                        }
                    }
                });
            }

            ui.add_space(48.0);
        });
}

fn grid_dims(width: f32, min_w: f32, max_w: f32, gap: f32) -> (usize, f32) {
    let mut cols = ((width + gap) / (min_w + gap)).floor().max(2.0) as usize;
    let mut w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    while w > max_w {
        cols += 1;
        w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    }
    (cols, w)
}

fn section_header(ui: &mut Ui, palette: &ThemePalette, pad: f32, title: &str) {
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.label(
            egui::RichText::new(title)
                .family(widgets::bold())
                .size(20.0)
                .color(palette.text_primary),
        );
    });
    ui.add_space(12.0);
}

#[allow(clippy::too_many_arguments)]
fn hero(
    ui: &mut Ui,
    palette: &ThemePalette,
    covers: &CoverManager,
    track: &Track,
    tint: Color32,
    pad: f32,
    width: f32,
    on_play_track: &mut Option<Track>,
    on_toggle_fullscreen: &mut bool,
) {
    let compact = width < 460.0;
    ui.horizontal(|ui| {
        ui.add_space(pad);
        let h = if compact { 194.0 } else { 236.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        let painter = ui.painter();
        let left = widgets::mix(palette.bg_card, tint, if palette.is_liquid { 0.34 } else { 0.42 });
        let right = widgets::mix(palette.bg_card, tint, if palette.is_liquid { 0.10 } else { 0.08 });
        widgets::rounded_gradient(painter, rect, 18.0, left, right);
        if palette.is_liquid {
            widgets::glass_surface(painter, rect, 18.0, false, true, left, palette.border);
        } else {
            painter.rect_stroke(rect, 18.0, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(14)));
        }

        let art_pad = if compact { 16.0 } else { 28.0 };
        let art_sz = if compact { 96.0 } else { h - 56.0 };
        let art = Rect::from_min_size(pos2(rect.min.x + art_pad, rect.min.y + art_pad), vec2(art_sz, art_sz));
        painter.rect_filled(art.translate(vec2(0.0, 6.0)).expand(2.0), 12.0, Color32::from_black_alpha(70));
        widgets::artwork(ui, art, covers.get_for_track(track), 10.0, palette.bg_hover);

        let tx = art.max.x + if compact { 14.0 } else { 32.0 };
        let max_w = (rect.max.x - tx - art_pad).max(80.0);
        let painter = ui.painter();
        let pill1 = Rect::from_min_size(pos2(tx, art.min.y + 4.0), vec2(if compact { 114.0 } else { 126.0 }, 22.0));
        painter.rect_filled(pill1, 11.0, widgets::with_alpha(palette.accent, 42));
        painter.text(pill1.center(), Align2::CENTER_CENTER, "NOW SPOTLIGHTED", FontId::new(if compact { 9.5 } else { 10.0 }, widgets::bold()), Color32::WHITE);
        if !compact {
            let pill2 = Rect::from_min_size(pos2(pill1.max.x + 8.0, art.min.y + 4.0), vec2(108.0, 22.0));
            painter.rect_filled(pill2, 11.0, Color32::from_white_alpha(20));
            painter.text(pill2.center(), Align2::CENTER_CENTER, "SYNCED LYRICS", FontId::new(10.0, widgets::semibold()), Color32::from_white_alpha(210));
        }

        widgets::text_fit(
            painter,
            pos2(tx, art.min.y + if compact { 32.0 } else { 38.0 }),
            max_w,
            &track.title,
            FontId::new(if compact { 20.0 } else { 32.0 }, widgets::bold()),
            Color32::WHITE,
        );
        let sub = match &track.album {
            Some(a) if !a.is_empty() => format!("{}  ·  {}", track.artist, a),
            _ => track.artist.clone(),
        };
        widgets::text_fit(
            painter,
            pos2(tx, art.min.y + if compact { 60.0 } else { 84.0 }),
            max_w,
            &sub,
            FontId::proportional(if compact { 12.5 } else { 14.5 }),
            Color32::from_white_alpha(190),
        );

        let bx = if compact { rect.min.x + art_pad } else { tx };
        let by = if compact { art.max.y + 38.0 } else { art.max.y - 22.0 };
        let play_w = if compact { 118.0 } else { 124.0 };
        let play_h = if compact { 36.0 } else { 40.0 };
        let play_rect = Rect::from_min_size(pos2(bx, by - play_h * 0.5), vec2(play_w, play_h));
        let play = ui.interact(play_rect, ui.id().with("hero_play"), Sense::click());
        let lyr_w = if compact { 118.0 } else { 162.0 };
        let lyr_rect = Rect::from_min_size(pos2(play_rect.max.x + 10.0, by - play_h * 0.5), vec2(lyr_w, play_h));
        let lyr = ui.interact(lyr_rect, ui.id().with("hero_lyrics"), Sense::click());

        let p_fb = widgets::button_feedback(ui, &play, play_rect.center(), 36.0, Color32::WHITE);
        let l_fb = widgets::button_feedback(ui, &lyr, lyr_rect.center(), 36.0, palette.accent);

        let (draw_play, draw_lyr) = if palette.is_liquid {
            let p_sq = crate::liquid_glass::spring_squash(ui, play.id.with("lg_sq"), play.is_pointer_button_down_on(), play.hovered());
            let l_sq = crate::liquid_glass::spring_squash(ui, lyr.id.with("lg_sq"), lyr.is_pointer_button_down_on(), lyr.hovered());
            let dp = crate::liquid_glass::squash_rect(play_rect, p_sq);
            let dl = crate::liquid_glass::squash_rect(lyr_rect, l_sq);
            let bridge_k = 14.0 + (p_sq.max(l_sq)).max(0.0) * 6.0;
            crate::liquid_glass::paint_liquid_group(
                ui.painter(),
                dp.union(dl),
                &[
                    crate::liquid_glass::GlassPrim::rounded(dp, play_h * 0.5),
                    crate::liquid_glass::GlassPrim::rounded(dl, play_h * 0.5),
                ],
                bridge_k,
                play.hovered() || lyr.hovered(),
                p_sq.max(l_sq).max(0.0),
            );
            (dp, dl)
        } else {
            let dp = Rect::from_center_size(play_rect.center(), play_rect.size() * p_fb);
            let dl = Rect::from_center_size(lyr_rect.center(), lyr_rect.size() * l_fb);
            let bg = if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.14) } else { palette.accent };
            ui.painter().rect_filled(dp, dp.height() * 0.5, bg);
            ui.painter().rect_filled(dl, dl.height() * 0.5, Color32::from_white_alpha(if lyr.hovered() { 38 } else { 20 }));
            ui.painter().rect_stroke(dl, dl.height() * 0.5, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(28)));
            (dp, dl)
        };

        let play_tc = Color32::WHITE;
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(draw_play.min.x + 24.0, draw_play.center().y), vec2(12.0, 12.0)),
            Icon::Play,
            if palette.is_liquid { palette.accent } else { play_tc },
        );
        ui.painter().text(
            pos2(draw_play.min.x + 40.0, draw_play.center().y),
            Align2::LEFT_CENTER,
            "Play Now",
            FontId::new(13.5, widgets::semibold()),
            play_tc,
        );
        if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on_play_track = Some(track.clone());
        }

        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(draw_lyr.min.x + 22.0, draw_lyr.center().y), vec2(14.0, 14.0)),
            Icon::Lyrics,
            Color32::WHITE,
        );
        ui.painter().text(
            pos2(draw_lyr.min.x + 38.0, draw_lyr.center().y),
            Align2::LEFT_CENTER,
            if compact { "Lyrics" } else { "Fullscreen Lyrics" },
            FontId::new(13.0, widgets::semibold()),
            Color32::WHITE,
        );
        if lyr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on_play_track = Some(track.clone());
            *on_toggle_fullscreen = true;
        }
    });
}

fn cover_card(
    ui: &mut Ui,
    palette: &ThemePalette,
    w: f32,
    tex: Option<&egui::TextureHandle>,
    badge: Option<&str>,
    title: &str,
    subtitle: &str,
) -> Response {
    cover_card_with_collage(ui, palette, w, tex, &[], badge, title, subtitle)
}

#[allow(clippy::too_many_arguments)]
fn cover_card_with_collage(
    ui: &mut Ui,
    palette: &ThemePalette,
    w: f32,
    tex: Option<&egui::TextureHandle>,
    collage: &[&egui::TextureHandle],
    badge: Option<&str>,
    title: &str,
    subtitle: &str,
) -> Response {
    let text_h = if badge.is_some() { 62.0 } else { 46.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w + text_h), Sense::click());
    let img = Rect::from_min_size(rect.min, vec2(w, w));
    let hovered = resp.hovered();

    if hovered {
        ui.painter().rect_filled(img.translate(vec2(0.0, 8.0)).shrink(6.0), 12.0, Color32::from_black_alpha(90));
    }
    if !collage.is_empty() {
        widgets::artwork_collage(ui, img, collage, 10.0, palette.bg_card);
    } else {
        widgets::artwork(ui, img, tex, 10.0, palette.bg_card);
    }
    let rim_col = if palette.is_liquid {
        Color32::from_rgba_unmultiplied(220, 244, 255, if hovered { 170 } else { 88 })
    } else {
        Color32::from_white_alpha(12)
    };
    ui.painter().rect_stroke(img, 10.0, egui::Stroke::new(if palette.is_liquid { 1.2_f32 } else { 1.0_f32 }, rim_col));

    if hovered {
        ui.painter().rect_filled(img, 10.0, Color32::from_black_alpha(40));
        let c = pos2(img.max.x - 28.0, img.max.y - 28.0);
        ui.painter().circle_filled(c + vec2(0.0, 2.0), 21.0, Color32::from_black_alpha(80));
        ui.painter().circle_filled(c, 20.0, palette.accent);
        widgets::paint_icon(ui.painter(), Rect::from_center_size(c + vec2(1.5, 0.0), vec2(14.0, 14.0)), Icon::Play, Color32::WHITE);
    }

    let painter = ui.painter();
    let mut y = img.max.y + 10.0;
    if let Some(b) = badge {
        painter.text(pos2(img.min.x, y + 6.0), Align2::LEFT_CENTER, b.to_uppercase(), FontId::new(10.5, widgets::semibold()), palette.text_dim);
        y += 16.0;
    }
    widgets::text_fit(painter, pos2(img.min.x, y), w, title, FontId::new(14.0, widgets::semibold()), palette.text_primary);
    widgets::text_fit(painter, pos2(img.min.x, y + 20.0), w, subtitle, FontId::proportional(12.5), palette.text_secondary);

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn quick_pill(
    ui: &mut Ui,
    palette: &ThemePalette,
    w: f32,
    title: &str,
    subtitle: &str,
    tex: Option<&egui::TextureHandle>,
    is_liked: bool,
) -> Response {
    let h = 60.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    widgets::glass_surface(
        painter,
        rect,
        if palette.is_liquid { 16.0 } else { 10.0 },
        hovered,
        palette.is_liquid,
        if hovered { palette.bg_hover } else { widgets::with_alpha(palette.bg_card, 220) },
        Color32::TRANSPARENT,
    );

    let art = Rect::from_min_size(pos2(rect.min.x + 8.0, rect.min.y + 8.0), vec2(h - 16.0, h - 16.0));
    if is_liked {
        widgets::rounded_gradient(painter, art, 6.0, Color32::from_rgb(91, 61, 245), Color32::from_rgb(196, 181, 253));
        widgets::paint_icon(painter, Rect::from_center_size(art.center(), vec2(18.0, 18.0)), Icon::HeartFilled, Color32::WHITE);
    } else {
        widgets::artwork(ui, art, tex, 6.0, palette.bg_hover);
    }

    let painter = ui.painter();
    let tx = art.max.x + 14.0;
    let max_w = rect.max.x - tx - 48.0;
    widgets::text_fit(painter, pos2(tx, rect.min.y + 12.0), max_w, title, FontId::new(14.0, widgets::semibold()), palette.text_primary);
    widgets::text_fit(painter, pos2(tx, rect.min.y + 32.0), max_w, subtitle, FontId::proportional(12.5), palette.text_secondary);

    if hovered {
        let c = pos2(rect.max.x - 28.0, rect.center().y);
        painter.circle_filled(c, 16.0, palette.accent);
        widgets::paint_icon(painter, Rect::from_center_size(c + vec2(1.0, 0.0), vec2(11.0, 11.0)), Icon::Play, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
