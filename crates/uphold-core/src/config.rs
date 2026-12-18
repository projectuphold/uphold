use crate::error::{Result, UpholdError};
use crate::models::{
    AudioQuality, AudioSourceProvider, CustomBgStyle, CustomPlayerStyle, LyricColorMode,
    LyricsProvider, MetadataSourceProvider, PlayerAppearance, ReverbPreset, SavedCustomPlayer,
    SavedCustomTheme, ThemeMode,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub appearance: AppearanceConfig,
    pub playback: PlaybackConfig,
    pub storage: StorageConfig,
    pub advanced: AdvancedConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    pub user_name: String,
    pub first_run_completed: bool,
    pub check_updates: bool,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default)]
    pub last_seen_version: String,
    pub minimize_to_tray: bool,
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    #[serde(default = "default_true")]
    pub dynamic_island_enabled: bool,
    #[serde(default = "default_true")]
    pub collect_listening_stats: bool,
    #[serde(default = "default_true")]
    pub sync_listening_stats: bool,
    #[serde(default)]
    pub confirm_playlist_delete: bool,
    #[serde(default = "default_true")]
    pub resume_on_startup: bool,
    #[serde(default)]
    pub last_track_id: String,
    #[serde(default)]
    pub last_playlist_id: String,
    #[serde(default)]
    pub autoplay_local_files: bool,
    #[serde(default)]
    pub settings_updated_at: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_listen_worker_url")]
    pub listen_worker_url: String,
}

fn default_listen_worker_url() -> String {
    "https://api.upld.top".to_string()
}

fn default_language() -> String {
    "en".to_string()
}

fn default_true() -> bool {
    true
}

fn default_speed_one() -> f32 {
    1.0
}

fn default_custom_primary() -> String {
    "#8B5CF6".to_string()
}

fn default_custom_secondary() -> String {
    "#181822".to_string()
}

fn default_custom_background() -> String {
    "#0A0A0E".to_string()
}

fn default_custom_text() -> String {
    "#F4F4F6".to_string()
}

fn default_custom_surface() -> String {
    "#14141D".to_string()
}

fn default_custom_accent_2() -> String {
    "#38BDF8".to_string()
}

fn default_custom_rounding() -> f32 {
    12.0
}

fn default_custom_glass_opacity() -> f32 {
    0.78
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearanceConfig {
    pub theme: ThemeMode,
    pub accent_color: String,
    #[serde(default = "default_custom_primary")]
    pub custom_primary: String,
    #[serde(default = "default_custom_secondary")]
    pub custom_secondary: String,
    #[serde(default = "default_custom_background")]
    pub custom_background: String,
    #[serde(default = "default_custom_text")]
    pub custom_text: String,
    #[serde(default = "default_custom_surface")]
    pub custom_surface: String,
    #[serde(default = "default_custom_accent_2")]
    pub custom_accent_2: String,
    #[serde(default = "default_custom_rounding")]
    pub custom_rounding: f32,
    #[serde(default = "default_custom_glass_opacity")]
    pub custom_glass_opacity: f32,
    #[serde(default)]
    pub custom_bg_style: CustomBgStyle,
    pub animations_enabled: bool,
    pub blur_enabled: bool,
    pub compact_mode: bool,
    pub visualizer_style: String,
    #[serde(default = "default_true")]
    pub show_visualizer: bool,
    #[serde(default = "default_true")]
    pub dynamic_accent_glow: bool,
    #[serde(default)]
    pub player_appearance: PlayerAppearance,
    #[serde(default)]
    pub custom_player: CustomPlayerStyle,
    #[serde(default = "default_true")]
    pub lyric_distance_blur: bool,
    #[serde(default)]
    pub eco_mode: bool,
    #[serde(default = "default_target_fps")]
    pub target_fps: u32,
    #[serde(default)]
    pub disable_ambient_glow: bool,
    #[serde(default)]
    pub lyric_color_mode: LyricColorMode,
    #[serde(default)]
    pub simple_mode: bool,
    #[serde(default)]
    pub ram_limit_mb: u32,
    #[serde(default = "default_cpu_limit_pct")]
    pub cpu_limit_pct: u32,
    #[serde(default)]
    pub saved_custom_players: Vec<SavedCustomPlayer>,
    #[serde(default)]
    pub saved_custom_themes: Vec<SavedCustomTheme>,
    #[serde(default)]
    pub video_snippet: bool,
    #[serde(default)]
    pub custom_fullscreen_bg_path: String,
    #[serde(default = "default_true")]
    pub vsync: bool,
    #[serde(default = "default_island_fps")]
    pub island_fps: u32,
    #[serde(default = "default_gpu_limit_pct")]
    pub gpu_limit_pct: u32,
    #[serde(default)]
    pub liquid_glass_quality: LiquidGlassQuality,
    #[serde(default)]
    pub experimental_apple_motion: bool,
    #[serde(default = "default_true")]
    pub wavy_progress_bar: bool,
    #[serde(default)]
    pub liquid_glass_override: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LiquidGlassQuality {
    Low,
    #[default]
    Balanced,
    Ultra,
}

impl LiquidGlassQuality {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Balanced => 1,
            Self::Ultra => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Low,
            2 => Self::Ultra,
            _ => Self::Balanced,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Balanced => "Balanced",
            Self::Ultra => "Ultra",
        }
    }
}

fn default_island_fps() -> u32 {
    30
}

fn default_gpu_limit_pct() -> u32 {
    100
}

fn default_target_fps() -> u32 {
    60
}

fn default_cpu_limit_pct() -> u32 {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackConfig {
    pub default_volume: f32,
    pub audio_quality: AudioQuality,
    #[serde(default = "default_true")]
    pub gapless_playback: bool,
    pub crossfade_seconds: u32,
    pub replay_gain: bool,
    #[serde(default = "default_true")]
    pub autoplay_recommendations: bool,
    #[serde(default)]
    pub show_remaining_time: bool,
    #[serde(default = "default_true")]
    pub prev_restarts_after_3s: bool,
    #[serde(default = "default_true")]
    pub censor_bad_words: bool,
    #[serde(default)]
    pub block_explicit_content: bool,
    #[serde(default)]
    pub mono_audio: bool,
    #[serde(default)]
    pub pause_on_mute: bool,
    #[serde(default)]
    pub clear_queue_on_new_song: bool,
    #[serde(default = "default_speed_one")]
    pub default_speed: f32,
    #[serde(default)]
    pub reverb_preset: ReverbPreset,
    #[serde(default)]
    pub reverb_mix: f32,
    #[serde(default = "default_true")]
    pub instant_playback: bool,
    #[serde(default = "default_true")]
    pub romanize_lyrics: bool,
    #[serde(default)]
    pub lyrics_provider: LyricsProvider,
    #[serde(default)]
    pub audio_source_provider: AudioSourceProvider,
    #[serde(default)]
    pub metadata_source_provider: MetadataSourceProvider,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub music_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub artwork_dir: PathBuf,
    pub database_path: PathBuf,
    pub max_cache_gb: u32,
    pub keep_downloaded_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdvancedConfig {
    pub yt_dlp_path: String,
    pub ffmpeg_path: String,
    pub hardware_accel: bool,
    pub debug_logging: bool,
    #[serde(default)]
    pub lossless_api_url: String,
    #[serde(default)]
    pub show_fps_overlay: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let base_data = if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            PathBuf::from(local_app).join("uphold").join("data")
        } else if let Ok(exe) = std::env::current_exe() {
            exe.parent().unwrap_or_else(|| Path::new(".")).join("data")
        } else {
            PathBuf::from("data")
        };

        Self {
            general: GeneralConfig {
                user_name: "Listener".to_string(),
                first_run_completed: false,
                check_updates: true,
                auto_update: true,
                last_seen_version: String::new(),
                minimize_to_tray: true,
                notifications_enabled: true,
                discord_rpc_enabled: true,
                dynamic_island_enabled: true,
                collect_listening_stats: true,
                sync_listening_stats: true,
                confirm_playlist_delete: false,
                resume_on_startup: true,
                last_track_id: String::new(),
                last_playlist_id: String::new(),
                autoplay_local_files: false,
                settings_updated_at: String::new(),
                language: default_language(),
                listen_worker_url: default_listen_worker_url(),
            },
            appearance: AppearanceConfig {
                theme: ThemeMode::Liquid,
                accent_color: "#8B5CF6".to_string(),
                custom_primary: default_custom_primary(),
                custom_secondary: default_custom_secondary(),
                custom_background: default_custom_background(),
                custom_text: default_custom_text(),
                custom_surface: default_custom_surface(),
                custom_accent_2: default_custom_accent_2(),
                custom_rounding: default_custom_rounding(),
                custom_glass_opacity: default_custom_glass_opacity(),
                custom_bg_style: CustomBgStyle::default(),
                animations_enabled: true,
                blur_enabled: true,
                compact_mode: false,
                visualizer_style: "spectrum".to_string(),
                show_visualizer: true,
                dynamic_accent_glow: true,
                player_appearance: PlayerAppearance::Classic,
                custom_player: CustomPlayerStyle::default(),
                lyric_distance_blur: true,
                eco_mode: false,
                target_fps: 60,
                disable_ambient_glow: false,
                lyric_color_mode: LyricColorMode::Default,
                simple_mode: false,
                ram_limit_mb: 0,
                cpu_limit_pct: 100,
                saved_custom_players: Vec::new(),
                saved_custom_themes: Vec::new(),
                video_snippet: false,
                custom_fullscreen_bg_path: String::new(),
                vsync: true,
                island_fps: 30,
                gpu_limit_pct: 100,
                liquid_glass_quality: LiquidGlassQuality::Balanced,
                experimental_apple_motion: false,
                wavy_progress_bar: true,
                liquid_glass_override: None,
            },
            playback: PlaybackConfig {
                default_volume: 0.85,
                audio_quality: AudioQuality::Lossless,
                gapless_playback: true,
                crossfade_seconds: 0,
                replay_gain: false,
                autoplay_recommendations: true,
                show_remaining_time: false,
                prev_restarts_after_3s: true,
                censor_bad_words: true,
                block_explicit_content: false,
                mono_audio: false,
                pause_on_mute: false,
                clear_queue_on_new_song: false,
                default_speed: 1.0,
                reverb_preset: ReverbPreset::Off,
                reverb_mix: 0.0,
                instant_playback: true,
                romanize_lyrics: true,
                lyrics_provider: LyricsProvider::default(),
                audio_source_provider: AudioSourceProvider::default(),
                metadata_source_provider: MetadataSourceProvider::default(),
            },
            storage: StorageConfig {
                music_dir: base_data.join("local_music"),
                cache_dir: base_data.join("audio_cache"),
                artwork_dir: base_data.join("artwork_cache"),
                database_path: base_data.join("uphold.db"),
                max_cache_gb: 15,
                keep_downloaded_cache: true,
            },
            advanced: AdvancedConfig {
                yt_dlp_path: "yt-dlp".to_string(),
                ffmpeg_path: "ffmpeg".to_string(),
                hardware_accel: true,
                debug_logging: false,
                lossless_api_url: String::new(),
                show_fps_overlay: false,
            },
        }
    }
}

impl AppConfig {
    pub fn with_data_parent(mut self, parent: &Path) -> Self {
        let base_data = parent.join("data");
        self.storage.music_dir = base_data.join("local_music");
        self.storage.cache_dir = base_data.join("audio_cache");
        self.storage.artwork_dir = base_data.join("artwork_cache");
        self.storage.database_path = base_data.join("uphold.db");
        self
    }

    pub fn load_or_create(config_path: &Path) -> Result<Self> {
        if config_path.exists() {
            let raw = std::fs::read_to_string(config_path)
                .map_err(|e| UpholdError::Io(e))?;
            let content = raw.trim_start_matches('\u{FEFF}');
            match toml::from_str::<AppConfig>(content) {
                Ok(mut parsed) => {
                    let db_low = parsed.storage.database_path.to_string_lossy().to_ascii_lowercase();
                    if db_low.contains("\\windows\\system32") {
                        if let Some(parent) = config_path.parent() {
                            parsed = parsed.with_data_parent(parent);
                        }
                    }
                    Ok(parsed)
                }
                Err(e) => {
                    if !raw.trim().is_empty() {
                        let bak = config_path.with_extension("toml.bak");
                        let _ = std::fs::copy(config_path, bak);
                    }
                    Err(UpholdError::Serialization(e.to_string()))
                }
            }
        } else {
            let mut default_cfg = AppConfig::default();
            if let Some(parent) = config_path.parent() {
                let _ = std::fs::create_dir_all(parent);
                default_cfg = default_cfg.with_data_parent(parent);
            }
            default_cfg.save(config_path)?;
            Ok(default_cfg)
        }
    }

    pub fn save(&self, config_path: &Path) -> Result<()> {
        let content = toml::to_string_pretty(self)
            .map_err(|e| UpholdError::Serialization(e.to_string()))?;
        if let Some(parent) = config_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = config_path.with_extension("toml.tmp");
        std::fs::write(&tmp, content)?;
        if std::fs::rename(&tmp, config_path).is_err() {
            let _ = std::fs::copy(&tmp, config_path);
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }
}
