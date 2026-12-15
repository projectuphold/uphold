pub mod chunked;
pub mod eq;
pub mod spectrum;
pub mod symphonia_source;

use chunked::{ChunkedAudioStream, ChunkedDownloadState};
pub use eq::{AudioEffect, EqPreset, EqSource, EqState, ReverbPreset, EQ_FREQS, EQ_LABELS};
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
    repeat_pool: Vec<Track>,
    history: Vec<Track>,
    skip_next_history_push: bool,
    active_download: Option<Arc<ChunkedDownloadState>>,
    speed: f32,
    eq_state: Arc<RwLock<EqState>>,
    crossfade_seconds: u32,
    fading_sink: Option<(Sink, Instant, f64)>,
    fade_in_start: Option<(Instant, f64)>,
    current_file_path: Option<PathBuf>,
    pause_on_mute: bool,
    paused_by_mute: bool,
    gapless_queued: Option<(Track, PathBuf)>,
    selected_output_device: Option<String>,
}

fn spawn_output_stream_handle_for_device(device_name: Option<String>) -> Option<OutputStreamHandle> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let res = if let Some(ref want) = device_name {
            let host = rodio::cpal::default_host();
            let dev_opt = host.output_devices().ok().and_then(|mut devs| {
                devs.find(|d| d.name().map(|n| n == *want).unwrap_or(false))
            });
            if let Some(dev) = dev_opt {
                OutputStream::try_from_device(&dev)
            } else {
                OutputStream::try_default()
            }
        } else {
            OutputStream::try_default()
        };
        match res {
            Ok((_stream, handle)) => {
                info!("Initialized audio output device ({:?})", device_name);
                let _ = tx.send(Some(handle));
                loop {
                    std::thread::park();
                }
            }
            Err(e) => {
                warn!("Failed to initialize audio output device {:?}: {}", device_name, e);
                let _ = tx.send(None);
            }
        }
    });
    rx.recv().ok().flatten()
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
            repeat_pool: Vec::new(),
            history: Vec::new(),
            skip_next_history_push: false,
            active_download: None,
            speed: 1.0,
            eq_state: Arc::new(RwLock::new(EqState::default())),
            crossfade_seconds: 0,
            fading_sink: None,
            fade_in_start: None,
            current_file_path: None,
            pause_on_mute: false,
            paused_by_mute: false,
            gapless_queued: None,
            selected_output_device: None,
        }
    }

    pub fn set_crossfade_seconds(&mut self, secs: u32) {
        self.crossfade_seconds = secs.min(12);
    }

    pub fn crossfade_seconds(&self) -> u32 {
        self.crossfade_seconds
    }

    fn create_sink_resilient(&mut self) -> Result<Sink, String> {
        if let Some(ref handle) = self.stream_handle {
            if let Ok(sink) = Sink::try_new(handle) {
                return Ok(sink);
            }
            warn!("Existing audio stream handle failed to create sink, reinitializing output device");
        }
        let handle = spawn_output_stream_handle()
            .ok_or_else(|| "Failed to create audio device".to_string())?;
        let sink = Sink::try_new(&handle)
            .map_err(|e| format!("Could not create audio sink: {}", e))?;
        self.stream_handle = Some(handle);
        Ok(sink)
    }

    fn perceptual_gain(v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.001 {
            0.0
        } else {
            v.powf(2.6)
        }
    }

    fn effective_initial_volume(&mut self) -> f32 {
        if let Some((started, dur)) = self.fade_in_start {
            if self.fading_sink.is_some() && started.elapsed().as_secs_f64() < dur.max(0.1) {
                return 0.0;
            }
            self.fade_in_start = None;
        }
        Self::perceptual_gain(self.volume)
    }

    pub fn prepare_buffering(&mut self, mut track: Track) {
        let prev_same_path = self
            .current_track
            .as_ref()
            .filter(|t| t.id == track.id)
            .and_then(|_| self.current_file_path.clone());
        if track.local_path.is_none() {
            if let Some(p) = prev_same_path {
                if p.exists() {
                    track.local_path = Some(p.to_string_lossy().to_string());
                }
            }
        }
        let skip_push = std::mem::take(&mut self.skip_next_history_push);
        if let Some(current) = self.current_track.take() {
            if !skip_push && self.history.last().map(|t| t.id != current.id).unwrap_or(true) {
                self.push_history_bounded(current);
            }
        }
        self.register_in_repeat_pool(&track);
        if self.fading_sink.is_none() {
            self.fade_in_start = None;
        }
        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        if let Some(old_dl) = self.active_download.take() {
            old_dl.cancel();
        }
        self.gapless_queued = None;
        self.current_track = Some(track.clone());
        self.current_file_path = None;
        self.gapless_queued = None;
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
        self.gapless_queued = None;

        let new_sink = self.create_sink_resilient()?;
        let init_vol = self.effective_initial_volume();
        new_sink.set_volume(init_vol);
        new_sink.set_speed(self.speed);
        new_sink.append(EqSource::new(
            decoder.convert_samples::<f32>(),
            self.eq_state.clone(),
            self.spectrum_analyzer.clone(),
        ));
        new_sink.play();

        self.sink = Some(new_sink);
        self.active_download = Some(dl_state);
        self.gapless_queued = None;
        self.state = PlaybackState::Playing;
        self.position_offset = Duration::ZERO;
        self.playback_start = Some(Instant::now());
        self.sync_media_metadata();

        info!("Started real-time chunked audio playback");
        Ok(())
    }

    pub fn play_chunked_m4a_stream(
        &mut self,
        stream: ChunkedAudioStream,
        dl_state: Arc<ChunkedDownloadState>,
    ) -> Result<(), String> {
        let source = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            symphonia_source::SymphoniaSource::open_stream(Box::new(stream), Some("m4a"))
        }))
        .map_err(|_| "Symphonia panicked while probing M4A stream".to_string())??;

        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        if let Some(old_dl) = self.active_download.take() {
            old_dl.cancel();
        }

        let new_sink = self.create_sink_resilient()?;
        let init_vol = self.effective_initial_volume();
        new_sink.set_volume(init_vol);
        new_sink.set_speed(self.speed);
        new_sink.append(EqSource::new(
            source,
            self.eq_state.clone(),
            self.spectrum_analyzer.clone(),
        ));
        new_sink.play();

        self.sink = Some(new_sink);
        self.active_download = Some(dl_state);
        self.gapless_queued = None;
        self.state = PlaybackState::Playing;
        self.position_offset = Duration::ZERO;
        self.playback_start = Some(Instant::now());
        self.sync_media_metadata();

        info!("Started instant progressive M4A audio playback");
        Ok(())
    }

    pub fn queue_gapless_file(&mut self, mut track: Track, path: &PathBuf) -> Result<(), String> {
        if self.gapless_queued.is_some() || self.crossfade_seconds > 0 {
            return Ok(());
        }
        let sink = self
            .sink
            .as_ref()
            .ok_or_else(|| "No active sink for gapless append".to_string())?;
        if sink.empty() || sink.len() > 1 {
            return Ok(());
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        if matches!(ext.as_deref(), Some("m4a") | Some("mp4")) {
            let source = symphonia_source::SymphoniaSource::open(path)?;
            sink.append(EqSource::new(
                source,
                self.eq_state.clone(),
                self.spectrum_analyzer.clone(),
            ));
        } else {
            let file = File::open(path)
                .map_err(|e| format!("Could not open gapless file {:?}: {}", path, e))?;
            let reader = BufReader::new(file);
            let decoder = match ext.as_deref() {
                Some("mp3") => Decoder::new_mp3(reader),
                _ => Decoder::new(reader),
            }
            .map_err(|e| format!("Could not decode gapless file: {}", e))?;
            sink.append(EqSource::new(
                decoder.convert_samples::<f32>(),
                self.eq_state.clone(),
                self.spectrum_analyzer.clone(),
            ));
        }
        if track.local_path.is_none() {
            track.local_path = Some(path.to_string_lossy().to_string());
        }
        info!("Gapless queued next track directly on sink: {} - {}", track.artist, track.title);
        self.gapless_queued = Some((track, path.clone()));
        Ok(())
    }

    pub fn is_gapless_queued_for(&self, track_id: &str) -> bool {
        self.gapless_queued
            .as_ref()
            .map(|(t, _)| t.id == track_id)
            .unwrap_or(false)
    }

    pub fn current_file_path(&self) -> Option<PathBuf> {
        if let Some(ref p) = self.current_file_path {
            if p.exists() {
                return Some(p.clone());
            }
        }
        if let Some(ref dl) = self.active_download {
            if dl.final_path.exists() {
                return Some(dl.final_path.clone());
            }
            if dl.part_path.exists() {
                return Some(dl.part_path.clone());
            }
        }
        None
    }

    pub fn buffering_progress(&self) -> Option<(u64, Option<u64>, bool)> {
        self.active_download.as_ref().map(|d| d.progress())
    }

    pub fn play_track(&mut self, mut track: Track) -> Result<(), String> {
        let prev_same_file = self
            .current_track
            .as_ref()
            .filter(|t| t.id == track.id)
            .and_then(|_| self.current_file_path.clone());
        if track.local_path.is_none() {
            if let Some(ref p) = prev_same_file {
                if p.exists() {
                    track.local_path = Some(p.to_string_lossy().to_string());
                }
            }
        }

        let skip_push = std::mem::take(&mut self.skip_next_history_push);
        if let Some(current) = self.current_track.take() {
            if !skip_push && self.history.last().map(|t| t.id != current.id).unwrap_or(true) {
                self.push_history_bounded(current);
            }
        }
        self.register_in_repeat_pool(&track);

        self.current_track = Some(track.clone());
        self.current_file_path = None;
        self.gapless_queued = None;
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

        self.state = PlaybackState::Stopped;
        Err(format!("No local audio file ready for {} - {}", track.artist, track.title))
    }

    pub fn play_file(&mut self, path: &PathBuf) -> Result<(), String> {
        self.play_file_at(path, Duration::ZERO)
    }

    pub fn play_file_at(&mut self, path: &PathBuf, start_pos: Duration) -> Result<(), String> {
        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        if let Some(old_dl) = self.active_download.take() {
            old_dl.cancel();
        }
        self.gapless_queued = None;

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());

        if matches!(ext.as_deref(), Some("m4a") | Some("mp4")) {
            let source = symphonia_source::SymphoniaSource::open(path)?;
            let new_sink = self.create_sink_resilient()?;
            let init_vol = self.effective_initial_volume();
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
            new_sink.play();
            self.sink = Some(new_sink);
            self.current_file_path = Some(path.clone());
            if let Some(ref mut cur) = self.current_track {
                if cur.local_path.is_none() {
                    cur.local_path = Some(path.to_string_lossy().to_string());
                }
            }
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

        let new_sink = self.create_sink_resilient()?;

        let init_vol = self.effective_initial_volume();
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
        new_sink.play();

        self.sink = Some(new_sink);
        self.current_file_path = Some(path.clone());
        if let Some(ref mut cur) = self.current_track {
            if cur.local_path.is_none() {
                cur.local_path = Some(path.to_string_lossy().to_string());
            }
        }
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
        if let Some((fading, _, _)) = self.fading_sink.take() {
            fading.stop();
        }
        self.fade_in_start = None;
        if let Some(dl) = self.active_download.take() {
            dl.cancel();
        }
        self.gapless_queued = None;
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
        let was_audible = self.volume > 0.001;
        let clamped = volume.clamp(0.0, 1.0);
        self.volume = clamped;
        if let Some(sink) = &self.sink {
            sink.set_volume(Self::perceptual_gain(clamped));
        }
        if was_audible && clamped <= 0.001 {
            if self.pause_on_mute && self.state == PlaybackState::Playing {
                self.pause();
                self.paused_by_mute = true;
            }
        } else if !was_audible && clamped > 0.001 && self.paused_by_mute {
            self.paused_by_mute = false;
            if self.state == PlaybackState::Paused {
                self.resume();
            }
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

    pub fn set_pause_on_mute(&mut self, enabled: bool) {
        self.pause_on_mute = enabled;
        if !enabled {
            self.paused_by_mute = false;
        }
    }

    pub fn set_mono_audio(&self, mono: bool) {
        let mut s = self.eq_state.write();
        if s.mono != mono {
            s.mono = mono;
            s.generation = s.generation.wrapping_add(1);
        }
    }

    pub fn set_replay_gain(&self, enabled: bool) {
        let mut s = self.eq_state.write();
        if s.replay_gain != enabled {
            s.replay_gain = enabled;
            s.generation = s.generation.wrapping_add(1);
        }
    }

    fn push_history_bounded(&mut self, track: Track) {
        if self.history.last().map(|t| t.id == track.id).unwrap_or(false) {
            return;
        }
        self.history.push(track);
        if self.history.len() > 100 {
            let drain_n = self.history.len() - 100;
            self.history.drain(0..drain_n);
        }
    }

    fn register_in_repeat_pool(&mut self, track: &Track) {
        if let Some(existing) = self.repeat_pool.iter_mut().find(|t| t.id == track.id) {
            if existing.local_path.is_none() && track.local_path.is_some() {
                existing.local_path = track.local_path.clone();
            }
        } else {
            self.repeat_pool.insert(0, track.clone());
        }
    }

    fn build_refill_cycle(&self, avoid_first_id: Option<&str>) -> Vec<Track> {
        let mut pool = self.repeat_pool.clone();
        if pool.is_empty() {
            for h in &self.history {
                if !pool.iter().any(|p| p.id == h.id) {
                    pool.push(h.clone());
                }
            }
            if let Some(ref cur) = self.current_track {
                if !pool.iter().any(|p| p.id == cur.id) {
                    pool.push(cur.clone());
                }
            }
        } else if let Some(ref cur) = self.current_track {
            if let Some(existing) = pool.iter_mut().find(|p| p.id == cur.id) {
                if existing.local_path.is_none() && cur.local_path.is_some() {
                    existing.local_path = cur.local_path.clone();
                }
            } else {
                pool.insert(0, cur.clone());
            }
        }

        if pool.len() <= 1 {
            return pool;
        }

        if self.shuffle_mode {
            shuffle_tracks(&mut pool);
            if avoid_first_id == Some(pool[0].id.as_str()) {
                pool.swap(0, 1);
            }
        } else if let Some(last_id) = avoid_first_id {
            if let Some(idx) = pool.iter().position(|t| t.id == last_id) {
                let rot = (idx + 1) % pool.len();
                if rot > 0 {
                    pool.rotate_left(rot);
                }
            }
        }
        pool
    }

    fn ensure_forever_queue(&mut self, avoid_first_id: Option<&str>) {
        if !self.repeat_mode || !self.queue.is_empty() {
            return;
        }
        let cycle = self.build_refill_cycle(avoid_first_id);
        if cycle.len() > 1 {
            self.queue = cycle;
        }
    }

    fn refill_repeat_pool(&mut self) -> Option<Track> {
        let last_id = self.current_track.as_ref().map(|t| t.id.clone());
        let mut pool = self.build_refill_cycle(last_id.as_deref());

        if pool.is_empty() {
            return None;
        }

        if pool.len() == 1 {
            self.skip_next_history_push = true;
            return pool.into_iter().next();
        }

        if let Some(cur) = self.current_track.take() {
            self.push_history_bounded(cur);
        }

        let next_track = pool.remove(0);
        self.queue = pool;
        if self.queue.is_empty() {
            self.ensure_forever_queue(Some(&next_track.id));
        }
        self.skip_next_history_push = true;
        Some(next_track)
    }

    pub fn queue_track(&mut self, track: Track) {
        if !self.repeat_pool.iter().any(|t| t.id == track.id) {
            self.repeat_pool.push(track.clone());
        }
        self.queue.push(track);
    }

    pub fn queue_next(&mut self, track: Track) {
        if !self.repeat_pool.iter().any(|t| t.id == track.id) {
            self.repeat_pool.push(track.clone());
        }
        self.queue.insert(0, track);
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.repeat_pool.clear();
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn set_queue(&mut self, mut tracks: Vec<Track>) {
        let mut pool = Vec::with_capacity(tracks.len() + 1);
        if let Some(ref cur) = self.current_track {
            pool.push(cur.clone());
        }
        for t in &tracks {
            if !pool.iter().any(|p| p.id == t.id) {
                pool.push(t.clone());
            }
        }
        self.repeat_pool = pool;
        if self.shuffle_mode {
            shuffle_tracks(&mut tracks);
        }
        self.queue = tracks;
    }

    pub fn set_playlist_queue(&mut self, mut tracks: Vec<Track>) {
        let mut pool: Vec<Track> = Vec::with_capacity(tracks.len());
        for t in &tracks {
            if !pool.iter().any(|p| p.id == t.id) {
                pool.push(t.clone());
            }
        }
        self.repeat_pool = pool;
        if self.shuffle_mode {
            shuffle_tracks(&mut tracks);
        }
        self.queue = tracks;
    }

    pub fn replace_queue_preserving_pool(&mut self, tracks: Vec<Track>) {
        for t in &tracks {
            self.register_in_repeat_pool(t);
        }
        self.queue = tracks;
    }

    pub fn peek_next(&self) -> Option<Track> {
        self.queue.first().cloned()
    }

    pub fn pop_next(&mut self) -> Option<Track> {
        if !self.queue.is_empty() {
            let skip_push = std::mem::take(&mut self.skip_next_history_push);
            if let Some(cur) = self.current_track.take() {
                if !skip_push {
                    self.push_history_bounded(cur);
                }
            }
            self.skip_next_history_push = true;
            let next = self.queue.remove(0);
            self.register_in_repeat_pool(&next);
            if self.queue.is_empty() {
                self.ensure_forever_queue(Some(&next.id));
            }
            Some(next)
        } else if self.repeat_mode {
            self.refill_repeat_pool()
        } else {
            self.stop();
            None
        }
    }

    pub fn next(&mut self) -> Option<Track> {
        let next_track = self.pop_next()?;
        let _ = self.play_track(next_track.clone());
        Some(next_track)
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
            old_sink.set_volume(Self::perceptual_gain(self.volume) * (1.0 - t as f32));
            if t >= 1.0 {
                if let Some((s, _, _)) = self.fading_sink.take() {
                    s.stop();
                }
            }
        }

        if let Some((started, dur)) = self.fade_in_start {
            let t = (started.elapsed().as_secs_f64() / dur.max(0.1)).clamp(0.0, 1.0);
            if let Some(sink) = &self.sink {
                sink.set_volume(Self::perceptual_gain(self.volume) * t as f32);
            }
            if t >= 1.0 {
                self.fade_in_start = None;
            }
        }

        if self.state == PlaybackState::Playing {
            if self.gapless_queued.is_some() {
                let sink_len = self.sink.as_ref().map(|s| s.len()).unwrap_or(0);
                if sink_len <= 1 {
                    if let Some((next_track, next_path)) = self.gapless_queued.take() {
                        if let Some(prev) = self.current_track.take() {
                            if self.history.last().map(|t| t.id != prev.id).unwrap_or(true) {
                                self.push_history_bounded(prev);
                            }
                        }
                        if self.queue.first().map(|t| t.id == next_track.id).unwrap_or(false) {
                            self.queue.remove(0);
                        }
                        self.register_in_repeat_pool(&next_track);
                        self.total_duration = Duration::from_secs_f64(next_track.duration.max(1.0));
                        self.current_file_path = Some(next_path);
                        self.current_track = Some(next_track);
                        self.position_offset = Duration::ZERO;
                        self.playback_start = Some(Instant::now());
                        self.sync_media_metadata();
                        info!("Gapless transition completed seamlessly");
                    }
                }
            }

            let pos = self.get_position_seconds();
            let total = self.total_duration.as_secs_f64();

            let xf = self.crossfade_seconds as f64;
            let can_crossfade_next = !self.queue.is_empty()
                || (self.repeat_mode && self.repeat_pool.len() > 1);
            if xf > 0.0
                && self.fading_sink.is_none()
                && can_crossfade_next
                && total > xf + 1.5
                && (total - pos) <= xf
            {
                if let Some(old_sink) = self.sink.take() {
                    self.fading_sink = Some((old_sink, Instant::now(), xf));
                }
                self.fade_in_start = Some((Instant::now(), xf));
                return self.pop_next();
            }

            let finished = if let Some(sink) = &self.sink {
                sink.empty() && total > 0.0 && pos >= total
            } else {
                total > 0.0 && pos >= total
            };

            if finished {
                if !self.queue.is_empty() || self.repeat_mode {
                    if let Some(next_track) = self.pop_next() {
                        self.stop();
                        return Some(next_track);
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
            0.55 + 0.45 * self.volume
        };
        let attack = (dt * 30.0).clamp(0.0, 1.0);
        let release = (dt * 12.0).clamp(0.0, 1.0);
        for (i, band) in self.spectrum_bands.iter_mut().enumerate() {
            let boosted = (raw[i] * 2.35).clamp(0.0, 1.0).powf(0.58);
            let target = (boosted * vol_scale).clamp(0.0, 1.0);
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
            let title = uphold_core::content_filter::maybe_censor(&t.title);
            let artist = uphold_core::content_filter::maybe_censor(&t.artist);
            notify_media_metadata(&title, &artist, playing);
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

    pub fn set_audio_effect(&mut self, effect: AudioEffect) {
        {
            let mut s = self.eq_state.write();
            s.effect = effect;
            if effect == AudioEffect::Normal {
                s.preset = EqPreset::Flat;
                s.bands_db = [0.0; 10];
                s.enabled = false;
            } else {
                s.preset = EqPreset::Custom;
                s.bands_db = effect.eq_gains();
                s.enabled = true;
            }
            s.generation = s.generation.wrapping_add(1);
        }
        self.set_speed(effect.speed());
    }

    pub fn set_reverb(&self, preset: ReverbPreset, mix: f32) {
        let mut s = self.eq_state.write();
        s.reverb_preset = preset;
        s.reverb_mix = if preset == ReverbPreset::Off {
            0.0
        } else {
            mix.clamp(0.0, 0.85)
        };
        s.generation = s.generation.wrapping_add(1);
    }

    pub fn reverb(&self) -> (ReverbPreset, f32) {
        let s = self.eq_state.read();
        (s.reverb_preset, s.reverb_mix)
    }

    pub fn set_karaoke(&self, enabled: bool) {
        let mut s = self.eq_state.write();
        s.karaoke = enabled;
        s.generation = s.generation.wrapping_add(1);
    }

    pub fn is_karaoke(&self) -> bool {
        self.eq_state.read().karaoke
    }

    pub fn list_output_devices() -> Vec<String> {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let host = rodio::cpal::default_host();
        let Ok(devs) = host.output_devices() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for d in devs {
            if let Ok(name) = d.name() {
                if !name.trim().is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub fn set_output_device(&mut self, device_name: Option<String>) -> Result<(), String> {
        let handle = spawn_output_stream_handle_for_device(device_name.clone())
            .ok_or_else(|| "Could not open selected audio output device".to_string())?;
        self.stream_handle = Some(handle);
        self.selected_output_device = device_name;
        let was_playing = self.state == PlaybackState::Playing;
        let pos = Duration::from_secs_f64(self.get_position_seconds());
        if let Some(path) = self.current_file_path.clone() {
            if path.exists() {
                let _ = self.play_file_at(&path, pos);
                if !was_playing {
                    self.pause();
                }
            }
        }
        Ok(())
    }

    pub fn play_reverb_test_pulse(&mut self, preset: ReverbPreset, mix: f32) {
        let mut s = self.eq_state.write();
        s.reverb_preset = preset;
        s.reverb_mix = if preset == ReverbPreset::Off { 0.0 } else { mix.clamp(0.0, 0.85) };
        s.generation = s.generation.wrapping_add(1);
        drop(s);
        let Ok(sink) = self.create_sink_resilient() else { return };
        sink.set_volume((self.volume * 0.65).clamp(0.15, 0.9));
        let sr = 44100u32;
        let pulse = ReverbPulseSource::new(sr);
        sink.append(EqSource::new(pulse, self.eq_state.clone(), self.spectrum_analyzer.clone()));
        sink.play();
        sink.detach();
    }

    pub fn is_repeat(&self) -> bool {
        self.repeat_mode
    }

    pub fn toggle_repeat(&mut self) {
        self.repeat_mode = !self.repeat_mode;
        if self.repeat_mode {
            let cur_id = self.current_track.as_ref().map(|t| t.id.clone());
            self.ensure_forever_queue(cur_id.as_deref());
        }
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

struct ReverbPulseSource {
    sample_idx: usize,
    sample_rate: u32,
}

impl ReverbPulseSource {
    fn new(sample_rate: u32) -> Self {
        Self { sample_idx: 0, sample_rate }
    }
}

impl Iterator for ReverbPulseSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let total = (self.sample_rate as usize) * 3;
        if self.sample_idx >= total {
            return None;
        }
        let ch = self.sample_idx % 2;
        let frame = self.sample_idx / 2;
        let t = frame as f32 / self.sample_rate as f32;
        self.sample_idx += 1;
        if t < 0.22 {
            let env = (-t * 22.0).exp() * (1.0 - (-t * 280.0).exp());
            let f1 = (2.0 * std::f32::consts::PI * 587.33 * t).sin();
            let f2 = (2.0 * std::f32::consts::PI * 880.0 * t + if ch == 1 { 0.25 } else { 0.0 }).sin();
            Some((0.55 * f1 + 0.35 * f2) * env * 0.75)
        } else {
            Some(0.0)
        }
    }
}

impl rodio::Source for ReverbPulseSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        2
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_millis(1500))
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

    pub fn play_chunked_m4a_stream(
        &self,
        stream: ChunkedAudioStream,
        dl_state: Arc<ChunkedDownloadState>,
    ) -> Result<(), String> {
        self.inner.lock().play_chunked_m4a_stream(stream, dl_state)
    }

    pub fn queue_gapless_file(&self, track: Track, path: &PathBuf) -> Result<(), String> {
        self.inner.lock().queue_gapless_file(track, path)
    }

    pub fn is_gapless_queued_for(&self, track_id: &str) -> bool {
        self.inner.lock().is_gapless_queued_for(track_id)
    }

    pub fn current_file_path(&self) -> Option<PathBuf> {
        self.inner.lock().current_file_path()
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

    pub fn set_pause_on_mute(&self, enabled: bool) {
        self.inner.lock().set_pause_on_mute(enabled);
    }

    pub fn set_mono_audio(&self, mono: bool) {
        self.inner.lock().set_mono_audio(mono);
    }

    pub fn set_replay_gain(&self, enabled: bool) {
        self.inner.lock().set_replay_gain(enabled);
    }

    pub fn set_repeat(&self, enabled: bool) {
        self.inner.lock().repeat_mode = enabled;
    }

    pub fn set_shuffle(&self, enabled: bool) {
        let mut inner = self.inner.lock();
        if inner.shuffle_mode != enabled {
            inner.toggle_shuffle();
        }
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

    pub fn set_playlist_queue(&self, tracks: Vec<Track>) {
        self.inner.lock().set_playlist_queue(tracks);
    }

    pub fn replace_queue_preserving_pool(&self, tracks: Vec<Track>) {
        self.inner.lock().replace_queue_preserving_pool(tracks);
    }

    pub fn peek_next(&self) -> Option<Track> {
        self.inner.lock().peek_next()
    }

    pub fn pop_next(&self) -> Option<Track> {
        self.inner.lock().pop_next()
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

    pub fn set_audio_effect(&self, effect: AudioEffect) {
        self.inner.lock().set_audio_effect(effect);
    }

    pub fn set_reverb(&self, preset: ReverbPreset, mix: f32) {
        self.inner.lock().set_reverb(preset, mix);
    }

    pub fn reverb(&self) -> (ReverbPreset, f32) {
        self.inner.lock().reverb()
    }

    pub fn set_karaoke(&self, enabled: bool) {
        self.inner.lock().set_karaoke(enabled);
    }

    pub fn is_karaoke(&self) -> bool {
        self.inner.lock().is_karaoke()
    }

    pub fn list_output_devices(&self) -> Vec<String> {
        AudioEngineInner::list_output_devices()
    }

    pub fn selected_output_device(&self) -> Option<String> {
        self.inner.lock().selected_output_device.clone()
    }

    pub fn set_output_device(&self, device_name: Option<String>) -> Result<(), String> {
        self.inner.lock().set_output_device(device_name)
    }

    pub fn play_reverb_test_pulse(&self, preset: ReverbPreset, mix: f32) {
        self.inner.lock().play_reverb_test_pulse(preset, mix);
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
    static SHUFFLE_NONCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    if tracks.len() < 2 {
        return;
    }
    let nonce = SHUFFLE_NONCE
        .fetch_add(0x9e37_79b9_7f4a_7c15, std::sync::atomic::Ordering::Relaxed);
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64) ^ nonce)
        .unwrap_or(nonce)
        | 1;
    for i in (1..tracks.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state as usize) % (i + 1);
        tracks.swap(i, j);
    }
}

#[cfg(test)]
mod repeat_shuffle_tests {
    use super::*;
    use std::collections::HashSet;

    fn make_track(id: &str) -> Track {
        let mut t = Track::new(id, format!("Title {}", id), "Artist");
        t.duration = 120.0;
        t
    }

    #[test]
    fn test_repeat_and_shuffle_cycles_full_playlist_without_single_song_loop() {
        let mut inner = AudioEngineInner::new();
        inner.repeat_mode = true;
        inner.shuffle_mode = true;

        let tracks: Vec<Track> = ["t1", "t2", "t3", "t4"]
            .into_iter()
            .map(make_track)
            .collect();

        inner.prepare_buffering(tracks[0].clone());
        inner.set_queue(tracks[1..].to_vec());

        let mut played = vec![tracks[0].id.clone()];
        for _ in 0..15 {
            let next = inner.pop_next().expect("repeat+shuffle should always yield next track");
            assert_ne!(
                played.last().map(String::as_str),
                Some(next.id.as_str()),
                "should not repeat the exact same song back-to-back across playlist wrap"
            );
            played.push(next.id.clone());
            inner.prepare_buffering(next);
        }

        let unique: HashSet<&str> = played.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), 4, "all 4 tracks should rotate across multiple repeat+shuffle cycles");
    }

    #[test]
    fn test_repeat_sequential_preserves_order_across_loops() {
        let mut inner = AudioEngineInner::new();
        inner.repeat_mode = true;
        inner.shuffle_mode = false;

        let tracks: Vec<Track> = ["a", "b", "c"].into_iter().map(make_track).collect();
        inner.prepare_buffering(tracks[0].clone());
        inner.set_queue(tracks[1..].to_vec());

        let mut seq = vec![tracks[0].id.clone()];
        for _ in 0..8 {
            let next = inner.pop_next().expect("sequential repeat should wrap");
            seq.push(next.id.clone());
            inner.prepare_buffering(next);
        }

        assert_eq!(seq, vec!["a", "b", "c", "a", "b", "c", "a", "b", "c"]);
    }

    #[test]
    fn test_forever_queue_never_empties_and_preserves_pool() {
        let mut inner = AudioEngineInner::new();
        inner.repeat_mode = true;
        inner.shuffle_mode = false;

        let tracks: Vec<Track> = ["p1", "p2", "p3"].into_iter().map(make_track).collect();
        inner.set_playlist_queue(tracks);
        let first = inner.pop_next().unwrap();
        inner.prepare_buffering(first);
        assert!(!inner.queue.is_empty());

        inner.replace_queue_preserving_pool(Vec::new());
        let next = inner.pop_next().unwrap();
        assert!(!inner.queue.is_empty(), "forever queue should stay populated after wrap");
        assert_ne!(next.id, "p1", "should not loop only the single song");
    }

    #[test]
    fn test_repeat_single_track_loops_cleanly() {
        let mut inner = AudioEngineInner::new();
        inner.repeat_mode = true;
        inner.shuffle_mode = true;

        let only = make_track("solo");
        inner.prepare_buffering(only);

        for _ in 0..5 {
            let next = inner.pop_next().expect("single track with repeat should loop");
            assert_eq!(next.id, "solo");
            inner.prepare_buffering(next);
        }
    }
}
