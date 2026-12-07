use egui::{pos2, vec2, Align2, Color32, Context, FontId, Id, Order, Rect, Sense, Stroke, Ui};
use uphold_audio::{AudioEffect, AudioEngine};
use uphold_core::models::{LyricsData, Playlist, Track};
use uphold_metadata::LrcCandidate;
use uphold_ytdlp::AudioSourceCandidate;
use crate::covers::CoverManager;
use crate::mobile::icons::{self, MobIcon};
use crate::mobile::tokens::{self, MobileTheme, PAD_X};
use crate::widgets::{self, TrackAction};
use crate::SleepTimerMode;

const TRACK_SHEET_ID: &str = "mob3_track_action_sheet_track";

pub fn open_track_sheet(ctx: &Context, track: Track) {
    ctx.data_mut(|d| d.insert_temp(Id::new(TRACK_SHEET_ID), Some(track)));
}

pub fn render_bottom_sheet(
    ctx: &Context,
    id: &str,
    open: &mut bool,
    max_height_ratio: f32,
    t: &MobileTheme,
    content: impl FnOnce(&mut Ui, f32, &mut bool),
) {
    let anim_t = ctx.animate_bool_with_time(Id::new(("mob3_sheet_t", id)), *open, t.anim_time(0.22));
    if !*open && anim_t <= 0.01 {
        return;
    }

    let screen = ctx.screen_rect();
    let ease = 1.0 - (1.0 - anim_t).powi(3);
    let max_h = (screen.height() * max_height_ratio).clamp(240.0, screen.height() - 48.0);
    let safe_b = tokens::bottom_safe_inset();
    let drag_id = Id::new(("mob3_sheet_drag", id));
    let mut drag_y: f32 = ctx.data_mut(|d| d.get_temp(drag_id).unwrap_or(0.0));
    if !*open {
        drag_y = 0.0;
        ctx.data_mut(|d| d.insert_temp(drag_id, 0.0_f32));
    }

    let slide_y = (1.0 - ease) * max_h + drag_y.max(0.0);
    let sheet_top = screen.max.y - max_h + slide_y;

    egui::Area::new(Id::new(("mob3_sheet_area", id)))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.set_max_size(screen.size());

            let scrim_alpha = ((t.scrim.a() as f32) * ease).round() as u8;
            let scrim_col = Color32::from_rgba_unmultiplied(0, 0, 0, scrim_alpha);
            ui.painter().rect_filled(screen, 0.0, scrim_col);

            let scrim_rect = Rect::from_min_max(screen.min, pos2(screen.max.x, sheet_top.max(screen.min.y)));
            if ui.interact(scrim_rect, Id::new(("mob3_scrim", id)), Sense::click()).clicked() {
                *open = false;
            }

            let sheet_rect = Rect::from_min_max(pos2(screen.min.x, sheet_top), screen.max);
            let rounding = egui::Rounding { nw: 24.0, ne: 24.0, sw: 0.0, se: 0.0 };
            let bg = if t.is_light { Color32::from_rgb(248, 248, 250) } else { widgets::mix(t.canvas, Color32::WHITE, 0.065) };
            ui.painter().rect_filled(sheet_rect, rounding, bg);
            ui.painter().rect_stroke(sheet_rect, rounding, Stroke::new(1.0_f32, t.hairline));

            let handle_zone = Rect::from_min_size(sheet_rect.min, vec2(sheet_rect.width(), 34.0));
            let hresp = ui.interact(handle_zone, Id::new(("mob3_hzone", id)), Sense::click_and_drag());
            let pill = Rect::from_center_size(pos2(sheet_rect.center().x, sheet_rect.min.y + 13.0), vec2(40.0, 4.0));
            ui.painter().rect_filled(pill, 2.0, t.border_subtle);

            if hresp.dragged() {
                drag_y = (drag_y + hresp.drag_delta().y).max(0.0);
                ctx.data_mut(|d| d.insert_temp(drag_id, drag_y));
                ctx.request_repaint();
            } else if hresp.drag_stopped() {
                if drag_y > 70.0 {
                    *open = false;
                }
                ctx.data_mut(|d| d.insert_temp(drag_id, 0.0_f32));
            }

            let body_r = Rect::from_min_max(
                pos2(sheet_rect.min.x, sheet_rect.min.y + 26.0),
                pos2(sheet_rect.max.x, (screen.max.y - safe_b).max(sheet_rect.min.y + 80.0)),
            );
            let mut close_req = false;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_r), |ui| {
                ui.set_clip_rect(body_r);
                let inner_w = (body_r.width() - PAD_X * 2.0).max(200.0);
                content(ui, inner_w, &mut close_req);
            });
            if close_req {
                *open = false;
            }
        });
}

pub fn sheet_action_row(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    w: f32,
    icon: MobIcon,
    label: &str,
    sublabel: Option<&str>,
    tint: Color32,
    t: &MobileTheme,
) -> bool {
    let h = if sublabel.is_some() { 58.0 } else { 52.0 };
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(PAD_X);
        let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        let id_v = Id::new(id);
        let _ = tokens::press_scale(ui, id_v, resp.is_pointer_button_down_on(), t);
        if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(r, 11.0, t.surface_pressed);
        }
        icons::draw(ui.painter(), pos2(r.min.x + 14.0, r.center().y), 18.0, icon, tint);
        let tx = r.min.x + 44.0;
        let tw = (r.max.x - tx - 8.0).max(80.0);
        if let Some(sub) = sublabel {
            tokens::draw_text_fit(
                ui,
                pos2(tx, r.center().y - 8.5),
                Align2::LEFT_CENTER,
                label,
                FontId::new(14.5, widgets::semibold()),
                tint,
                tw,
            );
            tokens::draw_text_fit(
                ui,
                pos2(tx, r.center().y + 9.5),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(12.0),
                t.text_secondary,
                tw,
            );
        } else {
            tokens::draw_text_fit(
                ui,
                pos2(tx, r.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::new(14.5, widgets::semibold()),
                tint,
                tw,
            );
        }
        if resp.clicked() {
            clicked = true;
        }
    });
    clicked
}

pub fn render_track_action_sheet(
    ctx: &Context,
    playlists: &[Playlist],
    covers: &CoverManager,
    t: &MobileTheme,
    on_action: &mut Option<TrackAction>,
) {
    let current: Option<Track> = ctx.data_mut(|d| d.get_temp(Id::new(TRACK_SHEET_ID)).flatten());
    let mut open = current.is_some();
    let Some(track) = current else {
        let mut dummy = false;
        render_bottom_sheet(ctx, "track_opts", &mut dummy, 0.70, t, |_, _, _| {});
        return;
    };

    render_bottom_sheet(ctx, "track_opts", &mut open, 0.72, t, |ui, w, close| {
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (hdr, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
            let art_r = Rect::from_min_size(pos2(hdr.min.x, hdr.center().y - 25.0), vec2(50.0, 50.0));
            tokens::paint_artwork(ui, art_r, covers.get_for_track(&track), 10.0, MobIcon::Note, t);
            let tx = art_r.max.x + 13.0;
            let tw = (hdr.max.x - tx).max(80.0);
            tokens::draw_text_fit(
                ui,
                pos2(tx, hdr.center().y - 9.0),
                Align2::LEFT_CENTER,
                &track.title,
                FontId::new(16.0, widgets::bold()),
                t.text_primary,
                tw,
            );
            tokens::draw_text_fit(
                ui,
                pos2(tx, hdr.center().y + 10.0),
                Align2::LEFT_CENTER,
                &track.artist,
                FontId::proportional(13.0),
                t.text_secondary,
                tw,
            );
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (div, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
            ui.painter().rect_filled(div, 0.0, t.hairline);
        });
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("mob3_tr_sheet_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if sheet_action_row(ui, "m3ts_play", w, MobIcon::Play, "Play Now", None, t.accent, t) {
                    *on_action = Some(TrackAction::PlayNow(track.clone()));
                    *close = true;
                }
                if sheet_action_row(ui, "m3ts_next", w, MobIcon::Next, "Play Next", Some("Insert right after current track"), t.text_primary, t) {
                    *on_action = Some(TrackAction::PlayNext(track.clone()));
                    *close = true;
                }
                if sheet_action_row(ui, "m3ts_q", w, MobIcon::Queue, "Add to Queue", None, t.text_primary, t) {
                    *on_action = Some(TrackAction::AddToQueue(track.clone()));
                    *close = true;
                }
                let like_lbl = if track.liked { "Remove from Liked Songs" } else { "Save to Liked Songs" };
                let like_ic = if track.liked { MobIcon::HeartSolid } else { MobIcon::Heart };
                let like_col = if track.liked { t.accent } else { t.text_primary };
                if sheet_action_row(ui, "m3ts_like", w, like_ic, like_lbl, None, like_col, t) {
                    *on_action = Some(TrackAction::ToggleLike(track.id.clone()));
                    *close = true;
                }
                if sheet_action_row(ui, "m3ts_art", w, MobIcon::Mic, "View Artist", Some(&track.artist), t.text_primary, t) {
                    *on_action = Some(TrackAction::ViewArtist(track.artist.clone()));
                    *close = true;
                }
                if !track.is_local {
                    if sheet_action_row(ui, "m3ts_dl", w, MobIcon::Download, "Download for Offline", Some("Save audio locally for offline playback"), t.text_primary, t) {
                        *on_action = Some(TrackAction::DownloadOffline(track.clone()));
                        *close = true;
                    }
                }
                if sheet_action_row(ui, "m3ts_repick", w, MobIcon::Console, "Re-pick Audio Source", Some("Choose a different stream match"), t.text_primary, t) {
                    *on_action = Some(TrackAction::RepickAudio(track.clone()));
                    *close = true;
                }
                if sheet_action_row(ui, "m3ts_copy", w, MobIcon::Note, "Copy Track Info", None, t.text_primary, t) {
                    ui.ctx().copy_text(format!("{} - {}", track.artist, track.title));
                    *close = true;
                }

                if !playlists.is_empty() {
                    ui.add_space(12.0);
                    tokens::eyebrow(ui, "Playlists", t);
                    ui.add_space(6.0);
                    for pl in playlists {
                        let sub = format!("{} tracks", pl.tracks.len());
                        let in_pl = pl.tracks.iter().any(|pt| pt.id == track.id);
                        if in_pl {
                            let lbl = format!("Remove from {}", pl.title);
                            if sheet_action_row(ui, ("m3ts_pl_rm", &pl.id), w, MobIcon::Close, &lbl, Some(&sub), t.danger, t) {
                                *on_action = Some(TrackAction::RemoveFromPlaylist {
                                    playlist_id: pl.id.clone(),
                                    track_id: track.id.clone(),
                                });
                                *close = true;
                            }
                        } else if sheet_action_row(ui, ("m3ts_pl", &pl.id), w, MobIcon::Plus, &pl.title, Some(&sub), t.text_primary, t) {
                            *on_action = Some(TrackAction::AddToPlaylist {
                                track: track.clone(),
                                playlist_id: pl.id.clone(),
                            });
                            *close = true;
                        }
                    }
                }
                ui.add_space(16.0);
            });
    });

    if !open {
        ctx.data_mut(|d| d.insert_temp::<Option<Track>>(Id::new(TRACK_SHEET_ID), None));
    }
}

pub fn render_queue_sheet(
    ctx: &Context,
    audio: &mut AudioEngine,
    covers: &CoverManager,
    open: &mut bool,
    t: &MobileTheme,
    on_play_queue_idx: &mut Option<usize>,
) {
    render_bottom_sheet(ctx, "queue_sheet", open, 0.78, t, |ui, w, close| {
        let status = audio.status();
        let queue = audio.queue();

        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (hdr, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
            ui.painter().text(
                pos2(hdr.min.x, hdr.center().y),
                Align2::LEFT_CENTER,
                "Up Next",
                FontId::new(22.0, widgets::bold()),
                t.text_primary,
            );
            let close_r = Rect::from_min_size(pos2(hdr.max.x - 40.0, hdr.min.y), vec2(40.0, 42.0));
            let cresp = ui.interact(close_r, Id::new("m3q_close"), Sense::click());
            icons::draw(ui.painter(), close_r.center(), 17.0, MobIcon::Close, t.text_secondary);
            if cresp.clicked() {
                *close = true;
            }
            if !queue.is_empty() {
                let clr_r = Rect::from_min_size(pos2(close_r.min.x - 62.0, hdr.min.y), vec2(56.0, 42.0));
                let clresp = ui.interact(clr_r, Id::new("m3q_clear"), Sense::click());
                ui.painter().text(
                    clr_r.center(),
                    Align2::CENTER_CENTER,
                    "Clear",
                    FontId::new(13.5, widgets::semibold()),
                    t.text_secondary,
                );
                if clresp.clicked() {
                    audio.clear_queue();
                }
            }
        });

        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("mob3_queue_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(ref cur) = status.current_track {
                    tokens::eyebrow(ui, "Now playing", t);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(PAD_X);
                        let (r, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
                        ui.painter().rect_filled(r, 12.0, t.accent_soft);
                        let ar = Rect::from_min_size(pos2(r.min.x + 8.0, r.center().y - 22.0), vec2(44.0, 44.0));
                        tokens::paint_artwork(ui, ar, covers.get_for_track(cur), 8.0, MobIcon::Note, t);
                        let tx = ar.max.x + 12.0;
                        let tw = (r.max.x - tx - 12.0).max(80.0);
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y - 8.5),
                            Align2::LEFT_CENTER,
                            &cur.title,
                            FontId::new(14.5, widgets::semibold()),
                            t.text_primary,
                            tw,
                        );
                        tokens::draw_text_fit(
                            ui,
                            pos2(tx, r.center().y + 9.5),
                            Align2::LEFT_CENTER,
                            &cur.artist,
                            FontId::proportional(12.0),
                            t.text_secondary,
                            tw,
                        );
                    });
                    ui.add_space(16.0);
                }

                tokens::eyebrow(ui, &format!("Queue ({})", queue.len()), t);
                ui.add_space(6.0);

                if queue.is_empty() {
                    ui.add_space(22.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Your queue is empty.").size(14.0).color(t.text_secondary));
                    });
                } else {
                    let mut swap_req: Option<(usize, usize)> = None;
                    let mut rem_req: Option<usize> = None;
                    let mut q_vis: Vec<Track> = Vec::new();
                    for (idx, tr) in queue.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD_X);
                            let (r, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
                            if ui.clip_rect().intersects(r.expand(160.0)) && covers.get_for_track(tr).is_none() {
                                q_vis.push(tr.clone());
                            }
                            let del_r = Rect::from_min_size(pos2(r.max.x - 32.0, r.min.y + 8.0), vec2(32.0, 44.0));
                            let dn_r = Rect::from_min_size(pos2(del_r.min.x - 30.0, r.min.y + 8.0), vec2(28.0, 44.0));
                            let up_r = Rect::from_min_size(pos2(dn_r.min.x - 30.0, r.min.y + 8.0), vec2(28.0, 44.0));
                            let body_r = Rect::from_min_max(r.min, pos2(up_r.min.x - 4.0, r.max.y));

                            let bresp = ui.interact(body_r, Id::new(("m3q_play", idx)), Sense::click());
                            if bresp.is_pointer_button_down_on() {
                                ui.painter().rect_filled(r, 10.0, t.surface_1);
                            }

                            let ar = Rect::from_min_size(pos2(r.min.x, r.center().y - 22.0), vec2(44.0, 44.0));
                            tokens::paint_artwork(ui, ar, covers.get_for_track(tr), 8.0, MobIcon::Note, t);
                            let tx = ar.max.x + 12.0;
                            let tw = (body_r.max.x - tx).max(60.0);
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
                            if bresp.clicked() {
                                *on_play_queue_idx = Some(idx);
                            }

                            if idx > 0 {
                                let uresp = ui.interact(up_r, Id::new(("m3q_up", idx)), Sense::click());
                                icons::draw(ui.painter(), up_r.center(), 14.0, MobIcon::ArrowUp, t.text_muted);
                                if uresp.clicked() {
                                    swap_req = Some((idx, idx - 1));
                                }
                            }
                            if idx + 1 < queue.len() {
                                let dresp = ui.interact(dn_r, Id::new(("m3q_dn", idx)), Sense::click());
                                icons::draw(ui.painter(), dn_r.center(), 14.0, MobIcon::ArrowDown, t.text_muted);
                                if dresp.clicked() {
                                    swap_req = Some((idx, idx + 1));
                                }
                            }
                            let xresp = ui.interact(del_r, Id::new(("m3q_del", idx)), Sense::click());
                            icons::draw(ui.painter(), del_r.center(), 13.5, MobIcon::Close, t.text_muted);
                            if xresp.clicked() {
                                rem_req = Some(idx);
                            }

                            if idx + 1 < queue.len() {
                                ui.painter().line_segment(
                                    [pos2(tx, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)],
                                    Stroke::new(1.0_f32, t.hairline),
                                );
                            }
                        });
                    }
                    if let Some((a, b)) = swap_req {
                        audio.move_queue_item(a, b);
                    }
                    if let Some(rm) = rem_req {
                        audio.remove_queue_at(rm);
                    }
                    tokens::request_track_covers(ui.ctx(), q_vis);
                }
                ui.add_space(20.0);
            });
    });
}

fn studio_chip(ui: &mut Ui, id: impl std::hash::Hash, label: &str, active: bool, t: &MobileTheme) -> bool {
    let font = FontId::new(12.5, widgets::semibold());
    let tw = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), t.text_primary).size().x);
    let (r, resp) = ui.allocate_exact_size(vec2((tw + 24.0).max(58.0), 34.0), Sense::click());
    let sc = tokens::press_scale(ui, Id::new(id), resp.is_pointer_button_down_on(), t);
    let dr = Rect::from_center_size(r.center(), r.size() * sc);
    let bg = if active {
        t.accent
    } else if resp.is_pointer_button_down_on() {
        t.surface_pressed
    } else {
        t.surface_2
    };
    let fg = if active { t.on_accent } else { t.text_primary };
    ui.painter().rect_filled(dr, 9.0, bg);
    ui.painter().text(dr.center(), Align2::CENTER_CENTER, label, font, fg);
    resp.clicked()
}

pub fn render_audio_studio_sheet(
    ctx: &Context,
    audio: &mut AudioEngine,
    open: &mut bool,
    sleep_timer: &mut SleepTimerMode,
    t: &MobileTheme,
) {
    render_bottom_sheet(ctx, "audio_studio", open, 0.84, t, |ui, w, close| {
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (hdr, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
            ui.painter().text(
                pos2(hdr.min.x, hdr.center().y),
                Align2::LEFT_CENTER,
                "Audio Studio",
                FontId::new(22.0, widgets::bold()),
                t.text_primary,
            );
            let cr = Rect::from_min_size(pos2(hdr.max.x - 40.0, hdr.min.y), vec2(40.0, 42.0));
            let cresp = ui.interact(cr, Id::new("m3fx_close"), Sense::click());
            icons::draw(ui.painter(), cr.center(), 17.0, MobIcon::Close, t.text_secondary);
            if cresp.clicked() {
                *close = true;
            }
        });

        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("mob3_studio_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut eq = audio.eq_snapshot();
                let mut speed = audio.speed();
                let current_fx = eq.effect;

                ui.horizontal(|ui| {
                    ui.add_space(PAD_X);
                    ui.vertical(|ui| {
                        ui.set_width(w);

                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("AUDIO EFFECTS").family(widgets::bold()).size(10.5).extra_letter_spacing(1.1).color(t.text_muted));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(current_fx.name()).family(widgets::semibold()).size(12.5).color(t.accent));
                            });
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for fx in AudioEffect::ALL {
                                if studio_chip(ui, ("m3fx_e", fx.name()), fx.name(), current_fx == fx, t) {
                                    audio.set_audio_effect(fx);
                                    eq = audio.eq_snapshot();
                                    speed = audio.speed();
                                }
                            }
                        });

                        ui.add_space(20.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("SLEEP TIMER").family(widgets::bold()).size(10.5).extra_letter_spacing(1.1).color(t.text_muted));
                            let st_lbl = match *sleep_timer {
                                SleepTimerMode::Off => "Off".to_string(),
                                SleepTimerMode::EndOfTrack => "End of track".to_string(),
                                SleepTimerMode::Until(inst) => {
                                    let rem = inst.saturating_duration_since(std::time::Instant::now()).as_secs();
                                    format!("{}:{:02}", rem / 60, rem % 60)
                                }
                            };
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(st_lbl).family(widgets::semibold()).size(12.5).color(t.accent));
                            });
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if studio_chip(ui, "m3st_off", "Off", matches!(*sleep_timer, SleepTimerMode::Off), t) {
                                *sleep_timer = SleepTimerMode::Off;
                            }
                            for mins in [15u64, 30, 45, 60] {
                                let act = matches!(*sleep_timer, SleepTimerMode::Until(_));
                                if studio_chip(ui, ("m3st_m", mins), &format!("{}m", mins), false && act, t) {
                                    *sleep_timer = SleepTimerMode::Until(
                                        std::time::Instant::now() + std::time::Duration::from_secs(mins * 60),
                                    );
                                }
                            }
                            if studio_chip(ui, "m3st_eot", "End of track", matches!(*sleep_timer, SleepTimerMode::EndOfTrack), t) {
                                *sleep_timer = SleepTimerMode::EndOfTrack;
                            }
                        });

                        ui.add_space(20.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("PLAYBACK SPEED").family(widgets::bold()).size(10.5).extra_letter_spacing(1.1).color(t.text_muted));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(format!("{:.2}x", speed)).family(widgets::semibold()).size(12.5).color(t.accent));
                            });
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for sp in [0.85_f32, 1.0, 1.15, 1.25, 1.5] {
                                if studio_chip(ui, ("m3sp", (sp * 100.0) as u32), &format!("{}x", sp), (speed - sp).abs() < 0.02, t) {
                                    speed = sp;
                                    audio.set_speed(sp);
                                }
                            }
                        });
                        ui.add_space(10.0);
                        let sp_norm = ((speed - 0.5) / 1.5).clamp(0.0, 1.0);
                        let track_bg = if t.is_light { Color32::from_rgba_unmultiplied(0, 0, 0, 36) } else { Color32::from_white_alpha(48) };
                        if let Some(new_norm) = widgets::seek_bar(ui, w, sp_norm, t.accent, track_bg) {
                            let new_sp = ((0.5 + new_norm * 1.5) * 20.0).round() / 20.0;
                            audio.set_speed(new_sp.clamp(0.5, 2.0));
                        }

                        ui.add_space(22.0);
                        let (eq_hdr, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                        ui.painter().text(
                            pos2(eq_hdr.min.x, eq_hdr.center().y),
                            Align2::LEFT_CENTER,
                            "10-BAND EQUALIZER",
                            FontId::new(10.5, widgets::bold()),
                            t.text_muted,
                        );
                        let sw_r = Rect::from_min_size(pos2(eq_hdr.max.x - 46.0, eq_hdr.center().y - 13.0), vec2(46.0, 26.0));
                        let sw_resp = ui.interact(sw_r, Id::new("m3_eq_en"), Sense::click());
                        let sw_t = ui.ctx().animate_bool_with_time(Id::new("m3_eq_t"), eq.enabled, t.anim_time(0.16));
                        let off_bg = if t.is_light { Color32::from_rgba_unmultiplied(0, 0, 0, 36) } else { Color32::from_white_alpha(38) };
                        ui.painter().rect_filled(sw_r, 13.0, widgets::mix(off_bg, t.accent, sw_t));
                        let kx = sw_r.min.x + 13.0 + sw_t * (sw_r.width() - 26.0);
                        ui.painter().circle_filled(pos2(kx, sw_r.center().y), 10.0, Color32::WHITE);
                        if sw_resp.clicked() {
                            eq.enabled = !eq.enabled;
                            audio.set_eq_enabled(eq.enabled);
                        }

                        ui.add_space(10.0);
                        let presets: &[(&str, [f32; 10])] = &[
                            ("Flat", [0.0; 10]),
                            ("Bass Boost", [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 1.0, 1.5, 2.0]),
                            ("Vocal", [-2.0, -1.5, 0.0, 2.5, 4.5, 4.5, 2.5, 1.0, 0.0, -1.0]),
                            ("Treble", [0.0, 0.0, 0.0, 0.5, 1.0, 2.5, 4.0, 5.0, 5.5, 6.0]),
                            ("Electronic", [5.0, 4.0, 2.0, 0.0, -1.5, 1.0, 2.5, 4.0, 4.5, 5.0]),
                        ];
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for (name, gains) in presets {
                                let matches = eq.bands_db.iter().zip(gains.iter()).all(|(a, b)| (a - b).abs() < 0.25);
                                if studio_chip(ui, ("m3eq_p", *name), name, matches, t) {
                                    eq.enabled = true;
                                    audio.set_eq_enabled(true);
                                    for (bi, &db) in gains.iter().enumerate() {
                                        eq.bands_db[bi] = db;
                                        audio.set_eq_band(bi, db);
                                    }
                                }
                            }
                        });

                        ui.add_space(14.0);
                        let freqs = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
                        let deck_h = 152.0;
                        let (deck_r, _) = ui.allocate_exact_size(vec2(w, deck_h), Sense::hover());
                        ui.painter().rect_filled(deck_r, 14.0, t.surface_1);
                        let slot_w = deck_r.width() / 10.0;
                        for b in 0..10 {
                            let sx = deck_r.min.x + (b as f32 + 0.5) * slot_w;
                            let track_top = deck_r.min.y + 18.0;
                            let track_bot = deck_r.max.y - 30.0;
                            let track_h = (track_bot - track_top).max(40.0);
                            let mid_y = (track_top + track_bot) * 0.5;
                            let band_r = Rect::from_min_max(pos2(sx - slot_w * 0.48, track_top - 8.0), pos2(sx + slot_w * 0.48, track_bot + 8.0));
                            let bresp = ui.interact(band_r, Id::new(("m3_eqb", b)), Sense::click_and_drag());
                            if bresp.clicked() || bresp.dragged() {
                                if let Some(ptr) = bresp.interact_pointer_pos() {
                                    let norm = ((track_bot - ptr.y) / track_h).clamp(0.0, 1.0);
                                    let db = ((norm * 24.0 - 12.0) * 2.0).round() * 0.5;
                                    eq.bands_db[b] = db;
                                    eq.enabled = true;
                                    audio.set_eq_enabled(true);
                                    audio.set_eq_band(b, db);
                                }
                            }
                            let norm = ((eq.bands_db[b] + 12.0) / 24.0).clamp(0.0, 1.0);
                            let knob_y = track_bot - norm * track_h;
                            ui.painter().line_segment([pos2(sx, track_top), pos2(sx, track_bot)], Stroke::new(2.5_f32, t.hairline));
                            let fill_col = if eq.enabled { t.accent } else { t.text_muted };
                            ui.painter().line_segment([pos2(sx, mid_y), pos2(sx, knob_y)], Stroke::new(3.0_f32, fill_col));
                            ui.painter().rect_filled(Rect::from_center_size(pos2(sx, knob_y), vec2(12.0, 7.0)), 3.0, fill_col);
                            ui.painter().text(pos2(sx, deck_r.max.y - 14.0), Align2::CENTER_CENTER, freqs[b], FontId::proportional(9.5), t.text_muted);
                        }
                    });
                });
                ui.add_space(20.0);
            });
    });
}

pub fn render_lyric_picker_sheet(
    ctx: &Context,
    open: &mut bool,
    loading: bool,
    candidates: &[LrcCandidate],
    t: &MobileTheme,
) -> (Option<LyricsData>, bool) {
    let mut picked = None;
    let mut import_clicked = false;
    render_bottom_sheet(ctx, "lyric_picker", open, 0.72, t, |ui, w, close| {
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (hdr, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            ui.painter().text(pos2(hdr.min.x, hdr.center().y), Align2::LEFT_CENTER, "Choose Lyrics", FontId::new(20.0, widgets::bold()), t.text_primary);
            let cr = Rect::from_min_size(pos2(hdr.max.x - 40.0, hdr.min.y), vec2(40.0, 40.0));
            if ui.interact(cr, Id::new("m3lp_cl"), Sense::click()).clicked() {
                *close = true;
            }
            icons::draw(ui.painter(), cr.center(), 17.0, MobIcon::Close, t.text_secondary);
        });
        ui.add_space(4.0);
        if sheet_action_row(ui, "m3lp_imp", w, MobIcon::Folder, "Import Lyrics", Some("Load a custom .lrc file from device"), t.accent, t) {
            import_clicked = true;
            *close = true;
        }
        ui.add_space(6.0);
        if loading {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Searching LRCLIB...").size(14.0).color(t.text_secondary));
            });
        } else if candidates.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No alternate matches found.").size(14.0).color(t.text_secondary));
            });
        } else {
            egui::ScrollArea::vertical().id_salt("mob3_lp_scroll").show(ui, |ui| {
                for (i, c) in candidates.iter().enumerate() {
                    let dur_m = (c.duration_sec / 60.0).floor() as u32;
                    let dur_s = (c.duration_sec % 60.0).round() as u32;
                    let sub = format!("{} · {}:{:02} · {} ({} lines)", c.artist_name, dur_m, dur_s, if c.synced { "Synced" } else { "Plain" }, c.line_count);
                    if sheet_action_row(ui, ("m3lp_c", i), w, MobIcon::Lyrics, &c.track_name, Some(&sub), t.text_primary, t) {
                        picked = Some(c.lyrics.clone());
                        *close = true;
                    }
                }
            });
        }
    });
    (picked, import_clicked)
}

pub fn render_audio_picker_sheet(
    ctx: &Context,
    track: &Track,
    open: &mut bool,
    loading: bool,
    candidates: &[AudioSourceCandidate],
    t: &MobileTheme,
) -> Option<String> {
    let mut picked = None;
    render_bottom_sheet(ctx, "audio_picker", open, 0.72, t, |ui, w, close| {
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            let (hdr, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            ui.painter().text(pos2(hdr.min.x, hdr.center().y), Align2::LEFT_CENTER, "Audio Source", FontId::new(20.0, widgets::bold()), t.text_primary);
            let cr = Rect::from_min_size(pos2(hdr.max.x - 40.0, hdr.min.y), vec2(40.0, 40.0));
            if ui.interact(cr, Id::new("m3ap_cl"), Sense::click()).clicked() {
                *close = true;
            }
            icons::draw(ui.painter(), cr.center(), 17.0, MobIcon::Close, t.text_secondary);
        });
        ui.horizontal(|ui| {
            ui.add_space(PAD_X);
            ui.label(egui::RichText::new(format!("{} — {}", track.artist, track.title)).size(12.5).color(t.text_secondary));
        });
        ui.add_space(8.0);
        if loading {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("Searching audio streams...").size(14.0).color(t.text_secondary));
            });
        } else if candidates.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No alternate sources found.").size(14.0).color(t.text_secondary));
            });
        } else {
            egui::ScrollArea::vertical().id_salt("mob3_ap_scroll").show(ui, |ui| {
                for (i, c) in candidates.iter().enumerate() {
                    let dur_str = if c.duration_sec > 0 {
                        format!("{}:{:02}", c.duration_sec / 60, c.duration_sec % 60)
                    } else {
                        "stream".to_string()
                    };
                    let sub = format!("{} · {}", c.channel, dur_str);
                    if sheet_action_row(ui, ("m3ap_c", i), w, MobIcon::Note, &c.title, Some(&sub), t.text_primary, t) {
                        picked = Some(c.video_id.clone());
                        *close = true;
                    }
                }
            });
        }
    });
    picked
}
