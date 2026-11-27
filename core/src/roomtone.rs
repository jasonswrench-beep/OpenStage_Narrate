//! Room tone and the noise floor (checklist 1.04).
//!
//! The noise floor is the RMS of a representative quiet region: room tone the narrator recorded, between or around
//! the reading. The region can be chosen by a person or found automatically. The finder declines rather than guesses:
//! it reports digital silence (which proves nothing about the room), not enough evidence (no stretch clearly quieter
//! than the reading), or intermittent noise in the quiet stretch (which a person must hear) as separate outcomes,
//! always with the region it looked at so it can be played.

use crate::analysis::{Analysis, Region};
use crate::measure;

/// Length of the blocks the finder compares (ACX-style meters read room tone over about half a second).
pub const BLOCK_SECONDS: f64 = 0.5;
/// How far apart block starts are.
pub const HOP_SECONDS: f64 = 0.1;
/// The quietest stretch must be at least this far below the file's RMS to count as room tone rather than reading.
pub const MIN_GAP_BELOW_PROGRAMME_DB: f64 = 12.0;
/// Blocks within this many dB of the quietest join it in the measured region.
pub const REGION_SPREAD_DB: f64 = 3.0;
/// A 10 ms window this far above the region's own level means a transient in the room tone (a click, a knock).
pub const TRANSIENT_DB: f64 = 12.0;
/// How many of the quietest stretches the finder tries before deciding the room tone is intermittent.
pub const CANDIDATES: usize = 40;
/// A steady stretch may stand for the room only if it is within this many dB of the quietest stretch.
pub const STEADY_WITHIN_DB: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionSource {
    Automatic,
    Chosen,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum NoiseFloor {
    /// Steady room tone was measured.
    Measured { rms_db: f64, region: Region, source: RegionSource },
    /// The quiet stretch holds sudden noise; its RMS is given but a person must listen.
    Intermittent { rms_db: f64, loudest_window_db: f64, region: Region, source: RegionSource },
    /// No stretch is clearly room tone.
    Insufficient { reason: String, quietest_db: Option<f64>, region: Option<Region> },
}

impl NoiseFloor {
    pub fn region(&self) -> Option<Region> {
        match self {
            NoiseFloor::Measured { region, .. } | NoiseFloor::Intermittent { region, .. } => Some(*region),
            NoiseFloor::Insufficient { region, .. } => *region,
        }
    }
    pub fn rms_db(&self) -> Option<f64> {
        match self {
            NoiseFloor::Measured { rms_db, .. } | NoiseFloor::Intermittent { rms_db, .. } => Some(*rms_db),
            NoiseFloor::Insufficient { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RoomTone {
    pub noise_floor: NoiseFloor,
    /// Stretches of pure digital silence (every sample zero) of 0.1 s or more. ACX asks for room tone, and silence
    /// says nothing about the room's noise.
    pub digital_silence: Vec<Region>,
}

/// Runs of windows that are exactly zero, at least `min_windows` long.
fn silent_runs(a: &Analysis, min_windows: usize) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    for i in 0..=a.window_count() {
        let zero = i < a.window_count() && a.window_sums[i] == 0.0;
        match (zero, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min_windows {
                    runs.push((s, i));
                }
                start = None;
            }
            _ => {}
        }
    }
    runs
}

/// Checks a region's windows for a transient; returns the loudest window if one stands out.
fn transient(a: &Analysis, from: usize, to: usize, region_db: f64) -> Option<f64> {
    let loudest = (from..to).map(|i| a.window_db(i)).fold(measure::FLOOR_DB, f64::max);
    (loudest > region_db + TRANSIENT_DB).then_some(loudest)
}

/// Measures the noise floor over a region a person chose.
pub fn measure_region(a: &Analysis, region: Region) -> NoiseFloor {
    let (from, to) = a.region_windows(region);
    if to <= from {
        return NoiseFloor::Insufficient { reason: "the chosen region is empty".into(), quietest_db: None, region: Some(region) };
    }
    let rms_db = a.region_rms_db(region);
    if (from..to).all(|i| a.window_sums[i] == 0.0) {
        return NoiseFloor::Insufficient {
            reason: "the chosen region is pure digital silence, which says nothing about the room's noise".into(),
            quietest_db: Some(rms_db),
            region: Some(region),
        };
    }
    match transient(a, from, to, rms_db) {
        Some(loudest) => NoiseFloor::Intermittent { rms_db, loudest_window_db: loudest, region, source: RegionSource::Chosen },
        None => NoiseFloor::Measured { rms_db, region, source: RegionSource::Chosen },
    }
}

/// Finds room tone automatically and measures it.
pub fn find(a: &Analysis) -> RoomTone {
    let digital_silence = silent_runs(a, (0.1 / a.window_seconds).round() as usize)
        .into_iter()
        .map(|(s, e)| a.windows_region(s, e))
        .collect();
    RoomTone { noise_floor: find_noise_floor(a), digital_silence }
}

fn find_noise_floor(a: &Analysis) -> NoiseFloor {
    let block = (BLOCK_SECONDS / a.window_seconds).round() as usize;
    let hop = (HOP_SECONDS / a.window_seconds).round() as usize;
    if a.window_count() < block {
        return NoiseFloor::Insufficient {
            reason: format!("the file is shorter than the {BLOCK_SECONDS} s needed to measure room tone"),
            quietest_db: None,
            region: None,
        };
    }
    // Candidate blocks: none may touch digital silence, which would pull the reading down falsely.
    let mut blocks: Vec<(usize, f64)> = Vec::new();
    let mut s = 0;
    while s + block <= a.window_count() {
        if (s..s + block).all(|i| a.window_sums[i] > 0.0) {
            blocks.push((s, a.span_mean_square(s, s + block)));
        }
        s += hop;
    }
    let Some(&(q_start, q_ms)) = blocks.iter().min_by(|x, y| x.1.total_cmp(&y.1)) else {
        return NoiseFloor::Insufficient {
            reason: "there is no half-second of room tone: every quiet stretch is digital silence or too short".into(),
            quietest_db: None,
            region: None,
        };
    };
    let quietest_db = measure::to_db(q_ms.sqrt());
    if quietest_db > a.rms_db - MIN_GAP_BELOW_PROGRAMME_DB {
        return NoiseFloor::Insufficient {
            reason: format!(
                "no stretch is clearly quieter than the reading (the quietest half-second is {quietest_db:.2} dB, the whole file {:.2} dB); choose a region of room tone to measure",
                a.rms_db
            ),
            quietest_db: Some(quietest_db),
            region: Some(a.windows_region(q_start, q_start + block)),
        };
    }
    // Try the quietest stretches in turn and measure the first steady one: a tick in one gap does not make the room
    // noisy. Only when every quiet stretch holds a sudden sound is the result "intermittent". A stretch may stand for
    // the room only if it is within `STEADY_WITHIN_DB` of the quietest.
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by(|&x, &y| blocks[x].1.total_cmp(&blocks[y].1));
    let quietest = q_ms;
    let mut tried: Vec<(usize, usize)> = Vec::new();
    let mut first: Option<NoiseFloor> = None;
    for &idx in order.iter().take(CANDIDATES) {
        let (b_start, b_ms) = blocks[idx];
        if tried.iter().any(|&(f, t)| b_start < t && b_start + block > f) {
            continue;
        }
        if to_db(b_ms) > to_db(quietest) + STEADY_WITHIN_DB {
            break;
        }
        // Grow the region over neighbouring blocks at nearly the same level, so the reading covers the whole stretch.
        let limit = b_ms * 10f64.powf(REGION_SPREAD_DB / 10.0);
        let (mut lo, mut hi) = (idx, idx);
        while lo > 0 && blocks[lo - 1].0 + hop == blocks[lo].0 && blocks[lo - 1].1 <= limit {
            lo -= 1;
        }
        while hi + 1 < blocks.len() && blocks[hi].0 + hop == blocks[hi + 1].0 && blocks[hi + 1].1 <= limit {
            hi += 1;
        }
        let (from, to) = (blocks[lo].0, blocks[hi].0 + block);
        tried.push((from, to));
        let region = a.windows_region(from, to);
        let rms_db = a.region_rms_db(region);
        match transient(a, from, to, rms_db) {
            None => return NoiseFloor::Measured { rms_db, region, source: RegionSource::Automatic },
            Some(loudest) => {
                first.get_or_insert(NoiseFloor::Intermittent { rms_db, loudest_window_db: loudest, region, source: RegionSource::Automatic });
            }
        }
    }
    first.expect("the quietest block is always tried")
}

fn to_db(mean_square: f64) -> f64 {
    measure::to_db(mean_square.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyse;
    use crate::fixtures::{Fixture, Segment};
    use crate::wav::{SampleKind, WavFormat};

    fn render(segments: Vec<Segment>) -> Analysis {
        let f = Fixture {
            name: "t",
            purpose: "",
            format: WavFormat { sample_rate: 44100, channels: 1, bits_per_sample: 32, kind: SampleKind::Float },
            segments,
            large: false,
        };
        analyse(&f.render(), 44100, 1)
    }
    fn tone(seconds: f64) -> Segment {
        Segment::Sine { seconds, hz: 440.0, rms_db: -20.0 }
    }
    fn room(seconds: f64, rms_db: f64) -> Segment {
        Segment::Noise { seconds, rms_db, seed: 11 }
    }

    #[test]
    fn steady_room_tone_is_found_and_measured() {
        let a = render(vec![room(2.0, -65.0), tone(5.0), room(1.0, -64.0)]);
        let rt = find(&a);
        let NoiseFloor::Measured { rms_db, region, source } = rt.noise_floor else { panic!("{:?}", rt.noise_floor) };
        assert_eq!(source, RegionSource::Automatic);
        assert!((rms_db + 65.0).abs() < 0.1, "{rms_db}");
        assert!(region.start_seconds < 0.2 && region.end_seconds > 1.8 && region.end_seconds <= 2.0, "{region:?}");
        assert!(rt.digital_silence.is_empty());
    }

    #[test]
    fn digital_silence_is_not_a_noise_floor() {
        let a = render(vec![Segment::Silence { seconds: 1.0 }, tone(3.0), Segment::Silence { seconds: 1.0 }]);
        let rt = find(&a);
        assert_eq!(rt.digital_silence, vec![Region::new(0.0, 1.0), Region::new(4.0, 5.0)]);
        assert!(matches!(rt.noise_floor, NoiseFloor::Insufficient { .. }), "{:?}", rt.noise_floor);
        // With real room tone as well, the room tone is measured and the silence still reported.
        let a = render(vec![Segment::Silence { seconds: 1.0 }, room(1.0, -70.0), tone(3.0)]);
        let rt = find(&a);
        assert!((rt.noise_floor.rms_db().unwrap() + 70.0).abs() < 0.1);
        assert_eq!(rt.digital_silence.len(), 1);
    }

    #[test]
    fn continuous_reading_is_insufficient() {
        let a = render(vec![tone(4.0)]);
        assert!(matches!(find(&a).noise_floor, NoiseFloor::Insufficient { quietest_db: Some(_), .. }));
    }

    #[test]
    fn a_click_in_the_room_tone_needs_listening() {
        let a = render(vec![
            room(1.0, -66.0),
            Segment::Sine { seconds: 0.02, hz: 3000.0, rms_db: -30.0 },
            room(1.0, -66.0),
            tone(4.0),
        ]);
        let nf = find(&a).noise_floor;
        // The finder picks a steady stretch beside the click...
        assert!(matches!(nf, NoiseFloor::Measured { .. }), "{nf:?}");
        // ...but a person choosing the whole stretch is told it is not steady.
        let chosen = measure_region(&a, Region::new(0.0, 2.02));
        assert!(matches!(chosen, NoiseFloor::Intermittent { source: RegionSource::Chosen, .. }), "{chosen:?}");
    }

    #[test]
    fn a_tick_in_the_quietest_gap_does_not_hide_steady_room_tone() {
        // The quietest gap (-72 dB) holds a tick; a second gap at -70 dB is steady. The steady one is measured.
        let tick = Segment::Sine { seconds: 0.01, hz: 3000.0, rms_db: -55.0 };
        let a = render(vec![
            Segment::Noise { seconds: 0.7, rms_db: -72.0, seed: 4 },
            tick,
            Segment::Noise { seconds: 0.7, rms_db: -72.0, seed: 5 },
            tone(3.0),
            Segment::Noise { seconds: 1.5, rms_db: -70.0, seed: 6 },
            tone(3.0),
        ]);
        let nf = find(&a).noise_floor;
        let NoiseFloor::Measured { rms_db, region, .. } = nf else { panic!("{nf:?}") };
        assert!(region.start_seconds >= 4.4, "measured the steady gap, not the ticking one: {region:?}");
        assert!((rms_db + 70.0).abs() < 0.2, "{rms_db}");
    }

    #[test]
    fn ticks_in_every_gap_are_intermittent() {
        let tick = || Segment::Sine { seconds: 0.01, hz: 3000.0, rms_db: -50.0 };
        let gap = |seed| Segment::Noise { seconds: 0.3, rms_db: -70.0, seed };
        let a = render(vec![gap(1), tick(), gap(2), tone(3.0), gap(3), tick(), gap(4), tone(3.0), gap(5), tick(), gap(6), tone(2.0)]);
        assert!(matches!(find(&a).noise_floor, NoiseFloor::Intermittent { .. }), "{:?}", find(&a).noise_floor);
    }

    #[test]
    fn room_tone_with_hum_throughout_is_intermittent_free_and_measured() {
        // Steady hum is steady: it measures, and a hum at -50 dB is reported at that level (and will fail -60).
        let a = render(vec![Segment::Sine { seconds: 2.0, hz: 60.0, rms_db: -50.0 }, tone(4.0)]);
        let nf = find(&a).noise_floor;
        assert!((nf.rms_db().unwrap() + 50.0).abs() < 0.2, "{nf:?}");
    }

    #[test]
    fn a_chosen_region_is_measured_exactly() {
        let a = render(vec![room(2.0, -60.0), tone(3.0)]);
        let nf = measure_region(&a, Region::new(0.0, 2.0));
        assert!((nf.rms_db().unwrap() + 60.0).abs() < 1e-4, "{nf:?}");
    }
}
