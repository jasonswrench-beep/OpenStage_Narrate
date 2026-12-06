# Handoff: what still needs to be built (updated 2026-12-04)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says where the work stands and what is left, so a
fresh session can resume. Detail for each phase is in `docs/phase-NN-evidence.md`; checks only a person can do are in
`TESTING-TODO.md`.

## Where it stands

- **Built and committed, phases 00 to 06.** The ACX checker preview, book projects and manuscript import, the
  recording booth, the audio editor, the proofing engine and the proof-listening window. Phase 06 stage 2 is `e1901eb`
  (2026-11-29), after `RUN TESTS.bat` and the release build passed.
- **Phase 07 (mastering and ACX delivery): built, tested in the engine, and driven in the window; the full run passed;
  the owner's checks remain.** Engine commits `c6797fe` (7.01 masters, 7.02 mastering), `87513c3` (7.03 targets),
  `a01ca9a` (7.04 asset list, 7.05 splitting), `c861e6c` (7.06 MP3 encoding), `5e173ac` (7.07 validation, 7.08
  protected exports), `0627ecd` (7.09 chapter replacement and cover), `65ebb78` (7.10 round trip, generated audio).
  Window commits `138be3a` (the Rust commands, `app/src-tauri/src/deliver.rs`), `323cdeb` (the panel,
  `app/src/deliver.ts`, `deliverview.ts`; "Master and deliver" on the Book tab), `9cb43a7` (split points as times,
  opening the delivery folder), `426425d` (`narrate-project demo-book`, `tools/dev/drive-deliver.mjs`: 25 of 25 pass;
  three fixes; the accessibility checker 0 failures; screenshots in `docs/evidence/phase-07-*.png`), the encoder
  shipped beside the program (`a75ae3e`, see below), a name field and split points moved by hand (`bcb087f`), and
  splitting and cancelling driven on a two-hour chapter (`1cb87a0`, the last commit of 2026-12-02). What each does and its tests: `docs/phase-07-evidence.md`. The format:
  `docs/project-format.md` (manifest schema 5; the delivery folder and its manifest). The ACX profile is version
  2026.11.30 (cover rules, warnings until ACX's cover page is read and confirmed).
- **The encoder (decision D3, the owner's choice on 2026-11-30):** LAME as a separate DLL, loaded at run time.
  `tools/build-lame-dll.ps1` builds `libmp3lame.dll` (and `LAME-COPYING.txt`, `LAME-SOURCE.txt`) from the LAME 3.100
  source cargo already has into `target\lame\` (not committed). `app/build.mjs` and `RUN TESTS.bat` build it when
  missing; `tauri.conf.json` copies the three files beside `openstage-narrate.exe`.
- **Full run passed on 2026-12-01 at `bcb087f`** (`RUN TESTS.bat`, log `test-results\2026-12-01_145859.txt`, not
  committed): engine and prototypes all pass (the engine's unit tests 107, two timing tests ignored as always; every
  integration test file, both crash tests on generated signal), the page's 27 Node tests, the type check, and the
  window's Rust tests (7). The DLL was already built, so the batch file's build-if-missing step did not run.
- **How the window was driven without the microphone:** the development build, started with
  `WEBVIEW2_USER_DATA_FOLDER` set to a fresh folder (so the page cannot remember an open booth, and no input device is
  listed) and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=PORT`, on a book made by
  `narrate-project demo-book`; then `node tools/dev/drive-deliver.mjs PORT BOOK SHOTS` (add `--long` to both for
  splitting and cancelling; build the development window with `CARGO_PROFILE_DEV_OPT_LEVEL=2` for that). The long
  book made on 2026-12-02 (1.3 GB in the temp folder) was deleted on 2026-12-03; `demo-book --long` remakes it in
  about two seconds.
- **This machine's PATH is too long (2026-12-02):** the user PATH had grown to 15,907 characters (about 18,000 in all),
  over the command shell's 8,191, so `cmd` found nothing (`npx tauri` and `node` inside `build.mjs` failed). Builds ran
  with a short PATH for the process: `$env:PATH = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" +
  [Environment]::GetEnvironmentVariable("PATH","Machine")`. The owner's PATH was not changed; `RUN TESTS.bat` and
  `OPEN NARRATE.bat` are likely to fail the same way until it is shortened (not tried).
- **The owner's first recording session (2026-12-03)** on their own book, `fixtures/private/lamplighter-book` (never
  committed): three sections, takes t-32 to t-35. What they asked for, built and committed: the take's waveform drawn
  while it records (`de92213`); the booth pinned at the top while the text scrolls, even with the editor open
  (`2d07f9f`); the text scrolling at a reading pace (key T, Slower and Faster, Escape stops it) and the steps to get a
  book ready to record, with credits added in one click and guides on the start and import screens (`2b21eed`).
  Tested in Node and on copies of the page in a browser with the real project's outline; **not yet used in the real
  program with the booth open** (that lists the microphone). Their book still needs: take t-33 discarded, room tone,
  author and narrator, the credits added and recorded, the revision locked.
- **Phase 08 started (2026-12-04), at the owner's request before the phase 07 gate:** the per-user NSIS installer
  (`ba2f628`: the bundle category Tauri refused; `492c385`: `tools/build-installer.ps1`, which builds only from a
  clean, tagged commit). Installed silently, started, found the encoder beside itself (LAME 3.100), reinstalled over
  the top and uninstalled on this computer; the program's folder, shortcuts and Settings entry went, the saved
  settings stayed. A version update (2026-12-05): 0.0.1 to 0.0.2 with a book changed in the first and opened in
  the second, 25 of 25 three runs in a row (`tools/dev/drive-update.mjs`; 0.0.2 lives only on the local branch
  `update-test-0.0.2`, tag `v0.0.2-test.1`, never merged). Not yet: a clean computer, a standard account, Windows 10,
  signing. Details: `docs/phase-08-evidence.md`.
- **8.02 started (2026-12-04): a long book timed in the release program.** `narrate-project demo-book FOLDER --hours
  8` makes an eight-hour book of generated audio (16 chapters of 30 minutes, 3.9 GB of takes) with a 300-page
  manuscript; `tools/dev/time-long-book.mjs` times the release program on it through the recent list (put first for
  the run, then restored), with a fresh WebView2 data folder and the window on the second screen. Reading, the editor,
  scrubbing and the panels all take well under a second. Mastering, encoding and checking ran one at a time; at the
  owner's request they now run several at once (`core/src/par.rs`, at most 8 threads, `NARRATE_THREADS` overrides):
  mastering 134 → 44 s, the package 468 → 83 s, the package after one changed chapter 166 → 51 s, peak memory 101 →
  393 MB (4 threads: 52 s, 139 s, 68 s, 227 MB). Details and the change's tests: `docs/phase-08-evidence.md`. The
  test book was deleted at the owner's word and then remade by the owner (`D:\Claude\narrate-long-book-8h`).
- **8.03 started (2026-12-04): recovery.** Five faults found and fixed: a failed save (a full disk) lost later changes
  after a crash; a change cut off by a full disk could make the journal unreadable; mastering recorded nothing until
  every section was done (now each as it finishes, in order); a file kept from
  an interrupted package lost its "copied unchanged" record; moving a finished package failed if a file was briefly held open (now tried again for ten seconds). `core/tests/recovery.rs` kills real processes while
  saving (30 times), mastering and making the package, and copies a crashed project; `tools/dev/drive-recovery.mjs`
  kills the release program while mastering and making the package and opens a copied project: 20 of 20. Owner's decision: half-made masters a kill leaves stay in `masters/` (never
  written over, as phase 07 decided); clear them away automatically? Then a disk that
  really fills, on a 1.5 GB virtual drive (`tools/dev/small-disk.ps1`, one administrator prompt the owner approved;
  the drive is gone again): five more faults fixed (a project with unsaved changes would not open on a full disk; a
  take whose recovered copy could not be written was marked lost; opening failed if recovered takes could not be
  recorded; a change saved straight to the manifest stayed made in memory after a failed save; a take ended by a full
  disk could be reported empty). Changes, recording, mastering and the package each filled the drive part of the way
  through and lost nothing finished (`a_disk_that_really_fills_loses_nothing_finished`, runs only with
  `NARRATE_SMALL_DISK`). Then a full disk through the release program's window (2026-12-05): four window faults
  fixed (a kept change shown as failed, "Saved" said over the warning, "Close project" on a full disk, mastering that
  stopped part way), and 20 of 20 twice (`tools/dev/drive-full-disk.mjs`). Then an unplugged input with the test
  signal (2026-12-05): an input that goes quiet without an error, and one lost while listening, are now noticed; a
  WAV's pad byte is now counted in its header (half of all takes and masters had read with a harmless size warning);
  24 of 24 twice (`tools/dev/drive-unplug.mjs`). Not yet: a real microphone unplugged (the owner's). Its test
  book: `D:\Claude\narrate-recovery-2h` and `... copy` (about 3 GB together; delete when done).
- Nothing has been pushed; there is no remote. Two local test tags, `v0.0.1-test.1` (`ba2f628`) and `v0.0.1-test.2`
  (`492c385`), never pushed; no release has been tagged or signed.

## Next steps, in order

1. ~~Run `RUN TESTS.bat`~~: done 2026-12-01, all passed.
2. ~~Splitting and cancelling in the Deliver panel~~: driven 2026-12-02 on `demo-book --long` (Chapter Two over two
   hours) with `drive-deliver.mjs --long`. Both work; the package is flagged incomplete only for the 0.59 s tail at the
   split (the demo's pauses are 0.6 s), which is right. The suggestions now close once points are set. Details in the
   phase 07 evidence. The corrected script has not been rerun whole (18 minutes); do so if anything near it changes.
   Long books are slow in the development build (984 s to encode and check two hours): measure the release program
   on a long book in phase 08.
3. **The owner's phase 07 checks** (`TESTING-TODO.md`): look at the panel and use it with NVDA and the keyboard;
   listen to the Delivery preset on a real voice; judge the working values (limiter 1 dB under −3 dBFS; more than
   6 dB of limiting flagged); a real voice round trip; read ACX's cover page; the gate (a proof-listener approves a
   two-chapter package; ACX's own upload checks).
4. **Tick 7.01 to 7.10 in `ROADMAP.md`** once the full run passes and the owner has looked at the panel (the gate
   itself stays open until the owner's checks).
5. **Phase 08** (Windows pilot and release), started 2026-12-04: ~~the NSIS installer with the encoder beside the
   program~~ (built and tried on this computer); ~~an eight-hour book timed in the release program~~ (and made faster);
   then clean installs, ~~a version update~~ (on this computer), long real recordings and low free space (8.02), ~~recovery on the release program (8.03)~~ (killed and copied; a real full disk in the engine and the window; an unplugged input with the test signal; a real microphone unplugged is the owner's), the accessibility pass (8.05), signing (commit and
   tag first).
6. **The owner tries the 2026-12-03 features** in the real program on their book (pacing, the steps panel, the
   credits), and installs the program by hand with the keyboard and NVDA (`TESTING-TODO.md`, phase 08).

**Last verified task (2026-12-05):** the program saves the book however it ends (`RunEvent::Exit`, `84d1d4a`), and the
installer checks it replaced the program file (`installer-hooks.nsh`, `44195ea`): an update over the open, idle program
now leaves the journal empty and replays nothing (`drive-update.mjs --open-idle`, 27 of 27 twice; mastering 26 of 26;
closed 25 of 25; installers `v0.0.1-test.6` and `v0.0.2-test.3`; `docs/phase-08-evidence.md`). Not covered: a take
being recorded when the program is ended, and Windows shutting down. Before it, 8.06 in part, an update installed with the program open and mastering, and to a
version with the guides (`drive-update.mjs --open`, 26 of 26 twice; closed, 25 of 25). Before it, the release documents: `docs/backup-and-recovery.md` and
`docs/acx-upload.md`, each claim checked against the code (`docs/phase-08-evidence.md`), shipped beside the program
as web pages made at build time (`app/src/guides.ts`; installed and uninstalled from `v0.0.1-test.4`); not yet read by
a narrator. Before it, **last verified task:** 8.06 in part, a version update of the installed program (0.0.1 to 0.0.2,
`tools/dev/drive-update.mjs`, 25 of 25 three runs in a row; one unexplained early read of the old version in an
earlier run; `docs/phase-08-evidence.md`), then `RUN TESTS.bat`. Before it, 8.03 in part, an unplugged input with the
test signal (`tools/dev/drive-unplug.mjs`, 24 of 24 twice; the quiet input, the input lost while listening, and the WAV pad byte fixed; `docs/phase-08-evidence.md`),
then `RUN TESTS.bat`. Before it, 8.05 in part, accessibility by script on every screen but the booth
(`tools/dev/drive-a11y.mjs`, 59 of 59 three times; three faults fixed; `docs/phase-08-evidence.md`), then
`RUN TESTS.bat`. Before it, 8.02 in part, the warnings for little free disk (`core/src/space.rs`; the book's
page, the booth, the delivery panel), checked through the release program on the small virtual drive, 26 of 26 twice
with the full-disk checks, and the booth's with the test signal in a development build, 10 of 10 twice
(`tools/dev/drive-booth-room.mjs`, `docs/phase-08-evidence.md`), then `RUN TESTS.bat`. Before it, 8.03 in part, a full disk through the release program's window on the small
virtual drive, 20 of 20 twice (`docs/phase-08-evidence.md`), then `RUN TESTS.bat`. Before it, a disk that really fills: the engine on a 1.5 GB virtual drive,
three runs alike (`docs/phase-08-evidence.md`), then `RUN TESTS.bat`. Before it, 8.03's kill tests and the release program's 20 checks (`docs/phase-08-evidence.md`); then `RUN TESTS.bat` passed from a clean build (C: had filled; the build folders were deleted at the owner's word), and the recovery tests five times more. Before it, 8.02 in part, the long book timed and mastering, encoding and checking made
parallel; the full run passed before that commit (`RUN TESTS.bat` from PowerShell with the short PATH: engine 110 unit
tests and every integration file, page tests, type check, window Rust all 0). Before it, 8.06 in part, the
installer, at `492c385`.

**Next unblocked task for code:** the booth's accessibility checks (`drive-a11y.mjs --booth`, the test
signal; ask the owner first), (an update installed with the program open passed on 2026-12-05: `drive-update.mjs --open`); finishing a take and
saving the book when the program is ended other than by its window (the installer's close skipped it; also needed for
Cmd+Q on a Mac, `docs/macos-port.md` item 9); the rest of 8.05 is the owner's (NVDA, keyboard-only session, Windows text size and high contrast:
`TESTING-TODO.md`). Possible follow-ups the owner has
not asked for: suggesting every level at once (95 s, one section at a time), and checking each file as soon as it is
encoded. Ask the owner before anything that opens the booth. Builds and test runs need the short PATH for the process
(see above). Program windows go on the owner's second screen unless it is a live demo.

## Open gates (need the owner, not code)

Every gate from phase 04 on is open, because each needs real hardware or a person listening. All tests so far used
generated audio.

| Phase | What is left | Unticked tasks |
|---|---|---|
| 00 | XLR interface and 48 kHz device on the audio path; benchmark comparison with hands-on evidence; test data | 0.02, 0.03, 0.04, 0.07, 0.08 |
| 02 | ACX Audio Lab comparison set; clean Windows install, offline; shipping the checker preview (needs the owner's go-ahead) | 2.05, 2.06, 2.07 |
| 04 | Recording on a USB microphone and an audio interface; monitoring latency; unplugging mid-take; a pedal; NVDA | 4.01, 4.03, 4.05, 4.07 |
| 05 | Listening to joins on a real reading; punch and roll on a real microphone and headphones; timing the comparison tasks | 5.04, 5.09 |
| 06 | A second listener proofing both benchmark chapters by ear and handing the pickup list to the narrator | none (all ticked) |
| 07 | Using the Deliver panel by keyboard and NVDA; a proof-listener approving a two-chapter package; listening to presets; a real voice round trip; ACX's cover page | 7.01 to 7.10 (built; engine tested; window driven 25 of 25) |

## Still to build after phase 07

1. **Phase 08: Windows pilot and release.** Two pilot users, long books (eight hours, 300 pages), recovery scenarios on
   the packaged app, Audio Lab calibration, the accessibility pass, packaging (with `libmp3lame.dll`, its licence and
   source offer beside the program), signing and release evidence. Tagging and signing follow the commit-then-tag
   rules in the owner's global instructions.
2. **Phase 09: optional offline speech alignment**, suggestions into the pickup queue, never replacing the listener's
   decision (see the shared core below).
3. **Phase 10: other retailers**, each verified against its own intake before it is offered.
4. **Phase 11: macOS and specialist features.**

## What the shared core means for Narrate

`openstage-core` (`C:\Dev\openstage-core`, public, read 2026-11-28; see its `CORE-NOTES.md` and `ROADMAP.md`) holds
the formats, packages and test sets more than one OpenStage tool depends on. Narrate has no section there and no open
requests to it. What bears on the phases left:

- **Accessibility (phase 08).** A11Y-1 and the checker `openstage-a11y` (tag `a11y-v0.1.0`) are already used here:
  phase 02 ran it on snapshots of the window (`tools/dev/snapshot-page.mjs`). The phase 08 accessibility pass should
  report with A11Y-1's rule ids, status words and report, so its results read like the other tools'.
- **Speech alignment (phase 09).** The suite's rule for shared pieces: speech and voice models live in
  `%ProgramData%\Voice Models` (found with Windows' known-folder call, counted as installed only when that folder can
  be changed by no one but the installing account, SYSTEM and Administrators); runtimes ship inside the app's own
  installer; nothing is found on `PATH`. The core's roadmap plans C5 (the speech engine lifted out of OpenStage Author
  so the tools share one install of the models) and C8 (one local AI runtime; a model only suggests, a person decides,
  nothing leaves the machine unless the person turns it on). Whether phase 09 builds on C5 instead of its own
  whisper.cpp is the owner's decision.
- **Rules shared with the core.** A change to a shared format, test set or crate is made in the core first, with a new
  revision. No tool is described as an alternative to a named product (decision D5 here).
- **Not relevant to Narrate:** the capture code, the `.pstat` format, the item-analysis test set and the bank reader.
  The core has no audio or MP3 code (Narrate's encoder is its own, D3). The shared stylesheet `openstage-ui.css` comes
  from `openstage-author`, not the core.

## Rules to keep (from `CLAUDE.md` and the owner)

- **Microphone and camera:** ask the owner before anything that uses or lists them, including drive scripts that open
  the booth. Tests use the generated test signal only.
- **Private material:** the owner's narration in `fixtures/private/` is never committed or pushed.
- **Commits:** check the identity before each commit; no attribution lines; look at the full staged list. Nothing is
  pushed.
- **Progress records:** keep implemented, tested, verified on hardware and verified with a retailer apart. Never
  claim hardware or listening that did not happen.
- **Downloads:** ask the owner first (the DLL was built from source already on the machine; `libloading` was already
  in the lock file).
