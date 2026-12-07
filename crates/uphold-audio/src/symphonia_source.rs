use rodio::source::SeekError;
use rodio::Source;
use std::fs::File;
use std::path::Path;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    channels: u16,
    sample_rate: u32,
    total_duration: Option<Duration>,
    samples: Vec<f32>,
    sample_idx: usize,
}

impl SymphoniaSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("Could not open {:?}: {}", path, e))?;
        let ext = path.extension().and_then(|e| e.to_str());
        Self::open_stream(Box::new(file), ext)
    }

    pub fn open_stream(source: Box<dyn MediaSource>, ext_hint: Option<&str>) -> Result<Self, String> {
        let mss = MediaSourceStream::new(source, Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = ext_hint {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("Could not probe audio stream: {}", e))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| "No supported audio track found".to_string())?;

        let track_id = track.id;
        let channels = track.codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
        let sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
        let total_duration = track
            .codec_params
            .time_base
            .zip(track.codec_params.n_frames)
            .map(|(tb, frames)| {
                let t = tb.calc_time(frames);
                Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
            });

        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| format!("Could not create decoder: {}", e))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            channels,
            sample_rate,
            total_duration,
            samples: Vec::new(),
            sample_idx: 0,
        })
    }

    fn decode_next_packet(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    self.channels = spec.channels.count() as u16;
                    self.sample_rate = spec.rate;
                    let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    buf.copy_interleaved_ref(decoded);
                    self.samples.clear();
                    self.samples.extend_from_slice(buf.samples());
                    self.sample_idx = 0;
                    if !self.samples.is_empty() {
                        return true;
                    }
                }
                Err(Error::DecodeError(_)) => continue,
                Err(_) => return false,
            }
        }
    }
}

impl Iterator for SymphoniaSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.sample_idx >= self.samples.len() && !self.decode_next_packet() {
            return None;
        }
        let s = self.samples[self.sample_idx];
        self.sample_idx += 1;
        Some(s)
    }
}

impl Source for SymphoniaSource {
    fn current_frame_len(&self) -> Option<usize> {
        let rem = self.samples.len().saturating_sub(self.sample_idx);
        if rem > 0 {
            Some(rem)
        } else {
            None
        }
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let time = Time::new(pos.as_secs(), pos.subsec_nanos() as f64 / 1_000_000_000.0);
        let track_id = Some(self.track_id);
        self.format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id })
            .or_else(|_| self.format.seek(SeekMode::Coarse, SeekTo::Time { time, track_id }))
            .map_err(|_| SeekError::NotSupported {
                underlying_source: "SymphoniaSource",
            })?;
        self.decoder.reset();
        self.samples.clear();
        self.sample_idx = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_symphonia_m4a_seek() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/audio_cache/test_reflections.m4a");
        if !path.exists() {
            return;
        }
        let mut src = SymphoniaSource::open(&path).expect("open m4a");
        let first = src.next();
        assert!(first.is_some());
        src.try_seek(Duration::from_secs(45)).expect("seek m4a to 45s");
        let after_seek = src.next();
        assert!(after_seek.is_some());
    }
}
