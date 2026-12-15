use egui::{ColorImage, Context, TextureHandle, TextureOptions};
#[cfg(not(target_os = "android"))]
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uphold_ytdlp::MusicVideoInfo;

const VIDEO_W: usize = 480;
const VIDEO_H: usize = 270;

pub struct MusicVideoPlayer {
    pub enabled: bool,
    pub loading: bool,
    pub track_id: String,
    pub info: Option<MusicVideoInfo>,
    pub error: Option<String>,
    pub texture: Option<TextureHandle>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
    stop_flag: Option<Arc<AtomicBool>>,
    result_slot: Arc<Mutex<Option<Result<MusicVideoInfo, String>>>>,
    decoder_started: bool,
}

impl Default for MusicVideoPlayer {
    fn default() -> Self {
        Self {
            enabled: false,
            loading: false,
            track_id: String::new(),
            info: None,
            error: None,
            texture: None,
            latest_frame: Arc::new(Mutex::new(None)),
            stop_flag: None,
            result_slot: Arc::new(Mutex::new(None)),
            decoder_started: false,
        }
    }
}

impl MusicVideoPlayer {
    pub fn stop(&mut self) {
        if let Some(ref f) = self.stop_flag {
            f.store(true, Ordering::SeqCst);
        }
        self.stop_flag = None;
        self.decoder_started = false;
        self.loading = false;
        self.texture = None;
        if let Ok(mut g) = self.latest_frame.lock() {
            *g = None;
        }
    }

    pub fn disable(&mut self) {
        self.enabled = false;
        self.track_id.clear();
        self.info = None;
        self.error = None;
        self.stop();
    }

    pub fn request_for_track(
        &mut self,
        track_id: &str,
        title: &str,
        artist: &str,
        ytdlp: uphold_ytdlp::YtDlpService,
    ) {
        if self.track_id == track_id && (self.info.is_some() || self.loading) {
            return;
        }
        self.stop();
        self.track_id = track_id.to_string();
        self.info = None;
        self.error = None;
        self.texture = None;
        self.loading = true;

        let slot = self.result_slot.clone();
        let t = title.to_string();
        let a = artist.to_string();
        std::thread::spawn(move || {
            let res = ytdlp
                .resolve_video_snippet(&t, &a)
                .ok_or_else(|| "No video snippet found for this track.".to_string());
            if let Ok(mut g) = slot.lock() {
                *g = Some(res);
            }
        });
    }

    pub fn request_local_file(&mut self, path: &str) {
        let key = format!("custom_bg:{}", path);
        if self.track_id == key {
            return;
        }
        self.stop();
        self.track_id = key;
        self.loading = false;
        self.error = None;
        self.texture = None;
        self.info = Some(MusicVideoInfo {
            video_id: "custom_bg".to_string(),
            title: "Custom Background".to_string(),
            watch_url: String::new(),
            stream_url: Some(path.to_string()),
            thumbnail_url: String::new(),
            is_snippet: true,
            start_sec: 0.0,
        });
    }

    pub fn poll(&mut self, ctx: &Context, ffmpeg_path: &str, start_pos_sec: f64, is_playing: bool) {
        if !self.enabled {
            return;
        }
        if let Ok(mut g) = self.result_slot.lock() {
            if let Some(res) = g.take() {
                self.loading = false;
                match res {
                    Ok(info) => {
                        self.info = Some(info);
                        self.error = None;
                    }
                    Err(e) => {
                        self.error = Some(e);
                    }
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        if !self.decoder_started && is_playing {
            let start_info = self.info.as_ref().and_then(|i| {
                i.stream_url.as_ref().map(|u| {
                    let s = if i.is_snippet { i.start_sec as f64 } else { start_pos_sec };
                    (u.clone(), s, i.is_snippet)
                })
            });
            if let Some((url, start_pos, is_snip)) = start_info {
                self.start_ffmpeg_decoder(ffmpeg_path, &url, start_pos, is_snip);
            }
        }
        #[cfg(target_os = "android")]
        let _ = (ffmpeg_path, start_pos_sec, is_playing);

        if let Ok(mut g) = self.latest_frame.lock() {
            if let Some(rgb) = g.take() {
                if rgb.len() == VIDEO_W * VIDEO_H * 3 {
                    let img = ColorImage::from_rgb([VIDEO_W, VIDEO_H], &rgb);
                    match &mut self.texture {
                        Some(tex) => tex.set(img, TextureOptions::LINEAR),
                        None => {
                            self.texture = Some(ctx.load_texture(
                                "uphold_mv_frame",
                                img,
                                TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
            }
        }
        if self.decoder_started || self.loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    #[cfg(not(target_os = "android"))]
    fn start_ffmpeg_decoder(&mut self, ffmpeg_path: &str, stream_url: &str, start_pos_sec: f64, is_snippet: bool) {
        use std::process::{Command, Stdio};
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let frame_arc = self.latest_frame.clone();
        let ff = ffmpeg_path.to_string();
        let url = stream_url.to_string();
        let ss = format!("{:.2}", start_pos_sec.max(0.0));

        self.stop_flag = Some(stop);
        self.decoder_started = true;

        std::thread::spawn(move || {
            let mut cmd = Command::new(&ff);
            #[cfg(windows)]
            cmd.creation_flags(0x08000000);
            let vf = if is_snippet {
                format!("scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},boxblur=7:2", VIDEO_W, VIDEO_H, VIDEO_W, VIDEO_H)
            } else {
                format!("scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2", VIDEO_W, VIDEO_H, VIDEO_W, VIDEO_H)
            };
            let mut args: Vec<String> = Vec::new();
            args.push("-re".to_string());
            if is_snippet {
                args.push("-stream_loop".to_string());
                args.push("-1".to_string());
            }
            if start_pos_sec > 0.5 {
                args.push("-ss".to_string());
                args.push(ss);
            }
            args.push("-i".to_string());
            args.push(url);
            if is_snippet {
                args.push("-t".to_string());
                args.push("16".to_string());
            }
            args.extend([
                "-an".to_string(),
                "-vf".to_string(),
                vf,
                "-r".to_string(),
                if is_snippet { "20".to_string() } else { "15".to_string() },
                "-f".to_string(),
                "rawvideo".to_string(),
                "-pix_fmt".to_string(),
                "rgb24".to_string(),
                "-loglevel".to_string(),
                "quiet".to_string(),
                "pipe:1".to_string(),
            ]);
            let child_res = cmd
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            let Ok(mut child) = child_res else { return };
            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                return;
            };
            let frame_bytes = VIDEO_W * VIDEO_H * 3;
            let mut buf = vec![0u8; frame_bytes];
            let mut ring: Vec<Vec<u8>> = Vec::new();
            let mut got_any = false;
            while !stop_bg.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                got_any = true;
                if is_snippet && ring.len() < 160 {
                    ring.push(buf.clone());
                }
                if let Ok(mut g) = frame_arc.lock() {
                    *g = Some(buf.clone());
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if is_snippet && !ring.is_empty() {
                let mut idx = 0usize;
                while !stop_bg.load(Ordering::Relaxed) {
                    if let Ok(mut g) = frame_arc.lock() {
                        *g = Some(ring[idx % ring.len()].clone());
                    }
                    idx = idx.wrapping_add(1);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            } else if !got_any && !stop_bg.load(Ordering::Relaxed) {
                if let Ok(mut g) = frame_arc.lock() {
                    *g = None;
                }
            }
        });
    }
}

impl Drop for MusicVideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}
