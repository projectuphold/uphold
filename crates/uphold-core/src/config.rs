use crate::error::{Result, UpholdError};
use crate::models::{AudioQuality, ThemeMode};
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
    #[serde(default)]
    pub confirm_playlist_delete: bool,
    #[serde(default)]
    pub resume_on_startup: bool,
    #[serde(default)]
    pub last_track_id: String,
    #[serde(default)]
    pub settings_updated_at: String,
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
    pub animations_enabled: bool,
    pub blur_enabled: bool,
    pub compact_mode: bool,
    pub visualizer_style: String,
    #[serde(default = "default_true")]
    pub show_visualizer: bool,
    #[serde(default = "default_true")]
    pub dynamic_accent_glow: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackConfig {
    pub default_volume: f32,
    pub audio_quality: AudioQuality,
    pub gapless_playback: bool,
    pub crossfade_seconds: u32,
    pub replay_gain: bool,
    pub autoplay_recommendations: bool,
    #[serde(default)]
    pub show_remaining_time: bool,
    #[serde(default)]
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
}

impl Default for AppConfig {
    fn default() -> Self {
        let base_data = if let Ok(cwd) = std::env::current_dir() {
            cwd.join("data")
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
                confirm_playlist_delete: false,
                resume_on_startup: false,
                last_track_id: String::new(),
                settings_updated_at: String::new(),
            },
            appearance: AppearanceConfig {
                theme: ThemeMode::Liquid,
                accent_color: "#8B5CF6".to_string(),
                custom_primary: default_custom_primary(),
                custom_secondary: default_custom_secondary(),
                custom_background: default_custom_background(),
                custom_text: default_custom_text(),
                animations_enabled: true,
                blur_enabled: true,
                compact_mode: false,
                visualizer_style: "spectrum".to_string(),
                show_visualizer: true,
                dynamic_accent_glow: true,
            },
            playback: PlaybackConfig {
                default_volume: 0.85,
                audio_quality: AudioQuality::Lossless,
                gapless_playback: true,
                crossfade_seconds: 0,
                replay_gain: false,
                autoplay_recommendations: true,
                show_remaining_time: false,
                prev_restarts_after_3s: false,
                censor_bad_words: true,
                block_explicit_content: false,
                mono_audio: false,
                pause_on_mute: false,
                clear_queue_on_new_song: false,
                default_speed: 1.0,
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
            },
        }
    }
}

impl AppConfig {
    pub fn load_or_create(config_path: &Path) -> Result<Self> {
        if config_path.exists() {
            let content = std::fs::read_to_string(config_path)
                .map_err(|e| UpholdError::Io(e))?;
            let parsed: AppConfig = toml::from_str(&content)
                .map_err(|e| UpholdError::Serialization(e.to_string()))?;
            Ok(parsed)
        } else {
            let mut default_cfg = AppConfig::default();
            if let Some(parent) = config_path.parent() {
                let _ = std::fs::create_dir_all(parent);
                let base_data = parent.join("data");
                default_cfg.storage.music_dir = base_data.join("local_music");
                default_cfg.storage.cache_dir = base_data.join("audio_cache");
                default_cfg.storage.artwork_dir = base_data.join("artwork_cache");
                default_cfg.storage.database_path = base_data.join("uphold.db");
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
        std::fs::write(config_path, content)?;
        Ok(())
    }
}
