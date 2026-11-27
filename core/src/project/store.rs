//! Saving and opening a project safely (checklist 3.02).
//!
//! - **Journal first.** Each operation is appended to `project.journal` and flushed to disk before it takes effect, as
//!   one JSON line holding the manifest generation it applies to.
//! - **Atomic commit.** Saving writes `project.json.tmp`, flushes it to disk, and renames it over `project.json`, so the
//!   manifest on disk is always either the old one or the new one, never half of each. Then the journal is emptied.
//! - **Reopening** replays the journal lines written for the manifest's generation, in order. A half-written last
//!   line (a crash mid-write) is ignored and reported. Lines for older generations were already saved.
//! - **One writer.** `.lock` is held open without sharing for as long as the project is open, so a second program
//!   (or a second window) cannot open it for writing. Windows releases it if the program dies; the file left behind
//!   is harmless.
//! - **Portable.** Every path in the manifest is relative to the project folder, so a copied folder opens as it is.
//!   Media that are missing are reported, not fatal, and nothing is changed to make them fit.

use super::model::*;
use super::ops::{self, Op};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct JournalLine {
    base: u64,
    op: Op,
}

/// What opening a project found and did.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct OpenReport {
    /// Changes made after the last save that were replayed from the journal.
    pub replayed: usize,
    /// A change cut off by a crash while it was being written, and so left out.
    pub discarded_partial_line: bool,
    /// Files the manifest names that are not in the folder.
    pub missing: Vec<String>,
    /// A temporary manifest left by an interrupted save was found and ignored (the saved one is complete).
    pub leftover_temp: bool,
    /// Takes the program was recording when it stopped, recovered now.
    pub recovered_takes: Vec<super::takes::Recovered>,
}

pub struct Project {
    root: PathBuf,
    pub manifest: Manifest,
    journal: File,
    _lock: File,
}

fn io(context: &str, e: std::io::Error) -> String {
    format!("{context}: {e}")
}

fn now() -> String {
    crate::report::utc_now()
}

fn take_lock(root: &Path) -> Result<File, String> {
    let path = root.join(LOCK);
    let mut o = OpenOptions::new();
    o.read(true).write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    let mut f = o.open(&path).map_err(|e| {
        if e.raw_os_error() == Some(32) {
            "this project is already open in another window or program".to_string()
        } else {
            io("could not lock the project", e)
        }
    })?;
    let _ = writeln!(f, "{} {}", std::process::id(), now());
    Ok(f)
}

/// Writes `bytes` to `path` so that `path` is always complete: a temporary file, flushed, then renamed over it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    {
        let mut f = File::create(&tmp).map_err(|e| io("could not write", e))?;
        f.write_all(bytes).map_err(|e| io("could not write", e))?;
        f.sync_all().map_err(|e| io("could not store to disk", e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io("could not replace the saved file", e))
}

fn open_journal(root: &Path) -> Result<File, String> {
    OpenOptions::new().create(true).append(true).open(root.join(JOURNAL)).map_err(|e| io("could not open the journal", e))
}

impl Project {
    /// Makes a new project in `root`, which must not exist yet or be empty.
    pub fn create(root: &Path, title: &str) -> Result<Project, String> {
        if root.exists() && fs::read_dir(root).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return Err(format!("{} already exists and is not empty; choose a new folder for the project", root.display()));
        }
        fs::create_dir_all(root).map_err(|e| io("could not make the project folder", e))?;
        for f in FOLDERS {
            fs::create_dir_all(root.join(f)).map_err(|e| io("could not make the project's folders", e))?;
        }
        let lock = take_lock(root)?;
        let id = format!("p-{}", &sha_hex(format!("{}{}{}", root.display(), now(), std::process::id()).as_bytes())[..12]);
        let manifest = Manifest::new(id, title.trim(), &now());
        write_atomic(&root.join(MANIFEST), &to_json(&manifest)?)?;
        let journal = open_journal(root)?;
        Ok(Project { root: root.to_path_buf(), manifest, journal, _lock: lock })
    }

    /// Opens a project, replaying any changes made after its last save.
    pub fn open(root: &Path) -> Result<(Project, OpenReport), String> {
        let lock = take_lock(root)?;
        let mut report = OpenReport::default();
        let text = fs::read_to_string(root.join(MANIFEST)).map_err(|e| io(&format!("{} is not a project (no {MANIFEST})", root.display()), e))?;
        let mut manifest: Manifest = serde_json::from_str(&text).map_err(|e| format!("{MANIFEST} cannot be read: {e}"))?;
        if manifest.format != FORMAT {
            return Err(format!("{MANIFEST} is not an OpenStage Narrate project"));
        }
        // Older schemas lack what came later (takes, timelines); they read with none, and are saved as the current one.
        if manifest.schema < SCHEMA {
            manifest.schema = SCHEMA;
        }
        if manifest.schema > SCHEMA {
            return Err(format!("this project was saved by a newer version of the program (schema {}); this one reads up to {SCHEMA}", manifest.schema));
        }
        let tmp = root.join(format!("{MANIFEST}.tmp"));
        if tmp.exists() {
            report.leftover_temp = true;
            let _ = fs::remove_file(&tmp);
        }

        // Replay the journal.
        if let Ok(f) = File::open(root.join(JOURNAL)) {
            let lines: Vec<String> = BufReader::new(f).lines().map_while(Result::ok).collect();
            let count = lines.len();
            for (i, line) in lines.into_iter().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<JournalLine>(&line) {
                    Ok(j) if j.base == manifest.generation => {
                        ops::apply(&mut manifest, &j.op).map_err(|e| format!("a change in the journal could not be replayed: {e}"))?;
                        report.replayed += 1;
                    }
                    Ok(_) => {}
                    // Only the last line can be cut short by a crash; anything else is damage worth stopping for.
                    Err(_) if i + 1 == count => report.discarded_partial_line = true,
                    Err(e) => return Err(format!("the journal is damaged at line {}: {e}", i + 1)),
                }
            }
        }
        let journal = open_journal(root)?;
        let mut p = Project { root: root.to_path_buf(), manifest, journal, _lock: lock };
        if report.replayed > 0 || report.discarded_partial_line {
            p.save()?;
        }
        report.recovered_takes = super::takes::recover_open_takes(&mut p)?;
        report.missing = missing_files(root, &p.manifest);
        Ok((p, report))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Makes a change: written to the journal and stored to disk first, then applied.
    pub fn apply(&mut self, op: Op) -> Result<(), String> {
        // Check it applies before journaling, so the journal only ever holds changes that work.
        let mut trial = self.manifest.clone();
        ops::apply(&mut trial, &op)?;
        let line = serde_json::to_string(&JournalLine { base: self.manifest.generation, op }).map_err(|e| e.to_string())?;
        writeln!(self.journal, "{line}").map_err(|e| io("could not write the journal", e))?;
        self.journal.sync_data().map_err(|e| io("could not store the journal to disk", e))?;
        self.manifest = trial;
        Ok(())
    }

    /// Commits the manifest and empties the journal.
    pub fn save(&mut self) -> Result<(), String> {
        self.manifest.generation += 1;
        self.manifest.modified = now();
        write_atomic(&self.root.join(MANIFEST), &to_json(&self.manifest)?)?;
        // The journal's lines are for the previous generation now; empty it.
        self.journal = OpenOptions::new().write(true).truncate(true).open(self.root.join(JOURNAL)).map_err(|e| io("could not reset the journal", e))?;
        self.journal = open_journal(&self.root)?;
        Ok(())
    }

    /// The blocks of a revision.
    pub fn blocks(&self, revision: &str) -> Result<Vec<Block>, String> {
        let r = self.manifest.revision(revision).ok_or_else(|| format!("there is no revision {revision}"))?;
        let text = fs::read_to_string(self.root.join(&r.blocks_file)).map_err(|e| io(&format!("could not read {}", r.blocks_file), e))?;
        serde_json::from_str(&text).map_err(|e| format!("{} cannot be read: {e}", r.blocks_file))
    }

    /// Writes a new file into the project (never overwriting one), returning its path relative to the folder.
    pub fn store_new_file(&self, relative: &str, bytes: &[u8]) -> Result<String, String> {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io("could not make a folder", e))?;
        }
        let mut f = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| io(&format!("could not create {relative}"), e))?;
        f.write_all(bytes).map_err(|e| io("could not write", e))?;
        f.sync_all().map_err(|e| io("could not store to disk", e))?;
        Ok(relative.replace('\\', "/"))
    }

    /// Changes made to the manifest directly (for imports, which also write files): saved at once.
    pub fn commit_direct(&mut self, change: impl FnOnce(&mut Manifest) -> Result<(), String>) -> Result<(), String> {
        let mut next = self.manifest.clone();
        change(&mut next)?;
        ops::refresh_file_names(&mut next);
        self.manifest = next;
        self.save()
    }
}

impl std::fmt::Debug for Project {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Project").field("root", &self.root).field("title", &self.manifest.title).finish()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.root.join(LOCK));
    }
}

fn to_json(m: &Manifest) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(m).map_err(|e| e.to_string())
}

pub fn sha_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn missing_files(root: &Path, m: &Manifest) -> Vec<String> {
    let mut named: Vec<&str> = Vec::new();
    for r in &m.revisions {
        named.push(&r.source.file);
        named.push(&r.blocks_file);
    }
    for media in &m.media {
        named.push(&media.file);
    }
    for n in &m.notes {
        if let Some(r) = &n.reference {
            named.push(r);
        }
    }
    for t in &m.takes {
        named.push(t.playable_file());
    }
    named.into_iter().filter(|f| !root.join(f).exists()).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::model::SectionRole;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/project").join(name);
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn create_change_save_reopen() {
        let d = dir("basic");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::OpeningCredits, spoken_heading: "Opening Credits".into() }).unwrap();
            p.save().unwrap();
            assert!(Project::open(&d).unwrap_err().contains("already open"), "one writer at a time");
        }
        let (p, report) = Project::open(&d).unwrap();
        assert_eq!(report, OpenReport::default());
        assert_eq!(p.manifest.sections[0].spoken_heading, "Opening Credits");
        assert_eq!(p.manifest.generation, 1, "created at 0, saved once");
        assert!(Project::create(&d, "Again").is_err(), "never makes a project over another");
    }

    #[test]
    fn unsaved_changes_survive_a_crash() {
        let d = dir("crash");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::Chapter, spoken_heading: "One".into() }).unwrap();
            p.save().unwrap();
            p.apply(Op::AddSection { index: 1, role: SectionRole::Chapter, spoken_heading: "Two".into() }).unwrap();
            p.apply(Op::Rename { section: "s-1".into(), spoken_heading: Some("Chapter One".into()), retail_title: None, file_name: None }).unwrap();
            // A crash: the program stops without saving (the lock is released by the OS; here, by forgetting the file).
            std::mem::forget(p);
        }
        // Windows keeps the forgotten lock handle open in this process, so simulate its release.
        #[cfg(windows)]
        {
            // The handle cannot be closed from here; copy the project as a crashed program would have left it.
            let copy = dir("crash-copy");
            copy_dir(&d, &copy);
            let _ = fs::remove_file(copy.join(LOCK));
            check_crash(&copy);
        }
        #[cfg(not(windows))]
        check_crash(&d);
    }

    fn check_crash(d: &Path) {
        // And a half-written line at the end of the journal, as a crash mid-write leaves.
        OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap().write_all(b"{\"base\":1,\"op\":{\"op\":\"Set").unwrap();
        let (p, report) = Project::open(d).unwrap();
        assert_eq!(report.replayed, 2);
        assert!(report.discarded_partial_line);
        let names: Vec<&str> = p.manifest.sections.iter().map(|s| s.spoken_heading.as_str()).collect();
        assert_eq!(names, vec!["Chapter One", "Two"]);
        assert_eq!(fs::read_to_string(d.join(JOURNAL)).unwrap(), "", "replayed changes are saved and the journal emptied");
    }

    #[test]
    fn a_save_cut_short_leaves_the_last_complete_manifest() {
        let d = dir("torn");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::Chapter, spoken_heading: "One".into() }).unwrap();
            p.save().unwrap();
        }
        // An interrupted save leaves a partial temporary file; the real manifest is untouched.
        fs::write(d.join(format!("{MANIFEST}.tmp")), b"{\"format\":\"openstage-narr").unwrap();
        let (p, report) = Project::open(&d).unwrap();
        assert!(report.leftover_temp);
        assert_eq!(p.manifest.sections.len(), 1);
    }

    #[test]
    fn a_copied_project_opens_elsewhere_and_reports_missing_media() {
        let d = dir("orig");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            let f = p.store_new_file("references/voice.wav", b"RIFF").unwrap();
            p.commit_direct(|m| {
                let id = m.new_id("m");
                m.media.push(MediaRef { id, kind: MediaKind::Reference, file: f, sha256: None });
                m.media.push(MediaRef { id: "m-x".into(), kind: MediaKind::Take, file: "takes/gone.wav".into(), sha256: None });
                Ok(())
            })
            .unwrap();
        }
        let copy = dir("copied");
        copy_dir(&d, &copy);
        let before = fs::read(d.join(MANIFEST)).unwrap();
        let (p, report) = Project::open(&copy).unwrap();
        assert_eq!(report.missing, vec!["takes/gone.wav".to_string()]);
        assert_eq!(p.manifest.title, "A Book");
        assert_eq!(fs::read(d.join(MANIFEST)).unwrap(), before, "the original is not changed");
    }

    pub fn copy_dir(from: &Path, to: &Path) {
        let _ = fs::remove_dir_all(to);
        fs::create_dir_all(to).unwrap();
        for e in fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let target = to.join(e.file_name());
            if e.path().is_dir() {
                copy_dir(&e.path(), &target);
            } else if e.file_name() != LOCK {
                fs::copy(e.path(), target).unwrap();
            }
        }
    }
}
