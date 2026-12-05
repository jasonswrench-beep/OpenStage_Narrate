// Book projects in the window (checklist phase 03, stage 2): the open project, the import being previewed, and the
// recent projects. As with the checker, every path comes from a picker or a drop handled here; the page refers to
// recent projects by their place in the list and to reference clips by the project's own media list, so it can never
// ask this program to read or write a path of its own choosing.

use narrate_core::project::import::{self, Committed, Preview};
use narrate_core::project::*;
use narrate_core::space::{self, Room};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How many recent projects are remembered.
const RECENT: usize = 6;
/// Reading-position changes are saved at least this often; everything else is saved at once.
const SAVE_EVERY_READING_MOVES: u32 = 20;

#[derive(Default)]
pub struct Book {
    pub project: Option<Project>,
    open_report: Option<OpenReport>,
    /// The manuscript being previewed, and where it is.
    preview: Option<(PathBuf, Preview)>,
    last_import: Option<Committed>,
    unsaved_moves: u32,
    recent: Vec<PathBuf>,
    recent_file: Option<PathBuf>,
    notice: Option<String>,
    /// Why the open project's last changes are not saved yet (a full disk), until a save works. The changes are kept
    /// in the project's journal meanwhile, and recovered when it is opened.
    unsaved: Option<String>,
    /// Which tab the page shows: "book" or "checker". Drops go to the one showing.
    pub active: String,
}

pub type BookState = Mutex<Book>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentView {
    name: String,
    folder: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    folder: String,
    manifest: Manifest,
    /// The current revision's passages.
    blocks: Vec<Block>,
    /// Notes whose passage is not in the current text.
    orphaned_notes: Vec<String>,
    open_report: Option<OpenReport>,
    /// Set while the last changes could not be saved (a full disk): they are kept, and saved once there is room.
    unsaved: Option<String>,
    /// The room left on the project's disk, as recording time at 48 kHz, 24-bit (checklist 8.02); None if it could
    /// not be read.
    room: Option<Room>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewView {
    preview: Preview,
    /// True when the project already has a manuscript, so this import is a revision.
    is_revision: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookView {
    project: Option<ProjectView>,
    preview: Option<PreviewView>,
    last_import: Option<Committed>,
    recent: Vec<RecentView>,
    notice: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PreviewAction {
    SplitAt { at: usize, heading: String },
    MergeWithNext { index: usize },
    Rename { index: usize, heading: String },
    SetRole { index: usize, role: SectionRole },
}

impl Book {
    pub fn load_recent(&mut self, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            self.recent = serde_json::from_str::<Vec<PathBuf>>(&text).unwrap_or_default();
        }
        self.recent_file = Some(file);
    }

    fn remember(&mut self, root: &Path) {
        self.recent.retain(|p| p != root);
        self.recent.insert(0, root.to_path_buf());
        self.recent.truncate(RECENT);
        if let Some(f) = &self.recent_file {
            if let Some(parent) = f.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(f, serde_json::to_vec_pretty(&self.recent).unwrap_or_default());
        }
    }

    pub fn view(&mut self) -> Result<BookView, String> {
        // Saved since by another change (mastering, a take): nothing is waiting any more.
        if self.project.as_ref().is_some_and(|p| p.saved()) {
            self.unsaved = None;
        }
        let project = match &self.project {
            None => None,
            Some(p) => {
                let blocks = match &p.manifest.current_revision {
                    Some(r) => p.blocks(r)?,
                    None => Vec::new(),
                };
                Some(ProjectView {
                    folder: p.root().display().to_string(),
                    manifest: p.manifest.clone(),
                    blocks,
                    orphaned_notes: revision::orphaned_notes(&p.manifest),
                    open_report: self.open_report.clone(),
                    unsaved: self.unsaved.clone(),
                    room: space::free_bytes(p.root()).ok().map(|f| space::room(f, 48000, 24)),
                })
            }
        };
        let is_revision = self.project.as_ref().is_some_and(|p| p.manifest.current_revision.is_some());
        Ok(BookView {
            project,
            preview: self.preview.as_ref().map(|(_, p)| PreviewView { preview: p.clone(), is_revision }),
            last_import: self.last_import.clone(),
            recent: self
                .recent
                .iter()
                .map(|p| RecentView { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), folder: p.parent().map(|f| f.display().to_string()).unwrap_or_default() })
                .collect(),
            notice: self.notice.take(),
        })
    }

    /// Notes that the open project's last changes could not be saved (a full disk); they are kept in its journal.
    pub fn mark_unsaved(&mut self, why: String) {
        self.unsaved = Some(why);
    }

    /// Saves and closes the open project, if any. A save that fails (a full disk) does not stop it closing: the
    /// changes are in the project's journal, and opening it again recovers them.
    pub fn close(&mut self) -> Result<(), String> {
        if let Some(mut p) = self.project.take() {
            if let Err(e) = p.save() {
                self.notice = Some(format!(
                    "Closed. Its last changes could not be saved ({e}), but they are kept: they are recovered the next time it is opened. Make room on the disk first."
                ));
            }
        }
        self.unsaved = None;
        self.preview = None;
        self.last_import = None;
        self.open_report = None;
        self.unsaved_moves = 0;
        Ok(())
    }

    pub fn open(&mut self, root: &Path) -> Result<(), String> {
        self.close()?;
        let (p, report) = Project::open(root)?;
        let mut words = Vec::new();
        if report.replayed > 0 {
            words.push(format!("{} change(s) made after the last save were recovered.", report.replayed));
        }
        self.unsaved = report.not_saved.clone();
        if let Some(e) = &report.not_saved {
            words.push(format!("They could not be saved yet ({e}). They are kept, and saved with your next change: make room on the disk first."));
        }
        for t in &report.recovered_takes {
            words.push(match &t.failed {
                None => format!("A take the program was recording when it stopped was recovered ({:.1} seconds). Listen to it before you carry on.", t.seconds),
                Some(e) => format!("A take the program was recording when it stopped could not be recovered: {e}."),
            });
        }
        if !report.missing.is_empty() {
            words.push(format!("{} file(s) the project names are missing from its folder.", report.missing.len()));
        }
        self.notice = Some(if words.is_empty() { format!("Opened {}.", p.manifest.title) } else { words.join(" ") });
        self.remember(root);
        self.open_report = Some(report);
        self.project = Some(p);
        Ok(())
    }

    /// Makes a new project in a new folder named after the title, inside `parent`.
    pub fn create(&mut self, parent: &Path, title: &str) -> Result<(), String> {
        self.close()?;
        let base = ops::safe_file_name(title);
        let base = if base.is_empty() { "Book".to_string() } else { base };
        let mut root = parent.join(&base);
        let mut n = 2;
        while root.exists() {
            root = parent.join(format!("{base} {n}"));
            n += 1;
        }
        let p = Project::create(&root, if title.trim().is_empty() { "Untitled" } else { title })?;
        self.notice = Some(format!("Made the project in {}.", root.display()));
        self.remember(&root);
        self.open_report = None;
        self.project = Some(p);
        Ok(())
    }

    /// Applies a change from the page. Reference clips must be ones already brought into the project.
    pub fn apply(&mut self, op: Op) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("No project is open.")?;
        if let Op::AddNote { reference: Some(r), .. } | Op::EditNote { reference: Some(r), .. } = &op {
            if !p.manifest.media.iter().any(|m| m.kind == MediaKind::Reference && &m.file == r) {
                return Err("That clip is not one of the project's reference clips.".into());
            }
        }
        let reading = matches!(op, Op::SetReading { .. });
        p.apply(op)?;
        if reading {
            self.unsaved_moves += 1;
            if self.unsaved_moves < SAVE_EVERY_READING_MOVES {
                return Ok(());
            }
        }
        self.unsaved_moves = 0;
        // The change is in the journal already, so it is made even if the save fails (a full disk): it is kept, and
        // saved with the next change once there is room. The page shows it as made, and says it is not saved yet.
        match p.save() {
            Ok(()) => {
                if self.unsaved.take().is_some() {
                    self.notice = Some("Saved: the changes that were waiting for room on the disk are saved now.".into());
                }
            }
            Err(e) => {
                self.notice = Some(format!("The change is made and kept, but the project could not be saved ({e}). Make room on the disk: it is saved with your next change."));
                self.unsaved = Some(e);
            }
        }
        Ok(())
    }

    pub fn preview_file(&mut self, path: PathBuf) -> Result<(), String> {
        if self.project.is_none() {
            return Err("Open or make a project first.".into());
        }
        let pv = import::preview(&path)?;
        self.last_import = None;
        self.preview = Some((path, pv));
        Ok(())
    }

    pub fn edit_preview(&mut self, action: PreviewAction) -> Result<(), String> {
        let (_, pv) = self.preview.as_mut().ok_or("There is no import to change.")?;
        match action {
            PreviewAction::SplitAt { at, heading } => pv.split_at(at, &heading),
            PreviewAction::MergeWithNext { index } => pv.merge_with_next(index),
            PreviewAction::Rename { index, heading } => pv.rename(index, &heading),
            PreviewAction::SetRole { index, role } => pv.set_role(index, role),
        }
    }

    pub fn commit_preview(&mut self) -> Result<(), String> {
        let (path, pv) = self.preview.take().ok_or("There is no import to finish.")?;
        let p = self.project.as_mut().ok_or("No project is open.")?;
        match import::commit(p, &path, &pv) {
            Ok(c) => {
                self.notice = Some(match &c.changes {
                    None => format!("Imported {} into {} section(s).", pv.original_name, p.manifest.sections.len()),
                    Some(ch) => format!(
                        "Imported {} as a revision: {} passage(s) unchanged, {} changed, {} added, {} removed.",
                        pv.original_name,
                        ch.unchanged,
                        ch.changed.len(),
                        ch.added.len(),
                        ch.removed.len()
                    ),
                });
                self.last_import = Some(c);
                Ok(())
            }
            Err(e) => {
                self.preview = Some((path, pv));
                Err(e)
            }
        }
    }

    pub fn cancel_preview(&mut self) {
        self.preview = None;
    }

    pub fn dismiss_import_report(&mut self) {
        self.last_import = None;
    }

    /// Brings an audio clip into the project's references folder (a copy; the original is only read).
    pub fn attach_clip(&mut self, source: &Path) -> Result<String, String> {
        let p = self.project.as_mut().ok_or("No project is open.")?;
        let bytes = std::fs::read(source).map_err(|e| format!("could not read {}: {e}", source.display()))?;
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "clip".into());
        let stem = ops::safe_file_name(name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name));
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_else(|| "wav".into());
        let n = p.manifest.next_id;
        let relative = p.store_new_file(&format!("references/{n} {stem}.{ext}"), &bytes)?;
        let sha = store::sha_hex(&bytes);
        let file = relative.clone();
        p.commit_direct(move |m| {
            let id = m.new_id("m");
            m.media.push(MediaRef { id, kind: MediaKind::Reference, file, sha256: Some(sha) });
            Ok(())
        })?;
        Ok(relative)
    }

    /// The full path of one of the project's reference clips, for playing.
    pub fn clip_path(&self, reference: &str) -> Result<PathBuf, String> {
        let p = self.project.as_ref().ok_or("No project is open.")?;
        if !p.manifest.media.iter().any(|m| m.kind == MediaKind::Reference && m.file == reference) {
            return Err("That clip is not one of the project's reference clips.".into());
        }
        Ok(p.root().join(reference))
    }

    /// The file to play or check for one of the project's takes (its recovered copy, if it has one).
    pub fn take_file(&self, take: &str) -> Result<PathBuf, String> {
        let p = self.project.as_ref().ok_or("No project is open.")?;
        let t = p.manifest.take(take).ok_or("That take is not in this project.")?;
        Ok(p.root().join(t.playable_file()))
    }

    pub fn recent_path(&self, index: usize) -> Result<PathBuf, String> {
        self.recent.get(index).cloned().ok_or_else(|| "There is no such recent project.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("narrate-book-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn make_import_correct_and_reopen() {
        let d = dir("flow");
        let mut b = Book::default();
        b.load_recent(d.join("config/recent.json"));
        b.create(&d, "The Lamplighter's Ledger").unwrap();
        let root = b.project.as_ref().unwrap().root().to_path_buf();
        assert!(root.ends_with("The Lamplighters Ledger"));
        let md = d.join("book.md");
        std::fs::write(&md, "# Prologue\n\nOne.\n\n# Chapter One\n\nTwo.\n\nThree.\n").unwrap();
        b.preview_file(md.clone()).unwrap();
        b.edit_preview(PreviewAction::Rename { index: 1, heading: "Chapter 1".into() }).unwrap();
        b.edit_preview(PreviewAction::SplitAt { at: 4, heading: "Chapter 2".into() }).unwrap();
        b.commit_preview().unwrap();
        let v = b.view().unwrap();
        let headings: Vec<String> = v.project.unwrap().manifest.sections.iter().map(|s| s.spoken_heading.clone()).collect();
        assert_eq!(headings, vec!["Prologue", "Chapter 1", "Chapter 2"]);
        b.close().unwrap();
        // Reopen from the recent list, as the page would.
        let mut b2 = Book::default();
        b2.load_recent(d.join("config/recent.json"));
        let again = b2.recent_path(0).unwrap();
        b2.open(&again).unwrap();
        assert_eq!(b2.project.as_ref().unwrap().manifest.sections.len(), 3);
    }

    #[test]
    fn clips_must_belong_to_the_project() {
        let d = dir("clips");
        let mut b = Book::default();
        b.create(&d, "Book").unwrap();
        let wav = d.join("voice.wav");
        std::fs::write(&wav, b"RIFF....WAVE").unwrap();
        let r = b.attach_clip(&wav).unwrap();
        assert!(r.starts_with("references/") && r.ends_with("voice.wav"), "{r}");
        assert!(b.clip_path(&r).unwrap().exists());
        assert!(b.clip_path("../../Windows/win.ini").is_err());
        let bad = Op::AddNote { kind: NoteKind::General, applies_to: NoteTarget::Book, text: "x".into(), reference: Some("C:/secret.wav".into()), link: None };
        assert!(b.apply(bad).is_err());
        let good = Op::AddNote { kind: NoteKind::General, applies_to: NoteTarget::Book, text: "x".into(), reference: Some(r), link: None };
        b.apply(good).unwrap();
    }
}
