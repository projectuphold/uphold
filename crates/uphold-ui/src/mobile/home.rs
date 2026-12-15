use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Track};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::widgets;

#[derive(Default)]
pub struct HomeResult {
    pub play_track: Option<Track>,
    pub open_album: Option<Album>,
    pub open_fullscreen: bool,
    pub open_encore: bool,
    pub open_liked: bool,
    pub open_recent: bool,
    pub open_settings: bool,
    pub open_audio_fx: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_home(
    ui: &mut Ui,
    t: &MobileTheme,
    _user_name: &str,
    liked_count: usize,
    recently_played: &[Track],
    library: &[Track],
    featured_releases: &[Album],
    covers: &CoverManager,
    _has_active_track: bool,
    audio_fx_active: bool,
) -> HomeResult {
    let mut out = HomeResult::default();
    let featured = recently_played
        .first()
        .or_else(|| library.first())
        .cloned();

    egui::ScrollArea::vertical()
        .id_salt("mob3_home_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                let (hdr_r, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());

                let mut lx = hdr_r.min.x;
                if let Some(logo) = covers.get_logo() {
                    let lsz = logo.size_vec2();
                    let asp = (lsz.x / lsz.y.max(1.0)).max(0.2);
                    let lh = 24.0;
                    let lw = lh * asp;
                    let lr = Rect::from_min_size(pos2(lx, hdr_r.center().y - lh * 0.5), vec2(lw, lh));
                    egui::Image::from_texture((logo.id(), lr.size())).paint_at(ui, lr);
                    lx += lw + 8.0;
                }
                ui.painter().text(
                    pos2(lx, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    "UPHOLD",
                    FontId::new(13.5, widgets::bold()),
                    t.text_primary,
                );

                let set_r = Rect::from_min_size(pos2(hdr_r.max.x - 42.0, hdr_r.min.y), vec2(42.0, 44.0));
                let fx_r = Rect::from_min_size(pos2(set_r.min.x - 46.0, hdr_r.min.y), vec2(42.0, 44.0));

                let fx_resp = ui.interact(fx_r, Id::new("mob3_hdr_fx"), Sense::click());
                let set_resp = ui.interact(set_r, Id::new("mob3_hdr_set"), Sense::click());

                if audio_fx_active {
                    ui.painter().rect_filled(fx_r.shrink(4.0), 12.0, t.accent_soft);
                } else if fx_resp.is_pointer_button_down_on() {
                    ui.painter().rect_filled(fx_r.shrink(4.0), 12.0, t.surface_pressed);
                }
                icons::draw(
                    ui.painter(),
                    fx_r.center(),
                    19.0,
                    MobIcon::Console,
                    if audio_fx_active { t.accent } else { t.text_primary },
                );

                if set_resp.is_pointer_button_down_on() {
                    ui.painter().rect_filled(set_r.shrink(4.0), 12.0, t.surface_pressed);
                }
                icons::draw(ui.painter(), set_r.center(), 19.0, MobIcon::Tune, t.text_primary);

                if fx_resp.clicked() {
                    out.open_audio_fx = true;
                }
                if set_resp.clicked() {
                    out.open_settings = true;
                }
            });

            if let Some(ref feat) = featured {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    let hero_h = w;
                    let (hero_r, _) = ui.allocate_exact_size(vec2(w, hero_h), Sense::hover());

                    let art_col = covers.color_for_track(feat);
                    if let Some(tex) = covers.get_hd_for_track(feat) {
                        let uv = tokens::aspect_fill_uv(tex.size_vec2(), hero_r.size());
                        egui::Image::from_texture((tex.id(), hero_r.size()))
                            .uv(uv)
                            .rounding(22.0)
                            .paint_at(ui, hero_r);
                    } else {
                        ui.painter().rect_filled(hero_r, 22.0, widgets::mix(t.surface_1, art_col, 0.35));
                        icons::draw(ui.painter(), hero_r.center(), 48.0, MobIcon::Disc, t.text_muted);
                    }

                    let scrim_r = Rect::from_min_max(
                        pos2(hero_r.min.x, hero_r.min.y + hero_h * 0.44),
                        hero_r.max,
                    );
                    tokens::paint_rounded_vertical_gradient(
                        ui.painter(),
                        scrim_r,
                        0.0,
                        22.0,
                        Color32::TRANSPARENT,
                        Color32::from_rgba_unmultiplied(6, 6, 10, 242),
                    );
                    let deep_r = Rect::from_min_max(
                        pos2(hero_r.min.x, hero_r.max.y - 84.0),
                        hero_r.max,
                    );
                    tokens::paint_rounded_vertical_gradient(
                        ui.painter(),
                        deep_r,
                        0.0,
                        22.0,
                        Color32::TRANSPARENT,
                        Color32::from_rgba_unmultiplied(6, 6, 10, 195),
                    );
                    ui.painter().rect_stroke(hero_r, 22.0, Stroke::new(1.0_f32, t.hairline));

                    let play_r = Rect::from_min_size(pos2(hero_r.max.x - 64.0, hero_r.max.y - 64.0), vec2(48.0, 48.0));
                    let lyr_r = Rect::from_min_size(pos2(hero_r.max.x - 54.0, hero_r.min.y + 14.0), vec2(40.0, 40.0));
                    let body_resp = ui.interact(hero_r, Id::new("mob3_hero_card"), Sense::click());
                    let play_resp = ui.interact(play_r, Id::new("mob3_hero_play"), Sense::click());
                    let lyr_resp = ui.interact(lyr_r, Id::new("mob3_hero_lyr"), Sense::click());

                    ui.painter().rect_filled(
                        lyr_r,
                        12.0,
                        Color32::from_rgba_unmultiplied(12, 12, 16, if lyr_resp.is_pointer_button_down_on() { 210 } else { 148 }),
                    );
                    icons::draw(ui.painter(), lyr_r.center(), 17.0, MobIcon::Lyrics, Color32::WHITE);

                    let text_w = (play_r.min.x - (hero_r.min.x + 18.0) - 10.0).max(120.0);
                    let eyebrow_str = if recently_played.is_empty() { "FEATURED SESSION" } else { crate::i18n::t("CONTINUE LISTENING") };
                    ui.painter().text(
                        pos2(hero_r.min.x + 18.0, hero_r.max.y - 68.0),
                        Align2::LEFT_CENTER,
                        eyebrow_str,
                        FontId::new(10.0, widgets::bold()),
                        widgets::mix(t.accent, Color32::WHITE, 0.35),
                    );
                    tokens::draw_text_fit(
                        ui,
                        pos2(hero_r.min.x + 18.0, hero_r.max.y - 45.0),
                        Align2::LEFT_CENTER,
                        &feat.title,
                        FontId::new(22.0, widgets::bold()),
                        Color32::WHITE,
                        text_w,
                    );
                    tokens::draw_text_fit(
                        ui,
                        pos2(hero_r.min.x + 18.0, hero_r.max.y - 22.0),
                        Align2::LEFT_CENTER,
                        &feat.artist,
                        FontId::proportional(13.5),
                        Color32::from_white_alpha(200),
                        text_w,
                    );

                    let psc = tokens::press_scale(ui, Id::new("mob3_hp_sc"), play_resp.is_pointer_button_down_on(), t);
                    let pr = Rect::from_center_size(play_r.center(), play_r.size() * psc);
                    ui.painter().rect_filled(pr, 15.0, t.accent);
                    icons::draw(ui.painter(), pr.center(), 18.0 * psc, MobIcon::Play, t.on_accent);

                    if lyr_resp.clicked() {
                        out.open_fullscreen = true;
                    } else if play_resp.clicked() || body_resp.clicked() {
                        out.play_track = Some(feat.clone());
                    }
                });
            }

            ui.add_space(20.0);

            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                let gap = 10.0;
                let tile_w = ((w - gap * 2.0) / 3.0).max(86.0);
                let tile_h = 76.0;

                let shortcuts = [
                    ("Liked", format!("{} tracks", liked_count), MobIcon::HeartSolid, true),
                    ("Recent", format!("{} played", recently_played.len()), MobIcon::Clock, false),
                    ("Encore", "Your stats".to_string(), MobIcon::Encore, false),
                ];

                for (idx, (title, sub, ic, tinted)) in shortcuts.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(tile_w, tile_h), Sense::click());
                    let sc = tokens::press_scale(ui, Id::new(("mob3_qtile", idx)), resp.is_pointer_button_down_on(), t);
                    let dr = Rect::from_center_size(r.center(), r.size() * sc);
                    let bg = if *tinted {
                        widgets::mix(t.surface_1, t.accent, if t.is_light { 0.14 } else { 0.24 })
                    } else if resp.is_pointer_button_down_on() {
                        t.surface_pressed
                    } else {
                        t.surface_1
                    };
                    ui.painter().rect_filled(dr, 14.0, bg);
                    icons::draw(
                        ui.painter(),
                        pos2(dr.min.x + 18.0, dr.min.y + 21.0),
                        16.5,
                        *ic,
                        if *tinted { t.accent } else { t.text_primary },
                    );
                    tokens::draw_text_fit(
                        ui,
                        pos2(dr.min.x + 12.0, dr.max.y - 28.0),
                        Align2::LEFT_CENTER,
                        title,
                        FontId::new(13.0, widgets::semibold()),
                        t.text_primary,
                        tile_w - 20.0,
                    );
                    tokens::draw_text_fit(
                        ui,
                        pos2(dr.min.x + 12.0, dr.max.y - 12.0),
                        Align2::LEFT_CENTER,
                        sub,
                        FontId::proportional(11.0),
                        t.text_secondary,
                        tile_w - 20.0,
                    );
                    if resp.clicked() {
                        match idx {
                            0 => out.open_liked = true,
                            1 => out.open_recent = true,
                            _ => out.open_encore = true,
                        }
                    }
                    if idx < 2 {
                        ui.add_space(gap);
                    }
                }
            });

            if !library.is_empty() {
                ui.add_space(26.0);
                tokens::section_heading(ui, "On rotation", None, t);
                let count = library.len().min(4);
                for (i, tr) in library.iter().take(count).enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                        if resp.is_pointer_button_down_on() {
                            ui.painter().rect_filled(r, 10.0, t.surface_1);
                        }
                        ui.painter().text(
                            pos2(r.min.x + 2.0, r.center().y),
                            Align2::LEFT_CENTER,
                            format!("{:02}", i + 1),
                            FontId::new(12.0, widgets::bold()),
                            t.text_muted,
                        );
                        let art_r = Rect::from_min_size(pos2(r.min.x + 28.0, r.center().y - 22.0), vec2(44.0, 44.0));
                        tokens::paint_artwork(ui, art_r, covers.get_for_track(tr), 8.0, MobIcon::Note, t);

                        let tx = art_r.max.x + 12.0;
                        let dur_s = tokens::format_time(tr.duration);
                        let tw = (r.max.x - tx - 46.0).max(60.0);
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y - 8.5),
                            Align2::LEFT_CENTER,
                            &tr.title,
                            FontId::new(14.0, widgets::semibold()),
                            t.text_primary,
                            tw,
                        );
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y + 9.5),
                            Align2::LEFT_CENTER,
                            &tr.artist,
                            FontId::proportional(12.0),
                            t.text_secondary,
                            tw,
                        );
                        ui.painter().text(
                            pos2(r.max.x - 2.0, r.center().y),
                            Align2::RIGHT_CENTER,
                            dur_s,
                            FontId::proportional(12.0),
                            t.text_muted,
                        );
                        if i + 1 < count {
                            ui.painter().line_segment(
                                [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                Stroke::new(1.0_f32, t.hairline),
                            );
                        }
                        if resp.clicked() {
                            out.play_track = Some(tr.clone());
                        }
                    });
                }
            }

            if !featured_releases.is_empty() {
                ui.add_space(26.0);
                tokens::section_heading(ui, "Featured releases", None, t);
                egui::ScrollArea::horizontal()
                    .id_salt("mob3_curated_rail")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (idx, alb) in featured_releases.iter().take(10).enumerate() {
                                let yr = alb.year.map(|y| y.to_string());
                                if tokens::cover_tile(
                                    ui,
                                    ("mob3_feat_rel", idx, &alb.id),
                                    148.0,
                                    &alb.title,
                                    &alb.artist,
                                    yr.as_deref(),
                                    covers.get_for_album(alb),
                                    &[],
                                    t,
                                )
                                .clicked()
                                {
                                    out.open_album = Some(alb.clone());
                                }
                                ui.add_space(14.0);
                            }
                            ui.add_space(PAD_X - 14.0);
                        });
                    });
            }

            if !recently_played.is_empty() {
                ui.add_space(24.0);
                if tokens::section_heading(ui, "Recently played", Some("See all"), t) {
                    out.open_recent = true;
                }
                egui::ScrollArea::horizontal()
                    .id_salt("mob3_recent_rail")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (idx, tr) in recently_played.iter().take(10).enumerate() {
                                if tokens::cover_tile(ui, ("mob3_rec", idx, &tr.id), 128.0, &tr.title, &tr.artist, None, covers.get_for_track(tr), &[], t).clicked() {
                                    out.play_track = Some(tr.clone());
                                }
                                ui.add_space(12.0);
                            }
                            ui.add_space(PAD_X - 12.0);
                        });
                    });
            }

            ui.add_space(tokens::bottom_content_clearance(_has_active_track));
        });

    out
}
