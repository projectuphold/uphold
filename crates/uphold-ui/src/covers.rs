use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uphold_core::models::{Album, Artist, Playlist, Track};

pub struct DecodedArt {
    pub key: String,
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub avg: Color32,
    pub pal: [Color32; 4],
}

pub struct CoverManager {
    textures: HashMap<String, TextureHandle>,
    colors: HashMap<String, Color32>,
    palettes: HashMap<String, [Color32; 4]>,
    default_texture: Option<TextureHandle>,
    artwork_cache_dir: PathBuf,
    pending_fetches: HashSet<String>,
    failed_fetches: HashMap<String, Instant>,
    art_tx: Sender<Result<DecodedArt, String>>,
    art_rx: Receiver<Result<DecodedArt, String>>,
    disk_tx: Sender<(String, PathBuf, Context)>,
    active_fetches: Arc<AtomicUsize>,
}

struct FetchGuard(Arc<AtomicUsize>);

impl Drop for FetchGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl CoverManager {
    pub fn new(artwork_cache_dir: impl AsRef<Path>) -> Self {
        let dir = artwork_cache_dir.as_ref().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        let (art_tx, art_rx) = channel();
        let (disk_tx, disk_rx) = channel::<(String, PathBuf, Context)>();
        let worker_tx = art_tx.clone();
        std::thread::spawn(move || {
            while let Ok((key, path, ctx)) = disk_rx.recv() {
                let decoded = std::fs::read(&path)
                    .ok()
                    .filter(|b| b.len() > 512)
                    .and_then(|b| decode_art_bytes(key.clone(), &b));
                match decoded {
                    Some(art) => {
                        let _ = worker_tx.send(Ok(art));
                    }
                    None => {
                        let _ = worker_tx.send(Err(key));
                    }
                }
                ctx.request_repaint();
            }
        });
        Self {
            textures: HashMap::new(),
            colors: HashMap::new(),
            palettes: HashMap::new(),
            default_texture: None,
            artwork_cache_dir: dir,
            pending_fetches: HashSet::new(),
            failed_fetches: HashMap::new(),
            art_tx,
            art_rx,
            disk_tx,
            active_fetches: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending_fetches.len()
    }

    pub fn load_logo(&mut self, ctx: &Context) {
        self.load_texture_bytes(
            ctx,
            "logo",
            include_bytes!("../../../assets/brand/uphold_logo_outline.png"),
        );
    }

    pub fn load_all(&mut self, ctx: &Context) {
        let covers_data: &[(&str, &[u8])] = &[
            ("logo", include_bytes!("../../../assets/brand/uphold_logo_outline.png")),
            ("your_essentials", include_bytes!("../../../assets/covers/your_essentials.png")),
            ("dracula", include_bytes!("../../../assets/covers/dracula.png")),
            ("wiped_out", include_bytes!("../../../assets/covers/wiped_out.png")),
            ("alt_ctrl", include_bytes!("../../../assets/covers/alt_ctrl.png")),
            ("random_access_memories", include_bytes!("../../../assets/covers/random_access_memories.png")),
            ("currents", include_bytes!("../../../assets/covers/currents.png")),
            ("peakkk", include_bytes!("../../../assets/covers/peakkk.png")),
            ("night_drive", include_bytes!("../../../assets/covers/night_drive.png")),
        ];

        for (key, bytes) in covers_data {
            self.load_texture_bytes(ctx, key, bytes);
        }
    }

    pub fn prewarm_embedded_covers(&mut self, ctx: &Context) {
        let covers_data: [(&'static str, &'static [u8]); 8] = [
            ("your_essentials", include_bytes!("../../../assets/covers/your_essentials.png")),
            ("dracula", include_bytes!("../../../assets/covers/dracula.png")),
            ("wiped_out", include_bytes!("../../../assets/covers/wiped_out.png")),
            ("alt_ctrl", include_bytes!("../../../assets/covers/alt_ctrl.png")),
            ("random_access_memories", include_bytes!("../../../assets/covers/random_access_memories.png")),
            ("currents", include_bytes!("../../../assets/covers/currents.png")),
            ("peakkk", include_bytes!("../../../assets/covers/peakkk.png")),
            ("night_drive", include_bytes!("../../../assets/covers/night_drive.png")),
        ];
        let mut to_decode = Vec::new();
        for (key, bytes) in covers_data {
            if !self.textures.contains_key(key) && self.pending_fetches.insert(key.to_string()) {
                to_decode.push((key, bytes));
            }
        }
        if to_decode.is_empty() {
            return;
        }
        let tx = self.art_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            for (key, bytes) in to_decode {
                let res = decode_art_bytes(key.to_string(), bytes).ok_or_else(|| key.to_string());
                let _ = tx.send(res);
                ctx_clone.request_repaint();
            }
        });
    }

    fn load_texture_bytes(&mut self, ctx: &Context, key: &str, bytes: &[u8]) {
        if let Some(art) = decode_art_bytes(key.to_string(), bytes) {
            self.upload_decoded_art(ctx, art);
        }
    }

    fn upload_decoded_art(&mut self, ctx: &Context, art: DecodedArt) {
        if self.textures.len() >= 320 {
            if let Some(evict_key) = self
                .textures
                .keys()
                .find(|k| *k != "logo" && !k.starts_with("your_") && *k != &art.key)
                .cloned()
            {
                self.textures.remove(&evict_key);
            }
        }
        let color_image = ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba);
        let handle = ctx.load_texture(&art.key, color_image, TextureOptions::LINEAR);
        self.colors.insert(art.key.clone(), art.avg);
        self.palettes.insert(art.key.clone(), art.pal);
        if art.key == "logo" {
            self.default_texture = Some(handle.clone());
        }
        self.textures.insert(art.key, handle);
    }

    pub fn poll_updates(&mut self, ctx: &Context) {
        let mut uploaded = 0usize;
        while uploaded < 6 {
            let Ok(res) = self.art_rx.try_recv() else {
                break;
            };
            match res {
                Ok(art) => {
                    self.pending_fetches.remove(&art.key);
                    self.failed_fetches.remove(&art.key);
                    self.upload_decoded_art(ctx, art);
                    uploaded += 1;
                }
                Err(key) => {
                    self.pending_fetches.remove(&key);
                    self.failed_fetches.insert(key, Instant::now());
                }
            }
        }
        if uploaded == 6 {
            ctx.request_repaint();
        }
    }

    pub fn prewarm_disk_cover_for_track(&mut self, ctx: &Context, track: &Track) {
        let key = format!("track:{}", track.id);
        if self.should_skip_fetch(&key) {
            return;
        }
        let cache_file = self.artwork_cache_dir.join(format!("{}.img", Self::safe_cache_name(&track.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
        }
    }

    pub fn prewarm_disk_cover_for_playlist(&mut self, ctx: &Context, playlist: &Playlist) {
        let key = format!("playlist:{}", playlist.id);
        if !self.should_skip_fetch(&key) {
            let cache_file = self.artwork_cache_dir.join(format!("pl_{}.img", Self::safe_cache_name(&playlist.id)));
            if cache_file.exists() {
                self.pending_fetches.insert(key.clone());
                let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
                return;
            }
        }
        if let Some(first) = playlist.tracks.first() {
            self.prewarm_disk_cover_for_track(ctx, first);
        }
    }

    fn safe_cache_name(track_id: &str) -> String {
        track_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect()
    }

    fn should_skip_fetch(&mut self, key: &str) -> bool {
        if self.textures.contains_key(key) || self.pending_fetches.contains(key) {
            return true;
        }
        if let Some(when) = self.failed_fetches.get(key) {
            if when.elapsed() < Duration::from_secs(20) {
                return true;
            }
            self.failed_fetches.remove(key);
        }
        false
    }

    pub fn cached_file_for_track(&self, track: &Track) -> Option<PathBuf> {
        let cache_file = self
            .artwork_cache_dir
            .join(format!("{}.img", Self::safe_cache_name(&track.id)));
        if cache_file.exists() {
            Some(cache_file)
        } else {
            None
        }
    }

    pub fn ensure_track_cover(&mut self, ctx: &Context, track: &Track) {
        let key = format!("track:{}", track.id);
        if self.should_skip_fetch(&key) {
            return;
        }

        let cache_file = self.artwork_cache_dir.join(format!("{}.img", Self::safe_cache_name(&track.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
            return;
        }

        if self.active_fetches.load(Ordering::Relaxed) >= 8 {
            return;
        }
        self.active_fetches.fetch_add(1, Ordering::AcqRel);
        let active = Arc::clone(&self.active_fetches);
        self.pending_fetches.insert(key.clone());
        let tx = self.art_tx.clone();
        let ctx_clone = ctx.clone();
        let track_id = track.id.clone();
        let stream_url = track.stream_url.clone();
        let title = track.title.clone();
        let artist = track.artist.clone();
        let direct_url = track.artwork_url.clone();

        std::thread::spawn(move || {
            let _guard = FetchGuard(active);
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();

            let mut fetched: Option<Vec<u8>> = None;

            if let Some(ref url) = direct_url {
                if url.starts_with("http") && !url.contains("unsplash.com") {
                    fetched = fetch_image_bytes(&agent, url);
                }
            }

            if fetched.is_none() {
                let clean_title = clean_search_term(&title);
                let clean_artist = clean_search_term(artist.split(',').next().unwrap_or(&artist));
                let primary_q = format!("{} {}", clean_artist, clean_title).trim().to_string();
                fetched = fetch_itunes_art_verified(&agent, &primary_q, &clean_artist, &clean_title, "song")
                    .or_else(|| {
                        let base_title = clean_title.split('(').next().unwrap_or(&clean_title).trim();
                        let fallback_q = format!("{} {}", clean_artist, base_title).trim().to_string();
                        fetch_itunes_art_verified(&agent, &fallback_q, &clean_artist, base_title, "album")
                    })
                    .or_else(|| {
                        let base_title = clean_title.split('(').next().unwrap_or(&clean_title).trim();
                        fetch_deezer_art(&agent, &clean_artist, base_title)
                    })
                    .or_else(|| {
                        let base_title = clean_title.split('(').next().unwrap_or(&clean_title).trim();
                        fetch_cover_art_archive(&agent, &clean_artist, base_title)
                    });
            }

            if fetched.is_none() {
                if let Some(vid) = extract_youtube_id(&track_id, stream_url.as_deref()) {
                    let yt_thumb = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid);
                    fetched = fetch_image_bytes(&agent, &yt_thumb);
                }
            }

            if let Some(bytes) = fetched {
                let _ = std::fs::write(&cache_file, &bytes);
                let _ = tx.send(decode_art_bytes(key.clone(), &bytes).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn ensure_album_cover(&mut self, ctx: &Context, album: &Album) {
        let key = format!("album:{}", album.id);
        if self.should_skip_fetch(&key) {
            return;
        }

        let cache_file = self.artwork_cache_dir.join(format!("alb_{}.img", Self::safe_cache_name(&album.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
            return;
        }

        if self.active_fetches.load(Ordering::Relaxed) >= 8 {
            return;
        }
        self.active_fetches.fetch_add(1, Ordering::AcqRel);
        let active = Arc::clone(&self.active_fetches);
        self.pending_fetches.insert(key.clone());
        let tx = self.art_tx.clone();
        let ctx_clone = ctx.clone();
        let direct_url = album
            .artwork_url
            .clone()
            .or_else(|| album.tracks.first().and_then(|t| t.artwork_url.clone()));
        let clean_alb_artist = clean_search_term(&album.artist);
        let clean_alb_title = clean_search_term(&album.title);
        let query = format!("{} {}", clean_alb_artist, clean_alb_title);

        std::thread::spawn(move || {
            let _guard = FetchGuard(active);
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();

            let mut fetched = direct_url
                .as_deref()
                .filter(|u| u.starts_with("http") && !u.contains("unsplash.com"))
                .and_then(|u| fetch_image_bytes(&agent, u));

            if fetched.is_none() {
                fetched = fetch_itunes_art(&agent, &query, "album")
                    .or_else(|| fetch_itunes_art(&agent, &query, "song"))
                    .or_else(|| fetch_deezer_album_art(&agent, &clean_alb_artist, &clean_alb_title))
                    .or_else(|| fetch_cover_art_archive(&agent, &clean_alb_artist, &clean_alb_title));
            }

            if let Some(bytes) = fetched {
                let _ = std::fs::write(&cache_file, &bytes);
                let _ = tx.send(decode_art_bytes(key.clone(), &bytes).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn ensure_artist_cover(&mut self, ctx: &Context, artist: &Artist) {
        let key = format!("artist:{}", artist.id);
        if self.should_skip_fetch(&key) {
            return;
        }

        let cache_file = self.artwork_cache_dir.join(format!("art_{}.img", Self::safe_cache_name(&artist.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
            return;
        }

        if self.active_fetches.load(Ordering::Relaxed) >= 8 {
            return;
        }
        self.active_fetches.fetch_add(1, Ordering::AcqRel);
        let active = Arc::clone(&self.active_fetches);
        self.pending_fetches.insert(key.clone());
        let tx = self.art_tx.clone();
        let ctx_clone = ctx.clone();
        let direct_url = artist
            .image_url
            .clone()
            .or_else(|| artist.albums.first().and_then(|a| a.artwork_url.clone()))
            .or_else(|| artist.top_tracks.first().and_then(|t| t.artwork_url.clone()));
        let name = clean_search_term(artist.name.split(',').next().unwrap_or(&artist.name));

        std::thread::spawn(move || {
            let _guard = FetchGuard(active);
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();

            let mut fetched = direct_url
                .as_deref()
                .filter(|u| u.starts_with("http") && !u.contains("unsplash.com"))
                .and_then(|u| fetch_image_bytes(&agent, u));

            if fetched.is_none() && !name.is_empty() {
                let dz_url = format!("https://api.deezer.com/search/artist?q={}&limit=1", url_encode(&name));
                if let Ok(resp) = agent.get(&dz_url).set("User-Agent", "UPHOLD/1.0.0").call() {
                    if let Ok(json) = resp.into_json::<serde_json::Value>() {
                        if let Some(pic) = json
                            .get("data")
                            .and_then(|d| d.as_array())
                            .and_then(|a| a.first())
                            .and_then(|item| {
                                item.get("picture_xl")
                                    .or_else(|| item.get("picture_big"))
                                    .or_else(|| item.get("picture_medium"))
                            })
                            .and_then(|v| v.as_str())
                        {
                            fetched = fetch_image_bytes(&agent, pic);
                        }
                    }
                }
            }

            if fetched.is_none() && !name.is_empty() {
                fetched = fetch_itunes_art(&agent, &name, "album")
                    .or_else(|| fetch_itunes_art(&agent, &name, "song"));
            }

            if let Some(bytes) = fetched {
                let _ = std::fs::write(&cache_file, &bytes);
                let _ = tx.send(decode_art_bytes(key.clone(), &bytes).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn get(&self, key: &str) -> Option<&TextureHandle> {
        self.textures.get(key)
    }

    pub fn collage_for_tracks<'a>(&'a self, tracks: &[Track]) -> Vec<&'a TextureHandle> {
        let mut out: Vec<&'a TextureHandle> = Vec::with_capacity(4);
        let mut seen_ids = HashSet::new();
        for t in tracks {
            if !seen_ids.insert(&t.id) {
                continue;
            }
            if let Some(tex) = self.get_for_track(t) {
                out.push(tex);
                if out.len() == 4 {
                    break;
                }
            }
        }
        out
    }

    pub fn get_logo(&self) -> Option<&TextureHandle> {
        self.textures.get("logo").or(self.default_texture.as_ref())
    }

    pub fn color(&self, key: &str) -> Color32 {
        self.colors.get(key).copied().unwrap_or(Color32::from_rgb(120, 90, 220))
    }

    pub fn key_for_track(&self, track: &Track) -> &'static str {
        let title = track.title.to_lowercase();
        let artist = track.artist.to_lowercase();
        let album = track.album.as_deref().unwrap_or("").to_lowercase();

        if title.contains("dracula") || album.contains("dracula") {
            "dracula"
        } else if title.contains("wiped") || album.contains("wiped") || title.contains("sweater") || title.contains("softcore") || title.contains("reflections") || title.contains("daddy") || artist.contains("neighbourhood") {
            "wiped_out"
        } else if title.contains("let it happen") || title.contains("currents") || album.contains("currents") {
            "currents"
        } else if title.contains("get lucky") || album.contains("random access") || artist.contains("daft punk") {
            "random_access_memories"
        } else if title.contains("midnight") || title.contains("night") || title.contains("drive") || artist.contains("m83") {
            "night_drive"
        } else if title.contains("peak") || title.contains("cat") {
            "peakkk"
        } else if title.contains("alt") || artist.contains("billie") {
            "alt_ctrl"
        } else {
            "your_essentials"
        }
    }

    pub fn get_for_track(&self, track: &Track) -> Option<&TextureHandle> {
        let real_key = format!("track:{}", track.id);
        self.textures.get(&real_key)
    }

    pub fn get_for_album(&self, album: &Album) -> Option<&TextureHandle> {
        let key = format!("album:{}", album.id);
        if let Some(tex) = self.textures.get(&key) {
            return Some(tex);
        }
        album.tracks.first().and_then(|t| self.get_for_track(t))
    }

    pub fn get_for_artist(&self, artist: &Artist) -> Option<&TextureHandle> {
        let key = format!("artist:{}", artist.id);
        if let Some(tex) = self.textures.get(&key) {
            return Some(tex);
        }
        artist
            .albums
            .first()
            .and_then(|a| self.get_for_album(a))
            .or_else(|| artist.top_tracks.first().and_then(|t| self.get_for_track(t)))
    }

    pub fn ensure_playlist_cover(&mut self, ctx: &Context, playlist: &Playlist) {
        let Some(ref url) = playlist.artwork_url else {
            return;
        };
        if !url.starts_with("http") {
            return;
        }
        let key = format!("playlist:{}", playlist.id);
        if self.should_skip_fetch(&key) {
            return;
        }

        let cache_file = self.artwork_cache_dir.join(format!("pl_{}.img", Self::safe_cache_name(&playlist.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
            return;
        }

        if self.active_fetches.load(Ordering::Relaxed) >= 8 {
            return;
        }
        self.active_fetches.fetch_add(1, Ordering::AcqRel);
        let active = Arc::clone(&self.active_fetches);
        self.pending_fetches.insert(key.clone());
        let tx = self.art_tx.clone();
        let ctx_clone = ctx.clone();
        let url_clone = url.clone();
        std::thread::spawn(move || {
            let _guard = FetchGuard(active);
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();
            if let Some(buf) = fetch_image_bytes(&agent, &url_clone) {
                let _ = std::fs::write(&cache_file, &buf);
                let _ = tx.send(decode_art_bytes(key.clone(), &buf).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn get_for_playlist(&self, playlist: &Playlist) -> Option<&TextureHandle> {
        let key = format!("playlist:{}", playlist.id);
        if let Some(tex) = self.textures.get(&key) {
            return Some(tex);
        }
        if let Some(first) = playlist.tracks.first() {
            return self.get_for_track(first);
        }
        None
    }

    pub fn color_for_track(&self, track: &Track) -> Color32 {
        let real_key = format!("track:{}", track.id);
        if let Some(col) = self.colors.get(&real_key) {
            return *col;
        }
        self.color(self.key_for_track(track))
    }

    pub fn palette_for_track(&self, track: &Track) -> [Color32; 4] {
        let real_key = format!("track:{}", track.id);
        if let Some(pal) = self.palettes.get(&real_key) {
            return *pal;
        }
        let fallback_key = self.key_for_track(track);
        if let Some(pal) = self.palettes.get(fallback_key) {
            return *pal;
        }
        let c = self.color(fallback_key);
        [c; 4]
    }
}

fn fetch_image_bytes(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let resp = agent.get(url).set("User-Agent", "UPHOLD/1.0.0").call().ok()?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).ok()?;
    if buf.len() > 512 {
        Some(buf)
    } else {
        None
    }
}

fn fetch_itunes_art(agent: &ureq::Agent, query: &str, entity: &str) -> Option<Vec<u8>> {
    if query.trim().is_empty() {
        return None;
    }
    let itunes_url = format!(
        "https://itunes.apple.com/search?term={}&entity={}&limit=1",
        url_encode(query),
        entity
    );
    let resp = agent.get(&itunes_url).set("User-Agent", "UPHOLD/1.0.0").call().ok()?;
    let json = resp.into_json::<serde_json::Value>().ok()?;
    let art_100 = json
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .and_then(|item| item.get("artworkUrl100"))
        .and_then(|v| v.as_str())?;
    let art_600 = art_100.replace("100x100bb", "600x600bb");
    fetch_image_bytes(agent, &art_600)
}

fn fetch_itunes_art_verified(
    agent: &ureq::Agent,
    query: &str,
    expected_artist: &str,
    expected_title: &str,
    entity: &str,
) -> Option<Vec<u8>> {
    if query.trim().is_empty() {
        return None;
    }
    let itunes_url = format!(
        "https://itunes.apple.com/search?term={}&entity={}&limit=5",
        url_encode(query),
        entity
    );
    let resp = agent.get(&itunes_url).set("User-Agent", "UPHOLD/1.0.0").call().ok()?;
    let json = resp.into_json::<serde_json::Value>().ok()?;
    let results = json.get("results").and_then(|r| r.as_array())?;

    let exp_art = expected_artist.to_ascii_lowercase();
    let exp_ttl = expected_title.to_ascii_lowercase();
    for item in results {
        let got_art = item
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let got_ttl = item
            .get("trackName")
            .or_else(|| item.get("collectionName"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let artist_ok = exp_art.is_empty()
            || exp_art == "unknown"
            || got_art.contains(&exp_art)
            || exp_art.contains(&got_art);
        let title_ok = exp_ttl.is_empty()
            || got_ttl.contains(&exp_ttl)
            || exp_ttl.contains(&got_ttl);
        if artist_ok && title_ok {
            if let Some(art_100) = item.get("artworkUrl100").and_then(|v| v.as_str()) {
                let art_600 = art_100.replace("100x100bb", "600x600bb");
                if let Some(bytes) = fetch_image_bytes(agent, &art_600) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn clean_search_term(s: &str) -> String {
    let base = s
        .split('(')
        .next()
        .unwrap_or(s)
        .split('[')
        .next()
        .unwrap_or(s);
    let lower = base.to_ascii_lowercase();
    let cut = if let Some(idx) = lower.find(" feat.") {
        &base[..idx]
    } else if let Some(idx) = lower.find(" ft.") {
        &base[..idx]
    } else {
        base
    };
    cut.replace("- Topic", "").trim().to_string()
}

fn extract_youtube_id(track_id: &str, stream_url: Option<&str>) -> Option<String> {
    if let Some(url) = stream_url {
        if let Some(pos) = url.find("v=") {
            let id: String = url[pos + 2..].chars().take(11).collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
        if let Some(pos) = url.find("youtu.be/") {
            let id: String = url[pos + 9..].chars().take(11).collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
    }
    let trimmed = track_id.strip_prefix("yt_").unwrap_or(track_id);
    if trimmed.len() == 11
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Some(trimmed.to_string());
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

fn decode_art_bytes(key: String, bytes: &[u8]) -> Option<DecodedArt> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let max_dim = 200;
    let scaled = if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
        dyn_img.thumbnail(max_dim, max_dim)
    } else {
        dyn_img.clone()
    };
    let rgba = scaled.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;

    let small = dyn_img.thumbnail(24, 24).to_rgb8();
    let (sw, sh) = small.dimensions();
    let mut quad_sums = [(0u64, 0u64, 0u64, 0u64); 4];
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for (px_x, px_y, px) in small.enumerate_pixels() {
        let [pr, pg, pb] = px.0;
        let mx = pr.max(pg).max(pb) as i32;
        let mn = pr.min(pg).min(pb) as i32;
        let sat = (mx - mn).max(0) as u64;
        let weight = 1 + (sat * sat) / 16 + (mx as u64) / 32;
        r += pr as u64 * weight;
        g += pg as u64 * weight;
        b += pb as u64 * weight;
        n += weight;

        let qi = ((px_y >= sh / 2) as usize) * 2 + ((px_x >= sw / 2) as usize);
        quad_sums[qi].0 += pr as u64 * weight;
        quad_sums[qi].1 += pg as u64 * weight;
        quad_sums[qi].2 += pb as u64 * weight;
        quad_sums[qi].3 += weight;
    }

    let avg = if n > 0 {
        Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
    } else {
        Color32::from_rgb(120, 90, 220)
    };
    let mut pal = [avg; 4];
    for (i, (qr, qg, qb, qn)) in quad_sums.iter().enumerate() {
        if *qn > 0 {
            let cr = ((*qr / *qn) as u8).max(24);
            let cg = ((*qg / *qn) as u8).max(24);
            let cb = ((*qb / *qn) as u8).max(28);
            pal[i] = Color32::from_rgb(cr, cg, cb);
        }
    }

    Some(DecodedArt {
        key,
        rgba: rgba.into_raw(),
        width,
        height,
        avg,
        pal,
    })
}

fn fetch_deezer_art(agent: &ureq::Agent, artist: &str, title: &str) -> Option<Vec<u8>> {
    let q = format!("{} {}", artist, title);
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let mut enc = String::with_capacity(q.len() * 2);
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            enc.push(b as char);
        } else if b == b' ' {
            enc.push('+');
        } else {
            enc.push_str(&format!("%{:02X}", b));
        }
    }
    let url = format!("https://api.deezer.com/search?q={}&limit=3", enc);
    let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0").call().ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let data = json.get("data")?.as_array()?;
    let want_t = title.to_lowercase();
    let want_a = artist.split_whitespace().next().unwrap_or("").to_lowercase();
    for item in data {
        let cand_t = item.get("title").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        let cand_a = item
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let title_ok = want_t.is_empty() || cand_t.contains(&want_t) || want_t.contains(&cand_t);
        let artist_ok = want_a.is_empty() || cand_a.contains(&want_a);
        if !(title_ok && artist_ok) {
            continue;
        }
        let img_url = item
            .get("album")
            .and_then(|a| a.get("cover_big").or_else(|| a.get("cover_medium")))
            .and_then(|v| v.as_str())?;
        if let Some(bytes) = fetch_image_bytes(agent, img_url) {
            return Some(bytes);
        }
    }
    None
}

fn fetch_deezer_album_art(agent: &ureq::Agent, artist: &str, album_title: &str) -> Option<Vec<u8>> {
    let q = format!("{} {}", artist, album_title).trim().to_string();
    if q.is_empty() {
        return None;
    }
    let enc = url_encode(&q);
    let url = format!("https://api.deezer.com/search/album?q={}&limit=3", enc);
    let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0").call().ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let data = json.get("data")?.as_array()?;
    for item in data {
        let img_url = item
            .get("cover_xl")
            .or_else(|| item.get("cover_big"))
            .or_else(|| item.get("cover_medium"))
            .and_then(|v| v.as_str());
        if let Some(u) = img_url {
            if let Some(bytes) = fetch_image_bytes(agent, u) {
                return Some(bytes);
            }
        }
    }
    None
}

fn fetch_cover_art_archive(agent: &ureq::Agent, artist: &str, title: &str) -> Option<Vec<u8>> {
    let q = if artist.trim().is_empty() {
        title.trim().to_string()
    } else {
        format!("release:\"{}\" AND artist:\"{}\"", title.trim(), artist.trim())
    };
    if q.is_empty() {
        return None;
    }
    let enc = url_encode(&q);
    let mb_url = format!("https://musicbrainz.org/ws/2/release/?query={}&fmt=json&limit=2", enc);
    let resp = agent
        .get(&mb_url)
        .set("User-Agent", "UPHOLD/1.0.5 ( https://upld.top )")
        .call()
        .ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let releases = json.get("releases")?.as_array()?;
    for rel in releases {
        if let Some(mbid) = rel.get("id").and_then(|v| v.as_str()) {
            let caa_url = format!("https://coverartarchive.org/release/{}/front-500", mbid);
            if let Some(bytes) = fetch_image_bytes(agent, &caa_url) {
                return Some(bytes);
            }
        }
    }
    None
}
