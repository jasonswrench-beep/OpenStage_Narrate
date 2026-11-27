# Phase 03 evidence: book projects and manuscripts

## Stage 1, the engine (2026-11-27)

Everything here runs without a window and is tested. The window (the reading workspace, the import preview to
correct, outline and notes) is stage 2.

| Task | State | Evidence |
|---|---|---|
| 3.01 Project format | **Done, tested** | [project-format.md](project-format.md); schema 1, relative paths, ids from one counter never reused, one timebase, media kept apart |
| 3.02 Safe save and reopen | **Done, tested** | Journal-first changes, atomic manifest, replay after a crash (a half-written journal line left out and reported), a leftover temporary manifest handled, one writer at a time, missing media reported, a copied project opening elsewhere without changing the original (`store.rs` tests) |
| 3.03 Plain text and Markdown | **Engine done**; presenting the preview in the window is stage 2 | Paragraphs, headings by their words in text, Markdown structure and flags, Windows-1252 read rather than refused |
| 3.04 Word and EPUB | **Engine done**; correcting in the window is stage 2 | Styles by name or outline level; tracked changes read as accepted and flagged; footnotes, comments, pictures, tables, lists, text boxes flagged; EPUB spine order, titles from the navigation document, footnote bodies left out and noted. The preview can be split, merged, renamed and given roles without touching the source (test compares the file's bytes) |
| 3.05 Outline | **Done, tested** | Add, split, merge, rename, reorder, roles; spoken heading, retail title and file name kept apart; untouched sections keep their ids; a failed operation changes nothing |
| 3.06 Reading workspace | **Not started** (stage 2) | The reading position is stored and restored by the engine |
| 3.07 Performance notes | **Model done**; showing them is stage 2 | Pronunciation, character, viewpoint and general notes on the book, a section or a passage, with an optional reference clip and link; kept out of the spoken text |
| 3.08 Recording revisions | **Done, tested** | Locking; a revised manuscript matched so unchanged and changed passages keep their ids; changes, additions and removals reported; notes on removed passages kept and reported; the locked revision never changes |
| 3.09 Fixtures | **Done, tested** | The benchmark in Word, EPUB and Markdown gives the same spoken text and chapters; an awkward Word chapter; a 300-page manuscript (about 90,000 words, 30 chapters) imported and saved in 22 ms and reopened in 2 ms; a moved project; Unicode headings ("Chapter Seven: Ægir's Café — 第七章") kept exactly, with an ACX-safe file name |

## The gate, at engine level

> Use the benchmark manuscript to create and approve an ordered two-chapter project. Restart, reopen in another
> folder, and recover the same outline, notes, and reading position.

`tests/manuscripts.rs`, `gate_create_approve_restart_and_reopen_elsewhere`: the benchmark Word file is imported (title,
prologue and two chapters found), opening credits added, the revision locked, a pronunciation note and a viewpoint
note added, the reading position set; the project is closed, copied to another folder and reopened. Outline, notes,
reading position and locked revision are identical; the copy of the manuscript inside the project is byte-for-byte
the original; the original file was only read. **The gate in the window** (a person doing this) waits for stage 2.

## Found on the way

Comparing the three formats of the benchmark caught a real fault: the EPUB title was cut at its apostrophe, because
the title arrived in pieces around the character reference and only the first piece was kept. Fixed; the comparison
test guards it.
