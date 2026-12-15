use egui::{ColorImage, Context, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const ARTIST_W: usize = 640;
const ARTIST_H: usize = 360;
const ALBUM_W: usize = 384;
const ALBUM_H: usize = 384;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

static TOKEN_CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static ACTIVE_ARTIST_MOTION: Mutex<Option<ActiveArtistMotion>> = Mutex::new(None);
static ACTIVE_ALBUM_MOTION: Mutex<Option<ActiveAlbumMotion>> = Mutex::new(None);

#[derive(Clone)]
struct ActiveArtistMotion {
    key: String,
    banner: Option<(egui::TextureId, Vec2)>,
    logo: Option<(egui::TextureId, Vec2)>,
    ambient: Option<egui::Color32>,
    accent: Option<egui::Color32>,
}

#[derive(Clone)]
struct ActiveAlbumMotion {
    key: String,
    cover: (egui::TextureId, Vec2),
}

pub fn current_artist_motion(artist_name: &str) -> (Option<(egui::TextureId, Vec2)>, Option<(egui::TextureId, Vec2)>) {
    let key = normalize_key(artist_name);
    if let Ok(g) = ACTIVE_ARTIST_MOTION.lock() {
        if let Some(ref m) = *g {
            if m.key == key {
                return (m.banner, m.logo);
            }
        }
    }
    (None, None)
}

pub fn current_artist_colors(artist_name: &str) -> (Option<egui::Color32>, Option<egui::Color32>) {
    let key = normalize_key(artist_name);
    if let Ok(g) = ACTIVE_ARTIST_MOTION.lock() {
        if let Some(ref m) = *g {
            if m.key == key {
                return (m.ambient, m.accent);
            }
        }
    }
    (None, None)
}

pub fn current_album_motion(album_title: &str, artist_name: &str) -> Option<(egui::TextureId, Vec2)> {
    let key = album_key(album_title, artist_name);
    if let Ok(g) = ACTIVE_ALBUM_MOTION.lock() {
        if let Some(ref m) = *g {
            if m.key == key {
                return Some(m.cover);
            }
        }
    }
    None
}

pub fn clear_active_motion() {
    if let Ok(mut g) = ACTIVE_ARTIST_MOTION.lock() {
        *g = None;
    }
    if let Ok(mut g) = ACTIVE_ALBUM_MOTION.lock() {
        *g = None;
    }
}

fn normalize_key(s: &str) -> String {
    s.trim().to_lowercase()
}

fn album_key(album: &str, artist: &str) -> String {
    format!("{}::{}", artist.trim().to_lowercase(), album.trim().to_lowercase())
}

#[derive(Clone)]
struct ArtistMotionMeta {
    video_url: Option<String>,
    preview_url: Option<String>,
    logo_url: Option<String>,
    static_ambient: Option<egui::Color32>,
}

#[derive(Clone)]
struct AlbumMotionMeta {
    video_url: Option<String>,
    preview_url: Option<String>,
}

struct StreamSlot {
    key: String,
    w: usize,
    h: usize,
    tex_name: &'static str,
    texture: Option<TextureHandle>,
    latest_frame: Arc<Mutex<Option<(usize, usize, Vec<u8>)>>>,
    stop_flag: Option<Arc<AtomicBool>>,
    decoder_started: bool,
    video_url: Option<String>,
    preview_url: Option<String>,
    avg_color: Option<egui::Color32>,
    accent_color: Option<egui::Color32>,
}

impl StreamSlot {
    fn new(w: usize, h: usize, tex_name: &'static str) -> Self {
        Self {
            key: String::new(),
            w,
            h,
            tex_name,
            texture: None,
            latest_frame: Arc::new(Mutex::new(None)),
            stop_flag: None,
            decoder_started: false,
            video_url: None,
            preview_url: None,
            avg_color: None,
            accent_color: None,
        }
    }

    fn stop(&mut self) {
        if let Some(ref f) = self.stop_flag {
            f.store(true, Ordering::SeqCst);
        }
        self.stop_flag = None;
        self.decoder_started = false;
        if let Ok(mut g) = self.latest_frame.lock() {
            *g = None;
        }
    }

    fn reset_for(&mut self, key: String, video_url: Option<String>, preview_url: Option<String>) {
        self.stop();
        self.key = key;
        self.video_url = video_url;
        self.preview_url = preview_url;
        self.texture = None;
        self.avg_color = None;
        self.accent_color = None;
    }

    fn poll(&mut self, ctx: &Context, ffmpeg_path: &str) {
        if self.key.is_empty() {
            return;
        }
        #[cfg(not(target_os = "android"))]
        if !self.decoder_started {
            if let Some(vurl) = self.video_url.clone() {
                self.start_video_decoder(ctx, ffmpeg_path, &vurl);
                self.decoder_started = true;
            } else if let Some(purl) = self.preview_url.clone() {
                self.start_preview_fetch(ctx, &purl);
                self.decoder_started = true;
            }
        }
        #[cfg(target_os = "android")]
        {
            let _ = ffmpeg_path;
            if !self.decoder_started {
                if let Some(purl) = self.preview_url.clone() {
                    self.start_preview_fetch(ctx, &purl);
                    self.decoder_started = true;
                }
            }
        }

        if let Ok(mut g) = self.latest_frame.lock() {
            if let Some((fw, fh, rgb)) = g.take() {
                if rgb.len() == fw * fh * 3 {
                    let pixels = fw * fh;
                    let step = (pixels / 64).max(1);
                    let mut sr = 0u64;
                    let mut sg = 0u64;
                    let mut sb = 0u64;
                    let mut cnt = 0u64;
                    let mut best_sat: i32 = 34;
                    let mut best_accent: Option<egui::Color32> = None;
                    for i in (0..pixels).step_by(step) {
                        let off = i * 3;
                        let r = rgb[off];
                        let gr = rgb[off + 1];
                        let b = rgb[off + 2];
                        sr += r as u64;
                        sg += gr as u64;
                        sb += b as u64;
                        cnt += 1;
                        let mx = r.max(gr).max(b) as i32;
                        let mn = r.min(gr).min(b) as i32;
                        let sat = mx - mn;
                        if mx >= 80 && sat > best_sat {
                            best_sat = sat;
                            best_accent = Some(egui::Color32::from_rgb(r, gr, b));
                        }
                    }
                    if cnt > 0 {
                        self.avg_color = Some(egui::Color32::from_rgb(
                            (sr / cnt) as u8,
                            (sg / cnt) as u8,
                            (sb / cnt) as u8,
                        ));
                    }
                    if best_accent.is_some() {
                        self.accent_color = best_accent;
                    }
                    let img = ColorImage::from_rgb([fw, fh], &rgb);
                    match &mut self.texture {
                        Some(tex) => tex.set(img, TextureOptions::LINEAR),
                        None => {
                            self.texture = Some(ctx.load_texture(self.tex_name, img, TextureOptions::LINEAR));
                        }
                    }
                }
            }
        }
    }

    fn start_preview_fetch(&mut self, ctx: &Context, url: &str) {
        let u = url.to_string();
        let w = self.w as u32;
        let h = self.h as u32;
        let slot = self.latest_frame.clone();
        let ctx_c = ctx.clone();
        std::thread::spawn(move || {
            if let Some((iw, ih, rgb)) = fetch_image_rgb(&u, w, h) {
                if let Ok(mut g) = slot.lock() {
                    *g = Some((iw, ih, rgb));
                }
                ctx_c.request_repaint();
            }
        });
    }

    #[cfg(not(target_os = "android"))]
    fn start_video_decoder(&mut self, ctx: &Context, ffmpeg_path: &str, url: &str) {
        let flag = Arc::new(AtomicBool::new(false));
        self.stop_flag = Some(flag.clone());
        let ff = if ffmpeg_path.trim().is_empty() {
            "ffmpeg".to_string()
        } else {
            ffmpeg_path.trim().to_string()
        };
        let u = url.to_string();
        let purl = self.preview_url.clone();
        let w = self.w;
        let h = self.h;
        let slot = self.latest_frame.clone();
        let ctx_c = ctx.clone();

        std::thread::spawn(move || {
            if let Some(ref p_url) = purl {
                if let Some((iw, ih, rgb)) = fetch_image_rgb(p_url, w as u32, h as u32) {
                    if !flag.load(Ordering::SeqCst) {
                        if let Ok(mut g) = slot.lock() {
                            *g = Some((iw, ih, rgb));
                        }
                        ctx_c.request_repaint();
                    }
                }
            }

            let vf = format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps=24"
            );
            let mut cmd = std::process::Command::new(&ff);
            cmd.args([
                "-loglevel",
                "quiet",
                "-stream_loop",
                "-1",
                "-reconnect",
                "1",
                "-reconnect_streamed",
                "1",
                "-reconnect_delay_max",
                "2",
                "-i",
                &u,
                "-an",
                "-sn",
                "-dn",
                "-vf",
                &vf,
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-",
            ]);
            cmd.stdout(std::process::Stdio::piped());
            cmd.stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }

            let Ok(mut child) = cmd.spawn() else { return; };
            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = child.wait();
                return;
            };

            let frame_bytes = w * h * 3;
            let mut buf = vec![0u8; frame_bytes];
            let frame_dur = std::time::Duration::from_millis(42);
            let mut next_tick = std::time::Instant::now();

            while !flag.load(Ordering::SeqCst) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(mut g) = slot.lock() {
                    *g = Some((w, h, buf.clone()));
                }
                ctx_c.request_repaint();
                next_tick += frame_dur;
                let now = std::time::Instant::now();
                if next_tick > now {
                    std::thread::sleep(next_tick - now);
                } else {
                    next_tick = now;
                }
            }

            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

pub struct AppleMotionManager {
    artist_cache: HashMap<String, Option<ArtistMotionMeta>>,
    album_cache: HashMap<String, Option<AlbumMotionMeta>>,
    artist_pending: Option<String>,
    album_pending: Option<String>,
    artist_result: Arc<Mutex<Option<(String, Option<ArtistMotionMeta>)>>>,
    album_result: Arc<Mutex<Option<(String, Option<AlbumMotionMeta>)>>>,
    artist_slot: StreamSlot,
    album_slot: StreamSlot,
    logo_key: String,
    logo_url: Option<String>,
    logo_started: bool,
    logo_tex: Option<TextureHandle>,
    logo_result: Arc<Mutex<Option<(String, ColorImage)>>>,
    static_ambient: Option<egui::Color32>,
}

impl Default for AppleMotionManager {
    fn default() -> Self {
        Self {
            artist_cache: HashMap::new(),
            album_cache: HashMap::new(),
            artist_pending: None,
            album_pending: None,
            artist_result: Arc::new(Mutex::new(None)),
            album_result: Arc::new(Mutex::new(None)),
            artist_slot: StreamSlot::new(ARTIST_W, ARTIST_H, "uphold_apple_artist_motion"),
            album_slot: StreamSlot::new(ALBUM_W, ALBUM_H, "uphold_apple_album_motion"),
            logo_key: String::new(),
            logo_url: None,
            logo_started: false,
            logo_tex: None,
            logo_result: Arc::new(Mutex::new(None)),
            static_ambient: None,
        }
    }
}

impl AppleMotionManager {
    pub fn stop_artist(&mut self) {
        self.artist_slot.stop();
        self.artist_slot.key.clear();
        self.artist_slot.texture = None;
        self.logo_key.clear();
        self.logo_url = None;
        self.logo_started = false;
        self.logo_tex = None;
        self.static_ambient = None;
        if let Ok(mut g) = ACTIVE_ARTIST_MOTION.lock() {
            *g = None;
        }
    }

    pub fn stop_album(&mut self) {
        self.album_slot.stop();
        self.album_slot.key.clear();
        self.album_slot.texture = None;
        if let Ok(mut g) = ACTIVE_ALBUM_MOTION.lock() {
            *g = None;
        }
    }

    pub fn stop_all(&mut self) {
        self.stop_artist();
        self.stop_album();
    }

    pub fn request_artist(&mut self, artist_name: &str) {
        let key = normalize_key(artist_name);
        if key.is_empty() || key == "unknown artist" || key == "local artist" {
            self.stop_artist();
            return;
        }
        if self.artist_slot.key == key || self.artist_pending.as_deref() == Some(&key) {
            return;
        }
        if let Some(cached_opt) = self.artist_cache.get(&key).cloned() {
            self.apply_artist_meta(&key, cached_opt);
            return;
        }
        self.stop_artist();
        self.artist_pending = Some(key.clone());
        let name = artist_name.trim().to_string();
        let slot = self.artist_result.clone();
        std::thread::spawn(move || {
            let meta = fetch_artist_motion(&name);
            if let Ok(mut g) = slot.lock() {
                *g = Some((key, meta));
            }
        });
    }

    pub fn request_album(&mut self, album_title: &str, artist_name: &str) {
        let key = album_key(album_title, artist_name);
        if album_title.trim().is_empty() || artist_name.trim().is_empty() {
            self.stop_album();
            return;
        }
        if self.album_slot.key == key || self.album_pending.as_deref() == Some(&key) {
            return;
        }
        if let Some(cached_opt) = self.album_cache.get(&key).cloned() {
            self.apply_album_meta(&key, cached_opt);
            return;
        }
        self.stop_album();
        self.album_pending = Some(key.clone());
        let alb = album_title.trim().to_string();
        let art = artist_name.trim().to_string();
        let slot = self.album_result.clone();
        std::thread::spawn(move || {
            let meta = fetch_album_motion(&alb, &art);
            if let Ok(mut g) = slot.lock() {
                *g = Some((key, meta));
            }
        });
    }

    fn apply_artist_meta(&mut self, key: &str, meta_opt: Option<ArtistMotionMeta>) {
        if let Some(meta) = meta_opt {
            self.artist_slot.reset_for(key.to_string(), meta.video_url, meta.preview_url);
            self.logo_key = key.to_string();
            self.logo_url = meta.logo_url;
            self.logo_started = false;
            self.logo_tex = None;
            self.static_ambient = meta.static_ambient;
        } else {
            self.stop_artist();
        }
    }

    fn apply_album_meta(&mut self, key: &str, meta_opt: Option<AlbumMotionMeta>) {
        if let Some(meta) = meta_opt {
            self.album_slot.reset_for(key.to_string(), meta.video_url, meta.preview_url);
        } else {
            self.stop_album();
        }
    }

    pub fn poll(&mut self, ctx: &Context, ffmpeg_path: &str, enabled: bool) {
        if !enabled {
            self.stop_all();
            return;
        }

        let artist_done = self.artist_result.lock().ok().and_then(|mut g| g.take());
        if let Some((k, meta)) = artist_done {
            self.artist_cache.insert(k.clone(), meta.clone());
            if self.artist_pending.as_deref() == Some(&k) {
                self.artist_pending = None;
                self.apply_artist_meta(&k, meta);
            }
        }

        let album_done = self.album_result.lock().ok().and_then(|mut g| g.take());
        if let Some((k, meta)) = album_done {
            self.album_cache.insert(k.clone(), meta.clone());
            if self.album_pending.as_deref() == Some(&k) {
                self.album_pending = None;
                self.apply_album_meta(&k, meta);
            }
        }

        if !self.logo_started {
            if let Some(ref lurl) = self.logo_url {
                self.logo_started = true;
                let u = lurl.clone();
                let k = self.logo_key.clone();
                let slot = self.logo_result.clone();
                let ctx_c = ctx.clone();
                std::thread::spawn(move || {
                    if let Some(img) = fetch_rgba_image(&u) {
                        if let Ok(mut g) = slot.lock() {
                            *g = Some((k, img));
                        }
                        ctx_c.request_repaint();
                    }
                });
            }
        }

        if let Ok(mut g) = self.logo_result.lock() {
            if let Some((k, img)) = g.take() {
                if k == self.logo_key {
                    self.logo_tex = Some(ctx.load_texture("uphold_apple_artist_logo", img, TextureOptions::LINEAR));
                }
            }
        }

        self.artist_slot.poll(ctx, ffmpeg_path);
        self.album_slot.poll(ctx, ffmpeg_path);

        if let Ok(mut g) = ACTIVE_ARTIST_MOTION.lock() {
            if !self.artist_slot.key.is_empty() {
                *g = Some(ActiveArtistMotion {
                    key: self.artist_slot.key.clone(),
                    banner: self.artist_slot.texture.as_ref().map(|t| (t.id(), t.size_vec2())),
                    logo: self.logo_tex.as_ref().map(|t| (t.id(), t.size_vec2())),
                    ambient: self.artist_slot.avg_color.or(self.static_ambient),
                    accent: self.artist_slot.accent_color,
                });
            } else {
                *g = None;
            }
        }

        if let Ok(mut g) = ACTIVE_ALBUM_MOTION.lock() {
            if !self.album_slot.key.is_empty() {
                if let Some(ref t) = self.album_slot.texture {
                    *g = Some(ActiveAlbumMotion {
                        key: self.album_slot.key.clone(),
                        cover: (t.id(), t.size_vec2()),
                    });
                } else {
                    *g = None;
                }
            } else {
                *g = None;
            }
        }
    }
}

fn apple_web_token() -> Option<String> {
    let lock = TOKEN_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = lock.lock() {
        if let Some(ref tok) = *g {
            return Some(tok.clone());
        }
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .build();
    let html = agent
        .get("https://music.apple.com/us/browse")
        .set("User-Agent", UA)
        .call()
        .ok()?
        .into_string()
        .ok()?;
    let mut pos = 0usize;
    while let Some(rel) = html[pos..].find("/assets/index") {
        let start = pos + rel;
        let rest = &html[start..];
        let end = rest
            .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(rest.len());
        let path = &rest[..end];
        pos = start + end.max(1);
        if !path.ends_with(".js") {
            continue;
        }
        let js_url = format!("https://music.apple.com{}", path);
        if let Ok(resp) = agent.get(&js_url).set("User-Agent", UA).call() {
            if let Ok(body) = resp.into_string() {
                if let Some(jstart) = body.find("eyJ0eXAiOiJKV1Qi") {
                    let jrest = &body[jstart..];
                    let jend = jrest
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.'))
                        .unwrap_or(jrest.len());
                    let tok = jrest[..jend].to_string();
                    if tok.matches('.').count() == 2 && tok.len() > 60 {
                        if let Ok(mut g) = lock.lock() {
                            *g = Some(tok.clone());
                        }
                        return Some(tok);
                    }
                }
            }
        }
    }
    None
}

fn amp_get_json(url: &str, token: &str) -> Option<serde_json::Value> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", UA)
        .set("Authorization", &format!("Bearer {}", token))
        .set("Origin", "https://music.apple.com")
        .set("Referer", "https://music.apple.com/")
        .call()
        .ok()?;
    resp.into_json::<serde_json::Value>().ok()
}

fn encode_q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn expand_mzstatic_url(raw: &str, w: u32, h: u32, fmt: &str) -> String {
    let mut s = raw
        .replace("{w}", &w.to_string())
        .replace("{h}", &h.to_string())
        .replace("{f}", fmt);
    if fmt == "png" && s.ends_with(".jpg") {
        s = format!("{}.png", &s[..s.len() - 4]);
    }
    s
}

fn fetch_artist_motion(artist_name: &str) -> Option<ArtistMotionMeta> {
    let token = apple_web_token()?;
    let search_url = format!(
        "https://amp-api.music.apple.com/v1/catalog/us/search?term={}&types=artists&limit=3",
        encode_q(artist_name)
    );
    let sj = amp_get_json(&search_url, &token)?;
    let arr = sj.get("results")?.get("artists")?.get("data")?.as_array()?;
    let target_lower = artist_name.trim().to_lowercase();
    let best = arr
        .iter()
        .find(|a| {
            a.get("attributes")
                .and_then(|at| at.get("name"))
                .and_then(|n| n.as_str())
                .map(|n| n.trim().eq_ignore_ascii_case(&target_lower))
                .unwrap_or(false)
        })
        .or_else(|| arr.first())?;
    let id = best.get("id")?.as_str()?;
    let detail_url = format!(
        "https://amp-api.music.apple.com/v1/catalog/us/artists/{}?extend=editorialVideo,editorialArtwork",
        id
    );
    let dj = amp_get_json(&detail_url, &token)?;
    let attr = dj.get("data")?.as_array()?.first()?.get("attributes")?;

    let ev = attr.get("editorialVideo");
    let chosen_vid = ev.and_then(|v| {
        v.get("motionArtistFullscreen16x9")
            .or_else(|| v.get("motionArtistWide16x9"))
            .or_else(|| v.get("motionArtistSquare1x1"))
    });
    let video_url = chosen_vid
        .and_then(|v| v.get("video"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let ea = attr.get("editorialArtwork");
    let preview_url = chosen_vid
        .and_then(|v| v.get("previewFrame"))
        .and_then(|p| p.get("url"))
        .and_then(|u| u.as_str())
        .map(|u| expand_mzstatic_url(u, 960, 540, "jpg"))
        .or_else(|| {
            ea.and_then(|e| {
                e.get("centeredFullScreenBackground")
                    .or_else(|| e.get("subscriptionHero"))
                    .or_else(|| e.get("artistBanner"))
                    .or_else(|| e.get("superHeroWide"))
                    .or_else(|| e.get("storeFlowcase"))
            })
            .and_then(|o| o.get("url"))
            .and_then(|u| u.as_str())
            .map(|u| expand_mzstatic_url(u, 960, 540, "jpg"))
        });

    let logo_url = ea
        .and_then(|e| {
            e.get("musicContentColorLogoTrimmed")
                .or_else(|| e.get("storeFlowcaseLogo"))
        })
        .and_then(|o| o.get("url"))
        .and_then(|u| u.as_str())
        .map(|u| expand_mzstatic_url(u, 1024, 384, "png"));

    let static_ambient = ea
        .and_then(|e| {
            e.get("centeredFullScreenBackground")
                .or_else(|| e.get("subscriptionHero"))
                .or_else(|| e.get("artistBanner"))
        })
        .and_then(|o| o.get("bgColor"))
        .or_else(|| attr.get("artwork").and_then(|a| a.get("bgColor")))
        .and_then(|v| v.as_str())
        .and_then(|hex| {
            let h = hex.trim().trim_start_matches('#');
            if h.len() == 6 {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                Some(egui::Color32::from_rgb(r, g, b))
            } else {
                None
            }
        });

    if video_url.is_none() && preview_url.is_none() && logo_url.is_none() && static_ambient.is_none() {
        return None;
    }
    Some(ArtistMotionMeta {
        video_url,
        preview_url,
        logo_url,
        static_ambient,
    })
}

fn fetch_album_motion(album_title: &str, artist_name: &str) -> Option<AlbumMotionMeta> {
    let token = apple_web_token()?;
    let q = format!("{} {}", album_title, artist_name);
    let search_url = format!(
        "https://amp-api.music.apple.com/v1/catalog/us/search?term={}&types=albums&limit=5",
        encode_q(&q)
    );
    let sj = amp_get_json(&search_url, &token)?;
    let arr = sj.get("results")?.get("albums")?.get("data")?.as_array()?;
    let alb_low = album_title.trim().to_lowercase();
    let best = arr
        .iter()
        .find(|a| {
            a.get("attributes")
                .and_then(|at| at.get("name"))
                .and_then(|n| n.as_str())
                .map(|n| n.to_lowercase().contains(&alb_low))
                .unwrap_or(false)
        })
        .or_else(|| arr.first())?;
    let id = best.get("id")?.as_str()?;
    let detail_url = format!(
        "https://amp-api.music.apple.com/v1/catalog/us/albums/{}?extend=editorialVideo",
        id
    );
    let dj = amp_get_json(&detail_url, &token)?;
    let attr = dj.get("data")?.as_array()?.first()?.get("attributes")?;
    let ev = attr.get("editorialVideo")?;
    let chosen = ev
        .get("motionSquareVideo1x1")
        .or_else(|| ev.get("motionDetailSquare"))
        .or_else(|| ev.get("motionTallVideo3x4"));
    let video_url = chosen
        .and_then(|v| v.get("video"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let preview_url = chosen
        .and_then(|v| v.get("previewFrame"))
        .and_then(|p| p.get("url"))
        .and_then(|u| u.as_str())
        .map(|u| expand_mzstatic_url(u, 512, 512, "jpg"));

    if video_url.is_none() && preview_url.is_none() {
        return None;
    }
    Some(AlbumMotionMeta {
        video_url,
        preview_url,
    })
}

fn fetch_image_rgb(url: &str, w: u32, h: u32) -> Option<(usize, usize, Vec<u8>)> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .build();
    let resp = agent.get(url).set("User-Agent", UA).call().ok()?;
    let mut bytes = Vec::new();
    resp.into_reader().read_to_end(&mut bytes).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let resized = dyn_img.resize_to_fill(w, h, image::imageops::FilterType::Triangle);
    let rgb = resized.to_rgb8();
    Some((rgb.width() as usize, rgb.height() as usize, rgb.into_raw()))
}

fn fetch_rgba_image(url: &str) -> Option<ColorImage> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .build();
    let resp = agent.get(url).set("User-Agent", UA).call().ok()?;
    let mut bytes = Vec::new();
    resp.into_reader().read_to_end(&mut bytes).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let has_alpha = rgba.pixels().any(|px| px[3] < 245);
    if !has_alpha {
        return None;
    }
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
