use log::{info, warn};
use parking_lot::{Condvar, Mutex};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CHUNK_SIZE: u64 = 64 * 1024;

pub struct ChunkedDownloadState {
    pub part_path: PathBuf,
    pub final_path: PathBuf,
    total_size: Mutex<Option<u64>>,
    downloaded: AtomicU64,
    finished: AtomicBool,
    cancelled: AtomicBool,
    error: Mutex<Option<String>>,
    notify_lock: Mutex<()>,
    notify_cvar: Condvar,
}

impl ChunkedDownloadState {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.notify_cvar.notify_all();
    }

    pub fn progress(&self) -> (u64, Option<u64>, bool) {
        let dl = self.downloaded.load(Ordering::Acquire);
        let total = *self.total_size.lock();
        let done = self.finished.load(Ordering::Acquire);
        (dl, total, done)
    }
}

impl Drop for ChunkedDownloadState {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.part_path);
    }
}

fn atomic_publish_part(part_path: & std::path::Path, final_path: &std::path::Path) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = final_path.with_extension(format!("tmp_{}", nonce));
    if std::fs::copy(part_path, &staging).is_ok() {
        if std::fs::rename(&staging, final_path).is_err() {
            let _ = std::fs::remove_file(final_path);
            let _ = std::fs::rename(&staging, final_path);
        }
    } else {
        let _ = std::fs::remove_file(&staging);
    }
}

pub struct ChunkedAudioStream {
    state: Arc<ChunkedDownloadState>,
    file: File,
    pos: u64,
}

impl ChunkedAudioStream {
    pub fn new(state: Arc<ChunkedDownloadState>) -> io::Result<Self> {
        let file = File::open(&state.part_path)?;
        Ok(Self {
            state,
            file,
            pos: 0,
        })
    }
}

impl Read for ChunkedAudioStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        loop {
            if self.state.cancelled.load(Ordering::Acquire) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Stream cancelled"));
            }

            let avail = self.state.downloaded.load(Ordering::Acquire);
            if self.pos < avail {
                let to_read = buf.len().min((avail - self.pos) as usize);
                self.file.seek(SeekFrom::Start(self.pos))?;
                let n = self.file.read(&mut buf[..to_read])?;
                if n > 0 {
                    self.pos += n as u64;
                    return Ok(n);
                }
            }

            if self.state.finished.load(Ordering::Acquire) {
                return Ok(0);
            }

            if let Some(err) = self.state.error.lock().as_ref() {
                return Err(io::Error::new(io::ErrorKind::Other, err.clone()));
            }

            let mut guard = self.state.notify_lock.lock();
            self.state.notify_cvar.wait_for(&mut guard, Duration::from_millis(200));
        }
    }
}

impl Seek for ChunkedAudioStream {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let new_pos: i64 = match style {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(off) => self.pos as i64 + off,
            SeekFrom::End(off) => {
                let mut total_opt = *self.state.total_size.lock();
                while total_opt.is_none()
                    && !self.state.finished.load(Ordering::Acquire)
                    && !self.state.cancelled.load(Ordering::Acquire)
                {
                    let mut guard = self.state.notify_lock.lock();
                    self.state.notify_cvar.wait_for(&mut guard, Duration::from_millis(100));
                    total_opt = *self.state.total_size.lock();
                }
                let total = if let Some(t) = total_opt {
                    t
                } else {
                    self.state.downloaded.load(Ordering::Acquire)
                };
                total as i64 + off
            }
        };

        if new_pos < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Negative seek position"));
        }
        self.pos = new_pos as u64;
        Ok(self.pos)
    }
}

impl symphonia::core::io::MediaSource for ChunkedAudioStream {
    fn is_seekable(&self) -> bool {
        self.state.total_size.lock().is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        *self.state.total_size.lock()
    }
}

fn parse_total_from_headers(resp: &ureq::Response) -> Option<u64> {
    if let Some(cr) = resp.header("Content-Range") {
        if let Some((_, total_str)) = cr.split_once('/') {
            if let Ok(total) = total_str.trim().parse::<u64>() {
                return Some(total);
            }
        }
    }
    if let Some(cl) = resp.header("Content-Length") {
        if let Ok(len) = cl.trim().parse::<u64>() {
            return Some(len);
        }
    }
    None
}

pub fn start_chunked_download(
    url: String,
    part_path: PathBuf,
    final_path: PathBuf,
) -> Result<(Arc<ChunkedDownloadState>, ChunkedAudioStream), String> {
    start_chunked_download_with_ua(url, "Mozilla/5.0".to_string(), part_path, final_path)
}

pub fn start_chunked_download_with_ua(
    url: String,
    user_agent: String,
    part_path: PathBuf,
    final_path: PathBuf,
) -> Result<(Arc<ChunkedDownloadState>, ChunkedAudioStream), String> {
    if let Some(parent) = part_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut writer = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&part_path)
        .map_err(|e| format!("Failed to create part file {:?}: {}", part_path, e))?;

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .build();

    let first_end = CHUNK_SIZE - 1;
    let resp = agent
        .get(&url)
        .set("User-Agent", &user_agent)
        .set("Range", &format!("bytes=0-{}", first_end))
        .call()
        .map_err(|e| format!("Initial chunk HTTP error: {}", e))?;

    let status = resp.status();
    let total_size = parse_total_from_headers(&resp);
    let mut first_buf = Vec::with_capacity(CHUNK_SIZE as usize);

    if status == 206 {
        resp.into_reader()
            .take(CHUNK_SIZE * 2)
            .read_to_end(&mut first_buf)
            .map_err(|e| format!("Failed reading first chunk: {}", e))?;
    } else {
        // server ignored range, stream directly
        let mut reader = resp.into_reader();
        let mut chunk = vec![0u8; CHUNK_SIZE as usize];
        let mut read_total = 0;
        while read_total < CHUNK_SIZE as usize {
            let n = reader
                .read(&mut chunk[read_total..])
                .map_err(|e| format!("Failed reading stream start: {}", e))?;
            if n == 0 {
                break;
            }
            read_total += n;
        }
        first_buf.extend_from_slice(&chunk[..read_total]);
        writer.write_all(&first_buf).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;

        let state = Arc::new(ChunkedDownloadState {
            part_path: part_path.clone(),
            final_path: final_path.clone(),
            total_size: Mutex::new(total_size),
            downloaded: AtomicU64::new(first_buf.len() as u64),
            finished: AtomicBool::new(read_total == 0),
            cancelled: AtomicBool::new(false),
            error: Mutex::new(None),
            notify_lock: Mutex::new(()),
            notify_cvar: Condvar::new(),
        });

        let stream = ChunkedAudioStream::new(state.clone()).map_err(|e| e.to_string())?;
        let bg_state = state.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                if bg_state.cancelled.load(Ordering::Acquire) {
                    return;
                }
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if writer.write_all(&buf[..n]).is_err() || writer.flush().is_err() {
                            break;
                        }
                        bg_state.downloaded.fetch_add(n as u64, Ordering::Release);
                        bg_state.notify_cvar.notify_all();
                    }
                    Err(e) => {
                        *bg_state.error.lock() = Some(e.to_string());
                        bg_state.notify_cvar.notify_all();
                        return;
                    }
                }
            }
            let _ = writer.flush();
            drop(writer);
            atomic_publish_part(&bg_state.part_path, &bg_state.final_path);
            bg_state.finished.store(true, Ordering::Release);
            bg_state.notify_cvar.notify_all();
        });

        return Ok((state, stream));
    }

    writer.write_all(&first_buf).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;

    let first_len = first_buf.len() as u64;
    let already_done = total_size.map(|t| first_len >= t).unwrap_or(false);

    let state = Arc::new(ChunkedDownloadState {
        part_path: part_path.clone(),
        final_path: final_path.clone(),
        total_size: Mutex::new(total_size),
        downloaded: AtomicU64::new(first_len),
        finished: AtomicBool::new(already_done),
        cancelled: AtomicBool::new(false),
        error: Mutex::new(None),
        notify_lock: Mutex::new(()),
        notify_cvar: Condvar::new(),
    });

    info!(
        "Chunk 0 ready ({} bytes / {:?} total), starting playback while streaming remaining chunks",
        first_len, total_size
    );

    let stream = ChunkedAudioStream::new(state.clone()).map_err(|e| e.to_string())?;

    if already_done {
        drop(writer);
        atomic_publish_part(&part_path, &final_path);
        return Ok((state, stream));
    }

    let bg_state = state.clone();
    std::thread::spawn(move || {
        let mut offset = first_len;
        let total = total_size.unwrap_or(u64::MAX);

        while offset < total {
            if bg_state.cancelled.load(Ordering::Acquire) {
                info!("Chunked download cancelled at {} bytes", offset);
                return;
            }

            let end = (offset + CHUNK_SIZE - 1).min(total.saturating_sub(1));
            let range_hdr = format!("bytes={}-{}", offset, end);

            let chunk_res = agent
                .get(&url)
                .set("User-Agent", &user_agent)
                .set("Range", &range_hdr)
                .call();

            match chunk_res {
                Ok(r) => {
                    let mut buf = Vec::with_capacity(CHUNK_SIZE as usize);
                    if let Err(e) = r.into_reader().take(CHUNK_SIZE * 2).read_to_end(&mut buf) {
                        warn!("Chunk read error at {}: {}", offset, e);
                        *bg_state.error.lock() = Some(e.to_string());
                        bg_state.notify_cvar.notify_all();
                        return;
                    }
                    if buf.is_empty() {
                        break;
                    }
                    if let Err(e) = writer.write_all(&buf).and_then(|_| writer.flush()) {
                        warn!("Chunk write error: {}", e);
                        *bg_state.error.lock() = Some(e.to_string());
                        bg_state.notify_cvar.notify_all();
                        return;
                    }
                    offset += buf.len() as u64;
                    bg_state.downloaded.store(offset, Ordering::Release);
                    bg_state.notify_cvar.notify_all();
                }
                Err(e) => {
                    warn!("Chunk HTTP error at {}: {}", offset, e);
                    *bg_state.error.lock() = Some(e.to_string());
                    bg_state.notify_cvar.notify_all();
                    return;
                }
            }
        }

        let _ = writer.flush();
        drop(writer);
        atomic_publish_part(&bg_state.part_path, &bg_state.final_path);
        bg_state.finished.store(true, Ordering::Release);
        bg_state.notify_cvar.notify_all();
        info!("Chunked download finished and cached to {:?}", bg_state.final_path);
    });

    Ok((state, stream))
}

use std::process::{Command, Stdio};
#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn probe_tool(bin: &str, arg: &str) -> bool {
    let mut cmd = Command::new(bin);
    cmd.arg(arg).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn spawn_ytdlp_stream_attempt(
    ytdlp_bin: &str,
    ffmpeg_bin: &str,
    target: &str,
    has_ffmpeg: bool,
    js_runtime: Option<&str>,
    cookies_path: Option<&str>,
    is_sc_fallback: bool,
) -> Result<(std::process::Child, Option<std::process::Child>, Box<dyn Read + Send>, Vec<u8>), String> {
    let fmt = if has_ffmpeg {
        "bestaudio/best"
    } else {
        "bestaudio[ext=webm]/bestaudio"
    };
    let mut ytdlp_args = vec![
        "-f",
        fmt,
        "--match-filter",
        "!is_live & duration >= 45 & duration <= 1200",
        "-o",
        "-",
        "--no-warnings",
    ];
    if let Some(rt) = js_runtime {
        ytdlp_args.extend(["--js-runtimes", rt]);
    }
    if !is_sc_fallback {
        if let Some(cp) = cookies_path {
            ytdlp_args.extend(["--cookies", cp]);
        }
    }
    if is_sc_fallback {
        ytdlp_args.extend(["--ignore-errors", "--max-downloads", "1"]);
    } else if target.starts_with("ytsearch") || target.contains("music.youtube.com/search") {
        ytdlp_args.extend(["--playlist-items", "1:1"]);
    } else {
        ytdlp_args.push("--no-playlist");
    }
    ytdlp_args.push(target);

    let mut ytdlp_cmd = Command::new(ytdlp_bin);
    ytdlp_cmd
        .args(&ytdlp_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    ytdlp_cmd.creation_flags(0x08000000);

    let mut ytdlp_child = ytdlp_cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn yt-dlp: {}", e))?;

    let ytdlp_stdout = ytdlp_child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture yt-dlp stdout".to_string())?;

    let (mut ffmpeg_child, mut audio_reader): (Option<std::process::Child>, Box<dyn Read + Send>) =
        if has_ffmpeg {
            let mut ffmpeg_cmd = Command::new(ffmpeg_bin);
            ffmpeg_cmd
                .args(&[
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-i",
                    "pipe:0",
                    "-vn",
                    "-f",
                    "mp3",
                    "-b:a",
                    "192k",
                    "pipe:1",
                ])
                .stdin(ytdlp_stdout)
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            #[cfg(windows)]
            ffmpeg_cmd.creation_flags(0x08000000);

            let mut child = ffmpeg_cmd.spawn().map_err(|e| {
                let _ = ytdlp_child.kill();
                format!("Failed to spawn ffmpeg: {}", e)
            })?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "Failed to capture ffmpeg stdout".to_string())?;
            (Some(child), Box::new(stdout))
        } else {
            (None, Box::new(ytdlp_stdout))
        };

    let (init_tx, init_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut initial_buf = Vec::with_capacity(64 * 1024);
        let mut tmp = [0u8; 16 * 1024];
        while initial_buf.len() < 16 * 1024 {
            match audio_reader.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => initial_buf.extend_from_slice(&tmp[..n]),
                Err(e) => {
                    let _ = init_tx.send(Err(format!("Failed reading initial audio chunk: {}", e)));
                    return;
                }
            }
        }
        let _ = init_tx.send(Ok((audio_reader, initial_buf)));
    });

    let (audio_reader, initial_buf) = match init_rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => {
            if let Some(ref mut ff) = ffmpeg_child {
                let _ = ff.kill();
            }
            let _ = ytdlp_child.kill();
            return Err(e);
        }
        Err(_) => {
            if let Some(ref mut ff) = ffmpeg_child {
                let _ = ff.kill();
            }
            let _ = ytdlp_child.kill();
            return Err("Timed out waiting for initial audio chunk".to_string());
        }
    };

    if initial_buf.is_empty() {
        if let Some(ref mut ff) = ffmpeg_child {
            let _ = ff.kill();
        }
        let _ = ytdlp_child.kill();
        return Err("yt-dlp produced empty audio stream".to_string());
    }

    Ok((ytdlp_child, ffmpeg_child, audio_reader, initial_buf))
}

pub fn start_ytdlp_chunked_stream(
    ytdlp_bin: &str,
    ffmpeg_bin: &str,
    target: &str,
    part_path: PathBuf,
    final_path: PathBuf,
) -> Result<(Arc<ChunkedDownloadState>, ChunkedAudioStream), String> {
    if let Some(parent) = part_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut writer = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&part_path)
        .map_err(|e| format!("Failed to create part file {:?}: {}", part_path, e))?;

    let has_ffmpeg = probe_tool(ffmpeg_bin, "-version");
    let js_runtime = if probe_tool("deno", "--version") {
        Some("deno")
    } else if probe_tool("node", "--version") {
        Some("node")
    } else if cfg!(windows) && std::path::Path::new(r"C:\Program Files\nodejs\node.exe").exists() {
        Some(r"node:C:\Program Files\nodejs\node.exe")
    } else if probe_tool("qjs", "--version") {
        Some("quickjs")
    } else {
        None
    };

    let cookies_path = final_path
        .parent()
        .and_then(|p| p.parent())
        .map(|d| d.join("cookies.txt"))
        .filter(|p| p.exists() && std::fs::metadata(p).map(|m| m.len() > 20).unwrap_or(false))
        .map(|p| p.to_string_lossy().to_string());

    let primary = spawn_ytdlp_stream_attempt(
        ytdlp_bin,
        ffmpeg_bin,
        target,
        has_ffmpeg,
        js_runtime,
        cookies_path.as_deref(),
        false,
    );
    let (mut ytdlp_child, mut ffmpeg_child, mut audio_reader, initial_buf) = match primary {
        Ok(v) => v,
        Err(first_err) => {
            if let Some(rest) = target.strip_prefix("ytsearch1:").or_else(|| target.strip_prefix("ytsearch:")) {
                let q = rest.trim().trim_end_matches(" audio").trim();
                let sc_target = format!("scsearch5:{}", q);
                spawn_ytdlp_stream_attempt(ytdlp_bin, ffmpeg_bin, &sc_target, has_ffmpeg, js_runtime, None, true)
                    .map_err(|_| first_err)?
            } else {
                return Err(first_err);
            }
        }
    };

    writer.write_all(&initial_buf).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;

    let init_len = initial_buf.len() as u64;
    let state = Arc::new(ChunkedDownloadState {
        part_path: part_path.clone(),
        final_path: final_path.clone(),
        total_size: Mutex::new(None),
        downloaded: AtomicU64::new(init_len),
        finished: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        error: Mutex::new(None),
        notify_lock: Mutex::new(()),
        notify_cvar: Condvar::new(),
    });

    info!(
        "Initial audio chunk ready ({} bytes), starting playback while streaming remaining chunks",
        init_len
    );

    let stream = ChunkedAudioStream::new(state.clone()).map_err(|e| e.to_string())?;
    let bg_state = state.clone();

    std::thread::spawn(move || {
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            if bg_state.cancelled.load(Ordering::Acquire) {
                if let Some(ref mut ff) = ffmpeg_child {
                    let _ = ff.kill();
                    let _ = ff.wait();
                }
                let _ = ytdlp_child.kill();
                let _ = ytdlp_child.wait();
                return;
            }
            match audio_reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if writer.write_all(&buf[..n]).is_err() || writer.flush().is_err() {
                        break;
                    }
                    bg_state.downloaded.fetch_add(n as u64, Ordering::Release);
                    bg_state.notify_cvar.notify_all();
                }
                Err(e) => {
                    *bg_state.error.lock() = Some(e.to_string());
                    bg_state.notify_cvar.notify_all();
                    if let Some(ref mut ff) = ffmpeg_child {
                        let _ = ff.kill();
                    }
                    let _ = ytdlp_child.kill();
                    return;
                }
            }
        }

        if let Some(ref mut ff) = ffmpeg_child {
            let _ = ff.wait();
        }
        let _ = ytdlp_child.wait();
        let _ = writer.flush();
        drop(writer);
        let total = bg_state.downloaded.load(Ordering::Acquire);
        *bg_state.total_size.lock() = Some(total);
        atomic_publish_part(&bg_state.part_path, &bg_state.final_path);
        bg_state.finished.store(true, Ordering::Release);
        bg_state.notify_cvar.notify_all();
        info!("Chunked stream finished ({} bytes) and cached to {:?}", total, bg_state.final_path);
    });

    Ok((state, stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn test_chunked_ytdlp_m4a_decodes_immediately() {
        let tmp_dir = std::env::temp_dir().join("uphold_chunk_test");
        let part = tmp_dir.join("test_reflections.mp3.part");
        let final_p = tmp_dir.join("test_reflections.mp3");

        let (dl_state, stream) = start_ytdlp_chunked_stream(
            "yt-dlp",
            "ffmpeg",
            "ytsearch1:The Neighbourhood Reflections audio",
            part,
            final_p,
        )
        .expect("chunk 0 should stream");

        let (dl_bytes, _total, done) = dl_state.progress();
        assert!(dl_bytes > 0);
        assert!(!done, "should start playback BEFORE entire song finishes downloading");

        let decoder = rodio::Decoder::new_mp3(BufReader::new(stream));
        dl_state.cancel();
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(decoder.is_ok(), "rodio Decoder should decode chunked mp3: {:?}", decoder.err());
    }
}
