use log::info;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use uphold_core::error::{Result, UpholdError};
use uphold_core::models::{Playlist, Track};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferPlatform {
    Spotify,
    AppleMusic,
    YouTubeMusic,
    SoundCloud,
    AmazonMusic,
    Deezer,
    Tidal,
    Bandcamp,
    Audiomack,
    Qobuz,
    CustomLink,
}

impl TransferPlatform {
    pub fn detect(url: &str) -> Self {
        let u = url.trim().to_lowercase();
        if u.contains("spotify.com") || u.starts_with("spotify:") {
            Self::Spotify
        } else if u.contains("music.apple.com") || u.contains("itunes.apple.com") || u.contains("apple.com") {
            Self::AppleMusic
        } else if u.contains("youtube.com") || u.contains("youtu.be") {
            Self::YouTubeMusic
        } else if u.contains("soundcloud.com") {
            Self::SoundCloud
        } else if u.contains("music.amazon.") || u.contains("amazon.com/music") {
            Self::AmazonMusic
        } else if u.contains("deezer.com") || u.contains("deezer.page.link") {
            Self::Deezer
        } else if u.contains("tidal.com") {
            Self::Tidal
        } else if u.contains("bandcamp.com") {
            Self::Bandcamp
        } else if u.contains("audiomack.com") {
            Self::Audiomack
        } else if u.contains("qobuz.com") {
            Self::Qobuz
        } else {
            Self::CustomLink
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::AppleMusic => "Apple Music",
            Self::YouTubeMusic => "YouTube Music",
            Self::SoundCloud => "SoundCloud",
            Self::AmazonMusic => "Amazon Music",
            Self::Deezer => "Deezer",
            Self::Tidal => "TIDAL",
            Self::Bandcamp => "Bandcamp",
            Self::Audiomack => "Audiomack",
            Self::Qobuz => "Qobuz",
            Self::CustomLink => "Universal Web Link",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedTrackEntry {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MatchConfidence {
    Exact,
    High,
    Medium,
    Unmatched,
}

impl MatchConfidence {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Exact => "Exact Match (100%)",
            Self::High => "High Match (90-99%)",
            Self::Medium => "Approximate (70-89%)",
            Self::Unmatched => "Unmatched (<70%)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferMatchItem {
    pub imported: ImportedTrackEntry,
    pub matched_track: Option<Track>,
    pub score: f32,
    pub confidence: MatchConfidence,
    pub is_confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferSession {
    pub playlist_title: String,
    pub playlist_artwork_url: Option<String>,
    pub source_url: String,
    pub platform: TransferPlatform,
    pub items: Vec<TransferMatchItem>,
}

impl TransferSession {
    pub fn total_count(&self) -> usize {
        self.items.len()
    }

    pub fn matched_count(&self) -> usize {
        self.items.iter().filter(|i| i.matched_track.is_some()).count()
    }

    pub fn confirmed_count(&self) -> usize {
        self.items.iter().filter(|i| i.is_confirmed).count()
    }
}

pub struct TransferEngine;

impl TransferEngine {
    pub fn parse_url(url: &str) -> Result<(String, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let (title, _, platform, tracks) = Self::parse_url_with_artwork(url)?;
        Ok((title, platform, tracks))
    }

    pub fn parse_url_with_artwork(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let clean_url = url.trim();
        if clean_url.is_empty() {
            return Err(UpholdError::Transfer("Please enter a playlist URL".into()));
        }

        let platform = TransferPlatform::detect(clean_url);
        info!("Parsing playlist from URL: {} (platform: {:?})", clean_url, platform);

        match platform {
            TransferPlatform::AppleMusic => Self::parse_apple_music(clean_url),
            TransferPlatform::Spotify => Self::parse_spotify(clean_url),
            TransferPlatform::Deezer => Self::parse_deezer(clean_url),
            TransferPlatform::Tidal => Self::parse_tidal(clean_url),
            TransferPlatform::AmazonMusic => Self::parse_amazon_music(clean_url),
            TransferPlatform::SoundCloud => Self::parse_soundcloud(clean_url),
            TransferPlatform::Bandcamp => Self::parse_bandcamp(clean_url),
            TransferPlatform::Qobuz => Self::parse_qobuz(clean_url),
            TransferPlatform::YouTubeMusic | TransferPlatform::Audiomack | TransferPlatform::CustomLink => {
                Self::parse_youtube(clean_url, platform)
            }
        }
    }

    fn extract_og_image(html: &str) -> Option<String> {
        let re = regex::Regex::new(r#"<meta[^>]+property=["']og:image["'][^>]+content=["']([^"']+)["']"#).ok()?;
        re.captures(html)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_string())
            .filter(|s| s.starts_with("http"))
    }

    fn extract_apple_music_web_token(html: &str) -> Option<String> {
        let js_re = regex::Regex::new(r#"(/assets/index[~-][A-Za-z0-9_~\-\.]+\.js)"#).ok()?;
        let jwt_re = regex::Regex::new(r#"eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}"#).ok()?;
        let mut seen = std::collections::HashSet::new();
        for cap in js_re.captures_iter(html) {
            let Some(path) = cap.get(1).map(|m| m.as_str()) else { continue; };
            if !seen.insert(path.to_string()) {
                continue;
            }
            let js_url = format!("https://music.apple.com{}", path);
            if let Ok((_, js_body)) = Self::http_get_text(&js_url) {
                if let Some(m) = jwt_re.find(&js_body) {
                    return Some(m.as_str().to_string());
                }
            }
        }
        None
    }

    fn fetch_apple_music_remaining_tracks(
        url: &str,
        html: &str,
        start_offset: usize,
    ) -> Vec<ImportedTrackEntry> {
        let mut extra = Vec::new();
        let sf_re = regex::Regex::new(r#"music\.apple\.com/([a-z]{2})/playlist/(?:[^/]+/)?(pl\.[A-Za-z0-9\-_]+)"#).ok();
        let (storefront, playlist_id) = if let Some(caps) = sf_re.as_ref().and_then(|r| r.captures(url)) {
            (
                caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_else(|| "us".to_string()),
                caps.get(2).map(|m| m.as_str().to_string()).unwrap_or_default(),
            )
        } else {
            let cid_re = regex::Regex::new(r#"name="apple:content_id"\s+content="(pl\.[^"]+)""#).ok();
            let cid = cid_re
                .and_then(|r| r.captures(html))
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_default();
            let sf = regex::Regex::new(r#"music\.apple\.com/([a-z]{2})/"#)
                .ok()
                .and_then(|r| r.captures(url))
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "us".to_string());
            (sf, cid)
        };

        if playlist_id.is_empty() {
            return extra;
        }
        let Some(token) = Self::extract_apple_music_web_token(html) else {
            return extra;
        };

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(10))
            .timeout_read(std::time::Duration::from_secs(15))
            .build();

        let mut next_path = Some(format!(
            "/v1/catalog/{}/playlists/{}/tracks?limit=100&offset={}",
            storefront, playlist_id, start_offset
        ));
        let mut seen_urls = std::collections::HashSet::new();

        while let Some(path) = next_path.take() {
            let req_url = if path.starts_with("http") {
                path
            } else {
                format!("https://amp-api.music.apple.com{}", path)
            };
            if !seen_urls.insert(req_url.clone()) {
                break;
            }
            let resp = agent
                .get(&req_url)
                .set("User-Agent", BROWSER_UA)
                .set("Authorization", &format!("Bearer {}", token))
                .set("Origin", "https://music.apple.com")
                .set("Referer", "https://music.apple.com/")
                .call();
            let Ok(r) = resp else { break; };
            let Ok(json) = r.into_json::<serde_json::Value>() else { break; };
            let Some(arr) = json.get("data").and_then(|d| d.as_array()) else { break; };
            if arr.is_empty() {
                break;
            }
            for item in arr {
                let Some(attrs) = item.get("attributes") else { continue; };
                let title = attrs
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if title.is_empty() {
                    continue;
                }
                let artist = attrs
                    .get("artistName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Artist")
                    .trim()
                    .to_string();
                let album = attrs
                    .get("albumName")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let duration_sec = attrs
                    .get("durationInMillis")
                    .and_then(|v| v.as_f64())
                    .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });
                extra.push(ImportedTrackEntry {
                    title,
                    artist,
                    album,
                    duration_sec,
                });
            }
            next_path = json
                .get("next")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
        }

        extra
    }

    fn parse_apple_music(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let html = ureq::get(url)
            .set(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            )
            .call()
            .map_err(|e| UpholdError::Transfer(format!("Failed to fetch Apple Music page: {}", e)))?
            .into_string()
            .map_err(|e| UpholdError::Transfer(format!("Failed to read Apple Music response: {}", e)))?;

        let re = regex::Regex::new(r#"(?s)<script[^>]*id="serialized-server-data"[^>]*>(.*?)</script>"#)
            .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let json_str = re
            .captures(&html)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .ok_or_else(|| UpholdError::Transfer("Could not find playlist data in Apple Music page".into()))?;

        let root: serde_json::Value = serde_json::from_str(json_str)
            .map_err(|e| UpholdError::Transfer(format!("Invalid Apple Music JSON: {}", e)))?;

        let mut playlist_title = String::new();
        let mut tracks = Vec::new();

        if let Some(sections) = root
            .get("data")
            .and_then(|d| d.get(0))
            .and_then(|d| d.get("data"))
            .and_then(|d| d.get("sections"))
            .and_then(|s| s.as_array())
        {
            for sec in sections {
                let kind = sec.get("itemKind").and_then(|k| k.as_str()).unwrap_or("");
                if kind == "containerDetailHeaderLockup" {
                    if let Some(t) = sec
                        .get("items")
                        .and_then(|it| it.get(0))
                        .and_then(|it| it.get("title"))
                        .and_then(|t| t.as_str())
                    {
                        playlist_title = t.trim().to_string();
                    }
                } else if kind == "trackLockup" {
                    if let Some(items) = sec.get("items").and_then(|it| it.as_array()) {
                        for item in items {
                            let title = item
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if title.is_empty() {
                                continue;
                            }
                            let artist = item
                                .get("artistName")
                                .and_then(|v| v.as_str())
                                .or_else(|| {
                                    item.get("subtitleLinks")
                                        .and_then(|l| l.get(0))
                                        .and_then(|l| l.get("title"))
                                        .and_then(|v| v.as_str())
                                })
                                .unwrap_or("Unknown Artist")
                                .trim()
                                .to_string();
                            let album = item
                                .get("tertiaryLinks")
                                .and_then(|l| l.get(0))
                                .and_then(|l| l.get("title"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty());
                            let duration_sec = item
                                .get("duration")
                                .and_then(|v| v.as_f64())
                                .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });

                            tracks.push(ImportedTrackEntry {
                                title,
                                artist,
                                album,
                                duration_sec,
                            });
                        }
                    }
                }
            }
        }

        if tracks.len() >= 100 || tracks.is_empty() {
            let more = Self::fetch_apple_music_remaining_tracks(url, &html, tracks.len());
            tracks.extend(more);
        }

        if playlist_title.is_empty() {
            let og_re = regex::Regex::new(r#"<meta\s+property="og:title"\s+content="([^"]+)""#).ok();
            playlist_title = og_re
                .and_then(|r| r.captures(&html))
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().replace(" on Apple Music", "").trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Apple Music Playlist".to_string());
        }

        if tracks.is_empty() {
            return Err(UpholdError::Transfer(
                "No tracks found in this Apple Music playlist (it may be private or unavailable)".into(),
            ));
        }

        let artwork_url = Self::extract_og_image(&html);
        Ok((playlist_title, artwork_url, TransferPlatform::AppleMusic, tracks))
    }

    fn parse_spotify(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let re_id = regex::Regex::new(r#"open\.spotify\.com/(?:intl-[^/]+/)?(playlist|album)/([A-Za-z0-9]+)"#)
            .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let caps = re_id
            .captures(url)
            .ok_or_else(|| UpholdError::Transfer("Unsupported Spotify URL (expected playlist or album link)".into()))?;
        let kind = caps.get(1).map(|m| m.as_str()).unwrap_or("playlist");
        let id = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let embed_url = format!("https://open.spotify.com/embed/{}/{}", kind, id);

        let html = ureq::get(&embed_url)
            .set(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            )
            .call()
            .map_err(|e| UpholdError::Transfer(format!("Failed to fetch Spotify embed: {}", e)))?
            .into_string()
            .map_err(|e| UpholdError::Transfer(format!("Failed to read Spotify response: {}", e)))?;

        let re_next = regex::Regex::new(r#"(?s)<script\s+id="__NEXT_DATA__"\s+type="application/json">(.*?)</script>"#)
            .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let json_str = re_next
            .captures(&html)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .ok_or_else(|| UpholdError::Transfer("Could not find track data in Spotify playlist".into()))?;

        let root: serde_json::Value = serde_json::from_str(json_str)
            .map_err(|e| UpholdError::Transfer(format!("Invalid Spotify JSON: {}", e)))?;

        let entity = root
            .get("props")
            .and_then(|p| p.get("pageProps"))
            .and_then(|p| p.get("state"))
            .and_then(|s| s.get("data"))
            .and_then(|d| d.get("entity"))
            .ok_or_else(|| UpholdError::Transfer("Missing Spotify entity payload".into()))?;

        let playlist_title = entity
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Spotify Playlist")
            .trim()
            .to_string();

        let mut tracks = Vec::new();
        if kind == "playlist" {
            if let Some(token) = root
                .get("props")
                .and_then(|p| p.get("pageProps"))
                .and_then(|p| p.get("state"))
                .and_then(|s| s.get("settings"))
                .and_then(|s| s.get("session"))
                .and_then(|s| s.get("accessToken"))
                .and_then(|t| t.as_str())
                .filter(|t| !t.is_empty())
            {
                let mut offset: usize = 0;
                let limit: usize = 100;
                let mut total_count: Option<usize> = None;
                let mut seen_offsets = std::collections::HashSet::new();
                let exts = r#"{"persistedQuery":{"version":1,"sha256Hash":"b39f62e9b566aa849b1780927de1450f47e02c54abf1e66e513f96e849591e41"}}"#;

                while seen_offsets.insert(offset) {
                    let vars = format!(
                        r#"{{"uri":"spotify:playlist:{}","offset":{},"limit":{},"enableWatchFeedEntrypoint":false}}"#,
                        id, offset, limit
                    );
                    let resp = ureq::get("https://api-partner.spotify.com/pathfinder/v1/query")
                        .query("operationName", "fetchPlaylist")
                        .query("variables", &vars)
                        .query("extensions", exts)
                        .set("Authorization", &format!("Bearer {}", token))
                        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
                        .set("app-platform", "WebPlayer")
                        .call();

                    let Ok(r) = resp else { break; };
                    let Ok(json) = r.into_json::<serde_json::Value>() else { break; };
                    let Some(content) = json
                        .get("data")
                        .and_then(|d| d.get("playlistV2"))
                        .and_then(|p| p.get("content"))
                    else {
                        break;
                    };

                    if total_count.is_none() {
                        total_count = content.get("totalCount").and_then(|v| v.as_u64()).map(|n| n as usize);
                    }

                    let Some(items) = content.get("items").and_then(|v| v.as_array()) else {
                        break;
                    };
                    if items.is_empty() {
                        break;
                    }

                    let batch_len = items.len();
                    for entry in items {
                        let Some(data) = entry.get("itemV2").and_then(|iv| iv.get("data")) else {
                            continue;
                        };
                        let title = data
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if title.is_empty() {
                            continue;
                        }
                        let artists: Vec<&str> = data
                            .get("artists")
                            .and_then(|a| a.get("items"))
                            .and_then(|a| a.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|it| it.get("profile").and_then(|p| p.get("name")).and_then(|n| n.as_str()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let artist = if artists.is_empty() {
                            "Unknown Artist".to_string()
                        } else {
                            artists.join(", ")
                        };
                        let album = data
                            .get("albumOfTrack")
                            .and_then(|a| a.get("name"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        let duration_sec = data
                            .get("trackDuration")
                            .and_then(|d| d.get("totalMilliseconds"))
                            .and_then(|v| v.as_f64())
                            .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });

                        tracks.push(ImportedTrackEntry {
                            title,
                            artist,
                            album,
                            duration_sec,
                        });
                    }

                    offset += batch_len;
                    if let Some(total) = total_count {
                        if offset >= total {
                            break;
                        }
                    } else if batch_len < limit {
                        break;
                    }
                }
                if tracks.is_empty() {
                    let mut next_api = Some(format!(
                        "https://api.spotify.com/v1/playlists/{}/tracks?limit=100&offset=0",
                        id
                    ));
                    let mut seen_urls = std::collections::HashSet::new();
                    while let Some(u) = next_api.take() {
                        if !seen_urls.insert(u.clone()) {
                            break;
                        }
                        let resp = ureq::get(&u)
                            .set("Authorization", &format!("Bearer {}", token))
                            .set("User-Agent", BROWSER_UA)
                            .call();
                        let Ok(r) = resp else { break; };
                        let Ok(json) = r.into_json::<serde_json::Value>() else { break; };
                        let Some(items) = json.get("items").and_then(|v| v.as_array()) else { break; };
                        if items.is_empty() {
                            break;
                        }
                        for entry in items {
                            let Some(tr) = entry.get("track") else { continue; };
                            let title = tr.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                            if title.is_empty() {
                                continue;
                            }
                            let artists: Vec<&str> = tr
                                .get("artists")
                                .and_then(|a| a.as_array())
                                .map(|arr| arr.iter().filter_map(|it| it.get("name").and_then(|n| n.as_str())).collect())
                                .unwrap_or_default();
                            let artist = if artists.is_empty() {
                                "Unknown Artist".to_string()
                            } else {
                                artists.join(", ")
                            };
                            let album = tr
                                .get("album")
                                .and_then(|a| a.get("name"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty());
                            let duration_sec = tr
                                .get("duration_ms")
                                .and_then(|v| v.as_f64())
                                .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });
                            tracks.push(ImportedTrackEntry {
                                title,
                                artist,
                                album,
                                duration_sec,
                            });
                        }
                        next_api = json
                            .get("next")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                    }
                }
            }
        }

        if tracks.is_empty() {
            if let Some(list) = entity.get("trackList").and_then(|l| l.as_array()) {
                for item in list {
                    let title = item
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if title.is_empty() {
                        continue;
                    }
                    let artist = item
                        .get("subtitle")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown Artist")
                        .trim()
                        .to_string();
                    let duration_sec = item
                        .get("duration")
                        .and_then(|v| v.as_f64())
                        .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });

                    tracks.push(ImportedTrackEntry {
                        title,
                        artist,
                        album: None,
                        duration_sec,
                    });
                }
            }
        }

        if tracks.is_empty() {
            return Err(UpholdError::Transfer(
                "No tracks found in this Spotify playlist (it may be private)".into(),
            ));
        }

        let artwork_url = entity
            .get("coverArt")
            .and_then(|c| c.get("sources"))
            .and_then(|s| s.as_array())
            .and_then(|arr| arr.last())
            .and_then(|src| src.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string())
            .or_else(|| Self::extract_og_image(&html));

        Ok((playlist_title, artwork_url, TransferPlatform::Spotify, tracks))
    }

    fn parse_youtube(url: &str, platform: TransferPlatform) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let mut cmd = Command::new("yt-dlp");
        cmd.args(&[
            "--dump-single-json",
            "--flat-playlist",
            "--yes-playlist",
            "--no-warnings",
            "--no-check-certificates",
            url,
        ]);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let output = cmd
            .output()
            .map_err(|e| UpholdError::Transfer(format!("Failed to run yt-dlp: {}", e)))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(UpholdError::Transfer(format!(
                "Could not extract playlist from link: {}",
                err.lines().next().unwrap_or("unknown error")
            )));
        }

        #[derive(Deserialize)]
        struct YtDlpThumb {
            url: String,
        }

        #[derive(Deserialize)]
        struct YtDlpPlaylistDump {
            title: Option<String>,
            thumbnail: Option<String>,
            thumbnails: Option<Vec<YtDlpThumb>>,
            entries: Option<Vec<YtDlpEntryItem>>,
        }

        #[derive(Deserialize)]
        struct YtDlpEntryItem {
            title: Option<String>,
            track: Option<String>,
            artist: Option<String>,
            uploader: Option<String>,
            channel: Option<String>,
            duration: Option<f64>,
        }

        let dump: YtDlpPlaylistDump = serde_json::from_slice(&output.stdout)
            .map_err(|e| UpholdError::Transfer(format!("Failed to parse playlist JSON: {}", e)))?;

        let title = dump
            .title
            .unwrap_or_else(|| format!("{} Imported Playlist", platform.label()));
        let mut tracks = Vec::new();

        if let Some(entries) = dump.entries {
            for item in entries {
                let item_title = item.track.or(item.title).unwrap_or_default();
                let item_artist = item
                    .artist
                    .or(item.uploader)
                    .or(item.channel)
                    .unwrap_or_else(|| "Unknown Artist".into());

                if !item_title.is_empty() && item_title != "[Deleted video]" && item_title != "[Private video]" {
                    tracks.push(ImportedTrackEntry {
                        title: item_title,
                        artist: item_artist,
                        album: None,
                        duration_sec: item.duration,
                    });
                }
            }
        }

        if tracks.is_empty() {
            return Err(UpholdError::Transfer(
                "No playable tracks found in this playlist link".into(),
            ));
        }

        let artwork_url = dump
            .thumbnails
            .and_then(|v| v.last().map(|t| t.url.clone()))
            .or(dump.thumbnail);

        Ok((title, artwork_url, platform, tracks))
    }

    fn http_get_text(url: &str) -> Result<(String, String)> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout_read(std::time::Duration::from_secs(12))
            .build();
        let resp = agent
            .get(url)
            .set("User-Agent", BROWSER_UA)
            .set("Accept-Language", "en-US,en;q=0.9")
            .call()
            .map_err(|e| UpholdError::Transfer(format!("Failed to fetch {}: {}", url, e)))?;
        let final_url = resp.get_url().to_string();
        let body = resp
            .into_string()
            .map_err(|e| UpholdError::Transfer(format!("Failed to read response: {}", e)))?;
        Ok((final_url, body))
    }

    fn decode_html_entities(s: &str) -> String {
        s.replace("&quot;", "\"")
            .replace("&#34;", "\"")
            .replace("&apos;", "'")
            .replace("&#39;", "'")
            .replace("&#x27;", "'")
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
    }

    fn parse_mmss_duration(s: &str) -> Option<f64> {
        let parts: Vec<&str> = s.trim().split(':').collect();
        match parts.len() {
            2 => {
                let m: f64 = parts[0].parse().ok()?;
                let sec: f64 = parts[1].parse().ok()?;
                Some(m * 60.0 + sec)
            }
            3 => {
                let h: f64 = parts[0].parse().ok()?;
                let m: f64 = parts[1].parse().ok()?;
                let sec: f64 = parts[2].parse().ok()?;
                Some(h * 3600.0 + m * 60.0 + sec)
            }
            _ => None,
        }
    }

    fn url_encode_simple(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else if b == b' ' {
                out.push('+');
            } else {
                out.push_str(&format!("%{:02X}", b));
            }
        }
        out
    }

    fn parse_deezer(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let resolved_url = if url.to_lowercase().contains("deezer.page.link") {
            Self::http_get_text(url).map(|(u, _)| u).unwrap_or_else(|_| url.to_string())
        } else {
            url.to_string()
        };
        let re = regex::Regex::new(r#"deezer\.com/(?:[a-z]{2}(?:-[a-z]{2})?/)?(playlist|album)/(\d+)"#)
            .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let caps = re
            .captures(&resolved_url)
            .ok_or_else(|| UpholdError::Transfer("Unsupported Deezer URL (expected playlist or album link)".into()))?;
        let kind = caps.get(1).map(|m| m.as_str()).unwrap_or("playlist");
        let id = caps.get(2).map(|m| m.as_str()).unwrap_or("");

        let meta_url = format!("https://api.deezer.com/{}/{}", kind, id);
        let (_, meta_str) = Self::http_get_text(&meta_url)?;
        let meta: serde_json::Value = serde_json::from_str(&meta_str)
            .map_err(|e| UpholdError::Transfer(format!("Invalid Deezer response: {}", e)))?;
        if let Some(err_msg) = meta.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
            return Err(UpholdError::Transfer(format!("Deezer API error: {}", err_msg)));
        }

        let playlist_title = meta
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Deezer Playlist")
            .trim()
            .to_string();
        let artwork_url = meta
            .get("picture_xl")
            .or_else(|| meta.get("cover_xl"))
            .or_else(|| meta.get("picture_big"))
            .or_else(|| meta.get("cover_big"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let album_default = (kind == "album").then(|| playlist_title.clone());
        let artist_default = meta
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Artist")
            .to_string();

        let mut tracks = Vec::new();
        let mut next_url = Some(format!("https://api.deezer.com/{}/{}/tracks?limit=100", kind, id));
        let mut seen_urls = std::collections::HashSet::new();
        while let Some(u) = next_url.take() {
            if !seen_urls.insert(u.clone()) {
                break;
            }
            let Ok((_, page_str)) = Self::http_get_text(&u) else { break; };
            let Ok(page) = serde_json::from_str::<serde_json::Value>(&page_str) else { break; };
            if let Some(arr) = page.get("data").and_then(|d| d.as_array()) {
                for item in arr {
                    let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    if title.is_empty() {
                        continue;
                    }
                    let artist = item
                        .get("artist")
                        .and_then(|a| a.get("name"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| artist_default.clone());
                    let album = item
                        .get("album")
                        .and_then(|a| a.get("title"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| album_default.clone());
                    let duration_sec = item.get("duration").and_then(|v| v.as_f64()).filter(|d| *d > 0.0);
                    tracks.push(ImportedTrackEntry {
                        title,
                        artist,
                        album,
                        duration_sec,
                    });
                }
            }
            next_url = page.get("next").and_then(|v| v.as_str()).map(|s| s.to_string());
        }

        if tracks.is_empty() {
            return Err(UpholdError::Transfer("No tracks found in this Deezer playlist or album.".into()));
        }
        Ok((playlist_title, artwork_url, TransferPlatform::Deezer, tracks))
    }

    fn parse_tidal(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let re = regex::Regex::new(r#"(?:tidal\.com/(?:browse/)?|embed\.tidal\.com/)(playlist|playlists|album|albums)/(?:[a-z0-9-]+/)?([A-Za-z0-9-]+)"#)
            .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let (kind_seg, id) = if let Some(caps) = re.captures(url) {
            let k = caps.get(1).map(|m| m.as_str()).unwrap_or("playlists");
            let plural = if k.starts_with("album") { "albums" } else { "playlists" };
            let item_id = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            (plural.to_string(), item_id)
        } else {
            let oe_url = format!("https://oembed.tidal.com/?url={}", Self::url_encode_simple(url));
            let (_, oe_str) = Self::http_get_text(&oe_url)?;
            let oe: serde_json::Value = serde_json::from_str(&oe_str)
                .map_err(|e| UpholdError::Transfer(format!("Invalid TIDAL oEmbed response: {}", e)))?;
            let html = oe.get("html").and_then(|v| v.as_str()).unwrap_or("");
            let caps = re
                .captures(html)
                .ok_or_else(|| UpholdError::Transfer("Unsupported TIDAL URL (expected playlist or album link)".into()))?;
            let k = caps.get(1).map(|m| m.as_str()).unwrap_or("playlists");
            let plural = if k.starts_with("album") { "albums" } else { "playlists" };
            let item_id = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            (plural.to_string(), item_id)
        };

        let embed_url = format!("https://embed.tidal.com/{}/{}", kind_seg, id);
        let (_, html) = Self::http_get_text(&embed_url)?;

        let title_re = regex::Regex::new(r#"(?s)<h1[^>]*>.*?<a[^>]*>([^<]+)</a>"#).ok();
        let artist_hdr_re = regex::Regex::new(r#"(?s)<span class="media-artist"[^>]*>.*?<a[^>]*>([^<]+)</a>"#).ok();
        let meta_re = regex::Regex::new(r#"(?s)window\.tidalMediaSessionMetadata\s*=\s*(\{.*?\})\s*;\s*</script>"#).ok();
        let list_re = regex::Regex::new(r#"(?s)<list-item[^>]+product-id="([^"]+)"[^>]*>.*?(?:<span slot="title">([^<]*)</span>)?.*?(?:<span slot="artist">([^<]*)</span>)?.*?(?:<time slot="duration">([^<]*)</time>)?"#).ok();

        let fallback_artist = artist_hdr_re
            .as_ref()
            .and_then(|r| r.captures(&html))
            .and_then(|c| c.get(1))
            .map(|m| Self::decode_html_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown Artist".to_string());

        let mut playlist_title = title_re
            .as_ref()
            .and_then(|r| r.captures(&html))
            .and_then(|c| c.get(1))
            .map(|m| Self::decode_html_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "TIDAL Playlist".to_string());

        let media_map: serde_json::Map<String, serde_json::Value> = meta_re
            .as_ref()
            .and_then(|r| r.captures(&html))
            .and_then(|c| c.get(1))
            .and_then(|m| serde_json::from_str::<serde_json::Value>(m.as_str()).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let mut artwork_url = Self::extract_og_image(&html);
        if artwork_url.is_none() {
            artwork_url = media_map
                .values()
                .next()
                .and_then(|v| v.get("artwork"))
                .and_then(|a| a.as_array())
                .and_then(|arr| arr.last())
                .and_then(|obj| obj.get("src"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string());
        }

        let mut tracks = Vec::new();
        if let Some(re_li) = list_re {
            for cap in re_li.captures_iter(&html) {
                let tid = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                let meta_obj = media_map.get(tid);
                let title = meta_obj
                    .and_then(|o| o.get("title").and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .or_else(|| cap.get(2).map(|m| Self::decode_html_entities(m.as_str().trim())))
                    .unwrap_or_default();
                if title.is_empty() {
                    continue;
                }
                let artist = meta_obj
                    .and_then(|o| o.get("artist").and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| cap.get(3).map(|m| Self::decode_html_entities(m.as_str().trim())).filter(|s| !s.is_empty()))
                    .unwrap_or_else(|| fallback_artist.clone());
                let album = meta_obj
                    .and_then(|o| o.get("album").and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let duration_sec = cap.get(4).and_then(|m| Self::parse_mmss_duration(m.as_str()));
                tracks.push(ImportedTrackEntry {
                    title,
                    artist,
                    album,
                    duration_sec,
                });
            }
        }

        if tracks.is_empty() {
            for item in media_map.values() {
                let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if title.is_empty() {
                    continue;
                }
                let artist = item
                    .get("artist")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| fallback_artist.clone());
                let album = item
                    .get("album")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                tracks.push(ImportedTrackEntry {
                    title,
                    artist,
                    album,
                    duration_sec: None,
                });
            }
        }

        if playlist_title == "TIDAL Playlist" && kind_seg == "albums" {
            if let Some(first_alb) = tracks.first().and_then(|t| t.album.clone()) {
                playlist_title = first_alb;
            }
        }

        if tracks.is_empty() {
            return Err(UpholdError::Transfer(
                "No tracks found in this TIDAL playlist or album (it may be private or region-locked).".into(),
            ));
        }

        Ok((playlist_title, artwork_url, TransferPlatform::Tidal, tracks))
    }

    fn resolve_track_artist_via_itunes(title: &str, album: Option<&str>) -> Option<String> {
        let q = match album {
            Some(alb) if !alb.is_empty() => format!("{} {}", title, alb),
            _ => title.to_string(),
        };
        let url = format!(
            "https://itunes.apple.com/search?term={}&entity=song&limit=1",
            Self::url_encode_simple(q.trim())
        );
        let (_, body) = Self::http_get_text(&url).ok()?;
        let json: serde_json::Value = serde_json::from_str(&body).ok()?;
        json.get("results")?
            .as_array()?
            .first()?
            .get("artistName")?
            .as_str()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    fn parse_amazon_music(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        let re = regex::Regex::new(
            r#"music\.amazon\.(com|ca|com\.br|com\.mx|co\.uk|de|fr|it|es|in|co\.jp|com\.au)/(playlists|user-playlists|albums)/([A-Za-z0-9_-]+)"#,
        )
        .map_err(|e| UpholdError::Transfer(e.to_string()))?;
        let caps = re
            .captures(url)
            .ok_or_else(|| UpholdError::Transfer("Unsupported Amazon Music URL (expected playlist or album link)".into()))?;
        let tld = caps.get(1).map(|m| m.as_str()).unwrap_or("com");
        let kind = caps.get(2).map(|m| m.as_str()).unwrap_or("playlists");
        let id = caps.get(3).map(|m| m.as_str()).unwrap_or("");

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout_read(std::time::Duration::from_secs(12))
            .build();
        let cfg_url = format!("https://music.amazon.{}/config.json?skipToken=false&clientApplication=skyfire", tld);
        let cfg_resp = agent
            .post(&cfg_url)
            .set("User-Agent", BROWSER_UA)
            .set("Origin", &format!("https://music.amazon.{}", tld))
            .send_string("")
            .map_err(|e| UpholdError::Transfer(format!("Failed to initialize Amazon Music session: {}", e)))?;
        let cfg: serde_json::Value = cfg_resp
            .into_json()
            .map_err(|e| UpholdError::Transfer(format!("Invalid Amazon Music config: {}", e)))?;

        let device_id = cfg.get("deviceId").and_then(|v| v.as_str()).unwrap_or("");
        let device_type = cfg.get("deviceType").and_then(|v| v.as_str()).unwrap_or("A16ZV8BU3SN1N3");
        let territory = cfg.get("musicTerritory").and_then(|v| v.as_str()).unwrap_or("US");
        let session_id = cfg.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
        let csrf_rnd = cfg.get("csrf").and_then(|c| c.get("rnd")).and_then(|v| v.as_str()).unwrap_or("");
        let csrf_tok = cfg.get("csrf").and_then(|c| c.get("token")).and_then(|v| v.as_str()).unwrap_or("");
        let csrf_ts = cfg
            .get("csrf")
            .and_then(|c| c.get("ts"))
            .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
            .unwrap_or_default();

        let gql_url = format!("https://gql.music.amazon.{}", tld);
        let origin = format!("https://music.amazon.{}", tld);

        let mut playlist_title = String::new();
        let mut artwork_url: Option<String> = None;
        let mut tracks = Vec::new();
        let mut album_artist: Option<String> = None;

        if kind == "albums" {
            if let Ok((_, page_html)) = Self::http_get_text(url) {
                if let Some(re_title) = regex::Regex::new(r#"(?s)<title>([^<]+)</title>"#).ok() {
                    if let Some(c) = re_title.captures(&page_html).and_then(|m| m.get(1)) {
                        let raw_t = c.as_str();
                        if let Some(idx) = raw_t.find(" by ") {
                            let rest = &raw_t[idx + 4..];
                            let artist_part = rest.split(" on Amazon Music").next().unwrap_or(rest).trim();
                            if !artist_part.is_empty() {
                                album_artist = Some(Self::decode_html_entities(artist_part));
                            }
                        }
                    }
                }
            }
            let payload = serde_json::json!({
                "query": format!(
                    "query {{ album(id: \"{}\") {{ id title images {{ url }} tracks {{ id title duration album {{ title }} }} }} }}",
                    id.replace('"', "")
                )
            });
            let resp = agent
                .post(&gql_url)
                .set("User-Agent", BROWSER_UA)
                .set("Content-Type", "application/json")
                .set("Accept", "application/json")
                .set("Origin", &origin)
                .set("Referer", &origin)
                .set("x-api-key", "amzn1.application.0358fbc02a0f449698f433a15e1f8712")
                .set("x-amzn-device-id", device_id)
                .set("x-amzn-device-type", device_type)
                .set("music-territory", territory)
                .set("x-amzn-session-id", session_id)
                .set("csrf-rnd", csrf_rnd)
                .set("csrf-token", csrf_tok)
                .set("csrf-ts", &csrf_ts)
                .send_json(payload)
                .map_err(|e| UpholdError::Transfer(format!("Amazon Music request failed: {}", e)))?;
            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| UpholdError::Transfer(format!("Invalid Amazon Music JSON: {}", e)))?;
            if let Some(alb) = json.get("data").and_then(|d| d.get("album")) {
                playlist_title = alb.get("title").and_then(|v| v.as_str()).unwrap_or("Amazon Music Album").trim().to_string();
                artwork_url = alb
                    .get("images")
                    .and_then(|i| i.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|o| o.get("url"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(arr) = alb.get("tracks").and_then(|t| t.as_array()) {
                    for node in arr {
                        let title = node.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        if title.is_empty() {
                            continue;
                        }
                        let alb_name = node
                            .get("album")
                            .and_then(|a| a.get("title"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .or_else(|| Some(playlist_title.clone()));
                        let artist = album_artist
                            .clone()
                            .or_else(|| Self::resolve_track_artist_via_itunes(&title, alb_name.as_deref()))
                            .unwrap_or_else(|| "Unknown Artist".to_string());
                        let duration_sec = node.get("duration").and_then(|v| v.as_f64()).filter(|d| *d > 0.0);
                        tracks.push(ImportedTrackEntry {
                            title,
                            artist,
                            album: alb_name,
                            duration_sec,
                        });
                    }
                }
            }
        } else {
            let mut cursor: Option<String> = None;
            let mut seen_cursors = std::collections::HashSet::new();
            let mut page: usize = 0;
            loop {
                let cursor_key = cursor.clone().unwrap_or_default();
                if !seen_cursors.insert(cursor_key) {
                    break;
                }
                let cursor_arg = match cursor {
                    Some(ref c) => format!(", cursor: \"{}\"", c.replace('"', "\\\"")),
                    None => String::new(),
                };
                let payload = serde_json::json!({
                    "query": format!(
                        "query {{ playlist(id: \"{}\") {{ id title images {{ url }} tracks(limit: 100{}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ id title duration album {{ title }} }} }} }} }} }}",
                        id.replace('"', ""),
                        cursor_arg
                    )
                });
                let resp = agent
                    .post(&gql_url)
                    .set("User-Agent", BROWSER_UA)
                    .set("Content-Type", "application/json")
                    .set("Accept", "application/json")
                    .set("Origin", &origin)
                    .set("Referer", &origin)
                    .set("x-api-key", "amzn1.application.0358fbc02a0f449698f433a15e1f8712")
                    .set("x-amzn-device-id", device_id)
                    .set("x-amzn-device-type", device_type)
                    .set("music-territory", territory)
                    .set("x-amzn-session-id", session_id)
                    .set("csrf-rnd", csrf_rnd)
                    .set("csrf-token", csrf_tok)
                    .set("csrf-ts", &csrf_ts)
                    .send_json(payload);
                let Ok(r) = resp else { break; };
                let Ok(json) = r.into_json::<serde_json::Value>() else { break; };
                let Some(pl) = json.get("data").and_then(|d| d.get("playlist")) else { break; };
                if page == 0 {
                    playlist_title = pl.get("title").and_then(|v| v.as_str()).unwrap_or("Amazon Music Playlist").trim().to_string();
                    artwork_url = pl
                        .get("images")
                        .and_then(|i| i.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|o| o.get("url"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                }
                let Some(tr_conn) = pl.get("tracks") else { break; };
                if let Some(edges) = tr_conn.get("edges").and_then(|e| e.as_array()) {
                    for edge in edges {
                        let Some(node) = edge.get("node") else { continue; };
                        let title = node.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        if title.is_empty() {
                            continue;
                        }
                        let alb_name = node
                            .get("album")
                            .and_then(|a| a.get("title"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        let artist = if tracks.len() < 40 {
                            Self::resolve_track_artist_via_itunes(&title, alb_name.as_deref())
                                .unwrap_or_else(|| "Unknown Artist".to_string())
                        } else {
                            "Unknown Artist".to_string()
                        };
                        let duration_sec = node.get("duration").and_then(|v| v.as_f64()).filter(|d| *d > 0.0);
                        tracks.push(ImportedTrackEntry {
                            title,
                            artist,
                            album: alb_name,
                            duration_sec,
                        });
                    }
                }
                let has_next = tr_conn
                    .get("pageInfo")
                    .and_then(|p| p.get("hasNextPage"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                cursor = tr_conn
                    .get("pageInfo")
                    .and_then(|p| p.get("endCursor"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if !has_next || cursor.is_none() {
                    break;
                }
                page += 1;
            }
        }

        if playlist_title.is_empty() {
            playlist_title = "Amazon Music Playlist".to_string();
        }
        if tracks.is_empty() {
            return Err(UpholdError::Transfer(
                "No tracks found in this Amazon Music playlist (it may be private or personal-only).".into(),
            ));
        }
        Ok((playlist_title, artwork_url, TransferPlatform::AmazonMusic, tracks))
    }

    fn parse_soundcloud(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        if let Ok((_, html)) = Self::http_get_text(url) {
            let re = regex::Regex::new(r#"(?s)window\.__sc_hydration\s*=\s*(\[.*?\])\s*;\s*</script>"#).ok();
            if let Some(hyd_str) = re.and_then(|r| r.captures(&html)).and_then(|c| c.get(1)).map(|m| m.as_str()) {
                if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(hyd_str) {
                    for entry in arr {
                        let kind = entry.get("hydratable").and_then(|v| v.as_str()).unwrap_or("");
                        if kind == "playlist" {
                            if let Some(data) = entry.get("data") {
                                let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("SoundCloud Playlist").trim().to_string();
                                let artwork = data.get("artwork_url").and_then(|v| v.as_str()).map(|s| s.replace("-large", "-t500x500"));
                                let mut tracks = Vec::new();
                                if let Some(list) = data.get("tracks").and_then(|t| t.as_array()) {
                                    for tr in list {
                                        let tname = tr.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                                        if tname.is_empty() {
                                            continue;
                                        }
                                        let artist = tr
                                            .get("user")
                                            .and_then(|u| u.get("username"))
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Unknown Artist")
                                            .trim()
                                            .to_string();
                                        let duration_sec = tr
                                            .get("duration")
                                            .and_then(|v| v.as_f64())
                                            .map(|ms| if ms > 1000.0 { ms / 1000.0 } else { ms });
                                        tracks.push(ImportedTrackEntry {
                                            title: tname,
                                            artist,
                                            album: None,
                                            duration_sec,
                                        });
                                    }
                                }
                                let total_listed = data.get("tracks").and_then(|t| t.as_array()).map(|a| a.len()).unwrap_or(0);
                                if !tracks.is_empty() && tracks.len() >= total_listed {
                                    return Ok((title, artwork.or_else(|| Self::extract_og_image(&html)), TransferPlatform::SoundCloud, tracks));
                                }
                            }
                        }
                    }
                }
            }
        }
        Self::parse_youtube(url, TransferPlatform::SoundCloud)
    }

    fn parse_bandcamp(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        if let Ok((_, html)) = Self::http_get_text(url) {
            if let Some(re) = regex::Regex::new(r#"data-tralbum="([^"]+)""#).ok() {
                if let Some(raw_attr) = re.captures(&html).and_then(|c| c.get(1)).map(|m| m.as_str()) {
                    let decoded = Self::decode_html_entities(raw_attr);
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&decoded) {
                        let artist = json
                            .get("artist")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Unknown Artist")
                            .trim()
                            .to_string();
                        let title = json
                            .get("current")
                            .and_then(|c| c.get("title"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Bandcamp Release")
                            .trim()
                            .to_string();
                        let artwork = Self::extract_og_image(&html);
                        let mut tracks = Vec::new();
                        if let Some(arr) = json.get("trackinfo").and_then(|t| t.as_array()) {
                            for tr in arr {
                                let t_title = tr.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                                if t_title.is_empty() {
                                    continue;
                                }
                                let dur = tr.get("duration").and_then(|v| v.as_f64());
                                tracks.push(ImportedTrackEntry {
                                    title: t_title,
                                    artist: artist.clone(),
                                    album: Some(title.clone()),
                                    duration_sec: dur,
                                });
                            }
                        }
                        if !tracks.is_empty() {
                            return Ok((title, artwork, TransferPlatform::Bandcamp, tracks));
                        }
                    }
                }
            }
        }
        Self::parse_youtube(url, TransferPlatform::Bandcamp)
    }

    fn parse_qobuz(url: &str) -> Result<(String, Option<String>, TransferPlatform, Vec<ImportedTrackEntry>)> {
        if let Ok((_, html)) = Self::http_get_text(url) {
            let next_re = regex::Regex::new(r#"(?s)<script[^>]*id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).ok();
            if let Some(json_str) = next_re.and_then(|r| r.captures(&html)).and_then(|c| c.get(1)).map(|m| m.as_str()) {
                if let Ok(root) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let props = root.get("props").and_then(|p| p.get("pageProps"));
                    let entity = props
                        .and_then(|p| p.get("playlist").or_else(|| p.get("album")).or_else(|| p.get("data")));
                    if let Some(ent) = entity {
                        let pl_title = ent
                            .get("name")
                            .or_else(|| ent.get("title"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Qobuz Playlist")
                            .trim()
                            .to_string();
                        let artwork = ent
                            .get("images300")
                            .and_then(|a| a.as_array())
                            .and_then(|a| a.first())
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .or_else(|| Self::extract_og_image(&html));
                        let mut tracks = Vec::new();
                        let list_opt = ent
                            .get("tracks")
                            .and_then(|t| t.get("items").and_then(|i| i.as_array()).or_else(|| t.as_array()));
                        if let Some(arr) = list_opt {
                            for tr in arr {
                                let t_title = tr.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                                if t_title.is_empty() {
                                    continue;
                                }
                                let artist = tr
                                    .get("performer")
                                    .and_then(|p| p.get("name"))
                                    .or_else(|| tr.get("artist").and_then(|a| a.get("name")))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Unknown Artist")
                                    .trim()
                                    .to_string();
                                let album = tr.get("album").and_then(|a| a.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string());
                                let duration_sec = tr.get("duration").and_then(|v| v.as_f64());
                                tracks.push(ImportedTrackEntry {
                                    title: t_title,
                                    artist,
                                    album,
                                    duration_sec,
                                });
                            }
                        }
                        if !tracks.is_empty() {
                            return Ok((pl_title, artwork, TransferPlatform::Qobuz, tracks));
                        }
                    }
                }
            }
        }
        Self::parse_youtube(url, TransferPlatform::Qobuz)
    }

    pub fn parse_file(path: &Path) -> Result<(String, Vec<ImportedTrackEntry>)> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| UpholdError::Transfer(format!("Failed to read playlist file: {}", e)))?;
        
        let file_stem = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Playlist")
            .to_string();

        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();

        match ext.as_str() {
            "m3u" | "m3u8" => Ok((file_stem, Self::parse_m3u(&content))),
            "csv" => Ok((file_stem, Self::parse_csv(&content))),
            "json" => Ok((file_stem, Self::parse_json(&content)?)),
            _ => {
                if content.trim_start().starts_with('{') || content.trim_start().starts_with('[') {
                    Ok((file_stem, Self::parse_json(&content)?))
                } else if content.contains("#EXTM3U") {
                    Ok((file_stem, Self::parse_m3u(&content)))
                } else if content.contains(',') {
                    Ok((file_stem, Self::parse_csv(&content)))
                } else {
                    Err(UpholdError::Transfer("Unsupported playlist file format".into()))
                }
            }
        }
    }

    pub fn parse_m3u(content: &str) -> Vec<ImportedTrackEntry> {
        let mut tracks = Vec::new();
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with("#EXTINF:") {
                if let Some(pos) = line.find(',') {
                    let info = &line[pos + 1..];
                    let parts: Vec<&str> = info.splitn(2, " - ").collect();
                    if parts.len() == 2 {
                        tracks.push(ImportedTrackEntry {
                            artist: parts[0].trim().to_string(),
                            title: parts[1].trim().to_string(),
                            album: None,
                            duration_sec: None,
                        });
                    } else {
                        tracks.push(ImportedTrackEntry {
                            artist: "Unknown Artist".to_string(),
                            title: info.trim().to_string(),
                            album: None,
                            duration_sec: None,
                        });
                    }
                }
            } else if !line.starts_with('#') && !line.is_empty() {
                if let Some(filename) = Path::new(line).file_stem().and_then(|s| s.to_str()) {
                    let parts: Vec<&str> = filename.splitn(2, " - ").collect();
                    if parts.len() == 2 {
                        tracks.push(ImportedTrackEntry {
                            artist: parts[0].trim().to_string(),
                            title: parts[1].trim().to_string(),
                            album: None,
                            duration_sec: None,
                        });
                    }
                }
            }
        }
        tracks
    }

    pub fn parse_csv(content: &str) -> Vec<ImportedTrackEntry> {
        let mut tracks = Vec::new();
        let lines: Vec<&str> = content.lines().collect();
        if lines.is_empty() {
            return tracks;
        }

        let header = lines[0].to_lowercase();
        let title_idx = if header.contains("track name") {
            header.split(',').position(|s| s.trim().contains("track name")).unwrap_or(0)
        } else if header.contains("title") {
            header.split(',').position(|s| s.trim().contains("title")).unwrap_or(0)
        } else {
            0
        };

        let artist_idx = if header.contains("artist name") {
            header.split(',').position(|s| s.trim().contains("artist name")).unwrap_or(1)
        } else if header.contains("artist") {
            header.split(',').position(|s| s.trim().contains("artist")).unwrap_or(1)
        } else {
            1
        };

        let album_idx = header.split(',').position(|s| s.trim().contains("album"));

        for line in &lines[1..] {
            let cols: Vec<&str> = line.split(',').map(|s| s.trim().trim_matches('"')).collect();
            if cols.len() > artist_idx && cols.len() > title_idx {
                let title = cols[title_idx].to_string();
                let artist = cols[artist_idx].to_string();
                let album = album_idx.and_then(|idx| cols.get(idx).map(|s| s.to_string()));

                if !title.is_empty() && !artist.is_empty() {
                    tracks.push(ImportedTrackEntry {
                        title,
                        artist,
                        album,
                        duration_sec: None,
                    });
                }
            }
        }
        tracks
    }

    pub fn parse_json(content: &str) -> Result<Vec<ImportedTrackEntry>> {
        #[derive(Deserialize)]
        struct JsonWrapper {
            tracks: Option<Vec<JsonTrackItem>>,
            items: Option<Vec<JsonTrackItem>>,
        }

        #[derive(Deserialize)]
        struct JsonTrackItem {
            title: Option<String>,
            name: Option<String>,
            artist: Option<String>,
            artist_name: Option<String>,
            album: Option<String>,
            duration: Option<f64>,
        }

        let mut results = Vec::new();

        if let Ok(wrapper) = serde_json::from_str::<JsonWrapper>(content) {
            let list = wrapper.tracks.or(wrapper.items).unwrap_or_default();
            for item in list {
                let title = item.title.or(item.name).unwrap_or_default();
                let artist = item.artist.or(item.artist_name).unwrap_or_default();
                if !title.is_empty() {
                    results.push(ImportedTrackEntry {
                        title,
                        artist: if artist.is_empty() { "Unknown Artist".into() } else { artist },
                        album: item.album,
                        duration_sec: item.duration,
                    });
                }
            }
            return Ok(results);
        }

        if let Ok(list) = serde_json::from_str::<Vec<JsonTrackItem>>(content) {
            for item in list {
                let title = item.title.or(item.name).unwrap_or_default();
                let artist = item.artist.or(item.artist_name).unwrap_or_default();
                if !title.is_empty() {
                    results.push(ImportedTrackEntry {
                        title,
                        artist: if artist.is_empty() { "Unknown Artist".into() } else { artist },
                        album: item.album,
                        duration_sec: item.duration,
                    });
                }
            }
            return Ok(results);
        }

        Err(UpholdError::Transfer("Could not parse JSON playlist structure".into()))
    }

    pub fn match_tracks(
        playlist_title: &str,
        source_url: &str,
        platform: TransferPlatform,
        imported: &[ImportedTrackEntry],
        existing_library: &[Track],
    ) -> TransferSession {
        let mut items = Vec::new();

        for entry in imported {
            let mut best_match: Option<Track> = None;
            let mut best_score: f32 = 0.0;

            for candidate in existing_library {
                let score = Self::compute_similarity(
                    &entry.title,
                    &entry.artist,
                    &candidate.title,
                    &candidate.artist,
                );

                if score > best_score {
                    best_score = score;
                    best_match = Some(candidate.clone());
                }
            }

            let (confidence, matched) = if best_score >= 0.98 {
                (MatchConfidence::Exact, best_match)
            } else if best_score >= 0.85 {
                (MatchConfidence::High, best_match)
            } else if best_score >= 0.65 {
                (MatchConfidence::Medium, best_match)
            } else {
                let mut stream_track = Track::new(
                    format!("stream-{}", uuid::Uuid::new_v4()),
                    entry.title.clone(),
                    entry.artist.clone(),
                );
                stream_track.album = entry.album.clone();
                stream_track.duration = entry.duration_sec.unwrap_or(210.0);
                (MatchConfidence::Unmatched, Some(stream_track))
            };

            items.push(TransferMatchItem {
                imported: entry.clone(),
                matched_track: matched,
                score: best_score,
                confidence,
                is_confirmed: true,
            });
        }

        info!(
            "Transfer match complete: {} imported from {}, {} matched",
            items.len(),
            source_url,
            items.iter().filter(|i| i.matched_track.is_some()).count()
        );

        TransferSession {
            playlist_title: playlist_title.to_string(),
            playlist_artwork_url: None,
            source_url: source_url.to_string(),
            platform,
            items,
        }
    }

    fn compute_similarity(t1: &str, a1: &str, t2: &str, a2: &str) -> f32 {
        let norm_t1 = Self::normalize(t1);
        let norm_t2 = Self::normalize(t2);
        let norm_a1 = Self::normalize(a1);
        let norm_a2 = Self::normalize(a2);

        if norm_t1 == norm_t2 && norm_a1 == norm_a2 {
            return 1.0;
        }

        let title_sim = Self::token_similarity(&norm_t1, &norm_t2);
        let artist_sim = Self::token_similarity(&norm_a1, &norm_a2);

        title_sim * 0.65 + artist_sim * 0.35
    }

    fn normalize(s: &str) -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<&str>>()
            .join(" ")
    }

    fn token_similarity(s1: &str, s2: &str) -> f32 {
        if s1 == s2 {
            return 1.0;
        }
        let words1: std::collections::HashSet<&str> = s1.split_whitespace().collect();
        let words2: std::collections::HashSet<&str> = s2.split_whitespace().collect();

        if words1.is_empty() || words2.is_empty() {
            return 0.0;
        }

        let intersection = words1.intersection(&words2).count();
        let union = words1.union(&words2).count();

        if union == 0 {
            0.0
        } else {
            intersection as f32 / union as f32
        }
    }

    pub fn export_m3u8(playlist: &Playlist) -> String {
        let mut out = String::from("#EXTM3U\n");
        for t in &playlist.tracks {
            out.push_str(&format!(
                "#EXTINF:{},{} - {}\n",
                t.duration as i64, t.artist, t.title
            ));
            if let Some(ref local) = t.local_path {
                out.push_str(&format!("{}\n", local));
            } else if let Some(ref stream) = t.stream_url {
                out.push_str(&format!("{}\n", stream));
            } else {
                out.push_str(&format!("{}.m4a\n", t.id));
            }
        }
        out
    }

    pub fn export_csv(playlist: &Playlist) -> String {
        let mut out = String::from("Track Name,Artist Name,Album,Duration Seconds\n");
        for t in &playlist.tracks {
            out.push_str(&format!(
                "\"{}\",\"{}\",\"{}\",{}\n",
                t.title.replace('"', "\"\""),
                t.artist.replace('"', "\"\""),
                t.album.as_deref().unwrap_or("").replace('"', "\"\""),
                t.duration as i64
            ));
        }
        out
    }

    pub fn export_json(playlist: &Playlist) -> Result<String> {
        serde_json::to_string_pretty(playlist)
            .map_err(|e| UpholdError::Serialization(e.to_string()))
    }

    pub fn parse_playlist_file(
        file_name: &str,
        content: &str,
        existing_library: &[Track],
    ) -> Result<TransferSession> {
        let lower = file_name.to_lowercase();
        let stem = std::path::Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Playlist")
            .to_string();

        if lower.ends_with(".json") || lower.ends_with(".uphold") || content.trim_start().starts_with('{') {
            if let Ok(pl) = serde_json::from_str::<Playlist>(content) {
                let mut items = Vec::with_capacity(pl.tracks.len());
                for tr in &pl.tracks {
                    items.push(TransferMatchItem {
                        imported: ImportedTrackEntry {
                            title: tr.title.clone(),
                            artist: tr.artist.clone(),
                            album: tr.album.clone(),
                            duration_sec: Some(tr.duration),
                        },
                        matched_track: Some(tr.clone()),
                        score: 1.0,
                        confidence: MatchConfidence::Exact,
                        is_confirmed: true,
                    });
                }
                return Ok(TransferSession {
                    playlist_title: pl.title,
                    playlist_artwork_url: pl.artwork_url,
                    source_url: file_name.to_string(),
                    platform: TransferPlatform::CustomLink,
                    items,
                });
            }
        }

        let imported = if lower.ends_with(".csv") {
            Self::parse_csv(content)
        } else {
            Self::parse_m3u(content)
        };
        if imported.is_empty() {
            return Err(UpholdError::Transfer(
                "No tracks found in the selected playlist file.".to_string(),
            ));
        }
        Ok(Self::match_tracks(
            &stem,
            file_name,
            TransferPlatform::CustomLink,
            &imported,
            existing_library,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_m3u() {
        let m3u = "#EXTM3U\n#EXTINF:240,The Neighbourhood - Sweater Weather\n";
        let tracks = TransferEngine::parse_m3u(m3u);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Sweater Weather");
        assert_eq!(tracks[0].artist, "The Neighbourhood");
    }

    #[test]
    fn test_parse_csv() {
        let csv = "Track Name,Artist Name,Album\nReflections,The Neighbourhood,Hard To Imagine\n";
        let tracks = TransferEngine::parse_csv(csv);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Reflections");
        assert_eq!(tracks[0].artist, "The Neighbourhood");
    }

    #[test]
    fn test_match_confidence() {
        let imported = vec![ImportedTrackEntry {
            title: "Sweater Weather".into(),
            artist: "The Neighbourhood".into(),
            album: None,
            duration_sec: None,
        }];
        let library = vec![Track::new("1", "Sweater Weather", "The Neighbourhood")];
        let session = TransferEngine::match_tracks("Test", "https://open.spotify.com/playlist/test", TransferPlatform::Spotify, &imported, &library);
        assert_eq!(session.matched_count(), 1);
        assert_eq!(session.items[0].confidence, MatchConfidence::Exact);
        assert!(session.items[0].is_confirmed);
    }

    #[test]
    fn test_parse_apple_music_playlist() {
        let (title, platform, tracks) = TransferEngine::parse_url(
            "https://music.apple.com/ca/playlist/peakkk/pl.u-Ldbqel3T6k6Pp52",
        )
        .expect("apple music playlist should parse");
        assert_eq!(platform, TransferPlatform::AppleMusic);
        assert_eq!(title, "peakkk");
        assert!(tracks.len() >= 85);
        assert_eq!(tracks[0].title, "Swing Lynn");
        assert_eq!(tracks[0].artist, "Harmless");
    }

    #[test]
    fn test_platform_detection() {
        assert_eq!(TransferPlatform::detect("https://music.amazon.com/playlists/B07H2R4W2H"), TransferPlatform::AmazonMusic);
        assert_eq!(TransferPlatform::detect("https://www.deezer.com/playlist/908622995"), TransferPlatform::Deezer);
        assert_eq!(TransferPlatform::detect("https://tidal.com/browse/playlist/abc-123"), TransferPlatform::Tidal);
        assert_eq!(TransferPlatform::detect("https://soundcloud.com/user/sets/mix"), TransferPlatform::SoundCloud);
        assert_eq!(TransferPlatform::detect("https://artist.bandcamp.com/album/demo"), TransferPlatform::Bandcamp);
        assert_eq!(TransferPlatform::detect("https://audiomack.com/artist/playlist/list"), TransferPlatform::Audiomack);
        assert_eq!(TransferPlatform::detect("https://open.qobuz.com/playlist/1290479"), TransferPlatform::Qobuz);
    }

    #[test]
    fn test_parse_deezer_playlist() {
        let (title, platform, tracks) = TransferEngine::parse_url("https://www.deezer.com/playlist/908622995")
            .expect("deezer playlist should parse");
        assert_eq!(platform, TransferPlatform::Deezer);
        assert!(!title.is_empty());
        assert!(!tracks.is_empty());
    }

    #[test]
    fn test_parse_tidal_album() {
        let (title, platform, tracks) = TransferEngine::parse_url("https://tidal.com/browse/album/77610756")
            .expect("tidal embed should parse");
        assert_eq!(platform, TransferPlatform::Tidal);
        assert_eq!(title, "Nevermind");
        assert!(tracks.len() >= 12);
        assert_eq!(tracks[0].artist, "Nirvana");
    }
}
