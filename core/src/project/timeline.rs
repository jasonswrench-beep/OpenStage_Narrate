//! A section's edited audio (checklists 5.01, 5.03 to 5.08).
//!
//! A timeline is a list of segments, each a stretch of one take (or silence) played end to end; takes are never
//! changed, so every edit can be undone and the old reading is always there. Every edit is one splice: the segments
//! over a range are replaced by others. What was replaced, and by what, is kept as a `Change`, so undo and redo
//! restore the exact segments (and survive reopening, since they are in the manifest).
//!
//! **Ripple** (shown at all times): on, removing audio closes the gap and what follows moves earlier, and a longer
//! replacement moves it later; off, nothing after an edit moves: shorter audio is padded with silence (room tone can
//! fill it) and longer audio is refused.
//!
//! Joins: a new join gets a short crossfade, centred on the join, made from the audio just past each side's edge
//! (the handles), so positions do not shift. Equal-power, since a join is best made in a pause, where both sides are
//! room noise. Where a side has no audio past its edge the crossfade is shortened to what there is.
//!
//! Edits are applied from the manifest alone (no audio is read), so replaying the journal gives the same result.

use super::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The crossfade a new join gets unless the edit sets one: 5 ms, enough to avoid a click.
pub const DEFAULT_JOIN_SECONDS: f64 = 0.005;
pub const MAX_CROSSFADE_SECONDS: f64 = 1.0;
/// Fades are for the ends of short pieces ("short fades", checklist 5.03).
pub const MAX_FADE_SECONDS: f64 = 2.0;
pub const MAX_GAIN_DB: f64 = 24.0;
/// Edits that can be undone per section. The oldest is forgotten past this.
pub const HISTORY: usize = 500;
/// Room tone is taken from inside the clip, away from the moments the narrator started and stopped recording.
pub const ROOM_TONE_MARGIN_SECONDS: f64 = 0.25;
/// Pieces of room tone are joined with a crossfade this long.
pub const ROOM_TONE_JOIN_SECONDS: f64 = 0.05;
/// Room tone meets speech with a crossfade this long (where the speech has audio past its edge).
pub const ROOM_TONE_EDGE_SECONDS: f64 = 0.01;
/// The longest span rebuilt from the audio either side (checklist 7b.03): past this a voice's pitch has moved on
/// from what either side holds (measured: a pitch falling 60 Hz a second is rebuilt within 14 dB at 25 ms, 7 dB at
/// 50 ms). A working value, to be tuned by listening.
pub const MAX_REBUILD_SECONDS: f64 = 0.03;

/// The longest plosive softened (checklist 7b.05): a p or b's burst of breath lasts tens of milliseconds. Longer
/// low-frequency sound is a rumble or a knock, for other repairs. A working value.
pub const MAX_SOFTEN_SECONDS: f64 = 0.25;

/// One edit to a section's timeline. Positions are frames in the timeline as it is before the edit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum Edit {
    /// Divides the segment under `at` in two. Nothing is heard differently.
    Split { at: u64 },
    /// Removes a range (ripple decides whether the gap closes).
    Delete { from: u64, to: u64 },
    /// Gives a segment a new stretch of its take: shorter, or longer into the audio around it.
    Trim { segment: String, start: u64, len: u64 },
    /// Moves a range to `dest` (a place outside it). The chapter's length is unchanged.
    Move { from: u64, to: u64, dest: u64 },
    /// Sets the gain of a range, in dB.
    Gain { from: u64, to: u64, gain_db: f64 },
    /// Sets a segment's fades from and to silence, in frames.
    Fades { segment: String, fade_in: u64, fade_out: u64 },
    /// Sets the crossfade at the join before a segment, in frames.
    Crossfade { segment: String, frames: u64 },
    /// Puts audio from a take in at `at`.
    Insert { at: u64, take: String, start: u64, len: u64, crossfade: u64 },
    /// Replaces a range with audio from a take (a pickup the person accepted, checklist 5.05). A longer or shorter
    /// replacement moves what follows, so it needs ripple on; with ripple off a shorter one leaves silence.
    Replace { from: u64, to: u64, take: String, start: u64, len: u64, crossfade: u64 },
    /// Punch and roll (checklist 5.04): from `at` on, the chapter is the new take from its frame `start` (the frame
    /// recorded as the cue reached `at`) to its end. What was there before stays in its own take.
    PunchIn { at: u64, take: String, start: u64, crossfade: u64 },
    /// Fills a range with room tone of the same length (checklist 5.06), keeping the pause as long as it was.
    /// `take` None uses the latest approved room tone at this rate.
    RoomTone { from: u64, to: u64, take: Option<String>, gain_db: f64 },
    /// Puts room tone in at a place (a chapter's head or tail, or a join), adding time.
    InsertRoomTone { at: u64, len: u64, take: Option<String>, gain_db: f64 },
    /// Turns a range down by `by_db` from the gain it has, piece by piece (a repair, checklist 7b.03).
    TurnDown { from: u64, to: u64, by_db: f64 },
    /// Replaces a very short range with the same length of a repair take, from its frame `start` (checklist 7b.03).
    /// The repair continues the audio either side, so its joins have no crossfade (one would let the defect through).
    Rebuild { from: u64, to: u64, take: String, start: u64 },
    /// Takes back one repair, whenever it was made: a rebuild (a click repaired, checklist 7b.04), a softening
    /// (7b.05) or a turn-down (a breath lowered, 7b.06). Its piece is replaced by the audio it replaced, found in the
    /// edit history, with any gain change made over it since. Other edits made since stay.
    UndoRebuild { segment: String },
    /// Replaces a range with the same length of a repair take in which only a plosive's low-frequency burst is
    /// turned down (checklist 7b.05). Outside the burst the repair take is the audio as it was, so its joins have no
    /// crossfade either. Taken back on its own with `UndoRebuild`.
    Soften { from: u64, to: u64, take: String, start: u64 },
    /// Matches a pickup's range to the audio around it (checklist 7b.08): every piece of it is heard with this level
    /// change and equalisation, on top of its own gain. None takes a match back. The takes are untouched, and the
    /// pieces keep their take, so the pickup's fix is still found in the chapter.
    Match { from: u64, to: u64, tone: Option<ToneMatch> },
}

/// What a take is, as an edit needs to know it.
#[derive(Debug, Clone)]
struct TakeInfo {
    frames: u64,
    rate: u32,
    kind: TakeKind,
    usable: bool,
}

type Takes = HashMap<String, TakeInfo>;

fn take_infos(m: &Manifest) -> Takes {
    m.takes
        .iter()
        .map(|t| {
            let info = TakeInfo {
                frames: t.frames,
                rate: t.sample_rate,
                kind: t.kind,
                usable: t.status != TakeStatus::Recording && t.frames > 0,
            };
            (t.id.clone(), info)
        })
        .collect()
}

/// New segment ids from the manifest's counter.
struct Ids {
    next: u64,
}

impl Ids {
    fn next(&mut self) -> String {
        let id = format!("g-{}", self.next);
        self.next += 1;
        id
    }
}

/// A time as the window shows it: minutes, seconds and tenths ("1:02.3").
pub fn clock(frames: u64, rate: u32) -> String {
    let rate = rate.max(1) as u64;
    let tenths = (frames * 10 + rate / 2) / rate;
    format!("{}:{:02}.{}", tenths / 600, (tenths % 600) / 10, tenths % 10)
}

fn secs(seconds: f64, rate: u32) -> u64 {
    (seconds * rate as f64).round() as u64
}

/// Where each segment starts in the timeline.
pub fn starts(segments: &[Segment]) -> Vec<u64> {
    let mut at = 0;
    segments
        .iter()
        .map(|s| {
            let here = at;
            at += s.len;
            here
        })
        .collect()
}

pub fn length(segments: &[Segment]) -> u64 {
    segments.iter().map(|s| s.len).sum()
}

fn silence(id: String, len: u64) -> Segment {
    Segment { id, source: Source::Silence, len, gain_db: 0.0, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None }
}

/// The audio past each side of a segment's edges: (before its start, after its end).
fn handles(s: &Segment, takes: &Takes) -> (u64, u64) {
    match &s.source {
        Source::Silence => (u64::MAX, u64::MAX),
        Source::Take { take, start } => {
            let frames = takes.get(take).map(|t| t.frames).unwrap_or(0);
            (*start, frames.saturating_sub(start + s.len))
        }
    }
}

/// Whether `b` simply carries on from `a` (a split): such a join is heard as nothing and never crossfades.
fn continues(a: &Segment, b: &Segment) -> bool {
    match (&a.source, &b.source) {
        (Source::Silence, Source::Silence) => true,
        (Source::Take { take: ta, start: sa }, Source::Take { take: tb, start: sb }) => ta == tb && sa + a.len == *sb && a.gain_db == b.gain_db,
        _ => false,
    }
}

/// The longest crossfade a join can have: half of it on each side, each half within both segments' handles, and
/// no longer than either segment (so neighbouring crossfades never overlap). Always even.
fn max_crossfade(prev: &Segment, cur: &Segment, takes: &Takes) -> u64 {
    if continues(prev, cur) {
        return 0;
    }
    let (_, prev_after) = handles(prev, takes);
    let (cur_before, _) = handles(cur, takes);
    let m = prev.len.min(cur.len).min(prev_after.saturating_mul(2)).min(cur_before.saturating_mul(2));
    m & !1
}

/// Shortens every crossfade and fade to what its place allows, and drops empty segments.
fn fit(segments: &mut Vec<Segment>, takes: &Takes) {
    segments.retain(|s| s.len > 0);
    for k in 0..segments.len() {
        if k == 0 {
            segments[0].crossfade = 0;
            continue;
        }
        let max = max_crossfade(&segments[k - 1], &segments[k], takes);
        segments[k].crossfade = segments[k].crossfade.min(max) & !1;
    }
    for s in segments.iter_mut() {
        s.fade_in = s.fade_in.min(s.len);
        s.fade_out = s.fade_out.min(s.len - s.fade_in);
    }
}

/// Divides a segment `k` frames in. The first part keeps the id; the second gets a new one.
fn split_segment(s: &Segment, k: u64, ids: &mut Ids) -> (Segment, Segment) {
    let mut left = s.clone();
    left.len = k;
    left.fade_out = 0;
    left.fade_in = s.fade_in.min(k);
    let mut right = s.clone();
    right.id = ids.next();
    right.len = s.len - k;
    right.fade_in = 0;
    right.crossfade = 0;
    right.fade_out = s.fade_out.min(right.len);
    if let Source::Take { start, .. } = &mut right.source {
        *start += k;
    }
    (left, right)
}

/// Makes sure a segment starts at `at` (or `at` is the end), splitting the one under it. Returns that index.
fn cut(segments: &mut Vec<Segment>, at: u64, ids: &mut Ids) -> Result<usize, String> {
    if at > length(segments) {
        return Err("that place is past the end of the chapter".into());
    }
    let mut pos = 0;
    for i in 0..segments.len() {
        if pos == at {
            return Ok(i);
        }
        let end = pos + segments[i].len;
        if at < end {
            let (l, r) = split_segment(&segments[i], at - pos, ids);
            segments[i] = l;
            segments.insert(i + 1, r);
            return Ok(i + 1);
        }
        pos = end;
    }
    Ok(segments.len())
}

/// The context every edit works in.
struct Ctx<'a> {
    takes: &'a Takes,
    rate: u32,
    ids: Ids,
}

impl Ctx<'_> {
    fn join(&self) -> u64 {
        secs(DEFAULT_JOIN_SECONDS, self.rate)
    }

    /// Replaces `[a, b)` with `insert`, following ripple (or always rippling, for an accepted replacement). The
    /// joins either side get `join` crossfades. Returns the new segments and where the inserted audio lies in them.
    fn splice(&mut self, segments: &[Segment], a: u64, b: u64, mut insert: Vec<Segment>, ripple: bool, join: u64) -> Result<(Vec<Segment>, u64, u64), String> {
        if a > b {
            return Err("the selection ends before it starts".into());
        }
        let mut segs = segments.to_vec();
        let i = cut(&mut segs, a, &mut self.ids)?;
        let j = cut(&mut segs, b, &mut self.ids)?;
        let mut new_len = length(&insert);
        if !ripple {
            if new_len > b - a {
                return Err("ripple is off, so nothing after the edit may move, and this is longer than what it replaces; turn ripple on to accept it".into());
            }
            if new_len < b - a {
                insert.push(silence(self.ids.next(), b - a - new_len));
                new_len = b - a;
            }
        }
        let n = insert.len();
        if let Some(first) = insert.first_mut() {
            if first.crossfade == 0 {
                first.crossfade = join;
            }
        }
        segs.splice(i..j, insert);
        if let Some(after) = segs.get_mut(i + n) {
            after.crossfade = join;
        }
        fit(&mut segs, self.takes);
        Ok((segs, a, a + new_len))
    }

    fn take_segment(&mut self, take: &str, start: u64, len: u64) -> Result<Segment, String> {
        let t = self.takes.get(take).ok_or_else(|| format!("there is no take {take}"))?;
        if !t.usable {
            return Err("that take is still recording or holds no audio".into());
        }
        if t.rate != self.rate {
            return Err(format!("that take is at {} Hz and this chapter at {} Hz; they cannot be joined until mastering converts them", t.rate, self.rate));
        }
        if len == 0 || start + len > t.frames {
            return Err("that stretch is not inside the take".into());
        }
        Ok(Segment { id: self.ids.next(), source: Source::Take { take: take.into(), start }, len, gain_db: 0.0, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None })
    }

    /// Room tone `len` long, as pieces from different places in the clip joined by crossfades, so a long fill does
    /// not loop one stretch. `seed` (0 to 1) chooses where the first piece comes from.
    fn room_tone(&mut self, m: &Manifest, take: Option<&str>, len: u64, gain_db: f64) -> Result<Vec<Segment>, String> {
        let id = match take {
            Some(t) => {
                let info = self.takes.get(t).ok_or_else(|| format!("there is no take {t}"))?;
                if info.kind != TakeKind::RoomTone {
                    return Err("that take is not room tone".into());
                }
                t.to_string()
            }
            None => pick_room_tone(m, self.rate).ok_or("there is no room tone recorded at this chapter's rate; record room tone for this setup first")?,
        };
        let info = self.takes[&id].clone();
        if info.rate != self.rate {
            return Err(format!("that room tone is at {} Hz and this chapter at {} Hz", info.rate, self.rate));
        }
        let margin = secs(ROOM_TONE_MARGIN_SECONDS, self.rate);
        let xf = secs(ROOM_TONE_JOIN_SECONDS, self.rate) & !1;
        if info.frames < 2 * margin + 4 * xf {
            return Err("that room tone is too short to use; record at least a few seconds".into());
        }
        let usable = info.frames - 2 * margin;
        // Where earlier fills from this clip started, so this one starts elsewhere.
        let used: u64 = m.timelines.iter().flat_map(|t| &t.segments).filter(|s| matches!(&s.source, Source::Take { take, .. } if *take == id)).count() as u64;
        let mut seed = (used as f64 * 0.618_033_988_75).fract();
        let mut pieces = Vec::new();
        let mut left = len;
        while left > 0 {
            // Each piece as long as the clip allows (pieces after the first overlap by a crossfade).
            let piece = left.min(usable - xf);
            let room = usable - piece;
            let start = margin + (seed * room as f64) as u64;
            let mut s = Segment { id: self.ids.next(), source: Source::Take { take: id.clone(), start }, len: piece, gain_db, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None };
            if !pieces.is_empty() {
                s.crossfade = xf;
            }
            pieces.push(s);
            left -= piece;
            seed = (seed + 0.618_033_988_75).fract();
        }
        Ok(pieces)
    }
}

/// The latest approved room tone at this rate that is not set aside, or else the latest at this rate.
pub fn pick_room_tone(m: &Manifest, rate: u32) -> Option<String> {
    let fits = |t: &&Take| t.kind == TakeKind::RoomTone && t.sample_rate == rate && !t.discarded && t.frames > 0 && t.status != TakeStatus::Recording;
    let candidates: Vec<&Take> = m.takes.iter().filter(fits).collect();
    candidates.iter().rev().find(|t| t.room_tone.as_ref().is_some_and(|r| r.approved)).or(candidates.last()).map(|t| t.id.clone())
}

fn find_segment(segments: &[Segment], id: &str) -> Result<usize, String> {
    segments.iter().position(|s| s.id == id).ok_or_else(|| "that piece of audio is no longer in the chapter".into())
}

fn check_range(segments: &[Segment], from: u64, to: u64) -> Result<(), String> {
    if from >= to {
        return Err("select some audio first".into());
    }
    if to > length(segments) {
        return Err("the selection goes past the end of the chapter".into());
    }
    Ok(())
}

/// The result of an edit: the new segments, a label, and where its joins are in the new timeline (to audition them).
pub struct Edited {
    pub segments: Vec<Segment>,
    pub label: String,
    pub joins: Vec<u64>,
}

fn compute(m: &Manifest, tl: &Timeline, edit: &Edit, cx: &mut Ctx) -> Result<Edited, String> {
    let segs = &tl.segments;
    let rate = tl.sample_rate;
    let c = |f: u64| clock(f, rate);
    let join = cx.join();
    let ripple = tl.ripple;
    Ok(match edit {
        Edit::Split { at } => {
            let mut s = segs.clone();
            if *at == 0 || *at >= length(segs) || starts(segs).contains(at) {
                return Err("there is nothing to split there".into());
            }
            cut(&mut s, *at, &mut cx.ids)?;
            Edited { segments: s, label: format!("Split at {}", c(*at)), joins: vec![] }
        }
        Edit::Delete { from, to } => {
            check_range(segs, *from, *to)?;
            let (s, a, _) = cx.splice(segs, *from, *to, vec![], ripple, join)?;
            let label = format!("Delete {} to {}{}", c(*from), c(*to), if ripple { "" } else { ", leaving silence" });
            Edited { segments: s, label, joins: vec![a] }
        }
        Edit::Trim { segment, start, len } => {
            let i = find_segment(segs, segment)?;
            let old = &segs[i];
            let Source::Take { take, .. } = &old.source else { return Err("silence has no audio to trim".into()) };
            let mut new = cx.take_segment(take, *start, *len)?;
            new.id = old.id.clone();
            new.gain_db = old.gain_db;
            new.fade_in = old.fade_in;
            new.fade_out = old.fade_out;
            new.crossfade = old.crossfade;
            let at = starts(segs)[i];
            let (s, a, b) = cx.splice(segs, at, at + old.len, vec![new], ripple, 0)?;
            Edited { segments: s, label: format!("Trim the piece at {}", c(at)), joins: vec![a, b] }
        }
        Edit::Move { from, to, dest } => {
            check_range(segs, *from, *to)?;
            if *dest > length(segs) || (*dest >= *from && *dest <= *to) {
                return Err("move it to a place outside the selection".into());
            }
            let mut s = segs.clone();
            let i = cut(&mut s, *from, &mut cx.ids)?;
            let j = cut(&mut s, *to, &mut cx.ids)?;
            let mut piece: Vec<Segment> = s[i..j].to_vec();
            piece[0].crossfade = 0;
            let (rest, _, _) = cx.splice(&s, *from, *to, vec![], true, join)?;
            let d = if *dest > *to { dest - (to - from) } else { *dest };
            let (moved, a, b) = cx.splice(&rest, d, d, piece, true, join)?;
            Edited { segments: moved, label: format!("Move {} to {} to {}", c(*from), c(*to), c(*dest)), joins: vec![a, b] }
        }
        Edit::Gain { from, to, gain_db } => {
            check_range(segs, *from, *to)?;
            if !gain_db.is_finite() || gain_db.abs() > MAX_GAIN_DB {
                return Err(format!("gain can be set from −{MAX_GAIN_DB} to +{MAX_GAIN_DB} dB"));
            }
            let s = set_gain(segs, *from, *to, |_| *gain_db, cx)?;
            Edited { segments: s, label: format!("Gain {gain_db:+.1} dB, {} to {}", c(*from), c(*to)), joins: vec![*from, *to] }
        }
        Edit::Match { from, to, tone } => {
            check_range(segs, *from, *to)?;
            if let Some(t) = tone {
                if !t.gain_db.is_finite() || t.gain_db.abs() > MAX_GAIN_DB {
                    return Err(format!("a match changes the level by up to {MAX_GAIN_DB} dB either way"));
                }
                crate::eq::check(&t.eq)?;
            }
            let s = set_pieces(segs, *from, *to, |seg| seg.tone_match = tone.clone(), cx)?;
            let label = match tone {
                Some(_) => format!("Match {} to {} to the audio around it", c(*from), c(*to)),
                None => format!("Take back the match, {} to {}", c(*from), c(*to)),
            };
            Edited { segments: s, label, joins: vec![*from, *to] }
        }
        Edit::TurnDown { from, to, by_db } => {
            check_range(segs, *from, *to)?;
            if !by_db.is_finite() || *by_db <= 0.0 || *by_db > 2.0 * MAX_GAIN_DB {
                return Err(format!("turn it down by more than 0 and up to {} dB", 2.0 * MAX_GAIN_DB));
            }
            let s = set_gain(segs, *from, *to, |g| (g - by_db).max(-MAX_GAIN_DB), cx)?;
            Edited { segments: s, label: format!("Turn down {} to {} by {by_db:.1} dB", c(*from), c(*to)), joins: vec![*from, *to] }
        }
        Edit::Rebuild { from, to, take, start } => {
            check_range(segs, *from, *to)?;
            if to - from > secs(MAX_REBUILD_SECONDS, rate) {
                return Err(format!("only a very short span can be rebuilt: up to {} ms", (MAX_REBUILD_SECONDS * 1000.0).round()));
            }
            if cx.takes.get(take).map(|t| t.kind) != Some(TakeKind::Repair) {
                return Err("that take is not a repair".into());
            }
            let seg = cx.take_segment(take, *start, to - from)?;
            let (s, a, b) = cx.splice(segs, *from, *to, vec![seg], ripple, 0)?;
            // Times are in tenths, so a span this short is named by its length and where it starts.
            Edited { segments: s, label: format!("Rebuild {} at {} from the audio either side", seconds_words(to - from, rate), c(*from)), joins: vec![a, b] }
        }
        Edit::Soften { from, to, take, start } => {
            check_range(segs, *from, *to)?;
            if to - from > secs(MAX_SOFTEN_SECONDS, rate) {
                return Err(format!("only a plosive's burst is softened: up to {} ms", (MAX_SOFTEN_SECONDS * 1000.0).round()));
            }
            if cx.takes.get(take).map(|t| t.kind) != Some(TakeKind::Repair) {
                return Err("that take is not a repair".into());
            }
            let seg = cx.take_segment(take, *start, to - from)?;
            let (s, a, b) = cx.splice(segs, *from, *to, vec![seg], ripple, 0)?;
            Edited { segments: s, label: format!("Soften the plosive of {} at {}", seconds_words(to - from, rate), c(*from)), joins: vec![a, b] }
        }
        Edit::UndoRebuild { segment } => {
            let i = find_segment(segs, segment)?;
            let cur = &segs[i];
            let not = || "that piece is not a repair".to_string();
            let Source::Take { take, .. } = &cur.source else { return Err(not()) };
            let repair = cx.takes.get(take).map(|t| t.kind) == Some(TakeKind::Repair);
            // The edit that put this piece in: what it replaced is in its change, at the same place (a repair keeps
            // the length), and any gain given to the piece since is carried over.
            let (change, j) = tl
                .undo
                .iter()
                .rev()
                .find_map(|c| c.after.iter().position(|s| s.id == *segment).map(|j| (c, j)))
                .ok_or_else(|| if repair { "the audio this repair replaced is older than the edit history keeps, so it cannot be brought back on its own".to_string() } else { not() })?;
            // A piece of a take is a repair when a turn-down made it (a breath lowered, checklist 7b.06).
            let turned_down = change.label.starts_with("Turn down");
            if !repair && !turned_down {
                return Err(not());
            }
            // The pieces to bring back: this one, and for a turn-down that crossed a join, the other pieces it
            // turned down beside it that are still there together.
            let by = lowered_by(change);
            let lowered = |k: usize| by[k].is_some();
            let (mut k0, mut k1) = (j, j);
            if turned_down {
                while k0 > 0 && i > j - k0 && segs[i - (j - k0) - 1].id == change.after[k0 - 1].id && lowered(k0 - 1) {
                    k0 -= 1;
                }
                while k1 + 1 < change.after.len() && segs.get(i + (k1 - j) + 1).is_some_and(|s| s.id == change.after[k1 + 1].id) && lowered(k1 + 1) {
                    k1 += 1;
                }
            }
            let first = i - (j - k0);
            let mut pieces = Vec::new();
            for k in k0..=k1 {
                let now = &segs[first + (k - k0)];
                let off: u64 = change.after[..k].iter().map(|s| s.len).sum();
                let delta = now.gain_db - change.after[k].gain_db;
                let mut got = 0;
                let mut pos = 0;
                for s in &change.before {
                    let (a, b) = (pos, pos + s.len);
                    pos = b;
                    let (lo, hi) = (a.max(off), b.min(off + now.len));
                    if lo >= hi {
                        continue;
                    }
                    let mut p = s.clone();
                    p.id = cx.ids.next();
                    p.len = hi - lo;
                    if let Source::Take { start, .. } = &mut p.source {
                        *start += lo - a;
                    }
                    p.gain_db = (s.gain_db + delta).clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
                    p.fade_in = 0;
                    p.fade_out = 0;
                    p.crossfade = if got == 0 { now.crossfade } else { 0 };
                    got += p.len;
                    pieces.push(p);
                }
                if got != now.len {
                    return Err("the audio this repair replaced cannot be found in the edit history".into());
                }
            }
            let at = starts(segs)[first];
            let len: u64 = segs[first..=first + (k1 - k0)].iter().map(|s| s.len).sum();
            let mut s = segs.clone();
            s.splice(first..=first + (k1 - k0), pieces);
            fit(&mut s, cx.takes);
            let what = if change.label.starts_with("Soften") {
                "softening"
            } else if turned_down {
                "turn-down"
            } else {
                "rebuild"
            };
            Edited { segments: s, label: format!("Take back the {what} of {} at {}", seconds_words(len, rate), c(at)), joins: vec![at, at + len] }
        }
        Edit::Fades { segment, fade_in, fade_out } => {
            let i = find_segment(segs, segment)?;
            let max = secs(MAX_FADE_SECONDS, rate);
            if *fade_in > max || *fade_out > max {
                return Err(format!("fades here are short: up to {MAX_FADE_SECONDS} seconds"));
            }
            if fade_in + fade_out > segs[i].len {
                return Err("the fades are longer than the piece".into());
            }
            let mut s = segs.clone();
            s[i].fade_in = *fade_in;
            s[i].fade_out = *fade_out;
            Edited { segments: s, label: format!("Fades on the piece at {}", c(starts(segs)[i])), joins: vec![] }
        }
        Edit::Crossfade { segment, frames } => {
            let i = find_segment(segs, segment)?;
            if i == 0 {
                return Err("the chapter's first piece has nothing before it to crossfade with".into());
            }
            if *frames > secs(MAX_CROSSFADE_SECONDS, rate) {
                return Err(format!("a crossfade can be up to {MAX_CROSSFADE_SECONDS} second"));
            }
            let max = max_crossfade(&segs[i - 1], &segs[i], cx.takes);
            if *frames > max {
                return Err(format!("this join has audio for a crossfade of at most {}", seconds_words(max, rate)));
            }
            let mut s = segs.clone();
            s[i].crossfade = *frames & !1;
            let at = starts(segs)[i];
            Edited { segments: s, label: format!("Crossfade at {}", c(at)), joins: vec![at] }
        }
        Edit::Insert { at, take, start, len, crossfade } => {
            if !ripple {
                return Err("ripple is off, so nothing may move; turn ripple on to insert, or replace a selection instead".into());
            }
            let seg = cx.take_segment(take, *start, *len)?;
            let (s, a, b) = cx.splice(segs, *at, *at, vec![seg], true, (*crossfade).max(join))?;
            Edited { segments: s, label: format!("Insert {} at {}", seconds_words(*len, rate), c(*at)), joins: vec![a, b] }
        }
        Edit::Replace { from, to, take, start, len, crossfade } => {
            check_range(segs, *from, *to)?;
            let seg = cx.take_segment(take, *start, *len)?;
            let (s, a, b) = cx.splice(segs, *from, *to, vec![seg], ripple, (*crossfade).max(join))?;
            let diff = *len as i64 - (*to - *from) as i64;
            let change = match diff.signum() {
                0 => "the same length".to_string(),
                1 => format!("{} longer", seconds_words(diff as u64, rate)),
                _ => format!("{} shorter", seconds_words((-diff) as u64, rate)),
            };
            Edited { segments: s, label: format!("Replace {} to {} with take {take} ({change})", c(*from), c(*to)), joins: vec![a, b] }
        }
        Edit::PunchIn { at, take, start, crossfade } => {
            let total = length(segs);
            if *at > total {
                return Err("that place is past the end of the chapter".into());
            }
            let frames = cx.takes.get(take).map(|t| t.frames).ok_or_else(|| format!("there is no take {take}"))?;
            if *start >= frames {
                return Err("the new take has nothing after the punch-in point".into());
            }
            let seg = cx.take_segment(take, *start, frames - start)?;
            // Everything from the punch-in is replaced, so nothing after it can move: allowed with ripple off too.
            let (s, a, _) = cx.splice(segs, *at, total, vec![seg], true, (*crossfade).max(join))?;
            Edited { segments: s, label: format!("Punch in at {} (take {take})", c(*at)), joins: vec![a] }
        }
        Edit::RoomTone { from, to, take, gain_db } => {
            check_range(segs, *from, *to)?;
            let pieces = cx.room_tone(m, take.as_deref(), to - from, *gain_db)?;
            let (s, a, b) = cx.splice(segs, *from, *to, pieces, ripple, secs(ROOM_TONE_EDGE_SECONDS, rate))?;
            Edited { segments: s, label: format!("Room tone over {} to {}", c(*from), c(*to)), joins: vec![a, b] }
        }
        Edit::InsertRoomTone { at, len, take, gain_db } => {
            if !ripple {
                return Err("ripple is off, so nothing may move; turn ripple on to add room tone, or fill a selection instead".into());
            }
            if *len == 0 {
                return Err("say how much room tone to add".into());
            }
            let pieces = cx.room_tone(m, take.as_deref(), *len, *gain_db)?;
            let (s, a, b) = cx.splice(segs, *at, *at, pieces, true, secs(ROOM_TONE_EDGE_SECONDS, rate))?;
            Edited { segments: s, label: format!("Add {} of room tone at {}", seconds_words(*len, rate), c(*at)), joins: vec![a, b] }
        }
    })
}

/// Gives each piece of `[from, to)` a new gain worked out from the one it has. A join between pieces now at
/// different gains gets a short crossfade (the renderer makes it a straight ramp, since both sides are the same audio).
fn set_gain(segs: &[Segment], from: u64, to: u64, gain: impl Fn(f64) -> f64, cx: &mut Ctx) -> Result<Vec<Segment>, String> {
    set_pieces(segs, from, to, |seg| seg.gain_db = gain(seg.gain_db), cx)
}

/// Changes every piece of a range (cut at its ends), with a crossfade at each end so the change is not abrupt.
fn set_pieces(segs: &[Segment], from: u64, to: u64, change: impl Fn(&mut Segment), cx: &mut Ctx) -> Result<Vec<Segment>, String> {
    let join = cx.join();
    let mut s = segs.to_vec();
    let i = cut(&mut s, from, &mut cx.ids)?;
    let j = cut(&mut s, to, &mut cx.ids)?;
    for seg in &mut s[i..j] {
        change(seg);
    }
    if let Some(seg) = s.get_mut(i) {
        if i > 0 && seg.crossfade == 0 {
            seg.crossfade = join;
        }
    }
    if let Some(seg) = s.get_mut(j) {
        if seg.crossfade == 0 {
            seg.crossfade = join;
        }
    }
    fit(&mut s, cx.takes);
    Ok(s)
}

/// For each piece a change left (its `after`), how far below the audio it replaced it was turned down, if it was.
fn lowered_by(change: &Change) -> Vec<Option<f64>> {
    let mut off = 0;
    change
        .after
        .iter()
        .map(|a| {
            let mut pos = 0;
            let was = change.before.iter().find(|b| {
                let hit = pos <= off && off < pos + b.len;
                pos += b.len;
                hit
            });
            off += a.len;
            was.map(|b| b.gain_db - a.gain_db).filter(|d| *d > 0.0)
        })
        .collect()
}

/// The pieces of a section's edit that a turn-down lowered (a breath lowered, checklist 7b.06, or a selection
/// turned down, 7b.03), and by how much: what the editor shows, and what `Edit::UndoRebuild` takes back.
pub fn turned_down(tl: &Timeline) -> HashMap<String, f64> {
    let now: HashSet<&str> = tl.segments.iter().map(|s| s.id.as_str()).collect();
    let mut out = HashMap::new();
    for change in tl.undo.iter().rev().filter(|c| c.label.starts_with("Turn down")) {
        for (a, by) in change.after.iter().zip(lowered_by(change)) {
            if let Some(by) = by {
                if now.contains(a.id.as_str()) {
                    out.entry(a.id.clone()).or_insert(by);
                }
            }
        }
    }
    out
}

fn seconds_words(frames: u64, rate: u32) -> String {
    let s = frames as f64 / rate.max(1) as f64;
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else {
        format!("{s:.1} s")
    }
}

/// Works out an edit without making it: the timeline it would give and where its joins would be, so both joins of
/// a pickup can be heard before it is accepted (checklist 5.05).
pub fn preview(m: &Manifest, section: &str, edit: &Edit) -> Result<(Timeline, Vec<u64>), String> {
    let mut trial = m.clone();
    let joins = apply_edit(&mut trial, section, edit)?;
    let tl = trial.timeline(section).cloned().ok_or("this section has no edit")?;
    Ok((tl, joins))
}

/// Makes an edit: the segments change, the change is kept for undo, redo is cleared. Returns the joins.
pub fn apply_edit(m: &mut Manifest, section: &str, edit: &Edit) -> Result<Vec<u64>, String> {
    let ti = m.timelines.iter().position(|t| t.section == section).ok_or("this section has no edit yet; make one from its takes first")?;
    let takes = take_infos(m);
    let tl = m.timelines[ti].clone();
    let mut cx = Ctx { takes: &takes, rate: tl.sample_rate, ids: Ids { next: m.next_id } };
    let e = compute(m, &tl, edit, &mut cx)?;
    let change = diff(&tl.segments, &e.segments, e.label).ok_or("that changes nothing")?;
    m.next_id = cx.ids.next;
    let t = &mut m.timelines[ti];
    t.segments = e.segments;
    t.undo.push(change);
    if t.undo.len() > HISTORY {
        t.undo.remove(0);
    }
    t.redo.clear();
    t.revision += 1;
    Ok(e.joins)
}

/// The smallest change from `old` to `new`: the segments in between their common beginning and end.
fn diff(old: &[Segment], new: &[Segment], label: String) -> Option<Change> {
    if old == new {
        return None;
    }
    let p = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let q = old[p..].iter().rev().zip(new[p..].iter().rev()).take_while(|(a, b)| a == b).count();
    Some(Change { label, at: p, before: old[p..old.len() - q].to_vec(), after: new[p..new.len() - q].to_vec() })
}

/// Undoes the latest edit. Returns its label.
pub fn undo(m: &mut Manifest, section: &str) -> Result<String, String> {
    let t = m.timelines.iter_mut().find(|t| t.section == section).ok_or("this section has no edit")?;
    let c = t.undo.pop().ok_or("there is nothing to undo")?;
    t.segments.splice(c.at..c.at + c.after.len(), c.before.iter().cloned());
    let label = c.label.clone();
    t.redo.push(c);
    t.revision += 1;
    Ok(label)
}

/// Redoes the latest undone edit. Returns its label.
pub fn redo(m: &mut Manifest, section: &str) -> Result<String, String> {
    let t = m.timelines.iter_mut().find(|t| t.section == section).ok_or("this section has no edit")?;
    let c = t.redo.pop().ok_or("there is nothing to redo")?;
    t.segments.splice(c.at..c.at + c.before.len(), c.after.iter().cloned());
    let label = c.label.clone();
    t.undo.push(c);
    t.revision += 1;
    Ok(label)
}

/// Makes a section's timeline from its takes, end to end, in the order given.
pub fn create(m: &mut Manifest, section: &str, takes: &[String]) -> Result<(), String> {
    if m.section(section).is_none() {
        return Err(format!("there is no section {section}"));
    }
    if m.timeline(section).is_some() {
        return Err("this section already has an edit; add takes to it instead".into());
    }
    if takes.is_empty() {
        return Err("choose at least one take".into());
    }
    let infos = take_infos(m);
    let first = m.take(&takes[0]).ok_or_else(|| format!("there is no take {}", takes[0]))?;
    let rate = first.sample_rate;
    let mut cx = Ctx { takes: &infos, rate, ids: Ids { next: m.next_id } };
    let mut segments = Vec::new();
    for id in takes {
        let t = m.take(id).ok_or_else(|| format!("there is no take {id}"))?;
        if t.kind != TakeKind::Reading {
            return Err("room tone cannot start a chapter's edit; use a reading".into());
        }
        // The retail sample is cut from the book's own recordings (checklist 7.04); every other section is made from
        // its own takes.
        let sample = m.section(section).is_some_and(|s| s.role == SectionRole::RetailSample);
        if t.section.as_deref() != Some(section) && !sample {
            return Err(format!("take {id} reads another section"));
        }
        let mut s = cx.take_segment(id, 0, t.frames)?;
        s.crossfade = cx.join();
        segments.push(s);
    }
    fit(&mut segments, &infos);
    m.next_id = cx.ids.next;
    m.timelines.push(Timeline { section: section.into(), sample_rate: rate, ripple: true, segments, revision: 0, undo: Vec::new(), redo: Vec::new() });
    Ok(())
}

// ---- From the timeline to the takes and the text (checklists 5.02, 5.07, 5.08) ---------------------------------

/// The take and frame heard at a place in the timeline (outside crossfades; silence has none).
pub fn source_at(tl: &Timeline, position: u64) -> Option<(&str, u64)> {
    let st = starts(&tl.segments);
    let i = st.iter().rposition(|&s| s <= position)?;
    let s = &tl.segments[i];
    if position >= st[i] + s.len {
        return None;
    }
    match &s.source {
        Source::Take { take, start } => Some((take.as_str(), start + (position - st[i]))),
        Source::Silence => None,
    }
}

/// Every place in the timeline where a frame of a take is heard (usually one; none if it was cut or replaced).
pub fn positions_of(tl: &Timeline, take: &str, frame: u64) -> Vec<u64> {
    let st = starts(&tl.segments);
    tl.segments
        .iter()
        .zip(st)
        .filter_map(|(s, at)| match &s.source {
            Source::Take { take: t, start } if t == take && frame >= *start && frame < start + s.len => Some(at + (frame - start)),
            _ => None,
        })
        .collect()
}

/// Where a passage is in the edited audio, or why that needs a person.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PassageLink {
    pub block: String,
    /// Where it starts in the timeline (for a review, the best estimate, if there is one).
    pub position: Option<u64>,
    pub take: Option<String>,
    /// Why a person should check it: the audio it was linked to was cut or replaced, or is heard twice.
    pub review: Option<String>,
}

/// Every passage of the section, in reading order, placed in the edited audio from its anchors (checklist 5.07).
/// The newest take whose anchor is still heard wins, so a pickup's own anchors take over from the reading it
/// replaced.
pub fn passage_links(m: &Manifest, tl: &Timeline) -> Vec<PassageLink> {
    let Some(section) = m.section(&tl.section) else { return Vec::new() };
    let st = starts(&tl.segments);
    section
        .blocks
        .iter()
        .map(|block| {
            let anchors: Vec<(&Take, u64)> = m.takes.iter().rev().filter(|t| !t.discarded).filter_map(|t| t.anchors.iter().find(|a| &a.block == block).map(|a| (t, a.frame))).collect();
            if anchors.is_empty() {
                return PassageLink { block: block.clone(), position: None, take: None, review: None };
            }
            for (t, frame) in &anchors {
                let at = positions_of(tl, &t.id, *frame);
                if let Some(&p) = at.first() {
                    let review = (at.len() > 1).then(|| "this passage's audio is heard more than once in the chapter".to_string());
                    return PassageLink { block: block.clone(), position: Some(p), take: Some(t.id.clone()), review };
                }
            }
            // Linked, but none of the linked audio is heard any more. Estimate: where that take's audio resumes.
            let (t, frame) = anchors[0];
            let estimate = tl.segments.iter().zip(&st).filter(|(s, _)| matches!(&s.source, Source::Take { take, start } if *take == t.id && *start > frame)).map(|(_, &at)| at).next();
            PassageLink { block: block.clone(), position: estimate, take: Some(t.id.clone()), review: Some("the audio this passage was linked to was cut or replaced: place it again".to_string()) }
        })
        .collect()
}

/// The passage being read at a place in the edited audio: the last placed passage at or before it.
pub fn passage_at(links: &[PassageLink], position: u64) -> Option<&str> {
    links.iter().filter(|l| l.position.is_some_and(|p| p <= position)).max_by_key(|l| l.position).map(|l| l.block.as_str())
}

/// A mark made while recording, placed in the edited audio (checklist 5.08).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MarkLink {
    pub take: String,
    /// The mark's place in its take's list (for `Op::ResolveMark`).
    pub index: usize,
    pub kind: MarkKind,
    pub note: String,
    pub resolved: bool,
    /// Where it is heard; None if the audio around it was cut out (often how an issue was fixed).
    pub position: Option<u64>,
}

/// Every mark in the takes this timeline uses, in the order heard; marks whose audio was cut come last.
pub fn mark_links(m: &Manifest, tl: &Timeline) -> Vec<MarkLink> {
    let used: Vec<&str> = tl.segments.iter().filter_map(|s| match &s.source {
        Source::Take { take, .. } => Some(take.as_str()),
        Source::Silence => None,
    }).collect();
    let mut out: Vec<MarkLink> = m
        .takes
        .iter()
        .filter(|t| t.kind == TakeKind::Reading && used.contains(&t.id.as_str()))
        .flat_map(|t| {
            t.marks.iter().enumerate().map(move |(index, mk)| MarkLink {
                take: t.id.clone(),
                index,
                kind: mk.kind,
                note: mk.note.clone(),
                resolved: mk.resolved,
                position: positions_of(tl, &t.id, mk.frame).first().copied(),
            })
        })
        .collect();
    out.sort_by_key(|l| l.position.unwrap_or(u64::MAX));
    out
}

/// Room tone heard twice in one chapter: the same stretch of a clip used in two places (a pattern a listener can
/// pick out). Returns the positions of each pair.
pub fn repeated_room_tone(m: &Manifest, tl: &Timeline) -> Vec<(u64, u64)> {
    let st = starts(&tl.segments);
    let tone: Vec<(&str, u64, u64, u64)> = tl
        .segments
        .iter()
        .zip(&st)
        .filter_map(|(s, &at)| match &s.source {
            Source::Take { take, start } if m.take(take).is_some_and(|t| t.kind == TakeKind::RoomTone) => Some((take.as_str(), *start, start + s.len, at)),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for (i, a) in tone.iter().enumerate() {
        for b in &tone[i + 1..] {
            if a.0 == b.0 && a.1 < b.2 && b.1 < a.2 {
                out.push((a.3, b.3));
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn manifest_with(takes: &[(&str, TakeKind, u64)]) -> Manifest {
        let mut m = Manifest::new("p-t".into(), "Book", "2026-11-27T00:00:00Z");
        m.sections.push(Section { id: "s-1".into(), role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: "01 One".into(), file_name_set: false, blocks: vec!["b-1".into(), "b-2".into(), "b-3".into()] });
        for (id, kind, frames) in takes {
            m.takes.push(Take {
                id: id.to_string(),
                kind: *kind,
                section: (*kind == TakeKind::Reading).then(|| "s-1".to_string()),
                revision: None,
                file: format!("takes/{id}.wav"),
                started: String::new(),
                device: DeviceInfo { host: "test".into(), name: "Test".into(), device_rate: 1000, device_channels: 1, sample_format: "F32".into(), channel: 0 },
                sample_rate: 1000,
                bits: 24,
                frames: *frames,
                status: TakeStatus::Complete,
                anchors: vec![],
                marks: vec![],
                room_tone: (*kind == TakeKind::RoomTone).then(|| RoomToneSetup { approved: true, ..Default::default() }),
                checkpoint: None,
                discarded: false,
            });
        }
        m.next_id = 100;
        m
    }

    fn spans(m: &Manifest) -> Vec<(String, u64, u64)> {
        m.timeline("s-1")
            .unwrap()
            .segments
            .iter()
            .map(|s| match &s.source {
                Source::Take { take, start } => (take.clone(), *start, s.len),
                Source::Silence => ("silence".into(), 0, s.len),
            })
            .collect()
    }

    fn sp(t: &str, a: u64, n: u64) -> (String, u64, u64) {
        (t.into(), a, n)
    }

    #[test]
    fn ripple_on_closes_the_gap_and_off_leaves_silence() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 2000, to: 3000 }).unwrap();
        assert_eq!(spans(&m), vec![sp("t-1", 0, 2000), sp("t-1", 3000, 7000)]);
        assert_eq!(m.timeline("s-1").unwrap().segments[1].crossfade, 4, "a new join gets the default crossfade (5 ms at 1 kHz, made even)");
        m.timelines[0].ripple = false;
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 4000, to: 5000 }).unwrap();
        assert_eq!(spans(&m), vec![sp("t-1", 0, 2000), sp("t-1", 3000, 2000), sp("silence", 0, 1000), sp("t-1", 6000, 4000)]);
        assert_eq!(length(&m.timelines[0].segments), 9000, "with ripple off the length stays");
        let err = apply_edit(&mut m, "s-1", &Edit::Replace { from: 0, to: 100, take: "t-1".into(), start: 0, len: 200, crossfade: 0 }).unwrap_err();
        assert!(err.contains("ripple is off"), "{err}");
    }

    #[test]
    fn undo_and_redo_restore_the_exact_segments() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000), ("t-2", TakeKind::Reading, 3000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let start = m.timelines[0].segments.clone();
        let mut states = vec![start.clone()];
        let edits = [
            Edit::Split { at: 5000 },
            Edit::Delete { from: 1000, to: 1500 },
            Edit::Gain { from: 100, to: 900, gain_db: -3.0 },
            Edit::Replace { from: 6000, to: 7000, take: "t-2".into(), start: 500, len: 1800, crossfade: 20 },
            Edit::Move { from: 0, to: 500, dest: 9000 },
        ];
        for e in &edits {
            apply_edit(&mut m, "s-1", e).unwrap();
            states.push(m.timelines[0].segments.clone());
        }
        for i in (0..edits.len()).rev() {
            undo(&mut m, "s-1").unwrap();
            assert_eq!(m.timelines[0].segments, states[i], "undo {i}");
        }
        assert_eq!(undo(&mut m, "s-1").unwrap_err(), "there is nothing to undo");
        for (i, state) in states.iter().enumerate().skip(1) {
            redo(&mut m, "s-1").unwrap();
            assert_eq!(&m.timelines[0].segments, state, "redo {i}");
        }
        undo(&mut m, "s-1").unwrap();
        apply_edit(&mut m, "s-1", &Edit::Split { at: 50 }).unwrap();
        assert!(m.timelines[0].redo.is_empty(), "a new edit clears redo");
        assert_eq!(m.timelines[0].revision, 5 + 5 + 5 + 1 + 1);
    }

    #[test]
    fn turning_down_is_from_the_gain_each_piece_has() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: 5000, gain_db: -3.0 }).unwrap();
        apply_edit(&mut m, "s-1", &Edit::TurnDown { from: 4000, to: 6000, by_db: 6.0 }).unwrap();
        let gains: Vec<(u64, f64)> = m.timelines[0].segments.iter().map(|s| (s.len, s.gain_db)).collect();
        assert_eq!(gains, vec![(4000, -3.0), (1000, -9.0), (1000, -6.0), (4000, 0.0)]);
        assert_eq!(m.timelines[0].undo.last().unwrap().label, "Turn down 0:04.0 to 0:06.0 by 6.0 dB");
        // Never below the lowest gain; nothing turned down by nothing or by a negative amount.
        apply_edit(&mut m, "s-1", &Edit::TurnDown { from: 4000, to: 5000, by_db: 40.0 }).unwrap();
        assert_eq!(m.timelines[0].segments[1].gain_db, -MAX_GAIN_DB);
        assert!(apply_edit(&mut m, "s-1", &Edit::TurnDown { from: 0, to: 100, by_db: 0.0 }).is_err());
        assert!(apply_edit(&mut m, "s-1", &Edit::TurnDown { from: 0, to: 100, by_db: -3.0 }).is_err());
    }

    #[test]
    fn a_longer_and_a_shorter_pickup_move_what_follows() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000), ("t-2", TakeKind::Reading, 4000)]);
        m.takes[0].anchors = vec![Anchor { block: "b-1".into(), frame: 0 }, Anchor { block: "b-2".into(), frame: 4000 }, Anchor { block: "b-3".into(), frame: 8000 }];
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        // The pickup rereads b-2 (4000..6000 in the original) and is 500 frames longer.
        m.takes[1].anchors = vec![Anchor { block: "b-2".into(), frame: 1000 }];
        let (trial, joins) = preview(&m, "s-1", &Edit::Replace { from: 4000, to: 6000, take: "t-2".into(), start: 1000, len: 2500, crossfade: 0 }).unwrap();
        assert_eq!(joins, vec![4000, 6500], "both joins, to audition before accepting");
        assert_eq!(m.timelines[0].revision, 0, "a preview changes nothing");
        assert_eq!(length(&trial.segments), 10_500);
        apply_edit(&mut m, "s-1", &Edit::Replace { from: 4000, to: 6000, take: "t-2".into(), start: 1000, len: 2500, crossfade: 0 }).unwrap();
        let links = passage_links(&m, m.timeline("s-1").unwrap());
        assert_eq!(links.iter().map(|l| l.position).collect::<Vec<_>>(), vec![Some(0), Some(4000), Some(8500)], "b-3 moved 500 later");
        assert_eq!(links[1].take.as_deref(), Some("t-2"), "the pickup's own anchor wins");
        assert!(links.iter().all(|l| l.review.is_none()), "{links:?}");
        undo(&mut m, "s-1").unwrap();
        apply_edit(&mut m, "s-1", &Edit::Replace { from: 4000, to: 6000, take: "t-2".into(), start: 1000, len: 1500, crossfade: 0 }).unwrap();
        let links = passage_links(&m, m.timeline("s-1").unwrap());
        assert_eq!(links[2].position, Some(7500), "a shorter pickup moves it earlier");
        undo(&mut m, "s-1").unwrap();
        let links = passage_links(&m, m.timeline("s-1").unwrap());
        assert_eq!((links[1].position, links[1].take.as_deref(), links[2].position), (Some(4000), Some("t-1"), Some(8000)), "undo puts the old reading and positions back");
    }

    #[test]
    fn links_to_cut_audio_are_flagged_for_review() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000)]);
        m.takes[0].anchors = vec![Anchor { block: "b-1".into(), frame: 0 }, Anchor { block: "b-2".into(), frame: 4000 }, Anchor { block: "b-3".into(), frame: 8000 }];
        m.takes[0].marks = vec![Mark { frame: 4500, kind: MarkKind::Issue, note: String::new(), resolved: false }, Mark { frame: 9000, kind: MarkKind::Issue, note: String::new(), resolved: false }];
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 3900, to: 4600 }).unwrap();
        let tl = m.timeline("s-1").unwrap();
        let links = passage_links(&m, tl);
        assert_eq!(links[1].review.as_deref(), Some("the audio this passage was linked to was cut or replaced: place it again"));
        assert_eq!(links[1].position, Some(3900), "estimated where its take resumes");
        assert_eq!(links[2].position, Some(7300));
        let marks = mark_links(&m, tl);
        assert_eq!(marks.iter().map(|k| k.position).collect::<Vec<_>>(), vec![Some(8300), None], "the issue cut out is listed last, unplaced");
        // Copy the end of the chapter to the start: b-3's audio is now heard twice.
        let tail = m.timelines[0].segments.last().unwrap().clone();
        let Source::Take { start, .. } = tail.source else { panic!() };
        apply_edit(&mut m, "s-1", &Edit::Insert { at: 0, take: "t-1".into(), start, len: tail.len, crossfade: 0 }).unwrap();
        let links = passage_links(&m, m.timeline("s-1").unwrap());
        assert!(links[2].review.as_deref().unwrap().contains("more than once"), "{links:?}");
    }

    #[test]
    fn punch_in_replaces_to_the_end_and_keeps_the_old_take() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000), ("t-2", TakeKind::Reading, 6000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        m.timelines[0].ripple = false;
        // Recording started 3000 frames before the punch point (the pre-roll), so frame 3000 of t-2 is at 7000.
        apply_edit(&mut m, "s-1", &Edit::PunchIn { at: 7000, take: "t-2".into(), start: 3000, crossfade: 10 }).unwrap();
        assert_eq!(spans(&m), vec![sp("t-1", 0, 7000), sp("t-2", 3000, 3000)]);
        assert_eq!(m.timelines[0].segments[1].crossfade, 10);
        undo(&mut m, "s-1").unwrap();
        assert_eq!(spans(&m), vec![sp("t-1", 0, 10_000)], "the earlier reading comes back");
    }

    #[test]
    fn crossfades_never_reach_past_the_audio_there_is() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000), ("t-2", TakeKind::Reading, 1000)]);
        create(&mut m, "s-1", &["t-1".into(), "t-2".into()]).unwrap();
        assert_eq!(m.timelines[0].segments[1].crossfade, 0, "two whole takes have no audio past the join");
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 5000, to: 6000 }).unwrap();
        let g = m.timelines[0].segments[1].id.clone();
        let whole = m.timelines[0].segments[2].id.clone();
        let err = apply_edit(&mut m, "s-1", &Edit::Crossfade { segment: whole, frames: 100 }).unwrap_err();
        assert_eq!(err, "this join has audio for a crossfade of at most 0 ms");
        assert!(apply_edit(&mut m, "s-1", &Edit::Crossfade { segment: g.clone(), frames: 1001 }).is_err(), "a crossfade is at most a second");
        apply_edit(&mut m, "s-1", &Edit::Crossfade { segment: g, frames: 101 }).unwrap();
        assert_eq!(m.timelines[0].segments[1].crossfade, 100, "made even, half each side");
        let err = apply_edit(&mut m, "s-1", &Edit::Insert { at: 0, take: "t-9".into(), start: 0, len: 10, crossfade: 0 }).unwrap_err();
        assert!(err.contains("no take"));
    }

    #[test]
    fn room_tone_fills_without_looping_one_stretch() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000), ("rt-1", TakeKind::RoomTone, 3000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::RoomTone { from: 1000, to: 1500, take: None, gain_db: -1.0 }).unwrap();
        apply_edit(&mut m, "s-1", &Edit::RoomTone { from: 3000, to: 3500, take: None, gain_db: 0.0 }).unwrap();
        let tl = m.timeline("s-1").unwrap();
        assert_eq!(length(&tl.segments), 10_000, "a fill keeps the pause as long as it was");
        let tones: Vec<u64> = tl.segments.iter().filter_map(|s| match &s.source { Source::Take { take, start } if take == "rt-1" => Some(*start), _ => None }).collect();
        assert_eq!(tones.len(), 2);
        assert_ne!(tones[0], tones[1], "the second fill starts elsewhere in the clip");
        assert!(repeated_room_tone(&m, tl).is_empty());
        // Head room tone longer than the clip: pieces from different places, crossfaded.
        apply_edit(&mut m, "s-1", &Edit::InsertRoomTone { at: 0, len: 5000, take: None, gain_db: 0.0 }).unwrap();
        let tl = m.timeline("s-1").unwrap();
        let head: Vec<&Segment> = tl.segments.iter().take_while(|s| matches!(&s.source, Source::Take { take, .. } if take == "rt-1")).collect();
        assert!(head.len() >= 2, "{head:?}");
        assert_eq!(head.iter().map(|s| s.len).sum::<u64>(), 5000);
        assert!(head[1..].iter().all(|s| s.crossfade == 50), "pieces join with 50 ms crossfades");
        assert!(!repeated_room_tone(&m, tl).is_empty(), "more than the clip holds is reported as repeating");
        let err = apply_edit(&mut m, "s-1", &Edit::RoomTone { from: 0, to: 10, take: Some("t-1".into()), gain_db: 0.0 }).unwrap_err();
        assert_eq!(err, "that take is not room tone");
    }

    #[test]
    fn trim_fades_and_split() {
        let mut m = manifest_with(&[("t-1", TakeKind::Reading, 10_000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 0, to: 1000 }).unwrap();
        let g = m.timelines[0].segments[0].id.clone();
        apply_edit(&mut m, "s-1", &Edit::Trim { segment: g.clone(), start: 500, len: 9000 }).unwrap();
        assert_eq!(spans(&m), vec![sp("t-1", 500, 9000)], "trimmed back out into the audio cut before");
        apply_edit(&mut m, "s-1", &Edit::Fades { segment: g.clone(), fade_in: 100, fade_out: 200 }).unwrap();
        assert!(apply_edit(&mut m, "s-1", &Edit::Fades { segment: g.clone(), fade_in: 2001, fade_out: 0 }).is_err(), "fades are short");
        apply_edit(&mut m, "s-1", &Edit::Split { at: 4000 }).unwrap();
        let s = &m.timelines[0].segments;
        assert_eq!((s[0].fade_in, s[0].fade_out, s[1].fade_in, s[1].fade_out), (100, 0, 0, 200), "each half keeps its own end's fade");
        assert_eq!(s[1].crossfade, 0, "a split is not a join");
        assert!(apply_edit(&mut m, "s-1", &Edit::Split { at: 4000 }).is_err(), "already split there");
        assert_eq!(clock(61_250, 1000), "1:01.3");
    }
}
