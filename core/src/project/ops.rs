//! Every change to a project is an operation (checklist 3.02 and 3.05). Operations are written to the journal before
//! they take effect, so a crash loses nothing that was done; replaying them on the same manifest gives the same result,
//! including the same new ids.

use super::model::*;
use super::proof::{self, PickupText};
use super::timeline::{self, Edit};
use serde::{Deserialize, Serialize};

// A change is made, journalled and applied one at a time, never held in bulk, so the size of its largest kind (a
// master's record) costs nothing worth boxing it for.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// The book's details. `copyright` is optional, and absent from changes journalled before it existed.
    SetDetails {
        title: String,
        author: String,
        narrator: String,
        #[serde(default)]
        copyright: String,
    },
    /// A new, empty section (credits, a sample, a heading the manuscript lacks) at `index`.
    AddSection { index: usize, role: SectionRole, spoken_heading: String },
    /// Splits a section before `at_block`: that block and the ones after it become a new section.
    SplitSection { section: String, at_block: String, spoken_heading: String },
    /// Joins a section with the one after it.
    MergeWithNext { section: String },
    /// Removes a section that holds no text (to keep text, merge instead).
    RemoveEmptySection { section: String },
    /// Changes names. A `file_name` of "" goes back to the automatic name.
    Rename { section: String, spoken_heading: Option<String>, retail_title: Option<String>, file_name: Option<String> },
    MoveSection { section: String, to: usize },
    SetRole { section: String, role: SectionRole },
    AddNote { kind: NoteKind, applies_to: NoteTarget, text: String, reference: Option<String>, link: Option<String> },
    EditNote { note: String, kind: NoteKind, applies_to: NoteTarget, text: String, reference: Option<String>, link: Option<String> },
    RemoveNote { note: String },
    SetReading { position: ReadingPosition },
    /// Locks a revision as the approved text to record against. A locked revision never changes.
    LockRevision { revision: String },
    /// Links a passage to the place in a take where its reading starts (checklist 4.06).
    AddAnchor { take: String, block: String, frame: u64 },
    /// Marks a place in a take: an issue to come back to, a pause, an overrun.
    AddMark { take: String, frame: u64, kind: MarkKind, note: String },
    RemoveMark { take: String, index: usize },
    /// The room tone's setup and whether it is approved (checklist 4.05).
    SetRoomTone { take: String, setup: RoomToneSetup },
    /// Makes a take the representative checkpoint, changes its review, or (None) stops it being one (4.09).
    SetCheckpoint { take: String, checkpoint: Option<Checkpoint> },
    /// Sets a take aside, or brings it back. The file is kept either way.
    SetDiscarded { take: String, discarded: bool },
    /// Marks an issue as dealt with, or not (checklist 5.08).
    ResolveMark { take: String, index: usize, resolved: bool },
    /// Starts a section's edited audio from its takes, end to end (checklist 5.01).
    CreateTimeline { section: String, takes: Vec<String> },
    /// One edit to a section's audio (checklists 5.03 to 5.06).
    Edit { section: String, edit: Edit },
    Undo { section: String },
    Redo { section: String },
    /// Turns ripple editing on or off for a section (checklist 5.03).
    SetRipple { section: String, ripple: bool },
    /// Logs a problem heard at a place in a chapter (checklist 6.02). `at` is the time it was logged (UTC).
    AddPickup { section: String, position: u64, span: u64, block: Option<String>, text: PickupText, by: String, at: String },
    EditPickup { pickup: String, text: PickupText, by: String, at: String },
    /// Reopens, verifies, accepts as read (with a reason) or dismisses (with a reason) a pickup.
    SetPickupStatus { pickup: String, status: PickupStatus, reason: String, by: String, at: String },
    /// The fix was recorded in a take.
    PickupRecorded { pickup: String, take: String, by: String, at: String },
    /// Puts the fix into the chapter with one edit, and marks the pickup placed (checklist 6.04).
    PlacePickup { pickup: String, edit: Edit, by: String, at: String },
    /// Signs off a chapter, or the book (section None) (checklist 6.06).
    SignOff { section: Option<String>, by: String, role: String, approved: bool, notes: String, at: String },
    /// Where the proof-listener is, and at what speed (checklist 6.01).
    SetReviewPlace { section: String, position: u64, speed: f64 },
    /// Records a chapter master whose file has been written (checklist 7.01).
    AddMaster {
        section: String,
        file: String,
        edit_revision: u64,
        preset: Option<Preset>,
        #[serde(default)]
        trim_db: f64,
        source: String,
        sample_rate: u32,
        frames: u64,
        sha256: String,
        at: String,
        #[serde(default)]
        measured: Option<Measured>,
        /// The room-tone take the noise reduction was learned from.
        #[serde(default)]
        room_tone: Option<String>,
        #[serde(default)]
        voice_change_db: Option<f64>,
        /// The frequencies mains hum was removed at (checklist 7b.07).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hum_removed_hz: Vec<f64>,
    },
    /// A section's level trim (checklist 7.03); 0 removes it.
    SetTrim { section: String, trim_db: f64 },
    /// A long section's split points (checklist 7.05); none removes the split.
    SetSplit { section: String, points: Vec<SplitPoint> },
    /// A person confirms one thing about the package (checklist 7.04).
    ConfirmAsset { item: AssetCheck, by: String, at: String },
    /// Records a cover picture already copied into the project (checklist 7.09); None removes it (the copy stays).
    SetCover { cover: Option<CoverRef> },
    /// Adds a mastering preset, or replaces the one with its name (checklist 7.02).
    SavePreset { preset: Preset },
    /// Removes a preset no choice uses.
    RemovePreset { name: String },
    /// The book's preset (section None; `Book` is not allowed there) or a section's override.
    ChoosePreset { section: Option<String>, choice: PresetChoice },
    /// Rebuilds a very short range from the audio either side (checklist 7b.03): enters the repair take whose file
    /// has been written (`repair::Prepared`), or finds it if the same file is already one, and makes the edit. Refused
    /// if the chapter was edited after the repair was worked out from it.
    Rebuild { section: String, from: u64, to: u64, file: String, sample_rate: u32, frames: u64, start: u64, edit_revision: u64, at: String },
    /// Softens a plosive (checklist 7b.05): as `Rebuild`, with a repair take in which only the burst's low
    /// frequencies are turned down (`deplosive::prepare`), and the `Soften` edit.
    Soften { section: String, from: u64, to: u64, file: String, sample_rate: u32, frames: u64, start: u64, edit_revision: u64, at: String },
    /// Sends what a scan of a section found (checklist 7b.09) to the pickup queue, each marked review required; any
    /// already suggested there, dismissed ones included, is left out. Refused if the chapter changed since the scan.
    Suggest { section: String, edit_revision: u64, found: Vec<Suggestion>, by: String, at: String },
    /// A listener agrees a suggested issue is a problem: it stays open, to be fixed.
    AcceptSuggestion { pickup: String, by: String, at: String },
    /// Repairs a suggested issue with one repair (a turn-down, a rebuild, a softening, or a long pause shortened),
    /// in the same journal line as the pickup being marked placed, so the two can never disagree.
    RepairSuggestion { pickup: String, repair: Box<Op>, by: String, at: String },
}

fn err<T>(words: impl Into<String>) -> Result<T, String> {
    Err(words.into())
}

/// Applies one operation. Leaves the manifest unchanged if it fails.
pub fn apply(m: &mut Manifest, op: &Op) -> Result<(), String> {
    let mut next = m.clone();
    apply_inner(&mut next, op)?;
    refresh_file_names(&mut next);
    *m = next;
    Ok(())
}

fn find(m: &Manifest, section: &str) -> Result<usize, String> {
    m.section_index(section).ok_or_else(|| format!("there is no section {section}"))
}

fn apply_inner(m: &mut Manifest, op: &Op) -> Result<(), String> {
    match op {
        Op::SetDetails { title, author, narrator, copyright } => {
            if title.trim().is_empty() {
                return err("the book needs a title");
            }
            m.title = title.trim().into();
            m.author = author.trim().into();
            m.narrator = narrator.trim().into();
            m.copyright = copyright.trim().into();
        }
        Op::AddSection { index, role, spoken_heading } => {
            if *index > m.sections.len() {
                return err("there is no such place in the outline");
            }
            let id = m.new_id("s");
            m.sections.insert(
                *index,
                Section {
                    id,
                    role: *role,
                    spoken_heading: spoken_heading.clone(),
                    retail_title: spoken_heading.clone(),
                    file_name: String::new(),
                    file_name_set: false,
                    blocks: Vec::new(),
                },
            );
        }
        Op::SplitSection { section, at_block, spoken_heading } => {
            let i = find(m, section)?;
            let pos = m.sections[i].blocks.iter().position(|b| b == at_block).ok_or("that passage is not in this section")?;
            if pos == 0 {
                return err("a section cannot be split before its first passage");
            }
            let tail = m.sections[i].blocks.split_off(pos);
            let id = m.new_id("s");
            let role = if m.sections[i].role == SectionRole::Chapter { SectionRole::Chapter } else { m.sections[i].role };
            m.sections.insert(
                i + 1,
                Section {
                    id,
                    role,
                    spoken_heading: spoken_heading.clone(),
                    retail_title: spoken_heading.clone(),
                    file_name: String::new(),
                    file_name_set: false,
                    blocks: tail,
                },
            );
        }
        Op::MergeWithNext { section } => {
            let i = find(m, section)?;
            if i + 1 >= m.sections.len() {
                return err("the last section has nothing after it to merge with");
            }
            let next = m.sections.remove(i + 1);
            m.sections[i].blocks.extend(next.blocks);
            // Anything that pointed at the merged section now points at the one it joined.
            for n in m.notes.iter_mut() {
                if n.applies_to == NoteTarget::Section(next.id.clone()) {
                    n.applies_to = NoteTarget::Section(m.sections[i].id.clone());
                }
            }
            if let Some(r) = m.reading.as_mut() {
                if r.section == next.id {
                    r.section = m.sections[i].id.clone();
                }
            }
        }
        Op::RemoveEmptySection { section } => {
            let i = find(m, section)?;
            if !m.sections[i].blocks.is_empty() {
                return err("this section holds text; merge it into a neighbour instead, so nothing is lost");
            }
            let gone = m.sections.remove(i);
            m.notes.retain(|n| n.applies_to != NoteTarget::Section(gone.id.clone()));
            if m.reading.as_ref().is_some_and(|r| r.section == gone.id) {
                m.reading = None;
            }
        }
        Op::Rename { section, spoken_heading, retail_title, file_name } => {
            let i = find(m, section)?;
            let s = &mut m.sections[i];
            if let Some(h) = spoken_heading {
                // The retailer's title follows the spoken heading until it is set on its own.
                if s.retail_title == s.spoken_heading && retail_title.is_none() {
                    s.retail_title = h.clone();
                }
                s.spoken_heading = h.clone();
            }
            if let Some(t) = retail_title {
                s.retail_title = t.clone();
            }
            if let Some(f) = file_name {
                if f.is_empty() {
                    s.file_name_set = false;
                } else {
                    let clean = safe_file_name(f);
                    if clean.is_empty() {
                        return err("that file name has no letters or digits ACX accepts");
                    }
                    s.file_name = clean;
                    s.file_name_set = true;
                }
            }
        }
        Op::MoveSection { section, to } => {
            let i = find(m, section)?;
            if *to >= m.sections.len() {
                return err("there is no such place in the outline");
            }
            let s = m.sections.remove(i);
            m.sections.insert(*to, s);
        }
        Op::SetRole { section, role } => {
            let i = find(m, section)?;
            m.sections[i].role = *role;
        }
        Op::AddNote { kind, applies_to, text, reference, link } => {
            check_target(m, applies_to)?;
            let id = m.new_id("n");
            m.notes.push(Note { id, kind: kind.clone(), applies_to: applies_to.clone(), text: text.clone(), reference: reference.clone(), link: link.clone() });
        }
        Op::EditNote { note, kind, applies_to, text, reference, link } => {
            check_target(m, applies_to)?;
            let n = m.notes.iter_mut().find(|n| &n.id == note).ok_or("there is no such note")?;
            n.kind = kind.clone();
            n.applies_to = applies_to.clone();
            n.text = text.clone();
            n.reference = reference.clone();
            n.link = link.clone();
        }
        Op::RemoveNote { note } => {
            let before = m.notes.len();
            m.notes.retain(|n| &n.id != note);
            if m.notes.len() == before {
                return err("there is no such note");
            }
        }
        Op::SetReading { position } => {
            let s = m.section(&position.section).ok_or("that section is not in the outline")?;
            if !s.blocks.contains(&position.block) {
                return err("that passage is not in that section");
            }
            m.reading = Some(position.clone());
        }
        Op::AddAnchor { take, block, frame } => {
            if !m.sections.iter().any(|s| s.blocks.contains(block)) {
                return err("that passage is not in the book");
            }
            let t = take_mut(m, take)?;
            // One anchor per passage per take: placing it again moves it.
            t.anchors.retain(|a| &a.block != block);
            t.anchors.push(Anchor { block: block.clone(), frame: *frame });
            t.anchors.sort_by_key(|a| a.frame);
        }
        Op::AddMark { take, frame, kind, note } => {
            let t = take_mut(m, take)?;
            t.marks.push(Mark { frame: *frame, kind: *kind, note: note.clone(), resolved: false });
            t.marks.sort_by_key(|x| x.frame);
        }
        Op::RemoveMark { take, index } => {
            let t = take_mut(m, take)?;
            if *index >= t.marks.len() {
                return err("there is no such mark");
            }
            t.marks.remove(*index);
        }
        Op::SetRoomTone { take, setup } => {
            let t = take_mut(m, take)?;
            if t.kind != TakeKind::RoomTone {
                return err("that take is not room tone");
            }
            t.room_tone = Some(setup.clone());
        }
        Op::SetCheckpoint { take, checkpoint } => {
            take_mut(m, take)?.checkpoint = checkpoint.clone();
        }
        Op::SetDiscarded { take, discarded } => {
            take_mut(m, take)?.discarded = *discarded;
        }
        Op::ResolveMark { take, index, resolved } => {
            let t = take_mut(m, take)?;
            t.marks.get_mut(*index).ok_or("there is no such mark")?.resolved = *resolved;
        }
        Op::CreateTimeline { section, takes } => timeline::create(m, section, takes)?,
        Op::Edit { section, edit } => {
            timeline::apply_edit(m, section, edit)?;
        }
        Op::Undo { section } => {
            timeline::undo(m, section)?;
        }
        Op::Redo { section } => {
            timeline::redo(m, section)?;
        }
        Op::SetRipple { section, ripple } => {
            m.timelines.iter_mut().find(|t| &t.section == section).ok_or("this section has no edit")?.ripple = *ripple;
        }
        Op::AddPickup { section, position, span, block, text, by, at } => proof::add(m, section, *position, *span, block.as_deref(), text, by, at)?,
        Op::EditPickup { pickup, text, by, at } => proof::edit(m, pickup, text, by, at)?,
        Op::SetPickupStatus { pickup, status, reason, by, at } => proof::set_status(m, pickup, *status, reason, by, at)?,
        Op::PickupRecorded { pickup, take, by, at } => proof::recorded(m, pickup, take, by, at)?,
        Op::PlacePickup { pickup, edit, by, at } => proof::place(m, pickup, edit, by, at)?,
        Op::SignOff { section, by, role, approved, notes, at } => proof::sign(m, section.as_deref(), by, role, *approved, notes, at)?,
        Op::SetReviewPlace { section, position, speed } => {
            if m.section(section).is_none() {
                return err("that section is not in the outline");
            }
            if !(0.5..=3.0).contains(speed) {
                return err("listening speed is from 0.5 to 3 times");
            }
            m.review = Some(ReviewPlace { section: section.clone(), position: *position, speed: *speed });
        }
        Op::LockRevision { revision } => {
            let r = m.revisions.iter_mut().find(|r| &r.id == revision).ok_or("there is no such revision")?;
            r.locked = true;
            m.recording_revision = Some(revision.clone());
        }
        Op::SetSplit { section, points } => {
            let tl = m.timeline(section).ok_or("a section is split once it has an edit")?;
            let len: u64 = tl.segments.iter().map(|s| s.len).sum();
            let edit_revision = tl.revision;
            let mut last = 0;
            for p in points {
                if p.at <= last || p.at >= len {
                    return err("split points must be inside the section, in order, and apart");
                }
                if p.heading.trim().is_empty() {
                    return err("each part after a split needs a continuation heading the narrator says, such as \"Chapter Twelve, continued\"");
                }
                last = p.at;
            }
            m.splits.retain(|s| &s.section != section);
            if !points.is_empty() {
                m.splits.push(DeliverySplit { section: section.clone(), edit_revision, points: points.clone() });
            }
        }
        Op::SetCover { cover } => {
            if let Some(c) = cover {
                let media = m.new_id("m");
                m.media.push(MediaRef { id: media, kind: MediaKind::Reference, file: c.file.clone(), sha256: Some(c.sha256.clone()) });
            }
            m.cover = cover.clone();
        }
        Op::ConfirmAsset { item, by, at } => {
            if by.trim().is_empty() {
                return err("say who is confirming");
            }
            let fingerprint = super::assets::fingerprint(m, *item);
            m.asset_confirmations.push(AssetConfirmation { item: *item, by: by.clone(), at: at.clone(), fingerprint });
        }
        Op::SetTrim { section, trim_db } => {
            find(m, section)?;
            if !trim_db.is_finite() || !(-30.0..=30.0).contains(trim_db) {
                return err("a chapter's level trim is from -30 to 30 dB");
            }
            m.mastering.trims.retain(|(s, _)| s != section);
            if *trim_db != 0.0 {
                m.mastering.trims.push((section.clone(), *trim_db));
            }
        }
        Op::AddMaster { section, file, edit_revision, preset, trim_db, source, sample_rate, frames, sha256, at, measured, room_tone, voice_change_db, hum_removed_hz } => {
            let tl = m.timeline(section).ok_or("that section has no edit to master")?;
            if tl.revision != *edit_revision {
                return err("the chapter was edited while its master was being made; make the master again");
            }
            if m.masters.iter().any(|x| &x.file == file) || m.media.iter().any(|x| &x.file == file) {
                return err(format!("{file} is already in the project"));
            }
            let id = m.new_id("ma");
            let text_revision = m.recording_revision.clone();
            m.masters.push(Master {
                id,
                section: section.clone(),
                file: file.clone(),
                edit_revision: *edit_revision,
                text_revision,
                preset: preset.clone(),
                source: source.clone(),
                trim_db: *trim_db,
                sample_rate: *sample_rate,
                frames: *frames,
                sha256: sha256.clone(),
                rendered_at: at.clone(),
                measured: measured.clone(),
                room_tone: room_tone.clone(),
                voice_change_db: *voice_change_db,
                hum_removed_hz: hum_removed_hz.clone(),
            });
            let media = m.new_id("m");
            m.media.push(MediaRef { id: media, kind: MediaKind::Master, file: file.clone(), sha256: Some(sha256.clone()) });
        }
        Op::SavePreset { preset } => {
            crate::mastering::check(preset)?;
            match m.presets.iter_mut().find(|p| p.name == preset.name) {
                Some(p) => *p = preset.clone(),
                None => m.presets.push(preset.clone()),
            }
        }
        Op::RemovePreset { name } => {
            if m.mastering.preset.as_ref() == Some(name) {
                return err(format!("{name} is the book's preset; choose another first"));
            }
            if let Some((s, _)) = m.mastering.overrides.iter().find(|(_, c)| c == &PresetChoice::Named(name.clone())) {
                let heading = m.section(s).map(|x| x.spoken_heading.clone()).unwrap_or_default();
                return err(format!("{name} is chosen for {heading}; choose another there first"));
            }
            let before = m.presets.len();
            m.presets.retain(|p| &p.name != name);
            if m.presets.len() == before {
                return err(format!("there is no preset {name}"));
            }
        }
        Op::ChoosePreset { section, choice } => {
            if let PresetChoice::Named(n) = choice {
                if !m.presets.iter().any(|p| &p.name == n) {
                    return err(format!("there is no preset {n}"));
                }
            }
            match section {
                None => {
                    m.mastering.preset = match choice {
                        PresetChoice::Book => return err("the book's own choice is a preset or unprocessed"),
                        PresetChoice::Unprocessed => None,
                        PresetChoice::Named(n) => Some(n.clone()),
                    }
                }
                Some(s) => {
                    find(m, s)?;
                    m.mastering.overrides.retain(|(x, _)| x != s);
                    if choice != &PresetChoice::Book {
                        m.mastering.overrides.push((s.clone(), choice.clone()));
                    }
                }
            }
        }
        Op::Rebuild { section, from, to, file, sample_rate, frames, start, edit_revision, at } | Op::Soften { section, from, to, file, sample_rate, frames, start, edit_revision, at } => {
            let soften = matches!(op, Op::Soften { .. });
            let tl = m.timeline(section).ok_or("this section has no edit yet")?;
            if tl.revision != *edit_revision {
                return err("the chapter was edited after this repair was worked out; try the repair again");
            }
            if !file.starts_with("repairs/") || !file.ends_with(".wav") {
                return err("a repair's file is kept in the repairs folder");
            }
            if start + (to.saturating_sub(*from)) > *frames {
                return err("the repair's file does not hold the span");
            }
            let id = match m.takes.iter().find(|t| t.kind == TakeKind::Repair && &t.file == file) {
                Some(t) => t.id.clone(),
                None => {
                    let id = m.new_id("t");
                    m.takes.push(Take {
                        id: id.clone(),
                        kind: TakeKind::Repair,
                        section: Some(section.clone()),
                        revision: None,
                        file: file.clone(),
                        started: at.clone(),
                        device: DeviceInfo { host: String::new(), name: if soften { crate::repair::SOFTENED.into() } else { "Rebuilt from the audio either side".into() }, device_rate: *sample_rate, device_channels: 1, sample_format: "f32".into(), channel: 0 },
                        sample_rate: *sample_rate,
                        bits: 32,
                        frames: *frames,
                        status: TakeStatus::Complete,
                        anchors: Vec::new(),
                        marks: Vec::new(),
                        room_tone: None,
                        checkpoint: None,
                        discarded: false,
                    });
                    id
                }
            };
            let (from, to, start) = (*from, *to, *start);
            timeline::apply_edit(m, section, &if soften { Edit::Soften { from, to, take: id, start } } else { Edit::Rebuild { from, to, take: id, start } })?;
        }
        Op::Suggest { section, edit_revision, found, by, at } => proof::suggest(m, section, *edit_revision, found, by, at)?,
        Op::AcceptSuggestion { pickup, by, at } => proof::accept(m, pickup, by, at)?,
        Op::RepairSuggestion { pickup, repair, by, at } => {
            let p = m.pickup(pickup).ok_or_else(|| format!("there is no pickup {pickup}"))?;
            if p.suggested.is_none() || p.status != PickupStatus::Open {
                return err("only an open suggestion is repaired this way; a pickup's fix is recorded and placed");
            }
            let section = p.section.clone();
            let from = match repair.as_ref() {
                Op::Edit { section: s, edit: Edit::TurnDown { from, .. } | Edit::Delete { from, .. } } if *s == section => *from,
                Op::Rebuild { section: s, from, .. } | Op::Soften { section: s, from, .. } if *s == section => *from,
                _ => return err("a suggestion's repair is a turn-down, a rebuild, a softening or a shortened pause in its own chapter"),
            };
            apply_inner(m, repair)?;
            proof::repaired(m, pickup, from, by, at)?;
        }
    }
    Ok(())
}

fn take_mut<'a>(m: &'a mut Manifest, id: &str) -> Result<&'a mut Take, String> {
    m.takes.iter_mut().find(|t| t.id == id).ok_or_else(|| format!("there is no take {id}"))
}

fn check_target(m: &Manifest, t: &NoteTarget) -> Result<(), String> {
    match t {
        NoteTarget::Book => Ok(()),
        NoteTarget::Section(id) => m.section(id).map(|_| ()).ok_or_else(|| "that section is not in the outline".into()),
        NoteTarget::Block(id) => {
            if m.sections.iter().any(|s| s.blocks.contains(id)) {
                Ok(())
            } else {
                err("that passage is not in the book")
            }
        }
    }
}

/// A name in the characters ACX accepts for files: letters A to Z, digits, spaces, hyphens and underscores. Common
/// accented letters become their plain form; anything else is left out.
pub fn safe_file_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let mapped: &str = match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => {
                out.push(c);
                continue;
            }
            ' ' | '\t' | '.' | ',' | ':' | ';' | '/' | '\\' => " ",
            '&' => " and ",
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => "a",
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' => "A",
            'è' | 'é' | 'ê' | 'ë' | 'ē' => "e",
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' => "E",
            'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' => "I",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => "o",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' => "O",
            'ù' | 'ú' | 'û' | 'ü' | 'ū' => "u",
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' => "U",
            'ç' => "c",
            'Ç' => "C",
            'ñ' => "n",
            'Ñ' => "N",
            'ß' => "ss",
            'æ' => "ae",
            'Æ' => "AE",
            'œ' => "oe",
            'Œ' => "OE",
            'ý' | 'ÿ' => "y",
            '\u{2013}' | '\u{2014}' => "-",
            _ => "",
        };
        out.push_str(mapped);
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(80).collect::<String>().trim().to_string()
}

/// Gives every section whose file name a person has not set a name from its place and heading: "03 Chapter Two".
pub fn refresh_file_names(m: &mut Manifest) {
    let width = m.sections.len().to_string().len().max(2);
    for (i, s) in m.sections.iter_mut().enumerate() {
        if s.file_name_set {
            continue;
        }
        let heading = safe_file_name(&s.spoken_heading);
        let n = format!("{:0width$}", i + 1);
        s.file_name = if heading.is_empty() { n } else { format!("{n} {heading}") };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Manifest {
        let mut m = Manifest::new("p-test".into(), "The Lamplighter's Ledger", "2026-11-27T00:00:00Z");
        for (h, blocks) in [("Prologue", vec!["b-1", "b-2"]), ("Chapter One", vec!["b-3", "b-4", "b-5"]), ("Chapter Two", vec!["b-6"])] {
            let id = m.new_id("s");
            m.sections.push(Section {
                id,
                role: SectionRole::Chapter,
                spoken_heading: h.into(),
                retail_title: h.into(),
                file_name: String::new(),
                file_name_set: false,
                blocks: blocks.into_iter().map(String::from).collect(),
            });
        }
        refresh_file_names(&mut m);
        m
    }

    #[test]
    fn file_names_follow_order_and_keep_to_acx_characters() {
        let mut m = book();
        assert_eq!(m.sections[1].file_name, "02 Chapter One");
        apply(&mut m, &Op::MoveSection { section: "s-3".into(), to: 0 }).unwrap();
        assert_eq!(m.sections[0].file_name, "01 Chapter Two");
        apply(&mut m, &Op::Rename { section: "s-3".into(), spoken_heading: Some("Café & Crème: Ægir's Ñight".into()), retail_title: None, file_name: None }).unwrap();
        assert_eq!(m.sections[0].spoken_heading, "Café & Crème: Ægir's Ñight", "the spoken heading keeps its Unicode");
        assert_eq!(m.sections[0].retail_title, "Café & Crème: Ægir's Ñight", "the retail title follows until set");
        assert_eq!(m.sections[0].file_name, "01 Cafe and Creme AEgirs Night");
        apply(&mut m, &Op::Rename { section: "s-3".into(), spoken_heading: None, retail_title: Some("Two".into()), file_name: Some("Bonus".into()) }).unwrap();
        apply(&mut m, &Op::MoveSection { section: "s-3".into(), to: 2 }).unwrap();
        assert_eq!(m.sections[2].file_name, "Bonus", "a name a person set stays");
        assert_eq!(m.sections[2].retail_title, "Two");
    }

    #[test]
    fn split_and_merge_keep_every_passage_and_its_id() {
        let mut m = book();
        apply(&mut m, &Op::SplitSection { section: "s-2".into(), at_block: "b-4".into(), spoken_heading: "Chapter One, continued".into() }).unwrap();
        assert_eq!(m.sections.len(), 4);
        assert_eq!(m.sections[1].blocks, vec!["b-3"]);
        assert_eq!(m.sections[2].blocks, vec!["b-4", "b-5"]);
        assert_eq!(m.sections[2].id, "s-4", "a new id, never a reused one");
        assert_eq!((m.sections[0].id.as_str(), m.sections[3].id.as_str()), ("s-1", "s-3"), "other sections keep their ids");
        apply(&mut m, &Op::MergeWithNext { section: "s-2".into() }).unwrap();
        assert_eq!(m.sections[1].blocks, vec!["b-3", "b-4", "b-5"]);
        assert!(apply(&mut m, &Op::SplitSection { section: "s-2".into(), at_block: "b-3".into(), spoken_heading: "x".into() }).is_err());
        assert!(apply(&mut m, &Op::RemoveEmptySection { section: "s-2".into() }).is_err(), "text is never removed with a section");
        let before = m.clone();
        assert!(apply(&mut m, &Op::MoveSection { section: "s-9".into(), to: 0 }).is_err());
        assert_eq!(m, before, "a failed operation changes nothing");
    }

    #[test]
    fn notes_and_reading_position() {
        let mut m = book();
        apply(&mut m, &Op::AddNote {
            kind: NoteKind::Pronunciation { word: "Achterberg".into(), respelling: "AHKH-ter-berg".into() },
            applies_to: NoteTarget::Book,
            text: "ch as in loch".into(),
            reference: None,
            link: None,
        })
        .unwrap();
        apply(&mut m, &Op::AddNote { kind: NoteKind::Viewpoint, applies_to: NoteTarget::Section("s-3".into()), text: "Marisol".into(), reference: None, link: None }).unwrap();
        assert!(apply(&mut m, &Op::AddNote { kind: NoteKind::General, applies_to: NoteTarget::Block("b-99".into()), text: "x".into(), reference: None, link: None }).is_err());
        apply(&mut m, &Op::SetReading { position: ReadingPosition { section: "s-3".into(), block: "b-6".into(), offset: 12 } }).unwrap();
        apply(&mut m, &Op::MergeWithNext { section: "s-2".into() }).unwrap();
        assert_eq!(m.notes[1].applies_to, NoteTarget::Section("s-2".into()), "a note follows its section into a merge");
        assert_eq!(m.reading.as_ref().unwrap().section, "s-2", "so does the reading position");
    }
}
