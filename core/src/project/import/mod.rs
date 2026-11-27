//! Bringing a manuscript into a project (checklists 3.03 and 3.04).
//!
//! Importing has two steps. `preview` reads the file and proposes a structure: the text as blocks, sections starting
//! at headings, and flags on anything a person should look at (tracked changes, footnotes, tables, pictures, text
//! whose reading order is uncertain). Nothing is written. The person corrects the proposal (split, merge, rename,
//! change a role) with the `Preview` methods, then `commit` copies the source file into the project, unchanged, and
//! makes the revision. The source file itself is only ever read.

pub mod docx;
pub mod epub;
pub mod text;
pub mod xml;

use super::model::*;
use super::store::{sha_hex, Project};
use std::path::Path;

/// One block of the manuscript before it has an id.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Draft {
    #[serde(flatten)]
    pub kind: BlockKind,
    pub text: String,
    pub flags: Vec<Flag>,
    pub origin: Option<String>,
}

impl Draft {
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self { kind: BlockKind::Paragraph, text: text.into(), flags: Vec::new(), origin: None }
    }
}

/// A proposed section: it starts at a draft and runs to the next section's start.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ProposedSection {
    pub spoken_heading: String,
    pub role: SectionRole,
    pub start: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Preview {
    pub kind: SourceKind,
    pub original_name: String,
    pub drafts: Vec<Draft>,
    pub sections: Vec<ProposedSection>,
    /// The book's title, if the file gives one.
    pub title: Option<String>,
    /// Things the person should know about how the file was read.
    pub notices: Vec<String>,
}

/// A scene break written as ornaments: "* * *", "#", "~~~", "⁂" and the like.
pub fn is_scene_break(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().count() <= 20 && t.chars().all(|c| matches!(c, '*' | '#' | '~' | '-' | '=' | '•' | '·' | '⁂' | '§' | '◆' | '❧' | '_' | ' ' | '\u{00A0}' | '.'))
        && t.chars().filter(|c| !c.is_whitespace()).count() >= 1
        && !(t.chars().all(|c| c == '.' || c.is_whitespace()))
}

/// Joins whitespace runs into single spaces and trims, keeping no-break spaces as they are.
pub fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() && c != '\u{00A0}' {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    out
}

impl Preview {
    /// Proposes sections from headings: each heading at the top level used in the book starts one. Text before the
    /// first heading becomes front matter. With no headings at all, the whole book is one section to divide by hand.
    pub fn propose_sections(&mut self) {
        let top = self.drafts.iter().filter_map(|d| if let BlockKind::Heading { level } = d.kind { (level > 0).then_some(level) } else { None }).min();
        let mut sections = Vec::new();
        for (i, d) in self.drafts.iter().enumerate() {
            if let BlockKind::Heading { level } = d.kind {
                if Some(level) == top {
                    sections.push(ProposedSection { spoken_heading: d.text.clone(), role: SectionRole::Chapter, start: i });
                }
            }
        }
        let first = sections.first().map(|s| s.start).unwrap_or(self.drafts.len());
        if self.drafts[..first].iter().any(|d| d.kind != BlockKind::SceneBreak && !d.text.is_empty() && !matches!(d.kind, BlockKind::Heading { level: 0 })) {
            sections.insert(0, ProposedSection { spoken_heading: "Front matter".into(), role: SectionRole::FrontMatter, start: 0 });
        } else if first > 0 && first < self.drafts.len() {
            // Only the book's title (and ornaments) come before the first heading: it is kept with the manuscript but
            // is not read as part of a section; the opening credits say the title.
            let title = self.drafts[..first].iter().find(|d| matches!(d.kind, BlockKind::Heading { level: 0 })).map(|d| d.text.clone());
            if let Some(t) = title {
                self.notices.push(format!("The title page (\u{201C}{t}\u{201D}) is kept with the manuscript but is not read as part of any section; the opening credits say the title."));
            }
        }
        if sections.is_empty() && !self.drafts.is_empty() {
            self.notices.push("No headings were found, so the whole manuscript is one section; split it where each chapter starts.".into());
            sections.push(ProposedSection { spoken_heading: self.title.clone().unwrap_or_else(|| "The whole book".into()), role: SectionRole::Chapter, start: 0 });
        }
        self.sections = sections;
    }

    /// Splits the section holding draft `at` so a new section starts there.
    pub fn split_at(&mut self, at: usize, spoken_heading: &str) -> Result<(), String> {
        if at >= self.drafts.len() {
            return Err("there is no such passage".into());
        }
        if self.sections.iter().any(|s| s.start == at) {
            return Err("a section already starts there".into());
        }
        let pos = self.sections.iter().position(|s| s.start > at).unwrap_or(self.sections.len());
        self.sections.insert(pos, ProposedSection { spoken_heading: spoken_heading.into(), role: SectionRole::Chapter, start: at });
        Ok(())
    }

    /// Joins section `index` with the one after it.
    pub fn merge_with_next(&mut self, index: usize) -> Result<(), String> {
        if index + 1 >= self.sections.len() {
            return Err("the last section has nothing after it to merge with".into());
        }
        self.sections.remove(index + 1);
        Ok(())
    }

    pub fn rename(&mut self, index: usize, spoken_heading: &str) -> Result<(), String> {
        self.sections.get_mut(index).ok_or("there is no such section")?.spoken_heading = spoken_heading.into();
        Ok(())
    }

    pub fn set_role(&mut self, index: usize, role: SectionRole) -> Result<(), String> {
        self.sections.get_mut(index).ok_or("there is no such section")?.role = role;
        Ok(())
    }

    /// The drafts of section `index`.
    pub fn section_range(&self, index: usize) -> std::ops::Range<usize> {
        let start = self.sections[index].start;
        let end = self.sections.get(index + 1).map(|s| s.start).unwrap_or(self.drafts.len());
        start..end
    }

    /// Every flag, with the draft it is on, for the review list.
    pub fn flagged(&self) -> Vec<(usize, &Flag)> {
        self.drafts.iter().enumerate().flat_map(|(i, d)| d.flags.iter().map(move |f| (i, f))).collect()
    }
}

fn kind_of(path: &Path, bytes: &[u8]) -> Result<SourceKind, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let zip = bytes.starts_with(b"PK\x03\x04");
    Ok(match (ext.as_str(), zip) {
        ("docx", true) => SourceKind::Docx,
        ("epub", true) => SourceKind::Epub,
        ("md" | "markdown", false) => SourceKind::Markdown,
        ("txt" | "text", false) => SourceKind::Text,
        (_, true) => {
            // A zip under another name: tell Word from EPUB by what is inside.
            let names = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map(|z| z.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect::<Vec<_>>()).unwrap_or_default();
            if names.iter().any(|n| n == "word/document.xml") {
                SourceKind::Docx
            } else if names.iter().any(|n| n == "META-INF/container.xml") {
                SourceKind::Epub
            } else {
                return Err("this is a zip file, but neither a Word document nor an EPUB".into());
            }
        }
        (_, false) if std::str::from_utf8(bytes).is_ok() => SourceKind::Text,
        _ => return Err("this file is not a manuscript this program reads (plain text, Markdown, Word .docx or EPUB)".into()),
    })
}

/// Reads a manuscript and proposes its structure. Writes nothing.
pub fn preview(path: &Path) -> Result<Preview, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let kind = kind_of(path, &bytes)?;
    let original_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (drafts, title, notices) = match kind {
        SourceKind::Text => text::read_text(&bytes)?,
        SourceKind::Markdown => text::read_markdown(&bytes)?,
        SourceKind::Docx => docx::read(&bytes)?,
        SourceKind::Epub => epub::read(&bytes)?,
    };
    let mut p = Preview { kind, original_name, drafts, sections: Vec::new(), title, notices };
    p.propose_sections();
    let flagged = p.flagged().len();
    if flagged > 0 {
        p.notices.push(format!("{flagged} passage(s) are marked for a person to look at before recording."));
    }
    Ok(p)
}

/// The result of committing an import.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Committed {
    pub revision: String,
    /// For a revised manuscript: how it differs from the previous revision.
    pub changes: Option<super::revision::Changes>,
}

/// Makes the preview a revision of the project: copies the source in, unchanged, writes its blocks, and either builds
/// the outline (the first manuscript) or carries ids and sections over from the current revision (a revision).
pub fn commit(project: &mut Project, source: &Path, preview: &Preview) -> Result<Committed, String> {
    if preview.drafts.is_empty() {
        return Err("the manuscript has no text".into());
    }
    let bytes = std::fs::read(source).map_err(|e| format!("could not read {}: {e}", source.display()))?;
    let number = project.manifest.revisions.len() as u32 + 1;
    let folder = format!("manuscript/rev-{number:04}");
    let source_file = project.store_new_file(&format!("{folder}/source.{}", preview.kind.extension()), &bytes)?;
    let previous = project.manifest.current_revision.clone();
    let old_blocks = match &previous {
        Some(r) => Some(project.blocks(r)?),
        None => None,
    };

    let mut m = project.manifest.clone();
    let rev_id = m.new_id("rev");
    let (blocks, changes) = match &old_blocks {
        None => (preview.drafts.iter().map(|d| Block { id: m.new_id("b"), kind: d.kind.clone(), text: d.text.clone(), flags: d.flags.clone(), origin: d.origin.clone() }).collect::<Vec<_>>(), None),
        Some(old) => {
            let (blocks, changes) = super::revision::carry_over(old, &preview.drafts, &mut m);
            (blocks, Some(changes))
        }
    };
    let blocks_file = project.store_new_file(&format!("{folder}/blocks.json"), &serde_json::to_vec_pretty(&blocks).map_err(|e| e.to_string())?)?;
    let info = RevisionInfo {
        id: rev_id.clone(),
        number,
        imported_at: crate::report::utc_now(),
        source: SourceInfo { file: source_file, original_name: preview.original_name.clone(), kind: preview.kind, sha256: sha_hex(&bytes), bytes: bytes.len() as u64 },
        blocks_file,
        locked: false,
    };
    match &changes {
        None => {
            // The first manuscript: the outline is the preview's sections.
            for (i, s) in preview.sections.iter().enumerate() {
                let range = preview.section_range(i);
                let id = m.new_id("s");
                m.sections.push(Section {
                    id,
                    role: s.role,
                    spoken_heading: s.spoken_heading.clone(),
                    retail_title: s.spoken_heading.clone(),
                    file_name: String::new(),
                    file_name_set: false,
                    blocks: blocks[range].iter().map(|b| b.id.clone()).collect(),
                });
            }
            if m.title.trim().is_empty() || m.title == "Untitled" {
                if let Some(t) = &preview.title {
                    m.title = t.clone();
                }
            }
        }
        Some(c) => super::revision::update_sections(&mut m, &blocks, c),
    }
    m.revisions.push(info);
    m.current_revision = Some(rev_id.clone());
    project.commit_direct(|target| {
        *target = m;
        Ok(())
    })?;
    Ok(Committed { revision: rev_id, changes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_breaks_and_tidying() {
        for t in ["* * *", "#", "~~~", "⁂", " *** ", "- - -"] {
            assert!(is_scene_break(t), "{t}");
        }
        for t in ["", "...", "Chapter 1", "A", "* note"] {
            assert!(!is_scene_break(t), "{t}");
        }
        assert_eq!(tidy("  a \n b\t c  "), "a b c");
        assert_eq!(tidy("x\u{00A0}y"), "x\u{00A0}y");
    }
}
