use crate::spectrum::{SpectrumAnalyzer, SpectrumTap};
use parking_lot::RwLock;
use rodio::Source;
use std::sync::Arc;
use std::time::Duration;

pub const EQ_FREQS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const EQ_LABELS: [&str; 10] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPreset {
    Flat,
    BassBoost,
    Vocal,
    Treble,
    Night,
    Club,
    Custom,
}

impl EqPreset {
    pub const ALL: [EqPreset; 6] = [
        EqPreset::Flat,
        EqPreset::BassBoost,
        EqPreset::Vocal,
        EqPreset::Treble,
        EqPreset::Night,
        EqPreset::Club,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EqPreset::Flat => "Flat",
            EqPreset::BassBoost => "Bass Boost",
            EqPreset::Vocal => "Vocal",
            EqPreset::Treble => "Treble",
            EqPreset::Night => "Late Night",
            EqPreset::Club => "Club",
            EqPreset::Custom => "Custom",
        }
    }

    pub fn gains(self) -> [f32; 10] {
        match self {
            EqPreset::Flat | EqPreset::Custom => [0.0; 10],
            EqPreset::BassBoost => [6.5, 5.5, 4.0, 1.5, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5],
            EqPreset::Vocal => [-2.0, -1.5, 0.0, 2.0, 4.0, 4.5, 3.5, 1.5, 0.0, -1.0],
            EqPreset::Treble => [-1.0, -0.5, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.5, 6.0],
            EqPreset::Night => [3.5, 2.5, 1.0, 0.0, -1.0, -1.0, 0.0, 1.5, 2.5, 3.0],
            EqPreset::Club => [4.5, 4.0, 2.5, 0.5, -1.0, 0.5, 2.0, 3.0, 3.5, 2.5],
        }
    }
}

#[derive(Debug, Clone)]
pub struct EqState {
    pub enabled: bool,
    pub mono: bool,
    pub bands_db: [f32; 10],
    pub preset: EqPreset,
    pub generation: u64,
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            enabled: false,
            mono: false,
            bands_db: [0.0; 10],
            preset: EqPreset::Flat,
            generation: 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl BiquadCoeffs {
    fn peaking(freq: f32, sample_rate: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.48 {
            return Self {
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
                a1: 0.0,
                a2: 0.0,
            };
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f32, c: &BiquadCoeffs) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

pub struct EqSource<S> {
    inner: S,
    shared: Arc<RwLock<EqState>>,
    analyzer: Arc<SpectrumAnalyzer>,
    tap: SpectrumTap,
    last_gen: u64,
    enabled: bool,
    mono: bool,
    pending_mono: Option<f32>,
    coeffs: [BiquadCoeffs; 10],
    states: Vec<[BiquadState; 10]>,
    channels: usize,
    sample_idx: usize,
    sample_rate: f32,
}

impl<S> EqSource<S>
where
    S: Source<Item = f32>,
{
    pub fn new(inner: S, shared: Arc<RwLock<EqState>>, analyzer: Arc<SpectrumAnalyzer>) -> Self {
        let channels = (inner.channels() as usize).max(1);
        let sample_rate = (inner.sample_rate() as f32).max(8000.0);
        let mut src = Self {
            inner,
            shared,
            analyzer,
            tap: SpectrumTap::new(),
            last_gen: u64::MAX,
            enabled: false,
            mono: false,
            pending_mono: None,
            coeffs: [BiquadCoeffs::default(); 10],
            states: vec![[BiquadState::default(); 10]; channels],
            channels,
            sample_idx: 0,
            sample_rate,
        };
        src.sync_coeffs();
        src
    }

    fn sync_coeffs(&mut self) {
        let state = self.shared.read();
        if state.generation == self.last_gen {
            return;
        }
        self.last_gen = state.generation;
        self.mono = state.mono;
        self.enabled = state.enabled && state.bands_db.iter().any(|g| g.abs() >= 0.05);
        for (i, &freq) in EQ_FREQS.iter().enumerate() {
            self.coeffs[i] = BiquadCoeffs::peaking(freq, self.sample_rate, 1.41, state.bands_db[i]);
        }
    }
}

impl<S> Iterator for EqSource<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(m) = self.pending_mono.take() {
            self.tap.push_sample(m, self.channels as u16, self.sample_rate as u32, &self.analyzer);
            return Some(m);
        }

        let l = self.inner.next()?;
        if self.sample_idx == 0 {
            self.sync_coeffs();
        }

        if self.mono && self.channels == 2 && self.sample_idx == 0 {
            let x = match self.inner.next() {
                Some(r) => (l + r) * 0.5,
                None => l,
            };
            let out = if self.enabled {
                let mut y = x;
                let ch_states = &mut self.states[0];
                for (band, c) in self.coeffs.iter().enumerate() {
                    y = ch_states[band].process(y, c);
                }
                let ay = y.abs();
                if ay > 0.85 {
                    y.signum() * (0.85 + 0.15 * ((ay - 0.85) / 0.15).tanh())
                } else {
                    y
                }
                .clamp(-1.0, 1.0)
            } else {
                x
            };
            self.pending_mono = Some(out);
            self.tap.push_sample(out, self.channels as u16, self.sample_rate as u32, &self.analyzer);
            return Some(out);
        }

        let x = l;
        let ch = self.sample_idx;
        self.sample_idx = (self.sample_idx + 1) % self.channels;

        if !self.enabled {
            self.tap.push_sample(x, self.channels as u16, self.sample_rate as u32, &self.analyzer);
            return Some(x);
        }

        let mut y = x;
        let ch_states = &mut self.states[ch];
        for (band, c) in self.coeffs.iter().enumerate() {
            y = ch_states[band].process(y, c);
        }
        let ay = y.abs();
        let out = if ay > 0.85 {
            y.signum() * (0.85 + 0.15 * ((ay - 0.85) / 0.15).tanh())
        } else {
            y
        }
        .clamp(-1.0, 1.0);
        self.tap.push_sample(out, self.channels as u16, self.sample_rate as u32, &self.analyzer);
        Some(out)
    }
}

impl<S> Source for EqSource<S>
where
    S: Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.pending_mono = None;
        self.sample_idx = 0;
        for ch in &mut self.states {
            *ch = [BiquadState::default(); 10];
        }
        self.inner.try_seek(pos)
    }
}
