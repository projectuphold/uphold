use log::info;
use std::path::Path;
use walkdir::WalkDir;
use uphold_core::error::Result;
use uphold_core::models::{LyricLine, LyricWord, LyricsData, LyricsProvider, Track};

#[derive(Debug, Clone)]
pub struct LrcCandidate {
    pub id: u64,
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration_sec: f64,
    pub synced: bool,
    pub line_count: usize,
    pub lyrics: LyricsData,
}

pub struct MetadataScanner;

impl MetadataScanner {
    pub fn scan_directory(dir: &Path) -> Result<Vec<Track>> {
        if !dir.exists() {
            let _ = std::fs::create_dir_all(dir);
            return Ok(Vec::new());
        }

        let mut tracks = Vec::new();
        let supported_exts = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac"];

        info!("Scanning local directory for audio files: {:?}", dir);

        for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if supported_exts.contains(&ext.to_lowercase().as_str()) {
                        if let Some(track) = Self::parse_local_file(path) {
                            tracks.push(track);
                        }
                    }
                }
            }
        }

        info!("Found {} local audio files", tracks.len());
        Ok(tracks)
    }

    fn normalize_path_key(path: &Path) -> String {
        let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let raw = resolved.to_string_lossy();
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        let slashes = stripped.replace('\\', "/");
        if cfg!(windows) {
            slashes.to_lowercase()
        } else {
            slashes
        }
    }

    pub fn deterministic_local_id(path: &Path) -> String {
        let key = Self::normalize_path_key(path);
        let mut h1: u64 = 0xcbf29ce484222325;
        let mut h2: u64 = 0x84222325cbf29ce4;
        for b in key.as_bytes() {
            h1 ^= *b as u64;
            h1 = h1.wrapping_mul(0x100000001b3);
            h2 ^= (*b as u64).wrapping_add(0x9e);
            h2 = h2.wrapping_mul(0x100000001b3);
        }
        format!("local-{:016x}{:016x}", h1, h2)
    }

    pub fn parse_local_file(path: &Path) -> Option<Track> {
        let file_stem = path.file_stem()?.to_str()?;
        let abs_path = path.to_str()?.to_string();

        let (artist, title, album) = if file_stem.contains(" - ") {
            let parts: Vec<&str> = file_stem.splitn(3, " - ").collect();
            if parts.len() == 3 {
                (parts[0].trim(), parts[1].trim(), Some(parts[2].trim().to_string()))
            } else {
                (parts[0].trim(), parts[1].trim(), None)
            }
        } else {
            ("Local Artist", file_stem.trim(), None)
        };

        let id = Self::deterministic_local_id(path);

        Some(Track {
            id,
            title: title.to_string(),
            artist: artist.to_string(),
            album,
            duration: 210.0,
            artwork_url: None,
            stream_url: None,
            local_path: Some(abs_path),
            is_local: true,
            liked: false,
            play_count: 0,
            source: "local".to_string(),
        })
    }

    pub fn parse_lrc(content: &str) -> LyricsData {
        let mut lines = Vec::new();

        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            let mut rest = line;
            let mut timestamps = Vec::new();
            while rest.starts_with('[') {
                if let Some(end_bracket) = rest.find(']') {
                    let tag = &rest[1..end_bracket];
                    if let Some(secs) = Self::parse_timestamp(tag) {
                        timestamps.push(secs);
                        rest = rest[end_bracket + 1..].trim_start();
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }

            if timestamps.is_empty() {
                continue;
            }

            let raw_text = rest.trim();
            for secs in timestamps {
                let (text, words) = Self::parse_word_tags(raw_text, secs);
                lines.push(LyricLine {
                    time_sec: secs,
                    text,
                    words,
                    romaji: None,
                });
            }
        }

        lines.sort_by(|a, b| a.time_sec.partial_cmp(&b.time_sec).unwrap_or(std::cmp::Ordering::Equal));

        let plain_lyrics = lines.iter().map(|l| l.text.clone()).collect::<Vec<String>>().join("\n");
        let has_synced = !lines.is_empty();

        let mut data = LyricsData {
            found: has_synced || !plain_lyrics.is_empty(),
            synced: has_synced,
            lines,
            plain_lyrics,
            source: "lrc".to_string(),
        };
        Self::enrich_romaji(&mut data);
        data
    }

    fn parse_word_tags(raw: &str, line_time_sec: f64) -> (String, Vec<LyricWord>) {
        if !raw.contains('<') {
            return (raw.to_string(), Vec::new());
        }

        let mut words: Vec<LyricWord> = Vec::new();
        let mut clean = String::with_capacity(raw.len());
        let mut cur_time = line_time_sec;
        let mut saw_tag = false;
        let mut idx = 0;
        let bytes = raw.as_bytes();

        while idx < bytes.len() {
            if bytes[idx] == b'<' {
                if let Some(rel_end) = raw[idx + 1..].find('>') {
                    let inner = &raw[idx + 1..idx + 1 + rel_end];
                    if let Some(ts) = Self::parse_timestamp(inner) {
                        if let Some(prev) = words.last_mut() {
                            if prev.end_sec.is_none() && ts >= prev.time_sec {
                                prev.end_sec = Some(ts);
                            }
                        }
                        cur_time = ts;
                        saw_tag = true;
                        idx += rel_end + 2;
                        continue;
                    }
                }
            }

            let next_tag = raw[idx..].find('<').map(|p| idx + p).unwrap_or(raw.len());
            let chunk = &raw[idx..next_tag];
            if !chunk.is_empty() {
                clean.push_str(chunk);
                if saw_tag || !raw[next_tag..].is_empty() {
                    words.push(LyricWord {
                        time_sec: cur_time,
                        end_sec: None,
                        text: chunk.to_string(),
                    });
                }
            }
            idx = next_tag;
        }

        if !saw_tag {
            return (raw.to_string(), Vec::new());
        }

        (clean.trim().to_string(), words)
    }

    fn parse_timestamp(s: &str) -> Option<f64> {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() == 2 {
            let mins: f64 = parts[0].parse().ok()?;
            let secs: f64 = parts[1].parse().ok()?;
            Some(mins * 60.0 + secs)
        } else if parts.len() == 3 {
            let hours: f64 = parts[0].parse().ok()?;
            let mins: f64 = parts[1].parse().ok()?;
            let secs: f64 = parts[2].parse().ok()?;
            Some(hours * 3600.0 + mins * 60.0 + secs)
        } else {
            None
        }
    }

    fn normalize_lyric_match(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut paren_depth = 0usize;
        let mut bracket_depth = 0usize;
        for ch in s.chars() {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                _ if paren_depth == 0 && bracket_depth == 0 => {
                    if ch.is_alphanumeric() || ch.is_whitespace() {
                        for lc in ch.to_lowercase() {
                            out.push(lc);
                        }
                    } else {
                        out.push(' ');
                    }
                }
                _ => {}
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn clean_track_title(title: &str, artist: &str) -> String {
        let mut t = title.trim();
        let a_norm = Self::normalize_lyric_match(artist);
        if let Some((left, right)) = t.split_once(" - ") {
            let left_norm = Self::normalize_lyric_match(left);
            if !a_norm.is_empty() && (left_norm == a_norm || left_norm.contains(&a_norm)) {
                t = right.trim();
            } else {
                t = left.trim();
            }
        }
        t = t.split('(').next().unwrap_or(t).split('[').next().unwrap_or(t).trim();
        let lower = t.to_ascii_lowercase();
        for pat in [" feat. ", " ft. ", " featuring "] {
            if let Some(pos) = lower.find(pat) {
                t = t[..pos].trim();
                break;
            }
        }
        t.to_string()
    }

    fn strip_artist_noise(s: &str) -> String {
        let no_paren = s.split('(').next().unwrap_or(s).split('[').next().unwrap_or(s);
        no_paren.replace("- Topic", "").trim().to_string()
    }

    fn split_artists_list(raw: &str) -> Vec<String> {
        let mut work = Self::strip_artist_noise(raw);
        for sep in [" feat. ", " ft. ", " featuring ", " with ", " & ", " x ", " X ", " and ", " / ", ";"] {
            let low = work.to_ascii_lowercase();
            if low.contains(sep.trim()) {
                let mut rebuilt = String::with_capacity(work.len());
                let mut i = 0;
                let s_low = sep.to_ascii_lowercase();
                while i < work.len() {
                    if i + sep.len() <= work.len()
                        && work.is_char_boundary(i)
                        && work.is_char_boundary(i + sep.len())
                        && work[i..i + sep.len()].to_ascii_lowercase() == s_low
                    {
                        rebuilt.push('\u{0001}');
                        i += sep.len();
                    } else if let Some(ch) = work[i..].chars().next() {
                        rebuilt.push(ch);
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                work = rebuilt;
            }
        }
        work = work.replace(',', "\u{0001}");
        let mut out = Vec::new();
        for part in work.split('\u{0001}') {
            let p = part.split(" - ").next().unwrap_or(part).trim();
            if !p.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(p)) {
                out.push(p.to_string());
            }
        }
        out
    }

    fn extract_featured_from_title(title: &str) -> Vec<String> {
        let mut extras = Vec::new();
        let lower = title.to_ascii_lowercase();
        for pat in ["feat.", "ft.", "featuring", "with "] {
            let mut search_from = 0usize;
            while let Some(rel) = lower[search_from..].find(pat) {
                let pos = search_from + rel + pat.len();
                let tail = &title[pos..];
                let end = tail.find([')', ']']).unwrap_or(tail.len());
                let chunk = tail[..end].trim();
                for a in Self::split_artists_list(chunk) {
                    if !extras.iter().any(|x: &String| x.eq_ignore_ascii_case(&a)) {
                        extras.push(a);
                    }
                }
                search_from = pos;
                if search_from >= lower.len() {
                    break;
                }
            }
        }
        extras
    }

    fn collect_wanted_artists(title: &str, artist: &str) -> (String, String, Vec<String>) {
        let mut artists = Self::split_artists_list(artist);
        for extra in Self::extract_featured_from_title(title) {
            if !artists.iter().any(|x| x.eq_ignore_ascii_case(&extra)) {
                artists.push(extra);
            }
        }
        let primary = artists.first().cloned().unwrap_or_else(|| artist.trim().to_string());
        let full = Self::strip_artist_noise(artist);
        let full = if full.is_empty() { artists.join(", ") } else { full };
        (full, primary, artists)
    }

    fn lyric_text_score(want: &str, cand: &str) -> Option<i32> {
        if want.is_empty() || cand.is_empty() {
            return None;
        }
        if want == cand {
            return Some(100);
        }
        let want_tokens: Vec<&str> = want.split_whitespace().collect();
        let cand_tokens: Vec<&str> = cand.split_whitespace().collect();
        if want_tokens.is_empty() || cand_tokens.is_empty() {
            return None;
        }
        let matched = want_tokens.iter().filter(|t| cand_tokens.contains(t)).count();
        let max_len = want_tokens.len().max(cand_tokens.len());
        if matched == want_tokens.len() && want_tokens.len() == cand_tokens.len() {
            return Some(95);
        }
        if (cand.contains(want) || want.contains(cand))
            && want.len().min(cand.len()) * 10 >= want.len().max(cand.len()) * 6
        {
            return Some(75);
        }
        if matched * 10 >= max_len * 6 {
            return Some(60);
        }
        None
    }

    fn artist_token_in(cand: &str, want_art_norm: &str) -> bool {
        if cand.is_empty() || want_art_norm.is_empty() {
            return false;
        }
        if cand == want_art_norm {
            return true;
        }
        let w_tokens: Vec<&str> = want_art_norm.split_whitespace().collect();
        let c_tokens: Vec<&str> = cand.split_whitespace().collect();
        if w_tokens.is_empty() || c_tokens.is_empty() {
            return false;
        }
        if w_tokens.iter().all(|wt| c_tokens.contains(wt)) {
            return true;
        }
        cand.contains(want_art_norm)
    }

    fn multi_artist_score(want_artists: &[String], full_want_norm: &str, cand_a_raw: &str, cand_t_raw: &str) -> Option<i32> {
        let cand_a_norm = Self::normalize_lyric_match(cand_a_raw);
        let cand_feat_norm = Self::extract_featured_from_title(cand_t_raw)
            .into_iter()
            .map(|a| Self::normalize_lyric_match(&a))
            .collect::<Vec<_>>()
            .join(" ");

        if want_artists.len() <= 1 {
            let want_single = want_artists
                .first()
                .map(|a| Self::normalize_lyric_match(a))
                .unwrap_or_else(|| full_want_norm.to_string());
            if let Some(sc) = Self::lyric_text_score(&want_single, &cand_a_norm) {
                return Some(sc);
            }
            if !want_single.is_empty() && Self::artist_token_in(&cand_a_norm, &want_single) {
                return Some(55);
            }
            return None;
        }

        let want_norms: Vec<String> = want_artists
            .iter()
            .map(|a| Self::normalize_lyric_match(a))
            .filter(|a| !a.is_empty())
            .collect();
        if want_norms.is_empty() {
            return Self::lyric_text_score(full_want_norm, &cand_a_norm);
        }

        let in_artist_count = want_norms
            .iter()
            .filter(|w| Self::artist_token_in(&cand_a_norm, w))
            .count();
        let in_either_count = want_norms
            .iter()
            .filter(|w| Self::artist_token_in(&cand_a_norm, w) || Self::artist_token_in(&cand_feat_norm, w))
            .count();

        if in_either_count == 0 {
            return Self::lyric_text_score(full_want_norm, &cand_a_norm);
        }

        if in_artist_count == want_norms.len() {
            let bonus = if cand_a_norm == full_want_norm { 15 } else { 0 };
            return Some(105 + bonus);
        }
        if in_either_count == want_norms.len() {
            return Some(95);
        }
        if in_artist_count >= 1 {
            // Penalize solo-artist homonyms when a multi-artist collab was requested.
            return Some(25 + ((in_either_count as i32) * 15));
        }
        Some(15)
    }

    fn pick_best_lrclib_item(
        arr: &[serde_json::Value],
        want_t: &str,
        want_a: &str,
        want_artists: &[String],
        want_alb: &str,
        duration: Option<f64>,
    ) -> Option<LyricsData> {
        let mut best_score = i32::MIN;
        let mut best_lyrics: Option<LyricsData> = None;

        for item in arr {
            let raw_t = item.get("trackName").and_then(|v| v.as_str()).unwrap_or("");
            let raw_a = item.get("artistName").and_then(|v| v.as_str()).unwrap_or("");
            let cand_t = Self::normalize_lyric_match(raw_t);
            let cand_alb = Self::normalize_lyric_match(
                item.get("albumName").and_then(|v| v.as_str()).unwrap_or(""),
            );

            let Some(t_score) = Self::lyric_text_score(want_t, &cand_t) else {
                continue;
            };
            let Some(a_score) = Self::multi_artist_score(want_artists, want_a, raw_a, raw_t) else {
                continue;
            };

            let cand_dur = item.get("duration").and_then(|v| v.as_f64());
            let exact_match = t_score >= 95 && a_score >= 95;
            let dur_bonus = match (duration, cand_dur) {
                (Some(d1), Some(d2)) if d1 > 1.0 && d2 > 1.0 => {
                    let diff = (d1 - d2).abs();
                    if diff > 20.0 && !exact_match {
                        continue;
                    }
                    if diff <= 5.0 {
                        30
                    } else if diff <= 20.0 {
                        (25.0 - diff).max(0.0) as i32
                    } else {
                        -10
                    }
                }
                _ => 0,
            };

            let alb_bonus = if !want_alb.is_empty() && !cand_alb.is_empty() {
                Self::lyric_text_score(want_alb, &cand_alb).map(|s| s / 4).unwrap_or(0)
            } else {
                0
            };

            let synced_str = item.get("syncedLyrics").and_then(|v| v.as_str()).unwrap_or("").trim();
            let plain_str = item.get("plainLyrics").and_then(|v| v.as_str()).unwrap_or("").trim();
            let candidate_data = if !synced_str.is_empty() {
                let mut data = Self::parse_lrc(synced_str);
                data.source = "LRCLIB".to_string();
                let line_bonus = (data.lines.len().min(80) as i32) / 4;
                (40 + line_bonus, data)
            } else if !plain_str.is_empty() {
                (
                    10,
                    LyricsData {
                        found: true,
                        synced: false,
                        lines: Vec::new(),
                        plain_lyrics: plain_str.to_string(),
                        source: "LRCLIB Plain".to_string(),
                    },
                )
            } else {
                continue;
            };

            let total = t_score + a_score + dur_bonus + alb_bonus + candidate_data.0;
            if total > best_score {
                best_score = total;
                best_lyrics = Some(candidate_data.1);
            }
        }

        best_lyrics
    }

    pub fn enrich_romaji(data: &mut LyricsData) {
        let song_has_kana = data
            .lines
            .iter()
            .any(|l| uphold_core::romanize::has_kana(&l.text));
        for line in &mut data.lines {
            if line.romaji.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
                line.romaji = uphold_core::romanize::romanize_line_with_hint(&line.text, song_has_kana);
            }
        }
    }

    pub fn fetch_lrclib(title: &str, artist: &str, album: Option<&str>, duration: Option<f64>) -> Option<LyricsData> {
        Self::fetch_lyrics_with_provider(title, artist, album, duration, LyricsProvider::Auto)
    }

    pub fn fetch_lyrics_with_provider(
        title: &str,
        artist: &str,
        album: Option<&str>,
        duration: Option<f64>,
        provider: LyricsProvider,
    ) -> Option<LyricsData> {
        info!("Querying lyrics ({}) for '{}' by '{}'", provider.label(), title, artist);
        let (full_artist, primary_artist, _) = Self::collect_wanted_artists(title, artist);
        let clean_title = Self::clean_track_title(title, &primary_artist);
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(4))
            .build();

        let mut picked = match provider {
            LyricsProvider::LrcRed => {
                Self::fetch_lrc_red(&agent, &clean_title, &primary_artist, &full_artist, duration)
                    .or_else(|| Self::fetch_lrclib_core(title, artist, album, duration, true))
            }
            LyricsProvider::BetterLyrics => Self::fetch_betterlyrics(&agent, &clean_title, &primary_artist)
                .or_else(|| {
                    if full_artist != primary_artist {
                        Self::fetch_betterlyrics(&agent, &clean_title, &full_artist)
                    } else {
                        None
                    }
                })
                .or_else(|| Self::fetch_lrclib_core(title, artist, album, duration, true)),
            LyricsProvider::BiniLyrics => Self::fetch_binilyrics(&agent, &clean_title, &primary_artist)
                .or_else(|| Self::fetch_lrclib_core(title, artist, album, duration, true)),
            LyricsProvider::LyricsOvh => Self::fetch_lyrics_ovh(&agent, &clean_title, &primary_artist)
                .or_else(|| Self::fetch_lrclib_core(title, artist, album, duration, true)),
            LyricsProvider::Lrclib => Self::fetch_lrclib_core(title, artist, album, duration, false),
            LyricsProvider::Auto => {
                Self::fetch_lrc_red(&agent, &clean_title, &primary_artist, &full_artist, duration)
                    .or_else(|| Self::fetch_lrclib_core(title, artist, album, duration, true))
            }
        };
        if let Some(ref mut res) = picked {
            Self::enrich_romaji(res);
        }
        picked
    }

    fn fetch_lrclib_core(
        title: &str,
        artist: &str,
        album: Option<&str>,
        duration: Option<f64>,
        allow_ttml_fallback: bool,
    ) -> Option<LyricsData> {

        let (full_artist, primary_artist, want_artists) = Self::collect_wanted_artists(title, artist);
        let clean_title = Self::clean_track_title(title, &primary_artist);
        let want_t = Self::normalize_lyric_match(&clean_title);
        let want_a = Self::normalize_lyric_match(&full_artist);
        let want_alb = album.map(Self::normalize_lyric_match).unwrap_or_default();

        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(4))
            .build();

        let mut get_artists = vec![full_artist.clone()];
        if want_artists.len() > 1 {
            let amp = want_artists.join(" & ");
            if !get_artists.iter().any(|a| a == &amp) {
                get_artists.push(amp);
            }
        } else if !primary_artist.is_empty() && !get_artists.iter().any(|a| a == &primary_artist) {
            get_artists.push(primary_artist.clone());
        }

        for g_artist in get_artists {
            let mut url = format!(
                "https://lrclib.net/api/get?track_name={}&artist_name={}",
                Self::url_encode(&clean_title),
                Self::url_encode(&g_artist)
            );
            if let Some(alb) = album {
                if !alb.is_empty() {
                    url.push_str(&format!("&album_name={}", Self::url_encode(alb)));
                }
            }
            if let Some(d) = duration {
                if d > 1.0 {
                    url.push_str(&format!("&duration={}", d.round() as u64));
                }
            }
            if let Ok(resp) = agent.get(&url).set("User-Agent", "UPHOLD/1.0.9").call() {
                if let Ok(json) = resp.into_json::<serde_json::Value>() {
                    let raw_t = json.get("trackName").and_then(|v| v.as_str()).unwrap_or("");
                    let raw_a = json.get("artistName").and_then(|v| v.as_str()).unwrap_or("");
                    let cand_t = Self::normalize_lyric_match(raw_t);
                    let cand_dur = json.get("duration").and_then(|v| v.as_f64());
                    let title_ok = Self::lyric_text_score(&want_t, &cand_t).is_some();
                    let min_a = if want_artists.len() > 1 { 80 } else { 55 };
                    let artist_ok = Self::multi_artist_score(&want_artists, &want_a, raw_a, raw_t)
                        .map(|s| s >= min_a)
                        .unwrap_or(false);
                    let dur_ok = match (duration, cand_dur) {
                        (Some(d1), Some(d2)) if d1 > 1.0 && d2 > 1.0 => (d1 - d2).abs() <= 15.0,
                        _ => true,
                    };
                    if title_ok && artist_ok && dur_ok {
                        if let Some(synced) = json.get("syncedLyrics").and_then(|v| v.as_str()) {
                            if !synced.trim().is_empty() {
                                let mut data = Self::parse_lrc(synced);
                                data.source = "LRCLIB".to_string();
                                return Some(data);
                            }
                        }
                        if let Some(plain) = json.get("plainLyrics").and_then(|v| v.as_str()) {
                            if !plain.trim().is_empty() {
                                return Some(LyricsData {
                                    found: true,
                                    synced: false,
                                    lines: Vec::new(),
                                    plain_lyrics: plain.to_string(),
                                    source: "LRCLIB Plain".to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }

        let joined_artists = want_artists.join(" ");
        let mut search_urls = Vec::new();
        if want_artists.len() > 1 {
            search_urls.push(format!(
                "https://lrclib.net/api/search?q={}",
                Self::url_encode(&format!("{} {}", joined_artists, clean_title))
            ));
            search_urls.push(format!(
                "https://lrclib.net/api/search?track_name={}&artist_name={}",
                Self::url_encode(&clean_title),
                Self::url_encode(&full_artist)
            ));
        }
        search_urls.push(format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            Self::url_encode(&clean_title),
            Self::url_encode(&primary_artist)
        ));
        search_urls.push(format!(
            "https://lrclib.net/api/search?q={}",
            Self::url_encode(&format!("{} {}", primary_artist, clean_title))
        ));

        let mut combined: Vec<serde_json::Value> = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        for search_url in search_urls {
            if let Ok(resp) = agent.get(&search_url)
                .set("User-Agent", "UPHOLD/1.0.9")
                .call()
            {
                if let Ok(arr) = resp.into_json::<Vec<serde_json::Value>>() {
                    for item in arr {
                        let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                        if id == 0 || seen_ids.insert(id) {
                            combined.push(item);
                        }
                    }
                }
            }
            if want_artists.len() <= 1 && !combined.is_empty() {
                if let Some(best) = Self::pick_best_lrclib_item(&combined, &want_t, &want_a, &want_artists, &want_alb, duration) {
                    return Some(best);
                }
            }
        }

        if let Some(best) = Self::pick_best_lrclib_item(&combined, &want_t, &want_a, &want_artists, &want_alb, duration) {
            if best.synced || !allow_ttml_fallback {
                return Some(best);
            }
            if let Some(fb) = Self::fetch_fallback_synced(&agent, &clean_title, &primary_artist, &full_artist) {
                return Some(fb);
            }
            return Some(best);
        }

        if allow_ttml_fallback {
            if let Some(fb) = Self::fetch_fallback_synced(&agent, &clean_title, &primary_artist, &full_artist) {
                return Some(fb);
            }
        }
        Self::fetch_lyrics_ovh(&agent, &clean_title, &primary_artist)
    }

    fn xml_unescape(s: &str) -> String {
        s.replace("&amp;", "&")
            .replace("&apos;", "'")
            .replace("&#39;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
    }

    fn parse_ttml_time(raw: &str) -> Option<f64> {
        let s = raw.trim();
        if s.is_empty() {
            return None;
        }
        if let Some(secs_str) = s.strip_suffix('s') {
            return secs_str.parse::<f64>().ok();
        }
        if s.contains(':') {
            return Self::parse_timestamp(s);
        }
        s.parse::<f64>().ok()
    }

    fn extract_xml_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let pat_dq = format!("{}=\"", attr);
        if let Some(idx) = tag.find(&pat_dq) {
            let rest = &tag[idx + pat_dq.len()..];
            if let Some(end) = rest.find('"') {
                return Some(&rest[..end]);
            }
        }
        let pat_sq = format!("{}='", attr);
        if let Some(idx) = tag.find(&pat_sq) {
            let rest = &tag[idx + pat_sq.len()..];
            if let Some(end) = rest.find('\'') {
                return Some(&rest[..end]);
            }
        }
        None
    }

    fn strip_xml_tags(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut in_tag = false;
        for ch in s.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(ch),
                _ => {}
            }
        }
        out
    }

    pub fn parse_ttml(content: &str, source_name: &str) -> LyricsData {
        let mut lines = Vec::new();
        let mut plain_lines = Vec::new();
        let mut cursor = 0usize;

        while let Some(rel_p) = content[cursor..].find("<p") {
            let p_start = cursor + rel_p;
            let after_p = &content[p_start + 2..];
            if !after_p.starts_with(|c: char| c.is_whitespace() || c == '>') {
                cursor = p_start + 2;
                continue;
            }
            let Some(rel_gt) = content[p_start..].find('>') else { break };
            let open_tag = &content[p_start..p_start + rel_gt + 1];
            let body_start = p_start + rel_gt + 1;
            let Some(rel_close) = content[body_start..].find("</p>") else { break };
            let body = &content[body_start..body_start + rel_close];
            cursor = body_start + rel_close + 4;

            let Some(begin_sec) = Self::extract_xml_attr(open_tag, "begin").and_then(Self::parse_ttml_time) else {
                continue;
            };

            let mut words = Vec::new();
            let mut line_text = String::new();
            let mut roman_text = String::new();
            let mut s_cur = 0usize;
            while let Some(rel_sp) = body[s_cur..].find("<span") {
                let sp_start = s_cur + rel_sp;
                let Some(sp_gt) = body[sp_start..].find('>') else { break };
                let sp_tag = &body[sp_start..sp_start + sp_gt + 1];
                let sp_body_start = sp_start + sp_gt + 1;
                let Some(sp_close) = body[sp_body_start..].find("</span>") else { break };
                let sp_inner = &body[sp_body_start..sp_body_start + sp_close];
                s_cur = sp_body_start + sp_close + 7;

                let role = Self::extract_xml_attr(sp_tag, "ttm:role").unwrap_or("");
                if role == "x-translation" {
                    continue;
                }
                if role == "x-roman" {
                    let r_txt = Self::xml_unescape(&Self::strip_xml_tags(sp_inner));
                    if !r_txt.trim().is_empty() {
                        if !roman_text.is_empty() {
                            roman_text.push(' ');
                        }
                        roman_text.push_str(r_txt.trim());
                    }
                    continue;
                }
                if let Some(w_begin) = Self::extract_xml_attr(sp_tag, "begin").and_then(Self::parse_ttml_time) {
                    let w_end = Self::extract_xml_attr(sp_tag, "end").and_then(Self::parse_ttml_time);
                    let w_text = Self::xml_unescape(&Self::strip_xml_tags(sp_inner));
                    let trailing_space = body[s_cur..].starts_with(' ');
                    if !w_text.trim().is_empty() {
                        let chunk = if trailing_space {
                            format!("{} ", w_text)
                        } else {
                            w_text.clone()
                        };
                        line_text.push_str(&chunk);
                        words.push(LyricWord {
                            time_sec: w_begin,
                            end_sec: w_end,
                            text: chunk,
                        });
                    }
                }
            }

            let final_text = if !line_text.trim().is_empty() {
                line_text.trim().to_string()
            } else {
                Self::xml_unescape(&Self::strip_xml_tags(body))
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            };

            if !final_text.is_empty() {
                plain_lines.push(final_text.clone());
                let rom = roman_text.trim();
                lines.push(LyricLine {
                    time_sec: begin_sec,
                    text: final_text,
                    words,
                    romaji: if rom.is_empty() { None } else { Some(rom.to_string()) },
                });
            }
        }

        lines.sort_by(|a, b| a.time_sec.partial_cmp(&b.time_sec).unwrap_or(std::cmp::Ordering::Equal));
        let found = !lines.is_empty();
        let mut data = LyricsData {
            found,
            synced: found,
            lines,
            plain_lyrics: plain_lines.join("\n"),
            source: source_name.to_string(),
        };
        Self::enrich_romaji(&mut data);
        data
    }

    fn fetch_lrc_red(
        agent: &ureq::Agent,
        clean_title: &str,
        primary_artist: &str,
        full_artist: &str,
        duration: Option<f64>,
    ) -> Option<LyricsData> {
        const LRC_RED_UA: &str = "UPHOLD/1.0.9 (https://upld.top; support@upld.top)";
        let query = format!("{} {}", primary_artist, clean_title).trim().to_string();
        if query.is_empty() {
            return None;
        }
        let search_url = format!("https://lrc.red/search.json?q={}", Self::url_encode(&query));
        let resp = agent
            .get(&search_url)
            .set("User-Agent", LRC_RED_UA)
            .call()
            .ok()?;
        let json: serde_json::Value = resp.into_json().ok()?;
        let hits = json.get("hits").and_then(|v| v.as_array())?;

        let want_t = Self::normalize_lyric_match(clean_title);
        let want_p = Self::normalize_lyric_match(primary_artist);
        let want_f = Self::normalize_lyric_match(full_artist);

        let mut best_isrc: Option<String> = None;
        let mut best_score = i32::MIN;
        for hit in hits.iter().take(16) {
            let Some(isrc) = hit.get("isrc").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                continue;
            };
            let h_title = hit.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let h_artist = hit.get("artist").and_then(|v| v.as_str()).unwrap_or("");
            let norm_t = Self::normalize_lyric_match(h_title);
            let norm_a = Self::normalize_lyric_match(h_artist);
            if norm_t.is_empty() {
                continue;
            }
            let title_ok = norm_t == want_t
                || (!want_t.is_empty() && (norm_t.contains(&want_t) || want_t.contains(&norm_t)));
            let artist_ok = want_p.is_empty()
                || norm_a.contains(&want_p)
                || want_p.contains(&norm_a)
                || (!want_f.is_empty() && (norm_a.contains(&want_f) || want_f.contains(&norm_a)));
            if !title_ok || !artist_ok {
                continue;
            }
            let mut score = 0i32;
            if norm_t == want_t {
                score += 60;
            } else {
                score += 25;
            }
            if norm_a == want_p || norm_a == want_f {
                score += 50;
            } else {
                score += 20;
            }
            if let (Some(want_d), Some(hit_d)) = (duration.filter(|d| *d > 1.0), hit.get("duration").and_then(|v| v.as_f64())) {
                let diff = (want_d - hit_d).abs();
                if diff > 15.0 {
                    continue;
                }
                score += (20.0 - diff).max(0.0) as i32;
            }
            if score > best_score {
                best_score = score;
                best_isrc = Some(isrc.to_string());
            }
        }

        let isrc = best_isrc?;
        let ttml_url = format!("https://lrc.red/s/{}.ttml", isrc);
        let ttml_resp = agent
            .get(&ttml_url)
            .set("User-Agent", LRC_RED_UA)
            .call()
            .ok()?;
        let ttml_body = ttml_resp.into_string().ok()?;
        let parsed = Self::parse_ttml(&ttml_body, "lrc.red");
        if parsed.found { Some(parsed) } else { None }
    }

    fn fetch_betterlyrics(agent: &ureq::Agent, title: &str, artist: &str) -> Option<LyricsData> {
        let url = format!(
            "https://lyrics-api.boidu.dev/getLyrics?s={}&a={}",
            Self::url_encode(title),
            Self::url_encode(artist)
        );
        let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0.9").call().ok()?;
        let json: serde_json::Value = resp.into_json().ok()?;
        let ttml = json.get("ttml").and_then(|v| v.as_str())?;
        let parsed = Self::parse_ttml(ttml, "BetterLyrics");
        if parsed.found { Some(parsed) } else { None }
    }

    fn fetch_binilyrics(agent: &ureq::Agent, title: &str, artist: &str) -> Option<LyricsData> {
        let url = format!(
            "https://lyrics-api.binimum.org/getLyrics?track={}&artist={}",
            Self::url_encode(title),
            Self::url_encode(artist)
        );
        let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0.9").call().ok()?;
        let json: serde_json::Value = resp.into_json().ok()?;
        let results = json.get("results").and_then(|v| v.as_array())?;
        let lyrics_url = results
            .first()
            .and_then(|r| r.get("lyricsUrl"))
            .and_then(|v| v.as_str())?;
        let ttml_resp = agent.get(lyrics_url).set("User-Agent", "UPHOLD/1.0.9").call().ok()?;
        let ttml_body = ttml_resp.into_string().ok()?;
        let parsed = Self::parse_ttml(&ttml_body, "BiniLyrics");
        if parsed.found { Some(parsed) } else { None }
    }

    fn fetch_lyrics_ovh(agent: &ureq::Agent, title: &str, artist: &str) -> Option<LyricsData> {
        let url = format!(
            "https://api.lyrics.ovh/v1/{}/{}",
            Self::url_encode(artist),
            Self::url_encode(title)
        );
        let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0.9").call().ok()?;
        let json: serde_json::Value = resp.into_json().ok()?;
        let plain = json.get("lyrics").and_then(|v| v.as_str())?.trim();
        if plain.is_empty() {
            return None;
        }
        Some(LyricsData {
            found: true,
            synced: false,
            lines: Vec::new(),
            plain_lyrics: plain.to_string(),
            source: "lyrics.ovh".to_string(),
        })
    }

    fn fetch_fallback_synced(
        agent: &ureq::Agent,
        title: &str,
        primary_artist: &str,
        full_artist: &str,
    ) -> Option<LyricsData> {
        if let Some(bl) = Self::fetch_betterlyrics(agent, title, primary_artist) {
            return Some(bl);
        }
        if full_artist != primary_artist {
            if let Some(bl) = Self::fetch_betterlyrics(agent, title, full_artist) {
                return Some(bl);
            }
        }
        Self::fetch_binilyrics(agent, title, primary_artist)
    }

    pub fn search_lrclib_candidates(title: &str, artist: &str) -> Vec<LrcCandidate> {
        let (full_artist, primary_artist, want_artists) = Self::collect_wanted_artists(title, artist);
        let clean_title = Self::clean_track_title(title, &primary_artist);
        let want_t = Self::normalize_lyric_match(&clean_title);
        let want_a = Self::normalize_lyric_match(&full_artist);
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(5))
            .build();

        let joined_artists = want_artists.join(" ");
        let mut search_urls = Vec::new();
        if want_artists.len() > 1 {
            search_urls.push(format!(
                "https://lrclib.net/api/search?q={}",
                Self::url_encode(&format!("{} {}", joined_artists, clean_title))
            ));
            search_urls.push(format!(
                "https://lrclib.net/api/search?track_name={}&artist_name={}",
                Self::url_encode(&clean_title),
                Self::url_encode(&full_artist)
            ));
        }
        search_urls.push(format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            Self::url_encode(&clean_title),
            Self::url_encode(&primary_artist)
        ));
        search_urls.push(format!(
            "https://lrclib.net/api/search?q={}",
            Self::url_encode(&format!("{} {}", primary_artist, clean_title))
        ));

        let mut seen = std::collections::HashSet::new();
        let mut scored: Vec<(i32, LrcCandidate)> = Vec::new();
        for search_url in search_urls {
            let Ok(resp) = agent
                .get(&search_url)
                .set("User-Agent", "UPHOLD/1.0.9")
                .call()
            else {
                continue;
            };
            let Ok(arr) = resp.into_json::<Vec<serde_json::Value>>() else {
                continue;
            };
            for item in arr {
                let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                if id == 0 || !seen.insert(id) {
                    continue;
                }
                let track_name = item.get("trackName").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let artist_name = item.get("artistName").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let album_name = item.get("albumName").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let duration_sec = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let synced_str = item.get("syncedLyrics").and_then(|v| v.as_str()).unwrap_or("").trim();
                let plain_str = item.get("plainLyrics").and_then(|v| v.as_str()).unwrap_or("").trim();

                let (synced, lyrics) = if !synced_str.is_empty() {
                    let mut data = Self::parse_lrc(synced_str);
                    data.source = "LRCLIB".to_string();
                    (true, data)
                } else if !plain_str.is_empty() {
                    (
                        false,
                        LyricsData {
                            found: true,
                            synced: false,
                            lines: Vec::new(),
                            plain_lyrics: plain_str.to_string(),
                            source: "LRCLIB Plain".to_string(),
                        },
                    )
                } else {
                    continue;
                };

                let cand_t = Self::normalize_lyric_match(&track_name);
                let t_sc = Self::lyric_text_score(&want_t, &cand_t).unwrap_or(-100);
                let a_sc = Self::multi_artist_score(&want_artists, &want_a, &artist_name, &track_name).unwrap_or(-100);
                let rank_score = t_sc + a_sc + if synced { 40 } else { 0 };

                let line_count = if synced {
                    lyrics.lines.len()
                } else {
                    lyrics.plain_lyrics.lines().count()
                };
                scored.push((
                    rank_score,
                    LrcCandidate {
                        id,
                        track_name,
                        artist_name,
                        album_name,
                        duration_sec,
                        synced,
                        line_count,
                        lyrics,
                    },
                ));
            }
        }
        if let Some(bl) = Self::fetch_betterlyrics(&agent, &clean_title, &primary_artist) {
            let line_count = bl.lines.len();
            scored.push((
                220,
                LrcCandidate {
                    id: 9_000_001,
                    track_name: clean_title.clone(),
                    artist_name: primary_artist.clone(),
                    album_name: "BetterLyrics (Word-Synced)".to_string(),
                    duration_sec: 0.0,
                    synced: true,
                    line_count,
                    lyrics: bl,
                },
            ));
        }
        if let Some(bini) = Self::fetch_binilyrics(&agent, &clean_title, &primary_artist) {
            let line_count = bini.lines.len();
            scored.push((
                215,
                LrcCandidate {
                    id: 9_000_002,
                    track_name: clean_title.clone(),
                    artist_name: primary_artist.clone(),
                    album_name: "BiniLyrics (Word-Synced)".to_string(),
                    duration_sec: 0.0,
                    synced: true,
                    line_count,
                    lyrics: bini,
                },
            ));
        }
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.synced.cmp(&a.1.synced))
                .then_with(|| b.1.line_count.cmp(&a.1.line_count))
        });
        scored.truncate(12);
        scored.into_iter().map(|(_, c)| c).collect()
    }

    fn url_encode(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
                out.push(b as char);
            } else if b == b' ' {
                out.push('+');
            } else {
                out.push_str(&format!("%{:02X}", b));
            }
        }
        out
    }

    pub fn get_sample_lyrics_for_track(title: &str, artist: &str) -> LyricsData {
        let t = title.to_lowercase();
        if t.contains("dracula") {
            let sample_lrc = r#"
[00:04.20] Oh-oh-oh-oh-oh-oh-oh-oh-oh-oh-oh from and mal
[00:08.50] All I wanna know, all I wanna feel
[00:13.10] (Sing it louder now)
[00:17.80] (Dracula, he do him, he do them)
[00:23.00] (Dracula)
[00:27.40] The moonlit light in twilight blue, the feather in blossom full sunset
[00:32.80] We shadow dancers until dawn is anywhere near us
[00:38.10] No shadow casts that love can't seal in every step
[00:43.50] Tonight when we feel the music heartbeat
[00:48.90] In the end the secret echoes keep us bound
[00:54.30] In the darkness feel the cadence turn around
[00:59.80] Your sweetest voice run into the pulse of day
[01:05.20] We dance into the silver water
[01:10.70] No audio wave all night is lost in the dark shield
[01:16.20] Stand beside the shadow in the silver room
[01:21.80] We shout our names until the neon lights resume
"#;
            return Self::parse_lrc(sample_lrc);
        } else if t.contains("reflections") {
            let sample_lrc = r#"
[00:06.10] Where have you been?
[00:10.50] Do you know if you're coming back?
[00:15.80] We were too close to the stars
[00:21.20] I never thought we'd drift apart
[00:27.00] In the mirrors of my mind
[00:32.50] I still see your reflections shining
[00:38.20] Through the obsidian night
[00:43.70] Every pulse is beating for you
[00:49.00] Can you hear the frequency?
[00:54.50] We are tuned to eternity
"#;
            return Self::parse_lrc(sample_lrc);
        } else if t.contains("sweater") {
            let sample_lrc = r#"
[00:05.00] All I am is a man
[00:08.20] I want the world in my hands
[00:12.40] I hate the beach but I stand
[00:15.90] In California with my toes in the sand
[00:20.10] Use the sleeves of my sweater
[00:23.50] Let's have an adventure
[00:27.00] Head in the clouds but my gravity centered
[00:31.40] Touch my neck and I'll touch yours
[00:35.80] You in those little high waisted shorts
[00:40.20] She knows what I think about
[00:44.00] And what I think about
[00:47.50] One love, two mouths
[00:51.00] One love, one house
"#;
            return Self::parse_lrc(sample_lrc);
        }

        let _ = (title, artist);
        LyricsData::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lrc() {
        let sample = "[00:12.34] Hello world\n[01:02.50] Next line";
        let lyrics = MetadataScanner::parse_lrc(sample);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(lyrics.lines[0].text, "Hello world");
        assert!((lyrics.lines[0].time_sec - 12.34).abs() < 0.01);
        assert!(lyrics.lines[0].words.is_empty());
    }

    #[test]
    fn test_parse_enhanced_lrc_words() {
        let sample = "[00:12.00] <00:12.00>Hello <00:12.50>world <00:13.00>";
        let lyrics = MetadataScanner::parse_lrc(sample);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 1);
        assert_eq!(lyrics.lines[0].text, "Hello world");
        assert_eq!(lyrics.lines[0].words.len(), 2);
        assert_eq!(lyrics.lines[0].words[0].text, "Hello ");
        assert!((lyrics.lines[0].words[0].time_sec - 12.0).abs() < 0.01);
        assert_eq!(lyrics.lines[0].words[0].end_sec, Some(12.5));
        assert_eq!(lyrics.lines[0].words[1].text, "world ");
        assert!((lyrics.lines[0].words[1].time_sec - 12.5).abs() < 0.01);
        assert_eq!(lyrics.lines[0].words[1].end_sec, Some(13.0));
    }

    #[test]
    fn test_fetch_lrclib_online() {
        let res = MetadataScanner::fetch_lrclib("Reflections", "The Neighbourhood", None, Some(244.0));
        if let Some(lyrics) = res {
            assert!(lyrics.synced);
            assert!(!lyrics.lines.is_empty());
        }
    }

    #[test]
    fn test_fetch_lrclib_champagne_coast() {
        let res = MetadataScanner::fetch_lrclib("Champagne Coast", "Blood Orange", None, Some(292.0));
        if let Some(lyrics) = res {
            assert!(lyrics.synced);
            let joined = lyrics.lines.iter().map(|l| l.text.to_lowercase()).collect::<Vec<_>>().join(" ");
            assert!(joined.contains("finishing eight or nine"));
        }
    }

    #[test]
    fn test_multi_artist_lrclib_scoring() {
        let (_full, _primary, artists) = MetadataScanner::collect_wanted_artists("Back Home", "Yeat, Joji");
        let want_t = MetadataScanner::normalize_lyric_match("Back Home");
        let want_a = MetadataScanner::normalize_lyric_match("Yeat, Joji");
        let items = vec![
            serde_json::json!({
                "id": 31709461,
                "trackName": "Back Home",
                "artistName": "Yeat",
                "albumName": "ADL",
                "duration": 194.0,
                "syncedLyrics": "[00:00.84] (I-I-I'm working on dying)"
            }),
            serde_json::json!({
                "id": 31700732,
                "trackName": "Back Home",
                "artistName": "Yeat, Joji",
                "albumName": "ADL",
                "duration": 194.0,
                "syncedLyrics": "[00:01.10] And I told you what I told ya"
            }),
        ];
        let picked = MetadataScanner::pick_best_lrclib_item(&items, &want_t, &want_a, &artists, "adl", Some(194.0))
            .expect("multi-artist item should be picked");
        assert!(picked.lines[0].text.contains("told you"));
    }

    #[test]
    fn test_parse_ttml_word_synced() {
        let sample = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div>
            <p begin="00:10.500" end="00:13.000"><span begin="00:10.500" end="00:11.200">Hello</span> <span begin="00:11.200" end="00:12.000">world</span></p>
            <p begin="14.25s" end="16.00s">Second &amp; final line</p>
        </div></body></tt>"#;
        let parsed = MetadataScanner::parse_ttml(sample, "BetterLyrics");
        assert!(parsed.found);
        assert!(parsed.synced);
        assert_eq!(parsed.source, "BetterLyrics");
        assert_eq!(parsed.lines.len(), 2);
        assert_eq!(parsed.lines[0].text, "Hello world");
        assert_eq!(parsed.lines[0].words.len(), 2);
        assert!((parsed.lines[0].words[0].time_sec - 10.5).abs() < 0.01);
        assert_eq!(parsed.lines[1].text, "Second & final line");
        assert!((parsed.lines[1].time_sec - 14.25).abs() < 0.01);
    }

    #[test]
    fn test_fetch_lrc_red_creep() {
        let lyrics = MetadataScanner::fetch_lyrics_with_provider(
            "Creep",
            "Radiohead",
            Some("Pablo Honey"),
            Some(238.6),
            LyricsProvider::LrcRed,
        )
        .expect("lrc.red should return lyrics for Radiohead - Creep");
        assert!(lyrics.found);
        assert!(lyrics.synced);
        assert!(!lyrics.lines.is_empty());
    }
}
