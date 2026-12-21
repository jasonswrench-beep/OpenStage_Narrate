# OpenStage Narrate

Windows-first, offline audiobook recording and production for a single human narrator, delivering to Audible through
ACX. Part of the OpenStage suite. Apache 2.0.

The build order is `ROADMAP.md` (the OpenStage Narrate Build Checklist, November 2026). Work top to bottom within a
phase; a task is done when its result can be demonstrated or a test passes; a phase is done at its gate. Anything not
on `ROADMAP.md` is agreed with the owner first. The product proposal is `docs/source/OpenStage_Narrate_Product_Proposal.docx`.

## Layout

- `core/`: the engine, `narrate-core` (Rust). Every read, write and measurement of audio, and the checker.
  `intake.rs` (identify a file by its contents, never stop on a bad one), `analysis.rs` (one streaming pass: RMS,
  sample peak, true peak and where it is (a warning only, 7b.10), 10 ms level timeline, audio fingerprint; `MEASUREMENT_VERSION`), `roomtone.rs`
  (noise floor: measured, intermittent or insufficient; digital silence apart), `space.rs` (free disk as recording
  time; whether mastering and the package fit; warnings only), `spacing.rs` (head and tail, a confidence per end,
  boundaries a person sets), `profile.rs` + `profiles/acx.json` (the versioned rules as data),
  `check.rs` (applies file and book rules; package manifest; overrides), `mastering.rs` and `denoise.rs` (the mastering chain; noise
  reduction and expander learned from the approved room tone, 7b.01; hum removal, 7b.07, in `hum.rs`; `drive-noise.mjs` drives it on
  `narrate-project demo-book FOLDER --noisy`), `report.rs` (five statuses, findings, verdict,
  text report). `wav.rs` (tolerant streaming reader, crash-safe writer, `recover`), `mp3.rs` (frame scanner,
  streaming nanomp3 decode and exact seeking), `fixtures.rs` (generated audio with expected values). `src/bin/narrate-check.rs` is the
  command line. `tests/golden.rs` is the Phase 01 gate; `tests/docs.rs` keeps `docs/checks.md` in step with the
  profile (`UPDATE_DOCS=1 cargo test -p narrate-core --test docs` rewrites it).
- `core/src/project/`: book projects (phase 03). `model.rs` (the manifest: sections, blocks, notes, revisions,
  reading position, media; ids from one counter, never reused), `ops.rs` (every change is an `Op`; file names),
  `store.rs` (journal-first changes, atomic save, replay after a crash, the `.lock`, missing files), `import/`
  (`preview` then `commit`: `text.rs` for TXT and Markdown, `docx.rs`, `epub.rs`, `xml.rs`), `revision.rs` (matching a
  revised manuscript so passages keep their ids). `docs/project-format.md` describes the folder and manifest.
  `src/bin/narrate-project.rs` drives it from the command line; `tests/manuscripts.rs` is the phase 03 gate.
- `core/src/record.rs`: the recorder (phase 04), with no audio device in it so it is tested without one:
  `CaptureInput` runs in the device callback (meter, one channel into an rtrb ring, counts the frames it hands over),
  a writer thread owns the take's `SafeWavWriter`, `Recorder` starts, pauses, resumes and stops, `TestSignal` feeds
  it in real time. `core/src/project/takes.rs` enters a take before recording, finishes it, and recovers one a crash
  left open when the project is opened. `narrate-proto record-take` records into a project from a real input;
  `prototype/tests/take_crash.rs` kills it mid-take and checks the recovery. The booth window: `app/src/booth.ts`
  (with `boothview.ts` for its words, levels and keys, tested under Node) and `app/src-tauri/src/booth.rs` (the input
  on a thread of its own, since a cpal stream cannot move between threads; monitoring; takes into the open project;
  locks taken booth first, then book). `tools/dev/drive-booth.mjs` drives it with the test signal and checks recovery
  after the program is killed. Never record from a person's microphone in a test.
- `core/src/project/timeline.rs`: a section's edited audio (phase 05): segments over untouched takes, every edit one
  splice, undo and redo as the segments replaced (in the manifest, so they survive reopening), ripple, room tone,
  punch-in and pickups, and passages and issue marks placed in the edited audio. `core/src/render.rs` is the one
  renderer for listening and the master file, plus pauses, room-tone level and cue bleed; `core/src/peaks.rs` caches
  each take's waveform peaks in `edits/peaks/`, and `core/src/spectro.rs` its spectrogram in `edits/spectro/` (7b.02,
  read from the file a stretch at a time; `drive-spectro.mjs` drives it). `core/src/repair.rs` rebuilds a very short
  span from the audio either side into a repair take in `repairs/` (7b.03, with the turn-down and room-tone repairs:
  tried, heard with and without, then kept as one edit; `drive-repair.mjs` drives it). `core/src/declick.rs` finds
  mouth clicks in a section's edited audio (7b.04: linear-prediction residual, isolated short bursts, consonant onsets
  left alone, each span checked by rebuilding it), each repaired as its own rebuild and taken back on its own with
  `undo_rebuild`; `narrate-project demo-book FOLDER --clicks` puts five in Chapter One and `drive-clicks.mjs` drives
  the editor's list. `core/src/deplosive.rs` finds plosives (7b.05: a short burst of the band below 150 Hz standing
  over the low band either side) and softens each by turning down only that band over the burst, checked with the
  finder, as a repair take entered by `Op::Soften`; taken back with `undo_rebuild` too. `demo-book FOLDER
  --plosives` puts five thumps in Chapter One and `drive-plosives.mjs` drives the editor's list. `core/src/breaths.rs`
  finds breaths (7b.06: unvoiced, over the room, lower than an s, 0.12 to 1 s) and flags one louder than the speech
  around it; each is lowered by an ordinary `turn_down` edit, never cut, and taken back with `undo_rebuild`
  (`timeline::turned_down` says which pieces are lowered). `demo-book FOLDER --breaths` puts five in Chapter One's
  pauses and `drive-breaths.mjs` drives the editor's list. `core/src/hum.rs` finds mains hum (7b.07: 50 or 60 Hz and
  harmonics, lines standing out of a fine spectrum of the approved room tone) and removes it with a narrow notch at
  each line found, none when none is found or the lines together are under `REMOVE_FROM_DB` (−75 dBFS): the first mastering stage, a preset's `remove_hum`, the master's
  `hum_removed_hz`; `demo-book FOLDER --hum` puts a 60 Hz buzz under every take and its room tone, and
  `drive-hum.mjs` drives it in the delivery panel. `core/src/eq.rs` is the equaliser (7b.08: up to five shelf and
  peak bands), a mastering stage after the expander and, per piece, a pickup's match: `core/src/sessions.rs` groups
  takes into recording sessions and compares each session's room tone in a chapter; `core/src/tonematch.rs` suggests
  a level and bands that make a placed pickup's speech sound like the speech around it, kept as `Edit::Match` (the
  pieces keep their take; the renderer applies `tone_match`). `core/tests/matching.rs` tests both; `demo-book
  FOLDER --pickup` places a pickup recorded the next day in Chapter One, and `drive-match.mjs` drives the editor's
  Pickups and sessions group and the preset's equalisation. `core/src/suggest.rs` scans a chapter for issues to
  listen to (7b.09: clicks, plosives and loud breaths from their finders; noises in pauses, clipping, long pauses and
  cuts inside a sound found here) and works out each one's repair; `proof::suggest` sends them to the pickup queue as
  pickups marked review required (`Pickup.suggested`), leaving out any already suggested, dismissed ones included, and
  at most the 20 loudest clicks and 20 strongest plosives a scan (`scan_all` leaves none out);
  `Op::AcceptSuggestion` and `Op::RepairSuggestion` (the repair and the pickup placed in one journal line).
  `core/tests/suggesting.rs` tests it; `demo-book FOLDER --issues` puts one of each in Chapter One, and
  `drive-issues.mjs` drives the proof window's Suggest issues to listen to (`--many`, on `demo-book FOLDER --many`:
  more clicks than a scan suggests). `core/tests/repairs.rs` (7b.11, the
  generated half) tries every repair on a known defect and measures the result against the clean original, with
  the expected results as working values (`REPAIRS_MEASURE=1` prints every measure instead of stopping). `core/examples/sustained_take.rs` records a
  very long take from a generated input and checks every sample (8.02). `core/examples/listening_kit.rs` runs every finder, repair and mastering stage on one real recording and writes
  a listening kit (before and after clips, a report) into `fixtures/private/listening-kit/`.
  `core/tests/editing.rs` is the gate's engine half. The editor window:
  `app/src/editor.ts` (with `editview.ts` for its words, places and keys, tested under Node) and
  `app/src-tauri/src/editor.rs` (the edit in words and numbers, peaks, listening to the edit as it is or tried,
  pauses, room-tone level, pickup bounds, punch and roll with its cue; locks booth, then book, then editor). Edits go
  through `book_apply`. `playback.rs` plays rendered audio (`play_samples`) and shares its progress for lining a
  punch-in up. `tools/dev/drive-editor.mjs` drives it with the test signal and the output silenced.
- `core/src/project/proof.rs`: pickups and signoffs (phase 06): logging a problem against the passage and the take
  frame heard, its place now, recording and placing its fix (`place_pickup` is the edit and the pickup in one
  operation), verification, deviations accepted with a reason, and signoffs that go stale after a change.
  `packet.rs` writes the pickup packet (CSV, readable list, clips). `core/src/stretch.rs` is pitch-preserving faster
  listening (WSOLA). `core/tests/proofing.rs` is checklist 6.07. The proof-listening window: `app/src/proof.ts` (with
  `proofview.ts` for its words, filters and the script's context, tested under Node; keys J K L I 1) and
  `app/src-tauri/src/proof.rs` (the queue with places and attention, signoff states, listening at a speed, the packet
  into a chosen folder). A pickup's fix goes through the editor (`fixPickup` in `editor.ts`): recorded and placed
  against the pickup. `tools/dev/drive-proof.mjs` drives it.
- `prototype/`: Phase 00's command-line prototypes, `narrate-proto`, and `tests/golden_mp3.rs` (MP3 golden files
  made with LAME). Never shipped; the engine itself has no encoder (decision D7). `audio.rs` is the capture shape the
  recorder will use (cpal callback → rtrb ring buffer → writer thread); `tests/crash.rs` kills a real recording process
  and checks recovery sample by sample.
- `app/`: the Tauri window, laid out like OpenStage Package Doctor's, with two tabs (`src/app.ts`): **Book**
  (`src/book.ts`, with `bookview.ts` for its words and look-ups, tested under Node, and `booktypes.ts`) and **Check
  files** (`src/checker.ts`, with `view.ts` and `types.ts`). `src/guides.ts` turns `docs/backup-and-recovery.md` and
  `docs/acx-upload.md` into the web pages that ship beside the program (built by `build.mjs` into `target/guides/`;
  keep those two files free of links to files that do not ship). `src/dom.ts` has the shared drawing helpers;
  `src/openstage-ui.css` is the suite's shared look, version 1, copied unchanged from
  `openstage-author/design/openstage-ui.css` (change the master first); `src/app.css` is this product's styles.
  `src-tauri/src/book.rs` holds the open project, the import being previewed and the recent projects;
  `src-tauri/src/session.rs` holds the checker's files, mode, roles, the background check (with cancel) and staleness;
  `playback.rs` plays a range through cpal; `lib.rs` has the commands. **The page never handles a path**: pickers,
  folder picker, drops and the save dialog all run in Rust, and the page names files by their place in the list.
  Each command is listed in `build.rs` and granted only in `capabilities/default.json`; the page has no file-system
  or dialog permission. Inline `style` attributes are refused by the content policy: set styles through `element.style`.
  The `dev_*` commands exist only in development builds, for the drive scripts.
  `src-tauri` is **not** in the root Cargo workspace (`exclude`), like the other OpenStage programs.
- `fixtures/benchmark/`: the benchmark script; `tools/make_benchmark.py` rebuilds its Word and EPUB copies.
- `tools/dev/`: drive and inspect the running program through WebView2's DevTools port (start it with
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=PORT`): `drive-checker.mjs` (add files with the
  development command, check, read, screenshot), `drive-a11y.mjs` (every screen: the suite's checker, Tab order and focus, text at 200% and 400%),
  `drive-full-disk.mjs` (a nearly full and a full disk through the window), `drive-unplug.mjs` (the test signal
  unplugged during a take, both ways, and while listening; any drive) and `drive-booth-room.mjs` (the booth's
  time left, with the test signal), both on the small drive only, `drive-update.mjs` (the installer: one version
  installed, a book changed, the next installed over it, the book opened again, uninstalled; refuses if the program is
  installed; `--open` installs the update while the program is open and mastering; `--pages` and `--pages-keep`
  install it through the installer's own pages; start installers from Node or PowerShell, never Git Bash, which turns
  `/S` into a path), `drive-locked-update.mjs` (an update whose program file is held by another program or cannot be
  written), `installer-pages.ps1` and `installer-pages.mjs` (read and press an installer's pages). Test windows go on
  the second screen; `NARRATE_TEST_SCREEN=1` puts them on the first, when the owner is recording on the second.
  A helper process that holds a file the installer replaces must have a console of its own: the installer closes
  it by closing its console, with everything sharing it,
  `drive-scenarios.mjs` (cancel, a changed file, playback; PASS or
  FAIL), `snapshot-page.mjs` (a standalone HTML copy for `openstage-a11y check`), `read-window.mjs`, `shot-window.mjs`,
  `small-disk.ps1` (a small virtual drive for the full-disk test; needs one administrator prompt the owner approves).
- `docs/`: `release-boundaries.md` (0.01), `decisions.md`, `setup.md`, `fixtures.md`, `benchmark.md`, and
  `phase-00-evidence.md`.

## Rules

- **Human narration, offline, ACX first.** Nothing synthesises speech; nothing needs a network or an account; no
  telemetry. ACX is the only tested destination until phase 10.
- **Check the file that exists.** Every check of delivered audio reads the actual file (frames, decoded samples), never
  the export settings or the file name. Encoding MP3 lowers the level by about 0.27 dB (phase-00 evidence), so a
  WAV's measurement never stands in for its MP3's.
- **Takes are immutable.** Nothing overwrites a recording: `SafeWavWriter::create` and `recover` refuse to. Edits are
  operations over untouched originals.
- **Honest results.** Pass, fail, warning, review required, not applicable. Anything that needs listening is never
  shown as a pass. Decisions use unrounded values. When a measurement is unsure (no clear room tone, a click near a
  boundary) the result is review required, not a guess.
- **Rules are data.** Limits live in `core/profiles/acx.json` with their source URL and the date checked; change the
  profile's version when a rule changes, and `MEASUREMENT_VERSION` when a method changes. Keep source quotes short.
- **Keep the states apart** in every record of progress: implemented, verified in a test, verified on real hardware,
  verified with a retailer. Never claim hardware or listening that did not happen.
- **Wording** (decision D5): the program, README and release notes do not describe it as an alternative to a named
  product. Comparisons with other tools stay in `ROADMAP.md` and `docs/`.
- **Accessibility of the window**: everything by keyboard and screen reader; states always in words, never colour
  alone; contrast measured and written beside each colour.
- **Private material stays out of git**: recordings of people, manuscripts that are not ours, generated audio, and
  zips (`.gitignore`). The owner's narration lives in `fixtures/private/` and is never committed or pushed; refer to
  it in committed documents only by label (Recording A, B...). `tools/hooks/pre-commit` (installed with
  `git config core.hooksPath tools/hooks`) refuses any staged audio, archive or file over 5 MB. Before every commit,
  look at the full list of staged files, not only a search for some extensions: a zip once slipped into a commit
  that way and had to be removed and purged before anything was pushed.
- **Licences**: every component that ships is listed in `NOTICE`. No GPL; LGPL only as decided in D3.

## Checks before a commit

`RUN TESTS.bat` (or the three commands in `docs/setup.md`) must pass. After changing the window, build it
(`npx tauri build --no-bundle` in `app/`) and look at it.

## End of a work session

Record in `docs/phase-NN-evidence.md` (or the phase's notes) the last verified task, the commit, the evidence, any
blocker, and the next unblocked task.
