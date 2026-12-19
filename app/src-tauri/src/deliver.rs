// Mastering and delivery in the window (checklist phase 07, stage 2): each section's master and whether it matches
// its edit, presets and the book's choice, the suggested level, listening to a stretch through a preset or around it
// (stages bypassed, levels matched), the asset list with its problems, warnings and confirmations, the cover, and
// making the package (encode, check, promote) on a thread of its own with progress and cancel. Changes to presets,
// trims, splits and confirmations are operations the page sends through `book_apply`.
//
// Locks are taken booth first, then book.

use crate::book::BookState;
use crate::booth::BoothState;
use crate::playback::Player;
use narrate_core::encode::{Lame, Mp3Settings};
use narrate_core::mastering::{self, Stage};
use narrate_core::profile::Profile;
use narrate_core::project::assets::{self, AssetList, SplitSuggestion};
use narrate_core::project::delivery::{self, DeliveryManifest, Issue};
use narrate_core::project::masters::{self, MasterState};
use narrate_core::project::model::*;
use narrate_core::project::{timeline, Project};
use narrate_core::render::Renderer;
use narrate_core::space;
use narrate_core::targets::Plan;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

/// Listening to a preset plays this many seconds at a time.
pub const LISTEN_SECONDS: f64 = 30.0;

/// A delivery running on its own thread, and how to stop it.
#[derive(Default)]
pub struct Running {
    cancel: Option<Arc<AtomicBool>>,
}
pub type DeliverState = Mutex<Running>;

fn project(b: &crate::book::Book) -> Result<&Project, String> {
    b.project.as_ref().ok_or_else(|| "Open a project first.".to_string())
}

/// Where the MP3 encoder is looked for: with the program's resources (beside the program on Windows; in the
/// bundle's `Contents/Resources` on a Mac, the program being in `Contents/MacOS`), and in development builds also
/// where tools/build-lame-dll.ps1 or tools/build-lame-dylib.sh puts it.
fn lame_path() -> PathBuf {
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf()));
    #[cfg(target_os = "macos")]
    let exe_dir = exe_dir.map(|d| d.join("../Resources"));
    let beside = exe_dir.map(|d| d.join(Lame::FILE));
    #[cfg(debug_assertions)]
    {
        if !beside.as_ref().is_some_and(|p| p.exists()) {
            return std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lame").join(Lame::FILE);
        }
    }
    beside.unwrap_or_else(|| PathBuf::from(Lame::FILE))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterRow {
    section: String,
    heading: String,
    role: SectionRole,
    /// "none", "current" or "stale".
    state: &'static str,
    master: Option<Master>,
    /// The preset this section is mastered with now (None: unprocessed), and its trim.
    preset: Option<String>,
    choice: Option<PresetChoice>,
    trim_db: f64,
    has_edit: bool,
    seconds: f64,
    /// The edit's frames per second (its takes' rate).
    rate: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Encoder {
    found: bool,
    version: Option<String>,
    /// Why not, in words.
    problem: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Latest {
    folder: String,
    manifest: DeliveryManifest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliverView {
    sections: Vec<MasterRow>,
    presets: Vec<Preset>,
    book_preset: Option<String>,
    list: AssetList,
    encoder: Encoder,
    latest: Option<Latest>,
    running: bool,
    /// The cover picture, if one was added.
    cover: Option<CoverRef>,
    /// The profile's longest file and longest retail sample, in seconds.
    file_limit_seconds: f64,
    sample_limit_seconds: f64,
    /// Said when mastering what needs it, or making the package, will not fit on the project's disk (checklist 8.02).
    master_room: Option<String>,
    package_room: Option<String>,
}

fn limit_seconds(p: &Profile, id: &str) -> f64 {
    match p.rule(id).map(|r| &r.comparator) {
        Some(narrate_core::profile::Comparator::AtMost { value }) => value * 60.0,
        _ => f64::INFINITY,
    }
}

fn view(p: &Project, running: bool) -> Result<DeliverView, String> {
    let m = &p.manifest;
    let profile = Profile::acx();
    let sections = m
        .sections
        .iter()
        .map(|s| {
            let st = masters::state(m, &s.id);
            let tl = m.timeline(&s.id);
            MasterRow {
                section: s.id.clone(),
                heading: s.spoken_heading.clone(),
                role: s.role,
                state: match st {
                    MasterState::None => "none",
                    MasterState::Current(_) => "current",
                    MasterState::Stale(_) => "stale",
                },
                master: m.latest_master(&s.id).cloned(),
                preset: m.preset_for(&s.id).map(|x| x.name.clone()),
                choice: m.mastering.overrides.iter().find(|(x, _)| x == &s.id).map(|(_, c)| c.clone()),
                trim_db: m.trim_for(&s.id),
                has_edit: tl.is_some(),
                seconds: tl.map(|t| timeline::length(&t.segments) as f64 / t.sample_rate as f64).unwrap_or(0.0),
                rate: tl.map(|t| t.sample_rate).unwrap_or(m.timebase.sample_rate),
            }
        })
        .collect::<Vec<MasterRow>>();
    // Room on the disk: the masters still to make, and the package's files (every section with an edit).
    let free = space::free_bytes(p.root()).ok();
    let to_master = sections.iter().filter(|r| r.has_edit && r.state != "current").map(|r| (r.seconds * r.rate as f64).round() as u64);
    let master_room = free.and_then(|f| space::will_not_fit("Mastering what needs it", space::master_bytes(to_master), f));
    let in_package = sections.iter().filter(|r| r.has_edit).map(|r| r.seconds);
    let package_room = free.and_then(|f| space::will_not_fit("Making the package", space::package_bytes(in_package, Mp3Settings::default().kbps), f));
    let encoder = match Lame::load(&lame_path()) {
        Ok(l) => Encoder { found: true, version: Some(l.version()), problem: None },
        Err(e) => Encoder { found: false, version: None, problem: Some(e) },
    };
    let latest = delivery::latest(p.root()).and_then(|f| delivery::read_manifest(&f).ok().map(|manifest| Latest { folder: f.display().to_string(), manifest }));
    Ok(DeliverView {
        sections,
        presets: m.presets.clone(),
        book_preset: m.mastering.preset.clone(),
        list: assets::build(m, &profile)?,
        encoder,
        latest,
        running,
        cover: m.cover.clone(),
        file_limit_seconds: limit_seconds(&profile, "acx.file.duration"),
        sample_limit_seconds: limit_seconds(&profile, "acx.book.sample"),
        master_room,
        package_room,
    })
}

/// Opens the latest delivery's folder (or, with `staging`, the package kept back after a failed check) in Explorer,
/// or in the Finder on a Mac.
#[tauri::command]
pub fn deliver_open_folder(staging: bool, book: State<BookState>) -> Result<(), String> {
    let b = book.lock().unwrap();
    let p = project(&b)?;
    let folder = if staging { Some(delivery::folder_in(p.root(), delivery::STAGING)).filter(|f| f.exists()) } else { delivery::latest(p.root()) };
    // Only ever a folder: Explorer runs a program it is handed, so a file in the package's place is refused.
    let folder = folder.filter(|f| f.is_dir()).ok_or("There is no such folder yet.")?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&folder).spawn().map_err(|e| format!("Explorer could not be opened: {e}"))?;
    #[cfg(target_os = "macos")]
    {
        // `open` launches an application bundle (a folder ending .app) instead of showing it: refuse one, as a file
        // is refused above.
        if folder.join("Contents/Info.plist").exists() || folder.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) {
            return Err("There is no such folder yet.".into());
        }
        std::process::Command::new("open").arg(&folder).spawn().map_err(|e| format!("The Finder could not be opened: {e}"))?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(&folder).spawn().map_err(|e| format!("The folder could not be opened: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn deliver_view(book: State<BookState>, running: State<DeliverState>) -> Result<DeliverView, String> {
    let busy = running.lock().unwrap().cancel.is_some();
    let b = book.lock().unwrap();
    view(project(&b)?, busy)
}

/// Masters a section (or every section whose master does not match its edit, preset and trim).
#[tauri::command]
pub async fn deliver_master(section: Option<String>, app: AppHandle, book: State<'_, BookState>, running: State<'_, DeliverState>) -> Result<DeliverView, String> {
    if running.lock().unwrap().cancel.is_some() {
        return Err("Wait for the package to finish, or cancel it.".into());
    }
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    let todo: Vec<String> = match section {
        Some(s) => vec![s],
        None => p.manifest.sections.iter().filter(|s| p.manifest.timeline(&s.id).is_some() && !matches!(masters::state(&p.manifest, &s.id), MasterState::Current(_))).map(|s| s.id.clone()).collect(),
    };
    // Several sections are mastered at once; the page is told as each one finishes.
    let made = masters::render_all(p, &todo, |done, all| {
        let _ = app.emit("deliver-mastering", (done, all));
    });
    let saved = p.saved();
    if let Err(e) = made {
        // The sections that finished are recorded even when another failed (a full disk); if the project could not
        // be saved at the end, they are kept in its journal, and the book's page says so until a save works.
        if !saved {
            b.mark_unsaved(e.clone());
        }
        let _ = app.emit("book-changed", ());
        return Err(format!("Not every section was mastered: {e}. The ones that finished are kept; master again to make the rest."));
    }
    let _ = app.emit("book-changed", ());
    view(b.project.as_mut().ok_or("Open a project first.")?, false)
}

/// The level and limiter the delivery targets call for (nothing is changed).
#[tauri::command]
pub fn deliver_suggest(section: String, book: State<BookState>) -> Result<Plan, String> {
    let b = book.lock().unwrap();
    masters::suggest(project(&b)?, &section, &Profile::acx())
}

/// Where a section too long for one file could be split (nothing is changed).
#[tauri::command]
pub fn deliver_suggest_split(section: String, book: State<BookState>) -> Result<Vec<SplitSuggestion>, String> {
    let b = book.lock().unwrap();
    assets::suggest_split(project(&b)?, &section, &Profile::acx())
}

fn stage(name: &str) -> Option<Stage> {
    Some(match name {
        "hum" => Stage::Hum,
        "eq" => Stage::Eq,
        "high_pass" => Stage::HighPass,
        "noise_reduction" => Stage::NoiseReduction,
        "expander" => Stage::Expander,
        "compressor" => Stage::Compressor,
        "de_esser" => Stage::DeEsser,
        "gain" => Stage::Gain,
        "limiter" => Stage::Limiter,
        _ => return None,
    })
}

/// Plays a stretch of a section as it would be mastered (its preset and trim), with any stages bypassed, or the
/// unprocessed edit; with `matched`, the two are played at the same RMS level, so the comparison is fair.
#[tauri::command]
pub async fn deliver_listen(section: String, from: u64, processed: bool, bypass: Vec<String>, matched: bool, app: AppHandle, booth: State<'_, BoothState>, book: State<'_, BookState>, player: State<'_, Player>) -> Result<f64, String> {
    if booth.lock().unwrap().recording() {
        return Err("Stop the take before listening.".into());
    }
    let (out, rate, match_db) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        let m = &p.manifest;
        let tl = m.timeline(&section).ok_or("This section has no edited audio yet.")?;
        let rate = tl.sample_rate;
        let len = timeline::length(&tl.segments);
        let end = len.min(from + (LISTEN_SECONDS * rate as f64) as u64);
        if end <= from {
            return Err("That is the end of the section.".into());
        }
        let mut raw = vec![0f32; (end - from) as usize];
        Renderer::new(p.root(), m, tl).render(from, &mut raw)?;
        let skip: Vec<Stage> = bypass.iter().filter_map(|s| stage(s)).collect();
        // Without an approved room tone the noise reduction and expander do not run, as in the master.
        let room = masters::room_for(p.root(), m, &section).ok().flatten();
        let done = mastering::apply_with(m.preset_for(&section), room.as_ref().map(|(_, r)| r), m.trim_for(&section), rate, &skip, &raw);
        let match_db = mastering::level_match_db(&raw, &done);
        let mut out = if processed { done } else { raw };
        if matched && processed {
            let g = 10f32.powf(match_db as f32 / 20.0);
            out.iter_mut().for_each(|x| *x *= g);
        }
        (out, rate, match_db)
    };
    player.play_samples(app, out, rate, from as f64 / rate as f64, Some("deliver".into()));
    Ok(match_db)
}

/// Chooses a cover picture; it is copied into the project.
#[tauri::command]
pub async fn deliver_cover(app: AppHandle, book: State<'_, BookState>) -> Result<Option<DeliverView>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title("Choose the cover picture")
        .add_filter("Picture (JPEG, PNG or TIFF)", &["jpg", "jpeg", "png", "tif", "tiff"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
    else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("The picture could not be read: {e}"))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    assets::set_cover(p, &bytes, &name)?;
    let _ = app.emit("book-changed", ());
    view(p, false).map(Some)
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    file: usize,
    done: u64,
    total: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    /// The folder the package is in, whether it was promoted, and the manifest.
    folder: Option<String>,
    promoted: bool,
    complete: bool,
    issues: Vec<Issue>,
    error: Option<String>,
}

/// Makes the package on a thread of its own: encode, check, promote. Progress comes as "deliver-progress" events and
/// the end as "deliver-finished".
#[tauri::command]
pub fn deliver_run(app: AppHandle, book: State<BookState>, running: State<DeliverState>) -> Result<(), String> {
    let mut r = running.lock().unwrap();
    if r.cancel.is_some() {
        return Err("The package is already being made.".into());
    }
    let lame = Lame::load(&lame_path())?;
    let (root, manifest) = {
        let b = book.lock().unwrap();
        let p = project(&b)?;
        (p.root().to_path_buf(), p.manifest.clone())
    };
    let cancel = Arc::new(AtomicBool::new(false));
    r.cancel = Some(cancel.clone());
    drop(r);
    std::thread::spawn(move || {
        let progress_app = app.clone();
        let result = delivery::deliver_from(&root, &manifest, &Profile::acx(), &lame, &Mp3Settings::default(), |file, done, total| {
            let _ = progress_app.emit("deliver-progress", Progress { file, done, total });
            !cancel.load(Ordering::Relaxed)
        });
        {
            use tauri::Manager;
            app.state::<DeliverState>().lock().unwrap().cancel = None;
        }
        let finished = match result {
            Ok(o) => Finished { folder: Some(o.folder.display().to_string()), promoted: o.promoted, complete: o.manifest.complete, issues: o.validation.issues, error: None },
            Err(e) => Finished { folder: None, promoted: false, complete: false, issues: Vec::new(), error: Some(e) },
        };
        let _ = app.emit("deliver-finished", finished);
    });
    Ok(())
}

#[tauri::command]
pub fn deliver_cancel(running: State<DeliverState>) {
    if let Some(c) = &running.lock().unwrap().cancel {
        c.store(true, Ordering::Relaxed);
    }
}

/// Development builds only: sets the cover from a path, for the drive scripts.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn dev_deliver_cover_path(path: String, book: State<BookState>) -> Result<(), String> {
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    assets::set_cover(p, &bytes, "cover")
}
