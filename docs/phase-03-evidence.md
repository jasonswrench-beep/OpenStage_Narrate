# Phase 03 evidence: book projects and manuscripts

## Stage 1, the engine (2026-11-27)

Everything in stage 1 runs without a window and is tested. Stage 2 (below) is the window.

| Task | State | Evidence |
|---|---|---|
| 3.01 Project format | **Done, tested** | [project-format.md](project-format.md); schema 1, relative paths, ids from one counter never reused, one timebase, media kept apart |
| 3.02 Safe save and reopen | **Done, tested** | Journal-first changes, atomic manifest, replay after a crash (a half-written journal line left out and reported), a leftover temporary manifest handled, one writer at a time, missing media reported, a copied project opening elsewhere without changing the original (`store.rs` tests) |
| 3.03 Plain text and Markdown | **Done** (engine and window) | Paragraphs, headings by their words in text, Markdown structure and flags, Windows-1252 read rather than refused |
| 3.04 Word and EPUB | **Done** (engine and window) | Styles by name or outline level; tracked changes read as accepted and flagged; footnotes, comments, pictures, tables, lists, text boxes flagged; EPUB spine order, titles from the navigation document, footnote bodies left out and noted. The preview can be split, merged, renamed and given roles without touching the source (test compares the file's bytes) |
| 3.05 Outline | **Done, tested** | Add, split, merge, rename, reorder, roles; spoken heading, retail title and file name kept apart; untouched sections keep their ids; a failed operation changes nothing |
| 3.06 Reading workspace | **Done** (window) | See stage 2 below |
| 3.07 Performance notes | **Done** (engine and window) | Pronunciation, character, viewpoint and general notes on the book, a section or a passage, with an optional reference clip and link; kept out of the spoken text |
| 3.08 Recording revisions | **Done, tested** | Locking; a revised manuscript matched so unchanged and changed passages keep their ids; changes, additions and removals reported; notes on removed passages kept and reported; the locked revision never changes |
| 3.09 Fixtures | **Done, tested** | The benchmark in Word, EPUB and Markdown gives the same spoken text and chapters; an awkward Word chapter; a 300-page manuscript (about 90,000 words, 30 chapters) imported and saved in 22 ms and reopened in 2 ms; a moved project; Unicode headings ("Chapter Seven: Ægir's Café — 第七章") kept exactly, with an ACX-safe file name |

## The gate, at engine level

> Use the benchmark manuscript to create and approve an ordered two-chapter project. Restart, reopen in another
> folder, and recover the same outline, notes, and reading position.

`tests/manuscripts.rs`, `gate_create_approve_restart_and_reopen_elsewhere`: the benchmark Word file is imported (title,
prologue and two chapters found), opening credits added, the revision locked, a pronunciation note and a viewpoint
note added, the reading position set; the project is closed, copied to another folder and reopened. Outline, notes,
reading position and locked revision are identical; the copy of the manuscript inside the project is byte-for-byte
the original; the original file was only read. The same gate in the window is in stage 2 below.

## Found on the way

Comparing the three formats of the benchmark caught a real fault: the EPUB title was cut at its apostrophe, because
the title arrived in pieces around the character reference and only the first piece was kept. Fixed; the comparison
test guards it.

## Stage 2, the window (2026-11-27)

The window has two tabs: **Book** (this phase) and **Check files** (the checker, unchanged). On the Book tab:

- **Start**: make a project (a folder of its own, named after the title, where the person chooses), open one, or pick
  one of the last six from the list.
- **Import preview** (3.03, 3.04): the title found, notices (including that the title page is not read as part of a
  section), the sections with their spoken heading and role to change and a merge button, every flagged passage with
  a button to show it, and the text, where a passage is chosen (arrow keys or a click) and a section started there.
  Nothing is saved until Import. A revision shows what changed afterwards (changed, added, removed passages).
- **Reading workspace** (3.06): the outline (with words and an estimate of reading time) and the section tools
  (spoken heading, retail title, file name, role, move, merge, add a section, remove an empty one); the section's text
  with smaller and larger type, line spacing, normal, high-contrast and dark colours, and "This section only"; find in
  the book with results that jump to the passage. Arrow keys move between passages and Page Up and Page Down between
  sections; the passage in focus is the reading position, saved and restored when the project opens again.
- **Notes** (3.07): pronunciation (word and respelling), character, point of view and general notes on the book, the
  section or the passage at the reading position, with a link and a reference clip copied into the project and played
  from it. Notes are asides in another face and colour, introduced in words, never part of the passage text.
- **Recording text** (3.08): lock the current revision; the workspace always says which revision recordings are made
  against; revisions are listed.

### Driven in the window

`tools/dev/drive-book.mjs` runs the phase gate through the page's own buttons, fields and keys on a development build:
make a project, preview the benchmark Word file, correct a heading, import, lock, rename a section, add a
pronunciation note through the form, read with the arrow keys and Page Down, search, change type size and colours,
close, reopen from the recent list, and open a copy in another folder. **All 30 checks pass**, including: the outline,
the renamed section, the lock, the note and the exact passage come back after reopening, in the original folder and
in the copy; a note's reference clip must be one the project holds (a path outside it is refused).

The checker's drive scripts still pass under their tab (12 scenario checks).

### Found on the way

- **The book's title was read as the start of the prologue.** A title page before the first chapter now stays with
  the manuscript but in no section, with a notice; a test on the benchmark guards it.
- **Text size and line spacing never applied in the real window**: the window's content policy refuses inline style
  attributes, which the page used. They are now set through the style object. Only the real window showed this.
- **Saving a section's names fixed the retail title in place**, because every field was sent; now only changed names
  are sent, so the retail title keeps following the spoken heading.
- The checker's buttons showed on the Book tab (a style overrode `hidden`), and the import buttons covered the
  passage list; both fixed.

### Accessibility

The suite's checker on the start screen, the import preview and the workspace (section tools, note form and search
results open): **0 failures**. Three "review" items are the inactive tab's `tabindex="-1"`, which is the ARIA tabs
pattern (arrow keys move between tabs), so they stand. Reading colours measured: normal 14.5:1, high contrast 21:1,
dark 15.8:1, the reading position 13.5:1, notes 13.2:1. Left for a person: a screen reader, keyboard only, high
contrast (TESTING-TODO).

Screenshots: `docs/evidence/phase-03-preview.png`, `phase-03-workspace.png`, `phase-03-workspace-dark.png`.

### The gate

> Use the benchmark manuscript to create and approve an ordered two-chapter project. Restart, reopen in another
> folder, and recover the same outline, notes, and reading position.

Shown in the engine (`tests/manuscripts.rs`) and in the window (`tools/dev/drive-book.mjs`). Not yet done by a person.

## Pacing the text and getting a book ready (2026-12-03)

After the owner's first recording session: the text could only be scrolled by hand while reading, and importing a
Word file did not say what to do next. Both added to 3.06 at the owner's request.

- **Scrolling at a pace (implemented).** `pacing.ts`: Scroll the text, Slower, Faster, in steps of ten from 60 to 300
  words a minute (150 to start; kept between sessions). The speed on screen is the pace times the section's height
  over its words, measured again each second, so larger type scrolls faster for the same pace. In the booth while its
  input is open (key T, changeable like the others; it stays in view), otherwise with the reading controls. Holds while
  the take is paused, stops when the take stops, when another section is shown, at the end of the section, or with
  Escape. Scrolling by hand still works; the pace carries on from there.
- **Getting ready (implemented).** The book's page lists six steps, each done or not from the project itself
  (`readySteps`): import, author and narrator, opening and closing credits, locking the text, room tone, a take of
  each section, with a button for each that is left. "Add the credits to the outline" adds the opening credits first
  and the closing credits last. A credits section shows suggested words from the title, author and narrator
  (`creditsWords`), with ACX's requirement from the profile (`acx.review.credits`). The start screen lists the four
  steps from manuscript to recording, with the formats read (Word .docx, EPUB, Markdown, plain text; a .doc saved as
  .docx first; a PDF not read); the import preview says how to check the sections and roles, and that a book without
  front or back matter is fine. The steps can be hidden and shown again.
- **Verified in a test.** `bookview.test.ts`: the pace's range, storage and speed; each step done from the project
  (a discarded take does not count); the credits' words with gaps for missing details. 32 page tests and the type
  check pass.
- **Checked on a copy of the page in a browser (not the program).** Pacing from `pacing.ts` itself over a 60-passage
  text: 7.66 px/s measured against 7.58 expected at 150 words a minute, nothing moved while held, Escape stopped it,
  and it stopped at the end of the text. The Book tab from `book.ts` with the program's commands stood in for and the
  real outline of the owner's project: the six steps drawn, "Add the credits" giving Opening Credits first and Closing
  Credits last with the step then done and "3 of 5 section(s) have a take", the suggested words shown, and the start
  screen's steps. A first version let a frame count for at most a quarter of a second, which ran at a quarter of the
  pace when frames came slowly; a slow frame now counts in full, up to a second.
- **Not verified:** in the program itself with the booth recording (opening the booth lists the microphones, which
  waits for the owner), keyboard only and a screen reader.
