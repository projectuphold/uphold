pub mod cast;
pub mod components;
pub mod covers;
pub mod discovery;
pub mod feature_widgets;
pub mod firebase;
pub mod i18n;
pub mod liquid_glass;
pub mod listen_sync;
pub mod apple_motion;
pub mod mobile;
pub mod music_video;
pub mod platform;
pub mod theme;
pub mod updater;
pub mod views;
pub mod widgets;
pub mod yt_signin;

use egui::{self, Color32, Vec2};
use log::info;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use uphold_audio::AudioEngine;
use uphold_core::config::AppConfig;
use uphold_core::models::{Album, Artist, LyricsData, Playlist, Track};
use uphold_db::Database;
use uphold_metadata::MetadataScanner;
use uphold_transfer::TransferSession;
use uphold_ytdlp::YtDlpService;

use components::player_bar::{render_apple_top_player_bar, render_player_bar};
use components::queue_drawer::{render_audio_fx_window, render_queue_drawer, SleepTimerMode};
use components::sidebar::{render_sidebar, NavView};
use platform::{PlatformEvent, PlatformIntegration};
use covers::CoverManager;
use theme::ThemePalette;
use views::album::render_album_view;
use views::artist::{collect_library_artists, render_artist_detail_view, render_artists_directory_view};
use views::explore::render_explore_view;
use views::fullscreen::{render_fullscreen_view, FullscreenMode};
use views::home::render_home_view;
use views::library::render_library_view;
use views::search::{render_search_view, SearchTab};
use views::settings::render_settings_view;
use views::setup_modal::render_setup_modal;
use views::transfer::render_transfer_view;

pub enum AsyncPlaybackMsg {
    ChunkedStreamReady {
        track_id: String,
        stream: uphold_audio::chunked::ChunkedAudioStream,
        dl_state: std::sync::Arc<uphold_audio::chunked::ChunkedDownloadState>,
    },
    ChunkedM4aStreamReady {
        track_id: String,
        stream: uphold_audio::chunked::ChunkedAudioStream,
        dl_state: std::sync::Arc<uphold_audio::chunked::ChunkedDownloadState>,
    },
    ListenRoomJoined(Result<firebase::ListenRoomState, String>),
    ListenRoomEvent {
        event: String,
        room: firebase::ListenRoomState,
    },
    ListenRoomEnded(String),
    ListenRoomStatus(String),
    AudioReady { track_id: String, path: PathBuf },
    OfflineDownloadReady { track_id: String, title: String, silent: bool },
    LyricsReady { track_id: String, lyrics: LyricsData },
    CacheStatsReady(u64, u64, std::collections::HashSet<String>),
    LyricCandidatesReady {
        track_id: String,
        candidates: Vec<uphold_metadata::LrcCandidate>,
    },
    AudioCandidatesReady {
        track_id: String,
        candidates: Vec<uphold_ytdlp::AudioSourceCandidate>,
    },
    DownloadFailed { track_id: String, error: String },
    ArtistProfileReady(Artist),
    AlbumTracksReady(Vec<Track>),
    SearchReady {
        seq: u64,
        query: String,
        result: uphold_ytdlp::YtDlpSearchResult,
    },
    AiSuggestionsReady(Result<Vec<firebase::AiSuggestion>, String>),
    AuthReady {
        result: Result<firebase::FirebaseSession, String>,
        is_signup: bool,
        session_path: PathBuf,
    },
    PasswordChanged {
        result: Result<firebase::FirebaseSession, String>,
        session_path: PathBuf,
    },
    ProfileReady {
        session: firebase::FirebaseSession,
        session_path: PathBuf,
    },
    CloudSyncReady {
        snapshot: Option<firebase::FullCloudSnapshot>,
        force_apply_settings: bool,
        status: String,
    },
    LocalScanReady(Vec<Track>),
    EncoreReportReady(uphold_db::encore::EncoreReport),
    PreloadProgress {
        playlist_title: String,
        done: usize,
        total: usize,
    },
    UpdateAvailable {
        version: String,
        download_url: String,
        notes: Option<String>,
    },
    DiscoveryReady(discovery::DiscoveryFeed),
}

pub struct UpholdApp {
    config: AppConfig,
    config_path: PathBuf,
    db: Database,
    audio: AudioEngine,
    ytdlp: YtDlpService,
    current_view: NavView,
    search_query: String,
    search_tab: SearchTab,
    search_results_tracks: Vec<Track>,
    search_results_artists: Vec<Artist>,
    search_results_albums: Vec<Album>,
    search_loading: bool,
    search_seq: u64,
    active_artist: Option<Artist>,
    artist_loading: bool,
    artist_back_view: NavView,
    active_album: Option<Album>,
    album_loading: bool,
    album_back_view: NavView,
    library_tracks: Vec<Track>,
    recently_played: Vec<Track>,
    playlists: Vec<Playlist>,
    transfer_session: Option<TransferSession>,
    transfer_url: String,
    is_transfer_fetching: bool,
    transfer_status_message: Option<String>,
    lyrics: LyricsData,
    is_fullscreen: bool,
    prev_fullscreen: bool,
    fullscreen_mode: FullscreenMode,
    pending_monitor_swap: u8,
    pending_re_fullscreen: bool,
    playback_tx: Sender<AsyncPlaybackMsg>,
    playback_rx: Receiver<AsyncPlaybackMsg>,
    is_mini_player: bool,
    prev_mini_player: bool,
    mini_topmost_frames: u8,
    mini_last_interaction_at: f64,
    mini_actively_interacting: bool,
    show_glass_lab: bool,
    dynamic_island: std::sync::Arc<parking_lot::Mutex<components::dynamic_island::IslandDeferredShared>>,
    volume_save_dirty_since: Option<std::time::Instant>,
    encore_export_rect: Option<egui::Rect>,
    encore_export_awaiting_shot: bool,
    show_lyrics_drawer: bool,
    show_queue_drawer: bool,
    show_audio_fx: bool,
    sleep_timer: SleepTimerMode,
    platform: PlatformIntegration,
    hidden_to_tray: bool,
    bg_hidden_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    allow_close: bool,
    selected_playlist_id: Option<String>,
    firebase_session: Option<firebase::FirebaseSession>,
    auth_username: String,
    auth_email: String,
    auth_password: String,
    auth_status: Option<String>,
    pending_guest_sync: bool,
    ai_suggestions: Vec<firebase::AiSuggestion>,
    ai_status: Option<String>,
    discovery_feed: discovery::DiscoveryFeed,
    last_discovery_sig: String,
    discovery_in_flight: bool,
    preloading_ids: std::collections::HashSet<String>,
    show_setup_guide: bool,
    show_create_playlist_modal: bool,
    covers: CoverManager,
    loading_progress: f32,
    loading_stage: Option<&'static str>,
    loading_covers_queued: bool,
    last_cover_scan: std::time::Instant,
    last_pixel_font: bool,
    last_simple_mode: bool,
    last_resource_limits: (u32, u32, bool),
    last_style_key: (
        uphold_core::models::ThemeMode,
        String,
        String,
        String,
        String,
        String,
        bool,
        bool,
        bool,
    ),
    last_cache_policy: (bool, u32),
    cached_local_tracks: Vec<Track>,
    cached_liked_count: usize,
    liked_track_ids: std::collections::HashSet<String>,
    cached_track_ids: std::sync::Arc<std::collections::HashSet<String>>,
    gapless_prewarm_id: Option<String>,
    cast: cast::CastManager,
    cast_modal_open: bool,
    listen_together: feature_widgets::ListenTogetherUiState,
    music_video: music_video::MusicVideoPlayer,
    apple_motion: apple_motion::AppleMotionManager,
    pending_startup_playlist: Option<(String, bool, bool)>,
    cached_local_count: usize,
    #[allow(dead_code)]
    last_bridge_push: std::time::Instant,
    last_frame_at: std::time::Instant,
    interval_tracker: PlaybackIntervalTracker,
    active_playlist_source: Option<(String, String)>,
    last_cloud_sync: std::time::Instant,
    settings_sync_dirty_since: Option<std::time::Instant>,
    home_embedded_warmed: bool,
    preload_toast: Option<(String, usize, usize, std::time::Instant)>,
    action_toast: Option<(String, bool, std::time::Instant)>,
    available_update: Option<(String, String, Option<String>)>,
    update_state: std::sync::Arc<std::sync::Mutex<updater::UpdateState>>,
    show_updated_modal: bool,
    show_updated_whats_new: bool,
    pending_crash_report: Option<String>,
    cache_stats: (u64, u64),
    cache_status: Option<String>,
    diagnostics_status: Option<String>,
    lyric_offset_sec: f64,
    last_saved_lyric_offset: f64,
    last_observed_track_id: Option<String>,
    lyric_picker_open: bool,
    lyric_picker_loading: bool,
    lyric_candidates: Vec<uphold_metadata::LrcCandidate>,
    #[allow(dead_code)]
    pending_lrc_android_pick: bool,
    audio_picker_track: Option<Track>,
    audio_picker_loading: bool,
    audio_candidates: Vec<uphold_ytdlp::AudioSourceCandidate>,
    cached_stats: uphold_db::ListeningStats,
    last_stats_refresh: std::time::Instant,
    encore_report: Option<uphold_db::encore::EncoreReport>,
    encore_report_year: Option<i32>,
    encore_loading: bool,
    mobile_lib_section: mobile::LibrarySection,
    mobile_settings_page: mobile::MobileSettingsPage,
    mobile_back_view: NavView,
    last_frame_instant: Option<std::time::Instant>,
    passive_throttle: bool,
    window_focused: bool,
    fps_ema: f32,
    ms_ema: f32,
}

static BG_SUPERVISOR_CTX: std::sync::OnceLock<std::sync::Mutex<Option<egui::Context>>> = std::sync::OnceLock::new();
static BG_SUPERVISOR_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn ensure_headless_background_audio(data_dir: PathBuf) {
    if BG_SUPERVISOR_STARTED.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let _ = std::fs::create_dir_all(&data_dir);
    let config_path = data_dir.join("config.toml");
    let config = AppConfig::load_or_create(&config_path).unwrap_or_default();
    uphold_core::content_filter::set_censor_enabled(config.playback.censor_bad_words);
    let db = Database::open(&config.storage.database_path)
        .unwrap_or_else(|_| Database::in_memory().unwrap());
    let library_tracks = db.get_all_tracks().unwrap_or_default();
    let playlists = db.get_playlists().unwrap_or_default();
    let audio = AudioEngine::shared();
    audio.set_volume(config.playback.default_volume);
    audio.set_crossfade_seconds(config.playback.crossfade_seconds);
    audio.set_mono_audio(config.playback.mono_audio);
    audio.set_pause_on_mute(config.playback.pause_on_mute);
    audio.set_speed(config.playback.default_speed);
    audio.set_reverb(config.playback.reverb_preset, config.playback.reverb_mix);
    let initial_lyrics = library_tracks
        .first()
        .map(|first| MetadataScanner::get_sample_lyrics_for_track(&first.title, &first.artist))
        .unwrap_or_default();
    init_shared_media_state(
        &library_tracks,
        &playlists,
        &initial_lyrics,
        library_tracks.first().map(|t| t.id.as_str()).unwrap_or(""),
        &config.storage.artwork_dir,
    );
    sync_shared_catalog(&library_tracks, &playlists);
    start_background_supervisor(&config, audio, None);
}

fn start_background_supervisor(
    config: &AppConfig,
    audio: AudioEngine,
    initial_ctx: Option<egui::Context>,
) {
    let slot = BG_SUPERVISOR_CTX.get_or_init(|| std::sync::Mutex::new(None));
    if let Some(ctx) = initial_ctx {
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(ctx);
        }
    }
    if BG_SUPERVISOR_STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let bg_audio = audio;
    let bg_ytdlp_bin = resolve_bin_tool(&config.advanced.yt_dlp_path, "yt-dlp");
    let bg_cache_dir = config.storage.cache_dir.clone();
    let bg_quality = config.playback.audio_quality;
    let bg_lossless = config.advanced.lossless_api_url.clone();
    let bg_prev_3s = config.playback.prev_restarts_after_3s;
    let bg_provider = config.playback.lyrics_provider;
    std::thread::spawn(move || {
        let resolve_and_play = |track: &Track| {
            bg_audio.prepare_buffering(track.clone());
            let t_title = track.title.clone();
            let t_artist = track.artist.clone();
            let t_album = track.album.clone();
            let t_dur = track.duration;
            let t_id = track.id.clone();
            let prov = bg_provider;
            std::thread::spawn(move || {
                if let Some(real_lyrics) = MetadataScanner::fetch_lyrics_with_provider(
                    &t_title,
                    &t_artist,
                    t_album.as_deref(),
                    Some(t_dur),
                    prov,
                ) {
                    update_shared_lyrics(&t_id, real_lyrics);
                }
            });
            if let Some(ref p) = track.local_path {
                let pb = PathBuf::from(p);
                if pb.exists() {
                    let _ = bg_audio.play_file(&pb);
                    return;
                }
            }
            let service = YtDlpService::new(&bg_ytdlp_bin, &bg_cache_dir);
            if let Some(cached) = service.get_cached_path(&track.id) {
                let _ = bg_audio.play_file(&cached);
                return;
            }
            let lossless_opt = (!bg_lossless.trim().is_empty()).then_some(bg_lossless.as_str());
            if let Ok(path) = service.download_and_cache_with_source(track, bg_quality, lossless_opt) {
                let cur_id = bg_audio.status().current_track.map(|t| t.id);
                if cur_id.as_deref() == Some(track.id.as_str()) {
                    let _ = bg_audio.play_file(&path);
                }
            }
        };
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let last_ui = LAST_UI_FRAME_MS.load(std::sync::atomic::Ordering::Relaxed);
            let ui_asleep = last_ui == 0 || now_epoch_ms().saturating_sub(last_ui) > 550;
            if !ui_asleep {
                continue;
            }
            let wake_ctx = BG_SUPERVISOR_CTX
                .get()
                .and_then(|s| s.lock().ok().and_then(|g| g.clone()));
            while let Some(cmd) = uphold_core::media_bridge::pop_media_command() {
                match cmd {
                    uphold_core::media_bridge::MediaCommand::Play => {
                        let st = bg_audio.status();
                        if st.state == uphold_audio::PlaybackState::Paused {
                            bg_audio.resume();
                        } else if st.state == uphold_audio::PlaybackState::Stopped {
                            if let Some(t) = st.current_track {
                                resolve_and_play(&t);
                            } else if let Some(first) = shared_first_library_track() {
                                resolve_and_play(&first);
                            }
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::Pause => bg_audio.pause(),
                    uphold_core::media_bridge::MediaCommand::PlayPause => {
                        let st = bg_audio.status();
                        if st.state == uphold_audio::PlaybackState::Stopped {
                            if let Some(t) = st.current_track {
                                resolve_and_play(&t);
                            } else if let Some(first) = shared_first_library_track() {
                                resolve_and_play(&first);
                            }
                        } else {
                            bg_audio.toggle_play();
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::Stop => bg_audio.stop(),
                    uphold_core::media_bridge::MediaCommand::SeekToMs(ms) => {
                        bg_audio.seek((ms as f64) / 1000.0);
                    }
                    uphold_core::media_bridge::MediaCommand::Next => {
                        if let Some(t) = bg_audio.pop_next() {
                            resolve_and_play(&t);
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::Previous => {
                        if bg_prev_3s && bg_audio.get_position_seconds() > 3.0 {
                            bg_audio.seek(0.0);
                        } else if let Some(t) = bg_audio.pop_previous() {
                            resolve_and_play(&t);
                        } else {
                            bg_audio.seek(0.0);
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::PlayTrackId(tid) => {
                        if let Some((track, upcoming)) = shared_find_track_and_queue(&tid, &bg_audio) {
                            if !upcoming.is_empty() {
                                bg_audio.set_queue(upcoming);
                            }
                            resolve_and_play(&track);
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::PlayPlaylistId(pid) => {
                        if let Some(tracks) = shared_playlist_tracks(&pid) {
                            if !tracks.is_empty() {
                                bg_audio.set_playlist_queue(tracks);
                                if let Some(first) = bg_audio.pop_next() {
                                    resolve_and_play(&first);
                                }
                            }
                        }
                    }
                    uphold_core::media_bridge::MediaCommand::PlaySearchQuery(query) => {
                        if let Some(local_hit) = shared_search_local(&query) {
                            resolve_and_play(&local_hit);
                        } else {
                            let service = YtDlpService::new(&bg_ytdlp_bin, &bg_cache_dir);
                            if let Ok(res) = service.search(&query, 5) {
                                if let Some(first) = res.tracks.into_iter().next() {
                                    resolve_and_play(&first);
                                }
                            }
                        }
                    }
                }
                if let Some(ref c) = wake_ctx {
                    c.request_repaint();
                }
            }
            if let Some(auto_t) = bg_audio.update() {
                resolve_and_play(&auto_t);
                if let Some(ref c) = wake_ctx {
                    c.request_repaint();
                }
            }
            push_android_bridge_from_shared(&bg_audio);
        }
    });
}

impl UpholdApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config_path: PathBuf) -> Self {
        let egui_ctx = &cc.egui_ctx;
        #[cfg(target_os = "windows")]
        let hwnd_isize: Option<isize> = raw_window_handle::HasWindowHandle::window_handle(cc)
            .ok()
            .and_then(|wh| match wh.as_raw() {
                raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
                _ => None,
            });
        #[cfg(not(target_os = "windows"))]
        let hwnd_isize: Option<isize> = None;
        Self::new_with_ctx(egui_ctx, hwnd_isize, config_path)
    }

    pub fn new_with_ctx(egui_ctx: &egui::Context, hwnd_isize: Option<isize>, config_path: PathBuf) -> Self {
        let mut config = AppConfig::load_or_create(&config_path).unwrap_or_else(|_| {
            let mut cfg = AppConfig::default();
            if let Some(parent) = config_path.parent() {
                cfg = cfg.with_data_parent(parent);
            }
            cfg
        });
        let log_dir = config
            .storage
            .database_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("logs");
        #[cfg(not(target_os = "android"))]
        {
            let bin_dir = config
                .storage
                .database_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("bin");
            uphold_ytdlp::prepend_bin_to_path(&bin_dir);
            let bin_dir_bg = bin_dir.clone();
            std::thread::spawn(move || {
                uphold_ytdlp::ensure_runtime_tools(&bin_dir_bg);
            });
        }
        uphold_core::logging::init_logging(&log_dir, config.advanced.debug_logging, updater::CURRENT_VERSION);
        let pending_crash_report = uphold_core::logging::read_pending_crash(&log_dir);
        let show_updated_modal = if !config.general.last_seen_version.is_empty()
            && config.general.last_seen_version != updater::CURRENT_VERSION
        {
            true
        } else {
            if config.general.last_seen_version.is_empty() {
                config.general.last_seen_version = updater::CURRENT_VERSION.to_string();
                let _ = config.save(&config_path);
            }
            false
        };
        let cache_stats = (0u64, 0u64);
        let db = Database::open(&config.storage.database_path)
            .unwrap_or_else(|_| Database::in_memory().unwrap());
        let audio = AudioEngine::shared();
        uphold_core::content_filter::set_censor_enabled(config.playback.censor_bad_words);
        audio.set_crossfade_seconds(config.playback.crossfade_seconds);
        audio.set_mono_audio(config.playback.mono_audio);
        audio.set_pause_on_mute(config.playback.pause_on_mute);
        audio.set_speed(config.playback.default_speed);
        audio.set_reverb(config.playback.reverb_preset, config.playback.reverb_mix);
    audio.set_reverb(config.playback.reverb_preset, config.playback.reverb_mix);
        let ytdlp = YtDlpService::new(&config.advanced.yt_dlp_path, &config.storage.cache_dir);

        let library_tracks = db.get_all_tracks().unwrap_or_default();
        let recently_played = db.get_recently_played(10).unwrap_or_default();
        let playlists = db.get_playlists().unwrap_or_default();

        if audio.status().current_track.is_none() {
            audio.set_volume(config.playback.default_volume);
            if config.general.resume_on_startup && !config.general.last_track_id.is_empty() {
                if let Some(last_tr) = library_tracks
                    .iter()
                    .find(|t| t.id == config.general.last_track_id)
                    .filter(|t| {
                        (config.general.autoplay_local_files || t.local_path.is_none())
                            && (!config.playback.block_explicit_content
                                || !uphold_core::content_filter::is_explicit_track(t))
                    })
                    .cloned()
                {
                    let cached = last_tr
                        .local_path
                        .as_ref()
                        .map(PathBuf::from)
                        .filter(|p| p.exists())
                        .or_else(|| ytdlp.get_cached_path(&last_tr.id));
                    if let Some(path) = cached {
                        let mut tr_ready = last_tr;
                        tr_ready.local_path = Some(path.to_string_lossy().to_string());
                        if audio.play_track(tr_ready).is_ok() {
                            audio.pause();
                        }
                    }
                }
            }
        }

        let initial_lyrics = if let Some(first) = library_tracks.first() {
            MetadataScanner::get_sample_lyrics_for_track(&first.title, &first.artist)
        } else {
            LyricsData::default()
        };

        let resume_active = audio.status().current_track.is_some();
        let show_setup_guide = !config.general.first_run_completed && !resume_active;

        let last_pixel_font = config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
        widgets::install_fonts_for_theme(egui_ctx, last_pixel_font);

        let simple_mode_init = config.appearance.simple_mode;
        let mut covers = CoverManager::new(&config.storage.artwork_dir);
        covers.set_memory_budget(if simple_mode_init { 48 } else { 96 });
        covers.load_logo(egui_ctx);
        covers.spawn_disk_cache_prune(if simple_mode_init { 40 * 1024 * 1024 } else { 120 * 1024 * 1024 });

        let (playback_tx, playback_rx) = channel();
        {
            let tx_stats = playback_tx.clone();
            let cdir = config.storage.cache_dir.clone();
            let adir = config.storage.artwork_dir.clone();
            let keep_cache = config.storage.keep_downloaded_cache;
            let max_gb = config.storage.max_cache_gb;
            let ctx_s = egui_ctx.clone();
            std::thread::spawn(move || {
                enforce_audio_cache_policy(&cdir, keep_cache, max_gb, None);
                let a = dir_size_bytes(&cdir);
                let b = dir_size_bytes(&adir);
                let cached_ids = scan_cached_track_ids(&cdir);
                let _ = tx_stats.send(AsyncPlaybackMsg::CacheStatsReady(a, b, cached_ids));
                ctx_s.request_repaint();
            });
        }
        let session_path = config.storage.database_path.with_file_name("firebase_session.json");
        let firebase_session = firebase::load_session(&session_path);
        let selected_playlist_id = playlists.first().map(|p| p.id.clone());

        let bg_hidden_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        init_shared_media_state(
            &library_tracks,
            &playlists,
            &initial_lyrics,
            library_tracks.first().map(|t| t.id.as_str()).unwrap_or(""),
            &config.storage.artwork_dir,
        );
        start_background_supervisor(&config, audio.clone(), Some(egui_ctx.clone()));

        let cached_local_tracks: Vec<Track> = Vec::new();
        let liked_track_ids: std::collections::HashSet<String> = library_tracks.iter().filter(|t| t.liked).map(|t| t.id.clone()).collect();
        let cached_liked_count = liked_track_ids.len();
        let cached_local_count = library_tracks.iter().filter(|t| t.is_local).count();
        let last_style_key = (
            config.appearance.theme,
            config.appearance.accent_color.clone(),
            config.appearance.custom_primary.clone(),
            config.appearance.custom_secondary.clone(),
            config.appearance.custom_background.clone(),
            config.appearance.custom_text.clone(),
            simple_mode_init,
            config.appearance.compact_mode,
            config.appearance.animations_enabled,
        );
        let last_cache_policy = (
            config.storage.keep_downloaded_cache,
            config.storage.max_cache_gb,
        );
        widgets::set_visual_flags(
            config.appearance.disable_ambient_glow,
            config.appearance.blur_enabled,
            config.appearance.animations_enabled && !simple_mode_init,
            config.appearance.compact_mode,
        );
        let init_pal = ThemePalette::from_config(&config.appearance);
        theme::apply_style(
            egui_ctx,
            &init_pal,
            config.appearance.compact_mode,
            config.appearance.animations_enabled && !simple_mode_init,
        );
        let discovery_cache_path = config.storage.database_path.with_file_name("discovery_cache.json");
        let cached_discovery = discovery::load_cached_feed(&discovery_cache_path).unwrap_or_default();
        let init_history_sig = discovery::compute_history_sig(&recently_played);
        let init_ram_lim = config.appearance.ram_limit_mb;
        let init_cpu_lim = config.appearance.cpu_limit_pct;
        let initial_stats = uphold_db::ListeningStats::default();
        let mut app = Self {
            config,
            config_path,
            db,
            audio,
            ytdlp,
            current_view: NavView::Home,
            search_query: String::new(),
            search_tab: SearchTab::All,
            search_results_tracks: Vec::new(),
            search_results_artists: Vec::new(),
            search_results_albums: Vec::new(),
            search_loading: false,
            search_seq: 0,
            active_artist: None,
            artist_loading: false,
            artist_back_view: NavView::Home,
            active_album: None,
            album_loading: false,
            album_back_view: NavView::Home,
            library_tracks,
            recently_played,
            playlists,
            transfer_session: None,
            transfer_url: String::new(),
            is_transfer_fetching: false,
            transfer_status_message: None,
            lyrics: initial_lyrics,
            is_fullscreen: false,
            prev_fullscreen: false,
            fullscreen_mode: if cfg!(target_os = "android") {
                FullscreenMode::Vinyl
            } else {
                FullscreenMode::Lyrics
            },
            pending_monitor_swap: 0,
            pending_re_fullscreen: false,
            playback_tx,
            playback_rx,
            is_mini_player: false,
            prev_mini_player: false,
            mini_topmost_frames: 0,
            mini_last_interaction_at: -10.0,
            mini_actively_interacting: false,
            show_glass_lab: false,
            dynamic_island: std::sync::Arc::new(parking_lot::Mutex::new(components::dynamic_island::IslandDeferredShared::default())),
            volume_save_dirty_since: None,
            encore_export_rect: None,
            encore_export_awaiting_shot: false,
            show_lyrics_drawer: false,
            show_queue_drawer: false,
            show_audio_fx: false,
            sleep_timer: SleepTimerMode::Off,
            platform: PlatformIntegration::new(egui_ctx, hwnd_isize, include_bytes!("../../../assets/brand/uphold-logo.png"), std::sync::Arc::clone(&bg_hidden_flag)),
            hidden_to_tray: false,
            bg_hidden_flag,
            allow_close: false,
            selected_playlist_id,
            firebase_session,
            auth_username: String::new(),
            auth_email: String::new(),
            auth_password: String::new(),
            auth_status: None,
            pending_guest_sync: false,
            ai_suggestions: Vec::new(),
            ai_status: None,
            discovery_feed: cached_discovery,
            last_discovery_sig: init_history_sig,
            discovery_in_flight: false,
            preloading_ids: std::collections::HashSet::new(),
            show_setup_guide,
            show_create_playlist_modal: false,
            covers,
            loading_progress: 0.08,
            loading_stage: Some("Initializing UPHOLD native engine..."),
            loading_covers_queued: false,
            last_cover_scan: std::time::Instant::now() - std::time::Duration::from_secs(5),
            last_pixel_font,
            last_simple_mode: simple_mode_init,
            last_resource_limits: (init_ram_lim, init_cpu_lim, simple_mode_init),
            last_style_key,
            last_cache_policy,
            cached_local_tracks,
            cached_liked_count,
            liked_track_ids,
            cached_track_ids: std::sync::Arc::new(std::collections::HashSet::new()),
            gapless_prewarm_id: None,
            cast: cast::CastManager::default(),
            cast_modal_open: false,
            listen_together: feature_widgets::ListenTogetherUiState::default(),
            music_video: music_video::MusicVideoPlayer::default(),
            apple_motion: apple_motion::AppleMotionManager::default(),
            pending_startup_playlist: std::env::var("UPHOLD_AUTO_PLAYLIST").ok().filter(|s| !s.trim().is_empty()).map(|name| {
                let rep = std::env::var("UPHOLD_AUTO_REPEAT").ok().as_deref() == Some("1");
                let shuf = std::env::var("UPHOLD_AUTO_SHUFFLE").ok().as_deref() == Some("1");
                (name, rep, shuf)
            }),
            cached_local_count,
            last_bridge_push: std::time::Instant::now(),
            last_frame_at: std::time::Instant::now(),
            interval_tracker: PlaybackIntervalTracker::new(),
            active_playlist_source: None,
            last_cloud_sync: std::time::Instant::now(),
            settings_sync_dirty_since: None,
            home_embedded_warmed: false,
            preload_toast: None,
            action_toast: None,
            available_update: None,
            update_state: std::sync::Arc::new(std::sync::Mutex::new(updater::UpdateState::default())),
            show_updated_modal,
            show_updated_whats_new: false,
            pending_crash_report,
            cache_stats,
            cache_status: None,
            diagnostics_status: None,
            lyric_offset_sec: 0.0,
            last_saved_lyric_offset: 0.0,
            last_observed_track_id: None,
            lyric_picker_open: false,
            lyric_picker_loading: false,
            lyric_candidates: Vec::new(),
            pending_lrc_android_pick: false,
            audio_picker_track: None,
            audio_picker_loading: false,
            audio_candidates: Vec::new(),
            cached_stats: initial_stats,
            last_stats_refresh: std::time::Instant::now(),
            encore_report: None,
            encore_report_year: None,
            encore_loading: false,
            mobile_lib_section: mobile::LibrarySection::Collections,
            mobile_settings_page: mobile::MobileSettingsPage::Root,
            mobile_back_view: NavView::Home,
            last_frame_instant: None,
            passive_throttle: false,
            window_focused: true,
            fps_ema: 60.0,
            ms_ema: 16.7,
        };

        if app.config.general.check_updates {
            let updates_dir = app
                .config
                .storage
                .database_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("updates");
            updater::check_for_updates_async(
                std::sync::Arc::clone(&app.update_state),
                updates_dir,
                app.config.general.auto_update,
            );
        }
        spawn_update_check(app.playback_tx.clone(), egui_ctx.clone());
        app.apply_resource_limits();
        let synced_name = firebase::effective_display_name(
            app.firebase_session.as_ref(),
            &app.config.general.user_name,
        );
        if !synced_name.is_empty() && synced_name != app.config.general.user_name {
            app.config.general.user_name = synced_name;
        }
        app.spawn_discovery_refresh(egui_ctx, false);

        app.spawn_cloud_pull(egui_ctx, "Cloud library synced.");
        if let Some(mut sess) = app.firebase_session.clone() {
            if sess.username.as_deref().map(|u| u.trim().is_empty()).unwrap_or(true) {
                let tx_p = app.playback_tx.clone();
                let ctx_p = egui_ctx.clone();
                let spath = app.config.storage.database_path.with_file_name("firebase_session.json");
                std::thread::spawn(move || {
                    if firebase::fetch_user_profile(&mut sess).is_ok() && sess.username.is_some() {
                        let _ = tx_p.send(AsyncPlaybackMsg::ProfileReady {
                            session: sess,
                            session_path: spath,
                        });
                        ctx_p.request_repaint();
                    }
                });
            }
        }

        app
    }

    fn spawn_discovery_refresh(&mut self, ctx: &egui::Context, force_charts: bool) {
        if self.discovery_in_flight {
            return;
        }
        self.discovery_in_flight = true;
        let cache_path = self.config.storage.database_path.with_file_name("discovery_cache.json");
        let hist = self.recently_played.clone();
        let lib_tracks = self.library_tracks.clone();
        let tx = self.playback_tx.clone();
        let ctx_c = ctx.clone();
        std::thread::spawn(move || {
            let feed = discovery::refresh_discovery_feed(&cache_path, hist, lib_tracks, force_charts);
            let _ = tx.send(AsyncPlaybackMsg::DiscoveryReady(feed));
            ctx_c.request_repaint();
        });
    }

    fn apply_resource_limits(&mut self) {
        let simple = self.config.appearance.simple_mode;
        let eco = self.config.appearance.eco_mode;
        let ram = self.config.appearance.ram_limit_mb;
        let cpu = self.config.appearance.cpu_limit_pct.clamp(25, 100);
        let hd_allowed = !eco && self.is_fullscreen;
        let hd_max_dim = if eco || ram == 0 { 448 } else { 768 };
        let hd_prewarm = !eco && ram >= 385 && self.is_fullscreen;
        let (mut max_tex, mut disk_mb) = match ram {
            0 => (if simple { 28 } else { 48 }, if simple { 20 } else { 36 }),
            1..=48 => (6, 12),
            49..=96 => (10, 16),
            97..=192 => (16, 24),
            193..=384 => (if simple { 20 } else { 28 }, 44),
            385..=768 => (if simple { 28 } else { 42 }, 72),
            769..=1536 => (if simple { 38 } else { 60 }, 110),
            _ => (if simple { 48 } else { 88 }, 180),
        };
        if eco {
            max_tex = (max_tex / 2).max(8);
            disk_mb = (disk_mb / 2).max(16);
        }
        let fetches = if eco {
            1
        } else {
            match cpu {
                0..=30 => 1,
                31..=60 => 2,
                61..=85 => 4,
                _ => 8,
            }
        };
        self.covers.set_hd_allowed(hd_allowed);
        self.covers.set_hd_config(hd_max_dim, hd_prewarm);
        self.covers.set_memory_budget(max_tex);
        self.covers.set_fetch_concurrency(fetches);
        self.covers.spawn_disk_cache_prune(disk_mb * 1024 * 1024);
        self.db.apply_memory_limit_mb(if ram == 0 { 24 } else { ram });
        self.last_simple_mode = simple;
        self.last_resource_limits = (ram, cpu, simple || eco);
    }

    fn enforce_ram_budget(&mut self) {
        let limit_mb = self.config.appearance.ram_limit_mb;
        let Some(used_mb) = sample_process_ram_mb() else {
            return;
        };
        if limit_mb == 0 {
            if used_mb > 96.0 {
                self.covers.set_hd_allowed(self.is_fullscreen);
                if used_mb > 140.0 {
                    self.covers.set_memory_budget(16);
                    self.db.apply_memory_limit_mb(8);
                }
                if self.current_view != NavView::LocalMusic && !self.cached_local_tracks.is_empty() {
                    self.cached_local_tracks.clear();
                    self.cached_local_tracks.shrink_to_fit();
                }
                trim_process_working_set();
            }
            return;
        }
        let limit = limit_mb as f32;
        if used_mb >= limit {
            self.covers.set_hd_allowed(false);
            self.covers.set_memory_budget(if limit_mb <= 64 { 4 } else { 8 });
            self.covers.evict_for_tray();
            if self.current_view != NavView::LocalMusic && !self.cached_local_tracks.is_empty() {
                self.cached_local_tracks.clear();
                self.cached_local_tracks.shrink_to_fit();
            }
            self.db.apply_memory_limit_mb((limit_mb / 4).max(8));
            trim_process_working_set();
        } else if used_mb >= limit * 0.90 {
            self.covers.set_hd_config(480, false);
            self.covers.set_memory_budget(10);
            if self.current_view != NavView::LocalMusic && !self.cached_local_tracks.is_empty() {
                self.cached_local_tracks.clear();
                self.cached_local_tracks.shrink_to_fit();
            }
        } else if !self.config.appearance.eco_mode {
            self.covers.set_hd_allowed(true);
        }
    }

    fn import_lrc_bytes(&mut self, bytes: &[u8], file_label: &str) {
        let content = String::from_utf8_lossy(bytes);
        let mut parsed = MetadataScanner::parse_lrc(&content);
        if !parsed.found {
            let plain_lines: Vec<uphold_core::models::LyricLine> = content
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .map(|l| uphold_core::models::LyricLine {
                    time_sec: 0.0,
                    text: l.to_string(),
                    words: Vec::new(),
                    romaji: None,
                })
                .collect();
            if !plain_lines.is_empty() {
                let plain_text = plain_lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                parsed = LyricsData {
                    found: true,
                    synced: false,
                    lines: plain_lines,
                    plain_lyrics: plain_text,
                    source: "lrc-file".to_string(),
                };
            }
        }
        if parsed.found {
            if let Some(cur) = self.audio.status().current_track {
                let _ = self.db.save_track_lyrics(&cur.id, &parsed);
                let _ = self.db.save_track_lyric_offset(&cur.id, 0.0);
                update_shared_lyrics(&cur.id, parsed.clone());
            }
            let count = parsed.lines.len();
            self.lyrics = parsed;
            self.lyric_offset_sec = 0.0;
            self.last_saved_lyric_offset = 0.0;
            self.lyric_picker_open = false;
            self.action_toast = Some((
                format!("Imported {} lines from {}", count, file_label),
                false,
                std::time::Instant::now(),
            ));
        } else {
            self.action_toast = Some((
                "No lyrics found in selected file".to_string(),
                true,
                std::time::Instant::now(),
            ));
        }
    }

    fn apply_config_to_engine(&self) {
        uphold_core::logging::set_debug_enabled(self.config.advanced.debug_logging);
        uphold_core::content_filter::set_censor_enabled(self.config.playback.censor_bad_words);
        self.audio.set_crossfade_seconds(self.config.playback.crossfade_seconds);
        self.audio.set_mono_audio(self.config.playback.mono_audio);
        self.audio.set_replay_gain(self.config.playback.replay_gain);
        self.audio.set_pause_on_mute(self.config.playback.pause_on_mute);
    }

    fn spawn_cloud_pull(&self, ctx: &egui::Context, status_msg: &str) {
        if let Some(sess) = self.firebase_session.clone() {
            let tx = self.playback_tx.clone();
            let ctx_c = ctx.clone();
            let msg = status_msg.to_string();
            std::thread::spawn(move || {
                if let Ok(snap) = firebase::fetch_full_cloud_snapshot(&sess) {
                    let _ = tx.send(AsyncPlaybackMsg::CloudSyncReady {
                        snapshot: Some(snap),
                        force_apply_settings: false,
                        status: msg,
                    });
                    ctx_c.request_repaint();
                }
            });
        }
    }

    fn sync_playlist_to_cloud(&self, playlist_id: &str) {
        if let Some(sess) = self.firebase_session.clone() {
            if let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id).cloned() {
                std::thread::spawn(move || {
                    let _ = firebase::sync_playlist(&sess, &pl, &pl.tracks);
                });
            }
        }
    }

    fn delete_playlist_from_cloud(&self, playlist_id: &str) {
        if let Some(sess) = self.firebase_session.clone() {
            let pid = playlist_id.to_string();
            std::thread::spawn(move || {
                let _ = firebase::delete_cloud_playlist(&sess, &pid);
            });
        }
    }

    pub fn target_fps(&self) -> u32 {
        self.config.appearance.target_fps
    }

    pub fn is_eco_mode(&self) -> bool {
        self.config.appearance.eco_mode
    }

    pub fn is_vsync(&self) -> bool {
        self.config.appearance.vsync
    }

    pub fn is_window_focused(&self) -> bool {
        self.window_focused
    }

    pub fn island_fps(&self) -> u32 {
        self.config.appearance.island_fps.clamp(5, 120)
    }

    pub fn open_glass_lab(&mut self) {
        self.show_glass_lab = true;
    }

    pub fn open_mini_player(&mut self) {
        self.is_mini_player = true;
    }

    pub fn set_glass_quality(&mut self, q: uphold_core::config::LiquidGlassQuality) {
        self.config.appearance.liquid_glass_quality = q;
    }

    pub fn is_loading(&self) -> bool {
        self.loading_stage.is_some()
    }

    pub fn is_mini_player_mode(&self) -> bool {
        self.is_mini_player
    }

    pub fn is_hidden_to_tray(&self) -> bool {
        self.hidden_to_tray
    }

    pub fn min_frame_duration(&self) -> std::time::Duration {
        if self.is_mini_player {
            if !self.window_focused || !self.mini_actively_interacting {
                return std::time::Duration::from_micros(33_333);
            }
        }
        if self.config.appearance.eco_mode {
            return std::time::Duration::from_millis(50);
        }
        if !self.is_mini_player && !self.window_focused && !self.is_fullscreen && self.pending_monitor_swap == 0 {
            return std::time::Duration::from_millis(143);
        }
        let target = self.config.appearance.target_fps;
        if target == 0 {
            return std::time::Duration::ZERO;
        }
        let fps = target.clamp(15, 240);
        std::time::Duration::from_micros((1_000_000u64 / fps as u64).max(1000))
    }

    pub fn cpu_over_budget_ms(&mut self) -> u64 {
        let limit = self.config.appearance.cpu_limit_pct.clamp(25, 100);
        if limit >= 100 {
            return 0;
        }
        let measured = sample_process_cpu_pct();
        if measured > limit as f32 {
            let excess = (measured - limit as f32).clamp(1.0, 40.0);
            (excess * 0.25).ceil().clamp(1.0, 10.0) as u64
        } else {
            0
        }
    }

    pub fn gpu_over_budget_ms(&mut self) -> u64 {
        let limit = self.config.appearance.gpu_limit_pct.clamp(10, 100);
        if limit >= 100 {
            return 0;
        }
        let measured = sample_process_gpu_pct();
        if measured > limit as f32 {
            let excess = (measured - limit as f32).clamp(1.0, 50.0);
            (excess * 0.5).ceil().clamp(2.0, 24.0) as u64
        } else {
            0
        }
    }

    fn prewarm_listen_queue(&mut self, ctx: &egui::Context, queue: &[firebase::ListenQueueItem]) {
        for (idx, item) in queue.iter().take(12).enumerate() {
            if item.id.is_empty() {
                continue;
            }
            let mut tr = Track::new(&item.id, &item.title, &item.artist);
            tr.artwork_url = item.artwork_url.clone();
            tr.duration = item.duration_sec;
            self.covers.ensure_track_cover(ctx, &tr);
            if idx < 6
                && !self.preloading_ids.contains(&tr.id)
                && self.ytdlp.get_cached_path(&tr.id).is_none()
            {
                self.preloading_ids.insert(tr.id.clone());
                let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                let cache_dir = self.config.storage.cache_dir.clone();
                let quality = self.config.playback.audio_quality;
                let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                std::thread::spawn(move || {
                    let svc = YtDlpService::new(&ytdlp_bin, &cache_dir);
                    let lossless_url = lossless_api_url.trim();
                    let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                    let _ = svc.download_and_cache_with_source(&tr, quality, lossless_opt);
                });
            }
        }
    }

    fn sync_settings_to_cloud(&mut self) {
        if self.firebase_session.is_some() {
            self.settings_sync_dirty_since = Some(std::time::Instant::now());
        }
    }

    fn flush_settings_cloud_if_dirty(&mut self) {
        if let Some(since) = self.settings_sync_dirty_since {
            if since.elapsed() >= std::time::Duration::from_secs(6) {
                self.settings_sync_dirty_since = None;
                if let Some(sess) = self.firebase_session.clone() {
                    let cfg = self.config.clone();
                    std::thread::spawn(move || {
                        if !cfg.general.user_name.trim().is_empty() {
                            let _ = firebase::update_auth_display_name(&sess, &cfg.general.user_name);
                        }
                        let _ = firebase::sync_user_settings(&sess, &cfg);
                    });
                }
            }
        }
    }

    fn handle_listen_together_action(
        &mut self,
        ctx: &egui::Context,
        action: feature_widgets::ListenTogetherAction,
    ) {
        let worker_url = self.config.general.listen_worker_url.clone();
        match action {
            feature_widgets::ListenTogetherAction::CreateRoom => {
                if let Some(old) = self.listen_together.socket.take() {
                    old.close(self.listen_together.is_host);
                }
                let code = firebase::generate_room_code();
                let st = self.audio.status();
                let host_name = firebase::effective_display_name(
                    self.firebase_session.as_ref(),
                    &self.config.general.user_name,
                );
                let host_uid = self
                    .firebase_session
                    .as_ref()
                    .map(|s| s.uid.clone())
                    .unwrap_or_else(|| "local-host".to_string());
                let cur_tid = st.current_track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
                let cur_playing = st.state == uphold_audio::PlaybackState::Playing;
                let queue_items: Vec<firebase::ListenQueueItem> = self
                    .audio
                    .queue()
                    .into_iter()
                    .take(8)
                    .map(|t| firebase::ListenQueueItem {
                        id: t.id,
                        title: t.title,
                        artist: t.artist,
                        artwork_url: t.artwork_url,
                        duration_sec: t.duration,
                    })
                    .collect();
                let room = firebase::ListenRoomState {
                    code: code.clone(),
                    host_name,
                    host_uid,
                    track_id: cur_tid.clone(),
                    track_title: st.current_track.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                    track_artist: st.current_track.as_ref().map(|t| t.artist.clone()).unwrap_or_default(),
                    artwork_url: st.current_track.as_ref().and_then(|t| t.artwork_url.clone()),
                    duration_sec: st.duration_sec,
                    position_sec: st.position_sec,
                    is_playing: cur_playing,
                    updated_epoch_ms: now_epoch_ms(),
                    queue: queue_items,
                };
                self.listen_together.active_room = Some(room.clone());
                self.listen_together.is_host = true;
                self.listen_together.last_sent_track_id = cur_tid;
                self.listen_together.last_sent_playing = cur_playing;
                self.listen_together.status_msg = Some(format!("Room {} created!", code));
                let handle = listen_sync::connect_room(
                    &worker_url,
                    &code,
                    true,
                    Some(room),
                    self.playback_tx.clone(),
                    ctx.clone(),
                );
                self.listen_together.socket = Some(handle);
            }
            feature_widgets::ListenTogetherAction::JoinRoom(code) => {
                let clean: String = code
                    .trim()
                    .to_ascii_uppercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .take(12)
                    .collect();
                if clean.len() < 4 {
                    self.listen_together.status_msg = Some("Enter a valid room code.".to_string());
                    return;
                }
                if let Some(old) = self.listen_together.socket.take() {
                    old.close(self.listen_together.is_host);
                }
                self.listen_together.busy = true;
                self.listen_together.is_host = false;
                self.listen_together.status_msg = Some(format!("Joining room {}...", clean));
                let handle = listen_sync::connect_room(
                    &worker_url,
                    &clean,
                    false,
                    None,
                    self.playback_tx.clone(),
                    ctx.clone(),
                );
                self.listen_together.socket = Some(handle);
            }
            feature_widgets::ListenTogetherAction::LeaveRoom => {
                let was_host = self.listen_together.is_host;
                if let Some(sock) = self.listen_together.socket.take() {
                    sock.close(was_host);
                }
                self.listen_together.active_room = None;
                self.listen_together.is_host = false;
                self.listen_together.expected_track_id.clear();
                self.listen_together.last_sent_track_id.clear();
                self.listen_together.status_msg = Some("Left room.".to_string());
            }
            feature_widgets::ListenTogetherAction::None => {}
        }
    }

    fn refresh_data(&mut self) {
        if let Ok(tracks) = self.db.get_all_tracks() {
            self.liked_track_ids = tracks.iter().filter(|t| t.liked).map(|t| t.id.clone()).collect();
            self.cached_liked_count = self.liked_track_ids.len();
            self.cached_local_count = tracks.iter().filter(|t| t.is_local).count();
            if self.current_view == NavView::LocalMusic {
                self.cached_local_tracks = tracks.iter().filter(|t| t.is_local).cloned().collect();
            } else {
                self.cached_local_tracks.clear();
                self.cached_local_tracks.shrink_to_fit();
            }
            self.library_tracks = tracks;
        }
        if let Ok(recent) = self.db.get_recently_played(10) {
            self.recently_played = recent;
        }
        if let Ok(pls) = self.db.get_playlists() {
            self.playlists = pls;
        }
        sync_shared_catalog(&self.library_tracks, &self.playlists);
    }

    fn advance_prev_next(&mut self, is_next: bool) -> Option<Track> {
        let active_list: Vec<Track> =
            if self.current_view == NavView::Playlists || self.selected_playlist_id.is_some() {
                self.playlists
                    .iter()
                    .find(|p| Some(&p.id) == self.selected_playlist_id.as_ref())
                    .map(|p| p.tracks.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| self.library_tracks.clone())
            } else {
                self.library_tracks.clone()
            };
        let current_id = self.audio.status().current_track.map(|t| t.id);

        if is_next {
            if let Some(next_t) = self.audio.pop_next() {
                return Some(next_t);
            } else if !active_list.is_empty() {
                let cur_idx = current_id
                    .as_deref()
                    .and_then(|cid| active_list.iter().position(|t| t.id == cid));
                let next_idx = if self.audio.is_shuffle() && active_list.len() > 1 {
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as usize)
                        .unwrap_or(1);
                    let mut pick = seed % active_list.len();
                    if Some(pick) == cur_idx {
                        pick = (pick + 1) % active_list.len();
                    }
                    pick
                } else {
                    cur_idx.map(|i| (i + 1) % active_list.len()).unwrap_or(0)
                };
                return Some(active_list[next_idx].clone());
            }
        } else if self.config.playback.prev_restarts_after_3s
            && self.audio.get_position_seconds() > 3.0
        {
            self.audio.seek(0.0);
        } else if let Some(prev_t) = self.audio.pop_previous() {
            return Some(prev_t);
        } else if !active_list.is_empty() {
            let prev_idx = current_id
                .as_deref()
                .and_then(|cid| active_list.iter().position(|t| t.id == cid))
                .map(|i| (i + active_list.len() - 1) % active_list.len())
                .unwrap_or(0);
            self.audio.mark_skip_next_history_push();
            return Some(active_list[prev_idx].clone());
        } else {
            self.audio.seek(0.0);
        }
        None
    }

    fn start_or_resolve_track(&mut self, ctx: &egui::Context, track: Track) {
        if self.config.playback.block_explicit_content
            && uphold_core::content_filter::is_explicit_track(&track)
        {
            while let Some(next_candidate) = self.audio.pop_next() {
                if !uphold_core::content_filter::is_explicit_track(&next_candidate) {
                    self.start_or_resolve_track(ctx, next_candidate);
                    return;
                }
            }
            self.audio.stop();
            self.preload_toast = Some((
                "Explicit song blocked by Content Filter".to_string(),
                1,
                1,
                std::time::Instant::now(),
            ));
            return;
        }

        let mut track = track;
        if !self.listen_together.is_host
            && self.listen_together.active_room.is_some()
            && !self.listen_together.applying_room_sync
            && track.id != self.listen_together.expected_track_id
        {
            if let Some(sock) = self.listen_together.socket.take() {
                sock.close(false);
            }
            self.listen_together.active_room = None;
            self.listen_together.expected_track_id.clear();
            self.listen_together.status_msg = Some(crate::i18n::t("Disconnected: you switched songs.").to_string());
        }
        if let Ok(Some(db_tr)) = self.db.get_track(&track.id) {
            if let Some(ref s_url) = db_tr.stream_url {
                if !s_url.is_empty() && track.stream_url.as_deref() != Some(s_url.as_str()) {
                    track.stream_url = Some(s_url.clone());
                }
            }
        }

        info!("Starting playback for track: {} - {}", track.artist, track.title);
        let ta_key = format!("ta:{}|{}", track.title.trim().to_lowercase(), track.artist.trim().to_lowercase());
        let saved_lyric_prefs = self
            .db
            .get_track_lyrics_prefs(&track.id)
            .ok()
            .flatten()
            .or_else(|| self.db.get_track_lyrics_prefs(&ta_key).ok().flatten());
        let saved_offset = saved_lyric_prefs.as_ref().map(|(_, off)| *off).unwrap_or(0.0);
        let saved_lyrics = saved_lyric_prefs.and_then(|(lyr, _)| lyr);
        self.lyric_offset_sec = saved_offset;
        self.last_saved_lyric_offset = saved_offset;
        self.last_observed_track_id = Some(track.id.clone());
        if self.config.general.last_track_id != track.id {
            self.config.general.last_track_id = track.id.clone();
            if self.config.general.resume_on_startup {
                let _ = self.config.save(&self.config_path);
            }
        }
        if self.config.general.collect_listening_stats {
            let _ = self.db.upsert_track(&track);
            if self.config.general.sync_listening_stats {
                if let Some(sess) = self.firebase_session.clone() {
                    let sync_track = self.db.get_track(&track.id).ok().flatten().unwrap_or_else(|| {
                        let mut t = track.clone();
                        t.play_count = t.play_count.saturating_add(1);
                        t
                    });
                    std::thread::spawn(move || {
                        let _ = firebase::sync_song_with_stats(&sess, &sync_track, true);
                    });
                }
            }
        }
        self.covers.ensure_track_cover(ctx, &track);

        let has_saved_lyrics = if let Some(lyr) = saved_lyrics {
            self.lyrics = lyr.clone();
            update_shared_lyrics(&track.id, lyr);
            true
        } else {
            let sample = MetadataScanner::get_sample_lyrics_for_track(&track.title, &track.artist);
            self.lyrics = sample.clone();
            update_shared_lyrics(&track.id, sample);
            false
        };

        let cached_path = if let Some(ref p) = track.local_path {
            let pb = PathBuf::from(p);
            if pb.exists() { Some(pb) } else { None }
        } else {
            self.ytdlp.get_cached_path(&track.id)
        };

        let played_cached = if let Some(path) = cached_path {
            let mut t_with_path = track.clone();
            t_with_path.local_path = Some(path.to_string_lossy().to_string());
            if self.audio.play_track(t_with_path).is_ok() {
                if let Some((ref sid, spos)) = self.listen_together.pending_listen_seek {
                    if sid == &track.id && spos > 0.5 {
                        self.audio.seek(spos);
                        self.listen_together.pending_listen_seek = None;
                    }
                }
                true
            } else {
                log::warn!(
                    "Cached audio failed to play for {}, removing and re-fetching: {:?}",
                    track.id,
                    path
                );
                if track.local_path.is_none() {
                    let _ = std::fs::remove_file(&path);
                }
                false
            }
        } else {
            false
        };

        if !played_cached {
            self.audio.prepare_buffering(track.clone());

            let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
            let ffmpeg_bin = resolve_bin_tool(&self.config.advanced.ffmpeg_path, "ffmpeg");
            let cache_dir = self.config.storage.cache_dir.clone();
            let quality = self.config.playback.audio_quality;
            let audio_source = self.config.playback.audio_source_provider;
            let lossless_api_url = if audio_source == uphold_core::models::AudioSourceProvider::YouTubeMusic {
                String::new()
            } else {
                self.config.advanced.lossless_api_url.clone()
            };
            let track_clone = track.clone();
            let tx = self.playback_tx.clone();
            let bg_audio = self.audio.clone();
            let ctx_c = ctx.clone();

            static CHUNK_PART_SEQ: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(1);
            let stream_seq = CHUNK_PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

            let instant_playback = self.config.playback.instant_playback
                && audio_source != uphold_core::models::AudioSourceProvider::LosslessHifi;
            std::thread::spawn(move || {
                if audio_source == uphold_core::models::AudioSourceProvider::LocalOnly {
                    let _ = tx.send(AsyncPlaybackMsg::DownloadFailed {
                        track_id: track_clone.id.clone(),
                        error: "Audio source is set to Local Files Only.".to_string(),
                    });
                    ctx_c.request_repaint();
                    return;
                }
                let (target, _) = uphold_ytdlp::track_ytdlp_target(&track_clone);
                let safe_id: String = track_clone
                    .id
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();

                if instant_playback {
                    let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                    if let Some((audio_url, ua, _cl, final_m4a)) = service.resolve_instant_audio_stream(&track_clone) {
                        let part_path = cache_dir.join(format!("{}.{}.m4a.part", safe_id, stream_seq));
                        if let Ok((dl_state, stream)) = uphold_audio::chunked::start_chunked_download_with_ua(
                            audio_url,
                            ua,
                            part_path,
                            final_m4a,
                        ) {
                            let cur_id = bg_audio.status().current_track.map(|t| t.id);
                            if cur_id.as_deref() != Some(track_clone.id.as_str()) {
                                dl_state.cancel();
                                return;
                            }
                            let last_ui = LAST_UI_FRAME_MS.load(std::sync::atomic::Ordering::Relaxed);
                            let is_bg = last_ui > 0 && now_epoch_ms().saturating_sub(last_ui) > 550;
                            if is_bg {
                                if bg_audio.play_chunked_m4a_stream(stream, dl_state.clone()).is_ok() {
                                    ctx_c.request_repaint();
                                    return;
                                }
                                dl_state.cancel();
                            } else {
                                let _ = tx.send(AsyncPlaybackMsg::ChunkedM4aStreamReady {
                                    track_id: track_clone.id,
                                    stream,
                                    dl_state,
                                });
                                ctx_c.request_repaint();
                                return;
                            }
                        }
                    }
                }

                if instant_playback && !cfg!(target_os = "android") {
                    let part_path = cache_dir.join(format!("{}.{}.mp3.part", safe_id, stream_seq));
                    let final_path = cache_dir.join(format!("{}.mp3", safe_id));

                    match uphold_audio::chunked::start_ytdlp_chunked_stream(
                        &ytdlp_bin,
                        &ffmpeg_bin,
                        &target,
                        part_path,
                        final_path,
                    ) {
                        Ok((dl_state, stream)) => {
                            let cur_id = bg_audio.status().current_track.map(|t| t.id);
                            if cur_id.as_deref() != Some(track_clone.id.as_str()) {
                                dl_state.cancel();
                                return;
                            }
                            let last_ui = LAST_UI_FRAME_MS.load(std::sync::atomic::Ordering::Relaxed);
                            let is_bg = last_ui > 0 && now_epoch_ms().saturating_sub(last_ui) > 550;
                            if is_bg {
                                if bg_audio.play_chunked_stream(stream, dl_state.clone()).is_ok() {
                                    ctx_c.request_repaint();
                                    return;
                                }
                                dl_state.cancel();
                            } else {
                                let _ = tx.send(AsyncPlaybackMsg::ChunkedStreamReady {
                                    track_id: track_clone.id,
                                    stream,
                                    dl_state,
                                });
                                ctx_c.request_repaint();
                                return;
                            }
                        }
                        Err(e) => {
                            log::warn!(
                                "Chunked stream start failed, falling back to full download: {}",
                                e
                            );
                        }
                    }
                }

                let cur_id = bg_audio.status().current_track.map(|t| t.id);
                if cur_id.as_deref() != Some(track_clone.id.as_str()) {
                    return;
                }

                let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                let lossless_url = lossless_api_url.trim();
                let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                match service.download_and_cache_with_source(&track_clone, quality, lossless_opt) {
                    Ok(path) => {
                        let last_ui = LAST_UI_FRAME_MS.load(std::sync::atomic::Ordering::Relaxed);
                        let is_bg = last_ui > 0 && now_epoch_ms().saturating_sub(last_ui) > 550;
                        if is_bg {
                            let cur_id = bg_audio.status().current_track.map(|t| t.id);
                            if cur_id.as_deref() == Some(track_clone.id.as_str()) {
                                if let Err(e) = bg_audio.play_file(&path) {
                                    log::warn!("Background play_file failed for {}: {}", track_clone.id, e);
                                    bg_audio.stop();
                                }
                            }
                        } else {
                            let _ = tx.send(AsyncPlaybackMsg::AudioReady {
                                track_id: track_clone.id,
                                path,
                            });
                        }
                        ctx_c.request_repaint();
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncPlaybackMsg::DownloadFailed {
                            track_id: track_clone.id,
                            error: e.to_string(),
                        });
                        ctx_c.request_repaint();
                    }
                }
            });
        }

        if !has_saved_lyrics {
            let lyrics_tx = self.playback_tx.clone();
            let ctx_lyr = ctx.clone();
            let track_title = track.title.clone();
            let track_artist = track.artist.clone();
            let track_album = track.album.clone();
            let track_duration = track.duration;
            let track_id = track.id.clone();
            let lyrics_provider = self.config.playback.lyrics_provider;

            std::thread::spawn(move || {
                if let Some(real_lyrics) = MetadataScanner::fetch_lyrics_with_provider(
                    &track_title,
                    &track_artist,
                    track_album.as_deref(),
                    Some(track_duration),
                    lyrics_provider,
                ) {
                    update_shared_lyrics(&track_id, real_lyrics.clone());
                    let _ = lyrics_tx.send(AsyncPlaybackMsg::LyricsReady {
                        track_id,
                        lyrics: real_lyrics,
                    });
                    ctx_lyr.request_repaint();
                }
            });
        }

        self.refresh_data();
    }
}

struct SharedMediaState {
    library_tracks: Vec<Track>,
    playlists: Vec<Playlist>,
    lyrics: LyricsData,
    lyrics_track_id: String,
    artwork_dir: PathBuf,
}

static SHARED_MEDIA_STATE: std::sync::OnceLock<std::sync::Mutex<SharedMediaState>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "android")]
fn init_shared_media_state(
    library: &[Track],
    playlists: &[Playlist],
    lyrics: &LyricsData,
    track_id: &str,
    artwork_dir: &std::path::Path,
) {
    let slot = SHARED_MEDIA_STATE.get_or_init(|| {
        std::sync::Mutex::new(SharedMediaState {
            library_tracks: Vec::new(),
            playlists: Vec::new(),
            lyrics: LyricsData::default(),
            lyrics_track_id: String::new(),
            artwork_dir: artwork_dir.to_path_buf(),
        })
    });
    if let Ok(mut st) = slot.lock() {
        st.library_tracks = library.to_vec();
        st.playlists = playlists.to_vec();
        st.lyrics = lyrics.clone();
        st.lyrics_track_id = track_id.to_string();
        st.artwork_dir = artwork_dir.to_path_buf();
    }
}

#[cfg(not(target_os = "android"))]
fn init_shared_media_state(
    _library: &[Track],
    _playlists: &[Playlist],
    _lyrics: &LyricsData,
    _track_id: &str,
    _artwork_dir: &std::path::Path,
) {
}

#[cfg(target_os = "android")]
fn sync_shared_catalog(library: &[Track], playlists: &[Playlist]) {
    if let Some(slot) = SHARED_MEDIA_STATE.get() {
        if let Ok(mut st) = slot.lock() {
            st.library_tracks = library.to_vec();
            st.playlists = playlists.to_vec();
        }
    }
}

#[cfg(not(target_os = "android"))]
fn sync_shared_catalog(_library: &[Track], _playlists: &[Playlist]) {}

fn update_shared_lyrics(track_id: &str, lyrics: LyricsData) {
    if let Some(slot) = SHARED_MEDIA_STATE.get() {
        if let Ok(mut st) = slot.lock() {
            st.lyrics = lyrics;
            st.lyrics_track_id = track_id.to_string();
        }
    }
}

fn shared_lyrics_for_track(track_id: &str) -> Option<LyricsData> {
    let slot = SHARED_MEDIA_STATE.get()?;
    let st = slot.lock().ok()?;
    if st.lyrics_track_id == track_id && !st.lyrics.lines.is_empty() {
        Some(st.lyrics.clone())
    } else {
        None
    }
}

fn shared_first_library_track() -> Option<Track> {
    let slot = SHARED_MEDIA_STATE.get()?;
    let st = slot.lock().ok()?;
    st.library_tracks
        .first()
        .cloned()
        .or_else(|| st.playlists.iter().flat_map(|p| p.tracks.iter()).next().cloned())
}

fn shared_find_track_and_queue(track_id: &str, audio: &AudioEngine) -> Option<(Track, Vec<Track>)> {
    let q = audio.queue();
    if let Some(pos) = q.iter().position(|t| t.id == track_id) {
        let picked = q[pos].clone();
        let mut rem = Vec::new();
        rem.extend(q[pos + 1..].iter().cloned());
        rem.extend(q[..pos].iter().cloned());
        return Some((picked, rem));
    }
    let slot = SHARED_MEDIA_STATE.get()?;
    let st = slot.lock().ok()?;
    if let Some(pos) = st.library_tracks.iter().position(|t| t.id == track_id) {
        let picked = st.library_tracks[pos].clone();
        let mut upcoming = Vec::new();
        upcoming.extend(st.library_tracks[pos + 1..].iter().cloned());
        upcoming.extend(st.library_tracks[..pos].iter().cloned());
        return Some((picked, upcoming));
    }
    for pl in &st.playlists {
        if let Some(pos) = pl.tracks.iter().position(|t| t.id == track_id) {
            let picked = pl.tracks[pos].clone();
            let mut upcoming = Vec::new();
            upcoming.extend(pl.tracks[pos + 1..].iter().cloned());
            upcoming.extend(pl.tracks[..pos].iter().cloned());
            return Some((picked, upcoming));
        }
    }
    None
}

fn shared_playlist_tracks(playlist_id: &str) -> Option<Vec<Track>> {
    let slot = SHARED_MEDIA_STATE.get()?;
    let st = slot.lock().ok()?;
    st.playlists
        .iter()
        .find(|p| p.id == playlist_id)
        .map(|p| p.tracks.clone())
}

fn shared_search_local(query: &str) -> Option<Track> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return shared_first_library_track();
    }
    let slot = SHARED_MEDIA_STATE.get()?;
    let st = slot.lock().ok()?;
    st.library_tracks
        .iter()
        .chain(st.playlists.iter().flat_map(|p| p.tracks.iter()))
        .find(|t| t.title.to_lowercase().contains(&q) || t.artist.to_lowercase().contains(&q))
        .cloned()
}

fn compute_widget_lyric_window(lyrics: &LyricsData, pos_sec: f64) -> (String, String, String) {
    if lyrics.lines.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let mut active_idx = 0usize;
    for (i, line) in lyrics.lines.iter().enumerate() {
        if pos_sec + 0.14 >= line.time_sec {
            active_idx = i;
        } else {
            break;
        }
    }
    let prev = (0..active_idx)
        .rev()
        .find_map(|i| {
            let t = lyrics.lines[i].text.trim();
            if !t.is_empty() { Some(t.to_string()) } else { None }
        })
        .unwrap_or_default();
    let cur_raw = lyrics.lines[active_idx].text.trim();
    let active = if cur_raw.is_empty() {
        "• • •".to_string()
    } else {
        cur_raw.to_string()
    };
    let next = (active_idx + 1..lyrics.lines.len())
        .find_map(|i| {
            let t = lyrics.lines[i].text.trim();
            if !t.is_empty() { Some(t.to_string()) } else { None }
        })
        .unwrap_or_default();
    (prev, active, next)
}

fn push_android_bridge_from_shared(audio: &AudioEngine) {
    let status = audio.status();
    let Some(slot) = SHARED_MEDIA_STATE.get() else {
        return;
    };
    let Ok(st) = slot.lock() else {
        return;
    };
    let (title, artist, album, prev_lyric, active_lyric, next_lyric, cover_path) = if let Some(ref tr) = status.current_track {
        let (pl, al, nl) = if st.lyrics_track_id == tr.id {
            compute_widget_lyric_window(&st.lyrics, status.position_sec)
        } else {
            (String::new(), String::new(), String::new())
        };
        let safe: String = tr
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let cf = st.artwork_dir.join(format!("{}.img", safe));
        let cp = if cf.exists() {
            cf.to_string_lossy().to_string()
        } else {
            String::new()
        };
        (
            uphold_core::content_filter::maybe_censor(&tr.title).into_owned(),
            uphold_core::content_filter::maybe_censor(&tr.artist).into_owned(),
            tr.album
                .as_deref()
                .map(|a| uphold_core::content_filter::maybe_censor(a).into_owned())
                .unwrap_or_default(),
            uphold_core::content_filter::maybe_censor(&pl).into_owned(),
            uphold_core::content_filter::maybe_censor(&al).into_owned(),
            uphold_core::content_filter::maybe_censor(&nl).into_owned(),
            cp,
        )
    } else {
        (
            "UPHOLD".to_string(),
            "Ready to play".to_string(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        )
    };

    let playing = matches!(
        status.state,
        uphold_audio::PlaybackState::Playing | uphold_audio::PlaybackState::Buffering
    );
    let buffering = status.state == uphold_audio::PlaybackState::Buffering;

    let queue_items: Vec<uphold_core::media_bridge::AndroidBrowseItem> = audio
        .queue()
        .into_iter()
        .take(40)
        .map(|t| uphold_core::media_bridge::AndroidBrowseItem {
            id: t.id,
            title: uphold_core::content_filter::maybe_censor(&t.title).into_owned(),
            subtitle: uphold_core::content_filter::maybe_censor(&t.artist).into_owned(),
        })
        .collect();

    let lib_items: Vec<uphold_core::media_bridge::AndroidBrowseItem> = st
        .library_tracks
        .iter()
        .take(60)
        .map(|t| uphold_core::media_bridge::AndroidBrowseItem {
            id: t.id.clone(),
            title: uphold_core::content_filter::maybe_censor(&t.title).into_owned(),
            subtitle: uphold_core::content_filter::maybe_censor(&t.artist).into_owned(),
        })
        .collect();

    let pl_items: Vec<uphold_core::media_bridge::AndroidBrowseItem> = st
        .playlists
        .iter()
        .take(30)
        .map(|p| uphold_core::media_bridge::AndroidBrowseItem {
            id: p.id.clone(),
            title: uphold_core::content_filter::maybe_censor(&p.title).into_owned(),
            subtitle: format!("{} tracks", p.tracks.len()),
        })
        .collect();

    let lyr_items: Vec<uphold_core::media_bridge::AndroidBrowseItem> = if let Some(ref tr) =
        status.current_track
    {
        if st.lyrics_track_id == tr.id {
            st.lyrics
                .lines
                .iter()
                .filter(|l| !l.text.trim().is_empty())
                .take(80)
                .map(|l| {
                    let ms = (l.time_sec.max(0.0) * 1000.0).round() as u64;
                    let mins = (l.time_sec.max(0.0) as u64) / 60;
                    let secs = (l.time_sec.max(0.0) as u64) % 60;
                    uphold_core::media_bridge::AndroidBrowseItem {
                        id: format!("seek:{}", ms),
                        title: uphold_core::content_filter::maybe_censor(l.text.trim()).into_owned(),
                        subtitle: format!("{}:{:02}", mins, secs),
                    }
                })
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    drop(st);

    uphold_core::media_bridge::notify_android_media_snapshot(
        uphold_core::media_bridge::AndroidMediaSnapshot {
            title,
            artist,
            album,
            prev_lyric,
            active_lyric,
            next_lyric,
            cover_path,
            playing,
            buffering,
            duration_ms: (status.duration_sec.max(0.0) * 1000.0).round() as i64,
        },
        (status.position_sec.max(0.0) * 1000.0).round() as i64,
    );

    uphold_core::media_bridge::notify_android_browse_catalog(
        &uphold_core::media_bridge::AndroidBrowseCatalog {
            queue: queue_items,
            library: lib_items,
            playlists: pl_items,
            lyrics: lyr_items,
        },
    );
}

static LAST_UI_FRAME_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl eframe::App for UpholdApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        UpholdApp::update(self, ctx);
    }
}

impl UpholdApp {
    pub fn update(&mut self, ctx: &egui::Context) {
        LAST_UI_FRAME_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::Relaxed);
        i18n::set_active_language(&self.config.general.language);
        let is_px_lang = self.config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
        widgets::ensure_fonts_for_language(ctx, &self.config.general.language, is_px_lang);
        if let Some((pl_query, want_repeat, want_shuffle)) = self.pending_startup_playlist.take() {
            let q = pl_query.trim().to_lowercase();
            if let Some(pl) = self.playlists.iter().find(|p| p.title.trim().to_lowercase() == q).cloned()
                .or_else(|| self.playlists.iter().find(|p| p.title.to_lowercase().contains(&q)).cloned())
            {
                if !pl.tracks.is_empty() {
                    self.loading_stage = None;
                    self.selected_playlist_id = Some(pl.id.clone());
                    self.current_view = NavView::Playlists;
                    self.audio.set_repeat(want_repeat);
                    self.audio.set_shuffle(want_shuffle);
                    let mut tracks = pl.tracks.clone();
                    if want_shuffle && tracks.len() > 1 {
                        let seed = now_epoch_ms();
                        let start_idx = (seed as usize) % tracks.len();
                        tracks.rotate_left(start_idx);
                    }
                    let first = tracks[0].clone();
                    self.audio.set_playlist_queue(tracks);
                    if self.audio.status().volume <= 0.01 {
                        self.audio.set_volume(0.65);
                    }
                    self.start_or_resolve_track(ctx, first);
                    info!("Auto-started playlist '{}' (repeat={}, shuffle={})", pl.title, want_repeat, want_shuffle);
                }
            }
        }
        let pre_status = self.audio.status();
        let was_playing_before_update = pre_status.state == uphold_audio::PlaybackState::Playing;
        let mut auto_next_track = self.audio.update();
        if auto_next_track.is_none()
            && was_playing_before_update
            && self.config.playback.autoplay_recommendations
            && !self.audio.is_repeat()
            && self.audio.queue().is_empty()
            && self.audio.status().state == uphold_audio::PlaybackState::Stopped
        {
            if let Some(ref finished_tr) = pre_status.current_track {
                let artist_low = finished_tr.artist.to_lowercase();
                let candidate = self
                    .library_tracks
                    .iter()
                    .find(|t| t.id != finished_tr.id && t.artist.to_lowercase() == artist_low)
                    .or_else(|| {
                        if self.library_tracks.len() > 1 {
                            let idx = (now_epoch_ms() as usize) % self.library_tracks.len();
                            self.library_tracks
                                .iter()
                                .cycle()
                                .skip(idx)
                                .take(self.library_tracks.len())
                                .find(|t| t.id != finished_tr.id)
                        } else {
                            None
                        }
                    })
                    .cloned();
                if let Some(rec) = candidate {
                    auto_next_track = Some(rec);
                }
            }
        }
        if self.config.playback.gapless_playback && pre_status.state == uphold_audio::PlaybackState::Playing {
            let rem = pre_status.duration_sec - pre_status.position_sec;
            if pre_status.duration_sec > 15.0 && rem > 0.5 && rem <= 12.0 {
                if let Some(next_tr) = self.audio.queue().first().cloned() {
                    if rem <= 5.0
                        && self.config.playback.crossfade_seconds == 0
                        && !self.audio.is_gapless_queued_for(&next_tr.id)
                    {
                        let ready_path = next_tr
                            .local_path
                            .as_ref()
                            .map(PathBuf::from)
                            .filter(|p| p.exists())
                            .or_else(|| {
                                let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                                let svc = YtDlpService::new(&ytdlp_bin, &self.config.storage.cache_dir);
                                svc.get_cached_path(&next_tr.id)
                            });
                        if let Some(p) = ready_path {
                            let _ = self.audio.queue_gapless_file(next_tr.clone(), &p);
                        }
                    }
                    if !next_tr.is_local
                        && !self.cached_track_ids.contains(&next_tr.id)
                        && self.gapless_prewarm_id.as_deref() != Some(next_tr.id.as_str())
                    {
                        self.gapless_prewarm_id = Some(next_tr.id.clone());
                        let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                        let cache_dir = self.config.storage.cache_dir.clone();
                        let quality = self.config.playback.audio_quality;
                        let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                        let tx = self.playback_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                            let lossless_url = lossless_api_url.trim();
                            let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                            if service.download_and_cache_with_source(&next_tr, quality, lossless_opt).is_ok() {
                                let _ = tx.send(AsyncPlaybackMsg::OfflineDownloadReady {
                                    track_id: next_tr.id,
                                    title: next_tr.title,
                                    silent: true,
                                });
                                ctx_c.request_repaint();
                            }
                        });
                    }
                }
            }
        }
        self.covers.poll_updates(ctx);

        while let Ok(msg) = self.playback_rx.try_recv() {
            match msg {
                AsyncPlaybackMsg::ChunkedM4aStreamReady { track_id, stream, dl_state } => {
                    let cur_track = self.audio.status().current_track;
                    let cur_id = cur_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id) {
                        info!("Instant M4A chunk 0 ready for {}, starting progressive playback", track_id);
                        if let Err(e) = self.audio.play_chunked_m4a_stream(stream, dl_state.clone()) {
                            log::warn!("Instant M4A decode fallback for {}: {}", track_id, e);
                            dl_state.cancel();
                            if let Some(tr) = cur_track {
                                let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                                let cache_dir = self.config.storage.cache_dir.clone();
                                let quality = self.config.playback.audio_quality;
                                let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                                let tx = self.playback_tx.clone();
                                let ctx_c = ctx.clone();
                                std::thread::spawn(move || {
                                    let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                                    let lossless_url = lossless_api_url.trim();
                                    let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                                    match service.download_and_cache_with_source(&tr, quality, lossless_opt) {
                                        Ok(path) => {
                                            let _ = tx.send(AsyncPlaybackMsg::AudioReady { track_id: tr.id, path });
                                        }
                                        Err(err) => {
                                            let _ = tx.send(AsyncPlaybackMsg::DownloadFailed { track_id: tr.id, error: err.to_string() });
                                        }
                                    }
                                    ctx_c.request_repaint();
                                });
                            }
                        }
                    } else {
                        dl_state.cancel();
                    }
                }
                AsyncPlaybackMsg::ListenRoomJoined(res) => {
                    self.listen_together.busy = false;
                    match res {
                        Ok(room) => {
                            self.listen_together.status_msg = Some(format!("Joined room {}", room.code));
                            self.listen_together.is_host = false;
                            let cur_status = self.audio.status();
                            let cur_id = cur_status.current_track.as_ref().map(|t| t.id.as_str()).unwrap_or("");
                            if !room.track_id.is_empty() && cur_id != room.track_id {
                                self.listen_together.pending_listen_seek =
                                    (room.position_sec > 0.5).then(|| (room.track_id.clone(), room.position_sec));
                                let mut tr = Track::new(&room.track_id, &room.track_title, &room.track_artist);
                                tr.artwork_url = room.artwork_url.clone();
                                tr.duration = room.duration_sec;
                                self.listen_together.applying_room_sync = true;
                                self.listen_together.expected_track_id = room.track_id.clone();
                                self.start_or_resolve_track(ctx, tr);
                                self.listen_together.applying_room_sync = false;
                            } else if !room.track_id.is_empty() && room.position_sec > 0.5 {
                                self.audio.seek(room.position_sec);
                            }
                            if !room.is_playing && self.audio.status().state == uphold_audio::PlaybackState::Playing {
                                self.audio.pause();
                            }
                            self.prewarm_listen_queue(ctx, &room.queue);
                            self.listen_together.active_room = Some(room);
                        }
                        Err(e) => {
                            if let Some(sock) = self.listen_together.socket.take() {
                                sock.close(false);
                            }
                            self.listen_together.active_room = None;
                            self.listen_together.status_msg = Some(e);
                        }
                    }
                }
                AsyncPlaybackMsg::ListenRoomEvent { event, room } => {
                    if !self.listen_together.is_host && self.listen_together.active_room.is_some() {
                        let cur_status = self.audio.status();
                        let cur_id = cur_status.current_track.as_ref().map(|t| t.id.as_str()).unwrap_or("");
                        if (event == "track_change" || cur_id != room.track_id) && !room.track_id.is_empty() {
                            if cur_id != room.track_id {
                                let mut tr = Track::new(&room.track_id, &room.track_title, &room.track_artist);
                                tr.artwork_url = room.artwork_url.clone();
                                tr.duration = room.duration_sec;
                                self.listen_together.applying_room_sync = true;
                                self.listen_together.expected_track_id = room.track_id.clone();
                                self.start_or_resolve_track(ctx, tr);
                                self.listen_together.applying_room_sync = false;
                            }
                        }
                        if !room.track_id.is_empty() {
                            let post_state = self.audio.status().state;
                            if room.is_playing && post_state == uphold_audio::PlaybackState::Paused {
                                self.audio.resume();
                            } else if !room.is_playing && post_state == uphold_audio::PlaybackState::Playing {
                                self.audio.pause();
                            }
                        }
                        self.prewarm_listen_queue(ctx, &room.queue);
                        self.listen_together.active_room = Some(room);
                    }
                }
                AsyncPlaybackMsg::ListenRoomEnded(reason) => {
                    self.listen_together.busy = false;
                    self.listen_together.socket = None;
                    self.listen_together.active_room = None;
                    self.listen_together.expected_track_id.clear();
                    self.listen_together.status_msg = Some(reason);
                }
                AsyncPlaybackMsg::ListenRoomStatus(msg) => {
                    self.listen_together.status_msg = Some(msg);
                }
                AsyncPlaybackMsg::ChunkedStreamReady { track_id, stream, dl_state } => {
                    let cur_track = self.audio.status().current_track;
                    let cur_id = cur_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id) {
                        info!("Chunk 0 ready for {}, starting chunked playback", track_id);
                        if let Err(e) = self.audio.play_chunked_stream(stream, dl_state.clone()) {
                            log::warn!("Chunked stream decode error for {}, falling back to full download: {}", track_id, e);
                            dl_state.cancel();
                            if let Some(tr) = cur_track {
                                let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                                let cache_dir = self.config.storage.cache_dir.clone();
                                let quality = self.config.playback.audio_quality;
                                let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                                let tx = self.playback_tx.clone();
                                let ctx_c = ctx.clone();
                                std::thread::spawn(move || {
                                    let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                                    let lossless_url = lossless_api_url.trim();
                                    let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                                    match service.download_and_cache_with_source(&tr, quality, lossless_opt) {
                                        Ok(path) => {
                                            let _ = tx.send(AsyncPlaybackMsg::AudioReady {
                                                track_id: tr.id,
                                                path,
                                            });
                                        }
                                        Err(err) => {
                                            let _ = tx.send(AsyncPlaybackMsg::DownloadFailed {
                                                track_id: tr.id,
                                                error: err.to_string(),
                                            });
                                        }
                                    }
                                    ctx_c.request_repaint();
                                });
                            }
                        } else if let Some((ref sid, spos)) = self.listen_together.pending_listen_seek {
                            if sid == &track_id && spos > 0.5 {
                                self.audio.seek(spos);
                                self.listen_together.pending_listen_seek = None;
                            }
                        }
                    } else {
                        dl_state.cancel();
                    }
                }
                AsyncPlaybackMsg::AudioReady { track_id, path } => {
                    if !self.cached_track_ids.contains(&track_id) {
                        let mut next = (*self.cached_track_ids).clone();
                        next.insert(track_id.clone());
                        self.cached_track_ids = std::sync::Arc::new(next);
                        ctx.data_mut(|d| {
                            d.insert_temp(
                                egui::Id::new("uphold_cached_track_ids"),
                                std::sync::Arc::clone(&self.cached_track_ids),
                            );
                        });
                    }
                    let cur_id = self.audio.status().current_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id) {
                        info!("Async audio download ready for {}: {:?}", track_id, path);
                        let start_at = if let Some((ref sid, spos)) = self.listen_together.pending_listen_seek {
                            if sid == &track_id && spos > 0.5 {
                                let d = Duration::from_secs_f64(spos);
                                self.listen_together.pending_listen_seek = None;
                                d
                            } else {
                                Duration::ZERO
                            }
                        } else {
                            Duration::ZERO
                        };
                        if let Err(e) = self.audio.play_file_at(&path, start_at) {
                            log::warn!("Async play_file_at failed for {}: {}", track_id, e);
                            self.audio.stop();
                        }
                    }
                    if !self.config.storage.keep_downloaded_cache || self.config.storage.max_cache_gb > 0 {
                        let cdir = self.config.storage.cache_dir.clone();
                        let adir = self.config.storage.artwork_dir.clone();
                        let keep = self.config.storage.keep_downloaded_cache;
                        let max_gb = self.config.storage.max_cache_gb;
                        let pin = cur_id.or(Some(track_id));
                        let tx_s = self.playback_tx.clone();
                        let ctx_s = ctx.clone();
                        std::thread::spawn(move || {
                            enforce_audio_cache_policy(&cdir, keep, max_gb, pin.as_deref());
                            let a = dir_size_bytes(&cdir);
                            let b = dir_size_bytes(&adir);
                            let ids = scan_cached_track_ids(&cdir);
                            let _ = tx_s.send(AsyncPlaybackMsg::CacheStatsReady(a, b, ids));
                            ctx_s.request_repaint();
                        });
                    }
                }
                AsyncPlaybackMsg::OfflineDownloadReady { track_id, title, silent } => {
                    let mut next = (*self.cached_track_ids).clone();
                    next.insert(track_id);
                    self.cached_track_ids = std::sync::Arc::new(next);
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::new("uphold_cached_track_ids"),
                            std::sync::Arc::clone(&self.cached_track_ids),
                        );
                    });
                    if !silent {
                        self.action_toast = Some((
                            format!("Downloaded \"{}\" for offline", title),
                            false,
                            std::time::Instant::now(),
                        ));
                    }
                }
                AsyncPlaybackMsg::CacheStatsReady(audio_b, art_b, cached_ids) => {
                    self.cache_stats = (audio_b, art_b);
                    self.cached_track_ids = std::sync::Arc::new(cached_ids);
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::new("uphold_cached_track_ids"),
                            std::sync::Arc::clone(&self.cached_track_ids),
                        );
                    });
                }
                AsyncPlaybackMsg::LyricsReady { track_id, lyrics } => {
                    let is_px = self.config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
                    for l in lyrics.lines.iter().take(12) {
                        widgets::ensure_extended_fonts_for_text(ctx, &l.text, is_px);
                    }
                    let cur_id = self.audio.status().current_track.as_ref().map(|t| t.id.clone());
                    if self.config.playback.block_explicit_content
                        && cur_id.as_deref() == Some(&track_id)
                        && uphold_core::content_filter::is_explicit_lyrics(&lyrics)
                    {
                        if let Some(next_tr) = self.audio.pop_next() {
                            self.start_or_resolve_track(ctx, next_tr);
                        } else {
                            self.audio.stop();
                        }
                        self.preload_toast = Some((
                            "Explicit song skipped by Content Filter".to_string(),
                            1,
                            1,
                            std::time::Instant::now(),
                        ));
                    } else {
                        update_shared_lyrics(&track_id, lyrics.clone());
                        if cur_id.as_deref() == Some(&track_id) {
                            info!("Async lyrics ready for {}: {} synced lines from {}", track_id, lyrics.lines.len(), lyrics.source);
                            self.lyrics = lyrics;
                        }
                    }
                }
                AsyncPlaybackMsg::LyricCandidatesReady { track_id, candidates } => {
                    let cur_id = self.audio.status().current_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id) {
                        self.lyric_candidates = candidates;
                        self.lyric_picker_loading = false;
                    }
                }
                AsyncPlaybackMsg::AudioCandidatesReady { track_id, candidates } => {
                    if self.audio_picker_track.as_ref().map(|t| t.id.as_str()) == Some(&track_id) {
                        self.audio_candidates = candidates;
                        self.audio_picker_loading = false;
                    }
                }
                AsyncPlaybackMsg::DownloadFailed { track_id, error } => {
                    log::warn!("Async audio download failed for {}: {}", track_id, error);
                    let cur_id = self.audio.status().current_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id)
                        && self.audio.status().state == uphold_audio::PlaybackState::Buffering
                    {
                        self.audio.stop();
                    }
                }
                AsyncPlaybackMsg::ArtistProfileReady(mut artist) => {
                    if let Some(ref prev) = self.active_artist {
                        if artist.top_tracks.is_empty() && !prev.top_tracks.is_empty() {
                            artist.top_tracks = prev.top_tracks.clone();
                        }
                        if artist.albums.is_empty() && !prev.albums.is_empty() {
                            artist.albums = prev.albums.clone();
                        }
                        if artist.image_url.is_none() {
                            artist.image_url = prev.image_url.clone();
                        }
                    }
                    self.covers.ensure_artist_cover(ctx, &artist);
                    for t in &artist.top_tracks {
                        self.covers.ensure_track_cover(ctx, t);
                    }
                    for a in &artist.albums {
                        self.covers.ensure_album_cover(ctx, a);
                    }
                    self.active_artist = Some(artist);
                    self.artist_loading = false;
                }
                AsyncPlaybackMsg::AlbumTracksReady(mut tracks) => {
                    for t in &mut tracks {
                        if let Some(existing) = self.library_tracks.iter().find(|lt| lt.id == t.id) {
                            t.liked = existing.liked;
                        }
                        self.covers.ensure_track_cover(ctx, t);
                    }
                    if let Some(ref mut alb) = self.active_album {
                        if alb.artwork_url.is_none() {
                            alb.artwork_url = tracks.first().and_then(|t| t.artwork_url.clone());
                        }
                        alb.tracks = tracks;
                        self.covers.ensure_album_cover(ctx, alb);
                    }
                    self.album_loading = false;
                }
                AsyncPlaybackMsg::SearchReady { seq, query: _, mut result } => {
                    if seq == self.search_seq {
                        for t in &mut result.tracks {
                            if let Some(existing) = self.library_tracks.iter().find(|lt| lt.id == t.id) {
                                t.liked = existing.liked;
                            }
                            self.covers.ensure_track_cover(ctx, t);
                        }
                        for a in &result.artists {
                            self.covers.ensure_artist_cover(ctx, a);
                        }
                        for alb in &result.albums {
                            self.covers.ensure_album_cover(ctx, alb);
                        }
                        self.search_results_tracks = result.tracks;
                        self.search_results_artists = result.artists;
                        self.search_results_albums = result.albums;
                        self.search_loading = false;
                    }
                }
                AsyncPlaybackMsg::AiSuggestionsReady(res) => match res {
                    Ok(list) => {
                        self.ai_suggestions = list;
                        self.ai_status = None;
                    }
                    Err(e) => {
                        self.ai_status = Some(e);
                    }
                },
                AsyncPlaybackMsg::AuthReady {
                    result,
                    is_signup,
                    session_path,
                } => match result {
                    Ok(sess) => {
                        firebase::save_session(&session_path, &sess);
                        self.firebase_session = Some(sess.clone());
                        if is_signup {
                            self.pending_guest_sync = false;
                            let un_label = sess.username.as_deref().unwrap_or(&sess.email);
                            let msg = if self.playlists.is_empty() {
                                format!("Account created: @{}", un_label)
                            } else {
                                format!(
                                    "Account @{} created & syncing {} playlist(s)...",
                                    un_label,
                                    self.playlists.len()
                                )
                            };
                            self.auth_status = Some(msg);
                            let sess_c = sess.clone();
                            let pls_c = self.playlists.clone();
                            let sync_stats = self.config.general.collect_listening_stats
                                && self.config.general.sync_listening_stats;
                            let liked_c: Vec<Track> = self
                                .library_tracks
                                .iter()
                                .filter(|t| t.liked || (sync_stats && t.play_count > 0))
                                .cloned()
                                .collect();
                            let cfg_c = self.config.clone();
                            let tx = self.playback_tx.clone();
                            let ctx_c = ctx.clone();
                            let un_owned = un_label.to_string();
                            std::thread::spawn(move || {
                                for pl in &pls_c {
                                    let _ = firebase::sync_playlist(&sess_c, pl, &pl.tracks);
                                }
                                for t in &liked_c {
                                    let _ = firebase::sync_song_with_stats(&sess_c, t, sync_stats);
                                }
                                let _ = firebase::sync_user_settings(&sess_c, &cfg_c);
                                let _ = tx.send(AsyncPlaybackMsg::CloudSyncReady {
                                    snapshot: None,
                                    force_apply_settings: false,
                                    status: format!(
                                        "Account @{} created & cloud data synced!",
                                        un_owned
                                    ),
                                });
                                ctx_c.request_repaint();
                            });
                        } else {
                            self.pending_guest_sync = false;
                            let label = format!("Signed in as {}", firebase::display_handle(&sess, &self.config.general.user_name));
                            self.auth_status = Some(format!("{} · Importing cloud account...", label));
                            let sess_c = sess.clone();
                            let pls_c = self.playlists.clone();
                            let sync_stats = self.config.general.collect_listening_stats
                                && self.config.general.sync_listening_stats;
                            let liked_c: Vec<Track> = self
                                .library_tracks
                                .iter()
                                .filter(|t| t.liked || (sync_stats && t.play_count > 0))
                                .cloned()
                                .collect();
                            let cfg_c = self.config.clone();
                            let tx = self.playback_tx.clone();
                            let ctx_c = ctx.clone();
                            std::thread::spawn(move || {
                                match firebase::login_and_sync_all(&sess_c, &pls_c, &liked_c, &cfg_c) {
                                    Ok(snap) => {
                                        let pl_n = snap.playlists.len();
                                        let liked_n = snap.songs.iter().filter(|s| s.liked).count();
                                        let _ = tx.send(AsyncPlaybackMsg::CloudSyncReady {
                                            snapshot: Some(snap),
                                            force_apply_settings: true,
                                            status: format!(
                                                "{} · Imported {} playlist(s) & {} liked song(s)",
                                                label, pl_n, liked_n
                                            ),
                                        });
                                    }
                                    Err(err) => {
                                        let _ = tx.send(AsyncPlaybackMsg::CloudSyncReady {
                                            snapshot: None,
                                            force_apply_settings: false,
                                            status: format!("{} ({})", label, err),
                                        });
                                    }
                                }
                                ctx_c.request_repaint();
                            });
                        }
                    }
                    Err(e) => self.auth_status = Some(e),
                },
                AsyncPlaybackMsg::PasswordChanged {
                    result,
                    session_path,
                } => match result {
                    Ok(sess) => {
                        firebase::save_session(&session_path, &sess);
                        self.firebase_session = Some(sess);
                        self.auth_status = Some("Password updated successfully.".to_string());
                    }
                    Err(e) => self.auth_status = Some(e),
                },
                AsyncPlaybackMsg::ProfileReady {
                    session,
                    session_path,
                } => {
                    firebase::save_session(&session_path, &session);
                    let synced_name = firebase::effective_display_name(Some(&session), &self.config.general.user_name);
                    if !synced_name.is_empty() && synced_name != self.config.general.user_name {
                        self.config.general.user_name = synced_name;
                    }
                    self.firebase_session = Some(session);
                }
                AsyncPlaybackMsg::CloudSyncReady {
                    snapshot,
                    force_apply_settings,
                    status,
                } => {
                    if let Some(snap) = snapshot {
                        let session_path = self
                            .config
                            .storage
                            .database_path
                            .with_file_name("firebase_session.json");
                        firebase::save_session(&session_path, &snap.session);
                        self.firebase_session = Some(snap.session);

                        let mut changed = false;
                        for tr in snap.songs {
                            let _ = self.db.upsert_track(&tr);
                            let _ = self.db.set_track_liked(&tr.id, tr.liked);
                            changed = true;
                        }
                        for (cpl, ctracks) in snap.playlists {
                            if self
                                .db
                                .upsert_cloud_playlist(
                                    &cpl.id,
                                    &cpl.title,
                                    cpl.artwork_url.as_deref(),
                                )
                                .is_ok()
                            {
                                let _ = self
                                    .db
                                    .set_playlist_flags(&cpl.id, cpl.pinned, cpl.favorited);
                                let mut tids = Vec::with_capacity(ctracks.len());
                                for tr in ctracks {
                                    let _ = self.db.upsert_track(&tr);
                                    tids.push(tr.id);
                                }
                                let _ = self.db.replace_playlist_tracks(&cpl.id, &tids);
                                changed = true;
                            }
                        }
                        if let Some(cloud_cfg) = snap.settings {
                            if force_apply_settings
                                || self.config.general.settings_updated_at.is_empty()
                                || cloud_cfg.updated_at > self.config.general.settings_updated_at
                            {
                                cloud_cfg.apply_to_config(&mut self.config);
                                self.apply_config_to_engine();
                                self.audio.set_speed(self.config.playback.default_speed);
                                let _ = self.config.save(&self.config_path);
                            }
                        } else {
                            self.sync_settings_to_cloud();
                        }
                        let synced_name = firebase::effective_display_name(
                            self.firebase_session.as_ref(),
                            &self.config.general.user_name,
                        );
                        if !synced_name.is_empty() && synced_name != self.config.general.user_name {
                            self.config.general.user_name = synced_name;
                        }
                        if changed {
                            self.refresh_data();
                            if let Ok(st) = self.db.get_listening_stats() {
                                self.cached_stats = st;
                            }
                            if self.selected_playlist_id.is_none() {
                                self.selected_playlist_id = self.playlists.first().map(|p| p.id.clone());
                            }
                            for pl in self.playlists.iter().take(16) {
                                self.covers.ensure_playlist_cover(ctx, pl);
                                if let Some(first) = pl.tracks.first() {
                                    self.covers.ensure_track_cover(ctx, first);
                                }
                            }
                            for t in self.library_tracks.iter().filter(|t| t.liked).take(40) {
                                self.covers.ensure_track_cover(ctx, t);
                            }
                        }
                    }
                    self.auth_status = Some(status);
                }
                AsyncPlaybackMsg::EncoreReportReady(rep) => {
                    self.encore_loading = false;
                    self.encore_report = Some(rep);
                }
                AsyncPlaybackMsg::LocalScanReady(local_files) => {
                    for t in &local_files {
                        let _ = self.db.upsert_track(t);
                    }
                    let _ = self.db.deduplicate_local_tracks();
                    self.refresh_data();
                }
                AsyncPlaybackMsg::PreloadProgress {
                    playlist_title,
                    done,
                    total,
                } => {
                    self.preload_toast = Some((playlist_title, done, total, std::time::Instant::now()));
                }
                AsyncPlaybackMsg::UpdateAvailable {
                    version,
                    download_url,
                    notes,
                } => {
                    self.available_update = Some((version, download_url, notes));
                }
                AsyncPlaybackMsg::DiscoveryReady(feed) => {
                    self.discovery_in_flight = false;
                    self.last_discovery_sig = feed.history_sig.clone();
                    for alb in feed.featured_releases.iter().take(12) {
                        self.covers.ensure_album_cover(ctx, alb);
                    }
                    for t in feed.top_picks.iter().take(25) {
                        self.covers.ensure_track_cover(ctx, t);
                    }
                    for t in feed.trending_tracks.iter().take(12) {
                        self.covers.ensure_track_cover(ctx, t);
                    }
                    self.discovery_feed = feed;
                }
            }
        }

        let cur_disc_sig = discovery::compute_history_sig(&self.recently_played);
        if !self.discovery_in_flight && cur_disc_sig != self.last_discovery_sig {
            self.last_discovery_sig = cur_disc_sig;
            self.spawn_discovery_refresh(ctx, false);
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("uphold_slider_drag")));
        }

        if let Some(stage) = self.loading_stage {
            if !self.loading_covers_queued {
                self.loading_covers_queued = true;
                if !self.config.appearance.simple_mode && !self.config.appearance.eco_mode {
                    for tr in self.recently_played.iter().take(3) {
                        self.covers.ensure_track_cover(ctx, tr);
                    }
                    for tr in self.discovery_feed.top_picks.iter().take(3) {
                        self.covers.ensure_track_cover(ctx, tr);
                    }
                    for pl in self.playlists.iter().take(3) {
                        self.covers.ensure_playlist_cover(ctx, pl);
                    }
                }
            }
            self.covers.poll_updates(ctx);
            let dt = ctx.input(|i| i.stable_dt).clamp(0.004, 0.033);
            self.loading_progress += dt * 0.45;
            let pending = self.covers.pending_count();
            if self.loading_progress < 0.25 {
                self.loading_stage = Some(crate::i18n::t("Connecting to SQLite audio database..."));
            } else if self.loading_progress < 0.52 {
                self.loading_stage = Some(crate::i18n::t("Warming native audio engine..."));
            } else if self.loading_progress < 0.84 || (pending > 0 && self.loading_progress < 2.6) {
                self.loading_stage = Some(crate::i18n::t("Loading album & playlist artwork..."));
            } else if self.loading_progress < 1.0 {
                self.loading_stage = Some(crate::i18n::t("Preparing your space..."));
            } else {
                self.loading_stage = None;
            }

            render_loading_screen(ctx, self.loading_progress.clamp(0.0, 1.0), stage, self.covers.get_logo());
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            return;
        }

        self.covers.begin_frame();
        let eco_mode = self.config.appearance.eco_mode;
        widgets::set_visual_flags(
            self.config.appearance.disable_ambient_glow || eco_mode,
            self.config.appearance.blur_enabled && !eco_mode && !self.config.appearance.simple_mode,
            self.config.appearance.animations_enabled && !self.config.appearance.simple_mode && !eco_mode,
            self.config.appearance.compact_mode,
        );
        let palette = ThemePalette::from_config(&self.config.appearance);
        let style_key = (
            self.config.appearance.theme,
            self.config.appearance.accent_color.clone(),
            self.config.appearance.custom_primary.clone(),
            self.config.appearance.custom_secondary.clone(),
            self.config.appearance.custom_background.clone(),
            self.config.appearance.custom_text.clone(),
            self.config.appearance.simple_mode,
            self.config.appearance.compact_mode,
            self.config.appearance.animations_enabled,
        );
        if style_key != self.last_style_key {
            theme::apply_style(
                ctx,
                &palette,
                self.config.appearance.compact_mode,
                self.config.appearance.animations_enabled && !self.config.appearance.simple_mode,
            );
            self.last_style_key = style_key;
        }

        let audio_status = self.audio.status();
        let is_active_playback = matches!(
            audio_status.state,
            uphold_audio::PlaybackState::Playing | uphold_audio::PlaybackState::Buffering
        );
        let mut on_play_track: Option<Track> = None;
        let mut queue_already_set = false;
        let mut on_prev_next: Option<bool> = None;

        let platform_events = self.platform.poll_events();
        for pev in &platform_events {
            match pev {
                PlatformEvent::TraySetVisible(visible) => {
                    self.hidden_to_tray = !visible;
                    self.bg_hidden_flag.store(self.hidden_to_tray, std::sync::atomic::Ordering::Relaxed);
                    if *visible {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        platform::restore_and_focus_window();
                    } else {
                        #[cfg(target_os = "windows")]
                        platform::hide_main_window_to_tray();
                        #[cfg(not(target_os = "windows"))]
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        self.dynamic_island.lock().state.topmost_frames = 10;
                    }
                }
                PlatformEvent::TrayQuit => {
                    self.flush_volume_save_now();
                    self.audio.stop();
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    std::process::exit(0);
                }
                PlatformEvent::Play => {
                    let st = self.audio.status();
                    if st.state == uphold_audio::PlaybackState::Paused {
                        self.audio.resume();
                    } else if st.state == uphold_audio::PlaybackState::Stopped {
                        if let Some(tr) = st.current_track {
                            on_play_track = Some(tr);
                            queue_already_set = true;
                        }
                    }
                }
                PlatformEvent::Pause => self.audio.pause(),
                PlatformEvent::Toggle => {
                    let st = self.audio.status();
                    if st.state == uphold_audio::PlaybackState::Stopped {
                        if let Some(tr) = st.current_track {
                            on_play_track = Some(tr);
                            queue_already_set = true;
                        }
                    } else {
                        self.audio.toggle_play();
                    }
                }
                PlatformEvent::Next => on_prev_next = Some(true),
                PlatformEvent::Previous => on_prev_next = Some(false),
                PlatformEvent::Stop => self.audio.stop(),
            }
        }

        while let Some(cmd) = uphold_core::media_bridge::pop_media_command() {
            match cmd {
                uphold_core::media_bridge::MediaCommand::Play => {
                    let st = self.audio.status();
                    if st.state == uphold_audio::PlaybackState::Paused {
                        self.audio.resume();
                    } else if st.state == uphold_audio::PlaybackState::Stopped {
                        if let Some(tr) = st.current_track.or_else(|| self.library_tracks.first().cloned()) {
                            on_play_track = Some(tr);
                            queue_already_set = true;
                        }
                    }
                }
                uphold_core::media_bridge::MediaCommand::Pause => self.audio.pause(),
                uphold_core::media_bridge::MediaCommand::PlayPause => {
                    let st = self.audio.status();
                    if st.state == uphold_audio::PlaybackState::Stopped {
                        if let Some(tr) = st.current_track.or_else(|| self.library_tracks.first().cloned()) {
                            on_play_track = Some(tr);
                            queue_already_set = true;
                        }
                    } else {
                        self.audio.toggle_play();
                    }
                }
                uphold_core::media_bridge::MediaCommand::Stop => self.audio.stop(),
                uphold_core::media_bridge::MediaCommand::SeekToMs(ms) => {
                    self.audio.seek((ms as f64) / 1000.0);
                }
                uphold_core::media_bridge::MediaCommand::Next => on_prev_next = Some(true),
                uphold_core::media_bridge::MediaCommand::Previous => on_prev_next = Some(false),
                uphold_core::media_bridge::MediaCommand::PlayTrackId(tid) => {
                    if let Some((track, upcoming)) = shared_find_track_and_queue(&tid, &self.audio) {
                        if !upcoming.is_empty() {
                            self.audio.set_queue(upcoming);
                        }
                        on_play_track = Some(track);
                        queue_already_set = true;
                    }
                }
                uphold_core::media_bridge::MediaCommand::PlayPlaylistId(pid) => {
                    if let Some(pl) = self.playlists.iter().find(|p| p.id == pid) {
                        let tracks = pl.tracks.clone();
                        if !tracks.is_empty() {
                            self.active_playlist_source = Some((pl.id.clone(), pl.title.clone()));
                            self.selected_playlist_id = Some(pid);
                            self.audio.set_playlist_queue(tracks);
                            on_play_track = self.audio.pop_next();
                            queue_already_set = true;
                        }
                    }
                }
                uphold_core::media_bridge::MediaCommand::PlaySearchQuery(query) => {
                    if let Some(hit) = shared_search_local(&query) {
                        on_play_track = Some(hit);
                        queue_already_set = true;
                    } else {
                        self.search_seq = self.search_seq.wrapping_add(1);
                        let seq = self.search_seq;
                        let ytdlp = self.ytdlp.clone();
                        let tx = self.playback_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            if let Ok(res) = ytdlp.search(&query, 25) {
                                let _ = tx.send(AsyncPlaybackMsg::SearchReady { seq, query, result: res });
                                ctx_c.request_repaint();
                            }
                        });
                    }
                }
            }
        }

        if let SleepTimerMode::Until(deadline) = self.sleep_timer {
            if std::time::Instant::now() >= deadline {
                self.audio.pause();
                self.sleep_timer = SleepTimerMode::Off;
            }
        }

        if let Some(ref cur_tr) = audio_status.current_track {
            if self.lyrics.source == "sample" || self.lyrics.lines.is_empty() {
                if let Some(bg_lyr) = shared_lyrics_for_track(&cur_tr.id) {
                    self.lyrics = bg_lyr;
                }
            }
        }
        let encore_profile_id = self
            .firebase_session
            .as_ref()
            .map(|s| s.uid.as_str())
            .unwrap_or("local");
        self.interval_tracker.tick(
            &self.db,
            encore_profile_id,
            &audio_status,
            self.active_playlist_source.as_ref(),
            self.config.general.collect_listening_stats,
        );
        #[cfg(target_os = "android")]
        if self.last_bridge_push.elapsed() >= std::time::Duration::from_millis(250) {
            self.last_bridge_push = std::time::Instant::now();
            push_android_bridge_from_shared(&self.audio);
        }

        let screen_rect = ctx.screen_rect();
        let is_minimized = ctx.input(|i| i.viewport().minimized == Some(true))
            || screen_rect.width() <= 1.0
            || screen_rect.height() <= 1.0;
        if self.hidden_to_tray || is_minimized {
            if self.hidden_to_tray {
                self.covers.set_hd_allowed(false);
                if !self.cached_local_tracks.is_empty() {
                    self.cached_local_tracks.clear();
                    self.cached_local_tracks.shrink_to_fit();
                }
            }
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("uphold_was_minimized"), true));
            if let Some(is_next) = on_prev_next.take() {
                if let Some(next_or_prev) = self.advance_prev_next(is_next) {
                    on_play_track = Some(next_or_prev);
                }
            } else if on_play_track.is_none() {
                if let Some(auto_t) = auto_next_track {
                    if self.sleep_timer == SleepTimerMode::EndOfTrack {
                        self.audio.stop();
                        self.sleep_timer = SleepTimerMode::Off;
                    } else {
                        on_play_track = Some(auto_t);
                    }
                }
            }
            if let Some(track) = on_play_track.take() {
                self.start_or_resolve_track(ctx, track);
            }
            let refreshed = self.audio.status();
            self.covers.set_pinned_track(refreshed.current_track.as_ref().map(|t| t.id.as_str()));
            if let Some(ref cur_t) = refreshed.current_track {
                self.covers.ensure_track_cover(ctx, cur_t);
            }
            let cur = refreshed.current_track.as_ref();
            let rpc_cov = cur.and_then(|t| self.covers.resolved_url_for_track(t));
            let smtc_cov = cur
                .and_then(|t| self.covers.windows_cover_for_track(t))
                .or_else(|| rpc_cov.clone());
            self.platform.sync_playback(
                cur.map(|t| t.title.as_str()),
                cur.map(|t| t.artist.as_str()),
                cur.and_then(|t| t.album.as_deref()),
                smtc_cov.as_deref(),
                rpc_cov.as_deref(),
                refreshed.position_sec,
                refreshed.duration_sec,
                refreshed.state == uphold_audio::PlaybackState::Playing,
                refreshed.state == uphold_audio::PlaybackState::Paused,
                self.config.general.discord_rpc_enabled,
            );
            self.render_dynamic_island(ctx);
            self.persist_volume_if_dirty();
            let island_rep = if self.config.general.dynamic_island_enabled { 33 } else { 250 };
            ctx.request_repaint_after(std::time::Duration::from_millis(island_rep));
            return;
        }
        let _was_minimized = ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_was_minimized"))).unwrap_or(false);
        let simple_mode = self.config.appearance.simple_mode;
        widgets::set_wavy_progress_enabled(self.config.appearance.wavy_progress_bar);
        widgets::preload_all_fonts_async(ctx, self.config.appearance.theme == theme::ThemeMode::Pixel);
        let cur_limits = (
            self.config.appearance.ram_limit_mb,
            self.config.appearance.cpu_limit_pct.clamp(25, 100),
            simple_mode || self.config.appearance.eco_mode,
        );
        if cur_limits != self.last_resource_limits {
            self.apply_resource_limits();
        }
        let want_hd_fs = self.is_fullscreen && !self.config.appearance.eco_mode;
        let prev_hd_fs_id = egui::Id::new("uphold_prev_hd_fs");
        let prev_hd_fs = ctx.data(|d| d.get_temp::<bool>(prev_hd_fs_id));
        if prev_hd_fs != Some(want_hd_fs) {
            ctx.data_mut(|d| d.insert_temp(prev_hd_fs_id, want_hd_fs));
            self.covers.set_hd_allowed(want_hd_fs);
        }
        self.enforce_ram_budget();
        if self.current_view == NavView::Home && !self.home_embedded_warmed {
            self.home_embedded_warmed = true;
            self.covers.prewarm_embedded_covers(ctx);
        }
        if self.current_view != NavView::LocalMusic && !self.cached_local_tracks.is_empty() {
            self.cached_local_tracks.clear();
            self.cached_local_tracks.shrink_to_fit();
        }
        self.covers.set_pinned_track(audio_status.current_track.as_ref().map(|t| t.id.as_str()));

        let active_art_col = audio_status
            .current_track
            .as_ref()
            .map(|t| self.covers.color_for_track(t));
        let ptr_pos = ctx.input(|i| i.pointer.latest_pos());
        liquid_glass::begin_frame_glass(
            self.config.appearance.liquid_glass_quality,
            ptr_pos,
            active_art_col,
        );
        liquid_glass::set_liquid_theme_active(palette.is_liquid);
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_open_glass_lab"))).unwrap_or(false) {
            self.show_glass_lab = true;
        }

        let cpu_lim = self.config.appearance.cpu_limit_pct.clamp(25, 100);
        let now_time = ctx.input(|i| i.time);
        let window_focused = ctx.input(|i| i.focused);
        self.window_focused = window_focused;
        let user_interacting = ctx.input(|i| {
            i.pointer.any_down()
                || i.pointer.is_moving()
                || i.raw_scroll_delta.length_sq() > 0.1
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)))
        });
        if window_focused && user_interacting {
            self.mini_last_interaction_at = now_time;
        }
        self.mini_actively_interacting = window_focused
            && (user_interacting || (now_time - self.mini_last_interaction_at) < 0.40);
        self.passive_throttle = !user_interacting && !self.is_fullscreen && !self.show_glass_lab && self.pending_monitor_swap == 0;
        let liquid_animating = self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid
            && palette.is_liquid
            && self.config.appearance.animations_enabled
            && !self.config.appearance.eco_mode
            && !simple_mode;
        if self.is_mini_player {
            if window_focused && self.mini_actively_interacting {
                if self.config.appearance.eco_mode {
                    ctx.request_repaint_after(std::time::Duration::from_millis(42));
                } else if self.config.appearance.target_fps == 0 {
                    ctx.request_repaint();
                } else {
                    let fps_cap = self.config.appearance.target_fps.clamp(15, 240);
                    let min_us = (1_000_000u64 / fps_cap as u64).max(1000);
                    ctx.request_repaint_after(std::time::Duration::from_micros(min_us));
                }
            } else if is_active_playback {
                ctx.request_repaint_after(std::time::Duration::from_millis(42));
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(1000));
            }
        } else if !window_focused && self.pending_monitor_swap == 0 {
            let unfocused_ms = if is_active_playback { 143 } else { 1000 };
            ctx.request_repaint_after(std::time::Duration::from_millis(unfocused_ms));
        } else if is_active_playback || self.pending_monitor_swap > 0 || self.show_glass_lab {
            if self.config.appearance.eco_mode || self.passive_throttle {
                ctx.request_repaint_after(std::time::Duration::from_millis(42));
            } else if self.config.appearance.target_fps == 0 {
                ctx.request_repaint();
            } else {
                let fps_cap = self.config.appearance.target_fps.clamp(15, 240);
                let min_us = (1_000_000u64 / fps_cap as u64).max(1000);
                ctx.request_repaint_after(std::time::Duration::from_micros(min_us));
            }
        } else if liquid_animating && window_focused {
            if user_interacting {
                if self.config.appearance.target_fps == 0 {
                    ctx.request_repaint();
                } else {
                    let fps_cap = self.config.appearance.target_fps.clamp(15, 240);
                    let min_us = (1_000_000u64 / fps_cap as u64).max(1000);
                    ctx.request_repaint_after(std::time::Duration::from_micros(min_us));
                }
            } else {
                let idle_liq_ms = if cpu_lim <= 30 { 333 } else { 250 };
                ctx.request_repaint_after(std::time::Duration::from_millis(idle_liq_ms));
            }
        } else {
            let idle_ms = if simple_mode || self.config.appearance.eco_mode || cpu_lim <= 30 { 2200 } else { 1000 };
            ctx.request_repaint_after(std::time::Duration::from_millis(idle_ms));
        }

        if let Some(ref cur_tr) = audio_status.current_track {
            let is_px_now = self.config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
            widgets::ensure_extended_fonts_for_text(ctx, &cur_tr.title, is_px_now);
            widgets::ensure_extended_fonts_for_text(ctx, &cur_tr.artist, is_px_now);
            if self.last_observed_track_id.as_deref() != Some(cur_tr.id.as_str()) {
                self.last_observed_track_id = Some(cur_tr.id.clone());
                self.covers.ensure_track_cover(ctx, cur_tr);
                let ta_key = format!("ta:{}|{}", cur_tr.title.trim().to_lowercase(), cur_tr.artist.trim().to_lowercase());
                let saved = self
                    .db
                    .get_track_lyrics_prefs(&cur_tr.id)
                    .ok()
                    .flatten()
                    .or_else(|| self.db.get_track_lyrics_prefs(&ta_key).ok().flatten());
                let saved_off = saved.as_ref().map(|(_, o)| *o).unwrap_or(0.0);
                self.lyric_offset_sec = saved_off;
                self.last_saved_lyric_offset = saved_off;
                if let Some(lyr) = saved.and_then(|(l, _)| l) {
                    self.lyrics = lyr.clone();
                    update_shared_lyrics(&cur_tr.id, lyr);
                } else {
                    let sample = MetadataScanner::get_sample_lyrics_for_track(&cur_tr.title, &cur_tr.artist);
                    self.lyrics = sample.clone();
                    update_shared_lyrics(&cur_tr.id, sample);
                    let tx_l = self.playback_tx.clone();
                    let ctx_l = ctx.clone();
                    let tid = cur_tr.id.clone();
                    let title = cur_tr.title.clone();
                    let artist = cur_tr.artist.clone();
                    let album = cur_tr.album.clone();
                    let dur = cur_tr.duration;
                    let prov = self.config.playback.lyrics_provider;
                    std::thread::spawn(move || {
                        if let Some(real_lyrics) = MetadataScanner::fetch_lyrics_with_provider(&title, &artist, album.as_deref(), Some(dur), prov) {
                            update_shared_lyrics(&tid, real_lyrics.clone());
                            let _ = tx_l.send(AsyncPlaybackMsg::LyricsReady { track_id: tid, lyrics: real_lyrics });
                            ctx_l.request_repaint();
                        }
                    });
                }
            }
        }
        let cur_id = audio_status.current_track.as_ref().map(|t| t.id.as_str());
        let is_playing = audio_status.state == uphold_audio::PlaybackState::Playing;

        uphold_core::content_filter::set_censor_enabled(self.config.playback.censor_bad_words);
        let is_pixel = self.config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
        if is_pixel != self.last_pixel_font {
            widgets::install_fonts_for_theme(ctx, is_pixel);
            self.last_pixel_font = is_pixel;
        }
        let sync_interval = 900;
        if self.firebase_session.is_some()
            && self.last_cloud_sync.elapsed() >= std::time::Duration::from_secs(sync_interval)
        {
            self.last_cloud_sync = std::time::Instant::now();
            self.spawn_cloud_pull(ctx, "Cloud library synced.");
        }
        self.flush_settings_cloud_if_dirty();

        let mut on_toggle_like: Option<String> = None;
        let mut on_toggle_fs = false;
        let mut on_create_playlist = false;
        let mut on_rescan_local = false;
        let mut on_select_folder = false;
        let mut on_save_config = false;
        let mut on_swap_monitor = !self.hidden_to_tray
            && ctx.input(|i| i.focused && i.modifiers.ctrl && i.key_pressed(egui::Key::M));
        let mut on_finish_setup = false;
        let mut on_commit_transfer: Option<(String, Option<String>, Vec<Track>)> = None;
        let mut on_play_queue_idx: Option<usize> = None;
        let mut on_track_action: Option<widgets::TrackAction> = None;
        let mut on_open_artist: Option<String> = None;
        let mut on_open_album: Option<Album> = None;

        if ctx.input(|i| i.viewport().close_requested()) {
            self.flush_volume_save_now();
            if self.config.general.minimize_to_tray && !self.allow_close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hidden_to_tray = true;
                self.covers.evict_for_tray();
                self.dynamic_island.lock().state.topmost_frames = 10;
                #[cfg(target_os = "windows")]
                platform::hide_main_window_to_tray();
                #[cfg(not(target_os = "windows"))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        self.bg_hidden_flag.store(self.hidden_to_tray, std::sync::atomic::Ordering::Relaxed);

        if let Some(vis_tracks) = ctx.data_mut(|d| {
            d.remove_temp::<Vec<Track>>(egui::Id::new("uphold_visible_cover_tracks"))
        }) {
            for t in &vis_tracks {
                self.covers.ensure_track_cover(ctx, t);
            }
        }
        self.covers.drain_queued_requests(ctx);

        if self.last_cover_scan.elapsed() >= std::time::Duration::from_millis(500) {
            self.last_cover_scan = std::time::Instant::now();
            for pl in &self.playlists {
                self.covers.ensure_playlist_cover(ctx, pl);
                if let Some(first) = pl.tracks.first() {
                    self.covers.ensure_track_cover(ctx, first);
                }
            }
            if let Some(ref cur) = audio_status.current_track {
                self.covers.ensure_track_cover(ctx, cur);
            }
            if let Some(next_tr) = self.audio.queue().first().cloned() {
                self.covers.ensure_track_cover(ctx, &next_tr);
                self.covers.prewarm_hd_track_cover(ctx, &next_tr);
            }
            for t in self.recently_played.iter().take(12) {
                self.covers.ensure_track_cover(ctx, t);
            }
            for t in &self.search_results_tracks {
                self.covers.ensure_track_cover(ctx, t);
            }
            let prefetch_lim = if simple_mode { 6 } else { 18 };
            for alb in self.discovery_feed.featured_releases.iter().take(12) {
                self.covers.ensure_album_cover(ctx, alb);
            }
            for t in self.discovery_feed.top_picks.iter().take(25) {
                self.covers.ensure_track_cover(ctx, t);
            }
            for t in self.discovery_feed.trending_tracks.iter().take(12) {
                self.covers.ensure_track_cover(ctx, t);
            }
            for a in self.search_results_artists.iter().take(prefetch_lim) {
                self.covers.ensure_artist_cover(ctx, a);
            }
            for alb in self.search_results_albums.iter().take(prefetch_lim) {
                self.covers.ensure_album_cover(ctx, alb);
            }
            if let Some(ref art) = self.active_artist {
                self.covers.ensure_artist_cover(ctx, art);
                for t in art.top_tracks.iter().take(prefetch_lim) {
                    self.covers.ensure_track_cover(ctx, t);
                }
                for alb in art.albums.iter().take(prefetch_lim) {
                    self.covers.ensure_album_cover(ctx, alb);
                }
            }
            if let Some(ref alb) = self.active_album {
                self.covers.ensure_album_cover(ctx, alb);
                for t in alb.tracks.iter().take(if simple_mode { 4 } else { 12 }) {
                    self.covers.ensure_track_cover(ctx, t);
                }
            }
        }

        if !self.hidden_to_tray {
        let app_focused = ctx.input(|i| i.focused);
        if app_focused && self.is_fullscreen && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.is_fullscreen = false;
        }
        if app_focused && ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K)) {
            self.is_fullscreen = false;
            self.current_view = NavView::Search;
        }
        if app_focused
            && !ctx.wants_keyboard_input()
            && !self.show_setup_guide
            && self.pending_crash_report.is_none()
            && self.loading_stage.is_none()
        {
            let (space, ctrl_left, ctrl_right, left, right, up, down, key_m, key_f, key_l) =
                ctx.input(|i| {
                    let plain = !i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.command;
                    let ctrl_only = (i.modifiers.ctrl || i.modifiers.command) && !i.modifiers.alt;
                    (
                        plain && i.key_pressed(egui::Key::Space),
                        ctrl_only && i.key_pressed(egui::Key::ArrowLeft),
                        ctrl_only && i.key_pressed(egui::Key::ArrowRight),
                        plain && i.key_pressed(egui::Key::ArrowLeft),
                        plain && i.key_pressed(egui::Key::ArrowRight),
                        plain && i.key_pressed(egui::Key::ArrowUp),
                        plain && i.key_pressed(egui::Key::ArrowDown),
                        plain && i.key_pressed(egui::Key::M),
                        plain && i.key_pressed(egui::Key::F),
                        plain && i.key_pressed(egui::Key::L),
                    )
                });
            if space && audio_status.current_track.is_some() {
                self.audio.toggle_play();
            }
            if ctrl_left {
                on_prev_next = Some(false);
            } else if ctrl_right {
                on_prev_next = Some(true);
            } else if left && audio_status.current_track.is_some() {
                let target = (audio_status.position_sec - 5.0).max(0.0);
                self.audio.seek(target);
            } else if right && audio_status.current_track.is_some() {
                let max_t = audio_status.duration_sec.max(0.0);
                let target = (audio_status.position_sec + 5.0).min(max_t);
                self.audio.seek(target);
            }
            if up {
                let v = (audio_status.volume + 0.05).clamp(0.0, 1.0);
                self.audio.set_volume(v);
                self.config.playback.default_volume = v;
                self.volume_save_dirty_since = Some(std::time::Instant::now());
            } else if down {
                let v = (audio_status.volume - 0.05).clamp(0.0, 1.0);
                self.audio.set_volume(v);
                self.config.playback.default_volume = v;
                self.volume_save_dirty_since = Some(std::time::Instant::now());
            }
            if key_m {
                self.audio.toggle_mute();
            }
            if key_f {
                self.is_fullscreen = !self.is_fullscreen;
            }
            if key_l {
                if let Some(ref cur) = audio_status.current_track {
                    on_toggle_like = Some(cur.id.clone());
                }
            }
        }

        let fs_t = ctx.animate_bool_with_time(egui::Id::new("fullscreen_open_t"), self.is_fullscreen, 0.24);
        let fs_fully_open = self.is_fullscreen && fs_t >= 0.999;

        fn compute_display_lyrics<'a>(
            lyrics: &'a LyricsData,
            playback: &uphold_core::config::PlaybackConfig,
        ) -> std::borrow::Cow<'a, LyricsData> {
            if playback.block_explicit_content && uphold_core::content_filter::is_explicit_lyrics(lyrics) {
                std::borrow::Cow::Owned(LyricsData {
                    found: true,
                    synced: false,
                    source: "filtered".to_string(),
                    plain_lyrics: String::new(),
                    lines: vec![uphold_core::models::LyricLine {
                        time_sec: 0.0,
                        text: "Explicit lyrics hidden by Content Filter".to_string(),
                        words: Vec::new(),
                        romaji: None,
                    }],
                })
            } else if playback.censor_bad_words {
                uphold_core::content_filter::maybe_censor_lyrics(lyrics)
            } else {
                std::borrow::Cow::Borrowed(lyrics)
            }
        }

        let palette = palette;
        let is_mobile = ctx.screen_rect().width() < 640.0;
        let mobile_theme = mobile::tokens::MobileTheme::from_palette(
            &palette,
            self.config.appearance.animations_enabled && !simple_mode,
        );
        let has_active_track = audio_status.current_track.is_some();
        let mobile_fx_active = self.show_audio_fx
            || self.audio.eq_snapshot().enabled
            || (self.audio.speed() - 1.0).abs() > 0.01
            || self.sleep_timer != SleepTimerMode::Off;
        let mut pending_pl_action = views::playlists::PlaylistViewAction::None;
        let mut shuffle_tracks_req: Option<Vec<Track>> = None;
        let mut sidebar_submit_search = false;
        let mut on_save_queue_as_playlist = false;

        if self.show_glass_lab {
            let mut open_lab = self.show_glass_lab;
            views::glass_lab::render_glass_lab(
                ctx,
                &palette,
                &self.covers,
                &self.recently_played,
                &mut self.config.appearance.liquid_glass_quality,
                &mut on_save_config,
                &mut open_lab,
            );
            self.show_glass_lab = open_lab;
        } else if self.is_mini_player {
            let lyric_tint = audio_status.current_track.as_ref().and_then(|tr| {
                views::fullscreen::lyric_tint_for_mode(
                    self.config.appearance.lyric_color_mode,
                    self.covers.palette_for_track(tr),
                    false,
                )
            });
            views::fullscreen::set_active_lyric_tint(lyric_tint);
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(egui::Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    let display_lyrics = compute_display_lyrics(&self.lyrics, &self.config.playback);
                    render_mini_player_view(
                        ui,
                        &mut self.audio,
                        &display_lyrics,
                        &palette,
                        &self.covers,
                        &mut self.is_mini_player,
                        &mut self.is_fullscreen,
                        &mut on_toggle_like,
                        &mut on_prev_next,
                        &mut on_swap_monitor,
                    );
                });
        } else if !fs_fully_open {
            if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid && !self.config.appearance.eco_mode && !self.config.appearance.simple_mode {
                let bg_painter = ctx.layer_painter(egui::LayerId::background());
                let bg_time = if self.config.appearance.animations_enabled && !self.config.appearance.eco_mode {
                    ctx.input(|i| i.time)
                } else {
                    0.0
                };
                let artist_glow = if self.current_view == NavView::ArtistDetail {
                    self.active_artist.as_ref().and_then(|a| {
                        let (amb, acc) = apple_motion::current_artist_colors(&a.name);
                        acc.or(amb)
                    })
                } else {
                    None
                };
                let target_glow = artist_glow
                    .or_else(|| audio_status.current_track.as_ref().map(|track| self.covers.color_for_track(track)))
                    .map(|c| [c.r() as f32, c.g() as f32, c.b() as f32]);
                let glow_id = egui::Id::new("uphold_smooth_ambient_glow");
                let act_glow = if let Some(tgt) = target_glow {
                    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                    let prev = ctx.data(|d| d.get_temp::<[f32; 3]>(glow_id)).unwrap_or(tgt);
                    let k = (1.0 - (-dt * 2.8).exp()).clamp(0.0, 1.0);
                    let cur = [
                        prev[0] + (tgt[0] - prev[0]) * k,
                        prev[1] + (tgt[1] - prev[1]) * k,
                        prev[2] + (tgt[2] - prev[2]) * k,
                    ];
                    ctx.data_mut(|d| d.insert_temp(glow_id, cur));
                    if (cur[0] - tgt[0]).abs() + (cur[1] - tgt[1]).abs() + (cur[2] - tgt[2]).abs() > 1.5 {
                        ctx.request_repaint();
                    }
                    Some([cur[0].round() as u8, cur[1].round() as u8, cur[2].round() as u8])
                } else {
                    ctx.data_mut(|d| d.remove::<[f32; 3]>(glow_id));
                    None
                };
                liquid_glass::paint_liquid_backdrop_gpu(
                    &bg_painter,
                    ctx.screen_rect(),
                    bg_time,
                    act_glow,
                );
                if self.current_view == NavView::ArtistDetail {
                    if let Some((amb_opt, acc_opt)) = self.active_artist.as_ref().map(|a| apple_motion::current_artist_colors(&a.name)) {
                        if let Some(amb) = amb_opt.or(acc_opt) {
                            let sr = ctx.screen_rect();
                            let bg = widgets::mix(Color32::from_rgb(8, 10, 14), amb, 0.18);
                            bg_painter.rect_filled(sr, 0.0, bg);
                            widgets::radial_glow(
                                &bg_painter,
                                egui::pos2(sr.min.x + sr.width() * 0.32, sr.min.y + sr.height() * 0.22),
                                sr.width().max(520.0) * 0.62,
                                widgets::with_alpha(acc_opt.unwrap_or(amb), 56),
                            );
                        }
                    }
                }
            }

            if !is_mobile {
                let artist_amb = if self.current_view == NavView::ArtistDetail {
                    self.active_artist.as_ref().and_then(|a| {
                        let (amb, acc) = apple_motion::current_artist_colors(&a.name);
                        amb.or(acc)
                    })
                } else {
                    None
                };
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("uphold_active_artist_ambient"), artist_amb));
                let sb_fill = if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid {
                    egui::Color32::TRANSPARENT
                } else if let Some(amb) = artist_amb {
                    widgets::mix(palette.bg_surface, amb, 0.20)
                } else {
                    palette.bg_surface
                };
                egui::SidePanel::left("sidebar_panel")
                    .resizable(false)
                    .exact_width(240.0)
                    .frame(egui::Frame::none().fill(sb_fill))
                    .show(ctx, |ui| {
                        let liked_count = self.cached_liked_count;
                        let local_count = self.cached_local_count;
                        render_sidebar(
                            ui,
                            &mut self.current_view,
                            &mut self.search_query,
                            &self.covers,
                            &palette,
                            &self.config.general.user_name,
                            liked_count,
                            local_count,
                            &self.playlists,
                            &mut self.selected_playlist_id,
                            &mut on_create_playlist,
                            &mut sidebar_submit_search,
                        );
                    });

                if palette.is_apple {
                    egui::TopBottomPanel::top("apple_player_panel")
                        .resizable(false)
                        .exact_height(62.0)
                        .frame(egui::Frame::none().fill(palette.player_bg))
                        .show(ctx, |ui| {
                            let prev_rem_time = self.config.playback.show_remaining_time;
                            render_apple_top_player_bar(
                                ui,
                                &mut self.audio,
                                &palette,
                                &self.covers,
                                &mut self.is_fullscreen,
                                &mut self.is_mini_player,
                                &mut self.show_lyrics_drawer,
                                &mut self.show_queue_drawer,
                                &mut self.show_audio_fx,
                                self.sleep_timer != SleepTimerMode::Off,
                                &mut self.config.playback.show_remaining_time,
                                &mut on_toggle_like,
                                &mut on_prev_next,
                                &mut on_swap_monitor,
                                &mut on_open_artist,
                            );
                            if self.config.playback.show_remaining_time != prev_rem_time {
                                on_save_config = true;
                            }
                        });
                } else if !palette.is_liquid {
                    egui::TopBottomPanel::bottom("player_panel")
                        .resizable(false)
                        .exact_height(84.0)
                        .frame(egui::Frame::none().fill(if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.player_bg }))
                        .show(ctx, |ui| {
                            let prev_rem_time = self.config.playback.show_remaining_time;
                            render_player_bar(
                                ui,
                                &mut self.audio,
                                &palette,
                                &self.covers,
                                &mut self.is_fullscreen,
                                &mut self.is_mini_player,
                                &mut self.show_lyrics_drawer,
                                &mut self.show_queue_drawer,
                                &mut self.show_audio_fx,
                                self.sleep_timer != SleepTimerMode::Off,
                                &mut self.config.playback.show_remaining_time,
                                &mut on_toggle_like,
                                &mut on_prev_next,
                                &mut on_swap_monitor,
                                &mut on_open_artist,
                            );
                            if self.config.playback.show_remaining_time != prev_rem_time {
                                on_save_config = true;
                            }
                        });
                }
            }

            if self.show_queue_drawer && !is_mobile {
                egui::SidePanel::right("queue_drawer")
                    .resizable(false)
                    .exact_width(310.0)
                    .frame(egui::Frame::none().fill(if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_surface }))
                    .show(ctx, |ui| {
                        render_queue_drawer(
                            ui,
                            &mut self.audio,
                            &palette,
                            &self.covers,
                            &mut self.show_queue_drawer,
                            &mut on_play_queue_idx,
                            &mut on_save_queue_as_playlist,
                        );
                    });
            }

            if self.show_lyrics_drawer && !is_mobile {
                egui::SidePanel::right("lyrics_drawer")
                    .resizable(false)
                    .exact_width(320.0)
                    .frame(egui::Frame::none().fill(if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_surface }))
                    .show(ctx, |ui| {
                        let display_lyrics = compute_display_lyrics(&self.lyrics, &self.config.playback);
                        render_inline_lyrics_drawer(ui, &mut self.audio, &display_lyrics, &palette, &mut self.show_lyrics_drawer);
                    });
            }

            let mut liquid_central_rect: Option<egui::Rect> = None;
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(if self.config.appearance.theme == uphold_core::models::ThemeMode::Liquid && palette.is_liquid {
                            egui::Color32::TRANSPARENT
                        } else if is_mobile {
                            mobile_theme.canvas
                        } else {
                            palette.bg_base
                        })
                        .inner_margin(egui::Margin {
                            top: if is_mobile {
                                mobile::tokens::top_safe_inset()
                            } else {
                                0.0
                            },
                            ..Default::default()
                        }),
                )
                .show(ctx, |ui| {
                    let last_view_id = egui::Id::new("last_rendered_nav_view");
                    let anim_t_id = egui::Id::new("nav_view_anim_t");
                    let dir_id = egui::Id::new("nav_view_anim_dir");
                    let view_order = |v: NavView| -> i32 {
                        match v {
                            NavView::Home => 0,
                            NavView::Explore => 1,
                            NavView::Search => 2,
                            NavView::Settings | NavView::Credits => 4,
                            _ => 3,
                        }
                    };
                    let prev_view = ctx.data_mut(|d| d.get_temp::<NavView>(last_view_id));
                    let mut view_t = ctx.data_mut(|d| d.get_temp::<f32>(anim_t_id).unwrap_or(1.0));
                    let mut anim_dir = ctx.data_mut(|d| d.get_temp::<f32>(dir_id).unwrap_or(1.0));
                    if prev_view != Some(self.current_view) {
                        ctx.data_mut(|d| d.insert_temp(last_view_id, self.current_view));
                        if let Some(pv) = prev_view {
                            anim_dir = if view_order(self.current_view) >= view_order(pv) { 1.0 } else { -1.0 };
                            ctx.data_mut(|d| d.insert_temp(dir_id, anim_dir));
                            view_t = 0.0;
                        }
                    }
                    if view_t < 1.0 {
                        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                        view_t = (view_t + dt / 0.24).min(1.0);
                        ctx.request_repaint();
                    }
                    ctx.data_mut(|d| d.insert_temp(anim_t_id, view_t));
                    let ease = 1.0 - (1.0 - view_t).powi(3);
                    let slide_x = if is_mobile { (1.0 - ease) * 34.0 * anim_dir } else { (1.0 - ease) * 18.0 * anim_dir };
                    let slide_y = if is_mobile { (1.0 - ease) * 4.0 } else { (1.0 - ease) * 8.0 };
                    let base_rect = ui.available_rect_before_wrap();
                    liquid_central_rect = Some(base_rect);
                    let shifted_rect = base_rect.translate(egui::vec2(slide_x, slide_y));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(shifted_rect), |ui| {
                        ui.multiply_opacity(ease);
                        let block_exp = self.config.playback.block_explicit_content;
                        fn filter_tracks(list: &[Track], block: bool) -> std::borrow::Cow<'_, [Track]> {
                            if !block {
                                std::borrow::Cow::Borrowed(list)
                            } else {
                                std::borrow::Cow::Owned(
                                    list.iter()
                                        .filter(|t| !uphold_core::content_filter::is_explicit_track(t))
                                        .cloned()
                                        .collect(),
                                )
                            }
                        }
                        match self.current_view {
                        NavView::Home => {
                            let vis_lib = filter_tracks(&self.library_tracks, block_exp);
                            let vis_rec = filter_tracks(&self.recently_played, block_exp);
                            let vis_picks = filter_tracks(&self.discovery_feed.top_picks, block_exp);
                            let liked_count = vis_lib.iter().filter(|t| t.liked).count();
                            if is_mobile {
                                let res = mobile::home::render_mobile_home(
                                    ui,
                                    &mobile_theme,
                                    &self.config.general.user_name,
                                    liked_count,
                                    &vis_rec,
                                    &vis_lib,
                                    &self.discovery_feed.featured_releases,
                                    &self.covers,
                                    has_active_track,
                                    mobile_fx_active,
                                );
                                if let Some(tr) = res.play_track {
                                    on_play_track = Some(tr);
                                }
                                if let Some(alb) = res.open_album {
                                    on_open_album = Some(alb);
                                }
                                if res.open_fullscreen {
                                    self.fullscreen_mode = FullscreenMode::Lyrics;
                                    self.is_fullscreen = true;
                                }
                                if res.open_encore {
                                    self.mobile_back_view = NavView::Home;
                                    self.current_view = NavView::Encore;
                                }
                                if res.open_liked {
                                    self.mobile_back_view = NavView::Home;
                                    self.current_view = NavView::LikedSongs;
                                }
                                if res.open_recent {
                                    self.mobile_back_view = NavView::Home;
                                    self.current_view = NavView::RecentlyPlayed;
                                }
                                if res.open_settings {
                                    self.mobile_back_view = NavView::Home;
                                    self.mobile_settings_page = mobile::MobileSettingsPage::Root;
                                    self.current_view = NavView::Settings;
                                }
                                if res.open_audio_fx {
                                    self.show_audio_fx = true;
                                }
                            } else {
                                let mut open_encore = false;
                                let mut play_queue: Option<Vec<Track>> = None;
                                let mut open_pl: Option<String> = None;
                                render_home_view(
                                    ui,
                                    &palette,
                                    &self.config.general.user_name,
                                    liked_count,
                                    &vis_rec,
                                    &vis_lib,
                                    &vis_picks,
                                    &self.playlists,
                                    &self.config.general.last_playlist_id,
                                    &self.covers,
                                    &mut on_play_track,
                                    &mut play_queue,
                                    &mut open_pl,
                                    &mut on_toggle_fs,
                                    &mut open_encore,
                                );
                                if let Some(pid) = open_pl {
                                    self.selected_playlist_id = Some(pid);
                                    self.current_view = NavView::Playlists;
                                }
                                if let Some(mut tracks) = play_queue {
                                    if !tracks.is_empty() {
                                        let first = tracks.remove(0);
                                        self.audio.set_queue(tracks);
                                        on_play_track = Some(first);
                                        queue_already_set = true;
                                    }
                                }
                                if open_encore {
                                    self.current_view = NavView::Encore;
                                }
                            }
                        }
                        NavView::Search => {
                            let mut trigger_search = false;
                            let vis_search = filter_tracks(&self.search_results_tracks, block_exp);
                            let vis_trend = filter_tracks(&self.discovery_feed.trending_tracks, block_exp);
                            if is_mobile {
                                let res = mobile::search::render_mobile_search(
                                    ui,
                                    &mobile_theme,
                                    &mut self.search_query,
                                    &mut self.search_tab,
                                    &self.covers,
                                    &vis_search,
                                    &self.search_results_artists,
                                    &self.search_results_albums,
                                    &self.playlists,
                                    &self.discovery_feed.trending_queries,
                                    &vis_trend,
                                    self.search_loading,
                                    cur_id,
                                    is_playing,
                                    has_active_track,
                                );
                                trigger_search = res.trigger_search;
                                if let Some(tr) = res.play_track {
                                    on_play_track = Some(tr);
                                }
                                if let Some(art) = res.open_artist {
                                    on_open_artist = Some(art);
                                }
                                if let Some(alb) = res.open_album {
                                    on_open_album = Some(alb);
                                }
                                if let Some(pid) = res.open_playlist {
                                    self.selected_playlist_id = Some(pid);
                                    self.current_view = NavView::Playlists;
                                }
                            } else {
                                render_search_view(
                                    ui,
                                    &mut self.search_query,
                                    &mut self.search_tab,
                                    &palette,
                                    &self.covers,
                                    &vis_search,
                                    &self.search_results_artists,
                                    &self.search_results_albums,
                                    &self.playlists,
                                    &self.discovery_feed.trending_queries,
                                    self.search_loading,
                                    cur_id,
                                    is_playing,
                                    &mut trigger_search,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_open_artist,
                                    &mut on_open_album,
                                    &mut on_track_action,
                                );
                            }
                            if (trigger_search || sidebar_submit_search) && !self.search_query.trim().is_empty() {
                                self.search_loading = true;
                                self.search_seq = self.search_seq.wrapping_add(1);
                                let seq = self.search_seq;
                                let q = self.search_query.clone();
                                let ytdlp = self.ytdlp.clone();
                                let tx = self.playback_tx.clone();
                                let ctx_clone = ctx.clone();
                                std::thread::spawn(move || {
                                    if let Ok(res) = ytdlp.search(&q, 30) {
                                        let _ = tx.send(AsyncPlaybackMsg::SearchReady { seq, query: q, result: res });
                                        ctx_clone.request_repaint();
                                    }
                                });
                            }
                        }
                        NavView::Explore => {
                            let mut trigger_ai = false;
                            let vis_lib = filter_tracks(&self.library_tracks, block_exp);
                            let vis_picks = filter_tracks(&self.discovery_feed.top_picks, block_exp);
                            let vis_trend = filter_tracks(&self.discovery_feed.trending_tracks, block_exp);
                            if is_mobile {
                                let res = mobile::explore::render_mobile_explore(
                                    ui,
                                    &mobile_theme,
                                    &palette,
                                    &mut self.listen_together,
                                    self.firebase_session.is_some(),
                                    &vis_lib,
                                    &self.discovery_feed.featured_releases,
                                    &vis_picks,
                                    &self.covers,
                                    has_active_track,
                                );
                                if let Some(lt_act) = res.listen_together_action {
                                    self.handle_listen_together_action(ctx, lt_act);
                                }
                                if let Some(mut tracks) = res.play_queue {
                                    if !tracks.is_empty() {
                                        let first = tracks.remove(0);
                                        self.audio.set_queue(tracks);
                                        on_play_track = Some(first);
                                        queue_already_set = true;
                                    }
                                } else if let Some(tr) = res.play_track {
                                    on_play_track = Some(tr);
                                }
                                if let Some(alb) = res.open_album {
                                    on_open_album = Some(alb);
                                }
                            } else {
                                render_explore_view(
                                    ui,
                                    &palette,
                                    &vis_lib,
                                    &self.discovery_feed.featured_releases,
                                    &vis_trend,
                                    &vis_picks,
                                    &self.covers,
                                    &self.ai_suggestions,
                                    self.ai_status.as_deref(),
                                    &mut trigger_ai,
                                    &mut on_play_track,
                                    &mut on_open_album,
                                );
                            }
                            if trigger_ai {
                                self.ai_status = Some("Generating AI suggestions...".to_string());
                                let seed_tracks = self.library_tracks.clone();
                                let tx = self.playback_tx.clone();
                                let ctx_c = ctx.clone();
                                std::thread::spawn(move || {
                                    let res = firebase::suggest_songs_ai(&seed_tracks);
                                    let _ = tx.send(AsyncPlaybackMsg::AiSuggestionsReady(res));
                                    ctx_c.request_repaint();
                                });
                            }
                        }
                        NavView::ListenTogether => {
                            let lt_act = feature_widgets::render_listen_together_view(
                                ui,
                                &mut self.listen_together,
                                self.firebase_session.is_some(),
                                &palette,
                            );
                            self.handle_listen_together_action(ctx, lt_act);
                        }
                        NavView::Library => {
                            let vis_lib = filter_tracks(&self.library_tracks, block_exp);
                            if is_mobile {
                                let artists = collect_library_artists(
                                    &self.library_tracks,
                                    &self.recently_played,
                                    &self.search_results_artists,
                                );
                                if self.mobile_lib_section == mobile::LibrarySection::Artists {
                                    for art in &artists {
                                        self.covers.ensure_artist_cover(ctx, art);
                                    }
                                }
                                let liked_count = vis_lib.iter().filter(|t| t.liked).count();
                                let local_count = vis_lib.iter().filter(|t| t.is_local).count();
                                let res = mobile::library::render_mobile_library_hub(
                                    ui,
                                    &mobile_theme,
                                    &mut self.mobile_lib_section,
                                    &vis_lib,
                                    self.recently_played.len(),
                                    liked_count,
                                    local_count,
                                    &self.playlists,
                                    &artists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    has_active_track,
                                );
                                if let Some(tr) = res.play_track {
                                    on_play_track = Some(tr);
                                }
                                if let Some(sh) = res.shuffle_tracks {
                                    shuffle_tracks_req = Some(sh);
                                }
                                if let Some(art) = res.open_artist {
                                    on_open_artist = Some(art);
                                }
                                if let Some(alb) = res.open_album {
                                    on_open_album = Some(alb);
                                }
                                if res.open_liked {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::LikedSongs;
                                }
                                if res.open_recent {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::RecentlyPlayed;
                                }
                                if res.open_local {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::LocalMusic;
                                }
                                if res.open_transfer {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::PlaylistTransfer;
                                }
                                if res.open_encore {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::Encore;
                                }
                                if res.open_settings {
                                    self.mobile_back_view = NavView::Library;
                                    self.mobile_settings_page = mobile::MobileSettingsPage::Root;
                                    self.current_view = NavView::Settings;
                                }
                                if res.open_credits {
                                    self.mobile_back_view = NavView::Library;
                                    self.current_view = NavView::Credits;
                                }
                                if let Some(pa) = res.playlist_action {
                                    pending_pl_action = pa;
                                }
                            } else {
                                let mut unused_f = false;
                                let mut unused_p = false;
                                render_library_view(
                                    ui,
                                    "Songs",
                                    &palette,
                                    &vis_lib,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    None,
                                    &mut unused_f,
                                    &mut unused_p,
                                );
                            }
                        }
                        NavView::Encore => {
                            let encore_prof = self
                                .firebase_session
                                .as_ref()
                                .map(|s| s.uid.clone())
                                .unwrap_or_else(|| "local".to_string());
                            let need_refresh = (self.encore_report.is_none() || self.last_stats_refresh.elapsed().as_secs() >= 6) && !self.encore_loading;
                            if need_refresh {
                                self.encore_loading = true;
                                self.last_stats_refresh = std::time::Instant::now();
                                let db_c = self.db.clone();
                                let tx_c = self.playback_tx.clone();
                                let yr_c = self.encore_report_year;
                                let ctx_c = ctx.clone();
                                std::thread::spawn(move || {
                                    if let Ok(rep) = db_c.get_encore_report(&encore_prof, yr_c) {
                                        let _ = tx_c.send(AsyncPlaybackMsg::EncoreReportReady(rep));
                                        ctx_c.request_repaint();
                                    }
                                });
                            }
                            if let Some(ref rep) = self.encore_report {
                                for tr in rep.top_tracks.iter().take(5) {
                                    let stub = Track {
                                        id: tr.track_id.clone(),
                                        title: tr.title.clone(),
                                        artist: tr.artist.clone(),
                                        album: None,
                                        duration: 0.0,
                                        artwork_url: tr.artwork_url.clone(),
                                        stream_url: None,
                                        local_path: None,
                                        is_local: false,
                                        liked: false,
                                        play_count: 0,
                                        source: String::new(),
                                    };
                                    self.covers.ensure_track_cover(ctx, &stub);
                                }
                                for ar in rep.top_artists.iter().take(5) {
                                    let primary = uphold_core::primary_artist_name(&ar.artist);
                                    let stub = Artist {
                                        id: format!("art-{}", primary.to_lowercase().replace(' ', "-")),
                                        name: primary.to_string(),
                                        image_url: None,
                                        bio: None,
                                        top_tracks: Vec::new(),
                                        albums: Vec::new(),
                                        is_followed: false,
                                        monthly_listeners: None,
                                    };
                                    self.covers.ensure_artist_cover(ctx, &stub);
                                }
                                for al in rep.top_albums.iter().take(3) {
                                    let stub = Track {
                                        id: format!("enc-alb-{}", al.album_key),
                                        title: al.title.clone(),
                                        artist: al.artist.clone(),
                                        album: Some(al.title.clone()),
                                        duration: 0.0,
                                        artwork_url: al.artwork_url.clone(),
                                        stream_url: None,
                                        local_path: None,
                                        is_local: false,
                                        liked: false,
                                        play_count: 0,
                                        source: String::new(),
                                    };
                                    self.covers.ensure_track_cover(ctx, &stub);
                                }
                            }
                            if is_mobile {
                                let (back, _) = mobile::tokens::page_header_back(ui, "Back", None, &mobile_theme);
                                if back {
                                    views::stats::release_encore_resources(ctx);
                                    self.current_view = self.mobile_back_view;
                                }
                            }
                            let bottom_clearance = if is_mobile {
                                mobile::tokens::bottom_content_clearance(has_active_track)
                            } else if has_active_track {
                                104.0
                            } else {
                                12.0
                            };
                            let act = views::stats::render_encore_view(
                                ui,
                                &palette,
                                self.encore_report.as_ref(),
                                self.encore_loading,
                                self.config.general.collect_listening_stats,
                                self.config.appearance.animations_enabled && !self.config.appearance.eco_mode,
                                &self.config.general.user_name,
                                &self.covers,
                                bottom_clearance,
                            );
                            if let Some(yr) = act.select_year {
                                self.encore_report_year = Some(yr);
                                self.encore_report = None;
                                self.encore_loading = false;
                            }
                            if act.open_settings {
                                views::stats::release_encore_resources(ctx);
                                self.current_view = NavView::Settings;
                            }
                            if act.exit_encore {
                                views::stats::release_encore_resources(ctx);
                                self.current_view = NavView::Library;
                            }
                        }
                        NavView::RecentlyPlayed => {
                            let recent_20 = self.db.get_recently_played(20).unwrap_or_else(|_| self.recently_played.clone());
                            let vis_rec = filter_tracks(&recent_20, block_exp);
                            if is_mobile {
                                let mut go_back = false;
                                let mut pa_opt = None;
                                mobile::library::render_mobile_collection_view(
                                    ui,
                                    &mobile_theme,
                                    "Recently Played",
                                    &vis_rec,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    None,
                                    false,
                                    has_active_track,
                                    &mut go_back,
                                    &mut on_play_track,
                                    &mut shuffle_tracks_req,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    &mut pa_opt,
                                );
                                if go_back {
                                    self.current_view = self.mobile_back_view;
                                }
                            } else {
                                let mut unused_f = false;
                                let mut unused_p = false;
                                render_library_view(
                                    ui,
                                    "Recently Played",
                                    &palette,
                                    &vis_rec,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    None,
                                    &mut unused_f,
                                    &mut unused_p,
                                );
                            }
                        }
                        NavView::LikedSongs => {
                            let liked: Vec<Track> = self
                                .library_tracks
                                .iter()
                                .filter(|t| {
                                    t.liked
                                        && (!block_exp
                                            || !uphold_core::content_filter::is_explicit_track(t))
                                })
                                .cloned()
                                .collect();
                            if is_mobile {
                                let mut go_back = false;
                                let mut pa_opt = None;
                                mobile::library::render_mobile_collection_view(
                                    ui,
                                    &mobile_theme,
                                    "Liked Songs",
                                    &liked,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    None,
                                    false,
                                    has_active_track,
                                    &mut go_back,
                                    &mut on_play_track,
                                    &mut shuffle_tracks_req,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    &mut pa_opt,
                                );
                                if go_back {
                                    self.current_view = self.mobile_back_view;
                                }
                            } else {
                                let mut unused_f = false;
                                let mut unused_p = false;
                                render_library_view(
                                    ui,
                                    "Liked Songs",
                                    &palette,
                                    &liked,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    None,
                                    &mut unused_f,
                                    &mut unused_p,
                                );
                            }
                        }
                        NavView::Playlists => {
                            let vis_playlists: std::borrow::Cow<'_, [Playlist]> = if !block_exp {
                                std::borrow::Cow::Borrowed(&self.playlists)
                            } else {
                                std::borrow::Cow::Owned(
                                    self.playlists
                                        .iter()
                                        .map(|pl| {
                                            let mut p = pl.clone();
                                            p.tracks.retain(|t| {
                                                !uphold_core::content_filter::is_explicit_track(t)
                                            });
                                            p
                                        })
                                        .collect(),
                                )
                            };
                            if is_mobile {
                                if let Some(sel_id) = self.selected_playlist_id.clone() {
                                    if let Some(pl) = vis_playlists.iter().find(|p| p.id == sel_id) {
                                        let mut go_back = false;
                                        let mut pa_opt = None;
                                        mobile::library::render_mobile_collection_view(
                                            ui,
                                            &mobile_theme,
                                            &pl.title,
                                            &pl.tracks,
                                            &self.playlists,
                                            &self.covers,
                                            cur_id,
                                            is_playing,
                                            Some(pl),
                                            false,
                                            has_active_track,
                                            &mut go_back,
                                            &mut on_play_track,
                                            &mut shuffle_tracks_req,
                                            &mut on_rescan_local,
                                            &mut on_track_action,
                                            &mut pa_opt,
                                        );
                                        if go_back {
                                            self.selected_playlist_id = None;
                                            self.current_view = NavView::Library;
                                        }
                                        if let Some(pa) = pa_opt {
                                            pending_pl_action = pa;
                                        }
                                    } else {
                                        self.selected_playlist_id = None;
                                        self.mobile_lib_section = mobile::LibrarySection::Playlists;
                                        self.current_view = NavView::Library;
                                    }
                                } else {
                                    self.mobile_lib_section = mobile::LibrarySection::Playlists;
                                    self.current_view = NavView::Library;
                                }
                            } else {
                                pending_pl_action = views::playlists::render_playlists_view(
                                    ui,
                                    &palette,
                                    &self.playlists,
                                    self.selected_playlist_id.as_deref(),
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                );
                                if on_play_track.is_some() {
                                    if let Some(ref pid) = self.selected_playlist_id {
                                        if self.config.general.last_playlist_id != *pid {
                                            self.config.general.last_playlist_id = pid.clone();
                                            let _ = self.config.save(&self.config_path);
                                        }
                                    }
                                }
                            }
                        }
                        NavView::Artists => {
                            if is_mobile {
                                self.mobile_lib_section = mobile::LibrarySection::Artists;
                                self.current_view = NavView::Library;
                            } else {
                                let artists = collect_library_artists(
                                    &self.library_tracks,
                                    &self.recently_played,
                                    &self.search_results_artists,
                                );
                                for art in &artists {
                                    self.covers.ensure_artist_cover(ctx, art);
                                }
                                render_artists_directory_view(
                                    ui,
                                    &palette,
                                    &self.covers,
                                    &artists,
                                    &mut on_open_artist,
                                );
                            }
                        }
                        NavView::ArtistDetail => {
                            let mut go_back = false;
                            let mut play_all: Option<Vec<Track>> = None;
                            let mut shuffle_all: Option<Vec<Track>> = None;
                            if let Some(ref artist) = self.active_artist {
                                if is_mobile {
                                    mobile::detail::render_mobile_artist_detail(
                                        ui,
                                        &mobile_theme,
                                        artist,
                                        self.artist_loading,
                                        &self.covers,
                                        cur_id,
                                        is_playing,
                                        has_active_track,
                                        &mut go_back,
                                        &mut on_play_track,
                                        &mut play_all,
                                        &mut shuffle_all,
                                        &mut on_open_album,
                                    );
                                } else {
                                    render_artist_detail_view(
                                        ui,
                                        artist,
                                        self.artist_loading,
                                        &palette,
                                        &self.covers,
                                        &self.playlists,
                                        cur_id,
                                        is_playing,
                                        &mut go_back,
                                        &mut on_play_track,
                                        &mut play_all,
                                        &mut shuffle_all,
                                        &mut on_toggle_like,
                                        &mut on_track_action,
                                        &mut on_open_album,
                                    );
                                }
                            } else {
                                self.current_view = self.artist_back_view;
                            }
                            if go_back {
                                self.current_view = self.artist_back_view;
                            }
                            if let Some(mut tracks) = play_all {
                                if !tracks.is_empty() {
                                    let first = tracks.remove(0);
                                    self.audio.set_queue(tracks);
                                    on_play_track = Some(first);
                                    queue_already_set = true;
                                }
                            }
                            if let Some(tracks) = shuffle_all {
                                shuffle_tracks_req = Some(tracks);
                            }
                        }
                        NavView::Albums => {
                            if is_mobile {
                                self.mobile_lib_section = mobile::LibrarySection::Albums;
                                self.current_view = NavView::Library;
                            } else {
                                let mut unused_f = false;
                                let mut unused_p = false;
                                render_library_view(
                                    ui,
                                    "Albums",
                                    &palette,
                                    &self.library_tracks,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    None,
                                    &mut unused_f,
                                    &mut unused_p,
                                );
                            }
                        }
                        NavView::AlbumDetail => {
                            let mut go_back = false;
                            let mut play_all: Option<(Vec<Track>, bool)> = None;
                            if let Some(ref album) = self.active_album {
                                if is_mobile {
                                    mobile::detail::render_mobile_album_detail(
                                        ui,
                                        &mobile_theme,
                                        album,
                                        self.album_loading,
                                        &self.covers,
                                        cur_id,
                                        is_playing,
                                        has_active_track,
                                        &mut go_back,
                                        &mut on_play_track,
                                        &mut play_all,
                                        &mut on_open_artist,
                                    );
                                } else {
                                    render_album_view(
                                        ui,
                                        &palette,
                                        album,
                                        self.album_loading,
                                        &self.playlists,
                                        &self.covers,
                                        cur_id,
                                        is_playing,
                                        &mut go_back,
                                        &mut on_play_track,
                                        &mut play_all,
                                        &mut on_toggle_like,
                                        &mut on_track_action,
                                        &mut on_open_artist,
                                    );
                                }
                            } else {
                                self.current_view = self.album_back_view;
                            }
                            if go_back {
                                self.current_view = self.album_back_view;
                            }
                            if let Some((mut tracks, shuffle)) = play_all {
                                if shuffle {
                                    shuffle_tracks_req = Some(tracks);
                                } else if !tracks.is_empty() {
                                    let first = tracks.remove(0);
                                    self.audio.set_queue(tracks);
                                    on_play_track = Some(first);
                                    queue_already_set = true;
                                }
                            }
                        }
                        NavView::LocalMusic => {
                            if self.cached_local_tracks.is_empty() && self.cached_local_count > 0 {
                                self.cached_local_tracks = self
                                    .library_tracks
                                    .iter()
                                    .filter(|t| t.is_local)
                                    .cloned()
                                    .collect();
                            }
                            let local_tracks = &self.cached_local_tracks;
                            if is_mobile {
                                let mut go_back = false;
                                let mut pa_opt = None;
                                mobile::library::render_mobile_collection_view(
                                    ui,
                                    &mobile_theme,
                                    "Local Files",
                                    &local_tracks,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    None,
                                    true,
                                    has_active_track,
                                    &mut go_back,
                                    &mut on_play_track,
                                    &mut shuffle_tracks_req,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    &mut pa_opt,
                                );
                                if go_back {
                                    self.current_view = self.mobile_back_view;
                                }
                            } else {
                                let mut unused_p = false;
                                render_library_view(
                                    ui,
                                    "Local Music",
                                    &palette,
                                    &local_tracks,
                                    &self.playlists,
                                    &self.covers,
                                    cur_id,
                                    is_playing,
                                    &mut on_play_track,
                                    &mut on_toggle_like,
                                    &mut on_rescan_local,
                                    &mut on_track_action,
                                    None,
                                    &mut on_select_folder,
                                    &mut unused_p,
                                );
                            }
                        }
                        NavView::PlaylistTransfer => {
                            if is_mobile {
                                let mut go_back = false;
                                mobile::detail::render_mobile_transfer(
                                    ui,
                                    &mobile_theme,
                                    &self.covers,
                                    &mut self.transfer_url,
                                    &mut self.transfer_session,
                                    &mut self.is_transfer_fetching,
                                    &mut self.transfer_status_message,
                                    &self.library_tracks,
                                    has_active_track,
                                    &mut go_back,
                                    &mut on_commit_transfer,
                                );
                                if go_back {
                                    self.current_view = NavView::Library;
                                }
                            } else {
                                render_transfer_view(
                                    ui,
                                    &palette,
                                    &self.covers,
                                    &mut self.transfer_url,
                                    &mut self.transfer_session,
                                    &mut self.is_transfer_fetching,
                                    &mut self.transfer_status_message,
                                    &self.library_tracks,
                                    &mut on_commit_transfer,
                                );
                            }
                        }
                        NavView::Credits => {
                            if is_mobile {
                                let mut go_back = false;
                                mobile::detail::render_mobile_credits(
                                    ui,
                                    &mobile_theme,
                                    &self.covers,
                                    has_active_track,
                                    &mut go_back,
                                );
                                if go_back {
                                    self.current_view = self.mobile_back_view;
                                }
                            } else {
                                views::credits::render_credits_view(ui, &palette, &self.covers);
                            }
                        }
                        NavView::Settings => {
                            let mut auth_action = views::settings::AuthAction::None;
                            let mut settings_action = views::settings::SettingsAction::None;
                            let log_dir = self
                                .config
                                .storage
                                .database_path
                                .parent()
                                .unwrap_or_else(|| std::path::Path::new("."))
                                .join("logs");
                            let update_snapshot = self
                                .update_state
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            if is_mobile {
                                let mut exit_settings = false;
                                let mut open_credits = false;
                                mobile::settings::render_mobile_settings(
                                    ui,
                                    &mobile_theme,
                                    &mut self.mobile_settings_page,
                                    &mut self.config,
                                    &mut on_save_config,
                                    self.firebase_session.as_ref(),
                                    &mut self.auth_username,
                                    &mut self.auth_email,
                                    &mut self.auth_password,
                                    self.auth_status.as_deref(),
                                    &mut auth_action,
                                    self.pending_guest_sync,
                                    self.playlists.len(),
                                    &mut on_rescan_local,
                                    &mut settings_action,
                                    self.cache_stats,
                                    self.cache_status.as_deref(),
                                    &update_snapshot,
                                    &log_dir,
                                    self.diagnostics_status.as_deref(),
                                    has_active_track,
                                    &mut exit_settings,
                                    &mut open_credits,
                                );
                                if exit_settings {
                                    self.current_view = self.mobile_back_view;
                                }
                                if open_credits {
                                    self.mobile_back_view = NavView::Settings;
                                    self.current_view = NavView::Credits;
                                }
                            } else {
                                render_settings_view(
                                    ui,
                                    &mut self.config,
                                    &palette,
                                    &mut on_save_config,
                                    self.firebase_session.as_ref(),
                                    &mut self.auth_username,
                                    &mut self.auth_email,
                                    &mut self.auth_password,
                                    self.auth_status.as_deref(),
                                    &mut auth_action,
                                    self.pending_guest_sync,
                                    self.playlists.len(),
                                    &mut on_rescan_local,
                                    &mut settings_action,
                                    self.cache_stats,
                                    self.cache_status.as_deref(),
                                    &update_snapshot,
                                    &log_dir,
                                    self.diagnostics_status.as_deref(),
                                );
                            }
                            match settings_action {
                                views::settings::SettingsAction::ClearAudioCache => {
                                    self.audio.stop();
                                    let freed = clear_dir_contents(&self.config.storage.cache_dir);
                                    for t in &mut self.library_tracks {
                                        if !t.is_local {
                                            t.local_path = None;
                                        }
                                    }
                                    for pl in &mut self.playlists {
                                        for t in &mut pl.tracks {
                                            if !t.is_local {
                                                t.local_path = None;
                                            }
                                        }
                                    }
                                    self.cached_track_ids = std::sync::Arc::new(std::collections::HashSet::new());
                                    ctx.data_mut(|d| {
                                        d.insert_temp(
                                            egui::Id::new("uphold_cached_track_ids"),
                                            std::sync::Arc::clone(&self.cached_track_ids),
                                        );
                                    });
                                    self.cache_stats = (
                                        dir_size_bytes(&self.config.storage.cache_dir),
                                        dir_size_bytes(&self.config.storage.artwork_dir),
                                    );
                                    self.cache_status = Some(format!("Cleared audio cache ({:.1} MB freed).", freed as f64 / (1024.0 * 1024.0)));
                                }
                                views::settings::SettingsAction::ClearArtworkCache => {
                                    let freed = clear_dir_contents(&self.config.storage.artwork_dir);
                                    self.cache_stats = (
                                        dir_size_bytes(&self.config.storage.cache_dir),
                                        dir_size_bytes(&self.config.storage.artwork_dir),
                                    );
                                    self.cache_status = Some(format!("Cleared artwork cache ({:.1} MB freed).", freed as f64 / (1024.0 * 1024.0)));
                                }
                                views::settings::SettingsAction::ClearAllCaches => {
                                    self.audio.stop();
                                    let freed = clear_dir_contents(&self.config.storage.cache_dir)
                                        + clear_dir_contents(&self.config.storage.artwork_dir);
                                    for t in &mut self.library_tracks {
                                        if !t.is_local {
                                            t.local_path = None;
                                        }
                                    }
                                    for pl in &mut self.playlists {
                                        for t in &mut pl.tracks {
                                            if !t.is_local {
                                                t.local_path = None;
                                            }
                                        }
                                    }
                                    self.cached_track_ids = std::sync::Arc::new(std::collections::HashSet::new());
                                    ctx.data_mut(|d| {
                                        d.insert_temp(
                                            egui::Id::new("uphold_cached_track_ids"),
                                            std::sync::Arc::clone(&self.cached_track_ids),
                                        );
                                    });
                                    self.cache_stats = (
                                        dir_size_bytes(&self.config.storage.cache_dir),
                                        dir_size_bytes(&self.config.storage.artwork_dir),
                                    );
                                    self.cache_status = Some(format!("Cleared all caches ({:.1} MB freed).", freed as f64 / (1024.0 * 1024.0)));
                                }
                                views::settings::SettingsAction::CheckUpdates => {
                                    let updates_dir = self
                                        .config
                                        .storage
                                        .database_path
                                        .parent()
                                        .unwrap_or_else(|| std::path::Path::new("."))
                                        .join("updates");
                                    updater::check_for_updates_async(
                                        std::sync::Arc::clone(&self.update_state),
                                        updates_dir,
                                        self.config.general.auto_update,
                                    );
                                }
                                views::settings::SettingsAction::DownloadUpdate => {
                                    let updates_dir = self
                                        .config
                                        .storage
                                        .database_path
                                        .parent()
                                        .unwrap_or_else(|| std::path::Path::new("."))
                                        .join("updates");
                                    updater::download_update_async(
                                        std::sync::Arc::clone(&self.update_state),
                                        updates_dir,
                                    );
                                }
                                views::settings::SettingsAction::InstallUpdate => {
                                    if let Some(dl_path) = update_snapshot.downloaded_path.as_ref() {
                                        if let Err(err) = updater::apply_downloaded_update(dl_path) {
                                            if let Ok(mut g) = self.update_state.lock() {
                                                g.phase = updater::UpdatePhase::Error(err);
                                            }
                                        }
                                    }
                                }
                                views::settings::SettingsAction::OpenReleaseNotes => {
                                    self.show_updated_modal = true;
                                    self.show_updated_whats_new = true;
                                }
                                views::settings::SettingsAction::CopyDiagnosticBundle => {
                                    let bundle = uphold_core::logging::build_diagnostic_bundle(&log_dir, updater::CURRENT_VERSION);
                                    ctx.copy_text(bundle);
                                    self.diagnostics_status = Some("Copied normal & crash logs to clipboard!".to_string());
                                }
                                views::settings::SettingsAction::OpenLogsFolder => {
                                    #[cfg(not(target_os = "android"))]
                                    {
                                        open_folder_in_os(&log_dir);
                                        self.diagnostics_status = Some(format!("Opened {}", log_dir.display()));
                                    }
                                }
                                views::settings::SettingsAction::None => {}
                            }
                            let session_path = self.config.storage.database_path.with_file_name("firebase_session.json");
                            match auth_action {
                                views::settings::AuthAction::SignIn => {
                                    self.auth_status = Some("Signing in...".to_string());
                                    let email = self.auth_email.clone();
                                    let password = self.auth_password.clone();
                                    let tx = self.playback_tx.clone();
                                    let ctx_c = ctx.clone();
                                    std::thread::spawn(move || {
                                        let result = firebase::sign_in_email(&email, &password);
                                        let _ = tx.send(AsyncPlaybackMsg::AuthReady {
                                            result,
                                            is_signup: false,
                                            session_path,
                                        });
                                        ctx_c.request_repaint();
                                    });
                                }
                                views::settings::AuthAction::SignUp => {
                                    let chosen_username = if self.auth_username.trim().is_empty() {
                                        self.config.general.user_name.clone()
                                    } else {
                                        self.auth_username.clone()
                                    };
                                    self.auth_status = Some("Creating account...".to_string());
                                    let email = self.auth_email.clone();
                                    let password = self.auth_password.clone();
                                    let tx = self.playback_tx.clone();
                                    let ctx_c = ctx.clone();
                                    std::thread::spawn(move || {
                                        let result = firebase::sign_up_with_username(
                                            &email,
                                            &password,
                                            &chosen_username,
                                        );
                                        let _ = tx.send(AsyncPlaybackMsg::AuthReady {
                                            result,
                                            is_signup: true,
                                            session_path,
                                        });
                                        ctx_c.request_repaint();
                                    });
                                }
                                views::settings::AuthAction::SignOut => {
                                    firebase::clear_session(&session_path);
                                    self.firebase_session = None;
                                    self.pending_guest_sync = false;
                                    self.auth_status = Some("Signed out".to_string());
                                }
                                views::settings::AuthAction::ConfirmGuestSync | views::settings::AuthAction::SyncCloud => {
                                    firebase::reset_quota_backoff();
                                    self.pending_guest_sync = false;
                                    if let Some(sess) = self.firebase_session.clone() {
                                        self.auth_status = Some("Syncing with Firestore...".to_string());
                                        let pls = self.playlists.clone();
                                        let sync_stats = self.config.general.collect_listening_stats
                                            && self.config.general.sync_listening_stats;
                                        let liked: Vec<Track> = self
                                            .library_tracks
                                            .iter()
                                            .filter(|t| t.liked || (sync_stats && t.play_count > 0))
                                            .cloned()
                                            .collect();
                                        let cfg = self.config.clone();
                                        let tx = self.playback_tx.clone();
                                        let ctx_c = ctx.clone();
                                        std::thread::spawn(move || {
                                            for pl in &pls {
                                                let _ = firebase::sync_playlist(&sess, pl, &pl.tracks);
                                            }
                                            for t in &liked {
                                                let _ = firebase::sync_song_with_stats(&sess, t, sync_stats);
                                            }
                                            let _ = firebase::sync_user_settings(&sess, &cfg);
                                            let snapshot = firebase::fetch_full_cloud_snapshot(&sess).ok();
                                            let _ = tx.send(AsyncPlaybackMsg::CloudSyncReady {
                                                snapshot,
                                                force_apply_settings: true,
                                                status: "Synced playlists, liked songs & settings!".to_string(),
                                            });
                                            ctx_c.request_repaint();
                                        });
                                    }
                                }
                                views::settings::AuthAction::DismissGuestSync => {
                                    self.pending_guest_sync = false;
                                    if self.firebase_session.is_some() {
                                        self.auth_status = Some("Fetching cloud library...".to_string());
                                        self.spawn_cloud_pull(
                                            ctx,
                                            "Kept cloud library without uploading guest playlists.",
                                        );
                                    } else {
                                        self.auth_status = Some("Kept cloud library without uploading guest playlists.".to_string());
                                    }
                                }
                                views::settings::AuthAction::ChangePassword => {
                                    let new_pw = ctx.data_mut(|d| {
                                        let id = egui::Id::new("settings_pending_new_password");
                                        let val = d.get_temp::<String>(id).unwrap_or_default();
                                        d.remove::<String>(id);
                                        val
                                    });
                                    if new_pw.is_empty() {
                                        self.auth_status = Some("Enter a new password first.".to_string());
                                    } else if let Some(sess) = self.firebase_session.clone() {
                                        self.auth_status = Some("Updating password...".to_string());
                                        let tx = self.playback_tx.clone();
                                        let ctx_c = ctx.clone();
                                        std::thread::spawn(move || {
                                            let result = firebase::update_password(&sess, &new_pw);
                                            let _ = tx.send(AsyncPlaybackMsg::PasswordChanged {
                                                result,
                                                session_path,
                                            });
                                            ctx_c.request_repaint();
                                        });
                                    }
                                }
                                views::settings::AuthAction::None => {}
                            }
                        }
                    }
                    });
                });

            if !is_mobile && palette.is_liquid && !palette.is_apple {
                if let Some(cr) = liquid_central_rect {
                    let bar_rect = egui::Rect::from_min_max(
                        egui::pos2(cr.min.x, (cr.max.y - 84.0).max(cr.min.y)),
                        cr.max,
                    );
                    egui::Area::new(egui::Id::new("liquid_player_overlay"))
                        .order(egui::Order::Middle)
                        .fixed_pos(bar_rect.min)
                        .show(ctx, |ui| {
                            ui.set_min_size(bar_rect.size());
                            ui.set_max_size(bar_rect.size());
                            let prev_rem_time = self.config.playback.show_remaining_time;
                            render_player_bar(
                                ui,
                                &mut self.audio,
                                &palette,
                                &self.covers,
                                &mut self.is_fullscreen,
                                &mut self.is_mini_player,
                                &mut self.show_lyrics_drawer,
                                &mut self.show_queue_drawer,
                                &mut self.show_audio_fx,
                                self.sleep_timer != SleepTimerMode::Off,
                                &mut self.config.playback.show_remaining_time,
                                &mut on_toggle_like,
                                &mut on_prev_next,
                                &mut on_swap_monitor,
                                &mut on_open_artist,
                            );
                            if self.config.playback.show_remaining_time != prev_rem_time {
                                on_save_config = true;
                            }
                        });
                }
            }

            if is_mobile && !matches!(self.current_view, NavView::Settings | NavView::Credits) {
                let shell = mobile::shell::render_bottom_chrome(
                    ctx,
                    self.current_view,
                    &mut self.audio,
                    &self.covers,
                    &mobile_theme,
                );
                if let Some(tab) = shell.select_tab {
                    match tab {
                        mobile::MobileTab::Listen => self.current_view = NavView::Home,
                        mobile::MobileTab::Explore => self.current_view = NavView::Explore,
                        mobile::MobileTab::Search => self.current_view = NavView::Search,
                        mobile::MobileTab::Library => {
                            self.selected_playlist_id = None;
                            self.current_view = NavView::Library;
                        }
                    }
                }
                if shell.open_now_playing {
                    self.is_fullscreen = true;
                }
                if shell.open_queue {
                    self.show_queue_drawer = true;
                }
                if let Some(dir) = shell.prev_next {
                    on_prev_next = Some(dir);
                }
            }
        }

        if let Some(mut tracks) = shuffle_tracks_req {
            if tracks.len() > 1 {
                let mut seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(1);
                for i in (1..tracks.len()).rev() {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let j = (seed as usize) % (i + 1);
                    tracks.swap(i, j);
                }
            }
            if !tracks.is_empty() {
                if self.current_view == NavView::Playlists {
                    if let Some(ref pid) = self.selected_playlist_id {
                        let pname = self.playlists.iter().find(|p| &p.id == pid).map(|p| p.title.clone()).unwrap_or_else(|| "Playlist".to_string());
                        self.active_playlist_source = Some((pid.clone(), pname));
                    }
                } else {
                    self.active_playlist_source = None;
                }
                let first = tracks.remove(0);
                self.audio.set_queue(tracks);
                on_play_track = Some(first);
                queue_already_set = true;
            }
        }

        match pending_pl_action {
            views::playlists::PlaylistViewAction::None => {}
            views::playlists::PlaylistViewAction::Open(pid) => {
                self.selected_playlist_id = Some(pid);
                self.current_view = NavView::Playlists;
            }
            views::playlists::PlaylistViewAction::NewPlaylistModal => {
                on_create_playlist = true;
            }
            views::playlists::PlaylistViewAction::ImportPlaylist => {
                self.selected_playlist_id = None;
                self.current_view = NavView::PlaylistTransfer;
            }
            views::playlists::PlaylistViewAction::Back => {
                self.selected_playlist_id = None;
            }
            views::playlists::PlaylistViewAction::Create(title) => {
                if let Ok(created) = self.db.create_playlist(&title, None) {
                    let new_id = created.id.clone();
                    self.selected_playlist_id = Some(new_id.clone());
                    self.current_view = NavView::Playlists;
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&new_id);
                }
            }
            views::playlists::PlaylistViewAction::Rename(pid, new_title) => {
                if self.db.rename_playlist(&pid, &new_title).is_ok() {
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&pid);
                }
            }
            #[allow(unused_variables)]
            views::playlists::PlaylistViewAction::ChangeCover(pid) => {
                #[cfg(not(target_os = "android"))]
                {
                    if let Some(src_path) = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                        .pick_file()
                    {
                        let ext = src_path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png");
                        let _ = std::fs::create_dir_all(&self.config.storage.artwork_dir);
                        let safe_id: String = pid
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                            .collect();
                        let dest = self
                            .config
                            .storage
                            .artwork_dir
                            .join(format!("playlist_cover_{}.{}", safe_id, ext));
                        if std::fs::copy(&src_path, &dest).is_ok() {
                            let dest_str = dest.to_string_lossy().to_string();
                            if self.db.update_playlist_artwork(&pid, &dest_str).is_ok() {
                                self.covers.invalidate_key(&format!("playlist:{}", pid));
                                self.refresh_data();
                                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid).cloned() {
                                    self.covers.ensure_playlist_cover(ctx, &pl);
                                }
                                self.sync_playlist_to_cloud(&pid);
                            }
                        }
                    }
                }
            }
            views::playlists::PlaylistViewAction::TogglePin(pid) => {
                if self.db.toggle_playlist_pinned(&pid).is_ok() {
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&pid);
                }
            }
            views::playlists::PlaylistViewAction::ToggleFavorite(pid) => {
                if self.db.toggle_playlist_favorited(&pid).is_ok() {
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&pid);
                }
            }
            views::playlists::PlaylistViewAction::Delete(pid) => {
                let allow_del = if self.config.general.confirm_playlist_delete {
                    let confirm_key = egui::Id::new("confirm_pl_delete_gate");
                    let now = std::time::Instant::now();
                    let armed = ctx.data_mut(|d| {
                        d.get_temp::<(String, std::time::Instant)>(confirm_key)
                            .map(|(id, t0)| id == pid && t0.elapsed().as_secs() < 6)
                            .unwrap_or(false)
                    });
                    if armed {
                        ctx.data_mut(|d| {
                            d.remove::<(String, std::time::Instant)>(confirm_key);
                        });
                        true
                    } else {
                        ctx.data_mut(|d| d.insert_temp(confirm_key, (pid.clone(), now)));
                        self.preload_toast = Some((
                            "Tap Delete again within 6s to confirm".to_string(),
                            1,
                            1,
                            now,
                        ));
                        false
                    }
                } else {
                    true
                };
                if allow_del && self.db.delete_playlist(&pid).is_ok() {
                    if self.selected_playlist_id.as_deref() == Some(pid.as_str()) {
                        self.selected_playlist_id = None;
                    }
                    self.refresh_data();
                    self.delete_playlist_from_cloud(&pid);
                }
            }
            views::playlists::PlaylistViewAction::PlayPlaylist(pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid) {
                    let tracks = pl.tracks.clone();
                    if !tracks.is_empty() {
                        self.selected_playlist_id = Some(pid);
                        self.audio.set_playlist_queue(tracks);
                        on_play_track = self.audio.pop_next();
                        queue_already_set = true;
                    }
                }
            }
            views::playlists::PlaylistViewAction::Preload(pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid) {
                    let total = pl.tracks.len();
                    let pl_title = pl.title.clone();
                    let to_preload: Vec<Track> = pl
                        .tracks
                        .iter()
                        .filter(|t| {
                            let already_local = t.local_path.as_ref().map(|p| PathBuf::from(p).exists()).unwrap_or(false);
                            !already_local
                                && self.ytdlp.get_cached_path(&t.id).is_none()
                                && !self.preloading_ids.contains(&t.id)
                        })
                        .cloned()
                        .collect();
                    let already_done = total.saturating_sub(to_preload.len());
                    self.preload_toast = Some((pl_title.clone(), already_done, total, std::time::Instant::now()));
                    for t in &to_preload {
                        self.preloading_ids.insert(t.id.clone());
                    }
                    if !to_preload.is_empty() {
                        let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                        let cache_dir = self.config.storage.cache_dir.clone();
                        let quality = self.config.playback.audio_quality;
                        let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                        let tx = self.playback_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                            let lossless_url = lossless_api_url.trim();
                            let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                            let mut done = already_done;
                            for t in to_preload {
                                let _ = service.download_and_cache_with_source(&t, quality, lossless_opt);
                                done += 1;
                                let _ = tx.send(AsyncPlaybackMsg::PreloadProgress {
                                    playlist_title: pl_title.clone(),
                                    done,
                                    total,
                                });
                                ctx_c.request_repaint();
                            }
                        });
                    }
                }
            }
            views::playlists::PlaylistViewAction::Export(pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid).cloned() {
                    export_playlist_to_file(&pl);
                }
            }
            views::playlists::PlaylistViewAction::Duplicate(pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid).cloned() {
                    let copy_title = format!("{} (Copy)", pl.title);
                    if let Ok(new_pl) = self.db.create_playlist(&copy_title, pl.description.as_deref()) {
                        for t in &pl.tracks {
                            let _ = self.db.upsert_track(t);
                            let _ = self.db.add_track_to_playlist(&new_pl.id, &t.id);
                        }
                        self.refresh_data();
                        self.sync_playlist_to_cloud(&new_pl.id);
                        self.action_toast = Some((
                            format!("Duplicated as \"{}\"", copy_title),
                            false,
                            std::time::Instant::now(),
                        ));
                    }
                }
            }
            views::playlists::PlaylistViewAction::RemoveDuplicates(pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == pid).cloned() {
                    let mut seen_ids = std::collections::HashSet::new();
                    let mut seen_ta = std::collections::HashSet::new();
                    let mut kept: Vec<String> = Vec::with_capacity(pl.tracks.len());
                    for t in &pl.tracks {
                        let ta = format!("{}|{}", t.title.trim().to_lowercase(), t.artist.trim().to_lowercase());
                        if seen_ids.insert(t.id.clone()) && seen_ta.insert(ta) {
                            kept.push(t.id.clone());
                        }
                    }
                    let removed = pl.tracks.len().saturating_sub(kept.len());
                    if removed > 0 {
                        if self.db.replace_playlist_tracks(&pid, &kept).is_ok() {
                            self.refresh_data();
                            self.sync_playlist_to_cloud(&pid);
                            self.action_toast = Some((
                                format!("Removed {} duplicate song(s)", removed),
                                false,
                                std::time::Instant::now(),
                            ));
                        }
                    } else {
                        self.action_toast = Some((
                            "No duplicate songs found".to_string(),
                            false,
                            std::time::Instant::now(),
                        ));
                    }
                }
            }
            views::playlists::PlaylistViewAction::Clear(pid) => {
                let pl_name = self
                    .playlists
                    .iter()
                    .find(|p| p.id == pid)
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| "playlist".to_string());
                if self.db.replace_playlist_tracks(&pid, &[]).is_ok() {
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&pid);
                    self.action_toast = Some((
                        format!("Cleared all songs from \"{}\"", pl_name),
                        false,
                        std::time::Instant::now(),
                    ));
                }
            }
        }

        if on_save_queue_as_playlist {
            let mut tracks_to_save: Vec<Track> = Vec::new();
            if let Some(cur) = audio_status.current_track.clone() {
                tracks_to_save.push(cur);
            }
            tracks_to_save.extend(self.audio.queue());
            if !tracks_to_save.is_empty() {
                let name = format!("Queue ({})", chrono::Local::now().format("%b %d %H:%M"));
                if let Ok(new_pl) = self.db.create_playlist(&name, Some("Saved from Up Next queue")) {
                    for t in &tracks_to_save {
                        let _ = self.db.upsert_track(t);
                        let _ = self.db.add_track_to_playlist(&new_pl.id, &t.id);
                    }
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&new_pl.id);
                    self.action_toast = Some((
                        format!("Saved {} songs as \"{}\"", tracks_to_save.len(), name),
                        false,
                        std::time::Instant::now(),
                    ));
                }
            }
        }

        let mut open_lyric_picker = false;
        let mut trigger_import_lyrics = false;
        let mut open_audio_picker = false;
        let showing_mobile_home = is_mobile
            && !self.is_mini_player
            && !self.is_fullscreen
            && fs_t <= 0.01
            && self.current_view == NavView::Home;
        if showing_mobile_home {
            let block_exp = self.config.playback.block_explicit_content;
            let hero_tr = self
                .recently_played
                .iter()
                .find(|t| !block_exp || !uphold_core::content_filter::is_explicit_track(t))
                .or_else(|| {
                    self.library_tracks
                        .iter()
                        .find(|t| !block_exp || !uphold_core::content_filter::is_explicit_track(t))
                })
                .cloned();
            if let Some(ref tr) = hero_tr {
                self.covers.ensure_hd_track_cover(ctx, tr, simple_mode);
            } else {
                self.covers.release_hd_cover();
            }
        } else if self.is_mini_player || (!self.is_fullscreen && fs_t <= 0.01) {
            self.covers.release_hd_cover();
        }
        if !self.is_mini_player && (self.is_fullscreen || fs_t > 0.01) {
            if let Some(ref tr) = audio_status.current_track {
                self.covers.ensure_hd_track_cover(ctx, tr, simple_mode);
            }
            if let Some(next_tr) = self.audio.queue().first().cloned() {
                self.covers.prewarm_hd_track_cover(ctx, &next_tr);
            }
            let lyric_tint = audio_status.current_track.as_ref().and_then(|tr| {
                views::fullscreen::lyric_tint_for_mode(
                    self.config.appearance.lyric_color_mode,
                    self.covers.palette_for_track(tr),
                    false,
                )
            });
            views::fullscreen::set_active_lyric_tint(lyric_tint);
            let lyric_anim = if self.config.appearance.player_appearance != uphold_core::models::PlayerAppearance::Custom {
                uphold_core::models::LyricAnimPreset::Smooth
            } else {
                self.config.appearance.custom_player.lyric_anim
            };
            views::fullscreen::set_active_lyric_anim(lyric_anim);
            views::fullscreen::set_active_romanize(self.config.playback.romanize_lyrics);
            let display_lyrics = compute_display_lyrics(&self.lyrics, &self.config.playback);
            if is_mobile {
                let mut render_mob_np = |ui: &mut egui::Ui| {
                    let np_out = mobile::now_playing::render_mobile_now_playing(
                        ui,
                        &palette,
                        &mobile_theme,
                        &mut self.audio,
                        &display_lyrics,
                        &self.covers,
                        &mut self.is_fullscreen,
                        &mut self.fullscreen_mode,
                        &mut self.config.appearance.player_appearance,
                        &self.config.appearance.custom_player,
                        self.config.appearance.lyric_distance_blur,
                        self.config.playback.show_remaining_time,
                        self.config.appearance.show_visualizer && !simple_mode,
                        mobile_fx_active,
                        &mut self.lyric_offset_sec,
                    );
                    if np_out.save_appearance {
                        on_save_config = true;
                    }
                    if let Some(id) = np_out.toggle_like {
                        on_toggle_like = Some(id);
                    }
                    if let Some(dir) = np_out.prev_next {
                        on_prev_next = Some(dir);
                    }
                    if let Some(art) = np_out.open_artist {
                        on_open_artist = Some(art);
                    }
                    if np_out.open_lyric_picker {
                        open_lyric_picker = true;
                    }
                    if np_out.import_lyrics {
                        trigger_import_lyrics = true;
                    }
                    if np_out.open_audio_picker {
                        open_audio_picker = true;
                    }
                    if np_out.open_queue {
                        self.show_queue_drawer = true;
                    }
                    if np_out.open_audio_fx {
                        self.show_audio_fx = true;
                    }
                    if let Some(tr) = np_out.open_more_track {
                        mobile::sheets::open_track_sheet(ui.ctx(), tr);
                    }
                    if np_out.toggle_remaining_time {
                        self.config.playback.show_remaining_time = !self.config.playback.show_remaining_time;
                        on_save_config = true;
                    }
                };
                if fs_fully_open {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none().fill(mobile_theme.canvas))
                        .show(ctx, |ui| render_mob_np(ui));
                } else {
                    let screen = ctx.screen_rect();
                    let ease = 1.0 - (1.0 - fs_t).powi(3);
                    let slide_y = (1.0 - ease) * screen.height();
                    egui::Area::new(egui::Id::new("fullscreen_transition_overlay"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(egui::pos2(screen.min.x, screen.min.y + slide_y))
                        .show(ctx, |ui| {
                            ui.set_min_size(screen.size());
                            ui.set_max_size(screen.size());
                            render_mob_np(ui);
                        });
                }
            } else if fs_fully_open {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(palette.bg_base))
                    .show(ctx, |ui| {
                        render_fullscreen_view(
                            ui,
                            &mut self.audio,
                            &display_lyrics,
                            &palette,
                            &self.covers,
                            &mut self.is_fullscreen,
                            &mut self.fullscreen_mode,
                            &mut self.config.appearance.player_appearance,
                            &self.config.appearance.custom_player,
                            self.config.appearance.lyric_distance_blur,
                            &mut on_save_config,
                            &mut on_toggle_like,
                            &mut on_prev_next,
                            &mut on_swap_monitor,
                            &mut self.lyric_offset_sec,
                            &mut open_lyric_picker,
                            &mut trigger_import_lyrics,
                            &mut open_audio_picker,
                        );
                    });
            } else {
                let screen = ctx.screen_rect();
                let ease = 1.0 - (1.0 - fs_t).powi(3);
                let slide_y = (1.0 - ease) * screen.height() * 0.14;
                egui::Area::new(egui::Id::new("fullscreen_transition_overlay"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui::pos2(screen.min.x, screen.min.y + slide_y))
                    .show(ctx, |ui| {
                        ui.set_min_size(screen.size());
                        ui.set_max_size(screen.size());
                        ui.multiply_opacity(ease);
                        ui.painter().rect_filled(ui.max_rect(), 0.0, palette.bg_base);
                        render_fullscreen_view(
                            ui,
                            &mut self.audio,
                            &display_lyrics,
                            &palette,
                            &self.covers,
                            &mut self.is_fullscreen,
                            &mut self.fullscreen_mode,
                            &mut self.config.appearance.player_appearance,
                            &self.config.appearance.custom_player,
                            self.config.appearance.lyric_distance_blur,
                            &mut on_save_config,
                            &mut on_toggle_like,
                            &mut on_prev_next,
                            &mut on_swap_monitor,
                            &mut self.lyric_offset_sec,
                            &mut open_lyric_picker,
                            &mut trigger_import_lyrics,
                            &mut open_audio_picker,
                        );
                    });
            }
        }
        if (self.lyric_offset_sec - self.last_saved_lyric_offset).abs() > 0.001 {
            self.last_saved_lyric_offset = self.lyric_offset_sec;
            if let Some(cur) = self.audio.status().current_track {
                let _ = self.db.save_track_lyric_offset(&cur.id, self.lyric_offset_sec);
                let ta_key = format!("ta:{}|{}", cur.title.trim().to_lowercase(), cur.artist.trim().to_lowercase());
                let _ = self.db.save_track_lyric_offset(&ta_key, self.lyric_offset_sec);
            }
        }
        if open_lyric_picker {
            if let Some(cur) = self.audio.status().current_track {
                self.lyric_picker_open = true;
                self.lyric_picker_loading = true;
                self.lyric_candidates.clear();
                let tx = self.playback_tx.clone();
                let ctx_c = ctx.clone();
                let tid = cur.id.clone();
                let title = cur.title.clone();
                let artist = cur.artist.clone();
                std::thread::spawn(move || {
                    let candidates = MetadataScanner::search_lrclib_candidates(&title, &artist);
                    let _ = tx.send(AsyncPlaybackMsg::LyricCandidatesReady { track_id: tid, candidates });
                    ctx_c.request_repaint();
                });
            }
        }
        if open_audio_picker {
            if let Some(cur) = self.audio.status().current_track {
                on_track_action = Some(widgets::TrackAction::RepickAudio(cur));
            }
        }

        if is_mobile {
            mobile::sheets::render_track_action_sheet(
                ctx,
                &self.playlists,
                &self.covers,
                &mobile_theme,
                &mut on_track_action,
            );
            mobile::sheets::render_queue_sheet(
                ctx,
                &mut self.audio,
                &self.covers,
                &mut self.show_queue_drawer,
                &mobile_theme,
                &mut on_play_queue_idx,
            );
            mobile::sheets::render_audio_studio_sheet(
                ctx,
                &mut self.audio,
                &mut self.show_audio_fx,
                &mut self.sleep_timer,
                &mobile_theme,
            );
        } else {
            render_audio_fx_window(
                ctx,
                &mut self.audio,
                &palette,
                &mut self.show_audio_fx,
                &mut self.sleep_timer,
            );
        }

        if self.lyric_picker_open {
            let mut open = self.lyric_picker_open;
            let mut picked_lyrics: Option<LyricsData> = None;
            if is_mobile {
                let (pl, imp) = mobile::sheets::render_lyric_picker_sheet(
                    ctx,
                    &mut open,
                    self.lyric_picker_loading,
                    &self.lyric_candidates,
                    &mobile_theme,
                );
                picked_lyrics = pl;
                if imp {
                    trigger_import_lyrics = true;
                }
            } else {
                let screen = ctx.screen_rect();
                let win_w = (screen.width() - 32.0).clamp(280.0, 460.0);
                egui::Window::new("Pick Lyrics Match")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .fixed_size(egui::vec2(win_w, 380.0))
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Import Lyrics (.lrc)").clicked() {
                                trigger_import_lyrics = true;
                            }
                            ui.label(egui::RichText::new("Load your own synced .lrc file").size(11.5).weak());
                        });
                        ui.separator();
                        if self.lyric_picker_loading {
                            ui.label("Searching LRCLIB matches...");
                        } else if self.lyric_candidates.is_empty() {
                            ui.label("No alternate LRCLIB matches found.");
                        } else {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for cand in &self.lyric_candidates {
                                    let dur_m = (cand.duration_sec / 60.0).floor() as u32;
                                    let dur_s = (cand.duration_sec % 60.0).round() as u32;
                                    let tag = if cand.synced { "Synced" } else { "Plain" };
                                    let label = format!(
                                        "{} — {}\n{} · {}:{:02} · {} ({} lines)",
                                        cand.track_name, cand.artist_name, cand.album_name, dur_m, dur_s, tag, cand.line_count
                                    );
                                    if ui.selectable_label(false, label).clicked() {
                                        picked_lyrics = Some(cand.lyrics.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                        }
                    });
            }
            if let Some(new_lyr) = picked_lyrics {
                if let Some(cur) = self.audio.status().current_track {
                    let _ = self.db.save_track_lyrics(&cur.id, &new_lyr);
                    let _ = self.db.save_track_lyric_offset(&cur.id, 0.0);
                    update_shared_lyrics(&cur.id, new_lyr.clone());
                }
                self.lyrics = new_lyr;
                self.lyric_offset_sec = 0.0;
                self.last_saved_lyric_offset = 0.0;
                open = false;
            }
            self.lyric_picker_open = open;
        }
        if trigger_import_lyrics {
            #[cfg(not(target_os = "android"))]
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Lyrics Files", &["lrc", "txt"])
                    .pick_file()
                {
                    if let Ok(bytes) = std::fs::read(&path) {
                        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("lyrics.lrc");
                        self.import_lrc_bytes(&bytes, fname);
                    }
                }
            }
            #[cfg(target_os = "android")]
            {
                self.pending_lrc_android_pick = true;
                uphold_core::media_bridge::request_android_file_pick();
            }
        }
        #[cfg(target_os = "android")]
        if self.pending_lrc_android_pick {
            if let Some(path_str) = uphold_core::media_bridge::pop_picked_playlist_file() {
                self.pending_lrc_android_pick = false;
                if let Ok(bytes) = std::fs::read(&path_str) {
                    let fname = std::path::Path::new(&path_str)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("lyrics.lrc");
                    self.import_lrc_bytes(&bytes, fname);
                }
            }
        }

        if let Some(ref pick_track) = self.audio_picker_track.clone() {
            let mut open = true;
            let mut chosen_vid: Option<String> = None;
            if is_mobile {
                chosen_vid = mobile::sheets::render_audio_picker_sheet(
                    ctx,
                    pick_track,
                    &mut open,
                    self.audio_picker_loading,
                    &self.audio_candidates,
                    &mobile_theme,
                );
            } else {
                let screen = ctx.screen_rect();
                let win_w = (screen.width() - 32.0).clamp(280.0, 480.0);
                egui::Window::new("Re-pick Audio Source")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .fixed_size(egui::vec2(win_w, 360.0))
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new(format!("{} — {}", pick_track.artist, pick_track.title))
                                .family(widgets::semibold())
                                .size(13.0),
                        );
                        ui.add_space(6.0);
                        if self.audio_picker_loading {
                            ui.label("Searching YouTube Music sources...");
                        } else if self.audio_candidates.is_empty() {
                            ui.label("No sources found.");
                        } else {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for cand in &self.audio_candidates {
                                    let dur_m = cand.duration_sec / 60;
                                    let dur_s = cand.duration_sec % 60;
                                    let label = format!(
                                        "{}\n{} · {}:{:02}",
                                        cand.title, cand.channel, dur_m, dur_s
                                    );
                                    if ui.selectable_label(false, label).clicked() {
                                        chosen_vid = Some(cand.video_id.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                        }
                    });
            }
            if let Some(vid) = chosen_vid {
                let is_playing_this = self
                    .audio
                    .status()
                    .current_track
                    .as_ref()
                    .map(|t| t.id == pick_track.id)
                    .unwrap_or(false);
                if is_playing_this {
                    self.audio.stop();
                }
                if let Some(cached) = self.ytdlp.get_cached_path(&pick_track.id) {
                    let _ = std::fs::remove_file(cached);
                }
                let mut updated = pick_track.clone();
                updated.local_path = None;
                updated.stream_url = Some(format!("https://music.youtube.com/watch?v={}", vid));
                let _ = self.db.upsert_track(&updated);
                for pl in &mut self.playlists {
                    for t in &mut pl.tracks {
                        if t.id == updated.id {
                            t.local_path = None;
                            t.stream_url = updated.stream_url.clone();
                        }
                    }
                }
                if let Some(sess) = self.firebase_session.clone() {
                    let c_tr = updated.clone();
                    std::thread::spawn(move || {
                        let _ = firebase::sync_song(&sess, &c_tr);
                    });
                }
                self.refresh_data();
                on_play_track = Some(updated);
                open = false;
            }
            if !open {
                self.audio_picker_track = None;
            }
        }

        if let Some((msg, is_err, ts)) = self.action_toast.clone() {
            let elapsed = ts.elapsed().as_secs_f32();
            if elapsed >= 2.6 {
                self.action_toast = None;
            } else {
                let fade = if simple_mode {
                    1.0
                } else if elapsed < 0.14 {
                    (elapsed / 0.14).clamp(0.0, 1.0)
                } else if elapsed > 2.25 {
                    ((2.6 - elapsed) / 0.35).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let slide_y = if simple_mode { 0.0 } else { (1.0 - fade) * 8.0 };
                let (anchor, offset) = if is_mobile {
                    (egui::Align2::CENTER_TOP, Vec2::new(0.0, mobile::tokens::top_safe_inset() + 10.0 + slide_y))
                } else {
                    (egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -96.0 + slide_y))
                };
                egui::Area::new(egui::Id::new("uphold_action_toast"))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .anchor(anchor, offset)
                    .show(ctx, |ui| {
                        ui.multiply_opacity(fade);
                        let dot_col = if is_err {
                            Color32::from_rgb(245, 92, 92)
                        } else {
                            palette.accent
                        };
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(18, 20, 28, 238))
                            .stroke(egui::Stroke::new(1.0_f32, widgets::with_alpha(dot_col, 110)))
                            .rounding(egui::Rounding::same(18.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dr, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 3.6, dot_col);
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(&msg)
                                            .family(widgets::semibold())
                                            .size(12.5)
                                            .color(Color32::WHITE),
                                    );
                                });
                            });
                    });
                if !simple_mode && (elapsed < 0.16 || elapsed > 2.2) {
                    ctx.request_repaint();
                }
            }
        }

        if let Some(yt_err) = uphold_ytdlp::ytdlp_broken_notice() {
            let (toast_anchor, toast_offset) = if is_mobile {
                (egui::Align2::CENTER_TOP, Vec2::new(0.0, mobile::tokens::top_safe_inset() + 56.0))
            } else {
                (egui::Align2::RIGHT_TOP, Vec2::new(-18.0, 68.0))
            };
            egui::Area::new(egui::Id::new("ytdlp_broken_toast_area"))
                .order(egui::Order::Foreground)
                .anchor(toast_anchor, toast_offset)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(palette.bg_surface)
                        .stroke(egui::Stroke::new(1.2_f32, Color32::from_rgb(245, 158, 11)))
                        .rounding(14.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_max_width(if is_mobile { 320.0 } else { 420.0 });
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(yt_err)
                                        .family(widgets::semibold())
                                        .size(12.0)
                                        .color(palette.text_primary),
                                );
                                ui.add_space(8.0);
                                if ui.button("Sources").clicked() {
                                    self.current_view = NavView::Settings;
                                    uphold_ytdlp::clear_ytdlp_broken_notice();
                                }
                                if ui.button("✕").clicked() {
                                    uphold_ytdlp::clear_ytdlp_broken_notice();
                                }
                            });
                        });
                });
        }

        if let Some((pl_title, done, total, updated_at)) = self.preload_toast.clone() {
            let finished = done >= total;
            if finished && updated_at.elapsed() >= std::time::Duration::from_secs(5) {
                self.preload_toast = None;
            } else {
                let msg = if finished {
                    format!("Preload complete! \"{}\" ({}/{})", pl_title, done, total)
                } else {
                    format!("Preloading \"{}\"... ({}/{})", pl_title, done, total)
                };
                let (toast_anchor, toast_offset) = if is_mobile {
                    (egui::Align2::CENTER_TOP, Vec2::new(0.0, mobile::tokens::top_safe_inset() + 8.0))
                } else {
                    (egui::Align2::RIGHT_TOP, Vec2::new(-18.0, 18.0))
                };
                egui::Area::new(egui::Id::new("preload_toast_area"))
                    .order(egui::Order::Foreground)
                    .anchor(toast_anchor, toast_offset)
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(palette.bg_surface)
                            .stroke(egui::Stroke::new(1.2_f32, palette.accent))
                            .rounding(14.0)
                            .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (icon_r, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), egui::Sense::hover());
                                    widgets::paint_icon(
                                        ui.painter(),
                                        icon_r,
                                        widgets::Icon::Disc,
                                        palette.accent,
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .family(widgets::semibold())
                                            .size(12.5)
                                            .color(palette.text_primary),
                                    );
                                });
                            });
                    });
                if !finished {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
            }
        }

        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_req_open_cast"))).unwrap_or(false) {
            self.cast_modal_open = true;
            if self.cast.devices_snapshot().is_empty() {
                self.cast.start_scan();
            }
        }
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_req_open_listen_together"))).unwrap_or(false) {
            self.is_fullscreen = false;
            self.current_view = if cfg!(target_os = "android") || ctx.screen_rect().width() < 760.0 {
                NavView::Explore
            } else {
                NavView::ListenTogether
            };
        }
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_req_toggle_romanize"))).unwrap_or(false) {
            self.config.playback.romanize_lyrics = !self.config.playback.romanize_lyrics;
            views::fullscreen::set_active_romanize(self.config.playback.romanize_lyrics);
            on_save_config = true;
        }
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_req_toggle_mv"))).unwrap_or(false) {
            self.config.appearance.video_snippet = !self.config.appearance.video_snippet;
            on_save_config = true;
        }

        let custom_bg_path = self.config.appearance.custom_fullscreen_bg_path.trim().to_string();
        let want_custom_bg = !custom_bg_path.is_empty() && (self.is_fullscreen || is_mobile);
        let want_snippet_stage = !want_custom_bg
            && self.config.appearance.video_snippet
            && (self.is_fullscreen || (is_mobile && audio_status.current_track.is_some()));
        if want_custom_bg {
            let lower = custom_bg_path.to_lowercase();
            let is_img = lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".webp")
                || lower.ends_with(".bmp");
            if is_img {
                if self.music_video.enabled {
                    self.music_video.disable();
                }
                let bg_cache_id = egui::Id::new("uphold_custom_fs_bg_tex");
                let cached = ctx.data_mut(|d| {
                    d.get_temp::<(String, Option<egui::TextureHandle>)>(bg_cache_id)
                });
                let tex_opt = match cached {
                    Some((p, t)) if p == custom_bg_path => t,
                    _ => {
                        let loaded = image::open(&custom_bg_path).ok().map(|im| {
                            let rgba = im.to_rgba8();
                            let (w, h) = rgba.dimensions();
                            let ci = egui::ColorImage::from_rgba_unmultiplied(
                                [w as usize, h as usize],
                                rgba.as_raw(),
                            );
                            ctx.load_texture("uphold_custom_fs_bg", ci, egui::TextureOptions::LINEAR)
                        });
                        ctx.data_mut(|d| {
                            d.insert_temp(bg_cache_id, (custom_bg_path.clone(), loaded.clone()));
                        });
                        loaded
                    }
                };
                views::fullscreen::set_active_video_snippet_texture(
                    tex_opt.as_ref().map(|t| (t.id(), t.size_vec2())),
                );
            } else {
                self.music_video.enabled = true;
                self.music_video.request_local_file(&custom_bg_path);
                let ff = resolve_bin_tool(&self.config.advanced.ffmpeg_path, "ffmpeg");
                self.music_video.poll(ctx, &ff, 0.0, true);
                let tex_info = if self.music_video.error.is_none() {
                    self.music_video.texture.as_ref().map(|t| (t.id(), t.size_vec2()))
                } else {
                    None
                };
                views::fullscreen::set_active_video_snippet_texture(tex_info);
            }
        } else if want_snippet_stage {
            self.music_video.enabled = true;
            if let Some(ref tr) = audio_status.current_track {
                if self.music_video.track_id != tr.id {
                    let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                    let svc = YtDlpService::new(&ytdlp_bin, &self.config.storage.cache_dir);
                    self.music_video.request_for_track(&tr.id, &tr.title, &tr.artist, svc);
                }
                let ff = resolve_bin_tool(&self.config.advanced.ffmpeg_path, "ffmpeg");
                self.music_video.poll(
                    ctx,
                    &ff,
                    audio_status.position_sec,
                    audio_status.state == uphold_audio::PlaybackState::Playing,
                );
                let tex_info = if self.music_video.error.is_none() {
                    self.music_video
                        .texture
                        .as_ref()
                        .map(|t| (t.id(), t.size_vec2()))
                } else {
                    None
                };
                views::fullscreen::set_active_video_snippet_texture(tex_info);
            } else {
                views::fullscreen::set_active_video_snippet_texture(None);
            }
        } else {
            if self.music_video.enabled {
                self.music_video.disable();
            }
            ctx.data_mut(|d| {
                d.remove::<(String, Option<egui::TextureHandle>)>(egui::Id::new("uphold_custom_fs_bg_tex"));
            });
            views::fullscreen::set_active_video_snippet_texture(None);
        }

        let want_apple_motion = (self.config.appearance.experimental_apple_motion || cfg!(target_os = "android"))
            && !self.config.appearance.eco_mode
            && !self.is_mini_player;
        if want_apple_motion {
            if self.current_view == NavView::ArtistDetail && !self.is_fullscreen {
                if let Some(ref art) = self.active_artist {
                    self.apple_motion.request_artist(&art.name);
                } else {
                    self.apple_motion.stop_artist();
                }
            } else {
                self.apple_motion.stop_artist();
            }
            if self.current_view == NavView::AlbumDetail && !self.is_fullscreen {
                if let Some(ref alb) = self.active_album {
                    self.apple_motion.request_album(&alb.title, &alb.artist);
                } else {
                    self.apple_motion.stop_album();
                }
            } else if self.is_fullscreen {
                if let Some(ref tr) = audio_status.current_track {
                    let alb_name = tr
                        .album
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&tr.title);
                    self.apple_motion.request_album(alb_name, &tr.artist);
                } else {
                    self.apple_motion.stop_album();
                }
            } else {
                self.apple_motion.stop_album();
            }
            let ff = resolve_bin_tool(&self.config.advanced.ffmpeg_path, "ffmpeg");
            self.apple_motion.poll(ctx, &ff, true);
        } else {
            self.apple_motion.stop_all();
            apple_motion::clear_active_motion();
        }

        feature_widgets::render_cast_speakers_modal(
            ctx,
            &mut self.cast_modal_open,
            &mut self.cast,
            &self.audio,
            &palette,
        );

        if self.listen_together.is_host && self.listen_together.active_room.is_some() {
            let st = self.audio.status();
            let cur_tid = st.current_track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
            let cur_playing = st.state == uphold_audio::PlaybackState::Playing;
            let track_changed = cur_tid != self.listen_together.last_sent_track_id;
            let play_changed = cur_playing != self.listen_together.last_sent_playing;
            if track_changed || play_changed {
                let ev_name = if track_changed { "track_change" } else { "play_state" };
                self.listen_together.last_sent_track_id = cur_tid.clone();
                self.listen_together.last_sent_playing = cur_playing;
                    let next_q: Vec<firebase::ListenQueueItem> = self
                        .audio
                        .queue()
                        .into_iter()
                        .take(8)
                        .map(|t| firebase::ListenQueueItem {
                            id: t.id,
                            title: t.title,
                            artist: t.artist,
                            artwork_url: t.artwork_url,
                            duration_sec: t.duration,
                        })
                        .collect();
                    if let Some(ref mut room) = self.listen_together.active_room {
                        room.track_id = cur_tid;
                        room.track_title = st.current_track.as_ref().map(|t| t.title.clone()).unwrap_or_default();
                        room.track_artist = st.current_track.as_ref().map(|t| t.artist.clone()).unwrap_or_default();
                        room.artwork_url = st.current_track.as_ref().and_then(|t| t.artwork_url.clone());
                        room.duration_sec = st.duration_sec;
                        room.position_sec = st.position_sec;
                        room.is_playing = cur_playing;
                        room.updated_epoch_ms = now_epoch_ms();
                        room.queue = next_q;
                        if let Some(ref sock) = self.listen_together.socket {
                            sock.send_event(ev_name, room.clone());
                        }
                    }
            }
        }

        if self.show_setup_guide {
            render_setup_modal(
                ctx,
                &mut self.config,
                &palette,
                self.covers.get_logo(),
                &mut on_finish_setup,
            );
        } else if let Some(crash_text) = self.pending_crash_report.clone() {
            let log_dir = self
                .config
                .storage
                .database_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("logs");
            let mut close_crash = false;
            render_crash_modal(
                ctx,
                &palette,
                &crash_text,
                &log_dir,
                &mut self.diagnostics_status,
                &mut close_crash,
            );
            if close_crash {
                uphold_core::logging::dismiss_pending_crash(&log_dir);
                self.pending_crash_report = None;
            }
        } else if self.show_updated_modal {
            let mut close_updated = false;
            let notes = {
                let g = self.update_state.lock().ok();
                let body = g.as_ref().map(|s| s.release_notes.trim()).unwrap_or("");
                if body.is_empty() {
                    updater::built_in_release_notes(updater::CURRENT_VERSION)
                } else {
                    body.to_string()
                }
            };
            render_updated_modal(
                ctx,
                &palette,
                updater::CURRENT_VERSION,
                &notes,
                &mut self.show_updated_whats_new,
                &mut close_updated,
            );
            if close_updated {
                self.show_updated_modal = false;
                self.show_updated_whats_new = false;
                self.config.general.last_seen_version = updater::CURRENT_VERSION.to_string();
                on_save_config = true;
            }
        } else if let Some((ver, dl_url, notes)) = self.available_update.clone() {
            let mut dismiss = false;
            let updates_dir = self
                .config
                .storage
                .database_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("updates");
            render_update_modal(
                ctx,
                &palette,
                &ver,
                &dl_url,
                notes.as_deref(),
                &self.update_state,
                &updates_dir,
                &mut dismiss,
            );
            if dismiss {
                self.available_update = None;
            }
        }
        }

        if self.show_create_playlist_modal {
            render_create_playlist_modal(
                ctx,
                &palette,
                &self.library_tracks,
                &self.covers,
                self.playlists.len(),
                &mut self.show_create_playlist_modal,
                &mut on_commit_transfer,
            );
        }

        if let Some(action) = on_track_action {
            match action {
                widgets::TrackAction::PlayNow(tr) => on_play_track = Some(tr),
                widgets::TrackAction::PlayNext(tr) => {
                    let tname = tr.title.clone();
                    self.audio.queue_next(tr);
                    self.action_toast = Some((format!("Playing \"{}\" next", tname), false, std::time::Instant::now()));
                }
                widgets::TrackAction::AddToQueue(tr) => {
                    let tname = tr.title.clone();
                    self.audio.queue_track(tr);
                    self.action_toast = Some((format!("Added \"{}\" to Queue", tname), false, std::time::Instant::now()));
                }
                widgets::TrackAction::ToggleLike(id) => on_toggle_like = Some(id),
                widgets::TrackAction::ViewArtist(artist) => on_open_artist = Some(artist),
                widgets::TrackAction::RepickAudio(tr) => {
                    self.audio_picker_track = Some(tr.clone());
                    self.audio_picker_loading = true;
                    self.audio_candidates.clear();
                    let tx = self.playback_tx.clone();
                    let ctx_c = ctx.clone();
                    std::thread::spawn(move || {
                        let candidates = uphold_ytdlp::search_audio_source_candidates(
                            &tr.title,
                            &tr.artist,
                            tr.duration.max(0.0) as u32,
                        );
                        let _ = tx.send(AsyncPlaybackMsg::AudioCandidatesReady {
                            track_id: tr.id,
                            candidates,
                        });
                        ctx_c.request_repaint();
                    });
                }
                widgets::TrackAction::ReorderInPlaylist(pl_id, from_idx, to_idx) => {
                    if let Some(pl) = self.playlists.iter().find(|p| p.id == pl_id).cloned() {
                        if from_idx < pl.tracks.len() && to_idx < pl.tracks.len() && from_idx != to_idx {
                            let mut tids: Vec<String> = pl.tracks.iter().map(|t| t.id.clone()).collect();
                            let moved = tids.remove(from_idx);
                            tids.insert(to_idx, moved);
                            if self.db.replace_playlist_tracks(&pl_id, &tids).is_ok() {
                                self.refresh_data();
                                self.sync_playlist_to_cloud(&pl_id);
                            }
                        }
                    }
                }
                widgets::TrackAction::DownloadOffline(track) => {
                    if self.cached_track_ids.contains(&track.id) || track.is_local {
                        self.action_toast = Some((
                            format!("\"{}\" is already playable offline", track.title),
                            false,
                            std::time::Instant::now(),
                        ));
                    } else {
                        self.action_toast = Some((
                            format!("Downloading \"{}\" for offline...", track.title),
                            false,
                            std::time::Instant::now(),
                        ));
                        let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                        let cache_dir = self.config.storage.cache_dir.clone();
                        let quality = self.config.playback.audio_quality;
                        let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                        let tx = self.playback_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                            let lossless_url = lossless_api_url.trim();
                            let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                            if service.download_and_cache_with_source(&track, quality, lossless_opt).is_ok() {
                                let _ = tx.send(AsyncPlaybackMsg::OfflineDownloadReady {
                                    track_id: track.id,
                                    title: track.title,
                                    silent: false,
                                });
                                ctx_c.request_repaint();
                            }
                        });
                    }
                }
                widgets::TrackAction::RemoveFromPlaylist { playlist_id, track_id } => {
                    let pl_name = self
                        .playlists
                        .iter()
                        .find(|p| p.id == playlist_id)
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| "playlist".to_string());
                    if self.db.remove_track_from_playlist(&playlist_id, &track_id).is_ok() {
                        self.refresh_data();
                        self.sync_playlist_to_cloud(&playlist_id);
                        self.action_toast = Some((format!("Removed from \"{}\"", pl_name), false, std::time::Instant::now()));
                    } else {
                        self.action_toast = Some(("Failed to remove from playlist".to_string(), true, std::time::Instant::now()));
                    }
                }
                widgets::TrackAction::AddToPlaylist { track, playlist_id } => {
                    let pl_name = self
                        .playlists
                        .iter()
                        .find(|p| p.id == playlist_id)
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| "playlist".to_string());
                    let _ = self.db.upsert_track(&track);
                    if self.db.add_track_to_playlist(&playlist_id, &track.id).is_ok() {
                        self.refresh_data();
                        self.sync_playlist_to_cloud(&playlist_id);
                        self.action_toast = Some((format!("Added to \"{}\"", pl_name), false, std::time::Instant::now()));
                    } else {
                        self.action_toast = Some(("Failed to add to playlist".to_string(), true, std::time::Instant::now()));
                    }
                }
            }
        }

        if let Some(artist_name) = on_open_artist {
            let clean_name = uphold_core::primary_artist_name(&artist_name).to_string();
            if !clean_name.is_empty() {
                if self.current_view != NavView::ArtistDetail {
                    self.artist_back_view = self.current_view;
                }
                self.current_view = NavView::ArtistDetail;
                self.is_fullscreen = false;
                let q_low = clean_name.to_lowercase();
                let mut local_matches: Vec<Track> = self
                    .library_tracks
                    .iter()
                    .chain(self.search_results_tracks.iter())
                    .chain(self.recently_played.iter())
                    .filter(|t| uphold_ytdlp::artist_matches(&t.artist, &clean_name))
                    .cloned()
                    .collect();
                let mut seen_ids = std::collections::HashSet::new();
                local_matches.retain(|t| seen_ids.insert(t.id.clone()));
                let img = local_matches.first().and_then(|t| t.artwork_url.clone());
                self.active_artist = Some(Artist {
                    id: format!("art-{}", q_low.replace(' ', "-")),
                    name: clean_name.clone(),
                    image_url: img,
                    bio: Some("Loading artist discography...".to_string()),
                    top_tracks: local_matches,
                    albums: Vec::new(),
                    is_followed: false,
                    monthly_listeners: None,
                });
                self.artist_loading = true;
                let tx = self.playback_tx.clone();
                let ytdlp = self.ytdlp.clone();
                let ctx_clone = ctx.clone();
                std::thread::spawn(move || {
                    let profile = ytdlp.fetch_artist_profile(&clean_name);
                    let _ = tx.send(AsyncPlaybackMsg::ArtistProfileReady(profile));
                    ctx_clone.request_repaint();
                });
            }
        }

        if let Some(alb) = on_open_album {
            if self.current_view != NavView::AlbumDetail {
                self.album_back_view = self.current_view;
            }
            self.current_view = NavView::AlbumDetail;
            self.is_fullscreen = false;
            self.covers.ensure_album_cover(ctx, &alb);
            let need_fetch = alb.tracks.is_empty();
            self.active_album = Some(alb.clone());
            if need_fetch {
                self.album_loading = true;
                let tx = self.playback_tx.clone();
                let ytdlp = self.ytdlp.clone();
                let ctx_clone = ctx.clone();
                std::thread::spawn(move || {
                    let tracks = ytdlp.fetch_album_tracks(&alb);
                    let _ = tx.send(AsyncPlaybackMsg::AlbumTracksReady(tracks));
                    ctx_clone.request_repaint();
                });
            } else {
                self.album_loading = false;
            }
        }

        if on_swap_monitor {
            if self.is_fullscreen {
                self.is_fullscreen = false;
                self.pending_re_fullscreen = true;
                self.pending_monitor_swap = 2;
            } else {
                platform::move_window_to_next_monitor();
            }
        }
        if self.pending_monitor_swap > 0 {
            self.pending_monitor_swap -= 1;
            ctx.request_repaint();
            if self.pending_monitor_swap == 0 {
                platform::move_window_to_next_monitor();
                if self.pending_re_fullscreen {
                    self.pending_re_fullscreen = false;
                    self.is_fullscreen = true;
                }
            }
        }

        if on_toggle_fs {
            self.is_fullscreen = !self.is_fullscreen;
        }
        if self.is_mini_player != self.prev_mini_player {
            self.prev_mini_player = self.is_mini_player;
            if self.is_mini_player {
                self.is_fullscreen = false;
                self.prev_fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(320.0, 460.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(360.0, 566.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
                self.mini_topmost_frames = 8;
            } else {
                self.mini_topmost_frames = 0;
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(680.0, 480.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(1240.0, 820.0)));
            }
        } else if self.is_mini_player && self.mini_topmost_frames > 0 {
            self.mini_topmost_frames -= 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            ctx.request_repaint();
        }

        if self.is_fullscreen != self.prev_fullscreen {
            self.prev_fullscreen = self.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.is_fullscreen));
        }

        if let Some(crop_rect) = self.encore_export_rect {
            if !self.encore_export_awaiting_shot {
                self.encore_export_awaiting_shot = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            } else {
                let shot_img = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => Some(std::sync::Arc::clone(image)),
                        _ => None,
                    })
                });
                if let Some(img) = shot_img {
                    let ppp = ctx.pixels_per_point();
                    let iw = img.width() as u32;
                    let ih = img.height() as u32;
                    let x0 = ((crop_rect.min.x * ppp).round().max(0.0) as u32).min(iw.saturating_sub(1));
                    let y0 = ((crop_rect.min.y * ppp).round().max(0.0) as u32).min(ih.saturating_sub(1));
                    let x1 = ((crop_rect.max.x * ppp).round().max(0.0) as u32).min(iw);
                    let y1 = ((crop_rect.max.y * ppp).round().max(0.0) as u32).min(ih);
                    let cw = x1.saturating_sub(x0);
                    let ch = y1.saturating_sub(y0);
                    if cw > 16 && ch > 16 {
                        let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
                        for py in y0..y1 {
                            let row = (py as usize) * (iw as usize);
                            for px in x0..x1 {
                                let c = img.pixels[row + px as usize];
                                rgba.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
                            }
                        }
                        if let Some(buf) = image::RgbaImage::from_raw(cw, ch, rgba) {
                            #[cfg(not(target_os = "android"))]
                            {
                                std::thread::spawn(move || {
                                    if let Some(dest) = rfd::FileDialog::new()
                                        .set_file_name("uphold-encore.png")
                                        .add_filter("PNG Image", &["png"])
                                        .save_file()
                                    {
                                        let _ = buf.save(dest);
                                    }
                                });
                            }
                            #[cfg(target_os = "android")]
                            {
                                let dest = self.config.storage.artwork_dir.join("uphold-encore.png");
                                let _ = buf.save(&dest);
                            }
                        }
                    }
                    self.encore_export_rect = None;
                    self.encore_export_awaiting_shot = false;
                }
            }
        }

        if let Some(is_next) = on_prev_next {
            if let Some(next_or_prev) = self.advance_prev_next(is_next) {
                on_play_track = Some(next_or_prev);
            }
        }

        let mut is_auto_next = false;
        if let Some(q_idx) = on_play_queue_idx {
            let mut q = self.audio.queue().to_vec();
            if q_idx < q.len() {
                let picked = q.remove(q_idx);
                self.audio.replace_queue_preserving_pool(q);
                on_play_track = Some(picked);
                is_auto_next = true;
                queue_already_set = true;
            }
        }
        if on_play_track.is_none() && on_prev_next.is_none() {
            if let Some(auto_t) = auto_next_track {
                if self.sleep_timer == SleepTimerMode::EndOfTrack {
                    self.audio.stop();
                    self.sleep_timer = SleepTimerMode::Off;
                } else {
                    on_play_track = Some(auto_t);
                    is_auto_next = true;
                }
            }
        }

        if let Some(track) = on_play_track {
            if on_prev_next.is_none() && !is_auto_next && !queue_already_set {
                if self.config.playback.clear_queue_on_new_song {
                    self.audio.clear_queue();
                } else {
                let owned_view_tracks: Option<Vec<Track>> = match self.current_view {
                    NavView::LikedSongs => Some(
                        self.library_tracks.iter().filter(|t| t.liked).cloned().collect(),
                    ),
                    NavView::LocalMusic => Some(
                        self.library_tracks.iter().filter(|t| t.is_local).cloned().collect(),
                    ),
                    _ => None,
                };
                let active_list: &[Track] = if let Some(ref owned) = owned_view_tracks {
                    owned.as_slice()
                } else {
                    match self.current_view {
                        NavView::Playlists => self
                            .playlists
                            .iter()
                            .find(|p| Some(&p.id) == self.selected_playlist_id.as_ref())
                            .map(|p| p.tracks.as_slice())
                            .filter(|t| !t.is_empty())
                            .unwrap_or(self.library_tracks.as_slice()),
                        NavView::RecentlyPlayed if !self.recently_played.is_empty() => {
                            self.recently_played.as_slice()
                        }
                        NavView::Search if !self.search_results_tracks.is_empty() => {
                            self.search_results_tracks.as_slice()
                        }
                        NavView::ArtistDetail => self
                            .active_artist
                            .as_ref()
                            .map(|a| a.top_tracks.as_slice())
                            .filter(|t| !t.is_empty())
                            .unwrap_or(self.library_tracks.as_slice()),
                        NavView::AlbumDetail => self
                            .active_album
                            .as_ref()
                            .map(|a| a.tracks.as_slice())
                            .filter(|t| !t.is_empty())
                            .unwrap_or(self.library_tracks.as_slice()),
                        _ => self.library_tracks.as_slice(),
                    }
                };
                if let Some(pos) = active_list.iter().position(|t| t.id == track.id) {
                    let mut upcoming = Vec::new();
                    upcoming.extend(active_list[pos + 1..].iter().cloned());
                    upcoming.extend(active_list[..pos].iter().cloned());
                    if self.config.playback.block_explicit_content {
                        upcoming.retain(|t| !uphold_core::content_filter::is_explicit_track(t));
                    }
                    self.audio.set_queue(upcoming);
                }
                }
            }
            self.start_or_resolve_track(ctx, track);
        }

        if matches!(
            self.audio.status().state,
            uphold_audio::PlaybackState::Playing | uphold_audio::PlaybackState::Buffering
        ) {
            let upcoming: Vec<Track> = self.audio.queue().iter().take(2).cloned().collect();
            for next_t in upcoming {
                self.covers.ensure_track_cover(ctx, &next_t);
                let already_local = next_t.local_path.as_ref().map(|p| PathBuf::from(p).exists()).unwrap_or(false);
                if !already_local
                    && (self.config.storage.keep_downloaded_cache || self.config.playback.gapless_playback)
                    && self.ytdlp.get_cached_path(&next_t.id).is_none()
                    && !self.preloading_ids.contains(&next_t.id)
                {
                    self.preloading_ids.insert(next_t.id.clone());
                    let ytdlp_bin = resolve_bin_tool(&self.config.advanced.yt_dlp_path, "yt-dlp");
                    let cache_dir = self.config.storage.cache_dir.clone();
                    let quality = self.config.playback.audio_quality;
                    let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                    let tx = self.playback_tx.clone();
                    let ctx_c = ctx.clone();
                    std::thread::spawn(move || {
                        let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                        let lossless_url = lossless_api_url.trim();
                        let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                        if service.download_and_cache_with_source(&next_t, quality, lossless_opt).is_ok() {
                            let _ = tx.send(AsyncPlaybackMsg::OfflineDownloadReady {
                                track_id: next_t.id,
                                title: next_t.title,
                                silent: true,
                            });
                            ctx_c.request_repaint();
                        }
                    });
                }
            }
        }

        if let Some(track_id) = on_toggle_like {
            let mut found_track: Option<Track> = self
                .library_tracks
                .iter()
                .chain(self.search_results_tracks.iter())
                .chain(self.recently_played.iter())
                .find(|t| t.id == track_id)
                .cloned();
            if found_track.is_none() {
                if let Some(ref art) = self.active_artist {
                    found_track = art.top_tracks.iter().find(|t| t.id == track_id).cloned();
                }
            }
            if found_track.is_none() {
                if let Some(cur) = self.audio.status().current_track {
                    if cur.id == track_id {
                        found_track = Some(cur);
                    }
                }
            }
            if let Some(mut tr) = found_track {
                let new_liked = !tr.liked;
                tr.liked = new_liked;
                let _ = self.db.upsert_track(&tr);
                let _ = self.db.set_track_liked(&track_id, new_liked);
                for t in &mut self.library_tracks {
                    if t.id == track_id {
                        t.liked = new_liked;
                    }
                }
                for t in &mut self.search_results_tracks {
                    if t.id == track_id {
                        t.liked = new_liked;
                    }
                }
                for t in &mut self.recently_played {
                    if t.id == track_id {
                        t.liked = new_liked;
                    }
                }
                for pl in &mut self.playlists {
                    for t in &mut pl.tracks {
                        if t.id == track_id {
                            t.liked = new_liked;
                        }
                    }
                }
                if let Some(ref mut art) = self.active_artist {
                    for t in &mut art.top_tracks {
                        if t.id == track_id {
                            t.liked = new_liked;
                        }
                    }
                    for alb in &mut art.albums {
                        for t in &mut alb.tracks {
                            if t.id == track_id {
                                t.liked = new_liked;
                            }
                        }
                    }
                }
                if let Some(ref mut alb) = self.active_album {
                    for t in &mut alb.tracks {
                        if t.id == track_id {
                            t.liked = new_liked;
                        }
                    }
                }
                self.audio.set_current_track_liked(&track_id, new_liked);
                if let Some(sess) = self.firebase_session.clone() {
                    let t_clone = tr.clone();
                    let sync_stats = self.config.general.collect_listening_stats
                        && self.config.general.sync_listening_stats;
                    std::thread::spawn(move || {
                        let _ = firebase::sync_song_with_stats(&sess, &t_clone, sync_stats);
                    });
                }
                self.refresh_data();
                self.action_toast = Some((
                    if new_liked {
                        "Added to Liked Songs".to_string()
                    } else {
                        "Removed from Liked Songs".to_string()
                    },
                    false,
                    std::time::Instant::now(),
                ));
            }
        }

        if on_create_playlist {
            self.show_create_playlist_modal = true;
            ctx.data_mut(|d| {
                d.remove::<String>(egui::Id::new("cpm_name"));
                d.remove::<usize>(egui::Id::new("cpm_mode"));
                d.remove::<std::collections::HashSet<String>>(egui::Id::new("cpm_selected"));
                d.remove::<String>(egui::Id::new("cpm_url"));
                d.remove::<Option<String>>(egui::Id::new("cpm_status"));
                d.remove::<Option<uphold_transfer::TransferSession>>(egui::Id::new("cpm_session"));
            });
        }

        if on_select_folder {
            if let Some(dir) = pick_music_folder(&self.config.storage.music_dir) {
                self.config.storage.music_dir = dir;
                let _ = self.config.save(&self.config_path);
                on_rescan_local = true;
            }
        }

        if on_rescan_local {
            let mut dirs_to_scan = vec![self.config.storage.music_dir.clone()];
            if cfg!(target_os = "android") {
                for extra in ["/storage/emulated/0/Music", "/storage/emulated/0/Download"] {
                    let ep = PathBuf::from(extra);
                    if !dirs_to_scan.iter().any(|d| d == &ep) {
                        dirs_to_scan.push(ep);
                    }
                }
            }
            let tx = self.playback_tx.clone();
            let ctx_c = ctx.clone();
            std::thread::spawn(move || {
                let mut found = Vec::new();
                let mut seen_ids = std::collections::HashSet::new();
                for dir in dirs_to_scan {
                    if dir.exists() {
                        if let Ok(local_files) = MetadataScanner::scan_directory(&dir) {
                            for tr in local_files {
                                if seen_ids.insert(tr.id.clone()) {
                                    found.push(tr);
                                }
                            }
                        }
                    }
                }
                let _ = tx.send(AsyncPlaybackMsg::LocalScanReady(found));
                ctx_c.request_repaint();
            });
        }

        if let Some((pl_title, pl_artwork_url, confirmed_tracks)) = on_commit_transfer {
            if let Ok(mut pl) = self.db.create_playlist(&pl_title, None) {
                if let Some(ref art_url) = pl_artwork_url {
                    let _ = self.db.update_playlist_artwork(&pl.id, art_url);
                    pl.artwork_url = Some(art_url.clone());
                    self.covers.ensure_playlist_cover(ctx, &pl);
                }
                for t in &confirmed_tracks {
                    let _ = self.db.upsert_track(t);
                    let _ = self.db.add_track_to_playlist(&pl.id, &t.id);
                }
                self.selected_playlist_id = Some(pl.id.clone());
                if let Some(sess) = self.firebase_session.clone() {
                    let pl_clone = pl.clone();
                    let tracks_clone = confirmed_tracks;
                    std::thread::spawn(move || {
                        let _ = firebase::sync_playlist(&sess, &pl_clone, &tracks_clone);
                    });
                }
            }
            self.transfer_session = None;
            self.current_view = NavView::Playlists;
            self.refresh_data();
        }

        if on_save_config || on_finish_setup {
            if on_finish_setup {
                self.show_setup_guide = false;
            }
            self.config.general.settings_updated_at = chrono::Utc::now().to_rfc3339();
            self.apply_config_to_engine();
            if (self.audio.speed() - self.config.playback.default_speed).abs() > 0.005 {
                self.audio.set_speed(self.config.playback.default_speed);
            }
            let _ = self.config.save(&self.config_path);
            let cur_policy = (
                self.config.storage.keep_downloaded_cache,
                self.config.storage.max_cache_gb,
            );
            if cur_policy != self.last_cache_policy {
                self.last_cache_policy = cur_policy;
                let cdir = self.config.storage.cache_dir.clone();
                let adir = self.config.storage.artwork_dir.clone();
                let tx_s = self.playback_tx.clone();
                let ctx_s = ctx.clone();
                let pinned = self.audio.status().current_track.map(|t| t.id);
                std::thread::spawn(move || {
                    enforce_audio_cache_policy(&cdir, cur_policy.0, cur_policy.1, pinned.as_deref());
                    let a = dir_size_bytes(&cdir);
                    let b = dir_size_bytes(&adir);
                    let ids = scan_cached_track_ids(&cdir);
                    let _ = tx_s.send(AsyncPlaybackMsg::CacheStatsReady(a, b, ids));
                    ctx_s.request_repaint();
                });
            }
            self.sync_settings_to_cloud();
        }

        let st = self.audio.status();
        let cur = st.current_track.as_ref();
        let plat_title = cur.map(|t| uphold_core::content_filter::maybe_censor(&t.title));
        let plat_artist = cur.map(|t| uphold_core::content_filter::maybe_censor(&t.artist));
        let plat_album = cur
            .and_then(|t| t.album.as_deref())
            .map(uphold_core::content_filter::maybe_censor);
        let rpc_cov = cur.and_then(|t| self.covers.resolved_url_for_track(t));
        let smtc_cov = cur
            .and_then(|t| self.covers.windows_cover_for_track(t))
            .or_else(|| rpc_cov.clone());
        self.platform.sync_playback(
            plat_title.as_deref(),
            plat_artist.as_deref(),
            plat_album.as_deref(),
            smtc_cov.as_deref(),
            rpc_cov.as_deref(),
            st.position_sec,
            st.duration_sec,
            st.state == uphold_audio::PlaybackState::Playing,
            st.state == uphold_audio::PlaybackState::Paused,
            self.config.general.discord_rpc_enabled,
        );
        self.render_dynamic_island(ctx);
        self.persist_volume_if_dirty();

        let now = std::time::Instant::now();
        if let Some(prev) = self.last_frame_instant {
            let dt = now.duration_since(prev).as_secs_f32();
            if dt > 0.0005 && dt < 0.5 {
                let ms = dt * 1000.0;
                self.ms_ema = self.ms_ema * 0.88 + ms * 0.12;
                self.fps_ema = if self.ms_ema > 0.05 { 1000.0 / self.ms_ema } else { 0.0 };
            }
        }
        self.last_frame_instant = Some(now);

        if self.config.advanced.show_fps_overlay {
            let hud_p = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::new("uphold_fps_hud"),
            ));
            let sr = ctx.screen_rect();
            let top_off = if cfg!(target_os = "android") { 46.0 } else { 10.0 };
            let right_off = if self.is_fullscreen && !cfg!(target_os = "android") { 270.0 } else { 134.0 };
            let txt = format!("{:.0} FPS · {:.1} ms", self.fps_ema, self.ms_ema);
            let perf_col = if self.fps_ema >= 45.0 {
                egui::Color32::from_rgb(52, 211, 153)
            } else if self.fps_ema >= 24.0 {
                egui::Color32::from_rgb(251, 191, 36)
            } else {
                egui::Color32::from_rgb(248, 113, 113)
            };
            let pill = egui::Rect::from_min_size(
                egui::pos2(sr.max.x - right_off, sr.min.y + top_off),
                egui::vec2(132.0, 24.0),
            );
            hud_p.rect_filled(pill, 12.0, egui::Color32::from_rgba_unmultiplied(10, 12, 18, 196));
            hud_p.circle_filled(egui::pos2(pill.min.x + 11.0, pill.center().y), 3.5, perf_col);
            hud_p.text(
                egui::pos2(pill.center().x + 5.0, pill.center().y),
                egui::Align2::CENTER_CENTER,
                txt,
                egui::FontId::new(11.0, egui::FontFamily::Monospace),
                perf_col,
            );
        }

        let effective_cap_fps: Option<u32> = if self.config.appearance.eco_mode {
            Some(20)
        } else if self.is_mini_player && !self.mini_actively_interacting {
            if is_active_playback { Some(24) } else { Some(4) }
        } else if !window_focused && self.pending_monitor_swap == 0 {
            if is_active_playback { Some(12) } else { Some(4) }
        } else if self.passive_throttle && is_active_playback {
            let base = if self.config.appearance.target_fps == 0 { 30 } else { self.config.appearance.target_fps.clamp(15, 30) };
            Some(base)
        } else if self.config.appearance.target_fps > 0 {
            Some(self.config.appearance.target_fps.clamp(15, 240))
        } else {
            None
        };
        if let Some(cap) = effective_cap_fps {
            let target_dur = std::time::Duration::from_micros((1_000_000u64 / cap as u64).max(1000));
            let elapsed = self.last_frame_at.elapsed();
            if elapsed < target_dur {
                let rem = (target_dur - elapsed).min(std::time::Duration::from_millis(45));
                if rem >= std::time::Duration::from_micros(500) {
                    std::thread::sleep(rem);
                }
            }
        }
        self.last_frame_at = std::time::Instant::now();
    }
}

impl UpholdApp {
    fn persist_volume_if_dirty(&mut self) {
        let vol = self.audio.status().volume.clamp(0.0, 1.0);
        if (vol - self.config.playback.default_volume).abs() > 0.005 {
            self.config.playback.default_volume = vol;
            self.volume_save_dirty_since = Some(std::time::Instant::now());
        }
        if let Some(t) = self.volume_save_dirty_since {
            if t.elapsed() >= std::time::Duration::from_millis(350) {
                self.volume_save_dirty_since = None;
                let _ = self.config.save(&self.config_path);
            }
        }
    }

    fn flush_volume_save_now(&mut self) {
        let vol = self.audio.status().volume.clamp(0.0, 1.0);
        if (vol - self.config.playback.default_volume).abs() > 0.005 || self.volume_save_dirty_since.is_some() {
            self.config.playback.default_volume = vol;
            self.volume_save_dirty_since = None;
            let _ = self.config.save(&self.config_path);
        }
    }

    #[cfg(target_os = "android")]
    fn render_dynamic_island(&mut self, _ctx: &egui::Context) {}

    #[cfg(not(target_os = "android"))]
    fn render_dynamic_island(&mut self, ctx: &egui::Context) {
        use components::dynamic_island::{
            island_dims_for_phase, render_island_ui, DynamicIslandAction, IslandPhase,
            ISLAND_TOP_MARGIN, ISLAND_WINDOW_TITLE,
        };

        let island_id = egui::ViewportId::from_hash_of("uphold_dynamic_island");
        let should_show = self.config.general.dynamic_island_enabled && !self.is_fullscreen;
        if !should_show {
            let mut sh = self.dynamic_island.lock();
            if sh.state.was_open {
                ctx.send_viewport_cmd_to(island_id, egui::ViewportCommand::Close);
                sh.state.was_open = false;
                sh.state.phase = IslandPhase::Minimal;
                sh.state.last_win_size = (0, 0);
                sh.state.last_win_pos = (0, 0);
                sh.state.last_rgn_key = (0, 0, 0);
                sh.pending_action = DynamicIslandAction::None;
            }
            return;
        }

        let status = self.audio.status();
        let is_playing = status.state == uphold_audio::PlaybackState::Playing;
        let now = ctx.input(|i| i.time);

        if let Some(ref cur) = status.current_track {
            self.covers.ensure_track_cover(ctx, cur);
        }

        let cur_track_id = status.current_track.as_ref().map(|t| t.id.clone());
        let cover = status
            .current_track
            .as_ref()
            .and_then(|t| self.covers.get_for_track(t))
            .cloned();
        let art_palette = status
            .current_track
            .as_ref()
            .map(|tr| self.covers.palette_for_track(tr));
        let cur_liked = status
            .current_track
            .as_ref()
            .map(|cur| self.liked_track_ids.contains(&cur.id) || cur.liked)
            .unwrap_or(false);
        let is_repeat = self.audio.is_repeat();
        let is_shuffle = self.audio.is_shuffle();
        let palette = ThemePalette::from_config(&self.config.appearance);
        let _was_minimized = ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("uphold_was_minimized"))).unwrap_or(false);
        let simple_mode = self.config.appearance.simple_mode;
        widgets::set_wavy_progress_enabled(self.config.appearance.wavy_progress_bar);
        widgets::preload_all_fonts_async(ctx, self.config.appearance.theme == theme::ThemeMode::Pixel);
        let ppp = ctx.pixels_per_point().max(0.5);

        let (action, init_w, init_h, init_x) = {
            let mut sh = self.dynamic_island.lock();
            if !sh.state.was_open {
                sh.state.was_open = true;
                sh.state.topmost_frames = 14;
            }
            let track_changed = cur_track_id.is_some() && cur_track_id != sh.state.last_track_id;
            let started_playing = is_playing && !sh.state.was_playing && cur_track_id.is_some();
            sh.state.last_track_id = cur_track_id.clone();
            sh.state.was_playing = is_playing;

            if cur_track_id != sh.state.last_lyric_track_id {
                sh.state.last_lyric_track_id = cur_track_id;
                sh.state.lyric_scroll_y = 0.0;
                sh.state.accent_bar_h = 0.0;
            }
            if track_changed || started_playing {
                sh.state.peek_until = now + 4.2;
                if sh.state.phase == IslandPhase::Minimal {
                    sh.state.phase = IslandPhase::Peek;
                }
            }
            if sh.state.cached_monitor_w_px <= 100.0 || (now - sh.state.cached_monitor_w_at) > 0.5 {
                let (ml, mt, mw) = platform::current_window_monitor_rect_px();
                sh.state.cached_monitor_left_px = ml;
                sh.state.cached_monitor_top_px = mt;
                sh.state.cached_monitor_w_px = mw;
                sh.state.cached_monitor_w_at = now;
            }
            let (monitor_left, monitor_top, monitor_w) = if sh.state.cached_monitor_w_px > 100.0 {
                (
                    sh.state.cached_monitor_left_px / ppp,
                    sh.state.cached_monitor_top_px / ppp,
                    sh.state.cached_monitor_w_px / ppp,
                )
            } else {
                (
                    0.0,
                    0.0,
                    ctx.input(|i| i.viewport().monitor_size.map(|s| s.x)).unwrap_or(1920.0),
                )
            };
            sh.monitor_left = monitor_left;
            sh.monitor_top = monitor_top;
            sh.monitor_w = monitor_w;
            sh.status = Some(status.clone());
            sh.cover = cover;
            sh.art_palette = art_palette;
            if track_changed || sh.lyrics.lines.len() != self.lyrics.lines.len() {
                sh.lyrics = self.lyrics.clone();
            }
            sh.lyric_offset = self.lyric_offset_sec;
            sh.palette = Some(palette.clone());
            sh.cur_liked = cur_liked;
            sh.is_repeat = is_repeat;
            sh.is_shuffle = is_shuffle;
            sh.simple_mode = simple_mode;
            sh.hidden_to_tray = self.hidden_to_tray;

            let (w, h, _) = island_dims_for_phase(match sh.state.phase {
                IslandPhase::Minimal => 0.0,
                IslandPhase::Peek => 1.0,
                IslandPhase::Expanded => 2.0,
            });
            let x = (monitor_left + (monitor_w - w) * 0.5).round();
            let y = (monitor_top + ISLAND_TOP_MARGIN).round();
            let act = std::mem::replace(&mut sh.pending_action, DynamicIslandAction::None);
            (act, w, h, (x, y))
        };

        let builder = egui::ViewportBuilder::default()
            .with_title(ISLAND_WINDOW_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_position(egui::pos2(init_x.0, init_x.1))
            .with_inner_size(egui::vec2(init_w, init_h));

        let shared_arc = std::sync::Arc::clone(&self.dynamic_island);
        let main_ctx = ctx.clone();
        let island_fps_val = self.config.appearance.island_fps.clamp(5, 120);

        ctx.show_viewport_deferred(island_id, builder, move |ictx, _class| {
            let mut sh = shared_arc.lock();
            let Some(st_snapshot) = sh.status.clone() else {
                return;
            };
            let Some(pal_snapshot) = sh.palette.clone() else {
                return;
            };
            let now_i = ictx.input(|i| i.time);
            let is_playing_i = st_snapshot.state == uphold_audio::PlaybackState::Playing;
            let effective_phase = if sh.state.pinned_expanded {
                IslandPhase::Expanded
            } else if sh.state.phase == IslandPhase::Expanded {
                IslandPhase::Expanded
            } else if sh.state.phase == IslandPhase::Peek || now_i < sh.state.peek_until {
                IslandPhase::Peek
            } else {
                IslandPhase::Minimal
            };

            let target_phase_f = match effective_phase {
                IslandPhase::Minimal => 0.0_f32,
                IslandPhase::Peek => 1.0_f32,
                IslandPhase::Expanded => 2.0_f32,
            };

            let phase_f = ictx.animate_value_with_time(
                egui::Id::new("uphold_island_phase_f"),
                target_phase_f,
                0.16,
            );
            let (cur_w, cur_h, cur_r) = island_dims_for_phase(phase_f);
            let ppp_i = ictx.pixels_per_point().max(0.5);
            let pos_x = (sh.monitor_left + (sh.monitor_w - cur_w) * 0.5).round();
            let pos_y = (sh.monitor_top + ISLAND_TOP_MARGIN).round();
            let radius_px = (cur_r * ppp_i).round() as i32;
            let phys_cur_w = (cur_w * ppp_i).round() as i32;
            let phys_cur_h = (cur_h * ppp_i).round() as i32;

            let win_size = (cur_w as i32, cur_h as i32);
            let win_pos = (pos_x as i32, pos_y as i32);
            let rgn_key = (phys_cur_w, phys_cur_h, radius_px);
            if sh.state.last_win_size != win_size {
                sh.state.last_win_size = win_size;
                ictx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(cur_w, cur_h)));
            }
            if sh.state.last_win_pos != win_pos {
                sh.state.last_win_pos = win_pos;
                ictx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(pos_x, pos_y)));
            }
            if sh.state.topmost_frames > 0 || sh.state.last_rgn_key != rgn_key {
                if sh.state.topmost_frames > 0 {
                    sh.state.topmost_frames -= 1;
                    ictx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
                }
                sh.state.last_rgn_key = rgn_key;
                platform::configure_island_window(ISLAND_WINDOW_TITLE, phys_cur_w, phys_cur_h, radius_px);
                sh.state.last_topmost_pulse = now_i;
            } else if now_i - sh.state.last_topmost_pulse >= 4.0 {
                sh.state.last_topmost_pulse = now_i;
                platform::keep_island_topmost(ISLAND_WINDOW_TITLE);
            }

            let outline_logo = sh.state.ensure_outline_logo(ictx).cloned();
            let cover_ref = sh.cover.clone();
            let art_palette = sh.art_palette;
            let simple_mode_i = sh.simple_mode;
            let cur_liked_i = sh.cur_liked;
            let is_repeat_i = sh.is_repeat;
            let is_shuffle_i = sh.is_shuffle;
            let pinned_big = sh.state.pinned_expanded;
            let lyric_offset = sh.lyric_offset;
            let lyrics_snap = sh.lyrics.clone();

            let mut act_out = DynamicIslandAction::None;
            let mut hov_out = false;
            let frame = egui::Frame::none().fill(egui::Color32::TRANSPARENT);
            let ist = &mut sh.state;
            egui::CentralPanel::default().frame(frame).show(ictx, |ui| {
                let (act, hov) = render_island_ui(
                    ui,
                    &st_snapshot,
                    cover_ref.as_ref(),
                    outline_logo.as_ref(),
                    art_palette,
                    simple_mode_i,
                    &mut ist.grad_rgb,
                    &mut ist.grad_inited,
                    &lyrics_snap,
                    lyric_offset,
                    &mut ist.lyric_scroll_y,
                    &mut ist.accent_bar_y,
                    &mut ist.accent_bar_h,
                    &mut ist.eq_levels,
                    cur_liked_i,
                    is_repeat_i,
                    is_shuffle_i,
                    pinned_big,
                    &pal_snapshot,
                    phase_f,
                );
                act_out = act;
                hov_out = hov;
            });

            if hov_out {
                sh.state.last_hover_time = now_i;
                if sh.state.phase == IslandPhase::Minimal {
                    sh.state.phase = IslandPhase::Peek;
                }
            } else if !sh.state.pinned_expanded
                && sh.state.phase != IslandPhase::Minimal
                && now_i >= sh.state.peek_until
            {
                let grace = if sh.state.phase == IslandPhase::Expanded { 0.38 } else { 0.24 };
                if (now_i - sh.state.last_hover_time) > grace {
                    sh.state.phase = IslandPhase::Minimal;
                }
            }

            if act_out != DynamicIslandAction::None {
                if act_out == DynamicIslandAction::ExpandFull {
                    sh.state.phase = IslandPhase::Expanded;
                    sh.state.last_hover_time = now_i;
                } else {
                    sh.pending_action = act_out;
                    main_ctx.request_repaint();
                }
            }

            let island_dur = std::time::Duration::from_micros(
                (1_000_000u64 / island_fps_val as u64).max(4000),
            );
            if (phase_f - target_phase_f).abs() > 0.01
                || hov_out
                || effective_phase == IslandPhase::Expanded
                || now_i < sh.state.peek_until
            {
                ictx.request_repaint_after(island_dur);
            } else if is_playing_i {
                let min_idle = std::time::Duration::from_millis(if simple_mode_i { 250 } else { 180 });
                ictx.request_repaint_after(island_dur.max(min_idle));
            } else if sh.hidden_to_tray {
                ictx.request_repaint_after(island_dur.max(std::time::Duration::from_millis(500)));
            } else {
                ictx.request_repaint_after(island_dur.max(std::time::Duration::from_millis(400)));
            }
        });

        match action {
            DynamicIslandAction::None | DynamicIslandAction::ExpandFull => {}
            DynamicIslandAction::TogglePlay => {
                if status.current_track.is_some() {
                    self.audio.toggle_play();
                } else {
                    self.hidden_to_tray = false;
                    self.bg_hidden_flag.store(false, std::sync::atomic::Ordering::Relaxed);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    platform::restore_and_focus_window();
                }
            }
            DynamicIslandAction::Prev => {
                if let Some(prev) = self.advance_prev_next(false) {
                    self.start_or_resolve_track(ctx, prev);
                }
            }
            DynamicIslandAction::Next => {
                if let Some(next) = self.advance_prev_next(true) {
                    self.start_or_resolve_track(ctx, next);
                }
            }
            DynamicIslandAction::Seek(sec) => {
                self.audio.seek(sec);
            }
            DynamicIslandAction::SetVolume(v) => {
                self.audio.set_volume(v);
                self.config.playback.default_volume = v;
                self.volume_save_dirty_since = Some(std::time::Instant::now());
            }
            DynamicIslandAction::ToggleMute => {
                self.audio.toggle_mute();
            }
            DynamicIslandAction::ToggleRepeat => {
                self.audio.toggle_repeat();
            }
            DynamicIslandAction::ToggleShuffle => {
                self.audio.toggle_shuffle();
            }
            DynamicIslandAction::ToggleLike => {
                if let Some(mut cur) = status.current_track.clone() {
                    let new_liked = !cur_liked;
                    cur.liked = new_liked;
                    let tid = cur.id.clone();
                    let _ = self.db.upsert_track(&cur);
                    let _ = self.db.set_track_liked(&tid, new_liked);
                    if new_liked {
                        self.liked_track_ids.insert(tid.clone());
                    } else {
                        self.liked_track_ids.remove(&tid);
                    }
                    self.cached_liked_count = self.liked_track_ids.len();
                    for t in &mut self.library_tracks {
                        if t.id == tid {
                            t.liked = new_liked;
                        }
                    }
                    for t in &mut self.recently_played {
                        if t.id == tid {
                            t.liked = new_liked;
                        }
                    }
                    if let Some(sess) = self.firebase_session.clone() {
                        let c_track = cur.clone();
                        std::thread::spawn(move || {
                            let _ = firebase::sync_song(&sess, &c_track);
                        });
                    }
                }
            }
            DynamicIslandAction::TogglePinBig => {
                let mut sh = self.dynamic_island.lock();
                sh.state.pinned_expanded = !sh.state.pinned_expanded;
                if sh.state.pinned_expanded {
                    sh.state.phase = IslandPhase::Expanded;
                }
                ctx.request_repaint();
            }
            DynamicIslandAction::OpenMainWindow => {
                self.hidden_to_tray = false;
                self.bg_hidden_flag.store(false, std::sync::atomic::Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                platform::restore_and_focus_window();
            }
            DynamicIslandAction::CloseIsland => {
                self.config.general.dynamic_island_enabled = false;
                let _ = self.config.save(&self.config_path);
                ctx.send_viewport_cmd_to(island_id, egui::ViewportCommand::Close);
                let mut sh = self.dynamic_island.lock();
                sh.state.was_open = false;
                sh.state.phase = IslandPhase::Minimal;
                sh.state.pinned_expanded = false;
            }
        }
    }
}

fn render_mini_player_view(
    ui: &mut egui::Ui,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    palette: &ThemePalette,
    covers: &CoverManager,
    is_mini_player: &mut bool,
    is_fullscreen: &mut bool,
    on_toggle_like: &mut Option<String>,
    on_prev_next: &mut Option<bool>,
    on_swap_monitor: &mut bool,
) {
    let status = audio.status();
    let current_pos = status.position_sec;
    let is_playing = status.state == uphold_audio::PlaybackState::Playing;
    let track_opt = status.current_track.as_ref();
    let tint = track_opt.map(|t| covers.color_for_track(t)).unwrap_or(palette.accent);
    let cover_pal = track_opt
        .map(|t| covers.palette_for_track(t))
        .unwrap_or([palette.accent; 4]);

    let screen_rect = ui.max_rect();
    let painter = ui.painter().clone();
    let time = ui.input(|i| i.time);
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05) as f64;
    let phase_id = egui::Id::new("uphold_mini_orb_phase");
    let mut t: f64 = ui.ctx().data_mut(|d| d.get_temp(phase_id).unwrap_or(0.0));
    if is_playing {
        t += dt * 1.45;
        ui.ctx().data_mut(|d| d.insert_temp(phase_id, t));
    }

    let base_bg = widgets::mix(cover_pal[0], palette.bg_base, 0.72);
    let mini_r = if cfg!(target_os = "macos") { 18.0 } else { 0.0 };
    let card_painter = painter.with_clip_rect(screen_rect);
    card_painter.rect_filled(screen_rect, mini_r, base_bg);

    let orb_scale = screen_rect.width().max(screen_rect.height()) * 0.65;
    let orb_specs = [
        (0.24 + 0.25 * (t * 0.92).sin(), 0.28 + 0.24 * (t * 0.74).cos(), orb_scale, widgets::mix(cover_pal[0], palette.bg_base, 0.35), 70u8),
        (0.76 + 0.24 * (t * 0.68 + 1.3).cos(), 0.26 + 0.24 * (t * 0.88 + 0.7).sin(), orb_scale * 0.95, widgets::mix(cover_pal[1], palette.bg_base, 0.35), 66u8),
        (0.30 + 0.26 * (t * 0.79 + 2.5).cos(), 0.74 + 0.22 * (t * 0.63 + 1.8).sin(), orb_scale, widgets::mix(cover_pal[2], palette.bg_base, 0.35), 66u8),
        (0.74 + 0.24 * (t * 0.84 + 4.0).sin(), 0.72 + 0.24 * (t * 0.96 + 3.1).cos(), orb_scale * 0.95, widgets::mix(cover_pal[3], palette.bg_base, 0.35), 62u8),
    ];
    for (fx, fy, rad, col, alpha) in orb_specs {
        let c = egui::pos2(
            screen_rect.min.x + screen_rect.width() * fx as f32,
            screen_rect.min.y + screen_rect.height() * fy as f32,
        );
        widgets::radial_glow(&card_painter, c, rad, widgets::with_alpha(col, alpha));
    }

    card_painter.rect_filled(screen_rect, mini_r, Color32::from_black_alpha(if palette.is_liquid { 62 } else { 92 }));
    if palette.is_liquid {
        card_painter.rect_stroke(
            screen_rect.shrink(0.5),
            mini_r,
            egui::Stroke::new(1.0_f32, Color32::from_white_alpha(28)),
        );
    }
    let is_light_bg = false;
    let fg_primary = if is_light_bg { Color32::from_rgb(16, 18, 24) } else { Color32::WHITE };
    let fg_secondary = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 190) } else { Color32::from_white_alpha(190) };
    let fg_dim = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 130) } else { Color32::from_white_alpha(135) };
    let track_rail = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 48) } else { Color32::from_white_alpha(48) };
    let play_icon_col = if is_light_bg { Color32::WHITE } else { Color32::from_rgb(14, 15, 20) };

    let has_lyrics = !lyrics.lines.is_empty();

    let drag_hdr = egui::Rect::from_min_max(
        screen_rect.min,
        egui::pos2((screen_rect.max.x - 104.0).max(screen_rect.min.x + 80.0), screen_rect.min.y + 42.0),
    );
    let drag_resp = ui.interact(drag_hdr, ui.id().with("mini_drag_hdr"), egui::Sense::click_and_drag());
    if drag_resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    ui.vertical_centered(|ui| {
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if let Some(logo) = covers.get_logo() {
                ui.add(egui::Image::new((logo.id(), Vec2::new(18.0, 18.0))).tint(fg_primary));
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new("UPHOLD").size(11.5).strong().color(fg_primary));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(14.0);
                let (close_r, close_resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::click());
                if close_resp.hovered() {
                    ui.painter().circle_filled(close_r.center(), 13.0, Color32::from_white_alpha(24));
                }
                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(close_r.center(), Vec2::new(11.0, 11.0)), widgets::Icon::Close, fg_secondary);
                if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *is_mini_player = false;
                }

                ui.add_space(4.0);
                let (fs_r, fs_resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::click());
                if fs_resp.hovered() {
                    ui.painter().circle_filled(fs_r.center(), 13.0, Color32::from_white_alpha(24));
                }
                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(fs_r.center(), Vec2::new(11.0, 11.0)), widgets::Icon::Fullscreen, fg_secondary);
                if fs_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *is_mini_player = false;
                    *is_fullscreen = true;
                }

                if platform::monitor_count() > 1 {
                    ui.add_space(4.0);
                    let (mon_r, mon_resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::click());
                    if mon_resp.hovered() {
                        ui.painter().circle_filled(mon_r.center(), 13.0, Color32::from_white_alpha(24));
                    }
                    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(mon_r.center(), Vec2::new(12.0, 12.0)), widgets::Icon::Monitor, fg_secondary);
                    if mon_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Move to next monitor (Ctrl+M)").clicked() {
                        *on_swap_monitor = true;
                    }
                }
            });
        });

        ui.add_space(if has_lyrics { 6.0 } else { 14.0 });

        let cover_size = if has_lyrics { 108.0_f32 } else { 184.0_f32 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(cover_size, cover_size), egui::Sense::hover());
        for (exp, alpha) in [(10.0_f32, 14u8), (5.0, 22)] {
            ui.painter().rect_filled(rect.expand(exp), 14.0 + exp * 0.5, Color32::from_black_alpha(alpha));
        }
        let cover_tex = track_opt.and_then(|t| covers.get_for_track(t));
        let eq_tint = track_opt.map(|t| covers.color_for_track(t)).unwrap_or(palette.accent);
        widgets::cover_equalizer_halo(
            ui.painter(),
            rect,
            14.0,
            eq_tint,
            &status.spectrum_bands,
            is_playing,
            time,
        );
        widgets::artwork(ui, rect, cover_tex, 14.0, palette.bg_card);

        ui.add_space(10.0);

        if let Some(track) = track_opt {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.vertical(|ui| {
                    ui.set_max_width(250.0);
                    ui.label(egui::RichText::new(&track.title).family(widgets::bold()).size(14.5).color(fg_primary));
                    ui.label(egui::RichText::new(&track.artist).size(12.0).color(fg_secondary));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(22.0);
                    let (heart_r, heart_resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), egui::Sense::click());
                    let h_icon = if track.liked { widgets::Icon::HeartFilled } else { widgets::Icon::Heart };
                    let h_col = if track.liked { tint } else { fg_dim };
                    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(heart_r.center(), Vec2::new(15.0, 15.0)), h_icon, h_col);
                    if heart_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *on_toggle_like = Some(track.id.clone());
                    }
                });
            });
        } else {
            ui.label(egui::RichText::new("Nothing Playing").family(widgets::bold()).size(14.5).color(fg_primary));
            ui.label(egui::RichText::new("Select a track to listen").size(12.0).color(fg_secondary));
        }

        if has_lyrics {
            ui.add_space(4.0);
            let lyrics_h = (screen_rect.height() - 388.0).clamp(96.0, 160.0);
            let (lyr_rect, _) = ui.allocate_exact_size(Vec2::new(screen_rect.width() - 32.0, lyrics_h), egui::Sense::hover());

            let mut active_idx = 0;
            for (idx, line) in lyrics.lines.iter().enumerate() {
                if current_pos >= line.time_sec {
                    active_idx = idx;
                } else {
                    break;
                }
            }

            let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
            let spring_id = ui.id().with("mini_smooth_lyric_idx");
            let target_idx = active_idx as f32;
            let prev_smooth = ui.ctx().data_mut(|d| d.get_temp::<f32>(spring_id).unwrap_or(target_idx));
            let diff = target_idx - prev_smooth;
            let smooth_idx = if diff.abs() > 8.0 {
                prev_smooth + diff * (1.0 - (-18.0 * dt).exp())
            } else {
                prev_smooth + diff * (1.0 - (-9.5 * dt).exp())
            };
            ui.ctx().data_mut(|d| d.insert_temp(spring_id, smooth_idx));

            let last_idx = lyrics.lines.len().saturating_sub(1);
            let center_i = (smooth_idx.round() as usize).min(last_idx);
            let win_start = center_i.saturating_sub(2);
            let win_end = (center_i + 3).min(last_idx);
            let sp = ui.painter().with_clip_rect(lyr_rect);
            let wrap_w = (lyr_rect.width() - 12.0).max(160.0);

            let mut heights = Vec::with_capacity(win_end.saturating_sub(win_start) + 1);
            for idx in win_start..=win_end {
                let trimmed = lyrics.lines[idx].text.trim();
                let h = if trimmed.is_empty() {
                    18.0
                } else {
                    let max_sz = 15.2;
                    let wrapped = views::fullscreen::wrap_lyric_for_max_size(&sp, trimmed, max_sz, widgets::bold(), wrap_w);
                    sp.layout(wrapped, egui::FontId::new(max_sz, widgets::bold()), fg_primary, f32::INFINITY).size().y
                };
                heights.push(h);
            }

            let gap = 10.0_f32;
            let mut y_offsets = vec![0.0_f32; heights.len()];
            for i in 1..heights.len() {
                y_offsets[i] = y_offsets[i - 1] + heights[i - 1] + gap;
            }
            let rel_smooth = (smooth_idx - win_start as f32).clamp(0.0, (heights.len().saturating_sub(1)) as f32);
            let lo = (rel_smooth.floor() as usize).min(y_offsets.len().saturating_sub(1));
            let hi = (lo + 1).min(y_offsets.len().saturating_sub(1));
            let frac = rel_smooth - lo as f32;
            let smooth_anchor_offset = y_offsets[lo] + (y_offsets[hi] - y_offsets[lo]) * frac;
            let anchor_y = lyr_rect.min.y + lyr_rect.height() * 0.36;

            for (local_i, idx) in (win_start..=win_end).enumerate() {
                let dist = (idx as f32 - smooth_idx).abs();
                let visibility = if dist <= 0.12 {
                    1.0
                } else if dist <= 1.15 {
                    let t = ((dist - 0.12) / 1.03).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    1.0 - s * 0.62
                } else if dist <= 2.15 {
                    let t = ((dist - 1.15) / 1.0).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    0.38 * (1.0 - s)
                } else {
                    0.0
                };
                if visibility <= 0.01 {
                    continue;
                }

                let line = &lyrics.lines[idx];
                let trimmed = line.text.trim();
                let y = anchor_y + (y_offsets[local_i] - smooth_anchor_offset);
                let line_h = heights[local_i];
                if y + line_h < lyr_rect.min.y - 8.0 || y > lyr_rect.max.y + 8.0 {
                    continue;
                }
                let raw = (1.0 - dist.min(1.0)).clamp(0.0, 1.0);
                let focus = raw * raw * (3.0 - 2.0 * raw);
                let font_size = if trimmed.is_empty() {
                    13.0
                } else {
                    views::fullscreen::no_rewrap_lyric_size(&sp, trimmed, 13.0, 2.2, focus, wrap_w)
                };
                let family = if focus > 0.48 { widgets::bold() } else { widgets::semibold() };
                let alpha = (visibility * 255.0).clamp(0.0, 255.0) as u8;
                let col = if is_light_bg {
                    Color32::from_rgba_unmultiplied(16, 18, 24, alpha)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
                };

                if trimmed.is_empty() {
                    let cy = y + 9.0;
                    for d in 0..3 {
                        sp.circle_filled(egui::pos2(lyr_rect.center().x - 12.0 + d as f32 * 12.0, cy), 2.5, col);
                    }
                } else {
                    let wrapped = views::fullscreen::wrap_lyric_for_max_size(&sp, trimmed, 15.2, widgets::bold(), wrap_w);
                    let f_id = egui::FontId::new(font_size, family);
                    if idx == active_idx && current_pos >= line.time_sec {
                        let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                        let g = views::fullscreen::layout_word_synced_lyric(
                            &sp,
                            line,
                            next_t,
                            &wrapped,
                            f_id,
                            is_light_bg,
                            alpha,
                            current_pos,
                            egui::Align::LEFT,
                        );
                        let g_pos = egui::pos2(lyr_rect.center().x - g.size().x * 0.5, y + ((line_h - g.size().y) * 0.5).max(0.0));
                        sp.galley(g_pos, g, col);
                    } else {
                        let meas = sp.layout(wrapped.clone(), f_id.clone(), col, f32::INFINITY);
                        let g_pos = egui::pos2(lyr_rect.center().x - meas.size().x * 0.5, y + ((line_h - meas.size().y) * 0.5).max(0.0));
                        views::fullscreen::paint_blurred_lyric_text(&sp, g_pos, &wrapped, f_id, col, egui::Align::LEFT, 0.0);
                    }
                }

                let click_r = egui::Rect::from_min_size(egui::pos2(lyr_rect.min.x, y), Vec2::new(lyr_rect.width(), line_h.max(20.0)));
                let l_resp = ui.interact(click_r, ui.id().with(("mini_lyr", idx)), egui::Sense::click());
                if l_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    audio.seek(line.time_sec);
                }
            }
            if lyrics.source == "lrc.red" && win_end == last_idx {
                let end_y = anchor_y + (y_offsets.last().copied().unwrap_or(0.0) + heights.last().copied().unwrap_or(0.0) + 10.0 - smooth_anchor_offset);
                if end_y >= lyr_rect.min.y && end_y <= lyr_rect.max.y - 16.0 {
                    let credit_r = egui::Rect::from_min_size(egui::pos2(lyr_rect.min.x, end_y), Vec2::new(lyr_rect.width(), 18.0));
                    let mut credit_ui = ui.new_child(egui::UiBuilder::new().max_rect(credit_r));
                    credit_ui.centered_and_justified(|ui| {
                        ui.hyperlink_to(
                            egui::RichText::new("Lyrics by lrc.red").size(10.5).color(fg_dim),
                            "https://lrc.red",
                        );
                    });
                }
            }
        } else {
            ui.add_space(16.0);
        }

        ui.add_space(8.0);

        let dur_sec = status.duration_sec.max(1.0);
        let frac = (current_pos / dur_sec).clamp(0.0, 1.0) as f32;
        if let Some(new_frac) = widgets::wavy_seek_bar(ui, (screen_rect.width() - 52.0).max(180.0), frac, fg_primary, track_rail, is_playing) {
            audio.seek(new_frac as f64 * dur_sec);
        }

        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let total_w = 28.0 + 12.0 + 32.0 + 14.0 + 42.0 + 14.0 + 32.0 + 12.0 + 28.0;
            let lead = ((ui.available_width() - total_w) * 0.5).max(8.0);
            ui.add_space(lead);

            let y_top = ui.cursor().min.y;
            let row_left = ui.cursor().min.x;
            let shuf_r = egui::Rect::from_min_size(egui::pos2(row_left, y_top + 7.0), Vec2::new(28.0, 28.0));
            let prev_r = egui::Rect::from_min_size(egui::pos2(shuf_r.max.x + 12.0, y_top + 5.0), Vec2::new(32.0, 32.0));
            let play_r = egui::Rect::from_min_size(egui::pos2(prev_r.max.x + 14.0, y_top), Vec2::new(42.0, 42.0));
            let next_r = egui::Rect::from_min_size(egui::pos2(play_r.max.x + 14.0, y_top + 5.0), Vec2::new(32.0, 32.0));
            let rep_r = egui::Rect::from_min_size(egui::pos2(next_r.max.x + 12.0, y_top + 7.0), Vec2::new(28.0, 28.0));

            let shuf_resp = ui.interact(shuf_r, ui.id().with("mini_shuf"), egui::Sense::click());
            let prev_resp = ui.interact(prev_r, ui.id().with("mini_prev"), egui::Sense::click());
            let play_resp = ui.interact(play_r, ui.id().with("mini_play"), egui::Sense::click());
            let next_resp = ui.interact(next_r, ui.id().with("mini_next"), egui::Sense::click());
            let rep_resp = ui.interact(rep_r, ui.id().with("mini_rep"), egui::Sense::click());

            let shuf_sq = liquid_glass::spring_squash(ui, shuf_resp.id.with("sq"), shuf_resp.is_pointer_button_down_on(), shuf_resp.hovered());
            let prev_sq = liquid_glass::spring_squash(ui, prev_resp.id.with("sq"), prev_resp.is_pointer_button_down_on(), prev_resp.hovered());
            let play_sq = liquid_glass::spring_squash(ui, play_resp.id.with("sq"), play_resp.is_pointer_button_down_on(), play_resp.hovered());
            let next_sq = liquid_glass::spring_squash(ui, next_resp.id.with("sq"), next_resp.is_pointer_button_down_on(), next_resp.hovered());
            let rep_sq = liquid_glass::spring_squash(ui, rep_resp.id.with("sq"), rep_resp.is_pointer_button_down_on(), rep_resp.hovered());

            let shuf_on = audio.is_shuffle();
            let shuf_hov = ui.ctx().animate_bool_with_time(shuf_resp.id.with("hov"), shuf_resp.hovered(), 0.14);
            let shuf_s = 1.0 + 0.08 * shuf_hov - 0.14 * shuf_sq.max(0.0);
            if shuf_hov > 0.01 {
                ui.painter().circle_filled(shuf_r.center(), 14.0 * shuf_s, Color32::from_white_alpha((20.0 * shuf_hov) as u8));
            }
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(shuf_r.center(), Vec2::new(13.5 * shuf_s, 13.5 * shuf_s)), widgets::Icon::Shuffle, if shuf_on { tint } else { fg_dim });
            if shuf_on {
                ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(shuf_r.center().x, shuf_r.max.y + 3.0), Vec2::new(12.0, 2.2)), 1.1, tint);
            }
            if shuf_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Shuffle").clicked() {
                audio.toggle_shuffle();
            }

            let prev_hov = ui.ctx().animate_bool_with_time(prev_resp.id.with("hov"), prev_resp.hovered(), 0.14);
            let prev_s = 1.0 + 0.08 * prev_hov - 0.14 * prev_sq.max(0.0);
            if prev_hov > 0.01 {
                ui.painter().circle_filled(prev_r.center(), 16.0 * prev_s, Color32::from_white_alpha((22.0 * prev_hov) as u8));
            }
            widgets::click_ripple(ui, prev_resp.id, prev_r.center(), 14.0, fg_primary, prev_resp.clicked());
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(prev_r.center(), Vec2::new(14.0 * prev_s, 14.0 * prev_s)), widgets::Icon::Prev, fg_primary);
            if prev_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_prev_next = Some(false);
            }

            let play_hov = ui.ctx().animate_bool_with_time(play_resp.id.with("hov"), play_resp.hovered(), 0.14);
            let play_s = 1.0 + 0.07 * play_hov - 0.12 * play_sq.max(0.0);
            ui.painter().circle_filled(play_r.center(), 19.0 * play_s, fg_primary);
            widgets::click_ripple(ui, play_resp.id, play_r.center(), 21.0, fg_primary, play_resp.clicked());
            let play_icon = if is_playing { widgets::Icon::Pause } else { widgets::Icon::Play };
            let p_off = if is_playing { 0.0 } else { 1.5 };
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(play_r.center() + Vec2::new(p_off, 0.0), Vec2::new(15.0 * play_s, 15.0 * play_s)), play_icon, play_icon_col);
            if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                audio.toggle_play();
            }

            let next_hov = ui.ctx().animate_bool_with_time(next_resp.id.with("hov"), next_resp.hovered(), 0.14);
            let next_s = 1.0 + 0.08 * next_hov - 0.14 * next_sq.max(0.0);
            if next_hov > 0.01 {
                ui.painter().circle_filled(next_r.center(), 16.0 * next_s, Color32::from_white_alpha((22.0 * next_hov) as u8));
            }
            widgets::click_ripple(ui, next_resp.id, next_r.center(), 14.0, fg_primary, next_resp.clicked());
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(next_r.center(), Vec2::new(14.0 * next_s, 14.0 * next_s)), widgets::Icon::Next, fg_primary);
            if next_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_prev_next = Some(true);
            }

            let rep_on = audio.is_repeat();
            let rep_hov = ui.ctx().animate_bool_with_time(rep_resp.id.with("hov"), rep_resp.hovered(), 0.14);
            let rep_s = 1.0 + 0.08 * rep_hov - 0.14 * rep_sq.max(0.0);
            if rep_hov > 0.01 {
                ui.painter().circle_filled(rep_r.center(), 14.0 * rep_s, Color32::from_white_alpha((20.0 * rep_hov) as u8));
            }
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(rep_r.center(), Vec2::new(13.5 * rep_s, 13.5 * rep_s)), widgets::Icon::Repeat, if rep_on { tint } else { fg_dim });
            if rep_on {
                ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(rep_r.center().x, rep_r.max.y + 3.0), Vec2::new(12.0, 2.2)), 1.1, tint);
            }
            if rep_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Repeat").clicked() {
                audio.toggle_repeat();
            }

            let bounds_min_y = shuf_r.min.y.min(play_r.min.y);
            let bounds_max_y = shuf_r.max.y.max(play_r.max.y) + 4.0;
            ui.advance_cursor_after_rect(egui::Rect::from_min_max(egui::pos2(shuf_r.min.x, bounds_min_y), egui::pos2(rep_r.max.x, bounds_max_y)));
        });

        ui.add_space(6.0);
        let vol_row_w = (screen_rect.width() - 68.0).clamp(180.0, 270.0);
        let vol_slider_w = (vol_row_w - 68.0).max(110.0);
        ui.horizontal(|ui| {
            let lead = ((ui.available_width() - vol_row_w) * 0.5).max(12.0);
            ui.add_space(lead);
            let (mute_r, mute_resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), egui::Sense::click());
            let vol_icon = if status.is_muted || status.volume <= 0.01 {
                widgets::Icon::Mute
            } else {
                widgets::Icon::Volume
            };
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(mute_r.center(), Vec2::new(14.0, 14.0)), vol_icon, fg_secondary);
            if mute_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Mute / Unmute").clicked() {
                audio.toggle_mute();
            }
            let cur_vol = if status.is_muted { 0.0 } else { status.volume };
            if let Some(new_v) = widgets::volume_bar(ui, vol_slider_w, cur_vol, tint, track_rail) {
                audio.set_volume(new_v);
            }
            ui.label(
                egui::RichText::new(format!("{}%", (cur_vol * 100.0).round() as i32))
                    .size(10.5)
                    .color(fg_dim),
            );
        });
    });
}

#[cfg(target_os = "windows")]
#[allow(dead_code)]
fn trim_process_working_set() {
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSize(hProcess: isize, dwMinimumWorkingSetSize: usize, dwMaximumWorkingSetSize: usize) -> i32;
    }
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(target_os = "linux")]
#[allow(dead_code)]
fn trim_process_working_set() {
    extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }
    unsafe {
        let _ = malloc_trim(0);
    }
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
fn trim_process_working_set() {
    extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut core::ffi::c_void, goal: usize) -> usize;
    }
    unsafe {
        let _ = malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
#[allow(dead_code)]
fn trim_process_working_set() {}

fn render_inline_lyrics_drawer(
    ui: &mut egui::Ui,
    audio: &mut AudioEngine,
    lyrics: &LyricsData,
    palette: &ThemePalette,
    open: &mut bool,
) {
    let status = audio.status();
    let drawer_rect = ui.max_rect();
    if palette.is_liquid {
        let glass_rect = drawer_rect.shrink2(Vec2::new(6.0, 8.0));
        let pop_mat = liquid_glass::LiquidGlassMaterial::popover();
        liquid_glass::paint_liquid_glass(
            ui.painter(),
            glass_rect,
            &[liquid_glass::GlassPrim::rounded(glass_rect, 20.0)],
            0.0,
            &pop_mat,
            false,
            0.0,
        );
    } else {
        ui.painter().line_segment([drawer_rect.left_top(), drawer_rect.left_bottom()], egui::Stroke::new(1.0_f32, palette.border));
    }

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.label(egui::RichText::new("Lyrics").size(16.0).strong().color(palette.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(12.0);
            let (close_r, close_resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::click());
            if close_resp.hovered() {
                ui.painter().circle_filled(close_r.center(), 13.0, palette.fg_alpha(18));
            }
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(close_r.center(), Vec2::new(11.0, 11.0)), widgets::Icon::Close, palette.text_secondary);
            if close_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *open = false;
            }
        });
    });

    if let Some(ref tr) = status.current_track {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(egui::RichText::new(format!("{} — {}", tr.title, tr.artist)).size(12.0).color(palette.text_dim));
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(egui::RichText::new("No track selected").size(12.0).color(palette.text_dim));
        });
    }

    ui.add_space(10.0);
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("inline_lyrics_scroll")
        .max_height((ui.available_height() - 8.0).max(140.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(10.0);
            if lyrics.lines.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    let msg = if status.current_track.is_none() {
                        "Play any song to fetch synced lyrics automatically. Click any lyric line to jump to that timestamp."
                    } else {
                        "No synced lyrics available for this track."
                    };
                    ui.add(egui::Label::new(egui::RichText::new(msg).size(13.0).color(palette.text_dim)).wrap());
                });
                return;
            }

            let active_idx = lyrics.lines.iter().rposition(|l| l.time_sec <= status.position_sec);
            let _is_playing = status.state == uphold_audio::PlaybackState::Playing;
            let is_light_bg = palette.is_light();
            for (i, line) in lyrics.lines.iter().enumerate() {
                let is_active = active_idx == Some(i);
                let color = if is_active {
                    palette.text_primary
                } else {
                    palette.text_dim
                };
                let size = if is_active { 15.5 } else { 13.5 };
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    let text = if line.text.trim().is_empty() { "• • •" } else { line.text.as_str() };
                    let resp = if is_active && !line.text.trim().is_empty() {
                        let next_t = lyrics.lines.get(i + 1).map(|l| l.time_sec);
                        let f_id = egui::FontId::new(size, widgets::bold());
                        let wrap_w = (ui.available_width() - 12.0).max(120.0);
                        let mut job = views::fullscreen::build_word_synced_job(
                            line,
                            next_t,
                            text,
                            f_id,
                            is_light_bg,
                            255,
                            status.position_sec,
                            egui::Align::LEFT,
                        );
                        job.wrap.max_width = wrap_w;
                        ui.add(egui::Label::new(job).wrap().sense(egui::Sense::click()))
                    } else {
                        let rich = egui::RichText::new(text).size(size).color(color);
                        ui.add(egui::Label::new(rich).wrap().sense(egui::Sense::click()))
                    };
                    if is_active {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        audio.seek(line.time_sec);
                    }
                    ui.add_space(12.0);
                });
                ui.add_space(8.0);
            }
            if lyrics.source == "lrc.red" {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.hyperlink_to(
                        egui::RichText::new("Lyrics by lrc.red").size(11.5).color(palette.text_dim),
                        "https://lrc.red",
                    );
                });
            }
            ui.add_space(92.0);
        });
}

fn render_loading_screen(
    ctx: &egui::Context,
    _progress: f32,
    stage: &str,
    logo_texture: Option<&egui::TextureHandle>,
) {
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(Color32::from_rgb(12, 13, 17)))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.30);

                if let Some(tex) = logo_texture {
                    ui.image((tex.id(), Vec2::new(96.0, 96.0)));
                }

                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("UPHOLD")
                        .size(26.0)
                        .strong()
                        .color(Color32::from_rgb(245, 245, 250))
                        .extra_letter_spacing(2.0),
                );

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t("Your music. Your space."))
                        .size(13.5)
                        .color(Color32::from_rgb(139, 92, 246)),
                );

                ui.add_space(28.0);

                let time = ctx.input(|i| i.time);
                let (viz_rect, _) = ui.allocate_exact_size(Vec2::new(180.0, 76.0), egui::Sense::hover());
                widgets::render_visualizer_loader(
                    ui.painter(),
                    viz_rect.center(),
                    Color32::from_rgb(139, 92, 246),
                    time,
                    1.0,
                );

                ui.add_space(18.0);
                ui.label(
                    egui::RichText::new(stage)
                        .size(11.5)
                        .color(Color32::from_rgb(160, 163, 178)),
                );
            });
        });
}

fn resolve_bin_tool(configured: &str, default_name: &str) -> String {
    let pb = PathBuf::from(configured);
    if pb.is_absolute() && pb.exists() {
        return configured.to_string();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ext = if cfg!(windows) { ".exe" } else { "" };
            let local = dir.join("bin").join(format!("{}{}", default_name, ext));
            if local.exists() {
                return local.to_string_lossy().to_string();
            }
        }
    }
    configured.to_string()
}

#[cfg(not(target_os = "android"))]
fn pick_music_folder(current: &PathBuf) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if current.exists() {
        dlg = dlg.set_directory(current);
    }
    dlg.pick_folder()
}

#[cfg(target_os = "android")]
fn pick_music_folder(_current: &PathBuf) -> Option<PathBuf> {
    Some(PathBuf::from("/storage/emulated/0/Music"))
}

#[cfg(not(target_os = "android"))]
fn export_playlist_to_file(pl: &Playlist) {
    let safe_name: String = pl
        .title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let default_name = format!("{}.uphold", if safe_name.trim().is_empty() { "playlist" } else { safe_name.trim() });
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name(&default_name)
        .add_filter("UPHOLD Playlist", &["uphold"])
        .add_filter("JSON Playlist", &["json"])
        .add_filter("M3U8 Playlist", &["m3u8", "m3u"])
        .add_filter("CSV Playlist", &["csv"])
        .add_filter("All Files", &["*"])
        .save_file()
    {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("uphold")
            .to_lowercase();
        let content = match ext.as_str() {
            "m3u" | "m3u8" => uphold_transfer::TransferEngine::export_m3u8(pl),
            "csv" => uphold_transfer::TransferEngine::export_csv(pl),
            _ => uphold_transfer::TransferEngine::export_json(pl).unwrap_or_default(),
        };
        let _ = std::fs::write(path, content);
    }
}

#[cfg(target_os = "android")]
fn export_playlist_to_file(pl: &Playlist) {
    let safe_name: String = pl
        .title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let file_name = format!("{}.uphold", if safe_name.trim().is_empty() { "playlist" } else { safe_name.trim() });
    let path = PathBuf::from("/storage/emulated/0/Download").join(file_name);
    if let Ok(content) = uphold_transfer::TransferEngine::export_json(pl) {
        let _ = std::fs::write(path, content);
    }
}

fn parse_semver_tuple(v: &str) -> (u32, u32, u32) {
    let clean = v.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = clean.split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn spawn_update_check(tx: Sender<AsyncPlaybackMsg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(5))
            .build();
        let Ok(resp) = agent
            .get("https://api.github.com/repos/4blocksdown/uphold/releases/latest")
            .set("User-Agent", "UPHOLD-Updater/1.0")
            .set("Accept", "application/vnd.github+json")
            .call()
        else {
            return;
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            return;
        };
        let has_assets = json
            .get("assets")
            .and_then(|a| a.as_array())
            .is_some_and(|a| !a.is_empty());
        if !has_assets {
            return;
        }
        let Some(tag_name) = json.get("tag_name").and_then(|v| v.as_str()) else {
            return;
        };
        let remote_ver = tag_name.trim().trim_start_matches(['v', 'V']);
        let current_ver = env!("CARGO_PKG_VERSION");
        if parse_semver_tuple(remote_ver) > parse_semver_tuple(current_ver) {
            let download_url = "https://upld.top/downloads".to_string();
            let notes = json
                .get("body")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let _ = tx.send(AsyncPlaybackMsg::UpdateAvailable {
                version: remote_ver.to_string(),
                download_url,
                notes,
            });
            ctx.request_repaint();
        }
    });
}

fn render_update_modal(
    ctx: &egui::Context,
    palette: &ThemePalette,
    latest_version: &str,
    download_url: &str,
    notes: Option<&str>,
    update_state: &std::sync::Arc<std::sync::Mutex<updater::UpdateState>>,
    updates_dir: &std::path::Path,
    dismiss: &mut bool,
) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("uphold_update_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(190));
        });

    let card_w = (screen.width() - 32.0).clamp(280.0, 440.0);
    egui::Area::new(egui::Id::new("uphold_update_card"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(palette.bg_card)
                .stroke(egui::Stroke::new(1.2_f32, widgets::with_alpha(palette.accent, 110)))
                .rounding(20.0)
                .inner_margin(egui::Margin::symmetric(24.0, 22.0))
                .show(ui, |ui| {
                    ui.set_width(card_w - 48.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Update Available")
                                .family(widgets::bold())
                                .size(19.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let badge = format!("v{} -> v{}", env!("CARGO_PKG_VERSION"), latest_version);
                            egui::Frame::none()
                                .fill(widgets::with_alpha(palette.accent, 36))
                                .rounding(8.0)
                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(badge)
                                            .family(widgets::semibold())
                                            .size(11.0)
                                            .color(palette.accent),
                                    );
                                });
                        });
                    });

                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "You're running an older version of UPHOLD, so your experience may be degraded. Update to the latest stable version for the best playback, fixes, and performance.",
                        )
                        .size(13.0)
                        .color(palette.text_secondary),
                    );

                    if let Some(note_text) = notes {
                        ui.add_space(10.0);
                        egui::Frame::none()
                            .fill(palette.bg_surface)
                            .rounding(10.0)
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(note_text).size(12.0).color(palette.text_dim));
                            });
                    }

                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        let btn_w = (ui.available_width() - 10.0) * 0.5;
                        let (later_r, later_resp) = ui.allocate_exact_size(egui::vec2(btn_w, 38.0), egui::Sense::click());
                        let l_fb = widgets::button_feedback(ui, &later_resp, later_r.center(), 18.0, palette.accent);
                        let l_draw = egui::Rect::from_center_size(later_r.center(), later_r.size() * l_fb);
                        let l_bg = if later_resp.hovered() { palette.bg_hover } else { palette.bg_surface };
                        ui.painter().rect_filled(l_draw, 11.0 * l_fb, l_bg);
                        ui.painter().text(
                            l_draw.center(),
                            egui::Align2::CENTER_CENTER,
                            "Later",
                            egui::FontId::new(13.0, widgets::semibold()),
                            palette.text_primary,
                        );
                        if later_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *dismiss = true;
                        }

                        ui.add_space(10.0);

                        let (phase_snap, dl_prog, dl_path_snap, upd_err) = update_state
                            .lock()
                            .map(|g| (g.phase.clone(), g.progress, g.downloaded_path.clone(), match &g.phase {
                                updater::UpdatePhase::Error(e) => Some(e.clone()),
                                _ => None,
                            }))
                            .unwrap_or((updater::UpdatePhase::Idle, 0.0, None, None));

                        let is_busy = matches!(
                            phase_snap,
                            updater::UpdatePhase::Checking | updater::UpdatePhase::Downloading | updater::UpdatePhase::Installing
                        );
                        if is_busy {
                            ctx.request_repaint_after(std::time::Duration::from_millis(80));
                        }
                        let btn_label = if cfg!(target_os = "android") {
                            "Update Now".to_string()
                        } else {
                            match &phase_snap {
                                updater::UpdatePhase::Checking => "Checking...".to_string(),
                                updater::UpdatePhase::Downloading => format!("Downloading {:.0}%", dl_prog * 100.0),
                                updater::UpdatePhase::ReadyToInstall => "Install & Restart".to_string(),
                                updater::UpdatePhase::Installing => "Installing...".to_string(),
                                _ => "Update Now".to_string(),
                            }
                        };

                        let (upd_r, upd_resp) = ui.allocate_exact_size(egui::vec2(btn_w, 38.0), egui::Sense::click());
                        let u_fb = widgets::button_feedback(ui, &upd_resp, upd_r.center(), 18.0, palette.accent);
                        let u_draw = egui::Rect::from_center_size(upd_r.center(), upd_r.size() * u_fb);
                        let u_bg = if upd_resp.hovered() && !is_busy {
                            widgets::mix(palette.accent, Color32::WHITE, 0.14)
                        } else {
                            palette.accent
                        };
                        ui.painter().rect_filled(u_draw, 11.0 * u_fb, u_bg);
                        ui.painter().text(
                            u_draw.center(),
                            egui::Align2::CENTER_CENTER,
                            &btn_label,
                            egui::FontId::new(13.0, widgets::semibold()),
                            Color32::WHITE,
                        );
                        if !is_busy && upd_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if cfg!(target_os = "android") {
                                ctx.open_url(egui::OpenUrl::new_tab(download_url));
                                *dismiss = true;
                            } else if matches!(phase_snap, updater::UpdatePhase::ReadyToInstall) {
                                if let Some(path) = dl_path_snap {
                                    if let Ok(mut g) = update_state.lock() {
                                        g.phase = updater::UpdatePhase::Installing;
                                    }
                                    if let Err(err) = updater::apply_downloaded_update(&path) {
                                        if let Ok(mut g) = update_state.lock() {
                                            g.phase = updater::UpdatePhase::Error(err);
                                        }
                                    }
                                }
                            } else {
                                updater::check_for_updates_async(
                                    std::sync::Arc::clone(update_state),
                                    updates_dir.to_path_buf(),
                                    true,
                                );
                            }
                        }
                        if let Some(err) = upd_err {
                            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("uphold_upd_err"), err));
                        }
                    });
                    if let Some(err) = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::new("uphold_upd_err"))) {
                        if matches!(
                            update_state.lock().map(|g| matches!(g.phase, updater::UpdatePhase::Error(_))).unwrap_or(false),
                            true
                        ) {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(err).size(11.5).color(palette.text_secondary));
                        }
                    }
                });
        });
}


#[cfg(not(target_os = "android"))]
fn open_folder_in_os(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn clear_dir_contents(path: &std::path::Path) -> u64 {
    let mut freed = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                freed += dir_size_bytes(&p);
                let _ = std::fs::remove_dir_all(&p);
            } else if let Ok(meta) = entry.metadata() {
                let len = meta.len();
                if std::fs::remove_file(&p).is_ok() {
                    freed += len;
                }
            }
        }
    }
    freed
}

fn scan_cached_track_ids(cache_dir: &std::path::Path) -> std::collections::HashSet<String> {
    let mut cached_ids = std::collections::HashSet::new();
    if let Ok(entries) = std::fs::read_dir(cache_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            if matches!(ext.as_str(), "flac" | "mp3" | "m4a" | "ogg" | "opus" | "wav" | "webm" | "aac") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if !stem.ends_with(".part") {
                        cached_ids.insert(stem.to_string());
                    }
                }
            }
        }
    }
    cached_ids
}

fn enforce_audio_cache_policy(
    cache_dir: &std::path::Path,
    keep_downloaded_cache: bool,
    max_cache_gb: u32,
    pinned_track_id: Option<&str>,
) {
    let safe_pin: Option<String> = pinned_track_id.map(|id| {
        id.chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect()
    });
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    let mut files: Vec<(std::path::PathBuf, u64, std::time::SystemTime, bool)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem.ends_with(".part") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let len = meta.len();
        total = total.saturating_add(len);
        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        let is_pinned = safe_pin.as_deref() == Some(stem) || pinned_track_id == Some(stem);
        files.push((p, len, mtime, is_pinned));
    }
    if !keep_downloaded_cache {
        for (p, _, _, is_pinned) in files {
            if !is_pinned {
                let _ = std::fs::remove_file(&p);
            }
        }
        return;
    }
    if max_cache_gb == 0 {
        return;
    }
    let limit_bytes = (max_cache_gb as u64).saturating_mul(1024 * 1024 * 1024);
    if total <= limit_bytes {
        return;
    }
    files.sort_by_key(|(_, _, mtime, _)| *mtime);
    for (p, len, _, is_pinned) in files {
        if total <= limit_bytes {
            break;
        }
        if is_pinned {
            continue;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn render_updated_modal(
    ctx: &egui::Context,
    palette: &ThemePalette,
    version: &str,
    release_notes: &str,
    show_whats_new: &mut bool,
    close: &mut bool,
) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("uphold_updated_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                r,
                0.0,
                Color32::from_black_alpha(if palette.is_liquid { 115 } else { 190 }),
            );
        });

    let card_w = (screen.width() - 32.0).clamp(280.0, 480.0);
    let h_id = egui::Id::new("uphold_updated_card_h");
    let prev_h: f32 = ctx.data(|d| d.get_temp::<f32>(h_id).unwrap_or(176.0));
    let rounding = if palette.is_liquid { 22.0 } else { 20.0 };
    egui::Area::new(egui::Id::new("uphold_updated_card"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let frame_resp = egui::Frame::none()
                .fill(if palette.is_liquid { Color32::TRANSPARENT } else { palette.bg_card })
                .stroke(if palette.is_liquid {
                    egui::Stroke::NONE
                } else {
                    egui::Stroke::new(1.2_f32, widgets::with_alpha(palette.accent, 110))
                })
                .rounding(rounding)
                .inner_margin(egui::Margin::symmetric(24.0, 22.0))
                .show(ui, |ui| {
                    if palette.is_liquid {
                        let origin = ui.cursor().min - egui::vec2(24.0, 22.0);
                        let bg_r = egui::Rect::from_min_size(origin, egui::vec2(card_w, prev_h));
                        let mat = liquid_glass::LiquidGlassMaterial::popover();
                        liquid_glass::paint_liquid_glass(
                            ui.painter(),
                            bg_r,
                            &[liquid_glass::GlassPrim::rounded(bg_r, rounding)],
                            0.0,
                            &mat,
                            false,
                            0.0,
                        );
                        ui.painter().rect_filled(
                            bg_r,
                            rounding,
                            Color32::from_rgba_unmultiplied(10, 14, 24, 96),
                        );
                    }
                    ui.set_width(card_w - 48.0);
                    ui.set_max_width(card_w - 48.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("UPHOLD was updated")
                                .family(widgets::bold())
                                .size(19.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::none()
                                .fill(if palette.is_liquid {
                                    widgets::with_alpha(palette.accent, 44)
                                } else {
                                    widgets::with_alpha(palette.accent, 36)
                                })
                                .stroke(if palette.is_liquid {
                                    egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 90))
                                } else {
                                    egui::Stroke::NONE
                                })
                                .rounding(9.0)
                                .inner_margin(egui::Margin::symmetric(9.0, 4.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("v{}", version))
                                            .family(widgets::semibold())
                                            .size(11.0)
                                            .color(palette.accent),
                                    );
                                });
                        });
                    });

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("You're now running the latest build of UPHOLD.")
                            .size(13.0)
                            .color(palette.text_secondary),
                    );

                    if *show_whats_new {
                        ui.add_space(12.0);
                        egui::Frame::none()
                            .fill(if palette.is_liquid {
                                Color32::from_rgba_unmultiplied(8, 12, 22, 112)
                            } else {
                                palette.bg_surface
                            })
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if palette.is_liquid {
                                    Color32::from_rgba_unmultiplied(210, 238, 255, 36)
                                } else {
                                    palette.border
                                },
                            ))
                            .rounding(14.0)
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("updated_whats_new_scroll")
                                    .max_height(220.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(release_notes)
                                                .size(12.5)
                                                .color(palette.text_primary),
                                        );
                                    });
                            });
                    }

                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        let btn_w = (ui.available_width() - 10.0) * 0.5;
                        if widgets::pill_button(
                            ui,
                            ui.id().with("updated_whats_new_btn"),
                            if *show_whats_new { "Hide What's New" } else { "Check what's new" },
                            egui::vec2(btn_w, 38.0),
                            11.0,
                            if palette.is_liquid {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 20)
                            } else {
                                palette.bg_surface
                            },
                            palette.text_primary,
                            palette.accent,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            *show_whats_new = !*show_whats_new;
                        }
                        ui.add_space(10.0);
                        if widgets::pill_button(
                            ui,
                            ui.id().with("updated_close_btn"),
                            "Close",
                            egui::vec2(btn_w, 38.0),
                            11.0,
                            palette.accent,
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                        {
                            *close = true;
                        }
                    });
                });
            ctx.data_mut(|d| d.insert_temp(h_id, frame_resp.response.rect.height()));
        });
}


fn render_crash_modal(
    ctx: &egui::Context,
    palette: &ThemePalette,
    crash_text: &str,
    log_dir: &std::path::Path,
    diagnostics_status: &mut Option<String>,
    close: &mut bool,
) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("uphold_crash_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(200));
        });

    let card_w = (screen.width() - 32.0).clamp(300.0, 540.0);
    let err_red = Color32::from_rgb(248, 113, 113);
    egui::Area::new(egui::Id::new("uphold_crash_card"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(palette.bg_card)
                .stroke(egui::Stroke::new(1.2_f32, widgets::with_alpha(err_red, 140)))
                .rounding(18.0)
                .inner_margin(egui::Margin::symmetric(24.0, 22.0))
                .show(ui, |ui| {
                    ui.set_width(card_w - 48.0);
                    ui.label(
                        egui::RichText::new("UPHOLD Crashed")
                            .family(widgets::bold())
                            .size(19.0)
                            .color(err_red),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("UPHOLD closed unexpectedly during your previous session. You can copy the crash & normal logs below to send for debugging.")
                            .size(13.0)
                            .color(palette.text_secondary),
                    );
                    ui.add_space(10.0);

                    egui::Frame::none()
                        .fill(Color32::from_black_alpha(110))
                        .stroke(egui::Stroke::new(1.0_f32, palette.border))
                        .rounding(10.0)
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("crash_modal_scroll")
                                .max_height(210.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(crash_text)
                                            .family(egui::FontFamily::Monospace)
                                            .size(11.0)
                                            .color(palette.text_primary),
                                    );
                                });
                        });

                    if let Some(msg) = diagnostics_status.as_deref() {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(msg).size(12.0).color(palette.accent));
                    }

                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                        if widgets::pill_button(
                            ui,
                            ui.id().with("crash_copy_btn"),
                            "Copy Crash & Logs",
                            egui::vec2(158.0, 36.0),
                            10.0,
                            palette.accent,
                            Color32::WHITE,
                            Color32::WHITE,
                            true,
                            true,
                        )
                        .clicked()
                        {
                            let bundle = uphold_core::logging::build_diagnostic_bundle(log_dir, updater::CURRENT_VERSION);
                            ctx.copy_text(bundle);
                            *diagnostics_status = Some("Copied crash & normal logs to clipboard!".to_string());
                        }
                        #[cfg(not(target_os = "android"))]
                        if widgets::pill_button(
                            ui,
                            ui.id().with("crash_open_dir_btn"),
                            "Open Logs Folder",
                            egui::vec2(140.0, 36.0),
                            10.0,
                            palette.bg_surface,
                            palette.text_primary,
                            palette.accent,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            open_folder_in_os(log_dir);
                        }
                        if widgets::pill_button(
                            ui,
                            ui.id().with("crash_close_btn"),
                            "Close",
                            egui::vec2(96.0, 36.0),
                            10.0,
                            palette.bg_surface,
                            palette.text_secondary,
                            palette.accent,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            *close = true;
                        }
                    });
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_create_playlist_modal(
    ctx: &egui::Context,
    palette: &ThemePalette,
    library: &[Track],
    covers: &CoverManager,
    existing_count: usize,
    is_open: &mut bool,
    on_commit_transfer: &mut Option<(String, Option<String>, Vec<Track>)>,
) {
    use uphold_transfer::{TransferEngine, TransferSession};
    use crate::widgets::{Icon, PlatformBadge};

    let screen = ctx.screen_rect();
    let open_t = ctx.animate_bool_with_time(egui::Id::new("cpm_open_anim"), *is_open, 0.22);
    if open_t < 0.999 {
        ctx.request_repaint();
    }
    let ease = 1.0 - (1.0 - open_t).powi(3);

    egui::Area::new(egui::Id::new("create_playlist_modal_bg"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_r, bg_resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(bg_r, 0.0, egui::Color32::from_black_alpha((150.0 * ease) as u8));
            if bg_resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *is_open = false;
            }
        });

    let name_id = egui::Id::new("cpm_name");
    let mode_id = egui::Id::new("cpm_mode");
    let sel_id = egui::Id::new("cpm_selected");
    let seed_id = egui::Id::new("cpm_seed");
    let url_id = egui::Id::new("cpm_url");
    let status_id = egui::Id::new("cpm_status");
    let sess_id = egui::Id::new("cpm_session");

    let mut name: String = ctx.data_mut(|d| d.get_temp(name_id).unwrap_or_default());
    let mut mode: usize = ctx.data_mut(|d| d.get_temp(mode_id).unwrap_or(0));
    let mut selected: std::collections::HashSet<String> = ctx.data_mut(|d| d.get_temp(sel_id).unwrap_or_default());
    let mut seed: usize = ctx.data_mut(|d| d.get_temp(seed_id).unwrap_or(0));
    let mut url: String = ctx.data_mut(|d| d.get_temp(url_id).unwrap_or_default());
    let mut status: Option<String> = ctx.data_mut(|d| d.get_temp(status_id).unwrap_or(None));
    let mut session: Option<TransferSession> = ctx.data_mut(|d| d.get_temp(sess_id).unwrap_or(None));

    if let Some(picked_str) = uphold_core::media_bridge::pop_picked_playlist_file() {
        let p = std::path::PathBuf::from(picked_str);
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("playlist.uphold");
        match std::fs::read_to_string(&p) {
            Ok(txt) => match TransferEngine::parse_playlist_file(fname, &txt, library) {
                Ok(s) => {
                    status = Some(format!("Loaded {} tracks from {}!", s.total_count(), fname));
                    session = Some(s);
                    mode = 1;
                }
                Err(e) => status = Some(format!("Import error: {}", e)),
            },
            Err(e) => status = Some(format!("Could not read file: {}", e)),
        }
    }

    let target_h = if mode == 0 { 560.0 } else { 588.0 };
    let anim_h = ctx.animate_value_with_time(egui::Id::new("cpm_modal_h"), target_h, 0.18);
    let scale = 0.92 + 0.08 * ease;
    let slide_y = (1.0 - ease) * 20.0;
    let modal_w = (screen.width() - 36.0).min(568.0) * scale;
    let modal_h = (screen.height() - 48.0).min(anim_h) * scale;
    let modal_rect = egui::Rect::from_center_size(screen.center() + egui::vec2(0.0, slide_y), egui::vec2(modal_w, modal_h));

    egui::Area::new(egui::Id::new("create_playlist_modal_card"))
        .order(egui::Order::Foreground)
        .fixed_pos(modal_rect.min)
        .show(ctx, |ui| {
            if palette.is_liquid {
                let pop_mat = crate::liquid_glass::LiquidGlassMaterial::popover();
                crate::liquid_glass::paint_liquid_glass(
                    ui.painter(),
                    modal_rect,
                    &[crate::liquid_glass::GlassPrim::rounded(modal_rect, 22.0)],
                    0.0,
                    &pop_mat,
                    true,
                    0.0,
                );
            } else {
                ui.painter().rect_filled(
                    modal_rect.translate(egui::vec2(0.0, 10.0)),
                    18.0,
                    egui::Color32::from_black_alpha((150.0 * ease) as u8),
                );
                ui.painter().rect_filled(modal_rect, 18.0, palette.bg_card);
                ui.painter().rect_stroke(modal_rect, 18.0, egui::Stroke::new(1.0_f32, palette.border_light));
            }

            let inner = modal_rect.shrink2(egui::vec2(24.0, 22.0));
            let iw = inner.width();
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(iw);
                    // Header
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("New Playlist")
                                .family(widgets::bold())
                                .size(21.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_button(ui, Icon::Close, 28.0, palette.text_dim, palette.text_primary).clicked() {
                                *is_open = false;
                            }
                        });
                    });
                    ui.add_space(12.0);

                    // Animated segmented switcher: Create New | Import Playlist
                    let sw_h = 36.0;
                    let (sw_r, _) = ui.allocate_exact_size(egui::vec2(iw, sw_h), egui::Sense::hover());
                    ui.painter().rect_filled(sw_r, sw_h * 0.5, egui::Color32::from_white_alpha(12));
                    ui.painter().rect_stroke(sw_r, sw_h * 0.5, egui::Stroke::new(1.0_f32, palette.border));
                    let sw_in = sw_r.shrink(3.0);
                    let seg_w = sw_in.width() * 0.5;
                    let thumb_x = ui.ctx().animate_value_with_time(
                        egui::Id::new("cpm_mode_thumb"),
                        sw_in.min.x + mode as f32 * seg_w,
                        0.16,
                    );
                    let thumb_r = egui::Rect::from_min_size(egui::pos2(thumb_x, sw_in.min.y), egui::vec2(seg_w, sw_in.height()));
                    ui.painter().rect_filled(thumb_r, thumb_r.height() * 0.5, palette.accent);

                    for (idx, lbl) in ["Create New", "Import Playlist"].iter().enumerate() {
                        let sr = egui::Rect::from_min_size(egui::pos2(sw_in.min.x + idx as f32 * seg_w, sw_in.min.y), egui::vec2(seg_w, sw_in.height()));
                        let r = ui.interact(sr, ui.id().with(("cpm_seg", idx)), egui::Sense::click());
                        ui.painter().text(
                            sr.center(),
                            egui::Align2::CENTER_CENTER,
                            *lbl,
                            egui::FontId::new(12.5, widgets::semibold()),
                            if mode == idx { egui::Color32::WHITE } else { palette.text_secondary },
                        );
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            mode = idx;
                        }
                    }

                    ui.add_space(16.0);

                    if mode == 0 {
                        // CREATE NEW: Name + 5 Recommended Songs
                        ui.label(egui::RichText::new("Playlist Name").family(widgets::semibold()).size(12.5).color(palette.text_secondary));
                        ui.add_space(6.0);
                        let (nr, _) = ui.allocate_exact_size(egui::vec2(iw, 40.0), egui::Sense::hover());
                        ui.painter().rect_filled(nr, 12.0, egui::Color32::from_white_alpha(12));
                        ui.painter().rect_stroke(nr, 12.0, egui::Stroke::new(1.0_f32, palette.border));
                        let te = ui.put(
                            nr.shrink2(egui::vec2(12.0, 8.0)),
                            egui::TextEdit::singleline(&mut name)
                                .hint_text(egui::RichText::new(format!("My Playlist #{}", existing_count + 1)).color(palette.text_dim))
                                .text_color(palette.text_primary)
                                .font(egui::FontId::proportional(13.5))
                                .frame(false),
                        );
                        if open_t < 0.2 {
                            te.request_focus();
                        }

                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Recommended Songs ({} selected)", selected.len()))
                                    .family(widgets::semibold())
                                    .size(12.5)
                                    .color(palette.text_secondary),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let shuf = widgets::pill_button(
                                    ui,
                                    ui.id().with("cpm_shuffle_picks"),
                                    "Shuffle 5",
                                    egui::vec2(86.0, 26.0),
                                    8.0,
                                    egui::Color32::from_white_alpha(16),
                                    palette.text_primary,
                                    palette.accent,
                                    false,
                                    !library.is_empty(),
                                );
                                if shuf.clicked() {
                                    seed = seed.wrapping_add(1);
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // Pick 5 real (non-local) recommended songs from library first
                        let real_pool: Vec<&Track> = library.iter().filter(|t| !t.is_local && t.source != "local").collect();
                        let pool: Vec<&Track> = if real_pool.is_empty() {
                            library.iter().collect()
                        } else {
                            real_pool
                        };
                        let mut picks: Vec<&Track> = Vec::with_capacity(5);
                        if !pool.is_empty() {
                            let step = ((pool.len() / 5).max(1)).min(17);
                            let start = (seed.wrapping_mul(7)) % pool.len();
                            for k in 0..pool.len().min(30) {
                                let cand = pool[(start + k * step) % pool.len()];
                                if !picks.iter().any(|p| p.id == cand.id) {
                                    picks.push(cand);
                                    if picks.len() == 5 {
                                        break;
                                    }
                                }
                            }
                        }

                        if picks.is_empty() {
                            ui.label(egui::RichText::new("No songs in library yet — you can still create an empty playlist or import one.").size(12.0).color(palette.text_dim));
                        } else {
                            for (i, tr) in picks.iter().enumerate() {
                                let is_sel = selected.contains(&tr.id);
                                let (rr, rresp) = ui.allocate_exact_size(egui::vec2(iw, 48.0), egui::Sense::click());
                                ui.painter().rect_filled(
                                    rr,
                                    11.0,
                                    if is_sel {
                                        widgets::with_alpha(palette.accent, 36)
                                    } else if rresp.hovered() {
                                        egui::Color32::from_white_alpha(14)
                                    } else {
                                        egui::Color32::from_white_alpha(7)
                                    },
                                );
                                if is_sel {
                                    ui.painter().rect_stroke(rr, 11.0, egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 140)));
                                }
                                let art_r = egui::Rect::from_min_size(egui::pos2(rr.min.x + 8.0, rr.center().y - 17.0), egui::vec2(34.0, 34.0));
                                widgets::artwork(ui, art_r, covers.get_for_track(tr), 6.0, palette.bg_surface);
                                let tw = (iw - 100.0).max(80.0);
                                widgets::text_fit(ui.painter(), egui::pos2(art_r.max.x + 10.0, rr.center().y - 14.0), tw, &tr.title, egui::FontId::new(13.0, widgets::semibold()), palette.text_primary);
                                widgets::text_fit(ui.painter(), egui::pos2(art_r.max.x + 10.0, rr.center().y + 3.0), tw, &tr.artist, egui::FontId::proportional(11.5), palette.text_secondary);

                                let tog_c = egui::pos2(rr.max.x - 20.0, rr.center().y);
                                ui.painter().circle_filled(tog_c, 11.0, if is_sel { palette.accent } else { egui::Color32::from_white_alpha(18) });
                                widgets::paint_icon(
                                    ui.painter(),
                                    egui::Rect::from_center_size(tog_c, egui::vec2(11.0, 11.0)),
                                    if is_sel { Icon::Check } else { Icon::Plus },
                                    egui::Color32::WHITE,
                                );
                                if rresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    if is_sel {
                                        selected.remove(&tr.id);
                                    } else {
                                        selected.insert(tr.id.clone());
                                    }
                                }
                                if i + 1 < picks.len() {
                                    ui.add_space(6.0);
                                }
                            }
                        }

                        // Footer
                        let rem_h = (inner.max.y - ui.cursor().min.y - 44.0).max(8.0);
                        ui.add_space(rem_h);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::pill_button(ui, ui.id().with("cpm_create_continue"), "Continue", egui::vec2(128.0, 38.0), 12.0, palette.accent, egui::Color32::WHITE, egui::Color32::WHITE, true, true).clicked() {
                                    let final_name = if name.trim().is_empty() {
                                        format!("My Playlist #{}", existing_count + 1)
                                    } else {
                                        name.trim().to_string()
                                    };
                                    let chosen_tracks: Vec<Track> = library
                                        .iter()
                                        .filter(|t| selected.contains(&t.id))
                                        .cloned()
                                        .collect();
                                    *on_commit_transfer = Some((final_name, None, chosen_tracks));
                                    *is_open = false;
                                }
                                ui.add_space(8.0);
                                if widgets::pill_button(ui, ui.id().with("cpm_cancel_0"), "Cancel", egui::vec2(92.0, 38.0), 12.0, egui::Color32::from_white_alpha(14), palette.text_secondary, palette.accent, false, true).clicked() {
                                    *is_open = false;
                                }
                            });
                        });
                    } else {
                        // IMPORT PLAYLIST: Supported app icons + URL/File fetch + Continue
                        let detected = PlatformBadge::from_url(&url);
                        ui.label(egui::RichText::new("Supported Apps & Files").family(widgets::semibold()).size(12.0).color(palette.text_secondary));
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            for kind in [
                                PlatformBadge::Spotify,
                                PlatformBadge::AppleMusic,
                                PlatformBadge::AmazonMusic,
                                PlatformBadge::Deezer,
                                PlatformBadge::Tidal,
                                PlatformBadge::YouTube,
                                PlatformBadge::SoundCloud,
                                PlatformBadge::Bandcamp,
                                PlatformBadge::Audiomack,
                                PlatformBadge::Qobuz,
                                PlatformBadge::File,
                            ] {
                                let hl = detected == Some(kind);
                                let lbl = kind.label();
                                let tw = ui.fonts(|f| f.layout_no_wrap(lbl.to_string(), egui::FontId::new(11.0, widgets::semibold()), palette.text_primary).size().x);
                                let (r, _) = ui.allocate_exact_size(egui::vec2(tw + 32.0, 26.0), egui::Sense::hover());
                                ui.painter().rect_filled(
                                    r,
                                    13.0,
                                    if hl { widgets::with_alpha(kind.brand_color(), 64) } else { egui::Color32::from_white_alpha(12) },
                                );
                                ui.painter().rect_stroke(
                                    r,
                                    13.0,
                                    egui::Stroke::new(1.0_f32, if hl { kind.brand_color() } else { palette.border }),
                                );
                                widgets::paint_platform_logo(ui, egui::Rect::from_center_size(egui::pos2(r.min.x + 14.0, r.center().y), egui::vec2(15.0, 15.0)), kind, covers);
                                ui.painter().text(egui::pos2(r.min.x + 26.0, r.center().y), egui::Align2::LEFT_CENTER, lbl, egui::FontId::new(11.0, widgets::semibold()), palette.text_primary);
                            }
                        });

                        ui.add_space(12.0);
                        let (ur, _) = ui.allocate_exact_size(egui::vec2(iw, 42.0), egui::Sense::hover());
                        ui.painter().rect_filled(ur, 12.0, egui::Color32::from_white_alpha(12));
                        ui.painter().rect_stroke(ur, 12.0, egui::Stroke::new(1.0_f32, palette.border));
                        if let Some(kind) = detected {
                            widgets::paint_platform_logo(ui, egui::Rect::from_center_size(egui::pos2(ur.min.x + 20.0, ur.center().y), egui::vec2(18.0, 18.0)), kind, covers);
                        } else {
                            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(egui::pos2(ur.min.x + 20.0, ur.center().y), egui::vec2(15.0, 15.0)), Icon::Transfer, palette.accent);
                        }
                        let paste_r = egui::Rect::from_min_max(egui::pos2(ur.max.x - 64.0, ur.min.y + 6.0), egui::pos2(ur.max.x - 6.0, ur.max.y - 6.0));
                        let edit_r = egui::Rect::from_min_max(egui::pos2(ur.min.x + 38.0, ur.min.y + 8.0), egui::pos2(paste_r.min.x - 6.0, ur.max.y - 8.0));
                        let uresp = ui.put(
                            edit_r,
                            egui::TextEdit::singleline(&mut url)
                                .hint_text(egui::RichText::new("Paste Spotify, Apple, Amazon, Deezer, TIDAL, YouTube... URL").color(palette.text_dim))
                                .text_color(palette.text_primary)
                                .font(egui::FontId::proportional(13.0))
                                .frame(false),
                        );
                        let pbtn = ui.interact(paste_r, ui.id().with("cpm_paste_btn"), egui::Sense::click());
                        ui.painter().rect_filled(paste_r, 8.0, egui::Color32::from_white_alpha(if pbtn.hovered() { 26 } else { 16 }));
                        ui.painter().text(paste_r.center(), egui::Align2::CENTER_CENTER, "Paste", egui::FontId::new(11.5, widgets::semibold()), palette.text_primary);
                        if pbtn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if let Some(clip) = uphold_core::media_bridge::read_android_clipboard() {
                                url = clip.trim().to_string();
                            } else {
                                uresp.request_focus();
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                            }
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let can_fetch = !url.trim().is_empty();
                            if widgets::pill_button(ui, ui.id().with("cpm_fetch_btn"), "Fetch Playlist", egui::vec2(138.0, 34.0), 10.0, palette.accent, egui::Color32::WHITE, egui::Color32::WHITE, true, can_fetch).clicked()
                                || (uresp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_fetch)
                            {
                                match TransferEngine::parse_url_with_artwork(url.trim()) {
                                    Ok((title, art, platform, tracks)) => {
                                        let mut s = TransferEngine::match_tracks(&title, url.trim(), platform, &tracks, library);
                                        s.playlist_artwork_url = art;
                                        status = Some(format!("Fetched {} tracks from {}!", s.total_count(), platform.label()));
                                        session = Some(s);
                                    }
                                    Err(e) => {
                                        status = Some(format!("Fetch failed: {}", e));
                                        session = None;
                                    }
                                }
                            }
                            ui.add_space(8.0);
                            if widgets::pill_button(ui, ui.id().with("cpm_file_btn"), "Choose File...", egui::vec2(126.0, 34.0), 10.0, egui::Color32::from_white_alpha(16), palette.text_primary, palette.accent, false, true).clicked() {
                                #[cfg(not(target_os = "android"))]
                                if let Some(p) = rfd::FileDialog::new().add_filter("Playlist files", &["uphold", "json", "m3u", "m3u8", "csv"]).pick_file() {
                                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("playlist.uphold");
                                    match std::fs::read_to_string(&p) {
                                        Ok(txt) => match TransferEngine::parse_playlist_file(fname, &txt, library) {
                                            Ok(s) => {
                                                status = Some(format!("Loaded {} tracks from {}!", s.total_count(), fname));
                                                session = Some(s);
                                            }
                                            Err(e) => {
                                                status = Some(format!("Import error: {}", e));
                                                session = None;
                                            }
                                        },
                                        Err(e) => status = Some(format!("Could not read file: {}", e)),
                                    }
                                }
                                #[cfg(target_os = "android")]
                                uphold_core::media_bridge::request_android_file_pick();
                            }
                        });

                        if let Some(ref msg) = status {
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new(msg).size(12.0).color(if session.is_some() { palette.accent } else { egui::Color32::from_rgb(248, 113, 113) }));
                        }

                        if let Some(ref sess) = session {
                            ui.add_space(10.0);
                            let (pr, _) = ui.allocate_exact_size(egui::vec2(iw, 128.0), egui::Sense::hover());
                            ui.painter().rect_filled(pr, 12.0, egui::Color32::from_white_alpha(10));
                            ui.painter().rect_stroke(pr, 12.0, egui::Stroke::new(1.0_f32, widgets::with_alpha(palette.accent, 110)));
                            widgets::text_fit(ui.painter(), egui::pos2(pr.min.x + 14.0, pr.min.y + 12.0), iw - 28.0, &sess.playlist_title, egui::FontId::new(15.0, widgets::bold()), palette.text_primary);
                            widgets::text_fit(ui.painter(), egui::pos2(pr.min.x + 14.0, pr.min.y + 34.0), iw - 28.0, &format!("{} · {} tracks ready", sess.platform.label(), sess.total_count()), egui::FontId::proportional(12.0), palette.accent);
                            for (i, item) in sess.items.iter().take(3).enumerate() {
                                widgets::text_fit(
                                    ui.painter(),
                                    egui::pos2(pr.min.x + 14.0, pr.min.y + 58.0 + i as f32 * 20.0),
                                    iw - 28.0,
                                    &format!("• {} — {}", item.imported.title, item.imported.artist),
                                    egui::FontId::proportional(11.5),
                                    palette.text_secondary,
                                );
                            }
                        } else if status.is_none() {
                            ui.add_space(12.0);
                            let tip_h = (inner.max.y - ui.cursor().min.y - 54.0).clamp(84.0, 148.0);
                            let (tr, _) = ui.allocate_exact_size(egui::vec2(iw, tip_h), egui::Sense::hover());
                            ui.painter().rect_filled(tr, 12.0, egui::Color32::from_white_alpha(8));
                            ui.painter().rect_stroke(tr, 12.0, egui::Stroke::new(1.0_f32, palette.border));
                            widgets::text_fit(ui.painter(), egui::pos2(tr.min.x + 14.0, tr.min.y + 14.0), iw - 28.0, "Import from any link or playlist file", egui::FontId::new(13.5, widgets::semibold()), palette.text_primary);
                            widgets::text_fit(ui.painter(), egui::pos2(tr.min.x + 14.0, tr.min.y + 38.0), iw - 28.0, "• Paste a public Spotify, Apple Music, YouTube, Deezer, or TIDAL playlist URL", egui::FontId::proportional(11.5), palette.text_secondary);
                            widgets::text_fit(ui.painter(), egui::pos2(tr.min.x + 14.0, tr.min.y + 58.0), iw - 28.0, "• Or load .uphold, .m3u, .m3u8, .csv, or .json files from your computer", egui::FontId::proportional(11.5), palette.text_secondary);
                            widgets::text_fit(ui.painter(), egui::pos2(tr.min.x + 14.0, tr.min.y + 78.0), iw - 28.0, "• Tracks are matched automatically with covers and lyrics ready", egui::FontId::proportional(11.5), palette.text_dim);
                        }

                        let rem_h = (inner.max.y - ui.cursor().min.y - 44.0).max(8.0);
                        ui.add_space(rem_h);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let ready = session.is_some();
                                if widgets::pill_button(ui, ui.id().with("cpm_imp_continue"), "Continue", egui::vec2(128.0, 38.0), 12.0, palette.accent, egui::Color32::WHITE, egui::Color32::WHITE, true, ready).clicked() {
                                    if let Some(sess) = session.take() {
                                        let tracks: Vec<Track> = sess.items.into_iter().filter(|i| i.is_confirmed).filter_map(|i| i.matched_track).collect();
                                        *on_commit_transfer = Some((sess.playlist_title, sess.playlist_artwork_url, tracks));
                                        *is_open = false;
                                    }
                                }
                                ui.add_space(8.0);
                                if widgets::pill_button(ui, ui.id().with("cpm_cancel_1"), "Cancel", egui::vec2(92.0, 38.0), 12.0, egui::Color32::from_white_alpha(14), palette.text_secondary, palette.accent, false, true).clicked() {
                                    *is_open = false;
                                }
                            });
                        });
                    }
                });
            });
        });

    ctx.data_mut(|d| {
        d.insert_temp(name_id, name);
        d.insert_temp(mode_id, mode);
        d.insert_temp(sel_id, selected);
        d.insert_temp(seed_id, seed);
        d.insert_temp(url_id, url);
        d.insert_temp(status_id, status);
        d.insert_temp(sess_id, session);
    });
}

#[cfg(target_os = "windows")]
fn sample_process_cpu_pct() -> f32 {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn to_u64(self) -> u64 {
            ((self.high as u64) << 32) | (self.low as u64)
        }
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            h_process: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    struct CpuSampleState {
        last_at: std::time::Instant,
        last_cpu_100ns: u64,
        cached_pct: f32,
        cores: f32,
    }
    static STATE: std::sync::OnceLock<std::sync::Mutex<CpuSampleState>> = std::sync::OnceLock::new();
    let cell = STATE.get_or_init(|| {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get().max(1) as f32)
            .unwrap_or(4.0);
        std::sync::Mutex::new(CpuSampleState {
            last_at: std::time::Instant::now(),
            last_cpu_100ns: 0,
            cached_pct: 0.0,
            cores,
        })
    });
    let Ok(mut st) = cell.try_lock() else {
        return 0.0;
    };
    let elapsed = st.last_at.elapsed();
    if elapsed < std::time::Duration::from_millis(300) {
        return st.cached_pct;
    }
    let mut c = FileTime::default();
    let mut e = FileTime::default();
    let mut k = FileTime::default();
    let mut u = FileTime::default();
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) } != 0;
    if ok {
        let total = k.to_u64().saturating_add(u.to_u64());
        if st.last_cpu_100ns > 0 {
            let d_cpu = total.saturating_sub(st.last_cpu_100ns) as f32;
            let d_wall_100ns = elapsed.as_secs_f32() * 10_000_000.0;
            if d_wall_100ns > 1.0 {
                st.cached_pct = ((d_cpu / (d_wall_100ns * st.cores)) * 100.0).clamp(0.0, 100.0);
            }
        }
        st.last_cpu_100ns = total;
        st.last_at = std::time::Instant::now();
    }
    st.cached_pct
}

#[cfg(not(target_os = "windows"))]
fn sample_process_cpu_pct() -> f32 {
    0.0
}

#[cfg(target_os = "windows")]
fn sample_process_gpu_pct() -> f32 {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PdhFmtCounterValueItem {
        sz_name: *mut u16,
        status: u32,
        double_value: f64,
    }
    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(data_source: *const u16, user_data: usize, query: *mut isize) -> i32;
        fn PdhAddEnglishCounterW(query: isize, full_path: *const u16, user_data: usize, counter: *mut isize) -> i32;
        fn PdhCollectQueryData(query: isize) -> i32;
        fn PdhGetFormattedCounterArrayW(
            counter: isize,
            format: u32,
            buf_size: *mut u32,
            item_count: *mut u32,
            items: *mut PdhFmtCounterValueItem,
        ) -> i32;
    }
    struct GpuSampleState {
        query: isize,
        counter: isize,
        last_at: std::time::Instant,
        cached_pct: f32,
    }
    static GPU_STATE: std::sync::OnceLock<std::sync::Mutex<GpuSampleState>> = std::sync::OnceLock::new();
    let cell = GPU_STATE.get_or_init(|| {
        let mut query: isize = 0;
        let mut counter: isize = 0;
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) == 0 && query != 0 {
                let path_str = format!("\\GPU Engine(*pid_{}_*)\\Utilization Percentage", std::process::id());
                let path_w: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
                if PdhAddEnglishCounterW(query, path_w.as_ptr(), 0, &mut counter) == 0 {
                    let _ = PdhCollectQueryData(query);
                }
            }
        }
        std::sync::Mutex::new(GpuSampleState {
            query,
            counter,
            last_at: std::time::Instant::now(),
            cached_pct: 0.0,
        })
    });
    let Ok(mut st) = cell.lock() else { return 0.0 };
    if st.query == 0 || st.counter == 0 {
        return 0.0;
    }
    let now = std::time::Instant::now();
    if now.duration_since(st.last_at) < std::time::Duration::from_millis(500) {
        return st.cached_pct;
    }
    st.last_at = now;
    unsafe {
        if PdhCollectQueryData(st.query) != 0 {
            return st.cached_pct;
        }
        let mut buf_size: u32 = 0;
        let mut count: u32 = 0;
        let _ = PdhGetFormattedCounterArrayW(st.counter, 0x0000_0200, &mut buf_size, &mut count, std::ptr::null_mut());
        if buf_size > 0 {
            let mut buf = vec![0u8; buf_size as usize];
            if PdhGetFormattedCounterArrayW(
                st.counter,
                0x0000_0200,
                &mut buf_size,
                &mut count,
                buf.as_mut_ptr() as *mut PdhFmtCounterValueItem,
            ) == 0
            {
                let items = std::slice::from_raw_parts(buf.as_ptr() as *const PdhFmtCounterValueItem, count as usize);
                let sum: f64 = items
                    .iter()
                    .filter(|it| it.status == 0 && it.double_value.is_finite())
                    .map(|it| it.double_value)
                    .sum();
                st.cached_pct = (sum as f32).clamp(0.0, 100.0);
            }
        }
    }
    st.cached_pct
}

#[cfg(not(target_os = "windows"))]
fn sample_process_gpu_pct() -> f32 {
    0.0
}

#[cfg(target_os = "windows")]
fn sample_process_ram_mb() -> Option<f32> {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmemcounters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    struct RamSampleState {
        last_at: std::time::Instant,
        cached_mb: f32,
    }
    static RAM_STATE: std::sync::OnceLock<std::sync::Mutex<RamSampleState>> = std::sync::OnceLock::new();
    let cell = RAM_STATE.get_or_init(|| {
        std::sync::Mutex::new(RamSampleState {
            last_at: std::time::Instant::now() - std::time::Duration::from_secs(1),
            cached_mb: 0.0,
        })
    });
    let Ok(mut st) = cell.try_lock() else {
        return None;
    };
    if st.last_at.elapsed() < std::time::Duration::from_millis(500) {
        return None;
    }
    let mut pmc = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        ..Default::default()
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) } != 0;
    st.last_at = std::time::Instant::now();
    if ok {
        st.cached_mb = pmc.working_set_size as f32 / (1024.0 * 1024.0);
        Some(st.cached_mb)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn sample_process_ram_mb() -> Option<f32> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let rss_pages: usize = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some((rss_pages * 4096) as f32 / (1024.0 * 1024.0))
}

#[cfg(target_os = "macos")]
fn sample_process_ram_mb() -> Option<f32> {
    #[repr(C)]
    #[derive(Default)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [u32; 2],
        system_time: [u32; 2],
        policy: i32,
        suspend_count: i32,
    }
    const MACH_TASK_BASIC_INFO: u32 = 20;
    const MACH_TASK_BASIC_INFO_COUNT: u32 =
        (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<u32>()) as u32;
    extern "C" {
        fn mach_task_self() -> u32;
        fn task_info(
            target_task: u32,
            flavor: u32,
            task_info_out: *mut MachTaskBasicInfo,
            task_info_out_cnt: *mut u32,
        ) -> i32;
    }
    let mut info = MachTaskBasicInfo::default();
    let mut count = MACH_TASK_BASIC_INFO_COUNT;
    let kr = unsafe { task_info(mach_task_self(), MACH_TASK_BASIC_INFO, &mut info, &mut count) };
    if kr == 0 {
        Some(info.resident_size as f32 / (1024.0 * 1024.0))
    } else {
        None
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn sample_process_ram_mb() -> Option<f32> {
    None
}

struct PlaybackIntervalTracker {
    instance_id: String,
    profile_id: String,
    track: Option<Track>,
    playlist: Option<(String, String)>,
    accumulated_audible_sec: f64,
    qualified_recorded: bool,
    pending_flush_sec: f64,
    pending_start_utc: chrono::DateTime<chrono::Utc>,
    last_tick_instant: std::time::Instant,
    last_pos_sec: f64,
}

impl PlaybackIntervalTracker {
    fn new() -> Self {
        Self {
            instance_id: uuid::Uuid::new_v4().to_string(),
            profile_id: "local".to_string(),
            track: None,
            playlist: None,
            accumulated_audible_sec: 0.0,
            qualified_recorded: false,
            pending_flush_sec: 0.0,
            pending_start_utc: chrono::Utc::now(),
            last_tick_instant: std::time::Instant::now(),
            last_pos_sec: 0.0,
        }
    }

    fn build_record(&self, tr: &Track, sec: f64, started: chrono::DateTime<chrono::Utc>, ended: chrono::DateTime<chrono::Utc>) -> uphold_db::encore::PlaybackIntervalRecord {
        uphold_db::encore::PlaybackIntervalRecord {
            profile_id: self.profile_id.clone(),
            instance_id: self.instance_id.clone(),
            track_id: tr.id.clone(),
            track_title: tr.title.clone(),
            artist_raw: tr.artist.clone(),
            album_id: None,
            album_title: tr.album.clone(),
            artwork_url: tr.artwork_url.clone(),
            source: tr.source.clone(),
            playlist_id: self.playlist.as_ref().map(|(id, _)| id.clone()),
            playlist_name: self.playlist.as_ref().map(|(_, n)| n.clone()),
            genre: None,
            track_duration_sec: tr.duration,
            started_at_utc: started,
            ended_at_utc: ended,
            listened_sec: sec,
        }
    }

    fn flush(&mut self, db: &uphold_db::Database) {
        if self.pending_flush_sec > 0.05 {
            if let Some(ref tr) = self.track {
                let now = chrono::Utc::now();
                let rec = self.build_record(tr, self.pending_flush_sec, self.pending_start_utc, now);
                let _ = db.record_listening_interval(&rec);
            }
            self.pending_flush_sec = 0.0;
            self.pending_start_utc = chrono::Utc::now();
        }
    }

    fn tick(
        &mut self,
        db: &uphold_db::Database,
        profile_id: &str,
        status: &uphold_audio::AudioStatus,
        playlist_source: Option<&(String, String)>,
        collect_stats: bool,
    ) {
        let now_inst = std::time::Instant::now();
        let dt_wall = now_inst.duration_since(self.last_tick_instant).as_secs_f64();
        self.last_tick_instant = now_inst;

        if !collect_stats {
            self.flush(db);
            self.track = None;
            self.accumulated_audible_sec = 0.0;
            self.qualified_recorded = false;
            return;
        }

        let cur_track = status.current_track.as_ref();
        let is_playing = status.state == uphold_audio::PlaybackState::Playing;
        let cur_pos = status.position_sec.max(0.0);

        let track_changed = match (&self.track, cur_track) {
            (None, None) => false,
            (Some(a), Some(b)) => a.id != b.id || (cur_pos + 2.0 < self.last_pos_sec && cur_pos < 2.5 && self.accumulated_audible_sec > 5.0),
            _ => true,
        };

        if track_changed || self.profile_id != profile_id {
            self.flush(db);
            self.instance_id = uuid::Uuid::new_v4().to_string();
            self.profile_id = profile_id.to_string();
            self.track = cur_track.cloned();
            self.playlist = playlist_source.cloned();
            self.accumulated_audible_sec = 0.0;
            self.qualified_recorded = false;
            self.pending_flush_sec = 0.0;
            self.pending_start_utc = chrono::Utc::now();
            self.last_pos_sec = cur_pos;
            return;
        }

        if let Some(tr) = self.track.clone() {
            let pos_jump = (cur_pos - self.last_pos_sec).abs();
            if pos_jump > 1.5 {
                self.flush(db);
                self.last_pos_sec = cur_pos;
                self.pending_start_utc = chrono::Utc::now();
                return;
            }
            if is_playing {
                let pos_delta = (cur_pos - self.last_pos_sec).max(0.0);
                if dt_wall > 0.0 && dt_wall < 1.0 && pos_delta > 0.001 {
                    let audible = dt_wall.min(pos_delta * 1.25 + 0.05);
                    if self.pending_flush_sec <= 0.001 {
                        self.pending_start_utc = chrono::Utc::now();
                    }
                    self.accumulated_audible_sec += audible;
                    self.pending_flush_sec += audible;

                    let thresh = uphold_db::encore::qualified_threshold_sec(tr.duration);
                    if !self.qualified_recorded && self.accumulated_audible_sec >= thresh {
                        self.qualified_recorded = true;
                        let now = chrono::Utc::now();
                        let rec = self.build_record(&tr, self.pending_flush_sec, self.pending_start_utc, now);
                        let _ = db.record_qualified_play(&rec, now);
                    }
                    if self.pending_flush_sec >= 10.0 {
                        self.flush(db);
                    }
                }
            } else {
                self.flush(db);
            }
            self.last_pos_sec = cur_pos;
        }
    }
}

impl Drop for UpholdApp {
    fn drop(&mut self) {
        self.interval_tracker.flush(&self.db);
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn lyric_font_sizes_stay_strictly_bounded_across_cycles() {
        let mut distinct_bits = std::collections::HashSet::new();
        for cycle in 0..12 {
            for step in 0..200 {
                let focus = (step as f32) / 199.0;
                let sz = views::fullscreen::lyric_anim_size(22.0, 12.0, focus);
                distinct_bits.insert(sz.to_bits());
                let mini_sz = views::fullscreen::quantize_font_size(
                    views::fullscreen::lyric_anim_size(13.0, 2.2, focus)
                        * (1.0 + 0.04 * (cycle as f32 % 3.0) * 0.5),
                );
                distinct_bits.insert(mini_sz.to_bits());
            }
        }
        assert!(
            distinct_bits.len() <= 40,
            "expected bounded quantized font sizes, got {}",
            distinct_bits.len()
        );
    }

    #[test]
    fn video_and_motion_resources_clear_on_mode_exit_cycles() {
        let mut mv = music_video::MusicVideoPlayer::default();
        let mut am = apple_motion::AppleMotionManager::default();
        let tmp_art = std::env::temp_dir().join("uphold_lifecycle_test_art");
        let _ = std::fs::create_dir_all(&tmp_art);
        let mut covers = covers::CoverManager::new(&tmp_art);

        for i in 0..12 {
            covers.set_hd_allowed(true);
            mv.enabled = true;
            mv.track_id = format!("track_{i}");
            mv.disable();
            assert!(!mv.enabled);
            assert!(mv.track_id.is_empty());
            assert!(mv.texture.is_none());
            assert!(mv.info.is_none());

            am.stop_all();
            apple_motion::clear_active_motion();
            covers.set_hd_allowed(false);
        }
    }
}
