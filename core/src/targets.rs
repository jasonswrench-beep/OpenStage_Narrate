//! Delivery targets (checklist 7.03): from a chapter's measured level, peak and room tone, the level trim that brings
//! it near the destination's loudness with margin under its peak limit, and what cannot be met without audibly
//! changing the read. The limits come from the profile (`acx.file.rms`, `acx.file.peak`, `acx.file.noise_floor`),
//! never from constants here; the margins and the "audible" threshold below are this program's working values, to be
//! tuned by listening (phase 07 evidence).

use crate::analysis::Analysis;
use crate::profile::{Comparator, Profile};
use crate::roomtone::NoiseFloor;

/// How far under the profile's peak limit the limiter's ceiling sits before encoding: MP3 encoding can raise sample
/// peaks, and the delivered file is what is checked (7.07).
pub const PEAK_MARGIN_DB: f64 = 1.0;
/// How far under the noise-floor limit the room tone should stay after the level is raised.
pub const FLOOR_MARGIN_DB: f64 = 2.0;
/// How far inside the loudness range the level must land, at least.
pub const RMS_MARGIN_DB: f64 = 0.5;
/// More limiting than this on the loudest moments is likely to be heard: the chapter is flagged for listening.
pub const AUDIBLE_LIMITING_DB: f64 = 6.0;
/// When the noise reduction turns the voice itself down by more than this, the voice may sound changed: the chapter
/// is flagged for listening (checklist 7b.01).
pub const AUDIBLE_VOICE_CHANGE_DB: f64 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Targets {
    pub rms_min_db: f64,
    pub rms_max_db: f64,
    pub rms_target_db: f64,
    pub peak_limit_db: f64,
    pub floor_limit_db: f64,
    /// The limiter's ceiling the program suggests: the peak limit less the margin.
    pub ceiling_db: f64,
}

impl Targets {
    pub fn from_profile(p: &Profile) -> Result<Self, String> {
        let between = |id: &str| match p.rule(id).map(|r| &r.comparator) {
            Some(Comparator::Between { min, max }) => Ok((*min, *max)),
            _ => Err(format!("the profile has no range for {id}")),
        };
        let at_most = |id: &str| match p.rule(id).map(|r| &r.comparator) {
            Some(Comparator::AtMost { value }) => Ok(*value),
            _ => Err(format!("the profile has no limit for {id}")),
        };
        let (rms_min_db, rms_max_db) = between("acx.file.rms")?;
        let peak_limit_db = at_most("acx.file.peak")?;
        let floor_limit_db = at_most("acx.file.noise_floor")?;
        Ok(Self { rms_min_db, rms_max_db, rms_target_db: (rms_min_db + rms_max_db) / 2.0 + 0.5, peak_limit_db, floor_limit_db, ceiling_db: peak_limit_db - PEAK_MARGIN_DB })
    }
}

/// A suggestion for one chapter.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Plan {
    /// The level trim to set (dB), added to the preset's gain.
    pub trim_db: f64,
    /// The level expected after the trim (before the limiter, which lowers it only slightly).
    pub expected_rms_db: f64,
    /// How much the limiter will turn the loudest moment down, at the suggested ceiling.
    pub limiting_db: f64,
    /// The room tone's level after the trim, if it could be measured.
    pub expected_floor_db: Option<f64>,
    /// What needs a person, in words. Empty when the targets can be met without audible change.
    pub attention: Vec<String>,
    /// The chapter's room tone as recorded, before any stage (checklist 7b.01), if it could be measured.
    pub floor_before_db: Option<f64>,
    /// The room-tone take the noise reduction and expander were set from, if they ran.
    pub room_tone: Option<String>,
    /// How much the noise reduction turned the voice itself down (dB), if it ran and heard speech.
    pub voice_change_db: Option<f64>,
    /// The frequencies mains hum is removed at (checklist 7b.07): empty when the preset does not remove hum or none
    /// was found in the room tone.
    pub hum_removed_hz: Vec<f64>,
    /// Whether hum was looked for in the room tone: the preset removes hum and an approved room tone was there.
    pub hum_looked_for: bool,
}

fn r1(x: f64) -> String {
    format!("{x:.1}")
}

/// The suggestion for audio measured as it will be mastered but without the trim and the limiter (`a`, `floor`).
/// `limiter_ceiling_db` is the preset's limiter, or None if it has none.
pub fn plan(a: &Analysis, floor: &NoiseFloor, t: &Targets, limiter_ceiling_db: Option<f64>) -> Plan {
    let mut attention = Vec::new();
    let mut trim = t.rms_target_db - a.rms_db;
    let lowest = t.rms_min_db + RMS_MARGIN_DB - a.rms_db;
    let floor_db = floor.rms_db().filter(|_| matches!(floor, NoiseFloor::Measured { .. }));
    match (floor, floor_db) {
        (_, Some(f)) => {
            let most = t.floor_limit_db - FLOOR_MARGIN_DB - f;
            if trim > most {
                if lowest > most {
                    attention.push(format!(
                        "the room tone ({} dB) would be {} dB once the chapter is loud enough ({} dB RMS), over the {} dB limit: reduce the noise or record again",
                        r1(f),
                        r1(f + lowest),
                        r1(t.rms_min_db + RMS_MARGIN_DB),
                        r1(t.floor_limit_db)
                    ));
                    trim = lowest;
                } else {
                    trim = most;
                }
            }
        }
        (NoiseFloor::Intermittent { .. }, _) => attention.push("the quietest stretch has sudden noises in it, so the noise floor after the level change needs listening".into()),
        _ => attention.push("no clear room tone was found, so the noise floor after the level change could not be worked out; listen to the pauses".into()),
    }
    let ceiling = limiter_ceiling_db.unwrap_or(t.ceiling_db);
    let peak_after = a.sample_peak_db + trim;
    let limiting = (peak_after - ceiling).max(0.0);
    if limiting > 0.0 && limiter_ceiling_db.is_none() {
        attention.push(format!("the loudest moment would reach {} dBFS: add a limiter to the preset (ceiling {} dBFS)", r1(peak_after), r1(t.ceiling_db)));
    }
    if limiter_ceiling_db.is_some_and(|c| c > t.ceiling_db) {
        attention.push(format!("the limiter's ceiling is above {} dBFS, which leaves little margin for encoding", r1(t.ceiling_db)));
    }
    if limiting > AUDIBLE_LIMITING_DB {
        attention.push(format!("the loudest moments would be turned down by {} dB, which may be heard: listen to them, or lower them by editing", r1(limiting)));
    }
    Plan { trim_db: trim, expected_rms_db: a.rms_db + trim, limiting_db: limiting, expected_floor_db: floor_db.map(|f| f + trim), attention, floor_before_db: None, room_tone: None, voice_change_db: None, hum_removed_hz: Vec::new(), hum_looked_for: false }
}

/// Words for a noise reduction that turned the voice down enough to be heard, if it did.
pub fn voice_change_words(voice_change_db: Option<f64>) -> Option<String> {
    voice_change_db.filter(|v| -v > AUDIBLE_VOICE_CHANGE_DB).map(|v| format!("the noise reduction turned the voice itself down by {} dB, which may change how it sounds: listen to it, or lower the reduction", r1(-v)))
}

/// What a mastered file's own measurements say against the targets, in words (empty when all is within them).
pub fn assess(rms_db: f64, sample_peak_db: f64, floor_db: Option<f64>, t: &Targets) -> Vec<String> {
    let mut out = Vec::new();
    if rms_db < t.rms_min_db || rms_db > t.rms_max_db {
        out.push(format!("level {} dB RMS is outside {} to {} dB", r1(rms_db), r1(t.rms_min_db), r1(t.rms_max_db)));
    }
    if sample_peak_db > t.ceiling_db {
        out.push(format!("peak {} dBFS leaves less than {} dB under the {} dBFS limit for encoding", r1(sample_peak_db), r1(PEAK_MARGIN_DB), r1(t.peak_limit_db)));
    }
    match floor_db {
        Some(f) if f > t.floor_limit_db => out.push(format!("room tone {} dB is over the {} dB limit", r1(f), r1(t.floor_limit_db))),
        Some(_) => {}
        None => out.push("the room tone could not be measured cleanly: listen to the pauses".into()),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyse;
    use crate::roomtone;

    const RATE: u32 = 44100;

    /// Speech-like: a second of room tone, then bursts of tone with pauses of room tone between.
    fn reading(level: f32, floor: f32, peak: f32) -> Vec<f32> {
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let mut x = Vec::new();
        for k in 0..RATE as usize {
            let _ = k;
            x.push(floor * noise());
        }
        for s in 0..8 {
            for k in 0..RATE as usize {
                x.push(level * (k as f32 * 0.03).sin() + floor * noise());
            }
            for _ in 0..RATE as usize / 2 {
                x.push(floor * noise());
            }
            if s == 3 {
                let n = x.len();
                x[n - RATE as usize] = peak;
            }
        }
        x
    }

    fn targets() -> Targets {
        Targets::from_profile(&Profile::acx()).unwrap()
    }

    #[test]
    fn the_limits_come_from_the_profile() {
        let t = targets();
        assert_eq!((t.rms_min_db, t.rms_max_db, t.peak_limit_db, t.floor_limit_db), (-23.0, -18.0, -3.0, -60.0));
        assert_eq!(t.ceiling_db, -4.0);
        assert!((t.rms_target_db + 20.0).abs() < 1e-9);
    }

    #[test]
    fn a_quiet_clean_reading_is_raised_to_the_target() {
        let x = reading(0.05, 0.0002, 0.2);
        let a = analyse(&x, RATE, 1);
        let rt = roomtone::find(&a);
        let p = plan(&a, &rt.noise_floor, &targets(), Some(-4.0));
        assert!(p.attention.is_empty(), "{:?}", p.attention);
        assert!((p.expected_rms_db + 20.0).abs() < 1e-9);
        assert!(p.expected_floor_db.unwrap() < -62.0);
    }

    #[test]
    fn a_noisy_room_cannot_be_raised_far_enough_and_says_so() {
        let x = reading(0.02, 0.003, 0.1);
        let a = analyse(&x, RATE, 1);
        let rt = roomtone::find(&a);
        let p = plan(&a, &rt.noise_floor, &targets(), Some(-4.0));
        assert!(p.attention.iter().any(|w| w.contains("reduce the noise")), "{:?}", p.attention);
        assert!((p.expected_rms_db - (-22.5)).abs() < 1e-9, "the level only reaches the edge of the range");
    }

    #[test]
    fn heavy_limiting_and_a_missing_limiter_are_flagged() {
        let x = reading(0.03, 0.0002, 0.99);
        let a = analyse(&x, RATE, 1);
        let rt = roomtone::find(&a);
        let p = plan(&a, &rt.noise_floor, &targets(), None);
        assert!(p.attention.iter().any(|w| w.contains("add a limiter")), "{:?}", p.attention);
        assert!(p.attention.iter().any(|w| w.contains("may be heard")), "{:?}", p.attention);
    }

    #[test]
    fn assessing_a_finished_file() {
        let t = targets();
        assert!(assess(-20.0, -4.5, Some(-70.0), &t).is_empty());
        assert_eq!(assess(-24.0, -3.5, Some(-55.0), &t).len(), 3);
        assert_eq!(assess(-20.0, -4.5, None, &t).len(), 1);
    }
}
