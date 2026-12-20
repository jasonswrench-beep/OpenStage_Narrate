//! Proofing and pickups (checklists 6.02 to 6.06): logging a problem heard in a chapter, following it through
//! recording, placing and verifying its fix, agreed deviations from the script, and chapter and book signoffs that
//! go stale when the audio changes after them.
//!
//! A pickup is tied to the text (its passage's stable id) and to the recording (the take and frame heard), never to
//! a time in the chapter alone: times move with every edit, takes do not. Its place in the chapter now is worked out
//! from those whenever it is asked for.
//!
//! These functions change the manifest only through `ops::apply` (so every change is journaled), and read nothing
//! but the manifest, so replaying the journal gives the same result.

use super::model::*;
use super::timeline::{self, Edit};
use serde::{Deserialize, Serialize};

fn edit_revision(m: &Manifest, section: &str) -> u64 {
    m.timeline(section).map(|t| t.revision).unwrap_or(0)
}

fn pickup_mut<'a>(m: &'a mut Manifest, id: &str) -> Result<&'a mut Pickup, String> {
    m.pickups.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("there is no pickup {id}"))
}

fn event(m: &Manifest, p: &Pickup, at: &str, by: &str, what: String) -> PickupEvent {
    PickupEvent { at: at.into(), by: by.into(), what, edit_revision: edit_revision(m, &p.section) }
}

pub fn kind_words(k: PickupKind) -> &'static str {
    match k {
        PickupKind::Misread => "misread",
        PickupKind::Omission => "words left out",
        PickupKind::Addition => "words added",
        PickupKind::Repetition => "read twice",
        PickupKind::Mispronunciation => "mispronounced",
        PickupKind::Noise => "noise",
        PickupKind::Pacing => "pacing",
        PickupKind::Performance => "performance",
        PickupKind::Edit => "an edit heard",
        PickupKind::Other => "other",
    }
}

pub fn status_words(s: PickupStatus) -> &'static str {
    match s {
        PickupStatus::Open => "open",
        PickupStatus::Recorded => "recorded",
        PickupStatus::Placed => "placed",
        PickupStatus::Verified => "verified",
        PickupStatus::Accepted => "accepted as read",
        PickupStatus::Dismissed => "dismissed",
    }
}

/// What a person writes when logging or changing a pickup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PickupText {
    pub kind: PickupKind,
    pub replacement: String,
    pub context_before: String,
    pub context_after: String,
    pub note: String,
    pub clip: bool,
}

/// Logs a pickup at a place in a section's chapter. The passage is the one given, or the one being read there.
#[allow(clippy::too_many_arguments)]
pub fn add(m: &mut Manifest, section: &str, position: u64, span: u64, block: Option<&str>, text: &PickupText, by: &str, at: &str) -> Result<(), String> {
    let s = m.section(section).ok_or_else(|| format!("there is no section {section}"))?;
    if let Some(b) = block {
        if !s.blocks.iter().any(|x| x == b) {
            return Err("that passage is not in this section".into());
        }
    }
    if text.replacement.trim().is_empty() && text.note.trim().is_empty() {
        return Err("say what to read, or what was heard".into());
    }
    let (heard, revision, block) = match m.timeline(section) {
        Some(tl) => {
            if position > timeline::length(&tl.segments) {
                return Err("that place is past the end of the chapter".into());
            }
            let heard = timeline::source_at(tl, position).map(|(take, frame)| TakeFrame { take: take.into(), frame });
            let found = block.map(String::from).or_else(|| {
                let links = timeline::passage_links(m, tl);
                timeline::passage_at(&links, position).map(String::from)
            });
            (heard, tl.revision, found)
        }
        None => (None, 0, block.map(String::from)),
    };
    let id = m.new_id("k");
    let text_revision = m.recording_revision.clone().or_else(|| m.current_revision.clone());
    let mut p = Pickup {
        id,
        section: section.into(),
        block,
        text_revision,
        heard,
        span,
        logged_position: position,
        logged_revision: revision,
        kind: text.kind,
        replacement: text.replacement.clone(),
        context_before: text.context_before.clone(),
        context_after: text.context_after.clone(),
        note: text.note.clone(),
        status: PickupStatus::Open,
        resolution: String::new(),
        take: None,
        placed: None,
        verified: None,
        clip: text.clip,
        history: Vec::new(),
        suggested: None,
    };
    let e = event(m, &p, at, by, format!("logged ({})", kind_words(text.kind)));
    p.history.push(e);
    m.pickups.push(p);
    Ok(())
}

pub fn edit(m: &mut Manifest, id: &str, text: &PickupText, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    let e = event(m, &p, at, by, "changed its words".into());
    let p = pickup_mut(m, id)?;
    p.kind = text.kind;
    p.replacement = text.replacement.clone();
    p.context_before = text.context_before.clone();
    p.context_after = text.context_after.clone();
    p.note = text.note.clone();
    p.clip = text.clip;
    p.history.push(e);
    Ok(())
}

/// Changes a pickup's status by hand: reopen it, verify its fix, accept it as read, or dismiss it.
pub fn set_status(m: &mut Manifest, id: &str, status: PickupStatus, reason: &str, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    match status {
        PickupStatus::Recorded | PickupStatus::Placed => return Err("a pickup is recorded and placed by recording and placing its fix".into()),
        PickupStatus::Verified if p.status != PickupStatus::Placed => return Err("only a placed fix can be verified: place it first".into()),
        PickupStatus::Accepted | PickupStatus::Dismissed if reason.trim().is_empty() => return Err("say why, so the reason stays with the book".into()),
        _ => {}
    }
    let verified = if status == PickupStatus::Verified { heard_now(m, &p) } else { None };
    let what = match status {
        PickupStatus::Open => "reopened".to_string(),
        PickupStatus::Verified => "verified: the fix was heard in place".to_string(),
        PickupStatus::Accepted => format!("accepted as read: {}", reason.trim()),
        PickupStatus::Dismissed => format!("dismissed: {}", reason.trim()),
        _ => unreachable!(),
    };
    let e = event(m, &p, at, by, what);
    let q = pickup_mut(m, id)?;
    if let Some(s) = q.suggested.as_mut().filter(|_| status != PickupStatus::Open) {
        s.reviewed = true;
    }
    q.status = status;
    q.resolution = if matches!(status, PickupStatus::Accepted | PickupStatus::Dismissed) { reason.trim().into() } else { String::new() };
    q.verified = verified;
    q.history.push(e);
    Ok(())
}

/// The narrator has recorded the fix in `take`.
pub fn recorded(m: &mut Manifest, id: &str, take: &str, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    let t = m.take(take).ok_or_else(|| format!("there is no take {take}"))?;
    if t.kind != TakeKind::Reading || t.frames == 0 {
        return Err("that take holds no reading".into());
    }
    let e = event(m, &p, at, by, format!("recorded in take {take}"));
    let q = pickup_mut(m, id)?;
    q.take = Some(take.into());
    q.status = PickupStatus::Recorded;
    q.history.push(e);
    Ok(())
}

/// Places a pickup's fix with one edit, in the same journal line as the edit, so the pickup and the chapter can never
/// disagree: a bounded replacement, an insert or a punch-in from its take, or (a line read twice, a noise) a deletion.
/// Where the fix is heard is kept as the take and frame now heard at the edit's first join.
pub fn place(m: &mut Manifest, id: &str, e: &Edit, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    if let Edit::Replace { take, .. } | Edit::Insert { take, .. } | Edit::PunchIn { take, .. } = e {
        if p.take.as_deref().is_some_and(|t| t != take) {
            return Err(format!("this pickup was recorded in take {}, not {take}", p.take.as_deref().unwrap_or("")));
        }
    }
    let joins = timeline::apply_edit(m, &p.section, e)?;
    let tl = m.timeline(&p.section).ok_or("this section has no edit")?;
    let label = tl.undo.last().map(|c| c.label.clone()).unwrap_or_default();
    let placed = match e {
        Edit::Replace { take, start, .. } | Edit::Insert { take, start, .. } | Edit::PunchIn { take, start, .. } => Some(TakeFrame { take: take.clone(), frame: *start }),
        _ => joins.first().and_then(|&j| timeline::source_at(tl, j)).map(|(take, frame)| TakeFrame { take: take.into(), frame }),
    };
    let ev = event(m, &p, at, by, format!("placed: {label}"));
    let q = pickup_mut(m, id)?;
    if let Edit::Replace { take, .. } | Edit::Insert { take, .. } | Edit::PunchIn { take, .. } = e {
        q.take = Some(take.clone());
    }
    q.placed = placed;
    q.status = PickupStatus::Placed;
    q.verified = None;
    q.history.push(ev);
    Ok(())
}

// ---- Issues the scan suggested (checklist 7b.09) -----------------------------------------------------------------

pub fn issue_words(i: Issue) -> &'static str {
    match i {
        Issue::Click => "a mouth click",
        Issue::Plosive => "a plosive",
        Issue::LoudBreath => "a loud breath",
        Issue::NoiseSpike => "a noise in a pause",
        Issue::Clipping => "clipping",
        Issue::LongPause => "a long pause",
        Issue::AbruptCut => "an abrupt cut",
    }
}

/// The kind of problem a suggested issue is logged as.
pub fn issue_kind(i: Issue) -> PickupKind {
    match i {
        Issue::Click | Issue::Plosive | Issue::LoudBreath | Issue::NoiseSpike | Issue::Clipping => PickupKind::Noise,
        Issue::LongPause => PickupKind::Pacing,
        Issue::AbruptCut => PickupKind::Edit,
    }
}

/// How close two findings of the same issue may be and still be the same one: a scan of audio worked out again
/// places a finding a few milliseconds differently.
pub const SAME_PLACE_SECONDS: f64 = 0.05;

fn overlaps(a: (u64, u64), b: (u64, u64), slack: u64) -> bool {
    a.0 < b.1 + slack && b.0 < a.1 + slack
}

/// The pickup already suggested for this finding, if there is one, whatever became of it (dismissed included): the
/// same issue in the same recording (the take and frames heard), or heard at the same place in the chapter now.
pub fn already_suggested<'m>(m: &'m Manifest, section: &str, s: &Suggestion) -> Option<&'m Pickup> {
    let tl = m.timeline(section)?;
    let slack = (SAME_PLACE_SECONDS * tl.sample_rate as f64) as u64;
    let span = s.to.saturating_sub(s.from);
    let source = timeline::source_at(tl, s.from);
    m.pickups.iter().filter(|p| p.section == section && p.suggested.as_ref().is_some_and(|x| x.issue == s.issue)).find(|p| {
        let same_audio = match (&p.heard, source) {
            (Some(h), Some((take, frame))) => h.take == take && overlaps((h.frame, h.frame + p.span), (frame, frame + span), slack),
            _ => false,
        };
        let place = place_of(m, p);
        let same_place = matches!(place.found, Found::Fix | Found::Heard) && place.position.is_some_and(|at| overlaps((at, at + p.span), (s.from, s.to), slack));
        same_audio || same_place
    })
}

/// Sends what a scan found to the queue, each as a pickup marked review required, leaving out any already
/// suggested (so a dismissed one does not come back). Refused if the chapter was edited after the scan.
pub fn suggest(m: &mut Manifest, section: &str, edit_revision: u64, found: &[Suggestion], by: &str, at: &str) -> Result<(), String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    if tl.revision != edit_revision {
        return Err("the chapter was edited after it was scanned; scan it again".into());
    }
    let total = timeline::length(&tl.segments);
    for s in found {
        if s.from > s.to || s.to > total {
            return Err("a finding is outside the chapter".into());
        }
        if already_suggested(m, section, s).is_some() {
            continue;
        }
        let text = PickupText { kind: issue_kind(s.issue), replacement: String::new(), context_before: String::new(), context_after: String::new(), note: s.words.clone(), clip: true };
        add(m, section, s.from, s.to - s.from, None, &text, by, at)?;
        let p = m.pickups.last_mut().expect("just added");
        p.suggested = Some(Suggested { issue: s.issue, reviewed: false, pieces: Vec::new() });
        p.history[0].what = format!("suggested by the scan ({}): review required", issue_words(s.issue));
    }
    Ok(())
}

/// Whether a pickup is a suggestion nobody has reviewed yet.
pub fn review_required(p: &Pickup) -> bool {
    p.suggested.as_ref().is_some_and(|s| !s.reviewed)
}

/// A listener agrees a suggested issue is a problem: it stays open, as a pickup that needs its fix.
pub fn accept(m: &mut Manifest, id: &str, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    if !review_required(&p) {
        return Err("only a suggestion still to be reviewed can be accepted".into());
    }
    let e = event(m, &p, at, by, "accepted: it needs fixing".into());
    let q = pickup_mut(m, id)?;
    if let Some(s) = q.suggested.as_mut() {
        s.reviewed = true;
    }
    q.history.push(e);
    Ok(())
}

/// After the repair (an edit, already applied) of a suggested issue at `from`: the pickup is placed, its fix being
/// what is heard at `from` now, to be verified by listening like any other.
pub fn repaired(m: &mut Manifest, id: &str, from: u64, by: &str, at: &str) -> Result<(), String> {
    let p = m.pickup(id).ok_or_else(|| format!("there is no pickup {id}"))?.clone();
    let tl = m.timeline(&p.section).ok_or("this section has no edit")?;
    let change = tl.undo.last().ok_or("the repair made no edit")?;
    let label = change.label.clone();
    // The pieces whose sound the repair changed (a lowered piece, a repair take's), not the pieces either side it
    // only trimmed; for a cut, which changes no piece's sound, the trimmed pieces at its join.
    let new: Vec<&Segment> = change.after.iter().filter(|a| !change.before.iter().any(|b| b.id == a.id)).collect();
    let as_before = |a: &Segment| {
        change.before.iter().any(|b| match (&a.source, &b.source) {
            (Source::Take { take: ta, start: sa }, Source::Take { take: tb, start: sb }) => ta == tb && sa >= sb && sa + a.len <= sb + b.len && a.gain_db == b.gain_db && a.tone_match == b.tone_match,
            (Source::Silence, Source::Silence) => true,
            _ => false,
        })
    };
    let changed: Vec<String> = new.iter().filter(|a| !as_before(a)).map(|a| a.id.clone()).collect();
    let pieces = if changed.is_empty() { new.iter().map(|a| a.id.clone()).collect() } else { changed };
    let placed = timeline::source_at(tl, from).map(|(take, frame)| TakeFrame { take: take.into(), frame });
    let e = event(m, &p, at, by, format!("repaired: {label}"));
    let q = pickup_mut(m, id)?;
    if let Some(s) = q.suggested.as_mut() {
        s.reviewed = true;
        s.pieces = pieces;
    }
    q.placed = placed;
    q.status = PickupStatus::Placed;
    q.verified = None;
    q.history.push(e);
    Ok(())
}

/// What is heard at a pickup's place now (for verification).
fn heard_now(m: &Manifest, p: &Pickup) -> Option<TakeFrame> {
    let tl = m.timeline(&p.section)?;
    let at = place_of(m, p).position?;
    timeline::source_at(tl, at).map(|(take, frame)| TakeFrame { take: take.into(), frame })
}

/// How a pickup's place in the chapter was found.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    /// Its fix is heard here.
    Fix,
    /// The audio it was logged against is heard here.
    Heard,
    /// That audio is no longer heard; this is where its passage starts.
    Passage,
    /// Nowhere: the section has no edit, or nothing of it can be found.
    Nowhere,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Place {
    pub position: Option<u64>,
    pub found: Found,
}

/// Where a pickup is in its chapter now: its fix if placed and heard, else the audio it was logged against, else its
/// passage (checklist 6.03: the queue shows the current place, whatever was edited since).
pub fn place_of(m: &Manifest, p: &Pickup) -> Place {
    let Some(tl) = m.timeline(&p.section) else { return Place { position: None, found: Found::Nowhere } };
    let repair_in = match &p.suggested {
        Some(s) if !s.pieces.is_empty() => s.pieces.iter().any(|id| tl.segments.iter().any(|x| &x.id == id)),
        _ => true,
    };
    if let Some(f) = p.placed.as_ref().filter(|_| repair_in) {
        if let Some(&at) = timeline::positions_of(tl, &f.take, f.frame).first() {
            return Place { position: Some(at), found: Found::Fix };
        }
    }
    if let Some(h) = &p.heard {
        if let Some(&at) = timeline::positions_of(tl, &h.take, h.frame).first() {
            return Place { position: Some(at), found: Found::Heard };
        }
    }
    if let Some(b) = &p.block {
        if let Some(l) = timeline::passage_links(m, tl).into_iter().find(|l| &l.block == b) {
            if let Some(at) = l.position {
                return Place { position: Some(at), found: Found::Passage };
            }
        }
    }
    Place { position: None, found: Found::Nowhere }
}

/// Why a pickup needs someone's attention despite its status, if it does: its fix was taken out (an undo), or the
/// audio changed after it was verified (checklist 6.04: reopen approval when the passage changes).
pub fn attention(m: &Manifest, p: &Pickup) -> Option<String> {
    let place = place_of(m, p);
    match p.status {
        PickupStatus::Placed | PickupStatus::Verified if place.found != Found::Fix && p.suggested.is_some() => Some("its repair is no longer in the chapter (an edit was undone or replaced it): reopen it to repair it again".into()),
        PickupStatus::Placed | PickupStatus::Verified if place.found != Found::Fix => Some("its fix is no longer in the chapter (an edit was undone or replaced it): place it again".into()),
        PickupStatus::Verified if heard_now(m, p) != p.verified => Some("the audio here changed after it was verified: listen again".into()),
        _ => None,
    }
}

/// Still to be dealt with: open, recorded or placed (and not yet verified).
pub fn unresolved(p: &Pickup) -> bool {
    matches!(p.status, PickupStatus::Open | PickupStatus::Recorded | PickupStatus::Placed)
}

/// The queue (checklist 6.03): pickups in book order (section, then place), filtered by section, status and kind.
pub fn queue<'m>(m: &'m Manifest, section: Option<&str>, statuses: &[PickupStatus], kinds: &[PickupKind]) -> Vec<&'m Pickup> {
    let order = |s: &str| m.section_index(s).unwrap_or(usize::MAX);
    let mut out: Vec<(&Pickup, usize, u64)> = m
        .pickups
        .iter()
        .filter(|p| section.is_none_or(|s| p.section == s))
        .filter(|p| statuses.is_empty() || statuses.contains(&p.status))
        .filter(|p| kinds.is_empty() || kinds.contains(&p.kind))
        .map(|p| (p, order(&p.section), place_of(m, p).position.unwrap_or(u64::MAX)))
        .collect();
    out.sort_by_key(|(_, s, at)| (*s, *at));
    out.into_iter().map(|(p, _, _)| p).collect()
}

/// Signs off a chapter, or (section None) the whole book, at the edit revisions it has now.
pub fn sign(m: &mut Manifest, section: Option<&str>, by: &str, role: &str, approved: bool, notes: &str, at: &str) -> Result<(), String> {
    if by.trim().is_empty() {
        return Err("say who reviewed it".into());
    }
    let sections: Vec<String> = match section {
        Some(s) => {
            m.section(s).ok_or_else(|| format!("there is no section {s}"))?;
            if m.timeline(s).is_none() {
                return Err("this section has no edited audio to sign off".into());
            }
            vec![s.to_string()]
        }
        None => {
            let with_audio: Vec<String> = m.sections.iter().filter(|s| m.timeline(&s.id).is_some()).map(|s| s.id.clone()).collect();
            if with_audio.is_empty() {
                return Err("no section has edited audio to sign off".into());
            }
            with_audio
        }
    };
    let revisions = sections.iter().map(|s| (s.clone(), edit_revision(m, s))).collect();
    let mine = |p: &&Pickup| sections.contains(&p.section);
    let unresolved_ids: Vec<String> = m.pickups.iter().filter(mine).filter(|p| unresolved(p)).map(|p| p.id.clone()).collect();
    if approved && !unresolved_ids.is_empty() {
        return Err(format!("{} pickup(s) are still to be dealt with; approve once they are verified, accepted or dismissed, or sign off as needing work", unresolved_ids.len()));
    }
    let deviations = m.pickups.iter().filter(mine).filter(|p| p.status == PickupStatus::Accepted).map(|p| p.id.clone()).collect();
    m.signoffs.push(Signoff { section: section.map(String::from), by: by.trim().into(), role: role.trim().into(), at: at.into(), approved, notes: notes.trim().into(), revisions, unresolved: unresolved_ids, deviations });
    Ok(())
}

/// A section's (or the book's) latest signoff and whether it still stands.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SignoffState {
    pub latest: Option<Signoff>,
    /// Why it no longer stands (the audio changed, a pickup was logged since), if it does not.
    pub stale: Option<String>,
}

/// The book's latest signoff if it approved the book and still stands; otherwise why not, in words. Only then are
/// the spoken headings and the sound of the package settled (7.07).
pub fn book_approval(m: &Manifest) -> Result<Signoff, String> {
    let state = signoff_state(m, None);
    match (state.latest, state.stale) {
        (None, _) => Err("the book has not been signed off".into()),
        (Some(_), Some(why)) => Err(format!("the book's signoff no longer stands: {why}")),
        (Some(s), None) if !s.approved => Err("the book was signed off as needing work, not approved".into()),
        (Some(s), None) => Ok(s),
    }
}

pub fn signoff_state(m: &Manifest, section: Option<&str>) -> SignoffState {
    let latest = m.signoffs.iter().rev().find(|s| s.section.as_deref() == section).cloned();
    let Some(s) = &latest else { return SignoffState { latest, stale: None } };
    let mut reasons = Vec::new();
    for (sec, rev) in &s.revisions {
        let now = m.timeline(sec).map(|t| t.revision);
        if now != Some(*rev) {
            let name = m.section(sec).map(|x| x.spoken_heading.clone()).unwrap_or_else(|| sec.clone());
            reasons.push(format!("{name} has been edited since it was signed off"));
        }
    }
    if section.is_none() {
        let covered: Vec<&String> = s.revisions.iter().map(|(x, _)| x).collect();
        for t in &m.timelines {
            if !covered.contains(&&t.section) {
                let name = m.section(&t.section).map(|x| x.spoken_heading.clone()).unwrap_or_default();
                reasons.push(format!("{name} has audio that the book's signoff did not cover"));
            }
        }
    }
    let covered = |p: &&Pickup| s.revisions.iter().any(|(x, _)| *x == p.section);
    let new_issues = m.pickups.iter().filter(covered).filter(|p| unresolved(p) && !s.unresolved.contains(&p.id)).count();
    if new_issues > 0 {
        reasons.push(format!("{new_issues} pickup(s) were logged or reopened since"));
    }
    let deviations_now: Vec<&String> = m.pickups.iter().filter(covered).filter(|p| p.status == PickupStatus::Accepted).map(|p| &p.id).collect();
    if deviations_now.iter().any(|d| !s.deviations.contains(d)) {
        reasons.push("a deviation from the script was accepted since".into());
    }
    let stale = (!reasons.is_empty()).then(|| reasons.join("; "));
    SignoffState { latest, stale }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ops::{apply, Op};

    fn book() -> Manifest {
        let mut m = Manifest::new("p".into(), "Book", "now");
        for (s, blocks) in [("s-1", ["b-1", "b-2"]), ("s-2", ["b-3", "b-4"])] {
            m.sections.push(Section { id: s.into(), role: SectionRole::Chapter, spoken_heading: s.into(), retail_title: s.into(), file_name: s.into(), file_name_set: false, blocks: blocks.iter().map(|b| b.to_string()).collect() });
        }
        for (id, sec, frames) in [("t-1", "s-1", 10_000u64), ("t-2", "s-2", 10_000), ("t-3", "s-1", 3000)] {
            m.takes.push(Take {
                id: id.into(),
                kind: TakeKind::Reading,
                section: Some(sec.into()),
                revision: None,
                file: format!("{id}.wav"),
                started: String::new(),
                device: DeviceInfo { host: "t".into(), name: "t".into(), device_rate: 1000, device_channels: 1, sample_format: "F32".into(), channel: 0 },
                sample_rate: 1000,
                bits: 24,
                frames,
                status: TakeStatus::Complete,
                anchors: vec![],
                marks: vec![],
                room_tone: None,
                checkpoint: None,
                discarded: false,
            });
        }
        m.takes[0].anchors = vec![Anchor { block: "b-1".into(), frame: 0 }, Anchor { block: "b-2".into(), frame: 5000 }];
        m.next_id = 10;
        apply(&mut m, &Op::CreateTimeline { section: "s-1".into(), takes: vec!["t-1".into()] }).unwrap();
        apply(&mut m, &Op::CreateTimeline { section: "s-2".into(), takes: vec!["t-2".into()] }).unwrap();
        m
    }

    fn text(kind: PickupKind, replacement: &str) -> PickupText {
        PickupText { kind, replacement: replacement.into(), context_before: "the lamplighter".into(), context_after: "came down".into(), note: String::new(), clip: true }
    }

    fn log(m: &mut Manifest, section: &str, position: u64, kind: PickupKind, replacement: &str) -> String {
        apply(m, &Op::AddPickup { section: section.into(), position, span: 300, block: None, text: text(kind, replacement), by: "Proof".into(), at: "t0".into() }).unwrap();
        m.pickups.last().unwrap().id.clone()
    }

    #[test]
    fn a_pickup_keeps_its_place_through_edits_and_follows_its_fix() {
        let mut m = book();
        let k = log(&mut m, "s-1", 6000, PickupKind::Misread, "Marisol");
        let p = m.pickup(&k).unwrap().clone();
        assert_eq!((p.block.as_deref(), p.heard.clone(), p.logged_revision), (Some("b-2"), Some(TakeFrame { take: "t-1".into(), frame: 6000 }), 0));
        assert_eq!(place_of(&m, &p), Place { position: Some(6000), found: Found::Heard });
        // An edit earlier in the chapter moves it; the queue shows where it is now.
        apply(&mut m, &Op::Edit { section: "s-1".into(), edit: Edit::Delete { from: 1000, to: 2000 } }).unwrap();
        assert_eq!(place_of(&m, m.pickup(&k).unwrap()).position, Some(5000));
        // Recorded and placed (one journal line with the edit), then verified.
        apply(&mut m, &Op::PickupRecorded { pickup: k.clone(), take: "t-3".into(), by: "Narrator".into(), at: "t1".into() }).unwrap();
        assert!(apply(&mut m, &Op::SetPickupStatus { pickup: k.clone(), status: PickupStatus::Verified, reason: String::new(), by: "Proof".into(), at: "t2".into() }).is_err(), "not before it is placed");
        apply(&mut m, &Op::PlacePickup { pickup: k.clone(), edit: Edit::Replace { from: 4900, to: 5300, take: "t-3".into(), start: 1000, len: 600, crossfade: 0 }, by: "Narrator".into(), at: "t2".into() }).unwrap();
        let p = m.pickup(&k).unwrap().clone();
        assert_eq!((p.status, place_of(&m, &p)), (PickupStatus::Placed, Place { position: Some(4900), found: Found::Fix }));
        apply(&mut m, &Op::SetPickupStatus { pickup: k.clone(), status: PickupStatus::Verified, reason: String::new(), by: "Proof".into(), at: "t3".into() }).unwrap();
        assert_eq!(attention(&m, m.pickup(&k).unwrap()), None);
        // Undoing the replacement takes the fix out: the pickup asks for attention.
        apply(&mut m, &Op::Undo { section: "s-1".into() }).unwrap();
        assert!(attention(&m, m.pickup(&k).unwrap()).unwrap().contains("no longer in the chapter"));
        apply(&mut m, &Op::Redo { section: "s-1".into() }).unwrap();
        assert_eq!(attention(&m, m.pickup(&k).unwrap()), None);
        let history: Vec<&str> = m.pickup(&k).unwrap().history.iter().map(|e| e.what.as_str()).collect();
        assert_eq!(history[0], "logged (misread)");
        assert!(history[2].starts_with("placed: Replace 0:04.9 to 0:05.3 with take t-3"), "{history:?}");
        assert_eq!(m.pickup(&k).unwrap().history[2].edit_revision, 2, "each event keeps the edit revision");
    }

    #[test]
    fn deviations_the_queue_and_signoffs() {
        let mut m = book();
        let empty = PickupText { kind: PickupKind::Other, replacement: " ".into(), context_before: String::new(), context_after: String::new(), note: String::new(), clip: false };
        assert!(apply(&mut m, &Op::AddPickup { section: "s-1".into(), position: 0, span: 0, block: None, text: empty, by: "P".into(), at: "t".into() }).is_err(), "nothing to read and nothing heard");
        let a = log(&mut m, "s-2", 8000, PickupKind::Repetition, "There are forty-one lamps.");
        let b = log(&mut m, "s-1", 7000, PickupKind::Addition, "as written");
        let c = log(&mut m, "s-1", 2000, PickupKind::Noise, "the same words, without the click");
        let ids = |v: Vec<&Pickup>| v.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(queue(&m, None, &[], &[])), vec![c.clone(), b.clone(), a.clone()], "book order: section, then place");
        assert_eq!(ids(queue(&m, None, &[], &[PickupKind::Noise])), vec![c.clone()]);
        assert_eq!(ids(queue(&m, Some("s-2"), &[PickupStatus::Open], &[])), vec![a.clone()]);
        let st = |m: &mut Manifest, id: &str, status, reason: &str| apply(m, &Op::SetPickupStatus { pickup: id.into(), status, reason: reason.into(), by: "Author".into(), at: "t".into() });
        assert!(st(&mut m, &b, PickupStatus::Accepted, " ").is_err(), "a deviation needs its reason");
        st(&mut m, &b, PickupStatus::Accepted, "The author prefers the line as read").unwrap();
        st(&mut m, &c, PickupStatus::Dismissed, "The click is in the room tone of the original too").unwrap();
        assert_eq!(m.pickup(&b).unwrap().resolution, "The author prefers the line as read");
        assert_eq!(ids(queue(&m, None, &[PickupStatus::Dismissed], &[])), vec![c.clone()], "dismissed pickups stay listed");

        let sign = |m: &mut Manifest, section: Option<&str>, approved| apply(m, &Op::SignOff { section: section.map(String::from), by: "Second listener".into(), role: "proof-listener".into(), approved, notes: String::new(), at: "t".into() });
        sign(&mut m, Some("s-1"), true).unwrap();
        let s1 = signoff_state(&m, Some("s-1"));
        assert_eq!((s1.stale.clone(), s1.latest.as_ref().unwrap().deviations.clone()), (None, vec![b.clone()]));
        assert!(sign(&mut m, None, true).unwrap_err().contains("1 pickup(s) are still to be dealt with"), "the book cannot be approved with an open pickup");
        sign(&mut m, None, false).unwrap();
        assert_eq!(signoff_state(&m, None).latest.unwrap().unresolved, vec![a.clone()]);
        assert_eq!(signoff_state(&m, None).stale, None);
        // A new issue, then an edit: the chapter's approval no longer stands, and says why.
        log(&mut m, "s-1", 500, PickupKind::Pacing, "a shorter pause");
        assert_eq!(signoff_state(&m, Some("s-1")).stale.as_deref(), Some("1 pickup(s) were logged or reopened since"));
        apply(&mut m, &Op::Edit { section: "s-1".into(), edit: Edit::Delete { from: 100, to: 200 } }).unwrap();
        let why = signoff_state(&m, Some("s-1")).stale.unwrap();
        assert!(why.starts_with("s-1 has been edited since it was signed off"), "{why}");
        assert!(signoff_state(&m, None).stale.unwrap().contains("s-1 has been edited"), "and so does the book's");
        assert_eq!(m.signoffs.len(), 2, "signoffs are kept, never changed");
    }
}
