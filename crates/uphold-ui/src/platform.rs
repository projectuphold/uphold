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
    use eframe::CreationContext;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub struct PlatformIntegration;

    impl PlatformIntegration {
        pub fn new(_cc: &CreationContext<'_>, _logo_bytes: &[u8], _hidden_flag: Arc<AtomicBool>) -> Self {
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
            _cover_url: Option<&str>,
            _position_sec: f64,
            _duration_sec: f64,
            _is_playing: bool,
            _is_paused: bool,
            _discord_rpc_enabled: bool,
        ) {
        }
    }

    pub fn move_window_to_next_monitor() -> bool {
        false
    }

    pub fn restore_and_focus_window() {}
}

#[cfg(target_os = "android")]
pub use android_stub::{move_window_to_next_monitor, restore_and_focus_window, PlatformIntegration};

#[cfg(not(target_os = "android"))]
mod desktop {
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use eframe::CreationContext;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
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
    pub fn new(cc: &CreationContext<'_>, logo_bytes: &[u8], hidden_flag: Arc<AtomicBool>) -> Self {
        let (tx, rx) = mpsc::channel();

        let hwnd_isize = cc
            .window_handle()
            .ok()
            .and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                _ => None,
            });
        let hwnd = hwnd_isize.map(|h| h as *mut std::ffi::c_void);

        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "uphold",
            display_name: "UPHOLD",
            hwnd,
        })
        .ok();

        if let Some(ref mut mc) = controls {
            let tx_mc = tx.clone();
            let wake_mc = cc.egui_ctx.clone();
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
                let wake_menu = cc.egui_ctx.clone();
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
                let wake_tray = cc.egui_ctx.clone();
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
        cover_url: Option<&str>,
        position_sec: f64,
        duration_sec: f64,
        is_playing: bool,
        is_paused: bool,
        discord_rpc_enabled: bool,
    ) {
        let track_key = format!(
            "{}|{}|{}",
            title.unwrap_or(""),
            artist.unwrap_or(""),
            cover_url.unwrap_or("")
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
                    cover_url,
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
                cover_url: cover_url.map(|s| s.to_string()),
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

fn lookup_itunes_cover(title: &str, artist: &str) -> Option<String> {
    let query = format!("{} {}", artist, title).trim().to_string();
    if query.is_empty() {
        return None;
    }
    let resp = ureq::get("https://itunes.apple.com/search")
        .timeout(std::time::Duration::from_secs(4))
        .query("term", &query)
        .query("entity", "song")
        .query("limit", "1")
        .call()
        .ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let url = json["results"]
        .as_array()?
        .first()?["artworkUrl100"]
        .as_str()?;
    Some(url.replace("100x100bb", "600x600bb"))
}

fn discord_rpc_worker(rx: Receiver<RpcMsg>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut connected = false;
    let mut art_cache: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();

    while let Ok(msg) = rx.recv() {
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
                        let resolved_cover = cover_url
                            .filter(|u| u.starts_with("https://"))
                            .or_else(|| {
                                let key = format!("{}|{}", artist, title);
                                art_cache
                                    .entry(key)
                                    .or_insert_with(|| lookup_itunes_cover(&title, &artist))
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
                        if let Some(ref url) = resolved_cover {
                            let mut assets = activity::Assets::new().large_image(url);
                            if !album.is_empty() {
                                assets = assets.large_text(&album);
                            }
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
fn set_win32_window_visible(hwnd_isize: Option<isize>, visible: bool) {
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }
    unsafe {
        let hwnd = hwnd_isize.unwrap_or_else(|| {
            let title: Vec<u16> = "UPHOLD\0".encode_utf16().collect();
            FindWindowW(std::ptr::null(), title.as_ptr())
        });
        if hwnd != 0 {
            if visible {
                ShowWindow(hwnd, 9);
                SetForegroundWindow(hwnd);
            } else {
                ShowWindow(hwnd, 0);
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
}

#[cfg(not(target_os = "android"))]
pub use desktop::{move_window_to_next_monitor, restore_and_focus_window, PlatformIntegration};
