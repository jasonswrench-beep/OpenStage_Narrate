//! Finding mouth clicks (checklist 7b.04).
//!
//! A click or lip smack is a burst a fraction of a millisecond to a few milliseconds long that the sound around it
//! does not predict. Each stretch of the chapter is learned as a linear predictor (Burg's method, as in
//! `repair.rs`) and the predictor's error (the residual) is followed sample by sample. Speech is mostly predicted
//! well, so its residual is small and even; a click stands far out of it.
//!
//! Three things in speech also stand out of the residual, and are told apart from a click:
//!
//! - **The pulses of the voice itself.** Each closing of the vocal folds is a small burst, but they come every
//!   pitch period. A click is the only burst of its size nearby (`ISOLATION`).
//! - **Consonants** (t, k, p, s, ch). Their burst is followed straight away by the noise of the consonant: the
//!   residual just after is much higher than just before (`ONSET_RATIO`). A click returns to the level it
//!   interrupted.
//! - **Anything longer** than a click (`MAX_CLICK_SECONDS`).
//!
//! Each click found is given as a span a little wider than the burst, to be rebuilt from the audio either side
//! (`repair::prepare`). Nothing else is touched, so the consonants around a click keep their edges. The span
//! follows the click's ring past the burst while the ring stands out (`TAIL_RATIO`, `TAIL_PITCH_RATIO`), and is
//! then checked by rebuilding it in a copy and searching again: anything left next to it is taken in (`settle`).
//! Whether a rebuild is clearly cleaner there is judged on the known audio just beside it (`clearer`).
//!
//! The thresholds are working values, measured on generated speech and clicks; checklist 7b.11 tunes them by
//! listening to real narration.

use crate::project::model::Manifest;
use crate::project::timeline;
use crate::render::Renderer;
use crate::repair::burg;
use serde::Serialize;
use std::path::Path;

/// Predictor coefficients: enough to follow a voice's formants, few enough that a click is not learned as sound.
pub const ORDER: usize = 16;
/// The stretch each predictor is learned for (and as much again, half either side, to learn it from).
pub const BLOCK_SECONDS: f64 = 0.02;
/// The residual is measured in pieces this long; the level around a place is the median of the pieces within
/// `AROUND_SECONDS` of it, so a click does not raise the level it is compared with.
pub const PIECE_SECONDS: f64 = 0.005;
pub const AROUND_SECONDS: f64 = 0.025;
/// A burst is a click candidate when its residual is this many times the mean residual around it.
pub const THRESHOLD: f64 = 8.0;
/// The level a burst is compared with is never below this fraction of the audio's own level (−46 dB).
pub const RELATIVE_FLOOR: f64 = 0.005;
/// A burst goes on while its residual keeps rising above this many times the level around it.
pub const BURST: f64 = 4.0;
/// A click's burst is at least this many times any other burst within `AROUND_SECONDS` (the voice's own pulses
/// repeat every pitch period).
pub const ISOLATION: f64 = 2.0;
/// Not a click when the residual just after the burst is this many times the residual just before it (a consonant
/// starting).
pub const ONSET_RATIO: f64 = 3.0;
/// The longest click: lip smacks run to a few milliseconds.
pub const MAX_CLICK_SECONDS: f64 = 0.004;
/// A click's ringing tail is followed while the audio's high frequencies, over a millisecond, are this many times (in power) what they
/// were just before it.
pub const TAIL_RATIO: f64 = 2.0;
/// A rebuild is clearly cleaner when what it takes out is this many times the most it gets wrong nearby (6 dB).
pub const CLEARER: f64 = 2.0;
/// In a voice, a click's tail is followed while the audio differs from itself one period earlier by this many times
/// the most it did over any quarter of a millisecond of the two periods before the click.
pub const TAIL_PITCH_RATIO: f64 = 2.0;
/// The speech a click's loudness is measured against: this far either side of it, the level that a tenth of its
/// 20 ms blocks reach (so the pauses in it do not pull the level down).
pub const SPEECH_SECONDS: f64 = 1.0;
/// The span repaired reaches this far past the burst on each side.
pub const MARGIN_SECONDS: f64 = 0.0005;
/// The chapter is read in pieces this long, so a long chapter needs little memory, each with an overlap at both ends
/// that holds the speech a click near its edge is measured against (`SPEECH_SECONDS` and a little more).
const CHUNK_SECONDS: f64 = 10.0;
const OVERLAP_SECONDS: f64 = SPEECH_SECONDS + 0.1;
/// Below this residual (about −100 dB) the audio is taken as silent and nothing is compared with it.
const FLOOR: f64 = 1e-5;

/// A click found: the span to repair, in frames of the chapter, and how far it stands out.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Click {
    pub from: u64,
    pub to: u64,
    /// The burst's residual over the level around it, in dB: how sure the finder is that it is a click.
    pub strength_db: f64,
    /// How loud the click is against the speech around it (`SPEECH_SECONDS` either side): its burst's peak over the
    /// speech's level there, in dB (negative when under it). What a listener meets, so the list is ranked by it: a
    /// click can stand far out of a near-silent pause and still be very quiet (7b.11).
    pub loudness_db: f64,
    /// Whether rebuilding it is clearly cleaner than leaving it: what the rebuild takes out is at least `CLEARER`
    /// times what a rebuild of the same length gets wrong on the audio just before it. A faint click inside a voice
    /// may not be, and is left for listening.
    pub clear: bool,
}

/// A click's loudness against the speech in words: "27 dB under the speech around it".
pub fn loudness_words(db: f64) -> String {
    let n = db.abs().round();
    if n == 0.0 {
        "as loud as the speech around it".into()
    } else {
        format!("{n:.0} dB {} the speech around it", if db < 0.0 { "under" } else { "over" })
    }
}

/// Finds the clicks in a section's edited audio, as it is heard.
pub fn scan(root: &Path, m: &Manifest, section: &str) -> Result<Vec<Click>, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    in_pieces(timeline::length(&tl.segments), tl.sample_rate, crate::par::threads(), |at, buf| Renderer::new(root, m, tl).render(at, buf))
}

/// The clicks in `total` frames that `read` gives from any place, searched `CHUNK_SECONDS` at a time on several cores
/// (a half-hour chapter takes one core about 20 seconds). Each piece reads `OVERLAP_SECONDS` more at both ends, so
/// where the pieces meet makes no difference, and they come back in order.
fn in_pieces(total: u64, rate: u32, threads: usize, read: impl Fn(u64, &mut [f32]) -> Result<(), String> + Sync) -> Result<Vec<Click>, String> {
    let chunk = (CHUNK_SECONDS * rate as f64) as u64;
    let overlap = (OVERLAP_SECONDS * rate as f64) as u64;
    let starts: Vec<u64> = (0..total).step_by(chunk as usize).collect();
    let pieces = crate::par::map(&starts, threads, |_, &pos| -> Result<Vec<Click>, String> {
        let a = pos.saturating_sub(overlap);
        let end = (pos + chunk).min(total);
        let b = (end + overlap).min(total);
        let mut buf = vec![0f32; (b - a) as usize];
        read(a, &mut buf)?;
        let x: Vec<f64> = buf.iter().map(|&v| v as f64).collect();
        Ok(find(&x, rate, (pos - a) as usize, (end - a) as usize)
            .into_iter()
            .map(|c| {
                let mut c = settle(&x, c, rate);
                c.clear = clearer(&x, c.from as usize, c.to as usize, rate);
                Click { from: c.from + a, to: (c.to + a).min(total), ..c }
            })
            .collect())
    });
    let mut found = Vec::new();
    for p in pieces {
        found.extend(p?);
    }
    Ok(found)
}

/// The samples in a piece of the local level: one figure for whoever makes the pieces and whoever looks them up (rounded
/// two ways, 220 and 221 samples at 44.1 kHz, the two drifted 45 ms apart over ten seconds).
fn piece_len(rate: u32) -> usize {
    ((PIECE_SECONDS * rate as f64) as usize).max(1)
}

/// The clicks in `x` whose burst peaks in `[lo, hi)`, with spans in samples of `x`.
pub fn find(x: &[f64], rate: u32, lo: usize, hi: usize) -> Vec<Click> {
    let n = x.len();
    let ms = |s: f64| ((s * rate as f64).round() as usize).max(1);
    let e = residual(x, rate);
    let level = levels(&e, x, rate);
    let piece = piece_len(rate);
    let around = ms(AROUND_SECONDS);
    let gap = ms(0.0005);
    let edge = ms(0.001);
    let look = ms(0.005);
    let longest = ms(MAX_CLICK_SECONDS);
    let margin = ms(MARGIN_SECONDS);
    let block = ms(0.02);
    let blocks: Vec<f64> = x.chunks(block).map(|b| (b.iter().map(|v| v * v).sum::<f64>() / b.len() as f64).sqrt()).collect();
    let speech_near = |at: usize| {
        let reach = ms(SPEECH_SECONDS) / block;
        let mut v = blocks[(at / block).saturating_sub(reach)..(at / block + reach + 1).min(blocks.len())].to_vec();
        v.sort_by(|a, b| a.total_cmp(b));
        v[(v.len() - 1) * 9 / 10].max(FLOOR)
    };
    let mean = |a: usize, b: usize| if b > a { e[a..b].iter().map(|v| v.abs()).sum::<f64>() / (b - a) as f64 } else { 0.0 };
    let mut out: Vec<Click> = Vec::new();
    // Where the last click found ended: a burst never reaches back into it (a click's later ringing is not another).
    let mut floor = 0;
    let mut i = lo;
    while i < hi.min(n) {
        let scale = level[i / piece].max(FLOOR);
        if e[i].abs() <= THRESHOLD * scale {
            i += 1;
            continue;
        }
        // The burst: on from here while the residual keeps rising above `BURST` times the level within half a
        // millisecond, and back the same way.
        // On very quiet audio the level is tiny, so the burst is also held to a tenth of its own peak.
        let first = e[i..(i + gap).min(n)].iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let low = (BURST * scale).max(0.1 * first);
        let mut end = i;
        let mut k = i;
        while k < n && k <= end + gap {
            if e[k].abs() > low {
                end = k;
            }
            k += 1;
        }
        let mut start = i;
        let mut k = i;
        while k > floor && k + gap >= start {
            k -= 1;
            if e[k].abs() > low {
                start = k;
            }
        }
        i = end + 1;
        if end + 1 - start > longest {
            continue;
        }
        let (peak_at, peak) = (start..=end).map(|k| (k, e[k].abs())).fold((start, 0.0), |b, c| if c.1 > b.1 { c } else { b });
        // Alone: no other burst of half its size within the stretch around it.
        let (a, b) = (peak_at.saturating_sub(around), (peak_at + around).min(n));
        let other = (a..b).filter(|&k| k + edge < start || k > end + edge).map(|k| e[k].abs()).fold(0.0, f64::max);
        if peak < ISOLATION * other {
            continue;
        }
        // Not a consonant starting: the residual returns to the level it interrupted.
        let before = mean(start.saturating_sub(edge + look), start.saturating_sub(edge));
        let after = mean((end + 1 + edge).min(n), (end + 1 + edge + look).min(n));
        if after > ONSET_RATIO * before.max(FLOOR) {
            continue;
        }
        // A click rings on after its start, and a ring is partly predictable, so the burst misses its tail. The span
        // runs on, a millisecond at a time and up to the longest click, while the tail stands out: outside a voice,
        // while the audio's high frequencies stay well above what they were before the click; in a voice, while the
        // audio differs from itself one pitch period earlier well beyond the most it did, over any moment, in
        // the two periods before the click (a click's tail breaks the repetition; a voice's own pulses make that
        // difference swing, and where they do the tail is masked and the span stays the burst).
        let hp = |k: usize| if k >= 1 { x[k] - x[k - 1] } else { 0.0 };
        let energy = |a: usize, b: usize| if b > a { (a..b).map(|k| hp(k) * hp(k)).sum::<f64>() / (b - a) as f64 } else { 0.0 };
        let unlike = |a: usize, b: usize, t: usize| if b > a && a >= t { (a..b).map(|k| (x[k] - x[k - t]).abs()).sum::<f64>() / (b - a) as f64 } else { 0.0 };
        let (before_a, before_b) = (start.saturating_sub(edge + look), start.saturating_sub(edge));
        let pitch = period(x, before_b, rate);
        let mut tail = end;
        // (Over a quarter of a millisecond: a short tail is lost in a longer average.)
        let q = (edge / 4).max(1);
        let swing = pitch.map(|(t, _)| (before_b.saturating_sub(2 * t)..before_b.saturating_sub(q)).step_by((q / 2).max(1)).map(|k| unlike(k, k + q, t)).fold(FLOOR, f64::max));
        let stands_out = |k: usize| match (pitch, swing) {
            (Some((t, _)), Some(most)) => unlike(k, k + q, t) > TAIL_PITCH_RATIO * most,
            _ => energy(k, k + edge) > TAIL_RATIO * energy(before_a, before_b),
        };
        while tail + 1 + edge <= n && tail + 1 - start < longest && stands_out(tail + 1) {
            tail += 1;
        }
        let end = tail;
        i = end + 1;
        floor = i;
        let c = Click { from: start.saturating_sub(margin) as u64, to: (end + 1 + margin).min(n) as u64, strength_db: 20.0 * (peak / scale).log10(), loudness_db: 20.0 * (peak / speech_near(peak_at)).log10(), clear: false };
        // Spans that touch once their margins are added are one repair.
        match out.last_mut() {
            Some(last) if c.from <= last.to => {
                last.to = last.to.max(c.to);
                last.strength_db = last.strength_db.max(c.strength_db);
                last.loudness_db = last.loudness_db.max(c.loudness_db);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Checks a click's span by rebuilding it in a copy and searching the stretch again: what is left next to it (the
/// end of a ring the span did not reach, or a step where it ends) is taken into the span, twice at most and within
/// the longest rebuild.
pub fn settle(x: &[f64], mut c: Click, rate: u32) -> Click {
    let n = x.len();
    let pad = (0.1 * rate as f64) as usize;
    let most = (timeline::MAX_REBUILD_SECONDS * rate as f64) as usize;
    let near = (MAX_CLICK_SECONDS * rate as f64) as usize;
    for _ in 0..2 {
        let (from, to) = (c.from as usize, c.to as usize);
        let ctx = ((crate::repair::CONTEXT_SECONDS * rate as f64) as usize).max(4 * (to - from));
        let Some(fix) = crate::repair::rebuild(&x[from.saturating_sub(ctx)..from], to - from, &x[to..(to + ctx).min(n)], rate) else { break };
        let (w0, w1) = (from.saturating_sub(pad), (to + pad).min(n));
        let mut y = x[w0..w1].to_vec();
        y[from - w0..to - w0].copy_from_slice(&fix);
        let left = find(&y, rate, (from - w0).saturating_sub(near), (to - w0 + near).min(y.len()));
        let Some(l) = left.first() else { break };
        let (a, b) = ((l.from as usize + w0).min(from), (l.to as usize + w0).max(to));
        if b - a > most || (a, b) == (from, to) {
            break;
        }
        c.from = a as u64;
        c.to = b as u64;
    }
    c
}

/// Whether rebuilding `[from, to)` of `x` is clearly cleaner than leaving it: the rebuild's change there against
/// the worst it gets wrong on the same length of known audio near it (a few stretches before and after, each rebuilt
/// from the audio either side of it but never across the click).
pub fn clearer(x: &[f64], from: usize, to: usize, rate: u32) -> bool {
    let n = x.len();
    let gap = to - from;
    let ctx = ((crate::repair::CONTEXT_SECONDS * rate as f64) as usize).max(4 * gap);
    let rms = |d: &mut dyn Iterator<Item = f64>| {
        let (s, k) = d.fold((0.0, 0usize), |(s, k), v| (s + v * v, k + 1));
        (s / k.max(1) as f64).sqrt()
    };
    // `[a, b)` rebuilt from what lies within `[lo, hi)` either side of it.
    let rebuilt = |a: usize, b: usize, lo: usize, hi: usize| crate::repair::rebuild(&x[a.saturating_sub(ctx).max(lo)..a], b - a, &x[b..(b + ctx).min(hi)], rate);
    let Some(fix) = rebuilt(from, to, 0, n) else { return false };
    let change = rms(&mut (from..to).map(|k| x[k] - fix[k - from]));
    let ms = |s: f64| (s * rate as f64) as usize;
    let mut worst: f64 = 0.0;
    for off in [ms(0.001), ms(0.0025), ms(0.004)] {
        // Before the click: up to it. After it: from its end.
        if from >= off + gap + 8 {
            let (a, b) = (from - off - gap, from - off);
            if let Some(t) = rebuilt(a, b, 0, from) {
                worst = worst.max(rms(&mut (a..b).map(|k| x[k] - t[k - a])));
            }
        }
        if to + off + gap + 8 <= n {
            let (a, b) = (to + off, to + off + gap);
            if let Some(t) = rebuilt(a, b, to, n) {
                worst = worst.max(rms(&mut (a..b).map(|k| x[k] - t[k - a])));
            }
        }
    }
    change > CLEARER * worst
}

/// The pitch period of a voice just before `at`, and how alike one period is to the next, when the audio there
/// repeats clearly (normalised correlation of 0.8 or more at a lag of 2.5 to 20 ms); None in noise or silence.
fn period(x: &[f64], at: usize, rate: u32) -> Option<(usize, f64)> {
    let (min, max) = ((0.0025 * rate as f64) as usize, (0.02 * rate as f64) as usize);
    let w = (0.005 * rate as f64) as usize;
    if at < w + max {
        return None;
    }
    let tail = &x[at - w..at];
    let te: f64 = tail.iter().map(|v| v * v).sum();
    let mut best: (f64, Option<usize>) = (0.0, None);
    for lag in min..=max {
        let prev = &x[at - w - lag..at - lag];
        let pe: f64 = prev.iter().map(|v| v * v).sum();
        let c = tail.iter().zip(prev).map(|(a, b)| a * b).sum::<f64>() / (te * pe).sqrt().max(1e-30);
        if c > best.0 {
            best = (c, Some(lag));
        }
    }
    match best {
        (c, Some(lag)) if c >= 0.8 => Some((lag, c)),
        _ => None,
    }
}

/// The predictor's error at every sample: each block's predictor learned from the block and half a block either
/// side.
fn residual(x: &[f64], rate: u32) -> Vec<f64> {
    let n = x.len();
    let block = ((BLOCK_SECONDS * rate as f64) as usize).max(ORDER * 4);
    let mut e = vec![0.0; n];
    let mut s = 0;
    while s < n {
        let t = (s + block).min(n);
        let (a, b) = (s.saturating_sub(block / 2), (t + block / 2).min(n));
        if x[a..b].iter().any(|&v| v != 0.0) {
            let c = burg(&[&x[a..b]], ORDER);
            let p = c.len() - 1;
            for k in s..t {
                e[k] = x[k] + (1..=p.min(k)).map(|j| c[j] * x[k - j]).sum::<f64>();
            }
        }
        s = t;
    }
    e
}

/// The level of the residual around each piece: the median of the pieces' mean residual within `AROUND_SECONDS`,
/// and never below `RELATIVE_FLOOR` of the audio's own level there (a voice is never predicted better than that,
/// however quiet the room).
fn levels(e: &[f64], x: &[f64], rate: u32) -> Vec<f64> {
    let piece = piece_len(rate);
    let mean_abs = |v: &[f64]| -> Vec<f64> { v.chunks(piece).map(|c| c.iter().map(|v| v.abs()).sum::<f64>() / c.len() as f64).collect() };
    let (res, sig) = (mean_abs(e), mean_abs(x));
    let w = ((AROUND_SECONDS / PIECE_SECONDS).round() as usize).max(1);
    let median = |v: &[f64], j: usize| {
        let mut near: Vec<f64> = v[j.saturating_sub(w)..(j + w + 1).min(v.len())].to_vec();
        near.sort_by(|a, b| a.total_cmp(b));
        near[near.len() / 2]
    };
    (0..res.len()).map(|j| median(&res, j).max(RELATIVE_FLOOR * median(&sig, j))).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::project::model::Manifest;

    /// A little generator, the same every run.
    pub struct Noise(u64);
    impl Noise {
        pub fn new(seed: u64) -> Self {
            Noise(seed)
        }
        pub fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as f64 / 2f64.powi(31) - 0.5
        }
    }

    /// Two-pole resonance, as a formant shapes the voice.
    fn resonate(x: &[f64], f: f64, bw: f64, rate: f64) -> Vec<f64> {
        let r = (-std::f64::consts::PI * bw / rate).exp();
        let (a1, a2) = (2.0 * r * (2.0 * std::f64::consts::PI * f / rate).cos(), -r * r);
        let mut y = vec![0.0; x.len()];
        for i in 0..x.len() {
            y[i] = x[i] + a1 * if i > 0 { y[i - 1] } else { 0.0 } + a2 * if i > 1 { y[i - 2] } else { 0.0 };
        }
        y
    }

    /// A vowel made as a voice is: a pulse at each closing of the vocal folds (every pitch period, so its residual
    /// has pulses a detector must not take for clicks), through three formants, with a smooth start and end.
    pub fn vowel(n: usize, rate: f64, f0: f64, peak: f64) -> Vec<f64> {
        let mut src = vec![0.0; n];
        let period = rate / f0;
        let mut t = 0.0;
        let mut k = 0;
        while (t as usize) < n {
            src[t as usize] = 1.0;
            // A little jitter, as a real voice has.
            k += 1;
            t += period * (1.0 + 0.01 * ((k % 5) as f64 - 2.0) / 2.0);
        }
        let mut y = resonate(&resonate(&resonate(&src, 700.0, 90.0, rate), 1220.0, 110.0, rate), 2600.0, 160.0, rate);
        let top = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let ramp = (0.02 * rate) as usize;
        for (i, v) in y.iter_mut().enumerate() {
            let g = (i.min(n - 1 - i) as f64 / ramp as f64).min(1.0);
            *v *= peak / top * 0.5 * (1.0 - (std::f64::consts::PI * g).cos());
        }
        y
    }

    /// A consonant like t or k: a sharp burst, then the noise of its breath straight after, for `ms` milliseconds.
    pub fn stop(n_ms: f64, rate: f64, peak: f64, noise: &mut Noise) -> Vec<f64> {
        let n = (n_ms / 1000.0 * rate) as usize;
        let burst = (0.001 * rate) as usize;
        let mut prev = 0.0;
        (0..n)
            .map(|i| {
                let env = if i < burst { 1.0 } else { 0.35 * (-((i - burst) as f64) / (0.012 * rate)).exp() };
                let w = noise.next();
                let v = (w - prev) * peak * env;
                prev = w;
                v
            })
            .collect()
    }

    /// A consonant like s: high-pitched noise, faded in and out.
    pub fn hiss(n_ms: f64, rate: f64, peak: f64, noise: &mut Noise) -> Vec<f64> {
        let n = (n_ms / 1000.0 * rate) as usize;
        let ramp = (0.02 * rate) as usize;
        let mut prev = 0.0;
        (0..n)
            .map(|i| {
                let g = (i.min(n - 1 - i) as f64 / ramp as f64).min(1.0);
                let w = noise.next();
                let v = (w - prev) * peak * g;
                prev = w;
                v
            })
            .collect()
    }

    /// A mouth click: a ring at `f` Hz dying away over about `ms` milliseconds.
    pub fn click(rate: f64, f: f64, ms: f64, amp: f64) -> Vec<f64> {
        let n = (ms / 1000.0 * rate) as usize;
        let tau = n as f64 / 3.0;
        (0..n).map(|i| amp * (-(i as f64) / tau).exp() * (2.0 * std::f64::consts::PI * f * i as f64 / rate).sin()).collect()
    }

    /// Words, pauses and consonants with room noise under them, as a narrator reads: what it is made of, and where.
    pub struct Read {
        pub clean: Vec<f64>,
        /// Where each consonant is, so a repair can be shown not to touch them.
        pub consonants: Vec<(usize, usize)>,
    }

    pub fn read(rate: f64, seconds: f64) -> Read {
        let n = (seconds * rate) as usize;
        let mut noise = Noise::new(11);
        let mut x: Vec<f64> = (0..n).map(|_| noise.next() * 0.002).collect();
        let mut consonants = Vec::new();
        let mut at = (0.2 * rate) as usize;
        let mut w = 0;
        while at + ((0.6 * rate) as usize) < n {
            // A word: a consonant, then a vowel (a different voice pitch each time); some words end in s.
            let f0 = [110.0, 125.0, 150.0, 190.0, 220.0][w % 5];
            let c = if w % 2 == 0 { stop(40.0, rate, 0.25, &mut noise) } else { hiss(110.0, rate, 0.12, &mut noise) };
            consonants.push((at, at + c.len()));
            for (k, v) in c.iter().enumerate() {
                x[at + k] += v;
            }
            at += c.len();
            let v = vowel((0.25 * rate) as usize, rate, f0, 0.35);
            for (k, s) in v.iter().enumerate() {
                x[at + k] += s;
            }
            at += v.len();
            if w % 3 == 1 {
                let c = hiss(90.0, rate, 0.1, &mut noise);
                consonants.push((at, at + c.len()));
                for (k, v) in c.iter().enumerate() {
                    x[at + k] += v;
                }
                at += c.len();
            }
            at += (0.15 * rate) as usize;
            w += 1;
        }
        Read { clean: x, consonants }
    }

    /// Where the clicks go in `read(rate, 6.0)`, and what they are: in the pauses (lip smacks before a word) and
    /// inside vowels, short and long, strong and faint.
    pub fn clicks(rate: f64) -> Vec<(usize, Vec<f64>)> {
        let at = |s: f64| (s * rate) as usize;
        vec![
            (at(0.12), click(rate, 3000.0, 1.0, 0.03)),
            (at(0.45), click(rate, 5000.0, 0.4, 0.06)),
            (at(0.55), click(rate, 4200.0, 2.0, 0.05)),
            (at(1.15), click(rate, 2500.0, 3.0, 0.02)),
            (at(1.95), click(rate, 4000.0, 1.2, 0.03)),
            (at(1.65), click(rate, 6000.0, 0.5, 0.1)),
            (at(2.32), click(rate, 3500.0, 1.5, 0.04)),
            (at(3.10), click(rate, 4800.0, 0.8, 0.08)),
            (at(4.40), click(rate, 3200.0, 2.5, 0.03)),
        ]
    }

    pub fn with_clicks(clean: &[f64], clicks: &[(usize, Vec<f64>)]) -> Vec<f64> {
        let mut x = clean.to_vec();
        for (at, c) in clicks {
            for (k, v) in c.iter().enumerate() {
                x[at + k] += v;
            }
        }
        x
    }

    #[test]
    fn clicks_are_found_and_speech_is_not() {
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let read = read(r, 6.0);
            // Clean speech, consonants and all: nothing found.
            let none = find(&read.clean, rate, 0, read.clean.len());
            assert!(none.is_empty(), "{rate} Hz: clean speech gave {none:?}");
            let placed = clicks(r);
            let x = with_clicks(&read.clean, &placed);
            let found = find(&x, rate, 0, x.len());
            for (at, c) in &placed {
                // Its onset, where it is loudest, at least: inside a voice the span is the burst alone.
                let onset = (c.len() / 3).min((0.0005 * r) as usize);
                let hit = found.iter().find(|f| (f.from as usize) <= at + 2 && (f.to as usize) >= at + onset);
                assert!(hit.is_some(), "{rate} Hz: the click at {at} ({} samples) was not found: {found:?}", c.len());
            }
            assert_eq!(found.len(), placed.len(), "{rate} Hz: only the clicks: {found:?}");
            for f in &found {
                assert!(f.to - f.from <= (r * (MAX_CLICK_SECONDS + 2.0 * MARGIN_SECONDS)) as u64 + 2, "{f:?} is short");
                assert!(!read.consonants.iter().any(|&(a, b)| (f.from as usize) < b && (f.to as usize) > a), "{f:?} touches a consonant");
            }
            // Loudness against the speech follows each click's own size, wherever it sits (in a pause or a word):
            // the loudest made (0.1) is the loudest measured, the quietest (0.02) the quietest.
            let loudness = |s: f64| found.iter().find(|f| (f.from as f64 - s * r).abs() < 0.01 * r).map(|f| f.loudness_db).unwrap();
            let all: Vec<f64> = found.iter().map(|f| f.loudness_db).collect();
            assert_eq!(loudness(1.65), all.iter().cloned().fold(f64::MIN, f64::max), "{rate} Hz: {found:?}");
            assert_eq!(loudness(1.15), all.iter().cloned().fold(f64::MAX, f64::min), "{rate} Hz: {found:?}");
        }
    }

    #[test]
    fn where_the_pieces_meet_makes_no_difference() {
        // A click just past the ten-second seam whose only speech nearby is before the seam, and one just before it whose
        // only speech is after: each is measured against that speech, not against the bit of pause its piece has.
        for rate in [44100u32, 48000] {
            for (click, speech) in [(10.15, 8.1), (9.85, 10.3)] {
                let r = rate as f64;
                let mut noise = Noise::new(11);
                let mut x: Vec<f64> = (0..(13.0 * r) as usize).map(|_| noise.next() * 1e-4).collect();
                for (i, v) in vowel((1.5 * r) as usize, r, 120.0, 0.3).into_iter().enumerate() {
                    x[(speech * r) as usize + i] += v;
                }
                x[(click * r) as usize] += 0.02;
                let read = |at: u64, buf: &mut [f32]| {
                    for (i, b) in buf.iter_mut().enumerate() {
                        *b = x[at as usize + i] as f32;
                    }
                    Ok(())
                };
                let near = |found: Vec<Click>| found.into_iter().find(|c| (c.from as f64 / r - click).abs() < 0.01).expect("the click is found");
                let whole = near(find(&x, rate, 0, x.len()));
                assert!(whole.loudness_db < 0.0, "well under the speech: {}", whole.loudness_db);
                let one = in_pieces(x.len() as u64, rate, 1, read).unwrap();
                assert_eq!(one, in_pieces(x.len() as u64, rate, 4, read).unwrap(), "one core or several find the same");
                let one = near(one);
                assert!((one.loudness_db - whole.loudness_db).abs() < 0.1, "{rate}, {click} s: {} in pieces, {} whole", one.loudness_db, whole.loudness_db);
            }
        }
    }

    #[test]
    fn a_click_is_judged_by_the_sound_around_it_however_late_in_a_piece() {
        // A faint click in the quiet 35 ms after a hiss stops, nine seconds in: judged by the hiss, it would be missed.
        // (At 44.1 kHz the level once looked up here was the hiss's, 40 ms earlier.)
        for rate in [44100u32, 48000, 96000] {
            let r = rate as f64;
            let mut noise = Noise::new(5);
            let hiss = (9.0 * r) as usize..(9.3 * r) as usize;
            let mut x: Vec<f64> = (0..(10.0 * r) as usize).map(|i| noise.next() * if hiss.contains(&i) { 0.1 } else { 2e-4 }).collect();
            let at = (9.335 * r) as usize;
            x[at] += 0.01;
            let found = find(&x, rate, 0, x.len());
            assert!(found.iter().any(|c| c.from <= at as u64 && at as u64 <= c.to), "{rate}: {found:?}");
        }
    }

    #[test]
    fn loudness_in_words() {
        assert_eq!(loudness_words(-27.4), "27 dB under the speech around it");
        assert_eq!(loudness_words(3.6), "4 dB over the speech around it");
        assert_eq!(loudness_words(0.2), "as loud as the speech around it");
    }

    #[test]
    fn how_faint_a_click_inside_a_vowel_is_found() {
        // A vowel peaking at 0.35 (about −9 dB) over room noise, a 1.5 ms click at its middle, from loud to faint: the faintest found
        // is the finder's limit inside speech. In a pause it finds far fainter ones (the clicks above at 0.02 and
        // 0.03 against room noise at 0.002).
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            // With the room noise every recording has under it (as in `read`).
            let mut noise = Noise::new(3);
            let v: Vec<f64> = vowel((0.3 * r) as usize, r, 140.0, 0.35).iter().map(|s| s + noise.next() * 0.002).collect();
            let mut faintest = None;
            for amp in [0.1, 0.07, 0.05, 0.04, 0.03, 0.025, 0.02, 0.015, 0.01] {
                let mut x = v.clone();
                for (k, c) in click(r, 4000.0, 1.5, amp).iter().enumerate() {
                    x[(0.15 * r) as usize + k] += c;
                }
                let found = find(&x, rate, 0, x.len());
                assert!(found.len() <= 1, "{rate} Hz, {amp}: {found:?}");
                if found.len() == 1 {
                    faintest = Some(amp);
                } else {
                    break;
                }
            }
            let faintest = faintest.expect("a loud click is found");
            eprintln!("{rate} Hz: inside a vowel peaking at 0.35, clicks down to {faintest} ({:.1} dB under the vowel) are found", 20.0 * (0.35f64 / faintest).log10());
            assert!(faintest <= 0.03, "{rate} Hz: only down to {faintest}");
            // With no noise at all (a gated or very quiet recording), a clear click is still found, and the voice
            // alone gives nothing.
            let quiet = vowel((0.3 * r) as usize, r, 140.0, 0.35);
            assert!(find(&quiet, rate, 0, quiet.len()).is_empty());
            let mut x = quiet.clone();
            for (k, c) in click(r, 4000.0, 1.5, 0.05).iter().enumerate() {
                x[(0.15 * r) as usize + k] += c;
            }
            assert_eq!(find(&x, rate, 0, x.len()).len(), 1, "{rate} Hz: a click in a noiseless vowel");
        }
    }

    #[test]
    fn each_click_is_repaired_as_its_own_edit_and_taken_back_on_its_own() {
        use crate::project::model::{Source, TakeKind};
        use crate::project::timeline::{apply_edit, Edit};
        let dir = crate::testdir::TestDir::new("declick");
        let rate = 48000u32;
        let r = rate as f64;
        let read = read(r, 6.0);
        let mut placed = clicks(r);
        placed.sort_by_key(|c| c.0);
        let audio: Vec<f32> = with_clicks(&read.clean, &placed).iter().map(|&v| v as f32).collect();
        std::fs::create_dir_all(dir.path("takes")).unwrap();
        crate::wav::write_all(&dir.path("takes/t-1.wav"), crate::wav::WavFormat::pcm(rate, 1, 24), &audio).unwrap();
        let mut m = crate::project::timeline::tests::manifest_with(&[("t-1", TakeKind::Reading, audio.len() as u64)]);
        m.takes[0].sample_rate = rate;
        crate::project::timeline::create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let root = dir.path("");
        let render = |m: &Manifest| {
            let mut out = vec![0f32; audio.len()];
            Renderer::new(&root, m, m.timeline("s-1").unwrap()).render(0, &mut out).unwrap();
            out
        };
        let before = render(&m);
        // Read in pieces, as a long chapter is: the same clicks as reading it whole.
        let found = scan(&root, &m, "s-1").unwrap();
        assert_eq!(found.len(), placed.len(), "{found:?}");
        // Each kept as its own rebuild.
        for (k, c) in found.iter().enumerate() {
            let p = crate::repair::prepare(&root, &m, "s-1", c.from, c.to).unwrap();
            let file = p.write(&root).unwrap();
            crate::project::ops::apply(&mut m, &p.op(file, "2026-12-19T00:00:00Z")).unwrap();
            assert_eq!(m.timeline("s-1").unwrap().undo.len(), k + 1);
        }
        let after = render(&m);
        let rms = |x: &[f64]| (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
        for ((at, c), f) in placed.iter().zip(&found) {
            let range = *at..at + c.len();
            let was = rms(&range.clone().map(|i| before[i] as f64 - read.clean[i]).collect::<Vec<_>>());
            let now = rms(&range.clone().map(|i| after[i] as f64 - read.clean[i]).collect::<Vec<_>>());
            let db = 20.0 * (was / now).log10();
            let span = f.from as usize..f.to as usize;
            let sig = rms(&span.clone().map(|i| read.clean[i]).collect::<Vec<_>>());
            let err = rms(&span.clone().map(|i| after[i] as f64 - read.clean[i]).collect::<Vec<_>>());
            let click_rms = rms(&span.clone().map(|i| before[i] as f64 - read.clean[i]).collect::<Vec<_>>());
            eprintln!("click at {at} ({} samples), repaired {}..{}: {db:.1} dB less of it; over the span: sound {sig:.4}, click {click_rms:.4}, error now {err:.4}; clearly cleaner: {}", c.len(), f.from, f.to, f.clear);
            // Measured: 15.6 to 29.1 dB for the clicks in pauses, all judged clearly cleaner; the four inside vowels
            // went from 21.3 dB better to 2.6 dB worse, and none was judged clearly cleaner.
            assert!(!f.clear || db > 10.0, "the click at {at}, judged clearly cleaner, is only {db:.1} dB less");
        }
        // Nothing outside the repairs changed, the consonants included.
        let inside = |i: usize| found.iter().any(|f| (f.from as usize..f.to as usize).contains(&i));
        let changed = (0..audio.len()).filter(|&i| !inside(i) && before[i] != after[i]).count();
        assert_eq!(changed, 0, "samples changed outside the repairs");
        assert!(read.consonants.iter().all(|&(a, b)| (a..b).all(|i| before[i] == after[i])), "a consonant changed");
        // Searched again: nothing where a clearly cleaner repair was made (a weaker one inside a vowel may still
        // leave something to find, which is why those are left for listening).
        let clear: Vec<&Click> = found.iter().filter(|f| f.clear).collect();
        assert!(clear.len() >= 5, "the clicks in pauses are clearly cleaner rebuilt: {found:?}");
        let overlaps = |a: &Click, b: &Click| a.from < b.to && b.from < a.to;
        let left = scan(&root, &m, "s-1").unwrap();
        eprintln!("found again after repairing: {left:?}");
        assert!(!left.iter().any(|l| clear.iter().any(|c| overlaps(l, c))), "a clear repair is found again: {left:?}");
        // An edit after them, then one repair taken back on its own (not the latest): its click returns, the
        // others stay repaired, and the later edit stays.
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: 4800, gain_db: -1.0 }).unwrap();
        let third = clear[2];
        let tl = m.timeline("s-1").unwrap();
        let starts = crate::project::timeline::starts(&tl.segments);
        let seg = tl
            .segments
            .iter()
            .zip(&starts)
            .find(|(s, &st)| matches!(&s.source, Source::Take { take, .. } if m.takes.iter().any(|t| &t.id == take && t.kind == TakeKind::Repair)) && st == third.from)
            .map(|(s, _)| s.id.clone())
            .unwrap();
        apply_edit(&mut m, "s-1", &Edit::UndoRebuild { segment: seg.clone() }).unwrap();
        assert!(m.timeline("s-1").unwrap().undo.last().unwrap().label.starts_with("Take back the rebuild of "));
        let back = render(&m);
        assert!((third.from as usize..third.to as usize).all(|i| back[i] == before[i]), "the click is back exactly as it was");
        let again = scan(&root, &m, "s-1").unwrap();
        assert!(again.iter().any(|a| (a.from, a.to) == (third.from, third.to)), "that click is found again: {again:?}");
        assert!(!again.iter().any(|a| clear.iter().any(|c| c.from != third.from && overlaps(a, c))), "the others stay repaired: {again:?}");
        let g = 10f32.powf(-1.0 / 20.0);
        // (Short of its end, where its join blends the two gains.)
        assert!((0..4600).all(|i| (back[i] - after[i] * g).abs() < 1e-6), "the later gain stays");
        // A piece that is not rebuilt audio is refused.
        let plain = m.timeline("s-1").unwrap().segments[0].id.clone();
        assert!(apply_edit(&mut m, "s-1", &Edit::UndoRebuild { segment: plain }).is_err());
    }

    #[test]
    fn a_long_burst_is_not_a_click() {
        let rate = 48000.0;
        let mut x = read(rate, 2.0).clean;
        // 8 ms of crackle in a pause: too long for a click (a job for the room-tone repair).
        let mut noise = Noise::new(5);
        for k in 0..384 {
            x[(0.6 * rate) as usize + k] += noise.next() * 0.2;
        }
        assert!(find(&x, 48000, 0, x.len()).iter().all(|f| f.from > (0.62 * rate) as u64 || f.to < (0.6 * rate) as u64));
    }
}
