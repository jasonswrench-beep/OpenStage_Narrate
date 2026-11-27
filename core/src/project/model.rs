//! The book project's data (checklist 3.01). A project is a folder holding `project.json` (this manifest) and the
//! files it names, always by paths relative to the folder, so a copied folder opens anywhere.
//!
//! Identity: sections, blocks, notes, revisions and media have ids of the form `s-12`, `b-340`, `n-7`, `rev-2`,
//! `m-5`, drawn from one counter (`next_id`) that only goes up, so an id is never reused, even after a deletion.
//! A block keeps its id across manuscript revisions while its text is the same or recognisably the same passage, so
//! takes, notes and pickups attached to it survive a revised manuscript.
//!
//! Time: the project has one timebase (`Timebase::sample_rate`) for its timeline; media keep their own sample
//! coordinates and rates (Phase 04 adds takes).

use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "openstage-narrate-project";
/// The manifest's schema. Any change a schema-1 reader could misread must raise it.
pub const SCHEMA: u32 = 1;
pub const MANIFEST: &str = "project.json";
pub const JOURNAL: &str = "project.journal";
pub const LOCK: &str = ".lock";
/// The folders a project has from the start.
pub const FOLDERS: &[&str] = &["manuscript", "takes", "roomtone", "references", "edits", "masters", "exports", "reports"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Timebase {
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Text,
    Markdown,
    Docx,
    Epub,
}

impl SourceKind {
    pub fn extension(self) -> &'static str {
        match self {
            SourceKind::Text => "txt",
            SourceKind::Markdown => "md",
            SourceKind::Docx => "docx",
            SourceKind::Epub => "epub",
        }
    }
}

/// The manuscript file a revision came from. The original is copied into the project and never changed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceInfo {
    /// The copy inside the project, relative to its folder.
    pub file: String,
    /// The file's name when it was imported.
    pub original_name: String,
    pub kind: SourceKind,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RevisionInfo {
    pub id: String,
    /// 1 for the first manuscript, then 2, 3...
    pub number: u32,
    pub imported_at: String,
    pub source: SourceInfo,
    /// The revision's text blocks (`Vec<Block>` as JSON), relative to the project folder.
    pub blocks_file: String,
    /// A locked revision is the approved text a recording is made against (checklist 3.08). It never changes.
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockKind {
    Heading { level: u8 },
    Paragraph,
    /// A break between scenes (* * *, a rule, a blank-line ornament). Not spoken; a pause.
    SceneBreak,
    /// A table: its text is kept, but how to read it aloud needs a person's decision.
    Table,
}

/// Something in the source a person should look at before recording (checklist 3.04).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "flag", rename_all = "snake_case")]
pub enum Flag {
    /// The source had tracked insertions or deletions here; the text shown includes insertions and leaves out
    /// deletions, as if they were all accepted.
    TrackedChanges,
    /// A footnote or endnote is referred to here; its text is not in the reading.
    Footnote,
    /// A comment was attached here.
    Comment,
    /// A table (see `BlockKind::Table`).
    Table,
    /// A picture was here; it has no spoken text.
    Image,
    /// The reading order is uncertain (text in a frame, a sidebar, a text box).
    UncertainOrder,
    /// A list item: check how it should be read.
    ListItem,
    /// A heading the program added from the table of contents: it is not in the text, so check it should be spoken.
    AddedHeading,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Block {
    pub id: String,
    #[serde(flatten)]
    pub kind: BlockKind,
    /// The spoken text, as Unicode, exactly as the manuscript has it.
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<Flag>,
    /// Where it came from in the source, for a person comparing with the original ("chapter2.xhtml", "paragraph 34").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SectionRole {
    OpeningCredits,
    FrontMatter,
    Chapter,
    BackMatter,
    ClosingCredits,
    RetailSample,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub id: String,
    pub role: SectionRole,
    /// What the narrator says at the start ("Chapter One"). Unicode, as written.
    pub spoken_heading: String,
    /// The title the retailer displays. Starts as the spoken heading.
    pub retail_title: String,
    /// The delivery file's name, without extension, in characters ACX accepts.
    pub file_name: String,
    /// Whether the file name was set by a person (then renaming or reordering does not change it).
    #[serde(default)]
    pub file_name_set: bool,
    /// The section's blocks in the current revision, in reading order.
    pub blocks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NoteKind {
    /// How to say a word: the word as written and a respelling ("Achterberg" → "AHKH-ter-berg").
    Pronunciation { word: String, respelling: String },
    /// About a character: who they are, how they sound.
    Character { name: String },
    /// Whose point of view a section is told from.
    Viewpoint,
    General,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "to", content = "id", rename_all = "snake_case")]
pub enum NoteTarget {
    Book,
    Section(String),
    Block(String),
}

/// A performance note (checklist 3.07). Notes are never part of the spoken text or the proofing transcript.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: String,
    #[serde(flatten)]
    pub kind: NoteKind,
    pub applies_to: NoteTarget,
    pub text: String,
    /// A playable reference clip (an author's recording, a character's voice), relative to the project folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// A link for looking a pronunciation up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Where the reader was (checklist 3.06): restored when the project opens.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReadingPosition {
    pub section: String,
    pub block: String,
    /// Character offset within the block's text.
    pub offset: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Take,
    RoomTone,
    Reference,
    Master,
    Export,
    Report,
}

/// A media file the project uses, relative to its folder. Phase 04 and later add their details.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaRef {
    pub id: String,
    pub kind: MediaKind,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: String,
    pub schema: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub narrator: String,
    pub created: String,
    pub modified: String,
    /// Goes up by one with every committed save; the journal records which generation each change applies to.
    pub generation: u64,
    pub next_id: u64,
    pub timebase: Timebase,
    #[serde(default)]
    pub revisions: Vec<RevisionInfo>,
    /// The revision being read and edited.
    #[serde(default)]
    pub current_revision: Option<String>,
    /// The locked revision recordings are made against (checklist 3.08).
    #[serde(default)]
    pub recording_revision: Option<String>,
    #[serde(default)]
    pub sections: Vec<Section>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub reading: Option<ReadingPosition>,
    #[serde(default)]
    pub media: Vec<MediaRef>,
}

impl Manifest {
    pub fn new(project_id: String, title: &str, now: &str) -> Self {
        Self {
            format: FORMAT.into(),
            schema: SCHEMA,
            id: project_id,
            title: title.into(),
            author: String::new(),
            narrator: String::new(),
            created: now.into(),
            modified: now.into(),
            generation: 0,
            next_id: 1,
            timebase: Timebase { sample_rate: 44100 },
            revisions: Vec::new(),
            current_revision: None,
            recording_revision: None,
            sections: Vec::new(),
            notes: Vec::new(),
            reading: None,
            media: Vec::new(),
        }
    }

    /// A new id with this prefix; ids are never reused.
    pub fn new_id(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}-{}", self.next_id);
        self.next_id += 1;
        id
    }

    pub fn section(&self, id: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn section_index(&self, id: &str) -> Option<usize> {
        self.sections.iter().position(|s| s.id == id)
    }

    pub fn revision(&self, id: &str) -> Option<&RevisionInfo> {
        self.revisions.iter().find(|r| r.id == id)
    }
}
