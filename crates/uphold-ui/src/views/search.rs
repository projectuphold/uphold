use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, TextureHandle, Ui};
use uphold_core::models::{Album, Artist, Playlist, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTab {
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
}

#[allow(clippy::too_many_arguments)]
pub fn render_search_view(
    ui: &mut Ui,
    query: &mut String,
    active_tab: &mut SearchTab,
    palette: &ThemePalette,
    covers: &CoverManager,
    results_tracks: &[Track],
    results_artists: &[Artist],
    results_albums: &[Album],
    playlists: &[Playlist],
    trending_queries: &[String],
    search_loading: bool,
    current_track_id: Option<&str>,
    is_playing: bool,
    on_search: &mut bool,
    on_play_track: &mut Option<Track>,
    on_toggle_like: &mut Option<String>,
    on_open_artist: &mut Option<String>,
    on_open_album: &mut Option<Album>,
    on_track_action: &mut Option<widgets::TrackAction>,
) {
    let time = ui.input(|i| i.time);
    let full = ui.max_rect();
    let pulse = (time * 1.2).sin() as f32 * 0.12 + 0.88;
    widgets::radial_glow(
        ui.painter(),
        pos2(full.min.x + full.width() * 0.35, full.min.y - 40.0),
        full.width().max(600.0) * 0.55 * pulse,
        widgets::with_alpha(palette.accent, (34.0 * pulse) as u8),
    );

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 16.0 } else { PAD };
        let w = ui.available_width() - pad * 2.0;
        ui.add_space(if compact { 16.0 } else { 28.0 });

        ui.horizontal(|ui| {
            ui.add_space(pad);
            let bar_w = w.clamp(220.0, 780.0);
            let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 46.0), Sense::hover());
            let painter = ui.painter();
            widgets::glass_surface(
                painter,
                rect,
                if palette.is_liquid { 16.0 } else { 12.0 },
                false,
                palette.is_liquid,
                palette.bg_card,
                palette.border_light,
            );

            widgets::paint_icon(
                painter,
                Rect::from_center_size(pos2(rect.min.x + 22.0, rect.center().y), vec2(16.0, 16.0)),
                Icon::Search,
                palette.accent,
            );

            let btn_w = 42.0;
            let btn_rect = Rect::from_min_size(pos2(rect.max.x - btn_w - 6.0, rect.min.y + 6.0), vec2(btn_w, 34.0));
            let edit_w = (bar_w - (42.0 + btn_w + 40.0)).max(110.0);
            let font = FontId::proportional(14.0);
            let row_h = ui.fonts(|f| f.row_height(&font));
            let edit_rect = Rect::from_min_max(
                pos2(rect.min.x + 42.0, rect.center().y - row_h * 0.5),
                pos2(rect.min.x + 42.0 + edit_w, rect.center().y + row_h * 0.5),
            );
            let hint = if compact {
                crate::i18n::t("Search songs, artists...")
            } else {
                crate::i18n::t("Search songs, artists, albums, or paste a link...")
            };
            let resp = ui.put(
                edit_rect,
                egui::TextEdit::singleline(query)
                    .hint_text(egui::RichText::new(hint).color(palette.text_dim))
                    .text_color(palette.text_primary)
                    .font(font)
                    .frame(false),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                *on_search = true;
            }

            if !query.is_empty() {
                let clear_rect = Rect::from_center_size(pos2(btn_rect.min.x - 20.0, rect.center().y), vec2(22.0, 22.0));
                let clear = ui.interact(clear_rect, ui.id().with("search_clear"), Sense::click());
                let c_fb = widgets::button_feedback(ui, &clear, clear_rect.center(), 14.0, palette.text_primary);
                if clear.hovered() {
                    ui.painter().circle_filled(clear_rect.center(), 10.5 * c_fb, Color32::from_white_alpha(18));
                }
                widgets::paint_icon(ui.painter(), Rect::from_center_size(clear_rect.center(), vec2(11.0, 11.0) * c_fb), Icon::Close, palette.text_secondary);
                if clear.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    query.clear();
                }
            }

            let btn = ui.interact(btn_rect, ui.id().with("search_submit"), Sense::click());
            let b_fb = widgets::button_feedback(ui, &btn, btn_rect.center(), 28.0, Color32::WHITE);
            let dbtn = Rect::from_center_size(btn_rect.center(), btn_rect.size() * b_fb);
            let btn_bg = if btn.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent };
            let btn_tc = if palette.is_liquid { Color32::from_rgb(8, 14, 28) } else { Color32::WHITE };
            ui.painter().rect_filled(dbtn, if palette.is_liquid { 17.0 * b_fb } else { 8.0 * b_fb }, btn_bg);
            widgets::paint_icon(
                ui.painter(),
                Rect::from_center_size(dbtn.center(), vec2(16.0, 16.0) * b_fb),
                Icon::Search,
                btn_tc,
            );
            if btn.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::t("Search")).clicked() {
                *on_search = true;
            }
        });

        if query.trim().is_empty() && !trending_queries.is_empty() {
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.allocate_ui(vec2(w, 0.0), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        ui.label(egui::RichText::new(crate::i18n::t("Trending:")).family(widgets::semibold()).size(12.0).color(palette.text_dim));

                        for s in trending_queries {
                            if palette.is_liquid {
                                let text_w = ui.fonts(|f| f.layout_no_wrap(s.clone(), FontId::proportional(12.0), palette.text_primary).size().x);
                                let w_pill = text_w + 28.0;
                                let (pr, pill) = ui.allocate_exact_size(vec2(w_pill, 28.0), Sense::click());
                                widgets::button_feedback(ui, &pill, pr.center(), 24.0, palette.accent);
                                let sq = crate::liquid_glass::spring_squash(ui, pill.id.with("lg_sq"), pill.is_pointer_button_down_on(), pill.hovered());
                                let draw_pr = crate::liquid_glass::squash_rect(pr, sq);
                                crate::liquid_glass::paint_liquid_group(
                                    ui.painter(),
                                    draw_pr,
                                    &[crate::liquid_glass::GlassPrim::rounded(draw_pr, 14.0)],
                                    0.0,
                                    pill.hovered(),
                                    sq.max(0.0),
                                );
                                ui.painter().text(draw_pr.center(), Align2::CENTER_CENTER, s, FontId::proportional(12.0), palette.text_primary);
                                if pill.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    *query = s.clone();
                                    *active_tab = SearchTab::All;
                                    *on_search = true;
                                }
                            } else {
                                let text = egui::RichText::new(s).size(12.0).color(palette.text_secondary);
                                let pill = ui.add(
                                    egui::Button::new(text)
                                        .fill(Color32::from_white_alpha(8))
                                        .stroke(Stroke::new(1.0_f32, palette.border))
                                        .rounding(13.0)
                                        .min_size(vec2(0.0, 26.0)),
                                );
                                widgets::button_feedback(ui, &pill, pill.rect.center(), 24.0, palette.accent);
                                if pill.clicked() {
                                    *query = s.clone();
                                    *active_tab = SearchTab::All;
                                    *on_search = true;
                                }
                            }
                        }
                    });
                });
            });
        }

        ui.add_space(14.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.allocate_ui(vec2(w, 0.0), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    tab_button(ui, crate::i18n::t("All"), SearchTab::All, active_tab, palette);
                    tab_button(ui, crate::i18n::t("Songs"), SearchTab::Songs, active_tab, palette);
                    tab_button(ui, crate::i18n::t("Artists"), SearchTab::Artists, active_tab, palette);
                    tab_button(ui, crate::i18n::t("Albums"), SearchTab::Albums, active_tab, palette);
                    tab_button(ui, crate::i18n::t("Playlists"), SearchTab::Playlists, active_tab, palette);
                    if search_loading {
                        ui.add_space(10.0);
                        let (vr, _) = ui.allocate_exact_size(egui::vec2(62.0, 26.0), Sense::hover());
                        widgets::render_visualizer_loader(
                            ui.painter(),
                            vr.center(),
                            palette.accent,
                            ui.input(|i| i.time),
                            0.42,
                        );
                        ui.ctx().request_repaint();
                    }
                });
            });
        });

        ui.add_space(24.0);

        if (*active_tab == SearchTab::All || *active_tab == SearchTab::Artists) && !results_artists.is_empty() {
            let artist = &results_artists[0];
            let avail_songs = artist.top_tracks.len().max(
                results_tracks
                    .iter()
                    .filter(|t| t.artist.eq_ignore_ascii_case(&artist.name))
                    .count(),
            );
            render_artist_hero_card(ui, artist, avail_songs, palette, covers.get_for_artist(artist), pad, w, compact, on_play_track, on_open_artist);
            if *active_tab == SearchTab::Artists && results_artists.len() > 1 {
                ui.add_space(16.0);
                let gap = if compact { 10.0 } else { 14.0 };
                let cols = if compact { 2 } else { ((w + gap) / 180.0).floor().clamp(2.0, 4.0) as usize };
                let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                for row in results_artists[1..].chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.add_space(pad);
                        for (i, art) in row.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(gap);
                            }
                            let (rect, resp) = ui.allocate_exact_size(vec2(card_w, 64.0), Sense::click());
                            widgets::glass_surface(
                                ui.painter(),
                                rect,
                                if palette.is_liquid { 16.0 } else { 12.0 },
                                resp.hovered(),
                                palette.is_liquid,
                                if resp.hovered() { palette.bg_hover } else { palette.bg_card },
                                palette.border,
                            );
                            let av = Rect::from_center_size(pos2(rect.min.x + 30.0, rect.center().y), vec2(42.0, 42.0));
                            widgets::artwork(ui, av, covers.get_for_artist(art), 21.0, palette.bg_hover);
                            widgets::text_fit(ui.painter(), pos2(av.max.x + 10.0, rect.center().y - 9.0), (card_w - 70.0).max(40.0), &art.name, FontId::new(13.0, widgets::semibold()), palette.text_primary);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *on_open_artist = Some(art.name.clone());
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            }
            ui.add_space(28.0);
        }

        if (*active_tab == SearchTab::All || *active_tab == SearchTab::Albums) && !results_albums.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(egui::RichText::new(crate::i18n::t("Albums & Releases")).family(widgets::bold()).size(20.0).color(palette.text_primary));
            });
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.add_space(pad);
                let gap = if compact { 12.0 } else { 18.0 };
                let max_cards = if compact { 2 } else { 4 };
                let card_w = if compact { ((w - gap) * 0.5).max(120.0) } else { 160.0_f32 };
                for (i, alb) in results_albums.iter().take(max_cards).enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_w + 58.0), Sense::click());
                    let art_rect = Rect::from_min_size(rect.min, vec2(card_w, card_w));
                    let alb_tex = covers.get_for_album(alb);

                    let painter = ui.painter();
                    if resp.hovered() {
                        painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 10.0, Color32::from_black_alpha(80));
                    }
                    widgets::artwork(ui, art_rect, alb_tex, 10.0, palette.bg_card);

                    if resp.hovered() {
                        let btn_center = pos2(art_rect.max.x - 26.0, art_rect.max.y - 26.0);
                        ui.painter().circle_filled(btn_center, 18.0, Color32::WHITE);
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(btn_center + vec2(1.0, 0.0), vec2(12.0, 12.0)), Icon::Play, Color32::from_rgb(12, 12, 14));
                    }

                    let ty = art_rect.max.y + 10.0;
                    widgets::text_fit(ui.painter(), pos2(rect.min.x, ty), card_w, &alb.title, FontId::new(13.5, widgets::semibold()), palette.text_primary);
                    widgets::text_fit(ui.painter(), pos2(rect.min.x, ty + 20.0), card_w, &alb.artist, FontId::proportional(12.0), palette.text_secondary);

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_open_album = Some(alb.clone());
                    }
                }
            });
            ui.add_space(28.0);
        }

        if *active_tab == SearchTab::All || *active_tab == SearchTab::Songs {
            ui.horizontal(|ui| {
                ui.add_space(PAD);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
                let painter = ui.painter();
                painter.text(pos2(rect.min.x, rect.center().y), Align2::LEFT_CENTER, crate::i18n::t("Songs"), FontId::new(20.0, widgets::bold()), palette.text_primary);
                painter.text(
                    pos2(rect.min.x + 76.0, rect.center().y + 1.0),
                    Align2::LEFT_CENTER,
                    format!("{} tracks", results_tracks.len()),
                    FontId::proportional(12.5),
                    palette.text_dim,
                );

                if !results_tracks.is_empty() {
                    let play_all_rect = Rect::from_min_size(pos2(rect.max.x - 100.0, rect.min.y), vec2(100.0, 32.0));
                    let play_all = ui.interact(play_all_rect, ui.id().with("search_play_all"), Sense::click());
                    let pa_fb = widgets::button_feedback(ui, &play_all, play_all_rect.center(), 28.0, Color32::WHITE);
                    let dpa = Rect::from_center_size(play_all_rect.center(), play_all_rect.size() * pa_fb);
                    let bg = if play_all.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent };
                    ui.painter().rect_filled(dpa, 16.0 * pa_fb, bg);
                    widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(dpa.min.x + 24.0 * pa_fb, dpa.center().y), vec2(11.0, 11.0) * pa_fb), Icon::Play, Color32::WHITE);
                    ui.painter().text(pos2(dpa.min.x + 38.0 * pa_fb, dpa.center().y), Align2::LEFT_CENTER, crate::i18n::t("Play All"), FontId::new(12.5 * pa_fb, widgets::semibold()), Color32::WHITE);
                    if play_all.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_play_track = results_tracks.first().cloned();
                    }
                }
            });

            ui.add_space(12.0);

            let num_w = if compact { 28.0 } else { 36.0 };
            let art_w = 40.0;
            let right_w = if compact { 118.0 } else { 136.0 };
            let flex = (w - num_w - art_w - right_w - 28.0).max(120.0);
            let title_w = if compact { flex } else { flex * 0.55 };
            let album_w = if compact { 0.0 } else { flex * 0.45 - 16.0 };
            let x_num = pad + 8.0;
            let x_art = x_num + num_w;
            let x_title = x_art + art_w + 12.0;
            let x_album = x_title + title_w + 16.0;

            ui.horizontal(|ui| {
                ui.add_space(pad);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                let painter = ui.painter();
                let y = rect.center().y;
                let ox = rect.min.x - pad;
                let f = FontId::new(11.5, widgets::semibold());
                painter.text(pos2(ox + x_num, y), Align2::LEFT_CENTER, "#", f.clone(), palette.text_dim);
                painter.text(pos2(ox + x_title, y), Align2::LEFT_CENTER, "TITLE", f.clone(), palette.text_dim);
                if !compact {
                    painter.text(pos2(ox + x_album, y), Align2::LEFT_CENTER, "ALBUM", f.clone(), palette.text_dim);
                }
                widgets::paint_icon(painter, Rect::from_center_size(pos2(rect.max.x - 24.0, y), vec2(13.0, 13.0)), Icon::Clock, palette.text_dim);
                painter.line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)], Stroke::new(1.0_f32, palette.border));
            });

            ui.add_space(6.0);

            if results_tracks.is_empty() {
                ui.add_space(36.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.allocate_ui(vec2(w, 80.0), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(egui::RichText::new(crate::i18n::t("No matching songs found")).family(widgets::semibold()).size(16.0).color(palette.text_primary));
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(egui::RichText::new(crate::i18n::t("Try searching for an artist, track title, or album.")).size(13.0).color(palette.text_secondary)).wrap());
                        });
                    });
                });
            }

            for (idx, track) in results_tracks.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
                    let ox = rect.min.x - pad;
                    let y = rect.center().y;
                    let hovered = resp.hovered();
                    let is_current = current_track_id.map_or(false, |id| id == track.id);

                    if is_current {
                        ui.painter().rect_filled(rect, 8.0, widgets::with_alpha(palette.accent, 22));
                        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 60)));
                    } else if hovered {
                        ui.painter().rect_filled(rect, 8.0, Color32::from_white_alpha(10));
                    }

                    if hovered {
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 5.0, y), vec2(11.0, 11.0)), Icon::Play, palette.text_primary);
                    } else if is_current {
                        widgets::animated_equalizer(ui.painter(), Rect::from_center_size(pos2(ox + x_num + 6.0, y), vec2(14.0, 14.0)), palette.accent, is_playing, time);
                    } else {
                        ui.painter().text(pos2(ox + x_num, y), Align2::LEFT_CENTER, (idx + 1).to_string(), FontId::proportional(13.0), palette.text_dim);
                    }

                    let art = Rect::from_center_size(pos2(ox + x_art + art_w / 2.0, y), vec2(art_w, art_w));
                    widgets::artwork(ui, art, covers.get_for_track(track), 5.0, palette.bg_card);

                    let painter = ui.painter();
                    let title_col = if is_current { palette.accent } else { palette.text_primary };
                    widgets::text_fit(painter, pos2(ox + x_title, y - 18.0), title_w, &track.title, FontId::new(14.0, widgets::semibold()), title_col);
                    widgets::text_fit(painter, pos2(ox + x_title, y + 1.0), title_w, &track.artist, FontId::proportional(12.5), palette.text_secondary);
                    if !compact {
                        widgets::text_fit(painter, pos2(ox + x_album, y - 9.0), album_w, track.album.as_deref().unwrap_or("—"), FontId::proportional(13.0), palette.text_secondary);
                    }

                    let mins = track.duration as u64 / 60;
                    let secs = track.duration as u64 % 60;
                    painter.text(pos2(rect.max.x - 12.0, y), Align2::RIGHT_CENTER, format!("{}:{:02}", mins, secs), FontId::proportional(13.0), palette.text_dim);

                    let dots_c = pos2(rect.max.x - 62.0, y);
                    let dots_clicked = widgets::track_dots_button(
                        ui,
                        dots_c,
                        ui.id().with(("search_dots", idx)),
                        hovered,
                        compact,
                        palette.text_dim,
                        palette.text_primary,
                        track,
                        playlists,
                        on_track_action,
                    );

                    let heart_c = pos2(rect.max.x - 94.0, y);
                    let heart_rect = Rect::from_center_size(heart_c, vec2(30.0, 30.0));
                    let heart = ui.interact(heart_rect, ui.id().with(("search_heart", idx)), Sense::click());
                    let h_fb = widgets::button_feedback(ui, &heart, heart_c, 18.0, palette.accent);
                    if track.liked || hovered || heart.hovered() || compact {
                        if heart.hovered() {
                            ui.painter().circle_filled(heart_c, 14.0 * h_fb, Color32::from_white_alpha(18));
                        }
                        let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                        let col = if track.liked { palette.accent } else if heart.hovered() { palette.text_primary } else { palette.text_dim };
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(heart_c, vec2(15.0, 15.0) * h_fb), icon, col);
                    }
                    widgets::track_context_menu(&resp, track, playlists, on_track_action);
                    if heart.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_toggle_like = Some(track.id.clone());
                    } else if !dots_clicked && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_play_track = Some(track.clone());
                    }
                });
            }
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}

fn tab_button(ui: &mut Ui, label: &str, tab: SearchTab, active_tab: &mut SearchTab, palette: &ThemePalette) {
    let is_active = *active_tab == tab;
    if palette.is_liquid && !is_active {
        let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_string(), FontId::new(12.5, widgets::semibold()), palette.text_primary).size().x);
        let w_tab = (text_w + 30.0).max(74.0);
        let (tr, btn) = ui.allocate_exact_size(vec2(w_tab, 28.0), Sense::click());
        widgets::button_feedback(ui, &btn, tr.center(), 24.0, palette.accent);
        let sq = crate::liquid_glass::spring_squash(ui, btn.id.with("lg_sq"), btn.is_pointer_button_down_on(), btn.hovered());
        let draw_tr = crate::liquid_glass::squash_rect(tr, sq);
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            draw_tr,
            &[crate::liquid_glass::GlassPrim::rounded(draw_tr, 14.0)],
            0.0,
            btn.hovered(),
            sq.max(0.0),
        );
        ui.painter().text(draw_tr.center(), Align2::CENTER_CENTER, label, FontId::new(12.5, widgets::semibold()), palette.text_primary);
        if btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *active_tab = tab;
        }
        return;
    }
    let bg = if is_active { palette.accent } else { Color32::from_white_alpha(8) };
    let text_col = if is_active {
        if palette.is_liquid { Color32::from_rgb(8, 14, 28) } else { Color32::WHITE }
    } else {
        palette.text_secondary
    };

    let btn = ui.add(
        egui::Button::new(egui::RichText::new(label).family(widgets::semibold()).size(12.5).color(text_col))
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, if is_active { palette.accent } else { palette.border }))
            .rounding(14.0)
            .min_size(vec2(72.0, 28.0)),
    );
    widgets::button_feedback(ui, &btn, btn.rect.center(), 24.0, palette.accent);

    if btn.clicked() {
        *active_tab = tab;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_artist_hero_card(
    ui: &mut Ui,
    artist: &Artist,
    avail_songs: usize,
    palette: &ThemePalette,
    cover_texture: Option<&TextureHandle>,
    pad: f32,
    width: f32,
    compact: bool,
    on_play_track: &mut Option<Track>,
    on_open_artist: &mut Option<String>,
) {
    ui.horizontal(|ui| {
        ui.add_space(pad);
        let h = if compact { 144.0 } else { 164.0 };
        let (rect, card_resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
        let painter = ui.painter();

        let left = widgets::mix(palette.bg_card, palette.accent, if card_resp.hovered() { 0.44 } else { 0.36 });
        let right = palette.bg_card;
        widgets::rounded_gradient(painter, rect, 18.0, left, right);
        painter.rect_stroke(rect, 18.0, Stroke::new(1.0_f32, palette.border_light));

        let av_size = if compact { 82.0 } else { 112.0 };
        let av_rect = Rect::from_min_size(pos2(rect.min.x + 18.0, rect.center().y - av_size / 2.0), vec2(av_size, av_size));
        widgets::artwork(ui, av_rect, cover_texture, av_size / 2.0, palette.bg_hover);

        let painter = ui.painter();
        let tx = av_rect.max.x + if compact { 14.0 } else { 24.0 };
        let btn_w = if compact { 104.0 } else { 134.0 };
        let max_w = (rect.max.x - tx - btn_w - 24.0).max(80.0);
        painter.text(pos2(tx, rect.min.y + 26.0), Align2::LEFT_CENTER, "ARTIST • TAP TO VIEW", FontId::new(10.0, widgets::semibold()), palette.accent);
        widgets::text_fit(painter, pos2(tx, rect.min.y + 48.0), max_w, &artist.name, FontId::new(if compact { 22.0 } else { 30.0 }, widgets::bold()), palette.text_primary);
        let mut stats_parts: Vec<String> = Vec::new();
        if let Some(ml) = artist.monthly_listeners.filter(|&v| v > 0) {
            let ml_str = if ml >= 1_000_000 {
                format!("{:.1}M monthly listeners", ml as f64 / 1_000_000.0)
            } else if ml >= 1_000 {
                format!("{:.1}K monthly listeners", ml as f64 / 1_000.0)
            } else {
                format!("{} monthly listeners", ml)
            };
            stats_parts.push(ml_str);
        }
        if avail_songs > 0 {
            stats_parts.push(format!("{} songs available", avail_songs));
        }
        let stats_line = if stats_parts.is_empty() {
            artist.bio.as_deref().unwrap_or("View discography, top tracks & albums").to_string()
        } else {
            stats_parts.join("  ·  ")
        };
        widgets::text_fit(painter, pos2(tx, rect.min.y + if compact { 88.0 } else { 98.0 }), max_w, &stats_line, FontId::new(13.0, widgets::semibold()), palette.text_secondary);

        let play_rect = Rect::from_min_size(pos2(rect.max.x - btn_w - 14.0, rect.center().y - 18.0), vec2(btn_w, 36.0));
        let play = ui.interact(play_rect, ui.id().with("artist_play"), Sense::click());
        let bg = if play.hovered() { widgets::mix(palette.accent, Color32::WHITE, 0.12) } else { palette.accent };
        ui.painter().rect_filled(play_rect, 18.0, bg);
        widgets::paint_icon(ui.painter(), Rect::from_center_size(pos2(play_rect.min.x + 22.0, play_rect.center().y), vec2(11.0, 11.0)), Icon::Play, Color32::WHITE);
        ui.painter().text(pos2(play_rect.min.x + 36.0, play_rect.center().y), Align2::LEFT_CENTER, if compact { "Play" } else { "Play Artist" }, FontId::new(12.5, widgets::semibold()), Color32::WHITE);
        if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if let Some(first) = artist.top_tracks.first() {
                *on_play_track = Some(first.clone());
            }
        } else if card_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *on_open_artist = Some(artist.name.clone());
        }
    });
}
