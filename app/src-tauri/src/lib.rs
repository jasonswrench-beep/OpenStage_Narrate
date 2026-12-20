// The program's Rust side. The audio work is in the engine (narrate-core, ../../core). Files reach the program only
// through the pickers and drops handled here; the page refers to files by their place in the list, so it can never
// ask this program to read or write a path of its own choosing. build.rs lists every command, so a window may call
// one only if its capability says so.

mod book;
mod booth;
mod editor;
mod playback;
mod deliver;
mod proof;
mod session;
#[cfg(target_os = "macos")]
mod macos;

use narrate_core::check::Role;
use narrate_core::{fixtures, measure, wav};
use serde::Serialize;
use book::{BookState, BookView, PreviewAction};
use booth::{BoothState, BoothView, Devices, Settings};
use narrate_core::project::Op;
use session::{Mode, SessionView, Shared};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Library {
    name: &'static str,
    version: &'static str,
    licence: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelfTest {
    expected_rms_db: f64,
    measured_rms_db: f64,
    expected_peak_db: f64,
    measured_peak_db: f64,
    passed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineCheck {
    engine_version: &'static str,
    libraries: Vec<Library>,
    self_test: SelfTest,
}

/// Proves the engine is linked and measures correctly: renders the -20 dB RMS reference tone, writes it as a 24-bit
/// WAV in the system's temporary folder, reads it back, measures it and removes the file.
fn self_test() -> Result<SelfTest, String> {
    let fixture = fixtures::catalogue().into_iter().next().ok_or("no reference fixture")?;
    let expected = fixture.expected();
    let path = std::env::temp_dir().join(format!("openstage-narrate-selftest-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    fixture.write(&path).map_err(|e| format!("could not write a test file: {e}"))?;
    let read = wav::read(&path).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&path);
    let w = read?;
    let rms = measure::rms_db(&w.samples);
    let peak = measure::sample_peak_db(&w.samples);
    Ok(SelfTest {
        expected_rms_db: expected.rms_db,
        measured_rms_db: rms,
        expected_peak_db: expected.sample_peak_db,
        measured_peak_db: peak,
        passed: (rms - expected.rms_db).abs() < 0.01 && (peak - expected.sample_peak_db).abs() < 0.01 && w.frames() == expected.frames,
    })
}

#[tauri::command]
fn engine_check() -> Result<EngineCheck, String> {
    Ok(EngineCheck {
        engine_version: narrate_core::version(),
        libraries: vec![
            Library { name: "nanomp3", version: "0.2.0", licence: "MIT or Apache-2.0" },
            Library { name: "Tauri", version: "2.12.6", licence: "Apache-2.0 or MIT" },
        ],
        self_test: self_test()?,
    })
}

/// The guides installed with the program, in the order of GUIDES in src/guides.ts (its test checks the two agree).
const GUIDE_PAGES: [&str; 4] = ["Quick start.html", "User guide.html", "Keeping a book safe.html", "Handing the book to ACX.html"];

/// Opens a guide in the computer's web browser. The page names it by its place in the list, never by a path. The
/// guides are with the program's resources (beside it on Windows, in `Contents/Resources` on a Mac) and, in
/// development builds, also where build.mjs makes them.
#[tauri::command]
fn open_guide(index: usize) -> Result<(), String> {
    let name = GUIDE_PAGES.get(index).ok_or("There is no such guide.")?;
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf()));
    #[cfg(target_os = "macos")]
    let exe_dir = exe_dir.map(|d| d.join("../Resources"));
    let path = exe_dir.map(|d| d.join(name)).filter(|p| p.is_file());
    #[cfg(debug_assertions)]
    let path = path.or_else(|| Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/guides").join(name)).filter(|p| p.is_file()));
    let path = path.ok_or_else(|| format!("The guide \"{}\" is missing from the program's folder. Installing the program again puts it back.", name.trim_end_matches(".html")))?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&path).spawn().map_err(|e| format!("The guide could not be opened: {e}"))?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(&path).spawn().map_err(|e| format!("The guide could not be opened: {e}"))?;
    #[cfg(not(any(windows, target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(&path).spawn().map_err(|e| format!("The guide could not be opened: {e}"))?;
    Ok(())
}

fn changed(app: &AppHandle) {
    let _ = app.emit("session-changed", ());
}

#[tauri::command]
fn get_session(state: State<Shared>) -> SessionView {
    state.lock().unwrap().view()
}

/// The file picker runs here, not in the page. Async, so the dialog never blocks the window's own thread.
#[tauri::command]
async fn add_files(app: AppHandle, state: State<'_, Shared>) -> Result<SessionView, String> {
    let picked = app.dialog().file().set_title("Add audiobook files").add_filter("Audio (MP3 or WAV)", &["mp3", "wav", "wave"]).blocking_pick_files();
    let mut s = state.lock().unwrap();
    if let Some(files) = picked {
        s.add_paths(files.into_iter().filter_map(|f| f.into_path().ok()).collect());
    }
    Ok(s.view())
}

#[tauri::command]
async fn add_folder(app: AppHandle, state: State<'_, Shared>) -> Result<SessionView, String> {
    let picked = app.dialog().file().set_title("Add a folder of chapters").blocking_pick_folder();
    let mut s = state.lock().unwrap();
    if let Some(folder) = picked.and_then(|f| f.into_path().ok()) {
        s.add_paths(vec![folder]);
    }
    Ok(s.view())
}

#[tauri::command]
fn remove_file(index: usize, state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.remove(index);
    s.view()
}

#[tauri::command]
fn move_file(from: usize, to: usize, state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.move_to(from, to);
    s.view()
}

#[tauri::command]
fn set_role(index: usize, role: Option<Role>, state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.set_role(index, role);
    s.view()
}

#[tauri::command]
fn mark_rest_as_sections(state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.unassigned_to_sections();
    s.view()
}

#[tauri::command]
fn set_mode(mode: Mode, state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.set_mode(mode);
    s.view()
}

#[tauri::command]
fn clear_files(state: State<Shared>, player: State<playback::Player>) -> SessionView {
    player.stop();
    let mut s = state.lock().unwrap();
    s.clear();
    s.view()
}

#[tauri::command]
fn start_check(app: AppHandle, state: State<Shared>) -> Result<(), String> {
    session::start(app, &state)
}

#[tauri::command]
fn cancel_check(state: State<Shared>) {
    session::cancel(&state);
}

#[tauri::command]
fn get_report(state: State<Shared>) -> Option<narrate_core::report::Report> {
    state.lock().unwrap().report.clone()
}

/// Saves the report where the person chooses, as PDF or JSON. Refuses a report that is out of date or unfinished.
#[tauri::command]
async fn export_report(kind: String, app: AppHandle, state: State<'_, Shared>) -> Result<Option<String>, String> {
    let (bytes, name, ext, label) = {
        let s = state.lock().unwrap();
        let r = session::exportable(&s)?;
        match kind.as_str() {
            "pdf" => (narrate_core::pdf::report_pdf(r), "ACX check report.pdf", "pdf", "PDF document"),
            "json" => (serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?, "ACX check report.json", "json", "JSON data"),
            other => return Err(format!("Unknown report kind {other}.")),
        }
    };
    let Some(target) = app.dialog().file().set_title("Save the report").set_file_name(name).add_filter(label, &[ext]).blocking_save_file() else {
        return Ok(None);
    };
    let path = target.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("The report could not be saved: {e}"))?;
    Ok(Some(path.display().to_string()))
}

/// Plays part of a checked file: `file` is its place in the report.
#[tauri::command]
fn play(file: usize, start: f64, end: f64, app: AppHandle, state: State<Shared>, player: State<playback::Player>) -> Result<(), String> {
    let path = {
        let s = state.lock().unwrap();
        let r = s.report.as_ref().ok_or("There is no report to play from.")?;
        std::path::PathBuf::from(&r.files.get(file).ok_or("No such file in the report.")?.path)
    };
    player.play(app, path, start, end);
    Ok(())
}

#[tauri::command]
fn stop_playback(player: State<playback::Player>) {
    player.stop();
}

/// Development builds only: adds files by path, so the window can be driven by an automated check. Not in a
/// release build (the command does not exist there).
#[cfg(debug_assertions)]
#[tauri::command]
fn dev_add_paths(paths: Vec<String>, app: AppHandle, state: State<Shared>) -> SessionView {
    let mut s = state.lock().unwrap();
    s.add_paths(paths.into_iter().map(std::path::PathBuf::from).collect());
    let v = s.view();
    drop(s);
    changed(&app);
    v
}


// ---- Book projects ----------------------------------------------------------------------------------------------

fn book_changed(app: &AppHandle) {
    let _ = app.emit("book-changed", ());
}

#[tauri::command]
fn book_view(book: State<BookState>) -> Result<BookView, String> {
    book.lock().unwrap().view()
}

#[tauri::command]
fn book_set_active(view: String, book: State<BookState>) {
    book.lock().unwrap().active = view;
}

/// Makes a new project: the person chooses the folder to put it in; the project gets a folder of its own there.
#[tauri::command]
async fn book_new(title: String, app: AppHandle, book: State<'_, BookState>) -> Result<Option<BookView>, String> {
    let Some(parent) = app.dialog().file().set_title("Choose where to keep the new book project").blocking_pick_folder().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    let mut b = book.lock().unwrap();
    b.create(&parent, &title)?;
    b.view().map(Some)
}

#[tauri::command]
async fn book_open(app: AppHandle, book: State<'_, BookState>) -> Result<Option<BookView>, String> {
    let Some(root) = app.dialog().file().set_title("Open a book project (its folder)").blocking_pick_folder().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    let mut b = book.lock().unwrap();
    b.open(&root)?;
    b.view().map(Some)
}

#[tauri::command]
fn book_open_recent(index: usize, book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    let root = b.recent_path(index)?;
    b.open(&root)?;
    b.view()
}

#[tauri::command]
fn book_close(book: State<BookState>, booth: State<BoothState>, editor: State<editor::EditorState>, player: State<playback::Player>) -> Result<BookView, String> {
    player.stop();
    editor::forget(&editor);
    let mut booth = booth.lock().unwrap();
    let mut b = book.lock().unwrap();
    booth.shut(b.project.as_mut());
    b.close()?;
    b.view()
}

#[tauri::command]
fn book_apply(op: Op, book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    b.apply(op)?;
    b.view()
}

/// Chooses a manuscript and previews it. Nothing is written until the import is finished.
#[tauri::command]
async fn book_import(app: AppHandle, book: State<'_, BookState>) -> Result<Option<BookView>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title("Choose the manuscript")
        .add_filter("Manuscript (Word, EPUB, Markdown or text)", &["docx", "epub", "md", "markdown", "txt"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
    else {
        return Ok(None);
    };
    let mut b = book.lock().unwrap();
    b.preview_file(path)?;
    b.view().map(Some)
}

#[tauri::command]
fn book_preview_edit(action: PreviewAction, book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    b.edit_preview(action)?;
    b.view()
}

#[tauri::command]
fn book_import_commit(book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    b.commit_preview()?;
    b.view()
}

#[tauri::command]
fn book_import_cancel(book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    b.cancel_preview();
    b.dismiss_import_report();
    b.view()
}

/// Brings an audio clip into the project as a reference; returns its place in the project for a note to use.
#[tauri::command]
async fn book_attach_clip(app: AppHandle, book: State<'_, BookState>) -> Result<Option<String>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title("Choose a reference clip")
        .add_filter("Audio (WAV or MP3)", &["wav", "mp3"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
    else {
        return Ok(None);
    };
    book.lock().unwrap().attach_clip(&path).map(Some)
}

#[tauri::command]
fn book_play_clip(reference: String, app: AppHandle, book: State<BookState>, player: State<playback::Player>) -> Result<(), String> {
    let path = book.lock().unwrap().clip_path(&reference)?;
    player.play(app, path, 0.0, narrate_core::clip::MAX_SECONDS);
    Ok(())
}

// ---- The recording booth (phase 04) ------------------------------------------------------------------------------
// Locks are always taken booth first, then book.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoothAndBook {
    booth: BoothView,
    book: BookView,
}

/// Runs a booth action that changes the open project, and returns both views.
fn with_project(booth: &State<BoothState>, book: &State<BookState>, f: impl FnOnce(&mut booth::Booth, &mut narrate_core::project::Project) -> Result<(), String>) -> Result<BoothAndBook, String> {
    let mut bo = booth.lock().unwrap();
    let mut b = book.lock().unwrap();
    let p = b.project.as_mut().ok_or("Open a project first.")?;
    f(&mut bo, p)?;
    Ok(BoothAndBook { booth: bo.view(), book: b.view()? })
}

#[tauri::command]
fn booth_devices(booth: State<BoothState>) -> Result<Devices, String> {
    booth.lock().unwrap().devices()
}

#[tauri::command]
fn booth_choose(settings: Settings, booth: State<BoothState>, player: State<playback::Player>) -> Result<BoothView, String> {
    let mut bo = booth.lock().unwrap();
    bo.choose(settings)?;
    *player.output.lock().unwrap() = bo.output();
    Ok(bo.view())
}

#[tauri::command]
fn booth_arm(booth: State<BoothState>) -> Result<BoothView, String> {
    let mut bo = booth.lock().unwrap();
    bo.arm()?;
    Ok(bo.view())
}

#[tauri::command]
fn booth_disarm(booth: State<BoothState>) -> Result<BoothView, String> {
    let mut bo = booth.lock().unwrap();
    if bo.recording() {
        return Err("Stop the take first.".into());
    }
    bo.disarm();
    Ok(bo.view())
}

/// The meter and the state, read about ten times a second while the booth is open. Collects a take that ended by
/// itself (the device lost, the disk full), and then says so once.
#[tauri::command]
fn booth_levels(app: AppHandle, booth: State<BoothState>, book: State<BookState>) -> BoothView {
    let mut bo = booth.lock().unwrap();
    let mut b = book.lock().unwrap();
    bo.set_folder(b.project.as_ref().map(|p| p.root().to_path_buf()));
    if bo.collect_ended(b.project.as_mut()).is_some() {
        drop(b);
        let _ = app.emit("book-takes-changed", ());
    }
    bo.view()
}

#[tauri::command]
fn booth_record(kind: narrate_core::project::TakeKind, section: Option<String>, block: Option<String>, booth: State<BoothState>, book: State<BookState>, player: State<playback::Player>) -> Result<BoothAndBook, String> {
    player.stop();
    with_project(&booth, &book, |bo, p| bo.record(p, kind, section.as_deref(), block.as_deref()))
}

#[tauri::command]
fn booth_pause(booth: State<BoothState>, book: State<BookState>) -> Result<BoothAndBook, String> {
    with_project(&booth, &book, |bo, p| bo.pause(p))
}

#[tauri::command]
fn booth_resume(booth: State<BoothState>, book: State<BookState>) -> Result<BoothAndBook, String> {
    with_project(&booth, &book, |bo, _| bo.resume())
}

#[tauri::command]
fn booth_stop(booth: State<BoothState>, book: State<BookState>) -> Result<BoothAndBook, String> {
    with_project(&booth, &book, |bo, p| bo.stop(p).map(|_| ()))
}

#[tauri::command]
fn booth_anchor(block: String, booth: State<BoothState>, book: State<BookState>) -> Result<BoothAndBook, String> {
    with_project(&booth, &book, |bo, p| bo.anchor(p, &block).map(|_| ()))
}

#[tauri::command]
fn booth_mark(booth: State<BoothState>, book: State<BookState>) -> Result<BoothAndBook, String> {
    with_project(&booth, &book, |bo, p| bo.mark_issue(p).map(|_| ()))
}

#[tauri::command]
fn booth_monitor(on: bool, booth: State<BoothState>) -> Result<BoothView, String> {
    let mut bo = booth.lock().unwrap();
    bo.set_monitor(on)?;
    Ok(bo.view())
}

/// Plays a take from a point (seconds in its file); playback reports its place with the take's id.
#[tauri::command]
fn booth_play_take(take: String, from: f64, app: AppHandle, booth: State<BoothState>, book: State<BookState>, player: State<playback::Player>) -> Result<(), String> {
    if booth.lock().unwrap().recording() {
        return Err("Stop the take before listening back.".into());
    }
    let path = book.lock().unwrap().take_file(&take)?;
    player.play_tagged(app, path, from, from + narrate_core::clip::MAX_SECONDS, Some(take));
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TakeInfo {
    seconds: f64,
    peak_db: f64,
    rms_db: f64,
    clipped: u64,
    /// What reading the file found wrong with it (an interrupted take's header, for example).
    issues: Vec<String>,
}

/// Measures a take from its file (headroom, level, clipping), reading it in pieces.
#[tauri::command]
async fn booth_take_info(take: String, book: State<'_, BookState>) -> Result<TakeInfo, String> {
    let path = book.lock().unwrap().take_file(&take)?;
    let mut r = wav::WavReader::open(&path).map_err(|e| e.to_string())?;
    let issues = r.issues.iter().map(|i| format!("{i:?}")).collect();
    let (mut peak, mut sum, mut n, mut clipped) = (0f32, 0f64, 0u64, 0u64);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_frames(1 << 16, &mut buf).map_err(|e| e.to_string())? == 0 {
            break;
        }
        for &x in &buf {
            peak = peak.max(x.abs());
            clipped += (x.abs() >= narrate_core::record::CLIP) as u64;
            sum += (x as f64) * (x as f64);
        }
        n += buf.len() as u64;
    }
    let ch = r.format.channels.max(1) as u64;
    Ok(TakeInfo {
        seconds: (n / ch) as f64 / r.format.sample_rate.max(1) as f64,
        peak_db: measure::to_db(peak as f64),
        rms_db: if n == 0 { measure::FLOOR_DB } else { measure::to_db((sum / n as f64).sqrt()) },
        clipped,
        issues,
    })
}

/// Puts a take into the checker (checklist 4.09: the checkpoint is inspected with the checker preview for now).
#[tauri::command]
fn booth_check_take(take: String, app: AppHandle, book: State<BookState>, state: State<Shared>) -> Result<(), String> {
    let path = book.lock().unwrap().take_file(&take)?;
    let mut s = state.lock().unwrap();
    if s.view_running() {
        return Err("The checker is busy; wait for it to finish.".into());
    }
    s.add_paths(vec![path]);
    drop(s);
    changed(&app);
    let _ = app.emit("show-tab", "checker");
    Ok(())
}

/// Development builds only: listen to the generated test signal instead of a microphone, for the drive scripts.
#[cfg(debug_assertions)]
#[tauri::command]
fn dev_booth_test_signal(app: AppHandle, booth: State<BoothState>) -> Result<BoothView, String> {
    let mut bo = booth.lock().unwrap();
    bo.arm_test_signal()?;
    let _ = app.emit("booth-changed", ());
    Ok(bo.view())
}

/// Development builds only: unplug the test signal, with or without an error, as a microphone is unplugged (8.03).
#[cfg(debug_assertions)]
#[tauri::command]
fn dev_booth_unplug(how: narrate_core::record::Unplug, booth: State<BoothState>) -> Result<(), String> {
    booth.lock().unwrap().unplug_test_signal(how)
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_book_open_path(path: String, app: AppHandle, book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    let p = std::path::PathBuf::from(path);
    if p.join("project.json").exists() {
        b.open(&p)?;
    } else {
        let parent = p.parent().ok_or("no parent")?.to_path_buf();
        let title = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        b.create(&parent, &title)?;
    }
    let v = b.view();
    drop(b);
    book_changed(&app);
    v
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_book_import_path(path: String, app: AppHandle, book: State<BookState>) -> Result<BookView, String> {
    let mut b = book.lock().unwrap();
    b.preview_file(std::path::PathBuf::from(path))?;
    let v = b.view();
    drop(b);
    book_changed(&app);
    v
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_book_attach_path(path: String, book: State<BookState>) -> Result<String, String> {
    book.lock().unwrap().attach_clip(std::path::Path::new(&path))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .manage(playback::Player::default())
        .manage(BookState::default())
        .manage(BoothState::default())
        .manage(editor::EditorState::default())
        .manage(deliver::DeliverState::default())
        .setup(|app| {
            if let Ok(dir) = app.path().app_config_dir() {
                app.state::<BookState>().lock().unwrap().load_recent(dir.join("recent-projects.json"));
                let booth = app.state::<BoothState>();
                let mut bo = booth.lock().unwrap();
                bo.load_settings(dir.join("booth.json"));
                *app.state::<playback::Player>().output.lock().unwrap() = bo.output();
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            use tauri::{DragDropEvent, WindowEvent};
            if let WindowEvent::CloseRequested { .. } = event {
                // Finish any take and save the open project as the window closes (the journal holds every change).
                let app = window.app_handle();
                let booth = app.state::<BoothState>();
                let mut bo = booth.lock().unwrap();
                let book = app.state::<BookState>();
                let mut b = book.lock().unwrap();
                bo.shut(b.project.as_mut());
                let _ = b.close();
            }
            if let WindowEvent::DragDrop(e) = event {
                let app = window.app_handle();
                match e {
                    DragDropEvent::Enter { .. } | DragDropEvent::Over { .. } => {
                        let _ = app.emit("drop-hover", true);
                    }
                    DragDropEvent::Leave => {
                        let _ = app.emit("drop-hover", false);
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = app.emit("drop-hover", false);
                        // On the Book tab, one dropped manuscript is previewed for import.
                        {
                            let state = app.state::<BookState>();
                            let mut b = state.lock().unwrap();
                            if b.active == "book" {
                                let result = match paths.as_slice() {
                                    [one] if one.is_file() => b.preview_file(one.clone()),
                                    _ => Err("Drop one manuscript file (Word, EPUB, Markdown or text) to import it.".to_string()),
                                };
                                drop(b);
                                match result {
                                    Ok(()) => book_changed(app),
                                    Err(e) => {
                                        let _ = app.emit("book-error", e);
                                    }
                                }
                                return;
                            }
                        }
                        let state = app.state::<Shared>();
                        let mut s = state.lock().unwrap();
                        if s.view_running() {
                            return;
                        }
                        s.add_paths(paths.clone());
                        drop(s);
                        changed(app);
                    }
                    _ => {}
                }
            }
        });
    #[cfg(debug_assertions)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        engine_check, open_guide, get_session, add_files, add_folder, remove_file, move_file, set_role, mark_rest_as_sections, set_mode, clear_files,
        start_check, cancel_check, get_report, export_report, play, stop_playback, dev_add_paths,
        book_view, book_set_active, book_new, book_open, book_open_recent, book_close, book_apply, book_import, book_preview_edit,
        book_import_commit, book_import_cancel, book_attach_clip, book_play_clip, dev_book_open_path, dev_book_import_path, dev_book_attach_path,
        booth_devices, booth_choose, booth_arm, booth_disarm, booth_levels, booth_record, booth_pause, booth_resume, booth_stop, booth_anchor,
        booth_mark, booth_monitor, booth_play_take, booth_take_info, booth_check_take, dev_booth_test_signal, dev_booth_unplug,
        editor::edit_view, editor::edit_peaks, editor::edit_spectrogram, editor::edit_play, editor::edit_preview, editor::edit_pauses, editor::edit_room_tone_gain, editor::edit_rebuild_try, editor::edit_rebuild_keep, editor::edit_find_clicks, editor::edit_repair_clicks, editor::edit_find_plosives, editor::edit_soften_try, editor::edit_soften_plosives, editor::edit_find_breaths, editor::edit_lower_breaths, editor::edit_pickup_matches, editor::edit_match_pickup, editor::edit_pickup_bounds, editor::edit_punch_start, editor::edit_punch_finish, editor::edit_punch_cancel, editor::dev_silent_output,
        proof::proof_view, proof::proof_play, proof::proof_export, proof::proof_suggest, proof::proof_repair, proof::dev_proof_export_path,
        deliver::deliver_view, deliver::deliver_master, deliver::deliver_suggest, deliver::deliver_suggest_split, deliver::deliver_listen, deliver::deliver_cover, deliver::deliver_run, deliver::deliver_cancel, deliver::deliver_open_folder, deliver::dev_deliver_cover_path
    ]);
    #[cfg(not(debug_assertions))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        engine_check, open_guide, get_session, add_files, add_folder, remove_file, move_file, set_role, mark_rest_as_sections, set_mode, clear_files,
        start_check, cancel_check, get_report, export_report, play, stop_playback,
        book_view, book_set_active, book_new, book_open, book_open_recent, book_close, book_apply, book_import, book_preview_edit,
        book_import_commit, book_import_cancel, book_attach_clip, book_play_clip,
        booth_devices, booth_choose, booth_arm, booth_disarm, booth_levels, booth_record, booth_pause, booth_resume, booth_stop, booth_anchor,
        booth_mark, booth_monitor, booth_play_take, booth_take_info, booth_check_take,
        editor::edit_view, editor::edit_peaks, editor::edit_spectrogram, editor::edit_play, editor::edit_preview, editor::edit_pauses, editor::edit_room_tone_gain, editor::edit_rebuild_try, editor::edit_rebuild_keep, editor::edit_find_clicks, editor::edit_repair_clicks, editor::edit_find_plosives, editor::edit_soften_try, editor::edit_soften_plosives, editor::edit_find_breaths, editor::edit_lower_breaths, editor::edit_pickup_matches, editor::edit_match_pickup, editor::edit_pickup_bounds, editor::edit_punch_start, editor::edit_punch_finish, editor::edit_punch_cancel,
        proof::proof_view, proof::proof_play, proof::proof_export, proof::proof_suggest, proof::proof_repair,
        deliver::deliver_view, deliver::deliver_master, deliver::deliver_suggest, deliver::deliver_suggest_split, deliver::deliver_listen, deliver::deliver_cover, deliver::deliver_run, deliver::deliver_cancel, deliver::deliver_open_folder
    ]);
    let app = builder.build(tauri::generate_context!()).expect("OpenStage Narrate could not start");
    app.run(|app, event| {
        // The program can end without its window being closed: Windows' Restart Manager (an installer updating the
        // program, Windows shutting down or signing out) and, on macOS, Quit. The window library then reports only
        // that the program is ending, just before it exits. Finish any take and save the book here too.
        if let tauri::RunEvent::Exit = event {
            finish_on_exit(app, std::time::Duration::from_secs(2));
        }
    });
}

/// Finishes any take and saves the open book as the program ends, waiting at most `wait` for each. Something long
/// may hold the book (mastering, making the package); then the book is left as it is: every change is already in its
/// journal and is replayed when it is next opened, and a take still open is recovered then. Harmless when the window's
/// own close has already done it.
fn finish_on_exit(app: &AppHandle, wait: std::time::Duration) {
    finish(&app.state::<BoothState>(), &app.state::<BookState>(), wait);
}

fn finish(booth: &BoothState, book: &BookState, wait: std::time::Duration) {
    fn lock_within<'a, T>(m: &'a std::sync::Mutex<T>, wait: std::time::Duration) -> Option<std::sync::MutexGuard<'a, T>> {
        let until = std::time::Instant::now() + wait;
        loop {
            match m.try_lock() {
                Ok(g) => return Some(g),
                Err(std::sync::TryLockError::Poisoned(e)) => return Some(e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(std::sync::TryLockError::WouldBlock) => return None,
            }
        }
    }
    // Booth first, then book, as everywhere else.
    let mut bo = lock_within(booth, wait);
    let mut b = lock_within(book, wait);
    if let Some(bo) = bo.as_mut() {
        bo.shut(b.as_mut().and_then(|b| b.project.as_mut()));
    }
    if let Some(b) = b.as_mut() {
        let _ = b.close();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn self_test_passes() {
        let t = super::self_test().unwrap();
        assert!(t.passed, "measured {} / {}", t.measured_rms_db, t.measured_peak_db);
    }

    /// Reports and delivery manifests name the engine's version: it must be the program's.
    #[test]
    fn the_engine_has_the_programs_version() {
        assert_eq!(
            narrate_core::version(),
            env!("CARGO_PKG_VERSION"),
            "set version in the root Cargo.toml's [workspace.package] to the program's version"
        );
    }

    use crate::book::{Book, BookState};
    use crate::booth::{Booth, BoothState};
    use narrate_core::project::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// A book open on a new project with one change only in its journal, as the program holds it between saves.
    fn open_book(name: &str) -> (BookState, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("narrate-exit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Book::default();
        b.create(&d, "Exit").unwrap();
        let p = b.project.as_mut().unwrap();
        p.apply(Op::AddNote { kind: NoteKind::General, applies_to: NoteTarget::Book, text: "made just before the end".into(), reference: None, link: None }).unwrap();
        let root = p.root().to_path_buf();
        assert!(std::fs::metadata(root.join("project.journal")).unwrap().len() > 0, "the change is in the journal, not yet saved");
        (Mutex::new(b), root)
    }

    #[test]
    fn ending_the_program_saves_the_open_book() {
        let (book, root) = open_book("saves");
        let booth: BoothState = Mutex::new(Booth::default());
        super::finish(&booth, &book, Duration::from_secs(2));
        assert!(book.lock().unwrap().project.is_none(), "the book is closed");
        assert_eq!(std::fs::metadata(root.join("project.journal")).map(|m| m.len()).unwrap_or(0), 0, "the journal is empty: the change was saved");
        let saved = std::fs::read_to_string(root.join("project.json")).unwrap();
        assert!(saved.contains("made just before the end"));
        // A second time (the window's own close came first) does nothing and does not fail.
        super::finish(&booth, &book, Duration::from_secs(2));
    }

    #[test]
    fn ending_while_something_holds_the_book_does_not_wait_for_it() {
        let (book, root) = open_book("held");
        let book = Arc::new(book);
        let booth: BoothState = Mutex::new(Booth::default());
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let holder = {
            let book = Arc::clone(&book);
            std::thread::spawn(move || {
                let _g = book.lock().unwrap();
                held_tx.send(()).unwrap();
                let _ = go_rx.recv_timeout(Duration::from_secs(10));
            })
        };
        held_rx.recv().unwrap();
        let t = Instant::now();
        super::finish(&booth, &book, Duration::from_millis(200));
        assert!(t.elapsed() < Duration::from_secs(2), "it gave up after its wait, {:?}", t.elapsed());
        go_tx.send(()).unwrap();
        holder.join().unwrap();
        // Nothing was saved or closed, and the change is still in the journal, to be replayed on opening.
        assert!(book.lock().unwrap().project.is_some());
        assert!(std::fs::metadata(root.join("project.journal")).unwrap().len() > 0);
    }
}
