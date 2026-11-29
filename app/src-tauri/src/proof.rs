// Proof-listening in the window (checklist phase 06, stage 2): the pickups with their places now and anything that
// needs attention, the signoffs and whether they still stand, listening at a chosen speed with the pitch kept, and
// writing the pickup packet into a folder the person chooses. Changes (logging, statuses, placing fixes, signoffs, the
// review place) are operations the page sends through `book_apply`.
//
// Locks are taken booth first, then book.

use crate::booth::BoothState;
use crate::book::BookState;
use crate::playback::Player;
use narrate_core::project::model::*;
use narrate_core::project::proof::{self, Place, SignoffState};
use narrate_core::project::timeline::{self, PassageLink};
use narrate_core::project::{packet, Project};
use narrate_core::render::Renderer;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

/// Proof-listening plays this many seconds of the chapter at a time (at any speed); Listen again goes on.
pub const LISTEN_SECONDS: f64 = 180.0;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickupRow {
    pickup: Pickup,
    place: Place,
    attention: Option<String>,
    chapter: String,
    rate: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofView {
    /// Every pickup, in book order.
    pickups: Vec<PickupRow>,
    /// The section shown: its length, rate, passages in the audio, and its latest signoff.
    section: Option<String>,
    length: u64,
    rate: u32,
    links: Vec<PassageLink>,
    chapter: Option<SignoffState>,
    book: SignoffState,
    review: Option<ReviewPlace>,
}

fn project(b: &crate::book::Book) -> Result<&Project, String> {
    b.project.as_ref().ok_or_else(|| "Open a project first.".to_string())
}

#[tauri::command]
pub fn proof_view(section: Option<String>, book: State<BookState>) -> Result<ProofView, String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let m = &p.manifest;
    let pickups = proof::queue(m, None, &[], &[])
        .into_iter()
        .map(|k| PickupRow {
            pickup: k.clone(),
            place: proof::place_of(m, k),
            attention: proof::attention(m, k),
            chapter: m.section(&k.section).map(|s| s.spoken_heading.clone()).unwrap_or_default(),
            rate: m.timeline(&k.section).map(|t| t.sample_rate).unwrap_or(m.timebase.sample_rate),
        })
        .collect();
    let tl = section.as_deref().and_then(|s| m.timeline(s));
    Ok(ProofView {
        pickups,
        section: section.clone(),
        length: tl.map(|t| timeline::length(&t.segments)).unwrap_or(0),
        rate: tl.map(|t| t.sample_rate).unwrap_or(m.timebase.sample_rate),
        links: tl.map(|t| timeline::passage_links(m, t)).unwrap_or_default(),
        chapter: section.as_deref().filter(|_| tl.is_some()).map(|s| proof::signoff_state(m, Some(s))),
        book: proof::signoff_state(m, None),
        review: m.review.clone(),
    })
}

/// Plays a chapter from `from` at `speed` (0.5 to 3; the voice keeps its pitch), for up to three minutes of
/// listening. Its place is reported with the tag "proof", in seconds of the chapter.
#[tauri::command]
pub async fn proof_play(section: String, from: u64, speed: f64, app: AppHandle, booth: State<'_, BoothState>, book: State<'_, BookState>, player: State<'_, Player>) -> Result<(), String> {
    if booth.lock().unwrap().recording() {
        return Err("Stop the take before listening.".into());
    }
    if !(narrate_core::stretch::MIN_SPEED..=narrate_core::stretch::MAX_SPEED).contains(&speed) {
        return Err("Listening speed is from 0.5 to 3 times.".into());
    }
    let (samples, rate) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        let tl = p.manifest.timeline(&section).ok_or("This section has no edited audio to listen to yet.")?;
        let rate = tl.sample_rate;
        let end = timeline::length(&tl.segments).min(from + (LISTEN_SECONDS * speed * rate as f64) as u64);
        if end <= from {
            return Err("That is the end of the chapter.".into());
        }
        let mut buf = vec![0f32; (end - from) as usize];
        Renderer::new(p.root(), &p.manifest, tl).render(from, &mut buf)?;
        (buf, rate)
    };
    let audio = if (speed - 1.0).abs() < 1e-9 { samples } else { narrate_core::stretch::stretch(&samples, rate, speed) };
    player.play_at_speed(app, audio, rate, from as f64 / rate as f64, speed, Some("proof".into()));
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    folder: String,
    files: Vec<String>,
}

fn packet_folder_name(title: &str) -> String {
    let now = narrate_core::report::utc_now();
    let stamp = now.get(..16).unwrap_or(&now).replace(['T', ':'], " ").replace("  ", " ");
    let t = narrate_core::project::ops::safe_file_name(title);
    format!("{} pickups {}", if t.is_empty() { "Book".to_string() } else { t }, stamp.replace(' ', "-"))
}

fn export_into(b: &crate::book::Book, parent: &std::path::Path, ids: &[String]) -> Result<Exported, String> {
    let p = project(b)?;
    let mut dir = parent.join(packet_folder_name(&p.manifest.title));
    let mut n = 2;
    while dir.exists() {
        dir = parent.join(format!("{} ({n})", packet_folder_name(&p.manifest.title)));
        n += 1;
    }
    let files = packet::write(p.root(), &p.manifest, ids, &dir)?;
    Ok(Exported { folder: dir.display().to_string(), files })
}

/// Writes the pickup packet (these pickups, or all) into a new folder inside the one the person chooses.
#[tauri::command]
pub async fn proof_export(ids: Vec<String>, app: AppHandle, book: State<'_, BookState>) -> Result<Option<Exported>, String> {
    let Some(parent) = app.dialog().file().set_title("Choose where to put the pickup packet").blocking_pick_folder().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    let b = book.lock().unwrap();
    export_into(&b, &parent, &ids).map(Some)
}

/// Development builds only: writes the packet into a given folder, for the drive scripts.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn dev_proof_export_path(path: String, ids: Vec<String>, book: State<BookState>) -> Result<Exported, String> {
    let b = book.lock().unwrap();
    export_into(&b, std::path::Path::new(&path), &ids)
}
