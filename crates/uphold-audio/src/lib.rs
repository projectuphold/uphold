pub mod chunked;
pub mod eq;
pub mod spectrum;
pub mod symphonia_source;

use chunked::{ChunkedAudioStream, ChunkedDownloadState};
pub use eq::{EqPreset, EqSource, EqState, EQ_FREQS, EQ_LABELS};
use log::{info, warn};
use parking_lot::{Mutex, RwLock};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uphold_core::media_bridge::notify_media_metadata;
use uphold_core::models::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
    Buffering,
}

#[derive(Clone)]
pub struct AudioStatus {
    pub state: PlaybackState,
    pub current_track: Option<Track>,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub volume: f32,
    pub is_muted: bool,
    pub spectrum_bands: [f32; 24],
}

#[derive(Clone)]
pub struct AudioEngine {
    inner: Arc<Mutex<AudioEngineInner>>,
}

struct AudioEngineInner {
    stream_handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    current_track: Option<Track>,
    state: PlaybackState,
    volume: f32,
    previous_volume: f32,
    position_offset: Duration,
    playback_start: Option<Instant>,
    total_duration: Duration,
    last_spectrum_update: Instant,
    spectrum_bands: [f32; 24],
    spectrum_analyzer: Arc<spectrum::SpectrumAnalyzer>,
    repeat_mode: bool,
    shuffle_mode: bool,
    queue: Vec<Track>,
    history: Vec<Track>,
    skip_next_history_push: bool,
    active_download: Option<Arc<ChunkedDownloadState>>,
    speed: f32,
    eq_state: Arc<RwLock<EqState>>,
    crossfade_seconds: u32,
    fading_sink: Option<(Sink, Instant, f64)>,
    fade_in_start: Option<(Instant, f64)>,
    current_file_path: Option<PathBuf>,
}

fn spawn_output_stream_handle() -> Option<OutputStreamHandle> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || match OutputStream::try_default() {
        Ok((_stream, handle)) => {
            info!("Initialized default audio output device on dedicated thread");
            let _ = tx.send(Some(handle));
            loop {
                std::thread::park();
            }
        }
        Err(e) => {
            warn!("Failed to initialize audio output device: {}", e);
            let _ = tx.send(None);
        }
    });
    rx.recv().ok().flatten()
}

impl AudioEngineInner {
    fn new() -> Self {
        let stream_handle = spawn_output_stream_handle();
        let sink = stream_handle.as_ref().and_then(|handle| Sink::try_new(handle).ok());

        Self {
            stream_handle,
            sink,
            current_track: None,
            state: PlaybackState::Stopped,
            volume: 0.85,
            previous_volume: 0.85,
            position_offset: Duration::ZERO,
            playback_start: None,
            total_duration: Duration::ZERO,
            last_spectrum_update: Instant::now(),
            spectrum_bands: [0.0; 24],
            spectrum_analyzer: Arc::new(spectrum::SpectrumAnalyzer::new()),
            repeat_mode: false,
            shuffle_mode: false,
            queue: Vec::new(),
            history: Vec::new(),
            skip_next_history_push: false,
            active_download: None,
            speed: 1.0,
            eq_state: Arc::new(RwLock::new(EqState::default())),
            crossfade_seconds: 0,
            fading_sink: None,
            fade_in_start: None,
            current_file_path: None,
        }
    }

    pub fn set_crossfade_seconds(&mut self, secs: u32) {
        self.crossfade_seconds = secs.min(12);
    }

    pub fn crossfade_seconds(&self) -> u32 {
        self.crossfade_seconds
    }

    pub fn prepare_buffering(&mut self, track: Track) {
        let skip_push = std::mem::take(&mut self.skip_next_history_push);
        if let Some(current) = self.current_track.take() {
            if !skip_push && self.history.last().map(|t| t.id != current.id).unwrap_or(true) {
                self.history.push(current);
            }
        }
        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        if let Some(old_dl) = self.active_download.take() {
            old_dl.cancel();
        }
        self.current_track = Some(track.clone());
        self.current_file_path = None;
        self.position_offset = Duration::ZERO;
        self.playback_start = None;
        self.total_duration = Duration::from_secs_f64(track.duration.max(1.0));
        self.state = PlaybackState::Buffering;
        self.spectrum_bands = [0.0; 24];
        self.sync_media_metadata();
    }

    pub fn play_chunked_stream(
        &mut self,
        stream: ChunkedAudioStream,
        dl_state: Arc<ChunkedDownloadState>,
    ) -> Result<(), String> {
        let handle = match &self.stream_handle {
            Some(h) => h,
            None => {
                let h = spawn_output_stream_handle()
                    .ok_or_else(|| "Failed to create audio device".to_string())?;
                self.stream_handle = Some(h);
                self.stream_handle.as_ref().unwrap()
            }
        };

        let decoder = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Decoder::new(BufReader::new(stream))
        }))
        .map_err(|_| "Audio decoder panicked while probing stream".to_string())?
        .map_err(|e| format!("Could not decode chunked audio stream: {}", e))?;

        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        if let Some(old_dl) = self.active_download.take() {
            old_dl.cancel();
        }

        let new_sink = Sink::try_new(handle)
            .map_err(|e| format!("Could not create audio sink: {}", e))?;
        let init_vol = if self.fade_in_start.is_some() { 0.0 } else { self.volume };
        new_sink.set_volume(init_vol);
        new_sink.set_speed(self.speed);
        new_sink.append(EqSource::new(
            decoder.convert_samples::<f32>(),
            self.eq_state.clone(),
            self.spectrum_analyzer.clone(),
        ));

        self.sink = Some(new_sink);
        self.active_download = Some(dl_state);
        self.state = PlaybackState::Playing;
        self.position_offset = Duration::ZERO;
        self.playback_start = Some(Instant::now());
        self.sync_media_metadata();

        info!("Started real-time chunked audio playback");
        Ok(())
    }

    pub fn buffering_progress(&self) -> Option<(u64, Option<u64>, bool)> {
        self.active_download.as_ref().map(|d| d.progress())
    }

    pub fn play_track(&mut self, track: Track) -> Result<(), String> {
        let skip_push = std::mem::take(&mut self.skip_next_history_push);
        if let Some(current) = self.current_track.take() {
            if !skip_push && self.history.last().map(|t| t.id != current.id).unwrap_or(true) {
                self.history.push(current);
            }
        }

        self.current_track = Some(track.clone());
        self.current_file_path = None;
        self.position_offset = Duration::ZERO;
        self.playback_start = None;
        self.total_duration = Duration::from_secs_f64(track.duration.max(1.0));

        if let Some(ref local_path) = track.local_path {
            let path = PathBuf::from(local_path);
            if path.exists() {
                return self.play_file(&path);
            }
        }

        if let Some(ref stream_url) = track.stream_url {
            let path = PathBuf::from(stream_url);
            if path.exists() {
                return self.play_file(&path);
            }
        }

        self.state = PlaybackState::Playing;
        self.playback_start = Some(Instant::now());
        info!("Playing track metadata stream simulation: {} - {}", track.artist, track.title);
        Ok(())
    }

    pub fn play_file(&mut self, path: &PathBuf) -> Result<(), String> {
        self.play_file_at(path, Duration::ZERO)
    }

    pub fn play_file_at(&mut self, path: &PathBuf, start_pos: Duration) -> Result<(), String> {
        let handle = match &self.stream_handle {
            Some(h) => h,
            None => {
                let handle = spawn_output_stream_handle()
                    .ok_or_else(|| "Failed to create audio device".to_string())?;
                self.stream_handle = Some(handle);
                self.stream_handle.as_ref().unwrap()
            }
        };

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());

        if matches!(ext.as_deref(), Some("m4a") | Some("mp4")) {
            let source = symphonia_source::SymphoniaSource::open(path)?;
            if let Some(old_sink) = self.sink.take() {
                old_sink.stop();
            }
            let new_sink = Sink::try_new(handle)
                .map_err(|e| format!("Could not create audio sink: {}", e))?;
            let init_vol = if self.fade_in_start.is_some() { 0.0 } else { self.volume };
            new_sink.set_volume(init_vol);
            new_sink.set_speed(self.speed);
            new_sink.append(EqSource::new(
                source,
                self.eq_state.clone(),
                self.spectrum_analyzer.clone(),
            ));
            if start_pos > Duration::ZERO {
                let _ = new_sink.try_seek(start_pos);
            }
            self.sink = Some(new_sink);
            self.current_file_path = Some(path.clone());
            self.state = PlaybackState::Playing;
            self.position_offset = start_pos;
            self.playback_start = Some(Instant::now());
            self.sync_media_metadata();
            info!("Successfully playing M4A via Symphonia at {:?}: {:?}", start_pos, path);
            return Ok(());
        }

        let file = File::open(path)
            .map_err(|e| format!("Could not open audio file {:?}: {}", path, e))?;
        let reader = BufReader::new(file);

        let decoder = match ext.as_deref() {
            Some("mp3") => Decoder::new_mp3(reader),
            _ => Decoder::new(reader),
        }
        .map_err(|e| format!("Could not decode audio file: {}", e))?;

        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }

        let new_sink = Sink::try_new(handle)
            .map_err(|e| format!("Could not create audio sink: {}", e))?;

        let init_vol = if self.fade_in_start.is_some() { 0.0 } else { self.volume };
        new_sink.set_volume(init_vol);
        new_sink.set_speed(self.speed);
        new_sink.append(EqSource::new(
            decoder.convert_samples::<f32>(),
            self.eq_state.clone(),
            self.spectrum_analyzer.clone(),
        ));
        if start_pos > Duration::ZERO {
            let _ = new_sink.try_seek(start_pos);
        }

        self.sink = Some(new_sink);
        self.current_file_path = Some(path.clone());
        self.state = PlaybackState::Playing;
        self.position_offset = start_pos;
        self.playback_start = Some(Instant::now());
        self.sync_media_metadata();

        info!("Successfully playing local file at {:?}: {:?}", start_pos, path);
        Ok(())
    }

    pub fn toggle_play(&mut self) {
        match self.state {
            PlaybackState::Playing => self.pause(),
            PlaybackState::Paused => self.resume(),
            PlaybackState::Stopped => {
                if let Some(track) = self.current_track.clone() {
                    let _ = self.play_track(track);
                }
            }
            PlaybackState::Buffering => {}
        }
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            if let Some(sink) = &self.sink {
                sink.pause();
            }
            if let Some(start) = self.playback_start.take() {
                self.position_offset += start.elapsed().mul_f32(self.speed);
            }
            self.state = PlaybackState::Paused;
            self.sync_media_metadata();
        }
    }

    pub fn resume(&mut self) {
        if self.state == PlaybackState::Paused {
            if let Some(sink) = &self.sink {
                sink.play();
            }
            self.playback_start = Some(Instant::now());
            self.state = PlaybackState::Playing;
            self.sync_media_metadata();
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.stop();
        }
        if let Some(dl) = self.active_download.take() {
            dl.cancel();
        }
        self.state = PlaybackState::Stopped;
        self.playback_start = None;
        self.position_offset = Duration::ZERO;
        self.spectrum_bands = [0.0; 24];
        self.sync_media_metadata();
    }

    pub fn seek(&mut self, target_seconds: f64) {
        let target_dur = Duration::from_secs_f64(target_seconds.max(0.0));
        let was_paused = self.state == PlaybackState::Paused;
        let seek_ok = if let Some(sink) = &self.sink {
            sink.try_seek(target_dur).is_ok()
        } else {
            false
        };
        if seek_ok {
            self.position_offset = target_dur;
            if self.state == PlaybackState::Playing {
                self.playback_start = Some(Instant::now());
            }
            return;
        }
        if let Some(path) = self.current_file_path.clone() {
            if self.play_file_at(&path, target_dur).is_ok() {
                if was_paused {
                    self.pause();
                }
                return;
            }
        }
        self.position_offset = target_dur;
        if self.state == PlaybackState::Playing {
            self.playback_start = Some(Instant::now());
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.volume = clamped;
        if let Some(sink) = &self.sink {
            sink.set_volume(clamped);
        }
    }

    pub fn toggle_mute(&mut self) {
        if self.volume > 0.001 {
            self.previous_volume = self.volume;
            self.set_volume(0.0);
        } else {
            self.set_volume(self.previous_volume.max(0.2));
        }
    }

    pub fn queue_track(&mut self, track: Track) {
        self.queue.push(track);
    }

    pub fn queue_next(&mut self, track: Track) {
        self.queue.insert(0, track);
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn set_queue(&mut self, mut tracks: Vec<Track>) {
        if self.shuffle_mode {
            shuffle_tracks(&mut tracks);
        }
        self.queue = tracks;
    }

    pub fn peek_next(&self) -> Option<Track> {
        self.queue.first().cloned()
    }

    pub fn next(&mut self) -> Option<Track> {
        if !self.queue.is_empty() {
            let next_track = self.queue.remove(0);
            let _ = self.play_track(next_track.clone());
            Some(next_track)
        } else if self.repeat_mode {
            if let Some(current) = self.current_track.clone() {
                let _ = self.play_track(current.clone());
                Some(current)
            } else {
                None
            }
        } else {
            self.stop();
            None
        }
    }

    pub fn pop_previous(&mut self) -> Option<Track> {
        let current_id = self.current_track.as_ref().map(|t| t.id.clone());
        while let Some(prev) = self.history.pop() {
            if Some(&prev.id) != current_id.as_ref() {
                if let Some(current) = self.current_track.clone() {
                    if self.queue.first().map(|q| q.id != current.id).unwrap_or(true) {
                        self.queue.insert(0, current);
                    }
                }
                self.skip_next_history_push = true;
                return Some(prev);
            }
        }
        None
    }

    pub fn mark_skip_next_history_push(&mut self) {
        if let Some(current) = self.current_track.clone() {
            if self.queue.first().map(|q| q.id != current.id).unwrap_or(true) {
                self.queue.insert(0, current);
            }
        }
        self.skip_next_history_push = true;
    }

    pub fn previous(&mut self) -> Option<Track> {
        if let Some(prev) = self.pop_previous() {
            let _ = self.play_track(prev.clone());
            Some(prev)
        } else {
            self.seek(0.0);
            self.current_track.clone()
        }
    }

    pub fn get_position_seconds(&self) -> f64 {
        let elapsed = if self.state == PlaybackState::Playing {
            if let Some(start) = self.playback_start {
                self.position_offset + start.elapsed().mul_f32(self.speed)
            } else {
                self.position_offset
            }
        } else {
            self.position_offset
        };

        let secs = elapsed.as_secs_f64();
        let total = self.total_duration.as_secs_f64();
        if total > 0.0 && secs > total {
            total
        } else {
            secs
        }
    }

    pub fn update(&mut self) -> Option<Track> {
        if let Some((ref old_sink, started, dur)) = self.fading_sink {
            let t = (started.elapsed().as_secs_f64() / dur.max(0.1)).clamp(0.0, 1.0);
            old_sink.set_volume(self.volume * (1.0 - t as f32));
            if t >= 1.0 {
                if let Some((s, _, _)) = self.fading_sink.take() {
                    s.stop();
                }
            }
        }

        if let Some((started, dur)) = self.fade_in_start {
            let t = (started.elapsed().as_secs_f64() / dur.max(0.1)).clamp(0.0, 1.0);
            if let Some(sink) = &self.sink {
                sink.set_volume(self.volume * t as f32);
            }
            if t >= 1.0 {
                self.fade_in_start = None;
            }
        }

        if self.state == PlaybackState::Playing {
            let pos = self.get_position_seconds();
            let total = self.total_duration.as_secs_f64();

            let xf = self.crossfade_seconds as f64;
            if xf > 0.0
                && self.fading_sink.is_none()
                && !self.queue.is_empty()
                && total > xf + 1.5
                && (total - pos) <= xf
            {
                if let Some(old_sink) = self.sink.take() {
                    self.fading_sink = Some((old_sink, Instant::now(), xf));
                }
                self.fade_in_start = Some((Instant::now(), xf));
                if let Some(cur) = self.current_track.take() {
                    self.history.push(cur);
                }
                let next_track = self.queue.remove(0);
                return Some(next_track);
            }

            let finished = if let Some(sink) = &self.sink {
                sink.empty() && total > 0.0 && pos >= total
            } else {
                total > 0.0 && pos >= total
            };

            if finished {
                if !self.queue.is_empty() {
                    if let Some(cur) = self.current_track.take() {
                        self.history.push(cur);
                    }
                    let next_track = self.queue.remove(0);
                    self.stop();
                    return Some(next_track);
                } else if self.repeat_mode {
                    if let Some(current) = self.current_track.clone() {
                        self.stop();
                        return Some(current);
                    }
                }
                self.stop();
                return None;
            }

            self.update_spectrum();
        } else {
            for band in &mut self.spectrum_bands {
                *band *= 0.88;
                if *band < 0.01 {
                    *band = 0.0;
                }
            }
        }
        None
    }

    fn update_spectrum(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_spectrum_update).as_secs_f32();
        self.last_spectrum_update = now;

        let raw = self.spectrum_analyzer.read_bands();
        let vol_scale = if self.volume <= 0.001 {
            0.0
        } else {
            0.45 + 0.55 * self.volume
        };
        let attack = (dt * 24.0).clamp(0.0, 1.0);
        let release = (dt * 11.0).clamp(0.0, 1.0);
        for (i, band) in self.spectrum_bands.iter_mut().enumerate() {
            let target = (raw[i] * vol_scale).clamp(0.0, 1.0);
            let k = if target > *band { attack } else { release };
            *band += (target - *band) * k;
        }
    }

    pub fn status(&self) -> AudioStatus {
        AudioStatus {
            state: self.state,
            current_track: self.current_track.clone(),
            position_sec: self.get_position_seconds(),
            duration_sec: self.total_duration.as_secs_f64(),
            volume: self.volume,
            is_muted: self.volume <= 0.001,
            spectrum_bands: self.spectrum_bands,
        }
    }

    fn sync_media_metadata(&self) {
        if let Some(ref t) = self.current_track {
            let playing = matches!(self.state, PlaybackState::Playing | PlaybackState::Buffering);
            notify_media_metadata(&t.title, &t.artist, playing);
        } else {
            notify_media_metadata("UPHOLD", "Ready to play", false);
        }
    }

    pub fn queue(&self) -> Vec<Track> {
        self.queue.clone()
    }

    pub fn remove_queue_at(&mut self, idx: usize) {
        if idx < self.queue.len() {
            self.queue.remove(idx);
        }
    }

    pub fn move_queue_item(&mut self, from: usize, to: usize) {
        if from < self.queue.len() && to < self.queue.len() && from != to {
            let item = self.queue.remove(from);
            self.queue.insert(to, item);
        }
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        let clamped = speed.clamp(0.5, 2.0);
        if self.state == PlaybackState::Playing {
            if let Some(start) = self.playback_start.take() {
                self.position_offset += start.elapsed().mul_f32(self.speed);
                self.playback_start = Some(Instant::now());
            }
        }
        self.speed = clamped;
        if let Some(sink) = &self.sink {
            sink.set_speed(clamped);
        }
    }

    pub fn eq_snapshot(&self) -> EqState {
        self.eq_state.read().clone()
    }

    pub fn set_eq_enabled(&self, enabled: bool) {
        let mut s = self.eq_state.write();
        s.enabled = enabled;
        s.generation = s.generation.wrapping_add(1);
    }

    pub fn set_eq_preset(&self, preset: EqPreset) {
        let mut s = self.eq_state.write();
        s.preset = preset;
        if preset != EqPreset::Custom {
            s.bands_db = preset.gains();
        }
        s.enabled = true;
        s.generation = s.generation.wrapping_add(1);
    }

    pub fn set_eq_band(&self, band: usize, db: f32) {
        if band < 10 {
            let mut s = self.eq_state.write();
            s.bands_db[band] = db.clamp(-12.0, 12.0);
            s.preset = EqPreset::Custom;
            s.enabled = true;
            s.generation = s.generation.wrapping_add(1);
        }
    }

    pub fn is_repeat(&self) -> bool {
        self.repeat_mode
    }

    pub fn toggle_repeat(&mut self) {
        self.repeat_mode = !self.repeat_mode;
    }

    pub fn is_shuffle(&self) -> bool {
        self.shuffle_mode
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle_mode = !self.shuffle_mode;
        if self.shuffle_mode {
            shuffle_tracks(&mut self.queue);
        }
    }
}

impl AudioEngine {
    pub fn shared() -> Self {
        static SHARED: std::sync::OnceLock<AudioEngine> = std::sync::OnceLock::new();
        SHARED.get_or_init(AudioEngine::new).clone()
    }

    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(AudioEngineInner::new())),
        }
    }

    pub fn set_crossfade_seconds(&self, secs: u32) {
        self.inner.lock().set_crossfade_seconds(secs);
    }

    pub fn crossfade_seconds(&self) -> u32 {
        self.inner.lock().crossfade_seconds()
    }

    pub fn prepare_buffering(&self, track: Track) {
        self.inner.lock().prepare_buffering(track);
    }

    pub fn play_chunked_stream(
        &self,
        stream: ChunkedAudioStream,
        dl_state: Arc<ChunkedDownloadState>,
    ) -> Result<(), String> {
        self.inner.lock().play_chunked_stream(stream, dl_state)
    }

    pub fn buffering_progress(&self) -> Option<(u64, Option<u64>, bool)> {
        self.inner.lock().buffering_progress()
    }

    pub fn play_track(&self, track: Track) -> Result<(), String> {
        self.inner.lock().play_track(track)
    }

    pub fn play_file(&self, path: &PathBuf) -> Result<(), String> {
        self.inner.lock().play_file(path)
    }

    pub fn play_file_at(&self, path: &PathBuf, start_pos: Duration) -> Result<(), String> {
        self.inner.lock().play_file_at(path, start_pos)
    }

    pub fn toggle_play(&self) {
        self.inner.lock().toggle_play();
    }

    pub fn pause(&self) {
        self.inner.lock().pause();
    }

    pub fn resume(&self) {
        self.inner.lock().resume();
    }

    pub fn stop(&self) {
        self.inner.lock().stop();
    }

    pub fn seek(&self, target_seconds: f64) {
        self.inner.lock().seek(target_seconds);
    }

    pub fn set_volume(&self, volume: f32) {
        self.inner.lock().set_volume(volume);
    }

    pub fn toggle_mute(&self) {
        self.inner.lock().toggle_mute();
    }

    pub fn queue_track(&self, track: Track) {
        self.inner.lock().queue_track(track);
    }

    pub fn queue_next(&self, track: Track) {
        self.inner.lock().queue_next(track);
    }

    pub fn clear_queue(&self) {
        self.inner.lock().clear_queue();
    }

    pub fn queue_len(&self) -> usize {
        self.inner.lock().queue_len()
    }

    pub fn set_queue(&self, tracks: Vec<Track>) {
        self.inner.lock().set_queue(tracks);
    }

    pub fn peek_next(&self) -> Option<Track> {
        self.inner.lock().peek_next()
    }

    pub fn next(&self) -> Option<Track> {
        self.inner.lock().next()
    }

    pub fn previous(&self) -> Option<Track> {
        self.inner.lock().previous()
    }

    pub fn pop_previous(&self) -> Option<Track> {
        self.inner.lock().pop_previous()
    }

    pub fn mark_skip_next_history_push(&self) {
        self.inner.lock().mark_skip_next_history_push();
    }

    pub fn get_position_seconds(&self) -> f64 {
        self.inner.lock().get_position_seconds()
    }

    pub fn update(&self) -> Option<Track> {
        self.inner.lock().update()
    }

    pub fn status(&self) -> AudioStatus {
        self.inner.lock().status()
    }

    pub fn set_current_track_liked(&self, track_id: &str, liked: bool) {
        let mut guard = self.inner.lock();
        if let Some(ref mut t) = guard.current_track {
            if t.id == track_id {
                t.liked = liked;
            }
        }
        for q in &mut guard.queue {
            if q.id == track_id {
                q.liked = liked;
            }
        }
    }

    pub fn queue(&self) -> Vec<Track> {
        self.inner.lock().queue()
    }

    pub fn remove_queue_at(&self, idx: usize) {
        self.inner.lock().remove_queue_at(idx);
    }

    pub fn move_queue_item(&self, from: usize, to: usize) {
        self.inner.lock().move_queue_item(from, to);
    }

    pub fn speed(&self) -> f32 {
        self.inner.lock().speed()
    }

    pub fn set_speed(&self, speed: f32) {
        self.inner.lock().set_speed(speed);
    }

    pub fn eq_snapshot(&self) -> EqState {
        self.inner.lock().eq_snapshot()
    }

    pub fn set_eq_enabled(&self, enabled: bool) {
        self.inner.lock().set_eq_enabled(enabled);
    }

    pub fn set_eq_preset(&self, preset: EqPreset) {
        self.inner.lock().set_eq_preset(preset);
    }

    pub fn set_eq_band(&self, band: usize, db: f32) {
        self.inner.lock().set_eq_band(band, db);
    }

    pub fn is_repeat(&self) -> bool {
        self.inner.lock().is_repeat()
    }

    pub fn toggle_repeat(&self) {
        self.inner.lock().toggle_repeat();
    }

    pub fn is_shuffle(&self) -> bool {
        self.inner.lock().is_shuffle()
    }

    pub fn toggle_shuffle(&self) {
        self.inner.lock().toggle_shuffle();
    }
}

fn shuffle_tracks(tracks: &mut [Track]) {
    if tracks.len() < 2 {
        return;
    }
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        | 1;
    for i in (1..tracks.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state as usize) % (i + 1);
        tracks.swap(i, j);
    }
}
