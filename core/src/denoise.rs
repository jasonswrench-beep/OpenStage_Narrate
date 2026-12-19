//! Reducing steady room noise (checklist 7b.01): a noise reduction learned from the room tone, and a gentle downward
//! expander for the gaps between phrases. Both are stages of the mastering chain (`mastering.rs`), run before the
//! compressor, so nothing here changes a take: a master is rendered from the untouched edit.
//!
//! The noise reduction works on short overlapping frames (about 43 ms, three quarters overlapping, Hann windows).
//! The room tone gives each frequency band's noise power. In every frame each band is turned down by a Wiener gain
//! from its signal-to-noise ratio, smoothed from frame to frame (Ephraim and Malah's decision-directed estimate,
//! which keeps the leftover noise from warbling), and never by more than the preset's limit. A band well above the
//! noise is left as it is. The stage delays the audio by about a frame; the chain removes that delay.
//!
//! The limit, the expander's settings and the point at which the voice is said to change are working values, to be
//! tuned by listening (phase 07b evidence).

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::collections::VecDeque;
use std::sync::Arc;

/// The least room tone the noise can be learned from (seconds).
pub const MIN_ROOM_TONE_SECONDS: f64 = 0.5;
/// The most room tone read to learn the noise (seconds); a longer clip adds nothing for steady noise.
pub const MAX_ROOM_TONE_SECONDS: f64 = 30.0;
/// The share of the loudest room-tone frames left out when learning, so a stray sound in the room tone does not
/// count as noise.
const LOUDEST_LEFT_OUT: f64 = 0.1;
/// The frame-to-frame smoothing of the decision-directed estimate.
const SMOOTHING: f64 = 0.98;
/// Frames this far (dB) above the noise count as speech when measuring how much the voice was changed.
const SPEECH_ABOVE_NOISE_DB: f64 = 20.0;

/// The frame length for a rate: a power of two near 43 ms.
pub fn frame_len(rate: u32) -> usize {
    ((rate as f64 * 0.043) as usize).next_power_of_two().max(256)
}

fn hann(n: usize) -> Vec<f64> {
    // Periodic Hann: with a hop of a quarter frame the squares add to exactly 1.5 everywhere.
    (0..n).map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos()).collect()
}

/// The room's steady noise, per frequency band, as the noise reduction sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseProfile {
    pub sample_rate: u32,
    pub frame: usize,
    /// Mean power in each band of a windowed frame (frame / 2 + 1 bands).
    pub power: Vec<f64>,
    /// The room tone's level (dB RMS) over the frames used.
    pub rms_db: f64,
    /// How many frames it was learned from.
    pub frames_used: usize,
}

/// Learns the noise from room tone at `rate` (already through any stage that runs before the noise reduction).
pub fn learn(room_tone: &[f32], rate: u32) -> Result<NoiseProfile, String> {
    let n = frame_len(rate);
    let hop = n / 4;
    let most = (MAX_ROOM_TONE_SECONDS * rate as f64) as usize;
    let x = &room_tone[..room_tone.len().min(most)];
    if (x.len() as f64) < MIN_ROOM_TONE_SECONDS * rate as f64 || x.len() < n {
        return Err(format!("the room tone is too short to learn the noise from (at least {MIN_ROOM_TONE_SECONDS} seconds)"));
    }
    let w = hann(n);
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut input = vec![0f64; n];
    let mut spec = fft.make_output_vec();
    let mut frames: Vec<(f64, Vec<f64>, f64)> = Vec::new();
    let mut at = 0;
    while at + n <= x.len() {
        let mut ss = 0.0;
        for k in 0..n {
            let v = x[at + k] as f64;
            ss += v * v;
            input[k] = v * w[k];
        }
        fft.process(&mut input, &mut spec).map_err(|e| e.to_string())?;
        let p: Vec<f64> = spec.iter().map(|c| c.norm_sqr()).collect();
        frames.push((p.iter().sum(), p, ss / n as f64));
        at += hop;
    }
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    let keep = ((frames.len() as f64 * (1.0 - LOUDEST_LEFT_OUT)).ceil() as usize).clamp(1, frames.len());
    let frames = &frames[..keep];
    let bins = n / 2 + 1;
    let mut power = vec![0f64; bins];
    let mut ms = 0.0;
    for (_, p, m) in frames {
        for (a, b) in power.iter_mut().zip(p) {
            *a += b;
        }
        ms += m;
    }
    power.iter_mut().for_each(|p| *p = (*p / keep as f64).max(1e-30));
    let rms_db = 10.0 * (ms / keep as f64).max(1e-20).log10();
    if rms_db < -140.0 {
        return Err("the room tone is digital silence, so there is no noise to learn".into());
    }
    Ok(NoiseProfile { sample_rate: rate, frame: n, power, rms_db, frames_used: keep })
}

/// How much the noise reduction changed the voice: the change in level (dB, 0 or below) of the frames well above
/// the noise, where only the voice is heard.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VoiceChange {
    pub speech_in: f64,
    pub speech_out: f64,
    pub frames: u64,
}

impl VoiceChange {
    pub fn db(&self) -> Option<f64> {
        (self.frames > 0 && self.speech_in > 0.0).then(|| 10.0 * (self.speech_out.max(1e-30) / self.speech_in).log10())
    }
}

/// The noise reduction, run a sample at a time. Its output lags its input by a little under a frame.
pub struct Denoiser {
    n: usize,
    hop: usize,
    window: Vec<f64>,
    noise: Vec<f64>,
    noise_total: f64,
    floor: f64,
    fwd: Arc<dyn RealToComplex<f64>>,
    inv: Arc<dyn ComplexToReal<f64>>,
    /// The last `n` inputs, a ring: `pos` is where the next one goes (and so where the oldest is).
    frame_in: Vec<f64>,
    pos: usize,
    /// Inputs since the last frame.
    fresh: usize,
    /// The overlap-add of processed frames still being added to.
    acc: Vec<f64>,
    /// Outputs ready to hand out.
    ready: VecDeque<f64>,
    /// Leading outputs that belong to the silence put before the start, still to drop.
    drop: usize,
    /// The last frame's gains and powers, for the decision-directed estimate.
    gain: Vec<f64>,
    last_power: Vec<f64>,
    first: bool,
    scratch_in: Vec<f64>,
    spec: Vec<realfft::num_complex::Complex<f64>>,
    scratch_out: Vec<f64>,
    pub voice: VoiceChange,
}

impl Denoiser {
    /// The noise reduction for a learned profile, turning no band down by more than `reduction_db`.
    pub fn new(profile: &NoiseProfile, reduction_db: f64) -> Self {
        let n = profile.frame;
        let mut planner = RealFftPlanner::<f64>::new();
        let fwd = planner.plan_fft_forward(n);
        let inv = planner.plan_fft_inverse(n);
        let spec = fwd.make_output_vec();
        let bins = n / 2 + 1;
        Self {
            n,
            hop: n / 4,
            window: hann(n),
            noise_total: profile.power.iter().sum(),
            noise: profile.power.clone(),
            floor: 10f64.powf(-reduction_db.max(0.0) / 20.0),
            fwd,
            inv,
            frame_in: vec![0.0; n],
            pos: 0,
            // Start as though n - hop zeros came first, so the first real samples are covered by four frames.
            fresh: 0,
            acc: vec![0.0; n],
            ready: VecDeque::with_capacity(n),
            drop: n - n / 4,
            gain: vec![1.0; bins],
            last_power: vec![0.0; bins],
            first: true,
            scratch_in: vec![0.0; n],
            spec,
            scratch_out: vec![0.0; n],
            voice: VoiceChange::default(),
        }
    }

    /// Takes one input; gives the next output once there is one.
    pub fn run(&mut self, x: f64) -> Option<f64> {
        self.frame_in[self.pos] = x;
        self.pos = (self.pos + 1) % self.n;
        self.fresh += 1;
        if self.fresh == self.hop {
            self.fresh = 0;
            self.frame();
        }
        self.ready.pop_front()
    }

    fn frame(&mut self) {
        let n = self.n;
        for k in 0..n {
            self.scratch_in[k] = self.frame_in[(self.pos + k) % n] * self.window[k];
        }
        // The planned sizes always match, so these cannot fail.
        let _ = self.fwd.process(&mut self.scratch_in, &mut self.spec);
        let (mut p_in, mut p_out) = (0.0, 0.0);
        for (b, c) in self.spec.iter_mut().enumerate() {
            let p = c.norm_sqr();
            let nz = self.noise[b];
            let post = p / nz;
            let prior_now = (post - 1.0).max(0.0);
            let prior = if self.first { prior_now } else { SMOOTHING * self.gain[b] * self.gain[b] * self.last_power[b] / nz + (1.0 - SMOOTHING) * prior_now };
            let g = (prior / (1.0 + prior)).max(self.floor).min(1.0);
            self.gain[b] = g;
            self.last_power[b] = p;
            *c *= g;
            p_in += p;
            p_out += p * g * g;
        }
        self.first = false;
        if p_in > self.noise_total * 10f64.powf(SPEECH_ABOVE_NOISE_DB / 10.0) {
            self.voice.speech_in += p_in;
            self.voice.speech_out += p_out;
            self.voice.frames += 1;
        }
        self.spec[0].im = 0.0;
        self.spec[n / 2].im = 0.0;
        let _ = self.inv.process(&mut self.spec, &mut self.scratch_out);
        // Unnormalised inverse (× n); Hann² at a quarter-frame hop adds to 1.5.
        let scale = 1.0 / (n as f64 * 1.5);
        for k in 0..n {
            self.acc[k] += self.scratch_out[k] * self.window[k] * scale;
        }
        // The first hop of the accumulator has had every frame that covers it.
        for k in 0..self.hop {
            if self.drop > 0 {
                self.drop -= 1;
            } else {
                self.ready.push_back(self.acc[k]);
            }
        }
        self.acc.copy_within(self.hop.., 0);
        let len = self.acc.len();
        self.acc[len - self.hop..].fill(0.0);
    }
}

/// A gentle downward expander: below its threshold the signal is turned down by `ratio - 1` dB for each dB under,
/// never by more than its range. It opens quickly at the start of a word and closes slowly after a hold, so word
/// endings and breaths are not chopped.
pub struct Expander {
    threshold_db: f64,
    ratio: f64,
    range_db: f64,
    power: f64,
    reduction: f64,
    detect: f64,
    open: f64,
    close: f64,
    hold: usize,
    held: usize,
}

impl Expander {
    pub fn new(threshold_db: f64, ratio: f64, range_db: f64, release_ms: f64, rate: u32) -> Self {
        let coeff = |ms: f64| (-1.0 / (ms * 0.001 * rate as f64).max(1e-9)).exp();
        Self { threshold_db, ratio, range_db, power: 0.0, reduction: 0.0, detect: coeff(10.0), open: coeff(2.0), close: coeff(release_ms), hold: (0.06 * rate as f64) as usize, held: 0 }
    }

    pub fn run(&mut self, x: f64) -> f64 {
        self.power = self.detect * self.power + (1.0 - self.detect) * x * x;
        let level = 10.0 * self.power.max(1e-20).log10();
        let want = if level < self.threshold_db { ((self.threshold_db - level) * (self.ratio - 1.0)).min(self.range_db) } else { 0.0 };
        if want < self.reduction {
            self.held = self.hold;
            self.reduction = self.open * self.reduction + (1.0 - self.open) * want;
        } else if self.held > 0 {
            self.held -= 1;
        } else {
            self.reduction = self.close * self.reduction + (1.0 - self.close) * want;
        }
        x * 10f64.powf(-self.reduction / 20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44100;

    fn noise(amp: f64, len: usize, seed: u32) -> Vec<f32> {
        let mut s = seed;
        (0..len)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (amp * ((s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0)) as f32
            })
            .collect()
    }

    fn rms_db(x: &[f32]) -> f64 {
        10.0 * (x.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / x.len().max(1) as f64).max(1e-20).log10()
    }

    fn run(d: &mut Denoiser, x: &[f32]) -> Vec<f32> {
        let mut out: Vec<f32> = x.iter().filter_map(|&v| d.run(v as f64)).map(|v| v as f32).collect();
        while out.len() < x.len() {
            if let Some(v) = d.run(0.0) {
                out.push(v as f32);
            }
        }
        out
    }

    #[test]
    fn with_no_reduction_allowed_it_gives_back_the_input_in_time() {
        let rt = noise(0.01, RATE as usize, 7);
        let p = learn(&rt, RATE).unwrap();
        let x: Vec<f32> = (0..RATE as usize).map(|k| (0.3 * (k as f64 * 0.05).sin()) as f32 + rt[k] * 0.5).collect();
        let y = run(&mut Denoiser::new(&p, 0.0), &x);
        assert_eq!(y.len(), x.len());
        let worst = x.iter().zip(&y).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(worst < 1e-6, "differs by {worst}");
    }

    #[test]
    fn steady_noise_is_lowered_by_about_the_limit_and_a_tone_above_it_is_kept() {
        let rt = noise(0.01, RATE as usize * 2, 3);
        let p = learn(&rt, RATE).unwrap();
        assert!((p.rms_db - rms_db(&rt)).abs() < 0.5, "learned {} measured {}", p.rms_db, rms_db(&rt));
        let room = noise(0.01, RATE as usize * 3, 99);
        let mut d = Denoiser::new(&p, 12.0);
        let y = run(&mut d, &room);
        let drop = rms_db(&room[RATE as usize..]) - rms_db(&y[RATE as usize..]);
        assert!(drop > 10.0 && drop < 12.5, "noise lowered by {drop} dB");

        let tone: Vec<f32> = (0..RATE as usize * 2).map(|k| (0.3 * (2.0 * std::f64::consts::PI * 300.0 * k as f64 / RATE as f64).sin()) as f32).collect();
        let mixed: Vec<f32> = tone.iter().zip(noise(0.01, tone.len(), 5)).map(|(a, b)| a + b).collect();
        let mut d = Denoiser::new(&p, 12.0);
        let y = run(&mut d, &mixed);
        let mid = RATE as usize / 2..RATE as usize * 3 / 2;
        let err: Vec<f32> = y[mid.clone()].iter().zip(&tone[mid.clone()]).map(|(a, b)| a - b).collect();
        assert!(rms_db(&err) < rms_db(&noise(0.01, RATE as usize, 1)) - 6.0, "left {} dB of noise", rms_db(&err));
        let change = d.voice.db().unwrap();
        assert!(change > -0.5, "voice changed by {change} dB");
    }

    #[test]
    fn short_or_silent_room_tone_is_refused() {
        assert!(learn(&noise(0.01, RATE as usize / 4, 1), RATE).is_err());
        assert!(learn(&vec![0.0; RATE as usize], RATE).is_err());
    }

    #[test]
    fn the_expander_lowers_only_what_is_under_its_threshold_and_by_no_more_than_its_range() {
        let mut e = Expander::new(-50.0, 2.0, 8.0, 150.0, RATE);
        let quiet: Vec<f64> = noise(0.001, RATE as usize, 2).iter().map(|&v| e.run(v as f64)).collect();
        let tail = &quiet[RATE as usize / 2..];
        let ratio = 10.0 * (tail.iter().map(|v| v * v).sum::<f64>() / noise(0.001, RATE as usize, 2)[RATE as usize / 2..].iter().map(|&v| (v as f64).powi(2)).sum::<f64>()).log10();
        assert!((ratio + 8.0).abs() < 0.3, "lowered by {ratio} dB");
        let mut e = Expander::new(-50.0, 2.0, 8.0, 150.0, RATE);
        let loud: Vec<f64> = (0..RATE as usize).map(|k| 0.3 * (k as f64 * 0.05).sin()).collect();
        let y: Vec<f64> = loud.iter().map(|&v| e.run(v)).collect();
        assert!(loud.iter().zip(&y).skip(2000).all(|(a, b)| (a - b).abs() < 1e-9));
    }
}
