pub mod components;
pub mod covers;
pub mod firebase;
pub mod liquid_glass;
pub mod platform;
pub mod theme;
pub mod updater;
pub mod views;
pub mod widgets;

use eframe::egui::{self, Color32, Vec2};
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
    AudioReady { track_id: String, path: PathBuf },
    LyricsReady { track_id: String, lyrics: LyricsData },
    DownloadFailed { track_id: String, error: String },
    ArtistProfileReady(Artist),
    AlbumTracksReady(Vec<Track>),
    SearchReady {
        query: String,
        result: uphold_ytdlp::YtDlpSearchResult,
    },
    AiSuggestionsReady(Result<Vec<firebase::AiSuggestion>, String>),
    AuthReady {
        result: Result<firebase::FirebaseSession, String>,
        is_signup: bool,
        session_path: PathBuf,
    },
    CloudSyncReady {
        snapshot: Option<firebase::FullCloudSnapshot>,
        force_apply_settings: bool,
        status: String,
    },
    LocalScanReady(Vec<Track>),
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
    preloading_ids: std::collections::HashSet<String>,
    show_setup_guide: bool,
    covers: CoverManager,
    loading_progress: f32,
    loading_stage: Option<&'static str>,
    last_cover_scan: std::time::Instant,
    last_pixel_font: bool,
    last_cloud_sync: std::time::Instant,
    preload_toast: Option<(String, usize, usize, std::time::Instant)>,
    available_update: Option<(String, String, Option<String>)>,
    update_state: std::sync::Arc<std::sync::Mutex<updater::UpdateState>>,
    show_updated_modal: bool,
    show_updated_whats_new: bool,
    pending_crash_report: Option<String>,
    cache_stats: (u64, u64),
    cache_status: Option<String>,
    diagnostics_status: Option<String>,
}

impl UpholdApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config_path: PathBuf) -> Self {
        let mut config = AppConfig::load_or_create(&config_path).unwrap_or_default();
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
        let cache_stats = (
            dir_size_bytes(&config.storage.cache_dir),
            dir_size_bytes(&config.storage.artwork_dir),
        );
        let db = Database::open(&config.storage.database_path)
            .unwrap_or_else(|_| Database::in_memory().unwrap());
        let audio = AudioEngine::shared();
        uphold_core::content_filter::set_censor_enabled(config.playback.censor_bad_words);
        audio.set_crossfade_seconds(config.playback.crossfade_seconds);
        audio.set_mono_audio(config.playback.mono_audio);
        audio.set_pause_on_mute(config.playback.pause_on_mute);
        audio.set_speed(config.playback.default_speed);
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
                        !config.playback.block_explicit_content
                            || !uphold_core::content_filter::is_explicit_track(t)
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
        widgets::install_fonts_for_theme(&cc.egui_ctx, last_pixel_font);

        let mut covers = CoverManager::new(&config.storage.artwork_dir);
        covers.load_logo(&cc.egui_ctx);
        covers.prewarm_embedded_covers(&cc.egui_ctx);
        for t in recently_played.iter().take(8) {
            covers.prewarm_disk_cover_for_track(&cc.egui_ctx, t);
        }
        for t in library_tracks.iter().take(10) {
            covers.prewarm_disk_cover_for_track(&cc.egui_ctx, t);
        }
        for pl in playlists.iter().take(8) {
            covers.prewarm_disk_cover_for_playlist(&cc.egui_ctx, pl);
        }

        let (playback_tx, playback_rx) = channel();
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
        static BG_SUPERVISOR_CTX: std::sync::OnceLock<std::sync::Mutex<egui::Context>> = std::sync::OnceLock::new();
        if let Some(slot) = BG_SUPERVISOR_CTX.get() {
            if let Ok(mut guard) = slot.lock() {
                *guard = cc.egui_ctx.clone();
            }
        } else if BG_SUPERVISOR_CTX.set(std::sync::Mutex::new(cc.egui_ctx.clone())).is_ok() {
            let _flag = std::sync::Arc::clone(&bg_hidden_flag);
            let bg_audio = audio.clone();
            let bg_ytdlp_bin = resolve_bin_tool(&config.advanced.yt_dlp_path, "yt-dlp");
            let bg_cache_dir = config.storage.cache_dir.clone();
            let bg_quality = config.playback.audio_quality;
            let bg_lossless = config.advanced.lossless_api_url.clone();
            let bg_prev_3s = config.playback.prev_restarts_after_3s;
            std::thread::spawn(move || {
                let resolve_and_play = |track: &Track| {
                    bg_audio.prepare_buffering(track.clone());
                    let t_title = track.title.clone();
                    let t_artist = track.artist.clone();
                    let t_album = track.album.clone();
                    let t_dur = track.duration;
                    let t_id = track.id.clone();
                    std::thread::spawn(move || {
                        if let Some(real_lyrics) = MetadataScanner::fetch_lrclib(
                            &t_title,
                            &t_artist,
                            t_album.as_deref(),
                            Some(t_dur),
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
                    let wake_ctx = BG_SUPERVISOR_CTX.get().and_then(|s| s.lock().ok().map(|g| g.clone()));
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
                                if let Some(mut tracks) = shared_playlist_tracks(&pid) {
                                    if !tracks.is_empty() {
                                        if bg_audio.is_shuffle() && tracks.len() > 1 {
                                            bg_audio.set_queue(tracks);
                                            if let Some(first) = bg_audio.pop_next() {
                                                resolve_and_play(&first);
                                            }
                                        } else {
                                            let first = tracks.remove(0);
                                            bg_audio.set_queue(tracks);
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

        let app = Self {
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
            fullscreen_mode: FullscreenMode::Lyrics,
            pending_monitor_swap: 0,
            pending_re_fullscreen: false,
            playback_tx,
            playback_rx,
            is_mini_player: false,
            prev_mini_player: false,
            show_lyrics_drawer: false,
            show_queue_drawer: false,
            show_audio_fx: false,
            sleep_timer: SleepTimerMode::Off,
            platform: PlatformIntegration::new(cc, include_bytes!("../../../assets/brand/uphold-logo.png"), std::sync::Arc::clone(&bg_hidden_flag)),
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
            preloading_ids: std::collections::HashSet::new(),
            show_setup_guide,
            covers,
            loading_progress: 0.1,
            loading_stage: if resume_active {
                None
            } else {
                Some("Initializing UPHOLD 64-bit native engine...")
            },
            last_cover_scan: std::time::Instant::now() - std::time::Duration::from_secs(5),
            last_pixel_font,
            last_cloud_sync: std::time::Instant::now(),
            preload_toast: None,
            available_update: None,
            update_state: std::sync::Arc::new(std::sync::Mutex::new(updater::UpdateState::default())),
            show_updated_modal,
            show_updated_whats_new: false,
            pending_crash_report,
            cache_stats,
            cache_status: None,
            diagnostics_status: None,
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
        spawn_update_check(app.playback_tx.clone(), cc.egui_ctx.clone());

        app.spawn_cloud_pull(&cc.egui_ctx, "Cloud library synced.");

        app
    }

    fn apply_config_to_engine(&self) {
        uphold_core::logging::set_debug_enabled(self.config.advanced.debug_logging);
        uphold_core::content_filter::set_censor_enabled(self.config.playback.censor_bad_words);
        self.audio.set_crossfade_seconds(self.config.playback.crossfade_seconds);
        self.audio.set_mono_audio(self.config.playback.mono_audio);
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

    fn sync_settings_to_cloud(&self) {
        if let Some(sess) = self.firebase_session.clone() {
            let cfg = self.config.clone();
            std::thread::spawn(move || {
                let _ = firebase::sync_user_settings(&sess, &cfg);
            });
        }
    }

    fn refresh_data(&mut self) {
        if let Ok(tracks) = self.db.get_all_tracks() {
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

        info!("Starting playback for track: {} - {}", track.artist, track.title);
        if self.config.general.last_track_id != track.id {
            self.config.general.last_track_id = track.id.clone();
            if self.config.general.resume_on_startup {
                let _ = self.config.save(&self.config_path);
            }
        }
        let _ = self.db.record_play(&track.id);
        self.covers.ensure_track_cover(ctx, &track);

        let sample = MetadataScanner::get_sample_lyrics_for_track(&track.title, &track.artist);
        self.lyrics = sample.clone();
        update_shared_lyrics(&track.id, sample);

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
            let lossless_api_url = self.config.advanced.lossless_api_url.clone();
            let track_clone = track.clone();
            let tx = self.playback_tx.clone();
            let bg_audio = self.audio.clone();
            let ctx_c = ctx.clone();

            static CHUNK_PART_SEQ: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(1);
            let stream_seq = CHUNK_PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

            std::thread::spawn(move || {
                let (target, _) = uphold_ytdlp::track_ytdlp_target(&track_clone);

                if !cfg!(target_os = "android") {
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
                            let _ = tx.send(AsyncPlaybackMsg::ChunkedStreamReady {
                                track_id: track_clone.id,
                                stream,
                                dl_state,
                            });
                            ctx_c.request_repaint();
                            return;
                        }
                        Err(e) => {
                            log::warn!(
                                "Chunked stream start failed, falling back to full download: {}",
                                e
                            );
                        }
                    }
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
                                let _ = bg_audio.play_file(&path);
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

        let lyrics_tx = self.playback_tx.clone();
        let track_title = track.title.clone();
        let track_artist = track.artist.clone();
        let track_album = track.album.clone();
        let track_duration = track.duration;
        let track_id = track.id.clone();

        std::thread::spawn(move || {
            if let Some(real_lyrics) = MetadataScanner::fetch_lrclib(
                &track_title,
                &track_artist,
                track_album.as_deref(),
                Some(track_duration),
            ) {
                update_shared_lyrics(&track_id, real_lyrics.clone());
                let _ = lyrics_tx.send(AsyncPlaybackMsg::LyricsReady {
                    track_id,
                    lyrics: real_lyrics,
                });
            }
        });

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

fn sync_shared_catalog(library: &[Track], playlists: &[Playlist]) {
    if let Some(slot) = SHARED_MEDIA_STATE.get() {
        if let Ok(mut st) = slot.lock() {
            st.library_tracks = library.to_vec();
            st.playlists = playlists.to_vec();
        }
    }
}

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

fn compute_active_lyric_line(lyrics: &LyricsData, pos_sec: f64) -> String {
    if lyrics.lines.is_empty() {
        return String::new();
    }
    let mut active = "";
    for line in &lyrics.lines {
        if pos_sec + 0.12 >= line.time_sec {
            active = line.text.trim();
        } else {
            break;
        }
    }
    active.to_string()
}

fn push_android_bridge_from_shared(audio: &AudioEngine) {
    let status = audio.status();
    let Some(slot) = SHARED_MEDIA_STATE.get() else {
        return;
    };
    let Ok(st) = slot.lock() else {
        return;
    };
    let (title, artist, album, active_lyric, cover_path) = if let Some(ref tr) = status.current_track {
        let lyr = if st.lyrics_track_id == tr.id {
            compute_active_lyric_line(&st.lyrics, status.position_sec)
        } else {
            String::new()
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
            uphold_core::content_filter::maybe_censor(&lyr).into_owned(),
            cp,
        )
    } else {
        (
            "UPHOLD".to_string(),
            "Ready to play".to_string(),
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
            active_lyric,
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        LAST_UI_FRAME_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::Relaxed);
        let auto_next_track = self.audio.update();
        self.covers.poll_updates(ctx);

        while let Ok(msg) = self.playback_rx.try_recv() {
            match msg {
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
                        }
                    } else {
                        dl_state.cancel();
                    }
                }
                AsyncPlaybackMsg::AudioReady { track_id, path } => {
                    let cur_id = self.audio.status().current_track.as_ref().map(|t| t.id.clone());
                    if cur_id.as_deref() == Some(&track_id) {
                        info!("Async audio download ready for {}: {:?}", track_id, path);
                        let _ = self.audio.play_file_at(&path, Duration::ZERO);
                    }
                }
                AsyncPlaybackMsg::LyricsReady { track_id, lyrics } => {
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
                AsyncPlaybackMsg::SearchReady { query, mut result } => {
                    if self.search_query.trim().eq_ignore_ascii_case(query.trim()) || self.search_loading {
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
                            let liked_c: Vec<Track> =
                                self.library_tracks.iter().filter(|t| t.liked).cloned().collect();
                            let cfg_c = self.config.clone();
                            let tx = self.playback_tx.clone();
                            let ctx_c = ctx.clone();
                            let un_owned = un_label.to_string();
                            std::thread::spawn(move || {
                                for pl in &pls_c {
                                    let _ = firebase::sync_playlist(&sess_c, pl, &pl.tracks);
                                }
                                for t in &liked_c {
                                    let _ = firebase::sync_song(&sess_c, t);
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
                            let label = sess
                                .username
                                .as_deref()
                                .map(|u| format!("Signed in as @{} ({})", u, sess.email))
                                .unwrap_or_else(|| format!("Signed in as {}", sess.email));
                            self.auth_status = Some(format!("{} · Importing cloud account...", label));
                            let sess_c = sess.clone();
                            let pls_c = self.playlists.clone();
                            let liked_c: Vec<Track> =
                                self.library_tracks.iter().filter(|t| t.liked).cloned().collect();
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
                        if changed {
                            self.refresh_data();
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
                AsyncPlaybackMsg::LocalScanReady(local_files) => {
                    for t in &local_files {
                        let _ = self.db.upsert_track(t);
                    }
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
            }
        }

        if let Some(stage) = self.loading_stage {
            let dt = ctx.input(|i| i.stable_dt).clamp(0.004, 0.05);
            self.loading_progress += dt * 0.24;
            let pending = self.covers.pending_count();
            if self.loading_progress < 0.35 {
                self.loading_stage = Some("Connecting to SQLite audio database...");
            } else if self.loading_progress < 0.70 {
                self.loading_stage = Some("Warming native audio engine...");
            } else if self.loading_progress < 1.0 || (pending > 0 && self.loading_progress < 2.2) {
                self.loading_stage = Some("Preparing your space...");
            } else {
                self.loading_stage = None;
                trim_process_working_set();
            }

            render_loading_screen(ctx, self.loading_progress.clamp(0.0, 1.0), stage, self.covers.get_logo());
            ctx.request_repaint();
            return;
        }

        let palette = ThemePalette::from_config(&self.config.appearance);
        theme::apply_style(ctx, &palette);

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
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(*visible));
                    if *visible {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        platform::restore_and_focus_window();
                    }
                }
                PlatformEvent::TrayQuit => {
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
                        let mut tracks = pl.tracks.clone();
                        if !tracks.is_empty() {
                            self.selected_playlist_id = Some(pid);
                            if self.audio.is_shuffle() && tracks.len() > 1 {
                                self.audio.set_queue(tracks);
                                on_play_track = self.audio.pop_next();
                            } else {
                                let first = tracks.remove(0);
                                self.audio.set_queue(tracks);
                                on_play_track = Some(first);
                            }
                            queue_already_set = true;
                        }
                    }
                }
                uphold_core::media_bridge::MediaCommand::PlaySearchQuery(query) => {
                    if let Some(hit) = shared_search_local(&query) {
                        on_play_track = Some(hit);
                        queue_already_set = true;
                    } else {
                        let ytdlp = self.ytdlp.clone();
                        let tx = self.playback_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            if let Ok(res) = ytdlp.search(&query, 5) {
                                let _ = tx.send(AsyncPlaybackMsg::SearchReady { query, result: res });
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
        push_android_bridge_from_shared(&self.audio);

        let screen_rect = ctx.screen_rect();
        let is_minimized = ctx.input(|i| i.viewport().minimized == Some(true))
            || screen_rect.width() <= 1.0
            || screen_rect.height() <= 1.0;
        if self.hidden_to_tray || is_minimized {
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
            let cur = refreshed.current_track.as_ref();
            self.platform.sync_playback(
                cur.map(|t| t.title.as_str()),
                cur.map(|t| t.artist.as_str()),
                cur.and_then(|t| t.album.as_deref()),
                cur.and_then(|t| t.artwork_url.as_deref()),
                refreshed.position_sec,
                refreshed.duration_sec,
                refreshed.state == uphold_audio::PlaybackState::Playing,
                refreshed.state == uphold_audio::PlaybackState::Paused,
                self.config.general.discord_rpc_enabled,
            );
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if is_active_playback || self.pending_monitor_swap > 0 {
            let interval_ms = if self.is_fullscreen {
                if cfg!(target_os = "android") { 28 } else { 28 }
            } else if self.is_mini_player || self.show_lyrics_drawer {
                33
            } else if cfg!(target_os = "android") {
                45
            } else {
                50
            };
            ctx.request_repaint_after(std::time::Duration::from_millis(interval_ms));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(1000));
        }
        let cur_id = audio_status.current_track.as_ref().map(|t| t.id.as_str());
        let is_playing = audio_status.state == uphold_audio::PlaybackState::Playing;

        uphold_core::content_filter::set_censor_enabled(self.config.playback.censor_bad_words);
        let is_pixel = self.config.appearance.theme == uphold_core::models::ThemeMode::Pixel;
        if is_pixel != self.last_pixel_font {
            widgets::install_fonts_for_theme(ctx, is_pixel);
            self.last_pixel_font = is_pixel;
        }
        if self.firebase_session.is_some()
            && self.last_cloud_sync.elapsed() >= std::time::Duration::from_secs(35)
        {
            self.last_cloud_sync = std::time::Instant::now();
            self.spawn_cloud_pull(ctx, "Cloud library synced.");
        }

        let mut on_toggle_like: Option<String> = None;
        let mut on_toggle_fs = false;
        let mut on_create_playlist = false;
        let mut on_rescan_local = false;
        let mut on_select_folder = false;
        let mut on_save_config = false;
        let mut on_swap_monitor = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::M));
        let mut on_finish_setup = false;
        let mut on_commit_transfer: Option<(String, Option<String>, Vec<Track>)> = None;
        let mut on_play_queue_idx: Option<usize> = None;
        let mut on_track_action: Option<widgets::TrackAction> = None;
        let mut on_open_artist: Option<String> = None;
        let mut on_open_album: Option<Album> = None;

        if ctx.input(|i| i.viewport().close_requested()) && self.config.general.minimize_to_tray && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hidden_to_tray = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.bg_hidden_flag.store(self.hidden_to_tray, std::sync::atomic::Ordering::Relaxed);

        if self.last_cover_scan.elapsed() >= std::time::Duration::from_millis(500) {
            self.last_cover_scan = std::time::Instant::now();
            for pl in &self.playlists {
                self.covers.ensure_playlist_cover(ctx, pl);
                if let Some(first) = pl.tracks.first() {
                    self.covers.ensure_track_cover(ctx, first);
                }
                if self.current_view == NavView::Playlists
                    && (Some(&pl.id) == self.selected_playlist_id.as_ref() || self.selected_playlist_id.is_none())
                {
                    for t in &pl.tracks {
                        self.covers.ensure_track_cover(ctx, t);
                    }
                }
            }
            if let Some(ref cur) = audio_status.current_track {
                self.covers.ensure_track_cover(ctx, cur);
            }
            for t in self.recently_played.iter().take(24) {
                self.covers.ensure_track_cover(ctx, t);
            }
            for t in self.library_tracks.iter().take(60) {
                self.covers.ensure_track_cover(ctx, t);
            }
            for t in &self.search_results_tracks {
                self.covers.ensure_track_cover(ctx, t);
            }
            for a in &self.search_results_artists {
                self.covers.ensure_artist_cover(ctx, a);
            }
            for alb in &self.search_results_albums {
                self.covers.ensure_album_cover(ctx, alb);
            }
            if let Some(ref art) = self.active_artist {
                self.covers.ensure_artist_cover(ctx, art);
                for t in &art.top_tracks {
                    self.covers.ensure_track_cover(ctx, t);
                }
                for alb in &art.albums {
                    self.covers.ensure_album_cover(ctx, alb);
                }
            }
            if let Some(ref alb) = self.active_album {
                self.covers.ensure_album_cover(ctx, alb);
                for t in &alb.tracks {
                    self.covers.ensure_track_cover(ctx, t);
                }
            }
        }

        if !self.hidden_to_tray {
        if self.is_fullscreen && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.is_fullscreen = false;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K)) {
            self.is_fullscreen = false;
            self.current_view = NavView::Search;
        }

        let fs_t = ctx.animate_bool_with_time(egui::Id::new("fullscreen_open_t"), self.is_fullscreen, 0.24);
        let fs_fully_open = self.is_fullscreen && fs_t >= 0.999;

        let display_lyrics: LyricsData = if self.config.playback.block_explicit_content
            && uphold_core::content_filter::is_explicit_lyrics(&self.lyrics)
        {
            LyricsData {
                found: true,
                synced: false,
                source: "filtered".to_string(),
                plain_lyrics: String::new(),
                lines: vec![uphold_core::models::LyricLine {
                    time_sec: 0.0,
                    text: "Explicit lyrics hidden by Content Filter".to_string(),
                    words: Vec::new(),
                }],
            }
        } else {
            uphold_core::content_filter::maybe_censor_lyrics(&self.lyrics).into_owned()
        };

        if self.is_mini_player {
            if palette.is_liquid {
                widgets::paint_liquid_backdrop(
                    &ctx.layer_painter(egui::LayerId::background()),
                    ctx.screen_rect(),
                    ctx.input(|i| i.time),
                );
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.player_bg }))
                .show(ctx, |ui| {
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
            let is_mobile = ctx.screen_rect().width() < 640.0;
            if palette.is_liquid {
                let bg_painter = ctx.layer_painter(egui::LayerId::background());
                widgets::paint_liquid_backdrop(
                    &bg_painter,
                    ctx.screen_rect(),
                    ctx.input(|i| i.time),
                );
                if let Some(ref track) = audio_status.current_track {
                    let glow = self.covers.color_for_track(track);
                    widgets::radial_glow(
                        &bg_painter.with_clip_rect(ctx.screen_rect()),
                        egui::pos2(ctx.screen_rect().center().x, ctx.screen_rect().max.y - 60.0),
                        ctx.screen_rect().width().max(600.0) * 0.45,
                        widgets::with_alpha(glow, 48),
                    );
                }
            }

            if is_mobile {
                let top_pad = if cfg!(target_os = "android") { 32.0 } else { 8.0 };
                let screen = ctx.screen_rect();
                let header_target_id = egui::Id::new("mobile_hdr_target");
                let header_anim_id = egui::Id::new("mobile_hdr_anim");
                let header_time_id = egui::Id::new("mobile_hdr_time");

                let (dy, scroll_y, any_down, now, ptr_pos) = ctx.input(|i| {
                    (
                        i.pointer.delta().y,
                        i.smooth_scroll_delta.y,
                        i.pointer.any_down(),
                        i.time,
                        i.pointer.interact_pos(),
                    )
                });

                let pill_w = (screen.width() - 28.0).clamp(240.0, 460.0);
                let pill_h = 48.0;
                let shown_rect = egui::Rect::from_min_size(
                    egui::pos2(screen.center().x - pill_w * 0.5, top_pad + 6.0),
                    egui::vec2(pill_w, pill_h),
                );
                let in_header = ptr_pos.map(|p| shown_rect.expand(8.0).contains(p)).unwrap_or(false);

                let (mut target_vis, mut reveal_t) = ctx.data_mut(|d| {
                    (
                        d.get_temp::<bool>(header_target_id).unwrap_or(false),
                        d.get_temp::<f64>(header_time_id).unwrap_or(now),
                    )
                });

                if !in_header {
                    if (any_down && dy > 6.0) || scroll_y > 4.0 {
                        target_vis = true;
                        reveal_t = now;
                    } else if (any_down && dy < -6.0) || scroll_y < -4.0 {
                        target_vis = false;
                    }
                } else if any_down {
                    reveal_t = now;
                }

                if target_vis
                    && !self.show_audio_fx
                    && self.current_view != NavView::Settings
                    && self.current_view != NavView::Artists
                    && (now - reveal_t) > 5.0
                {
                    target_vis = false;
                }

                let mut anim = ctx.data_mut(|d| d.get_temp::<f32>(header_anim_id).unwrap_or(0.0));
                let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                let goal = if target_vis { 1.0 } else { 0.0 };
                if (anim - goal).abs() > 0.005 {
                    anim += (goal - anim) * (1.0 - (-14.0 * dt).exp());
                    ctx.request_repaint();
                } else {
                    anim = goal;
                }

                ctx.data_mut(|d| {
                    d.insert_temp(header_target_id, target_vis);
                    d.insert_temp(header_anim_id, anim);
                    d.insert_temp(header_time_id, reveal_t);
                });

                if anim > 0.01 {
                    let ease = 1.0 - (1.0 - anim).powi(3);
                    let y_pos = top_pad + 6.0 - (1.0 - ease) * 76.0;
                    egui::Area::new(egui::Id::new("mobile_floating_header"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(egui::pos2(screen.center().x - pill_w * 0.5, y_pos))
                        .interactable(anim > 0.25)
                        .show(ctx, |ui| {
                            ui.multiply_opacity(ease);
                            let (pill_rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, pill_h), egui::Sense::hover());

                            let btn_y = pill_rect.center().y;
                            let gear_c = egui::pos2(pill_rect.max.x - 24.0, btn_y);
                            let fx_c = egui::pos2(pill_rect.max.x - 62.0, btn_y);
                            let mic_c = egui::pos2(pill_rect.max.x - 100.0, btn_y);

                            let gear_r = egui::Rect::from_center_size(gear_c, egui::vec2(34.0, 34.0));
                            let fx_r = egui::Rect::from_center_size(fx_c, egui::vec2(34.0, 34.0));
                            let mic_r = egui::Rect::from_center_size(mic_c, egui::vec2(34.0, 34.0));

                            let sresp = ui.interact(gear_r, ui.id().with("mh_gear"), egui::Sense::click());
                            let fxresp = ui.interact(fx_r, ui.id().with("mh_fx"), egui::Sense::click());
                            let aresp = ui.interact(mic_r, ui.id().with("mh_mic"), egui::Sense::click());

                            let g_sq = crate::liquid_glass::spring_squash(ui, sresp.id, sresp.is_pointer_button_down_on(), sresp.hovered());
                            let fx_sq = crate::liquid_glass::spring_squash(ui, fxresp.id, fxresp.is_pointer_button_down_on(), fxresp.hovered());
                            let m_sq = crate::liquid_glass::spring_squash(ui, aresp.id, aresp.is_pointer_button_down_on(), aresp.hovered());

                            if palette.is_liquid {
                                let prims = [
                                    crate::liquid_glass::GlassPrim::rounded(pill_rect, 24.0),
                                    crate::liquid_glass::GlassPrim::circle(mic_c, 16.0 * (1.0 - 0.10 * m_sq)),
                                    crate::liquid_glass::GlassPrim::circle(fx_c, 16.0 * (1.0 - 0.10 * fx_sq)),
                                    crate::liquid_glass::GlassPrim::circle(gear_c, 16.0 * (1.0 - 0.10 * g_sq)),
                                ];
                                let any_hov = sresp.hovered() || fxresp.hovered() || aresp.hovered();
                                let any_prs = (g_sq.abs() + fx_sq.abs() + m_sq.abs()).clamp(0.0, 1.0);
                                crate::liquid_glass::paint_liquid_group(ui.painter(), pill_rect, &prims, 12.0, any_hov, any_prs);
                            } else {
                                widgets::glass_surface(
                                    ui.painter(),
                                    pill_rect,
                                    24.0,
                                    true,
                                    false,
                                    palette.bg_surface,
                                    palette.border_light,
                                );
                            }

                            let mut x = pill_rect.min.x + 14.0;
                            if let Some(logo) = self.covers.get_logo() {
                                let logo_rect = egui::Rect::from_center_size(egui::pos2(x + 11.0, btn_y), egui::vec2(22.0, 22.0));
                                ui.painter().image(
                                    logo.id(),
                                    logo_rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::WHITE,
                                );
                                x += 28.0;
                            }
                            ui.painter().text(
                                egui::pos2(x, btn_y),
                                egui::Align2::LEFT_CENTER,
                                "UPHOLD",
                                egui::FontId::new(15.0, widgets::bold()),
                                palette.text_primary,
                            );

                            let settings_active = self.current_view == NavView::Settings;
                            let g_scale = 1.0 - 0.12 * g_sq;
                            widgets::click_ripple(ui, sresp.id.with("rip"), gear_c, 16.0, palette.accent, sresp.clicked());
                            if settings_active || sresp.hovered() {
                                ui.painter().circle_filled(gear_c, 15.0 * g_scale, if settings_active { palette.accent } else { palette.bg_hover });
                            }
                            widgets::paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(gear_c, egui::vec2(15.0 * g_scale, 15.0 * g_scale)),
                                widgets::Icon::Gear,
                                if settings_active { egui::Color32::WHITE } else { palette.text_primary },
                            );
                            if sresp.clicked() {
                                self.current_view = NavView::Settings;
                            }

                            let fx_scale = 1.0 - 0.12 * fx_sq;
                            widgets::click_ripple(ui, fxresp.id.with("rip"), fx_c, 16.0, palette.accent, fxresp.clicked());
                            if self.show_audio_fx || fxresp.hovered() {
                                ui.painter().circle_filled(fx_c, 15.0 * fx_scale, if self.show_audio_fx { palette.accent } else { palette.bg_hover });
                            }
                            widgets::paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(fx_c, egui::vec2(15.0 * fx_scale, 15.0 * fx_scale)),
                                widgets::Icon::Sliders,
                                if self.show_audio_fx { egui::Color32::WHITE } else { palette.text_primary },
                            );
                            if fxresp.clicked() {
                                self.show_audio_fx = !self.show_audio_fx;
                            }

                            let artists_active = self.current_view == NavView::Artists || self.current_view == NavView::ArtistDetail;
                            let a_scale = 1.0 - 0.12 * m_sq;
                            widgets::click_ripple(ui, aresp.id.with("rip"), mic_c, 16.0, palette.accent, aresp.clicked());
                            if artists_active || aresp.hovered() {
                                ui.painter().circle_filled(mic_c, 15.0 * a_scale, if artists_active { palette.accent } else { palette.bg_hover });
                            }
                            widgets::paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(mic_c, egui::vec2(15.0 * a_scale, 15.0 * a_scale)),
                                widgets::Icon::Mic,
                                if artists_active { egui::Color32::WHITE } else { palette.text_primary },
                            );
                            if aresp.clicked() {
                                self.current_view = NavView::Artists;
                            }
                        });
                }

                let bottom_pad = if cfg!(target_os = "android") { 44.0 } else { 6.0 };
                egui::TopBottomPanel::bottom("mobile_nav_panel")
                    .resizable(false)
                    .exact_height(64.0 + bottom_pad)
                    .frame(egui::Frame::none().fill(palette.bg_surface).inner_margin(egui::Margin {
                        left: 6.0,
                        right: 6.0,
                        top: 6.0,
                        bottom: bottom_pad,
                    }))
                    .show(ctx, |ui| {
                        let top_line = ui.max_rect();
                        if palette.is_liquid {
                            ui.painter().line_segment(
                                [egui::pos2(top_line.min.x, top_line.min.y), egui::pos2(top_line.max.x, top_line.min.y)],
                                egui::Stroke::new(1.2_f32, egui::Color32::from_rgba_unmultiplied(185, 240, 255, 130)),
                            );
                        } else {
                            ui.painter().line_segment(
                                [egui::pos2(top_line.min.x, top_line.min.y), egui::pos2(top_line.max.x, top_line.min.y)],
                                egui::Stroke::new(1.0_f32, palette.border),
                            );
                        }
                        let nav_items = [
                            (NavView::Home, widgets::Icon::Home, "Home"),
                            (NavView::Explore, widgets::Icon::Explore, "Explore"),
                            (NavView::Search, widgets::Icon::Search, "Search"),
                            (NavView::Library, widgets::Icon::Note, "Library"),
                            (NavView::Playlists, widgets::Icon::Disc, "Playlists"),
                        ];
                        let item_w = (ui.available_width() / nav_items.len() as f32).max(56.0);
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let origin_x = ui.cursor().min.x;
                            let pill_id = egui::Id::new("mobile_nav_glass_pill_rel_x");
                            let target_pill_id = egui::Id::new("mobile_nav_glass_target_rel_x");
                            let target_rel_opt = ui.ctx().data_mut(|d| d.get_temp::<f32>(target_pill_id));
                            if let Some(target_rel) = target_rel_opt {
                                let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                                let cur_rel = ui.ctx().data_mut(|d| d.get_temp::<f32>(pill_id).unwrap_or(target_rel));
                                let next_rel = cur_rel + (target_rel - cur_rel) * (1.0 - (-16.0 * dt).exp());
                                ui.ctx().data_mut(|d| d.insert_temp(pill_id, next_rel));
                                if (target_rel - next_rel).abs() > 0.3 {
                                    ui.ctx().request_repaint();
                                }
                                let bar_cx = origin_x + next_rel + item_w * 0.5;
                                if palette.is_liquid {
                                    let pill = egui::Rect::from_center_size(
                                        egui::pos2(bar_cx, top_line.min.y + 30.0),
                                        egui::vec2((item_w - 10.0).max(46.0), 42.0),
                                    );
                                    widgets::glass_surface(
                                        ui.painter(),
                                        pill,
                                        15.0,
                                        true,
                                        true,
                                        palette.bg_hover,
                                        palette.border_light,
                                    );
                                } else {
                                    let bar = egui::Rect::from_min_max(
                                        egui::pos2(bar_cx - 18.0, top_line.min.y + 1.0),
                                        egui::pos2(bar_cx + 18.0, top_line.min.y + 4.0),
                                    );
                                    ui.painter().rect_filled(bar, 1.5, palette.accent);
                                }
                            }

                            for (view, icon, label) in nav_items {
                                let active = self.current_view == view;
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(item_w, 56.0), egui::Sense::click());
                                if active {
                                    ui.ctx().data_mut(|d| d.insert_temp(target_pill_id, r.min.x - origin_x));
                                }
                                let active_t = ui.ctx().animate_bool_with_time(resp.id.with("nav_act"), active, 0.16);
                                let press_t = ui.ctx().animate_bool_with_time(resp.id.with("nav_prs"), resp.is_pointer_button_down_on(), 0.08);
                                widgets::click_ripple(ui, resp.id.with("rip"), r.center(), 20.0, palette.accent, resp.clicked());
                                let scale = 1.0 + 0.08 * active_t - 0.12 * press_t;
                                let col = widgets::mix(palette.text_dim, palette.accent, active_t);
                                widgets::paint_icon(
                                    ui.painter(),
                                    egui::Rect::from_center_size(egui::pos2(r.center().x, r.min.y + 19.0), egui::vec2(20.0 * scale, 20.0 * scale)),
                                    icon,
                                    col,
                                );
                                ui.painter().text(
                                    egui::pos2(r.center().x, r.min.y + 42.0),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    egui::FontId::new(11.5, if active { widgets::semibold() } else { egui::FontFamily::Proportional }),
                                    col,
                                );
                                if resp.clicked() {
                                    if view == NavView::Playlists {
                                        self.selected_playlist_id = None;
                                    }
                                    self.current_view = view;
                                }
                            }
                        });
                    });

                egui::TopBottomPanel::bottom("mobile_player_panel")
                    .resizable(false)
                    .exact_height(70.0)
                    .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.player_bg }).inner_margin(egui::Margin::symmetric(if palette.is_liquid { 24.0 } else { 16.0 }, 10.0)))
                    .show(ctx, |ui| {
                        let status = self.audio.status();
                        let prog = if status.duration_sec > 0.0 {
                            (status.position_sec / status.duration_sec).clamp(0.0, 1.0) as f32
                        } else {
                            0.0
                        };
                        let panel_rect = ui.max_rect();
                        if palette.is_liquid {
                            widgets::glass_surface(
                                ui.painter(),
                                ui.clip_rect().shrink2(egui::vec2(12.0, 3.0)),
                                18.0,
                                false,
                                true,
                                palette.player_bg,
                                palette.border,
                            );
                        }
                        let (prog_x, prog_y, prog_w) = if palette.is_liquid {
                            (panel_rect.min.x + 26.0, panel_rect.max.y + 3.0, (panel_rect.width() - 52.0).max(40.0))
                        } else {
                            (ui.clip_rect().min.x, ui.clip_rect().min.y, ui.clip_rect().width())
                        };
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::pos2(prog_x, prog_y), egui::vec2(prog_w, 2.0)),
                            1.0,
                            palette.border,
                        );
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::pos2(prog_x, prog_y), egui::vec2(prog_w * prog, 2.0)),
                            1.0,
                            palette.accent,
                        );
                        ui.horizontal_centered(|ui| {
                            let info_w = (ui.available_width() - 156.0).max(100.0);
                            let (info_r, info_resp) = ui.allocate_exact_size(egui::vec2(info_w, 44.0), egui::Sense::click());
                            if let Some(ref tr) = status.current_track {
                                let art_r = egui::Rect::from_min_size(
                                    egui::pos2(info_r.min.x + 2.0, info_r.center().y - 19.0),
                                    egui::vec2(38.0, 38.0),
                                );
                                if !palette.is_apple {
                                    widgets::cover_equalizer_halo(
                                        ui.painter(),
                                        art_r,
                                        7.0,
                                        self.covers.color_for_track(tr),
                                        &status.spectrum_bands,
                                        is_playing,
                                        ui.input(|i| i.time),
                                    );
                                }
                                widgets::artwork(ui, art_r, self.covers.get_for_track(tr), 7.0, palette.bg_card);
                                let tx = art_r.max.x + 12.0;
                                let tw = (info_r.max.x - tx).max(40.0);
                                widgets::text_fit(
                                    ui.painter(),
                                    egui::pos2(tx, info_r.min.y + 4.0),
                                    tw,
                                    &tr.title,
                                    egui::FontId::new(13.5, widgets::semibold()),
                                    palette.text_primary,
                                );
                                widgets::text_fit(
                                    ui.painter(),
                                    egui::pos2(tx, info_r.min.y + 23.0),
                                    tw,
                                    &tr.artist,
                                    egui::FontId::proportional(11.5),
                                    palette.text_secondary,
                                );
                            } else {
                                ui.painter().text(
                                    egui::pos2(info_r.min.x + 2.0, info_r.min.y + 12.0),
                                    egui::Align2::LEFT_CENTER,
                                    "Nothing playing",
                                    egui::FontId::new(13.5, widgets::semibold()),
                                    palette.text_primary,
                                );
                                ui.painter().text(
                                    egui::pos2(info_r.min.x + 2.0, info_r.min.y + 29.0),
                                    egui::Align2::LEFT_CENTER,
                                    "Tap a song to start listening",
                                    egui::FontId::proportional(11.5),
                                    palette.text_secondary,
                                );
                            }
                            if info_resp.clicked() && status.current_track.is_some() {
                                self.is_fullscreen = true;
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (nr, nresp) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
                                let np = ui.ctx().animate_bool_with_time(nresp.id.with("prs"), nresp.is_pointer_button_down_on(), 0.08);
                                let ns = 1.0 - 0.14 * np;
                                widgets::click_ripple(ui, nresp.id.with("rip"), nr.center(), 16.0, palette.text_primary, nresp.clicked());
                                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(nr.center(), egui::vec2(14.0 * ns, 14.0 * ns)), widgets::Icon::Next, palette.text_primary);
                                if nresp.clicked() {
                                    on_prev_next = Some(true);
                                }

                                let (pr, presp) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::click());
                                let pp = ui.ctx().animate_bool_with_time(presp.id.with("prs"), presp.is_pointer_button_down_on(), 0.08);
                                let ps = 1.0 - 0.12 * pp;
                                widgets::click_ripple(ui, presp.id.with("rip"), pr.center(), 18.0, palette.accent, presp.clicked());
                                ui.painter().circle_filled(pr.center(), 18.0 * ps, palette.text_primary);
                                let play_icon = if status.state == uphold_audio::PlaybackState::Playing {
                                    widgets::Icon::Pause
                                } else {
                                    widgets::Icon::Play
                                };
                                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(pr.center(), egui::vec2(14.0 * ps, 14.0 * ps)), play_icon, palette.bg_base);
                                if presp.clicked() {
                                    self.audio.toggle_play();
                                }

                                let (pvr, pvresp) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
                                let pvp = ui.ctx().animate_bool_with_time(pvresp.id.with("prs"), pvresp.is_pointer_button_down_on(), 0.08);
                                let pvs = 1.0 - 0.14 * pvp;
                                widgets::click_ripple(ui, pvresp.id.with("rip"), pvr.center(), 16.0, palette.text_primary, pvresp.clicked());
                                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(pvr.center(), egui::vec2(14.0 * pvs, 14.0 * pvs)), widgets::Icon::Prev, palette.text_primary);
                                if pvresp.clicked() {
                                    on_prev_next = Some(false);
                                }

                                if let Some(ref tr) = status.current_track {
                                    let (hr, hresp) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::click());
                                    let hp = ui.ctx().animate_bool_with_time(hresp.id.with("prs"), hresp.is_pointer_button_down_on(), 0.08);
                                    let hs = 1.0 - 0.14 * hp;
                                    widgets::click_ripple(ui, hresp.id.with("rip"), hr.center(), 16.0, palette.accent, hresp.clicked());
                                    let h_icon = if tr.liked { widgets::Icon::HeartFilled } else { widgets::Icon::Heart };
                                    let h_col = if tr.liked { palette.accent } else { palette.text_secondary };
                                    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(hr.center(), egui::vec2(15.0 * hs, 15.0 * hs)), h_icon, h_col);
                                    if hresp.clicked() {
                                        on_toggle_like = Some(tr.id.clone());
                                    }
                                }
                            });
                        });
                    });
            } else {
                egui::SidePanel::left("sidebar_panel")
                    .resizable(false)
                    .exact_width(240.0)
                    .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_surface }))
                    .show(ctx, |ui| {
                        let liked_count = self.library_tracks.iter().filter(|t| t.liked).count();
                        let local_count = self.library_tracks.iter().filter(|t| t.is_local).count();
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
                } else {
                    egui::TopBottomPanel::bottom("player_panel")
                        .resizable(false)
                        .exact_height(84.0)
                        .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.player_bg }))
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

            if self.show_queue_drawer {
                egui::SidePanel::right("queue_drawer")
                    .resizable(false)
                    .exact_width(310.0)
                    .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_surface }))
                    .show(ctx, |ui| {
                        render_queue_drawer(
                            ui,
                            &mut self.audio,
                            &palette,
                            &self.covers,
                            &mut self.show_queue_drawer,
                            &mut on_play_queue_idx,
                        );
                    });
            }

            if self.show_lyrics_drawer {
                egui::SidePanel::right("lyrics_drawer")
                    .resizable(false)
                    .exact_width(320.0)
                    .frame(egui::Frame::none().fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_surface }))
                    .show(ctx, |ui| {
                        render_inline_lyrics_drawer(ui, &mut self.audio, &display_lyrics, &palette, &mut self.show_lyrics_drawer);
                    });
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(if palette.is_liquid { egui::Color32::TRANSPARENT } else { palette.bg_base })
                        .inner_margin(egui::Margin {
                            top: if is_mobile {
                                if cfg!(target_os = "android") { 42.0 } else { 8.0 }
                            } else {
                                0.0
                            },
                            ..Default::default()
                        }),
                )
                .show(ctx, |ui| {
                    let last_view_id = egui::Id::new("last_rendered_nav_view");
                    let anim_t_id = egui::Id::new("nav_view_anim_t");
                    let prev_view = ctx.data_mut(|d| d.get_temp::<NavView>(last_view_id));
                    let mut view_t = ctx.data_mut(|d| d.get_temp::<f32>(anim_t_id).unwrap_or(1.0));
                    if prev_view != Some(self.current_view) {
                        ctx.data_mut(|d| d.insert_temp(last_view_id, self.current_view));
                        if prev_view.is_some() {
                            view_t = 0.0;
                        }
                    }
                    if view_t < 1.0 {
                        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
                        view_t = (view_t + dt / 0.22).min(1.0);
                        ctx.request_repaint();
                    }
                    ctx.data_mut(|d| d.insert_temp(anim_t_id, view_t));
                    let ease = 1.0 - (1.0 - view_t).powi(3);
                    let slide_y = (1.0 - ease) * 14.0;
                    let base_rect = ui.available_rect_before_wrap();
                    let shifted_rect = base_rect.translate(egui::vec2(0.0, slide_y));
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
                            let liked_count = vis_lib.iter().filter(|t| t.liked).count();
                            render_home_view(
                                ui,
                                &palette,
                                &self.config.general.user_name,
                                liked_count,
                                &vis_rec,
                                &vis_lib,
                                &self.covers,
                                &mut on_play_track,
                                &mut on_open_album,
                                &mut on_toggle_fs,
                            );
                        }
                        NavView::Search => {
                            let mut trigger_search = false;
                            let vis_search = filter_tracks(&self.search_results_tracks, block_exp);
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
                            if trigger_search && !self.search_query.trim().is_empty() {
                                self.search_loading = true;
                                let q = self.search_query.clone();
                                let ytdlp = self.ytdlp.clone();
                                let tx = self.playback_tx.clone();
                                let ctx_clone = ctx.clone();
                                std::thread::spawn(move || {
                                    if let Ok(res) = ytdlp.search(&q, 12) {
                                        let _ = tx.send(AsyncPlaybackMsg::SearchReady { query: q, result: res });
                                        ctx_clone.request_repaint();
                                    }
                                });
                            }
                        }
                        NavView::Explore => {
                            let mut trigger_ai = false;
                            let vis_lib = filter_tracks(&self.library_tracks, block_exp);
                            render_explore_view(
                                ui,
                                &palette,
                                &vis_lib,
                                &self.covers,
                                &self.ai_suggestions,
                                self.ai_status.as_deref(),
                                &mut trigger_ai,
                                &mut on_play_track,
                                &mut on_open_album,
                            );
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
                        NavView::Library => {
                            let mut unused_f = false;
                            let mut unused_p = false;
                            let vis_lib = filter_tracks(&self.library_tracks, block_exp);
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
                        NavView::RecentlyPlayed => {
                            let mut unused_f = false;
                            let mut unused_p = false;
                            let vis_rec = filter_tracks(&self.recently_played, block_exp);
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
                            match views::playlists::render_playlists_view(
                                ui,
                                &palette,
                                &vis_playlists,
                                self.selected_playlist_id.as_deref(),
                                &self.covers,
                                cur_id,
                                is_playing,
                                &mut on_play_track,
                                &mut on_toggle_like,
                                &mut on_rescan_local,
                                &mut on_track_action,
                            ) {
                                views::playlists::PlaylistViewAction::None => {}
                                views::playlists::PlaylistViewAction::Open(pid) => {
                                    self.selected_playlist_id = Some(pid);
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
                                        let mut tracks = pl.tracks.clone();
                                        if !tracks.is_empty() {
                                            self.selected_playlist_id = Some(pid);
                                            if self.audio.is_shuffle() && tracks.len() > 1 {
                                                self.audio.set_queue(tracks);
                                                on_play_track = self.audio.pop_next();
                                            } else {
                                                let first = tracks.remove(0);
                                                self.audio.set_queue(tracks);
                                                on_play_track = Some(first);
                                            }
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
                                            let ytdlp_bin = self.config.advanced.yt_dlp_path.clone();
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
                            }
                        }
                        NavView::Artists => {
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
                        NavView::ArtistDetail => {
                            let mut go_back = false;
                            let mut play_all: Option<Vec<Track>> = None;
                            let mut shuffle_all: Option<Vec<Track>> = None;
                            if let Some(ref artist) = self.active_artist {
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
                            if let Some(mut tracks) = shuffle_all {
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
                                    let first = tracks.remove(0);
                                    self.audio.set_queue(tracks);
                                    on_play_track = Some(first);
                                    queue_already_set = true;
                                }
                            }
                        }
                        NavView::Albums => {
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
                        NavView::AlbumDetail => {
                            let mut go_back = false;
                            let mut play_all: Option<(Vec<Track>, bool)> = None;
                            if let Some(ref album) = self.active_album {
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
                            } else {
                                self.current_view = self.album_back_view;
                            }
                            if go_back {
                                self.current_view = self.album_back_view;
                            }
                            if let Some((mut tracks, shuffle)) = play_all {
                                if shuffle && tracks.len() > 1 {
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
                                    let first = tracks.remove(0);
                                    self.audio.set_queue(tracks);
                                    on_play_track = Some(first);
                                    queue_already_set = true;
                                }
                            }
                        }
                        NavView::LocalMusic => {
                            let local_tracks: Vec<Track> = self.library_tracks.iter().filter(|t| t.is_local).cloned().collect();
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
                        NavView::PlaylistTransfer => {
                            render_transfer_view(
                                ui,
                                &palette,
                                &mut self.transfer_url,
                                &mut self.transfer_session,
                                &mut self.is_transfer_fetching,
                                &mut self.transfer_status_message,
                                &self.library_tracks,
                                &mut on_commit_transfer,
                            );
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
                            match settings_action {
                                views::settings::SettingsAction::ClearAudioCache => {
                                    let freed = clear_dir_contents(&self.config.storage.cache_dir);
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
                                    let freed = clear_dir_contents(&self.config.storage.cache_dir)
                                        + clear_dir_contents(&self.config.storage.artwork_dir);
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
                                    self.pending_guest_sync = false;
                                    if let Some(sess) = self.firebase_session.clone() {
                                        self.auth_status = Some("Syncing with Firestore...".to_string());
                                        let pls = self.playlists.clone();
                                        let liked: Vec<Track> = self
                                            .library_tracks
                                            .iter()
                                            .filter(|t| t.liked)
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
                                                let _ = firebase::sync_song(&sess, t);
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
                                views::settings::AuthAction::None => {}
                            }
                        }
                    }
                    });
                });
        }

        if !self.is_mini_player && (self.is_fullscreen || fs_t > 0.01) {
            if fs_fully_open {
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
                            &mut on_toggle_like,
                            &mut on_prev_next,
                            &mut on_swap_monitor,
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
                            &mut on_toggle_like,
                            &mut on_prev_next,
                            &mut on_swap_monitor,
                        );
                    });
            }
        }

        render_audio_fx_window(
            ctx,
            &mut self.audio,
            &palette,
            &mut self.show_audio_fx,
            &mut self.sleep_timer,
        );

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
                egui::Area::new(egui::Id::new("preload_toast_area"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-18.0, 18.0))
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
            render_update_modal(
                ctx,
                &palette,
                &ver,
                &dl_url,
                notes.as_deref(),
                &mut dismiss,
            );
            if dismiss {
                self.available_update = None;
            }
        }
        }

        if let Some(action) = on_track_action {
            match action {
                widgets::TrackAction::PlayNow(tr) => on_play_track = Some(tr),
                widgets::TrackAction::PlayNext(tr) => self.audio.queue_next(tr),
                widgets::TrackAction::AddToQueue(tr) => self.audio.queue_track(tr),
                widgets::TrackAction::ToggleLike(id) => on_toggle_like = Some(id),
                widgets::TrackAction::ViewArtist(artist) => on_open_artist = Some(artist),
                widgets::TrackAction::AddToPlaylist { track, playlist_id } => {
                    let _ = self.db.upsert_track(&track);
                    let _ = self.db.add_track_to_playlist(&playlist_id, &track.id);
                    self.refresh_data();
                    self.sync_playlist_to_cloud(&playlist_id);
                }
            }
        }

        if let Some(artist_name) = on_open_artist {
            let clean_name = artist_name.split(',').next().unwrap_or(&artist_name).trim().to_string();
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
        if self.is_fullscreen != self.prev_fullscreen {
            self.prev_fullscreen = self.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.is_fullscreen));
        }

        if self.is_mini_player != self.prev_mini_player {
            self.prev_mini_player = self.is_mini_player;
            if self.is_mini_player {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(320.0, 440.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(360.0, 520.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(680.0, 480.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(1240.0, 820.0)));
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
                self.audio.set_queue(q);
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
                    && self.ytdlp.get_cached_path(&next_t.id).is_none()
                    && !self.preloading_ids.contains(&next_t.id)
                {
                    self.preloading_ids.insert(next_t.id.clone());
                    let ytdlp_bin = self.config.advanced.yt_dlp_path.clone();
                    let cache_dir = self.config.storage.cache_dir.clone();
                    let quality = self.config.playback.audio_quality;
                    let lossless_api_url = self.config.advanced.lossless_api_url.clone();
                    std::thread::spawn(move || {
                        let service = YtDlpService::new(&ytdlp_bin, &cache_dir);
                        let lossless_url = lossless_api_url.trim();
                        let lossless_opt = (!lossless_url.is_empty()).then_some(lossless_url);
                        let _ = service.download_and_cache_with_source(&next_t, quality, lossless_opt);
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
                    std::thread::spawn(move || {
                        let _ = firebase::sync_song(&sess, &t_clone);
                    });
                }
                self.refresh_data();
            }
        }

        if on_create_playlist {
            let count = self.playlists.len() + 1;
            if let Ok(created) = self.db.create_playlist(&format!("Custom Studio Playlist #{}", count), None) {
                let new_id = created.id.clone();
                self.refresh_data();
                self.sync_playlist_to_cloud(&new_id);
            }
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
                dirs_to_scan.push(PathBuf::from("/storage/emulated/0/Music"));
                dirs_to_scan.push(PathBuf::from("/storage/emulated/0/Download"));
            }
            let tx = self.playback_tx.clone();
            let ctx_c = ctx.clone();
            std::thread::spawn(move || {
                let mut found = Vec::new();
                for dir in dirs_to_scan {
                    if dir.exists() {
                        if let Ok(local_files) = MetadataScanner::scan_directory(&dir) {
                            found.extend(local_files);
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
            self.sync_settings_to_cloud();
        }

        let st = self.audio.status();
        let cur = st.current_track.as_ref();
        let plat_title = cur.map(|t| uphold_core::content_filter::maybe_censor(&t.title));
        let plat_artist = cur.map(|t| uphold_core::content_filter::maybe_censor(&t.artist));
        let plat_album = cur
            .and_then(|t| t.album.as_deref())
            .map(uphold_core::content_filter::maybe_censor);
        self.platform.sync_playback(
            plat_title.as_deref(),
            plat_artist.as_deref(),
            plat_album.as_deref(),
            cur.and_then(|t| t.artwork_url.as_deref()),
            st.position_sec,
            st.duration_sec,
            st.state == uphold_audio::PlaybackState::Playing,
            st.state == uphold_audio::PlaybackState::Paused,
            self.config.general.discord_rpc_enabled,
        );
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
    let speed = if is_playing { 1.45 } else { 0.45 };
    let t = time * speed;

    let base_bg = widgets::mix(cover_pal[0], palette.bg_base, 0.72);
    painter.rect_filled(screen_rect, 0.0, base_bg);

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
        widgets::radial_glow(&painter, c, rad, widgets::with_alpha(col, alpha));
    }

    painter.rect_filled(screen_rect, 0.0, Color32::from_black_alpha(if palette.is_liquid { 60 } else { 96 }));
    if palette.is_liquid {
        let glass_shell = screen_rect.shrink2(Vec2::new(6.0, 6.0));
        liquid_glass::paint_liquid_group(
            &painter,
            glass_shell,
            &[liquid_glass::GlassPrim::rounded(glass_shell, 20.0)],
            0.0,
            false,
            0.0,
        );
    }
    let is_light_bg = false;
    let fg_primary = if is_light_bg { Color32::from_rgb(16, 18, 24) } else { Color32::WHITE };
    let fg_secondary = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 190) } else { Color32::from_white_alpha(190) };
    let fg_dim = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 130) } else { Color32::from_white_alpha(135) };
    let track_rail = if is_light_bg { Color32::from_rgba_unmultiplied(16, 18, 24, 48) } else { Color32::from_white_alpha(48) };
    let play_icon_col = if is_light_bg { Color32::WHITE } else { Color32::from_rgb(14, 15, 20) };

    let has_lyrics = !lyrics.lines.is_empty();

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

                ui.add_space(4.0);
                let (mon_r, mon_resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::click());
                if mon_resp.hovered() {
                    ui.painter().circle_filled(mon_r.center(), 13.0, Color32::from_white_alpha(24));
                }
                widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(mon_r.center(), Vec2::new(12.0, 12.0)), widgets::Icon::Monitor, fg_secondary);
                if mon_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Move to next monitor (Ctrl+M)").clicked() {
                    *on_swap_monitor = true;
                }
            });
        });

        ui.add_space(if has_lyrics { 8.0 } else { 18.0 });

        let cover_size = if has_lyrics { 118.0_f32 } else { 196.0_f32 };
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
                    let h_col = if track.liked { tint } else { fg_dim };
                    widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(heart_r.center(), Vec2::new(15.0, 15.0)), widgets::Icon::Heart, h_col);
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
            ui.add_space(6.0);
            let lyrics_h = (screen_rect.height() - 340.0).clamp(110.0, 175.0);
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
            if (target_idx - smooth_idx).abs() > 0.002 {
                ui.ctx().request_repaint();
            }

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
                    let g = if idx == active_idx && current_pos >= line.time_sec {
                        if is_playing {
                            ui.ctx().request_repaint();
                        }
                        let next_t = lyrics.lines.get(idx + 1).map(|l| l.time_sec);
                        views::fullscreen::layout_word_synced_lyric(
                            &sp,
                            line,
                            next_t,
                            &wrapped,
                            f_id,
                            is_light_bg,
                            alpha,
                            current_pos,
                            egui::Align::LEFT,
                        )
                    } else {
                        sp.layout(wrapped, f_id, col, f32::INFINITY)
                    };
                    let g_pos = egui::pos2(lyr_rect.center().x - g.size().x * 0.5, y + ((line_h - g.size().y) * 0.5).max(0.0));
                    sp.galley(g_pos, g, col);
                }

                let click_r = egui::Rect::from_min_size(egui::pos2(lyr_rect.min.x, y), Vec2::new(lyr_rect.width(), line_h.max(20.0)));
                let l_resp = ui.interact(click_r, ui.id().with(("mini_lyr", idx)), egui::Sense::click());
                if l_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    audio.seek(line.time_sec);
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

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let total_w = 32.0 + 18.0 + 42.0 + 18.0 + 32.0;
            let lead = ((ui.available_width() - total_w) * 0.5).max(12.0);
            ui.add_space(lead);

            let y_top = ui.cursor().min.y;
            let row_left = ui.cursor().min.x;
            let prev_r = egui::Rect::from_min_size(egui::pos2(row_left, y_top + 5.0), Vec2::new(32.0, 32.0));
            let play_r = egui::Rect::from_min_size(egui::pos2(prev_r.max.x + 18.0, y_top), Vec2::new(42.0, 42.0));
            let next_r = egui::Rect::from_min_size(egui::pos2(play_r.max.x + 18.0, y_top + 5.0), Vec2::new(32.0, 32.0));

            let prev_resp = ui.interact(prev_r, ui.id().with("mini_prev"), egui::Sense::click());
            let play_resp = ui.interact(play_r, ui.id().with("mini_play"), egui::Sense::click());
            let next_resp = ui.interact(next_r, ui.id().with("mini_next"), egui::Sense::click());

            let prev_sq = liquid_glass::spring_squash(ui, prev_resp.id.with("sq"), prev_resp.is_pointer_button_down_on(), prev_resp.hovered());
            let play_sq = liquid_glass::spring_squash(ui, play_resp.id.with("sq"), play_resp.is_pointer_button_down_on(), play_resp.hovered());
            let next_sq = liquid_glass::spring_squash(ui, next_resp.id.with("sq"), next_resp.is_pointer_button_down_on(), next_resp.hovered());

            if palette.is_liquid {
                let c_prev = liquid_glass::squash_rect(prev_r, prev_sq);
                let c_play = liquid_glass::squash_rect(play_r, play_sq);
                let c_next = liquid_glass::squash_rect(next_r, next_sq);
                let grp_bounds = c_prev.union(c_play).union(c_next);
                liquid_glass::paint_liquid_group(
                    ui.painter(),
                    grp_bounds,
                    &[
                        liquid_glass::GlassPrim::circle(c_prev.center(), c_prev.width() * 0.5),
                        liquid_glass::GlassPrim::circle(c_play.center(), c_play.width() * 0.5 + 2.0),
                        liquid_glass::GlassPrim::circle(c_next.center(), c_next.width() * 0.5),
                    ],
                    14.0,
                    prev_resp.hovered() || play_resp.hovered() || next_resp.hovered(),
                    prev_sq.max(play_sq).max(next_sq).max(0.0),
                );
            }

            let prev_hov = ui.ctx().animate_bool_with_time(prev_resp.id.with("hov"), prev_resp.hovered(), 0.14);
            let prev_s = 1.0 + 0.08 * prev_hov - 0.14 * prev_sq.max(0.0);
            if !palette.is_liquid && prev_hov > 0.01 {
                ui.painter().circle_filled(prev_r.center(), 16.0 * prev_s, Color32::from_white_alpha((24.0 * prev_hov) as u8));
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
            if !palette.is_liquid && next_hov > 0.01 {
                ui.painter().circle_filled(next_r.center(), 16.0 * next_s, Color32::from_white_alpha((24.0 * next_hov) as u8));
            }
            widgets::click_ripple(ui, next_resp.id, next_r.center(), 14.0, fg_primary, next_resp.clicked());
            widgets::paint_icon(ui.painter(), egui::Rect::from_center_size(next_r.center(), Vec2::new(14.0 * next_s, 14.0 * next_s)), widgets::Icon::Next, fg_primary);
            if next_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on_prev_next = Some(true);
            }
            let bounds_min_y = prev_r.min.y.min(play_r.min.y).min(next_r.min.y);
            let bounds_max_y = prev_r.max.y.max(play_r.max.y).max(next_r.max.y);
            ui.advance_cursor_after_rect(egui::Rect::from_min_max(egui::pos2(prev_r.min.x, bounds_min_y), egui::pos2(next_r.max.x, bounds_max_y)));
        });
    });
}

#[cfg(target_os = "windows")]
fn trim_process_working_set() {
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSize(hProcess: isize, dwMinimumWorkingSetSize: usize, dwMaximumWorkingSetSize: usize) -> i32;
    }
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(target_os = "windows"))]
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
        liquid_glass::paint_liquid_group(
            ui.painter(),
            glass_rect,
            &[liquid_glass::GlassPrim::rounded(glass_rect, 20.0)],
            0.0,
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
                ui.painter().circle_filled(close_r.center(), 13.0, Color32::from_white_alpha(18));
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
            let is_playing = status.state == uphold_audio::PlaybackState::Playing;
            let is_light_bg = palette.text_primary.r() < 128;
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
                        if is_playing {
                            ui.ctx().request_repaint();
                        }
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
            ui.add_space(20.0);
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
                    egui::RichText::new("Your music. Your space.")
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
                ctx.request_repaint();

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

                        let (upd_r, upd_resp) = ui.allocate_exact_size(egui::vec2(btn_w, 38.0), egui::Sense::click());
                        let u_fb = widgets::button_feedback(ui, &upd_resp, upd_r.center(), 18.0, palette.accent);
                        let u_draw = egui::Rect::from_center_size(upd_r.center(), upd_r.size() * u_fb);
                        let u_bg = if upd_resp.hovered() {
                            widgets::mix(palette.accent, Color32::WHITE, 0.14)
                        } else {
                            palette.accent
                        };
                        ui.painter().rect_filled(u_draw, 11.0 * u_fb, u_bg);
                        ui.painter().text(
                            u_draw.center(),
                            egui::Align2::CENTER_CENTER,
                            "Update Now",
                            egui::FontId::new(13.0, widgets::semibold()),
                            Color32::WHITE,
                        );
                        if upd_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(download_url));
                            *dismiss = true;
                        }
                    });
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
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(190));
        });

    let card_w = (screen.width() - 32.0).clamp(280.0, 480.0);
    egui::Area::new(egui::Id::new("uphold_updated_card"))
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
                            egui::RichText::new("UPHOLD was updated")
                                .family(widgets::bold())
                                .size(19.0)
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::none()
                                .fill(widgets::with_alpha(palette.accent, 36))
                                .rounding(8.0)
                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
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
                            .fill(palette.bg_surface)
                            .stroke(egui::Stroke::new(1.0_f32, palette.border))
                            .rounding(12.0)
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
                            palette.bg_surface,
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
