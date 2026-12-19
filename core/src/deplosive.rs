//! Finding and softening plosives (checklist 7b.05).
//!
//! A p or b sends a puff of breath at the microphone, heard as a thump: a burst of low frequencies, tens of
//! milliseconds long, far louder in the low band than the sound either side of it. The chapter is split into a low
//! band (below `CUTOFF_HZ`, a zero-phase low-pass, so nothing is shifted in time) and the rest, and the low band's
//! level is followed every 2.5 ms. A plosive is a peak of the low band that
//!
//! - rises well over the low band just before it (`RISE`),
//! - is a large part of the sound there (`DOMINANCE`), not the low end of a voice's usual sound,
//! - is short (`timeline::MAX_SOFTEN_SECONDS`), and
//! - stands well over the low band of what comes after it too (`MIN_STRENGTH_DB`), so a deep voice starting a vowel
//!   is not taken for one: its low band carries on into the vowel.
//!
//! Softening turns down only the low band, and only over the burst: the output is the audio less a part of its own
//! low band, brought to the level of the low band either side, with smooth ramps at the span's ends. The rest of
//! the word (the consonant's crisp burst and everything above the cutoff) is the audio as it was, sample for sample
//! up to rounding, and outside the span nothing changes at all. The softened audio is a repair take, like a rebuild
//! (`repair::Prepared`), entered by the `soften` operation and taken back on its own with `undo_rebuild`.
//!
//! The values are working values, measured on generated speech and plosives; checklist 7b.11 tunes them by
//! listening to real narration.

use crate::project::model::Manifest;
use crate::project::timeline::{self, MAX_SOFTEN_SECONDS};
use crate::render::Renderer;
use crate::repair::Prepared;
use serde::Serialize;
use std::path::Path;

/// Where the low band ends: a plosive's thump is mostly below it, and most of a voice above it.
pub const CUTOFF_HZ: f64 = 150.0;
/// How far a plosive's low band rises over the low band just before it: 12 dB.
pub const RISE: f64 = 4.0;
/// How large the low band is against the rest of the sound at a plosive's peak (at least half of it).
pub const DOMINANCE: f64 = 0.5;
/// How far a plosive's low band stands over the low band either side of it, the larger of the two.
pub const MIN_STRENGTH_DB: f64 = 8.0;
/// The most a plosive's low band is turned down.
pub const MAX_CUT_DB: f64 = 40.0;
/// The span reaches this far past where the burst stands out, and the turning down ramps in and out over it.
pub const MARGIN_SECONDS: f64 = 0.005;

/// How often the low band's level is measured, and over how long (a cycle of the cutoff and a little more).
const HOP_SECONDS: f64 = 0.0025;
const WINDOW_SECONDS: f64 = 0.01;
/// The low band just before a burst (from 80 to 20 ms before its peak) and after it (from 60 to 260 ms after its
/// peak, by when the burst has died away and the word goes on) is what it is measured against.
const BEFORE: (f64, f64) = (0.08, 0.02);
const AFTER: (f64, f64) = (0.06, 0.26);
/// A peak is the highest low band within this much either side.
const PEAK_SECONDS: f64 = 0.04;
/// The burst's extent: where the low band is within 18 dB of its peak, over twice the level before it, and (after
/// the peak) over one and a half times the level after it.
const EXTENT: f64 = 0.125;
/// The quietest low band counted as sound (−80 dBFS).
const FLOOR: f64 = 1e-4;
const CHUNK_SECONDS: f64 = 10.0;
const OVERLAP_SECONDS: f64 = 0.5;
/// How much audio either side a softening is worked out with: enough for the finder to look at the result.
const CONTEXT_SECONDS: f64 = 0.35;

/// A plosive found: the span to soften, in frames of the section's edited audio; how far its low band stands over
/// the low band around it; and how far softening turns it down.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plosive {
    pub from: u64,
    pub to: u64,
    pub strength_db: f64,
    pub cut_db: f64,
}

/// Searches a section's edited audio for plosives, a stretch at a time.
pub fn scan(root: &Path, m: &Manifest, section: &str) -> Result<Vec<Plosive>, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let total = timeline::length(&tl.segments);
    let chunk = (CHUNK_SECONDS * rate as f64) as u64;
    let overlap = (OVERLAP_SECONDS * rate as f64) as u64;
    let mut r = Renderer::new(root, m, tl);
    let mut found: Vec<Plosive> = Vec::new();
    let mut pos = 0;
    while pos < total {
        let a = pos.saturating_sub(overlap);
        let end = (pos + chunk).min(total);
        let b = (end + overlap).min(total);
        let mut buf = vec![0f32; (b - a) as usize];
        r.render(a, &mut buf)?;
        let x: Vec<f64> = buf.iter().map(|&v| v as f64).collect();
        for mut p in find(&x, rate, (pos - a) as usize, (end - a) as usize) {
            // How far softening it turns it down, worked out as it would be.
            let ctx = (CONTEXT_SECONDS * rate as f64) as usize;
            let (s, e) = (p.from as usize, p.to as usize);
            let (lo, hi) = (s.saturating_sub(ctx), (e + ctx).min(x.len()));
            if let Some((_, cut)) = soften(&x[lo..hi], s - lo, e - lo, rate) {
                p.cut_db = cut;
            }
            let p = Plosive { from: p.from + a, to: (p.to + a).min(total), ..p };
            match found.last_mut() {
                Some(l) if p.from <= l.to => {
                    l.to = l.to.max(p.to);
                    l.strength_db = l.strength_db.max(p.strength_db);
                    l.cut_db = l.cut_db.max(p.cut_db);
                }
                _ => found.push(p),
            }
        }
        pos = end;
    }
    Ok(found)
}

/// The plosives in `x` whose peak is in `[lo, hi)`, with spans in samples of `x`.
pub fn find(x: &[f64], rate: u32, lo: usize, hi: usize) -> Vec<Plosive> {
    let n = x.len();
    let low = lowpass(x, rate);
    let high: Vec<f64> = x.iter().zip(&low).map(|(a, b)| a - b).collect();
    let hop = frames(HOP_SECONDS, rate);
    let l = levels(&low, rate);
    let h = levels(&high, rate);
    let f = |s: f64| (s / HOP_SECONDS).round() as usize;
    let half = frames(WINDOW_SECONDS, rate) / 2;
    let margin = frames(MARGIN_SECONDS, rate);
    let longest = frames(MAX_SOFTEN_SECONDS, rate);
    let mut out: Vec<Plosive> = Vec::new();
    for k in 0..l.len() {
        let at = k * hop;
        if at < lo || at >= hi {
            continue;
        }
        let peak = l[k];
        let near = f(PEAK_SECONDS);
        if peak < FLOOR || (k.saturating_sub(near)..(k + near + 1).min(l.len())).any(|j| l[j] > peak || (l[j] == peak && j < k)) {
            continue;
        }
        if peak < DOMINANCE * h[k] {
            continue;
        }
        let before = median(&l[k.saturating_sub(f(BEFORE.0))..k.saturating_sub(f(BEFORE.1))]).unwrap_or(0.0).max(FLOOR);
        if peak < RISE * before {
            continue;
        }
        let after = median(&l[(k + f(AFTER.0)).min(l.len())..(k + f(AFTER.1)).min(l.len())]).unwrap_or(0.0).max(FLOOR);
        let thr = (EXTENT * peak).max(2.0 * before);
        let (mut s, mut e) = (k, k);
        while s > 0 && l[s - 1] > thr {
            s -= 1;
        }
        while e + 1 < l.len() && l[e + 1] > thr.max(1.5 * after) {
            e += 1;
        }
        let from = (s * hop).saturating_sub(half + margin);
        let to = (e * hop + half + margin).min(n);
        if to - from > longest {
            continue;
        }
        let reference = before.max(after);
        let strength_db = 20.0 * (peak / reference).log10();
        if strength_db < MIN_STRENGTH_DB {
            continue;
        }
        // Worked out by softening it (`scan`); until then, what bringing it to the sound around it would take.
        let cut_db = strength_db.min(MAX_CUT_DB);
        let p = Plosive { from: from as u64, to: to as u64, strength_db, cut_db };
        match out.last_mut() {
            Some(q) if p.from <= q.to => {
                q.to = q.to.max(p.to);
                q.strength_db = q.strength_db.max(p.strength_db);
                q.cut_db = q.cut_db.max(p.cut_db);
            }
            _ => out.push(p),
        }
    }
    out
}

/// Works out the softening of the plosive in `[from, to)` of a section's edited audio, as a repair take.
pub fn prepare(root: &Path, m: &Manifest, section: &str, from: u64, to: u64) -> Result<Prepared, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let total = timeline::length(&tl.segments);
    if from >= to || to > total {
        return Err("select the plosive to soften first".into());
    }
    if (to - from) as f64 > MAX_SOFTEN_SECONDS * rate as f64 + 0.5 {
        return Err(format!("only a plosive's burst is softened: up to {} ms", (MAX_SOFTEN_SECONDS * 1000.0).round()));
    }
    let want = (CONTEXT_SECONDS * rate as f64) as u64;
    let before = want.min(from);
    let after = want.min(total - to);
    let mut audio = vec![0f32; (before + (to - from) + after) as usize];
    Renderer::new(root, m, tl).render(from - before, &mut audio)?;
    let x: Vec<f64> = audio.iter().map(|&v| v as f64).collect();
    let (a, b) = (before as usize, (before + to - from) as usize);
    let (cut, _) = soften(&x, a, b, rate).ok_or("there is no low burst here standing over the sound around it to soften")?;
    for (k, v) in cut.into_iter().enumerate() {
        audio[a + k] = v as f32;
    }
    Ok(Prepared { section: section.into(), from, to, sample_rate: rate, edit_revision: tl.revision, samples: audio, start: before, soften: true })
}

/// The softened audio of `x[a..b]` and how far it was turned down (dB): the audio less a part of its own low band,
/// so the burst's low band comes down to the low band either side, ramping in and out over the margins. Then it is
/// checked with the finder, and turned down 6 dB more while the finder still finds a plosive there (a voice
/// starting under the burst can hold it up), to `MAX_CUT_DB` at most. None when the low band there does not stand
/// over its surroundings.
pub fn soften(x: &[f64], a: usize, b: usize, rate: u32) -> Option<(Vec<f64>, f64)> {
    let low = lowpass(x, rate);
    let l = levels(&low, rate);
    let hop = frames(HOP_SECONDS, rate);
    let f = |s: usize| s / hop;
    let peak = l[f(a)..f(b).min(l.len())].iter().fold(0.0f64, |m, &v| m.max(v));
    let fs = |s: f64| (s / HOP_SECONDS).round() as usize;
    let before = median(&l[f(a).saturating_sub(fs(BEFORE.0 - BEFORE.1))..f(a)]).unwrap_or(0.0);
    let after = median(&l[(f(b) + fs(0.02)).min(l.len())..(f(b) + fs(0.12)).min(l.len())]).unwrap_or(0.0);
    let reference = before.max(after).max(FLOOR);
    if peak <= reference {
        return None;
    }
    let least = 10f64.powf(-MAX_CUT_DB / 20.0);
    let mut g = (reference / peak).max(least);
    let ramp = frames(MARGIN_SECONDS, rate).min((b - a) / 2).max(1);
    let apply = |g: f64| -> Vec<f64> {
        (a..b)
            .map(|i| {
                let edge = (i - a).min(b - 1 - i);
                let t = if edge >= ramp { 1.0 } else { 0.5 * (1.0 - (std::f64::consts::PI * edge as f64 / ramp as f64).cos()) };
                x[i] - (1.0 - g) * t * low[i]
            })
            .collect()
    };
    loop {
        let out = apply(g);
        if g <= least {
            return Some((out, MAX_CUT_DB));
        }
        let mut y = x.to_vec();
        y[a..b].copy_from_slice(&out);
        if find(&y, rate, a, b).is_empty() {
            return Some((out, -20.0 * g.log10()));
        }
        g = (g / 2.0).max(least);
    }
}

fn frames(s: f64, rate: u32) -> usize {
    ((s * rate as f64).round() as usize).max(1)
}

/// The low band of `x`: a second-order Butterworth low-pass run forwards and then backwards, so it is not shifted
/// in time and `x` less it is the rest of the sound.
fn lowpass(x: &[f64], rate: u32) -> Vec<f64> {
    lowpass_at(x, rate, CUTOFF_HZ)
}

fn lowpass_at(x: &[f64], rate: u32, cutoff: f64) -> Vec<f64> {
    let w = 2.0 * std::f64::consts::PI * cutoff / rate as f64;
    let alpha = w.sin() / std::f64::consts::SQRT_2;
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 - w.cos()) / 2.0 / a0, (1.0 - w.cos()) / a0, (1.0 - w.cos()) / 2.0 / a0);
    let (a1, a2) = (-2.0 * w.cos() / a0, (1.0 - alpha) / a0);
    let run = |x: &mut dyn Iterator<Item = f64>| -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        x.map(|v| {
            let y = b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
            (x2, x1, y2, y1) = (x1, v, y1, y);
            y
        })
        .collect()
    };
    let fwd = run(&mut x.iter().copied());
    let mut back = run(&mut fwd.iter().rev().copied());
    back.reverse();
    back
}

/// The level (rms) of `y` every `HOP_SECONDS`, over `WINDOW_SECONDS` centred there.
fn levels(y: &[f64], rate: u32) -> Vec<f64> {
    let hop = frames(HOP_SECONDS, rate);
    let half = frames(WINDOW_SECONDS, rate) / 2;
    let mut sq = Vec::with_capacity(y.len() + 1);
    sq.push(0.0);
    for v in y {
        sq.push(sq.last().unwrap() + v * v);
    }
    (0..y.len().div_ceil(hop))
        .map(|k| {
            let c = k * hop;
            let (a, b) = (c.saturating_sub(half), (c + half).min(y.len()));
            if b > a { ((sq[b] - sq[a]).max(0.0) / (b - a) as f64).sqrt() } else { 0.0 }
        })
        .collect()
}

fn median(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    Some(s[s.len() / 2])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::declick::tests::{hiss, stop, vowel, Noise};

    /// A plosive's thump: a pressure pulse of breath at `f` Hz, rising smoothly over a few milliseconds and dying
    /// away over about `ms`, to nothing (an abrupt start or end would itself be a click).
    pub fn pop(rate: f64, f: f64, ms: f64, amp: f64) -> Vec<f64> {
        let n = (ms / 1000.0 * rate) as usize;
        (0..n).map(|i| amp * thump(i as f64 / n as f64) * (2.0 * std::f64::consts::PI * f * i as f64 / rate).cos()).collect()
    }

    /// The thump's shape over its length (0 to 1): t² e^(2(1−t)) at five times the pace, peaking a fifth of the way
    /// in, with the last 30% faded out.
    pub fn thump(u: f64) -> f64 {
        let t = 5.0 * u;
        let fade = if u > 0.7 { 0.5 * (1.0 + (std::f64::consts::PI * (u - 0.7) / 0.3).cos()) } else { 1.0 };
        t * t * (2.0 * (1.0 - t)).exp() * fade
    }

    /// Words read with room noise: each a consonant (p, t or s), then a vowel at a voice pitch from 85 Hz (a deep
    /// voice, with a strong fundamental, the hardest not to take for a plosive) to 220 Hz.
    pub struct Words {
        pub clean: Vec<f64>,
        /// Where each word starts (its consonant), and where its vowel starts.
        pub words: Vec<(usize, usize)>,
    }

    pub fn words(rate: f64, seconds: f64) -> Words {
        let n = (seconds * rate) as usize;
        let mut noise = Noise::new(23);
        let mut x: Vec<f64> = (0..n).map(|_| noise.next() * 0.002).collect();
        let mut words = Vec::new();
        let mut at = (0.25 * rate) as usize;
        let mut w = 0;
        while at + ((0.7 * rate) as usize) < n {
            let f0 = [85.0, 100.0, 120.0, 150.0, 220.0][w % 5];
            let c = if w % 3 == 2 { hiss(90.0, rate, 0.12, &mut noise) } else { stop(35.0, rate, 0.25, &mut noise) };
            for (k, v) in c.iter().enumerate() {
                x[at + k] += v;
            }
            let start = at;
            at += c.len();
            let len = (0.3 * rate) as usize;
            let mut v = vowel(len, rate, f0, 0.3);
            // Some words start with emphasis: 6 dB louder at the start, settling over 80 ms (not a plosive).
            if w % 4 == 3 {
                for (k, s) in v.iter_mut().enumerate() {
                    *s *= 1.0 + (-(k as f64) / (0.04 * rate)).exp();
                }
            }
            // A chest voice: the fundamental itself, as loud as the rest of the vowel, rising with it.
            let ramp = (0.02 * rate) as usize;
            let swell = if w % 4 == 3 { 0.04 * rate } else { 0.0 };
            for (k, s) in v.iter_mut().enumerate() {
                let g = (k.min(len - 1 - k) as f64 / ramp as f64).min(1.0);
                let e = if swell > 0.0 { 1.0 + (-(k as f64) / swell).exp() } else { 1.0 };
                *s += 0.15 * g * e * (2.0 * std::f64::consts::PI * f0 * k as f64 / rate).sin();
            }
            words.push((start, at));
            for (k, s) in v.iter().enumerate() {
                x[at + k] += s;
            }
            at += len + (0.2 * rate) as usize;
            w += 1;
        }
        Words { clean: x, words }
    }

    /// Thumps on some of the words' consonants, as a narrator's p and b: strong and mild, short and long.
    pub fn pops(rate: f64, w: &Words) -> Vec<(usize, Vec<f64>)> {
        [(0, 60.0, 50.0, 0.5), (1, 45.0, 70.0, 0.4), (4, 80.0, 35.0, 0.35), (5, 50.0, 90.0, 0.45), (6, 70.0, 40.0, 0.4)]
            .iter()
            .map(|&(i, f, ms, amp)| (w.words[i].0, pop(rate, f, ms, amp)))
            .collect()
    }

    pub fn with(clean: &[f64], add: &[(usize, Vec<f64>)]) -> Vec<f64> {
        let mut x = clean.to_vec();
        for (at, p) in add {
            for (k, v) in p.iter().enumerate() {
                x[at + k] += v;
            }
        }
        x
    }

    fn rms(x: &[f64]) -> f64 {
        (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    #[test]
    fn plosives_are_found_and_deep_voices_are_not() {
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let w = words(r, 8.0);
            let n = w.clean.len();
            assert!(find(&w.clean, rate, 0, n).is_empty(), "{rate} Hz: speech alone gave {:?}", find(&w.clean, rate, 0, n));
            let placed = pops(r, &w);
            let found = find(&with(&w.clean, &placed), rate, 0, n);
            assert_eq!(found.len(), placed.len(), "{rate} Hz: {found:?}");
            for ((at, p), f) in placed.iter().zip(&found) {
                // The span covers the thump where it is loud, and is not much longer than it.
                assert!(f.from as usize <= *at + p.len() / 10 && f.to as usize >= at + p.len() / 2, "{rate} Hz: {f:?} for a thump at {at}..{}", at + p.len());
                assert!((f.to - f.from) as f64 <= 2.0 * p.len() as f64 + 0.03 * r, "{rate} Hz: {f:?} is long");
                assert!(f.strength_db >= MIN_STRENGTH_DB, "{f:?}");
            }
        }
    }

    #[test]
    fn softening_takes_out_the_thump_and_keeps_the_rest_of_the_word() {
        let rate = 48000u32;
        let r = rate as f64;
        let w = words(r, 8.0);
        let placed = pops(r, &w);
        let x = with(&w.clean, &placed);
        let found = find(&x, rate, 0, x.len());
        let mut y = x.clone();
        for p in &found {
            let (a, b) = (p.from as usize, p.to as usize);
            let (s, _) = soften(&x, a, b, rate).unwrap();
            y[a..b].copy_from_slice(&s);
        }
        let low = |v: &[f64]| lowpass(v, rate);
        let (lx, ly, lc) = (low(&x), low(&y), low(&w.clean));
        // Above 500 Hz: the consonant's burst and the vowel's formants.
        let high = |v: &[f64]| v.iter().zip(lowpass_at(v, rate, 500.0)).map(|(a, b)| a - b).collect::<Vec<_>>();
        let (hx, hy) = (high(&x), high(&y));
        for ((at, p), f) in placed.iter().zip(&found) {
            let span = f.from as usize..f.to as usize;
            let thump = *at..at + p.len();
            // The thump's low band is taken down to about the low band of the clean word there.
            let was = rms(&thump.clone().map(|i| lx[i] - lc[i]).collect::<Vec<_>>());
            let now = rms(&thump.clone().map(|i| ly[i] - lc[i]).collect::<Vec<_>>());
            let db = 20.0 * (was / now).log10();
            eprintln!("thump at {at} ({} ms): {db:.1} dB less of it; strength {:.1} dB, cut {:.1} dB", p.len() * 1000 / rate as usize, f.strength_db, f.cut_db);
            // It comes down to the low band of the voice around it, which it overlaps, so not further.
            assert!(db > 6.0, "only {db:.1} dB less at {at}");
            // Above the cutoff, the word is as it was: the consonant's burst keeps its edge.
            let diff = rms(&span.clone().map(|i| hy[i] - hx[i]).collect::<Vec<_>>());
            let kept = rms(&span.clone().map(|i| hx[i]).collect::<Vec<_>>());
            assert!(diff < 0.02 * kept, "the rest of the sound changed at {at}: {diff} against {kept}");
        }
        // Outside the spans, nothing changed at all.
        for i in 0..x.len() {
            if !found.iter().any(|f| (f.from as usize..f.to as usize).contains(&i)) {
                assert_eq!(x[i], y[i], "{i}");
            }
        }
        // Searching again finds none of them.
        assert!(find(&y, rate, 0, y.len()).is_empty(), "{:?}", find(&y, rate, 0, y.len()));
        // And softening made no mouth click that was not there before.
        let (was, now) = (crate::declick::find(&x, rate, 0, x.len()), crate::declick::find(&y, rate, 0, y.len()));
        assert!(now.iter().all(|c| was.iter().any(|w| w.from < c.to && c.from < w.to)), "clicks made by softening: {now:?} (before: {was:?})");
    }

    #[test]
    fn how_faint_a_plosive_is_found() {
        // Before a deep chesty voice (85 Hz, whose low band is the loudest of these words'), a thump is found from
        // where its low band stands 8 dB over the vowel's.
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let w = words(r, 8.0);
            let at = w.words[0].0;
            let mut faintest = None;
            for amp in [0.5, 0.4, 0.35, 0.3, 0.25, 0.2, 0.15] {
                let x = with(&w.clean, &[(at, pop(r, 60.0, 50.0, amp))]);
                let f = find(&x, rate, 0, x.len());
                if f.iter().any(|p| (p.from as usize) < at + (0.05 * r) as usize && p.to as usize > at) {
                    faintest = Some((amp, f[0].strength_db));
                } else {
                    break;
                }
            }
            let (amp, db) = faintest.expect("not even a strong thump was found");
            eprintln!("{rate} Hz: before an 85 Hz chest voice, thumps down to {amp} are found ({db:.1} dB over the vowel's low band)");
            assert!(amp <= 0.4);
        }
    }

    #[test]
    fn each_plosive_is_softened_as_its_own_edit_and_taken_back_on_its_own() {
        use crate::project::model::{Source, TakeKind};
        use crate::project::timeline::{apply_edit, Edit};
        let dir = crate::testdir::TestDir::new("deplosive");
        let rate = 48000u32;
        let r = rate as f64;
        let w = words(r, 8.0);
        let placed = pops(r, &w);
        let audio: Vec<f32> = with(&w.clean, &placed).iter().map(|&v| v as f32).collect();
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
        let found = scan(&root, &m, "s-1").unwrap();
        assert_eq!(found.len(), placed.len(), "{found:?}");
        for (k, p) in found.iter().enumerate() {
            let prep = prepare(&root, &m, "s-1", p.from, p.to).unwrap();
            assert!(prep.file().contains("-soft-"));
            let file = prep.write(&root).unwrap();
            crate::project::ops::apply(&mut m, &prep.op(file, "2026-12-19T00:00:00Z")).unwrap();
            let tl = m.timeline("s-1").unwrap();
            assert_eq!(tl.undo.len(), k + 1);
            assert!(tl.undo.last().unwrap().label.starts_with("Soften the plosive of "), "{}", tl.undo.last().unwrap().label);
        }
        assert!(m.takes.iter().filter(|t| t.kind == TakeKind::Repair).all(|t| t.device.name == crate::repair::SOFTENED));
        let after = render(&m);
        let inside = |i: usize| found.iter().any(|f| (f.from as usize..f.to as usize).contains(&i));
        assert_eq!((0..audio.len()).filter(|&i| !inside(i) && before[i] != after[i]).count(), 0, "samples changed outside the softenings");
        assert_eq!(timeline::length(&m.timeline("s-1").unwrap().segments), audio.len() as u64);
        let left = scan(&root, &m, "s-1").unwrap();
        assert!(left.is_empty(), "found again after softening: {left:?}");
        // A later edit, then the second softening taken back on its own.
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: 4800, gain_db: -1.0 }).unwrap();
        let second = &found[1];
        let tl = m.timeline("s-1").unwrap();
        let starts = timeline::starts(&tl.segments);
        let seg = tl
            .segments
            .iter()
            .zip(&starts)
            .find(|(s, &st)| matches!(&s.source, Source::Take { take, .. } if m.takes.iter().any(|t| &t.id == take && t.kind == TakeKind::Repair)) && st == second.from)
            .map(|(s, _)| s.id.clone())
            .unwrap();
        apply_edit(&mut m, "s-1", &Edit::UndoRebuild { segment: seg }).unwrap();
        assert!(m.timeline("s-1").unwrap().undo.last().unwrap().label.starts_with("Take back the softening of "));
        let back = render(&m);
        assert!((second.from as usize..second.to as usize).all(|i| back[i] == before[i]), "the plosive is back exactly as it was");
        let again = scan(&root, &m, "s-1").unwrap();
        assert_eq!(again.len(), 1, "only that plosive is found again: {again:?}");
        assert!(again[0].from < second.to && second.from < again[0].to);
        let g = 10f32.powf(-1.0 / 20.0);
        assert!((0..4600).all(|i| (back[i] - after[i] * g).abs() < 1e-6), "the later gain stays");
        // Longer than a plosive is refused, and a place with no burst gives nothing to soften.
        assert!(prepare(&root, &m, "s-1", 0, (0.3 * r) as u64).is_err());
        assert!(prepare(&root, &m, "s-1", (0.1 * r) as u64, (0.15 * r) as u64).is_err());
        assert!(apply_edit(&mut m, "s-1", &Edit::Soften { from: 0, to: (0.3 * r) as u64, take: "t-1".into(), start: 0 }).is_err());
    }

    #[test]
    fn a_long_rumble_is_not_a_plosive() {
        let rate = 48000u32;
        let r = rate as f64;
        let mut noise = Noise::new(5);
        let mut x: Vec<f64> = (0..(2.0 * r) as usize).map(|_| noise.next() * 0.002).collect();
        // A low hum for 400 ms: traffic, a door, not a p.
        let start = (0.6 * r) as usize;
        for k in 0..(0.4 * r) as usize {
            let g = (k.min((0.4 * r) as usize - 1 - k) as f64 / (0.01 * r)).min(1.0);
            x[start + k] += 0.3 * g * (2.0 * std::f64::consts::PI * 55.0 * k as f64 / r).sin();
        }
        assert!(find(&x, rate, 0, x.len()).is_empty());
    }
}
