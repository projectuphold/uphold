use egui::{pos2, vec2, Align2, FontId, Id, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Artist, Playlist, Track};
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::sheets;
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::views::search::SearchTab;
use crate::widgets;

#[derive(Default)]
pub struct SearchResult {
    pub trigger_search: bool,
    pub play_track: Option<Track>,
    pub open_artist: Option<String>,
    pub open_album: Option<Album>,
    pub open_playlist: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_mobile_search(
    ui: &mut Ui,
    t: &MobileTheme,
    query: &mut String,
    active_tab: &mut SearchTab,
    covers: &CoverManager,
    tracks: &[Track],
    artists: &[Artist],
    albums: &[Album],
    playlists: &[Playlist],
    trending_queries: &[String],
    trending_tracks: &[Track],
    is_loading: bool,
    current_track_id: Option<&str>,
    is_playing: bool,
    has_active_track: bool,
) -> SearchResult {
    let mut out = SearchResult::default();
    let w = (ui.available_width() - PAD_X * 2.0).max(220.0);

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        ui.label(
            egui::RichText::new("Search")
                .family(widgets::bold())
                .size(30.0)
                .color(t.text_primary),
        );
    });
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (bar_r, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
        ui.painter().rect_filled(bar_r, 14.0, t.surface_1);
        ui.painter().rect_stroke(bar_r, 14.0, Stroke::new(1.0_f32, t.border_subtle));

        icons::draw(
            ui.painter(),
            pos2(bar_r.min.x + 22.0, bar_r.center().y),
            17.5,
            MobIcon::Lens,
            t.text_muted,
        );

        let has_q = !query.is_empty();
        let right_edge = if has_q { bar_r.max.x - 82.0 } else { bar_r.max.x - 16.0 };
        let input_r = Rect::from_min_max(pos2(bar_r.min.x + 44.0, bar_r.min.y), pos2(right_edge, bar_r.max.y));

        let edit_resp = tokens::centered_text_edit(
            ui,
            input_r,
            query,
            "Songs, artists, albums",
            15.0,
            false,
            t,
        );
        if edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !query.trim().is_empty() {
            out.trigger_search = true;
        }

        if has_q {
            let clr_r = Rect::from_min_size(pos2(bar_r.max.x - 78.0, bar_r.min.y + 5.0), vec2(34.0, 40.0));
            let clr_resp = ui.interact(clr_r, Id::new("mob3_srch_clr"), Sense::click());
            icons::draw(ui.painter(), clr_r.center(), 14.0, MobIcon::Close, t.text_muted);
            if clr_resp.clicked() {
                query.clear();
            }

            let go_r = Rect::from_min_size(pos2(bar_r.max.x - 42.0, bar_r.min.y + 7.0), vec2(36.0, 36.0));
            let go_resp = ui.interact(go_r, Id::new("mob3_srch_go"), Sense::click());
            ui.painter().rect_filled(go_r, 10.0, t.accent);
            icons::draw(ui.painter(), go_r.center(), 15.0, MobIcon::ArrowRight, t.on_accent);
            if go_resp.clicked() && !query.trim().is_empty() {
                out.trigger_search = true;
            }
        }
    });

    ui.add_space(10.0);

    tokens::underline_tabs(
        ui,
        "mob3_srch_tabs",
        &[
            (SearchTab::All, "All"),
            (SearchTab::Songs, "Songs"),
            (SearchTab::Artists, "Artists"),
            (SearchTab::Albums, "Albums"),
            (SearchTab::Playlists, "Playlists"),
        ],
        active_tab,
        t,
    );

    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("mob3_search_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = (ui.available_width() - PAD_X * 2.0).max(220.0);

            if is_loading {
                ui.add_space(40.0);
                let (vr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
                widgets::render_visualizer_loader(ui.painter(), vr.center(), t.accent, ui.input(|i| i.time), 0.72);
                ui.ctx().request_repaint();
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("Searching catalog...").size(13.5).color(t.text_secondary));
                });
                return;
            }

            let ql = query.trim().to_lowercase();
            let matching_pls: Vec<&Playlist> = if ql.is_empty() {
                Vec::new()
            } else {
                playlists
                    .iter()
                    .filter(|p| p.title.to_lowercase().contains(&ql))
                    .collect()
            };

            let nothing = tracks.is_empty() && artists.is_empty() && albums.is_empty() && matching_pls.is_empty();

            if nothing {
                ui.add_space(16.0);
                tokens::eyebrow(ui, "Trending", t);
                ui.add_space(8.0);
                if trending_queries.is_empty() && trending_tracks.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        ui.label(egui::RichText::new("Loading live trending charts...").size(13.0).color(t.text_muted));
                    });
                } else {
                    for (i, term) in trending_queries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            let (r, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
                            if resp.is_pointer_button_down_on() {
                                ui.painter().rect_filled(r, 10.0, t.surface_1);
                            }
                            ui.painter().text(
                                pos2(r.min.x + 2.0, r.center().y),
                                Align2::LEFT_CENTER,
                                format!("{:02}", i + 1),
                                FontId::new(12.5, widgets::bold()),
                                t.text_muted,
                            );
                            ui.painter().text(
                                pos2(r.min.x + 36.0, r.center().y),
                                Align2::LEFT_CENTER,
                                term,
                                FontId::new(16.0, widgets::semibold()),
                                t.text_primary,
                            );
                            icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                            if i + 1 < trending_queries.len() {
                                ui.painter().line_segment(
                                    [pos2(r.min.x + 36.0, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                    Stroke::new(1.0_f32, t.hairline),
                                );
                            }
                            if resp.clicked() {
                                *query = term.clone();
                                out.trigger_search = true;
                            }
                        });
                    }
                    if !trending_tracks.is_empty() {
                        ui.add_space(18.0);
                        tokens::eyebrow(ui, "Trending songs", t);
                        ui.add_space(6.0);
                        for (i, tr) in trending_tracks.iter().take(10).enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_space(PAD_X);
                                let (r, resp) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                                if resp.is_pointer_button_down_on() {
                                    ui.painter().rect_filled(r, 10.0, t.surface_1);
                                }
                                let art_r = Rect::from_min_size(pos2(r.min.x + 2.0, r.center().y - 22.0), vec2(44.0, 44.0));
                                tokens::paint_artwork(ui, art_r, covers.get_for_track(tr), 8.0, MobIcon::Note, t);
                                let tx = art_r.max.x + 12.0;
                                let tw = (r.max.x - tx - 28.0).max(60.0);
                                tokens::draw_text_fit(ui, pos2(tx, r.center().y - 8.5), Align2::LEFT_CENTER, &tr.title, FontId::new(14.0, widgets::semibold()), t.text_primary, tw);
                                tokens::draw_text_fit(ui, pos2(tx, r.center().y + 9.5), Align2::LEFT_CENTER, &tr.artist, FontId::proportional(12.0), t.text_secondary, tw);
                                icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 13.0, MobIcon::Play, t.accent);
                                if i + 1 < trending_tracks.len().min(10) {
                                    ui.painter().line_segment([pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, t.hairline));
                                }
                                if resp.clicked() {
                                    out.play_track = Some(tr.clone());
                                }
                            });
                        }
                    }
                }
                ui.add_space(tokens::bottom_content_clearance(has_active_track));
                return;
            }

            ui.add_space(10.0);

            if matches!(*active_tab, SearchTab::All | SearchTab::Artists) && !artists.is_empty() {
                tokens::eyebrow(ui, "Artists", t);
                ui.add_space(6.0);
                let lim = if *active_tab == SearchTab::All { 2 } else { artists.len() };
                for (i, art) in artists.iter().take(lim).enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 66.0), Sense::click());
                        if resp.is_pointer_button_down_on() {
                            ui.painter().rect_filled(r, 12.0, t.surface_1);
                        }
                        let av_r = Rect::from_min_size(pos2(r.min.x, r.center().y - 24.0), vec2(48.0, 48.0));
                        tokens::paint_artwork(ui, av_r, covers.get_for_artist(art), 24.0, MobIcon::Mic, t);
                        let tx = av_r.max.x + 14.0;
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y - 8.5),
                            Align2::LEFT_CENTER,
                            &art.name,
                            FontId::new(15.5, widgets::semibold()),
                            t.text_primary,
                            w - 90.0,
                        );
                        ui.painter().text(
                            pos2(tx, r.center().y + 10.5),
                            Align2::LEFT_CENTER,
                            "Artist",
                            FontId::proportional(12.0),
                            t.text_secondary,
                        );
                        icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                        if i + 1 < lim {
                            ui.painter().line_segment(
                                [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                Stroke::new(1.0_f32, t.hairline),
                            );
                        }
                        if resp.clicked() {
                            out.open_artist = Some(art.name.clone());
                        }
                    });
                }
                ui.add_space(18.0);
            }

            if matches!(*active_tab, SearchTab::All | SearchTab::Albums) && !albums.is_empty() {
                tokens::eyebrow(ui, "Albums", t);
                ui.add_space(10.0);
                egui::ScrollArea::horizontal()
                    .id_salt("mob3_srch_alb_rail")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            for (i, alb) in albums.iter().enumerate() {
                                if tokens::cover_tile(
                                    ui,
                                    ("mob3_salb", i, &alb.id),
                                    134.0,
                                    &alb.title,
                                    &alb.artist,
                                    None,
                                    covers.get_for_album(alb),
                                    &[],
                                    t,
                                )
                                .clicked()
                                {
                                    out.open_album = Some(alb.clone());
                                }
                                ui.add_space(12.0);
                            }
                            ui.add_space(PAD_X - 12.0);
                        });
                    });
                ui.add_space(16.0);
            }

            if matches!(*active_tab, SearchTab::All | SearchTab::Playlists) && !matching_pls.is_empty() {
                tokens::eyebrow(ui, "Your playlists", t);
                ui.add_space(6.0);
                for (i, pl) in matching_pls.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
                        if resp.is_pointer_button_down_on() {
                            ui.painter().rect_filled(r, 10.0, t.surface_1);
                        }
                        let ar = Rect::from_min_size(pos2(r.min.x, r.center().y - 23.0), vec2(46.0, 46.0));
                        tokens::paint_playlist_artwork(ui, ar, pl, covers, 9.0, t);
                        let tx = ar.max.x + 13.0;
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y - 8.5),
                            Align2::LEFT_CENTER,
                            &pl.title,
                            FontId::new(15.0, widgets::semibold()),
                            t.text_primary,
                            w - 90.0,
                        );
                        ui.painter().text(
                            pos2(tx, r.center().y + 10.0),
                            Align2::LEFT_CENTER,
                            format!("{} songs", pl.tracks.len()),
                            FontId::proportional(12.0),
                            t.text_secondary,
                        );
                        icons::draw(ui.painter(), pos2(r.max.x - 10.0, r.center().y), 14.0, MobIcon::Forward, t.text_muted);
                        if i + 1 < matching_pls.len() {
                            ui.painter().line_segment(
                                [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                Stroke::new(1.0_f32, t.hairline),
                            );
                        }
                        if resp.clicked() {
                            out.open_playlist = Some(pl.id.clone());
                        }
                    });
                }
                ui.add_space(16.0);
            }

            if matches!(*active_tab, SearchTab::All | SearchTab::Songs) && !tracks.is_empty() {
                tokens::eyebrow(ui, "Songs", t);
                ui.add_space(4.0);
                for (i, tr) in tracks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let is_cur = current_track_id == Some(tr.id.as_str());
                        let sub = format!("{} · {}", tr.artist, tokens::format_time(tr.duration));
                        let row = tokens::mobile_track_row(
                            ui,
                            ("mob3_str", i, &tr.id),
                            w,
                            &tr.title,
                            &sub,
                            covers.get_for_track(tr),
                            is_cur,
                            is_playing,
                            tr.liked,
                            i + 1 < tracks.len(),
                            t,
                        );
                        if row.more_clicked {
                            sheets::open_track_sheet(ui.ctx(), tr.clone());
                        } else if row.play_clicked {
                            out.play_track = Some(tr.clone());
                        }
                    });
                }
            }

            ui.add_space(tokens::bottom_content_clearance(has_active_track));
        });

    out
}
