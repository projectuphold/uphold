use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use uphold_core::models::{Playlist, Track};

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
    let url = format!("{}/songs/{}", doc_base(&session.uid), safe_doc_id(&track.id));
    let body = serde_json::json!({
        "fields": {
            "id": { "stringValue": track.id },
            "title": { "stringValue": track.title },
            "artist": { "stringValue": track.artist },
            "album": { "stringValue": track.album.as_deref().unwrap_or("") },
            "duration": { "doubleValue": track.duration },
            "liked": { "booleanValue": track.liked },
            "updatedAt": { "stringValue": chrono::Utc::now().to_rfc3339() }
        }
    });
    http_agent().patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(body)
        .map(|_| ())
        .map_err(|e| format!("Firestore sync error: {}", e))
}

pub fn sync_playlist(session: &FirebaseSession, pl: &Playlist, tracks: &[Track]) -> Result<(), String> {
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
                        "duration": { "doubleValue": t.duration }
                    }
                }
            })
        })
        .collect();

    let body = serde_json::json!({
        "fields": {
            "id": { "stringValue": pl.id },
            "title": { "stringValue": pl.title },
            "description": { "stringValue": pl.description.as_deref().unwrap_or("") },
            "tracks": { "arrayValue": { "values": track_vals } },
            "updatedAt": { "stringValue": chrono::Utc::now().to_rfc3339() }
        }
    });
    http_agent().patch(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .send_json(body)
        .map(|_| ())
        .map_err(|e| format!("Firestore playlist sync error: {}", e))
}

pub fn fetch_user_playlists(session: &FirebaseSession) -> Result<Vec<(Playlist, Vec<Track>)>, String> {
    let url = format!("{}/playlists?pageSize=100", doc_base(&session.uid));
    let resp = http_agent().get(&url)
        .set("Authorization", &format!("Bearer {}", session.id_token))
        .call()
        .map_err(|e| format!("Firestore fetch error: {}", e))?;
    let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(docs) = v["documents"].as_array() {
        for doc in docs {
            let f = &doc["fields"];
            let id = f["id"]["stringValue"].as_str().unwrap_or_default().to_string();
            let title = f["title"]["stringValue"].as_str().unwrap_or("Untitled").to_string();
            let desc = f["description"]["stringValue"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let mut pl_tracks = Vec::new();
            if let Some(arr) = f["tracks"]["arrayValue"]["values"].as_array() {
                for item in arr {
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
                    tr.duration = tf["duration"]["doubleValue"].as_f64().unwrap_or(210.0);
                    pl_tracks.push(tr);
                }
            }
            if !id.is_empty() {
                let pl = Playlist {
                    id,
                    title,
                    description: desc,
                    artwork_url: None,
                    tracks: Vec::new(),
                    pinned: false,
                    favorited: false,
                    created_at: String::new(),
                    updated_at: String::new(),
                };
                out.push((pl, pl_tracks));
            }
        }
    }
    Ok(out)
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
}
