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
/// The manifest's schema. Any change an older reader could misread, or drop when it saves, must raise it.
/// 1: phase 03 (manuscript, outline, notes). 2: phase 04 adds takes, which a schema-1 program would silently drop.
/// 3: phase 05 adds chapter timelines (edits) and resolved marks. 4: phase 06 adds pickups, signoffs and the review
/// place. 5: phase 07 adds chapter masters. 6: the book's copyright line, which a schema-5 program would drop.
/// 7: noise reduction and the expander in presets, and the room tone a master learned from (7b.01), which a schema-6
/// program would drop. 8: hum removal in presets and masters (7b.07). 9: equalisation in presets and a pickup's tone
/// match on its pieces (7b.08). 10: pickups the scan suggested (7b.09), which a schema-9 program would take for
/// pickups a person logged.
pub const SCHEMA: u32 = 10;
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
    /// The book's copyright line as it is said in the closing credits ("Copyright 2026 by A. Writer"). Optional.
    #[serde(default)]
    pub copyright: String,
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
    /// Recordings, in the order they were made (phase 04).
    #[serde(default)]
    pub takes: Vec<Take>,
    /// Each section's edited audio (phase 05): at most one per section.
    #[serde(default)]
    pub timelines: Vec<Timeline>,
    /// Problems found by listening, and what was done about them (phase 06), in the order they were logged.
    #[serde(default)]
    pub pickups: Vec<Pickup>,
    /// Chapter and book signoffs, oldest first. A signoff is never changed; a later one supersedes it.
    #[serde(default)]
    pub signoffs: Vec<Signoff>,
    /// Where the proof-listener was, and at what speed.
    #[serde(default)]
    pub review: Option<ReviewPlace>,
    /// Lossless chapter masters (phase 07), oldest first. A master's file is never changed or replaced; a newer
    /// master of the same section supersedes it.
    #[serde(default)]
    pub masters: Vec<Master>,
    /// Mastering presets (phase 07), by name.
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub mastering: Mastering,
    /// Long sections' delivery split points (phase 07).
    #[serde(default)]
    pub splits: Vec<DeliverySplit>,
    /// The package's confirmations, newest last (phase 07).
    #[serde(default)]
    pub asset_confirmations: Vec<AssetConfirmation>,
    /// The cover picture, if one was given (phase 07).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverRef>,
}

/// The cover picture: a copy kept in the project, never changed, and what was read from its bytes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoverRef {
    pub file: String,
    pub original_name: String,
    pub sha256: String,
    pub info: Option<crate::cover::CoverInfo>,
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
            copyright: String::new(),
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
            takes: Vec::new(),
            timelines: Vec::new(),
            pickups: Vec::new(),
            signoffs: Vec::new(),
            review: None,
            masters: Vec::new(),
            presets: Vec::new(),
            mastering: Mastering::default(),
            splits: Vec::new(),
            asset_confirmations: Vec::new(),
            cover: None,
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

    pub fn take(&self, id: &str) -> Option<&Take> {
        self.takes.iter().find(|t| t.id == id)
    }

    pub fn revision(&self, id: &str) -> Option<&RevisionInfo> {
        self.revisions.iter().find(|r| r.id == id)
    }

    pub fn timeline(&self, section: &str) -> Option<&Timeline> {
        self.timelines.iter().find(|t| t.section == section)
    }

    pub fn pickup(&self, id: &str) -> Option<&Pickup> {
        self.pickups.iter().find(|p| p.id == id)
    }

    /// The preset a section is mastered with now (None: unprocessed).
    pub fn preset_for(&self, section: &str) -> Option<&Preset> {
        let name = match self.mastering.overrides.iter().find(|(s, _)| s == section).map(|(_, c)| c) {
            Some(PresetChoice::Unprocessed) => return None,
            Some(PresetChoice::Named(n)) => Some(n),
            Some(PresetChoice::Book) | None => self.mastering.preset.as_ref(),
        }?;
        self.presets.iter().find(|p| &p.name == name)
    }

    /// A section's level trim in dB (0 when none is set).
    pub fn trim_for(&self, section: &str) -> f64 {
        self.mastering.trims.iter().find(|(s, _)| s == section).map(|(_, t)| *t).unwrap_or(0.0)
    }

    /// A section's newest master.
    pub fn latest_master(&self, section: &str) -> Option<&Master> {
        self.masters.iter().rev().find(|x| x.section == section)
    }
}

// ---- Takes (phase 04) ------------------------------------------------------------------------------------------

/// The input a take was recorded from, as the device reported it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceInfo {
    /// The audio system ("WASAPI").
    pub host: String,
    pub name: String,
    /// The device's own rate and channel count, and its sample format.
    pub device_rate: u32,
    pub device_channels: u16,
    pub sample_format: String,
    /// Which of the device's channels was kept (from 0).
    pub channel: u16,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TakeKind {
    /// Reading of a section.
    Reading,
    /// Room tone for this setup (checklist 4.05).
    RoomTone,
    /// Audio the editor rebuilt over a very short span from the audio either side (checklist 7b.03): written once
    /// into `repairs/`, never recorded, never changed.
    Repair,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TakeStatus {
    /// Being recorded now (seen after a crash: the take is then recovered on opening).
    Recording,
    Complete,
    /// Recording stopped by a fault; the audio before it is kept.
    Interrupted { reason: String },
    /// The program stopped during recording; the audio written was recovered into `recovered_file`.
    Recovered { recovered_file: String, header_frames: u64 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// The narrator marked a problem to come back to (checklist 4.07, 5.08).
    Issue,
    /// Audio was lost here because the computer could not keep up (an overrun).
    Overrun,
    /// Recording was paused here; the take continues after the pause.
    Pause,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mark {
    /// Frame in the take's file.
    pub frame: u64,
    pub kind: MarkKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Dealt with (checklist 5.08): the narrator kept the reading they wanted here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
}

/// A passage linked to a place in a take (checklist 4.06): the passage starts at that frame.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Anchor {
    pub block: String,
    pub frame: u64,
}

/// The setup room tone was recorded with, so pickups can match it (checklist 4.05).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RoomToneSetup {
    pub microphone: String,
    pub gain: String,
    pub position: String,
    pub approved: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    Pending,
    Approved,
    NeedsWork,
}

/// A representative excerpt checked before recording the whole book (checklist 4.09). Not the retail sample.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Checkpoint {
    pub review: Review,
    #[serde(default)]
    pub notes: String,
}

/// One recording. Its file is never changed after it is finished.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Take {
    pub id: String,
    pub kind: TakeKind,
    /// The section it reads (None for room tone).
    pub section: Option<String>,
    /// The manuscript revision it was read against.
    pub revision: Option<String>,
    /// The WAV, relative to the project folder.
    pub file: String,
    pub started: String,
    pub device: DeviceInfo,
    /// What was written: the device's rate, one channel, this many bits.
    pub sample_rate: u32,
    pub bits: u16,
    /// Frames in the file when it was finished (0 while recording).
    pub frames: u64,
    pub status: TakeStatus,
    #[serde(default)]
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_tone: Option<RoomToneSetup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<Checkpoint>,
    /// Set aside by the narrator (the file is kept).
    #[serde(default)]
    pub discarded: bool,
}

impl Take {
    /// The file to play: the recovered copy for a recovered take.
    pub fn playable_file(&self) -> &str {
        match &self.status {
            TakeStatus::Recovered { recovered_file, .. } => recovered_file,
            _ => &self.file,
        }
    }
}

// ---- Chapter timelines (phase 05) -----------------------------------------------------------------------------

/// Where a segment's audio comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Source {
    /// Frames of a take (a reading or room tone), from `start`. The take's file is never changed.
    Take { take: String, start: u64 },
    /// Digital silence: what a deletion leaves when ripple is off, until room tone is put there.
    Silence,
}

/// A piece of a section's edited audio: a stretch of one source, with its own gain and fades. Segments play end to
/// end; a segment's place in the chapter is the sum of the lengths before it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub id: String,
    #[serde(flatten)]
    pub source: Source,
    /// Frames, at the timeline's rate.
    pub len: u64,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub gain_db: f64,
    /// A fade from silence over the first frames, and to silence over the last.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub fade_in: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub fade_out: u64,
    /// A crossfade with the segment before, centred on the join, in frames. It uses source audio just past each
    /// side's edge (the handles), so the chapter's length and every position stay as they are.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub crossfade: u64,
    /// A pickup's tone and level matched to the audio around its joins (checklist 7b.08), heard on top of `gain_db`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_match: Option<ToneMatch>,
}

/// A pickup's piece matched to the audio around it (checklist 7b.08): a level change and a few bands of
/// equalisation, worked out by `tonematch::suggest`. The take is untouched; taking the match back removes this.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToneMatch {
    /// The pickup it was matched for.
    pub pickup: String,
    pub gain_db: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub eq: Vec<EqBand>,
}

/// The shape of one band of equalisation.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EqShape {
    /// Raises or lowers everything below `hz`.
    LowShelf,
    /// Raises or lowers a band around `hz`, as wide as `q` says (higher is narrower).
    Peak,
    /// Raises or lowers everything above `hz`.
    HighShelf,
}

/// One band of equalisation (checklist 7b.08): a mastering preset's, or a pickup's match.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EqBand {
    pub shape: EqShape,
    pub hz: f64,
    pub gain_db: f64,
    /// Width, for a peak; a shelf's slope is fixed (Q 0.707).
    #[serde(default = "default_q")]
    pub q: f64,
}

fn default_q() -> f64 {
    1.0
}

fn is_false(x: &bool) -> bool {
    !*x
}

fn is_zero_f64(x: &f64) -> bool {
    *x == 0.0
}
fn is_zero_u64(x: &u64) -> bool {
    *x == 0
}

/// One edit, as the segments it replaced and the ones it put there: enough to undo and redo it exactly.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    /// What the person did, in words ("Delete 0:12.3 to 0:13.1").
    pub label: String,
    /// The index of the first segment changed.
    pub at: usize,
    pub before: Vec<Segment>,
    pub after: Vec<Segment>,
}

/// A section's edited audio (checklist 5.01): segments over untouched takes, and its edit history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Timeline {
    pub section: String,
    /// Every segment's source is at this rate (the takes' own rate; conversion happens when mastering).
    pub sample_rate: u32,
    /// Whether removing or replacing audio closes the gap and moves what follows (checklist 5.03). Shown at all times.
    pub ripple: bool,
    pub segments: Vec<Segment>,
    /// Goes up by one with every edit, undo and redo: the edit revision notes and pickups refer to.
    pub revision: u64,
    /// Edits that can be undone, oldest first, and undone edits that can be redone, most recently undone last.
    #[serde(default)]
    pub undo: Vec<Change>,
    #[serde(default)]
    pub redo: Vec<Change>,
}

// ---- Proofing and pickups (phase 06) --------------------------------------------------------------------------

/// What kind of problem a proof-listener heard.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PickupKind {
    /// A word read wrongly (a wrong name, a wrong word).
    Misread,
    /// Words in the script that were not read.
    Omission,
    /// Words read that are not in the script.
    Addition,
    /// A line or words read twice.
    Repetition,
    Mispronunciation,
    /// A click, mouth noise, breath, or a sound in the room.
    Noise,
    /// A pause too long or too short.
    Pacing,
    /// Tone, emphasis or a character's voice.
    Performance,
    /// A join or an edit that can be heard.
    Edit,
    Other,
}

/// Where a pickup stands (checklist 6.03).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PickupStatus {
    /// Logged; nothing done yet.
    Open,
    /// The narrator has recorded the fix (`take`).
    Recorded,
    /// The fix is in the chapter (`placed`).
    Placed,
    /// A listener has heard the fix in place and agrees.
    Verified,
    /// Kept as read: an agreed deviation from the script, with its reason (`resolution`).
    Accepted,
    /// Not a problem after all, with the reason. Kept in the list and the history.
    Dismissed,
}

/// A frame of a take: a place in the recordings that does not move when the chapter is edited.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TakeFrame {
    pub take: String,
    pub frame: u64,
}

/// One thing that happened to a pickup, with the chapter's edit revision at the time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PickupEvent {
    pub at: String,
    pub by: String,
    pub what: String,
    pub edit_revision: u64,
}

/// A pickup (checklist 6.02): a problem heard in a chapter, tied to the text and to the recording, so it stays found
/// through edits, and what was done about it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pickup {
    pub id: String,
    pub section: String,
    /// The passage it is in (a stable block id).
    pub block: Option<String>,
    /// The manuscript revision the text was taken from.
    pub text_revision: Option<String>,
    /// Where it was heard, in the recording (None if it was heard in silence or before the chapter had an edit).
    pub heard: Option<TakeFrame>,
    /// How long the problem is, in frames (0: a point).
    pub span: u64,
    /// Where it was heard in the chapter, and the chapter's edit revision then.
    pub logged_position: u64,
    pub logged_revision: u64,
    pub kind: PickupKind,
    /// The exact words to read now (for an omission, the missing words; for a misread, the right words).
    pub replacement: String,
    /// The script's words just before and after, so the narrator reads into and out of it.
    pub context_before: String,
    pub context_after: String,
    /// Anything else: what was heard, a character's voice, a pronunciation.
    pub note: String,
    pub status: PickupStatus,
    /// Why it was accepted as read or dismissed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resolution: String,
    /// The take the fix was recorded in, and where in it the fix starts once placed.
    pub take: Option<String>,
    pub placed: Option<TakeFrame>,
    /// What was heard at the pickup's place when it was verified: if that changes, it needs listening again.
    pub verified: Option<TakeFrame>,
    /// Whether the pickup packet includes a short playable clip around it.
    pub clip: bool,
    pub history: Vec<PickupEvent>,
    /// Set when the scan suggested it (checklist 7b.09) rather than a person logging it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested: Option<Suggested>,
}

/// What the scan for issues finds (checklist 7b.09).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    /// A mouth click (`declick`).
    Click,
    /// A p or b thump (`deplosive`).
    Plosive,
    /// A breath louder than the speech around it (`breaths`).
    LoudBreath,
    /// A short sound in a pause, well over the room: a knock, a bump, a chair.
    NoiseSpike,
    /// Peaks held at full scale, or flattened.
    Clipping,
    /// A pause much longer than a reading's pauses.
    LongPause,
    /// A join placed inside a sound, so a word is cut off or starts part-way.
    AbruptCut,
}

/// A pickup the scan suggested. Until someone reviews it (accepts, repairs or dismisses it), it is review required.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Suggested {
    pub issue: Issue,
    pub reviewed: bool,
    /// Once repaired, the pieces of the edit the repair put there: while any is in the chapter, so is the repair.
    /// (A turn-down or a shortened pause leaves the same recording heard, so the take frame alone cannot tell.)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<String>,
}

/// One issue the scan found, in frames of the section's edited audio at the edit revision scanned, with what was
/// measured in words.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Suggestion {
    pub issue: Issue,
    pub from: u64,
    pub to: u64,
    pub words: String,
}

/// A signoff (checklist 6.06): a chapter, or the whole book, reviewed by someone at given edit revisions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Signoff {
    /// The section, or None for the whole book.
    pub section: Option<String>,
    pub by: String,
    /// The role they reviewed in ("proof-listener", "narrator", "rights holder").
    pub role: String,
    pub at: String,
    pub approved: bool,
    pub notes: String,
    /// Each section covered and its edit revision when reviewed.
    pub revisions: Vec<(String, u64)>,
    /// Pickups still open, recorded or placed when it was signed.
    pub unresolved: Vec<String>,
    /// Pickups accepted as read (agreed deviations), whose reasons stand with the signoff.
    pub deviations: Vec<String>,
}

// ---- Masters (phase 07) ---------------------------------------------------------------------------------------

/// A section's lossless master (checklist 7.01): its edited audio rendered to a WAV, with what it was made from, so
/// a later export can say exactly which edit, text and settings a delivered file came from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Master {
    pub id: String,
    pub section: String,
    /// The WAV, relative to the project folder (in `masters/`).
    pub file: String,
    /// The section's edit revision it was rendered from.
    pub edit_revision: u64,
    /// The manuscript revision the takes were read against (the locked recording revision at the time).
    pub text_revision: Option<String>,
    /// The mastering preset applied, as it was then (a later change to the preset does not change this record);
    /// None for the unprocessed performance.
    pub preset: Option<Preset>,
    /// The takes' own format, in words ("48000 Hz, mono, 24-bit"), each distinct one once.
    pub source: String,
    /// The chapter's level trim (checklist 7.03), applied with the preset's gain.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub trim_db: f64,
    /// The master's rate (the timeline's) and length.
    pub sample_rate: u32,
    pub frames: u64,
    pub sha256: String,
    pub rendered_at: String,
    /// What the written file measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
    /// The room-tone take the preset's noise reduction and expander were set from (checklist 7b.01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_tone: Option<String>,
    /// How much the noise reduction turned the voice itself down (dB, 0 or below), where speech was heard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_change_db: Option<f64>,
    /// The frequencies mains hum was removed at (checklist 7b.07), low to high; empty when the preset does not remove
    /// hum, or none was found in the room tone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hum_removed_hz: Vec<f64>,
}

/// A master's levels as measured on its file (unrounded).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Measured {
    pub rms_db: f64,
    pub sample_peak_db: f64,
    /// The room tone's level, when a clear stretch of it was found; None when it was not (then a person listens).
    pub noise_floor_db: Option<f64>,
}

/// A mastering preset (checklist 7.02). Its stages run in this order: hum removal (7b.07), high-pass, noise
/// reduction and expander (7b.01; these three learned from the chapter's approved room tone), equalisation (7b.08),
/// compression, de-essing, gain, limiter. A stage left out (None) is not used. Nothing here changes a take or an edit: a master is always rendered
/// from the untouched edit, so the unprocessed performance is one choice away.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Preset {
    pub name: String,
    /// Who and what it was made for ("Jo Reader", "home booth, SM7B"), so presets can be kept per narrator and setup.
    #[serde(default)]
    pub narrator: String,
    #[serde(default)]
    pub setup: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_pass_hz: Option<f64>,
    /// Removes mains hum found in the chapter's approved room tone (checklist 7b.07), at the frequencies found only;
    /// with none found it does nothing. The first stage, before the high-pass.
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove_hum: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_reduction: Option<NoiseReduction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expander: Option<Expander>,
    /// A few bands of equalisation (checklist 7b.08), after the expander and before the compressor; none: off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub eq: Vec<EqBand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressor: Option<Compressor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de_esser: Option<DeEsser>,
    #[serde(default)]
    pub gain_db: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limiter: Option<Limiter>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Compressor {
    pub threshold_db: f64,
    pub ratio: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
    #[serde(default)]
    pub makeup_db: f64,
}

/// Lowers the room's steady noise, learned from the chapter's approved room tone (checklist 7b.01): no frequency is
/// turned down by more than `reduction_db`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoiseReduction {
    pub reduction_db: f64,
}

/// A gentle downward expander for the gaps between phrases (checklist 7b.01). Its threshold is set from the room tone:
/// `above_room_tone_db` over the room tone's level as it reaches this stage. Below it the signal is turned down by
/// `ratio - 1` dB for each dB under, by no more than `range_db`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Expander {
    pub above_room_tone_db: f64,
    pub ratio: f64,
    pub range_db: f64,
    pub release_ms: f64,
}

/// Turns the voice down briefly while the band from `frequency_hz` up is louder than the threshold (sibilance).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeEsser {
    pub frequency_hz: f64,
    pub threshold_db: f64,
    pub max_reduction_db: f64,
}

/// A lookahead sample-peak limiter: no sample comes out above the ceiling.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Limiter {
    pub ceiling_db: f64,
    pub release_ms: f64,
    pub lookahead_ms: f64,
}

/// Which preset a section is mastered with.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "use", content = "preset", rename_all = "snake_case")]
pub enum PresetChoice {
    /// The book's choice (only for a section).
    Book,
    /// No processing: the performance as edited.
    Unprocessed,
    Named(String),
}

/// The book's mastering choice and each section's override (checklist 7.02).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Mastering {
    /// The book's preset; None is unprocessed.
    #[serde(default)]
    pub preset: Option<String>,
    /// Sections mastered differently from the book.
    #[serde(default)]
    pub overrides: Vec<(String, PresetChoice)>,
    /// Each section's level trim in dB (checklist 7.03), added to the preset's gain; a section not listed has none.
    #[serde(default)]
    pub trims: Vec<(String, f64)>,
}

/// Where a long section's delivery files start (checklist 7.05), in frames of its edit (which a master lines up
/// with). The master itself is never cut; exports are.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SplitPoint {
    pub at: u64,
    /// What the narrator says at the start of the part that begins here ("Chapter Twelve, continued").
    pub heading: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeliverySplit {
    pub section: String,
    /// The edit revision the points were set against: after an edit they need checking again.
    pub edit_revision: u64,
    pub points: Vec<SplitPoint>,
}

/// What a person confirms about the package before delivery (checklist 7.04, and 7.05's continuation headings).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetCheck {
    /// The spoken credits say the title, author and narrator as the retailer will show them.
    Credits,
    /// The cover shows the same title and author, and nothing the retailer refuses.
    Cover,
    /// The file names and titles are right and in listening order.
    FileNames,
    /// The retail sample is from the book and has no explicit material.
    SampleContent,
    /// Each split part begins with its continuation heading, spoken.
    ContinuationHeadings,
}

/// A confirmation, tied to what it covered: once that changes it no longer stands.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetConfirmation {
    pub item: AssetCheck,
    pub by: String,
    pub at: String,
    pub fingerprint: String,
}

/// Where the proof-listener was, and at what speed (checklist 6.01).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewPlace {
    pub section: String,
    pub position: u64,
    pub speed: f64,
}
