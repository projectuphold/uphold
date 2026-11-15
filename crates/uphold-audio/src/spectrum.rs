use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

const FFT_N: usize = 256;

pub struct SpectrumAnalyzer {
    bands: [AtomicU32; 24],
    peak_env: AtomicU32,
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        Self {
            bands: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            peak_env: AtomicU32::new(0.15_f32.to_bits()),
        }
    }

    pub fn clear(&self) {
        for b in &self.bands {
            b.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
        self.peak_env.store(0.15_f32.to_bits(), Ordering::Relaxed);
    }

    pub fn read_bands(&self) -> [f32; 24] {
        let mut out = [0.0_f32; 24];
        for (i, b) in self.bands.iter().enumerate() {
            out[i] = f32::from_bits(b.load(Ordering::Relaxed));
        }
        out
    }

    pub fn push_window(&self, samples: &[f32; FFT_N], sample_rate: u32) {
        let mut re = [0.0_f32; FFT_N];
        let mut im = [0.0_f32; FFT_N];

        let mut rms_acc = 0.0_f32;
        for i in 0..FFT_N {
            let s = samples[i];
            rms_acc += s * s;
            let w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_N - 1) as f32).cos());
            re[i] = s * w;
        }
        let rms = (rms_acc / FFT_N as f32).sqrt();
        if rms < 0.0005 {
            for b in &self.bands {
                let prev = f32::from_bits(b.load(Ordering::Relaxed));
                b.store((prev * 0.72).to_bits(), Ordering::Relaxed);
            }
            return;
        }

        fft_in_place(&mut re, &mut im);

        let sr = (sample_rate.max(8000)) as f32;
        let bin_hz = sr / FFT_N as f32;
        let max_freq = (sr * 0.42).min(14000.0);
        let min_freq = 45.0_f32;

        let mut env = f32::from_bits(self.peak_env.load(Ordering::Relaxed));
        let mut raw_bands = [0.0_f32; 24];
        let mut frame_max = 0.001_f32;

        for (b_idx, slot) in raw_bands.iter_mut().enumerate() {
            let t0 = b_idx as f32 / 24.0;
            let t1 = (b_idx + 1) as f32 / 24.0;
            let f0 = min_freq * (max_freq / min_freq).powf(t0);
            let f1 = min_freq * (max_freq / min_freq).powf(t1);
            let k0 = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_N / 2 - 1);
            let k1 = ((f1 / bin_hz).ceil() as usize).clamp(k0, FFT_N / 2 - 1);

            let mut sum = 0.0_f32;
            let mut cnt = 0usize;
            for k in k0..=k1 {
                let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / (FFT_N as f32 * 0.25);
                sum += mag;
                cnt += 1;
            }
            let avg_mag = if cnt > 0 { sum / cnt as f32 } else { 0.0 };
            let tilt = 1.0 + (b_idx as f32 / 24.0) * 1.15;
            let val = (avg_mag * tilt).sqrt();
            *slot = val;
            if val > frame_max {
                frame_max = val;
            }
        }

        if frame_max > env {
            env = env * 0.7 + frame_max * 0.3;
        } else {
            env = (env * 0.985).max(0.08);
        }
        self.peak_env.store(env.to_bits(), Ordering::Relaxed);

        let inv_env = 1.0 / env.max(0.08);
        for (i, &val) in raw_bands.iter().enumerate() {
            let norm = (val * inv_env).clamp(0.0, 1.0).powf(0.85);
            let prev = f32::from_bits(self.bands[i].load(Ordering::Relaxed));
            let smoothed = if norm > prev {
                prev * 0.35 + norm * 0.65
            } else {
                prev * 0.78 + norm * 0.22
            };
            self.bands[i].store(smoothed.to_bits(), Ordering::Relaxed);
        }
    }
}

pub struct SpectrumTap {
    buf: [f32; FFT_N],
    pos: usize,
    hop_skip: usize,
    chan_acc: f32,
    chan_idx: u16,
}

impl Default for SpectrumTap {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumTap {
    pub fn new() -> Self {
        Self {
            buf: [0.0; FFT_N],
            pos: 0,
            hop_skip: 0,
            chan_acc: 0.0,
            chan_idx: 0,
        }
    }

    #[inline]
    pub fn push_sample(&mut self, sample: f32, channels: u16, sample_rate: u32, analyzer: &SpectrumAnalyzer) {
        let ch = channels.max(1);
        self.chan_acc += sample;
        self.chan_idx += 1;
        if self.chan_idx < ch {
            return;
        }
        let mono = self.chan_acc / ch as f32;
        self.chan_acc = 0.0;
        self.chan_idx = 0;

        if self.hop_skip > 0 {
            self.hop_skip -= 1;
            return;
        }

        self.buf[self.pos] = mono;
        self.pos += 1;
        if self.pos >= FFT_N {
            analyzer.push_window(&self.buf, sample_rate);
            self.pos = 0;
            self.hop_skip = 512;
        }
    }
}

fn fft_in_place(re: &mut [f32; FFT_N], im: &mut [f32; FFT_N]) {
    let mut j = 0usize;
    for i in 1..FFT_N {
        let mut bit = FFT_N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= FFT_N {
        let half = len >> 1;
        let ang = -2.0 * PI / len as f32;
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        let mut i = 0usize;
        while i < FFT_N {
            let mut wr = 1.0_f32;
            let mut wi = 0.0_f32;
            for k in 0..half {
                let u_r = re[i + k];
                let u_i = im[i + k];
                let v_r = re[i + k + half] * wr - im[i + k + half] * wi;
                let v_i = re[i + k + half] * wi + im[i + k + half] * wr;
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + half] = u_r - v_r;
                im[i + k + half] = u_i - v_i;
                let next_wr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = next_wr;
            }
            i += len;
        }
        len <<= 1;
    }
}
