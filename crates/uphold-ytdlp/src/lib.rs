use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use uphold_core::error::{Result, UpholdError};
use uphold_core::models::{Album, Artist, AudioQuality, Track};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

static YTDLP_BROKEN_NOTICE: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

pub fn report_ytdlp_broken(msg: impl Into<String>) {
    let lock = YTDLP_BROKEN_NOTICE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(msg.into());
    }
}

pub fn ytdlp_broken_notice() -> Option<String> {
    YTDLP_BROKEN_NOTICE
        .get()
        .and_then(|l| l.lock().ok())
        .and_then(|g| g.clone())
}

pub fn clear_ytdlp_broken_notice() {
    if let Some(l) = YTDLP_BROKEN_NOTICE.get() {
        if let Ok(mut g) = l.lock() {
            *g = None;
        }
    }
}

fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd
}

pub const SONG_MATCH_FILTER: &str = "!is_live & duration >= 45 & duration <= 1200";

fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.trim().as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn music_search_url(query: &str) -> String {
    format!(
        "https://music.youtube.com/search?q={}#songs",
        encode_query_component(query)
    )
}

pub fn prepend_bin_to_path(bin_dir: &Path) {
    if !bin_dir.is_dir() {
        return;
    }
    let mut paths = vec![bin_dir.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }
}

#[cfg(not(target_os = "android"))]
pub fn ensure_runtime_tools(bin_dir: &Path) {
    use std::io::Read;
    let _ = std::fs::create_dir_all(bin_dir);
    prepend_bin_to_path(bin_dir);

    let ytdlp_name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let ytdlp_dest = bin_dir.join(ytdlp_name);
    let ytdlp_ok = ytdlp_dest.exists()
        || hidden_command("yt-dlp")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

    if !ytdlp_ok {
        let url = if cfg!(target_os = "windows") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
        } else if cfg!(target_os = "macos") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
        } else {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
        };
        info!("Downloading yt-dlp runtime to {}", ytdlp_dest.display());
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(90))
            .build();
        if let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() {
            let mut buf = Vec::new();
            if resp.into_reader().read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                let tmp = bin_dir.join(format!("{}.part", ytdlp_name));
                if std::fs::write(&tmp, &buf).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if let Ok(meta) = std::fs::metadata(&tmp) {
                            let mut perms = meta.permissions();
                            perms.set_mode(0o755);
                            let _ = std::fs::set_permissions(&tmp, perms);
                        }
                    }
                    let _ = std::fs::rename(&tmp, &ytdlp_dest);
                    info!("Installed yt-dlp runtime to {}", ytdlp_dest.display());
                }
            }
        }
    }

    let qjs_asset: Option<(&str, &str)> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(("qjs", "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-darwin-arm64"))
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(("qjs", "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-darwin-x86_64"))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(("qjs", "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-linux-x86_64"))
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some(("qjs", "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-linux-aarch64"))
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(("qjs.exe", "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-windows-x86_64.exe"))
    } else {
        None
    };

    if let Some((qjs_name, qjs_url)) = qjs_asset {
        let qjs_dest = bin_dir.join(qjs_name);
        let js_ok = qjs_dest.exists()
            || hidden_command("qjs")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
            || hidden_command("deno")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        if !js_ok {
            let agent = ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(60))
                .build();
            if let Ok(resp) = agent
                .get(qjs_url)
                .set("User-Agent", "UPHOLD/1.0.8")
                .call()
            {
                let mut buf = Vec::new();
                if resp.into_reader().read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                    let tmp = bin_dir.join(format!("{}.part", qjs_name));
                    if std::fs::write(&tmp, &buf).is_ok() {
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            if let Ok(meta) = std::fs::metadata(&tmp) {
                                let mut perms = meta.permissions();
                                perms.set_mode(0o755);
                                let _ = std::fs::set_permissions(&tmp, perms);
                            }
                        }
                        let _ = std::fs::rename(&tmp, &qjs_dest);
                        info!("Installed qjs runtime to {}", qjs_dest.display());
                    }
                }
            }
        }
    }
}

pub fn artist_matches(track_artist: &str, target_artist: &str) -> bool {
    let target = target_artist.trim().to_lowercase();
    if target.is_empty() {
        return false;
    }
    let normalized = track_artist
        .to_lowercase()
        .replace(" feat. ", ",")
        .replace(" feat ", ",")
        .replace(" ft. ", ",")
        .replace(" ft ", ",")
        .replace(" featuring ", ",")
        .replace(" & ", ",")
        .replace(" x ", ",")
        .replace(';', ",")
        .replace('/', ",");
    normalized
        .split(',')
        .map(str::trim)
        .any(|part| !part.is_empty() && part == target)
}

fn clean_search_title(title: &str) -> String {
    let mut out = title.trim().to_string();
    for marker in ["(feat.", "(ft.", "(with ", "[feat.", "[ft."] {
        let low = out.to_lowercase();
        if let Some(idx) = low.find(marker) {
            out.truncate(idx);
            out = out.trim().to_string();
        }
    }
    out
}

fn clean_search_artist(artist: &str) -> String {
    let first = artist
        .split(',')
        .next()
        .unwrap_or(artist)
        .split(" - ")
        .next()
        .unwrap_or(artist)
        .trim();
    clean_search_title(first)
}

fn split_artist_aliases(artist: &str) -> Vec<String> {
    let normalized = artist
        .to_lowercase()
        .replace(" feat. ", ",")
        .replace(" ft. ", ",")
        .replace(" featuring ", ",")
        .replace(" & ", ",")
        .replace(" x ", ",")
        .replace(';', ",")
        .replace('/', ",");
    normalized
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| clean_search_title(s))
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Debug, Clone)]
pub struct AudioSourceCandidate {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_sec: u32,
    pub score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicVideoInfo {
    pub video_id: String,
    pub title: String,
    pub watch_url: String,
    pub stream_url: Option<String>,
    pub thumbnail_url: String,
    #[serde(default)]
    pub is_snippet: bool,
    #[serde(default)]
    pub start_sec: f32,
}

pub fn search_audio_source_candidates(
    title: &str,
    artist: &str,
    expected_dur_sec: u32,
) -> Vec<AudioSourceCandidate> {
    let clean_title = clean_search_title(title);
    let aliases = split_artist_aliases(artist);
    let primary_artist = aliases.first().map(String::as_str).unwrap_or(artist);
    let query = format!("{} {}", primary_artist, clean_title).trim().to_string();
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(4))
        .timeout_read(std::time::Duration::from_secs(6))
        .build();

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();

    let ytm_body = serde_json::json!({
        "query": query,
        "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV",
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250303.01.00",
                "hl": "en",
                "gl": "US"
            }
        }
    });
    if let Ok(resp) = agent
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .set("Origin", "https://music.youtube.com")
        .set("Referer", "https://music.youtube.com/")
        .send_json(ytm_body)
    {
        if let Ok(json) = resp.into_json::<serde_json::Value>() {
            let mut cands = Vec::new();
            collect_search_candidates(&json, &mut cands);
            for c in cands {
                if seen.insert(c.video_id.clone()) {
                    let sc = score_track_candidate(&c, &clean_title, artist, expected_dur_sec);
                    out.push(AudioSourceCandidate {
                        video_id: c.video_id,
                        title: c.title,
                        channel: c.subtitle,
                        duration_sec: c.duration_sec,
                        score: sc,
                    });
                }
            }
        }
    }

    let yt_body = serde_json::json!({
        "query": format!("{} official audio", query),
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250301.00.00",
                "hl": "en",
                "gl": "US"
            }
        }
    });
    if let Ok(resp) = agent
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(yt_body)
    {
        if let Ok(json) = resp.into_json::<serde_json::Value>() {
            let mut cands = Vec::new();
            collect_search_candidates(&json, &mut cands);
            for c in cands {
                if seen.insert(c.video_id.clone()) {
                    let sc = score_track_candidate(&c, &clean_title, artist, expected_dur_sec);
                    out.push(AudioSourceCandidate {
                        video_id: c.video_id,
                        title: c.title,
                        channel: c.subtitle,
                        duration_sec: c.duration_sec,
                        score: sc,
                    });
                }
            }
        }
    }

    out.sort_by(|a, b| b.score.cmp(&a.score));
    out.truncate(8);
    out
}

pub fn track_ytdlp_target(track: &Track) -> (String, bool) {
    if let Some(ref su) = track.stream_url {
        if su.starts_with("https://music.youtube.com/watch?v=")
            || su.starts_with("https://www.youtube.com/watch?v=")
        {
            return (su.clone(), false);
        }
    }
    if track.id.starts_with("http") {
        let is_search = track.id.contains("/search?");
        (track.id.clone(), is_search)
    } else if is_youtube_video_id(&track.id) {
        (format!("https://music.youtube.com/watch?v={}", track.id), false)
    } else {
        let ct = clean_search_title(&track.title);
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout_read(std::time::Duration::from_secs(5))
            .build();
        if let Some(vid) = innertube_search_verified_video_id(
            &agent,
            &ct,
            &track.artist,
            track.duration.max(0.0) as u32,
        ) {
            return (format!("https://music.youtube.com/watch?v={}", vid), false);
        }
        let ca = clean_search_artist(&track.artist);
        (music_search_url(&format!("{} {}", ca, ct)), true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YtDlpSearchResult {
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
}

#[derive(Clone)]
pub struct YtDlpService {
    binary_path: String,
    cache_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct YtDlpEntry {
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    artist: Option<String>,
    track: Option<String>,
    album: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct YtDlpDump {
    entries: Option<Vec<YtDlpEntry>>,
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    artist: Option<String>,
    track: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

impl YtDlpService {
    pub fn new(binary_path: impl Into<String>, cache_dir: impl AsRef<Path>) -> Self {
        let cache_dir = cache_dir.as_ref().to_path_buf();
        let _ = std::fs::create_dir_all(&cache_dir);
        let marker = cache_dir.join(".yt_full_cache_v3");
        if !marker.exists() {
            if let Ok(entries) = std::fs::read_dir(&cache_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("m4a") {
                        if let Ok(meta) = p.metadata() {
                            if meta.len() < 900_000 {
                                let _ = std::fs::remove_file(&p);
                            }
                        }
                    }
                }
            }
            let _ = std::fs::write(&marker, b"v3");
        }
        Self {
            binary_path: binary_path.into(),
            cache_dir,
        }
    }

    pub fn check_binary(&self) -> (bool, Option<String>) {
        if let Ok(output) = hidden_command(&self.binary_path).arg("--version").output() {
            if output.status.success() {
                let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return (true, Some(ver));
            }
        }
        (false, None)
    }

    pub fn get_cached_path(&self, track_id: &str) -> Option<PathBuf> {
        let extensions = ["m4a", "opus", "mp3", "flac", "webm", "ogg"];
        for ext in &extensions {
            let path = self.cache_dir.join(format!("{}.{}", track_id, ext));
            if path.exists() {
                return Some(path);
            }
        }
        None
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<YtDlpSearchResult> {
        info!("Searching music songs for query: {}", query);
        let max_tracks = limit.clamp(1, 40);
        let provider_limit = max_tracks.clamp(15, 25);

        let (ytm_tracks, itunes_tracks, deezer_tracks) = std::thread::scope(|s| {
            let h0 = s.spawn(|| search_ytm_songs(query, provider_limit));
            let h1 = s.spawn(|| self.search_itunes_songs(query, provider_limit));
            let h2 = s.spawn(|| self.search_deezer_songs(query, provider_limit));
            (
                h0.join().unwrap_or_default(),
                h1.join().unwrap_or_default(),
                h2.join().unwrap_or_default(),
            )
        });

        let mut combined = Vec::with_capacity(ytm_tracks.len() + itunes_tracks.len() + deezer_tracks.len());
        combined.extend(ytm_tracks);
        combined.extend(deezer_tracks);
        combined.extend(itunes_tracks);

        let mut tracks = dedupe_and_rank_search_tracks(combined, query, max_tracks);

        let best_score = tracks
            .first()
            .map(|t| search_relevance_score(t, query))
            .unwrap_or(-1000);

        if tracks.is_empty() || best_score < 25 {
            let mb = self.search_musicbrainz_songs(query, 15);
            if !mb.is_empty() {
                tracks.extend(mb);
                tracks = dedupe_and_rank_search_tracks(tracks, query, max_tracks);
            }
        }

        if tracks.is_empty() && !cfg!(target_os = "android") {
            let binary = &self.binary_path;
            let search_target = music_search_url(query);
            let playlist_range = format!("1:{}", max_tracks.clamp(1, 15));
            let output = hidden_command(binary)
                .args(&[
                    "--dump-json",
                    "--playlist-items",
                    &playlist_range,
                    "--match-filter",
                    SONG_MATCH_FILTER,
                    "--no-warnings",
                    "--no-check-certificates",
                    &search_target,
                ])
                .output();

            if let Ok(out) = output {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        if let Ok(entry) = serde_json::from_str::<YtDlpEntry>(line) {
                            if let Some(id) = entry.id {
                                let title = entry.track.or(entry.title).unwrap_or_else(|| "Unknown Track".into());
                                let artist = entry.artist
                                    .or(entry.uploader)
                                    .or(entry.channel)
                                    .unwrap_or_else(|| "Unknown Artist".into());

                                let mut track = Track::new(id.clone(), title, artist);
                                track.album = entry.album;
                                track.duration = entry.duration.unwrap_or(0.0);
                                track.artwork_url = entry.thumbnail;
                                track.source = "ytdlp".to_string();

                                if let Some(cached) = self.get_cached_path(&id) {
                                    track.local_path = Some(cached.to_string_lossy().to_string());
                                    track.is_local = true;
                                }

                                tracks.push(track);
                            }
                        }
                    }
                    tracks = dedupe_and_rank_search_tracks(tracks, query, max_tracks);
                } else {
                    warn!("yt-dlp command failed, falling back to simulated results");
                }
            }
        }

        if tracks.is_empty() {
            tracks = self.simulate_search_results(query);
        }

        let artists = self.extract_artists(&tracks, query);
        let albums = self.extract_albums(&tracks, query);

        Ok(YtDlpSearchResult {
            tracks,
            artists,
            albums,
        })
    }

    pub fn yt_cookies_path(&self) -> Option<PathBuf> {
        let p = self.cache_dir.parent()?.join("cookies.txt");
        if p.exists() && std::fs::metadata(&p).map(|m| m.len() > 20).unwrap_or(false) {
            Some(p)
        } else {
            None
        }
    }

    fn detect_js_runtime() -> Option<&'static str> {
        static JS_RT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
        if let Some(rt) = JS_RT.get() {
            return Some(*rt);
        }
        let probe = |bin: &str| {
            hidden_command(bin)
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        let found: Option<&'static str> = if probe("deno") {
            Some("deno")
        } else if probe("node") {
            Some("node")
        } else if cfg!(windows) && std::path::Path::new(r"C:\Program Files\nodejs\node.exe").exists() {
            Some(r"node:C:\Program Files\nodejs\node.exe")
        } else if probe("qjs") {
            Some("quickjs")
        } else {
            None
        };
        if let Some(rt) = found {
            let _ = JS_RT.set(rt);
        }
        found
    }

fn classify_ytdlp_failure(stderr: &str, has_cookies: bool) -> &'static str {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("confirm you're not a bot")
        || lower.contains("confirm you\u{2019}re not a bot")
        || lower.contains("login_required")
        || lower.contains("sign in to confirm")
    {
        if has_cookies {
            "YouTube requires fresh verification (bot check / LOGIN_REQUIRED) — update cookies.txt or use fallbacks"
        } else {
            "YouTube requires verification (bot check / sign-in) — public fallbacks active meanwhile"
        }
    } else if lower.contains("http error 403") || lower.contains("403 forbidden") {
        "YouTube returned HTTP 403 for yt-dlp — trying fallback providers"
    } else if has_cookies {
        "yt-dlp failed to fetch from YouTube — check yt-dlp or cookies.txt in Settings -> Sources"
    } else {
        "yt-dlp failed on YouTube — trying fallback providers (or import cookies.txt in Settings -> Sources)"
    }
}

    pub fn resolve_stream_url(&self, track_id: &str) -> Result<String> {
        if let Some(cached) = self.get_cached_path(track_id) {
            return Ok(cached.to_string_lossy().to_string());
        }

        let binary = &self.binary_path;
        let url = if track_id.starts_with("http") {
            track_id.to_string()
        } else {
            format!("https://music.youtube.com/watch?v={}", track_id)
        };

        let mut args = vec![
            "-g",
            "-f",
            "bestaudio/best",
            "--match-filter",
            SONG_MATCH_FILTER,
            "--no-playlist",
            "--no-warnings",
        ];
        if let Some(rt) = Self::detect_js_runtime() {
            args.extend(["--js-runtimes", rt]);
        }
        let cookie_str = self.yt_cookies_path().map(|p| p.to_string_lossy().to_string());
        if let Some(ref cp) = cookie_str {
            args.extend(["--cookies", cp.as_str()]);
        }
        args.push(&url);

        if !cfg!(target_os = "android") {
            match hidden_command(binary).args(&args).output() {
                Ok(out) if out.status.success() => {
                    let stream_url = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !stream_url.is_empty() {
                        clear_ytdlp_broken_notice();
                        return Ok(stream_url);
                    }
                }
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    report_ytdlp_broken(Self::classify_ytdlp_failure(&stderr, cookie_str.is_some()));
                }
                Err(_) => {
                    report_ytdlp_broken("yt-dlp executable could not be run — using fallback providers");
                }
            }
        }

        if !track_id.starts_with("http") && !track_id.starts_with("sc_") && !track_id.starts_with("dz_") && !track_id.starts_with("it_") {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(std::time::Duration::from_secs(4))
                .timeout_read(std::time::Duration::from_secs(6))
                .build();
            if let Some((audio_url, _, _, _)) = innertube_player_audio_url(&agent, track_id) {
                return Ok(audio_url);
            }
        }

        Err(UpholdError::YtDlp(format!("Could not resolve stream URL for track {}", track_id)))
    }

    pub fn resolve_audio_stream_for_track(&self, track: &Track) -> Result<String> {
        let (target, is_search) = track_ytdlp_target(track);

        let mut args = vec![
            "-g",
            "-f",
            "bestaudio[ext=m4a]/bestaudio",
            "--match-filter",
            SONG_MATCH_FILTER,
            "--no-warnings",
        ];
        if let Some(rt) = Self::detect_js_runtime() {
            args.extend(["--js-runtimes", rt]);
        }
        let cookie_str = self.yt_cookies_path().map(|p| p.to_string_lossy().to_string());
        if let Some(ref cp) = cookie_str {
            args.extend(["--cookies", cp.as_str()]);
        }
        if is_search {
            args.extend(["--playlist-items", "1:1"]);
        } else {
            args.push("--no-playlist");
        }
        args.push(&target);

        if !cfg!(target_os = "android") {
            match hidden_command(&self.binary_path).args(&args).output() {
                Ok(output) if output.status.success() => {
                    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !url.is_empty() {
                        clear_ytdlp_broken_notice();
                        return Ok(url);
                    }
                }
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    report_ytdlp_broken(Self::classify_ytdlp_failure(&stderr, cookie_str.is_some()));
                }
                Err(_) => {
                    report_ytdlp_broken("yt-dlp executable could not be run — using fallback providers");
                }
            }
        }

        if let Some((url, _, _, _)) = self.resolve_instant_audio_stream(track) {
            return Ok(url);
        }

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout_read(std::time::Duration::from_secs(6))
            .build();
        if let Some(url) = self.resolve_jiosaavn_stream_url(&agent, track) {
            return Ok(url);
        }

        Err(UpholdError::YtDlp(format!("Could not resolve stream URL for {}", track.title)))
    }

    pub fn download_and_cache(&self, track: &Track, quality: AudioQuality) -> Result<PathBuf> {
        self.download_and_cache_with_source(track, quality, None)
    }

    pub fn download_and_cache_with_source(
        &self,
        track: &Track,
        quality: AudioQuality,
        lossless_api_url: Option<&str>,
    ) -> Result<PathBuf> {
        if let Some(cached) = self.get_cached_path(&track.id) {
            return Ok(cached);
        }

        if matches!(quality, AudioQuality::Lossless | AudioQuality::Master) {
            if let Some(base_url) = lossless_api_url.map(str::trim).filter(|s| s.starts_with("http")) {
                if let Some(flac_path) = self.download_from_hifi_api(base_url, track) {
                    return Ok(flac_path);
                }
            }
        }

        let binary = &self.binary_path;
        let (target, is_search) = track_ytdlp_target(track);

        let output_template = self.cache_dir.join(format!("{}.%(ext)s", track.id));

        let format_spec = match quality {
            AudioQuality::Master | AudioQuality::Lossless => "bestaudio[ext=m4a]/bestaudio/best",
            AudioQuality::High => "bestaudio[ext=m4a][abr>=192]/bestaudio[ext=m4a]/bestaudio/best",
            AudioQuality::Standard => "bestaudio[ext=m4a][abr<=160]/bestaudio/best",
        };

        info!("Starting audio download to cache: {} - {} via yt-dlp", track.artist, track.title);

        let out_str = output_template.to_string_lossy().to_string();
        let mut dl_args = vec![
            "-f",
            format_spec,
            "--match-filter",
            SONG_MATCH_FILTER,
            "-o",
            &out_str,
            "--no-warnings",
        ];
        if let Some(rt) = Self::detect_js_runtime() {
            dl_args.extend(["--js-runtimes", rt]);
        }
        let cookie_str = self.yt_cookies_path().map(|p| p.to_string_lossy().to_string());
        if let Some(ref cp) = cookie_str {
            dl_args.extend(["--cookies", cp.as_str()]);
        }
        if is_search {
            dl_args.extend(["--playlist-items", "1:1"]);
        } else {
            dl_args.push("--no-playlist");
        }
        dl_args.push(&target);

        if !cfg!(target_os = "android") {
            let output = hidden_command(binary).args(&dl_args).output();

            match output {
                Ok(out) if out.status.success() => {
                    clear_ytdlp_broken_notice();
                    if let Some(cached) = self.get_cached_path(&track.id) {
                        info!("Track cached successfully at {:?}", cached);
                        return Ok(cached);
                    } else {
                        let fallback = self.cache_dir.join(format!("{}.mp3", track.id));
                        return Ok(fallback);
                    }
                }
                Ok(out) => {
                    warn!("yt-dlp exited with status {}, trying SoundCloud & HTTP fallback", out.status);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    report_ytdlp_broken(Self::classify_ytdlp_failure(&stderr, cookie_str.is_some()));
                }
                Err(e) => {
                    warn!("Failed to run yt-dlp ({}), trying SoundCloud & HTTP fallback", e);
                    report_ytdlp_broken("yt-dlp executable could not be run — reinstall or check yt-dlp path in Settings");
                }
            }

            // SoundCloud full-track fallback via yt-dlp when YouTube is rate-limited / LOGIN_REQUIRED
            let sc_target = format!("scsearch5:{} {}", clean_search_artist(&track.artist), track.title.trim());
            let sc_args = [
                "-f",
                "bestaudio/best",
                "--match-filter",
                SONG_MATCH_FILTER,
                "--ignore-errors",
                "--max-downloads",
                "1",
                "-o",
                &out_str,
                "--no-warnings",
                &sc_target,
            ];
            if let Ok(s) = hidden_command(binary).args(sc_args).status() {
                if s.success() || s.code() == Some(101) {
                    if let Some(cached) = self.get_cached_path(&track.id) {
                        clear_ytdlp_broken_notice();
                        info!("Track cached via SoundCloud fallback at {:?}", cached);
                        return Ok(cached);
                    }
                }
            }
        }

        if let Some(path) = self.download_pure_rust_fallback(track) {
            clear_ytdlp_broken_notice();
            return Ok(path);
        }

        Err(UpholdError::YtDlp(format!(
            "Could not download audio for {} - {}",
            track.artist, track.title
        )))
    }

    fn search_deezer_songs(&self, query: &str, limit: usize) -> Vec<Track> {
        let encoded = encode_query_component(query);
        let url = format!("https://api.deezer.com/search?q={}&limit={}", encoded, limit);
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout_read(std::time::Duration::from_secs(8))
            .build();
        let Ok(resp) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.0").call() else {
            return Vec::new();
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            return Vec::new();
        };
        let Some(items) = json.get("data").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        for item in items {
            let Some(title) = item.get("title").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = item
                .get("id")
                .and_then(|v| v.as_u64())
                .map(|n| format!("dz-{}", n))
                .unwrap_or_else(|| format!("dz-{}", title.to_lowercase().replace(' ', "-")));
            let artist = item
                .get("artist")
                .and_then(|a| a.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Artist");
            let album = item
                .get("album")
                .and_then(|a| a.get("title"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let art_url = item
                .get("album")
                .and_then(|a| a.get("cover_big").or_else(|| a.get("cover_medium")))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let dur = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let mut track = Track::new(id, title.to_string(), artist.to_string());
            track.album = album;
            track.duration = dur;
            track.artwork_url = art_url;
            track.source = "deezer".to_string();
            if let Some(cached) = self.get_cached_path(&track.id) {
                track.local_path = Some(cached.to_string_lossy().to_string());
                track.is_local = true;
            }
            tracks.push(track);
        }
        tracks
    }

    fn search_musicbrainz_songs(&self, query: &str, limit: usize) -> Vec<Track> {
        let encoded = encode_query_component(query);
        let url = format!(
            "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit={}",
            encoded, limit
        );
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout_read(std::time::Duration::from_secs(8))
            .build();
        let Ok(resp) = agent
            .get(&url)
            .set("User-Agent", "UPHOLD/1.0.8 ( https://upld.top )")
            .call()
        else {
            return Vec::new();
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            return Vec::new();
        };
        let Some(recs) = json.get("recordings").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        for rec in recs {
            let Some(title) = rec.get("title").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = rec
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| format!("mb-{}", s))
                .unwrap_or_else(|| format!("mb-{}", tracks.len()));
            let artist = rec
                .get("artist-credit")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|ac| ac.get("name").or_else(|| ac.get("artist").and_then(|a| a.get("name"))))
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Artist");
            let album = rec
                .get("releases")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|r| r.get("title"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let dur = rec
                .get("length")
                .and_then(|v| v.as_f64())
                .map(|ms| ms / 1000.0)
                .unwrap_or(0.0);
            let mut track = Track::new(id, title.to_string(), artist.to_string());
            track.album = album;
            track.duration = dur;
            track.source = "musicbrainz".to_string();
            if let Some(cached) = self.get_cached_path(&track.id) {
                track.local_path = Some(cached.to_string_lossy().to_string());
                track.is_local = true;
            }
            tracks.push(track);
        }
        tracks
    }

    fn search_itunes_songs(&self, query: &str, limit: usize) -> Vec<Track> {
        let mut tracks = Vec::new();
        let encoded = encode_query_component(query);
        let url = format!(
            "https://itunes.apple.com/search?term={}&entity=song&limit={}",
            encoded, limit
        );
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(6))
            .timeout_read(std::time::Duration::from_secs(10))
            .build();
        let Ok(resp) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.0").call() else {
            return tracks;
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            return tracks;
        };
        let Some(results) = json.get("results").and_then(|v| v.as_array()) else {
            return tracks;
        };
        for item in results {
            let Some(title) = item.get("trackName").and_then(|v| v.as_str()) else {
                continue;
            };
            let artist = item
                .get("artistName")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Artist");
            let track_id = item
                .get("trackId")
                .and_then(|v| v.as_i64())
                .map(|id| format!("itunes-{}", id))
                .unwrap_or_else(|| format!("itunes-{}", encode_query_component(title)));
            let mut track = Track::new(track_id.clone(), title, artist);
            track.album = item
                .get("collectionName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            track.duration = item
                .get("trackTimeMillis")
                .and_then(|v| v.as_f64())
                .map(|ms| ms / 1000.0)
                .unwrap_or(0.0);
            track.artwork_url = item
                .get("artworkUrl100")
                .and_then(|v| v.as_str())
                .map(|u| u.replace("100x100bb", "600x600bb"));
            track.stream_url = item
                .get("previewUrl")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            track.source = "ytdlp".to_string();
            if let Some(cached) = self.get_cached_path(&track_id) {
                track.local_path = Some(cached.to_string_lossy().to_string());
                track.is_local = true;
            }
            tracks.push(track);
        }
        tracks
    }

    fn download_pure_rust_fallback(&self, track: &Track) -> Option<PathBuf> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(10))
            .timeout_read(std::time::Duration::from_secs(20))
            .build();

        let safe_id: String = track
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();

        let m4a_path = self.cache_dir.join(format!("{}.m4a", safe_id));
        if let Some(p) = self.download_youtube_innertube(&agent, track, &m4a_path) {
            return Some(p);
        }
        if let Some(p) = self.download_jiosaavn_fallback(&agent, track, &m4a_path) {
            return Some(p);
        }
        let mp3_path = self.cache_dir.join(format!("{}.mp3", safe_id));
        if let Some(p) = self.download_audius_fallback(&agent, track, &mp3_path) {
            return Some(p);
        }
        None
    }

    fn fallback_title_match(a: &str, b: &str) -> bool {
        let norm = |s: &str| -> String {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect()
        };
        let na = norm(a);
        let nb = norm(b);
        if na.is_empty() || nb.is_empty() {
            return false;
        }
        na.contains(&nb) || nb.contains(&na)
    }

    fn resolve_jiosaavn_stream_url(
        &self,
        agent: &ureq::Agent,
        track: &Track,
    ) -> Option<String> {
        let clean_title = clean_search_title(&track.title);
        let clean_artist = clean_search_artist(&track.artist);
        let q = encode_query_component(&format!("{} {}", clean_artist, clean_title));
        let search_url = format!(
            "https://www.jiosaavn.com/api.php?__call=search.getResults&_format=json&_marker=0&cc=in&includeMetaTags=1&q={}",
            q
        );
        let json: serde_json::Value = agent
            .get(&search_url)
            .set("User-Agent", "UPHOLD/1.0.8")
            .call()
            .ok()?
            .into_json()
            .ok()?;
        let results = json.get("results")?.as_array()?;
        let best = results.iter().find(|item| {
            let song = item.get("song").and_then(|v| v.as_str()).unwrap_or("");
            let enc = item.get("encrypted_media_url").and_then(|v| v.as_str()).unwrap_or("");
            !enc.is_empty() && Self::fallback_title_match(song, &clean_title)
        })?;
        let enc = best.get("encrypted_media_url")?.as_str()?;
        let tok_url = format!(
            "https://www.jiosaavn.com/api.php?__call=song.generateAuthToken&url={}&bitrate=320&api_version=4&_format=json&ctx=web6dot0",
            encode_query_component(enc)
        );
        let tok_json: serde_json::Value = agent
            .get(&tok_url)
            .set("User-Agent", "UPHOLD/1.0.8")
            .call()
            .ok()?
            .into_json()
            .ok()?;
        tok_json.get("auth_url")?.as_str().map(|s| s.to_string())
    }

    fn download_jiosaavn_fallback(
        &self,
        agent: &ureq::Agent,
        track: &Track,
        out_path: &Path,
    ) -> Option<PathBuf> {
        let auth_url = self.resolve_jiosaavn_stream_url(agent, track)?;
        let resp = agent.get(&auth_url).set("User-Agent", "UPHOLD/1.0.8").call().ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).ok()?;
        if bytes.len() < 32_768 {
            return None;
        }
        let part = out_path.with_extension("m4a.part");
        std::fs::write(&part, &bytes).ok()?;
        std::fs::rename(&part, out_path).ok()?;
        info!("Downloaded track via JioSaavn 320kbps fallback ({} bytes): {} - {}", bytes.len(), track.artist, track.title);
        Some(out_path.to_path_buf())
    }

    fn download_audius_fallback(
        &self,
        agent: &ureq::Agent,
        track: &Track,
        out_path: &Path,
    ) -> Option<PathBuf> {
        let clean_title = clean_search_title(&track.title);
        let clean_artist = clean_search_artist(&track.artist);
        let q = encode_query_component(&format!("{} {}", clean_artist, clean_title));
        let url = format!(
            "https://discoveryprovider.audius.co/v1/tracks/search?query={}&app_name=UPHOLD",
            q
        );
        let json: serde_json::Value = agent
            .get(&url)
            .set("User-Agent", "UPHOLD/1.0.8")
            .call()
            .ok()?
            .into_json()
            .ok()?;
        let data = json.get("data")?.as_array()?;
        let best = data.iter().find(|item| {
            let t = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let is_streamable = item.get("is_streamable").and_then(|v| v.as_bool()).unwrap_or(true);
            is_streamable && Self::fallback_title_match(t, &clean_title)
        })?;
        let id = best.get("id")?.as_str()?;
        let stream_url = format!(
            "https://discoveryprovider.audius.co/v1/tracks/{}/stream?app_name=UPHOLD",
            id
        );
        let resp = agent.get(&stream_url).set("User-Agent", "UPHOLD/1.0.8").call().ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).ok()?;
        if bytes.len() < 32_768 {
            return None;
        }
        let part = out_path.with_extension("mp3.part");
        std::fs::write(&part, &bytes).ok()?;
        std::fs::rename(&part, out_path).ok()?;
        info!("Downloaded track via Audius fallback ({} bytes): {} - {}", bytes.len(), track.artist, track.title);
        Some(out_path.to_path_buf())
    }

    fn download_youtube_innertube(
        &self,
        agent: &ureq::Agent,
        track: &Track,
        out_path: &Path,
    ) -> Option<PathBuf> {
        let video_id = if is_youtube_video_id(&track.id) {
            track.id.clone()
        } else if let Some(vid) = track
            .stream_url
            .as_deref()
            .and_then(|s| s.split("v=").nth(1))
            .map(|s| s.split('&').next().unwrap_or(s))
            .filter(|s| is_youtube_video_id(s))
        {
            vid.to_string()
        } else {
            let clean_title = clean_search_title(&track.title);
            let clean_artist = clean_search_artist(&track.artist);
            innertube_search_verified_video_id(agent, &clean_title, &clean_artist, track.duration.max(0.0) as u32)?
        };

        let (audio_url, ua, _dur_ms, content_len) = innertube_player_audio_url(agent, &video_id)?;
        let bytes = download_range_chunked(agent, &audio_url, ua, content_len)?;
        if bytes.len() < 32_768 || bytes.get(4..8) != Some(b"ftyp") {
            warn!("InnerTube audio download invalid ({} bytes) for {}", bytes.len(), track.title);
            return None;
        }

        let part_path = out_path.with_extension("m4a.part");
        std::fs::write(&part_path, &bytes).ok()?;
        std::fs::rename(&part_path, out_path).ok()?;
        info!("Downloaded full track via InnerTube ({} bytes): {} - {}", bytes.len(), track.artist, track.title);
        Some(out_path.to_path_buf())
    }

    pub fn resolve_instant_audio_stream(&self, track: &Track) -> Option<(String, String, Option<u64>, PathBuf)> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(6))
            .timeout_read(std::time::Duration::from_secs(12))
            .build();
        let safe_id: String = track
            .id
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let final_path = self.cache_dir.join(format!("{}.m4a", safe_id));

        let vid_opt = if is_youtube_video_id(&track.id) {
            Some(track.id.clone())
        } else if let Some(vid) = track
            .stream_url
            .as_deref()
            .and_then(|s| s.split("v=").nth(1))
            .map(|s| s.split('&').next().unwrap_or(s))
            .filter(|s| is_youtube_video_id(s))
        {
            Some(vid.to_string())
        } else {
            let clean_title = clean_search_title(&track.title);
            let clean_artist = clean_search_artist(&track.artist);
            innertube_search_verified_video_id(&agent, &clean_title, &clean_artist, track.duration.max(0.0) as u32)
        };
        if let Some(video_id) = vid_opt {
            if let Some((audio_url, ua, _dur_ms, content_len)) = innertube_player_audio_url(&agent, &video_id) {
                return Some((audio_url, ua.to_string(), Some(content_len), final_path));
            }
        }
        if !cfg!(target_os = "android") {
            if let Ok(direct_url) = self.resolve_audio_stream_for_track(track) {
                if direct_url.starts_with("http") {
                    return Some((direct_url, "Mozilla/5.0".to_string(), None, final_path));
                }
            }
        }
        if let Some(saavn_url) = self.resolve_jiosaavn_stream_url(&agent, track) {
            return Some((saavn_url, "UPHOLD/1.0.8".to_string(), None, final_path));
        }
        None
    }

    pub fn resolve_music_video(&self, title: &str, artist: &str) -> Option<MusicVideoInfo> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(6))
            .timeout_read(std::time::Duration::from_secs(12))
            .build();
        let clean_title = clean_search_title(title);
        let clean_artist = clean_search_artist(artist);
        let query = format!("{} {} official music video", clean_artist, clean_title);
        let body = serde_json::json!({
            "query": query,
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250303.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            }
        });
        let resp = agent
            .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
            .set("Content-Type", "application/json")
            .set("User-Agent", "Mozilla/5.0")
            .send_json(body)
            .ok()?;
        let json: serde_json::Value = resp.into_json().ok()?;
        let mut found: Option<(String, String)> = None;
        fn walk_videos(v: &serde_json::Value, out: &mut Option<(String, String)>) {
            if out.is_some() {
                return;
            }
            if let Some(vr) = v.get("videoRenderer") {
                if let Some(vid) = vr.get("videoId").and_then(|x| x.as_str()) {
                    if is_youtube_video_id(vid) {
                        let t = vr
                            .pointer("/title/runs/0/text")
                            .and_then(|x| x.as_str())
                            .unwrap_or("Music Video")
                            .to_string();
                        *out = Some((vid.to_string(), t));
                        return;
                    }
                }
            }
            match v {
                serde_json::Value::Object(map) => {
                    for val in map.values() {
                        walk_videos(val, out);
                    }
                }
                serde_json::Value::Array(arr) => {
                    for val in arr {
                        walk_videos(val, out);
                    }
                }
                _ => {}
            }
        }
        walk_videos(&json, &mut found);
        let (video_id, video_title) = found?;
        let watch_url = format!("https://www.youtube.com/watch?v={}", video_id);
        let thumbnail_url = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id);
        #[allow(unused_mut)]
        let mut stream_url: Option<String> = None;
        #[cfg(not(target_os = "android"))]
        {
            let mut v_args = vec![
                "-f",
                "bestvideo[height<=720][ext=mp4]/best[height<=720][ext=mp4]/best[height<=720]",
                "-g",
                "--no-playlist",
                "--no-warnings",
            ];
            if let Some(rt) = Self::detect_js_runtime() {
                v_args.extend(["--js-runtimes", rt]);
            }
            let cookie_str = self.yt_cookies_path().map(|p| p.to_string_lossy().to_string());
            if let Some(ref cp) = cookie_str {
                v_args.extend(["--cookies", cp.as_str()]);
            }
            v_args.push(&watch_url);
            if let Ok(out) = hidden_command(&self.binary_path)
                .args(&v_args)
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(first) = s.lines().next().map(str::trim).filter(|l| l.starts_with("http")) {
                        stream_url = Some(first.to_string());
                    }
                }
            }
        }
        Some(MusicVideoInfo {
            video_id,
            title: video_title,
            watch_url,
            stream_url,
            thumbnail_url,
            is_snippet: false,
            start_sec: 0.0,
        })
    }

    pub fn resolve_video_snippet(&self, title: &str, artist: &str) -> Option<MusicVideoInfo> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout_read(std::time::Duration::from_secs(6))
            .build();
        let clean_title = clean_search_title(title);
        let clean_artist = clean_search_artist(artist);
        let query = format!("{} {}", clean_artist, clean_title).trim().to_string();
        let it_url = format!(
            "https://itunes.apple.com/search?term={}&entity=musicVideo&limit=8",
            encode_query_component(&query)
        );
        if let Ok(resp) = agent.get(&it_url).set("User-Agent", "UPHOLD/1.0.8").call() {
            if let Ok(json) = resp.into_json::<serde_json::Value>() {
                if let Some(arr) = json.get("results").and_then(|v| v.as_array()) {
                    let want_t = normalize_search_text(&clean_title);
                    for item in arr {
                        let Some(prev) = item.get("previewUrl").and_then(|v| v.as_str()).filter(|u| u.starts_with("http")) else {
                            continue;
                        };
                        let tr_name = item.get("trackName").and_then(|v| v.as_str()).unwrap_or(&clean_title);
                        let art_name = item.get("artistName").and_then(|v| v.as_str()).unwrap_or(&clean_artist);
                        if !artist_matches(art_name, &clean_artist) && !normalize_search_text(tr_name).contains(&want_t) {
                            continue;
                        }
                        let thumb = item
                            .get("artworkUrl100")
                            .and_then(|v| v.as_str())
                            .map(|u| u.replace("100x100bb", "600x600bb"))
                            .unwrap_or_default();
                        return Some(MusicVideoInfo {
                            video_id: format!("itunes-mv-{}", item.get("trackId").and_then(|v| v.as_i64()).unwrap_or(0)),
                            title: format!("{} — {} (Snippet)", tr_name, art_name),
                            watch_url: prev.to_string(),
                            stream_url: Some(prev.to_string()),
                            thumbnail_url: thumb,
                            is_snippet: true,
                            start_sec: 0.0,
                        });
                    }
                }
            }
        }

        if let Some(mut mv) = self.resolve_music_video(title, artist) {
            mv.is_snippet = true;
            mv.start_sec = 32.0;
            return Some(mv);
        }
        None
    }

    fn download_from_hifi_api(&self, base_url: &str, track: &Track) -> Option<PathBuf> {
        let base = base_url.trim_end_matches('/');
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout_read(std::time::Duration::from_secs(45))
            .build();

        let clean_title = clean_search_title(&track.title);
        let clean_artist = track.artist.split(',').next().unwrap_or(&track.artist).trim();
        let q = encode_query_component(&format!("{} {}", clean_artist, clean_title));
        let search_url = format!("{}/search/?s={}", base, q);

        let search_json: serde_json::Value = agent
            .get(&search_url)
            .set("User-Agent", "UPHOLD/1.0.0")
            .call()
            .ok()?
            .into_json()
            .ok()?;

        let items = search_json
            .pointer("/data/items")
            .or_else(|| search_json.pointer("/items"))
            .and_then(|v| v.as_array())?;
        let mut best_tid: Option<String> = None;
        let mut best_sc = i32::MIN;
        for item in items {
            let Some(tid_val) = item.get("id") else {
                continue;
            };
            let Some(tid_str) = tid_val.as_u64().map(|n| n.to_string()).or_else(|| tid_val.as_str().map(str::to_string)) else {
                continue;
            };
            let cand_title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let cand_artist = item
                .pointer("/artist/name")
                .or_else(|| item.pointer("/artists/0/name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let cand_dur = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let cand = SearchCandidate {
                video_id: tid_str.clone(),
                title: cand_title.to_string(),
                subtitle: cand_artist.to_string(),
                duration_sec: cand_dur,
            };
            let sc = score_track_candidate(&cand, &clean_title, clean_artist, track.duration.max(0.0) as u32);
            if sc > best_sc {
                best_sc = sc;
                best_tid = Some(tid_str);
            }
        }
        let tid = if best_sc >= 35 { best_tid? } else { return None; };

        let track_url = format!("{}/track/?id={}&quality=LOSSLESS", base, tid);
        let track_json: serde_json::Value = agent
            .get(&track_url)
            .set("User-Agent", "UPHOLD/1.0.0")
            .call()
            .ok()?
            .into_json()
            .ok()?;

        let mut direct_url = track_json
            .pointer("/data/OriginalTrackUrl")
            .or_else(|| track_json.pointer("/data/url"))
            .and_then(|v| v.as_str())
            .map(str::to_string);

        if direct_url.is_none() {
            if let Some(b64) = track_json.pointer("/data/manifest").and_then(|v| v.as_str()) {
                if let Some(decoded) = decode_base64_str(b64) {
                    if let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&decoded) {
                        direct_url = manifest
                            .pointer("/urls/0")
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                    }
                }
            }
        }

        let audio_url = direct_url.filter(|u| u.starts_with("http"))?;
        let resp = agent.get(&audio_url).set("User-Agent", "UPHOLD/1.0.0").call().ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).ok()?;
        if bytes.len() < 32_768 {
            return None;
        }

        let safe_id: String = track
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let ext = if bytes.starts_with(b"fLaC") { "flac" } else { "m4a" };
        let out_path = self.cache_dir.join(format!("{}.{}", safe_id, ext));
        let part_path = self.cache_dir.join(format!("{}.{}.part", safe_id, ext));
        std::fs::write(&part_path, &bytes).ok()?;
        std::fs::rename(&part_path, &out_path).ok()?;
        info!("Downloaded lossless track via hifi-api ({} bytes, {}): {} - {}", bytes.len(), ext, track.artist, track.title);
        Some(out_path)
    }

    fn extract_artists(&self, tracks: &[Track], query: &str) -> Vec<Artist> {
        let mut artist_map = std::collections::BTreeMap::<String, Vec<Track>>::new();
        for t in tracks {
            artist_map.entry(t.artist.clone()).or_default().push(t.clone());
        }

        let q = query.trim().to_lowercase();
        let q_words: Vec<&str> = q.split_whitespace().collect();
        let mut scored: Vec<(i32, usize, Artist)> = Vec::new();

        for (name, artist_tracks) in artist_map {
            let n_low = name.to_lowercase();
            let count = artist_tracks.len();
            let mut score: i32 = 0;
            if n_low == q {
                score += 1000;
            } else if n_low.contains(&q) || q.contains(&n_low) {
                score += 500;
            } else {
                for w in &q_words {
                    if w.len() >= 3 && n_low.contains(w) {
                        score += 120;
                    }
                }
            }
            score += (count as i32) * 40;

            scored.push((
                score,
                count,
                Artist {
                    id: format!("art-{}", n_low.replace(' ', "-")),
                    name: name.clone(),
                    image_url: None,
                    bio: Some(format!("{} tracks • Tap to open Artist Page", count)),
                    top_tracks: artist_tracks,
                    albums: Vec::new(),
                    is_followed: false,
                    monthly_listeners: None,
                },
            ));
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        scored.into_iter().map(|(_, _, a)| a).collect()
    }

    pub fn fetch_album_tracks(&self, album: &Album) -> Vec<Track> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(6))
            .timeout_read(std::time::Duration::from_secs(12))
            .build();

        let itunes_col_id = album
            .id
            .strip_prefix("itunes_alb_")
            .or_else(|| album.id.strip_prefix("itunes-alb-"));
        let dz_direct_id = album.id.strip_prefix("dz-alb-");

        let mut tracks_ordered: Vec<(u32, u32, Track)> = Vec::new();

        if let Some(col_id) = itunes_col_id {
            let url = format!("https://itunes.apple.com/lookup?id={}&entity=song&limit=200", col_id);
            if let Ok(resp) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.8").call() {
                if let Ok(json) = resp.into_json::<serde_json::Value>() {
                    if let Some(arr) = json.get("results").and_then(|r| r.as_array()) {
                        for item in arr {
                            if item.get("wrapperType").and_then(|v| v.as_str()) != Some("track") {
                                continue;
                            }
                            let Some(title) = item.get("trackName").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let artist = item.get("artistName").and_then(|v| v.as_str()).unwrap_or(&album.artist);
                            let dur_ms = item.get("trackTimeMillis").and_then(|v| v.as_u64()).unwrap_or(180_000);
                            let disc_no = item.get("discNumber").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                            let track_no = item
                                .get("trackNumber")
                                .and_then(|v| v.as_u64())
                                .unwrap_or((tracks_ordered.len() + 1) as u64) as u32;
                            let tid = item
                                .get("trackId")
                                .and_then(|v| v.as_u64())
                                .map(|id| format!("itunes-{}", id))
                                .unwrap_or_else(|| format!("alb_t_{}", tracks_ordered.len()));
                            let mut tr = Track::new(tid, title, artist);
                            tr.duration = (dur_ms as f64) / 1000.0;
                            tr.album = item
                                .get("collectionName")
                                .and_then(|v| v.as_str())
                                .map(str::to_string)
                                .or_else(|| Some(album.title.clone()));
                            tr.artwork_url = item
                                .get("artworkUrl100")
                                .and_then(|v| v.as_str())
                                .map(|s| s.replace("100x100bb", "600x600bb"))
                                .or_else(|| album.artwork_url.clone());
                            tracks_ordered.push((disc_no, track_no, tr));
                        }
                    }
                }
            }
        }

        if tracks_ordered.is_empty() {
            let dz_album_id = dz_direct_id.map(|s| s.to_string()).or_else(|| {
                let q = encode_query_component(&format!("{} {}", album.artist, album.title));
                let search_url = format!("https://api.deezer.com/search/album?q={}&limit=5", q);
                agent
                    .get(&search_url)
                    .set("User-Agent", "UPHOLD/1.0.8")
                    .call()
                    .ok()
                    .and_then(|r| r.into_json::<serde_json::Value>().ok())
                    .and_then(|j| {
                        let arr = j.get("data")?.as_array()?;
                        let want_title = normalize_search_text(&album.title);
                        let want_art = normalize_search_text(&album.artist);
                        let best = arr
                            .iter()
                            .find(|it| {
                                let t = normalize_search_text(it.get("title").and_then(|v| v.as_str()).unwrap_or(""));
                                let a = normalize_search_text(
                                    it.get("artist").and_then(|x| x.get("name")).and_then(|v| v.as_str()).unwrap_or(""),
                                );
                                (t == want_title || t.contains(&want_title) || want_title.contains(&t))
                                    && (want_art.is_empty() || a.contains(&want_art) || want_art.contains(&a))
                            })
                            .or_else(|| arr.first())?;
                        best.get("id").and_then(|id| id.as_u64()).map(|id| id.to_string())
                    })
            });

            if let Some(dz_id) = dz_album_id {
                let mut next_url = Some(format!("https://api.deezer.com/album/{}/tracks?limit=100", dz_id));
                let mut pages = 0usize;
                while let Some(url) = next_url.take() {
                    if pages >= 5 {
                        break;
                    }
                    pages += 1;
                    let Ok(r) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.8").call() else {
                        break;
                    };
                    let Ok(j) = r.into_json::<serde_json::Value>() else {
                        break;
                    };
                    if let Some(arr) = j.get("data").and_then(|d| d.as_array()) {
                        for item in arr {
                            let Some(title) = item.get("title").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let tid = item
                                .get("id")
                                .and_then(|v| v.as_u64())
                                .map(|n| format!("dz-{}", n))
                                .unwrap_or_else(|| format!("dz-alb-t-{}", tracks_ordered.len()));
                            let artist = item
                                .get("artist")
                                .and_then(|a| a.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(&album.artist);
                            let dur = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(180.0);
                            let disc_no = item.get("disk_number").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                            let track_no = item
                                .get("track_position")
                                .and_then(|v| v.as_u64())
                                .unwrap_or((tracks_ordered.len() + 1) as u64) as u32;
                            let mut tr = Track::new(tid, title.to_string(), artist.to_string());
                            tr.duration = dur;
                            tr.album = Some(album.title.clone());
                            tr.artwork_url = album.artwork_url.clone();
                            tr.source = "deezer".to_string();
                            tracks_ordered.push((disc_no, track_no, tr));
                        }
                    }
                    next_url = j.get("next").and_then(|v| v.as_str()).map(|s| s.to_string());
                }
            }
        }

        if tracks_ordered.is_empty() && itunes_col_id.is_none() {
            let q = encode_query_component(&format!("{} {}", album.artist, album.title));
            let url = format!("https://itunes.apple.com/search?term={}&media=music&entity=song&limit=60", q);
            if let Ok(resp) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.8").call() {
                if let Ok(json) = resp.into_json::<serde_json::Value>() {
                    if let Some(arr) = json.get("results").and_then(|r| r.as_array()) {
                        let alb_low = normalize_search_text(&album.title);
                        for item in arr {
                            if item.get("wrapperType").and_then(|v| v.as_str()) != Some("track") {
                                continue;
                            }
                            let Some(title) = item.get("trackName").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let col = normalize_search_text(item.get("collectionName").and_then(|v| v.as_str()).unwrap_or(""));
                            if !col.is_empty() && !col.contains(&alb_low) && !alb_low.contains(&col) {
                                continue;
                            }
                            let artist = item.get("artistName").and_then(|v| v.as_str()).unwrap_or(&album.artist);
                            let dur_ms = item.get("trackTimeMillis").and_then(|v| v.as_u64()).unwrap_or(180_000);
                            let disc_no = item.get("discNumber").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                            let track_no = item
                                .get("trackNumber")
                                .and_then(|v| v.as_u64())
                                .unwrap_or((tracks_ordered.len() + 1) as u64) as u32;
                            let tid = item
                                .get("trackId")
                                .and_then(|v| v.as_u64())
                                .map(|id| format!("itunes-{}", id))
                                .unwrap_or_else(|| format!("alb_t_{}", tracks_ordered.len()));
                            let mut tr = Track::new(tid, title, artist);
                            tr.duration = (dur_ms as f64) / 1000.0;
                            tr.album = item
                                .get("collectionName")
                                .and_then(|v| v.as_str())
                                .map(str::to_string)
                                .or_else(|| Some(album.title.clone()));
                            tr.artwork_url = item
                                .get("artworkUrl100")
                                .and_then(|v| v.as_str())
                                .map(|s| s.replace("100x100bb", "600x600bb"))
                                .or_else(|| album.artwork_url.clone());
                            tracks_ordered.push((disc_no, track_no, tr));
                        }
                    }
                }
            }
        }

        if tracks_ordered.is_empty() {
            let q = encode_query_component(&format!("release:\"{}\" AND artist:\"{}\"", album.title, album.artist));
            let mb_rel_url = format!("https://musicbrainz.org/ws/2/release/?query={}&fmt=json&limit=1", q);
            if let Ok(r) = agent
                .get(&mb_rel_url)
                .set("User-Agent", "UPHOLD/1.0.8 ( https://upld.top )")
                .call()
            {
                if let Ok(j) = r.into_json::<serde_json::Value>() {
                    if let Some(mbid) = j
                        .get("releases")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|rel| rel.get("id"))
                        .and_then(|v| v.as_str())
                    {
                        let mb_tr_url = format!(
                            "https://musicbrainz.org/ws/2/release/{}?inc=recordings+artist-credits&fmt=json",
                            mbid
                        );
                        if let Ok(r2) = agent
                            .get(&mb_tr_url)
                            .set("User-Agent", "UPHOLD/1.0.8 ( https://upld.top )")
                            .call()
                        {
                            if let Ok(j2) = r2.into_json::<serde_json::Value>() {
                                if let Some(media) = j2.get("media").and_then(|v| v.as_array()) {
                                    for (mi, m) in media.iter().enumerate() {
                                        let disc_no = m.get("position").and_then(|v| v.as_u64()).unwrap_or((mi + 1) as u64) as u32;
                                        if let Some(arr) = m.get("tracks").and_then(|v| v.as_array()) {
                                            for (ti, item) in arr.iter().enumerate() {
                                                let Some(title) = item.get("title").and_then(|v| v.as_str()) else {
                                                    continue;
                                                };
                                                let track_no = item.get("position").and_then(|v| v.as_u64()).unwrap_or((ti + 1) as u64) as u32;
                                                let tid = item
                                                    .get("id")
                                                    .and_then(|v| v.as_str())
                                                    .map(|s| format!("mb-{}", s))
                                                    .unwrap_or_else(|| format!("mb-alb-t-{}", tracks_ordered.len()));
                                                let dur = item
                                                    .get("length")
                                                    .and_then(|v| v.as_f64())
                                                    .map(|ms| ms / 1000.0)
                                                    .unwrap_or(180.0);
                                                let mut tr = Track::new(tid, title.to_string(), album.artist.clone());
                                                tr.duration = dur;
                                                tr.album = Some(album.title.clone());
                                                tr.artwork_url = album.artwork_url.clone();
                                                tr.source = "musicbrainz".to_string();
                                                tracks_ordered.push((disc_no, track_no, tr));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        tracks_ordered.sort_by_key(|(d, t, _)| (*d, *t));
        tracks_ordered.into_iter().map(|(_, _, tr)| tr).collect()
    }

    fn extract_albums(&self, tracks: &[Track], _query: &str) -> Vec<Album> {
        let mut album_map = std::collections::BTreeMap::<String, (String, Vec<Track>)>::new();
        for t in tracks {
            if let Some(alb) = &t.album {
                album_map.entry(alb.clone()).or_insert_with(|| (t.artist.clone(), Vec::new())).1.push(t.clone());
            }
        }

        let mut result = Vec::new();
        for (title, (artist, alb_tracks)) in album_map {
            let img = alb_tracks.first().and_then(|t| t.artwork_url.clone());
            result.push(Album {
                id: format!("alb-{}", title.to_lowercase().replace(' ', "-")),
                title,
                artist,
                year: Some(2023),
                artwork_url: img,
                track_count: alb_tracks.len(),
                tracks: alb_tracks,
            });
        }
        result
    }

fn parse_compact_listener_count(raw: &str) -> Option<u64> {
    let token = raw
        .split_whitespace()
        .find(|w| w.chars().any(|c| c.is_ascii_digit()))?;
    let clean = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
    let upper = clean.to_ascii_uppercase();
    let (num_str, mult) = if let Some(s) = upper.strip_suffix('B') {
        (s, 1_000_000_000.0)
    } else if let Some(s) = upper.strip_suffix('M') {
        (s, 1_000_000.0)
    } else if let Some(s) = upper.strip_suffix('K') {
        (s, 1_000.0)
    } else {
        (upper.as_str(), 1.0)
    };
    let digits_only: String = num_str
        .chars()
        .filter(|&c| c.is_ascii_digit() || c == '.')
        .collect();
    let val = digits_only.parse::<f64>().ok()?;
    if val <= 0.0 {
        None
    } else {
        Some((val * mult).round() as u64)
    }
}

fn fetch_ytm_monthly_listeners(artist_name: &str) -> Option<u64> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(4))
        .timeout_read(std::time::Duration::from_secs(6))
        .build();
    let search_body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20241106.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": artist_name,
        "params": "EgWKAQIgAWoKEAkQChADEAUQBA%3D%3D"
    });
    let r1 = agent
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(search_body)
        .ok()?;
    let j1: serde_json::Value = r1.into_json().ok()?;

    fn find_artist_browse_id(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(bid) = map.get("browseId").and_then(|b| b.as_str()) {
                    if bid.starts_with("UC") {
                        return Some(bid.to_string());
                    }
                }
                for val in map.values() {
                    if let Some(found) = find_artist_browse_id(val) {
                        return Some(found);
                    }
                }
                None
            }
            serde_json::Value::Array(arr) => {
                for val in arr {
                    if let Some(found) = find_artist_browse_id(val) {
                        return Some(found);
                    }
                }
                None
            }
            _ => None,
        }
    }

    let browse_id = find_artist_browse_id(&j1)?;
    let browse_body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20241106.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "browseId": browse_id
    });
    let r2 = agent
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(browse_body)
        .ok()?;
    let j2: serde_json::Value = r2.into_json().ok()?;
    let text = j2
        .pointer("/header/musicImmersiveHeaderRenderer/monthlyListenerCount/runs/0/text")
        .or_else(|| j2.pointer("/header/musicVisualHeaderRenderer/monthlyListenerCount/runs/0/text"))
        .or_else(|| j2.pointer("/microformat/microformatDataRenderer/description"))
        .and_then(|v| v.as_str())?;
    Self::parse_compact_listener_count(text)
}

    pub fn fetch_artist_profile(&self, artist_name: &str) -> Artist {
        let clean_name = uphold_core::primary_artist_name(artist_name);
        let query_name = if clean_name.is_empty() { artist_name.trim() } else { clean_name };
        let q_low = query_name.to_lowercase();
        let encoded = encode_query_component(query_name);

        let (it_res, dz_res, ytm_listeners) = std::thread::scope(|s| {
            let h_it = s.spawn(|| -> (Vec<Track>, Vec<Album>) {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(std::time::Duration::from_secs(6))
                    .timeout_read(std::time::Duration::from_secs(12))
                    .build();
                let mut tracks = Vec::new();
                let mut albums = Vec::new();
                let mut seen_alb = std::collections::HashSet::new();

                let artist_lookup_url = format!(
                    "https://itunes.apple.com/search?term={}&entity=musicArtist&limit=5",
                    encoded
                );
                let mut itunes_artist_id: Option<i64> = None;
                if let Ok(resp) = agent.get(&artist_lookup_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                    if let Ok(json) = resp.into_json::<serde_json::Value>() {
                        if let Some(arr) = json.get("results").and_then(|v| v.as_array()) {
                            let best = arr
                                .iter()
                                .find(|it| {
                                    it.get("artistName")
                                        .and_then(|v| v.as_str())
                                        .map(|n| normalize_search_text(n) == normalize_search_text(query_name))
                                        .unwrap_or(false)
                                })
                                .or_else(|| {
                                    arr.iter().find(|it| {
                                        it.get("artistName")
                                            .and_then(|v| v.as_str())
                                            .map(|n| artist_matches(n, query_name))
                                            .unwrap_or(false)
                                    })
                                });
                            itunes_artist_id = best.and_then(|b| b.get("artistId")).and_then(|v| v.as_i64());
                        }
                    }
                }

                let songs_url = if let Some(aid) = itunes_artist_id {
                    format!("https://itunes.apple.com/lookup?id={}&entity=song&limit=50", aid)
                } else {
                    format!("https://itunes.apple.com/search?term={}&entity=song&limit=35", encoded)
                };
                if let Ok(resp) = agent.get(&songs_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                    if let Ok(json) = resp.into_json::<serde_json::Value>() {
                        if let Some(arr) = json.get("results").and_then(|v| v.as_array()) {
                            for item in arr {
                                if item.get("wrapperType").and_then(|v| v.as_str()) != Some("track") {
                                    continue;
                                }
                                let Some(title) = item.get("trackName").and_then(|v| v.as_str()) else {
                                    continue;
                                };
                                let art_name = item.get("artistName").and_then(|v| v.as_str()).unwrap_or(query_name);
                                if itunes_artist_id.is_none() && !artist_matches(art_name, query_name) {
                                    continue;
                                }
                                let tid = item
                                    .get("trackId")
                                    .and_then(|v| v.as_i64())
                                    .map(|id| format!("itunes-{}", id))
                                    .unwrap_or_else(|| format!("itunes-{}", encode_query_component(title)));
                                let mut tr = Track::new(tid, title, art_name);
                                tr.album = item.get("collectionName").and_then(|v| v.as_str()).map(|s| s.to_string());
                                tr.duration = item.get("trackTimeMillis").and_then(|v| v.as_f64()).map(|ms| ms / 1000.0).unwrap_or(0.0);
                                tr.artwork_url = item.get("artworkUrl100").and_then(|v| v.as_str()).map(|u| u.replace("100x100bb", "600x600bb"));
                                tr.source = "itunes".to_string();
                                tracks.push(tr);
                            }
                        }
                    }
                }

                let alb_url = if let Some(aid) = itunes_artist_id {
                    format!("https://itunes.apple.com/lookup?id={}&entity=album&limit=200", aid)
                } else {
                    format!("https://itunes.apple.com/search?term={}&entity=album&limit=50", encoded)
                };
                if let Ok(resp) = agent.get(&alb_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                    if let Ok(json) = resp.into_json::<serde_json::Value>() {
                        if let Some(arr) = json.get("results").and_then(|v| v.as_array()) {
                            for item in arr {
                                if item.get("wrapperType").and_then(|v| v.as_str()) != Some("collection") {
                                    continue;
                                }
                                let Some(title) = item.get("collectionName").and_then(|v| v.as_str()) else {
                                    continue;
                                };
                                let art_name = item.get("artistName").and_then(|v| v.as_str()).unwrap_or(query_name);
                                if itunes_artist_id.is_none() && !artist_matches(art_name, query_name) {
                                    continue;
                                }
                                let norm_t = normalize_search_text(title);
                                if !seen_alb.insert(norm_t) {
                                    continue;
                                }
                                let id = item
                                    .get("collectionId")
                                    .and_then(|v| v.as_i64())
                                    .map(|n| format!("itunes-alb-{}", n))
                                    .unwrap_or_else(|| format!("alb-{}", title.to_lowercase().replace(' ', "-")));
                                let artwork_url = item
                                    .get("artworkUrl100")
                                    .and_then(|v| v.as_str())
                                    .map(|u| u.replace("100x100bb", "600x600bb"));
                                let track_count = item.get("trackCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                let year = item
                                    .get("releaseDate")
                                    .and_then(|v| v.as_str())
                                    .and_then(|d| d.get(0..4))
                                    .and_then(|y| y.parse::<u32>().ok());
                                albums.push(Album {
                                    id,
                                    title: title.to_string(),
                                    artist: art_name.to_string(),
                                    year,
                                    artwork_url,
                                    track_count,
                                    tracks: Vec::new(),
                                });
                            }
                        }
                    }
                }
                (tracks, albums)
            });

            let h_dz = s.spawn(|| -> (Option<String>, Option<u64>, Vec<Track>, Vec<Album>) {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(std::time::Duration::from_secs(6))
                    .timeout_read(std::time::Duration::from_secs(12))
                    .build();
                let dz_img;
                let dz_fans;
                let mut tracks = Vec::new();
                let mut albums = Vec::new();

                let dz_art_url = format!("https://api.deezer.com/search/artist?q={}&limit=5", encoded);
                let Ok(resp) = agent.get(&dz_art_url).set("User-Agent", "UPHOLD/1.0.8").call() else {
                    return (None, None, tracks, albums);
                };
                let Ok(json) = resp.into_json::<serde_json::Value>() else {
                    return (None, None, tracks, albums);
                };
                let Some(items) = json.get("data").and_then(|v| v.as_array()) else {
                    return (None, None, tracks, albums);
                };
                let best = items
                    .iter()
                    .find(|it| {
                        it.get("name")
                            .and_then(|n| n.as_str())
                            .map(|n| normalize_search_text(n) == normalize_search_text(query_name))
                            .unwrap_or(false)
                    })
                    .or_else(|| {
                        items.iter().find(|it| {
                            it.get("name")
                                .and_then(|n| n.as_str())
                                .map(|n| artist_matches(n, query_name))
                                .unwrap_or(false)
                        })
                    });
                let Some(art_obj) = best else {
                    return (None, None, tracks, albums);
                };
                dz_img = art_obj
                    .get("picture_xl")
                    .or_else(|| art_obj.get("picture_big"))
                    .or_else(|| art_obj.get("picture_medium"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                dz_fans = art_obj.get("nb_fan").and_then(|v| v.as_u64()).filter(|&n| n > 0);
                let Some(dz_id) = art_obj.get("id").and_then(|v| v.as_u64()) else {
                    return (dz_img, dz_fans, tracks, albums);
                };

                let top_url = format!("https://api.deezer.com/artist/{}/top?limit=50", dz_id);
                if let Ok(r2) = agent.get(&top_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                    if let Ok(j2) = r2.into_json::<serde_json::Value>() {
                        if let Some(tracks_arr) = j2.get("data").and_then(|v| v.as_array()) {
                            for tr in tracks_arr {
                                let Some(title) = tr.get("title").and_then(|v| v.as_str()) else {
                                    continue;
                                };
                                let tid = tr
                                    .get("id")
                                    .and_then(|v| v.as_u64())
                                    .map(|n| format!("dz-{}", n))
                                    .unwrap_or_else(|| format!("dz-{}", title.to_lowercase().replace(' ', "-")));
                                let aname = tr
                                    .get("artist")
                                    .and_then(|a| a.get("name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(query_name);
                                let alb_title = tr.get("album").and_then(|a| a.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string());
                                let art_url = tr
                                    .get("album")
                                    .and_then(|a| a.get("cover_big").or_else(|| a.get("cover_medium")))
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string());
                                let dur = tr.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let mut track = Track::new(tid, title.to_string(), aname.to_string());
                                track.album = alb_title;
                                track.duration = dur;
                                track.artwork_url = art_url;
                                track.source = "deezer".to_string();
                                tracks.push(track);
                            }
                        }
                    }
                }

                let mut next_alb_url = Some(format!("https://api.deezer.com/artist/{}/albums?limit=100", dz_id));
                let mut pages = 0usize;
                while let Some(url) = next_alb_url.take() {
                    if pages >= 3 {
                        break;
                    }
                    pages += 1;
                    let Ok(r3) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.8").call() else {
                        break;
                    };
                    let Ok(j3) = r3.into_json::<serde_json::Value>() else {
                        break;
                    };
                    if let Some(alb_arr) = j3.get("data").and_then(|v| v.as_array()) {
                        for al in alb_arr {
                            let Some(title) = al.get("title").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let aid = al
                                .get("id")
                                .and_then(|v| v.as_u64())
                                .map(|n| format!("dz-alb-{}", n))
                                .unwrap_or_else(|| format!("alb-{}", title.to_lowercase().replace(' ', "-")));
                            let art_url = al
                                .get("cover_big")
                                .or_else(|| al.get("cover_medium"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let year = al
                                .get("release_date")
                                .and_then(|v| v.as_str())
                                .and_then(|d| d.get(0..4))
                                .and_then(|y| y.parse::<u32>().ok());
                            let nb_tracks = al.get("nb_tracks").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                            albums.push(Album {
                                id: aid,
                                title: title.to_string(),
                                artist: query_name.to_string(),
                                year,
                                artwork_url: art_url,
                                track_count: nb_tracks,
                                tracks: Vec::new(),
                            });
                        }
                    }
                    next_alb_url = j3.get("next").and_then(|v| v.as_str()).map(|s| s.to_string());
                }

                (dz_img, dz_fans, tracks, albums)
            });

            let h_ytm = s.spawn(|| -> Option<u64> {
                Self::fetch_ytm_monthly_listeners(query_name)
            });

            (
                h_it.join().unwrap_or_default(),
                h_dz.join().unwrap_or_else(|_| (None, None, Vec::new(), Vec::new())),
                h_ytm.join().unwrap_or(None),
            )
        });

        let (it_tracks, it_albums) = it_res;
        let (dz_artist_img, dz_fans, dz_tracks, dz_albums) = dz_res;
        let monthly_listeners = ytm_listeners.or(dz_fans);

        let mut merged_tracks = Vec::with_capacity(dz_tracks.len() + it_tracks.len());
        merged_tracks.extend(dz_tracks);
        merged_tracks.extend(it_tracks);
        let mut top_tracks = dedupe_and_rank_search_tracks(merged_tracks, query_name, 40);

        let mut albums = Vec::new();
        let mut seen_albums = std::collections::HashSet::new();
        for al in it_albums.into_iter().chain(dz_albums.into_iter()) {
            let key = normalize_search_text(&al.title);
            if !key.is_empty() && seen_albums.insert(key) {
                albums.push(al);
            }
        }
        albums.sort_by(|a, b| b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0)));

        if top_tracks.is_empty() && !cfg!(target_os = "android") {
            let search_target = music_search_url(query_name);
            if let Ok(out) = hidden_command(&self.binary_path)
                .args(&[
                    "--dump-json",
                    "--playlist-items",
                    "1:15",
                    "--match-filter",
                    SONG_MATCH_FILTER,
                    "--no-warnings",
                    "--no-check-certificates",
                    &search_target,
                ])
                .output()
            {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        if let Ok(entry) = serde_json::from_str::<YtDlpEntry>(line) {
                            if let Some(id) = entry.id {
                                let title = entry.track.or(entry.title).unwrap_or_else(|| "Unknown Track".into());
                                let artist = entry
                                    .artist
                                    .or(entry.uploader)
                                    .or(entry.channel)
                                    .unwrap_or_else(|| query_name.to_string());
                                if !artist_matches(&artist, query_name) {
                                    continue;
                                }
                                let mut track = Track::new(id.clone(), title, artist);
                                track.album = entry.album;
                                track.duration = entry.duration.unwrap_or(0.0);
                                track.artwork_url = entry.thumbnail;
                                track.source = "ytdlp".to_string();
                                top_tracks.push(track);
                            }
                        }
                    }
                }
            }
        }
        if albums.is_empty() {
            albums = self.extract_albums(&top_tracks, query_name);
        }

        let image_url = dz_artist_img
            .or_else(|| albums.first().and_then(|a| a.artwork_url.clone()))
            .or_else(|| top_tracks.first().and_then(|t| t.artwork_url.clone()));

        let bio = Some(format!(
            "{} top tracks • {} releases",
            top_tracks.len(),
            albums.len()
        ));

        Artist {
            id: format!("art-{}", q_low.replace(' ', "-")),
            name: query_name.to_string(),
            image_url,
            bio,
            top_tracks,
            albums,
            is_followed: false,
            monthly_listeners,
        }
    }

    fn simulate_search_results(&self, query: &str) -> Vec<Track> {
        let q = query.to_lowercase();
        if q.contains("neighbour") || q.contains("weather") || q.contains("reflect") {
            vec![
                Track {
                    id: "ytdlp-sweater-weather".into(),
                    title: "Sweater Weather".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("I Love You.".into()),
                    duration: 240.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1518709268805-4e9042af9f23?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: true,
                    play_count: 140,
                    source: "ytdlp".into(),
                },
                Track {
                    id: "ytdlp-reflections".into(),
                    title: "Reflections".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("Hard To Imagine The Neighbourhood Ever Changing".into()),
                    duration: 244.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1511671782779-c97d3d27a1d4?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: true,
                    play_count: 98,
                    source: "ytdlp".into(),
                },
                Track {
                    id: "ytdlp-softcore".into(),
                    title: "Softcore".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("Hard To Imagine The Neighbourhood Ever Changing".into()),
                    duration: 208.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1514525253161-7a46d19cd819?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 76,
                    source: "ytdlp".into(),
                },
                Track {
                    id: "ytdlp-daddy-issues".into(),
                    title: "Daddy Issues".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("Wiped Out!".into()),
                    duration: 260.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1470225620780-dba8ba36b745?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 54,
                    source: "ytdlp".into(),
                },
                Track {
                    id: "ytdlp-a-little-death".into(),
                    title: "A Little Death".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("Thank You,".into()),
                    duration: 210.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1508700115892-45ecd05ae2ad?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 31,
                    source: "ytdlp".into(),
                },
                Track {
                    id: "ytdlp-afraid".into(),
                    title: "Afraid".into(),
                    artist: "The Neighbourhood".into(),
                    album: Some("I Love You.".into()),
                    duration: 250.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1492684223066-81342ee5ff30?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 22,
                    source: "ytdlp".into(),
                },
            ]
        } else {
            vec![
                Track {
                    id: format!("sim-{}", q.replace(' ', "-")),
                    title: query.trim().to_string(),
                    artist: "Featured Artist".into(),
                    album: Some("Studio Singles".into()),
                    duration: 215.0,
                    artwork_url: Some("https://images.unsplash.com/photo-1518709268805-4e9042af9f23?w=500&q=80".into()),
                    stream_url: None,
                    local_path: None,
                    is_local: false,
                    liked: false,
                    play_count: 10,
                    source: "ytdlp".into(),
                }
            ]
        }
    }
}

fn decode_base64_str(input: &str) -> Option<String> {
    let mut vals = [0u8; 4];
    let mut count = 0usize;
    let mut pad = 0usize;
    let mut out = Vec::new();
    for b in input.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if b == b'=' {
            vals[count] = 0;
            pad += 1;
            count += 1;
        } else {
            let v = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            vals[count] = v;
            count += 1;
        }
        if count == 4 {
            out.push((vals[0] << 2) | (vals[1] >> 4));
            if pad < 2 {
                out.push((vals[1] << 4) | (vals[2] >> 2));
            }
            if pad < 1 {
                out.push((vals[2] << 6) | vals[3]);
            }
            count = 0;
            pad = 0;
        }
    }
    String::from_utf8(out).ok()
}

fn is_youtube_video_id(id: &str) -> bool {
    id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

struct SearchCandidate {
    video_id: String,
    title: String,
    subtitle: String,
    duration_sec: u32,
}

fn collect_runs_text(val: &serde_json::Value) -> String {
    if let Some(s) = val.get("simpleText").and_then(|v| v.as_str()) {
        return s.to_string();
    }
    if let Some(runs) = val.get("runs").and_then(|v| v.as_array()) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("");
    }
    String::new()
}

fn parse_mm_ss(text: &str) -> Option<u32> {
    for tok in text.split(|c: char| !c.is_ascii_digit() && c != ':') {
        let parts: Vec<&str> = tok.split(':').collect();
        if parts.len() == 2 {
            if let (Ok(m), Ok(s)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                if s < 60 {
                    return Some(m * 60 + s);
                }
            }
        }
    }
    None
}

fn collect_search_candidates(val: &serde_json::Value, out: &mut Vec<SearchCandidate>) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                let vid = item
                    .pointer("/playlistItemData/videoId")
                    .or_else(|| {
                        item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
                    })
                    .and_then(|v| v.as_str())
                    .filter(|id| is_youtube_video_id(id));
                if let Some(video_id) = vid {
                    let cols = item.get("flexColumns").and_then(|v| v.as_array());
                    let title = cols
                        .and_then(|c| c.first())
                        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                        .map(collect_runs_text)
                        .unwrap_or_default();
                    let subtitle = cols
                        .map(|c| {
                            c.iter()
                                .skip(1)
                                .filter_map(|col| col.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                                .map(collect_runs_text)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    let duration_sec = parse_mm_ss(&subtitle).unwrap_or(0);
                    out.push(SearchCandidate {
                        video_id: video_id.to_string(),
                        title,
                        subtitle,
                        duration_sec,
                    });
                }
            }
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(video_id) = vr.get("videoId").and_then(|v| v.as_str()).filter(|id| is_youtube_video_id(id)) {
                    let title = vr.get("title").map(collect_runs_text).unwrap_or_default();
                    let owner = vr
                        .get("ownerText")
                        .or_else(|| vr.get("longBylineText"))
                        .map(collect_runs_text)
                        .unwrap_or_default();
                    let dur = vr
                        .get("lengthText")
                        .map(collect_runs_text)
                        .and_then(|s| parse_mm_ss(&s))
                        .unwrap_or(0);
                    out.push(SearchCandidate {
                        video_id: video_id.to_string(),
                        title,
                        subtitle: owner,
                        duration_sec: dur,
                    });
                }
            }
            for v in map.values() {
                collect_search_candidates(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_search_candidates(v, out);
            }
        }
        _ => {}
    }
}

fn norm_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(str::to_string)
        .collect()
}

fn score_track_candidate(
    cand: &SearchCandidate,
    expected_title: &str,
    expected_artist: &str,
    expected_dur_sec: u32,
) -> i32 {
    let ct = cand.title.to_lowercase();
    let cs = cand.subtitle.to_lowercase();
    let combined = format!("{} {}", ct, cs);
    let et = expected_title.to_lowercase();
    let ea = expected_artist.to_lowercase();
    let exp_combined = format!("{} {}", et, ea);

    let strip_paren = |s: &str| -> String {
        s.split('(').next().unwrap_or(s).split('[').next().unwrap_or(s).trim().to_string()
    };
    let core_et = strip_paren(&et);
    let core_ct = strip_paren(&ct);
    let core_et_toks = norm_tokens(&core_et);
    let core_ct_toks = norm_tokens(&core_ct);
    if !core_et_toks.is_empty() {
        let core_hits = core_et_toks.iter().filter(|w| core_ct_toks.contains(w)).count();
        if core_hits * 10 < core_et_toks.len() * 7 {
            return -200;
        }
    }

    let mut score: i32 = 0;

    let et_toks = norm_tokens(&et);
    let ct_toks = norm_tokens(&ct);
    if !et_toks.is_empty() && ct_toks == et_toks {
        score += 65;
    } else if !core_et.is_empty() && core_ct == core_et {
        score += 55;
    } else if !et.is_empty() && ct.contains(&et) {
        score += 48;
    } else if !et_toks.is_empty() {
        let hits = et_toks.iter().filter(|w| ct_toks.contains(w)).count();
        if hits == et_toks.len() {
            score += 42;
        } else if hits == 0 {
            return -200;
        } else {
            score += ((hits * 25) / et_toks.len()) as i32;
        }
    }

    if !ea.is_empty() {
        let aliases = split_artist_aliases(expected_artist);
        let cs_clean = cs.replace(" - topic", "").trim().to_string();
        let exact_or_sub = aliases
            .iter()
            .any(|al| cs_clean == *al || cs.contains(al.as_str()) || ct.contains(al.as_str()));
        if cs_clean == ea || cs.contains(&ea) || ct.contains(&ea) || exact_or_sub {
            score += 55;
        } else {
            let ea_toks = norm_tokens(&ea);
            let hits = ea_toks.iter().filter(|w| combined.contains(w.as_str())).count();
            if ea_toks.is_empty() || hits == 0 {
                score -= 75;
            } else if hits == ea_toks.len() {
                score += 38;
            } else {
                score -= 20;
            }
        }
    }

    if cs.contains(" - topic") || cs.contains("official") || ct.contains("official audio") {
        score += 18;
    }

    const REJECT_MODS: &[&str] = &[
        "cover",
        "covered by",
        "karaoke",
        "instrumental",
        "nightcore",
        "slowed",
        "reverb",
        "sped up",
        "8d audio",
        "remix",
        "acoustic",
        "piano version",
        "guitar cover",
        "vocal cover",
        "drum cover",
        "bass cover",
        "acapella",
        "a cappella",
        "tribute",
        "reaction",
        "tutorial",
        "parody",
        "lofi",
        "lo-fi",
        "mashup",
        "bootleg",
        "remake",
        "soundalike",
        "music box",
        "8-bit",
        "8 bit",
        "phonk",
        "tiktok",
        "live",
        "unplugged",
    ];
    for m in REJECT_MODS {
        if combined.contains(m) && !exp_combined.contains(m) {
            score -= 120;
            break;
        }
    }

    const VERSION_MODS: &[&str] = &[
        "demo",
        "live",
        "remix",
        "acoustic",
        "instrumental",
        "unplugged",
        "radio edit",
        "extended",
        "cover",
    ];
    for vm in VERSION_MODS {
        if et.contains(vm) {
            if combined.contains(vm) {
                score += 45;
            } else {
                score -= 55;
            }
        }
    }

    if expected_dur_sec > 0 && cand.duration_sec > 0 {
        let diff = expected_dur_sec.abs_diff(cand.duration_sec);
        if diff <= 8 {
            score += 25;
        } else if diff <= 20 {
            score += 8;
        } else if diff > 40 {
            score -= 45;
        }
    }

    score
}

fn innertube_search_verified_video_id(
    agent: &ureq::Agent,
    expected_title: &str,
    expected_artist: &str,
    expected_dur_sec: u32,
) -> Option<String> {
    let aliases = split_artist_aliases(expected_artist);
    let mut queries = Vec::new();
    if aliases.is_empty() {
        queries.push(expected_title.trim().to_string());
    } else {
        queries.push(format!("{} {}", aliases.join(" "), expected_title).trim().to_string());
        for al in aliases.iter().rev() {
            let q = format!("{} {}", al, expected_title).trim().to_string();
            if !queries.contains(&q) {
                queries.push(q);
            }
        }
    }
    let mut best: Option<(i32, String)> = None;

    for q in queries.iter().take(3) {
        let ytm_body = serde_json::json!({
            "query": q,
            "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV",
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20250303.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            }
        });
        if let Ok(resp) = agent
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .set("Content-Type", "application/json")
            .set("User-Agent", "Mozilla/5.0")
            .set("Origin", "https://music.youtube.com")
            .set("Referer", "https://music.youtube.com/")
            .send_json(ytm_body)
        {
            if let Ok(json) = resp.into_json::<serde_json::Value>() {
                let mut cands = Vec::new();
                collect_search_candidates(&json, &mut cands);
                for c in &cands {
                    let sc = score_track_candidate(c, expected_title, expected_artist, expected_dur_sec);
                    if best.as_ref().map_or(true, |(bs, _)| sc > *bs) {
                        best = Some((sc, c.video_id.clone()));
                    }
                }
                if let Some((sc, ref id)) = best {
                    if sc >= 80 {
                        return Some(id.clone());
                    }
                }
            }
        }
    }

    let primary_q = queries.first().cloned().unwrap_or_default();
    let yt_body = serde_json::json!({
        "query": format!("{} official audio", primary_q),
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250301.00.00",
                "hl": "en",
                "gl": "US"
            }
        }
    });
    if let Ok(resp) = agent
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(yt_body)
    {
        if let Ok(json) = resp.into_json::<serde_json::Value>() {
            let mut cands = Vec::new();
            collect_search_candidates(&json, &mut cands);
            for c in &cands {
                let sc = score_track_candidate(c, expected_title, expected_artist, expected_dur_sec);
                if best.as_ref().map_or(true, |(bs, _)| sc > *bs) {
                    best = Some((sc, c.video_id.clone()));
                }
            }
        }
    }

    best.filter(|(sc, _)| *sc >= 30).map(|(_, id)| id)
}

fn download_range_chunked(
    agent: &ureq::Agent,
    url: &str,
    ua: &str,
    content_len: u64,
) -> Option<Vec<u8>> {
    const CHUNK: u64 = 524_288;
    let mut out = if content_len > 0 {
        Vec::with_capacity(content_len as usize)
    } else {
        Vec::new()
    };
    let mut pos: u64 = 0;
    loop {
        if content_len > 0 && pos >= content_len {
            break;
        }
        let end = if content_len > 0 {
            (pos + CHUNK - 1).min(content_len - 1)
        } else {
            pos + CHUNK - 1
        };
        let range_hdr = format!("bytes={}-{}", pos, end);
        let resp = agent
            .get(url)
            .set("User-Agent", ua)
            .set("Range", &range_hdr)
            .call()
            .ok()?;
        let mut part = Vec::new();
        std::io::Read::read_to_end(&mut resp.into_reader(), &mut part).ok()?;
        if part.is_empty() {
            break;
        }
        let got = part.len() as u64;
        out.extend_from_slice(&part);
        pos += got;
        if content_len == 0 && got < CHUNK {
            break;
        }
    }
    Some(out)
}

fn fetch_visionos_visitor_data(agent: &ureq::Agent, ua: &str, client_ctx: &serde_json::Value) -> Option<String> {
    let resp = agent
        .post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", ua)
        .set("X-YouTube-Client-Name", "101")
        .set("X-YouTube-Client-Version", "1.02")
        .send_json(serde_json::json!({ "context": { "client": client_ctx } }))
        .ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    json.pointer("/responseContext/visitorData")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn innertube_player_audio_url(
    agent: &ureq::Agent,
    video_id: &str,
) -> Option<(String, &'static str, u64, u64)> {
    const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
    let mut visionos_ctx = serde_json::json!({
        "clientName": "VISIONOS",
        "clientVersion": "1.02",
        "deviceMake": "Apple",
        "deviceModel": "RealityDevice17,1",
        "osName": "visionOS",
        "osVersion": "26.5.23O471",
        "userAgent": VISIONOS_UA,
        "hl": "en",
        "gl": "US"
    });
    let visitor_data = fetch_visionos_visitor_data(agent, VISIONOS_UA, &visionos_ctx);
    if let Some(ref vd) = visitor_data {
        visionos_ctx["visitorData"] = serde_json::Value::String(vd.clone());
    }

    let clients: [(&str, &str, &str, serde_json::Value); 3] = [
        ("101", "1.02", VISIONOS_UA, visionos_ctx),
        (
            "5",
            "20.10.4",
            "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            serde_json::json!({
                "clientName": "IOS",
                "clientVersion": "20.10.4",
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }),
        ),
        (
            "3",
            "20.10.38",
            "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip",
            serde_json::json!({
                "clientName": "ANDROID",
                "clientVersion": "20.10.38",
                "androidSdkVersion": 34,
                "osName": "Android",
                "osVersion": "14",
                "hl": "en",
                "gl": "US"
            }),
        ),
    ];

    for (client_id, client_ver, ua, client_ctx) in &clients {
        let body = serde_json::json!({
            "videoId": video_id,
            "context": { "client": client_ctx }
        });
        let mut req = agent
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .set("Content-Type", "application/json")
            .set("User-Agent", ua)
            .set("X-YouTube-Client-Name", client_id)
            .set("X-YouTube-Client-Version", client_ver);
        if *client_id == "101" {
            if let Some(ref vd) = visitor_data {
                req = req.set("X-Goog-Visitor-Id", vd);
            }
        }
        let Ok(resp) = req.send_json(body) else {
            continue;
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            continue;
        };
        if json.pointer("/playabilityStatus/status").and_then(|v| v.as_str()) != Some("OK") {
            continue;
        }
        let Some(formats) = json.pointer("/streamingData/adaptiveFormats").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut best: Option<(u64, String, u64, u64)> = None;
        for fmt in formats {
            let mime = fmt.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            if !mime.starts_with("audio/mp4") {
                continue;
            }
            let Some(url) = fmt.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let itag = fmt.get("itag").and_then(|v| v.as_u64()).unwrap_or(0);
            let bitrate = fmt.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
            let dur_ms = fmt
                .get("approxDurationMs")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let clen = fmt
                .get("contentLength")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let score = if itag == 140 { u64::MAX } else { bitrate };
            if best.as_ref().map_or(true, |(b_score, _, _, _)| score > *b_score) {
                best = Some((score, url.to_string(), dur_ms, clen));
            }
        }
        if let Some((_, url, dur_ms, clen)) = best {
            return Some((url, *ua, dur_ms, clen));
        }
    }
    None
}

fn normalize_search_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if matches!(ch, '\'' | '\u{2019}' | '`') {
            continue;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn variant_tag_for_dedupe(title: &str) -> &'static str {
    let low = title.to_lowercase();
    if low.contains("slowed") || low.contains("reverb") {
        "slowed"
    } else if low.contains("sped up") || low.contains("nightcore") {
        "spedup"
    } else if low.contains("acoustic") || low.contains("stripped") {
        "acoustic"
    } else if low.contains("live") {
        "live"
    } else if low.contains("remix") {
        "remix"
    } else if low.contains("instrumental") || low.contains("karaoke") {
        "inst"
    } else if low.contains("demo") {
        "demo"
    } else {
        "studio"
    }
}

fn search_relevance_score(track: &Track, query: &str) -> i32 {
    let q_norm = normalize_search_text(query);
    if q_norm.is_empty() {
        return 0;
    }
    let t_norm = normalize_search_text(&track.title);
    let a_norm = normalize_search_text(&track.artist);
    let combined = format!("{} {}", t_norm, a_norm);

    let mut score = 0i32;

    if t_norm == q_norm {
        score += 120;
    } else if t_norm.starts_with(&q_norm) {
        score += 75;
    } else if t_norm.contains(&q_norm) {
        score += 45;
    }

    if a_norm == q_norm {
        score += 95;
    } else if a_norm.starts_with(&q_norm) {
        score += 55;
    } else if a_norm.contains(&q_norm) {
        score += 35;
    }

    let q_tokens: Vec<&str> = q_norm.split_whitespace().collect();
    if !q_tokens.is_empty() {
        let mut matched_title = 0usize;
        let mut matched_artist = 0usize;
        let mut matched_any = 0usize;
        let t_words: Vec<&str> = t_norm.split_whitespace().collect();
        let a_words: Vec<&str> = a_norm.split_whitespace().collect();
        for tok in &q_tokens {
            let in_t = t_words.iter().any(|w| *w == *tok || (tok.len() >= 3 && w.starts_with(tok)));
            let in_a = a_words.iter().any(|w| *w == *tok || (tok.len() >= 3 && w.starts_with(tok)));
            if in_t {
                matched_title += 1;
            }
            if in_a {
                matched_artist += 1;
            }
            if in_t || in_a || combined.contains(tok) {
                matched_any += 1;
            }
        }
        let cov = (matched_any * 100) / q_tokens.len();
        score += cov as i32;
        if matched_title > 0 && matched_artist > 0 {
            score += 90;
        }
        if matched_any == q_tokens.len() {
            score += 65;
        }
        if matched_any == 0 {
            score -= 80;
        }
    }

    let unrequested_penalties = [
        "slowed",
        "reverb",
        "bass boosted",
        "sped up",
        "nightcore",
        "karaoke",
        "instrumental",
        "tribute",
        "8d",
        "lullaby",
        "piano cover",
        "cover",
        "acoustic",
        "stripped",
        "live",
        "remix",
    ];
    let t_low = track.title.to_lowercase();
    for kw in unrequested_penalties {
        if t_low.contains(kw) && !q_norm.contains(kw) {
            score -= if matches!(kw, "slowed" | "reverb" | "bass boosted" | "karaoke" | "tribute" | "lullaby") {
                95
            } else {
                40
            };
        }
    }

    if track.artwork_url.is_some() {
        score += 8;
    }
    if track.duration > 30.0 {
        score += 6;
    }
    score
}

fn search_ytm_songs(query: &str, limit: usize) -> Vec<Track> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout_read(std::time::Duration::from_secs(6))
            .build();
        let body = serde_json::json!({
            "query": q,
            "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV",
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20250303.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            }
        });
        let Ok(resp) = agent
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .set("Content-Type", "application/json")
            .set("User-Agent", "Mozilla/5.0")
            .set("Origin", "https://music.youtube.com")
            .set("Referer", "https://music.youtube.com/")
            .send_json(body)
        else {
            return Vec::new();
        };
        let Ok(json) = resp.into_json::<serde_json::Value>() else {
            return Vec::new();
        };
        let mut cands = Vec::new();
        collect_search_candidates(&json, &mut cands);
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for c in cands {
            if !seen.insert(c.video_id.clone()) {
                continue;
            }
            let clean_artist = c
                .subtitle
                .split('•')
                .map(|s| s.trim())
                .find(|s| {
                    if s.is_empty() || parse_mm_ss(s).is_some() {
                        return false;
                    }
                    let low = s.to_ascii_lowercase();
                    !matches!(
                        low.as_str(),
                        "song" | "video" | "single" | "ep" | "album" | "playlist" | "artist" | "episode" | "podcast"
                    ) && !low.ends_with(" plays")
                        && !low.ends_with(" views")
                })
                .unwrap_or("")
                .trim();
            let artist = if clean_artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                clean_artist.to_string()
            };
            let mut tr = Track::new(format!("yt-{}", c.video_id), c.title, artist);
            tr.duration = c.duration_sec as f64;
            tr.artwork_url = Some(format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", c.video_id));
            tr.source = "ytmusic".to_string();
            out.push(tr);
            if out.len() >= limit {
                break;
            }
        }
        out
    }

fn dedupe_and_rank_search_tracks(tracks: Vec<Track>, query: &str, max_tracks: usize) -> Vec<Track> {
    let mut ytm_rank = 0i32;
    let mut scored: Vec<(i32, Track)> = tracks
        .into_iter()
        .map(|t| {
            let mut s = search_relevance_score(&t, query);
            if t.source == "ytmusic" {
                s += (48 - ytm_rank * 2).max(8);
                ytm_rank += 1;
            }
            (s, t)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));

    let mut seen = std::collections::HashSet::<(String, String, &'static str)>::new();
    let mut out = Vec::with_capacity(max_tracks.min(scored.len()));
    for (_, tr) in scored {
        let t_base = tr.title.split('(').next().unwrap_or(&tr.title).split('[').next().unwrap_or(&tr.title);
        let a_base = tr.artist.split(',').next().unwrap_or(&tr.artist).split('&').next().unwrap_or(&tr.artist);
        let key = (
            normalize_search_text(t_base),
            normalize_search_text(a_base),
            variant_tag_for_dedupe(&tr.title),
        );
        if seen.insert(key) {
            out.push(tr);
            if out.len() >= max_tracks {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ytdlp_service_creation() {
        let service = YtDlpService::new("yt-dlp", std::path::Path::new("data/audio_cache"));
        let (found, ver) = service.check_binary();
        assert!(found);
        assert!(ver.is_some());
    }

    #[test]
    fn test_music_search_url_and_target() {
        assert_eq!(
            music_search_url("The Neighbourhood Sweater Weather"),
            "https://music.youtube.com/search?q=The+Neighbourhood+Sweater+Weather#songs"
        );

        let ytm_track = Track::new("cULQhvuq1Zc", "Sweater Weather", "The Neighbourhood");
        assert_eq!(
            track_ytdlp_target(&ytm_track),
            ("https://music.youtube.com/watch?v=cULQhvuq1Zc".to_string(), false)
        );

        let synth_track = Track::new("ytdlp-sweater-weather", "Sweater Weather", "The Neighbourhood");
        let (url, is_search) = track_ytdlp_target(&synth_track);
        assert!(
            url.starts_with("https://music.youtube.com/watch?v=") && !is_search,
            "expected verified watch URL, got ({}, {})",
            url,
            is_search
        );
    }

    #[test]
    fn test_innertube_full_audio_resolution() {
        let tmp = std::env::temp_dir().join("uphold_test_innertube_full");
        let _ = std::fs::remove_dir_all(&tmp);
        let service = YtDlpService::new("yt-dlp", &tmp);
        let track = Track::new("ytdlp-blinding-lights", "Blinding Lights", "The Weeknd");
        let path = service
            .download_pure_rust_fallback(&track)
            .expect("should download full m4a track via VISIONOS InnerTube");
        let bytes = std::fs::read(&path).expect("should read downloaded m4a");
        assert!(bytes.len() > 1_500_000, "expected full track > 1.5MB, got {} bytes", bytes.len());
        let valid_audio = bytes.get(4..8) == Some(b"ftyp".as_slice())
            || bytes.starts_with(b"ID3")
            || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
            || bytes.starts_with(b"OggS")
            || bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]);
        assert!(valid_audio, "expected valid audio container header, got {:?}", bytes.get(0..8));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_score_track_candidate_rejects_covers() {
        let cover = SearchCandidate {
            video_id: "aaaaaaaaaaa".into(),
            title: "Evergreen (Acoustic Cover)".into(),
            subtitle: "Random Cover Artist • 2:10".into(),
            duration_sec: 130,
        };
        let official = SearchCandidate {
            video_id: "bbbbbbbbbbb".into(),
            title: "Evergreen".into(),
            subtitle: "Richy Mitch & The Coal Miners • 1:27".into(),
            duration_sec: 87,
        };
        let s_cover = score_track_candidate(&cover, "Evergreen", "Richy Mitch & The Coal Miners", 87);
        let s_official = score_track_candidate(&official, "Evergreen", "Richy Mitch & The Coal Miners", 87);
        assert!(s_official > s_cover + 100, "official ({}) should beat cover ({})", s_official, s_cover);
    }

    #[test]
    fn test_artist_matches_exact_not_substring() {
        assert!(artist_matches("IAM", "IAM"));
        assert!(artist_matches("IAM, Akhenaton", "iam"));
        assert!(artist_matches("Snoop Dogg feat. IAM", "IAM"));
        assert!(!artist_matches("I am Music", "IAM"));
        assert!(!artist_matches("William", "IAM"));
        assert!(!artist_matches("Liam", "IAM"));
    }

    #[test]
    fn test_demo_version_beats_non_demo_and_preserves_title() {
        assert_eq!(clean_search_title("A New Kind of Love (Demo)"), "A New Kind of Love (Demo)");
        assert_eq!(clean_search_title("Song Title (feat. Guest)"), "Song Title");

        let frou_demo = SearchCandidate {
            video_id: "11111111111".into(),
            title: "A New Kind of Love (Demo)".into(),
            subtitle: "Frou Frou • 3:29".into(),
            duration_sec: 209,
        };
        let wrong_guy = SearchCandidate {
            video_id: "22222222222".into(),
            title: "Something Else".into(),
            subtitle: "Guy Sigsworth • 3:40".into(),
            duration_sec: 220,
        };
        let s_demo = score_track_candidate(
            &frou_demo,
            "A New Kind of Love (Demo)",
            "Guy Sigsworth, Imogen Heap & Frou Frou",
            209,
        );
        let s_wrong = score_track_candidate(
            &wrong_guy,
            "A New Kind of Love (Demo)",
            "Guy Sigsworth, Imogen Heap & Frou Frou",
            209,
        );
        assert!(s_demo > s_wrong + 100, "frou_demo ({}) should crush wrong_guy ({})", s_demo, s_wrong);

        let studio = SearchCandidate {
            video_id: "studio11111".into(),
            title: "A New Kind of Love".into(),
            subtitle: "Frou Frou • 3:40".into(),
            duration_sec: 220,
        };
        let demo = SearchCandidate {
            video_id: "demo2222222".into(),
            title: "A New Kind of Love (Demo)".into(),
            subtitle: "Frou Frou • 3:21".into(),
            duration_sec: 201,
        };
        let s_studio = score_track_candidate(&studio, "A New Kind of Love (Demo)", "Frou Frou", 201);
        let s_demo = score_track_candidate(&demo, "A New Kind of Love (Demo)", "Frou Frou", 201);
        assert!(s_demo > s_studio + 60, "demo ({}) should beat studio ({})", s_demo, s_studio);
    }

    #[test]
    fn test_live_new_kind_of_love() {
        let mut tr = Track::new(
            "stream-839cd024-d8c2-4066-878a-ff77c86669f1",
            "A New Kind of Love (Demo)",
            "Guy Sigsworth, Imogen Heap & Frou Frou",
        );
        tr.duration = 259.073;
        let (url, is_search) = track_ytdlp_target(&tr);
        println!("RESOLVED TARGET: url={} is_search={}", url, is_search);
        assert!(url.contains("watch?v="), "expected watch?v= URL, got {}", url);
    }

    #[test]
    fn test_search_regression_white_girl_and_christmas_kids() {
        let tmp = std::env::temp_dir().join("uphold_test_search_reg");
        let service = YtDlpService::new("yt-dlp", &tmp);

        let wg = service.search("White Girl Shy Glizzy", 25).expect("search should succeed");
        assert!(
            wg.tracks.iter().take(5).any(|t| {
                t.title.to_lowercase().contains("white girl")
                    && t.artist.to_lowercase().contains("shy glizzy")
            }),
            "expected 'White Girl' by Shy Glizzy in top 5, got: {:?}",
            wg.tracks.iter().take(5).map(|t| (&t.title, &t.artist)).collect::<Vec<_>>()
        );

        let ck = service.search("Christmas Kids ROAR", 25).expect("search should succeed");
        assert!(
            ck.tracks.iter().take(3).any(|t| {
                t.title.to_lowercase().contains("christmas kids")
                    && t.artist.to_lowercase().contains("roar")
            }),
            "expected 'Christmas Kids' by ROAR in top 3, got: {:?}",
            ck.tracks.iter().take(5).map(|t| (&t.title, &t.artist)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_search_pretend_ytm_artist_not_song() {
        let tmp = std::env::temp_dir().join("uphold_test_search_pretend");
        let service = YtDlpService::new("yt-dlp", &tmp);
        let res = service.search("pretend", 20).expect("search should succeed");
        for t in res.tracks.iter().take(10) {
            let art = t.artist.trim().to_ascii_lowercase();
            assert!(
                art != "song" && art != "video" && art != "unknown artist",
                "bad artist on '{}': '{}'",
                t.title,
                t.artist
            );
        }
    }
}
