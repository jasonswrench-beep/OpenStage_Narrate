# The book project (checklist 3.01 and 3.02)

A project is one folder. Copy it anywhere, to another computer if you like, and it opens as it is: every path inside
it is relative to the folder.

```
My Book/
  project.json          the manifest (below)
  project.journal       changes made since the last save, one per line
  .lock                 held while the project is open (one writer at a time)
  manuscript/rev-0001/  the manuscript as imported (source.docx, .epub, .md or .txt, byte for byte) and blocks.json
  manuscript/rev-0002/  a revised manuscript, if one was imported
  takes/  roomtone/  references/  edits/  masters/  exports/  reports/
```

## The manifest

`project.json`, written as JSON. `format` is `"openstage-narrate-project"` and `schema` is `2` (1 was phase 03; 2 adds
`takes`, and a schema 1 project is upgraded when it is opened); a program refuses a schema newer than it knows rather
than misreading it. The engine's types are in `core/src/project/model.rs`.

| Field | What it holds |
|---|---|
| `id`, `title`, `author`, `narrator` | The project and the book |
| `created`, `modified` | UTC times |
| `generation` | Goes up by one at each save; the journal records which generation each change applies to |
| `next_id` | The counter every new id is drawn from |
| `timebase.sample_rate` | The project timeline's rate (44,100 Hz). Media keep their own rates and sample positions |
| `revisions` | Each imported manuscript: its number, when, the source copy (path, original name, kind, SHA-256, size), its blocks file, and whether it is **locked** |
| `current_revision` | The revision being read and edited |
| `recording_revision` | The locked revision recordings are made against |
| `sections` | The outline, in listening order: id, role, spoken heading, retail title, file name (and whether a person set it), and the section's block ids |
| `notes` | Performance notes: pronunciation (word and respelling), character, viewpoint or general; what they apply to (the book, a section or a passage); text; an optional reference clip and link |
| `reading` | Where the reader was: section, block and character offset |
| `takes` | Every recording, in the order made ([takes](#takes)) |
| `media` | References, masters, exports and reports, by relative path |

### Ids

`s-12` (section), `b-340` (block, that is, a passage), `n-7` (note), `rev-2` (revision), `m-5` (media), `t-41`
(take). All come from
the one counter `next_id`, which only goes up, so an id is never reused, even after something is deleted.

A block keeps its id from one manuscript revision to the next while it is the same passage, so takes, notes and
pickups attached to it stay attached ([revision matching](#revised-manuscripts)).

### Names

Each section has three names, kept apart:

- the **spoken heading**, what the narrator says, exactly as written, in any script;
- the **retail title**, what the shop shows, which follows the spoken heading until it is set on its own;
- the **file name** for delivery, in the characters ACX accepts ("03 Chapter Two"). It follows the section's place and
  heading until a person sets it; accented letters become plain ones and other characters are left out.

### Takes

A take is one recording, kept in `takes/t-41.wav` (room tone in `roomtone/`). Its file is never changed once it is
finished; edits (phase 05) are operations over it. Each take records:

| Field | What it holds |
|---|---|
| `kind` | `reading` or `room_tone` |
| `section`, `revision` | The section read and the locked revision it was read against |
| `file`, `started` | The WAV, by relative path, and when recording started (UTC) |
| `device` | The host and input name, the device's own rate, channel count and sample format, and the channel kept |
| `sample_rate`, `bits`, `frames` | What was written: one channel, the device's rate, 16 or 24 bits; its length in frames |
| `status` | `recording` (still open), `complete`, `interrupted` (with the reason: the device was lost, the disk filled) or `recovered` (with the recovered copy's path and how far the header had reached) |
| `anchors` | Where each passage starts in the take: block id and frame. One per passage per take |
| `marks` | Places in the take: an `issue` the narrator marked, an `overrun` where audio was lost because the computer fell behind, a `pause` |
| `room_tone` | For room tone: microphone, gain notes, position, and whether it was approved |
| `checkpoint` | For the representative excerpt (checklist 4.09): review status and notes. Not the retail sample |
| `discarded` | Set aside by the narrator; the file is kept |

Positions in a take are frames in its file, counted by the recorder as it hands them to the writer, so the frame
noted when a key is pressed is the frame in the file.

A take is entered (status `recording`) and saved before recording starts. If the program stops while recording, the
next open finds it, recovers its audio into `takes/t-41-recovered.wav` (the original is left as it was) and reports it;
anchors and marks placed before the stop were journaled and are kept. Opening reports take files that are missing.

## Saving safely

- Every change is an operation (`core/src/project/ops.rs`). It is checked, written to the journal and stored to disk,
  and only then applied.
- Saving writes `project.json.tmp`, stores it to disk, and renames it over `project.json`: the manifest on disk is
  always a complete one. Then the journal is emptied.
- Opening replays the journal's changes for the manifest's generation. A last line cut short by a crash is left out
  and reported; a leftover `project.json.tmp` from an interrupted save is removed (the manifest is the complete one).
- `.lock` is held open without sharing while the project is open, so a second window cannot open it for writing.
  Windows releases it if the program dies.
- Files the manifest names but the folder lacks are reported as missing; nothing is changed to hide that.

## Importing a manuscript

1. **Preview** (`import::preview`): the file is read, never changed, and turned into blocks: headings, paragraphs,
   scene breaks and tables. Sections are proposed where top-level headings are, with any text before the first
   heading as front matter. Things to look at are flagged: tracked changes (read as accepted), footnotes and comments,
   tables, pictures, list items, text whose reading order is uncertain (text boxes, sidebars), and headings added from
   an EPUB's table of contents.
2. **Correct** the proposal: split, merge, rename, change a role.
3. **Commit**: the file is copied into the project byte for byte, the blocks are written, and the revision is added.

| Source | How structure is found |
|---|---|
| Plain text | Paragraphs at blank lines (or one per line); headings by their words (Chapter, Prologue, Part ...) |
| Markdown | `#` and underlined headings; rules as scene breaks; emphasis and link markup removed from the spoken text |
| Word | Paragraph styles by name (Title, Heading 1 ...) or outline level, whatever the document's language |
| EPUB | The spine is the reading order; each chapter document is a section, titled from the navigation document |

## Revised manuscripts

A new revision is matched to the current one: identical passages first (in order, using passages that occur once
on each side as anchors), then, between them, passages that share at least half their words are the same passage,
changed. Unchanged and changed passages keep their ids; the rest are added or removed. The import reports each change
and each removal. Notes on a removed passage are kept and reported. A locked revision never changes, so the text a
chapter was recorded against is always there.
