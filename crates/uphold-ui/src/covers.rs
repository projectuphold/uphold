use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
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
    pub source_url: Option<String>,
}

enum CoverReq {
    Track(Track),
    Album(Album),
    Artist(Artist),
}

pub struct CoverManager {
    textures: HashMap<String, TextureHandle>,
    last_used: std::cell::RefCell<HashMap<String, u64>>,
    use_tick: std::cell::Cell<u64>,
    max_textures: usize,
    max_fetches: usize,
    pinned_key: Option<String>,
    colors: HashMap<String, Color32>,
    palettes: HashMap<String, [Color32; 4]>,
    resolved_urls: HashMap<String, String>,
    default_texture: Option<TextureHandle>,
    platform_textures: HashMap<String, TextureHandle>,
    artwork_cache_dir: PathBuf,
    pending_fetches: HashSet<String>,
    failed_fetches: HashMap<String, Instant>,
    pending_requests: std::cell::RefCell<Vec<CoverReq>>,
    art_tx: Sender<Result<DecodedArt, String>>,
    art_rx: Receiver<Result<DecodedArt, String>>,
    disk_tx: Sender<(String, PathBuf, Context)>,
    active_fetches: Arc<AtomicUsize>,
    hd_texture: Option<(String, TextureHandle)>,
    hd_pending_key: Option<String>,
    next_hd_texture: Option<(String, TextureHandle)>,
    next_hd_pending_key: Option<String>,
    hd_allowed: bool,
    hd_prewarm_allowed: bool,
    hd_max_dim: Arc<AtomicUsize>,
    hd_rx: Receiver<(bool, Result<(String, Vec<u8>, usize, usize), String>)>,
    hd_req_tx: Sender<(bool, String, PathBuf, PathBuf, Option<String>, String, String, Context)>,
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
                let side_url = std::fs::read_to_string(path.with_extension("url"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| s.starts_with("http"));
                let decoded = std::fs::read(&path)
                    .ok()
                    .filter(|b| b.len() > 512)
                    .and_then(|b| decode_art_bytes(key.clone(), &b, side_url));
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
        let (hd_tx, hd_rx) = channel::<(bool, Result<(String, Vec<u8>, usize, usize), String>)>();
        let (hd_req_tx, hd_req_rx) = channel::<(bool, String, PathBuf, PathBuf, Option<String>, String, String, Context)>();
        let hd_max_dim = Arc::new(AtomicUsize::new(1400));
        let hd_dim_worker = Arc::clone(&hd_max_dim);
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();
            let mut active_req: Option<(bool, String, PathBuf, PathBuf, Option<String>, String, String, Context)> = None;
            let mut next_req: Option<(bool, String, PathBuf, PathBuf, Option<String>, String, String, Context)> = None;
            loop {
                if active_req.is_none() && next_req.is_none() {
                    let Ok(first) = hd_req_rx.recv() else {
                        break;
                    };
                    if first.0 {
                        next_req = Some(first);
                    } else {
                        active_req = Some(first);
                    }
                }
                while let Ok(newer) = hd_req_rx.try_recv() {
                    if newer.0 {
                        next_req = Some(newer);
                    } else {
                        active_req = Some(newer);
                    }
                }
                let Some((is_next, key, hd_cache_file, card_cache_file, direct_url, title, artist, ctx)) =
                    active_req.take().or_else(|| next_req.take())
                else {
                    continue;
                };

                let mut raw_bytes: Option<Vec<u8>> = None;
                let mut best_dim = 0u32;
                for cand_path in [&hd_cache_file, &card_cache_file] {
                    if let Ok(b) = std::fs::read(cand_path) {
                        if b.len() > 512 {
                            if let Ok(img) = image::load_from_memory(&b) {
                                let dim = img.width().min(img.height());
                                if dim >= 420 && dim > best_dim {
                                    best_dim = dim;
                                    raw_bytes = Some(b);
                                    if best_dim >= 900 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }

                let need_upgrade = best_dim < 900;
                if need_upgrade {
                    let mut fetched: Option<(Vec<u8>, u32)> = raw_bytes.take().map(|b| (b, best_dim));
                    if let Some(u) = direct_url.as_deref().filter(|u| u.starts_with("http") && !u.contains("unsplash.com")) {
                        let hd_u = upgrade_artwork_url_hd(u);
                        if let Some(b) = fetch_image_bytes(&agent, &hd_u) {
                            if let Ok(img) = image::load_from_memory(&b) {
                                let dim = img.width().min(img.height());
                                if dim >= 480 && dim > fetched.as_ref().map(|(_, d)| *d).unwrap_or(0) {
                                    fetched = Some((b, dim));
                                }
                            }
                        }
                        if fetched.as_ref().map(|(_, d)| *d).unwrap_or(0) < 480 && hd_u.contains("maxresdefault") {
                            let sd_u = hd_u.replace("maxresdefault", "sddefault");
                            if let Some(b) = fetch_image_bytes(&agent, &sd_u) {
                                if let Ok(img) = image::load_from_memory(&b) {
                                    let dim = img.width().min(img.height());
                                    if dim >= 420 && dim > fetched.as_ref().map(|(_, d)| *d).unwrap_or(0) {
                                        fetched = Some((b, dim));
                                    }
                                }
                            }
                        }
                    }
                    let need_store_upgrade = fetched.as_ref().map(|(_, d)| *d < 900).unwrap_or(true);
                    if need_store_upgrade && (!title.is_empty() || !artist.is_empty()) {
                        let raw_title = title.replace('_', " ");
                        let raw_artist = artist.replace('_', " ");
                        let first_artist = raw_artist
                            .split(',')
                            .next()
                            .unwrap_or(&raw_artist)
                            .split(" & ")
                            .next()
                            .unwrap_or(&raw_artist)
                            .split(" x ")
                            .next()
                            .unwrap_or(&raw_artist);
                        let clean_title = clean_search_term(&raw_title);
                        let clean_artist = clean_search_term(first_artist);
                        let q = format!("{} {}", clean_artist, clean_title).trim().to_string();
                        if !q.is_empty() {
                            if let Some((b, _)) = fetch_itunes_art_verified(&agent, &q, &clean_artist, &raw_title, "", "song", 70)
                                .or_else(|| fetch_deezer_art(&agent, &clean_artist, &raw_title, "", 70))
                                .or_else(|| {
                                    let base_title = clean_title.split('(').next().unwrap_or(&clean_title).trim();
                                    fetch_cover_art_archive(&agent, &clean_artist, base_title)
                                })
                                .or_else(|| fetch_itunes_art_verified(&agent, &q, &clean_artist, &raw_title, "", "song", 30))
                                .or_else(|| fetch_itunes_art_verified(&agent, &q, &clean_artist, &raw_title, "", "album", 30))
                                .or_else(|| fetch_deezer_art(&agent, &clean_artist, &raw_title, "", 25))
                            {
                                if let Ok(img) = image::load_from_memory(&b) {
                                    let dim = img.width().min(img.height());
                                    if dim > fetched.as_ref().map(|(_, d)| *d).unwrap_or(0) {
                                        fetched = Some((b, dim));
                                    }
                                }
                            }
                        }
                    }
                    if let Some((b, dim)) = fetched {
                        if dim >= 420 {
                            let _ = std::fs::write(&hd_cache_file, &b);
                            raw_bytes = Some(b);
                        }
                    }
                }
                let max_hd_px = (hd_dim_worker.load(Ordering::Relaxed) as u32).clamp(600, 1400);
                let is_real_hd = raw_bytes
                    .as_ref()
                    .and_then(|b| image::load_from_memory(b).ok())
                    .map(|img| img.width().min(img.height()) >= 420)
                    .unwrap_or(false);
                let decoded = if is_real_hd {
                    raw_bytes.and_then(|b| decode_hd_rgba(&b, max_hd_px))
                } else {
                    None
                };
                match decoded {
                    Some((rgba, w, h)) => {
                        let _ = hd_tx.send((is_next, Ok((key, rgba, w, h))));
                    }
                    None => {
                        let _ = hd_tx.send((is_next, Err(key)));
                    }
                }
                ctx.request_repaint();
            }
        });
        Self {
            textures: HashMap::new(),
            last_used: std::cell::RefCell::new(HashMap::new()),
            use_tick: std::cell::Cell::new(1),
            max_textures: 110,
            max_fetches: 8,
            pinned_key: None,
            colors: HashMap::new(),
            palettes: HashMap::new(),
            resolved_urls: HashMap::new(),
            default_texture: None,
            platform_textures: HashMap::new(),
            artwork_cache_dir: dir,
            pending_fetches: HashSet::new(),
            failed_fetches: HashMap::new(),
            pending_requests: std::cell::RefCell::new(Vec::new()),
            art_tx,
            art_rx,
            disk_tx,
            active_fetches: Arc::new(AtomicUsize::new(0)),
            hd_texture: None,
            hd_pending_key: None,
            next_hd_texture: None,
            next_hd_pending_key: None,
            hd_allowed: true,
            hd_prewarm_allowed: true,
            hd_max_dim,
            hd_rx,
            hd_req_tx,
        }
    }

    pub fn ensure_hd_track_cover(&mut self, ctx: &Context, track: &Track, _simple_mode: bool) {
        if !self.hd_allowed {
            return;
        }
        let key = format!("track:{}", track.id);
        if self.hd_texture.as_ref().map(|(k, _)| k.as_str()) == Some(&key) {
            return;
        }
        if let Some((nk, _)) = &self.next_hd_texture {
            if nk == &key {
                self.hd_texture = self.next_hd_texture.take();
                self.hd_pending_key = None;
                return;
            }
        }
        if self.hd_pending_key.as_deref() == Some(&key) {
            return;
        }
        if self
            .failed_fetches
            .get(&format!("hd:{}", key))
            .map(|t| t.elapsed() < Duration::from_secs(20))
            .unwrap_or(false)
        {
            return;
        }
        let safe = Self::safe_cache_name(&track.id);
        let hd_file = self.artwork_cache_dir.join(format!("{}_hd.img", safe));
        let card_file = self.artwork_cache_dir.join(format!("{}.img", safe));
        self.hd_pending_key = Some(key.clone());
        let _ = self.hd_req_tx.send((
            false,
            key,
            hd_file,
            card_file,
            self.resolved_url_for_track(track),
            track.title.clone(),
            track.artist.clone(),
            ctx.clone(),
        ));
    }

    pub fn prewarm_hd_track_cover(&mut self, ctx: &Context, track: &Track) {
        if !self.hd_allowed || !self.hd_prewarm_allowed {
            return;
        }
        let key = format!("track:{}", track.id);
        if self.hd_texture.as_ref().map(|(k, _)| k.as_str()) == Some(&key)
            || self.next_hd_texture.as_ref().map(|(k, _)| k.as_str()) == Some(&key)
            || self.next_hd_pending_key.as_deref() == Some(&key)
        {
            return;
        }
        let safe = Self::safe_cache_name(&track.id);
        let hd_file = self.artwork_cache_dir.join(format!("{}_hd.img", safe));
        let card_file = self.artwork_cache_dir.join(format!("{}.img", safe));
        self.next_hd_pending_key = Some(key.clone());
        let _ = self.hd_req_tx.send((
            true,
            key,
            hd_file,
            card_file,
            self.resolved_url_for_track(track),
            track.title.clone(),
            track.artist.clone(),
            ctx.clone(),
        ));
    }

    pub fn release_hd_cover(&mut self) {
        self.hd_texture = None;
        self.hd_pending_key = None;
        self.next_hd_texture = None;
        self.next_hd_pending_key = None;
    }

    pub fn get_hd_for_track(&self, track: &Track) -> Option<&TextureHandle> {
        let key = format!("track:{}", track.id);
        if let Some((ref hk, ref tex)) = self.hd_texture {
            if hk == &key {
                return Some(tex);
            }
        }
        if let Some((ref nk, ref tex)) = self.next_hd_texture {
            if nk == &key {
                return Some(tex);
            }
        }
        self.get_for_track(track)
    }

    pub fn set_pinned_track(&mut self, track_id: Option<&str>) {
        self.pinned_key = track_id.map(|id| format!("track:{}", id));
    }

    pub fn begin_frame(&self) {
        self.use_tick.set(self.use_tick.get().wrapping_add(1));
    }

    fn touch_key(&self, key: &str) {
        let cur = self.use_tick.get();
        self.last_used.borrow_mut().insert(key.to_string(), cur);
    }

    pub fn set_memory_budget(&mut self, max_textures: usize) {
        self.max_textures = max_textures.max(8);
        self.evict_excess();
    }

    pub fn set_fetch_concurrency(&mut self, max_fetches: usize) {
        self.max_fetches = max_fetches.clamp(1, 12);
    }

    pub fn set_hd_allowed(&mut self, allowed: bool) {
        self.hd_allowed = allowed;
        if !allowed {
            self.hd_texture = None;
            self.hd_pending_key = None;
            self.next_hd_texture = None;
            self.next_hd_pending_key = None;
        }
    }

    pub fn set_hd_config(&mut self, max_dim: usize, prewarm_allowed: bool) {
        let clamped = max_dim.clamp(384, 1400);
        self.hd_max_dim.store(clamped, Ordering::Release);
        self.hd_prewarm_allowed = prewarm_allowed;
        if !prewarm_allowed {
            self.next_hd_texture = None;
            self.next_hd_pending_key = None;
        }
    }

    pub fn evict_for_tray(&mut self) {
        self.hd_texture = None;
        self.hd_pending_key = None;
        let pinned = self.pinned_key.clone();
        self.textures.retain(|k, _| k == "logo" || pinned.as_deref() == Some(k.as_str()));
        self.last_used.borrow_mut().retain(|k, _| self.textures.contains_key(k));
    }

    pub fn spawn_disk_cache_prune(&self, max_bytes: u64) {
        let dir = self.artwork_cache_dir.clone();
        std::thread::spawn(move || {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return;
            };
            let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
            let mut total = 0u64;
            for ent in entries.flatten() {
                let path = ent.path();
                if path.is_file() {
                    if let Ok(meta) = ent.metadata() {
                        let len = meta.len();
                        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                        total = total.saturating_add(len);
                        files.push((path, len, mtime));
                    }
                }
            }
            if total <= max_bytes {
                return;
            }
            files.sort_by_key(|(_, _, mtime)| *mtime);
            let target = (max_bytes * 85) / 100;
            for (path, len, _) in files {
                if total <= target {
                    break;
                }
                if std::fs::remove_file(&path).is_ok() {
                    total = total.saturating_sub(len);
                }
            }
        });
    }

    fn evict_excess(&mut self) {
        let now_tick = self.use_tick.get();
        while self.textures.len() > self.max_textures {
            let pinned = self.pinned_key.as_deref();
            let lu = self.last_used.borrow();
            let victim = self
                .textures
                .keys()
                .filter(|k| {
                    let ks = k.as_str();
                    if ks == "logo" || ks.starts_with("your_") || Some(ks) == pinned {
                        return false;
                    }
                    let used = lu.get(ks).copied().unwrap_or(0);
                    let min_age = if ks.starts_with("playlist:") { 120 } else { 30 };
                    now_tick.saturating_sub(used) > min_age
                })
                .min_by_key(|k| lu.get(*k).copied().unwrap_or(0))
                .cloned();
            drop(lu);
            if let Some(vk) = victim {
                self.textures.remove(&vk);
                self.last_used.borrow_mut().remove(&vk);
            } else {
                break;
            }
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
        self.load_platform_logos(ctx);
    }

    pub fn load_platform_logos(&mut self, ctx: &Context) {
        let logos: [(&str, &[u8]); 10] = [
            ("spotify", include_bytes!("../../../assets/brand/platforms/spotify.png")),
            ("apple_music", include_bytes!("../../../assets/brand/platforms/apple_music.png")),
            ("youtube_music", include_bytes!("../../../assets/brand/platforms/youtube_music.png")),
            ("soundcloud", include_bytes!("../../../assets/brand/platforms/soundcloud.png")),
            ("amazon_music", include_bytes!("../../../assets/brand/platforms/amazon_music.png")),
            ("deezer", include_bytes!("../../../assets/brand/platforms/deezer.png")),
            ("tidal", include_bytes!("../../../assets/brand/platforms/tidal.png")),
            ("bandcamp", include_bytes!("../../../assets/brand/platforms/bandcamp.png")),
            ("audiomack", include_bytes!("../../../assets/brand/platforms/audiomack.png")),
            ("qobuz", include_bytes!("../../../assets/brand/platforms/qobuz.png")),
        ];
        for (key, bytes) in logos {
            if self.platform_textures.contains_key(key) {
                continue;
            }
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let w = rgba.width() as usize;
                let h = rgba.height() as usize;
                let color_image = ColorImage::from_rgba_unmultiplied([w, h], &rgba.into_raw());
                let handle = ctx.load_texture(format!("platform_logo_{}", key), color_image, TextureOptions::LINEAR);
                self.platform_textures.insert(key.to_string(), handle);
            }
        }
    }

    pub fn get_platform_logo(&self, key: &str) -> Option<&TextureHandle> {
        self.platform_textures.get(key)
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
                let res = decode_art_bytes(key.to_string(), bytes, None).ok_or_else(|| key.to_string());
                let _ = tx.send(res);
                ctx_clone.request_repaint();
            }
        });
    }

    fn load_texture_bytes(&mut self, ctx: &Context, key: &str, bytes: &[u8]) {
        if let Some(art) = decode_art_bytes(key.to_string(), bytes, None) {
            self.upload_decoded_art(ctx, art);
        }
    }

    fn upload_decoded_art(&mut self, ctx: &Context, art: DecodedArt) {
        let color_image = ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba);
        let handle = ctx.load_texture(&art.key, color_image, TextureOptions::LINEAR);
        self.colors.insert(art.key.clone(), art.avg);
        self.palettes.insert(art.key.clone(), art.pal);
        if let Some(u) = art.source_url {
            self.resolved_urls.insert(art.key.clone(), u);
        }
        let cur = self.use_tick.get();
        self.last_used.borrow_mut().insert(art.key.clone(), cur);
        if art.key == "logo" {
            self.default_texture = Some(handle.clone());
        }
        self.textures.insert(art.key, handle);
        self.evict_excess();
    }

    pub fn poll_updates(&mut self, ctx: &Context) {
        let mut uploaded = 0usize;
        while uploaded < 10 {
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
        if uploaded == 10 {
            ctx.request_repaint();
        }
        let mut latest_active_hd = None;
        let mut latest_next_hd = None;
        while let Ok((is_next, res)) = self.hd_rx.try_recv() {
            if is_next {
                latest_next_hd = Some(res);
            } else {
                latest_active_hd = Some(res);
            }
        }
        if let Some(res) = latest_active_hd {
            match res {
                Ok((key, rgba, width, height)) => {
                    if self.hd_pending_key.as_deref() == Some(&key) {
                        self.hd_pending_key = None;
                    }
                    let color_image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                    let handle = ctx.load_texture("uphold_hd_active_cover", color_image, TextureOptions::LINEAR);
                    self.hd_texture = Some((key, handle));
                }
                Err(key) => {
                    if self.hd_pending_key.as_deref() == Some(&key) {
                        self.hd_pending_key = None;
                    }
                    self.failed_fetches.insert(format!("hd:{}", key), Instant::now());
                }
            }
        }
        if let Some(res) = latest_next_hd {
            match res {
                Ok((key, rgba, width, height)) => {
                    if self.next_hd_pending_key.as_deref() == Some(&key) {
                        self.next_hd_pending_key = None;
                    }
                    let color_image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                    let handle = ctx.load_texture("uphold_hd_next_cover", color_image, TextureOptions::LINEAR);
                    self.next_hd_texture = Some((key, handle));
                }
                Err(key) => {
                    if self.next_hd_pending_key.as_deref() == Some(&key) {
                        self.next_hd_pending_key = None;
                    }
                }
            }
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
            if when.elapsed() < Duration::from_secs(8) {
                return true;
            }
            self.failed_fetches.remove(key);
        }
        false
    }

    pub fn resolved_url_for_track(&self, track: &Track) -> Option<String> {
        let key = format!("track:{}", track.id);
        if let Some(u) = self.resolved_urls.get(&key) {
            if u.starts_with("http") && !u.contains("unsplash.com") {
                return Some(u.clone());
            }
        }
        let url_side = self
            .artwork_cache_dir
            .join(format!("{}.url", Self::safe_cache_name(&track.id)));
        if let Ok(s) = std::fs::read_to_string(url_side) {
            let trimmed = s.trim();
            if trimmed.starts_with("http") && !trimmed.contains("unsplash.com") {
                return Some(trimmed.to_string());
            }
        }
        track
            .artwork_url
            .as_deref()
            .filter(|u| u.starts_with("http") && !u.contains("unsplash.com"))
            .map(upgrade_artwork_url_hd)
    }

    pub fn windows_cover_for_track(&self, track: &Track) -> Option<String> {
        if let Some(https_u) = self.resolved_url_for_track(track) {
            return Some(https_u);
        }
        let img_path = self.cached_file_for_track(track)?;
        let jpg_path = img_path.with_extension("jpg");
        if !jpg_path.exists() {
            let _ = std::fs::copy(&img_path, &jpg_path);
        }
        if jpg_path.exists() {
            Some(format!("file://{}", jpg_path.display()))
        } else {
            None
        }
    }

    pub fn drain_queued_requests(&mut self, ctx: &Context) {
        let reqs: Vec<CoverReq> = {
            let mut q = self.pending_requests.borrow_mut();
            std::mem::take(&mut *q)
        };
        for req in reqs {
            if self.active_fetches.load(Ordering::Relaxed) >= self.max_fetches {
                break;
            }
            match req {
                CoverReq::Track(t) => self.ensure_track_cover(ctx, &t),
                CoverReq::Album(a) => self.ensure_album_cover(ctx, &a),
                CoverReq::Artist(a) => self.ensure_artist_cover(ctx, &a),
            }
        }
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

        if self.active_fetches.load(Ordering::Relaxed) >= self.max_fetches {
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
        let album_opt = track.album.clone();
        let direct_url = track.artwork_url.clone();

        std::thread::spawn(move || {
            let _guard = FetchGuard(active);
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout_read(Duration::from_secs(10))
                .build();

            let mut fetched: Option<(Vec<u8>, Option<String>)> = None;

            if let Some(ref url) = direct_url {
                if url.starts_with("http") && !url.contains("unsplash.com") {
                    let up = upgrade_artwork_url_hd(url);
                    if up != *url {
                        if let Some(b) = fetch_image_bytes(&agent, &up) {
                            fetched = Some((b, Some(up)));
                        }
                    }
                    if fetched.is_none() {
                        if let Some(b) = fetch_image_bytes(&agent, url) {
                            fetched = Some((b, Some(url.clone())));
                        }
                    }
                }
            }

            let raw_title = title.replace('_', " ");
            let raw_artist = artist.replace('_', " ");
            let clean_title = clean_search_term(&raw_title);
            let clean_artist = clean_search_term(raw_artist.split(',').next().unwrap_or(&raw_artist));
            let exp_album = album_opt.as_deref().unwrap_or("");
            let primary_q = format!("{} {}", clean_artist, clean_title).trim().to_string();

            if fetched.is_none() && !primary_q.is_empty() {
                fetched = fetch_itunes_art_verified(&agent, &primary_q, &clean_artist, &raw_title, exp_album, "song", 70)
                    .map(|(b, u)| (b, Some(u)))
                    .or_else(|| {
                        fetch_deezer_art(&agent, &clean_artist, &raw_title, exp_album, 70)
                            .map(|(b, u)| (b, Some(u)))
                    })
                    .or_else(|| {
                        if !exp_album.trim().is_empty() {
                            let alb_q = format!("{} {}", clean_artist, clean_search_term(exp_album)).trim().to_string();
                            fetch_itunes_art_verified(&agent, &alb_q, &clean_artist, exp_album, exp_album, "album", 70)
                                .map(|(b, u)| (b, Some(u)))
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        let base_title = clean_title.split('(').next().unwrap_or(&clean_title).trim();
                        fetch_cover_art_archive(&agent, &clean_artist, base_title)
                            .map(|(b, u)| (b, Some(u)))
                    })
                    .or_else(|| {
                        fetch_itunes_art_verified(&agent, &primary_q, &clean_artist, &raw_title, exp_album, "song", 30)
                            .map(|(b, u)| (b, Some(u)))
                    })
                    .or_else(|| {
                        fetch_deezer_art(&agent, &clean_artist, &raw_title, exp_album, 25)
                            .map(|(b, u)| (b, Some(u)))
                    });
            }

            if fetched.is_none() {
                if let Some(vid) = extract_youtube_id(&track_id, stream_url.as_deref()) {
                    for qname in ["hqdefault.jpg", "mqdefault.jpg"] {
                        let yt_thumb = format!("https://i.ytimg.com/vi/{}/{}", vid, qname);
                        if let Some(b) = fetch_image_bytes(&agent, &yt_thumb) {
                            fetched = Some((b, Some(yt_thumb)));
                            break;
                        }
                    }
                }
            }

            if fetched.is_none() && !clean_artist.is_empty() {
                if let Some((b, u)) = fetch_deezer_artist_art(&agent, &clean_artist) {
                    fetched = Some((b, Some(u)));
                }
            }

            if let Some((bytes, src_url)) = fetched {
                if let Some(decoded) = decode_art_bytes(key.clone(), &bytes, src_url.clone()) {
                    let _ = std::fs::write(&cache_file, &bytes);
                    if let Some(ref u) = src_url {
                        let _ = std::fs::write(cache_file.with_extension("url"), u);
                    }
                    let _ = tx.send(Ok(decoded));
                } else {
                    let _ = tx.send(Err(key));
                }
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

        if self.active_fetches.load(Ordering::Relaxed) >= self.max_fetches {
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
                .and_then(|u| fetch_image_bytes(&agent, u).map(|b| (b, Some(u.to_string()))));

            if fetched.is_none() {
                fetched = fetch_itunes_art(&agent, &query, "album")
                    .map(|(b, u)| (b, Some(u)))
                    .or_else(|| fetch_itunes_art(&agent, &query, "song").map(|(b, u)| (b, Some(u))))
                    .or_else(|| fetch_deezer_album_art(&agent, &clean_alb_artist, &clean_alb_title).map(|(b, u)| (b, Some(u))))
                    .or_else(|| fetch_cover_art_archive(&agent, &clean_alb_artist, &clean_alb_title).map(|(b, u)| (b, Some(u))));
            }

            if let Some((bytes, src_url)) = fetched {
                let _ = std::fs::write(&cache_file, &bytes);
                if let Some(ref u) = src_url {
                    let _ = std::fs::write(cache_file.with_extension("url"), u);
                }
                let _ = tx.send(decode_art_bytes(key.clone(), &bytes, src_url).ok_or(key));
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

        if self.active_fetches.load(Ordering::Relaxed) >= self.max_fetches {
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
                .and_then(|u| fetch_image_bytes(&agent, u).map(|b| (b, Some(u.to_string()))));

            if fetched.is_none() && !name.is_empty() {
                fetched = fetch_deezer_artist_art(&agent, &name).map(|(b, u)| (b, Some(u)));
            }

            if fetched.is_none() && !name.is_empty() {
                fetched = fetch_itunes_art(&agent, &name, "album")
                    .map(|(b, u)| (b, Some(u)))
                    .or_else(|| fetch_itunes_art(&agent, &name, "song").map(|(b, u)| (b, Some(u))));
            }

            if let Some((bytes, src_url)) = fetched {
                let _ = std::fs::write(&cache_file, &bytes);
                let _ = tx.send(decode_art_bytes(key.clone(), &bytes, src_url).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn get(&self, key: &str) -> Option<&TextureHandle> {
        let tex = self.textures.get(key);
        if tex.is_some() {
            self.touch_key(key);
        }
        tex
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
        let tex = self.textures.get(&real_key);
        if tex.is_some() {
            self.touch_key(&real_key);
        } else if !self.pending_fetches.contains(&real_key) {
            let mut q = self.pending_requests.borrow_mut();
            if q.len() < 48 {
                q.push(CoverReq::Track(track.clone()));
            }
        }
        tex
    }

    pub fn get_for_album(&self, album: &Album) -> Option<&TextureHandle> {
        let key = format!("album:{}", album.id);
        if let Some(tex) = self.textures.get(&key) {
            self.touch_key(&key);
            return Some(tex);
        }
        if !self.pending_fetches.contains(&key) {
            let mut q = self.pending_requests.borrow_mut();
            if q.len() < 48 {
                q.push(CoverReq::Album(album.clone()));
            }
        }
        album.tracks.first().and_then(|t| self.get_for_track(t))
    }

    pub fn get_for_artist(&self, artist: &Artist) -> Option<&TextureHandle> {
        let key = format!("artist:{}", artist.id);
        if let Some(tex) = self.textures.get(&key) {
            self.touch_key(&key);
            return Some(tex);
        }
        if !self.pending_fetches.contains(&key) {
            let mut q = self.pending_requests.borrow_mut();
            if q.len() < 48 {
                q.push(CoverReq::Artist(artist.clone()));
            }
        }
        artist
            .albums
            .first()
            .and_then(|a| self.get_for_album(a))
            .or_else(|| artist.top_tracks.first().and_then(|t| self.get_for_track(t)))
    }

    pub fn get_for_artist_name(&self, name: &str, fallback_tracks: &[Track]) -> Option<&TextureHandle> {
        let primary = name.split(',').next().unwrap_or(name).trim();
        let slug = format!("artist:art-{}", primary.to_lowercase().replace(' ', "-"));
        if let Some(tex) = self.textures.get(&slug) {
            self.touch_key(&slug);
            return Some(tex);
        }
        let full_slug = format!("artist:art-{}", name.trim().to_lowercase().replace(' ', "-"));
        if let Some(tex) = self.textures.get(&full_slug) {
            self.touch_key(&full_slug);
            return Some(tex);
        }
        let lower = name.trim().to_lowercase();
        let primary_lower = primary.to_lowercase();
        for t in fallback_tracks {
            let ta = t.artist.trim().to_lowercase();
            if ta == lower || ta.starts_with(&primary_lower) {
                if let Some(tex) = self.get_for_track(t) {
                    return Some(tex);
                }
            }
        }
        None
    }

    pub fn invalidate_key(&mut self, key: &str) {
        self.textures.remove(key);
        self.colors.remove(key);
        self.palettes.remove(key);
        self.pending_fetches.remove(key);
        self.failed_fetches.remove(key);
    }

    pub fn ensure_playlist_cover(&mut self, ctx: &Context, playlist: &Playlist) {
        let Some(ref url) = playlist.artwork_url else {
            return;
        };
        let key = format!("playlist:{}", playlist.id);
        if self.should_skip_fetch(&key) {
            return;
        }
        if !url.starts_with("http") {
            let local_path = PathBuf::from(url);
            if local_path.exists() {
                self.pending_fetches.insert(key.clone());
                let _ = self.disk_tx.send((key, local_path, ctx.clone()));
            }
            return;
        }

        let cache_file = self.artwork_cache_dir.join(format!("pl_{}.img", Self::safe_cache_name(&playlist.id)));
        if cache_file.exists() {
            self.pending_fetches.insert(key.clone());
            let _ = self.disk_tx.send((key, cache_file, ctx.clone()));
            return;
        }

        if self.active_fetches.load(Ordering::Relaxed) >= self.max_fetches {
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
                let _ = std::fs::write(cache_file.with_extension("url"), &url_clone);
                let _ = tx.send(decode_art_bytes(key.clone(), &buf, Some(url_clone)).ok_or(key));
            } else {
                let _ = tx.send(Err(key));
            }
            ctx_clone.request_repaint();
        });
    }

    pub fn get_for_playlist(&self, playlist: &Playlist) -> Option<&TextureHandle> {
        let key = format!("playlist:{}", playlist.id);
        if let Some(tex) = self.textures.get(&key) {
            self.touch_key(&key);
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

fn fetch_itunes_art(agent: &ureq::Agent, query: &str, entity: &str) -> Option<(Vec<u8>, String)> {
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
    fetch_image_bytes(agent, &art_600).map(|b| (b, art_600))
}

fn norm_cover_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if matches!(ch, '\'' | '\u{2019}') {
            continue;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn score_artwork_candidate(
    got_title: &str,
    got_artist: &str,
    got_album: &str,
    expected_title: &str,
    expected_artist: &str,
    expected_album: &str,
) -> i32 {
    let gt = norm_cover_text(got_title);
    let ga = norm_cover_text(got_artist);
    let galb = norm_cover_text(got_album);
    let et_full = norm_cover_text(expected_title);
    let et_base = norm_cover_text(&clean_search_term(expected_title));
    let ea = norm_cover_text(expected_artist);
    let ealb = norm_cover_text(expected_album);

    let mut score = 0i32;

    if !ea.is_empty() && ea != "unknown" {
        if ga == ea {
            score += 100;
        } else if ga.contains(&ea) || ea.contains(&ga) {
            score += 60;
        } else {
            return -500;
        }
    }

    if !et_full.is_empty() {
        if gt == et_full {
            score += 120;
        } else if gt == et_base {
            score += 95;
        } else if !et_base.is_empty() && gt.starts_with(&et_base) {
            score += 45;
        } else if !et_base.is_empty() && (gt.contains(&et_base) || et_base.contains(&gt)) {
            score += 25;
        } else {
            return -500;
        }
    }

    if !ealb.is_empty() && !galb.is_empty() {
        if galb == ealb {
            score += 90;
        } else if galb.contains(&ealb) || ealb.contains(&galb) {
            score += 55;
        }
    }

    let got_low = format!("{} {}", got_title.to_lowercase(), got_album.to_lowercase());
    let exp_low = format!("{} {}", expected_title.to_lowercase(), expected_album.to_lowercase());
    for kw in [
        "live",
        "acoustic",
        "stripped",
        "slowed",
        "reverb",
        "sped up",
        "remix",
        "karaoke",
        "instrumental",
        "tribute",
        "cover",
        "deluxe",
        "commentary",
    ] {
        if got_low.contains(kw) && !exp_low.contains(kw) {
            score -= if kw == "deluxe" { 35 } else { 85 };
        }
    }

    score
}

fn fetch_itunes_art_verified(
    agent: &ureq::Agent,
    query: &str,
    expected_artist: &str,
    expected_title: &str,
    expected_album: &str,
    entity: &str,
    min_score: i32,
) -> Option<(Vec<u8>, String)> {
    if query.trim().is_empty() {
        return None;
    }
    let itunes_url = format!(
        "https://itunes.apple.com/search?term={}&entity={}&limit=10",
        url_encode(query),
        entity
    );
    let resp = agent.get(&itunes_url).set("User-Agent", "UPHOLD/1.0.7").call().ok()?;
    let json = resp.into_json::<serde_json::Value>().ok()?;
    let results = json.get("results").and_then(|r| r.as_array())?;

    let mut ranked: Vec<(i32, &str)> = Vec::new();
    for item in results {
        let got_art = item.get("artistName").and_then(|v| v.as_str()).unwrap_or("");
        let got_ttl = item
            .get("trackName")
            .or_else(|| item.get("collectionName"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let got_alb = item.get("collectionName").and_then(|v| v.as_str()).unwrap_or("");
        let sc = score_artwork_candidate(got_ttl, got_art, got_alb, expected_title, expected_artist, expected_album);
        if sc >= min_score {
            if let Some(art_100) = item.get("artworkUrl100").and_then(|v| v.as_str()) {
                ranked.push((sc, art_100));
            }
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, art_100) in ranked.into_iter().take(3) {
        let art_hd = upgrade_artwork_url_hd(art_100);
        if let Some(bytes) = fetch_image_bytes(agent, &art_hd) {
            return Some((bytes, art_hd));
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

fn upgrade_artwork_url_hd(url: &str) -> String {
    if url.contains("mzstatic.com") {
        let no_query = url.split('?').next().unwrap_or(url);
        if let Some(slash) = no_query.rfind('/') {
            let file = &no_query[slash + 1..];
            if let Some(dot) = file.rfind('.') {
                let stem = &file[..dot];
                let ext = &file[dot..];
                if let Some(x_pos) = stem.find('x') {
                    let prefix_digits = stem[..x_pos].chars().all(|c| c.is_ascii_digit()) && x_pos > 0;
                    let after_digits = stem[x_pos + 1..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
                    if prefix_digits && after_digits {
                        return format!("{}/1200x1200bb{}", &no_query[..slash], ext);
                    }
                }
            }
        }
    }
    if url.contains("dzcdn.net") {
        for pat in ["56x56", "120x120", "250x250", "500x500", "800x800"] {
            if url.contains(pat) {
                return url.replace(pat, "1000x1000");
            }
        }
    }
    if url.contains("scdn.co/image/") {
        for pat in ["ab67616d00004851", "ab67616d00001e02"] {
            if url.contains(pat) {
                return url.replace(pat, "ab67616d0000b273");
            }
        }
    }
    if url.contains("ytimg.com") {
        for pat in ["sddefault", "hqdefault", "mqdefault", "default"] {
            if url.contains(pat) {
                return url.replace(pat, "maxresdefault");
            }
        }
    }
    if url.contains("ggpht.com") || url.contains("googleusercontent.com") {
        if let Some(eq_idx) = url.rfind('=') {
            return format!("{}=w1200-h1200-l90-rj", &url[..eq_idx]);
        }
        return format!("{}=w1200-h1200-l90-rj", url);
    }
    url.to_string()
}

fn trim_letterbox_bars(dyn_img: image::DynamicImage) -> image::DynamicImage {
    if dyn_img.color().has_alpha() {
        return dyn_img;
    }
    let rgb = dyn_img.to_rgb8();
    let (w, h) = rgb.dimensions();
    if w < 32 || h < 32 {
        return dyn_img;
    }

    let is_black_row = |y: u32| -> bool {
        let mut dark = 0u32;
        let step = (w / 32).max(1);
        let mut total = 0u32;
        let mut x = 0;
        while x < w {
            let p = rgb.get_pixel(x, y).0;
            if p[0].max(p[1]).max(p[2]) <= 16 {
                dark += 1;
            }
            total += 1;
            x += step;
        }
        total > 0 && dark * 100 >= total * 95
    };

    let mut top = 0u32;
    let mut bot = h;
    let max_trim_y = (h * 45) / 100;
    while top < max_trim_y && is_black_row(top) {
        top += 1;
    }
    while bot > h - max_trim_y && bot > top + 16 && is_black_row(bot - 1) {
        bot -= 1;
    }

    let ch = bot.saturating_sub(top);
    let mut left = 0u32;
    let mut right = w;
    if top > 0 || bot < h || w > ch {
        let is_uniform_col = |x: u32| -> bool {
            let ref_px = rgb.get_pixel(x, top).0;
            if ref_px[0].max(ref_px[1]).max(ref_px[2]) > 95 {
                return false;
            }
            let step = (ch / 24).max(1);
            let mut y = top;
            while y < bot {
                let p = rgb.get_pixel(x, y).0;
                let diff = (p[0] as i32 - ref_px[0] as i32)
                    .abs()
                    .max((p[1] as i32 - ref_px[1] as i32).abs())
                    .max((p[2] as i32 - ref_px[2] as i32).abs());
                if diff > 14 {
                    return false;
                }
                y += step;
            }
            true
        };
        let max_trim_x = (w * 35) / 100;
        while left < max_trim_x && is_uniform_col(left) {
            left += 1;
        }
        while right > w - max_trim_x && right > left + 16 && is_uniform_col(right - 1) {
            right -= 1;
        }
    }

    let cw = right.saturating_sub(left);
    if (top > 0 || bot < h || left > 0 || right < w) && cw >= 16 && ch >= 16 {
        dyn_img.crop_imm(left, top, cw, ch)
    } else {
        dyn_img
    }
}

fn decode_hd_rgba(bytes: &[u8], max_dim: u32) -> Option<(Vec<u8>, usize, usize)> {
    let dyn_img = trim_letterbox_bars(image::load_from_memory(bytes).ok()?);
    let scaled = if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
        dyn_img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle)
    } else {
        dyn_img
    };
    let rgba = scaled.to_rgba8();
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    Some((rgba.into_raw(), w, h))
}

fn decode_art_bytes(key: String, bytes: &[u8], source_url: Option<String>) -> Option<DecodedArt> {
    let raw_img = image::load_from_memory(bytes).ok()?;
    let dyn_img = if key == "logo" || raw_img.color().has_alpha() {
        raw_img
    } else {
        trim_letterbox_bars(raw_img)
    };
    let max_dim = 192;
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
        source_url,
    })
}

fn fetch_deezer_art(
    agent: &ureq::Agent,
    artist: &str,
    title: &str,
    expected_album: &str,
    min_score: i32,
) -> Option<(Vec<u8>, String)> {
    let q = format!("{} {}", artist, clean_search_term(title));
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let enc = url_encode(q);
    let url = format!("https://api.deezer.com/search?q={}&limit=8", enc);
    let resp = agent.get(&url).set("User-Agent", "UPHOLD/1.0.7").call().ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let data = json.get("data")?.as_array()?;
    let mut ranked: Vec<(i32, &str)> = Vec::new();
    for item in data {
        let cand_t = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let cand_a = item
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let cand_alb = item
            .get("album")
            .and_then(|a| a.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let sc = score_artwork_candidate(cand_t, cand_a, cand_alb, title, artist, expected_album);
        if sc >= min_score {
            if let Some(img_url) = item
                .get("album")
                .and_then(|a| a.get("cover_xl").or_else(|| a.get("cover_big")).or_else(|| a.get("cover_medium")))
                .and_then(|v| v.as_str())
            {
                ranked.push((sc, img_url));
            }
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, img_url) in ranked.into_iter().take(3) {
        if let Some(bytes) = fetch_image_bytes(agent, img_url) {
            return Some((bytes, img_url.to_string()));
        }
    }
    None
}

fn fetch_deezer_artist_art(agent: &ureq::Agent, artist: &str) -> Option<(Vec<u8>, String)> {
    let q = artist.trim();
    if q.is_empty() {
        return None;
    }
    let dz_url = format!("https://api.deezer.com/search/artist?q={}&limit=1", url_encode(q));
    let resp = agent.get(&dz_url).set("User-Agent", "UPHOLD/1.0.7").call().ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let pic = json
        .get("data")?
        .as_array()?
        .first()?
        .get("picture_xl")
        .or_else(|| json.get("data").and_then(|d| d.as_array()).and_then(|a| a.first()).and_then(|i| i.get("picture_big").or_else(|| i.get("picture_medium"))))
        .and_then(|v| v.as_str())?;
    fetch_image_bytes(agent, pic).map(|b| (b, pic.to_string()))
}

fn fetch_deezer_album_art(agent: &ureq::Agent, artist: &str, album_title: &str) -> Option<(Vec<u8>, String)> {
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
                return Some((bytes, u.to_string()));
            }
        }
    }
    None
}

fn fetch_cover_art_archive(agent: &ureq::Agent, artist: &str, title: &str) -> Option<(Vec<u8>, String)> {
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
        .set("User-Agent", "UPHOLD/1.0.7 ( https://upld.top )")
        .call()
        .ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let releases = json.get("releases")?.as_array()?;
    for rel in releases {
        if let Some(mbid) = rel.get("id").and_then(|v| v.as_str()) {
            let caa_url = format!("https://coverartarchive.org/release/{}/front-500", mbid);
            if let Some(bytes) = fetch_image_bytes(agent, &caa_url) {
                return Some((bytes, caa_url));
            }
        }
    }
    None
}
