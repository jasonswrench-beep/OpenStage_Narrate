// The checker's working state (checklist 2.01 to 2.04): the files a person added, the mode, roles and order, the
// running check and its report. Every path comes from a file picker, a folder picker or a drop, all on this side; the
// page names files only by their place in the list, and never gives this program a path to read or write.

use narrate_core::check::{self, CheckOptions, Manifest, ManifestEntry, Measured, Role};
use narrate_core::profile::Profile;
use narrate_core::report::{Purpose, Report};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Each file on its own: a WAV as a master, an MP3 as a file to upload.
    Files,
    /// The files are one book: each has a role, and the list is the listening order.
    Package,
}

#[derive(Debug, Clone)]
pub struct SessionFile {
    pub path: PathBuf,
    pub role: Option<Role>,
}

/// What a file was when it was checked, to tell later whether it changed.
#[derive(Debug, Clone, PartialEq)]
struct Stamp {
    path: PathBuf,
    bytes: u64,
    modified: Option<SystemTime>,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some(Stamp { path: path.to_path_buf(), bytes: m.len(), modified: m.modified().ok() })
}

pub struct Session {
    pub files: Vec<SessionFile>,
    pub mode: Mode,
    pub report: Option<Report>,
    /// Files the last check did not reach because it was cancelled.
    pub unchecked: Vec<String>,
    stamps: Vec<Stamp>,
    cancel: Option<Arc<AtomicBool>>,
    notice: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self { files: Vec::new(), mode: Mode::Files, report: None, unchecked: Vec::new(), stamps: Vec::new(), cancel: None, notice: None }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    name: String,
    folder: String,
    role: Option<Role>,
    bytes: Option<u64>,
    missing: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    files: Vec<FileView>,
    mode: Mode,
    running: bool,
    has_report: bool,
    /// Files changed, replaced or gone since they were checked.
    stale: Vec<String>,
    /// Files a cancelled check did not reach.
    unchecked: Vec<String>,
    /// Something to tell the person once (files skipped, already in the list).
    notice: Option<String>,
}

pub type Shared = Mutex<Session>;

impl Session {
    pub fn view(&mut self) -> SessionView {
        let files = self
            .files
            .iter()
            .map(|f| {
                let meta = std::fs::metadata(&f.path).ok();
                FileView {
                    name: f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    folder: f.path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                    role: f.role,
                    bytes: meta.as_ref().map(|m| m.len()),
                    missing: meta.is_none(),
                }
            })
            .collect();
        SessionView {
            files,
            mode: self.mode,
            running: self.cancel.is_some(),
            has_report: self.report.is_some(),
            stale: self.stale(),
            unchecked: self.unchecked.clone(),
            notice: self.notice.take(),
        }
    }

    pub fn view_running(&self) -> bool {
        self.cancel.is_some()
    }

    /// Names of checked files whose size or modified time changed, or that are gone.
    pub fn stale(&self) -> Vec<String> {
        self.stamps
            .iter()
            .filter(|s| stamp(&s.path).as_ref() != Some(*s))
            .map(|s| s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
            .collect()
    }

    fn invalidate(&mut self) {
        self.report = None;
        self.unchecked.clear();
        self.stamps.clear();
    }

    /// Adds files and the audio inside folders, skipping any already in the list.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let found = check::collect_paths(&paths);
        let known: Vec<PathBuf> = self.files.iter().map(|f| canonical(&f.path)).collect();
        let mut added = 0;
        let mut repeated = 0;
        for p in found {
            let c = canonical(&p);
            if known.contains(&c) || self.files.iter().any(|f| canonical(&f.path) == c) {
                repeated += 1;
            } else {
                self.files.push(SessionFile { path: p, role: None });
                added += 1;
            }
        }
        let skipped_folders = paths.iter().filter(|p| p.is_dir()).count();
        let mut words = Vec::new();
        if added == 0 && repeated == 0 {
            words.push(if skipped_folders > 0 { "No WAV or MP3 files were found there.".to_string() } else { "Nothing was added.".to_string() });
        }
        if repeated > 0 {
            words.push(format!("{repeated} file(s) were already in the list and were not added again."));
        }
        if added > 0 {
            self.invalidate();
            words.insert(0, format!("Added {added} file(s)."));
        }
        self.notice = Some(words.join(" "));
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.files.len() {
            self.files.remove(index);
            self.invalidate();
        }
    }

    pub fn move_to(&mut self, from: usize, to: usize) {
        if from < self.files.len() && to < self.files.len() && from != to {
            let f = self.files.remove(from);
            self.files.insert(to, f);
            self.invalidate();
        }
    }

    pub fn set_role(&mut self, index: usize, role: Option<Role>) {
        if let Some(f) = self.files.get_mut(index) {
            f.role = role;
            self.invalidate();
        }
    }

    /// Gives every file without a role the role of a section: an explicit choice by the person, never a guess.
    pub fn unassigned_to_sections(&mut self) {
        for f in self.files.iter_mut().filter(|f| f.role.is_none()) {
            f.role = Some(Role::Section);
        }
        self.invalidate();
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            self.mode = mode;
            self.invalidate();
        }
    }

    pub fn clear(&mut self) {
        self.files.clear();
        self.invalidate();
    }

    fn options(&self) -> Result<CheckOptions, String> {
        Ok(match self.mode {
            Mode::Files => CheckOptions { purpose: Purpose::ByFile, manifest: None, overrides: Default::default() },
            Mode::Package => {
                let missing = self.files.iter().filter(|f| f.role.is_none()).count();
                if missing > 0 {
                    return Err(format!(
                        "{missing} file(s) have no role yet. Give each file a role, or choose \"Mark the rest as sections\". The program does not guess roles from file names."
                    ));
                }
                let files = self
                    .files
                    .iter()
                    .map(|f| ManifestEntry { file: f.path.file_name().unwrap().to_string_lossy().into_owned(), role: f.role.unwrap(), title: None })
                    .collect();
                CheckOptions { purpose: Purpose::Delivery, manifest: Some(Manifest { files }), overrides: Default::default() }
            }
        })
    }
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    done: usize,
    total: usize,
    current: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    cancelled: bool,
    checked: usize,
    total: usize,
}

/// Starts checking every file in the background. Progress and the end are sent as events.
pub fn start(app: AppHandle, state: &Shared) -> Result<(), String> {
    let (paths, opts, cancel) = {
        let mut s = state.lock().unwrap();
        if s.cancel.is_some() {
            return Err("A check is already running.".into());
        }
        if s.files.is_empty() {
            return Err("Add some files first.".into());
        }
        let opts = s.options()?;
        let cancel = Arc::new(AtomicBool::new(false));
        s.cancel = Some(cancel.clone());
        s.invalidate();
        (s.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), opts, cancel)
    };
    std::thread::spawn(move || {
        use tauri::Manager;
        let profile = Profile::acx();
        let total = paths.len();
        let mut measured: Vec<Measured> = Vec::new();
        let mut stamps = Vec::new();
        let none = check::FileOverride::default();
        for (i, p) in paths.iter().enumerate() {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = app.emit("check-progress", Progress { done: i, total, current: Some(name) });
            let before = stamp(p);
            match check::measure_file_with(p, &none, &|| cancel.load(Ordering::Relaxed)) {
                Some(m) => {
                    measured.push(m);
                    // Stamp as it was before reading, so a change during the check still shows as a change.
                    stamps.push(before.unwrap_or(Stamp { path: p.clone(), bytes: 0, modified: None }));
                }
                None => break,
            }
        }
        let checked = measured.len();
        let cancelled = checked < total;
        let unchecked: Vec<String> = paths[checked..].iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        let mut opts = opts;
        // A cancelled package check is reported on the files that were checked, as single files.
        if cancelled {
            opts.manifest = None;
        }
        let mut report = (checked > 0).then(|| check::report_from(measured, &profile, &opts));
        if let Some(r) = report.as_mut() {
            r.checked_at = Some(narrate_core::report::utc_now());
        }
        {
            let state = app.state::<Shared>();
            let mut s = state.lock().unwrap();
            s.report = report;
            s.unchecked = if cancelled { unchecked } else { Vec::new() };
            s.stamps = stamps;
            s.cancel = None;
        }
        let _ = app.emit("check-progress", Progress { done: checked, total, current: None });
        let _ = app.emit("check-finished", Finished { cancelled, checked, total });
    });
    Ok(())
}

pub fn cancel(state: &Shared) {
    if let Some(c) = &state.lock().unwrap().cancel {
        c.store(true, Ordering::Relaxed);
    }
}

/// Whether the report may be saved: complete, and every file as it was when checked.
pub fn exportable(s: &Session) -> Result<&Report, String> {
    let r = s.report.as_ref().ok_or("There is no report yet: check the files first.")?;
    if !s.unchecked.is_empty() {
        return Err(format!("The check was cancelled before {} file(s); check again to finish before saving a report.", s.unchecked.len()));
    }
    let stale = s.stale();
    if !stale.is_empty() {
        return Err(format!("{} changed since it was checked; check again before saving a report.", stale.join(", ")));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("narrate-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn adding_skips_repeats_and_says_so() {
        let d = dir("add");
        for n in ["Chapter 2.wav", "Chapter 1.wav"] {
            narrate_core::wav::write_all(&d.join(n), narrate_core::wav::WavFormat::pcm(44100, 1, 16), &[0.1; 100]).unwrap();
        }
        let mut s = Session::default();
        s.add_paths(vec![d.clone()]);
        assert_eq!(s.files.len(), 2);
        assert!(s.files[0].path.ends_with("Chapter 1.wav"), "folders come in name order");
        s.add_paths(vec![d.join("Chapter 1.wav")]);
        assert_eq!(s.files.len(), 2);
        assert!(s.view().notice.unwrap().contains("already in the list"));
    }

    #[test]
    fn package_mode_needs_a_role_for_every_file() {
        let d = dir("roles");
        narrate_core::wav::write_all(&d.join("a.wav"), narrate_core::wav::WavFormat::pcm(44100, 1, 16), &[0.1; 100]).unwrap();
        let mut s = Session::default();
        s.add_paths(vec![d.join("a.wav")]);
        s.set_mode(Mode::Package);
        assert!(s.options().unwrap_err().contains("no role"));
        s.unassigned_to_sections();
        assert_eq!(s.options().unwrap().manifest.unwrap().files[0].role, Role::Section);
    }

    #[test]
    fn a_changed_file_makes_the_report_stale() {
        let d = dir("stale");
        let p = d.join("a.wav");
        narrate_core::wav::write_all(&p, narrate_core::wav::WavFormat::pcm(44100, 1, 16), &[0.1; 100]).unwrap();
        let mut s = Session::default();
        s.stamps = vec![stamp(&p).unwrap()];
        assert!(s.stale().is_empty());
        std::fs::write(&p, b"replaced").unwrap();
        assert_eq!(s.stale(), vec!["a.wav".to_string()]);
    }
}
