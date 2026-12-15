#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    TraySetVisible(bool),
    TrayQuit,
}

#[cfg(target_os = "android")]
mod android_stub {
    use super::PlatformEvent;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub struct PlatformIntegration;

    impl PlatformIntegration {
        pub fn new(_egui_ctx: &egui::Context, _hwnd_isize: Option<isize>, _logo_bytes: &[u8], _hidden_flag: Arc<AtomicBool>) -> Self {
            Self
        }

        pub fn poll_events(&self) -> Vec<PlatformEvent> {
            Vec::new()
        }

        pub fn sync_playback(
            &mut self,
            _title: Option<&str>,
            _artist: Option<&str>,
            _album: Option<&str>,
            _smtc_cover_url: Option<&str>,
            _rpc_cover_url: Option<&str>,
            _position_sec: f64,
            _duration_sec: f64,
            _is_playing: bool,
            _is_paused: bool,
            _discord_rpc_enabled: bool,
        ) {
        }
    }

    pub fn monitor_count() -> usize {
        1
    }

    pub fn move_window_to_next_monitor() -> bool {
        false
    }

    pub fn restore_and_focus_window() {}

    pub fn hide_main_window_to_tray() {}

    pub fn primary_monitor_width_px() -> f32 {
        0.0
    }

    pub fn current_window_monitor_rect_px() -> (f32, f32, f32) {
        (0.0, 0.0, 0.0)
    }

    pub fn configure_island_window(_title: &str, _phys_w: i32, _phys_h: i32, _corner_radius_px: i32) {}

    pub fn keep_island_topmost(_title: &str) {}
}

#[cfg(target_os = "android")]
pub use android_stub::{
    configure_island_window, current_window_monitor_rect_px, hide_main_window_to_tray,
    keep_island_topmost, monitor_count, move_window_to_next_monitor, primary_monitor_width_px,
    restore_and_focus_window, PlatformIntegration,
};

#[cfg(not(target_os = "android"))]
mod desktop {
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use super::PlatformEvent;

const DISCORD_APP_ID: &str = "1570631202283462757";

enum RpcMsg {
    Update {
        title: String,
        artist: String,
        album: String,
        cover_url: Option<String>,
        playing: bool,
        position_sec: f64,
        duration_sec: f64,
    },
    Clear,
    Disable,
}

pub struct PlatformIntegration {
    rx: Receiver<PlatformEvent>,
    controls: Option<MediaControls>,
    _tray: Option<TrayIcon>,
    rpc_tx: Sender<RpcMsg>,
    last_track_key: String,
    last_playing: Option<bool>,
    last_rpc_enabled: bool,
    last_pos_sync_sec: f64,
    last_sync_instant: std::time::Instant,
}

impl PlatformIntegration {
    pub fn new(egui_ctx: &egui::Context, hwnd_isize: Option<isize>, logo_bytes: &[u8], hidden_flag: Arc<AtomicBool>) -> Self {
        let (tx, rx) = mpsc::channel();
        let hwnd = hwnd_isize.map(|h| h as *mut std::ffi::c_void);

        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "uphold",
            display_name: "UPHOLD",
            hwnd,
        })
        .ok();

        if let Some(ref mut mc) = controls {
            let tx_mc = tx.clone();
            let wake_mc = egui_ctx.clone();
            let _ = mc.attach(move |ev| {
                let mapped = match ev {
                    MediaControlEvent::Play => Some(PlatformEvent::Play),
                    MediaControlEvent::Pause => Some(PlatformEvent::Pause),
                    MediaControlEvent::Toggle => Some(PlatformEvent::Toggle),
                    MediaControlEvent::Next => Some(PlatformEvent::Next),
                    MediaControlEvent::Previous => Some(PlatformEvent::Previous),
                    MediaControlEvent::Stop => Some(PlatformEvent::Stop),
                    _ => None,
                };
                if let Some(e) = mapped {
                    let _ = tx_mc.send(e);
                    wake_mc.request_repaint();
                }
            });
        }

        let (rpc_tx, rpc_rx) = mpsc::channel::<RpcMsg>();
        std::thread::spawn(move || discord_rpc_worker(rpc_rx));

        #[cfg(target_os = "linux")]
        let gtk_ready = gtk::init().is_ok();
        #[cfg(not(target_os = "linux"))]
        let gtk_ready = true;

        let tray_icon = if gtk_ready {
            let menu = Menu::new();
            let show_item = MenuItem::new("Show / Hide UPHOLD", true, None);
            let play_item = MenuItem::new("Play / Pause", true, None);
            let next_item = MenuItem::new("Next Track", true, None);
            let prev_item = MenuItem::new("Previous Track", true, None);
            let quit_item = MenuItem::new("Quit UPHOLD", true, None);

            let tray_show_id = show_item.id().0.clone();
            let tray_play_id = play_item.id().0.clone();
            let tray_next_id = next_item.id().0.clone();
            let tray_prev_id = prev_item.id().0.clone();
            let tray_quit_id = quit_item.id().0.clone();

            {
                let tx_menu = tx.clone();
                let wake_menu = egui_ctx.clone();
                let hidden_menu = Arc::clone(&hidden_flag);
                let rpc_menu = rpc_tx.clone();
                let s_id = tray_show_id.clone();
                let p_id = tray_play_id.clone();
                let n_id = tray_next_id.clone();
                let pr_id = tray_prev_id.clone();
                let q_id = tray_quit_id.clone();
                MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                    let id = &ev.id.0;
                    if id == &s_id {
                        toggle_window_visibility(hwnd_isize, &hidden_menu, &tx_menu, &wake_menu);
                    } else if id == &p_id {
                        let _ = tx_menu.send(PlatformEvent::Toggle);
                        wake_menu.request_repaint();
                    } else if id == &n_id {
                        let _ = tx_menu.send(PlatformEvent::Next);
                        wake_menu.request_repaint();
                    } else if id == &pr_id {
                        let _ = tx_menu.send(PlatformEvent::Previous);
                        wake_menu.request_repaint();
                    } else if id == &q_id {
                        let _ = rpc_menu.send(RpcMsg::Clear);
                        let _ = tx_menu.send(PlatformEvent::TrayQuit);
                        std::process::exit(0);
                    }
                }));
            }

            {
                let tx_tray = tx.clone();
                let wake_tray = egui_ctx.clone();
                let hidden_tray = Arc::clone(&hidden_flag);
                TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        toggle_window_visibility(hwnd_isize, &hidden_tray, &tx_tray, &wake_tray);
                    }
                }));
            }

            let _ = menu.append(&show_item);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&play_item);
            let _ = menu.append(&prev_item);
            let _ = menu.append(&next_item);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&quit_item);

            load_tray_icon(logo_bytes).and_then(|icon| {
                TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_tooltip("UPHOLD")
                    .with_icon(icon)
                    .build()
                    .ok()
            })
        } else {
            None
        };

        Self {
            rx,
            controls,
            _tray: tray_icon,
            rpc_tx,
            last_track_key: String::new(),
            last_playing: None,
            last_rpc_enabled: true,
            last_pos_sync_sec: 0.0,
            last_sync_instant: std::time::Instant::now(),
        }
    }

    pub fn poll_events(&self) -> Vec<PlatformEvent> {
        #[cfg(target_os = "linux")]
        {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
        }
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    pub fn sync_playback(
        &mut self,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        smtc_cover_url: Option<&str>,
        rpc_cover_url: Option<&str>,
        position_sec: f64,
        duration_sec: f64,
        is_playing: bool,
        is_paused: bool,
        discord_rpc_enabled: bool,
    ) {
        let track_key = format!(
            "{}|{}|{}|{}|{}",
            title.unwrap_or(""),
            artist.unwrap_or(""),
            album.unwrap_or(""),
            smtc_cover_url.unwrap_or(""),
            rpc_cover_url.unwrap_or("")
        );
        let elapsed_since_sync = self.last_sync_instant.elapsed().as_secs_f64();
        let expected_pos = if is_playing {
            self.last_pos_sync_sec + elapsed_since_sync
        } else {
            self.last_pos_sync_sec
        };
        let seeked = is_playing && (position_sec - expected_pos).abs() > 2.5;
        let state_changed = self.last_playing != Some(is_playing)
            || self.last_track_key != track_key
            || self.last_rpc_enabled != discord_rpc_enabled
            || seeked;

        if !state_changed {
            return;
        }

        self.last_playing = Some(is_playing);
        self.last_track_key = track_key;
        self.last_rpc_enabled = discord_rpc_enabled;
        self.last_pos_sync_sec = position_sec;
        self.last_sync_instant = std::time::Instant::now();

        if let Some(ref mut mc) = self.controls {
            if let Some(t) = title {
                let dur = (duration_sec > 0.0).then(|| std::time::Duration::from_secs_f64(duration_sec));
                let pos = Some(souvlaki::MediaPosition(std::time::Duration::from_secs_f64(position_sec.max(0.0))));
                let _ = mc.set_metadata(MediaMetadata {
                    title: Some(t),
                    artist,
                    album,
                    cover_url: smtc_cover_url.or(rpc_cover_url),
                    duration: dur,
                });
                let playback = if is_playing {
                    MediaPlayback::Playing { progress: pos }
                } else if is_paused {
                    MediaPlayback::Paused { progress: pos }
                } else {
                    MediaPlayback::Stopped
                };
                let _ = mc.set_playback(playback);
            } else {
                let _ = mc.set_playback(MediaPlayback::Stopped);
            }
        }

        if !discord_rpc_enabled {
            let _ = self.rpc_tx.send(RpcMsg::Disable);
        } else if let Some(t) = title {
            let _ = self.rpc_tx.send(RpcMsg::Update {
                title: t.to_string(),
                artist: artist.unwrap_or("Unknown Artist").to_string(),
                album: album.unwrap_or("").to_string(),
                cover_url: rpc_cover_url.map(|s| s.to_string()),
                playing: is_playing,
                position_sec,
                duration_sec,
            });
        } else {
            let _ = self.rpc_tx.send(RpcMsg::Clear);
        }
    }
}

fn load_tray_icon(logo_bytes: &[u8]) -> Option<tray_icon::Icon> {
    let img = image::load_from_memory(logo_bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn normalize_rpc_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => {
                if ch.is_alphanumeric() || ch.is_whitespace() {
                    for lc in ch.to_lowercase() {
                        out.push(lc);
                    }
                } else {
                    out.push(' ');
                }
            }
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn token_overlap_score(needle: &str, haystack: &str) -> usize {
    if needle.is_empty() || haystack.is_empty() {
        return 0;
    }
    if needle == haystack {
        return 100;
    }
    if haystack.contains(needle) || needle.contains(haystack) {
        return 60;
    }
    let h_tokens: Vec<&str> = haystack.split_whitespace().collect();
    let n_tokens: Vec<&str> = needle.split_whitespace().collect();
    let matched = n_tokens.iter().filter(|t| h_tokens.contains(t)).count();
    (matched * 40) / n_tokens.len().max(1)
}

fn lookup_itunes_cover(title: &str, artist: &str, album: &str) -> Option<String> {
    let norm_t = title.replace('_', " ");
    let norm_a = artist.replace('_', " ");
    let clean_title = normalize_rpc_text(&norm_t);
    let clean_artist = if norm_a.eq_ignore_ascii_case("Unknown Artist") {
        String::new()
    } else {
        normalize_rpc_text(&norm_a)
    };
    let clean_album = normalize_rpc_text(album);
    let query = format!("{} {}", clean_artist, clean_title).trim().to_string();
    if query.is_empty() {
        return None;
    }
    if let Ok(resp) = ureq::get("https://itunes.apple.com/search")
        .timeout(std::time::Duration::from_secs(4))
        .query("term", &query)
        .query("entity", "song")
        .query("limit", "6")
        .call()
    {
        if let Ok(json) = resp.into_json::<serde_json::Value>() {
            if let Some(results) = json["results"].as_array() {
                let mut best_url: Option<String> = None;
                let mut best_score = 0usize;
                for item in results {
                    let Some(art) = item["artworkUrl100"].as_str() else { continue; };
                    let r_title = normalize_rpc_text(item["trackName"].as_str().unwrap_or(""));
                    let r_artist = normalize_rpc_text(item["artistName"].as_str().unwrap_or(""));
                    let r_album = normalize_rpc_text(item["collectionName"].as_str().unwrap_or(""));
                    let title_score = token_overlap_score(&clean_title, &r_title);
                    let artist_score = if clean_artist.is_empty() { 20 } else { token_overlap_score(&clean_artist, &r_artist) };
                    let album_score = if clean_album.is_empty() { 0 } else { token_overlap_score(&clean_album, &r_album) / 2 };
                    if title_score < 25 || (!clean_artist.is_empty() && artist_score < 20) {
                        continue;
                    }
                    let total = title_score + artist_score + album_score;
                    if total > best_score {
                        best_score = total;
                        best_url = Some(art.replace("100x100bb", "600x600bb"));
                    }
                }
                if best_url.is_some() {
                    return best_url;
                }
            }
        }
    }
    if let Ok(resp) = ureq::get("https://api.deezer.com/search")
        .timeout(std::time::Duration::from_secs(4))
        .query("q", &query)
        .query("limit", "5")
        .call()
    {
        if let Ok(json) = resp.into_json::<serde_json::Value>() {
            if let Some(data) = json["data"].as_array() {
                let mut best_url: Option<String> = None;
                let mut best_score = 0usize;
                for item in data {
                    let Some(art) = item["album"]["cover_xl"].as_str().or_else(|| item["album"]["cover_big"].as_str()) else { continue; };
                    let r_title = normalize_rpc_text(item["title"].as_str().unwrap_or(""));
                    let r_artist = normalize_rpc_text(item["artist"]["name"].as_str().unwrap_or(""));
                    let r_album = normalize_rpc_text(item["album"]["title"].as_str().unwrap_or(""));
                    let title_score = token_overlap_score(&clean_title, &r_title);
                    let artist_score = if clean_artist.is_empty() { 20 } else { token_overlap_score(&clean_artist, &r_artist) };
                    let album_score = if clean_album.is_empty() { 0 } else { token_overlap_score(&clean_album, &r_album) / 2 };
                    if title_score < 20 {
                        continue;
                    }
                    let total = title_score + artist_score + album_score;
                    if total > best_score {
                        best_score = total;
                        best_url = Some(art.to_string());
                    }
                }
                if best_url.is_some() {
                    return best_url;
                }
            }
        }
    }
    None
}

fn discord_rpc_worker(rx: Receiver<RpcMsg>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut connected = false;
    let mut art_cache: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();

    while let Ok(mut msg) = rx.recv() {
        for newer in rx.try_iter() {
            msg = newer;
        }
        match msg {
            RpcMsg::Disable => {
                if connected {
                    if let Some(ref mut c) = client {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                    connected = false;
                }
            }
            RpcMsg::Clear => {
                if connected {
                    if let Some(ref mut c) = client {
                        let _ = c.clear_activity();
                    }
                }
            }
            RpcMsg::Update {
                title,
                artist,
                album,
                cover_url,
                playing,
                position_sec,
                duration_sec,
            } => {
                if client.is_none() {
                    client = DiscordIpcClient::new(DISCORD_APP_ID).ok();
                }
                let mut drop_client = false;
                if let Some(ref mut c) = client {
                    if !connected {
                        if c.connect().is_ok() {
                            connected = true;
                        } else {
                            let _ = c.close();
                            drop_client = true;
                        }
                    }
                    if connected {
                        let state_text = if playing {
                            format!("by {}", artist)
                        } else {
                            format!("by {} (Paused)", artist)
                        };
                        let normalized_cover = cover_url.and_then(|u| {
                            if u.starts_with("https://") {
                                Some(u)
                            } else if u.starts_with("http://") {
                                Some(format!("https://{}", &u["http://".len()..]))
                            } else {
                                None
                            }
                        });
                        let resolved_cover = normalized_cover.or_else(|| {
                            let key = format!("{}|{}|{}", artist, title, album);
                            art_cache
                                .entry(key)
                                .or_insert_with(|| lookup_itunes_cover(&title, &artist, &album))
                                .clone()
                        });
                        let mut payload = activity::Activity::new()
                            .activity_type(activity::ActivityType::Listening)
                            .details(&title)
                            .state(&state_text)
                            .buttons(vec![activity::Button::new("Get UPHOLD", "https://upld.top")]);
                        if playing && duration_sec > 0.0 {
                            let now_sec = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs() as i64;
                            let start_ts = now_sec - (position_sec.max(0.0) as i64);
                            let end_ts = start_ts + (duration_sec.max(1.0) as i64);
                            payload = payload.timestamps(activity::Timestamps::new().start(start_ts).end(end_ts));
                        }
                        let album_label = (!album.trim().is_empty())
                            .then(|| format!("in {}", album.trim()));
                        let mut assets = activity::Assets::new();
                        let mut has_assets = false;
                        if let Some(ref url) = resolved_cover {
                            assets = assets.large_image(url);
                            has_assets = true;
                        }
                        if let Some(ref label) = album_label {
                            assets = assets.large_text(label);
                            has_assets = true;
                        }
                        if has_assets {
                            payload = payload.assets(assets);
                        }
                        if c.set_activity(payload).is_err() {
                            let _ = c.close();
                            drop_client = true;
                            connected = false;
                        }
                    }
                }
                if drop_client {
                    client = None;
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub fn monitor_count() -> usize {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    static CACHE: OnceLock<Mutex<(Instant, usize)>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(10), 1)));
    if let Ok(mut g) = lock.lock() {
        if g.0.elapsed() < Duration::from_secs(2) {
            return g.1;
        }
        extern "system" {
            fn EnumDisplayMonitors(
                hdc: isize,
                lprc_clip: *const core::ffi::c_void,
                lpfn_enum: unsafe extern "system" fn(isize, isize, *mut core::ffi::c_void, isize) -> i32,
                dw_data: isize,
            ) -> i32;
        }
        unsafe extern "system" fn count_proc(_hmon: isize, _hdc: isize, _lprc: *mut core::ffi::c_void, data: isize) -> i32 {
            let cnt = &mut *(data as *mut usize);
            *cnt += 1;
            1
        }
        let mut cnt = 0usize;
        unsafe {
            EnumDisplayMonitors(0, std::ptr::null(), count_proc, &mut cnt as *mut usize as isize);
        }
        let n = cnt.max(1);
        *g = (Instant::now(), n);
        return n;
    }
    1
}

#[cfg(not(target_os = "windows"))]
pub fn monitor_count() -> usize {
    1
}

#[cfg(target_os = "windows")]
pub fn move_window_to_next_monitor() -> bool {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    extern "system" {
        fn GetActiveWindow() -> isize;
        fn GetForegroundWindow() -> isize;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn EnumDisplayMonitors(
            hdc: isize,
            lprc_clip: *const Rect,
            lpfn_enum: unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
            dw_data: isize,
        ) -> i32;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
    }

    unsafe extern "system" fn enum_proc(hmon: isize, _hdc: isize, _rect: *mut Rect, data: isize) -> i32 {
        let list = &mut *(data as *mut Vec<Rect>);
        let mut mi = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect { left: 0, top: 0, right: 0, bottom: 0 },
            rc_work: Rect { left: 0, top: 0, right: 0, bottom: 0 },
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            list.push(mi.rc_work);
        }
        1
    }

    unsafe {
        let mut hwnd = GetActiveWindow();
        if hwnd == 0 {
            hwnd = GetForegroundWindow();
        }
        if hwnd == 0 {
            return false;
        }

        let mut monitors: Vec<Rect> = Vec::new();
        EnumDisplayMonitors(0, std::ptr::null(), enum_proc, &mut monitors as *mut Vec<Rect> as isize);
        if monitors.len() <= 1 {
            return false;
        }

        monitors.sort_by_key(|r| (r.left, r.top));

        let mut wr = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut wr) == 0 {
            return false;
        }
        let cx = (wr.left + wr.right) / 2;
        let cy = (wr.top + wr.bottom) / 2;

        let cur_idx = monitors
            .iter()
            .position(|m| cx >= m.left && cx < m.right && cy >= m.top && cy < m.bottom)
            .unwrap_or(0);
        let next = monitors[(cur_idx + 1) % monitors.len()];

        let cur_w = (wr.right - wr.left).max(320);
        let cur_h = (wr.bottom - wr.top).max(240);
        let max_w = (next.right - next.left).max(320);
        let max_h = (next.bottom - next.top).max(240);
        let w = cur_w.min(max_w);
        let h = cur_h.min(max_h);
        let x = next.left + (max_w - w) / 2;
        let y = next.top + (max_h - h) / 2;

        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) != 0
    }
}

#[cfg(not(target_os = "windows"))]
pub fn move_window_to_next_monitor() -> bool {
    false
}

#[cfg(target_os = "windows")]
static SAVED_MAIN_RECT: std::sync::Mutex<Option<(i32, i32, i32, i32)>> = std::sync::Mutex::new(None);

#[cfg(target_os = "windows")]
fn set_win32_window_visible(hwnd_isize: Option<isize>, visible: bool) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    unsafe {
        let hwnd = hwnd_isize.unwrap_or_else(|| {
            let title: Vec<u16> = "UPHOLD\0".encode_utf16().collect();
            FindWindowW(std::ptr::null(), title.as_ptr())
        });
        if hwnd != 0 {
            if visible {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let next_ex = (ex & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW;
                if next_ex != ex {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
                }
                if let Ok(mut guard) = SAVED_MAIN_RECT.lock() {
                    if let Some((x, y, w, h)) = guard.take() {
                        SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);
                    }
                }
                ShowWindow(hwnd, 9);
                SetForegroundWindow(hwnd);
            } else {
                let mut r = Rect { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(hwnd, &mut r) != 0 && r.left > -10000 && r.top > -10000 {
                    let w = (r.right - r.left).max(680);
                    let h = (r.bottom - r.top).max(480);
                    if let Ok(mut guard) = SAVED_MAIN_RECT.lock() {
                        *guard = Some((r.left, r.top, w, h));
                    }
                }
                ShowWindow(hwnd, 0);
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let next_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
                if next_ex != ex {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn set_win32_window_visible(_hwnd_isize: Option<isize>, _visible: bool) {}

fn toggle_window_visibility(
    hwnd_isize: Option<isize>,
    hidden_flag: &AtomicBool,
    tx: &Sender<PlatformEvent>,
    wake: &egui::Context,
) {
    let now_hidden = !hidden_flag.load(Ordering::Relaxed);
    hidden_flag.store(now_hidden, Ordering::Relaxed);
    set_win32_window_visible(hwnd_isize, !now_hidden);
    let _ = tx.send(PlatformEvent::TraySetVisible(!now_hidden));
    wake.request_repaint();
}

#[cfg(target_os = "windows")]
pub fn restore_and_focus_window() {
    set_win32_window_visible(None, true);
}

#[cfg(not(target_os = "windows"))]
pub fn restore_and_focus_window() {}

#[cfg(target_os = "windows")]
pub fn hide_main_window_to_tray() {
    set_win32_window_visible(None, false);
}

#[cfg(not(target_os = "windows"))]
pub fn hide_main_window_to_tray() {}

#[cfg(target_os = "windows")]
pub fn primary_monitor_width_px() -> f32 {
    extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
    }
    unsafe {
        let w = GetSystemMetrics(0);
        if w > 0 { w as f32 } else { 0.0 }
    }
}

#[cfg(target_os = "windows")]
pub fn current_window_monitor_rect_px() -> (f32, f32, f32) {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MonitorInfo) -> i32;
    }
    let title: Vec<u16> = "UPHOLD".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd != 0 {
            let hmon = MonitorFromWindow(hwnd, 2);
            if hmon != 0 {
                let mut mi = MonitorInfo {
                    cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                    rc_monitor: Rect { left: 0, top: 0, right: 0, bottom: 0 },
                    rc_work: Rect { left: 0, top: 0, right: 0, bottom: 0 },
                    dw_flags: 0,
                };
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let w = (mi.rc_monitor.right - mi.rc_monitor.left) as f32;
                    if w > 100.0 {
                        return (mi.rc_monitor.left as f32, mi.rc_monitor.top as f32, w);
                    }
                }
            }
        }
    }
    let w = primary_monitor_width_px();
    (0.0, 0.0, w)
}

#[cfg(not(target_os = "windows"))]
pub fn current_window_monitor_rect_px() -> (f32, f32, f32) {
    (0.0, 0.0, 0.0)
}

#[cfg(not(target_os = "windows"))]
pub fn primary_monitor_width_px() -> f32 {
    0.0
}

#[cfg(target_os = "windows")]
pub fn configure_island_window(title: &str, phys_w: i32, phys_h: i32, corner_radius_px: i32) {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn SetWindowRgn(hwnd: isize, hrgn: isize, redraw: i32) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    const GWL_STYLE: i32 = -16;
    const GWLP_HWNDPARENT: i32 = -8;
    const GWL_EXSTYLE: i32 = -20;
    const WS_POPUP: isize = 0x8000_0000_u32 as isize;
    const WS_CAPTION: isize = 0x00C0_0000;
    const WS_THICKFRAME: isize = 0x0004_0000;
    const WS_MINIMIZEBOX: isize = 0x0002_0000;
    const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    const WS_SYSMENU: isize = 0x0008_0000;
    const WS_BORDER: isize = 0x0080_0000;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const HWND_TOPMOST: isize = -1;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd != 0 {
            if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
            }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let strip = WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU | WS_BORDER;
            let next_style = (style & !strip) | WS_POPUP;
            if next_style != style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
            }
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
            if next_ex != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
            }
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            if phys_w > 4 && phys_h > 4 {
                let diam = (corner_radius_px * 2).clamp(2, phys_h);
                let rgn = CreateRoundRectRgn(0, 0, phys_w + 1, phys_h + 1, diam, diam);
                if rgn != 0 {
                    if SetWindowRgn(hwnd, rgn, 1) == 0 {
                        DeleteObject(rgn);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn configure_island_window(_title: &str, _phys_w: i32, _phys_h: i32, _corner_radius_px: i32) {}

#[cfg(target_os = "windows")]
pub fn keep_island_topmost(title: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    const HWND_TOPMOST: isize = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd != 0 {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn keep_island_topmost(_title: &str) {}
}

#[cfg(not(target_os = "android"))]
pub use desktop::{
    configure_island_window, current_window_monitor_rect_px, hide_main_window_to_tray,
    keep_island_topmost, monitor_count, move_window_to_next_monitor, primary_monitor_width_px,
    restore_and_focus_window, PlatformIntegration,
};
