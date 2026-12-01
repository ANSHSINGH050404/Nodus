//! Synthesized graph sound: pentatonic plucks for trace/open/toggle.
//!
//! All audio is generated procedurally with rodio. No audio assets are shipped.
//! The instrument is opt-in (off by default) and the preference lives in
//! `AppState`.

use rodio::{OutputStream, Sink, Source};
use std::time::Duration;

pub struct GraphSound {
    _stream: OutputStream,
    sink: Sink,
    enabled: bool,
}

impl GraphSound {
    pub fn new() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sink = Sink::try_new(&handle).ok()?;
        sink.set_volume(0.35);
        Some(Self {
            _stream: stream,
            sink,
            enabled: false,
        })
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.sink.stop();
        }
    }

    /// Play a short pentatonic pluck. `pitch` is a 0..=4 step into the scale.
    pub fn pluck(&self, pitch: u8, pan: f32) {
        if !self.enabled || self.sink.len() >= 3 {
            return;
        }
        let freq = pentatonic_freq(pitch);
        self.sink
            .append(Pluck::new(freq, pan, 0.22, Duration::from_millis(500)));
    }

    pub fn open_tone(&self) {
        if !self.enabled {
            return;
        }
        self.sink
            .append(Pluck::new(220.0, 0.0, 0.2, Duration::from_millis(600)));
    }

    pub fn toggle_tone(&self) {
        if !self.enabled {
            return;
        }
        self.sink
            .append(Pluck::new(440.0, 0.0, 0.16, Duration::from_millis(360)));
    }
}

struct Pluck {
    freq: f32,
    phase: f64,
    sample_rate: u32,
    frames: u64,
    frame: u64,
    channel: u8,
    pan: f32,
    gain: f32,
}

impl Pluck {
    fn new(freq: f32, pan: f32, gain: f32, duration: Duration) -> Self {
        let sample_rate = 44_100;
        Self {
            freq,
            phase: 0.0,
            sample_rate,
            frames: (duration.as_secs_f64() * sample_rate as f64) as u64,
            frame: 0,
            channel: 0,
            pan: pan.clamp(-1.0, 1.0),
            gain,
        }
    }
}

impl Iterator for Pluck {
    type Item = f32;
    fn next(&mut self) -> Option<Self::Item> {
        if self.frame >= self.frames {
            return None;
        }
        let time = self.frame as f32 / self.sample_rate as f32;
        let attack = (time / 0.008).clamp(0.0, 1.0);
        let decay = (-time * 6.0).exp();
        let fundamental = self.phase.sin() as f32;
        let shimmer = (self.phase * 2.004).sin() as f32 * 0.16;
        let sample = (fundamental + shimmer) * attack * decay * self.gain;
        let pan = (self.pan + 1.0) * 0.5;
        let output = if self.channel == 0 {
            sample * (1.0 - pan).sqrt()
        } else {
            sample * pan.sqrt()
        };
        if self.channel == 1 {
            self.frame += 1;
            self.phase += std::f64::consts::TAU * self.freq as f64 / self.sample_rate as f64;
        }
        self.channel ^= 1;
        Some(output)
    }
}

impl Source for Pluck {
    fn current_frame_len(&self) -> Option<usize> {
        Some((self.frames.saturating_sub(self.frame) as usize) * 2 - self.channel as usize)
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        Some(Duration::from_secs_f64(
            self.frames as f64 / self.sample_rate as f64,
        ))
    }
}

fn pentatonic_freq(step: u8) -> f32 {
    // C major pentatonic-ish: C4, D4, E4, G4, A4
    const FREQS: [f32; 5] = [261.63, 293.66, 329.63, 392.0, 440.0];
    FREQS[(step as usize) % 5]
}

#[cfg(test)]
mod tests {
    use super::Pluck;
    use rodio::Source;
    use std::time::Duration;

    #[test]
    fn pluck_is_finite_stereo_and_respects_pan() {
        let pluck = Pluck::new(440.0, -1.0, 1.0, Duration::from_millis(1));
        assert_eq!(pluck.channels(), 2);
        assert_eq!(pluck.current_frame_len(), Some(88));
        let samples: Vec<_> = pluck.collect();
        assert_eq!(samples.len(), 88);
        assert!(samples.chunks_exact(2).all(|frame| frame[1] == 0.0));
        assert!(samples.chunks_exact(2).any(|frame| frame[0].abs() > 0.01));
    }
}
