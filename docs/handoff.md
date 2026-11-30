# Handoff: what still needs to be built (updated 2026-11-30)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says where the work stands and what is left, so a
fresh session can resume. Detail for each phase is in `docs/phase-NN-evidence.md`; checks only a person can do are in
`TESTING-TODO.md`.

## Where it stands

- **Built and committed, phases 00 to 06.** The ACX checker preview, book projects and manuscript import, the
  recording booth, the audio editor, the proofing engine and the proof-listening window. Phase 06 stage 2 is `e1901eb`
  (2026-11-29), after `RUN TESTS.bat` and the release build passed.
- **Phase 07 (mastering and ACX delivery): the engine is built and tested, 7.01 to 7.10; the window is built but
  never opened.** Engine commits `c6797fe` (7.01 masters, 7.02 mastering), `87513c3` (7.03 targets), `a01ca9a` (7.04
  asset list, 7.05 splitting), `c861e6c` (7.06 MP3 encoding), `5e173ac` (7.07 validation, 7.08 protected exports),
  `0627ecd` (7.09 chapter replacement and cover), `65ebb78` (7.10 round trip, generated audio). Window commits
  `138be3a` (the Rust commands in `app/src-tauri/src/deliver.rs`), `323cdeb` (the panel, `app/src/deliver.ts`,
  `deliverview.ts`; "Master and deliver" on the Book tab) and `9cb43a7` (split points as times, limits from the
  profile, opening the delivery folder). Records: `1f29763`. What each does and its tests: `docs/phase-07-evidence.md`.
  The format: `docs/project-format.md` (manifest schema 5; masters, presets, trims, splits, confirmations, cover; the
  delivery folder and its manifest). The ACX profile is now version 2026.11.30 (cover rules, warnings until ACX's
  cover page is read and confirmed).
- **The encoder (decision D3, the owner's choice on 2026-11-30):** LAME as a separate DLL, loaded at run time.
  `tools/build-lame-dll.ps1` builds `libmp3lame.dll` from the LAME 3.100 source cargo already has (mp3lame-sys
  0.1.11) into `target\lame\` (not committed). The encoding and delivery tests need it; `RUN TESTS.bat` builds it when
  missing (that change has not been run yet).
- **No full test run since `e1901eb`.** On 2026-11-30 the owner asked for no full runs to save usage; every change was
  checked with the tests that cover it (listed in each commit message). **Run `RUN TESTS.bat` before calling phase 07
  done.** The window's Rust side compiles (development and release) and `npx tauri build --no-bundle` succeeded on
  2026-11-30, but its Rust tests were not run.
- Nothing has been pushed; there is no remote. No release has been tagged or signed.

## Next steps, in order

1. **Run `RUN TESTS.bat`** (the full run owed since `e1901eb`; it now builds the DLL first if missing). Fix whatever
   it finds before anything else.
2. **Look at the Deliver panel**, with the owner's go-ahead (starting the program may list audio devices): open a
   project with recorded sections, "Master and deliver", and work through it by keyboard. Expect rough edges: it was
   written and compiled but never seen. Known rough spots: confirmations take the name written in the proof-listening
   panel (there is no name field in the Deliver panel); split points can be accepted as suggested but not moved by
   hand there (a person can set them through `set_split` only); "Open the folder" uses Explorer and has not been tried.
3. **A drive script, `tools/dev/drive-deliver.mjs`**, like `drive-proof.mjs` (test signal only, output silenced,
   `dev_deliver_cover_path` for the cover): record two chapters, credits and a sample, add the Delivery preset, use the
   suggested levels, master, confirm, make the package, cancel one run, replace a chapter; PASS or FAIL; screenshots in
   `docs/evidence/phase-07-*.png`; the A11Y-1 checker on a snapshot.
4. **Ship the DLL with the program** (phase 08's packaging): `libmp3lame.dll`, `LAME-COPYING.txt` and the source
   offer beside `openstage-narrate.exe`.
5. Tick 7.01 to 7.10 in `ROADMAP.md` only once the panel has been looked at, the drive script passes and the full run
   passes. The owner's own phase 07 checks are in `TESTING-TODO.md` (listening to presets, the working values, a
   real voice round trip, ACX's cover page, the gate).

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
| 07 | Looking at the Deliver panel; a proof-listener approving a two-chapter package; listening to presets; a real voice round trip; ACX's cover page | 7.01 to 7.10 (engine and window built; window unseen) |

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
