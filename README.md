<p align="center"><img src="branding/OpenStage_Narrate.svg" width="96" alt="The OpenStage Narrate icon: a lemon-yellow microphone rising from the fold of an open book on a navy tile"></p>

# OpenStage Narrate

Audiobook recording and production on Windows, for a narrator reading their own voice from a manuscript. It works
offline, with no account, and delivers to Audible through ACX. Part of the OpenStage suite. Free and open source under
the Apache License 2.0.

## What it will do

- **Check finished audio against ACX's requirements**, whatever recorded it: the real sample rate, bitrate and
  channels read from the files themselves, levels, peaks, the noise floor and the room tone at each end, with a
  report saying which file needs what and where to listen. This comes first, as a preview of its own.
- **Record against the manuscript**: import the book, read it on screen, record chapter by chapter, and jump from a
  passage to its recording and back.
- **Fix a line without losing the rest**: punch in over a misread, or replace a passage later with a longer or
  shorter read, keeping every earlier take.
- **Proof and pick up**: listen through, mark what needs re-recording against the script, hand over a pickup list,
  and sign each chapter off.
- **Deliver**: lossless chapter masters, then the MP3s ACX asks for, each one checked as it was actually written.

## Where this stands

**Phase 01 done: the ACX checking engine.** It checks finished WAV and MP3 files against ACX's published
requirements, from the command line, with no window yet. Phase 02 puts it in the window as the checker preview.

| Part | What it is | State |
|---|---|---|
| `core/` | The engine (Rust): reads WAV and MP3 by their contents, measures levels, peaks, room tone, noise floor and spacing in one pass, applies the versioned ACX profile, and reports. `narrate-check` is its command line | 53 tests pass, including golden files at every ACX limit |
| `prototype/` | Phase 00's command-line prototypes, and the MP3 golden tests | Run on Windows with generated audio; **not yet with a real microphone** |
| `app/` | The window (Tauri, TypeScript): a start page that proves the program starts and its engine runs | Built and run on Windows |
| `docs/` | [checks.md](docs/checks.md) (every rule, generated from the profile), [measurement.md](docs/measurement.md), decisions, setup, fixtures, the benchmark, and each phase's evidence | |

What the checks have **not** met yet: real narration (every test file is generated) and ACX Audio Lab's own readings
of the same files. [docs/phase-01-evidence.md](docs/phase-01-evidence.md) has the detail.

## Using it

- `CHECK FILES.bat`: drag a folder of finished chapters (or single files) onto it to check them against ACX's
  requirements. Nothing is changed or uploaded.
- `OPEN NARRATE.bat`: builds the program the first time, then opens it.
- `RUN TESTS.bat`: runs every automated test and keeps a copy of the results in `test-results\`.
- `TEST MY MICROPHONE.bat`: records 10 seconds from a microphone you choose and plays it back.

You need Rust and Node.js; [docs/setup.md](docs/setup.md) has the details.

## The plan

[ROADMAP.md](ROADMAP.md) is the build checklist, phase by phase: the ACX checker first, then the Windows recorder,
then proofing, mastering and delivery. [docs/release-boundaries.md](docs/release-boundaries.md) says what belongs in
the checker preview and in the first narrator release. The product proposal is in
[docs/source/](docs/source/OpenStage_Narrate_Product_Proposal.docx).
