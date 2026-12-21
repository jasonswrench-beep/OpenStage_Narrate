//! Suggesting issues for listening (checklist 7b.09): one scan of a section's edited audio, as it is heard, for mouth
//! clicks, plosives, loud breaths, noises in pauses, clipping, unusually long pauses and abrupt cuts. Each is sent
//! to the pickup queue (`Op::Suggest`) as a suggestion marked review required, which a listener accepts, repairs or
//! dismisses; scanning again leaves out what was already suggested, dismissed included.
//!
//! The clicks, plosives and breaths come from their own finders (`declick`, `deplosive`, `breaths`, loud breaths
//! only). The rest are found here, from the level of every 10 ms of the chapter against its floor (the level its
//! quietest twentieth stays under, digital silence apart):
//!
//! - a noise in a pause: 30 to 100 ms over the floor by `SPIKE_ABOVE_FLOOR_DB`, with near-floor audio for
//!   `SPIKE_QUIET_SECONDS` either side (a word is longer; a click shorter);
//! - clipping: `CLIP_RUN` samples in a row at full scale, or held at the same value at a high level (a clipped peak
//!   turned down afterwards is still flat);
//! - a long pause: near the floor for `LONG_PAUSE_SECONDS` or more, not counting the head and tail; a sound
//!   shorter than `PAUSE_BREAK_SECONDS` (a click) does not end a pause;
//! - an abrupt cut: a join where the take on either side goes on sounding past the cut, `CUT_ABOVE_FLOOR_DB` over
//!   the floor just before and just after it in the recording, so a word was cut off or starts part-way.
//!
//! Only the `CLICKS_SENT` loudest clicks and `PLOSIVES_SENT` strongest plosives of a scan are suggested (`scan`): on real
//! narration the finders fire hundreds of times a chapter, more than anyone would review, and each suggestion has to
//! be dealt with before a chapter is approved. How many were left out is said; the editor's lists still find them.
//! Every other kind is always suggested. `scan_all` leaves nothing out.
//!
//! Where two findings overlap, one is kept: clipping, then a noise in a pause (a knock's onset can look like a
//! click), then a plosive, a breath and a click. Nothing here decides: every finding needs listening.

use crate::project::model::*;
use crate::project::proof;
use crate::project::timeline::{self, Edit, MAX_REBUILD_SECONDS};
use crate::project::ops::Op;
use crate::render::{Renderer, PAUSE_ABOVE_FLOOR_DB};
use crate::{breaths, declick, deplosive, repair};
use serde::Serialize;
use std::path::Path;

/// The windows levels are measured in.
pub const WINDOW_SECONDS: f64 = 0.01;
/// Below this a window is digital silence, left out of the floor.
pub const SILENT_DB: f64 = -120.0;
pub const SPIKE_ABOVE_FLOOR_DB: f64 = 20.0;
pub const SPIKE_MIN_SECONDS: f64 = 0.03;
pub const SPIKE_MAX_SECONDS: f64 = 0.1;
pub const SPIKE_QUIET_SECONDS: f64 = 0.15;
/// A noise in a pause is turned down by how far it stands over the audio around it, within these limits.
pub const SPIKE_MIN_CUT_DB: f64 = 6.0;
pub const SPIKE_MAX_CUT_DB: f64 = 40.0;
/// Full scale, for clipping.
pub const CLIP_LEVEL: f32 = 0.999;
/// A peak held at the same value is flat from this level up.
pub const FLAT_LEVEL: f32 = 0.25;
pub const CLIP_RUN: usize = 3;
/// Clipped runs closer than this are one finding.
pub const CLIP_JOIN_SECONDS: f64 = 0.01;
pub const LONG_PAUSE_SECONDS: f64 = 3.0;
pub const PAUSE_BREAK_SECONDS: f64 = 0.03;
/// What a long pause is shortened to by its repair: half of it kept from each end.
pub const KEEP_PAUSE_SECONDS: f64 = 2.0;
pub const CUT_ABOVE_FLOOR_DB: f64 = 20.0;
pub const CUT_WINDOW_SECONDS: f64 = 0.01;

/// The most clicks (loudest against the speech first) and plosives (strongest first) one scan suggests (the owner's
/// choice, 2026-12-21).
pub const CLICKS_SENT: usize = 20;
pub const PLOSIVES_SENT: usize = 20;

const CHUNK_SECONDS: f64 = 10.0;

/// What a scan found, at the edit revision it read.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub edit_revision: u64,
    pub floor_db: f64,
    pub found: Vec<Suggestion>,
    /// The quieter clicks and weaker plosives found but not suggested.
    pub clicks_left: usize,
    pub plosives_left: usize,
}

fn db(ms: f64) -> f64 {
    10.0 * ms.max(1e-20).log10()
}

fn seconds(frames: u64, rate: u32) -> f64 {
    frames as f64 / rate as f64
}

/// The level of every 10 ms of a section's edited audio, and its clipped runs, in one pass.
struct Levels {
    levels: Vec<f64>,
    window: u64,
    clipped: Vec<(u64, u64)>,
}

fn measure(r: &mut Renderer, total: u64, rate: u32) -> Result<Levels, String> {
    let window = ((WINDOW_SECONDS * rate as f64) as u64).max(1);
    let chunk = ((CHUNK_SECONDS * rate as f64) as u64 / window).max(1) * window;
    let mut levels = Vec::with_capacity((total / window + 1) as usize);
    let mut clipped: Vec<(u64, u64)> = Vec::new();
    let join = (CLIP_JOIN_SECONDS * rate as f64) as u64;
    // The run being followed: where it started, its length, and the value it holds (for a flat peak).
    let (mut run_from, mut run_len, mut last) = (0u64, 0usize, f32::NAN);
    let mut flat = 0usize;
    let mut buf = vec![0f32; chunk as usize];
    let mut pos = 0;
    while pos < total {
        let n = (total - pos).min(chunk) as usize;
        r.render(pos, &mut buf[..n])?;
        for c in buf[..n].chunks(window as usize) {
            levels.push(db(c.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / c.len() as f64));
        }
        for (i, &x) in buf[..n].iter().enumerate() {
            let at = pos + i as u64;
            let full = x.abs() >= CLIP_LEVEL;
            flat = if x.abs() >= FLAT_LEVEL && x == last { flat + 1 } else { 0 };
            last = x;
            if full || flat >= 1 {
                if run_len == 0 {
                    run_from = if full { at } else { at - 1 };
                    run_len = if full { 1 } else { 2 };
                } else {
                    run_len += 1;
                }
            } else {
                if run_len >= CLIP_RUN {
                    let end = run_from + run_len as u64;
                    match clipped.last_mut() {
                        Some(l) if run_from <= l.1 + join => l.1 = end,
                        _ => clipped.push((run_from, end)),
                    }
                }
                run_len = 0;
            }
        }
        pos += n as u64;
    }
    if run_len >= CLIP_RUN {
        clipped.push((run_from, run_from + run_len as u64));
    }
    Ok(Levels { levels, window, clipped })
}

/// The level the quietest twentieth of the windows stay under, digital silence apart.
fn floor_of(levels: &[f64]) -> f64 {
    let mut v: Vec<f64> = levels.iter().copied().filter(|&l| l > SILENT_DB).collect();
    if v.is_empty() {
        return SILENT_DB;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 20]
}

/// Noises in pauses: short runs well over the floor with near-floor audio either side.
fn spikes(l: &Levels, floor: f64, rate: u32, total: u64) -> Vec<Suggestion> {
    let w = l.window;
    let per = |s: f64| ((s / WINDOW_SECONDS).round() as usize).max(1);
    let (min, max, quiet) = (per(SPIKE_MIN_SECONDS), per(SPIKE_MAX_SECONDS), per(SPIKE_QUIET_SECONDS));
    let loud = |i: usize| l.levels[i] > floor + SPIKE_ABOVE_FLOOR_DB;
    let near_floor = |i: usize| l.levels[i] <= floor + PAUSE_ABOVE_FLOOR_DB;
    let mut out = Vec::new();
    let mut i = 0;
    let n = l.levels.len();
    while i < n {
        if !loud(i) {
            i += 1;
            continue;
        }
        // The burst: from the first loud window to the last, with nothing near the floor between.
        let start = i;
        let mut end = i;
        while end + 1 < n && !near_floor(end + 1) {
            end += 1;
        }
        let len = end + 1 - start;
        let before_quiet = start >= quiet && (start - quiet..start).all(near_floor);
        let after_quiet = end + quiet < n && (end + 1..=end + quiet).all(near_floor);
        let loud_windows = (start..=end).filter(|&k| loud(k)).count();
        if loud_windows >= min && len <= max && before_quiet && after_quiet {
            let peak = (start..=end).map(|k| l.levels[k]).fold(f64::MIN, f64::max);
            let from = start as u64 * w;
            let to = ((end + 1) as u64 * w).min(total);
            out.push(Suggestion { issue: Issue::NoiseSpike, from, to, words: format!("A sound of {:.0} ms in a pause, {:.0} dB over the room", seconds(to - from, rate) * 1000.0, peak - floor) });
        }
        i = end + 1;
    }
    out
}

/// Pauses of `LONG_PAUSE_SECONDS` or more, not at the head or the tail.
fn long_pauses(l: &Levels, floor: f64, rate: u32, total: u64) -> Vec<Suggestion> {
    let w = l.window;
    let quiet = |x: f64| x <= floor + PAUSE_ABOVE_FLOOR_DB;
    let brk = ((PAUSE_BREAK_SECONDS / WINDOW_SECONDS).round() as usize).max(1);
    let min = (LONG_PAUSE_SECONDS / WINDOW_SECONDS).ceil() as usize;
    let n = l.levels.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !quiet(l.levels[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i; // last quiet window of the pause
        let mut k = i + 1;
        while k < n {
            if quiet(l.levels[k]) {
                end = k;
                k += 1;
                continue;
            }
            // A sound: the pause goes on only if it is short and quiet follows.
            let mut j = k;
            while j < n && !quiet(l.levels[j]) && j - k < brk {
                j += 1;
            }
            if j < n && j - k < brk && quiet(l.levels[j]) {
                k = j;
            } else {
                break;
            }
        }
        let head = start == 0;
        let tail = end + 1 >= n;
        if end + 1 - start >= min && !head && !tail {
            let from = start as u64 * w;
            let to = ((end + 1) as u64 * w).min(total);
            out.push(Suggestion { issue: Issue::LongPause, from, to, words: format!("A pause of {:.1} s", seconds(to - from, rate)) });
        }
        i = end + 1;
    }
    out
}

/// The level of a take just before and just after `frame`, as recorded (None near either end of the take).
fn either_side(root: &Path, m: &Manifest, tl: &Timeline, take: &str, frame: u64) -> Result<Option<(f64, f64)>, String> {
    let w = ((CUT_WINDOW_SECONDS * tl.sample_rate as f64) as u64).max(1);
    let Some(t) = m.take(take) else { return Ok(None) };
    if frame < w || frame + w > t.frames {
        return Ok(None);
    }
    let seg = Segment { id: "probe".into(), source: Source::Take { take: take.into(), start: frame - w }, len: 2 * w, gain_db: 0.0, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None };
    let probe = Timeline { section: tl.section.clone(), sample_rate: tl.sample_rate, ripple: tl.ripple, segments: vec![seg], revision: 0, undo: Vec::new(), redo: Vec::new() };
    let mut buf = vec![0f32; 2 * w as usize];
    Renderer::new(root, m, &probe).render(0, &mut buf)?;
    let level = |s: &[f32]| db(s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64);
    Ok(Some((level(&buf[..w as usize]), level(&buf[w as usize..]))))
}

/// Joins placed inside a sound. A join between pieces that run on in the same take (a split, a turn-down), or with
/// a repair take on either side (a repair continues the audio by design), is not a cut.
fn abrupt_cuts(root: &Path, m: &Manifest, tl: &Timeline, floor: f64) -> Result<Vec<Suggestion>, String> {
    let starts = timeline::starts(&tl.segments);
    let is_repair = |take: &str| m.take(take).is_some_and(|t| t.kind == TakeKind::Repair);
    let sounding = |x: Option<(f64, f64)>| x.is_some_and(|(a, b)| a > floor + CUT_ABOVE_FLOOR_DB && b > floor + CUT_ABOVE_FLOOR_DB);
    let mut out = Vec::new();
    for (pair, &at) in tl.segments.windows(2).zip(starts.iter().skip(1)) {
        let (a, b) = (&pair[0], &pair[1]);
        let left = match &a.source {
            Source::Take { take, start } => Some((take.as_str(), start + a.len)),
            Source::Silence => None,
        };
        let right = match &b.source {
            Source::Take { take, start } => Some((take.as_str(), *start)),
            Source::Silence => None,
        };
        if let (Some((ta, fa)), Some((tb, fb))) = (left, right) {
            if ta == tb && fa == fb {
                continue;
            }
        }
        if left.is_some_and(|(t, _)| is_repair(t)) || right.is_some_and(|(t, _)| is_repair(t)) {
            continue;
        }
        let ends_early = match left {
            Some((t, f)) => sounding(either_side(root, m, tl, t, f)?),
            None => false,
        };
        let starts_late = match right {
            Some((t, f)) => sounding(either_side(root, m, tl, t, f)?),
            None => false,
        };
        let words = match (ends_early, starts_late) {
            (true, true) => "The join is inside a sound on both sides: a word is cut off and the next starts part-way",
            (true, false) => "The audio before the join is cut off while it is still sounding",
            (false, true) => "The audio after the join starts part-way through a sound",
            (false, false) => continue,
        };
        out.push(Suggestion { issue: Issue::AbruptCut, from: at, to: at, words: words.into() });
    }
    Ok(out)
}

/// Keeps the `most` findings of one kind that rank highest (the earlier first when equal), and every other kind;
/// returns how many were left out.
fn keep_highest(found: &mut Vec<(Suggestion, f64)>, issue: Issue, most: usize) -> usize {
    let mut ranked: Vec<(f64, u64)> = found.iter().filter(|(s, _)| s.issue == issue).map(|(s, rank)| (*rank, s.from)).collect();
    if ranked.len() <= most {
        return 0;
    }
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let out: std::collections::HashSet<u64> = ranked[most..].iter().map(|r| r.1).collect();
    found.retain(|(s, _)| s.issue != issue || !out.contains(&s.from));
    out.len()
}

/// Scans a section's edited audio for issues to listen to: every one but the quieter clicks and weaker plosives past
/// the most one scan suggests.
pub fn scan(root: &Path, m: &Manifest, section: &str) -> Result<Scan, String> {
    scan_most(root, m, section, CLICKS_SENT, PLOSIVES_SENT)
}

/// The same with nothing left out, however many there are.
pub fn scan_all(root: &Path, m: &Manifest, section: &str) -> Result<Scan, String> {
    scan_most(root, m, section, usize::MAX, usize::MAX)
}

fn scan_most(root: &Path, m: &Manifest, section: &str, clicks_most: usize, plosives_most: usize) -> Result<Scan, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let total = timeline::length(&tl.segments);
    let mut r = Renderer::new(root, m, tl);
    let l = measure(&mut r, total, rate)?;
    let floor = floor_of(&l.levels);

    let clipping: Vec<Suggestion> = l
        .clipped
        .iter()
        .map(|&(from, to)| Suggestion { issue: Issue::Clipping, from, to, words: format!("Clipped or flattened peaks: {} samples over {:.1} ms", to - from, seconds(to - from, rate) * 1000.0) })
        .collect();
    let spikes = spikes(&l, floor, rate, total);
    let plosives: Vec<(Suggestion, f64)> = deplosive::scan(root, m, section)?
        .into_iter()
        .map(|p| (Suggestion { issue: Issue::Plosive, from: p.from, to: p.to, words: format!("A low thump {:.0} dB over the low sounds around it", p.strength_db) }, p.strength_db))
        .collect();
    let breaths: Vec<Suggestion> = breaths::scan(root, m, section)?
        .into_iter()
        .filter(|b| b.loud)
        .map(|b| Suggestion {
            issue: Issue::LoudBreath,
            from: b.from,
            to: b.to,
            words: match b.speech_db {
                Some(s) => format!("A breath {:.1} dB louder than the speech around it", b.level_db - s),
                None => "A breath louder than the speech around it".into(),
            },
        })
        .collect();
    let clicks: Vec<(Suggestion, f64)> = declick::scan(root, m, section)?
        .into_iter()
        .map(|c| (Suggestion { issue: Issue::Click, from: c.from, to: c.to, words: format!("A click {}", crate::declick::loudness_words(c.loudness_db)) }, c.loudness_db))
        .collect();

    // Overlapping findings: the first kind in this order is kept. Only clicks and plosives are ranked.
    let unranked = |v: Vec<Suggestion>| v.into_iter().map(|s| (s, 0.0)).collect::<Vec<_>>();
    let mut kept: Vec<(Suggestion, f64)> = Vec::new();
    for (s, rank) in [unranked(clipping), unranked(spikes), plosives, unranked(breaths), clicks].into_iter().flatten() {
        if !kept.iter().any(|(k, _)| s.from < k.to.max(k.from + 1) && k.from < s.to.max(s.from + 1)) {
            kept.push((s, rank));
        }
    }
    let clicks_left = keep_highest(&mut kept, Issue::Click, clicks_most);
    let plosives_left = keep_highest(&mut kept, Issue::Plosive, plosives_most);
    let mut kept: Vec<Suggestion> = kept.into_iter().map(|(s, _)| s).collect();
    kept.extend(long_pauses(&l, floor, rate, total));
    kept.extend(abrupt_cuts(root, m, tl, floor)?);
    kept.sort_by_key(|s| (s.from, s.to));
    Ok(Scan { edit_revision: tl.revision, floor_db: floor, found: kept, clicks_left, plosives_left })
}

/// What repairing a suggested issue does, in words, or None when it has no repair here (an abrupt cut is fixed in
/// the editor, or by a pickup).
pub fn repair_words(issue: Issue) -> Option<&'static str> {
    match issue {
        Issue::Click => Some("Rebuild it from the audio either side"),
        Issue::Plosive => Some("Soften its low-frequency burst"),
        Issue::LoudBreath => Some("Lower it"),
        Issue::NoiseSpike => Some("Turn it down to the room"),
        Issue::Clipping => Some("Rebuild the clipped peaks"),
        Issue::LongPause => Some("Shorten the pause"),
        Issue::AbruptCut => None,
    }
}

/// Works out the repair of a suggested issue at its place in the chapter now, writing a repair take's file if it
/// needs one, as the operation `Op::RepairSuggestion` carries.
pub fn repair_op(root: &Path, m: &Manifest, pickup: &str, at: &str) -> Result<Op, String> {
    let p = m.pickup(pickup).ok_or_else(|| format!("there is no pickup {pickup}"))?;
    let issue = p.suggested.as_ref().map(|s| s.issue).ok_or("this pickup was logged by a person: record and place its fix")?;
    if p.status != PickupStatus::Open {
        return Err("only an open suggestion is repaired".into());
    }
    let tl = m.timeline(&p.section).ok_or("this section has no edit yet")?;
    let rate = tl.sample_rate;
    let place = proof::place_of(m, p);
    let from = match (place.found, place.position) {
        (proof::Found::Heard, Some(at)) => at,
        _ => return Err("the audio it was found in is no longer in the chapter: scan again".into()),
    };
    let to = from + p.span;
    let section = p.section.clone();
    let rebuild = |soften: bool| -> Result<Op, String> {
        let prep = if soften { deplosive::prepare(root, m, &section, from, to)? } else { repair::prepare(root, m, &section, from, to)? };
        let file = prep.write(root)?;
        Ok(prep.op(file, at))
    };
    match issue {
        Issue::Click => rebuild(false),
        Issue::Plosive => rebuild(true),
        Issue::Clipping if seconds(to - from, rate) <= MAX_REBUILD_SECONDS => rebuild(false),
        Issue::Clipping => Err(format!("{:.0} ms is too long to rebuild (up to {:.0} ms): record the passage again", seconds(to - from, rate) * 1000.0, MAX_REBUILD_SECONDS * 1000.0)),
        Issue::LoudBreath => Ok(Op::Edit { section, edit: Edit::TurnDown { from, to, by_db: breaths::DEFAULT_LOWER_DB } }),
        Issue::NoiseSpike => {
            // How far it stands over the audio just around it.
            let around = (SPIKE_QUIET_SECONDS * rate as f64) as u64;
            let a = from.saturating_sub(around);
            let b = (to + around).min(timeline::length(&tl.segments));
            let mut buf = vec![0f32; (b - a) as usize];
            Renderer::new(root, m, tl).render(a, &mut buf)?;
            let level = |s: &[f32]| db(s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len().max(1) as f64);
            let inside = level(&buf[(from - a) as usize..(to - a) as usize]);
            let mut outside = buf[..(from - a) as usize].to_vec();
            outside.extend_from_slice(&buf[(to - a) as usize..]);
            let by_db = (inside - level(&outside)).clamp(SPIKE_MIN_CUT_DB, SPIKE_MAX_CUT_DB);
            Ok(Op::Edit { section, edit: Edit::TurnDown { from, to, by_db: (by_db * 10.0).round() / 10.0 } })
        }
        Issue::LongPause => {
            if !tl.ripple {
                return Err("turn ripple on to shorten a pause: with it off, the cut would leave silence".into());
            }
            let keep = (KEEP_PAUSE_SECONDS / 2.0 * rate as f64) as u64;
            if to - from <= 2 * keep {
                return Err("this pause is already short".into());
            }
            Ok(Op::Edit { section, edit: Edit::Delete { from: from + keep, to: to - keep } })
        }
        Issue::AbruptCut => Err("an abrupt cut is fixed in the editor (move or trim the join) or by recording a pickup".into()),
    }
}
