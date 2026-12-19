//! Rebuilding a very short span from the audio either side (checklist 7b.03).
//!
//! A click or a tick a few milliseconds long is replaced by what the audio around it predicts. The audio just before
//! the span is learned as a linear predictor (Burg's method, which stays stable on short stretches) and run forward
//! across the span; the audio just after it is learned backwards and run back across it. The two are blended with a
//! raised cosine, so each end of the span carries on smoothly from the audio beside it. Past a few tens of
//! milliseconds a predictor fades and turns tonal, so the span is limited (`timeline::MAX_REBUILD_SECONDS`).
//!
//! The rebuilt audio is written once into `repairs/` as a repair take: the audio heard before the span, the rebuilt
//! span, and the audio heard after it, rendered from the chapter as it is (gains and crossfades included). The edit
//! then uses only the span, so the takes are never changed, undo brings the old audio back, and the file can be
//! played, measured and drawn like any take.

use crate::project::model::*;
use crate::project::timeline::{self, MAX_REBUILD_SECONDS};
use crate::project::Op;
use crate::render::Renderer;
use std::path::Path;

/// The device name a softened plosive's repair take is entered with, which tells it from a rebuild.
pub const SOFTENED: &str = "A plosive softened";

/// How much audio either side the predictor learns from: at least this, and at least four times the span.
pub const CONTEXT_SECONDS: f64 = 0.06;
/// The most predictor coefficients: enough for the formants of speech at any rate, few enough to learn from the
/// context reliably.
pub const MAX_ORDER: usize = 80;

/// How much lower linear prediction's error on the known audio must be than repeating a period's, for prediction
/// to be used where its guess has faded (more than 3 dB under the audio it guesses): a working value.
pub const PREDICTION_MARGIN: f64 = 4.0;

/// A rebuild worked out and ready to write: the audio for its repair take and where the rebuilt span is in it.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub section: String,
    pub from: u64,
    pub to: u64,
    pub sample_rate: u32,
    /// The timeline's revision the audio was rendered from; the edit is refused if the chapter changed since.
    pub edit_revision: u64,
    /// The context before, the rebuilt span, the context after.
    pub samples: Vec<f32>,
    /// Where the span starts in `samples`.
    pub start: u64,
    /// A plosive softened (checklist 7b.05, `deplosive::prepare`) rather than a span rebuilt.
    pub soften: bool,
}

impl Prepared {
    /// The file's name in the project: by section, place and content, so the same rebuild tried twice is one file.
    pub fn file(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for x in &self.samples {
            for b in x.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
        let kind = if self.soften { "-soft" } else { "" };
        format!("repairs/{}-{}-{}{kind}-{:016x}.wav", self.section, self.from, self.to, h)
    }

    /// Writes the repair take's audio (32-bit float, one channel) unless the same file is already there.
    pub fn write(&self, root: &Path) -> Result<String, String> {
        let file = self.file();
        let path = root.join(&file);
        if path.exists() {
            return Ok(file);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("could not make {}: {e}", parent.display()))?;
        }
        let format = crate::wav::WavFormat { sample_rate: self.sample_rate, channels: 1, bits_per_sample: 32, kind: crate::wav::SampleKind::Float };
        crate::wav::write_all(&path, format, &self.samples).map_err(|e| format!("could not write the repair: {e}"))?;
        Ok(file)
    }

    /// The operation that keeps this repair, once its file is written.
    pub fn op(&self, file: String, at: &str) -> Op {
        let (section, from, to, sample_rate, frames, start, edit_revision, at) =
            (self.section.clone(), self.from, self.to, self.sample_rate, self.samples.len() as u64, self.start, self.edit_revision, at.to_string());
        if self.soften {
            Op::Soften { section, from, to, file, sample_rate, frames, start, edit_revision, at }
        } else {
            Op::Rebuild { section, from, to, file, sample_rate, frames, start, edit_revision, at }
        }
    }
}

/// Works out the rebuild of `[from, to)` in a section's edited audio.
pub fn prepare(root: &Path, m: &Manifest, section: &str, from: u64, to: u64) -> Result<Prepared, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let total = timeline::length(&tl.segments);
    if from >= to || to > total {
        return Err("select the span to rebuild first".into());
    }
    let gap = (to - from) as usize;
    if gap as f64 > MAX_REBUILD_SECONDS * rate as f64 + 0.5 {
        return Err(format!("only a very short span can be rebuilt: up to {} ms; select less, or fill it with room tone", (MAX_REBUILD_SECONDS * 1000.0).round()));
    }
    let want = ((CONTEXT_SECONDS * rate as f64) as u64).max(4 * gap as u64);
    let before = want.min(from);
    let after = want.min(total - to);
    let mut audio = vec![0f32; (before + gap as u64 + after) as usize];
    Renderer::new(root, m, tl).render(from - before, &mut audio)?;
    let left: Vec<f64> = audio[..before as usize].iter().map(|&x| x as f64).collect();
    let right: Vec<f64> = audio[before as usize + gap..].iter().map(|&x| x as f64).collect();
    let span = rebuild(&left, gap, &right, rate).ok_or("there is not enough audio either side of the span to rebuild it from")?;
    for (k, x) in span.into_iter().enumerate() {
        audio[before as usize + k] = x as f32;
    }
    Ok(Prepared { section: section.into(), from, to, sample_rate: rate, edit_revision: tl.revision, samples: audio, start: before, soften: false })
}

/// The predictor order for this much context.
fn order_for(n: usize) -> usize {
    (n / 4).min(MAX_ORDER)
}

/// `gap` samples continuing `left` and leading into `right`. Two ways are tried: linear prediction, which follows
/// the shape of the sound closely for a millisecond or two, and repeating the last period of the sound (its pitch,
/// or the closest match in noise), which keeps a voice's pitch and a noise's level over longer spans. Each is first
/// tried on audio either side that is already known (the end of `left` from before it, the start of `right` from
/// after it), and the one that predicts it better is used. Either side may be short (a chapter's start or end);
/// None when neither has enough to learn from.
pub fn rebuild(left: &[f64], gap: usize, right: &[f64], rate: u32) -> Option<Vec<f64>> {
    let rev: Vec<f64> = right.iter().rev().copied().collect();
    let mut errs = [0.0f64; 2];
    let mut tried = [false; 2];
    // How loud prediction's guess is against the audio it guesses, to tell when it has faded.
    let (mut guessed, mut truth_energy) = (0.0f64, 0.0f64);
    for side in [left, &rev[..]] {
        let v = gap.min(side.len() / 4);
        if v == 0 {
            continue;
        }
        let (past, truth) = side.split_at(side.len() - v);
        for (m, e) in errs.iter_mut().enumerate() {
            if let Some(guess) = predict(past, v, m, rate) {
                *e += guess.iter().zip(truth).map(|(a, b)| (a - b) * (a - b)).sum::<f64>();
                tried[m] = true;
                if m == 0 {
                    guessed += guess.iter().map(|g| g * g).sum::<f64>();
                    truth_energy += truth.iter().map(|t| t * t).sum::<f64>();
                }
            }
        }
    }
    let method = match tried {
        // Prediction fades towards silence where the sound is not predictable (noise), and a quiet guess scores well
        // on squared error, so where it has faded (its guess more than 3 dB under the audio) it must do clearly
        // better to be chosen; otherwise the closer guess is used.
        [true, true] => {
            let margin = if guessed >= 0.5 * truth_energy { 1.0 } else { PREDICTION_MARGIN };
            (errs[0] * margin >= errs[1]) as usize
        }
        [true, false] => 0,
        [false, true] => 1,
        [false, false] => return None,
    };
    let fwd = predict(left, gap, method, rate).or_else(|| predict(left, gap, 1 - method, rate));
    let bwd = predict(&rev, gap, method, rate).or_else(|| predict(&rev, gap, 1 - method, rate)).map(|mut b| {
        b.reverse();
        b
    });
    let mut out = match (fwd, bwd) {
        (Some(f), Some(b)) => blend(&f, &b),
        (Some(f), None) => f,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    meet(&mut out, left, &rev);
    Some(out)
}

/// Makes the rebuilt span meet the audio either side without a step. The sample just past each side is predicted
/// one step on (linear prediction is accurate one sample ahead, whichever way the span was rebuilt), and the span is
/// moved by a smooth correction from the step at its start to the step at its end.
fn meet(out: &mut [f64], left: &[f64], rev: &[f64]) {
    let n = out.len();
    if n == 0 {
        return;
    }
    // The step to take out at one end: what the prediction says against what the span has, less what that prediction
    // typically gets wrong there (twice its one-step error over the side's last stretch), so noise and an irregular
    // voice are left as they are and only a step the audio would not make is taken out.
    let step = |side: &[f64], at: f64| -> f64 {
        let order = order_for(side.len());
        if order < 4 {
            return 0.0;
        }
        let a = burg(&[side], order);
        let p = order;
        let tail = (4 * p).min(side.len() - p);
        let err = ((side.len() - tail)..side.len()).map(|k| side[k] + (1..=p).map(|j| a[j] * side[k - j]).sum::<f64>()).map(|e| e * e).sum::<f64>() / tail.max(1) as f64;
        let d = extrapolate(side, &a, 1)[0] - at;
        d.signum() * (d.abs() - 2.0 * err.sqrt()).max(0.0)
    };
    let a = step(left, out[0]);
    let b = step(rev, out[n - 1]);
    for (k, v) in out.iter_mut().enumerate() {
        let t = if n == 1 { 0.5 } else { 0.5 * (1.0 - (std::f64::consts::PI * k as f64 / (n - 1) as f64).cos()) };
        *v += (1.0 - t) * a + t * b;
    }
}

/// `n` samples carrying on from `past`: by linear prediction (method 0) or by repeating its last period (method 1).
fn predict(past: &[f64], n: usize, method: usize, rate: u32) -> Option<Vec<f64>> {
    if method == 0 {
        let order = order_for(past.len());
        (order >= 4).then(|| extrapolate(past, &burg(&[past], order), n))
    } else {
        periodic(past, n, rate)
    }
}

/// The shortest and longest period looked for: 2.5 ms to 20 ms (a voice from 400 Hz down to 50 Hz).
const MIN_PERIOD_SECONDS: f64 = 0.0025;
const MAX_PERIOD_SECONDS: f64 = 0.02;

/// Repeats the last period of `past`: the lag at which its end best matches what came one lag earlier (by
/// normalised correlation, over a window as long as the span and at least the shortest period).
fn periodic(past: &[f64], n: usize, rate: u32) -> Option<Vec<f64>> {
    let len = past.len();
    let min_lag = (MIN_PERIOD_SECONDS * rate as f64) as usize;
    let w = n.max(min_lag);
    if len < w + min_lag {
        return None;
    }
    let max_lag = ((MAX_PERIOD_SECONDS * rate as f64) as usize).min(len - w);
    let tail = &past[len - w..];
    let te: f64 = tail.iter().map(|x| x * x).sum();
    let mut best = (f64::MIN, 0usize);
    for lag in min_lag.max(1)..=max_lag {
        let prev = &past[len - w - lag..len - lag];
        let pe: f64 = prev.iter().map(|x| x * x).sum();
        let c: f64 = tail.iter().zip(prev).map(|(a, b)| a * b).sum();
        let score = c / (te * pe).sqrt().max(1e-30);
        if score > best.0 {
            best = (score, lag);
        }
    }
    let lag = best.1;
    let mut out: Vec<f64> = Vec::with_capacity(n);
    for k in 0..n {
        let from = k as isize - lag as isize;
        out.push(if from < 0 { past[(len as isize + from) as usize] } else { out[from as usize] });
    }
    Some(out)
}

/// Joins the forward and backward guesses across the span. Where the two agree (the same sound seen from both
/// sides) a straight crossfade keeps its level; where they do not (noise), equal-power weights do. The weights are
/// scaled for how alike the two are, so the span keeps the level either side has.
fn blend(f: &[f64], b: &[f64]) -> Vec<f64> {
    let n = f.len();
    let (ff, bb, fb) = f.iter().zip(b).fold((0.0, 0.0, 0.0), |(x, y, z), (p, q)| (x + p * p, y + q * q, z + p * q));
    let rho = (fb / (ff * bb).sqrt().max(1e-30)).clamp(0.0, 1.0);
    (0..n)
        .map(|k| {
            let t = 0.5 * (1.0 - (std::f64::consts::PI * (k as f64 + 0.5) / n as f64).cos());
            let (wf, wb) = (1.0 - t, t);
            let g = 1.0 / (wf * wf + wb * wb + 2.0 * rho * wf * wb).sqrt();
            g * (wf * f[k] + wb * b[k])
        })
        .collect()
}

/// Linear prediction coefficients by Burg's method, learned from one or more stretches (never across from one to
/// the next): `a[0] = 1` and x[n] ≈ −Σ a[k]·x[n−k].
pub fn burg(parts: &[&[f64]], order: usize) -> Vec<f64> {
    let mut a = vec![1.0];
    let mut f: Vec<Vec<f64>> = parts.iter().map(|x| x.to_vec()).collect();
    let mut b = f.clone();
    let shortest = parts.iter().map(|x| x.len()).min().unwrap_or(0);
    for m in 0..order.min(shortest.saturating_sub(1)) {
        let (mut num, mut den) = (0.0, 0.0);
        for (f, b) in f.iter().zip(&b) {
            for i in (m + 1)..f.len() {
                num += f[i] * b[i - 1];
                den += f[i] * f[i] + b[i - 1] * b[i - 1];
            }
        }
        let k = if den > 1e-30 { -2.0 * num / den } else { 0.0 };
        let mut next = a.clone();
        next.push(0.0);
        for i in 1..=m + 1 {
            next[i] += k * a[m + 1 - i];
        }
        a = next;
        for (f, b) in f.iter_mut().zip(b.iter_mut()) {
            // Going down, so b[i-1] and f[i] are still the previous order's when they are used.
            for i in ((m + 1)..f.len()).rev() {
                let fi = f[i];
                f[i] = fi + k * b[i - 1];
                b[i] = b[i - 1] + k * fi;
            }
        }
    }
    a
}

/// Runs the predictor `a` on past the end of `x` for `n` samples.
fn extrapolate(x: &[f64], a: &[f64], n: usize) -> Vec<f64> {
    let p = a.len() - 1;
    let mut hist: Vec<f64> = x[x.len().saturating_sub(p)..].to_vec();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let k = hist.len();
        let y: f64 = -(1..=p.min(k)).map(|j| a[j] * hist[k - j]).sum::<f64>();
        out.push(y);
        hist.push(y);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::timeline::{apply_edit, Edit};
    use crate::testdir::TestDir;

    fn rms(x: &[f64]) -> f64 {
        (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// A voiced sound: harmonics of a pitch that glides from `f0` by `glide` Hz a second, as a vowel's does, with
    /// a little steady noise under it (a room at about −50 dB).
    fn vowel_gliding(n: usize, rate: f64, f0: f64, glide: f64, noise: f64) -> Vec<f64> {
        let mut seed = 7u64;
        let mut phase = 0.0;
        (0..n)
            .map(|i| {
                let f = f0 + glide * i as f64 / rate;
                phase += 2.0 * std::f64::consts::PI * f / rate;
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let hiss = ((seed >> 33) as f64 / 2f64.powi(31) - 0.5) * noise;
                [(1.0, 0.30), (2.0, 0.20), (3.0, 0.12), (5.0, 0.06), (8.0, 0.03), (13.0, 0.02)].iter().map(|(h, a)| a * (h * phase + h).sin()).sum::<f64>() + hiss
            })
            .collect()
    }

    fn vowel(n: usize, rate: f64) -> Vec<f64> {
        vowel_gliding(n, rate, 140.0, 0.0, 0.006)
    }

    /// How close a rebuilt span is to the clean sound, in dB.
    fn closeness(got: &[f64], clean: &[f64]) -> f64 {
        let err: Vec<f64> = got.iter().zip(clean).map(|(a, b)| a - b).collect();
        20.0 * (rms(clean) / rms(&err)).log10()
    }

    #[test]
    fn a_gap_in_a_voice_is_rebuilt_close_to_what_was_there() {
        let rate = 48000.0;
        let clean = vowel_gliding(48000, rate, 140.0, 0.0, 0.0);
        let steady = vowel(48000, rate);
        // A pitch falling 60 Hz a second, as at the end of a phrase.
        let falling = vowel_gliding(48000, rate, 180.0, -60.0, 0.006);
        let falling_clean = vowel_gliding(48000, rate, 180.0, -60.0, 0.0);
        // From a click's length to the longest allowed. The thresholds leave room under what was measured and
        // still catch a rebuild that has lost the voice (linear prediction alone gave 0 to 10 dB here).
        for ms in [1.0, 2.0, 10.0, 20.0, 30.0] {
            let gap = (ms / 1000.0 * rate) as usize;
            for at in [12000, 20000, 31000] {
                let ctx = ((CONTEXT_SECONDS * rate) as usize).max(4 * gap);
                let got = rebuild(&steady[at - ctx..at], gap, &steady[at + gap..at + gap + ctx], 48000).unwrap();
                let c = closeness(&got, &clean[at..at + gap]);
                assert!(c > 25.0, "{ms} ms at {at}: the steady vowel rebuilt within {c:.1} dB");
                let got = rebuild(&falling[at - ctx..at], gap, &falling[at + gap..at + gap + ctx], 48000).unwrap();
                let c = closeness(&got, &falling_clean[at..at + gap]);
                // Measured: 25 to 37 dB up to 10 ms, 17 to 19 dB at 20 ms, 11.5 to 13.4 dB at 30 ms.
                let want = if ms <= 10.0 { 20.0 } else { 10.0 };
                assert!(c > want, "{ms} ms at {at}: the falling vowel rebuilt within {c:.1} dB");
            }
        }
    }

    #[test]
    fn a_gap_in_room_noise_is_filled_with_noise_at_its_level() {
        let mut seed = 3u64;
        let noise: Vec<f64> = (0..40000)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                ((seed >> 33) as f64 / 2f64.powi(31) - 0.5) * 0.01
            })
            .collect();
        for gap in [96, 960, 2400] {
            let ctx = ((CONTEXT_SECONDS * 48000.0) as usize).max(4 * gap);
            let got = rebuild(&noise[10000 - ctx..10000], gap, &noise[10000 + gap..10000 + gap + ctx], 48000).unwrap();
            let db = 20.0 * (rms(&got) / rms(&noise)).log10();
            assert!(db.abs() < 2.0, "{gap} samples of noise: rebuilt at {db:+.1} dB of the noise around it");
        }
    }

    #[test]
    fn a_click_is_removed_and_the_ends_join_smoothly() {
        let rate = 44100.0;
        let mut x = vowel(20000, rate);
        let clean = x.clone();
        let (at, gap) = (10000, 88); // 2 ms
        for k in 0..gap {
            x[at + k] += if k % 2 == 0 { 0.8 } else { -0.8 };
        }
        let ctx = (CONTEXT_SECONDS * rate) as usize;
        let got = rebuild(&x[at - ctx..at], gap, &x[at + gap..at + gap + ctx], 44100).unwrap();
        let worst = got.iter().zip(&clean[at..at + gap]).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(worst < 0.02, "the click is gone: the rebuilt span is within {worst:.4} of the clean sound");
        // No step at either end: each join moves no more than the sound itself does from one sample to the next.
        let step = clean.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!((got[0] - x[at - 1]).abs() <= step * 1.2 && (x[at + gap] - got[gap - 1]).abs() <= step * 1.2);
    }

    #[test]
    fn at_the_very_start_only_the_audio_after_is_used_and_with_none_it_is_refused() {
        let x = vowel(4000, 48000.0);
        let got = rebuild(&[], 100, &x[100..3000], 48000).unwrap();
        let c = closeness(&got, &x[..100]);
        assert!(c > 20.0, "rebuilt from after alone within {c:.1} dB");
        assert!(rebuild(&[0.1; 3], 100, &[0.1; 3], 48000).is_none());
    }

    #[test]
    fn a_rebuild_is_an_edit_over_a_repair_take_and_undo_brings_the_click_back() {
        let dir = TestDir::new("repair-edit");
        let rate = 48000u32;
        std::fs::create_dir_all(dir.path("takes")).unwrap();
        let mut audio: Vec<f32> = vowel(48000, rate as f64).iter().map(|&v| v as f32).collect();
        let clean = audio.clone();
        for k in 0..96 {
            audio[24000 + k] = if k % 2 == 0 { 0.9 } else { -0.9 };
        }
        crate::wav::write_all(&dir.path("takes/t-1.wav"), crate::wav::WavFormat::pcm(rate, 1, 24), &audio).unwrap();
        let mut m = crate::project::timeline::tests::manifest_with(&[("t-1", TakeKind::Reading, 48000)]);
        m.takes[0].file = "takes/t-1.wav".into();
        m.takes[0].sample_rate = rate;
        crate::project::timeline::create(&mut m, "s-1", &["t-1".into()]).unwrap();
        // A gain on the chapter, which the repair must carry: it is rendered from the chapter as it is heard.
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: 48000, gain_db: -6.0 }).unwrap();
        let root = dir.path("");
        let p = prepare(&root, &m, "s-1", 24000, 24096).unwrap();
        let file = p.write(&root).unwrap();
        assert_eq!(p.write(&root).unwrap(), file, "the same rebuild is the same file, written once");
        // Kept through its operation: the repair take is entered and the edit made together.
        let takes = m.takes.len();
        crate::project::ops::apply(&mut m, &p.op(file.clone(), "2026-12-18T00:00:00Z")).unwrap();
        assert_eq!(m.takes.len(), takes + 1);
        assert_eq!(m.takes.last().unwrap().kind, TakeKind::Repair);
        let tl = m.timeline("s-1").unwrap().clone();
        let mut out = vec![0f32; 48000];
        Renderer::new(&root, &m, &tl).render(0, &mut out).unwrap();
        let g = 10f32.powf(-6.0 / 20.0);
        let worst = (23900..24200).map(|i| (out[i] - clean[i] * g).abs()).fold(0.0, f32::max);
        assert!(worst < 0.02, "the chapter is clean through the repair (worst {worst:.4})");
        assert!(out[..23990].iter().zip(&audio).all(|(a, b)| (a - b * g).abs() < 1e-5), "nothing before the span changed");
        // Undo: the click is back.
        crate::project::timeline::undo(&mut m, "s-1").unwrap();
        let tl = m.timeline("s-1").unwrap().clone();
        Renderer::new(&root, &m, &tl).render(0, &mut out).unwrap();
        assert!((out[24000] - 0.9 * g).abs() < 1e-3);
        // The same repair kept again uses the same take; one worked out before an edit is refused.
        let again = prepare(&root, &m, "s-1", 24000, 24096).unwrap();
        assert_eq!(again.write(&root).unwrap(), file);
        crate::project::ops::apply(&mut m, &again.op(file.clone(), "2026-12-18T00:00:01Z")).unwrap();
        assert_eq!(m.takes.len(), takes + 1);
        crate::project::timeline::undo(&mut m, "s-1").unwrap();
        assert!(crate::project::ops::apply(&mut m, &again.op(file.clone(), "2026-12-18T00:00:02Z")).is_err(), "the chapter changed since");
        // Too long, or not a repair take: refused.
        assert!(prepare(&root, &m, "s-1", 24000, 24000 + 1441).is_err());
        assert!(apply_edit(&mut m, "s-1", &Edit::Rebuild { from: 24000, to: 24096, take: "t-1".into(), start: 0 }).is_err());
    }
}
