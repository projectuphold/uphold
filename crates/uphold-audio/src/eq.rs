use crate::spectrum::{SpectrumAnalyzer, SpectrumTap};
use parking_lot::RwLock;
use rodio::Source;
use std::sync::Arc;
use std::time::Duration;
pub use uphold_core::models::ReverbPreset;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEffect {
    Normal,
    Nightcore,
    SlowedReverb,
    Phonk,
    EightD,
    SpedUp,
    BassBoosted,
}

impl AudioEffect {
    pub const ALL: [AudioEffect; 7] = [
        AudioEffect::Normal,
        AudioEffect::Nightcore,
        AudioEffect::SlowedReverb,
        AudioEffect::Phonk,
        AudioEffect::EightD,
        AudioEffect::SpedUp,
        AudioEffect::BassBoosted,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AudioEffect::Normal => "Normal",
            AudioEffect::Nightcore => "Nightcore",
            AudioEffect::SlowedReverb => "Slowed + Reverb",
            AudioEffect::Phonk => "Phonk",
            AudioEffect::EightD => "8D Audio",
            AudioEffect::SpedUp => "Sped Up",
            AudioEffect::BassBoosted => "Bass Boosted",
        }
    }

    pub fn speed(self) -> f32 {
        match self {
            AudioEffect::Normal | AudioEffect::Phonk | AudioEffect::EightD | AudioEffect::BassBoosted => 1.0,
            AudioEffect::Nightcore => 1.25,
            AudioEffect::SlowedReverb => 0.84,
            AudioEffect::SpedUp => 1.22,
        }
    }

    pub fn eq_gains(self) -> [f32; 10] {
        match self {
            AudioEffect::Normal | AudioEffect::SpedUp => [0.0; 10],
            AudioEffect::Nightcore => [-1.0, 0.0, 0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 4.5, 5.0],
            AudioEffect::SlowedReverb => [2.5, 2.0, 1.5, 0.5, 0.0, -0.5, -1.0, -1.5, -2.0, -2.5],
            AudioEffect::Phonk => [8.5, 7.5, 5.0, 1.5, -1.0, 1.5, 3.5, 4.0, 2.5, 1.0],
            AudioEffect::EightD => [1.5, 1.0, 0.5, 0.0, 0.0, 0.5, 1.0, 1.5, 2.0, 1.5],
            AudioEffect::BassBoosted => [10.0, 9.0, 6.5, 2.5, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5],
        }
    }
}

#[derive(Debug, Clone)]
pub struct EqState {
    pub enabled: bool,
    pub mono: bool,
    pub replay_gain: bool,
    pub bands_db: [f32; 10],
    pub preset: EqPreset,
    pub effect: AudioEffect,
    pub reverb_preset: ReverbPreset,
    pub reverb_mix: f32,
    pub karaoke: bool,
    pub generation: u64,
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            enabled: false,
            mono: false,
            replay_gain: false,
            bands_db: [0.0; 10],
            preset: EqPreset::Flat,
            effect: AudioEffect::Normal,
            reverb_preset: ReverbPreset::Off,
            reverb_mix: 0.0,
            karaoke: false,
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

struct ReverbTap {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
}

impl ReverbTap {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
            lp: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let delayed = self.buf[self.idx];
        self.lp = delayed * (1.0 - damp) + self.lp * damp;
        self.buf[self.idx] = (input + self.lp * feedback).clamp(-2.0, 2.0);
        self.idx = (self.idx + 1) % self.buf.len();
        delayed
    }

    #[inline]
    fn process_len(&mut self, input: f32, active_len: usize, feedback: f32, damp: f32) -> f32 {
        let len = active_len.clamp(32, self.buf.len());
        if self.idx >= len {
            self.idx = 0;
        }
        let delayed = self.buf[self.idx];
        self.lp = delayed * (1.0 - damp) + self.lp * damp;
        self.buf[self.idx] = (input + self.lp * feedback).clamp(-2.0, 2.0);
        self.idx += 1;
        if self.idx >= len {
            self.idx = 0;
        }
        delayed
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.lp = 0.0;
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
    replay_gain: bool,
    rg_rms_sq: f32,
    rg_gain: f32,
    effect: AudioEffect,
    reverb_preset: ReverbPreset,
    reverb_mix: f32,
    karaoke: bool,
    karaoke_bass_lp: f32,
    pending_mono: Option<f32>,
    coeffs: [BiquadCoeffs; 10],
    states: Vec<[BiquadState; 10]>,
    reverb_taps: Vec<[ReverbTap; 4]>,
    ambience_taps: Vec<[ReverbTap; 4]>,
    eight_d_phase: f32,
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
        let scale = sample_rate / 44100.0;
        let reverb_taps = (0..channels)
            .map(|c| {
                let offset = c * 37;
                [
                    ReverbTap::new(((1307.0 * scale) as usize) + offset),
                    ReverbTap::new(((1933.0 * scale) as usize) + offset),
                    ReverbTap::new(((2699.0 * scale) as usize) + offset),
                    ReverbTap::new(((3581.0 * scale) as usize) + offset),
                ]
            })
            .collect();
        let ambience_taps = (0..channels)
            .map(|c| {
                let offset = c * 53;
                [
                    ReverbTap::new(((2207.0 * scale) as usize) + offset),
                    ReverbTap::new(((3163.0 * scale) as usize) + offset),
                    ReverbTap::new(((4219.0 * scale) as usize) + offset),
                    ReverbTap::new(((5381.0 * scale) as usize) + offset),
                ]
            })
            .collect();
        let mut src = Self {
            inner,
            shared,
            analyzer,
            tap: SpectrumTap::new(),
            last_gen: u64::MAX,
            enabled: false,
            mono: false,
            replay_gain: false,
            rg_rms_sq: 0.0324,
            rg_gain: 1.0,
            effect: AudioEffect::Normal,
            reverb_preset: ReverbPreset::Off,
            reverb_mix: 0.0,
            karaoke: false,
            karaoke_bass_lp: 0.0,
            pending_mono: None,
            coeffs: [BiquadCoeffs::default(); 10],
            states: vec![[BiquadState::default(); 10]; channels],
            reverb_taps,
            ambience_taps,
            eight_d_phase: 0.0,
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
        self.replay_gain = state.replay_gain;
        self.effect = state.effect;
        if self.reverb_preset != state.reverb_preset {
            for taps in &mut self.ambience_taps {
                for t in taps {
                    t.clear();
                }
            }
        }
        self.reverb_preset = state.reverb_preset;
        self.reverb_mix = state.reverb_mix.clamp(0.0, 0.85);
        self.karaoke = state.karaoke;
        self.enabled = state.enabled && state.bands_db.iter().any(|g| g.abs() >= 0.05);
        for (i, &freq) in EQ_FREQS.iter().enumerate() {
            self.coeffs[i] = BiquadCoeffs::peaking(freq, self.sample_rate, 1.41, state.bands_db[i]);
        }
    }

    #[inline]
    fn apply_ambience_reverb(&mut self, y: f32, ch: usize) -> f32 {
        if self.reverb_preset == ReverbPreset::Off || self.reverb_mix <= 0.005 {
            return y;
        }
        let room = self.reverb_preset.room_size();
        let fb = self.reverb_preset.feedback();
        let damp = self.reverb_preset.damping();
        let scale = (self.sample_rate / 44100.0) * (0.28 + 0.72 * room);
        let off = ch * 41;
        let taps = &mut self.ambience_taps[ch];
        let wet = 0.25
            * (taps[0].process_len(y, ((2111.0 * scale) as usize) + off, fb, damp)
                + taps[1].process_len(y, ((3049.0 * scale) as usize) + off, fb * 0.97, damp + 0.04)
                + taps[2].process_len(y, ((4093.0 * scale) as usize) + off, fb * 0.94, damp + 0.07)
                + taps[3].process_len(y, ((5231.0 * scale) as usize) + off, fb * 0.90, damp + 0.10));
        let mix = self.reverb_mix;
        y * (1.0 - mix * 0.45) + wet * mix
    }

    #[inline]
    fn apply_effect_dsp(&mut self, mut y: f32, ch: usize) -> f32 {
        match self.effect {
            AudioEffect::Phonk => {
                y = (y * 1.45).tanh() / 0.895;
            }
            AudioEffect::SlowedReverb => {
                let taps = &mut self.reverb_taps[ch];
                let wet = 0.25
                    * (taps[0].process(y, 0.72, 0.35)
                        + taps[1].process(y, 0.70, 0.38)
                        + taps[2].process(y, 0.68, 0.42)
                        + taps[3].process(y, 0.65, 0.45));
                y = y * 0.76 + wet * 0.48;
            }
            AudioEffect::EightD => {
                let taps = &mut self.reverb_taps[ch];
                let wet = 0.25
                    * (taps[0].process(y, 0.48, 0.28)
                        + taps[1].process(y, 0.46, 0.30)
                        + taps[2].process(y, 0.44, 0.32)
                        + taps[3].process(y, 0.42, 0.35));
                let ambient = y * 0.88 + wet * 0.22;
                if self.channels >= 2 && ch < 2 {
                    let pan = 0.5 + 0.42 * self.eight_d_phase.cos();
                    let gain = if ch == 0 {
                        (1.0 - pan).sqrt() * 1.25
                    } else {
                        pan.sqrt() * 1.25
                    };
                    y = ambient * gain;
                } else {
                    y = ambient;
                }
                if ch == 0 {
                    self.eight_d_phase += (2.0 * std::f32::consts::PI * 0.16) / self.sample_rate;
                    if self.eight_d_phase > 2.0 * std::f32::consts::PI {
                        self.eight_d_phase -= 2.0 * std::f32::consts::PI;
                    }
                }
            }
            _ => {}
        }
        y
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

        if (self.mono || self.karaoke) && self.channels == 2 && self.sample_idx == 0 {
            let x = match self.inner.next() {
                Some(r) => {
                    if self.karaoke {
                        let mid = (l + r) * 0.5;
                        let side = (l - r) * 0.82;
                        self.karaoke_bass_lp = self.karaoke_bass_lp * 0.965 + mid * 0.035;
                        (side + self.karaoke_bass_lp * 0.65).clamp(-1.0, 1.0)
                    } else {
                        (l + r) * 0.5
                    }
                }
                None => l,
            };
            let mut y = x;
            if self.enabled {
                let ch_states = &mut self.states[0];
                for (band, c) in self.coeffs.iter().enumerate() {
                    y = ch_states[band].process(y, c);
                }
            }
            y = self.apply_ambience_reverb(y, 0);
            let out = if self.enabled || (self.reverb_preset != ReverbPreset::Off && self.reverb_mix > 0.005) {
                let ay = y.abs();
                if ay > 0.85 {
                    y.signum() * (0.85 + 0.15 * ((ay - 0.85) / 0.15).tanh())
                } else {
                    y
                }
                .clamp(-1.0, 1.0)
            } else {
                y
            };
            self.pending_mono = Some(out);
            self.tap.push_sample(out, self.channels as u16, self.sample_rate as u32, &self.analyzer);
            return Some(out);
        }

        let x = l;
        let ch = self.sample_idx;
        self.sample_idx = (self.sample_idx + 1) % self.channels;

        let reverb_active = self.reverb_preset != ReverbPreset::Off && self.reverb_mix > 0.005;
        if !self.enabled && self.effect == AudioEffect::Normal && !self.replay_gain && !reverb_active {
            self.tap.push_sample(x, self.channels as u16, self.sample_rate as u32, &self.analyzer);
            return Some(x);
        }

        let mut y = x;
        if self.enabled {
            let ch_states = &mut self.states[ch];
            for (band, c) in self.coeffs.iter().enumerate() {
                y = ch_states[band].process(y, c);
            }
        }
        y = self.apply_effect_dsp(y, ch);
        y = self.apply_ambience_reverb(y, ch);
        if self.replay_gain {
            let sq = y * y;
            self.rg_rms_sq = self.rg_rms_sq * 0.9995 + sq * 0.0005;
            let rms = self.rg_rms_sq.sqrt().max(0.015);
            let target_gain = (0.18 / rms).clamp(0.55, 1.65);
            self.rg_gain = self.rg_gain * 0.9992 + target_gain * 0.0008;
            y *= self.rg_gain;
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
        for taps in &mut self.reverb_taps {
            for t in taps {
                t.clear();
            }
        }
        for taps in &mut self.ambience_taps {
            for t in taps {
                t.clear();
            }
        }
        self.inner.try_seek(pos)
    }
}
