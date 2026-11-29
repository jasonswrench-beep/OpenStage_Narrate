# Handoff: what still needs to be built (2026-11-28)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says where the work stands and what is left.
Detail for each phase is in `docs/phase-NN-evidence.md`; checks only a person can do are in `TESTING-TODO.md`.

## Where it stands

- **Built and committed, phases 00 to 06 stage 1.** The ACX checker preview, book projects and manuscript import, the
  recording booth, the audio editor (punch and roll, pickups, room tone, undo that survives reopening), and the
  proofing engine (pickups, packet, signoffs, faster listening). Last commit: `8d6a016`.
- **Phase 06 stage 2 is done but not committed.** The proof-listening window is in the working folder, uncommitted:
  `app/src/proof.ts`, `proofview.ts` and its test, `app/src-tauri/src/proof.rs`, `tools/dev/drive-proof.mjs`, the
  evidence screenshots, and changes to `book.ts`, `editor.ts`, `playback.rs`, `lib.rs` and the docs. Its drive script
  passed (32 checks, and 4 after a forced stop). The final full test run and release build were stopped part-way and
  have not passed yet. **Next step:** run `RUN TESTS.bat` and `npx tauri build --no-bundle` in `app/`, look at the
  staged file list, then commit.
- Nothing has been pushed; there is no remote. No release has been tagged or signed.

## Open gates (need the owner, not code)

Every gate from phase 04 on is open, because each needs real hardware or a person listening. All tests so far used
generated audio.

| Phase | What is left | Unticked tasks |
|---|---|---|
| 00 | XLR interface and 48 kHz device on the audio path; benchmark comparison with hands-on evidence; test data | 0.02, 0.03, 0.04, 0.07, 0.08 |
| 02 | ACX Audio Lab comparison set; clean Windows install, offline; shipping the checker preview (needs the owner's go-ahead) | 2.05, 2.06, 2.07 |
| 04 | Recording on a USB microphone and an audio interface; monitoring latency; unplugging mid-take; a pedal; NVDA | 4.01, 4.03, 4.05, 4.07 |
| 05 | Listening to joins on a real reading; punch and roll on a real microphone and headphones; timing the comparison tasks | 5.04, 5.09 |
| 06 | A second listener proofing both benchmark chapters by ear and handing the pickup list to the narrator | none (all ticked once stage 2 is committed) |

## Still to build

1. **Phase 07: mastering and ACX delivery** (the next unblocked phase).
   - Lossless chapter masters from the edits (the renderer exists: `Renderer::write_wav`).
   - Reversible mastering: gain and a limiter first; optional high-pass, compression and de-essing; bypass and
     level-matched A/B; presets.
   - ACX targets (about −20 dB RMS, peaks under −3 dBFS), flagging files that cannot meet both without audible change.
   - The asset list: credits, chapters, the retail sample (kept apart from the checkpoint), cover, file names.
   - Splitting long sections; MP3 encoding (an encoder must be chosen: the engine has none, decision D7, and no GPL);
     final-file validation with the existing checker; staged, protected exports with a manifest; replacing one
     chapter while leaving the rest byte-for-byte unchanged; a full round trip from a real take.
2. **Phase 08: Windows pilot and release.** Two pilot users, long books (eight hours, 300 pages), recovery scenarios on
   the packaged app, Audio Lab calibration, the accessibility pass, packaging, signing and release evidence. Tagging and
   signing follow the commit-then-tag rules in the owner's global instructions.
3. **Phase 09: optional offline speech alignment** (for example whisper.cpp), suggestions into the pickup queue, never
   replacing the listener's decision.
4. **Phase 10: other retailers**, each verified against its own intake before it is offered.
5. **Phase 11: macOS and specialist features.**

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
  The core has no audio or MP3 code, so phase 07's encoder is still open. The shared stylesheet `openstage-ui.css`
  comes from `openstage-author`, not the core.

## Rules to keep (from `CLAUDE.md` and the owner)

- **Microphone and camera:** ask the owner before anything that uses or lists them, including drive scripts that open
  the booth. Tests use the generated test signal only.
- **Private material:** the owner's narration in `fixtures/private/` is never committed or pushed.
- **Commits:** check the identity before each commit; no attribution lines.
- **Progress records:** keep implemented, tested, verified on hardware and verified with a retailer apart. Never
  claim hardware or listening that did not happen.
