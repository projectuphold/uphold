use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uphold_core::models::{Album, Track};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscoveryFeed {
    pub updated_epoch_secs: u64,
    pub history_sig: String,
    pub featured_releases: Vec<Album>,
    pub trending_queries: Vec<String>,
    pub trending_tracks: Vec<Track>,
    pub top_picks: Vec<Track>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn load_cached_feed(path: &Path) -> Option<DiscoveryFeed> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<DiscoveryFeed>(&raw).ok()
}

pub fn save_cached_feed(path: &Path, feed: &DiscoveryFeed) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(feed) {
        let _ = std::fs::write(path, json);
    }
}

pub fn compute_history_sig(history_tracks: &[Track]) -> String {
    let mut parts: Vec<String> = history_tracks
        .iter()
        .take(12)
        .map(|t| format!("{}:{}", t.id, t.play_count))
        .collect();
    parts.sort();
    parts.join("|")
}

fn norm_key(title: &str, artist: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .flat_map(|c| c.to_lowercase())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("{}::{}", clean(title), clean(artist))
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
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

pub fn fetch_live_featured_and_trending(agent: &ureq::Agent) -> (Vec<Album>, Vec<String>, Vec<Track>) {
    let mut featured = fetch_apple_new_albums(agent);
    if featured.is_empty() {
        featured = fetch_deezer_chart_albums(agent);
    }
    if featured.is_empty() {
        featured = fetch_itunes_top_albums(agent);
    }

    let (mut trending_queries, mut trending_tracks) = fetch_deezer_chart_tracks(agent);
    if trending_queries.is_empty() {
        let (aq, at) = fetch_apple_trending_songs(agent);
        trending_queries = aq;
        trending_tracks = at;
    }

    (featured, trending_queries, trending_tracks)
}

fn fetch_apple_new_albums(agent: &ureq::Agent) -> Vec<Album> {
    let url = "https://rss.applemarketingtools.com/api/v2/us/music/most-played/12/albums.json";
    let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() else {
        return Vec::new();
    };
    let Ok(json) = resp.into_json::<serde_json::Value>() else {
        return Vec::new();
    };
    let Some(results) = json["feed"]["results"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in results {
        let id = item["id"].as_str().unwrap_or("");
        let name = item["name"].as_str().unwrap_or("").trim();
        let artist = item["artistName"].as_str().unwrap_or("").trim();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let art = item["artworkUrl100"]
            .as_str()
            .map(|u| u.replace("100x100bb", "600x600bb").replace("100x100-", "600x600-"));
        out.push(Album {
            id: format!("itunes-alb-{}", id),
            title: name.to_string(),
            artist: artist.to_string(),
            year: item["releaseDate"]
                .as_str()
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse().ok()),
            artwork_url: art,
            track_count: 0,
            tracks: Vec::new(),
        });
    }
    out
}

fn fetch_itunes_top_albums(agent: &ureq::Agent) -> Vec<Album> {
    let url = "https://itunes.apple.com/us/rss/topalbums/limit=12/json";
    let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() else {
        return Vec::new();
    };
    let Ok(json) = resp.into_json::<serde_json::Value>() else {
        return Vec::new();
    };
    let Some(entries) = json["feed"]["entry"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in entries {
        let id = item["id"]["attributes"]["im:id"].as_str().unwrap_or("");
        let name = item["im:name"]["label"].as_str().unwrap_or("").trim();
        let artist = item["im:artist"]["label"].as_str().unwrap_or("").trim();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let art = item["im:image"]
            .as_array()
            .and_then(|arr| arr.last())
            .and_then(|v| v["label"].as_str())
            .map(|u| u.replace("170x170bb", "600x600bb").replace("100x100bb", "600x600bb"));
        out.push(Album {
            id: format!("itunes-alb-{}", id),
            title: name.to_string(),
            artist: artist.to_string(),
            year: None,
            artwork_url: art,
            track_count: 0,
            tracks: Vec::new(),
        });
    }
    out
}

fn fetch_deezer_chart_albums(agent: &ureq::Agent) -> Vec<Album> {
    let url = "https://api.deezer.com/chart/0/albums?limit=12";
    let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() else {
        return Vec::new();
    };
    let Ok(json) = resp.into_json::<serde_json::Value>() else {
        return Vec::new();
    };
    let Some(data) = json["data"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in data {
        let id = item["id"].as_u64().unwrap_or(0);
        let title = item["title"].as_str().unwrap_or("").trim();
        let artist = item["artist"]["name"].as_str().unwrap_or("").trim();
        if id == 0 || title.is_empty() {
            continue;
        }
        let art = item["cover_xl"]
            .as_str()
            .or_else(|| item["cover_big"].as_str())
            .or_else(|| item["cover_medium"].as_str())
            .map(|s| s.to_string());
        out.push(Album {
            id: format!("dz-alb-{}", id),
            title: title.to_string(),
            artist: artist.to_string(),
            year: None,
            artwork_url: art,
            track_count: 0,
            tracks: Vec::new(),
        });
    }
    out
}

fn track_from_deezer_item(item: &serde_json::Value) -> Option<Track> {
    let id = item["id"].as_u64()?;
    let title = item["title"].as_str()?.trim();
    let artist = item["artist"]["name"].as_str().unwrap_or("Unknown Artist").trim();
    if title.is_empty() {
        return None;
    }
    let dur = item["duration"].as_f64().unwrap_or(180.0);
    let art = item["album"]["cover_xl"]
        .as_str()
        .or_else(|| item["album"]["cover_big"].as_str())
        .or_else(|| item["album"]["cover_medium"].as_str())
        .map(|s| s.to_string());
    let mut tr = Track::new(format!("dz-{}", id), title, artist);
    tr.album = item["album"]["title"].as_str().map(|s| s.to_string());
    tr.duration = dur;
    tr.artwork_url = art;
    tr.stream_url = Some(uphold_ytdlp::music_search_url(&format!("{} {}", artist, title)));
    tr.source = "youtube".to_string();
    Some(tr)
}

fn fetch_deezer_chart_tracks(agent: &ureq::Agent) -> (Vec<String>, Vec<Track>) {
    let url = "https://api.deezer.com/chart/0/tracks?limit=16";
    let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() else {
        return (Vec::new(), Vec::new());
    };
    let Ok(json) = resp.into_json::<serde_json::Value>() else {
        return (Vec::new(), Vec::new());
    };
    let Some(data) = json["data"].as_array() else {
        return (Vec::new(), Vec::new());
    };
    let mut tracks = Vec::new();
    let mut queries = Vec::new();
    let mut seen_q = HashSet::new();
    for item in data {
        if let Some(tr) = track_from_deezer_item(item) {
            let label = format!("{} - {}", tr.title, tr.artist);
            let k = norm_key(&tr.title, &tr.artist);
            if seen_q.insert(k) && queries.len() < 10 {
                queries.push(label);
            }
            tracks.push(tr);
        }
    }
    (queries, tracks)
}

fn fetch_apple_trending_songs(agent: &ureq::Agent) -> (Vec<String>, Vec<Track>) {
    let url = "https://rss.applemarketingtools.com/api/v2/us/music/most-played/12/songs.json";
    let Ok(resp) = agent.get(url).set("User-Agent", "UPHOLD/1.0.8").call() else {
        return (Vec::new(), Vec::new());
    };
    let Ok(json) = resp.into_json::<serde_json::Value>() else {
        return (Vec::new(), Vec::new());
    };
    let Some(results) = json["feed"]["results"].as_array() else {
        return (Vec::new(), Vec::new());
    };
    let mut queries = Vec::new();
    let mut tracks = Vec::new();
    for item in results {
        let id = item["id"].as_str().unwrap_or("");
        let title = item["name"].as_str().unwrap_or("").trim();
        let artist = item["artistName"].as_str().unwrap_or("").trim();
        if id.is_empty() || title.is_empty() {
            continue;
        }
        queries.push(format!("{} - {}", title, artist));
        let mut tr = Track::new(format!("itunes-{}", id), title, artist);
        tr.artwork_url = item["artworkUrl100"]
            .as_str()
            .map(|u| u.replace("100x100bb", "600x600bb"));
        tr.duration = 200.0;
        tr.stream_url = Some(uphold_ytdlp::music_search_url(&format!("{} {}", artist, title)));
        tr.source = "youtube".to_string();
        tracks.push(tr);
    }
    (queries, tracks)
}

pub fn generate_top_picks_from_history(
    agent: &ureq::Agent,
    history_tracks: &[Track],
    library_tracks: &[Track],
) -> Vec<Track> {
    let mut seeds: Vec<Track> = Vec::new();
    let mut seen_seed = HashSet::new();

    for t in history_tracks {
        if seen_seed.insert(t.id.clone()) {
            seeds.push(t.clone());
        }
    }
    let mut played_lib: Vec<Track> = library_tracks
        .iter()
        .filter(|t| t.play_count > 0 || t.liked)
        .cloned()
        .collect();
    played_lib.sort_by(|a, b| {
        let sa = (a.play_count as i64) * 3 + if a.liked { 6 } else { 0 };
        let sb = (b.play_count as i64) * 3 + if b.liked { 6 } else { 0 };
        sb.cmp(&sa)
    });
    for t in played_lib {
        if seen_seed.insert(t.id.clone()) {
            seeds.push(t);
        }
    }

    if seeds.is_empty() {
        return Vec::new();
    }

    let mut artist_weights: Vec<(String, i64)> = Vec::new();
    for (idx, tr) in seeds.iter().enumerate() {
        let primary = tr
            .artist
            .split(',')
            .next()
            .unwrap_or(&tr.artist)
            .replace('_', " ")
            .trim()
            .to_string();
        if primary.is_empty() || primary.eq_ignore_ascii_case("Unknown Artist") {
            continue;
        }
        let recency = (40_i64 - idx as i64).max(1);
        let w = recency + (tr.play_count as i64) * 4 + if tr.liked { 8 } else { 0 };
        if let Some(existing) = artist_weights
            .iter_mut()
            .find(|(a, _)| a.eq_ignore_ascii_case(&primary))
        {
            existing.1 += w;
        } else {
            artist_weights.push((primary, w));
        }
    }
    artist_weights.sort_by(|a, b| b.1.cmp(&a.1));

    let mut picks: Vec<Track> = Vec::new();
    let mut seen_norm: HashSet<String> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    fn try_push_pick(
        picks: &mut Vec<Track>,
        seen_norm: &mut HashSet<String>,
        seen_ids: &mut HashSet<String>,
        tr: Track,
    ) {
        if picks.len() >= 25 {
            return;
        }
        let nk = norm_key(&tr.title, &tr.artist);
        if seen_norm.contains(&nk) || seen_ids.contains(&tr.id) {
            return;
        }
        seen_norm.insert(nk);
        seen_ids.insert(tr.id.clone());
        picks.push(tr);
    }

    for (artist, _) in artist_weights.iter().take(5) {
        if picks.len() >= 25 {
            break;
        }
        let dz_art = format!("https://api.deezer.com/search/artist?q={}&limit=1", url_encode(artist));
        let mut artist_id: Option<u64> = None;
        if let Ok(resp) = agent.get(&dz_art).set("User-Agent", "UPHOLD/1.0.8").call() {
            if let Ok(json) = resp.into_json::<serde_json::Value>() {
                artist_id = json["data"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v["id"].as_u64());
            }
        }
        if let Some(aid) = artist_id {
            let top_url = format!("https://api.deezer.com/artist/{}/top?limit=8", aid);
            if let Ok(resp) = agent.get(&top_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                if let Ok(json) = resp.into_json::<serde_json::Value>() {
                    if let Some(data) = json["data"].as_array() {
                        for item in data.iter().take(5) {
                            if let Some(tr) = track_from_deezer_item(item) {
                                try_push_pick(&mut picks, &mut seen_norm, &mut seen_ids, tr);
                            }
                        }
                    }
                }
            }
            let rel_url = format!("https://api.deezer.com/artist/{}/related?limit=3", aid);
            if let Ok(resp) = agent.get(&rel_url).set("User-Agent", "UPHOLD/1.0.8").call() {
                if let Ok(json) = resp.into_json::<serde_json::Value>() {
                    if let Some(rel_list) = json["data"].as_array() {
                        for rel in rel_list.iter().take(2) {
                            if let Some(rid) = rel["id"].as_u64() {
                                let rtop = format!("https://api.deezer.com/artist/{}/top?limit=4", rid);
                                if let Ok(r2) = agent.get(&rtop).set("User-Agent", "UPHOLD/1.0.8").call() {
                                    if let Ok(j2) = r2.into_json::<serde_json::Value>() {
                                        if let Some(d2) = j2["data"].as_array() {
                                            for item in d2.iter().take(3) {
                                                if let Some(tr) = track_from_deezer_item(item) {
                                                    try_push_pick(&mut picks, &mut seen_norm, &mut seen_ids, tr);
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
        }
    }

    if picks.len() < 25 {
        for seed in &seeds {
            if picks.len() >= 25 {
                break;
            }
            try_push_pick(&mut picks, &mut seen_norm, &mut seen_ids, seed.clone());
        }
    }

    picks.truncate(25);
    picks
}

pub fn refresh_discovery_feed(
    cache_path: &Path,
    history_tracks: Vec<Track>,
    library_tracks: Vec<Track>,
    force_charts: bool,
) -> DiscoveryFeed {
    let cur_sig = compute_history_sig(&history_tracks);
    let existing = load_cached_feed(cache_path);
    let now = now_secs();

    let charts_fresh = existing
        .as_ref()
        .map(|f| !force_charts && !f.featured_releases.is_empty() && !f.trending_queries.is_empty() && now.saturating_sub(f.updated_epoch_secs) < 6 * 3600)
        .unwrap_or(false);

    let picks_fresh = existing
        .as_ref()
        .map(|f| f.history_sig == cur_sig && (!f.top_picks.is_empty() || history_tracks.is_empty()))
        .unwrap_or(false);

    if charts_fresh && picks_fresh {
        if let Some(f) = existing {
            return f;
        }
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(10))
        .build();

    let (featured_releases, trending_queries, trending_tracks) = if charts_fresh {
        let f = existing.as_ref().unwrap();
        (f.featured_releases.clone(), f.trending_queries.clone(), f.trending_tracks.clone())
    } else {
        let (fr, tq, tt) = fetch_live_featured_and_trending(&agent);
        if fr.is_empty() {
            if let Some(ref f) = existing {
                (f.featured_releases.clone(), if tq.is_empty() { f.trending_queries.clone() } else { tq }, if tt.is_empty() { f.trending_tracks.clone() } else { tt })
            } else {
                (fr, tq, tt)
            }
        } else {
            (fr, tq, tt)
        }
    };

    let top_picks = if picks_fresh {
        existing.as_ref().map(|f| f.top_picks.clone()).unwrap_or_default()
    } else {
        let gp = generate_top_picks_from_history(&agent, &history_tracks, &library_tracks);
        if gp.is_empty() {
            existing.as_ref().map(|f| f.top_picks.clone()).unwrap_or_default()
        } else {
            gp
        }
    };

    let feed = DiscoveryFeed {
        updated_epoch_secs: now,
        history_sig: cur_sig,
        featured_releases,
        trending_queries,
        trending_tracks,
        top_picks,
    };
    save_cached_feed(cache_path, &feed);
    feed
}
