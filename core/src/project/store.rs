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
use std::io::Write;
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
    /// The replayed changes could not be saved now (a full disk): they are kept in the journal and saved later.
    pub not_saved: Option<String>,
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
    const ALREADY_OPEN: &str = "this project is already open in another window or program";
    let mut o = OpenOptions::new();
    // Not truncated on opening: on macOS and Linux the file is opened before it is locked, and another program's
    // line in it is only replaced once the lock is ours.
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    let mut f = o.open(&path).map_err(|e| {
        if e.raw_os_error() == Some(32) {
            ALREADY_OPEN.to_string()
        } else {
            io("could not lock the project", e)
        }
    })?;
    // macOS and Linux have no share mode: an advisory lock on the open file, let go when the file is closed or the
    // program ends, however it ends. Every copy of this program asks for it, so two never change one book at once.
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: flock on a descriptor this function owns and keeps open for as long as the lock is wanted.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = std::io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::EWOULDBLOCK) => return Err(ALREADY_OPEN.to_string()),
                // A drive that cannot lock (some network shares): the book still opens, as on Windows over such a
                // share, and only this program's other windows are kept out by its own state.
                Some(n) if n == libc::ENOTSUP || n == libc::EOPNOTSUPP || n == libc::ENOLCK => {}
                _ => return Err(io("could not lock the project", e)),
            }
        }
    }
    let _ = f.set_len(0);
    let _ = writeln!(f, "{} {}", std::process::id(), now());
    Ok(f)
}

/// Writes `bytes` to `path` so that `path` is always complete: a temporary file, flushed, then renamed over it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let written = File::create(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all()));
    if let Err(e) = written {
        // A full disk: take the half-written copy away again, so it holds no space; the saved file is untouched.
        let _ = fs::remove_file(&tmp);
        return Err(io("could not write", e));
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

        // Replay the journal. Read as bytes, so the place where a cut-off last line starts is known exactly.
        let mut cut_at = None;
        let mut unterminated = false;
        if let Ok(bytes) = fs::read(root.join(JOURNAL)) {
            let pieces: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
            let count = pieces.len();
            let mut start = 0u64;
            for (i, piece) in pieces.into_iter().enumerate() {
                let terminated = piece.ends_with(b"\n");
                let line = piece.strip_suffix(b"\n").unwrap_or(piece);
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                if !line.iter().all(u8::is_ascii_whitespace) {
                    match serde_json::from_slice::<JournalLine>(line) {
                        Ok(j) => {
                            if j.base == manifest.generation {
                                ops::apply(&mut manifest, &j.op).map_err(|e| format!("a change in the journal could not be replayed: {e}"))?;
                                report.replayed += 1;
                            }
                            unterminated = !terminated;
                        }
                        // Only the last line can be cut short by a crash; anything else is damage worth stopping for.
                        Err(_) if i + 1 == count => {
                            report.discarded_partial_line = true;
                            cut_at = Some(start);
                        }
                        Err(e) => return Err(format!("the journal is damaged at line {}: {e}", i + 1)),
                    }
                }
                start += piece.len() as u64;
            }
        }
        // Take the cut-off line away (this needs no space), and end a whole last line, so the next change starts a
        // line of its own even if the save below cannot be made.
        if let Some(at) = cut_at {
            OpenOptions::new().write(true).open(root.join(JOURNAL)).and_then(|f| f.set_len(at).and_then(|_| f.sync_data())).map_err(|e| io("could not repair the journal", e))?;
        }
        // Before anything is written or read through them, the manifest's paths, as replayed, stay in the folder.
        check_paths(&manifest)?;
        let mut journal = open_journal(root)?;
        if unterminated && cut_at.is_none() {
            let _ = journal.write_all(b"\n").and_then(|_| journal.sync_data());
        }
        let mut p = Project { root: root.to_path_buf(), manifest, journal, _lock: lock };
        if report.replayed > 0 || report.discarded_partial_line {
            // A full disk: the project still opens. The changes stay in the journal, and the next save commits them.
            if let Err(e) = p.save() {
                report.not_saved = Some(e);
            }
        }
        report.recovered_takes = super::takes::recover_open_takes(&mut p)?;
        report.missing = missing_files(root, &p.manifest);
        Ok((p, report))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// True when every change is in the saved manifest (the journal is empty).
    pub fn saved(&self) -> bool {
        self.journal.metadata().is_ok_and(|m| m.len() == 0)
    }

    /// Makes a change: written to the journal and stored to disk first, then applied.
    pub fn apply(&mut self, op: Op) -> Result<(), String> {
        // Check it applies before journaling, so the journal only ever holds changes that work.
        let mut trial = self.manifest.clone();
        ops::apply(&mut trial, &op)?;
        check_paths(&trial)?;
        let mut line = serde_json::to_string(&JournalLine { base: self.manifest.generation, op }).map_err(|e| e.to_string())?;
        line.push('\n');
        // One write of the whole line. If it fails (a full disk), whatever part of it reached the file is cut off
        // again, so the next change is never written after half a line, which would leave the journal unreadable.
        let before = self.journal.metadata().map(|m| m.len()).map_err(|e| io("could not write the journal", e))?;
        if let Err(e) = self.journal.write_all(line.as_bytes()).and_then(|_| self.journal.sync_data()) {
            let cut = OpenOptions::new().write(true).open(self.root.join(JOURNAL)).and_then(|f| f.set_len(before).and_then(|_| f.sync_all()));
            return Err(match cut {
                Ok(()) => io("could not write the journal; the change was not made", e),
                Err(c) => format!("could not write the journal ({e}), nor cut off what was written of the change ({c}); close the project and open it again"),
            });
        }
        self.manifest = trial;
        Ok(())
    }

    /// Commits the manifest and empties the journal. If the manifest cannot be written (a full disk), nothing changes:
    /// the saved manifest and the journal stay as they were, so every change is still recovered.
    pub fn save(&mut self) -> Result<(), String> {
        let mut next = self.manifest.clone();
        next.generation += 1;
        next.modified = now();
        write_atomic(&self.root.join(MANIFEST), &to_json(&next)?)?;
        self.manifest = next;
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
        check_paths(&next)?;
        let before = std::mem::replace(&mut self.manifest, next);
        // Not saved (a full disk): the change is not made, in memory either.
        self.save().inspect_err(|_| self.manifest = before)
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

/// A path the manifest stores is relative to the project folder and stays inside it: no drive, no root, no `..`, no
/// `:` (which Windows reads as a drive or a stream). A project folder can come from anywhere (a backup, a copy, a
/// synced folder), so its manifest is checked like any file that is opened, before any of its paths is used.
fn inside_folder(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains(':')
        && !relative.starts_with(['/', '\\'])
        && relative.split(['/', '\\']).all(|part| !part.is_empty() && part != "." && part != "..")
}

/// A name that becomes part of a file name (a section's delivery name, a pickup's clip): letters, digits, spaces,
/// hyphens and underscores only, as `ops::safe_file_name` makes them.
fn plain_name(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// Refuses a manifest whose paths or names would reach outside the project folder.
pub(crate) fn check_paths(m: &Manifest) -> Result<(), String> {
    let mut paths: Vec<&str> = Vec::new();
    for r in &m.revisions {
        paths.push(&r.source.file);
        paths.push(&r.blocks_file);
    }
    paths.extend(m.media.iter().map(|x| x.file.as_str()));
    paths.extend(m.notes.iter().filter_map(|n| n.reference.as_deref()));
    for t in &m.takes {
        paths.push(&t.file);
        paths.push(t.playable_file());
    }
    paths.extend(m.masters.iter().map(|x| x.file.as_str()));
    if let Some(c) = &m.cover {
        paths.push(&c.file);
    }
    if let Some(bad) = paths.into_iter().find(|p| !inside_folder(p)) {
        return Err(format!("{MANIFEST} names a file outside the project folder ({bad}); the project was not opened"));
    }
    if let Some(s) = m.sections.iter().find(|s| !plain_name(&s.file_name)) {
        return Err(format!("{MANIFEST} gives section {} a file name that is not allowed ({}); the project was not opened", s.id, s.file_name));
    }
    if let Some(p) = m.pickups.iter().find(|p| p.id.is_empty() || !plain_name(&p.id) || p.id.contains(' ')) {
        return Err(format!("{MANIFEST} has a pickup whose id is not allowed ({}); the project was not opened", p.id));
    }
    Ok(())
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
    // Masters: a package is made from them, so one that has gone is worth knowing about before it is needed.
    for x in &m.masters {
        named.push(&x.file);
    }
    if let Some(c) = &m.cover {
        named.push(&c.file);
    }
    let mut missing: Vec<String> = Vec::new();
    for f in named {
        // A file can be named twice (a master is also kept as media); report it once.
        if !root.join(f).exists() && !missing.iter().any(|m| m == f) {
            missing.push(f.to_string());
        }
    }
    missing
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
        // The forgotten lock stays held in this process (Windows' share mode, flock elsewhere), so simulate its
        // release: the handle cannot be closed from here; copy the project as a crashed program would have left it.
        let copy = dir("crash-copy");
        copy_dir(&d, &copy);
        let _ = fs::remove_file(copy.join(LOCK));
        check_crash(&copy);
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

    /// Checklist 8.03, a full disk while saving: the manifest cannot be written. The save fails, the saved manifest and
    /// the journal are left as they were (no generation is skipped), changes made after it still go to the journal, and
    /// after a crash every one of them comes back.
    #[test]
    fn a_save_that_fails_loses_no_change() {
        let d = dir("save-fails");
        let crashed = dir("save-fails-crashed");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::Chapter, spoken_heading: "One".into() }).unwrap();
            p.save().unwrap();
            p.apply(Op::AddSection { index: 1, role: SectionRole::Chapter, spoken_heading: "Two".into() }).unwrap();
            // The temporary manifest cannot be made (a folder in its place stands in for a full disk).
            fs::create_dir(d.join(format!("{MANIFEST}.tmp"))).unwrap();
            let saved = fs::read(d.join(MANIFEST)).unwrap();
            assert!(p.save().is_err());
            assert_eq!(p.manifest.generation, 1, "a failed save does not count");
            assert_eq!(fs::read(d.join(MANIFEST)).unwrap(), saved, "the saved manifest is untouched");
            p.apply(Op::AddSection { index: 2, role: SectionRole::Chapter, spoken_heading: "Three".into() }).unwrap();
            fs::remove_dir(d.join(format!("{MANIFEST}.tmp"))).unwrap();
            // The program dies here, without saving.
            copy_dir(&d, &crashed);
        }
        let (p, report) = Project::open(&crashed).unwrap();
        assert_eq!(report.replayed, 2, "both changes after the last good save come back");
        let names: Vec<&str> = p.manifest.sections.iter().map(|s| s.spoken_heading.as_str()).collect();
        assert_eq!(names, vec!["One", "Two", "Three"]);
    }

    /// Checklist 8.03, opening on a full disk after a crash: the replayed changes cannot be saved, and the project opens
    /// all the same, with them. A line the crash cut off is taken away, so the next change starts a line of its own;
    /// when there is room again, everything is there.
    #[test]
    fn a_project_opens_when_its_replayed_changes_cannot_be_saved() {
        let d = dir("open-full");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::Chapter, spoken_heading: "One".into() }).unwrap();
            // The program dies in the middle of writing a second change.
            let mut j = OpenOptions::new().append(true).open(d.join(JOURNAL)).unwrap();
            j.write_all(br#"{"base":0,"op":{"AddSec"#).unwrap();
        }
        fs::create_dir(d.join(format!("{MANIFEST}.tmp"))).unwrap();
        {
            let (mut p, report) = Project::open(&d).expect("opens on a full disk");
            assert_eq!((report.replayed, report.discarded_partial_line), (1, true));
            assert!(report.not_saved.is_some());
            assert_eq!(p.manifest.sections.len(), 1);
            p.apply(Op::AddSection { index: 1, role: SectionRole::Chapter, spoken_heading: "Two".into() }).unwrap();
            assert!(p.save().is_err());
            // And a change that goes straight to the manifest is not made, in memory either.
            assert!(p.commit_direct(|m| { m.title = "Changed".into(); Ok(()) }).is_err());
            assert_eq!(p.manifest.title, "A Book");
        }
        fs::remove_dir(d.join(format!("{MANIFEST}.tmp"))).unwrap();
        let (p, report) = Project::open(&d).unwrap();
        assert_eq!((report.replayed, report.discarded_partial_line, report.not_saved), (2, false, None));
        let names: Vec<&str> = p.manifest.sections.iter().map(|s| s.spoken_heading.as_str()).collect();
        assert_eq!(names, vec!["One", "Two"]);
    }

    /// Checklist 8.03, a full disk while a change is written to the journal: the change is refused, nothing of it is
    /// left in the journal, and the next change (once there is room) is written and recovered as usual.
    #[test]
    fn a_change_the_journal_cannot_take_is_refused_whole() {
        let d = dir("journal-fails");
        let crashed = dir("journal-fails-crashed");
        {
            let mut p = Project::create(&d, "A Book").unwrap();
            p.apply(Op::AddSection { index: 0, role: SectionRole::Chapter, spoken_heading: "One".into() }).unwrap();
            // The write fails: a handle that cannot write stands in for the full disk.
            let journal = fs::read(d.join(JOURNAL)).unwrap();
            let good = std::mem::replace(&mut p.journal, File::open(d.join(JOURNAL)).unwrap());
            let err = p.apply(Op::AddSection { index: 1, role: SectionRole::Chapter, spoken_heading: "Lost".into() }).unwrap_err();
            assert!(err.contains("the change was not made"), "{err}");
            assert_eq!(p.manifest.sections.len(), 1, "the refused change is not made in the program either");
            assert_eq!(fs::read(d.join(JOURNAL)).unwrap(), journal, "the journal is as it was");
            p.journal = good;
            p.apply(Op::AddSection { index: 1, role: SectionRole::Chapter, spoken_heading: "Two".into() }).unwrap();
            copy_dir(&d, &crashed);
        }
        let (p, report) = Project::open(&crashed).unwrap();
        assert!(!report.discarded_partial_line);
        let names: Vec<&str> = p.manifest.sections.iter().map(|s| s.spoken_heading.as_str()).collect();
        assert_eq!(names, vec!["One", "Two"]);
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
