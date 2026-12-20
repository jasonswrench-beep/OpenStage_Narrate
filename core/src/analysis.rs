//! One pass over decoded audio that keeps everything the rules need (checklist 1.03), so a two-hour chapter is read
//! once and never held in memory.
//!
//! The measurement convention (decision D4, `measure.rs`): dB relative to full scale, where samples all at ±1.0
//! measure 0 dB; RMS over every sample of every channel; **sample peak** is the largest absolute decoded sample and
//! is what the peak rule uses. **True peak** (4× oversampled) is kept apart: it never fails a file, and over the limit
//! while the samples pass it is a warning (checklist 7b.10). Levels are stored unrounded.
//!
//! Besides the whole-file values it keeps the mean square of every 10 ms window (about 5.8 MB for two hours), from
//! which room tone, noise floor and head and tail spacing are worked out, and any region's RMS can be measured again.

use crate::measure;
use sha2::{Digest, Sha256};

/// The version of the measurement methods. Every report carries it; any change to how a value is measured that could
/// change a result must change this.
/// History: narrate-measure-1 decoded MP3 with Symphonia. narrate-measure-2 (2026-11-27, after the first real
/// narration; docs/phase-02b-real-narration.md) decodes with nanomp3 (minimp3), doubts a spacing edge only for a
/// sound near the reading's level, and measures room tone from the quietest steady stretch.
pub const MEASUREMENT_VERSION: &str = "narrate-measure-2";

/// Window length for the level timeline, in seconds.
pub const WINDOW_SECONDS: f64 = 0.01;

/// A stretch of a file, in seconds from its start.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Region {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

impl Region {
    pub fn new(start_seconds: f64, end_seconds: f64) -> Self {
        Self { start_seconds, end_seconds }
    }
    pub fn seconds(&self) -> f64 {
        self.end_seconds - self.start_seconds
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Analysis {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub duration_seconds: f64,
    pub rms_db: f64,
    pub sample_peak_db: f64,
    /// Where the sample peak first occurs.
    pub sample_peak_seconds: f64,
    /// The peak between samples (approximates ITU-R BS.1770 Annex 2 with a 4× windowed-sinc interpolator). It never
    /// fails a file: a true peak over the limit while the samples pass is a warning (checklist 7b.10).
    pub true_peak_db: f64,
    /// About where the true peak is (within a few samples), for listening.
    pub true_peak_seconds: f64,
    /// Samples at or beyond full scale.
    pub clipped_samples: u64,
    /// SHA-256 of the decoded samples (their 32-bit float bit patterns), to find the same audio in two files.
    pub audio_sha256: String,
    pub window_seconds: f64,
    /// Sum of squares of each 10 ms window, over all its samples.
    #[serde(skip)]
    pub window_sums: Vec<f64>,
    /// Samples (frames × channels) in each full window; the last window may hold fewer.
    #[serde(skip)]
    pub samples_per_window: usize,
    #[serde(skip)]
    pub last_window_samples: usize,
}

impl Analysis {
    pub fn window_count(&self) -> usize {
        self.window_sums.len()
    }

    fn window_samples(&self, i: usize) -> usize {
        if i + 1 == self.window_sums.len() { self.last_window_samples } else { self.samples_per_window }
    }

    /// Level of one window, in dB.
    pub fn window_db(&self, i: usize) -> f64 {
        let n = self.window_samples(i);
        if n == 0 {
            return measure::FLOOR_DB;
        }
        measure::to_db((self.window_sums[i] / n as f64).sqrt())
    }

    /// Mean square over windows `from..to`.
    pub fn span_mean_square(&self, from: usize, to: usize) -> f64 {
        let to = to.min(self.window_sums.len());
        if from >= to {
            return 0.0;
        }
        let sum: f64 = self.window_sums[from..to].iter().sum();
        let n: usize = (from..to).map(|i| self.window_samples(i)).sum();
        if n == 0 { 0.0 } else { sum / n as f64 }
    }

    /// The windows a region covers. Regions are measured to the nearest 10 ms window boundary.
    pub fn region_windows(&self, r: Region) -> (usize, usize) {
        let from = (r.start_seconds / self.window_seconds).round().max(0.0) as usize;
        let to = ((r.end_seconds / self.window_seconds).round().max(0.0) as usize).min(self.window_sums.len());
        (from.min(to), to)
    }

    /// RMS of a region, in dB.
    pub fn region_rms_db(&self, r: Region) -> f64 {
        let (a, b) = self.region_windows(r);
        measure::to_db(self.span_mean_square(a, b).sqrt())
    }

    /// The region windows `from..to` stand for, in seconds.
    pub fn windows_region(&self, from: usize, to: usize) -> Region {
        let end = if to >= self.window_sums.len() { self.duration_seconds } else { to as f64 * self.window_seconds };
        Region::new(from as f64 * self.window_seconds, end)
    }
}

const TP_PHASES: usize = 4;
const TP_TAPS: usize = 24;

/// Polyphase coefficients of a 4× interpolator: a Blackman-windowed sinc with its cut-off at the original Nyquist
/// frequency, each phase normalised to unity gain at DC.
fn true_peak_coefficients() -> [[f64; TP_TAPS]; TP_PHASES] {
    use std::f64::consts::PI;
    let n = TP_PHASES * TP_TAPS;
    let centre = (n as f64 - 1.0) / 2.0;
    let mut h = vec![0.0; n];
    for (i, v) in h.iter_mut().enumerate() {
        let t = (i as f64 - centre) / TP_PHASES as f64;
        let sinc = if t.abs() < 1e-12 { 1.0 } else { (PI * t).sin() / (PI * t) };
        let x = i as f64 / (n as f64 - 1.0);
        let w = 0.42 - 0.5 * (2.0 * PI * x).cos() + 0.08 * (4.0 * PI * x).cos();
        *v = sinc * w;
    }
    let mut c = [[0.0; TP_TAPS]; TP_PHASES];
    for (p, phase) in c.iter_mut().enumerate() {
        for (k, coef) in phase.iter_mut().enumerate() {
            *coef = h[p + TP_PHASES * k];
        }
        let sum: f64 = phase.iter().sum();
        for coef in phase.iter_mut() {
            *coef /= sum;
        }
    }
    c
}

struct TruePeak {
    coef: [[f64; TP_TAPS]; TP_PHASES],
    /// Per channel: the last TP_TAPS samples, newest at `pos`.
    history: Vec<[f64; TP_TAPS]>,
    pos: Vec<usize>,
    peak: f64,
    /// Samples pushed on each channel, and the frame where the highest interpolated value was (allowing for the
    /// filter's delay of half its length).
    pushed: Vec<u64>,
    peak_frame: u64,
}

impl TruePeak {
    fn new(channels: usize) -> Self {
        Self {
            coef: true_peak_coefficients(),
            history: vec![[0.0; TP_TAPS]; channels],
            pos: vec![0; channels],
            peak: 0.0,
            pushed: vec![0; channels],
            peak_frame: 0,
        }
    }
    fn push(&mut self, ch: usize, x: f64) {
        let p = (self.pos[ch] + 1) % TP_TAPS;
        self.pos[ch] = p;
        self.history[ch][p] = x;
        self.pushed[ch] += 1;
        for phase in &self.coef {
            let mut y = 0.0;
            for (k, c) in phase.iter().enumerate() {
                y += c * self.history[ch][(p + TP_TAPS - k) % TP_TAPS];
            }
            if y.abs() > self.peak {
                self.peak = y.abs();
                self.peak_frame = self.pushed[ch].saturating_sub(1 + TP_TAPS as u64 / 2);
            }
        }
    }
    fn finish(&mut self, channels: usize) -> f64 {
        // Flush the filter so the last samples' interpolated values are seen.
        for _ in 0..TP_TAPS {
            for ch in 0..channels {
                self.push(ch, 0.0);
            }
        }
        self.peak
    }
}

/// Feed it interleaved samples in any block sizes, then `finish`.
pub struct Analyzer {
    rate: u32,
    channels: usize,
    samples_per_window: usize,
    sum_sq: f64,
    samples: u64,
    peak: f64,
    peak_sample: u64,
    clipped: u64,
    window_sums: Vec<f64>,
    current_sum: f64,
    current_samples: usize,
    true_peak: TruePeak,
    hasher: Sha256,
}

impl Analyzer {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        let channels = channels.max(1) as usize;
        let frames_per_window = ((sample_rate as f64 * WINDOW_SECONDS).round() as usize).max(1);
        Self {
            rate: sample_rate,
            channels,
            samples_per_window: frames_per_window * channels,
            sum_sq: 0.0,
            samples: 0,
            peak: 0.0,
            peak_sample: 0,
            clipped: 0,
            window_sums: Vec::new(),
            current_sum: 0.0,
            current_samples: 0,
            true_peak: TruePeak::new(channels),
            hasher: Sha256::new(),
        }
    }

    pub fn push(&mut self, interleaved: &[f32]) {
        for &s in interleaved {
            self.hasher.update(s.to_bits().to_le_bytes());
            let x = s as f64;
            let sq = x * x;
            self.sum_sq += sq;
            let a = x.abs();
            if a > self.peak {
                self.peak = a;
                self.peak_sample = self.samples;
            }
            if a >= 1.0 {
                self.clipped += 1;
            }
            self.true_peak.push((self.samples % self.channels as u64) as usize, x);
            self.samples += 1;
            self.current_sum += sq;
            self.current_samples += 1;
            if self.current_samples == self.samples_per_window {
                self.window_sums.push(self.current_sum);
                self.current_sum = 0.0;
                self.current_samples = 0;
            }
        }
    }

    pub fn finish(mut self) -> Analysis {
        let mut last = self.samples_per_window;
        if self.current_samples > 0 {
            self.window_sums.push(self.current_sum);
            last = self.current_samples;
        }
        let frames = self.samples / self.channels as u64;
        let rms = if self.samples == 0 { 0.0 } else { (self.sum_sq / self.samples as f64).sqrt() };
        let between = self.true_peak.finish(self.channels);
        let peak_frame = self.true_peak.peak_frame;
        let sample_frame = self.peak_sample / self.channels as u64;
        let (true_peak, true_peak_frame) = if between > self.peak { (between, peak_frame.min(frames.saturating_sub(1))) } else { (self.peak, sample_frame) };
        Analysis {
            sample_rate: self.rate,
            channels: self.channels as u16,
            frames,
            duration_seconds: frames as f64 / self.rate.max(1) as f64,
            rms_db: measure::to_db(rms),
            sample_peak_db: measure::to_db(self.peak),
            sample_peak_seconds: (self.peak_sample / self.channels as u64) as f64 / self.rate.max(1) as f64,
            true_peak_db: measure::to_db(true_peak),
            true_peak_seconds: true_peak_frame as f64 / self.rate.max(1) as f64,
            clipped_samples: self.clipped,
            audio_sha256: format!("{:x}", self.hasher.finalize()),
            window_seconds: WINDOW_SECONDS,
            window_sums: self.window_sums,
            samples_per_window: self.samples_per_window,
            last_window_samples: last,
        }
    }
}

/// Analyses samples already in memory (tests, short files).
pub fn analyse(samples: &[f32], sample_rate: u32, channels: u16) -> Analysis {
    let mut a = Analyzer::new(sample_rate, channels);
    a.push(samples);
    a.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, SQRT_2};

    fn sine(hz: f64, rms_db: f64, seconds: f64, phase: f64) -> Vec<f32> {
        let a = 10f64.powf(rms_db / 20.0) * SQRT_2;
        (0..(seconds * 44100.0) as usize).map(|i| (a * (2.0 * PI * hz * i as f64 / 44100.0 + phase).sin()) as f32).collect()
    }

    #[test]
    fn whole_file_values_match_the_convention() {
        let a = analyse(&sine(1000.0, -20.0, 2.0, 0.0), 44100, 1);
        assert!((a.rms_db + 20.0).abs() < 1e-5, "{}", a.rms_db);
        assert!((a.sample_peak_db + 16.9897).abs() < 0.001);
        assert_eq!(a.frames, 88200);
        assert_eq!(a.window_count(), 200);
        assert_eq!(a.clipped_samples, 0);
    }

    #[test]
    fn streaming_in_odd_blocks_gives_the_same_result() {
        let s = sine(440.0, -20.0, 1.0, 0.3);
        let whole = analyse(&s, 44100, 1);
        let mut z = Analyzer::new(44100, 1);
        for chunk in s.chunks(777) {
            z.push(chunk);
        }
        let parts = z.finish();
        assert_eq!(whole.rms_db, parts.rms_db);
        assert_eq!(whole.window_sums, parts.window_sums);
        assert_eq!(whole.audio_sha256, parts.audio_sha256);
    }

    #[test]
    fn true_peak_sees_between_samples() {
        // A quarter-rate sine at 45 degrees: every sample is at 0.707 of the waveform's real peak (-3 dB).
        let s = sine(11025.0, -20.0, 1.0, PI / 4.0);
        let a = analyse(&s, 44100, 1);
        let real_peak = -20.0 + 20.0 * SQRT_2.log10();
        assert!((a.sample_peak_db - (real_peak - 3.0103)).abs() < 0.01, "sample peak {}", a.sample_peak_db);
        assert!((a.true_peak_db - real_peak).abs() < 0.2, "true peak {} vs {real_peak}", a.true_peak_db);
    }

    #[test]
    fn region_rms_and_windows() {
        let mut s = vec![0.0f32; 44100];
        s.extend(sine(1000.0, -30.0, 1.0, 0.0));
        let a = analyse(&s, 44100, 1);
        assert_eq!(a.region_rms_db(Region::new(0.0, 1.0)), measure::FLOOR_DB);
        assert!((a.region_rms_db(Region::new(1.0, 2.0)) + 30.0).abs() < 1e-4);
        assert_eq!(a.window_db(50), measure::FLOOR_DB);
        assert!((a.window_db(150) + 30.0).abs() < 0.01);
        assert_eq!(a.windows_region(100, 200), Region::new(1.0, 2.0));
    }
}
