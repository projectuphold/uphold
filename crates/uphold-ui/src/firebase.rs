use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use uphold_core::config::AppConfig;
use uphold_core::models::{AudioQuality, Playlist, ThemeMode, Track};

const SETTINGS_FALLBACK_PLAYLIST_ID: &str = "_uphold_settings_v1";

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build()
}

pub const FIREBASE_PROJECT_ID: &str = "vaultdroplol";
pub const FIREBASE_API_KEY: &str = "AIzaSyDBjLsVGbkjUYZLsRcI7fwpTX3CbCsson8";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirebaseSession {
    pub uid: String,
    pub email: String,
    #[serde(default)]
    pub username: Option<String>,
    pub id_token: String,
    pub refresh_token: String,
}

#[derive(Debug, Clone)]
pub struct AiSuggestion {
    pub title: String,
    pub artist: String,
    pub reason: String,
}

pub fn load_session(path: &Path) -> Option<FirebaseSession> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_session(path: &Path, session: &FirebaseSession) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(session) {
        let _ = std::fs::write(path, json);
    }
}

pub fn clear_session(path: &Path) {
    let _ = std::fs::remove_file(path);
}

pub fn refresh_session_token(session: &mut FirebaseSession) -> Result<(), String> {
    if session.refresh_token.trim().is_empty() {
        return Err("Missing refresh token".to_string());
    }
    let url = format!(
        "https://securetoken.googleapis.com/v1/token?key={}",
        FIREBASE_API_KEY
    );
    let body = serde_json::json!({
        "grant_type": "refresh_token",
        "refresh_token": session.refresh_token
    });
    match http_agent().post(&url).send_json(body) {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            if let Some(id_tok) = v["id_token"].as_str().or_else(|| v["access_token"].as_str()) {
                if !id_tok.is_empty() {
                    session.id_token = id_tok.to_string();
                }
            }
            if let Some(ref_tok) = v["refresh_token"].as_str() {
                if !ref_tok.is_empty() {
                    session.refresh_token = ref_tok.to_string();
                }
            }
            Ok(())
        }
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            Err(format!("Token refresh failed ({}): {}", code, txt))
        }
        Err(e) => Err(format!("Network error refreshing token: {}", e)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudSettings {
    #[serde(default)]
    pub updated_at: String,
    pub user_name: String,
    pub theme: ThemeMode,
    pub accent_color: String,
    pub custom_primary: String,
    pub custom_secondary: String,
    pub custom_background: String,
    pub custom_text: String,
    pub animations_enabled: bool,
    pub blur_enabled: bool,
    pub compact_mode: bool,
    pub visualizer_style: String,
    pub show_visualizer: bool,
    pub dynamic_accent_glow: bool,
    pub default_volume: f32,
    pub audio_quality: AudioQuality,
    pub gapless_playback: bool,
    pub crossfade_seconds: u32,
    pub replay_gain: bool,
    pub autoplay_recommendations: bool,
    pub show_remaining_time: bool,
    pub prev_restarts_after_3s: bool,
    #[serde(default = "default_true_bool")]
    pub censor_bad_words: bool,
    #[serde(default)]
    pub block_explicit_content: bool,
    #[serde(default)]
    pub mono_audio: bool,
    #[serde(default)]
    pub pause_on_mute: bool,
    #[serde(default)]
    pub clear_queue_on_new_song: bool,
    #[serde(default = "default_one_f32")]
    pub default_speed: f32,
    #[serde(default)]
    pub confirm_playlist_delete: bool,
    #[serde(default)]
    pub resume_on_startup: bool,
}

fn default_true_bool() -> bool {
    true
}

fn default_one_f32() -> f32 {
    1.0
}

impl CloudSettings {
    pub fn from_config(cfg: &AppConfig) -> Self {
        let updated_at = if cfg.general.settings_updated_at.is_empty() {
            chrono::Utc::now().to_rfc3339()
        } else {
            cfg.general.settings_updated_at.clone()
        };
        Self {
            updated_at,
            user_name: cfg.general.user_name.clone(),
            theme: cfg.appearance.theme,
            accent_color: cfg.appearance.accent_color.clone(),
            custom_primary: cfg.appearance.custom_primary.clone(),
            custom_secondary: cfg.appearance.custom_secondary.clone(),
            custom_background: cfg.appearance.custom_background.clone(),
            custom_text: cfg.appearance.custom_text.clone(),
            animations_enabled: cfg.appearance.animations_enabled,
            blur_enabled: cfg.appearance.blur_enabled,
            compact_mode: cfg.appearance.compact_mode,
            visualizer_style: cfg.appearance.visualizer_style.clone(),
            show_visualizer: cfg.appearance.show_visualizer,
            dynamic_accent_glow: cfg.appearance.dynamic_accent_glow,
            default_volume: cfg.playback.default_volume,
            audio_quality: cfg.playback.audio_quality,
            gapless_playback: cfg.playback.gapless_playback,
            crossfade_seconds: cfg.playback.crossfade_seconds,
            replay_gain: cfg.playback.replay_gain,
            autoplay_recommendations: cfg.playback.autoplay_recommendations,
            show_remaining_time: cfg.playback.show_remaining_time,
            prev_restarts_after_3s: cfg.playback.prev_restarts_after_3s,
            censor_bad_words: cfg.playback.censor_bad_words,
            block_explicit_content: cfg.playback.block_explicit_content,
            mono_audio: cfg.playback.mono_audio,
            pause_on_mute: cfg.playback.pause_on_mute,
            clear_queue_on_new_song: cfg.playback.clear_queue_on_new_song,
            default_speed: cfg.playback.default_speed,
            confirm_playlist_delete: cfg.general.confirm_playlist_delete,
            resume_on_startup: cfg.general.resume_on_startup,
        }
    }

    pub fn apply_to_config(&self, cfg: &mut AppConfig) {
        if !self.user_name.trim().is_empty() {
            cfg.general.user_name = self.user_name.clone();
        }
        cfg.general.confirm_playlist_delete = self.confirm_playlist_delete;
        cfg.general.resume_on_startup = self.resume_on_startup;
        if !self.updated_at.is_empty() {
            cfg.general.settings_updated_at = self.updated_at.clone();
        }

        cfg.appearance.theme = self.theme;
        cfg.appearance.accent_color = self.accent_color.clone();
        cfg.appearance.custom_primary = self.custom_primary.clone();
        cfg.appearance.custom_secondary = self.custom_secondary.clone();
        cfg.appearance.custom_background = self.custom_background.clone();
        cfg.appearance.custom_text = self.custom_text.clone();
        cfg.appearance.animations_enabled = self.animations_enabled;
        cfg.appearance.blur_enabled = self.blur_enabled;
        cfg.appearance.compact_mode = self.compact_mode;
        cfg.appearance.visualizer_style = self.visualizer_style.clone();
        cfg.appearance.show_visualizer = self.show_visualizer;
        cfg.appearance.dynamic_accent_glow = self.dynamic_accent_glow;

        cfg.playback.default_volume = self.default_volume.clamp(0.0, 1.0);
        cfg.playback.audio_quality = self.audio_quality;
        cfg.playback.gapless_playback = self.gapless_playback;
        cfg.playback.crossfade_seconds = self.crossfade_seconds.min(12);
        cfg.playback.replay_gain = self.replay_gain;
        cfg.playback.autoplay_recommendations = self.autoplay_recommendations;
        cfg.playback.show_remaining_time = self.show_remaining_time;
        cfg.playback.prev_restarts_after_3s = self.prev_restarts_after_3s;
        cfg.playback.censor_bad_words = self.censor_bad_words;
        cfg.playback.block_explicit_content = self.block_explicit_content;
        cfg.playback.mono_audio = self.mono_audio;
        cfg.playback.pause_on_mute = self.pause_on_mute;
        cfg.playback.clear_queue_on_new_song = self.clear_queue_on_new_song;
        cfg.playback.default_speed = self.default_speed.clamp(0.5, 2.0);
    }
}

#[derive(Debug, Clone)]
pub struct FullCloudSnapshot {
    pub session: FirebaseSession,
    pub playlists: Vec<(Playlist, Vec<Track>)>,
    pub songs: Vec<Track>,
    pub settings: Option<CloudSettings>,
}

pub fn sign_in_email(email: &str, password: &str) -> Result<FirebaseSession, String> {
    let mut sess = auth_request("accounts:signInWithPassword", email, password)?;
    let _ = fetch_user_profile(&mut sess);
    Ok(sess)
}

pub fn sign_up_email(email: &str, password: &str) -> Result<FirebaseSession, String> {
    auth_request("accounts:signUp", email, password)
}

pub fn validate_username(username: &str) -> Result<String, String> {
    let clean = username.trim();
    if clean.len() < 3 || clean.len() > 32 {
        return Err("Username must be 3–32 characters.".to_string());
    }
    if !clean
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
    {
        return Err("Username can only contain letters, numbers, '.', '_', and '-'.".to_string());
    }
    Ok(clean.to_string())
}

pub fn check_username_available(username: &str) -> Result<bool, String> {
    let clean = validate_username(username)?;
    let lower = clean.to_lowercase();
    let url = format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents/usernames/{}",
        FIREBASE_PROJECT_ID, lower
    );
    match http_agent().get(&url).call() {
        Ok(_) => Ok(false),
        Err(ureq::Error::Status(404, _)) => Ok(true),
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            Err(format!("Username check failed ({}): {}", code, txt))
        }
        Err(e) => Err(format!("Network error checking username: {}", e)),
    }
}

pub fn sign_up_with_username(email: &str, password: &str, username: &str) -> Result<FirebaseSession, String> {
    let clean = validate_username(username)?;
    if !check_username_available(&clean)? {
        return Err(format!("Username '{}' is already taken.", clean));
    }
    let mut sess = sign_up_email(email, password)?;
    if let Err(e) = claim_username(&sess, &clean) {
        let _ = delete_auth_account(&sess.id_token);
        return Err(e);
    }
    sess.username = Some(clean.clone());
    let _ = sync_user_profile(&sess, &clean);
    Ok(sess)
}

pub fn claim_username(session: &FirebaseSession, username: &str) -> Result<(), String> {
    let clean = validate_username(username)?;
    let lower = clean.to_lowercase();
    let url = format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents/usernames/{}?currentDocument.exists=false",
        FIREBASE_PROJECT_ID, lower
    );
    let body = serde_json::json!({
        "fields": {
            "uid": { "stringValue": session.uid },
            "username": { "stringValue": clean },
            "usernameLower": { "stringValue": lower },
            "createdAt": { "stringValue": chrono::Utc::now().to_rfc3339() }
        }
    });
    match http_agent().patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(body)
    {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(409, _)) | Err(ureq::Error::Status(400, _)) | Err(ureq::Error::Status(403, _)) => {
            Err(format!("Username '{}' is already taken.", clean))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            Err(format!("Failed to reserve username ({}): {}", code, txt))
        }
        Err(e) => Err(format!("Network error reserving username: {}", e)),
    }
}

pub fn sync_user_profile(session: &FirebaseSession, username: &str) -> Result<(), String> {
    let url = doc_base(&session.uid);
    let body = serde_json::json!({
        "fields": {
            "displayName": { "stringValue": username },
            "username": { "stringValue": username },
            "email": { "stringValue": session.email },
            "updatedAt": { "stringValue": chrono::Utc::now().to_rfc3339() }
        }
    });
    http_agent().patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(body)
        .map(|_| ())
        .map_err(|e| format!("Firestore profile sync error: {}", e))
}

pub fn fetch_user_profile(session: &mut FirebaseSession) -> Result<(), String> {
    let url = doc_base(&session.uid);
    let resp = http_agent().get(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .call()
        .map_err(|e| format!("Firestore profile fetch error: {}", e))?;
    let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
    if let Some(un) = v["fields"]["username"]["stringValue"]
        .as_str()
        .or_else(|| v["fields"]["displayName"]["stringValue"].as_str())
    {
        if !un.is_empty() {
            session.username = Some(un.to_string());
        }
    }
    Ok(())
}

pub fn delete_username_claim(session: &FirebaseSession, username: &str) -> Result<(), String> {
    let lower = username.trim().to_lowercase();
    let url = format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents/usernames/{}",
        FIREBASE_PROJECT_ID, lower
    );
    http_agent().delete(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .call()
        .map(|_| ())
        .map_err(|e| format!("Delete username claim error: {}", e))
}

pub fn delete_auth_account(id_token: &str) -> Result<(), String> {
    let url = format!(
        "https://identitytoolkit.googleapis.com/v1/accounts:delete?key={}",
        FIREBASE_API_KEY
    );
    let body = serde_json::json!({ "idToken": id_token });
    http_agent().post(&url)
        .send_json(body)
        .map(|_| ())
        .map_err(|e| format!("Delete auth account error: {}", e))
}

fn auth_request(endpoint: &str, email: &str, password: &str) -> Result<FirebaseSession, String> {
    let url = format!(
        "https://identitytoolkit.googleapis.com/v1/{}?key={}",
        endpoint, FIREBASE_API_KEY
    );
    let body = serde_json::json!({
        "email": email.trim(),
        "password": password,
        "returnSecureToken": true
    });
    match http_agent().post(&url).send_json(body) {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            Ok(FirebaseSession {
                uid: v["localId"].as_str().unwrap_or_default().to_string(),
                email: v["email"].as_str().unwrap_or(email).to_string(),
                username: None,
                id_token: v["idToken"].as_str().unwrap_or_default().to_string(),
                refresh_token: v["refreshToken"].as_str().unwrap_or_default().to_string(),
            })
        }
        Err(ureq::Error::Status(_, resp)) => {
            let v: serde_json::Value = resp.into_json().unwrap_or_default();
            let msg = v["error"]["message"].as_str().unwrap_or("Authentication failed");
            Err(msg.replace('_', " "))
        }
        Err(e) => Err(format!("Network error: {}", e)),
    }
}

fn doc_base(uid: &str) -> String {
    format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents/users/{}",
        FIREBASE_PROJECT_ID, uid
    )
}

fn safe_doc_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn sync_song(session: &FirebaseSession, track: &Track) -> Result<(), String> {
    let mut sess = session.clone();
    if sync_song_once(&sess, track).is_ok() {
        return Ok(());
    }
    let _ = refresh_session_token(&mut sess);
    sync_song_once(&sess, track)
}

fn sync_song_once(session: &FirebaseSession, track: &Track) -> Result<(), String> {
    let url = format!("{}/songs/{}", doc_base(&session.uid), safe_doc_id(&track.id));
    let now = chrono::Utc::now().to_rfc3339();
    let rich_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": track.id },
            "title": { "stringValue": track.title },
            "artist": { "stringValue": track.artist },
            "album": { "stringValue": track.album.as_deref().unwrap_or("") },
            "duration": { "doubleValue": track.duration },
            "liked": { "booleanValue": track.liked },
            "artworkUrl": { "stringValue": track.artwork_url.as_deref().unwrap_or("") },
            "streamUrl": { "stringValue": track.stream_url.as_deref().unwrap_or("") },
            "updatedAt": { "stringValue": now }
        }
    });
    match http_agent()
        .patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(rich_body)
    {
        Ok(_) => return Ok(()),
        Err(ureq::Error::Status(403, _)) => {}
        Err(e) => return Err(format!("Firestore sync error: {}", e)),
    }

    let compat_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": track.id },
            "title": { "stringValue": track.title },
            "artist": { "stringValue": track.artist },
            "album": { "stringValue": track.album.as_deref().unwrap_or("") },
            "duration": { "doubleValue": track.duration },
            "liked": { "booleanValue": track.liked },
            "updatedAt": { "stringValue": now }
        }
    });
    http_agent()
        .patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(compat_body)
        .map(|_| ())
        .map_err(|e| format!("Firestore sync error: {}", e))
}

pub fn fetch_user_songs(session: &FirebaseSession) -> Result<Vec<Track>, String> {
    let mut out = Vec::new();
    let mut page_token: Option<String> = None;
    loop {
        let url = match &page_token {
            Some(tok) => format!("{}/songs?pageSize=300&pageToken={}", doc_base(&session.uid), tok),
            None => format!("{}/songs?pageSize=300", doc_base(&session.uid)),
        };
        let resp = match http_agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {}", session.id_token))
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => break,
            Err(e) => return Err(format!("Firestore songs fetch error: {}", e)),
        };
        let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
        if let Some(docs) = v["documents"].as_array() {
            for doc in docs {
                let f = &doc["fields"];
                let fallback_id = doc["name"]
                    .as_str()
                    .and_then(|n| n.rsplit('/').next())
                    .unwrap_or_default();
                let id = f["id"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(fallback_id)
                    .to_string();
                let title = f["title"]["stringValue"].as_str().unwrap_or_default().to_string();
                if id.is_empty() || title.is_empty() {
                    continue;
                }
                let artist = f["artist"]["stringValue"].as_str().unwrap_or("Unknown").to_string();
                let mut tr = Track::new(id, title, artist);
                tr.album = f["album"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                tr.duration = f["duration"]["doubleValue"]
                    .as_f64()
                    .or_else(|| f["duration"]["integerValue"].as_str().and_then(|s| s.parse::<f64>().ok()))
                    .unwrap_or(210.0);
                tr.liked = f["liked"]["booleanValue"].as_bool().unwrap_or(false);
                tr.artwork_url = f["artworkUrl"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                tr.stream_url = f["streamUrl"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                out.push(tr);
            }
        }
        page_token = v["nextPageToken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if page_token.is_none() {
            break;
        }
    }
    Ok(out)
}

pub fn sync_playlist(session: &FirebaseSession, pl: &Playlist, tracks: &[Track]) -> Result<(), String> {
    let mut sess = session.clone();
    if sync_playlist_once(&sess, pl, tracks).is_ok() {
        return Ok(());
    }
    let _ = refresh_session_token(&mut sess);
    sync_playlist_once(&sess, pl, tracks)
}

fn sync_playlist_once(session: &FirebaseSession, pl: &Playlist, tracks: &[Track]) -> Result<(), String> {
    let url = format!("{}/playlists/{}", doc_base(&session.uid), safe_doc_id(&pl.id));
    let track_vals: Vec<serde_json::Value> = tracks
        .iter()
        .map(|t| {
            serde_json::json!({
                "mapValue": {
                    "fields": {
                        "id": { "stringValue": t.id },
                        "title": { "stringValue": t.title },
                        "artist": { "stringValue": t.artist },
                        "album": { "stringValue": t.album.as_deref().unwrap_or("") },
                        "duration": { "doubleValue": t.duration },
                        "artworkUrl": { "stringValue": t.artwork_url.as_deref().unwrap_or("") },
                        "streamUrl": { "stringValue": t.stream_url.as_deref().unwrap_or("") }
                    }
                }
            })
        })
        .collect();

    let now = chrono::Utc::now().to_rfc3339();
    let rich_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": pl.id },
            "title": { "stringValue": pl.title },
            "description": { "stringValue": pl.description.as_deref().unwrap_or("") },
            "artworkUrl": { "stringValue": pl.artwork_url.as_deref().unwrap_or("") },
            "pinned": { "booleanValue": pl.pinned },
            "favorite": { "booleanValue": pl.favorited },
            "tracks": { "arrayValue": { "values": track_vals } },
            "updatedAt": { "stringValue": now }
        }
    });
    match http_agent()
        .patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(rich_body)
    {
        Ok(_) => return Ok(()),
        Err(ureq::Error::Status(403, _)) => {}
        Err(e) => return Err(format!("Firestore playlist sync error: {}", e)),
    }

    let compat_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": pl.id },
            "title": { "stringValue": pl.title },
            "description": { "stringValue": pl.description.as_deref().unwrap_or("") },
            "tracks": { "arrayValue": { "values": track_vals } },
            "updatedAt": { "stringValue": now }
        }
    });
    http_agent()
        .patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(compat_body)
        .map(|_| ())
        .map_err(|e| format!("Firestore playlist sync error: {}", e))
}

pub fn delete_cloud_playlist(session: &FirebaseSession, playlist_id: &str) -> Result<(), String> {
    let mut sess = session.clone();
    let url = format!("{}/playlists/{}", doc_base(&sess.uid), safe_doc_id(playlist_id));
    match http_agent()
        .delete(&url)
        .set("Authorization", &format!("Bearer {}", sess.id_token))
        .call()
    {
        Ok(_) | Err(ureq::Error::Status(404, _)) => Ok(()),
        Err(ureq::Error::Status(401, _)) | Err(ureq::Error::Status(403, _)) => {
            let _ = refresh_session_token(&mut sess);
            match http_agent()
                .delete(&url)
                .set("Authorization", &format!("Bearer {}", sess.id_token))
                .call()
            {
                Ok(_) | Err(ureq::Error::Status(404, _)) => Ok(()),
                Err(e) => Err(format!("Firestore playlist delete error: {}", e)),
            }
        }
        Err(e) => Err(format!("Firestore playlist delete error: {}", e)),
    }
}

pub fn sync_user_settings(session: &FirebaseSession, config: &AppConfig) -> Result<(), String> {
    let mut sess = session.clone();
    if sync_user_settings_once(&sess, config).is_ok() {
        return Ok(());
    }
    let _ = refresh_session_token(&mut sess);
    sync_user_settings_once(&sess, config)
}

fn sync_user_settings_once(session: &FirebaseSession, config: &AppConfig) -> Result<(), String> {
    let cloud = CloudSettings::from_config(config);
    let json_payload = serde_json::to_string(&cloud).map_err(|e| e.to_string())?;
    let now = chrono::Utc::now().to_rfc3339();

    let primary_url = format!("{}/settings/preferences", doc_base(&session.uid));
    let primary_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": "preferences" },
            "payloadJson": { "stringValue": json_payload },
            "updatedAt": { "stringValue": now }
        }
    });
    match http_agent()
        .patch(&primary_url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(primary_body)
    {
        Ok(_) => return Ok(()),
        Err(ureq::Error::Status(403, _)) => {}
        Err(e) => return Err(format!("Firestore settings sync error: {}", e)),
    }

    let fallback_url = format!(
        "{}/playlists/{}",
        doc_base(&session.uid),
        SETTINGS_FALLBACK_PLAYLIST_ID
    );
    let fallback_body = serde_json::json!({
        "fields": {
            "id": { "stringValue": SETTINGS_FALLBACK_PLAYLIST_ID },
            "title": { "stringValue": "_uphold_preferences" },
            "description": { "stringValue": json_payload },
            "tracks": { "arrayValue": { "values": [] } },
            "updatedAt": { "stringValue": now }
        }
    });
    http_agent()
        .patch(&fallback_url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(fallback_body)
        .map(|_| ())
        .map_err(|e| format!("Firestore settings fallback sync error: {}", e))
}

pub fn fetch_user_settings(session: &FirebaseSession) -> Result<Option<CloudSettings>, String> {
    let primary_url = format!("{}/settings/preferences", doc_base(&session.uid));
    match http_agent()
        .get(&primary_url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .call()
    {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            if let Some(raw) = v["fields"]["payloadJson"]["stringValue"].as_str() {
                if let Ok(parsed) = serde_json::from_str::<CloudSettings>(raw) {
                    return Ok(Some(parsed));
                }
            }
        }
        Err(ureq::Error::Status(404, _)) | Err(ureq::Error::Status(403, _)) => {}
        Err(e) => return Err(format!("Firestore settings fetch error: {}", e)),
    }

    let fallback_url = format!(
        "{}/playlists/{}",
        doc_base(&session.uid),
        SETTINGS_FALLBACK_PLAYLIST_ID
    );
    match http_agent()
        .get(&fallback_url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .call()
    {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            if let Some(raw) = v["fields"]["description"]["stringValue"].as_str() {
                if let Ok(parsed) = serde_json::from_str::<CloudSettings>(raw) {
                    return Ok(Some(parsed));
                }
            }
            Ok(None)
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(format!("Firestore settings fallback fetch error: {}", e)),
    }
}

pub fn fetch_user_playlists(session: &FirebaseSession) -> Result<Vec<(Playlist, Vec<Track>)>, String> {
    let mut out = Vec::new();
    let mut page_token: Option<String> = None;
    loop {
        let url = match &page_token {
            Some(tok) => format!("{}/playlists?pageSize=100&pageToken={}", doc_base(&session.uid), tok),
            None => format!("{}/playlists?pageSize=100", doc_base(&session.uid)),
        };
        let resp = match http_agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {}", session.id_token))
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => break,
            Err(e) => return Err(format!("Firestore fetch error: {}", e)),
        };
        let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
        if let Some(docs) = v["documents"].as_array() {
            for doc in docs {
                let f = &doc["fields"];
                let fallback_id = doc["name"]
                    .as_str()
                    .and_then(|n| n.rsplit('/').next())
                    .unwrap_or_default();
                let id = f["id"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(fallback_id)
                    .to_string();
                if id.is_empty() || id == SETTINGS_FALLBACK_PLAYLIST_ID {
                    continue;
                }
                let title = f["title"]["stringValue"].as_str().unwrap_or("Untitled").to_string();
                let desc = f["description"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let art = f["artworkUrl"]["stringValue"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let pinned = f["pinned"]["booleanValue"].as_bool().unwrap_or(false);
                let favorited = f["favorite"]["booleanValue"].as_bool().unwrap_or(false);
                let mut pl_tracks = Vec::new();
                if let Some(arr) = f["tracks"]["arrayValue"]["values"].as_array() {
                    for item in arr {
                        if let Some(raw_tid) = item["stringValue"].as_str().filter(|s| !s.is_empty()) {
                            pl_tracks.push(Track::new(
                                raw_tid.to_string(),
                                raw_tid.to_string(),
                                "Unknown".to_string(),
                            ));
                            continue;
                        }
                        let tf = &item["mapValue"]["fields"];
                        let tid = tf["id"]["stringValue"].as_str().unwrap_or_default().to_string();
                        let ttitle = tf["title"]["stringValue"].as_str().unwrap_or_default().to_string();
                        let tartist = tf["artist"]["stringValue"].as_str().unwrap_or("Unknown").to_string();
                        if ttitle.is_empty() {
                            continue;
                        }
                        let mut tr = Track::new(tid, ttitle, tartist);
                        tr.album = tf["album"]["stringValue"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        tr.duration = tf["duration"]["doubleValue"]
                            .as_f64()
                            .or_else(|| tf["duration"]["integerValue"].as_str().and_then(|s| s.parse::<f64>().ok()))
                            .unwrap_or(210.0);
                        tr.artwork_url = tf["artworkUrl"]["stringValue"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        tr.stream_url = tf["streamUrl"]["stringValue"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        pl_tracks.push(tr);
                    }
                }
                let pl = Playlist {
                    id,
                    title,
                    description: desc,
                    artwork_url: art,
                    tracks: Vec::new(),
                    pinned,
                    favorited,
                    created_at: String::new(),
                    updated_at: f["updatedAt"]["stringValue"].as_str().unwrap_or_default().to_string(),
                };
                out.push((pl, pl_tracks));
            }
        }
        page_token = v["nextPageToken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if page_token.is_none() {
            break;
        }
    }
    Ok(out)
}

pub fn fetch_full_cloud_snapshot(session: &FirebaseSession) -> Result<FullCloudSnapshot, String> {
    let mut sess = session.clone();
    let mut playlists = match fetch_user_playlists(&sess) {
        Ok(p) => p,
        Err(_) => {
            refresh_session_token(&mut sess)?;
            fetch_user_playlists(&sess)?
        }
    };
    let songs = fetch_user_songs(&sess).unwrap_or_default();
    for (_, pl_tracks) in &mut playlists {
        for tr in pl_tracks {
            if tr.title == tr.id && tr.artist == "Unknown" {
                if let Some(matched) = songs.iter().find(|s| s.id == tr.id) {
                    *tr = matched.clone();
                }
            }
        }
    }
    let settings = fetch_user_settings(&sess).ok().flatten();
    Ok(FullCloudSnapshot {
        session: sess,
        playlists,
        songs,
        settings,
    })
}

pub fn login_and_sync_all(
    session: &FirebaseSession,
    local_playlists: &[Playlist],
    local_liked: &[Track],
    local_cfg: &AppConfig,
) -> Result<FullCloudSnapshot, String> {
    let snap = fetch_full_cloud_snapshot(session)?;
    let sess = &snap.session;
    for lpl in local_playlists {
        if !snap.playlists.iter().any(|(cpl, _)| cpl.id == lpl.id) {
            let _ = sync_playlist(sess, lpl, &lpl.tracks);
        }
    }
    for lt in local_liked {
        if !snap.songs.iter().any(|cs| cs.id == lt.id) {
            let _ = sync_song(sess, lt);
        }
    }
    if snap.settings.is_none() {
        let _ = sync_user_settings(sess, local_cfg);
    }
    Ok(snap)
}

pub fn suggest_songs_ai(seed_tracks: &[Track]) -> Result<Vec<AiSuggestion>, String> {
    let seed_list: Vec<String> = seed_tracks
        .iter()
        .take(12)
        .map(|t| format!("{} - {}", t.title, t.artist))
        .collect();
    let prompt = if seed_list.is_empty() {
        "Suggest 5 atmospheric electronic, indie, or alt-pop songs. Return ONLY a JSON array of objects with keys: title, artist, reason.".to_string()
    } else {
        format!(
            "Based on these songs: {}. Suggest 5 similar songs the listener would love. Return ONLY a JSON array of objects with keys: title, artist, reason.",
            seed_list.join(", ")
        )
    };

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={}",
        FIREBASE_API_KEY
    );
    let body = serde_json::json!({
        "contents": [{ "parts": [{ "text": prompt }] }],
        "generationConfig": { "responseMimeType": "application/json" }
    });

    match http_agent().post(&url).send_json(body) {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            let text = v["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .unwrap_or("[]");
            let parsed: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
            let suggestions: Vec<AiSuggestion> = parsed
                .into_iter()
                .filter_map(|item| {
                    let title = item["title"].as_str()?.to_string();
                    let artist = item["artist"].as_str()?.to_string();
                    let reason = item["reason"].as_str().unwrap_or("Matches your rotation").to_string();
                    Some(AiSuggestion { title, artist, reason })
                })
                .collect();
            if suggestions.is_empty() {
                Err("No AI suggestions returned".into())
            } else {
                Ok(suggestions)
            }
        }
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            Err(format!("AI API ({}): {}", code, txt.chars().take(120).collect::<String>()))
        }
        Err(e) => Err(format!("Network error: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_username() {
        assert!(validate_username("ab").is_err());
        assert!(validate_username("bad name!").is_err());
        assert_eq!(validate_username("  catgirl_dev.1 ").unwrap(), "catgirl_dev.1");
    }

    #[test]
    fn test_firebase_unique_username_enforcement() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let username = format!("uphold_test_{}", ts);
        let email1 = format!("test1_{}@uphold-verify.example", ts);
        let email2 = format!("test2_{}@uphold-verify.example", ts);
        let pass = "TestPass123!";

        assert!(check_username_available(&username).expect("check availability"));

        let sess1 = sign_up_with_username(&email1, pass, &username)
            .expect("first signup with unique username should succeed");
        assert_eq!(sess1.username.as_deref(), Some(username.as_str()));

        assert!(
            !check_username_available(&username.to_uppercase()).expect("check taken uppercase"),
            "taken username should be unavailable regardless of case"
        );

        let dup = sign_up_with_username(&email2, pass, &username.to_uppercase());
        assert!(dup.is_err(), "duplicate username signup must fail");

        let sess2 = sign_up_email(&email2, pass).expect("create temp second auth user");
        let direct_claim = claim_username(&sess2, &username);
        assert!(
            direct_claim.is_err(),
            "Firestore rules must reject claiming an already-taken username"
        );

        let _ = delete_auth_account(&sess2.id_token);
        let _ = delete_username_claim(&sess1, &username);
        let _ = delete_auth_account(&sess1.id_token);
    }

    #[test]
    fn test_firebase_cloud_settings_songs_and_playlist_sync() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let email = format!("sync_{}@uphold-verify.example", ts);
        let pass = "TestPass123!";
        let mut sess = sign_up_email(&email, pass).expect("create temp sync user");

        let mut cfg = AppConfig::default();
        cfg.general.user_name = "CloudTester".to_string();
        cfg.general.settings_updated_at = chrono::Utc::now().to_rfc3339();
        cfg.playback.censor_bad_words = false;
        cfg.playback.block_explicit_content = true;
        cfg.playback.mono_audio = true;
        cfg.playback.default_speed = 1.25;
        sync_user_settings(&sess, &cfg).expect("sync user settings");

        let mut liked_track = Track::new("yt-abc123", "Test Song", "Test Artist");
        liked_track.liked = true;
        liked_track.artwork_url = Some("https://img.example/cover.jpg".to_string());
        sync_song(&sess, &liked_track).expect("sync liked song");

        let pl = Playlist {
            id: "pl-sync-1".to_string(),
            title: "Roadtrip Mix".to_string(),
            description: Some("Auto-synced".to_string()),
            artwork_url: None,
            tracks: Vec::new(),
            pinned: true,
            favorited: false,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let mut t2 = Track::new("yt-def456", "Added Track", "Second Artist");
        t2.artwork_url = Some("https://img.example/t2.jpg".to_string());
        sync_playlist(&sess, &pl, &[liked_track.clone(), t2]).expect("sync playlist with 2 tracks");

        let mut expired_sess = sess.clone();
        expired_sess.id_token = "expired.invalid.token".to_string();
        let snap = fetch_full_cloud_snapshot(&expired_sess).expect("auto refresh + fetch snapshot");
        sess = snap.session;

        assert_eq!(snap.songs.len(), 1);
        assert!(snap.songs[0].liked);
        assert_eq!(snap.playlists.len(), 1);
        assert_eq!(snap.playlists[0].0.id, "pl-sync-1");
        assert_eq!(snap.playlists[0].1.len(), 2);
        assert_eq!(
            snap.playlists[0].1[1].artwork_url.as_deref(),
            Some("https://img.example/t2.jpg")
        );

        let cloud_cfg = snap.settings.expect("cloud settings should round-trip");
        assert_eq!(cloud_cfg.user_name, "CloudTester");
        assert!(!cloud_cfg.censor_bad_words);
        assert!(cloud_cfg.block_explicit_content);
        assert!(cloud_cfg.mono_audio);
        assert!((cloud_cfg.default_speed - 1.25).abs() < 0.01);

        delete_cloud_playlist(&sess, "pl-sync-1").expect("delete cloud playlist");
        let _ = delete_cloud_playlist(&sess, SETTINGS_FALLBACK_PLAYLIST_ID);
        let _ = delete_auth_account(&sess.id_token);
    }
}
