//! Matching a pickup to its session (checklist 7b.08): a pickup recorded another day often sounds a little different
//! from the reading around it (the microphone moved, the voice is fresher, the room is warmer). This compares the
//! speech in a placed pickup with the speech either side of it in the chapter and offers a level change and a few
//! bands of equalisation (`eq.rs`) that bring the pickup's average spectrum to theirs. It is offered, heard and kept
//! or taken back as one edit (`Edit::Match`); the take is never changed, and the result always needs listening.
//!
//! The comparison is of long-term average spectra over the speech only (frames within `SPEECH_RANGE_DB` of the
//! region's loud frames and well over its quietest), in five bands that the five equalisation bands work on. The
//! equalisation is found by applying it, measuring again and correcting, a few times over.

use crate::eq::{self, Eq};
use crate::project::model::*;
use crate::project::timeline::{self, starts};
use crate::render::Renderer;
use realfft::RealFftPlanner;
use serde::Serialize;
use std::path::Path;

/// How much of the chapter either side of a pickup it is matched to. A working value.
pub const CONTEXT_SECONDS: f64 = 8.0;
/// The least speech measured on each side for a match to be offered. A working value.
pub const MIN_SPEECH_SECONDS: f64 = 0.5;
/// Frames within this of a region's loud frames (its 90th percentile) count as speech.
pub const SPEECH_RANGE_DB: f64 = 20.0;
/// And they must stand this far over the quietest frames around (the room).
pub const ABOVE_ROOM_DB: f64 = 12.0;
/// Tone differences under this, in a band, are left alone. A working value.
pub const BAND_DB: f64 = 1.0;
/// The most a match's equalisation raises or lowers a band, and its level change. Working values.
pub const MAX_MATCH_EQ_DB: f64 = 8.0;
pub const MAX_MATCH_LEVEL_DB: f64 = 12.0;

/// The five bands: the equalisation band that works on each, and the frequencies measured for it.
pub const BANDS: [(EqShape, f64, f64, f64); 5] = [
    (EqShape::LowShelf, 150.0, 60.0, 200.0),
    (EqShape::Peak, 350.0, 200.0, 600.0),
    (EqShape::Peak, 1000.0, 600.0, 1600.0),
    (EqShape::Peak, 2800.0, 1600.0, 4500.0),
    (EqShape::HighShelf, 6000.0, 4500.0, 12000.0),
];

/// The bands in words, for the window.
pub const BAND_WORDS: [&str; 5] = ["low (below 200 Hz)", "low-mid (200 to 600 Hz)", "mid (600 Hz to 1.6 kHz)", "presence (1.6 to 4.5 kHz)", "air (above 4.5 kHz)"];

/// A region's speech: its level and the share of its sound in each band.
#[derive(Debug, Clone, PartialEq)]
struct Profile {
    level_db: f64,
    shape_db: [f64; 5],
    speech_seconds: f64,
}

fn frame_len(rate: u32) -> usize {
    ((rate as f64 * 0.043) as usize).next_power_of_two()
}

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * p).round() as usize]
}

/// Each frame's level (dB) and power spectrum, Hann windowed, half overlapped.
fn frames(x: &[f64], rate: u32) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = frame_len(rate);
    if x.len() < n {
        return (Vec::new(), Vec::new());
    }
    let w: Vec<f64> = (0..n).map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos()).collect();
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut input = vec![0f64; n];
    let mut out = fft.make_output_vec();
    let (mut levels, mut spectra) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at + n <= x.len() {
        let chunk = &x[at..at + n];
        levels.push(10.0 * (chunk.iter().map(|v| v * v).sum::<f64>() / n as f64).max(1e-20).log10());
        for k in 0..n {
            input[k] = chunk[k] * w[k];
        }
        if fft.process(&mut input, &mut out).is_ok() {
            spectra.push(out.iter().map(|c| c.norm_sqr()).collect());
        } else {
            spectra.push(vec![0.0; n / 2 + 1]);
        }
        at += n / 2;
    }
    (levels, spectra)
}

/// The speech in a region, measured against the room level `floor_db`; None if there is too little.
fn profile(x: &[f64], rate: u32, floor_db: f64) -> Option<Profile> {
    let (levels, spectra) = frames(x, rate);
    if levels.is_empty() {
        return None;
    }
    let n = frame_len(rate);
    let threshold = (percentile(&levels, 0.9) - SPEECH_RANGE_DB).max(floor_db + ABOVE_ROOM_DB);
    let speech: Vec<usize> = (0..levels.len()).filter(|&i| levels[i] >= threshold).collect();
    let speech_seconds = speech.len() as f64 * (n / 2) as f64 / rate as f64;
    if speech_seconds < MIN_SPEECH_SECONDS {
        return None;
    }
    let level_db = 10.0 * (speech.iter().map(|&i| 10f64.powf(levels[i] / 10.0)).sum::<f64>() / speech.len() as f64).log10();
    let hz = |k: usize| k as f64 * rate as f64 / n as f64;
    let mut band = [0f64; 5];
    let mut total = 0.0;
    for &i in &speech {
        for (k, p) in spectra[i].iter().enumerate() {
            let f = hz(k);
            if (BANDS[0].2..BANDS[4].3).contains(&f) {
                total += p;
            }
            if let Some(b) = BANDS.iter().position(|&(_, _, lo, hi)| (lo..hi).contains(&f)) {
                band[b] += p;
            }
        }
    }
    let shape_db = band.map(|b| 10.0 * (b.max(1e-30) / total.max(1e-30)).log10());
    Some(Profile { level_db, shape_db, speech_seconds })
}

fn median(v: &[f64]) -> f64 {
    percentile(v, 0.5)
}

fn bands_for(gains: &[f64; 5]) -> Vec<EqBand> {
    BANDS
        .iter()
        .zip(gains)
        .filter(|(_, g)| g.abs() >= 0.1)
        .map(|(&(shape, hz, ..), &g)| EqBand { shape, hz, gain_db: (g * 10.0).round() / 10.0, q: 1.0 })
        .collect()
}

fn filtered(x: &[f64], bands: &[EqBand], rate: u32) -> Vec<f64> {
    match Eq::new(bands, rate) {
        Some(mut e) => x.iter().map(|&v| e.run(v)).collect(),
        None => x.to_vec(),
    }
}

/// A suggested match, with what it was worked out from.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// The level change and equalisation to apply (none: it already matches).
    pub gain_db: f64,
    pub eq: Vec<EqBand>,
    /// How much louder the speech around is than the pickup's (dB).
    pub level_before_db: f64,
    /// Per band (as `BANDS`): how much more of its sound the speech around has than the pickup's, before and after.
    pub tone_before_db: Vec<f64>,
    pub tone_after_db: Vec<f64>,
    pub pickup_speech_seconds: f64,
    pub around_speech_seconds: f64,
}

impl Suggestion {
    /// Whether there is nothing to change.
    pub fn already_matches(&self) -> bool {
        self.gain_db == 0.0 && self.eq.is_empty()
    }
}

/// Works out the level change and equalisation that bring `pickup`'s speech to `around`'s, at `rate`.
pub fn suggest(pickup: &[f64], around: &[f64], rate: u32) -> Result<Suggestion, String> {
    let all: Vec<f64> = frames(pickup, rate).0.into_iter().chain(frames(around, rate).0).collect();
    if all.is_empty() {
        return Err("the pickup and the audio around it are too short to measure".into());
    }
    let floor = percentile(&all, 0.05);
    let a = profile(around, rate, floor).ok_or("there is too little speech around the pickup to match it to")?;
    let p = profile(pickup, rate, floor).ok_or("the pickup has too little speech to measure")?;
    let before: Vec<f64> = (0..5).map(|k| a.shape_db[k] - p.shape_db[k]).collect();
    // Shares of the sound move together when every band moves, so raising every band alike changes nothing in them:
    // a band is changed only where it differs from the typical band (the median), and the rest stay at 0 dB, which
    // leaves the overall level to the level change.
    let typical = median(&before);
    let active: Vec<bool> = before.iter().map(|d| (d - typical).abs() >= BAND_DB).collect();
    let mut gains = [0f64; 5];
    for k in 0..5 {
        if active[k] {
            gains[k] = (before[k] - typical).clamp(-MAX_MATCH_EQ_DB, MAX_MATCH_EQ_DB);
        }
    }
    // The bands overlap, so apply, measure again and correct, a few times over, each time against the bands left
    // alone (or all of them, when every band is changed).
    for _ in 0..5 {
        let y = filtered(pickup, &bands_for(&gains), rate);
        let Some(py) = profile(&y, rate, floor) else { break };
        let r: Vec<f64> = (0..5).map(|k| a.shape_db[k] - py.shape_db[k]).collect();
        let still: Vec<f64> = (0..5).filter(|&k| !active[k]).map(|k| r[k]).collect();
        let reference = if still.is_empty() { r.iter().sum::<f64>() / 5.0 } else { still.iter().sum::<f64>() / still.len() as f64 };
        for k in 0..5 {
            if active[k] {
                gains[k] = (gains[k] + r[k] - reference).clamp(-MAX_MATCH_EQ_DB, MAX_MATCH_EQ_DB);
            }
        }
        if still.is_empty() {
            let mean = gains.iter().sum::<f64>() / 5.0;
            gains.iter_mut().for_each(|g| *g -= mean);
        }
    }
    let eq = bands_for(&gains);
    let y = filtered(pickup, &eq, rate);
    let py = profile(&y, rate, floor).unwrap_or_else(|| p.clone());
    let level = a.level_db - py.level_db;
    let gain_db = if level.abs() < 0.25 { 0.0 } else { ((level * 10.0).round() / 10.0).clamp(-MAX_MATCH_LEVEL_DB, MAX_MATCH_LEVEL_DB) };
    Ok(Suggestion {
        gain_db,
        eq,
        level_before_db: a.level_db - p.level_db,
        tone_before_db: before,
        tone_after_db: (0..5).map(|k| a.shape_db[k] - py.shape_db[k]).collect(),
        pickup_speech_seconds: p.speech_seconds,
        around_speech_seconds: a.speech_seconds,
    })
}

/// A placed pickup in a chapter and its match: as it stands, and as suggested now.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PickupMatch {
    pub pickup: String,
    /// Its fix's piece of the chapter.
    pub from: u64,
    pub to: u64,
    /// The match it has now, if it was matched.
    pub matched: Option<ToneMatch>,
    /// The match suggested from the audio as it is (without any match it has), or why there is none.
    pub suggestion: Option<Suggestion>,
    pub refusal: Option<String>,
}

/// Where a placed pickup's fix is heard: the run of pieces of its take around its placed frame.
fn run_of(tl: &Timeline, p: &Pickup) -> Option<(usize, usize)> {
    let placed = p.placed.as_ref()?;
    let at = *timeline::positions_of(tl, &placed.take, placed.frame).first()?;
    let st = starts(&tl.segments);
    let i = st.iter().rposition(|&s| s <= at)?;
    let of_take = |s: &Segment| matches!(&s.source, Source::Take { take, .. } if *take == placed.take);
    let (mut a, mut b) = (i, i + 1);
    while a > 0 && of_take(&tl.segments[a - 1]) {
        a -= 1;
    }
    while b < tl.segments.len() && of_take(&tl.segments[b]) {
        b += 1;
    }
    Some((a, b))
}

fn render(root: &Path, m: &Manifest, tl: &Timeline, from: u64, to: u64) -> Result<Vec<f64>, String> {
    let mut r = Renderer::new(root, m, tl);
    let mut buf = vec![0f32; (to - from) as usize];
    r.render(from, &mut buf)?;
    Ok(buf.into_iter().map(|v| v as f64).collect())
}

/// One placed pickup's match, worked out from the chapter as it is.
pub fn for_pickup(root: &Path, m: &Manifest, section: &str, pickup: &str) -> Result<PickupMatch, String> {
    let p = m.pickups.iter().find(|p| p.id == pickup && p.section == section).ok_or("there is no such pickup in this chapter")?;
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let (a, b) = run_of(tl, p).ok_or("this pickup's fix is not in the chapter")?;
    let st = starts(&tl.segments);
    let (from, to) = (st[a], st[b - 1] + tl.segments[b - 1].len);
    let matched = tl.segments[a].tone_match.clone().filter(|t| t.pickup == p.id);
    // Measured without any match it has, so a second suggestion is not made on top of the first.
    let mut plain = tl.clone();
    plain.segments[a..b].iter_mut().for_each(|s| s.tone_match = None);
    let rate = tl.sample_rate;
    let context = (CONTEXT_SECONDS * rate as f64) as u64;
    let length = timeline::length(&tl.segments);
    let pickup_audio = render(root, m, &plain, from, to)?;
    let mut around = render(root, m, &plain, from.saturating_sub(context), from)?;
    around.extend(render(root, m, &plain, to, (to + context).min(length))?);
    let (suggestion, refusal) = match suggest(&pickup_audio, &around, rate) {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };
    Ok(PickupMatch { pickup: p.id.clone(), from, to, matched, suggestion, refusal })
}

/// Every placed pickup in a chapter, with its match.
pub fn scan(root: &Path, m: &Manifest, section: &str) -> Result<Vec<PickupMatch>, String> {
    let ids: Vec<String> = m
        .pickups
        .iter()
        .filter(|p| p.section == section && matches!(p.status, PickupStatus::Placed | PickupStatus::Verified) && p.placed.is_some())
        .map(|p| p.id.clone())
        .collect();
    let mut out = Vec::new();
    for id in ids {
        match for_pickup(root, m, section, &id) {
            Ok(pm) => out.push(pm),
            Err(e) if e.contains("not in the chapter") => {}
            Err(e) => return Err(e),
        }
    }
    out.sort_by_key(|p| p.from);
    Ok(out)
}

/// The edit that applies a pickup's suggested match.
pub fn edit(pm: &PickupMatch) -> Result<timeline::Edit, String> {
    let s = pm.suggestion.as_ref().ok_or_else(|| pm.refusal.clone().unwrap_or_else(|| "there is no match to apply".into()))?;
    if s.already_matches() {
        return Err("this pickup already matches the audio around it".into());
    }
    eq::check(&s.eq)?;
    Ok(timeline::Edit::Match { from: pm.from, to: pm.to, tone: Some(ToneMatch { pickup: pm.pickup.clone(), gain_db: s.gain_db, eq: s.eq.clone() }) })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const RATE: u32 = 48000;

    /// Speech-like phrases (a pitch gliding about `f0`, 20 harmonics falling away) with pauses, over a quiet room,
    /// `seconds` long; `seed` varies the pitch so two readings are different words, as it were.
    pub fn reading(seconds: f64, f0: f64, seed: u64) -> Vec<f64> {
        let n = (seconds * RATE as f64) as usize;
        let mut s = seed.wrapping_mul(2862933555777941757).wrapping_add(3037000493) | 1;
        let mut noise = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        let mut phase = 0.0;
        (0..n)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                // A syllable every 0.25 s, phrases of 1.6 s with 0.4 s pauses.
                let in_phrase = (t % 2.0) < 1.6;
                let swell = if in_phrase { (std::f64::consts::PI * (t % 0.25) / 0.25).sin().powi(2) } else { 0.0 };
                let f = f0 * (1.0 + 0.15 * (2.0 * std::f64::consts::PI * (0.7 + seed as f64 * 0.13) * t).sin());
                phase += 2.0 * std::f64::consts::PI * f / RATE as f64;
                let voice: f64 = (1..=20).map(|h| (h as f64 * phase).sin() / h as f64).sum();
                0.05 * swell * voice + 0.0003 * noise()
            })
            .collect()
    }

    fn tone_spread(s: &[f64]) -> f64 {
        s.iter().map(|d| d.abs()).fold(0.0, f64::max)
    }

    #[test]
    fn a_pickup_recorded_differently_is_brought_to_the_reading_around_it() {
        let around = reading(12.0, 140.0, 1);
        // The same voice another day: 4 dB quieter, warmer (+5 dB below 200 Hz) and duller (−4 dB of presence).
        let day2 = [EqBand { shape: EqShape::LowShelf, hz: 180.0, gain_db: 5.0, q: 1.0 }, EqBand { shape: EqShape::Peak, hz: 2800.0, gain_db: -4.0, q: 1.0 }];
        let pickup: Vec<f64> = filtered(&reading(3.0, 140.0, 2), &day2, RATE).iter().map(|v| v * 10f64.powf(-4.0 / 20.0)).collect();
        let s = suggest(&pickup, &around, RATE).unwrap();
        assert!(tone_spread(&s.tone_before_db) > 3.0, "{s:?}");
        assert!(tone_spread(&s.tone_after_db) < 1.0, "the tone is matched within 1 dB in every band: {s:?}");
        let low = s.eq.iter().find(|b| b.shape == EqShape::LowShelf).expect("the warmth is taken down");
        assert!(low.gain_db < -2.0, "{s:?}");
        let presence = s.eq.iter().find(|b| b.hz == 2800.0).expect("the presence is given back");
        assert!(presence.gain_db > 2.0, "{s:?}");
        // After the match, the pickup's speech is as loud as the reading's, within 0.5 dB.
        let matched: Vec<f64> = filtered(&pickup, &s.eq, RATE).iter().map(|v| v * 10f64.powf(s.gain_db / 20.0)).collect();
        let all: Vec<f64> = frames(&matched, RATE).0.into_iter().chain(frames(&around, RATE).0).collect();
        let floor = percentile(&all, 0.05);
        let (a, p) = (profile(&around, RATE, floor).unwrap(), profile(&matched, RATE, floor).unwrap());
        assert!((a.level_db - p.level_db).abs() < 0.5, "{} against {}", p.level_db, a.level_db);
    }

    #[test]
    fn a_pickup_from_the_same_session_is_left_alone_and_too_little_speech_is_said() {
        let around = reading(12.0, 140.0, 1);
        let same = reading(3.0, 140.0, 2);
        let s = suggest(&same, &around, RATE).unwrap();
        assert!(s.eq.len() <= 1 && s.eq.iter().all(|b| b.gain_db.abs() < 2.0), "different words, same voice and room: {s:?}");
        assert!(s.gain_db.abs() < 1.0, "{s:?}");
        let room: Vec<f64> = around.iter().map(|_| 0.0003).collect();
        assert!(suggest(&same, &room, RATE).unwrap_err().contains("too little speech around"));
        assert!(suggest(&same[..RATE as usize / 4], &around, RATE).unwrap_err().contains("too little speech"));
    }
}
