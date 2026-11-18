use log::info;
use std::path::Path;
use walkdir::WalkDir;
use uphold_core::error::Result;
use uphold_core::models::{LyricLine, LyricWord, LyricsData, Track};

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

        let id = format!("local-{}", uuid::Uuid::new_v4().simple());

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
                });
            }
        }

        lines.sort_by(|a, b| a.time_sec.partial_cmp(&b.time_sec).unwrap_or(std::cmp::Ordering::Equal));

        let plain_lyrics = lines.iter().map(|l| l.text.clone()).collect::<Vec<String>>().join("\n");
        let has_synced = !lines.is_empty();

        LyricsData {
            found: has_synced || !plain_lyrics.is_empty(),
            synced: has_synced,
            lines,
            plain_lyrics,
            source: "lrc".to_string(),
        }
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

    pub fn fetch_lrclib(title: &str, artist: &str, album: Option<&str>, duration: Option<f64>) -> Option<LyricsData> {
        info!("Querying LRCLIB API for '{}' by '{}'", title, artist);

        let clean_title = title.split('(').next().unwrap_or(title).split('-').next().unwrap_or(title).trim();
        let clean_artist = artist
            .split(',')
            .next()
            .unwrap_or(artist)
            .split(" - ")
            .next()
            .unwrap_or(artist)
            .split('(')
            .next()
            .unwrap_or(artist)
            .trim();

        let mut url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            Self::url_encode(clean_title),
            Self::url_encode(clean_artist)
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

        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(4))
            .build();

        if let Ok(resp) = agent.get(&url)
            .set("User-Agent", "UPHOLD/1.0.0 (https://upld.top)")
            .call()
        {
            if let Ok(json) = resp.into_json::<serde_json::Value>() {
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

        let search_url = format!(
            "https://lrclib.net/api/search?q={}",
            Self::url_encode(&format!("{} {}", clean_artist, clean_title))
        );

        if let Ok(resp) = agent.get(&search_url)
            .set("User-Agent", "UPHOLD/1.0.0 (https://upld.top)")
            .call()
        {
            if let Ok(arr) = resp.into_json::<Vec<serde_json::Value>>() {
                let want_t = clean_title.to_lowercase();
                let want_a = clean_artist.to_lowercase();
                let primary_a = want_a.split_whitespace().next().unwrap_or("");
                for item in arr {
                    let cand_t = item
                        .get("trackName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let cand_a = item
                        .get("artistName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let title_ok = !want_t.is_empty()
                        && (cand_t.contains(&want_t) || want_t.contains(&cand_t));
                    let artist_ok = !primary_a.is_empty()
                        && (cand_a.contains(&want_a)
                            || want_a.contains(&cand_a)
                            || cand_a.contains(primary_a));
                    let dur_ok = match (duration, item.get("duration").and_then(|v| v.as_f64())) {
                        (Some(d1), Some(d2)) if d1 > 1.0 && d2 > 1.0 => (d1 - d2).abs() <= 15.0,
                        _ => true,
                    };
                    if !(title_ok && artist_ok && dur_ok) {
                        continue;
                    }
                    if let Some(synced) = item.get("syncedLyrics").and_then(|v| v.as_str()) {
                        if !synced.trim().is_empty() {
                            let mut data = Self::parse_lrc(synced);
                            data.source = "LRCLIB".to_string();
                            return Some(data);
                        }
                    }
                    if let Some(plain) = item.get("plainLyrics").and_then(|v| v.as_str()) {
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

        None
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
}
