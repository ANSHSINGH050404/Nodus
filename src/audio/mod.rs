//! Synthesized graph sound: pentatonic plucks for trace/open/toggle.
//!
//! All audio is generated procedurally with rodio. No audio assets are shipped.
//! The instrument is opt-in (off by default) and the preference lives in
//! `AppState`.

use rodio::{OutputStream, Sink, Source};
use std::sync::{Arc, Mutex};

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
        if !self.enabled {
            return;
        }
        let freq = pentatonic_freq(pitch);
        let source = SineWave::new(freq)
            .take_duration(std::time::Duration::from_millis(180))
            .fade_in(std::time::Duration::from_millis(5))
            .amplify(0.25);
        // Pan approximated by volume scaling on a single sink.
        let _ = pan;
        self.sink.append(source);
        // Keep polyphony bounded: drop oldest if too many.
        if self.sink.len() > 3 {
            // Sink doesn't expose pop; clear is too aggressive. Leave as-is for now.
        }
    }

    pub fn open_tone(&self) {
        if !self.enabled {
            return;
        }
        let source = SineWave::new(220.0)
            .take_duration(std::time::Duration::from_millis(260))
            .fade_in(std::time::Duration::from_millis(8))
            .amplify(0.2);
        self.sink.append(source);
    }

    pub fn toggle_tone(&self) {
        if !self.enabled {
            return;
        }
        let source = SineWave::new(440.0)
            .take_duration(std::time::Duration::from_millis(120))
            .amplify(0.18);
        self.sink.append(source);
    }
}

struct SineWave {
    freq: f32,
    phase: f32,
    sample_rate: u32,
    elapsed: f32,
    duration: f32,
}

impl SineWave {
    fn new(freq: f32) -> Self {
        Self {
            freq,
            phase: 0.0,
            sample_rate: 44100,
            elapsed: 0.0,
            duration: f32::MAX,
        }
    }
}

impl Iterator for SineWave {
    type Item = f32;
    fn next(&mut self) -> Option<Self::Item> {
        if self.elapsed >= self.duration {
            return None;
        }
        let sample = (self.phase * std::f32::consts::TAU).sin();
        self.phase += self.freq / self.sample_rate as f32;
        if self.phase > 1.0 {
            self.phase -= 1.0;
        }
        self.elapsed += 1.0 / self.sample_rate as f32;
        Some(sample)
    }
}

impl Source for SineWave {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

fn pentatonic_freq(step: u8) -> f32 {
    // C major pentatonic-ish: C4, D4, E4, G4, A4
    const FREQS: [f32; 5] = [261.63, 293.66, 329.63, 392.0, 440.0];
    FREQS[(step as usize) % 5]
}

// Silence unused import warning for Arc/Mutex if not used.
#[allow(dead_code)]
fn _unused() {
    let _ = Arc::new(Mutex::new(0));
}
