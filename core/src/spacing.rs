//! Head and tail spacing (checklist 1.05): how much room tone comes before the first audible content and after the
//! last, with how sure the estimate is, and a way for a person to set the boundaries themselves.
//!
//! The content threshold sits between the room tone and the reading: never more than 12 dB above the room tone, so
//! a soft first word or a quiet entrance counts as content. A boundary must be followed (or preceded) by more
//! audible windows than not, so a single click is not taken for the first word. The estimate is **low confidence**
//! when the reading is not clearly louder than the room tone, or when the audio just outside a boundary is not
//! room tone; rules then ask for a person to listen rather than deciding.

use crate::analysis::{Analysis, Region};

/// At most this far above the room tone, a window counts as content.
pub const MAX_THRESHOLD_ABOVE_ROOM_DB: f64 = 12.0;
/// Below this separation between reading and room tone, boundaries are not trusted.
pub const MIN_SEPARATION_DB: f64 = 20.0;
/// The room-tone level assumed for the threshold when the file's quiet parts are digital silence.
pub const SILENCE_REFERENCE_DB: f64 = -90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Low,
    /// Set by a person.
    Chosen,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Spacing {
    pub head_seconds: f64,
    pub tail_seconds: f64,
    /// The audible content, from its first to its last sound. None when nothing audible was found.
    pub content: Option<Region>,
    /// How sure each end is; they are judged separately (a file can start cleanly and end in a click).
    pub head_confidence: Confidence,
    pub tail_confidence: Confidence,
    pub threshold_db: f64,
    /// Why an end's confidence is low, in words.
    pub head_note: Option<String>,
    pub tail_note: Option<String>,
}

/// An end that is already within this many dB of the reading's level in its first (or last) 10 ms starts (or ends)
/// with the reading itself: there is no room tone there, whatever the room sounds like.
pub const ABRUPT_WITHIN_DB: f64 = 6.0;

/// A short sound outside the reading puts the edge in doubt only if it is within this many dB of the reading's level
/// (a word fragment, a loud click). Real rooms flicker by 10 to 20 dB in single 10 ms windows, far below the reading;
/// those do not move the edge. A sustained sound, such as a breath before the first word, is audible, so it counts
/// as the start (or end) of the reading. (Learned from the owner's narration, 2026-11-27: the first rule, any 10 ms
/// window 12 dB above the room tone, sent most real files to review over inaudible flicker.)
pub const DOUBT_WITHIN_READING_DB: f64 = 30.0;

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return crate::measure::FLOOR_DB;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// Estimates the spacing. `room_tone_db` is the measured noise floor when there is one.
pub fn estimate(a: &Analysis, room_tone_db: Option<f64>) -> Spacing {
    let n = a.window_count();
    let mut levels: Vec<f64> = (0..n).map(|i| a.window_db(i)).collect();
    let db = levels.clone();
    levels.sort_by(|x, y| x.total_cmp(y));
    let room = room_tone_db.unwrap_or_else(|| percentile(&levels, 0.05)).max(SILENCE_REFERENCE_DB);
    let reading = percentile(&levels, 0.90);
    let separation = reading - room;
    let threshold = room + MAX_THRESHOLD_ABOVE_ROOM_DB.min((separation / 2.0).max(3.0));
    let loud = |i: usize| db[i] >= threshold;

    // First window that is loud, with most of the next five loud too; the same backwards for the end.
    let sustained = |from: usize, forward: bool| -> bool {
        let idx: Vec<usize> = if forward { (from..(from + 5).min(n)).collect() } else { (from.saturating_sub(4)..=from).collect() };
        idx.iter().filter(|&&i| loud(i)).count() * 2 > idx.len()
    };
    let abrupt_head = n > 0 && db[0] >= reading - ABRUPT_WITHIN_DB;
    let abrupt_tail = n > 0 && db[n - 1] >= reading - ABRUPT_WITHIN_DB;
    let first = if abrupt_head { Some(0) } else { (0..n).find(|&i| loud(i) && sustained(i, true)) };
    let last = if abrupt_tail { Some(n - 1) } else { (0..n).rev().find(|&i| loud(i) && sustained(i, false)) };

    let (Some(first), Some(last)) = (first, last) else {
        let note = Some("nothing in the file stands out from its quietest parts, so no reading was found".to_string());
        return Spacing {
            head_seconds: a.duration_seconds,
            tail_seconds: a.duration_seconds,
            content: None,
            head_confidence: Confidence::Low,
            tail_confidence: Confidence::Low,
            threshold_db: threshold,
            head_note: note.clone(),
            tail_note: note,
        };
    };
    let content = Region::new(first as f64 * a.window_seconds, a.windows_region(last, last + 1).end_seconds);

    // Each end is judged on its own: is the reading clearly louder than the room, and is everything outside it room
    // tone (no window far above the room tone)?
    let judge = |abrupt: bool, outside: &mut dyn Iterator<Item = usize>| -> (Confidence, Option<String>) {
        if abrupt {
            return (Confidence::High, None);
        }
        let mut notes = Vec::new();
        if separation < MIN_SEPARATION_DB {
            notes.push(format!("the reading is only {separation:.1} dB above the room tone, so its edges are hard to place"));
        }
        // Runs of windows above the threshold outside the reading: only those nearly as loud as the reading count.
        let mut near = 0;
        let mut run: Option<f64> = None;
        for i in outside.map(Some).chain(std::iter::once(None)) {
            match (i.filter(|&i| db[i] >= threshold), run) {
                (Some(i), r) => run = Some(r.unwrap_or(f64::MIN).max(db[i])),
                (None, Some(peak)) => {
                    if peak >= reading - DOUBT_WITHIN_READING_DB {
                        near += 1;
                    }
                    run = None;
                }
                (None, None) => {}
            }
        }
        if near > 0 {
            notes.push(format!("{near} sound(s) outside the reading nearly as loud as it (a cut-off word or a loud click?)"));
        }
        if notes.is_empty() { (Confidence::High, None) } else { (Confidence::Low, Some(notes.join("; "))) }
    };
    let (head_confidence, head_note) = judge(abrupt_head, &mut (0..first));
    let (tail_confidence, tail_note) = judge(abrupt_tail, &mut (last + 1..n));
    Spacing {
        head_seconds: content.start_seconds,
        tail_seconds: a.duration_seconds - content.end_seconds,
        content: Some(content),
        head_confidence,
        tail_confidence,
        threshold_db: threshold,
        head_note,
        tail_note,
    }
}

/// Spacing from boundaries a person set after listening.
pub fn chosen(a: &Analysis, content: Region) -> Spacing {
    let start = content.start_seconds.clamp(0.0, a.duration_seconds);
    let end = content.end_seconds.clamp(start, a.duration_seconds);
    Spacing {
        head_seconds: start,
        tail_seconds: a.duration_seconds - end,
        content: Some(Region::new(start, end)),
        head_confidence: Confidence::Chosen,
        tail_confidence: Confidence::Chosen,
        threshold_db: f64::NAN,
        head_note: None,
        tail_note: None,
    }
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
    fn room(seconds: f64) -> Segment {
        Segment::Noise { seconds, rms_db: -65.0, seed: 5 }
    }
    fn tone(seconds: f64, rms_db: f64) -> Segment {
        Segment::Sine { seconds, hz: 440.0, rms_db }
    }

    #[test]
    fn exact_head_and_tail() {
        let a = render(vec![room(1.0), tone(6.0, -20.0), room(2.5)]);
        let s = estimate(&a, Some(-65.0));
        assert_eq!((s.head_confidence, s.tail_confidence), (Confidence::High, Confidence::High), "{:?}", s.head_note);
        assert!((s.head_seconds - 1.0).abs() < 1e-9, "{}", s.head_seconds);
        assert!((s.tail_seconds - 2.5).abs() < 1e-9, "{}", s.tail_seconds);
    }

    #[test]
    fn a_soft_first_word_is_content() {
        // A quiet entrance 30 dB below the reading but 25 dB above the room tone.
        let a = render(vec![room(1.5), tone(0.4, -40.0), tone(5.0, -18.0), room(2.0)]);
        let s = estimate(&a, Some(-65.0));
        assert!((s.head_seconds - 1.5).abs() < 0.011, "{}", s.head_seconds);
    }

    #[test]
    fn a_click_is_not_the_first_word_and_lowers_confidence() {
        let a = render(vec![room(0.5), Segment::Sine { seconds: 0.01, hz: 2000.0, rms_db: -25.0 }, room(1.0), tone(4.0, -20.0), room(1.0)]);
        let s = estimate(&a, Some(-65.0));
        assert!((s.head_seconds - 1.51).abs() < 0.011, "{}", s.head_seconds);
        assert_eq!(s.head_confidence, Confidence::Low);
        assert_eq!(s.tail_confidence, Confidence::High, "the clean end is still trusted");
        assert!(s.head_note.unwrap().contains("nearly as loud"));
    }

    #[test]
    fn room_flicker_far_below_the_reading_does_not_raise_doubt() {
        // Single 10 ms ticks 15 dB above the room tone, 30 dB and more below the reading: the edges stand.
        let tick = |rms_db| Segment::Sine { seconds: 0.01, hz: 3000.0, rms_db };
        let a = render(vec![room(0.6), tick(-50.0), room(0.6), tone(4.0, -20.0), room(0.7), tick(-51.0), room(0.6)]);
        let s = estimate(&a, Some(-65.0));
        assert_eq!((s.head_confidence, s.tail_confidence), (Confidence::High, Confidence::High), "{:?} {:?}", s.head_note, s.tail_note);
        assert!((s.head_seconds - 1.21).abs() < 0.011, "{}", s.head_seconds);
    }

    #[test]
    fn a_breath_before_the_first_word_starts_the_reading() {
        // 0.3 s at -45 dB, half a second before the first word: audible, so the room tone at the head ends there.
        let a = render(vec![room(0.8), Segment::Noise { seconds: 0.3, rms_db: -45.0, seed: 9 }, room(0.5), tone(4.0, -18.0), room(1.5)]);
        let s = estimate(&a, Some(-65.0));
        assert!((s.head_seconds - 0.8).abs() < 0.011, "{}", s.head_seconds);
        assert_eq!((s.head_confidence, s.tail_confidence), (Confidence::High, Confidence::High));
    }

    #[test]
    fn an_abrupt_start_has_no_head() {
        let a = render(vec![tone(4.0, -20.0), room(1.5)]);
        let s = estimate(&a, Some(-65.0));
        assert_eq!(s.head_seconds, 0.0);
        assert_eq!(s.head_confidence, Confidence::High);
        assert!((s.tail_seconds - 1.5).abs() < 1e-9);
        // With no room tone anywhere, both ends are still certain: the reading fills the file.
        let s = estimate(&render(vec![tone(3.0, -20.0)]), None);
        assert_eq!((s.head_seconds, s.tail_seconds), (0.0, 0.0));
        assert_eq!((s.head_confidence, s.tail_confidence), (Confidence::High, Confidence::High));
    }

    #[test]
    fn digital_silence_ends_are_measured() {
        let a = render(vec![Segment::Silence { seconds: 0.7 }, tone(3.0, -20.0), Segment::Silence { seconds: 6.0 }]);
        let s = estimate(&a, None);
        assert!((s.head_seconds - 0.7).abs() < 1e-9);
        assert!((s.tail_seconds - 6.0).abs() < 1e-9);
    }

    #[test]
    fn reading_barely_above_the_room_is_low_confidence() {
        let a = render(vec![Segment::Noise { seconds: 1.0, rms_db: -45.0, seed: 2 }, tone(3.0, -30.0), Segment::Noise { seconds: 1.0, rms_db: -45.0, seed: 3 }]);
        let s = estimate(&a, Some(-45.0));
        assert_eq!((s.head_confidence, s.tail_confidence), (Confidence::Low, Confidence::Low));
    }

    #[test]
    fn a_person_can_set_the_boundaries() {
        let a = render(vec![room(1.0), tone(3.0, -20.0), room(1.0)]);
        let s = chosen(&a, Region::new(0.8, 4.2));
        assert_eq!(s.head_confidence, Confidence::Chosen);
        assert!((s.head_seconds - 0.8).abs() < 1e-9 && (s.tail_seconds - 0.8).abs() < 1e-9);
    }
}
