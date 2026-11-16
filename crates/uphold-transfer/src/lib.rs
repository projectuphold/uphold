use log::info;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use uphold_core::error::{Result, UpholdError};
use uphold_core::models::{Playlist, Track};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferPlatform {
    Spotify,
    AppleMusic,
    YouTubeMusic,
    CustomLink,
}

impl TransferPlatform {
    pub fn detect(url: &str) -> Self {
        let u = url.to_lowercase();
        if u.contains("spotify.com") {
            Self::Spotify
        } else if u.contains("music.apple.com") || u.contains("apple.com") {
            Self::AppleMusic
        } else if u.contains("youtube.com") || u.contains("youtu.be") {
            Self::YouTubeMusic
        } else {
            Self::CustomLink
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::AppleMusic => "Apple Music",
            Self::YouTubeMusic => "YouTube Music",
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
            TransferPlatform::YouTubeMusic | TransferPlatform::CustomLink => {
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
                let exts = r#"{"persistedQuery":{"version":1,"sha256Hash":"b39f62e9b566aa849b1780927de1450f47e02c54abf1e66e513f96e849591e41"}}"#;

                for _ in 0..100 {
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
        assert_eq!(tracks.len(), 85);
        assert_eq!(tracks[0].title, "Swing Lynn");
        assert_eq!(tracks[0].artist, "Harmless");
    }
}
