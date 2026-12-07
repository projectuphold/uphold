use egui::{pos2, vec2, Align2, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Track};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::widgets;

#[derive(Default)]
pub struct ExploreResult {
    pub play_track: Option<Track>,
    pub play_queue: Option<Vec<Track>>,
    pub open_album: Option<Album>,
    pub listen_together_action: Option<crate::feature_widgets::ListenTogetherAction>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_explore(
    ui: &mut Ui,
    t: &MobileTheme,
    palette: &crate::theme::ThemePalette,
    lt_state: &mut crate::feature_widgets::ListenTogetherUiState,
    signed_in: bool,
    library: &[Track],
    featured_releases: &[Album],
    top_picks: &[Track],
    covers: &CoverManager,
    has_active_track: bool,
) -> ExploreResult {
    let mut out = ExploreResult::default();

    egui::ScrollArea::vertical()
        .id_salt("mob3_explore_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.label(
                    egui::RichText::new(crate::i18n::t("Discover"))
                        .family(widgets::bold())
                        .size(30.0)
                        .color(t.text_primary),
                );
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("Listen Together"))
                            .family(widgets::bold())
                            .size(18.0)
                            .color(t.text_primary),
                    );
                    ui.add_space(6.0);
                    let lt_act = crate::feature_widgets::render_listen_together_card_contents(
                        ui,
                        lt_state,
                        signed_in,
                        palette,
                        true,
                    );
                    if !matches!(lt_act, crate::feature_widgets::ListenTogetherAction::None) {
                        out.listen_together_action = Some(lt_act);
                    }
                });
            });

            ui.add_space(16.0);

            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                let hero_h = 188.0;
                let (hero_r, resp) = ui.allocate_exact_size(vec2(w, hero_h), Sense::click());
                let top_bg = widgets::mix(t.surface_1, t.accent, if t.is_light { 0.16 } else { 0.34 });
                let bot_bg = widgets::mix(t.canvas, t.accent, if t.is_light { 0.06 } else { 0.12 });
                if t.is_liquid {
                    crate::liquid_glass::paint_liquid_group(
                        ui.painter(),
                        hero_r,
                        &[crate::liquid_glass::GlassPrim::rounded(hero_r, 20.0)],
                        0.0,
                        false,
                        0.0,
                    );
                    tokens::paint_rounded_vertical_gradient(
                        ui.painter(),
                        hero_r,
                        20.0,
                        20.0,
                        widgets::with_alpha(top_bg, 110),
                        widgets::with_alpha(bot_bg, 65),
                    );
                } else {
                    tokens::paint_rounded_vertical_gradient(ui.painter(), hero_r, 20.0, 20.0, top_bg, bot_bg);
                    ui.painter().rect_stroke(hero_r, 20.0, Stroke::new(1.0_f32, t.hairline));
                }

                let art_r = Rect::from_min_size(pos2(hero_r.max.x - 122.0, hero_r.min.y + 18.0), vec2(104.0, 104.0));
                let col = covers.collage_for_tracks(if !top_picks.is_empty() { top_picks } else { library });
                let lead = top_picks.first().or_else(|| library.first());
                if col.len() >= 4 {
                    tokens::paint_collage(ui, art_r, &col, 14.0, t);
                } else {
                    let tex = lead.and_then(|tr| covers.get_for_track(tr));
                    tokens::paint_artwork(ui, art_r, tex, 14.0, MobIcon::Disc, t);
                }

                let text_w = (art_r.min.x - hero_r.min.x - 28.0).max(110.0);
                ui.painter().text(
                    pos2(hero_r.min.x + 18.0, hero_r.min.y + 28.0),
                    Align2::LEFT_CENTER,
                    "LOSSLESS AUDIO",
                    FontId::new(10.0, widgets::bold()),
                    t.accent,
                );
                tokens::draw_text_fit(
                    ui,
                    pos2(hero_r.min.x + 18.0, hero_r.min.y + 56.0),
                    Align2::LEFT_CENTER,
                    "Audiophile Master",
                    FontId::new(20.0, widgets::bold()),
                    t.text_primary,
                    text_w,
                );
                tokens::draw_text_fit(
                    ui,
                    pos2(hero_r.min.x + 18.0, hero_r.min.y + 80.0),
                    Align2::LEFT_CENTER,
                    "Uncompressed studio clarity",
                    FontId::proportional(12.5),
                    t.text_secondary,
                    text_w,
                );

                let btn_r = Rect::from_min_size(pos2(hero_r.min.x + 18.0, hero_r.max.y - 54.0), vec2(128.0, 38.0));
                let btn_resp = ui.interact(btn_r, Id::new("mob3_exp_spot"), Sense::click());
                let sc = tokens::press_scale(ui, Id::new("mob3_exp_spot_s"), btn_resp.is_pointer_button_down_on(), t);
                let dr = Rect::from_center_size(btn_r.center(), btn_r.size() * sc);
                ui.painter().rect_filled(dr, 11.0, t.accent);
                icons::draw(ui.painter(), pos2(dr.min.x + 22.0, dr.center().y), 13.0, MobIcon::Play, t.on_accent);
                ui.painter().text(
                    pos2(dr.min.x + 38.0, dr.center().y),
                    Align2::LEFT_CENTER,
                    "Listen Now",
                    FontId::new(13.0, widgets::semibold()),
                    t.on_accent,
                );

                if btn_resp.clicked() || resp.clicked() {
                    if !top_picks.is_empty() {
                        out.play_queue = Some(top_picks.to_vec());
                    } else {
                        out.play_track = library.first().cloned();
                    }
                }
            });

            ui.add_space(26.0);
            tokens::section_heading(ui, "Featured releases", None, t);
            if featured_releases.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    ui.label(
                        egui::RichText::new("Loading live releases...")
                            .size(13.0)
                            .color(t.text_muted),
                    );
                });
            } else {
                egui::ScrollArea::horizontal()
                    .id_salt("mob3_exp_releases")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (idx, alb) in featured_releases.iter().enumerate() {
                                let yr = alb.year.map(|y| y.to_string());
                                if tokens::cover_tile(
                                    ui,
                                    ("mob3_rel", idx, &alb.id),
                                    156.0,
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

            if !top_picks.is_empty() {
                ui.add_space(24.0);
                if tokens::section_heading(ui, "Top picks for you", Some("Play all"), t) {
                    out.play_queue = Some(top_picks.to_vec());
                }
                for (i, tr) in top_picks.iter().enumerate() {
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
                        if tr.duration > 0.0 {
                            ui.painter().text(
                                pos2(r.max.x - 2.0, r.center().y),
                                Align2::RIGHT_CENTER,
                                dur_s,
                                FontId::proportional(12.0),
                                t.text_muted,
                            );
                        }
                        if i + 1 < top_picks.len() {
                            ui.painter().line_segment(
                                [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                Stroke::new(1.0_f32, t.hairline),
                            );
                        }
                        if resp.clicked() {
                            out.play_queue = Some(top_picks[i..].to_vec());
                        }
                    });
                }
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });

    out
}
