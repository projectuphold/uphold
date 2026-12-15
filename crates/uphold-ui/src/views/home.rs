use chrono::Timelike;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Ui};
use uphold_core::models::{Playlist, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

#[allow(clippy::too_many_arguments)]
pub fn render_home_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    user_name: &str,
    liked_count: usize,
    recently_played: &[Track],
    featured_tracks: &[Track],
    top_picks: &[Track],
    playlists: &[Playlist],
    last_playlist_id: &str,
    covers: &CoverManager,
    on_play_track: &mut Option<Track>,
    on_play_queue: &mut Option<Vec<Track>>,
    on_open_playlist: &mut Option<String>,
    on_toggle_fullscreen: &mut bool,
    on_open_encore: &mut bool,
) {
    let hero_track = recently_played.first().or(featured_tracks.first()).cloned();
    let tint = hero_track
        .as_ref()
        .map(|t| covers.color_for_track(t))
        .unwrap_or(palette.accent);
    let hero_pal = hero_track
        .as_ref()
        .map(|t| covers.palette_for_track(t))
        .unwrap_or([tint, palette.accent, tint, palette.accent]);

    let time = ui.input(|i| i.time);
    let pulse = (time * 1.15).sin() as f32 * 0.10 + 0.90;
    let full = ui.max_rect();
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.22, full.min.y - 30.0),
        full.width().max(640.0) * 0.62 * pulse,
        widgets::with_alpha(hero_pal[0], (58.0 * pulse) as u8),
    );
    widgets::radial_glow(
        ui.painter(),
        pos2(full.max.x - full.width() * 0.18, full.min.y + 90.0),
        full.width().max(520.0) * 0.44 * pulse,
        widgets::with_alpha(hero_pal[1], (36.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let pad = if ui.available_width() < 540.0 { 20.0 } else { PAD };
            let content_w = (ui.available_width() - pad * 2.0).max(200.0);
            ui.add_space(if pad < 24.0 { 20.0 } else { 30.0 });

            let hour = chrono::Local::now().hour();
            let greeting = match hour {
                5..=11 => crate::i18n::t("Good morning"),
                12..=17 => crate::i18n::t("Good afternoon"),
                _ => crate::i18n::t("Good evening"),
            };
            let render_encore_pill = |ui: &mut Ui, on_open_encore: &mut bool| {
                let (rect, resp) = ui.allocate_exact_size(vec2(108.0, 34.0), Sense::click());
                let fb = widgets::button_feedback(ui, &resp, rect.center(), 28.0, palette.accent);
                let dr = Rect::from_center_size(rect.center(), rect.size() * fb);
                widgets::glass_surface(
                    ui.painter(),
                    dr,
                    dr.height() * 0.5,
                    resp.hovered(),
                    palette.is_liquid,
                    widgets::mix(palette.bg_card, palette.accent, if resp.hovered() { 0.34 } else { 0.22 }),
                    widgets::with_alpha(palette.accent, if resp.hovered() { 190 } else { 120 }),
                );
                if !palette.is_liquid {
                    ui.painter().rect_stroke(dr, dr.height() * 0.5, egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 140)));
                }
                widgets::paint_icon(
                    ui.painter(),
                    Rect::from_center_size(pos2(dr.min.x + 22.0 * fb, dr.center().y), vec2(13.0, 13.0) * fb),
                    Icon::Stats,
                    palette.accent,
                );
                ui.painter().text(
                    pos2(dr.min.x + 38.0 * fb, dr.center().y),
                    Align2::LEFT_CENTER,
                    "Encore",
                    FontId::new(13.0 * fb, widgets::semibold()),
                    palette.text_primary,
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *on_open_encore = true;
                }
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
                        egui::RichText::new(crate::i18n::t("Here's what's been on repeat lately."))
                            .size(13.5)
                            .color(palette.text_secondary),
                    );
                    if pad < 24.0 {
                        ui.add_space(10.0);
                        render_encore_pill(ui, on_open_encore);
                    }
                });
                if pad >= 24.0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(pad);
                        render_encore_pill(ui, on_open_encore);
                    });
                }
            });

            ui.add_space(if pad < 24.0 { 18.0 } else { 24.0 });

            if let Some(track) = &hero_track {
                let mut hero_play_clicked = None;
                hero(ui, palette, covers, track, tint, pad, content_w, &mut hero_play_clicked, on_toggle_fullscreen);
                if let Some(ht) = hero_play_clicked {
                    let pl_match = if !last_playlist_id.is_empty() {
                        playlists.iter().find(|p| p.id == last_playlist_id)
                    } else {
                        None
                    };
                    if let Some(pl) = pl_match {
                        if let Some(pos) = pl.tracks.iter().position(|t| t.id == ht.id) {
                            let mut q = Vec::with_capacity(pl.tracks.len() - pos);
                            q.extend(pl.tracks[pos..].iter().cloned());
                            *on_play_queue = Some(q);
                        } else {
                            *on_play_track = Some(ht);
                        }
                    } else {
                        *on_play_track = Some(ht);
                    }
                }
                ui.add_space(if pad < 24.0 { 24.0 } else { 36.0 });
            }

            let card_gap = if pad < 24.0 { 14.0 } else { 20.0 };
            if !top_picks.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("Top picks for you"))
                            .family(widgets::bold())
                            .size(20.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!("{} · {}", format!("{} {}", top_picks.len(), crate::i18n::t("songs")), crate::i18n::t("Based on your history")))
                            .size(12.5)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(pad);
                        let (pa_r, pa_resp) = ui.allocate_exact_size(vec2(96.0, 30.0), Sense::click());
                        let fb = widgets::button_feedback(ui, &pa_resp, pa_r.center(), 24.0, palette.accent);
                        let dr = Rect::from_center_size(pa_r.center(), pa_r.size() * fb);
                        widgets::glass_surface(
                            ui.painter(),
                            dr,
                            15.0 * fb,
                            pa_resp.hovered(),
                            palette.is_liquid,
                            widgets::mix(palette.bg_card, palette.accent, if pa_resp.hovered() { 0.30 } else { 0.18 }),
                            widgets::with_alpha(palette.accent, if pa_resp.hovered() { 180 } else { 105 }),
                        );
                        if !palette.is_liquid {
                            ui.painter().rect_stroke(dr, 15.0 * fb, egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 130)));
                        }
                        widgets::paint_icon(
                            ui.painter(),
                            Rect::from_center_size(pos2(dr.min.x + 20.0 * fb, dr.center().y), vec2(10.5, 10.5) * fb),
                            Icon::Play,
                            palette.accent,
                        );
                        ui.painter().text(
                            pos2(dr.min.x + 33.0 * fb, dr.center().y),
                            Align2::LEFT_CENTER,
                            crate::i18n::t("Play All"),
                            FontId::new(12.5 * fb, widgets::semibold()),
                            palette.text_primary,
                        );
                        if pa_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *on_play_queue = Some(top_picks.to_vec());
                        }
                    });
                });
                ui.add_space(12.0);
                let pick_w = if pad < 24.0 { 142.0 } else { 158.0 };
                egui::ScrollArea::horizontal()
                    .id_salt("home_top_picks_25")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(pad);
                            for (i, tr) in top_picks.iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(card_gap);
                                }
                                let badge_label = format!("#{:02}", i + 1);
                                let resp = cover_card(
                                    ui,
                                    palette,
                                    pick_w,
                                    covers.get_for_track(tr),
                                    Some(&badge_label),
                                    &tr.title,
                                    &tr.artist,
                                );
                                if resp.clicked() {
                                    let mut q = Vec::with_capacity(top_picks.len() - i);
                                    q.extend(top_picks[i..].iter().cloned());
                                    *on_play_queue = Some(q);
                                }
                            }
                            ui.add_space(pad);
                        });
                    });

                ui.add_space(if pad < 24.0 { 26.0 } else { 36.0 });
            }
            section_header(ui, palette, pad, crate::i18n::t("Quick picks"));
            let qcols = if content_w > 980.0 { 3 } else if content_w < 460.0 { 1 } else { 2 };
            let gap = if pad < 24.0 { 10.0 } else { 14.0 };
            let pill_w = (content_w - gap * (qcols as f32 - 1.0)) / qcols as f32;
            let liked_label = format!("{} {}", liked_count, crate::i18n::t("songs"));
            enum QuickPickTarget {
                Track(Track),
                Playlist(String),
            }
            let mut items: Vec<(String, String, Option<&egui::TextureHandle>, QuickPickTarget, bool)> = Vec::new();
            let liked_rep = featured_tracks.iter().find(|t| t.liked && t.local_path.is_none())
                .or_else(|| recently_played.iter().find(|t| t.liked && t.local_path.is_none()));
            if let Some(lt) = liked_rep {
                items.push((
                    crate::i18n::t("Liked Songs").to_owned(),
                    liked_label,
                    covers.get_for_track(lt),
                    QuickPickTarget::Track(lt.clone()),
                    true,
                ));
            }
            let max_items = (qcols * 2).max(4);
            for pl in playlists.iter().filter(|p| !p.tracks.is_empty()).take(2) {
                if items.len() >= max_items {
                    break;
                }
                let pl_tex = covers.get_for_playlist(pl);
                items.push((
                    pl.title.clone(),
                    format!("Playlist · {} songs", pl.tracks.len()),
                    pl_tex,
                    QuickPickTarget::Playlist(pl.id.clone()),
                    false,
                ));
            }
            let mut repeat_pool: Vec<&Track> = featured_tracks
                .iter()
                .filter(|t| t.local_path.is_none() && t.play_count >= 2)
                .collect();
            repeat_pool.sort_by(|a, b| b.play_count.cmp(&a.play_count));
            for t in repeat_pool {
                if items.len() >= max_items {
                    break;
                }
                items.push((
                    t.title.clone(),
                    format!("{} · {} plays", t.artist, t.play_count),
                    covers.get_for_track(t),
                    QuickPickTarget::Track(t.clone()),
                    false,
                ));
            }
            for row in items.chunks(qcols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for (i, (title, sub, tex, target, is_liked)) in row.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(gap);
                        }
                        let resp = quick_pill(ui, palette, pill_w, title, sub, *tex, *is_liked);
                        if resp.clicked() {
                            match target {
                                QuickPickTarget::Track(t) => *on_play_track = Some(t.clone()),
                                QuickPickTarget::Playlist(pid) => *on_open_playlist = Some(pid.clone()),
                            }
                        }
                    }
                });
                ui.add_space(gap - 4.0);
            }

            if !recently_played.is_empty() {
                ui.add_space(30.0);
                section_header(ui, palette, pad, crate::i18n::t("Recently played"));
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

            ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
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
        let hero_pal = covers.palette_for_track(track);
        let left = widgets::mix(palette.bg_card, hero_pal[0], if palette.is_liquid { 0.30 } else { 0.48 });
        let right = widgets::mix(palette.bg_card, hero_pal[1], if palette.is_liquid { 0.14 } else { 0.14 });
        if palette.is_liquid {
            widgets::glass_surface(painter, rect, 22.0, false, true, left, palette.border);
        } else {
            widgets::rounded_gradient(painter, rect, 18.0, left, right);
            painter.rect_stroke(rect, 18.0, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(22)));
        }

        let art_pad = if compact { 16.0 } else { 28.0 };
        let art_sz = if compact { 96.0 } else { h - 56.0 };
        let art = Rect::from_min_size(pos2(rect.min.x + art_pad, rect.min.y + art_pad), vec2(art_sz, art_sz));
        if widgets::blur_aura_enabled() {
            widgets::radial_glow(
                painter,
                art.center(),
                art_sz * 0.78,
                widgets::with_alpha(tint, 54),
            );
        }
        painter.rect_filled(art.translate(vec2(0.0, 8.0)).expand(2.0), 14.0, Color32::from_black_alpha(95));
        widgets::artwork(ui, art, covers.get_for_track(track), 12.0, palette.bg_hover);
        ui.painter().rect_stroke(art, 12.0, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(26)));

        let tx = art.max.x + if compact { 14.0 } else { 32.0 };
        let max_w = (rect.max.x - tx - art_pad).max(80.0);
        let painter = ui.painter();
        let badge1 = crate::i18n::t("NOW SPOTLIGHTED");
        let badge2 = crate::i18n::t("SYNCED LYRICS");
        let bw1 = (painter.layout_no_wrap(badge1.to_string(), FontId::new(if compact { 9.5 } else { 10.0 }, widgets::bold()), Color32::WHITE).size().x + 22.0).max(114.0);
        let pill1 = Rect::from_min_size(pos2(tx, art.min.y + 4.0), vec2(bw1, 22.0));
        painter.rect_filled(pill1, 11.0, widgets::with_alpha(palette.accent, 42));
        painter.text(pill1.center(), Align2::CENTER_CENTER, badge1, FontId::new(if compact { 9.5 } else { 10.0 }, widgets::bold()), Color32::WHITE);
        if !compact {
            let bw2 = (painter.layout_no_wrap(badge2.to_string(), FontId::new(10.0, widgets::semibold()), Color32::WHITE).size().x + 20.0).max(108.0);
            let pill2 = Rect::from_min_size(pos2(pill1.max.x + 8.0, art.min.y + 4.0), vec2(bw2, 22.0));
            painter.rect_filled(pill2, 11.0, Color32::from_white_alpha(20));
            painter.text(pill2.center(), Align2::CENTER_CENTER, badge2, FontId::new(10.0, widgets::semibold()), Color32::from_white_alpha(210));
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
            let p_bg = if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.14) } else { palette.accent };
            ui.painter().rect_filled(dp, play_h * 0.5, p_bg);
            crate::liquid_glass::paint_liquid_group(
                ui.painter(),
                dl,
                &[crate::liquid_glass::GlassPrim::rounded(dl, play_h * 0.5)],
                0.0,
                lyr.hovered(),
                l_sq.max(0.0),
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

        let play_tc = if palette.is_liquid { Color32::from_rgb(8, 14, 28) } else { Color32::WHITE };
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(draw_play.min.x + 24.0, draw_play.center().y), vec2(12.0, 12.0)),
            Icon::Play,
            play_tc,
        );
        ui.painter().text(
            pos2(draw_play.min.x + 40.0, draw_play.center().y),
            Align2::LEFT_CENTER,
            crate::i18n::t("Play Now"),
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
            if compact { crate::i18n::t("Lyrics") } else { crate::i18n::t("Fullscreen Lyrics") },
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
        if palette.is_liquid { 16.0 } else { 12.0 },
        hovered,
        palette.is_liquid,
        if hovered { palette.bg_hover } else { widgets::with_alpha(palette.bg_card, 232) },
        if hovered { palette.border_light } else { palette.border },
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
