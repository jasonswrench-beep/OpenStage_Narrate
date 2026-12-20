# The book project (checklist 3.01 and 3.02)

A project is one folder. Copy it anywhere, to another computer if you like, and it opens as it is: every path inside
it is relative to the folder.

A project that came from somewhere else is checked like any file that is opened. A manifest that names a file outside
the folder (a drive, a leading slash, `..` or `:` in a path), gives a section a file name with anything but letters,
digits, spaces, hyphens and underscores, or gives a pickup such an id is refused, and nothing in it is read or written.
The same check runs on every change.

```
My Book/
  project.json          the manifest (below)
  project.journal       changes made since the last save, one per line
  .lock                 held while the project is open (one writer at a time)
  manuscript/rev-0001/  the manuscript as imported (source.docx, .epub, .md or .txt, byte for byte) and blocks.json
  manuscript/rev-0002/  a revised manuscript, if one was imported
  takes/  roomtone/  repairs/  references/  edits/  masters/  exports/  reports/
```

## The manifest

`project.json`, written as JSON. `format` is `"openstage-narrate-project"` and `schema` is `10` (1 was phase 03; 2 adds
`takes`; 3 adds `timelines` and resolved marks; 4 adds `pickups`, `signoffs` and `review`; 5 adds `masters`; 6 adds
`copyright`; 7 adds a preset's `noise_reduction` and `expander` and a master's `room_tone` and `voice_change_db`; 8 adds
a preset's `remove_hum` and a master's `hum_removed_hz`; 9 adds a preset's `eq` and a segment's `tone_match`; 10 adds a pickup's `suggested`; an older
project is upgraded
when it is opened); a program refuses a
schema newer than it knows rather than misreading it. The engine's types are in `core/src/project/model.rs`.

| Field | What it holds |
|---|---|
| `id`, `title`, `author`, `narrator` | The project and the book |
| `copyright` | The book's copyright line as it is said in the closing credits; empty when there is none |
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
finished; edits (phase 05) are operations over it. A repair take (7b.03) is not recorded: it is a very short span the
editor rebuilt from the audio either side, written once into `repairs/` (32-bit float, one channel: the audio heard
before the span, the rebuilt span, the audio heard after it) and entered with the edit that uses it, by the `rebuild`
operation. Its name carries the section, the span and a hash of its audio, so the same rebuild is one file. A file
in `repairs/` that no take names was tried and not kept, and can be deleted. Each take records:

| Field | What it holds |
|---|---|
| `kind` | `reading`, `room_tone` or `repair` |
| `section`, `revision` | The section read and the locked revision it was read against |
| `file`, `started` | The WAV, by relative path, and when recording started (UTC) |
| `device` | The host and input name, the device's own rate, channel count and sample format, and the channel kept |
| `sample_rate`, `bits`, `frames` | What was written: one channel, the device's rate, 16 or 24 bits; its length in frames |
| `status` | `recording` (still open), `complete`, `interrupted` (with the reason: the device was lost, the disk filled) or `recovered` (with the recovered copy's path and how far the header had reached) |
| `anchors` | Where each passage starts in the take: block id and frame. One per passage per take |
| `marks` | Places in the take: an `issue` the narrator marked, an `overrun` where audio was lost because the computer fell behind, a `pause`; an issue can be marked `resolved` |
| `room_tone` | For room tone: microphone, gain notes, position, and whether it was approved |
| `checkpoint` | For the representative excerpt (checklist 4.09): review status and notes. Not the retail sample |
| `discarded` | Set aside by the narrator; the file is kept |

Positions in a take are frames in its file, counted by the recorder as it hands them to the writer, so the frame
noted when a key is pressed is the frame in the file.

A take is entered (status `recording`) and saved before recording starts. If the program stops while recording, the
next open finds it, recovers its audio into `takes/t-41-recovered.wav` (the original is left as it was) and reports it;
anchors and marks placed before the stop were journaled and are kept. Opening reports take files that are missing.

### Timelines (phase 05)

A section's edited audio is a timeline in `timelines`, one per section, made from its takes. It never holds audio:
it is a list of segments, each a stretch of one take, or silence, played end to end (a segment's place is the sum of
the lengths before it). The takes are never changed, so the earlier reading is always there to go back to.

| Field | What it holds |
|---|---|
| `section`, `sample_rate` | The section, and the rate of every take in it (the takes' own; mastering converts) |
| `ripple` | On: removing audio closes the gap and a longer replacement moves what follows. Off: nothing after an edit moves; shorter audio leaves silence, longer is refused |
| `segments` | Each with an `id` (`g-…`), its `source` (`take` with the take id and its first frame, or `silence`), `len` in frames, and if set `gain_db`, `fade_in`, `fade_out` (frames, to and from silence), `crossfade` (frames, at the join before it) and `tone_match` (below) |
| `revision` | Goes up by one with every edit, undo and redo: the edit revision notes and pickups refer to |
| `undo`, `redo` | Each edit as the segments it replaced and the ones it put there (`at`, `before`, `after`) with a label, so undo and redo are exact and survive reopening. Up to 500 per section |

A crossfade is centred on its join and made from the audio just past each side's edge, so it never changes the
chapter's length or any position; it is shortened to what audio there is. Equal-power, except between two stretches of
the same take (a gain change), which use straight lines. A new join gets 5 ms unless the edit says otherwise.

Every edit is an operation in the journal (`create_timeline`, `edit` with one of `split`, `delete`, `trim`, `move`,
`gain`, `fades`, `crossfade`, `insert`, `replace`, `punch_in`, `room_tone`, `insert_room_tone`, `turn_down`,
`match`, `undo_rebuild`; `undo`, `redo`, `set_ripple`, `resolve_mark`; and `rebuild` and `soften`, each of which enters a repair
take with its edit), applied from the manifest alone, so replaying gives the same segments and ids. `undo_rebuild`
(7b.04) takes back one rebuild or softening, named by its repair segment, wherever it sits in the history: the pieces
it replaced come back at the same place, with any gain change made over it since, and every later edit stays.

`undo_rebuild` also takes back a turn-down (7b.06, lowering a breath), which needs no file of its own: the pieces the
turn-down lowered (where it crossed a join between pieces, every one of them still there together) come back as they
were, as one edit. The editor tells which pieces a turn-down lowered, and by how much, from the edit history.

A `match` edit (7b.08) sets, or with `tone` null takes back, a pickup's match over `from` to `to`: each piece there
gets a `tone_match` (the `pickup` id, a `gain_db` of at most ±15 dB added to the piece's own gain, and `eq`, up to five
bands as a preset's), and the range's edges become joins with a crossfade. The pieces keep their take, so the pickup is
still found in the chapter. The renderer runs the bands from a fixed point 0.1 s before each piece's audio, so a frame
sounds the same however the chapter is played or rendered. What a match is set to is suggested by the editor from the
speech in up to 8 s either side of the pickup; the manifest keeps only what was kept.

A softened plosive (7b.05) is a repair take too, written into `repairs/` with `-soft-` in its name and entered with
the device name "A plosive softened": the audio heard around the plosive, with only the low band (below 150 Hz) of
the plosive's burst turned down. Its `soften` edit uses at most 250 ms of it.

Passages are found in the edited audio from the takes' anchors: the newest take whose anchor is still heard wins (so a
pickup's own anchor takes over from the reading it replaced). A passage whose linked audio was cut or replaced, or is
heard twice, is flagged for a person, with an estimate where there is one. `edits/peaks/` caches each take's waveform
peaks and `edits/spectro/` each take's spectrogram (7b.02: 96 mel-spaced bands every 512 frames, and the loudest of
every 16 of those for whole-chapter views); both are worked out again if missing or damaged, and can be deleted.

### Pickups and signoffs (phase 06)

A pickup (`pickups`, ids `k-…`) is a problem heard by a listener, tied to the text and the recording so it stays found
through edits:

| Field | What it holds |
|---|---|
| `section`, `block`, `text_revision` | The chapter, the passage (stable id) and the manuscript revision its words come from |
| `heard`, `span` | The take and frame where it was heard (which never move), and its length in frames |
| `logged_position`, `logged_revision` | Its time in the chapter when logged, and the chapter's edit revision then |
| `kind` | `misread`, `omission`, `addition`, `repetition`, `mispronunciation`, `noise`, `pacing`, `performance`, `edit`, `other` |
| `replacement`, `context_before`, `context_after`, `note` | The exact words to read, the script's words around them, anything else |
| `status`, `resolution` | `open`, `recorded`, `placed`, `verified`, `accepted` (kept as read: an agreed deviation) or `dismissed`; the reason for the last two |
| `take`, `placed`, `verified` | The take the fix was recorded in; the take and frame where the fix is heard once placed; what was heard at its place when verified |
| `clip` | Whether the pickup packet includes a playable clip around it |
| `history` | Every step (logged, recorded, placed, verified, accepted...) with when, who, and the chapter's edit revision |
| `suggested` | Only for a pickup the scan for issues suggested (7b.09): its `issue` (`click`, `plosive`, `loud_breath`, `noise_spike`, `clipping`, `long_pause`, `abrupt_cut`), whether it has been `reviewed`, and once repaired the `pieces` (segment ids) the repair put in the edit |

Its place in the chapter now is worked out when asked: where its fix is heard, else where the audio it was logged
against is heard, else where its passage starts. A placed or verified pickup whose fix is no longer heard (an undo), or
whose audio changed after it was verified, asks for attention. Placing a pickup and its edit are one operation
(`place_pickup`).

The scan for issues (7b.09) sends what it finds with one operation, `suggest` (the section, the edit revision scanned,
and each finding's issue, place and words), refused if the chapter was edited since. Each becomes an open pickup with
`suggested` set and not reviewed: review required. A finding is left out when a suggestion of the same issue already
exists for the same recording (take and frames, within 50 ms) or at the same place now, whatever its status, so a
dismissed one is not suggested again. `accept_suggestion` marks one reviewed and leaves it open, to be fixed.
`repair_suggestion` carries the repair (an `edit` turn-down or deletion, a `rebuild` or a `soften`) and applies it in
the same journal line as marking the pickup placed; while none of its `pieces` is in the edit (an undo, or the repair
taken back on its own), the pickup asks for attention. Dismissing or accepting as read marks it reviewed.

`signoffs` keeps every signoff, oldest first, never changed: the section (none for the whole book), who and in what
role, when, approved or not, notes, each section's edit revision then, the pickups still unresolved, and the accepted
deviations. A signoff no longer stands once a section it covers is edited, a pickup is logged or reopened there, or a
deviation is accepted; it says which. `review` is the proof-listener's section, place and speed.

Operations: `add_pickup`, `edit_pickup`, `set_pickup_status`, `pickup_recorded`, `place_pickup`, `sign_off`,
`set_review_place`.

### Masters (phase 07)

`masters` keeps every chapter master, oldest first. A master is a section's edit rendered by the one renderer to a
new 24-bit mono WAV in `masters/`, named for the section's delivery name and edit revision (`01 Chapter One r12.wav`;
a number is added if a file of that name is already there, so nothing is written over). Each records its `id`
(`ma-N`), `section`, `file`, the `edit_revision` and `text_revision` (the locked recording revision) it came from,
`preset` (none for the unprocessed performance), `source` (the takes' formats in words), `sample_rate`, `frames`,
`sha256` and `rendered_at`; the file is also listed in `media` as a master. The newest master of a section is current
while the edit revision and preset still match, and stale after an edit. Takes and edits are kept, so a chapter can
be corrected and mastered again; an older master's file is never changed.

`presets` holds mastering presets by name, each with the narrator and setup it was made for and its stages, which
run in this order: `remove_hum` (true or left out; checklist 7b.07), `high_pass_hz`, `noise_reduction` (`reduction_db`, the most any frequency is turned down; checklist
7b.01), `expander` (`above_room_tone_db`, `ratio`, `range_db`, `release_ms`), `eq` (up to five bands, each a `shape`,
`low_shelf`, `peak` or `high_shelf`, with `hz`, `gain_db` from −15 to +15 and, for a peak, its width `q` from 0.3 to
10; checklist 7b.08; a band at 0 dB is not run, and none is left out), `compressor` (threshold, ratio, attack, release, make-up), `de_esser` (frequency,
threshold, largest reduction; wideband), `gain_db`, and `limiter` (ceiling, release, lookahead; no sample passes the
ceiling). A stage left out is not used. `mastering` holds the book's preset (none: unprocessed) and each section's
override (`book`, `unprocessed`, or `named` with a preset's name). A master records the preset's settings as they were
when it was made, so changing a preset makes masters made with it stale; the unprocessed performance is always one
choice away, because a master is rendered from the untouched edit.

The noise reduction and expander are set from room tone: the newest approved room-tone take at the chapter's rate that
is not set aside, as it sounds after the high-pass. A master made with them records that take as `room_tone` and how
much the noise reduction turned the voice itself down as `voice_change_db` (the change in level of the frames well
above the noise). Approving a newer room tone makes the master stale. With no approved room tone those two stages do
not run, and `room_tone` is left out.

Hum removal (7b.07) is set from the same room tone, as recorded (before the high-pass). Mains hum is looked for at 50
and 60 Hz and their harmonics up to the 20th; where it is found, a narrow notch (4 Hz wide) goes at each line found and
nowhere else, and the master records those frequencies, low to high, as `hum_removed_hz`. With no hum found there is no
notch, the audio passes through unchanged, and `hum_removed_hz` is left out; with no approved room tone it does not
run.

`mastering.trims` holds each section's level trim in dB (checklist 7.03), added to the preset's gain; the program
suggests it from the chapter as it would be mastered, but the person sets it. A master records its `trim_db` and
`measured`: the written file's own RMS level, sample peak and room-tone level (none when no clear room tone was found).
A changed trim makes the master stale.

Operations: `add_master`, recorded only after the file is written and read back whole; `save_preset` (adds, or
replaces by name), `remove_preset` (refused while chosen), `choose_preset`, `set_trim`.

### The package (phase 07)

`splits` holds a long section's delivery split points (checklist 7.05): the section, the edit revision they were set
against, and each point's frame in the edit (which the master lines up with) and the continuation heading the narrator
says at the start of the part that begins there. The master is never cut; the parts are named `<file name> part 1`,
`part 2` and so on, so they sort in order. After an edit the points need setting again.

`asset_confirmations` holds what a person confirmed about the package (checklist 7.04), newest last: `credits`,
`cover`, `file_names`, `sample_content`, `continuation_headings`, each with who, when, and a fingerprint of what it
covered (the book's title, author and narrator; the credits' masters; the file names, titles and splits; the sample's
master; the split sections' masters). A confirmation stands only while its fingerprint still matches.

Operations: `set_split` (none removes it; each later part needs a heading), `confirm_asset`.

### Exports (phase 07)

Not in `project.json`: each delivery describes itself. A package is encoded into `exports/staging/` (with
`done.json`, the files finished so far, their job fingerprints and checksums, so an interrupted run can be retried),
checked there, given `manifest.json`, and then renamed whole into `exports/delivery/NNN <time>` (with ` incomplete`
added, and an `INCOMPLETE.txt` beside the files, when something still waits on a person). A package with a machine
failure stays in staging. Earlier deliveries are never changed.

`manifest.json` (`format` `openstage-narrate-delivery`, `version` 1): the project id, title, author and narrator,
the copyright line (left out when there is none), when it was made, the program, profile and measurement versions, the MP3 settings and LAME's version; for every file,
its name, role, section, title, the master (id, file, SHA-256) and the stretch of it, the edit and text revision,
preset name and trim, length, size, SHA-256, its job fingerprint (file name, master checksum, stretch, settings and
encoder version), and the delivery it was copied from when it was unchanged; the checker's verdict, `complete`, why
not (`incomplete`), and the listening checks people settled (`settled`).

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
