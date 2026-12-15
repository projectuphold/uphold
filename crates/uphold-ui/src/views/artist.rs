use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use uphold_core::models::{Album, Artist, Playlist, Track};
use crate::covers::CoverManager;
use crate::theme::ThemePalette;
use crate::widgets::{self, Icon};

const PAD: f32 = 40.0;

pub fn format_monthly_listeners(n: u64) -> String {
    let val = if n >= 1_000_000_000 {
        format!("{:.1}B", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        let m = n as f64 / 1_000_000.0;
        if m >= 100.0 {
            format!("{:.0}M", m)
        } else {
            format!("{:.1}M", m)
        }
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    };
    format!("{} {}", val, crate::i18n::t("monthly listeners"))
}

pub fn collect_library_artists(tracks: &[Track], recent: &[Track], search_artists: &[Artist]) -> Vec<Artist> {
    let mut map: std::collections::BTreeMap<String, Artist> = std::collections::BTreeMap::new();
    for t in tracks.iter().chain(recent.iter()) {
        let primary = t.artist.split(',').next().unwrap_or(&t.artist).trim();
        if primary.is_empty() || primary.eq_ignore_ascii_case("Unknown Artist") {
            continue;
        }
        let key = primary.to_lowercase();
        let entry = map.entry(key).or_insert_with(|| Artist {
            id: format!("art-{}", primary.to_lowercase().replace(' ', "-")),
            name: primary.to_string(),
            image_url: t.artwork_url.clone(),
            bio: None,
            top_tracks: Vec::new(),
            albums: Vec::new(),
            is_followed: false,
            monthly_listeners: None,
        });
        if !entry.top_tracks.iter().any(|x| x.id == t.id) {
            entry.top_tracks.push(t.clone());
        }
        if entry.image_url.is_none() {
            entry.image_url = t.artwork_url.clone();
        }
    }
    for sa in search_artists {
        let key = sa.name.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        map.entry(key).or_insert_with(|| sa.clone());
    }
    let mut list: Vec<Artist> = map.into_values().collect();
    list.sort_by(|a, b| b.top_tracks.len().cmp(&a.top_tracks.len()).then_with(|| a.name.cmp(&b.name)));
    list
}

pub fn render_artists_directory_view(
    ui: &mut Ui,
    palette: &ThemePalette,
    covers: &CoverManager,
    artists: &[Artist],
    on_open_artist: &mut Option<String>,
) {
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 16.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(200.0);

        ui.add_space(if compact { 16.0 } else { 28.0 });
        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Artists")
                        .family(widgets::bold())
                        .size(if compact { 24.0 } else { 30.0 })
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Tap any artist to view their discography, top tracks, and albums.")
                        .size(13.0)
                        .color(palette.text_secondary),
                );
            });
        });
        ui.add_space(20.0);

        if artists.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(
                    egui::RichText::new("No artists yet — search or play songs to populate your artists.")
                        .size(13.5)
                        .color(palette.text_dim),
                );
            });
            return;
        }

        let gap = if compact { 12.0 } else { 18.0 };
        let cols = if compact { 2 } else { ((w + gap) / 185.0).floor().clamp(2.0, 5.0) as usize };
        let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = card_w + 54.0;

        for row in artists.chunks(cols) {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                for (i, artist) in row.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                    }
                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
                    let hovered = resp.hovered();
                    let painter = ui.painter();
                    widgets::glass_surface(
                        painter,
                        rect,
                        if palette.is_liquid { 18.0 } else { 14.0 },
                        hovered,
                        palette.is_liquid,
                        if hovered { palette.bg_hover } else { palette.bg_card },
                        if hovered { palette.border_light } else { palette.border },
                    );

                    let av_sz = (card_w - 28.0).max(56.0);
                    let av_rect = Rect::from_center_size(
                        pos2(rect.center().x, rect.min.y + 14.0 + av_sz * 0.5),
                        vec2(av_sz, av_sz),
                    );
                    widgets::artwork(ui, av_rect, covers.get_for_artist(artist), av_sz * 0.5, palette.bg_hover);

                    let painter = ui.painter();
                    let ty = av_rect.max.y + 10.0;
                    widgets::text_fit(
                        painter,
                        pos2(rect.min.x + 12.0, ty),
                        card_w - 24.0,
                        &artist.name,
                        FontId::new(13.5, widgets::semibold()),
                        palette.text_primary,
                    );
                    let sub = if artist.top_tracks.is_empty() {
                        "Artist".to_string()
                    } else if artist.top_tracks.len() == 1 {
                        "1 song in library".to_string()
                    } else {
                        format!("{} songs in library", artist.top_tracks.len())
                    };
                    widgets::text_fit(
                        painter,
                        pos2(rect.min.x + 12.0, ty + 19.0),
                        card_w - 24.0,
                        &sub,
                        FontId::proportional(11.5),
                        palette.text_secondary,
                    );

                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_open_artist = Some(artist.name.clone());
                    }
                }
            });
            ui.add_space(gap);
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}

fn paint_hero_back(
    ui: &mut Ui,
    rect: Rect,
    pad: f32,
    is_loading: bool,
    time: f64,
    palette: &ThemePalette,
    on_back: &mut bool,
) {
    let back_r = Rect::from_min_size(pos2(rect.min.x + pad, rect.min.y + 16.0), vec2(78.0, 30.0));
    let back_resp = ui.interact(back_r, ui.id().with("artist_hero_back"), Sense::click());
    let p = ui.painter();
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            p,
            back_r,
            &[crate::liquid_glass::GlassPrim::pill(back_r)],
            0.0,
            false,
            if back_resp.hovered() { 0.35 } else { 0.0 },
        );
    } else {
        p.rect_filled(
            back_r,
            15.0,
            Color32::from_rgba_unmultiplied(12, 14, 22, if back_resp.hovered() { 180 } else { 135 }),
        );
        p.rect_stroke(back_r, 15.0, Stroke::new(1.0_f32, Color32::from_white_alpha(38)));
    }
    p.text(
        back_r.center(),
        Align2::CENTER_CENTER,
        "<  Back",
        FontId::new(13.0, widgets::semibold()),
        Color32::WHITE,
    );
    if back_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *on_back = true;
    }
    if is_loading {
        let vr = Rect::from_min_size(pos2(back_r.max.x + 12.0, back_r.min.y + 2.0), vec2(62.0, 26.0));
        widgets::render_visualizer_loader(p, vr.center(), palette.accent, time, 0.42);
        ui.ctx().request_repaint();
    }
}

fn paint_hero_actions(
    ui: &mut Ui,
    cx: f32,
    btn_y: f32,
    artist: &Artist,
    palette: &ThemePalette,
    hero_accent: Color32,
    on_play_all: &mut Option<Vec<Track>>,
    on_shuffle_all: &mut Option<Vec<Track>>,
) {
    let play_c = pos2(cx - 26.0, btn_y);
    let play_r = Rect::from_center_size(play_c, vec2(48.0, 48.0));
    let play = ui.interact(play_r, ui.id().with("artist_hero_play"), Sense::click());
    let play_rad = if play.hovered() { 24.5 } else { 23.0 };

    let shuf_c = pos2(cx + 26.0, btn_y);
    let shuf_r = Rect::from_center_size(shuf_c, vec2(38.0, 38.0));
    let shuf = ui.interact(shuf_r, ui.id().with("artist_hero_shuffle"), Sense::click());
    let shuf_rad = if shuf.hovered() { 19.0 } else { 18.0 };

    let p = ui.painter();
    if palette.is_liquid {
        let group_r = Rect::from_min_max(
            pos2(play_c.x - 28.0, play_c.y - 28.0),
            pos2(shuf_c.x + 24.0, play_c.y + 28.0),
        );
        crate::liquid_glass::paint_liquid_group(
            p,
            group_r,
            &[
                crate::liquid_glass::GlassPrim::circle(play_c, play_rad),
                crate::liquid_glass::GlassPrim::circle(shuf_c, shuf_rad),
            ],
            0.0,
            false,
            if play.hovered() || shuf.hovered() { 0.35 } else { 0.0 },
        );
        p.circle_filled(
            play_c,
            play_rad,
            widgets::with_alpha(hero_accent, if play.hovered() { 185 } else { 145 }),
        );
        widgets::paint_icon(
            p,
            Rect::from_center_size(play_c + vec2(1.5, 0.0), vec2(17.0, 17.0)),
            Icon::Play,
            Color32::WHITE,
        );
        widgets::paint_icon(p, Rect::from_center_size(shuf_c, vec2(14.0, 14.0)), Icon::Shuffle, Color32::WHITE);
    } else {
        p.circle_filled(
            play_c,
            play_rad,
            if play.hovered() {
                widgets::mix(hero_accent, Color32::WHITE, 0.14)
            } else {
                hero_accent
            },
        );
        widgets::paint_icon(
            p,
            Rect::from_center_size(play_c + vec2(1.5, 0.0), vec2(17.0, 17.0)),
            Icon::Play,
            Color32::WHITE,
        );
        p.circle_filled(
            shuf_c,
            shuf_rad,
            Color32::from_white_alpha(if shuf.hovered() { 54 } else { 30 }),
        );
        p.circle_stroke(shuf_c, shuf_rad, Stroke::new(1.0_f32, Color32::from_white_alpha(48)));
        widgets::paint_icon(p, Rect::from_center_size(shuf_c, vec2(14.0, 14.0)), Icon::Shuffle, Color32::WHITE);
    }

    if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !artist.top_tracks.is_empty() {
        *on_play_all = Some(artist.top_tracks.clone());
    }
    if shuf.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !artist.top_tracks.is_empty() {
        *on_shuffle_all = Some(artist.top_tracks.clone());
    }
    if let Some(ml) = artist.monthly_listeners {
        p.text(
            pos2(cx, btn_y + 34.0),
            Align2::CENTER_CENTER,
            format_monthly_listeners(ml),
            FontId::new(12.0, widgets::semibold()),
            Color32::from_white_alpha(190),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_artist_detail_view(
    ui: &mut Ui,
    artist: &Artist,
    is_loading: bool,
    palette: &ThemePalette,
    covers: &CoverManager,
    playlists: &[Playlist],
    current_track_id: Option<&str>,
    is_playing: bool,
    on_back: &mut bool,
    on_play_track: &mut Option<Track>,
    on_play_all: &mut Option<Vec<Track>>,
    on_shuffle_all: &mut Option<Vec<Track>>,
    on_toggle_like: &mut Option<String>,
    on_track_action: &mut Option<widgets::TrackAction>,
    on_open_album: &mut Option<Album>,
) {
    let time = ui.input(|i| i.time);
    let full = ui.max_rect();
    let (motion_banner, motion_logo) = crate::apple_motion::current_artist_motion(&artist.name);
    let (motion_ambient, motion_accent) = crate::apple_motion::current_artist_colors(&artist.name);
    let hero_accent = motion_accent.unwrap_or(palette.accent);
    let page_bg = motion_ambient.map(|amb| widgets::mix(Color32::from_rgb(8, 10, 14), amb, 0.18));
    if let (Some(amb), Some(bg)) = (motion_ambient, page_bg) {
        ui.painter().rect_filled(
            full,
            0.0,
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 236),
        );
        widgets::radial_glow(
            ui.painter(),
            pos2(full.min.x + full.width() * 0.28, full.min.y + full.height() * 0.18),
            full.width().max(520.0) * 0.62,
            widgets::with_alpha(motion_accent.unwrap_or(amb), 56),
        );
        widgets::radial_glow(
            ui.painter(),
            pos2(full.max.x - full.width() * 0.18, full.max.y - full.height() * 0.12),
            full.width().max(520.0) * 0.54,
            widgets::with_alpha(amb, 38),
        );
    } else {
        widgets::radial_glow(
            ui.painter(),
            pos2(full.min.x + full.width() * 0.35, full.min.y - 30.0),
            full.width().max(520.0) * 0.52,
            widgets::with_alpha(palette.accent, 36),
        );
    }

    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let compact = ui.available_width() < 540.0;
        let pad = if compact { 16.0 } else { PAD };
        let w = (ui.available_width() - pad * 2.0).max(200.0);

        if let Some((b_id, b_sz)) = motion_banner {
            let hero_w = ui.available_width().max(260.0);
            let hero_h = if compact { 270.0 } else { 390.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(hero_w, hero_h), Sense::hover());
            widgets::artwork_tex_id(ui, rect, b_id, b_sz, 0.0);
            let p = ui.painter();
            let fade_start = rect.min.y + hero_h * 0.36;
            let bg = page_bg.unwrap_or(palette.bg_base);
            let stops: [(f32, u8); 4] = [
                (fade_start, 0),
                (fade_start + (rect.max.y - fade_start) * 0.35, 58),
                (fade_start + (rect.max.y - fade_start) * 0.72, 175),
                (rect.max.y + 1.0, 250),
            ];
            let mut mesh = egui::Mesh::default();
            for (idx, &(y, a)) in stops.iter().enumerate() {
                let c = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), a);
                mesh.colored_vertex(pos2(rect.min.x, y), c);
                mesh.colored_vertex(pos2(rect.max.x, y), c);
                if idx > 0 {
                    let b = (idx as u32 - 1) * 2;
                    mesh.add_triangle(b, b + 1, b + 2);
                    mesh.add_triangle(b + 1, b + 3, b + 2);
                }
            }
            p.add(egui::Shape::mesh(mesh));

            paint_hero_back(ui, rect, pad, is_loading, time, palette, on_back);

            let cx = rect.center().x;
            let has_ml = artist.monthly_listeners.is_some();
            let btn_y = rect.max.y - if has_ml { 56.0 } else { 40.0 };
            if let Some((l_id, l_sz)) = motion_logo {
                let max_lw = (hero_w * 0.50).clamp(180.0, 380.0);
                let max_lh = if compact { 76.0 } else { 112.0 };
                let aspect = (l_sz.x / l_sz.y.max(1.0)).max(0.2);
                let (lw, lh) = if max_lw / max_lh > aspect {
                    (max_lh * aspect, max_lh)
                } else {
                    (max_lw, max_lw / aspect)
                };
                let logo_r = Rect::from_center_size(pos2(cx, btn_y - 38.0 - lh * 0.5), vec2(lw, lh));
                egui::Image::new(egui::load::SizedTexture::new(l_id, l_sz)).paint_at(ui, logo_r);
            } else {
                ui.painter().text(
                    pos2(cx, btn_y - 54.0),
                    Align2::CENTER_CENTER,
                    &artist.name,
                    FontId::new(if compact { 28.0 } else { 40.0 }, widgets::bold()),
                    Color32::WHITE,
                );
            }

            paint_hero_actions(ui, cx, btn_y, artist, palette, hero_accent, on_play_all, on_shuffle_all);
        } else {
            let hero_w = ui.available_width().max(260.0);
            let av_sz = if compact { 126.0 } else { 156.0 };
            let title_h = if let Some((_, l_sz)) = motion_logo {
                let max_lw = (hero_w * 0.48).clamp(180.0, 360.0);
                let max_lh = if compact { 70.0 } else { 98.0 };
                let aspect = (l_sz.x / l_sz.y.max(1.0)).max(0.2);
                if max_lw / max_lh > aspect { max_lh } else { max_lw / aspect }
            } else if compact {
                34.0
            } else {
                46.0
            };
            let has_ml = artist.monthly_listeners.is_some();
            let hero_h = 26.0 + av_sz + 18.0 + title_h + 20.0 + 48.0 + if has_ml { 34.0 } else { 14.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(hero_w, hero_h), Sense::hover());

            paint_hero_back(ui, rect, pad, is_loading, time, palette, on_back);

            let cx = rect.center().x;
            let av_rect = Rect::from_center_size(pos2(cx, rect.min.y + 26.0 + av_sz * 0.5), vec2(av_sz, av_sz));
            widgets::artwork(ui, av_rect, covers.get_for_artist(artist), av_sz * 0.5, palette.bg_hover);

            if let Some((l_id, l_sz)) = motion_logo {
                let max_lw = (hero_w * 0.48).clamp(180.0, 360.0);
                let max_lh = if compact { 70.0 } else { 98.0 };
                let aspect = (l_sz.x / l_sz.y.max(1.0)).max(0.2);
                let (lw, lh) = if max_lw / max_lh > aspect {
                    (max_lh * aspect, max_lh)
                } else {
                    (max_lw, max_lw / aspect)
                };
                let logo_r = Rect::from_center_size(pos2(cx, av_rect.max.y + 18.0 + lh * 0.5), vec2(lw, lh));
                egui::Image::new(egui::load::SizedTexture::new(l_id, l_sz)).paint_at(ui, logo_r);
            } else {
                ui.painter().text(
                    pos2(cx, av_rect.max.y + 18.0 + title_h * 0.5),
                    Align2::CENTER_CENTER,
                    &artist.name,
                    FontId::new(if compact { 26.0 } else { 36.0 }, widgets::bold()),
                    palette.text_primary,
                );
            }

            let btn_y = av_rect.max.y + 18.0 + title_h + 42.0;
            paint_hero_actions(ui, cx, btn_y, artist, palette, hero_accent, on_play_all, on_shuffle_all);
        }

        ui.add_space(if compact { 22.0 } else { 30.0 });

        // Top Songs
        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.label(egui::RichText::new("Top Songs").family(widgets::bold()).size(20.0).color(palette.text_primary));
        });
        ui.add_space(10.0);

        if artist.top_tracks.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(
                    egui::RichText::new(if is_loading { "Fetching top songs..." } else { "No songs found for this artist." })
                        .size(13.0)
                        .color(palette.text_secondary),
                );
            });
        } else {
            let num_w = if compact { 26.0 } else { 34.0 };
            let art_w = 40.0;
            let right_w = if compact { 118.0 } else { 136.0 };
            let flex = (w - num_w - art_w - right_w - 28.0).max(120.0);
            let title_w = if compact { flex } else { flex * 0.56 };
            let album_w = if compact { 0.0 } else { flex * 0.44 - 16.0 };
            let x_num = pad + 8.0;
            let x_art = x_num + num_w;
            let x_title = x_art + art_w + 12.0;
            let x_album = x_title + title_w + 16.0;

            for (idx, track) in artist.top_tracks.iter().enumerate() {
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
                    widgets::artwork(ui, art, covers.get_for_track(track), 6.0, palette.bg_card);

                    let painter = ui.painter();
                    let title_col = if is_current { palette.accent } else { palette.text_primary };
                    widgets::text_fit(painter, pos2(ox + x_title, y - 18.0), title_w, &track.title, FontId::new(14.0, widgets::semibold()), title_col);
                    widgets::text_fit(painter, pos2(ox + x_title, y + 1.0), title_w, &track.artist, FontId::proportional(12.5), palette.text_secondary);
                    if !compact {
                        widgets::text_fit(painter, pos2(ox + x_album, y - 9.0), album_w, track.album.as_deref().unwrap_or("Single"), FontId::proportional(13.0), palette.text_secondary);
                    }

                    let mins = track.duration as u64 / 60;
                    let secs = track.duration as u64 % 60;
                    painter.text(pos2(rect.max.x - 12.0, y), Align2::RIGHT_CENTER, format!("{}:{:02}", mins, secs), FontId::proportional(13.0), palette.text_dim);

                    let dots_c = pos2(rect.max.x - 62.0, y);
                    let dots_clicked = widgets::track_dots_button(
                        ui,
                        dots_c,
                        ui.id().with(("art_dots", idx)),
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
                    let heart = ui.interact(heart_rect, ui.id().with(("art_heart", idx)), Sense::click());
                    if track.liked || hovered || heart.hovered() || compact {
                        if heart.hovered() {
                            ui.painter().circle_filled(heart_c, 14.0, Color32::from_white_alpha(18));
                        }
                        let icon = if track.liked { Icon::HeartFilled } else { Icon::Heart };
                        let col = if track.liked { palette.accent } else if heart.hovered() { palette.text_primary } else { palette.text_dim };
                        widgets::paint_icon(ui.painter(), Rect::from_center_size(heart_c, vec2(15.0, 15.0)), icon, col);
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

        // Albums & Releases
        if !artist.albums.is_empty() {
            ui.add_space(if compact { 24.0 } else { 32.0 });
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.label(egui::RichText::new("Albums & Releases").family(widgets::bold()).size(20.0).color(palette.text_primary));
            });
            ui.add_space(14.0);

            let gap = if compact { 12.0 } else { 18.0 };
            let cols = if compact { 2 } else { ((w + gap) / 180.0).floor().clamp(2.0, 5.0) as usize };
            let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;

            for chunk in artist.albums.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for (i, alb) in chunk.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(gap);
                        }
                        let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_w + 52.0), Sense::click());
                        let art_rect = Rect::from_min_size(rect.min, vec2(card_w, card_w));
                        let painter = ui.painter();
                        if resp.hovered() {
                            painter.rect_filled(art_rect.translate(vec2(0.0, 4.0)), 10.0, Color32::from_black_alpha(80));
                        }
                        widgets::artwork(ui, art_rect, covers.get_for_album(alb), 10.0, palette.bg_card);

                        if resp.hovered() {
                            let btn_center = pos2(art_rect.max.x - 24.0, art_rect.max.y - 24.0);
                            ui.painter().circle_filled(btn_center, 16.0, Color32::WHITE);
                            widgets::paint_icon(ui.painter(), Rect::from_center_size(btn_center + vec2(1.0, 0.0), vec2(11.0, 11.0)), Icon::Play, Color32::from_rgb(12, 12, 14));
                        }

                        let ty = art_rect.max.y + 8.0;
                        widgets::text_fit(ui.painter(), pos2(rect.min.x, ty), card_w, &alb.title, FontId::new(13.0, widgets::semibold()), palette.text_primary);
                        let meta = match alb.year {
                            Some(y) if alb.track_count > 0 => format!("{} • {} tracks", y, alb.track_count),
                            Some(y) => y.to_string(),
                            None if alb.track_count > 0 => format!("{} tracks", alb.track_count),
                            None => artist.name.clone(),
                        };
                        widgets::text_fit(ui.painter(), pos2(rect.min.x, ty + 19.0), card_w, &meta, FontId::proportional(11.5), palette.text_secondary);

                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            let mut open_alb = alb.clone();
                            if open_alb.tracks.is_empty() {
                                open_alb.tracks = artist
                                    .top_tracks
                                    .iter()
                                    .filter(|t| t.album.as_deref().map_or(false, |a| a.eq_ignore_ascii_case(&alb.title)))
                                    .cloned()
                                    .collect();
                            }
                            *on_open_album = Some(open_alb);
                        }
                    }
                });
                ui.add_space(gap);
            }
        }

        ui.add_space(if palette.is_liquid && !palette.is_apple { 108.0 } else { 48.0 });
    });
}
