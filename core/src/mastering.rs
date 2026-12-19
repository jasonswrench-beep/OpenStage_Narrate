//! Reversible mastering (checklist 7.02): the chain a preset describes, run over a chapter's rendered audio as it is
//! written to a master. Nothing is changed in place: the takes and the edit stay as they are, and the unprocessed
//! performance is always one choice away.
//!
//! Stages, in order: hum removal (checklist 7b.07, `hum.rs`: notches at the mains hum found in the room tone, none
//! when none was found), high-pass (a second-order Butterworth), noise reduction learned from the room tone and a gentle
//! downward expander (checklist 7b.01, `denoise.rs`), a few bands of equalisation (checklist 7b.08, `eq.rs`), compression (feed-forward, on the signal's power),
//! de-essing (wideband: turns the voice down briefly while the band above its frequency is loud; with nothing to
//! reduce it passes the signal through exactly), gain, and a lookahead limiter that lets no sample past its ceiling. Every stage can be
//! bypassed for listening. The noise reduction and the limiter delay the audio, and the chain removes those delays,
//! so a processed master lines up sample for sample with the edit.

use crate::denoise::{self, Denoiser, Expander, NoiseProfile};
use crate::eq::{self, Eq};
use crate::hum::{self, Hum, Notches};
use crate::project::model::{Compressor, DeEsser, Limiter, Preset};
use std::collections::VecDeque;

/// A stage, for bypassing while listening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Hum,
    HighPass,
    NoiseReduction,
    Expander,
    Eq,
    Compressor,
    DeEsser,
    Gain,
    Limiter,
}

fn in_range(what: &str, v: f64, lo: f64, hi: f64) -> Result<(), String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{what} must be from {lo} to {hi}"))
    }
}

/// Whether a preset's settings are in range.
pub fn check(p: &Preset) -> Result<(), String> {
    if p.name.trim().is_empty() {
        return Err("a preset needs a name".into());
    }
    if let Some(f) = p.high_pass_hz {
        in_range("the high-pass frequency (Hz)", f, 20.0, 300.0)?;
    }
    if let Some(n) = &p.noise_reduction {
        in_range("the noise reduction's largest reduction (dB)", n.reduction_db, 0.0, 30.0)?;
    }
    if let Some(e) = &p.expander {
        in_range("the expander's opening above the room tone (dB)", e.above_room_tone_db, 0.0, 30.0)?;
        in_range("the expander's ratio", e.ratio, 1.0, 4.0)?;
        in_range("the expander's largest reduction (dB)", e.range_db, 0.0, 20.0)?;
        in_range("the expander's release (ms)", e.release_ms, 20.0, 2000.0)?;
    }
    eq::check(&p.eq)?;
    if let Some(c) = &p.compressor {
        in_range("the compressor's threshold (dB)", c.threshold_db, -60.0, 0.0)?;
        in_range("the compressor's ratio", c.ratio, 1.0, 20.0)?;
        in_range("the compressor's attack (ms)", c.attack_ms, 0.1, 200.0)?;
        in_range("the compressor's release (ms)", c.release_ms, 10.0, 3000.0)?;
        in_range("the compressor's make-up gain (dB)", c.makeup_db, 0.0, 24.0)?;
    }
    if let Some(d) = &p.de_esser {
        in_range("the de-esser's frequency (Hz)", d.frequency_hz, 2000.0, 12000.0)?;
        in_range("the de-esser's threshold (dB)", d.threshold_db, -60.0, 0.0)?;
        in_range("the de-esser's largest reduction (dB)", d.max_reduction_db, 0.0, 24.0)?;
    }
    in_range("the gain (dB)", p.gain_db, -24.0, 24.0)?;
    if let Some(l) = &p.limiter {
        in_range("the limiter's ceiling (dBFS)", l.ceiling_db, -12.0, 0.0)?;
        in_range("the limiter's release (ms)", l.release_ms, 1.0, 1000.0)?;
        in_range("the limiter's lookahead (ms)", l.lookahead_ms, 0.5, 20.0)?;
    }
    Ok(())
}

fn db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}

/// The one-pole smoothing factor for a time constant.
fn coeff(ms: f64, rate: u32) -> f64 {
    (-1.0 / (ms * 0.001 * rate as f64).max(1e-9)).exp()
}

/// A second-order Butterworth high-pass (RBJ's cookbook), transposed direct form II.
#[derive(Clone)]
struct HighPass {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl HighPass {
    fn new(hz: f64, rate: u32) -> Self {
        let w = 2.0 * std::f64::consts::PI * (hz / rate as f64).min(0.49);
        let (s, c) = w.sin_cos();
        let alpha = s / std::f64::consts::SQRT_2; // Q = 1/sqrt(2)
        let a0 = 1.0 + alpha;
        Self { b: [(1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0], a: [-2.0 * c / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

struct Comp {
    s: Compressor,
    power: f64,
    reduction: f64,
    detect: f64,
    attack: f64,
    release: f64,
}

impl Comp {
    fn new(s: &Compressor, rate: u32) -> Self {
        Self { s: s.clone(), power: 0.0, reduction: 0.0, detect: coeff(10.0, rate), attack: coeff(s.attack_ms, rate), release: coeff(s.release_ms, rate) }
    }

    fn run(&mut self, x: f64) -> f64 {
        self.power = self.detect * self.power + (1.0 - self.detect) * x * x;
        let level = 10.0 * self.power.max(1e-20).log10();
        let want = if level > self.s.threshold_db { (level - self.s.threshold_db) * (1.0 - 1.0 / self.s.ratio) } else { 0.0 };
        let k = if want > self.reduction { self.attack } else { self.release };
        self.reduction = k * self.reduction + (1.0 - k) * want;
        x * db(self.s.makeup_db - self.reduction)
    }
}

struct DeEss {
    s: DeEsser,
    band: HighPass,
    power: f64,
    reduction: f64,
    detect: f64,
    attack: f64,
    release: f64,
}

impl DeEss {
    fn new(s: &DeEsser, rate: u32) -> Self {
        Self { s: s.clone(), band: HighPass::new(s.frequency_hz, rate), power: 0.0, reduction: 0.0, detect: coeff(5.0, rate), attack: coeff(1.0, rate), release: coeff(60.0, rate) }
    }

    fn run(&mut self, x: f64) -> f64 {
        let hi = self.band.run(x);
        self.power = self.detect * self.power + (1.0 - self.detect) * hi * hi;
        let level = 10.0 * self.power.max(1e-20).log10();
        let want = if level > self.s.threshold_db { ((level - self.s.threshold_db) * 0.75).min(self.s.max_reduction_db) } else { 0.0 };
        let k = if want > self.reduction { self.attack } else { self.release };
        self.reduction = k * self.reduction + (1.0 - k) * want;
        // Wideband: the whole signal is turned down while the band is loud. (Taking the band off with a filter and
        // turning only it down shifts its phase, so the sum barely gets quieter.) With no reduction, x is unchanged.
        x * db(-self.reduction)
    }
}

/// The lookahead limiter. For each sample the gain that keeps it under the ceiling is worked out; the smallest over
/// the lookahead ahead of each moment is taken, released slowly, and averaged over the lookahead. Every gain in that
/// average is no more than the one the sample needs, so no output sample passes the ceiling, and the gain changes
/// smoothly (no clicks). It delays the audio by the lookahead.
struct Lim {
    ceiling: f64,
    look: usize,
    release: f64,
    /// Inputs waiting to come out.
    delay: VecDeque<f64>,
    /// (input index, gain needed), the window's smallest at the front.
    mins: VecDeque<(u64, f64)>,
    /// The last `look + 1` released gains, and their sum.
    gains: VecDeque<f64>,
    sum: f64,
    released: f64,
    n: u64,
}

impl Lim {
    fn new(s: &Limiter, rate: u32) -> Self {
        let look = ((s.lookahead_ms * 0.001 * rate as f64).round() as usize).max(1);
        Self {
            // A thousandth of a dB under the ceiling, so rounding to the file's bit depth cannot carry a sample over.
            ceiling: db(s.ceiling_db - 0.001),
            look,
            release: coeff(s.release_ms, rate),
            delay: VecDeque::with_capacity(look + 1),
            mins: VecDeque::new(),
            gains: std::iter::repeat(1.0).take(look + 1).collect(),
            sum: (look + 1) as f64,
            released: 1.0,
            n: 0,
        }
    }

    /// Takes one input; gives the output from `look` samples before, once there is one.
    fn run(&mut self, x: f64) -> Option<f64> {
        let need = if x.abs() > self.ceiling { self.ceiling / x.abs() } else { 1.0 };
        let i = self.n;
        self.n += 1;
        while self.mins.back().is_some_and(|&(_, g)| g >= need) {
            self.mins.pop_back();
        }
        self.mins.push_back((i, need));
        self.delay.push_back(x);
        let look = self.look as u64;
        if i < look {
            return None;
        }
        let t = i - look;
        while self.mins.front().is_some_and(|&(j, _)| j < t) {
            self.mins.pop_front();
        }
        let window_min = self.mins.front().map(|&(_, g)| g).unwrap_or(1.0);
        self.released = window_min.min(self.released + (1.0 - self.released) * (1.0 - self.release));
        self.sum += self.released - self.gains.pop_front().unwrap_or(1.0);
        self.gains.push_back(self.released);
        let g = (self.sum / (self.look + 1) as f64).min(1.0);
        let x = self.delay.pop_front().unwrap_or(0.0);
        Some(x * g)
    }
}

/// The room tone as the hum removal, noise reduction and expander see it (checklists 7b.07 and 7b.01).
#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    /// The mains hum found in it, as recorded (checklist 7b.07): found whether or not the preset removes it.
    pub hum: Hum,
    /// The noise, learned after the high-pass.
    pub profile: NoiseProfile,
    /// The room tone's level (dB RMS) as it reaches the expander: after the noise reduction, if the preset has one.
    pub at_expander_db: f64,
}

/// Learns the room from room tone at `rate`, for a preset that removes hum or has a noise reduction or an expander:
/// the hum in it as recorded, then the noise through the stages that run before the noise reduction.
pub fn learn_room(p: &Preset, room_tone: &[f32], rate: u32) -> Result<Room, String> {
    let most = (denoise::MAX_ROOM_TONE_SECONDS * rate as f64) as usize;
    let mut x: Vec<f32> = room_tone[..room_tone.len().min(most)].to_vec();
    let hum = hum::detect(&x, rate);
    if let Some(mut n) = Notches::new(&hum, rate).filter(|_| p.remove_hum) {
        x.iter_mut().for_each(|v| *v = n.run(*v as f64) as f32);
    }
    if let Some(f) = p.high_pass_hz {
        let mut h = HighPass::new(f, rate);
        x.iter_mut().for_each(|v| *v = h.run(*v as f64) as f32);
    }
    // Leave out the filter's first moments, while it settles.
    let settle = (x.len() / 10).min(rate as usize / 10);
    let profile = denoise::learn(&x[settle..], rate)?;
    let at_expander_db = match &p.noise_reduction {
        Some(n) => {
            let mut d = Denoiser::new(&profile, n.reduction_db);
            let mut y: Vec<f64> = x.iter().filter_map(|&v| d.run(v as f64)).collect();
            let skip = (y.len() / 4).min(profile.frame * 2);
            y.drain(..skip);
            10.0 * (y.iter().map(|v| v * v).sum::<f64>() / y.len().max(1) as f64).max(1e-20).log10()
        }
        None => profile.rms_db,
    };
    Ok(Room { hum, profile, at_expander_db })
}

/// A preset's chain, ready to run over one chapter from its start.
pub struct Chain {
    hum: Option<Notches>,
    /// The frequencies the hum is removed at (empty: no hum removal runs).
    hum_hz: Vec<f64>,
    high_pass: Option<HighPass>,
    denoise: Option<Denoiser>,
    /// Samples into and out of the noise reduction, so its delay can be made up at the end.
    denoise_in: u64,
    denoise_out: u64,
    expander: Option<Expander>,
    eq: Option<Eq>,
    comp: Option<Comp>,
    de_ess: Option<DeEss>,
    gain: f64,
    lim: Option<Lim>,
    /// Outputs still owed for the limiter's delay.
    pending: usize,
}

impl Chain {
    /// The chain for a preset (None: no stages), the room it learned (needed by a noise reduction or expander; without
    /// it they do not run) and a chapter's level trim at a rate, with any stages bypassed (for listening). The trim is
    /// applied with the gain stage.
    pub fn new(p: Option<&Preset>, room: Option<&Room>, trim_db: f64, rate: u32, bypass: &[Stage]) -> Self {
        let on = |s: Stage| !bypass.contains(&s);
        let room = room.filter(|r| r.profile.sample_rate == rate);
        let lim = p.and_then(|p| p.limiter.as_ref()).filter(|_| on(Stage::Limiter)).map(|l| Lim::new(l, rate));
        let gain_db = p.map(|p| p.gain_db).unwrap_or(0.0) + trim_db;
        let hum = room.filter(|_| p.is_some_and(|p| p.remove_hum) && on(Stage::Hum)).and_then(|r| Notches::new(&r.hum, rate));
        Self {
            hum_hz: if hum.is_some() { room.map(|r| r.hum.frequencies()).unwrap_or_default() } else { Vec::new() },
            hum,
            high_pass: p.and_then(|p| p.high_pass_hz).filter(|_| on(Stage::HighPass)).map(|f| HighPass::new(f, rate)),
            denoise: p.and_then(|p| p.noise_reduction.as_ref()).filter(|_| on(Stage::NoiseReduction)).zip(room).map(|(n, r)| Denoiser::new(&r.profile, n.reduction_db)),
            denoise_in: 0,
            denoise_out: 0,
            expander: p
                .and_then(|p| p.expander.as_ref())
                .filter(|_| on(Stage::Expander))
                .zip(room)
                .map(|(e, r)| Expander::new(r.at_expander_db + e.above_room_tone_db, e.ratio, e.range_db, e.release_ms, rate)),
            eq: p.filter(|_| on(Stage::Eq)).and_then(|p| Eq::new(&p.eq, rate)),
            comp: p.and_then(|p| p.compressor.as_ref()).filter(|_| on(Stage::Compressor)).map(|c| Comp::new(c, rate)),
            de_ess: p.and_then(|p| p.de_esser.as_ref()).filter(|_| on(Stage::DeEsser)).map(|d| DeEss::new(d, rate)),
            gain: if on(Stage::Gain) { db(gain_db) } else { 1.0 },
            pending: lim.as_ref().map(|l| l.look).unwrap_or(0),
            lim,
        }
    }

    /// Processes the next stretch, appending to `out`. The output lags by the noise reduction's and the limiter's
    /// delays until `finish`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &x in input {
            let mut y = x as f64;
            if let Some(n) = &mut self.hum {
                y = n.run(y);
            }
            if let Some(h) = &mut self.high_pass {
                y = h.run(y);
            }
            self.after_high_pass(y, out);
        }
    }

    /// The frequencies hum is removed at: empty when the preset does not remove hum or none was found.
    pub fn hum_removed_hz(&self) -> &[f64] {
        &self.hum_hz
    }

    /// How much the noise reduction changed the voice so far (dB, 0 or below), if it ran and heard speech.
    pub fn voice_change_db(&self) -> Option<f64> {
        self.denoise.as_ref().and_then(|d| d.voice.db())
    }

    fn after_high_pass(&mut self, mut y: f64, out: &mut Vec<f32>) {
        if let Some(d) = &mut self.denoise {
            self.denoise_in += 1;
            match d.run(y) {
                Some(z) => {
                    self.denoise_out += 1;
                    y = z;
                }
                None => return,
            }
        }
        if let Some(e) = &mut self.expander {
            y = e.run(y);
        }
        if let Some(e) = &mut self.eq {
            y = e.run(y);
        }
        if let Some(c) = &mut self.comp {
            y = c.run(y);
        }
        if let Some(d) = &mut self.de_ess {
            y = d.run(y);
        }
        y *= self.gain;
        match &mut self.lim {
            Some(l) => {
                if let Some(z) = l.run(y) {
                    out.push(z as f32);
                }
            }
            None => out.push(y as f32),
        }
    }

    /// The last outputs, so the total equals the input's length.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        // Silence after the end lets the noise reduction give out what it holds: exactly as many as went in.
        let target = self.denoise_in;
        while self.denoise.is_some() && self.denoise_out < target {
            self.after_high_pass(0.0, out);
        }
        if let Some(l) = &mut self.lim {
            for _ in 0..self.pending {
                if let Some(z) = l.run(0.0) {
                    out.push(z as f32);
                }
            }
        }
        self.pending = 0;
    }
}

/// Runs a whole stretch through a preset (for short stretches: listening, tests).
pub fn apply(p: &Preset, rate: u32, bypass: &[Stage], input: &[f32]) -> Vec<f32> {
    apply_with(Some(p), None, 0.0, rate, bypass, input)
}

/// As `apply`, with the room learned from room tone, a chapter's level trim and possibly no preset (the trim alone).
pub fn apply_with(p: Option<&Preset>, room: Option<&Room>, trim_db: f64, rate: u32, bypass: &[Stage], input: &[f32]) -> Vec<f32> {
    let mut c = Chain::new(p, room, trim_db, rate, bypass);
    let mut out = Vec::with_capacity(input.len());
    c.process(input, &mut out);
    c.finish(&mut out);
    out
}

fn rms_db(x: &[f32]) -> f64 {
    let ms = x.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / x.len().max(1) as f64;
    10.0 * ms.max(1e-20).log10()
}

/// The gain (dB) that brings the processed stretch to the original's level, for a fair A/B comparison: louder
/// usually sounds better, so the two are compared at the same RMS level.
pub fn level_match_db(original: &[f32], processed: &[f32]) -> f64 {
    rms_db(original) - rms_db(processed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44100;

    fn preset() -> Preset {
        Preset { name: "Test".into(), narrator: String::new(), setup: String::new(), high_pass_hz: None, remove_hum: false, noise_reduction: None, expander: None, eq: Vec::new(), compressor: None, de_esser: None, gain_db: 0.0, limiter: None }
    }

    fn tone(hz: f64, amp: f64, secs: f64) -> Vec<f32> {
        (0..(secs * RATE as f64) as usize).map(|k| (amp * (2.0 * std::f64::consts::PI * hz * k as f64 / RATE as f64).sin()) as f32).collect()
    }

    fn peak(x: &[f32]) -> f64 {
        x.iter().fold(0f64, |m, &v| m.max(v.abs() as f64))
    }

    #[test]
    fn the_equalisation_stage_shapes_the_tone_and_bypasses() {
        use crate::project::model::{EqBand, EqShape};
        let mut p = preset();
        p.eq = vec![EqBand { shape: EqShape::Peak, hz: 3000.0, gain_db: 6.0, q: 1.0 }, EqBand { shape: EqShape::LowShelf, hz: 150.0, gain_db: -4.0, q: 1.0 }];
        assert!(check(&p).is_ok());
        let level = |hz: f64, bypass: &[Stage]| {
            let y = apply(&p, RATE, bypass, &tone(hz, 0.1, 1.0));
            rms_db(&y[y.len() / 2..]) - rms_db(&tone(hz, 0.1, 1.0)[y.len() / 2..])
        };
        assert!((level(3000.0, &[]) - 6.0).abs() < 0.1, "{}", level(3000.0, &[]));
        assert!((level(50.0, &[]) + 4.0).abs() < 0.3, "{}", level(50.0, &[]));
        assert!(level(1000.0, &[]).abs() < 1.5);
        let x = tone(3000.0, 0.1, 0.5);
        assert_eq!(apply(&p, RATE, &[Stage::Eq], &x), x, "bypassed, it is not there");
        p.eq[0].gain_db = 20.0;
        assert!(check(&p).unwrap_err().contains("band 1's gain"));
    }

    #[test]
    fn an_empty_preset_and_a_bypassed_chain_change_nothing() {
        let x = tone(440.0, 0.5, 0.5);
        assert_eq!(apply(&preset(), RATE, &[], &x), x);
        let mut p = preset();
        p.gain_db = 6.0;
        p.high_pass_hz = Some(80.0);
        p.limiter = Some(Limiter { ceiling_db: -3.0, release_ms: 100.0, lookahead_ms: 5.0 });
        assert_eq!(apply(&p, RATE, &[Stage::Gain, Stage::HighPass, Stage::Limiter], &x), x);
    }

    #[test]
    fn the_limiter_keeps_every_sample_under_its_ceiling_and_keeps_time() {
        let mut p = preset();
        p.gain_db = 12.0;
        p.limiter = Some(Limiter { ceiling_db: -3.0, release_ms: 80.0, lookahead_ms: 5.0 });
        // Quiet speech-like tone with sudden loud bursts.
        let mut x = tone(220.0, 0.05, 2.0);
        for k in (RATE as usize / 2)..(RATE as usize / 2 + 2000) {
            x[k] *= 15.0;
        }
        x[RATE as usize] = 0.99;
        let y = apply(&p, RATE, &[], &x);
        assert_eq!(y.len(), x.len());
        assert!(peak(&y) <= db(-3.0) + 1e-6, "peak {}", peak(&y));
        // Away from the bursts it is just the gain: lined up with the input, no delay.
        let k = RATE as usize + RATE as usize / 2;
        assert!((y[k] as f64 - x[k] as f64 * db(12.0)).abs() < 1e-4);
    }

    #[test]
    fn high_pass_removes_rumble_and_keeps_speech() {
        let mut p = preset();
        p.high_pass_hz = Some(80.0);
        let low = apply(&p, RATE, &[], &tone(20.0, 0.5, 2.0));
        let mid = apply(&p, RATE, &[], &tone(1000.0, 0.5, 2.0));
        let tail = RATE as usize;
        assert!(peak(&low[tail..]) < 0.05, "20 Hz left at {}", peak(&low[tail..]));
        assert!((peak(&mid[tail..]) - 0.5).abs() < 0.01);
    }

    #[test]
    fn the_compressor_and_de_esser_turn_down_only_what_is_loud() {
        let mut p = preset();
        p.compressor = Some(Compressor { threshold_db: -20.0, ratio: 4.0, attack_ms: 5.0, release_ms: 100.0, makeup_db: 0.0 });
        let loud = apply(&p, RATE, &[], &tone(300.0, 0.7, 1.0));
        let quiet = apply(&p, RATE, &[], &tone(300.0, 0.02, 1.0));
        assert!(peak(&loud[RATE as usize / 2..]) < 0.35);
        assert!((peak(&quiet[RATE as usize / 2..]) - 0.02).abs() < 1e-3);

        let mut p = preset();
        p.de_esser = Some(DeEsser { frequency_hz: 6000.0, threshold_db: -30.0, max_reduction_db: 10.0 });
        let ess = apply(&p, RATE, &[], &tone(8000.0, 0.5, 1.0));
        let vowel = apply(&p, RATE, &[], &tone(300.0, 0.5, 1.0));
        assert!(peak(&ess[RATE as usize / 2..]) < 0.25, "sibilance at {}", peak(&ess[RATE as usize / 2..]));
        assert!((peak(&vowel[RATE as usize / 2..]) - 0.5).abs() < 0.02);
    }

    #[test]
    fn level_matching_and_range_checks() {
        let x = tone(440.0, 0.5, 0.5);
        let y: Vec<f32> = x.iter().map(|v| v * 2.0).collect();
        assert!((level_match_db(&x, &y) + 20.0 * 2f64.log10()).abs() < 1e-6);
        let mut p = preset();
        assert!(check(&p).is_ok());
        p.gain_db = 40.0;
        assert!(check(&p).is_err());
        p.gain_db = 0.0;
        p.name = " ".into();
        assert!(check(&p).is_err());
    }
}
