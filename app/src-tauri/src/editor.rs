// Editing a section's audio in the window (checklist phase 05, stage 2). The edits themselves are operations the
// page sends through `book_apply` (`Op::Edit`, `Op::Undo`, ...); this module gives the page what it needs to see
// and hear them: the timeline in words and numbers, its waveform, listening to it (with or without an edit being
// tried), pauses near a place, the gain room tone needs, and punch and roll with its cue in the headphones.
//
// Locks are taken booth first, then book, then editor.

use crate::booth::BoothState;
use crate::book::BookState;
use crate::playback::Player;
use narrate_core::project::model::*;
use narrate_core::project::timeline::{self, Edit, MarkLink, PassageLink};
use narrate_core::project::{Op, Project};
use narrate_core::render::{self, Bleed, Renderer};
use narrate_core::declick::{self, Click};
use narrate_core::breaths::{self, Breath};
use narrate_core::{sessions, tonematch};
use narrate_core::deplosive::{self, Plosive};
use narrate_core::repair::{self, Prepared};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tauri::{AppHandle, State};

/// Listening plays at most this much from where it starts; press Play again to go on.
pub const LISTEN_SECONDS: f64 = 180.0;

/// A punch-in being recorded: where it goes in the chapter, the cue played before it, and the frame of the take at
/// which the cue started (measured when the output first played).
pub struct Punch {
    section: String,
    at: u64,
    preroll: u64,
    take: String,
    cue: Vec<f32>,
    cue_start: u64,
}

#[derive(Default)]
pub struct Editor {
    punch: Option<Punch>,
    /// A rebuild being tried (checklist 7b.03): worked out and its file written, not yet kept.
    rebuild: Option<(Prepared, String)>,
}

pub type EditorState = Mutex<Editor>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentView {
    id: String,
    start: u64,
    len: u64,
    /// The take it comes from (None for silence), and where in it.
    take: Option<String>,
    source_start: u64,
    room_tone: bool,
    /// Rebuilt from the audio either side (checklist 7b.03), or a plosive softened (7b.05): a repair take.
    repair: bool,
    /// A plosive softened (checklist 7b.05).
    softened: bool,
    /// How far a turn-down lowered it (a breath lowered, checklist 7b.06, or a selection turned down, 7b.03).
    lowered_db: Option<f64>,
    gain_db: f64,
    fade_in: u64,
    fade_out: u64,
    crossfade: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PunchView {
    at: u64,
    preroll: u64,
    take: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditView {
    section: String,
    rate: u32,
    length: u64,
    ripple: bool,
    revision: u64,
    segments: Vec<SegmentView>,
    links: Vec<PassageLink>,
    marks: Vec<MarkLink>,
    /// The labels of the edit undo would take back and the one redo would make again.
    undo: Option<String>,
    redo: Option<String>,
    undo_count: usize,
    /// Places where the same stretch of room tone is heard twice.
    repeated_room_tone: Vec<(u64, u64)>,
    /// The room tone a fill would use.
    room_tone: Option<String>,
    punch: Option<PunchView>,
}

fn project(b: &crate::book::Book) -> Result<&Project, String> {
    b.project.as_ref().ok_or_else(|| "Open a project first.".to_string())
}

fn timeline_of<'a>(p: &'a Project, section: &str) -> Result<&'a Timeline, String> {
    p.manifest.timeline(section).ok_or_else(|| "This section has no edit yet.".to_string())
}

fn view_of(p: &Project, section: &str, punch: Option<&Punch>) -> Option<EditView> {
    let m = &p.manifest;
    let tl = m.timeline(section)?;
    let starts = timeline::starts(&tl.segments);
    let lowered = timeline::turned_down(tl);
    let segments = tl
        .segments
        .iter()
        .zip(starts)
        .map(|(s, start)| {
            let (take, source_start) = match &s.source {
                Source::Take { take, start } => (Some(take.clone()), *start),
                Source::Silence => (None, 0),
            };
            let t = take.as_deref().and_then(|t| m.take(t));
            let kind = t.map(|t| t.kind);
            let (room_tone, repair) = (kind == Some(TakeKind::RoomTone), kind == Some(TakeKind::Repair));
            let softened = repair && t.is_some_and(|t| t.device.name == repair::SOFTENED);
            SegmentView { id: s.id.clone(), start, len: s.len, take, source_start, room_tone, repair, softened, lowered_db: lowered.get(&s.id).copied(), gain_db: s.gain_db, fade_in: s.fade_in, fade_out: s.fade_out, crossfade: s.crossfade }
        })
        .collect();
    Some(EditView {
        section: section.into(),
        rate: tl.sample_rate,
        length: timeline::length(&tl.segments),
        ripple: tl.ripple,
        revision: tl.revision,
        segments,
        links: timeline::passage_links(m, tl),
        marks: timeline::mark_links(m, tl),
        undo: tl.undo.last().map(|c| c.label.clone()),
        redo: tl.redo.last().map(|c| c.label.clone()),
        undo_count: tl.undo.len(),
        repeated_room_tone: timeline::repeated_room_tone(m, tl),
        room_tone: timeline::pick_room_tone(m, tl.sample_rate),
        punch: punch.filter(|x| x.section == section).map(|x| PunchView { at: x.at, preroll: x.preroll, take: x.take.clone() }),
    })
}

#[tauri::command]
pub fn edit_view(section: String, book: State<BookState>, editor: State<EditorState>) -> Result<Option<EditView>, String> {
    let b = book.lock().unwrap();
    let e = editor.lock().unwrap();
    Ok(view_of(project(&b)?, &section, e.punch.as_ref()))
}

/// The waveform over `[from, to)` in `columns` columns: each column's lowest and highest sample.
#[tauri::command]
pub async fn edit_peaks(section: String, from: u64, to: u64, columns: usize, book: State<'_, BookState>) -> Result<Vec<(f32, f32)>, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let tl = timeline_of(p, &section)?;
    narrate_core::peaks::timeline(p.root(), &p.manifest, tl, from, to, columns.min(8000))
}

/// The spectrogram over `[from, to)` in `columns` columns (checklist 7b.02), as bytes: the number of bands (u32),
/// their edges in Hz (f32, one more than the bands), the floor and the step in dB (f32), then each column's bands,
/// lowest first, one byte each (0 is the floor or quieter; otherwise floor + value × step dB).
#[tauri::command]
pub async fn edit_spectrogram(section: String, from: u64, to: u64, columns: usize, book: State<'_, BookState>) -> Result<tauri::ipc::Response, String> {
    use narrate_core::spectro;
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let tl = timeline_of(p, &section)?;
    let data = spectro::timeline(p.root(), &p.manifest, tl, from, to, columns.min(8000))?;
    let edges = spectro::band_edges(tl.sample_rate);
    let mut out = Vec::with_capacity(12 + edges.len() * 4 + data.len());
    out.extend_from_slice(&(spectro::BANDS as u32).to_le_bytes());
    for e in edges {
        out.extend_from_slice(&(e as f32).to_le_bytes());
    }
    out.extend_from_slice(&(spectro::FLOOR_DB as f32).to_le_bytes());
    out.extend_from_slice(&(spectro::STEP_DB as f32).to_le_bytes());
    out.extend_from_slice(&data);
    Ok(tauri::ipc::Response::new(out))
}

/// The timeline an edit would give, without making it.
fn trial(p: &Project, section: &str, edit: Option<&Edit>) -> Result<(Timeline, Vec<u64>), String> {
    match edit {
        Some(e) => timeline::preview(&p.manifest, section, e),
        None => Ok((timeline_of(p, section)?.clone(), Vec::new())),
    }
}

/// The project as it would be with an operation made (a rebuild being tried), without making it.
fn trial_op(p: &Project, op: &Op) -> Result<Manifest, String> {
    let mut m = p.manifest.clone();
    narrate_core::project::ops::apply(&mut m, op)?;
    Ok(m)
}

fn rendered(p: &Project, m: &Manifest, tl: &Timeline, from: u64, to: u64) -> Result<Vec<f32>, String> {
    let mut buf = vec![0f32; to.saturating_sub(from) as usize];
    Renderer::new(p.root(), m, tl).render(from, &mut buf)?;
    Ok(buf)
}

/// Plays the chapter from `from` (to `to`, or for up to three minutes), as it is, with `edit` tried, or with the
/// rebuild being tried (`rebuild`). Its place is reported with the tag "edit", in seconds from the chapter's start.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn edit_play(section: String, from: u64, to: Option<u64>, edit: Option<Edit>, rebuild: Option<bool>, app: AppHandle, booth: State<'_, BoothState>, book: State<'_, BookState>, editor: State<'_, EditorState>, player: State<'_, Player>) -> Result<(), String> {
    if booth.lock().unwrap().recording() {
        return Err("Stop the take before listening.".into());
    }
    let (samples, rate) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        let tried = match rebuild {
            Some(true) => {
                let e = editor.lock().unwrap();
                let (prep, file) = e.rebuild.as_ref().filter(|(x, _)| x.section == section).ok_or("There is no repair being tried.")?;
                Some(trial_op(p, &prep.op(file.clone(), ""))?)
            }
            _ => None,
        };
        let m = tried.as_ref().unwrap_or(&p.manifest);
        let tl = match &tried {
            Some(m) => m.timeline(&section).cloned().ok_or("This section has no edit yet.")?,
            None => trial(p, &section, edit.as_ref())?.0,
        };
        let rate = tl.sample_rate;
        let end = timeline::length(&tl.segments).min(to.unwrap_or(u64::MAX)).min(from + (LISTEN_SECONDS * rate as f64) as u64);
        if end <= from {
            return Err("There is nothing to play there.".into());
        }
        (rendered(p, m, &tl, from, end)?, rate)
    };
    player.play_samples(app, samples, rate, from as f64 / rate as f64, Some("edit".into()));
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tried {
    /// Where the edit's joins would be, to audition them.
    joins: Vec<u64>,
    length: u64,
    label: String,
}

/// Works out an edit without making it: its joins, the chapter's new length and what it would be called.
#[tauri::command]
pub fn edit_preview(section: String, edit: Edit, book: State<BookState>) -> Result<Tried, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let (tl, joins) = timeline::preview(&p.manifest, &section, &edit)?;
    Ok(Tried { joins, length: timeline::length(&tl.segments), label: tl.undo.last().map(|c| c.label.clone()).unwrap_or_default() })
}

/// Works out a rebuild of `[from, to)` from the audio either side and writes its file (checklist 7b.03), to be
/// listened to (`edit_play` with `rebuild`) and then kept (`edit_rebuild_keep`) or left. Nothing in the chapter
/// changes until it is kept; a file left unkept is not part of the project.
#[tauri::command]
pub async fn edit_rebuild_try(section: String, from: u64, to: u64, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<Tried, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let prep = repair::prepare(p.root(), &p.manifest, &section, from, to)?;
    let file = prep.write(p.root())?;
    let m = trial_op(p, &prep.op(file.clone(), ""))?;
    let tl = m.timeline(&section).ok_or("This section has no edit yet.")?;
    let tried = Tried { joins: vec![from, to], length: timeline::length(&tl.segments), label: tl.undo.last().map(|c| c.label.clone()).unwrap_or_default() };
    editor.lock().unwrap().rebuild = Some((prep, file));
    Ok(tried)
}

/// Keeps the rebuild being tried: the repair take and the edit, in one operation. Undo takes it back.
#[tauri::command]
pub fn edit_rebuild_keep(section: String, book: State<BookState>, editor: State<EditorState>) -> Result<crate::book::BookView, String> {
    let mut b = book.lock().unwrap();
    let (prep, file) = editor.lock().unwrap().rebuild.take().filter(|(x, _)| x.section == section).ok_or("There is no repair being tried.")?;
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    p.apply(prep.op(file, &narrate_core::report::utc_now()))?;
    p.save()?;
    b.view()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickScan {
    /// The edit revision searched: the places hold until the chapter is changed some other way.
    revision: u64,
    clicks: Vec<Click>,
}

/// Searches a section's edited audio for mouth clicks (checklist 7b.04). The chapter is copied first, so the book is
/// not held while a long chapter is read.
#[tauri::command]
pub async fn edit_find_clicks(section: String, book: State<'_, BookState>) -> Result<ClickScan, String> {
    let (root, m, revision) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        (p.root().to_path_buf(), p.manifest.clone(), timeline_of(p, &section)?.revision)
    };
    let clicks = declick::scan(&root, &m, &section)?;
    Ok(ClickScan { revision, clicks })
}

/// Repairs clicks, each rebuilt from the audio either side as its own edit, so each can be taken back on its own
/// (`Edit::UndoRebuild`). Each is worked out from the chapter as it is after the ones before it. If one fails, the
/// ones before it stay repaired.
#[tauri::command]
pub async fn edit_repair_clicks(section: String, spans: Vec<(u64, u64)>, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<crate::book::BookView, String> {
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    let mut result = Ok(());
    for (from, to) in spans {
        let step = repair::prepare(p.root(), &p.manifest, &section, from, to).and_then(|prep| {
            let file = prep.write(p.root())?;
            p.apply(prep.op(file, &narrate_core::report::utc_now()))
        });
        if let Err(e) = step {
            result = Err(e);
            break;
        }
    }
    p.save()?;
    // A rebuild being tried was worked out before these: it no longer fits.
    editor.lock().unwrap().rebuild = None;
    result?;
    b.view()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlosiveScan {
    /// The edit revision searched: the places hold until the chapter is changed some other way.
    revision: u64,
    plosives: Vec<Plosive>,
}

/// Searches a section's edited audio for plosives (checklist 7b.05), on a copy of the chapter, as for clicks.
#[tauri::command]
pub async fn edit_find_plosives(section: String, book: State<'_, BookState>) -> Result<PlosiveScan, String> {
    let (root, m, revision) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        (p.root().to_path_buf(), p.manifest.clone(), timeline_of(p, &section)?.revision)
    };
    let plosives = deplosive::scan(&root, &m, &section)?;
    Ok(PlosiveScan { revision, plosives })
}

/// Works out the softening of one plosive and holds it as the repair being tried, to be heard (`edit_play` with
/// `rebuild`) before it is kept. Nothing in the chapter changes.
#[tauri::command]
pub async fn edit_soften_try(section: String, from: u64, to: u64, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<Tried, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let prep = deplosive::prepare(p.root(), &p.manifest, &section, from, to)?;
    let file = prep.write(p.root())?;
    let m = trial_op(p, &prep.op(file.clone(), ""))?;
    let tl = m.timeline(&section).ok_or("This section has no edit yet.")?;
    let tried = Tried { joins: vec![from, to], length: timeline::length(&tl.segments), label: tl.undo.last().map(|c| c.label.clone()).unwrap_or_default() };
    editor.lock().unwrap().rebuild = Some((prep, file));
    Ok(tried)
}

/// Softens plosives, each as its own edit, so each can be taken back on its own (`Edit::UndoRebuild`). Each is
/// worked out from the chapter as it is after the ones before it. If one fails, the ones before it stay softened.
#[tauri::command]
pub async fn edit_soften_plosives(section: String, spans: Vec<(u64, u64)>, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<crate::book::BookView, String> {
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    let mut result = Ok(());
    for (from, to) in spans {
        let step = deplosive::prepare(p.root(), &p.manifest, &section, from, to).and_then(|prep| {
            let file = prep.write(p.root())?;
            p.apply(prep.op(file, &narrate_core::report::utc_now()))
        });
        if let Err(e) = step {
            result = Err(e);
            break;
        }
    }
    p.save()?;
    editor.lock().unwrap().rebuild = None;
    result?;
    b.view()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreathScan {
    /// The edit revision searched: the places hold until the chapter is changed some other way.
    revision: u64,
    breaths: Vec<Breath>,
}

/// Searches a section's edited audio for breaths (checklist 7b.06), on a copy of the chapter, as for clicks.
#[tauri::command]
pub async fn edit_find_breaths(section: String, book: State<'_, BookState>) -> Result<BreathScan, String> {
    let (root, m, revision) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        (p.root().to_path_buf(), p.manifest.clone(), timeline_of(p, &section)?.revision)
    };
    let breaths = breaths::scan(&root, &m, &section)?;
    Ok(BreathScan { revision, breaths })
}

/// Lowers breaths by `by_db`, each turned down as its own edit (never cut, so the read keeps its timing), so each
/// can be taken back on its own (`Edit::UndoRebuild`). If one fails, the ones before it stay lowered.
#[tauri::command]
pub async fn edit_lower_breaths(section: String, spans: Vec<(u64, u64)>, by_db: f64, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<crate::book::BookView, String> {
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    let mut result = Ok(());
    for (from, to) in spans {
        if let Err(e) = p.apply(Op::Edit { section: section.clone(), edit: Edit::TurnDown { from, to, by_db } }) {
            result = Err(e);
            break;
        }
    }
    p.save()?;
    editor.lock().unwrap().rebuild = None;
    result?;
    b.view()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchScan {
    /// The edit revision measured.
    revision: u64,
    pickups: Vec<tonematch::PickupMatch>,
    sessions: Vec<sessions::SessionRoom>,
}

/// The chapter's recording sessions with their room tone compared, and each placed pickup with the match suggested
/// for it (checklist 7b.08), measured on a copy of the chapter.
#[tauri::command]
pub async fn edit_pickup_matches(section: String, book: State<'_, BookState>) -> Result<MatchScan, String> {
    let (root, m, revision) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        (p.root().to_path_buf(), p.manifest.clone(), timeline_of(p, &section)?.revision)
    };
    let sessions = sessions::compare(&root, &m, &section)?;
    let pickups = tonematch::scan(&root, &m, &section)?;
    Ok(MatchScan { revision, pickups, sessions })
}

/// Matches a placed pickup to the audio around it, as one edit: worked out again from the chapter as it is now, so
/// what is kept is what the audio says, not an older measurement.
#[tauri::command]
pub async fn edit_match_pickup(section: String, pickup: String, book: State<'_, BookState>, editor: State<'_, EditorState>) -> Result<crate::book::BookView, String> {
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    let pm = tonematch::for_pickup(p.root(), &p.manifest, &section, &pickup)?;
    let edit = tonematch::edit(&pm)?;
    p.apply(Op::Edit { section, edit })?;
    p.save()?;
    editor.lock().unwrap().rebuild = None;
    b.view()
}

/// The pauses in `[from, to)`, for choosing a phrase boundary.
#[tauri::command]
pub async fn edit_pauses(section: String, from: u64, to: u64, book: State<'_, BookState>) -> Result<Vec<(u64, u64)>, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let tl = timeline_of(p, &section)?;
    render::pauses(&mut Renderer::new(p.root(), &p.manifest, tl), from, to)
}

/// The gain room tone needs to match the chapter's own pauses near `at` (None if there is no pause to match).
#[tauri::command]
pub async fn edit_room_tone_gain(section: String, at: u64, take: Option<String>, book: State<'_, BookState>) -> Result<Option<f64>, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let tl = timeline_of(p, &section)?;
    let Some(take) = take.or_else(|| timeline::pick_room_tone(&p.manifest, tl.sample_rate)) else { return Ok(None) };
    render::room_tone_gain(p.root(), &p.manifest, tl, at, &take)
}

/// Where the reading in a pickup take starts and ends: after its first pause and before its last, a little either
/// side, so the joins fall in pauses. The person can move both before accepting.
#[tauri::command]
pub async fn edit_pickup_bounds(take: String, book: State<'_, BookState>) -> Result<(u64, u64), String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let t = p.manifest.take(&take).ok_or("That take is not in this project.")?;
    let whole = Timeline {
        section: String::new(),
        sample_rate: t.sample_rate,
        ripple: true,
        segments: vec![Segment { id: "g-0".into(), source: Source::Take { take: take.clone(), start: 0 }, len: t.frames, gain_db: 0.0, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None }],
        revision: 0,
        undo: vec![],
        redo: vec![],
    };
    // A "pause" as long as half the take means no reading-and-pauses pattern was found (a steady sound): use it all.
    let pauses: Vec<(u64, u64)> = render::pauses(&mut Renderer::new(p.root(), &p.manifest, &whole), 0, t.frames)?.into_iter().filter(|x| x.1 - x.0 < t.frames / 2).collect();
    let lead = (0.1 * t.sample_rate as f64) as u64;
    let start = pauses.first().filter(|x| x.0 == 0).map(|x| x.1.saturating_sub(lead)).unwrap_or(0);
    let end = pauses.last().filter(|x| x.1 >= t.frames.saturating_sub(lead)).map(|x| (x.0 + lead).min(t.frames)).unwrap_or(t.frames);
    Ok((start, end.max(start + 1).min(t.frames) - start))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PunchDone {
    label: String,
    bleed: Bleed,
    /// Places where audio was lost because the computer fell behind while recording the take.
    overruns: u64,
    book: crate::book::BookView,
}

/// Punch and roll (checklist 5.04): starts a take and, at the same moment, plays the chapter's `preroll` seconds
/// before `at` in the headphones. The cue ends at `at`, so nothing of it plays while the narrator reads on.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn edit_punch_start(section: String, at: u64, preroll_seconds: f64, app: AppHandle, booth: State<'_, BoothState>, book: State<'_, BookState>, editor: State<'_, EditorState>, player: State<'_, Player>) -> Result<(), String> {
    if editor.lock().unwrap().punch.is_some() {
        return Err("A punch-in is already being recorded.".into());
    }
    if !(0.0..=10.0).contains(&preroll_seconds) {
        return Err("The pre-roll can be up to ten seconds.".into());
    }
    player.stop();
    let (take, cue, rate, preroll) = {
        let mut bo = booth.lock().unwrap();
        let mut b = book.lock().unwrap();
        let rate_in = bo.input_rate().ok_or("Open the input in the recording booth first.")?;
        if bo.recording() {
            return Err("A take is already being recorded.".into());
        }
        let p = b.project.as_mut().ok_or("Open a project first.")?;
        let tl = timeline_of(p, &section)?;
        let rate = tl.sample_rate;
        if rate_in != rate {
            return Err(format!("The input records at {rate_in} Hz and this chapter is at {rate} Hz, so the new take could not join it. Choose an input at {rate} Hz."));
        }
        if at > timeline::length(&tl.segments) {
            return Err("That place is past the end of the chapter.".into());
        }
        let preroll = ((preroll_seconds * rate as f64) as u64).min(at);
        let cue = rendered(p, &p.manifest, tl, at - preroll, at)?;
        bo.record(p, TakeKind::Reading, Some(&section), None)?;
        let (take, _) = bo.take_position().ok_or("The take did not start.")?;
        (take, cue, rate, preroll)
    };
    let progress = player.play_samples(app, cue.clone(), rate, (at - preroll) as f64 / rate as f64, Some("edit-cue".into()));
    // Line the cue up with the take: when the output first plays, how far has the recording got?
    let t0 = std::time::Instant::now();
    let cue_start = loop {
        if progress.started.load(Ordering::Relaxed) {
            let out_rate = progress.rate.load(Ordering::Relaxed).max(1);
            let played = progress.frames.load(Ordering::Relaxed);
            let (_, recorded) = booth.lock().unwrap().take_position().unwrap_or_default();
            break recorded.saturating_sub(played * rate as u64 / out_rate);
        }
        if t0.elapsed() > std::time::Duration::from_secs(3) {
            // No output: stop the take and set it aside rather than leave a punch that cannot be lined up.
            player.stop();
            let mut bo = booth.lock().unwrap();
            let mut b = book.lock().unwrap();
            if let Some(p) = b.project.as_mut() {
                let _ = bo.stop(p);
                let _ = p.apply(Op::SetDiscarded { take: take.clone(), discarded: true });
            }
            return Err("The cue could not be played, so the punch-in was stopped. Check the output in the booth's setup.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    editor.lock().unwrap().punch = Some(Punch { section, at, preroll, take, cue, cue_start });
    Ok(())
}

/// Stops the punch-in's take and puts it into the chapter from the punch point on, checking the pre-roll for cue
/// bleed. The earlier reading stays in its own take; undo brings it back.
#[tauri::command]
pub fn edit_punch_finish(crossfade_ms: f64, booth: State<BoothState>, book: State<BookState>, editor: State<EditorState>, player: State<Player>) -> Result<PunchDone, String> {
    player.stop();
    let mut bo = booth.lock().unwrap();
    let mut b = book.lock().unwrap();
    let punch = editor.lock().unwrap().punch.take().ok_or("No punch-in is being recorded.")?;
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    if bo.recording() {
        bo.stop(p)?;
    }
    let t = p.manifest.take(&punch.take).ok_or("The punch-in's take is missing.")?.clone();
    let start = punch.cue_start + punch.preroll;
    if t.frames <= start {
        return Err(format!("The take ended before the punch point, so nothing was put in. The take is kept (take {}).", t.id));
    }
    // What the microphone heard while the cue played.
    let mut heard = vec![0f32; punch.cue.len()];
    let one = Timeline {
        section: String::new(),
        sample_rate: t.sample_rate,
        ripple: true,
        segments: vec![Segment { id: "g-0".into(), source: Source::Take { take: t.id.clone(), start: 0 }, len: t.frames, gain_db: 0.0, fade_in: 0, fade_out: 0, crossfade: 0, tone_match: None }],
        revision: 0,
        undo: vec![],
        redo: vec![],
    };
    Renderer::new(p.root(), &p.manifest, &one).render(punch.cue_start, &mut heard)?;
    let bleed = render::cue_bleed(&punch.cue, &heard, t.sample_rate);
    let overruns = t.marks.iter().filter(|m| m.kind == MarkKind::Overrun).count() as u64;
    let crossfade = ((crossfade_ms.clamp(0.0, 1000.0) / 1000.0) * t.sample_rate as f64) as u64;
    p.apply(Op::Edit { section: punch.section.clone(), edit: Edit::PunchIn { at: punch.at, take: t.id.clone(), start, crossfade } })?;
    let label = p.manifest.timeline(&punch.section).and_then(|tl| tl.undo.last()).map(|c| c.label.clone()).unwrap_or_default();
    p.save()?;
    drop(bo);
    Ok(PunchDone { label, bleed, overruns, book: b.view()? })
}

/// Stops a punch-in without using it. The take is kept, set aside.
#[tauri::command]
pub fn edit_punch_cancel(booth: State<BoothState>, book: State<BookState>, editor: State<EditorState>, player: State<Player>) -> Result<crate::book::BookView, String> {
    player.stop();
    let mut bo = booth.lock().unwrap();
    let mut b = book.lock().unwrap();
    let punch = editor.lock().unwrap().punch.take().ok_or("No punch-in is being recorded.")?;
    if let Some(p) = b.project.as_mut() {
        if bo.recording() {
            bo.stop(p)?;
        }
        p.apply(Op::SetDiscarded { take: punch.take, discarded: true })?;
    }
    drop(bo);
    b.view()
}

/// Development builds only: play silence through the output, so a drive script never makes a sound.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn dev_silent_output(on: bool, player: State<Player>) {
    player.silent.store(on, Ordering::Relaxed);
}

/// The project closed or the window is closing: forget a punch-in (the booth finishes its take).
pub fn forget(editor: &EditorState) {
    editor.lock().unwrap().rebuild = None;
    editor.lock().unwrap().punch = None;
}
