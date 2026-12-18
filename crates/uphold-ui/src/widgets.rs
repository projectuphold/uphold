use egui::epaint::Mesh;
use egui::{pos2, vec2, Color32, FontFamily, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, TextureHandle, Ui, Vec2};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};

static AMBIENT_GLOW_DISABLED: AtomicBool = AtomicBool::new(false);
static BLUR_AURA_ENABLED: AtomicBool = AtomicBool::new(true);
static ANIMATIONS_ENABLED: AtomicBool = AtomicBool::new(true);
static COMPACT_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_visual_flags(
    disable_ambient_glow: bool,
    blur_enabled: bool,
    animations_enabled: bool,
    compact_mode: bool,
) {
    AMBIENT_GLOW_DISABLED.store(disable_ambient_glow, Ordering::Relaxed);
    BLUR_AURA_ENABLED.store(blur_enabled, Ordering::Relaxed);
    ANIMATIONS_ENABLED.store(animations_enabled, Ordering::Relaxed);
    COMPACT_MODE.store(compact_mode, Ordering::Relaxed);
}

pub fn ambient_glow_disabled() -> bool {
    AMBIENT_GLOW_DISABLED.load(Ordering::Relaxed)
}

pub fn blur_aura_enabled() -> bool {
    BLUR_AURA_ENABLED.load(Ordering::Relaxed)
}

pub fn animations_enabled() -> bool {
    ANIMATIONS_ENABLED.load(Ordering::Relaxed)
}

pub fn is_compact_mode() -> bool {
    COMPACT_MODE.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Heart,
    HeartFilled,
    Volume,
    Mute,
    Lyrics,
    Queue,
    Mini,
    Fullscreen,
    Close,
    Home,
    Search,
    Explore,
    Note,
    Clock,
    Mic,
    Disc,
    Folder,
    Transfer,
    Plus,
    Gear,
    ChevronDown,
    Sliders,
    Monitor,
    Stats,
    Info,
    ChevronLeft,
    ChevronRight,
    MoreHoriz,
    Check,
    User,
    Users,
    Speaker,
    Shield,
    Sparkles,
    Download,
    Copy,
    Wrench,
    Minus,
    Globe,
}

#[derive(Clone, Debug)]
pub enum TrackAction {
    PlayNow(uphold_core::models::Track),
    PlayNext(uphold_core::models::Track),
    AddToQueue(uphold_core::models::Track),
    ToggleLike(String),
    ViewArtist(String),
    RepickAudio(uphold_core::models::Track),
    DownloadOffline(uphold_core::models::Track),
    ReorderInPlaylist(String, usize, usize),
    AddToPlaylist {
        track: uphold_core::models::Track,
        playlist_id: String,
    },
    RemoveFromPlaylist {
        playlist_id: String,
        track_id: String,
    },
}

fn menu_icon_button(ui: &mut Ui, icon: Icon, label: &str, color_override: Option<Color32>) -> bool {
    let text_col = color_override.unwrap_or_else(|| ui.visuals().text_color());
    let row_w = ui.available_width().max(196.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 28.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, Color32::from_white_alpha(18));
    }
    let icon_rect = Rect::from_center_size(pos2(rect.min.x + 15.0, rect.center().y), vec2(13.5, 13.5));
    paint_icon(ui.painter(), icon_rect, icon, text_col);
    text_fit(
        ui.painter(),
        pos2(rect.min.x + 30.0, rect.center().y - 7.5),
        (row_w - 38.0).max(60.0),
        label,
        egui::FontId::proportional(13.0),
        text_col,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn render_track_menu_items(
    ui: &mut Ui,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    active_playlist_id: Option<&str>,
    out_action: &mut Option<TrackAction>,
) {
    ui.set_min_width(220.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    if menu_icon_button(ui, Icon::Play, "Play Now", None) {
        *out_action = Some(TrackAction::PlayNow(track.clone()));
        ui.close_menu();
    }
    if menu_icon_button(ui, Icon::Next, "Play Next", None) {
        *out_action = Some(TrackAction::PlayNext(track.clone()));
        ui.close_menu();
    }
    if menu_icon_button(ui, Icon::Queue, "Add to Queue", None) {
        *out_action = Some(TrackAction::AddToQueue(track.clone()));
        ui.close_menu();
    }
    ui.separator();
    let (like_icon, like_label) = if track.liked {
        (Icon::HeartFilled, "Remove from Liked")
    } else {
        (Icon::Heart, "Add to Liked")
    };
    if menu_icon_button(ui, like_icon, like_label, None) {
        *out_action = Some(TrackAction::ToggleLike(track.id.clone()));
        ui.close_menu();
    }
    if menu_icon_button(ui, Icon::Mic, "View Artist", None) {
        *out_action = Some(TrackAction::ViewArtist(track.artist.clone()));
        ui.close_menu();
    }
    if !track.is_local {
        if menu_icon_button(ui, Icon::Download, "Download for Offline", None) {
            *out_action = Some(TrackAction::DownloadOffline(track.clone()));
            ui.close_menu();
        }
        if menu_icon_button(ui, Icon::Wrench, "Wrong Audio? Re-pick Source", None) {
            *out_action = Some(TrackAction::RepickAudio(track.clone()));
            ui.close_menu();
        }
    }
    if let Some(pid) = active_playlist_id {
        ui.separator();
        if menu_icon_button(ui, Icon::Close, "Remove from Playlist", Some(Color32::from_rgb(245, 92, 92))) {
            *out_action = Some(TrackAction::RemoveFromPlaylist {
                playlist_id: pid.to_string(),
                track_id: track.id.clone(),
            });
            ui.close_menu();
        }
    }
    if !playlists.is_empty() {
        ui.separator();
        ui.label(egui::RichText::new("Playlists").size(11.0).color(Color32::from_gray(160)));
        for pl in playlists {
            if active_playlist_id == Some(pl.id.as_str()) {
                continue;
            }
            let in_pl = pl.tracks.iter().any(|t| t.id == track.id);
            if in_pl {
                if menu_icon_button(
                    ui,
                    Icon::Minus,
                    &format!("Remove from {}", pl.title),
                    Some(Color32::from_rgb(245, 118, 118)),
                ) {
                    *out_action = Some(TrackAction::RemoveFromPlaylist {
                        playlist_id: pl.id.clone(),
                        track_id: track.id.clone(),
                    });
                    ui.close_menu();
                }
            } else if menu_icon_button(ui, Icon::Plus, &pl.title, None) {
                *out_action = Some(TrackAction::AddToPlaylist {
                    track: track.clone(),
                    playlist_id: pl.id.clone(),
                });
                ui.close_menu();
            }
        }
    }
    ui.separator();
    if menu_icon_button(ui, Icon::Copy, "Copy Track Info", None) {
        ui.ctx().copy_text(format!("{} - {}", track.artist, track.title));
        ui.close_menu();
    }
}

pub fn track_context_menu(
    resp: &Response,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    out_action: &mut Option<TrackAction>,
) {
    track_context_menu_in_playlist(resp, track, playlists, None, out_action);
}

pub fn track_context_menu_in_playlist(
    resp: &Response,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    active_playlist_id: Option<&str>,
    out_action: &mut Option<TrackAction>,
) {
    resp.context_menu(|ui| {
        render_track_menu_items(ui, track, playlists, active_playlist_id, out_action);
    });
}

pub fn button_feedback(
    ui: &Ui,
    resp: &Response,
    center: Pos2,
    max_r: f32,
    ripple_col: Color32,
) -> f32 {
    if !animations_enabled() {
        return 1.0;
    }
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("btn_prs"), resp.is_pointer_button_down_on(), 0.08);
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("btn_hov"), resp.hovered(), 0.14);
    click_ripple(ui, resp.id.with("btn_rip"), center, max_r, ripple_col, resp.clicked());
    if (press_t > 0.005 && press_t < 0.995) || (hov_t > 0.005 && hov_t < 0.995) {
        ui.ctx().request_repaint();
    }
    1.0 + 0.04 * hov_t - 0.08 * press_t
}

pub fn pill_button(
    ui: &mut Ui,
    _id: egui::Id,
    label: &str,
    min_size: Vec2,
    rounding: f32,
    fill: Color32,
    text_color: Color32,
    ripple_col: Color32,
    bold_text: bool,
    enabled: bool,
) -> Response {
    let font = egui::FontId::new(13.0, if bold_text { semibold() } else { egui::FontFamily::Proportional });
    let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_string(), font.clone(), text_color).size().x);
    let sz = vec2((text_w + 26.0).max(min_size.x), min_size.y);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(sz, sense);
    let fb = if enabled {
        button_feedback(ui, &resp, rect.center(), sz.y.max(28.0), ripple_col)
    } else {
        1.0
    };
    let drect = Rect::from_center_size(rect.center(), rect.size() * fb);
    let bg = if !enabled {
        with_alpha(fill, 95)
    } else if resp.hovered() {
        mix(fill, Color32::WHITE, 0.14)
    } else {
        fill
    };
    let tc = if enabled { text_color } else { with_alpha(text_color, 130) };
    ui.painter().rect_filled(drect, rounding * fb, bg);
    ui.painter().text(
        drect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(13.0 * fb, if bold_text { semibold() } else { egui::FontFamily::Proportional }),
        tc,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn track_dots_button(
    ui: &mut Ui,
    center: Pos2,
    id: egui::Id,
    row_hovered: bool,
    always_visible: bool,
    dim_col: Color32,
    hover_col: Color32,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    out_action: &mut Option<TrackAction>,
) -> bool {
    track_dots_button_in_playlist(
        ui,
        center,
        id,
        row_hovered,
        always_visible,
        dim_col,
        hover_col,
        track,
        playlists,
        None,
        out_action,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn track_dots_button_in_playlist(
    ui: &mut Ui,
    center: Pos2,
    id: egui::Id,
    row_hovered: bool,
    always_visible: bool,
    dim_col: Color32,
    hover_col: Color32,
    track: &uphold_core::models::Track,
    playlists: &[uphold_core::models::Playlist],
    active_playlist_id: Option<&str>,
    out_action: &mut Option<TrackAction>,
) -> bool {
    let rect = Rect::from_center_size(center, vec2(30.0, 30.0));
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let fb_scale = button_feedback(ui, &resp, center, 18.0, hover_col);
    let popup_id = id.with("dots_popup");
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));

    if always_visible || row_hovered || resp.hovered() || is_open {
        if resp.hovered() || is_open {
            ui.painter().circle_filled(center, 14.0 * fb_scale, Color32::from_white_alpha(20));
        }
        let col = if resp.hovered() || is_open { hover_col } else { dim_col };
        for dx in [-4.5_f32, 0.0, 4.5] {
            ui.painter().circle_filled(pos2(center.x + dx * fb_scale, center.y), 1.6 * fb_scale, col);
        }
    }

    let clicked = resp.clicked();
    if clicked {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            render_track_menu_items(ui, track, playlists, active_playlist_id, out_action);
        },
    );

    clicked
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn paint_uphold_logo(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let cx = rect.center().x;
    let cy = rect.center().y;
    let stroke = Stroke::new((s * 0.085).clamp(1.5, 3.0), color);

    let head_c = pos2(cx - s * 0.14, cy + s * 0.24);
    let head_r = s * 0.17;
    painter.circle_stroke(head_c, head_r, stroke);

    let stem_x = head_c.x + head_r * 0.92;
    let stem_bot = head_c.y;
    let stem_top = cy - s * 0.36;
    painter.line_segment([pos2(stem_x, stem_bot), pos2(stem_x, stem_top)], stroke);

    let arrow_w = s * 0.18;
    let arrow_h = s * 0.16;
    painter.line_segment(
        [pos2(stem_x - arrow_w, stem_top + arrow_h), pos2(stem_x, stem_top)],
        stroke,
    );
    painter.line_segment(
        [pos2(stem_x + arrow_w, stem_top + arrow_h), pos2(stem_x, stem_top)],
        stroke,
    );

    let flag_pts = [
        pos2(stem_x, stem_top + s * 0.16),
        pos2(stem_x + s * 0.18, stem_top + s * 0.22),
        pos2(stem_x + s * 0.26, stem_top + s * 0.36),
        pos2(stem_x + s * 0.20, stem_top + s * 0.48),
    ];
    painter.add(Shape::line(flag_pts.to_vec(), stroke));
}

pub fn install_fonts(ctx: &egui::Context) {
    install_fonts_for_theme(ctx, false);
}

static EXTENDED_FONTS_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EXTENDED_FONTS_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EXTENDED_FONTS_DATA: std::sync::OnceLock<Vec<(String, Vec<u8>)>> = std::sync::OnceLock::new();

fn cached_core_fallback_fonts() -> &'static Vec<(String, Vec<u8>)> {
    static CACHE: std::sync::OnceLock<Vec<(String, Vec<u8>)>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        let mut loaded = Vec::new();
        let mut try_load = |key: &str, candidates: &[&str]| {
            for path in candidates {
                if let Ok(bytes) = std::fs::read(path) {
                    if !bytes.is_empty() {
                        loaded.push((key.to_owned(), bytes));
                        break;
                    }
                }
            }
        };

        #[cfg(target_os = "android")]
        {
            try_load("sys_roboto", &["/system/fonts/Roboto-Regular.ttf", "/system/fonts/RobotoStatic-Regular.ttf"]);
            try_load("sys_arabic", &["/system/fonts/NotoNaskhArabic-Regular.ttf", "/system/fonts/SECNaskhArabic-Regular.ttf", "/system/fonts/NotoNaskhArabicUI-Regular.ttf", "/system/fonts/NotoSansArabic-VF.ttf"]);
            try_load("sys_hebrew", &["/system/fonts/NotoSansHebrew-Regular.ttf"]);
            try_load("sys_thai", &["/system/fonts/NotoSansThai-Regular.ttf"]);
            try_load("sys_sym1", &["/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf"]);
        }

        #[cfg(target_os = "windows")]
        {
            try_load("sys_segoe", &["C:\\Windows\\Fonts\\segoeui.ttf"]);
            try_load("sys_arabic", &["C:\\Windows\\Fonts\\arial.ttf", "C:\\Windows\\Fonts\\tahoma.ttf"]);
        }

        #[cfg(target_os = "linux")]
        {
            try_load("sys_noto", &["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]);
            try_load("sys_arabic", &["/usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf", "/usr/share/fonts/noto/NotoNaskhArabic-Regular.ttf"]);
            try_load("sys_hebrew", &["/usr/share/fonts/truetype/noto/NotoSansHebrew-Regular.ttf", "/usr/share/fonts/noto/NotoSansHebrew-Regular.ttf"]);
            try_load("sys_thai", &["/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf", "/usr/share/fonts/noto/NotoSansThai-Regular.ttf"]);
        }

        #[cfg(target_os = "macos")]
        {
            try_load("sys_arabic", &["/System/Library/Fonts/GeezaPro.ttc"]);
            try_load("sys_hebrew", &["/System/Library/Fonts/ArialHB.ttc"]);
            try_load("sys_thai", &["/System/Library/Fonts/Thonburi.ttc"]);
        }

        loaded
    })
}

fn load_extended_fallback_fonts() -> Vec<(String, Vec<u8>)> {
    let mut loaded = Vec::new();
    let mut try_load = |key: &str, candidates: &[&str]| {
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                if !bytes.is_empty() {
                    loaded.push((key.to_owned(), bytes));
                    break;
                }
            }
        }
    };

    #[cfg(target_os = "android")]
    {
        try_load("sys_devanagari", &["/system/fonts/NotoSansDevanagari-VF.ttf", "/system/fonts/SECDevanagari-Regular.otf"]);
        try_load("sys_bengali", &["/system/fonts/NotoSansBengali-VF.ttf", "/system/fonts/SECBengali-Regular.otf"]);
        try_load("sys_tamil", &["/system/fonts/NotoSansTamil-VF.ttf", "/system/fonts/SECTamil-Regular.otf"]);
        try_load("sys_telugu", &["/system/fonts/NotoSansTelugu-VF.ttf"]);
        try_load("sys_gujarati", &["/system/fonts/NotoSansGujarati-Regular.ttf"]);
        try_load("sys_gurmukhi", &["/system/fonts/NotoSansGurmukhi-VF.ttf"]);
        try_load("sys_kannada", &["/system/fonts/NotoSansKannada-VF.ttf"]);
        try_load("sys_malayalam", &["/system/fonts/NotoSansMalayalam-VF.ttf"]);
        try_load("sys_oriya", &["/system/fonts/NotoSansOriya-Regular.ttf"]);
        try_load("sys_sinhala", &["/system/fonts/NotoSansSinhala-VF.ttf"]);
        try_load("sys_lao", &["/system/fonts/NotoSansLao-Regular.ttf"]);
        try_load("sys_khmer", &["/system/fonts/NotoSansKhmer-VF.ttf"]);
        try_load("sys_myanmar", &["/system/fonts/NotoSansMyanmar-Regular.otf"]);
        try_load("sys_georgian", &["/system/fonts/NotoSansGeorgian-VF.ttf"]);
        try_load("sys_armenian", &["/system/fonts/NotoSansArmenian-VF.ttf"]);
        try_load("sys_ethiopic", &["/system/fonts/NotoSansEthiopic-VF.ttf"]);
        try_load("sys_tibetan", &["/system/fonts/NotoSerifTibetan-VF.ttf"]);
        try_load(
            "sys_cjk",
            &[
                "/system/fonts/NotoSansCJK-Regular.ttc",
                "/system/fonts/SECCJK-Regular.ttc",
                "/system/fonts/NotoSerifCJK-Regular.ttc",
                "/product/fonts/NotoSansCJK-Regular.ttc",
                "/system/fonts/DroidSansFallback.ttf",
            ],
        );
        try_load("sys_sym2", &["/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf"]);
        if !loaded.iter().any(|(k, _)| k == "sys_cjk") {
            if let Ok(rd) = std::fs::read_dir("/system/fonts") {
                for ent in rd.flatten() {
                    let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                    if (name.contains("cjk") || name.contains("hangul") || name.contains("korean") || name.contains("fallback"))
                        && (name.ends_with(".ttc") || name.ends_with(".ttf") || name.ends_with(".otf"))
                    {
                        if let Ok(bytes) = std::fs::read(ent.path()) {
                            if !bytes.is_empty() {
                                loaded.push(("sys_cjk_scan".to_owned(), bytes));
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        try_load("sys_thai", &["C:\\Windows\\Fonts\\LeelawUI.ttf", "C:\\Windows\\Fonts\\leelawui.ttf"]);
        try_load("segoe_sym", &["C:\\Windows\\Fonts\\seguisym.ttf"]);
        try_load("sys_indic", &["C:\\Windows\\Fonts\\Nirmala.ttc", "C:\\Windows\\Fonts\\Nirmala.ttf"]);
        try_load("sys_korean", &["C:\\Windows\\Fonts\\malgun.ttf"]);
        try_load("sys_jp", &["C:\\Windows\\Fonts\\YuGothR.ttc", "C:\\Windows\\Fonts\\meiryo.ttc", "C:\\Windows\\Fonts\\msgothic.ttc"]);
        try_load("sys_cjk", &["C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\msjh.ttc"]);
        try_load("sys_ethiopic", &["C:\\Windows\\Fonts\\ebrima.ttf"]);
        try_load("sys_myanmar", &["C:\\Windows\\Fonts\\mmrtext.ttf"]);
        try_load("sys_tibetan", &["C:\\Windows\\Fonts\\himalaya.ttf"]);
        try_load("sys_arm_geo", &["C:\\Windows\\Fonts\\sylfaen.ttf"]);
        try_load("segoe_emoji", &["C:\\Windows\\Fonts\\seguiemj.ttf"]);
    }

    #[cfg(target_os = "linux")]
    {
        try_load("sys_devanagari", &["/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf", "/usr/share/fonts/noto/NotoSansDevanagari-Regular.ttf"]);
        try_load("sys_cjk", &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"]);
    }

    #[cfg(target_os = "macos")]
    {
        try_load("sys_indic", &["/System/Library/Fonts/Kohinoor.ttc"]);
        try_load("sys_korean", &["/System/Library/Fonts/AppleSDGothicNeo.ttc"]);
        try_load("sys_cjk", &["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]);
        try_load("sys_unicode", &["/System/Library/Fonts/Supplemental/Arial Unicode.ttf"]);
    }

    loaded
}

pub fn needs_extended_script_font(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        matches!(
            u,
            0x0900..=0x0DFF
                | 0x0E80..=0x139F
                | 0x1780..=0x17FF
                | 0x3000..=0x9FFF
                | 0xAC00..=0xD7AF
                | 0xF900..=0xFAFF
                | 0x1F300..=0x1FAFF
        )
    })
}

pub fn extended_fonts_ready() -> bool {
    EXTENDED_FONTS_READY.load(std::sync::atomic::Ordering::Acquire)
}

pub fn preload_all_fonts_async(ctx: &egui::Context, pixel: bool) {
    #[cfg(not(target_os = "android"))]
    {
        let _ = (ctx, pixel);
        return;
    }
    #[cfg(target_os = "android")]
    {
        if EXTENDED_FONTS_READY.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        if EXTENDED_FONTS_REQUESTED
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
        {
            let ctx_c = ctx.clone();
            std::thread::spawn(move || {
                let ext = load_extended_fallback_fonts();
                let _ = EXTENDED_FONTS_DATA.set(ext);
                EXTENDED_FONTS_READY.store(true, std::sync::atomic::Ordering::Release);
                install_fonts_for_theme(&ctx_c, pixel);
                ctx_c.request_repaint();
            });
        }
    }
}

fn load_script_font_bytes(script: &str) -> Option<(String, Vec<u8>)> {
    let try_paths = |key: &str, candidates: &[&str]| -> Option<(String, Vec<u8>)> {
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                if !bytes.is_empty() {
                    return Some((key.to_owned(), bytes));
                }
            }
        }
        None
    };
    #[cfg(target_os = "windows")]
    {
        return match script {
            "ja" => try_paths("sys_jp", &["C:\\Windows\\Fonts\\YuGothR.ttc", "C:\\Windows\\Fonts\\meiryo.ttc", "C:\\Windows\\Fonts\\msgothic.ttc"]),
            "ko" => try_paths("sys_korean", &["C:\\Windows\\Fonts\\malgun.ttf"]),
            "zh" => try_paths("sys_cjk", &["C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\msjh.ttc"]),
            "hi" => try_paths("sys_indic", &["C:\\Windows\\Fonts\\Nirmala.ttc", "C:\\Windows\\Fonts\\Nirmala.ttf"]),
            "th" => try_paths("sys_thai", &["C:\\Windows\\Fonts\\LeelawUI.ttf", "C:\\Windows\\Fonts\\leelawui.ttf"]),
            "sym" => try_paths("segoe_sym", &["C:\\Windows\\Fonts\\seguisym.ttf"]),
            _ => None,
        };
    }
    #[cfg(target_os = "macos")]
    {
        return match script {
            "ja" => try_paths("sys_jp", &["/System/Library/Fonts/Hiragino Sans GB.ttc", "/System/Library/Fonts/PingFang.ttc"]),
            "ko" => try_paths("sys_korean", &["/System/Library/Fonts/AppleSDGothicNeo.ttc"]),
            "zh" => try_paths("sys_cjk", &["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]),
            "hi" => try_paths("sys_indic", &["/System/Library/Fonts/Kohinoor.ttc"]),
            "sym" => try_paths("sys_unicode", &["/System/Library/Fonts/Supplemental/Arial Unicode.ttf"]),
            _ => None,
        };
    }
    #[cfg(target_os = "linux")]
    {
        return match script {
            "ja" | "ko" | "zh" => try_paths("sys_cjk", &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"]),
            "hi" => try_paths("sys_devanagari", &["/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf", "/usr/share/fonts/noto/NotoSansDevanagari-Regular.ttf"]),
            _ => None,
        };
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (script, &try_paths);
        None
    }
}

static LOADED_SCRIPT_MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>> =
    std::sync::OnceLock::new();

pub fn ensure_fonts_for_language(ctx: &egui::Context, lang: &str, pixel: bool) {
    let script = match lang {
        "ja" => Some("ja"),
        "ko" => Some("ko"),
        "zh" => Some("zh"),
        "hi" => Some("hi"),
        "th" => Some("th"),
        _ => None,
    };
    let Some(sk) = script else { return };
    if cfg!(target_os = "android") || EXTENDED_FONTS_READY.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let map = LOADED_SCRIPT_MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let already = map.lock().map(|g| g.contains_key(sk)).unwrap_or(false);
    if already {
        return;
    }
    if let Some((_, bytes)) = load_script_font_bytes(sk) {
        if let Ok(mut g) = map.lock() {
            g.insert(sk.to_owned(), bytes);
        }
        install_fonts_for_theme(ctx, pixel);
    }
}

pub fn ensure_extended_fonts_for_text(ctx: &egui::Context, text: &str, pixel: bool) {
    if EXTENDED_FONTS_READY.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    if !needs_extended_script_font(text) {
        return;
    }
    if cfg!(target_os = "android") {
        preload_all_fonts_async(ctx, pixel);
        return;
    }
    let mut needed: Vec<&'static str> = Vec::new();
    for ch in text.chars() {
        let u = ch as u32;
        if matches!(u, 0x3040..=0x30FF) && !needed.contains(&"ja") {
            needed.push("ja");
        } else if matches!(u, 0xAC00..=0xD7AF) && !needed.contains(&"ko") {
            needed.push("ko");
        } else if matches!(u, 0x4E00..=0x9FFF | 0xF900..=0xFAFF) && !needed.contains(&"zh") && !needed.contains(&"ja") {
            needed.push(if crate::i18n::active_language() == "ja" { "ja" } else { "zh" });
        } else if matches!(u, 0x0900..=0x0DFF) && !needed.contains(&"hi") {
            needed.push("hi");
        }
    }
    if needed.is_empty() {
        needed.push("sym");
    }
    let map = LOADED_SCRIPT_MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut added = false;
    for sk in needed {
        let has = map.lock().map(|g| g.contains_key(sk)).unwrap_or(false);
        if !has {
            if let Some((_, bytes)) = load_script_font_bytes(sk) {
                if let Ok(mut g) = map.lock() {
                    g.insert(sk.to_owned(), bytes);
                    added = true;
                }
            }
        }
    }
    if added {
        install_fonts_for_theme(ctx, pixel);
    }
}

pub fn install_fonts_for_theme(ctx: &egui::Context, pixel: bool) {
    if cfg!(target_os = "android")
        && !EXTENDED_FONTS_READY.load(std::sync::atomic::Ordering::Acquire)
        && EXTENDED_FONTS_DATA.get().is_none()
        && EXTENDED_FONTS_REQUESTED
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
    {
        let ext = load_extended_fallback_fonts();
        let _ = EXTENDED_FONTS_DATA.set(ext);
        EXTENDED_FONTS_READY.store(true, std::sync::atomic::Ordering::Release);
    }
    if !cfg!(target_os = "android") {
        if let Some(sk) = match crate::i18n::active_language() {
            "ja" => Some("ja"),
            "ko" => Some("ko"),
            "zh" => Some("zh"),
            "hi" => Some("hi"),
            "th" => Some("th"),
            _ => None,
        } {
            let map = LOADED_SCRIPT_MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            let has = map.lock().map(|g| g.contains_key(sk)).unwrap_or(false);
            if !has {
                if let Some((_, bytes)) = load_script_font_bytes(sk) {
                    if let Ok(mut g) = map.lock() {
                        g.insert(sk.to_owned(), bytes);
                    }
                }
            }
        }
    }
    let mut fonts = egui::FontDefinitions::empty();
    if pixel {
        fonts.font_data.insert(
            "pixel_reg".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-Regular.ttf")),
        );
        fonts.font_data.insert(
            "pixel_semi".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-SemiBold.ttf")),
        );
        fonts.font_data.insert(
            "pixel_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PixelifySans-Bold.ttf")),
        );
    } else {
        fonts.font_data.insert(
            "jakarta_reg".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf")),
        );
        fonts.font_data.insert(
            "jakarta_semi".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf")),
        );
        fonts.font_data.insert(
            "jakarta_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf")),
        );
    }

    let mut fallbacks = Vec::new();
    for (key, bytes) in cached_core_fallback_fonts() {
        fonts.font_data.insert(key.clone(), egui::FontData::from_owned(bytes.clone()));
        fallbacks.push(key.clone());
    }
    if let Some(ext) = EXTENDED_FONTS_DATA.get() {
        for (key, bytes) in ext {
            fonts.font_data.insert(key.clone(), egui::FontData::from_owned(bytes.clone()));
            fallbacks.push(key.clone());
        }
    }
    if let Some(map) = LOADED_SCRIPT_MAP.get() {
        if let Ok(g) = map.lock() {
            for (key, bytes) in g.iter() {
                fonts.font_data.insert(key.clone(), egui::FontData::from_owned(bytes.clone()));
                fallbacks.push(key.clone());
            }
        }
    }

    let build = |primary: &str| -> Vec<String> {
        let mut v = vec![primary.to_owned()];
        v.extend(fallbacks.iter().cloned());
        v
    };

    if pixel {
        fonts.families.insert(FontFamily::Proportional, build("pixel_reg"));
        fonts.families.insert(FontFamily::Monospace, vec!["pixel_reg".to_owned()]);
        fonts.families.insert(semibold(), build("pixel_semi"));
        fonts.families.insert(bold(), build("pixel_bold"));
    } else {
        fonts.families.insert(FontFamily::Proportional, build("jakarta_reg"));
        fonts.families.insert(FontFamily::Monospace, vec!["jakarta_reg".to_owned()]);
        fonts.families.insert(semibold(), build("jakarta_semi"));
        fonts.families.insert(bold(), build("jakarta_bold"));
    }
    ctx.set_fonts(fonts);
}

pub fn radial_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    if radius >= 90.0 && ambient_glow_disabled() {
        return;
    }
    let mut mesh = Mesh::default();
    let segments = 20;
    let rings = 6;
    mesh.colored_vertex(center, color);
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    for ring in 1..=rings {
        let t = ring as f32 / rings as f32;
        let falloff = if ring == rings {
            0.0
        } else {
            ((1.0 - t * t).powf(2.1) * (-1.4 * t * t).exp()).clamp(0.0, 1.0)
        };
        let c = Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * falloff).round() as u8);
        for s in 0..segments {
            let ang = s as f32 / segments as f32 * TAU;
            mesh.colored_vertex(center + vec2(ang.cos(), ang.sin()) * radius * t, c);
        }
    }
    for s in 0..segments {
        let n = (s + 1) % segments;
        mesh.add_triangle(0, 1 + s as u32, 1 + n as u32);
    }
    for ring in 1..rings {
        let inner = 1 + (ring - 1) * segments;
        let outer = 1 + ring * segments;
        for s in 0..segments {
            let n = (s + 1) % segments;
            let (a0, a1) = ((inner + s) as u32, (inner + n) as u32);
            let (b0, b1) = ((outer + s) as u32, (outer + n) as u32);
            mesh.add_triangle(a0, b0, b1);
            mesh.add_triangle(a0, b1, a1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

pub fn horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn rounded_gradient(painter: &Painter, rect: Rect, radius: f32, left: Color32, right: Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.max.x - r, rect.min.y + r), -PI / 2.0),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), PI / 2.0),
        (pos2(rect.min.x + r, rect.min.y + r), PI),
    ];
    let color_at = |x: f32| mix(left, right, ((x - rect.min.x) / rect.width()).clamp(0.0, 1.0));
    let mut mesh = Mesh::default();
    let c = rect.center();
    mesh.colored_vertex(c, color_at(c.x));
    let steps = 10;
    for (center, start) in corners {
        for i in 0..=steps {
            let a = start + (PI / 2.0) * i as f32 / steps as f32;
            let pt = center + vec2(a.cos(), a.sin()) * r;
            mesh.colored_vertex(pt, color_at(pt.x));
        }
    }
    let n = (mesh.vertices.len() - 1) as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn marquee_text(ui: &Ui, pos: Pos2, max_w: f32, text: &str, font: egui::FontId, color: Color32) -> f32 {
    let filtered = uphold_core::content_filter::maybe_censor(text);
    let shaped = uphold_core::text_shape::shape_for_display(filtered.as_ref());
    let galley = ui.painter().layout_no_wrap(shaped.into_owned(), font, color);
    let text_w = galley.size().x;
    let h = galley.size().y;
    let clip = Rect::from_min_size(pos2(pos.x, pos.y - 2.0), vec2(max_w.max(1.0), h + 4.0));
    let overflow = (text_w - max_w).max(0.0);
    let offset_x = if overflow > 2.0 {
        let speed = 28.0_f32;
        let travel_t = (overflow / speed).clamp(1.2, 10.0);
        let pause_start = 1.8_f32;
        let pause_end = 1.4_f32;
        let cycle = pause_start + travel_t + pause_end + travel_t;
        let t = (ui.input(|i| i.time) as f32).rem_euclid(cycle);
        let frac = if t < pause_start {
            0.0
        } else if t < pause_start + travel_t {
            let p = (t - pause_start) / travel_t;
            p * p * (3.0 - 2.0 * p)
        } else if t < pause_start + travel_t + pause_end {
            1.0
        } else {
            let p = 1.0 - (t - pause_start - travel_t - pause_end) / travel_t;
            p * p * (3.0 - 2.0 * p)
        };
        let scrolling = (t >= pause_start && t < pause_start + travel_t)
            || (t >= pause_start + travel_t + pause_end);
        if scrolling {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            let rem = if t < pause_start {
                pause_start - t
            } else {
                (pause_start + travel_t + pause_end) - t
            };
            ui.ctx().request_repaint_after(std::time::Duration::from_millis((rem * 1000.0).clamp(50.0, 400.0) as u64));
        }
        -(overflow * frac)
    } else {
        0.0
    };
    ui.painter()
        .with_clip_rect(clip)
        .galley(pos2(pos.x + offset_x, pos.y), galley, color);
    h
}

pub fn text_fit(painter: &Painter, pos: Pos2, max_w: f32, text: &str, font: egui::FontId, color: Color32) -> f32 {
    let filtered = uphold_core::content_filter::maybe_censor(text);
    let shaped = uphold_core::text_shape::shape_for_display(filtered.as_ref());
    let mut galley = painter.layout_no_wrap(shaped.into_owned(), font.clone(), color);
    if galley.size().x > max_w {
        let chars: Vec<char> = filtered.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        let mut best_galley = None;
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let raw_trunc = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
            let s = uphold_core::text_shape::shape_for_display(&raw_trunc).into_owned();
            let g = painter.layout_no_wrap(s, font.clone(), color);
            if g.size().x <= max_w {
                best_galley = Some(g);
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        galley = best_galley.unwrap_or_else(|| painter.layout_no_wrap("…".to_string(), font, color));
    }
    let h = galley.size().y;
    painter.galley(pos, galley, color);
    h
}

pub fn artwork_tex_id(ui: &Ui, rect: Rect, tex_id: egui::TextureId, t_sz: Vec2, rounding: f32) {
    let uv = if t_sz.x > 0.0 && t_sz.y > 0.0 && rect.width() > 0.0 && rect.height() > 0.0 {
        let tex_aspect = t_sz.x / t_sz.y;
        let dst_aspect = rect.width() / rect.height();
        if (tex_aspect - dst_aspect).abs() > 0.01 {
            if tex_aspect > dst_aspect {
                let w = dst_aspect / tex_aspect;
                let x0 = (1.0 - w) * 0.5;
                Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
            } else {
                let h = tex_aspect / dst_aspect;
                let y0 = (1.0 - h) * 0.5;
                Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
            }
        } else {
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
        }
    } else {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
    };
    egui::Image::new(egui::load::SizedTexture::new(tex_id, t_sz))
        .uv(uv)
        .rounding(rounding)
        .paint_at(ui, rect);
}

pub fn artwork(ui: &Ui, rect: Rect, tex: Option<&TextureHandle>, rounding: f32, placeholder: Color32) {
    match tex {
        Some(t) => {
            artwork_tex_id(ui, rect, t.id(), t.size_vec2(), rounding);
        }
        None => {
            ui.painter().rect_filled(rect, rounding, placeholder);
            let icon_sz = (rect.width().min(rect.height()) * 0.34).clamp(12.0, 42.0);
            paint_icon(
                ui.painter(),
                Rect::from_center_size(rect.center(), vec2(icon_sz, icon_sz)),
                Icon::Note,
                Color32::from_white_alpha(48),
            );
        }
    }
}

pub fn artwork_collage(
    ui: &Ui,
    rect: Rect,
    textures: &[&TextureHandle],
    rounding: f32,
    placeholder: Color32,
) {
    if textures.is_empty() {
        artwork(ui, rect, None, rounding, placeholder);
        return;
    }
    if textures.len() < 4 {
        artwork(ui, rect, Some(textures[0]), rounding, placeholder);
        return;
    }
    let half_w = (rect.width() - 1.5).max(2.0) * 0.5;
    let half_h = (rect.height() - 1.5).max(2.0) * 0.5;
    let cells = [
        (
            Rect::from_min_size(rect.min, vec2(half_w, half_h)),
            egui::Rounding { nw: rounding, ne: 0.0, sw: 0.0, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x + half_w + 1.5, rect.min.y), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: rounding, sw: 0.0, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x, rect.min.y + half_h + 1.5), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: 0.0, sw: rounding, se: 0.0 },
        ),
        (
            Rect::from_min_size(pos2(rect.min.x + half_w + 1.5, rect.min.y + half_h + 1.5), vec2(half_w, half_h)),
            egui::Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: rounding },
        ),
    ];
    ui.painter().rect_filled(rect, rounding, placeholder);
    for (idx, (cell_r, cell_round)) in cells.iter().enumerate() {
        egui::Image::new(egui::load::SizedTexture::from_handle(textures[idx]))
            .rounding(*cell_round)
            .paint_at(ui, *cell_r);
    }
}

pub fn click_ripple(ui: &Ui, id: egui::Id, center: Pos2, base_r: f32, color: Color32, clicked: bool) {
    if !animations_enabled() {
        return;
    }
    let now = ui.input(|i| i.time);
    let key = id.with("ripple_t");
    if clicked {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
    }
    if let Some(t0) = ui.ctx().data_mut(|d| d.get_temp::<f64>(key)) {
        let elapsed = (now - t0) as f32;
        let dur = 0.34;
        if elapsed >= 0.0 && elapsed < dur {
            let p = elapsed / dur;
            let ease = 1.0 - (1.0 - p).powi(3);
            let r = base_r + ease * 14.0;
            let alpha = ((1.0 - p) * 140.0) as u8;
            ui.painter().circle_stroke(center, r, Stroke::new(1.5_f32, with_alpha(color, alpha)));
            ui.ctx().request_repaint();
        }
    }
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, hover: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("ib_hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("ib_prs"), resp.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.08 * hov_t - 0.16 * press_t;
    let col = mix(color, hover, hov_t);
    if hov_t > 0.01 {
        ui.painter().circle_filled(rect.center(), size * 0.5 * scale, Color32::from_white_alpha((16.0 * hov_t) as u8));
    }
    click_ripple(ui, resp.id, rect.center(), size * 0.42, hover, resp.clicked());
    let (anim_t, step) = trigger_icon_anim(ui.ctx(), resp.id.with("ic_anim"), resp.clicked(), icon);
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.56 * scale));
    paint_icon_anim(ui.painter(), inner, icon, col, anim_t, step);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn play_button(ui: &mut Ui, size: f32, playing: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("pb_hov"), resp.hovered(), 0.14);
    let press_t = ui.ctx().animate_bool_with_time(resp.id.with("pb_prs"), resp.is_pointer_button_down_on(), 0.08);
    let pause_t = ease_out_cubic(ui.ctx().animate_bool_with_time(resp.id.with("pb_morph"), playing, 0.22));
    let scale = 1.0 + 0.07 * hov_t - 0.14 * press_t;
    ui.painter().circle_filled(rect.center(), size * 0.5 * scale, Color32::WHITE);
    click_ripple(ui, resp.id, rect.center(), size * 0.5, Color32::WHITE, resp.clicked());
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.46 * scale));
    paint_play_pause_morph(ui.painter(), inner, pause_t, Color32::from_rgb(12, 12, 14));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

static WAVY_PROGRESS_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

pub fn set_wavy_progress_enabled(v: bool) {
    WAVY_PROGRESS_ENABLED.store(v, std::sync::atomic::Ordering::Relaxed);
}

pub fn wavy_progress_enabled() -> bool {
    WAVY_PROGRESS_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn wavy_seek_bar(ui: &mut Ui, width: f32, frac: f32, fill: Color32, track: Color32, is_playing: bool) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("wsb_hov"), active, 0.14);
    let drag_id = resp.id.with("wsb_drag_f");
    let mut display_f = frac.clamp(0.0, 1.0);
    let mut out = None;
    if resp.dragged() {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_slider_drag"), true));
        if let Some(p) = resp.interact_pointer_pos() {
            let df = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            let prev = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, df));
            display_f = df;
            if prev.map(|pv| (pv - df).abs() > 0.002).unwrap_or(true) {
                out = Some(df);
            }
        }
    } else if resp.drag_stopped() {
        let df = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(df) = df {
            out = Some(df);
            display_f = df;
        } else if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            display_f = cf;
        }
    } else if resp.clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            display_f = cf;
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
    }

    let fill_w = width * display_f;
    let cy = rect.center().y;

    // only draw track on unfilled side so it doesn't show behind the wave
    let bg_h = 3.0 + hov_t * 1.2;
    let rem_w = (width - fill_w).max(0.0);
    if rem_w > 1.0 {
        let rem_bar = Rect::from_min_size(pos2(rect.min.x + fill_w, cy - bg_h * 0.5), vec2(rem_w, bg_h));
        ui.painter().rect_filled(rem_bar, bg_h * 0.5, track);
    }

    if fill_w > 1.0 {
        if !wavy_progress_enabled() {
            let filled_h = 3.5 + hov_t * 1.5;
            let filled = Rect::from_min_size(pos2(rect.min.x, cy - filled_h * 0.5), vec2(fill_w, filled_h));
            ui.painter().rect_filled(filled, filled_h * 0.5, fill);
        } else {
            let time = ui.input(|i| i.time) as f32;
            let amp = if is_playing { 2.2 + hov_t * 0.7 } else { 0.5 };
            let phase = if is_playing { time * 1.6 } else { 0.0 };
            let steps = ((fill_w / 3.0).ceil() as usize).clamp(2, 220);
            let mut pts = Vec::with_capacity(steps + 2);
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let x = rect.min.x + fill_w * t;
                let env = (t * PI).sin().powf(0.35);
                let y = cy + (x * 0.09 - phase).sin() * amp * env;
                pts.push(pos2(x, y));
            }
            pts.push(pos2(rect.min.x + fill_w + 1.5, cy));
            let stroke_w = 2.6 + hov_t * 1.0;
            ui.painter().add(Shape::line(pts, Stroke::new(stroke_w, fill)));
        }
    }

    if crate::liquid_glass::is_liquid_theme_active() && (active || hov_t > 0.05) {
        let sc = 0.85 + 0.35 * hov_t + if resp.dragged() { 0.16 } else { 0.0 };
        crate::liquid_glass::paint_glass_slider_thumb(
            ui.painter(),
            pos2(rect.min.x + fill_w, cy),
            20.0 * sc,
            13.0 * sc,
            resp.hovered(),
            resp.dragged(),
        );
    } else {
        let knob_r = 3.5 + hov_t * 3.0;
        ui.painter().circle_filled(pos2(rect.min.x + fill_w, cy), knob_r, Color32::WHITE);
    }

    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    out
}

pub fn seek_bar(ui: &mut Ui, width: f32, frac: f32, fill: Color32, track: Color32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let drag_id = resp.id.with("sb_drag_f");
    let mut f = frac.clamp(0.0, 1.0);
    let mut out = None;
    if resp.dragged() {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_slider_drag"), true));
        if let Some(p) = resp.interact_pointer_pos() {
            let df = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            let prev = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, df));
            f = df;
            if prev.map(|pv| (pv - df).abs() > 0.002).unwrap_or(true) {
                out = Some(df);
            }
        }
    } else if resp.drag_stopped() {
        let df = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(df) = df {
            out = Some(df);
            f = df;
        } else if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            f = cf;
        }
    } else if resp.clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            f = cf;
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
    }

    let h = if active { 6.0 } else { 4.5 };
    let bar = Rect::from_center_size(rect.center(), vec2(width, h));
    ui.painter().rect_filled(bar, h * 0.5, track);
    let filled = Rect::from_min_size(bar.min, vec2(width * f, h));
    ui.painter().rect_filled(filled, h * 0.5, fill);
    if active {
        if crate::liquid_glass::is_liquid_theme_active() {
            let sc = if resp.dragged() { 1.18 } else { 1.0 };
            crate::liquid_glass::paint_glass_slider_thumb(
                ui.painter(),
                pos2(bar.min.x + width * f, bar.center().y),
                20.0 * sc,
                13.0 * sc,
                resp.hovered(),
                resp.dragged(),
            );
        } else {
            ui.painter().circle_filled(pos2(bar.min.x + width * f, bar.center().y), 7.5, Color32::WHITE);
        }
    }
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    out
}

pub fn volume_bar(ui: &mut Ui, width: f32, frac: f32, accent: Color32, track: Color32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let drag_id = resp.id.with("vol_drag_f");
    let mut f = frac.clamp(0.0, 1.0);
    let mut out = None;
    if resp.dragged() {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_slider_drag"), true));
        if let Some(p) = resp.interact_pointer_pos() {
            let df = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            let prev = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, df));
            f = df;
            if prev.map(|pv| (pv - df).abs() > 0.002).unwrap_or(true) {
                out = Some(df);
            }
        }
    } else if resp.drag_stopped() {
        let df = ui.ctx().data_mut(|d| d.get_temp::<f32>(drag_id));
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(df) = df {
            out = Some(df);
            f = df;
        }
    } else if resp.clicked() {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
        if let Some(p) = resp.interact_pointer_pos() {
            let cf = ((p.x - rect.min.x) / width).clamp(0.0, 1.0);
            out = Some(cf);
            f = cf;
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<f32>(drag_id));
    }

    let hov_t = ui.ctx().animate_bool_with_time(resp.id.with("vol_hov_t"), active, 0.14);
    let h = 5.0 + 2.5 * hov_t;
    let bar = Rect::from_center_size(rect.center(), vec2(width, h));
    let p = ui.painter();
    p.rect_filled(bar, h * 0.5, track);
    let fill_w = (width * f).max(0.0);
    if fill_w > 0.5 {
        let filled = Rect::from_min_size(bar.min, vec2(fill_w, h));
        let fill_col = mix(with_alpha(accent, 215), accent, hov_t);
        if hov_t > 0.1 {
            p.rect_filled(filled.expand(1.5), h * 0.5 + 1.5, with_alpha(accent, (36.0 * hov_t) as u8));
        }
        p.rect_filled(filled, h * 0.5, fill_col);
    }

    let knob_x = bar.min.x + fill_w;
    let knob_r = 4.5 + 2.2 * hov_t;
    if hov_t > 0.02 || f > 0.0 {
        if hov_t > 0.1 && crate::liquid_glass::is_liquid_theme_active() {
            let sc = if resp.dragged() { 1.16 } else { 1.0 };
            crate::liquid_glass::paint_glass_slider_thumb(
                p,
                pos2(knob_x, bar.center().y),
                17.0 * sc,
                12.0 * sc,
                resp.hovered(),
                resp.dragged(),
            );
        } else {
            p.circle_filled(pos2(knob_x, bar.center().y), knob_r, Color32::WHITE);
            p.circle_stroke(pos2(knob_x, bar.center().y), knob_r, Stroke::new(1.0_f32, with_alpha(accent, 140)));
        }
    }

    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let pct_txt = format!("{}%", (f * 100.0).round() as u32);
        let badge_c = pos2(knob_x.clamp(bar.min.x + 16.0, bar.max.x - 16.0), bar.min.y - 14.0);
        let badge_r = Rect::from_center_size(badge_c, vec2(34.0, 18.0));
        p.rect_filled(badge_r, 9.0, Color32::from_rgba_unmultiplied(12, 16, 26, 225));
        p.rect_stroke(badge_r, 9.0, Stroke::new(1.0_f32, with_alpha(accent, 120)));
        p.text(badge_r.center(), egui::Align2::CENTER_CENTER, pct_txt, egui::FontId::new(10.0, semibold()), Color32::WHITE);
    }
    out
}

pub fn animated_equalizer(painter: &Painter, rect: Rect, color: Color32, is_playing: bool, time: f64) {
    let bars = 4;
    let gap = 2.0_f32;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
    for i in 0..bars {
        let x = rect.min.x + i as f32 * (bar_w + gap);
        let h_frac = if is_playing {
            let speed = 4.5 + i as f64 * 1.8;
            let phase = i as f64 * 1.35;
            ((time * speed + phase).sin().abs() as f32 * 0.75 + 0.25).clamp(0.2, 1.0)
        } else {
            0.25
        };
        let h = rect.height() * h_frac;
        let bar_rect = Rect::from_min_max(pos2(x, rect.max.y - h), pos2(x + bar_w, rect.max.y));
        painter.rect_filled(bar_rect, bar_w * 0.5, color);
    }
}

fn p(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.min.x + r.width() * x, r.min.y + r.height() * y)
}

fn poly(painter: &Painter, r: Rect, pts: &[(f32, f32)], stroke: Stroke) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(r, x, y)).collect();
    painter.add(Shape::line(v, stroke));
}

fn fill(painter: &Painter, r: Rect, pts: &[(f32, f32)], c: Color32) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(r, x, y)).collect();
    painter.add(Shape::convex_polygon(v, c, Stroke::NONE));
}

fn arc(painter: &Painter, center: Pos2, radius: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = 24;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

fn cubic_pt(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    pos2(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

fn heart_points(r: Rect) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(48);
    let top_c = p(r, 0.50, 0.28);
    let r_top = p(r, 0.88, 0.14);
    let r_mid = p(r, 0.94, 0.44);
    let bot = p(r, 0.50, 0.88);
    let l_mid = p(r, 0.06, 0.44);
    let l_top = p(r, 0.12, 0.14);

    let segs = 12;
    let curves = [
        (top_c, p(r, 0.58, 0.12), r_top, p(r, 0.94, 0.26)),
        (p(r, 0.94, 0.26), r_mid, p(r, 0.82, 0.68), bot),
        (bot, p(r, 0.18, 0.68), l_mid, p(r, 0.06, 0.26)),
        (p(r, 0.06, 0.26), l_top, p(r, 0.42, 0.12), top_c),
    ];
    for (p0, p1, p2, p3) in curves {
        for i in 0..segs {
            let t = i as f32 / segs as f32;
            pts.push(cubic_pt(p0, p1, p2, p3, t));
        }
    }
    pts
}

fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn icon_anim_duration(icon: Icon) -> f32 {
    match icon {
        Icon::Download | Icon::Copy => 0.72,
        Icon::Disc => 0.54,
        Icon::Explore | Icon::Clock | Icon::Gear => 0.44,
        Icon::Shuffle | Icon::Next | Icon::Prev | Icon::Repeat => 0.40,
        _ => 0.38,
    }
}

pub fn trigger_icon_anim(ctx: &egui::Context, id: egui::Id, clicked: bool, icon: Icon) -> (f32, u32) {
    let now = ctx.input(|i| i.time);
    let step_id = id.with("step");
    let mut step = ctx.data(|d| d.get_temp::<u32>(step_id)).unwrap_or(0);
    let mut start = ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(-100.0);
    if clicked {
        start = now;
        step = step.wrapping_add(1);
        ctx.data_mut(|d| {
            d.insert_temp(id, start);
            d.insert_temp(step_id, step);
        });
    }
    let dur = icon_anim_duration(icon) as f64;
    let elapsed = now - start;
    if elapsed >= 0.0 && elapsed < dur {
        ctx.request_repaint();
        ((elapsed / dur) as f32, step)
    } else {
        (0.0, step)
    }
}

#[inline]
fn pt24(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.min.x + r.width() * (x / 24.0), r.min.y + r.height() * (y / 24.0))
}

#[inline]
fn rot24(x: f32, y: f32, cx: f32, cy: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    let dx = x - cx;
    let dy = y - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

fn poly24(painter: &Painter, r: Rect, pts: &[(f32, f32)], s: Stroke) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt24(r, x, y)).collect();
    painter.add(Shape::line(v, s));
}

fn seg24(painter: &Painter, r: Rect, x1: f32, y1: f32, x2: f32, y2: f32, s: Stroke) {
    let a = pt24(r, x1, y1);
    let b = pt24(r, x2, y2);
    painter.line_segment([a, b], s);
    painter.circle_filled(a, s.width * 0.45, s.color);
    painter.circle_filled(b, s.width * 0.45, s.color);
}

fn fill24(painter: &Painter, r: Rect, pts: &[(f32, f32)], c: Color32) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt24(r, x, y)).collect();
    painter.add(Shape::convex_polygon(v, c, Stroke::NONE));
}

fn arc24(painter: &Painter, r: Rect, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, s: Stroke) {
    arc(painter, pt24(r, cx, cy), r.width() * (rad / 24.0), a0, a1, s);
}

fn draw_shuffle_arrow_up(painter: &Painter, r: Rect, dy: f32, s: Stroke) {
    let pts = [
        (3.0, 17.0 + dy),
        (7.5, 17.0 + dy),
        (12.0, 12.0 + dy),
        (16.5, 7.0 + dy),
        (20.5, 7.0 + dy),
    ];
    poly24(painter, r, &pts, s);
    poly24(painter, r, &[(18.0, 4.5 + dy), (21.0, 7.0 + dy), (18.0, 9.5 + dy)], s);
}

fn draw_shuffle_arrow_down(painter: &Painter, r: Rect, dy: f32, s: Stroke) {
    let pts = [
        (3.0, 7.0 + dy),
        (7.5, 7.0 + dy),
        (12.0, 12.0 + dy),
        (16.5, 17.0 + dy),
        (20.5, 17.0 + dy),
    ];
    poly24(painter, r, &pts, s);
    poly24(painter, r, &[(18.0, 14.5 + dy), (21.0, 17.0 + dy), (18.0, 19.5 + dy)], s);
}

pub fn paint_play_pause_morph(painter: &Painter, r: Rect, pause_t: f32, c: Color32) {
    let t = pause_t.clamp(0.0, 1.0);
    let play_l = [(7.0, 5.0), (13.0, 8.5), (13.0, 15.5), (7.0, 19.0)];
    let play_r = [(13.0, 8.5), (19.0, 12.0), (19.0, 12.0), (13.0, 15.5)];
    let pause_l = [(6.0, 5.0), (10.0, 5.0), (10.0, 19.0), (6.0, 19.0)];
    let pause_r = [(14.0, 5.0), (18.0, 5.0), (18.0, 19.0), (14.0, 19.0)];

    let cur_l: Vec<Pos2> = (0..4)
        .map(|i| pt24(r, lerp_f(play_l[i].0, pause_l[i].0, t), lerp_f(play_l[i].1, pause_l[i].1, t)))
        .collect();
    let cur_r: Vec<Pos2> = (0..4)
        .map(|i| pt24(r, lerp_f(play_r[i].0, pause_r[i].0, t), lerp_f(play_r[i].1, pause_r[i].1, t)))
        .collect();
    let edge = Stroke::new((r.width() * 0.05).max(0.75), c);
    painter.add(Shape::convex_polygon(cur_l, c, edge));
    painter.add(Shape::convex_polygon(cur_r, c, edge));
}

fn draw_rotated_path(painter: &Painter, r: Rect, pts: &[(f32, f32)], cx: f32, cy: f32, ang: f32, s: Stroke) {
    let v: Vec<Pos2> = pts
        .iter()
        .map(|&(x, y)| {
            let (rx, ry) = rot24(x, y, cx, cy, ang);
            pt24(r, rx, ry)
        })
        .collect();
    painter.add(Shape::line(v, s));
}

fn draw_check24(painter: &Painter, r: Rect, pts: [(f32, f32); 3], prog: f32, s: Stroke) {
    let p = prog.clamp(0.0, 1.0);
    if p <= 0.001 {
        return;
    }
    if p < 0.45 {
        let k = p / 0.45;
        let x = lerp_f(pts[0].0, pts[1].0, k);
        let y = lerp_f(pts[0].1, pts[1].1, k);
        poly24(painter, r, &[pts[0], (x, y)], s);
    } else {
        let k = (p - 0.45) / 0.55;
        let x = lerp_f(pts[1].0, pts[2].0, k);
        let y = lerp_f(pts[1].1, pts[2].1, k);
        poly24(painter, r, &[pts[0], pts[1], (x, y)], s);
    }
}

pub fn paint_icon(painter: &Painter, r: Rect, icon: Icon, c: Color32) {
    paint_icon_anim(painter, r, icon, c, 0.0, 0);
}

pub fn paint_icon_anim(painter: &Painter, r: Rect, icon: Icon, c: Color32, anim_t: f32, step: u32) {
    let w = (r.width() * 1.75 / 24.0).max(1.3);
    let s = Stroke::new(w, c);
    let e = ease_out_cubic(anim_t);
    let animating = anim_t > 0.001;

    match icon {
        Icon::Play => paint_play_pause_morph(painter, r, 0.0, c),
        Icon::Pause => paint_play_pause_morph(painter, r, 1.0, c),
        Icon::Next => {
            if animating {
                let clip = painter.with_clip_rect(Rect::from_min_max(pt24(r, 3.0, 3.0), pt24(r, 17.0, 21.0)));
                let dx_out = 10.0 * e;
                let dx_in = -10.0 * (1.0 - e);
                let c_out = with_alpha(c, ((1.0 - e) * c.a() as f32) as u8);
                let c_in = with_alpha(c, (e * c.a() as f32) as u8);
                fill24(&clip, r, &[(6.0 + dx_out, 6.5), (14.0 + dx_out, 12.0), (6.0 + dx_out, 17.5)], c_out);
                fill24(&clip, r, &[(6.0 + dx_in, 6.5), (14.0 + dx_in, 12.0), (6.0 + dx_in, 17.5)], c_in);
                let bump = (anim_t * PI).sin() * 1.4;
                seg24(painter, r, 18.5 + bump, 6.0, 18.5 + bump, 18.0, s);
            } else {
                fill24(painter, r, &[(6.0, 6.5), (14.0, 12.0), (6.0, 17.5)], c);
                seg24(painter, r, 18.5, 6.0, 18.5, 18.0, s);
            }
        }
        Icon::Prev => {
            if animating {
                let clip = painter.with_clip_rect(Rect::from_min_max(pt24(r, 7.0, 3.0), pt24(r, 21.0, 21.0)));
                let dx_out = -10.0 * e;
                let dx_in = 10.0 * (1.0 - e);
                let c_out = with_alpha(c, ((1.0 - e) * c.a() as f32) as u8);
                let c_in = with_alpha(c, (e * c.a() as f32) as u8);
                fill24(&clip, r, &[(18.0 + dx_out, 6.5), (10.0 + dx_out, 12.0), (18.0 + dx_out, 17.5)], c_out);
                fill24(&clip, r, &[(18.0 + dx_in, 6.5), (10.0 + dx_in, 12.0), (18.0 + dx_in, 17.5)], c_in);
                let bump = -(anim_t * PI).sin() * 1.4;
                seg24(painter, r, 5.5 + bump, 6.0, 5.5 + bump, 18.0, s);
            } else {
                seg24(painter, r, 5.5, 6.0, 5.5, 18.0, s);
                fill24(painter, r, &[(18.0, 6.5), (10.0, 12.0), (18.0, 17.5)], c);
            }
        }
        Icon::Shuffle => {
            if animating {
                let clip = painter.with_clip_rect(Rect::from_min_max(pt24(r, 1.0, 2.0), pt24(r, 23.0, 22.0)));
                let dy_up_out = -18.0 * e;
                let dy_up_in = 18.0 * (1.0 - e);
                let dy_dn_out = 18.0 * e;
                let dy_dn_in = -18.0 * (1.0 - e);
                let s_out = Stroke::new(w, with_alpha(c, ((1.0 - e) * c.a() as f32) as u8));
                let s_in = Stroke::new(w, with_alpha(c, (e * c.a() as f32) as u8));
                draw_shuffle_arrow_up(&clip, r, dy_up_out, s_out);
                draw_shuffle_arrow_up(&clip, r, dy_up_in, s_in);
                draw_shuffle_arrow_down(&clip, r, dy_dn_out, s_out);
                draw_shuffle_arrow_down(&clip, r, dy_dn_in, s_in);
            } else {
                draw_shuffle_arrow_up(painter, r, 0.0, s);
                draw_shuffle_arrow_down(painter, r, 0.0, s);
            }
        }
        Icon::Repeat => {
            let base = if step > 0 { ((step - 1) as f32) * PI } else { 0.0 };
            let ang = if animating { base + PI * e } else { (step as f32) * PI };
            let top_arc = [(4.0, 11.0), (4.0, 7.5), (6.0, 5.0), (19.0, 5.0)];
            let top_head = [(16.5, 2.5), (19.5, 5.0), (16.5, 7.5)];
            let bot_arc = [(20.0, 13.0), (20.0, 16.5), (18.0, 19.0), (5.0, 19.0)];
            let bot_head = [(7.5, 16.5), (4.5, 19.0), (7.5, 21.5)];
            draw_rotated_path(painter, r, &top_arc, 12.0, 12.0, ang, s);
            draw_rotated_path(painter, r, &top_head, 12.0, 12.0, ang, s);
            draw_rotated_path(painter, r, &bot_arc, 12.0, 12.0, ang, s);
            draw_rotated_path(painter, r, &bot_head, 12.0, 12.0, ang, s);
        }
        Icon::Heart => {
            let pts = heart_points(r);
            painter.add(Shape::closed_line(pts, s));
        }
        Icon::HeartFilled => {
            let sc = if animating { 1.0 + (anim_t * PI).sin() * 0.14 } else { 1.0 };
            let rr = Rect::from_center_size(r.center(), r.size() * sc);
            let pts = heart_points(rr);
            let mut mesh = Mesh::default();
            mesh.colored_vertex(p(rr, 0.50, 0.50), c);
            for pt in &pts {
                mesh.colored_vertex(*pt, c);
            }
            let n = pts.len() as u32;
            for i in 0..n {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
            }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::closed_line(pts, Stroke::new((w * 0.55).max(0.85), c)));
        }
        Icon::Volume | Icon::Mute => {
            let body = [(4.0, 9.5), (7.5, 9.5), (12.5, 5.5), (12.5, 18.5), (7.5, 14.5), (4.0, 14.5)];
            fill24(painter, r, &body, c);
            if icon == Icon::Volume {
                let pulse = if animating { (anim_t * PI).sin() * 0.8 } else { 0.0 };
                arc24(painter, r, 12.5, 12.0, 3.8 + pulse * 0.4, -PI / 3.4, PI / 3.4, s);
                arc24(painter, r, 12.5, 12.0, 7.0 + pulse, -PI / 3.2, PI / 3.2, s);
            } else {
                let p_slash = if animating { e } else { 1.0 };
                let x2 = lerp_f(4.0, 20.0, p_slash);
                let y2 = lerp_f(4.0, 20.0, p_slash);
                seg24(painter, r, 4.0, 4.0, x2, y2, s);
            }
        }
        Icon::Lyrics => {
            painter.rect_stroke(Rect::from_min_max(pt24(r, 3.5, 4.0), pt24(r, 20.5, 18.0)), r.width() * 0.12, s);
            poly24(painter, r, &[(8.0, 18.0), (6.5, 21.0), (11.0, 18.0)], s);
            let clip = painter.with_clip_rect(Rect::from_min_max(pt24(r, 4.5, 5.0), pt24(r, 19.5, 17.0)));
            let dy = if animating { -3.5 * e } else { 0.0 };
            let s_top = Stroke::new(w, with_alpha(c, if animating { ((1.0 - e) * c.a() as f32) as u8 } else { c.a() }));
            seg24(&clip, r, 7.0, 8.0 + dy, 15.0, 8.0 + dy, s_top);
            seg24(&clip, r, 7.0, 11.5 + dy, 17.0, 11.5 + dy, s);
            seg24(&clip, r, 7.0, 15.0 + dy, 13.0, 15.0 + dy, s);
            if animating {
                let s_in = Stroke::new(w, with_alpha(c, (e * c.a() as f32) as u8));
                seg24(&clip, r, 7.0, 18.5 + dy, 16.0, 18.5 + dy, s_in);
            }
        }
        Icon::Queue => {
            let clip = painter.with_clip_rect(Rect::from_min_max(pt24(r, 2.0, 3.0), pt24(r, 22.0, 21.0)));
            let dy = if animating { -5.5 * e } else { 0.0 };
            let c_top = if animating { with_alpha(c, ((1.0 - e) * c.a() as f32) as u8) } else { c };
            fill24(&clip, r, &[(4.5, 4.8 + dy), (7.5, 6.5 + dy), (4.5, 8.2 + dy)], c_top);
            seg24(&clip, r, 10.0, 6.5 + dy, 20.0, 6.5 + dy, Stroke::new(w, c_top));
            seg24(&clip, r, 4.5, 12.0 + dy, 20.0, 12.0 + dy, s);
            seg24(&clip, r, 4.5, 17.5 + dy, 17.0, 17.5 + dy, s);
            if animating {
                let c_in = with_alpha(c, (e * c.a() as f32) as u8);
                seg24(&clip, r, 4.5, 23.0 + dy, 15.0, 23.0 + dy, Stroke::new(w, c_in));
            }
        }
        Icon::Mini => {
            painter.rect_stroke(Rect::from_min_max(pt24(r, 3.0, 4.5), pt24(r, 21.0, 19.5)), r.width() * 0.1, s);
            let off = if animating { (anim_t * PI).sin() * 3.5 } else { 0.0 };
            let card = Rect::from_min_max(pt24(r, 11.5 - off, 11.0 - off * 0.8), pt24(r, 18.5 - off, 16.5 - off * 0.8));
            painter.rect_filled(card, r.width() * 0.05, c);
        }
        Icon::Monitor => {
            painter.rect_stroke(Rect::from_min_max(pt24(r, 2.5, 3.5), pt24(r, 21.5, 16.5)), r.width() * 0.09, s);
            seg24(painter, r, 12.0, 16.5, 12.0, 20.0, s);
            seg24(painter, r, 8.0, 20.0, 16.0, 20.0, s);
            let dx = if animating { (anim_t * PI).sin() * 2.2 } else { 0.0 };
            seg24(painter, r, 9.0 + dx, 10.0, 15.0 + dx, 10.0, s);
            poly24(painter, r, &[(13.0 + dx, 7.8), (15.5 + dx, 10.0), (13.0 + dx, 12.2)], s);
        }
        Icon::Fullscreen => {
            let d = if animating { (anim_t * PI).sin() * 1.4 } else { 0.0 };
            poly24(painter, r, &[(4.0 - d, 8.5 - d), (4.0 - d, 4.5 - d), (8.0 - d, 4.5 - d)], s);
            poly24(painter, r, &[(16.0 + d, 4.5 - d), (20.0 + d, 4.5 - d), (20.0 + d, 8.5 - d)], s);
            poly24(painter, r, &[(20.0 + d, 15.5 + d), (20.0 + d, 19.5 + d), (16.0 + d, 19.5 + d)], s);
            poly24(painter, r, &[(8.0 - d, 19.5 + d), (4.0 - d, 19.5 + d), (4.0 - d, 15.5 + d)], s);
        }
        Icon::Close => {
            seg24(painter, r, 5.5, 5.5, 18.5, 18.5, s);
            seg24(painter, r, 18.5, 5.5, 5.5, 18.5, s);
        }
        Icon::ChevronDown => {
            let base = if (step % 2) == 1 { PI } else { 0.0 };
            let ang = if animating { base - PI + PI * e } else { base };
            draw_rotated_path(painter, r, &[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)], 12.0, 12.5, ang, s);
        }
        Icon::ChevronLeft => poly24(painter, r, &[(15.0, 5.5), (8.5, 12.0), (15.0, 18.5)], s),
        Icon::ChevronRight => poly24(painter, r, &[(9.0, 5.5), (15.5, 12.0), (9.0, 18.5)], s),
        Icon::MoreHoriz => {
            let dr = (r.width() * 0.085).max(1.35);
            painter.circle_filled(pt24(r, 5.5, 12.0), dr, c);
            painter.circle_filled(pt24(r, 12.0, 12.0), dr, c);
            painter.circle_filled(pt24(r, 18.5, 12.0), dr, c);
        }
        Icon::Check => {
            let p_chk = if animating { e } else { 1.0 };
            draw_check24(painter, r, [(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)], p_chk, s);
        }
        Icon::User => {
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (9.0 / 24.0), s);
            painter.circle_stroke(pt24(r, 12.0, 9.5), r.width() * (2.7 / 24.0), s);
            arc24(painter, r, 12.0, 18.8, 5.2, -PI * 0.85, -PI * 0.15, s);
        }
        Icon::Users => {
            painter.circle_stroke(pt24(r, 8.5, 9.5), r.width() * (2.6 / 24.0), s);
            arc24(painter, r, 8.5, 19.6, 5.0, -PI * 0.88, -PI * 0.12, s);
            painter.circle_stroke(pt24(r, 15.8, 10.2), r.width() * (2.2 / 24.0), s);
            arc24(painter, r, 15.8, 19.6, 4.4, -PI * 0.72, -PI * 0.12, s);
            let arc_col = if animating { with_alpha(c, ((0.5 + 0.5 * (anim_t * PI).sin()) * c.a() as f32) as u8) } else { c };
            arc24(painter, r, 12.0, 8.2, 4.8, -PI * 0.78, -PI * 0.22, Stroke::new(w, arc_col));
        }
        Icon::Speaker => {
            let cab = Rect::from_min_max(pt24(r, 5.0, 3.5), pt24(r, 19.0, 20.5));
            painter.rect_stroke(cab, r.width() * 0.1, s);
            painter.circle_filled(pt24(r, 12.0, 8.0), r.width() * (1.2 / 24.0), c);
            let pulse = if animating { (anim_t * PI).sin() * 0.55 } else { 0.0 };
            painter.circle_stroke(pt24(r, 12.0, 14.5), r.width() * ((3.0 + pulse) / 24.0), s);
            painter.circle_filled(pt24(r, 12.0, 14.5), r.width() * (1.0 / 24.0), c);
            if animating {
                let wr = 3.0 + 3.0 * e;
                let wa = ((1.0 - e) * 0.8 * c.a() as f32) as u8;
                painter.circle_stroke(pt24(r, 12.0, 14.5), r.width() * (wr / 24.0), Stroke::new(w * 0.8, with_alpha(c, wa)));
            }
        }
        Icon::Shield => {
            poly24(
                painter,
                r,
                &[(12.0, 3.0), (19.5, 6.2), (19.5, 12.2), (12.0, 21.0), (4.5, 12.2), (4.5, 6.2), (12.0, 3.0)],
                s,
            );
        }
        Icon::Sparkles => {
            poly24(
                painter,
                r,
                &[(12.0, 3.0), (13.8, 10.2), (21.0, 12.0), (13.8, 13.8), (12.0, 21.0), (10.2, 13.8), (3.0, 12.0), (10.2, 10.2), (12.0, 3.0)],
                s,
            );
        }
        Icon::Download => {
            let dip = if animating && anim_t < 0.4 { ((anim_t / 0.4) * PI).sin() * 1.6 } else { 0.0 };
            poly24(painter, r, &[(4.0, 15.5 + dip), (4.0, 19.5 + dip), (20.0, 19.5 + dip), (20.0, 15.5 + dip)], s);
            if animating && anim_t > 0.2 && anim_t < 0.85 {
                let cp = ((anim_t - 0.2) / 0.28).clamp(0.0, 1.0);
                draw_check24(painter, r, [(8.0, 11.5), (11.0, 14.5), (16.5, 8.5)], cp, s);
            } else {
                let dy = if animating && anim_t <= 0.2 { (anim_t / 0.2) * 3.0 } else { 0.0 };
                seg24(painter, r, 12.0, 4.0 + dy, 12.0, 14.5 + dy, s);
                poly24(painter, r, &[(7.5, 10.5 + dy), (12.0, 15.0 + dy), (16.5, 10.5 + dy)], s);
            }
        }
        Icon::Sliders => {
            let ph = anim_t * PI;
            let b1 = if animating { 10.0 - ph.sin() * 3.5 } else { 10.0 };
            let b2 = if animating { 6.0 + ph.sin() * 5.0 } else { 6.0 };
            let b3 = if animating { 12.0 - ph.sin() * 5.0 } else { 12.0 };
            let b4 = if animating { 8.0 + ph.sin() * 4.0 } else { 8.0 };
            seg24(painter, r, 5.0, 19.0, 5.0, b1, s);
            seg24(painter, r, 9.6, 19.0, 9.6, b2, s);
            seg24(painter, r, 14.4, 19.0, 14.4, b3, s);
            seg24(painter, r, 19.0, 19.0, 19.0, b4, s);
        }
        Icon::Home => {
            poly24(painter, r, &[(3.5, 10.5), (12.0, 3.5), (20.5, 10.5)], s);
            poly24(painter, r, &[(5.5, 9.5), (5.5, 20.0), (18.5, 20.0), (18.5, 9.5)], s);
            if animating {
                let da = ((anim_t * PI).sin() * 80.0) as u8;
                painter.rect_filled(Rect::from_min_max(pt24(r, 10.0, 13.5), pt24(r, 14.0, 20.0)), 1.5, with_alpha(c, da));
            }
            poly24(painter, r, &[(10.0, 20.0), (10.0, 14.2), (12.0, 13.0), (14.0, 14.2), (14.0, 20.0)], s);
        }
        Icon::Search => {
            let ang = if animating { (anim_t * TAU).sin() * 0.16 } else { 0.0 };
            let (cx, cy) = rot24(10.8, 10.8, 12.0, 12.0, ang);
            painter.circle_stroke(pt24(r, cx, cy), r.width() * (6.2 / 24.0), s);
            let (x1, y1) = rot24(15.5, 15.5, 12.0, 12.0, ang);
            let (x2, y2) = rot24(20.2, 20.2, 12.0, 12.0, ang);
            seg24(painter, r, x1, y1, x2, y2, s);
        }
        Icon::Explore => {
            let dirs = [0.0_f32, PI, -PI * 0.5, PI * 0.5];
            let prev_a = dirs[(step.saturating_sub(1) as usize) % dirs.len()];
            let curr_a = dirs[(step as usize) % dirs.len()];
            let ang = if animating { lerp_f(prev_a, curr_a, e) } else { curr_a };
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (9.0 / 24.0), s);
            let needle = [(15.5, 8.5), (13.5, 13.5), (8.5, 15.5), (10.5, 10.5)];
            let rpts: Vec<Pos2> = needle
                .iter()
                .map(|&(x, y)| {
                    let (rx, ry) = rot24(x, y, 12.0, 12.0, ang);
                    pt24(r, rx, ry)
                })
                .collect();
            painter.add(Shape::convex_polygon(rpts.clone(), with_alpha(c, 70), Stroke::NONE));
            painter.add(Shape::closed_line(rpts, Stroke::new(w * 0.9, c)));
        }
        Icon::Stats => {
            let ph = anim_t * PI;
            let h1 = if animating { 12.5 - ph.sin() * 4.5 } else { 12.5 };
            let h2 = if animating { 7.5 + (ph * 1.1).sin() * 3.5 } else { 7.5 };
            let h3 = if animating { 4.5 + ph.sin() * 4.0 } else { 4.5 };
            let bw = r.width() * (3.6 / 24.0);
            let round = (bw * 0.42).max(1.0);
            painter.rect_filled(Rect::from_min_max(pt24(r, 4.2, h1), pos2(pt24(r, 4.2, h1).x + bw, pt24(r, 4.2, 19.5).y)), round, c);
            painter.rect_filled(Rect::from_min_max(pt24(r, 10.2, h2), pos2(pt24(r, 10.2, h2).x + bw, pt24(r, 10.2, 19.5).y)), round, c);
            painter.rect_filled(Rect::from_min_max(pt24(r, 16.2, h3), pos2(pt24(r, 16.2, h3).x + bw, pt24(r, 16.2, 19.5).y)), round, c);
            seg24(painter, r, 3.0, 20.0, 21.0, 20.0, s);
        }
        Icon::Info => {
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (9.0 / 24.0), s);
            let dr = if animating { 1.0 + (anim_t * PI).sin() * 0.45 } else { 1.0 };
            painter.circle_filled(pt24(r, 12.0, 8.0), r.width() * (dr / 24.0), c);
            seg24(painter, r, 12.0, 11.4, 12.0, 16.4, s);
        }
        Icon::Note => {
            let dy = if animating { -(anim_t * PI).sin() * 2.0 } else { 0.0 };
            poly24(painter, r, &[(9.0, 17.5 + dy), (9.0, 6.0 + dy), (19.0, 4.5 + dy), (19.0, 15.5 + dy)], s);
            painter.circle_stroke(pt24(r, 6.8, 17.5 + dy), r.width() * (2.2 / 24.0), s);
            painter.circle_stroke(pt24(r, 16.8, 15.5 + dy), r.width() * (2.2 / 24.0), s);
        }
        Icon::Clock => {
            let times = [(0.0_f32, 0.0_f32), (2.6, 1.65), (4.88, -1.05), (6.28, 2.44)];
            let (pm, ph) = times[(step.saturating_sub(1) as usize) % times.len()];
            let (cm, ch) = times[(step as usize) % times.len()];
            let min_a = if animating { lerp_f(pm, cm, e) } else { cm };
            let hr_a = if animating { lerp_f(ph, ch, e) } else { ch };
            arc24(painter, r, 12.0, 12.0, 7.6, -PI * 0.72, PI * 1.0, s);
            poly24(painter, r, &[(4.0, 4.5), (4.0, 8.2), (7.6, 8.2)], s);
            let (mx, my) = rot24(12.0, 7.2, 12.0, 12.0, min_a);
            let (hx, hy) = rot24(15.2, 13.8, 12.0, 12.0, hr_a);
            seg24(painter, r, 12.0, 12.0, mx, my, s);
            seg24(painter, r, 12.0, 12.0, hx, hy, s);
        }
        Icon::Mic => {
            painter.rect_stroke(Rect::from_min_max(pt24(r, 9.0, 3.5), pt24(r, 15.0, 13.5)), r.width() * (3.0 / 24.0), s);
            arc24(painter, r, 12.0, 10.5, 5.8, 0.0, PI, s);
            seg24(painter, r, 12.0, 16.3, 12.0, 20.5, s);
            seg24(painter, r, 8.5, 20.5, 15.5, 20.5, s);
            if animating {
                let wa = ((anim_t * PI).sin() * c.a() as f32) as u8;
                let ws = Stroke::new(w * 0.85, with_alpha(c, wa));
                arc24(painter, r, 6.2, 8.5, 2.2, PI * 0.65, PI * 1.35, ws);
                arc24(painter, r, 17.8, 8.5, 2.2, -PI * 0.35, PI * 0.35, ws);
            }
        }
        Icon::Disc => {
            let ang = if animating { TAU * e } else { 0.0 };
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (9.0 / 24.0), s);
            arc24(painter, r, 12.0, 12.0, 5.4, ang, ang + PI * 0.55, s);
            arc24(painter, r, 12.0, 12.0, 5.4, ang + PI, ang + PI * 1.55, s);
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (2.1 / 24.0), s);
        }
        Icon::Folder => {
            poly24(
                painter,
                r,
                &[(3.5, 6.5), (4.8, 5.0), (9.5, 5.0), (11.5, 7.5), (19.2, 7.5), (20.5, 8.8), (20.5, 18.2), (19.2, 19.5), (4.8, 19.5), (3.5, 18.2), (3.5, 6.5)],
                s,
            );
            if animating {
                let dy = -(anim_t * PI).sin() * 2.5;
                painter.rect_stroke(Rect::from_min_max(pt24(r, 7.5, 9.2 + dy), pt24(r, 16.5, 13.0 + dy)), 1.0, Stroke::new(w * 0.85, c));
            }
        }
        Icon::Transfer => {
            seg24(painter, r, 4.0, 6.0, 16.0, 6.0, s);
            seg24(painter, r, 4.0, 11.0, 13.0, 11.0, s);
            seg24(painter, r, 4.0, 16.0, 11.5, 16.0, s);
            let dy = if animating { (anim_t * PI).sin() * 2.0 } else { 0.0 };
            seg24(painter, r, 17.5, 10.5 + dy, 17.5, 19.0 + dy, s);
            poly24(painter, r, &[(14.5, 16.0 + dy), (17.5, 19.0 + dy), (20.5, 16.0 + dy)], s);
        }
        Icon::Plus => {
            seg24(painter, r, 12.0, 4.5, 12.0, 19.5, s);
            seg24(painter, r, 4.5, 12.0, 19.5, 12.0, s);
        }
        Icon::Gear => {
            let base = if step > 0 { ((step - 1) as f32) * (PI / 3.0) } else { 0.0 };
            let ang = if animating { base + (PI / 3.0) * e } else { (step as f32) * (PI / 3.0) };
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (5.2 / 24.0), s);
            painter.circle_stroke(pt24(r, 12.0, 12.0), r.width() * (2.2 / 24.0), s);
            for i in 0..6 {
                let a = ang + (i as f32) / 6.0 * TAU;
                let (x1, y1) = (12.0 + a.cos() * 6.4, 12.0 + a.sin() * 6.4);
                let (x2, y2) = (12.0 + a.cos() * 9.0, 12.0 + a.sin() * 9.0);
                seg24(painter, r, x1, y1, x2, y2, Stroke::new(w * 1.25, c));
            }
        }
        Icon::Copy => {
            painter.rect_stroke(Rect::from_min_max(pt24(r, 8.0, 8.0), pt24(r, 20.0, 20.0)), r.width() * 0.09, s);
            poly24(painter, r, &[(16.0, 8.0), (16.0, 4.5), (4.5, 4.5), (4.5, 16.0), (8.0, 16.0)], s);
            if animating && anim_t > 0.15 && anim_t < 0.85 {
                let cp = ((anim_t - 0.15) / 0.30).clamp(0.0, 1.0);
                draw_check24(painter, r, [(10.5, 14.0), (13.0, 16.5), (17.5, 11.5)], cp, s);
            }
        }
        Icon::Wrench => {
            seg24(painter, r, 5.0, 19.0, 13.5, 10.5, Stroke::new(w * 1.25, c));
            painter.circle_stroke(pt24(r, 16.2, 7.8), r.width() * (4.6 / 24.0), s);
        }
        Icon::Minus => {
            seg24(painter, r, 5.0, 12.0, 19.0, 12.0, s);
        }
        Icon::Globe => {
            let rad = r.width().min(r.height()) * (8.5 / 24.0);
            painter.circle_stroke(pt24(r, 12.0, 12.0), rad, s);
            painter.line_segment(
                [pos2(pt24(r, 12.0, 12.0).x - rad, pt24(r, 12.0, 12.0).y), pos2(pt24(r, 12.0, 12.0).x + rad, pt24(r, 12.0, 12.0).y)],
                s,
            );
            painter.line_segment(
                [pos2(pt24(r, 12.0, 12.0).x, pt24(r, 12.0, 12.0).y - rad), pos2(pt24(r, 12.0, 12.0).x, pt24(r, 12.0, 12.0).y + rad)],
                s,
            );
            let meridian_pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * TAU;
                    pos2(pt24(r, 12.0, 12.0).x + a.cos() * rad * 0.48, pt24(r, 12.0, 12.0).y + a.sin() * rad)
                })
                .collect();
            painter.add(Shape::line(meridian_pts, Stroke::new(w * 0.9, c)));
        }
    }
}

fn ease_quint(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn render_visualizer_loader(
    painter: &egui::Painter,
    center: Pos2,
    accent: Color32,
    time: f64,
    scale: f32,
) {
    let cycle_secs = 3.6_f64;
    let t = ((time % cycle_secs) / cycle_secs) as f32;

    let line_morph = if t < 0.22 {
        0.0
    } else if t < 0.40 {
        ease_quint((t - 0.22) / 0.18)
    } else if t < 0.80 {
        1.0
    } else {
        1.0 - ease_quint((t - 0.80) / 0.20)
    };

    let beat_env = if (0.40..0.80).contains(&t) {
        let local = (t - 0.40) / 0.40;
        let beat_idx_f = local * 3.0;
        let sub = beat_idx_f.fract();
        let pulse = (sub * std::f32::consts::PI).sin().powf(1.6);
        let beat_scale = match beat_idx_f.floor() as i32 {
            0 => 0.85,
            1 => 1.15,
            _ => 0.95,
        };
        pulse * beat_scale
    } else {
        0.0
    };

    let n = 48usize;
    let radius = 24.0_f32 * scale;
    let half_w = 68.0_f32 * scale;
    let spin = (time as f32) * 3.4;

    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let angle = -std::f32::consts::FRAC_PI_2 + u * TAU + spin * (1.0 - line_morph);
        let cx = center.x + radius * angle.cos();
        let cy = center.y + radius * angle.sin();

        let sx = u * 2.0 - 1.0;
        let lx = center.x + sx * half_w;
        let window = (-sx * sx * 4.5).exp();
        let wave = (sx * 11.0 - (time as f32) * 9.0).cos() * 0.65
            + (sx * 21.0 + (time as f32) * 12.0).sin() * 0.35;
        let amp = 22.0 * scale * beat_env * window * wave;
        let ly = center.y + amp * line_morph;

        let px = cx + (lx - cx) * line_morph;
        let py = cy + (ly - cy) * line_morph;
        pts.push(pos2(px, py));
    }

    let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
    let core = Color32::from_rgb(236, 233, 254);

    if line_morph < 0.99 {
        let ring_alpha = ((1.0 - line_morph) * 36.0) as u8;
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(2.0_f32 * scale, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), ring_alpha)),
        );
    }

    painter.add(egui::Shape::line(pts.clone(), Stroke::new(6.5_f32 * scale, glow)));
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.8_f32 * scale, accent)));
    painter.add(egui::Shape::line(pts, Stroke::new(1.3_f32 * scale, core)));

    if line_morph < 0.35 {
        let head_angle = -std::f32::consts::FRAC_PI_2 + spin;
        let hx = center.x + radius * head_angle.cos();
        let hy = center.y + radius * head_angle.sin();
        let dot_a = ((1.0 - line_morph / 0.35) * 255.0) as u8;
        painter.circle_filled(
            pos2(hx, hy),
            3.6 * scale,
            Color32::from_rgba_unmultiplied(245, 243, 255, dot_a),
        );
    }
}

fn rounded_rect_sample(rect: Rect, rounding: f32, u: f32) -> (Pos2, Vec2) {
    let rad = rounding.min(rect.width() * 0.5).min(rect.height() * 0.5).max(1.0);
    let hw = (rect.width() - 2.0 * rad).max(0.0);
    let hh = (rect.height() - 2.0 * rad).max(0.0);
    let arc = std::f32::consts::FRAC_PI_2 * rad;
    let perim = (2.0 * (hw + hh) + 4.0 * arc).max(1.0);
    let mut d = u.rem_euclid(1.0) * perim;

    if d < hw {
        return (pos2(rect.min.x + rad + d, rect.min.y), vec2(0.0, -1.0));
    }
    d -= hw;
    if d < arc {
        let a = -std::f32::consts::FRAC_PI_2 + d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.max.x - rad, rect.min.y + rad) + n * rad, n);
    }
    d -= arc;
    if d < hh {
        return (pos2(rect.max.x, rect.min.y + rad + d), vec2(1.0, 0.0));
    }
    d -= hh;
    if d < arc {
        let a = d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.max.x - rad, rect.max.y - rad) + n * rad, n);
    }
    d -= arc;
    if d < hw {
        return (pos2(rect.max.x - rad - d, rect.max.y), vec2(0.0, 1.0));
    }
    d -= hw;
    if d < arc {
        let a = std::f32::consts::FRAC_PI_2 + d / rad;
        let n = vec2(a.cos(), a.sin());
        return (pos2(rect.min.x + rad, rect.max.y - rad) + n * rad, n);
    }
    d -= arc;
    if d < hh {
        return (pos2(rect.min.x, rect.max.y - rad - d), vec2(-1.0, 0.0));
    }
    d -= hh;
    let a = std::f32::consts::PI + (d / rad).min(std::f32::consts::FRAC_PI_2);
    let n = vec2(a.cos(), a.sin());
    (pos2(rect.min.x + rad, rect.min.y + rad) + n * rad, n)
}

pub fn cover_equalizer_halo(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    accent: Color32,
    spectrum: &[f32],
    is_playing: bool,
    _time: f64,
) {
    let min_dim = rect.width().min(rect.height());
    let bass = if spectrum.is_empty() || !is_playing {
        0.0
    } else {
        let n = spectrum.len().min(5);
        spectrum[..n].iter().sum::<f32>() / n as f32
    };

    let lum = (0.2126 * accent.r() as f32 + 0.7152 * accent.g() as f32 + 0.0722 * accent.b() as f32) / 255.0;
    let bright_outline = if lum < 0.62 {
        mix(accent, Color32::WHITE, ((0.64 - lum) * 1.15).clamp(0.28, 0.58))
    } else {
        mix(accent, Color32::WHITE, 0.22)
    };

    let scale = (min_dim / 220.0).clamp(0.26, 1.15);
    let gap = 1.4 + 1.4 * scale;
    let max_disp = 17.0 * scale;
    let ring_rect = rect.expand(gap);
    let ring_rounding = rounding + gap;
    let sample_count: usize = if min_dim < 90.0 { 64 } else { 112 };
    let half = sample_count / 2;
    let mut raw_amps = vec![0.0_f32; sample_count];

    if is_playing && !spectrum.is_empty() {
        let last_band = spectrum.len() - 1;
        for (i, slot) in raw_amps.iter_mut().enumerate() {
            let mir = if i < half { i } else { sample_count - 1 - i };
            let band_t = mir as f32 / (half.max(1) as f32);
            let f_idx = band_t * last_band as f32;
            let lo = (f_idx.floor() as usize).min(last_band);
            let hi = (lo + 1).min(last_band);
            let frac = f_idx - lo as f32;
            let val = spectrum[lo] + (spectrum[hi] - spectrum[lo]) * frac;
            let tilt = 1.0 + band_t * 0.65;
            *slot = (val * tilt).clamp(0.0, 1.0);
        }
    }

    let mut pts = Vec::with_capacity(sample_count);
    let mut avg_amp = 0.0_f32;
    for i in 0..sample_count {
        let prev = raw_amps[(i + sample_count - 1) % sample_count];
        let curr = raw_amps[i];
        let next = raw_amps[(i + 1) % sample_count];
        let smooth_amp = prev * 0.25 + curr * 0.5 + next * 0.25;
        avg_amp += smooth_amp;

        let u = i as f32 / sample_count as f32;
        let (p, n) = rounded_rect_sample(ring_rect, ring_rounding, u);
        let corner_t = (n.x.abs() * n.y.abs() * 2.0).clamp(0.0, 1.0);
        let corner_damp = 1.0 - corner_t * 0.25;
        let disp = if is_playing {
            scale + smooth_amp * max_disp * corner_damp
        } else {
            scale
        };
        pts.push(p + n * disp);
    }
    avg_amp /= sample_count as f32;

    let glow_w = (6.0 * scale).max(2.6);
    let core_w = (2.2 * scale).max(1.4);
    let base_w = (1.2 * scale).max(0.9);

    let (glow_a, core_a, base_a) = if is_playing {
        (
            (32.0 + (avg_amp + bass) * 58.0).clamp(28.0, 115.0) as u8,
            (135.0 + (avg_amp + bass) * 95.0).clamp(130.0, 240.0) as u8,
            95_u8,
        )
    } else {
        (32_u8, 145_u8, 72_u8)
    };
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(glow_w, with_alpha(accent, glow_a))));
    painter.add(Shape::closed_line(pts, Stroke::new(core_w, with_alpha(bright_outline, core_a))));
    painter.rect_stroke(
        ring_rect,
        ring_rounding,
        Stroke::new(base_w, with_alpha(bright_outline, base_a)),
    );
}

pub fn paint_liquid_backdrop(painter: &egui::Painter, rect: Rect, time: f64) {
    crate::liquid_glass::paint_liquid_backdrop_gpu(painter, rect, time, None);
}

pub fn glass_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    hovered: bool,
    is_liquid: bool,
    bg_fallback: Color32,
    border_fallback: Color32,
) {
    if !is_liquid {
        painter.rect_filled(rect, radius, bg_fallback);
        if border_fallback.a() > 0 {
            painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, border_fallback));
        }
        return;
    }

    crate::liquid_glass::paint_liquid_group(
        painter,
        rect,
        &[crate::liquid_glass::GlassPrim::rounded(rect, radius)],
        0.0,
        hovered,
        0.0,
    );
}

pub fn animated_dropdown<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    options: &[(T, &str)],
    width: f32,
    palette: &crate::theme::ThemePalette,
) -> bool {
    let base_id = ui.id().with(id_salt);
    let open_key = base_id.with("is_open");
    let mut is_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(open_key).unwrap_or(false));

    let cur_label = options
        .iter()
        .find(|(v, _)| *v == *current)
        .map(|(_, l)| *l)
        .unwrap_or("Select...");

    let (btn_rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let draw_rect = if palette.is_liquid {
        let sq = crate::liquid_glass::spring_squash(ui, base_id.with("sq"), resp.is_pointer_button_down_on(), resp.hovered());
        let dr = crate::liquid_glass::squash_rect(btn_rect, sq);
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            dr,
            &[crate::liquid_glass::GlassPrim::rounded(dr, 12.0)],
            0.0,
            resp.hovered() || is_open,
            sq.max(0.0),
        );
        dr
    } else {
        let fb = button_feedback(ui, &resp, btn_rect.center(), 24.0, palette.accent);
        let dr = Rect::from_center_size(btn_rect.center(), btn_rect.size() * fb);
        let fill = if is_open || resp.hovered() {
            palette.bg_hover
        } else {
            palette.bg_card
        };
        let stroke_col = if is_open {
            palette.accent
        } else if resp.hovered() {
            palette.border_light
        } else {
            palette.border
        };
        ui.painter().rect_filled(dr, 10.0, fill);
        ui.painter().rect_stroke(dr, 10.0, Stroke::new(1.0_f32, stroke_col));
        dr
    };

    let was_open = is_open;
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        is_open = !is_open;
    }

    let open_t = if animations_enabled() {
        let t = ui.ctx().animate_bool_with_time(base_id.with("open_t"), is_open, 0.22);
        if (t > 0.001 && t < 0.999) || (is_open && t < 0.999) || (!is_open && t > 0.001) {
            ui.ctx().request_repaint();
        }
        t
    } else if is_open {
        1.0
    } else {
        0.0
    };

    let label_clip = Rect::from_min_max(
        pos2(draw_rect.min.x + 10.0, draw_rect.min.y),
        pos2((draw_rect.max.x - 26.0).max(draw_rect.min.x + 20.0), draw_rect.max.y),
    );
    ui.painter().with_clip_rect(label_clip).text(
        pos2(draw_rect.min.x + 12.0, draw_rect.center().y),
        egui::Align2::LEFT_CENTER,
        cur_label,
        egui::FontId::new(12.5, semibold()),
        palette.text_primary,
    );

    // Rotating chevron
    let chev_c = pos2(draw_rect.max.x - 16.0, draw_rect.center().y);
    let ang = open_t * PI;
    let rot = |dx: f32, dy: f32| -> Pos2 {
        pos2(
            chev_c.x + dx * ang.cos() - dy * ang.sin(),
            chev_c.y + dx * ang.sin() + dy * ang.cos(),
        )
    };
    let chev_stroke = Stroke::new(1.6_f32, if is_open { palette.accent } else { palette.text_secondary });
    ui.painter().line_segment([rot(-4.0, -2.0), rot(0.0, 2.5)], chev_stroke);
    ui.painter().line_segment([rot(0.0, 2.5), rot(4.0, -2.0)], chev_stroke);

    let mut changed = false;
    if open_t > 0.01 {
        let ease = 1.0 - (1.0 - open_t).powi(3);
        let item_h = 30.0_f32;
        let pad_y = 6.0_f32;
        let full_h = (options.len() as f32 * item_h + pad_y * 2.0).min(280.0);
        let cur_h = (full_h * ease).max(4.0);
        let slide_y = (1.0 - ease) * -14.0;
        let screen = ui.ctx().screen_rect();
        let drop_below = btn_rect.max.y + 6.0 + full_h <= screen.max.y - 16.0;
        let popup_pos = if drop_below {
            pos2(btn_rect.min.x, btn_rect.max.y + 6.0 + slide_y)
        } else {
            pos2(btn_rect.min.x, btn_rect.min.y - 6.0 - cur_h - slide_y)
        };
        let popup_rect = Rect::from_min_size(popup_pos, vec2(width, cur_h));
        let alpha_mul = ease.clamp(0.0, 1.0);

        let area_resp = egui::Area::new(base_id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(popup_rect.expand(18.0));
                if palette.is_liquid {
                    let pop_mat = crate::liquid_glass::LiquidGlassMaterial::popover();
                    crate::liquid_glass::paint_liquid_glass(
                        ui.painter(),
                        popup_rect,
                        &[crate::liquid_glass::GlassPrim::rounded(popup_rect, 14.0)],
                        0.0,
                        &pop_mat,
                        true,
                        0.0,
                    );
                    ui.set_clip_rect(popup_rect);
                } else {
                    ui.painter().rect_filled(
                        popup_rect.translate(vec2(0.0, 6.0)),
                        12.0,
                        Color32::from_black_alpha((120.0 * alpha_mul) as u8),
                    );
                    ui.painter().rect_filled(
                        popup_rect,
                        12.0,
                        with_alpha(palette.bg_card, (248.0 * alpha_mul) as u8),
                    );
                }

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(popup_rect.shrink2(vec2(6.0, pad_y))), |ui| {
                    ui.set_clip_rect(popup_rect.shrink2(vec2(2.0, 2.0)));
                    egui::ScrollArea::vertical()
                        .id_salt(base_id.with("scroll"))
                        .max_height((cur_h - pad_y * 2.0).max(4.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let sel_idx = options.iter().position(|(v, _)| *v == *current).unwrap_or(0);
                            let anim_idx = ui.ctx().animate_value_with_time(
                                base_id.with("sel_idx"),
                                sel_idx as f32,
                                if animations_enabled() { 0.14 } else { 0.0 },
                            );
                            if (anim_idx - sel_idx as f32).abs() > 0.01 {
                                ui.ctx().request_repaint();
                            }
                            let row_h = item_h - 2.0;
                            let top_y = ui.cursor().min.y;
                            let glide_y = top_y + anim_idx * item_h;
                            let glide_r = Rect::from_min_size(
                                pos2(ui.cursor().min.x, glide_y),
                                vec2((width - 12.0).max(40.0), row_h),
                            );
                            if palette.is_liquid {
                                ui.painter().rect_filled(glide_r, 9.0, with_alpha(palette.accent, (48.0 * alpha_mul) as u8));
                            } else {
                                ui.painter().rect_filled(glide_r, 9.0, with_alpha(palette.accent, (64.0 * alpha_mul) as u8));
                            }
                            for (idx, &(val, label)) in options.iter().enumerate() {
                                let is_sel = *current == val;
                                let (ir, iresp) = ui.allocate_exact_size(vec2((width - 12.0).max(40.0), row_h), Sense::click());
                                let hov_t = ui.ctx().animate_bool_with_time(iresp.id.with(("dd_hov", idx)), iresp.hovered(), 0.10);
                                if !is_sel && hov_t > 0.01 {
                                    ui.painter().rect_filled(ir, 8.0, Color32::from_white_alpha((20.0 * hov_t * alpha_mul) as u8));
                                }
                                let tc = if is_sel {
                                    with_alpha(palette.accent, (255.0 * alpha_mul) as u8)
                                } else {
                                    with_alpha(palette.text_primary, (255.0 * alpha_mul) as u8)
                                };
                                let item_slide = (1.0 - ease) * (4.0 + idx.min(6) as f32 * 2.5);
                                ui.painter().text(
                                    pos2(ir.min.x + 10.0, ir.center().y + item_slide),
                                    egui::Align2::LEFT_CENTER,
                                    label,
                                    egui::FontId::new(12.5, if is_sel { semibold() } else { FontFamily::Proportional }),
                                    tc,
                                );
                                if is_sel {
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(pos2(ir.max.x - 14.0, ir.center().y + item_slide), vec2(12.0, 12.0)),
                                        Icon::Check,
                                        tc,
                                    );
                                }
                                if iresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    *current = val;
                                    changed = true;
                                    is_open = false;
                                }
                            }
                        });
                });
            });

        if is_open {
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let clicked_elsewhere = ui.input(|i| i.pointer.any_pressed())
                && !resp.hovered()
                && !area_resp.response.hovered()
                && ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|p| !popup_rect.expand(4.0).contains(p) && !btn_rect.contains(p))
                        .unwrap_or(false)
                });
            if esc || clicked_elsewhere {
                is_open = false;
            }
        }
    }

    if was_open != is_open {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(open_key, is_open));
    changed
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlatformBadge {
    Spotify,
    AppleMusic,
    YouTube,
    SoundCloud,
    AmazonMusic,
    Deezer,
    Tidal,
    Bandcamp,
    Audiomack,
    Qobuz,
    File,
}

impl PlatformBadge {
    pub fn from_url(url: &str) -> Option<Self> {
        let low = url.trim().to_lowercase();
        if low.contains("spotify.com") || low.starts_with("spotify:") {
            Some(Self::Spotify)
        } else if low.contains("music.apple.com") || low.contains("itunes.apple.com") {
            Some(Self::AppleMusic)
        } else if low.contains("youtube.com") || low.contains("youtu.be") {
            Some(Self::YouTube)
        } else if low.contains("soundcloud.com") {
            Some(Self::SoundCloud)
        } else if low.contains("music.amazon.") || low.contains("amazon.com/music") {
            Some(Self::AmazonMusic)
        } else if low.contains("deezer.com") || low.contains("deezer.page.link") {
            Some(Self::Deezer)
        } else if low.contains("tidal.com") {
            Some(Self::Tidal)
        } else if low.contains("bandcamp.com") {
            Some(Self::Bandcamp)
        } else if low.contains("audiomack.com") {
            Some(Self::Audiomack)
        } else if low.contains("qobuz.com") {
            Some(Self::Qobuz)
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::AppleMusic => "Apple Music",
            Self::YouTube => "YouTube",
            Self::SoundCloud => "SoundCloud",
            Self::AmazonMusic => "Amazon Music",
            Self::Deezer => "Deezer",
            Self::Tidal => "TIDAL",
            Self::Bandcamp => "Bandcamp",
            Self::Audiomack => "Audiomack",
            Self::Qobuz => "Qobuz",
            Self::File => "File",
        }
    }

    pub fn logo_key(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::AppleMusic => "apple_music",
            Self::YouTube => "youtube_music",
            Self::SoundCloud => "soundcloud",
            Self::AmazonMusic => "amazon_music",
            Self::Deezer => "deezer",
            Self::Tidal => "tidal",
            Self::Bandcamp => "bandcamp",
            Self::Audiomack => "audiomack",
            Self::Qobuz => "qobuz",
            Self::File => "file",
        }
    }

    pub fn brand_color(self) -> Color32 {
        match self {
            Self::Spotify => Color32::from_rgb(29, 185, 84),
            Self::AppleMusic => Color32::from_rgb(250, 36, 60),
            Self::YouTube => Color32::from_rgb(255, 0, 0),
            Self::SoundCloud => Color32::from_rgb(255, 85, 0),
            Self::AmazonMusic => Color32::from_rgb(37, 209, 218),
            Self::Deezer => Color32::from_rgb(162, 56, 255),
            Self::Tidal => Color32::from_rgb(0, 229, 255),
            Self::Bandcamp => Color32::from_rgb(29, 160, 195),
            Self::Audiomack => Color32::from_rgb(255, 162, 0),
            Self::Qobuz => Color32::from_rgb(44, 108, 224),
            Self::File => Color32::from_rgb(99, 102, 241),
        }
    }
}

pub fn paint_platform_logo(
    ui: &Ui,
    rect: Rect,
    kind: PlatformBadge,
    covers: &crate::covers::CoverManager,
) {
    let s = rect.width().min(rect.height());
    if kind != PlatformBadge::File {
        if let Some(tex) = covers.get_platform_logo(kind.logo_key()) {
            let rounding = if matches!(kind, PlatformBadge::Spotify | PlatformBadge::YouTube) {
                s * 0.5
            } else {
                s * 0.22
            };
            egui::Image::new(egui::load::SizedTexture::from_handle(tex))
                .rounding(rounding)
                .paint_at(ui, rect);
            return;
        }
    }
    paint_platform_icon(ui.painter(), rect, kind);
}

pub fn paint_platform_icon(painter: &Painter, rect: Rect, kind: PlatformBadge) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let bg = kind.brand_color();
    if kind == PlatformBadge::File {
        painter.rect_filled(rect, s * 0.24, bg);
        paint_icon(painter, Rect::from_center_size(c, Vec2::splat(s * 0.56)), Icon::Folder, Color32::WHITE);
    } else {
        painter.rect_filled(rect, s * 0.24, bg);
        paint_icon(painter, Rect::from_center_size(c, Vec2::splat(s * 0.56)), Icon::Note, Color32::WHITE);
    }
}

pub fn animated_segmented_bar(
    ui: &mut Ui,
    id_salt: &str,
    width: f32,
    labels: &[&str],
    selected: usize,
    palette: &crate::theme::ThemePalette,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    let h = 36.0_f32;
    let (bar_r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let rounding = h * 0.5;
    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            bar_r,
            &[crate::liquid_glass::GlassPrim::pill(bar_r)],
            0.0,
            false,
            0.0,
        );
        ui.painter().rect_filled(bar_r, rounding, Color32::from_rgba_unmultiplied(10, 14, 28, 66));
    } else {
        ui.painter().rect_filled(bar_r, rounding, Color32::from_white_alpha(10));
    }

    let pad = 3.0_f32;
    let inner = bar_r.shrink(pad);
    let seg_w = inner.width() / labels.len() as f32;
    let target_x = inner.min.x + selected as f32 * seg_w;
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let thumb_id = ui.id().with((id_salt, "thumb_x"));
    let cur_x = ui.ctx().data_mut(|d| d.get_temp::<f32>(thumb_id).unwrap_or(target_x));
    let thumb_x = cur_x + (target_x - cur_x) * (1.0 - (-16.0 * dt).exp());
    ui.ctx().data_mut(|d| d.insert_temp(thumb_id, thumb_x));
    let vel = (target_x - thumb_x).abs();
    if vel > 0.35 {
        ui.ctx().request_repaint();
    }
    let stretch = (vel / (seg_w * 0.65)).clamp(0.0, 1.0);
    let thumb_r = Rect::from_center_size(
        pos2(thumb_x + seg_w * 0.5, inner.center().y),
        vec2(seg_w + stretch * 8.0, inner.height() + stretch * 2.0),
    );

    if palette.is_liquid {
        crate::liquid_glass::paint_liquid_group(
            ui.painter(),
            thumb_r,
            &[crate::liquid_glass::GlassPrim::pill(thumb_r)],
            0.0,
            false,
            stretch * 0.65,
        );
    } else {
        ui.painter().rect_filled(thumb_r, thumb_r.height() * 0.5, with_alpha(palette.accent, 210));
    }

    let mut picked = None;
    for (idx, lbl) in labels.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(inner.min.x + idx as f32 * seg_w, inner.min.y), vec2(seg_w, inner.height()));
        let resp = ui.interact(sr, ui.id().with((id_salt, idx)), Sense::click());
        let is_sel = idx == selected;
        let tc = if is_sel {
            Color32::WHITE
        } else if resp.hovered() {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        ui.painter().text(sr.center(), egui::Align2::CENTER_CENTER, *lbl, egui::FontId::new(12.0, semibold()), tc);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !is_sel {
            picked = Some(idx);
        }
    }
    picked
}
