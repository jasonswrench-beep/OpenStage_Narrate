//! Finding breaths (checklist 7b.06).
//!
//! A breath is a stretch of noise from the narrator: not voiced (it has no pitch), louder than the room, a tenth of
//! a second to a second long, and lower in pitch than an s or a sh (its sound is mostly in the middle frequencies,
//! where an s hisses high). The chapter is measured every 5 ms:
//!
//! - its level, against the room's (the level the quietest 3% of the 10 s around it reach);
//! - whether it is voiced: the audio, brought down to about 4 kHz, matching itself one pitch period later (70 to
//!   400 Hz) closely;
//! - how high its sound is: the frequency of a tone with the same ratio of change to level (from the first
//!   difference), which is a few hundred Hz for a vowel, one or two thousand for a breath, and far higher for an s.
//!
//! A breath is a run of frames that are unvoiced, at least `ROOM_RISE` over the room and under `MAX_BREATH_HZ`,
//! lasting from `MIN_SECONDS` to `MAX_SECONDS`. Its span reaches `MARGIN_SECONDS` past either end, but never into
//! a voiced frame, so the word after it is not touched.
//!
//! A breath is lowered by turning it down (`Edit::TurnDown`), never cut: the read keeps its timing. Each is its own
//! edit, taken back on its own with `Edit::UndoRebuild`. A breath louder than the speech around it is flagged: at
//! its loudest (the level its top tenth of 30 ms frames reach) over the rms of the voiced audio within
//! `AROUND_SECONDS`.
//!
//! The values are working values, measured on generated speech and breaths; checklist 7b.11 tunes them by
//! listening to real narration.

use crate::project::model::Manifest;
use crate::project::timeline;
use crate::render::Renderer;
use serde::Serialize;
use std::path::Path;

/// A breath stands at least this far over the room's level (6 dB).
pub const ROOM_RISE: f64 = 2.0;
/// The highest a breath's sound is: an s or a sh is higher.
pub const MAX_BREATH_HZ: f64 = 4500.0;
/// How closely voiced audio matches itself a pitch period later.
pub const VOICED: f64 = 0.6;
/// The shortest and longest breath: shorter is a consonant (h, f); longer is noise for another repair.
pub const MIN_SECONDS: f64 = 0.12;
pub const MAX_SECONDS: f64 = 1.0;
/// How far the span reaches past the breath, into unvoiced audio only.
pub const MARGIN_SECONDS: f64 = 0.02;
/// The speech a breath is compared with: voiced audio within this much either side.
pub const AROUND_SECONDS: f64 = 2.0;
/// How much a breath is turned down unless the person says otherwise.
pub const DEFAULT_LOWER_DB: f64 = 6.0;

const HOP_SECONDS: f64 = 0.005;
const WINDOW_SECONDS: f64 = 0.03;
/// Gaps this short inside a breath (a frame that missed) are part of it.
const GAP_SECONDS: f64 = 0.03;
/// The room's level is the level the quietest `ROOM_SHARE` of the frames within `ROOM_SECONDS` either side reach.
/// A small share, so that breaths filling most of the pauses are not taken for the room: 3% of 10 s is 0.3 s.
const ROOM_SECONDS: f64 = 5.0;
const ROOM_SHARE: f64 = 0.03;
/// The quietest level counted as sound (−80 dBFS).
const FLOOR: f64 = 1e-4;
const CHUNK_SECONDS: f64 = 10.0;
const OVERLAP_SECONDS: f64 = 2.5;

/// A breath found: its span in frames of the section's edited audio, its level (dBFS, the rms its loudest tenth
/// of 30 ms frames reach) and the speech's around it (dBFS, the rms of the voiced audio), and whether it is louder
/// than that speech.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Breath {
    pub from: u64,
    pub to: u64,
    pub level_db: f64,
    /// None when there is no speech within `AROUND_SECONDS`.
    pub speech_db: Option<f64>,
    pub loud: bool,
}

/// Searches a section's edited audio for breaths, a stretch at a time.
pub fn scan(root: &Path, m: &Manifest, section: &str) -> Result<Vec<Breath>, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let total = timeline::length(&tl.segments);
    let chunk = (CHUNK_SECONDS * rate as f64) as u64;
    let overlap = (OVERLAP_SECONDS * rate as f64) as u64;
    let mut r = Renderer::new(root, m, tl);
    let mut found: Vec<Breath> = Vec::new();
    let mut pos = 0;
    while pos < total {
        let a = pos.saturating_sub(overlap);
        let end = (pos + chunk).min(total);
        let b = (end + overlap).min(total);
        let mut buf = vec![0f32; (b - a) as usize];
        r.render(a, &mut buf)?;
        let x: Vec<f64> = buf.iter().map(|&v| v as f64).collect();
        for br in find(&x, rate, (pos - a) as usize, (end - a) as usize) {
            let br = Breath { from: br.from + a, to: (br.to + a).min(total), ..br };
            if found.last().is_some_and(|l| br.from < l.to) {
                continue;
            }
            found.push(br);
        }
        pos = end;
    }
    Ok(found)
}

/// What is measured every `HOP_SECONDS`.
struct Frames {
    level: Vec<f64>,
    voiced: Vec<bool>,
    hz: Vec<f64>,
    hop: usize,
}

fn frames(s: f64, rate: u32) -> usize {
    ((s * rate as f64).round() as usize).max(1)
}

fn measure(x: &[f64], rate: u32) -> Frames {
    let hop = frames(HOP_SECONDS, rate);
    let half = frames(WINDOW_SECONDS, rate) / 2;
    let n = x.len();
    let count = n.div_ceil(hop);
    // Running sums for level and change.
    let mut sq = vec![0.0; n + 1];
    let mut dq = vec![0.0; n + 1];
    for i in 0..n {
        sq[i + 1] = sq[i] + x[i] * x[i];
        let d = if i > 0 { x[i] - x[i - 1] } else { 0.0 };
        dq[i + 1] = dq[i] + d * d;
    }
    // About 4 kHz for the pitch (a voice's is under 400 Hz): a simple average over the step, then every step-th
    // sample.
    let step = (rate / 4000).max(1) as usize;
    let lo_rate = rate as f64 / step as f64;
    let y: Vec<f64> = x.chunks(step).map(|c| c.iter().sum::<f64>() / c.len() as f64).collect();
    let (lag_lo, lag_hi) = ((lo_rate / 400.0) as usize, (lo_rate / 70.0) as usize);
    let win = (WINDOW_SECONDS * lo_rate) as usize;
    let mut level = Vec::with_capacity(count);
    let mut voiced = Vec::with_capacity(count);
    let mut hz = Vec::with_capacity(count);
    for k in 0..count {
        let c = k * hop;
        let (a, b) = (c.saturating_sub(half), (c + half).min(n));
        let e = if b > a { (sq[b] - sq[a]).max(0.0) / (b - a) as f64 } else { 0.0 };
        let d = if b > a { (dq[b] - dq[a]).max(0.0) / (b - a) as f64 } else { 0.0 };
        level.push(e.sqrt());
        // A tone at f changes by 2(1 − cos 2πf/rate) of its level squared each sample.
        let ratio = if e > 0.0 { (d / e).min(4.0) } else { 0.0 };
        hz.push((1.0 - ratio / 2.0).clamp(-1.0, 1.0).acos() * rate as f64 / (2.0 * std::f64::consts::PI));
        // Voiced: the window matches itself a pitch period later.
        let ca = c / step;
        let s0 = ca.saturating_sub(win / 2);
        let mut best = 0.0f64;
        if s0 + win + lag_hi <= y.len() {
            let w = &y[s0..s0 + win];
            let ew: f64 = w.iter().map(|v| v * v).sum();
            for lag in lag_lo..=lag_hi {
                let v = &y[s0 + lag..s0 + lag + win];
                let ev: f64 = v.iter().map(|v| v * v).sum();
                if ew <= 0.0 || ev <= 0.0 {
                    continue;
                }
                let r = w.iter().zip(v).map(|(a, b)| a * b).sum::<f64>() / (ew * ev).sqrt();
                best = best.max(r);
            }
        }
        voiced.push(best >= VOICED);
    }
    Frames { level, voiced, hz, hop }
}

/// The level that `q` of the values lie under.
fn quantile(v: &[f64], q: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    Some(s[((s.len() - 1) as f64 * q).round() as usize])
}

fn db(v: f64) -> f64 {
    20.0 * v.max(1e-10).log10()
}

/// The breaths in `x` that start in `[lo, hi)`, with spans in samples of `x`.
pub fn find(x: &[f64], rate: u32, lo: usize, hi: usize) -> Vec<Breath> {
    let f = measure(x, rate);
    let count = f.level.len();
    let per = |s: f64| (s / HOP_SECONDS).round() as usize;
    // The room's level, worked out every 0.1 s (it changes slowly).
    let every = per(0.1).max(1);
    let rooms: Vec<f64> = (0..count.div_ceil(every))
        .map(|j| {
            let k = j * every;
            quantile(&f.level[k.saturating_sub(per(ROOM_SECONDS))..(k + per(ROOM_SECONDS)).min(count)], ROOM_SHARE).unwrap_or(0.0).max(FLOOR)
        })
        .collect();
    let like = |k: usize| !f.voiced[k] && f.level[k] > ROOM_RISE * rooms[k / every] && f.hz[k] < MAX_BREATH_HZ;
    let mut out = Vec::new();
    let mut k = 0;
    while k < count {
        if !like(k) {
            k += 1;
            continue;
        }
        // A run of breath-like frames, bridging short gaps of unvoiced frames.
        let start = k;
        let mut end = k;
        let mut j = k + 1;
        while j < count && j <= end + per(GAP_SECONDS) && !f.voiced[j] {
            if like(j) {
                end = j;
            }
            j += 1;
        }
        k = end + 1;
        let len = (end + 1 - start) as f64 * HOP_SECONDS;
        if !(MIN_SECONDS..=MAX_SECONDS).contains(&len) {
            continue;
        }
        // The span, reaching past the breath into unvoiced frames only.
        let (mut s, mut e) = (start, end);
        for _ in 0..per(MARGIN_SECONDS) {
            if s > 0 && !f.voiced[s - 1] {
                s -= 1;
            }
            if e + 1 < count && !f.voiced[e + 1] {
                e += 1;
            }
        }
        let from = s * f.hop;
        let to = ((e + 1) * f.hop).min(x.len());
        if from < lo || from >= hi {
            continue;
        }
        // A breath is heard at its loudest: the level its top tenth of frames reach.
        let level = quantile(&f.level[start..=end], 0.9).unwrap_or(0.0);
        let near: Vec<f64> = (start.saturating_sub(per(AROUND_SECONDS))..(end + per(AROUND_SECONDS)).min(count)).filter(|&i| f.voiced[i] && (i < start || i > end)).map(|i| f.level[i]).collect();
        let speech = (!near.is_empty()).then(|| (near.iter().map(|v| v * v).sum::<f64>() / near.len() as f64).sqrt());
        out.push(Breath { from: from as u64, to: to as u64, level_db: db(level), speech_db: speech.map(db), loud: speech.is_some_and(|s| level > s) });
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::declick::tests::{hiss, stop, vowel, Noise};

    /// A breath: noise shaped by the throat and mouth (two broad resonances, at 900 and 2000 Hz), rising and
    /// falling smoothly over `ms`.
    pub fn breath(rate: f64, ms: f64, amp: f64, noise: &mut Noise) -> Vec<f64> {
        let n = (ms / 1000.0 * rate) as usize;
        let w: Vec<f64> = (0..n).map(|_| noise.next()).collect();
        let band = |x: &[f64], f: f64, bw: f64| {
            let r = (-std::f64::consts::PI * bw / rate).exp();
            let (a1, a2) = (2.0 * r * (2.0 * std::f64::consts::PI * f / rate).cos(), -r * r);
            let mut y = vec![0.0; x.len()];
            for i in 0..x.len() {
                y[i] = (1.0 - r) * x[i] + a1 * if i > 0 { y[i - 1] } else { 0.0 } + a2 * if i > 1 { y[i - 2] } else { 0.0 };
            }
            y
        };
        let (b1, b2) = (band(&w, 900.0, 600.0), band(&w, 2000.0, 900.0));
        let y: Vec<f64> = b1.iter().zip(&b2).map(|(a, b)| a + b).collect();
        let r = (y.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
        (0..n).map(|i| amp / r * y[i] * (std::f64::consts::PI * i as f64 / n as f64).sin()).collect()
    }

    /// Phrases of words (a consonant, a vowel, sometimes an s at the end), with a pause between phrases in which a
    /// breath may be taken, and room noise under all of it.
    pub struct Reading {
        pub clean: Vec<f64>,
        /// Where each pause is: the end of one phrase and the start of the next.
        pub pauses: Vec<(usize, usize)>,
        /// Where each s or t is.
        pub consonants: Vec<(usize, usize)>,
        /// The rms of the vowels (the speech).
        pub speech: f64,
    }

    pub fn reading(rate: f64, phrases: usize) -> Reading {
        let mut noise = Noise::new(31);
        let mut x: Vec<f64> = Vec::new();
        let (mut pauses, mut consonants) = (Vec::new(), Vec::new());
        let (mut vsq, mut vn) = (0.0, 0usize);
        let pad = |x: &mut Vec<f64>, s: f64, noise: &mut Noise| x.extend((0..(s * rate) as usize).map(|_| noise.next() * 0.002));
        pad(&mut x, 0.8, &mut noise);
        for p in 0..phrases {
            for w in 0..4 {
                let f0 = [100.0, 130.0, 170.0, 210.0][(p + w) % 4];
                let c = if (p + w) % 2 == 0 { stop(35.0, rate, 0.25, &mut noise) } else { hiss(100.0, rate, 0.12, &mut noise) };
                consonants.push((x.len(), x.len() + c.len()));
                x.extend(c);
                let v = vowel((0.22 * rate) as usize, rate, f0, 0.3);
                vsq += v.iter().map(|s| s * s).sum::<f64>();
                vn += v.len();
                x.extend(v);
                if w == 3 || (p + w) % 3 == 0 {
                    // An s at the end of the word: high and short, not a breath.
                    let c = hiss(110.0, rate, 0.12, &mut noise);
                    consonants.push((x.len(), x.len() + c.len()));
                    x.extend(c);
                }
                pad(&mut x, 0.06, &mut noise);
            }
            let at = x.len();
            pad(&mut x, 0.9, &mut noise);
            pauses.push((at, x.len()));
        }
        for v in x.iter_mut() {
            *v += noise.next() * 0.002;
        }
        Reading { clean: x, pauses, consonants, speech: (vsq / vn as f64).sqrt() }
    }

    /// Breaths in some of the pauses, ending a little before the next phrase: (pause, length in ms, rms against the
    /// speech's). The last is louder than the speech.
    pub fn breaths(rate: f64, r: &Reading) -> Vec<(usize, Vec<f64>)> {
        let mut noise = Noise::new(47);
        [(0, 300.0, 0.15), (1, 450.0, 0.25), (3, 200.0, 0.1), (4, 600.0, 0.35), (5, 350.0, 1.4)]
            .iter()
            .map(|&(i, ms, rel)| {
                let b = breath(rate, ms, rel * r.speech, &mut noise);
                (r.pauses[i].1 - b.len() - (0.08 * rate) as usize, b)
            })
            .collect()
    }

    pub fn with(clean: &[f64], add: &[(usize, Vec<f64>)]) -> Vec<f64> {
        let mut x = clean.to_vec();
        for (at, b) in add {
            for (k, v) in b.iter().enumerate() {
                x[at + k] += v;
            }
        }
        x
    }

    #[test]
    fn breaths_are_found_and_words_are_not() {
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let read = reading(r, 7);
            let n = read.clean.len();
            let none = find(&read.clean, rate, 0, n);
            assert!(none.is_empty(), "{rate} Hz: the reading alone gave {none:?}");
            let placed = breaths(r, &read);
            let found = find(&with(&read.clean, &placed), rate, 0, n);
            assert_eq!(found.len(), placed.len(), "{rate} Hz: {found:?}");
            for ((at, b), f) in placed.iter().zip(&found) {
                let (a, e) = (*at as u64, (at + b.len()) as u64);
                // The span covers the breath, but for its faint ends, and stays out of the words.
                let edge = (0.06 * r) as u64;
                assert!(f.from <= a + edge && f.to + edge >= e, "{rate} Hz: {f:?} for a breath at {a}..{e}");
                assert!(read.consonants.iter().all(|&(c0, c1)| f.to as usize <= c0 || f.from as usize >= c1), "{rate} Hz: {f:?} reaches a word");
            }
            let loud: Vec<bool> = found.iter().map(|f| f.loud).collect();
            assert_eq!(loud, [false, false, false, false, true], "{rate} Hz: only the last is louder than the speech: {found:?}");
            assert!(found.iter().all(|f| f.speech_db.is_some()));
        }
    }

    #[test]
    fn a_breath_in_every_pause_is_still_found() {
        // Breaths filling most of every pause, so that little room tone is left to measure the room by.
        let rate = 48000u32;
        let r = rate as f64;
        let read = reading(r, 7);
        let mut noise = Noise::new(5);
        let placed: Vec<(usize, Vec<f64>)> = read
            .pauses
            .iter()
            .map(|&(a, e)| {
                let b = breath(r, 700.0, 0.08 * read.speech, &mut noise);
                (a + (e - a - b.len()) / 2, b)
            })
            .collect();
        let x = with(&read.clean, &placed);
        let found = find(&x, rate, 0, x.len());
        assert_eq!(found.len(), placed.len(), "{found:?}");
    }

    #[test]
    fn faint_and_short_ones() {
        let rate = 48000u32;
        let r = rate as f64;
        let read = reading(r, 3);
        let n = read.clean.len();
        let mut noise = Noise::new(3);
        // A breath 10 dB over the room (rms −52 dBFS against room noise at −62) is found; one at the room's level is
        // not (at 8 dB over it, none is found either).
        let at = read.pauses[0].0 + (0.2 * r) as usize;
        let faint = breath(r, 300.0, 0.0025, &mut noise);
        assert_eq!(find(&with(&read.clean, &[(at, faint)]), rate, 0, n).len(), 1);
        let under = breath(r, 300.0, 0.0008, &mut noise);
        assert!(find(&with(&read.clean, &[(at, under)]), rate, 0, n).is_empty());
        // Too short (an h) or too long (a rumble) is not a breath.
        assert!(find(&with(&read.clean, &[(at, breath(r, 80.0, 0.05, &mut noise))]), rate, 0, n).is_empty());
        let long = breath(r, 1400.0, 0.05, &mut noise);
        let mut x = read.clean.clone();
        x.extend(std::iter::repeat_n(0.0, long.len()));
        let end = n;
        for (k, v) in long.iter().enumerate() {
            x[end + k] += v;
        }
        assert!(find(&x, rate, 0, x.len()).iter().all(|f| (f.to as usize) < end));
    }

    #[test]
    fn each_breath_is_lowered_as_its_own_edit_and_taken_back_on_its_own() {
        use crate::project::model::TakeKind;
        use crate::project::timeline::{apply_edit, Edit};
        let dir = crate::testdir::TestDir::new("breaths");
        let rate = 48000u32;
        let r = rate as f64;
        let read = reading(r, 7);
        let placed = breaths(r, &read);
        let audio: Vec<f32> = with(&read.clean, &placed).iter().map(|&v| v as f32).collect();
        // Two takes, joined in the middle of the second breath, so lowering it turns down two pieces.
        let cut = placed[1].0 + placed[1].1.len() / 2;
        std::fs::create_dir_all(dir.path("takes")).unwrap();
        crate::wav::write_all(&dir.path("takes/t-1.wav"), crate::wav::WavFormat::pcm(rate, 1, 24), &audio[..cut]).unwrap();
        crate::wav::write_all(&dir.path("takes/t-2.wav"), crate::wav::WavFormat::pcm(rate, 1, 24), &audio[cut..]).unwrap();
        let mut m = crate::project::timeline::tests::manifest_with(&[("t-1", TakeKind::Reading, cut as u64), ("t-2", TakeKind::Reading, (audio.len() - cut) as u64)]);
        for t in &mut m.takes {
            t.sample_rate = rate;
        }
        crate::project::timeline::create(&mut m, "s-1", &["t-1".into(), "t-2".into()]).unwrap();
        let root = dir.path("");
        let render = |m: &Manifest| {
            let mut out = vec![0f32; audio.len()];
            Renderer::new(&root, m, m.timeline("s-1").unwrap()).render(0, &mut out).unwrap();
            out
        };
        let before = render(&m);
        let found = scan(&root, &m, "s-1").unwrap();
        assert_eq!(found.len(), placed.len(), "{found:?}");
        for (k, b) in found.iter().enumerate() {
            apply_edit(&mut m, "s-1", &Edit::TurnDown { from: b.from, to: b.to, by_db: 9.0 }).unwrap();
            assert_eq!(m.timeline("s-1").unwrap().undo.len(), k + 1);
        }
        let after = render(&m);
        // The read keeps its timing: the same length, and every word sample for sample.
        assert_eq!(timeline::length(&m.timeline("s-1").unwrap().segments), audio.len() as u64);
        let join = (0.0025 * r) as usize + 1;
        let near = |i: usize| found.iter().any(|f| i + join >= f.from as usize && i < f.to as usize + join);
        assert_eq!((0..audio.len()).filter(|&i| !near(i) && before[i] != after[i]).count(), 0, "samples changed away from the breaths");
        assert!(read.consonants.iter().all(|&(a, b)| (a..b).all(|i| before[i] == after[i])), "a consonant changed");
        // Each breath 9 dB down, inside its span (away from the joins' crossfades).
        let g = 10f32.powf(-9.0 / 20.0);
        for f in &found {
            assert!((f.from as usize + join..f.to as usize - join).all(|i| (after[i] - before[i] * g).abs() < 1e-6));
        }
        // The second, lowered in two pieces either side of the join, taken back on its own after a later edit, as
        // one edit: it is back as it was, the others stay lowered.
        let lowered = |m: &Manifest| m.timeline("s-1").unwrap().segments.iter().filter(|s| s.gain_db < -5.0).count();
        assert_eq!(lowered(&m), placed.len() + 1);
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: 4800, gain_db: -1.0 }).unwrap();
        let second = &found[1];
        let tl = m.timeline("s-1").unwrap();
        let starts = timeline::starts(&tl.segments);
        let seg = tl.segments.iter().zip(&starts).find(|(_, &st)| st == second.from).map(|(s, _)| s.id.clone()).unwrap();
        // The edit says which pieces are lowered, and by how much: the two pieces of the second among them.
        let by = timeline::turned_down(m.timeline("s-1").unwrap());
        assert_eq!(by.len(), placed.len() + 1);
        assert!(by.values().all(|d| (d - 9.0).abs() < 1e-9), "{by:?}");
        apply_edit(&mut m, "s-1", &Edit::UndoRebuild { segment: seg.clone() }).unwrap();
        assert_eq!(timeline::turned_down(m.timeline("s-1").unwrap()).len(), placed.len() - 1);
        let label = &m.timeline("s-1").unwrap().undo.last().unwrap().label;
        assert!(label.starts_with("Take back the turn-down of ") && label.contains(&format!("{} ms", ((second.to - second.from) as f64 / r * 1000.0).round())), "{label}");
        assert_eq!(lowered(&m), placed.len() - 1, "both pieces came back");
        let back = render(&m);
        assert!((second.from as usize + join..second.to as usize - join).all(|i| back[i] == before[i]), "the breath is back as it was");
        for f in found.iter().filter(|f| f.from != second.from) {
            assert!((f.from as usize + join..f.to as usize - join).all(|i| (back[i] - before[i] * g).abs() < 1e-6), "the others stay lowered");
        }
        // A piece no turn-down or repair made is refused.
        let plain = m.timeline("s-1").unwrap().segments[0].id.clone();
        assert!(apply_edit(&mut m, "s-1", &Edit::UndoRebuild { segment: plain }).is_err());
    }
}
