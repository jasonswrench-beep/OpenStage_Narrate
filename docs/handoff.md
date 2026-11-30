# Handoff: what still needs to be built (updated 2026-11-30)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says where the work stands and what is left, so a
fresh session can resume. Detail for each phase is in `docs/phase-NN-evidence.md`; checks only a person can do are in
`TESTING-TODO.md`.

## Where it stands

- **Built and committed, phases 00 to 06.** The ACX checker preview, book projects and manuscript import, the
  recording booth, the audio editor, the proofing engine and the proof-listening window. Phase 06 stage 2 is `e1901eb`
  (2026-11-29), after `RUN TESTS.bat` and the release build passed.
- **Phase 07 (mastering and ACX delivery): the engine is built, task by task, 7.01 to 7.09; 7.10 is next.** Commits
  `c6797fe` (7.01 masters, 7.02 mastering), `87513c3` (7.03 targets), `a01ca9a` (7.04 asset list, 7.05 splitting),
  `c861e6c` (7.06 MP3 encoding), `5e173ac` (7.07 validation, 7.08 protected exports), `0627ecd` (7.09 chapter
  replacement and cover). What each does and its tests: `docs/phase-07-evidence.md`. The format: `docs/project-format.md`
  (manifest schema 5; masters, presets, trims, splits, confirmations, cover; the delivery folder and its manifest).
- **The encoder (decision D3, the owner's choice on 2026-11-30):** LAME as a separate DLL, loaded at run time.
  `tools/build-lame-dll.ps1` builds `libmp3lame.dll` from the LAME 3.100 source cargo already has (mp3lame-sys
  0.1.11) into `target\lame\` (not committed). The encoding and delivery tests need it; `RUN TESTS.bat` builds it when
  missing (that change has not been run yet).
- **No full test run since `e1901eb`.** On 2026-11-30 the owner asked for no full runs to save usage; every change was
  checked with the tests that cover it. **Run `RUN TESTS.bat` before calling phase 07 done.** The window side
  (`app/src-tauri`) was not rebuilt or tested since phase 06; the engine's public types grew (new `Manifest` fields
  with defaults, new `Op` variants), which should not break it, but it has not been compiled.
- Nothing has been pushed; there is no remote. No release has been tagged or signed.

## Next steps, in order

1. **7.10, the full audio round trip** (engine test): from a take, through edits, mastering, delivery and the MP3,
   comparing decoded level, joins, room tone and spacing with the master, and re-checking the delivered file. With
   generated audio in the test; with a real voice take only from the owner's private recordings
   (`fixtures/private/`, never committed), and only with the owner's go-ahead.
2. **Phase 07 stage 2, the window**: a Deliver tab or panel in `app/` laid out like the others (`book.ts`,
   `editor.ts`, `proof.ts`; words and look-ups in a `*view.ts` tested under Node; commands listed in
   `app/src-tauri/build.rs` and granted in `capabilities/default.json`; the page never handles a path). It needs:
   masters and their state per section; presets (stages, bypass, level-matched A/B listening); the suggested trim
   with its warnings; the asset list with problems, warnings and confirmations; split suggestions to confirm; the cover
   picker (Rust dialog); delivery with progress and cancel; the issue list with "listen here"; opening or copying a
   delivery folder. The DLL must sit beside the program (`Lame::FILE`), and its absence must be said in words. Then
   `npx tauri build --no-bundle` and a drive script (`tools/dev/drive-deliver.mjs`, test signal only, output silenced).
3. Tick 7.01 to 7.10 in `ROADMAP.md` only once their window parts exist and the full run passes.
4. The owner's checks for phase 07 (add to `TESTING-TODO.md`): listening to presets on a real voice; tuning the 1 dB
   peak margin and the 6 dB limiting threshold; reading ACX's cover page and confirming the cover rules (then set
   `verified` in `core/profiles/acx.json` and raise the profile's version); a real two-chapter package through ACX.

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
| 07 | A proof-listener approving a two-chapter package; listening to presets; a real voice round trip | 7.01 to 7.10 (engine only so far) |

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
