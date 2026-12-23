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

**Released: 0.0.4, for Windows and for Macs with Apple silicon**, on the
[releases page](https://github.com/jasonswrench-beep/OpenStage_Narrate/releases). An early release for trying the
program, not yet for a book you depend on. The phases below say what is built and what a person has still to try.

**Phase 07b built: repair and clean-up.** Noise and mains-hum reduction learned from the room tone, equalisation, a
spectrogram, and finding and repairing mouth clicks, plosives and loud breaths, each repair heard before it is kept.
Measured on real narration; not yet judged by a second listener. In the version after 0.0.4.

**Phase 07 built: mastering and the ACX package.** Chapter masters, the MP3s, the credits, sample and cover, and a check
of every file as it was written. Not yet put through ACX's own upload.

**Phase 06 under way: proofing and pickups.** The engine keeps each problem a listener hears tied to its passage
and its recording, so it stays found through edits; follows it from open to recorded, placed and verified, or
accepted as read with a reason; writes a pickup packet (CSV, a readable list and clips); and records chapter and book
signoffs that say when a later change means they no longer stand. Faster listening keeps the voice's pitch. On the
Book tab, "Proof-listen" plays the chapter beside its text, marks the passage being heard, logs a problem with one
key, and lists the pickups to fix, verify, export and sign off. Not yet tried by a second listener on real readings.

**Phase 05 under way: editing and retakes.** The engine edits a chapter without ever changing a recording: split,
trim, delete, move, gain, fades and crossfades, with ripple on or off; punch and roll; pickups longer or shorter than
what they replace; room tone at joins and ends; undo and redo that survive reopening; and passages that stay linked
to their audio through every edit. On the Book tab, "Edit the audio" shows the chapter's waveform, with every edit
on a key or a button, ripple shown at all times, punch and roll with the lead-in in your headphones, and pickups whose
joins you hear before accepting them. Not yet tried on real microphones or listened to.

**Phase 04 under way: the recording booth.** On the Book tab, the booth records a chapter while you read it:
choose the microphone and channel, watch the level in bars and words, record, pause, stop and mark issues and
passages with keys or a pedal, record and approve room tone, listen back from any passage, and pick a checkpoint
excerpt. A take the program was recording when it stopped is recovered when the project opens. Not yet tried on real
microphones.

**Phase 03 built: book projects.** The window's **Book** tab makes or opens a project, imports a manuscript (Word,
EPUB, Markdown or plain text) through a preview you correct, and shows it in a reading workspace: the outline, the
chapter text with type size, spacing and colours, search, keyboard reading that remembers your place, performance
notes with reference clips, and the locked text to record against. `narrate-project` does the same from the command
line.

**Phase 02 built: the ACX checker preview.** The window checks finished WAV and MP3 files against ACX's published
requirements. Add files or a folder (or drop them), check each file on its own or as one book with roles and order,
read and listen to the findings, and save a PDF or JSON report. The comparison with ACX Audio Lab and the
clean-install test are still to do.

| Part | What it is | State |
|---|---|---|
| `core/` | The engine (Rust): reading WAV and MP3 by their contents, one-pass measurement, room tone, spacing, the versioned ACX profile, file and book rules, text and tagged PDF reports, and playback ranges. `narrate-check` is its command line | Tested, including golden files at every ACX limit |
| `app/` | The window (Tauri, TypeScript): the book and the checker | Built and driven on Windows by automated scripts; not yet used by a person |
| `prototype/` | Phase 00's prototypes, the MP3 golden tests, and the Audio Lab comparison set | Not shipped |
| `docs/` | [quick-start.md](docs/quick-start.md) (manuscript to ACX files, step by step), [user-guide.md](docs/user-guide.md) (the whole program), [checker-preview.md](docs/checker-preview.md) (how to use it, and its limits), [backup-and-recovery.md](docs/backup-and-recovery.md) (keeping a book safe), [acx-upload.md](docs/acx-upload.md) (handing the package to ACX), [checks.md](docs/checks.md), [measurement.md](docs/measurement.md), decisions, and each phase's evidence | |

What the checks have **not** met yet: ACX Audio Lab's readings of the same files. [docs/phase-02-evidence.md](docs/phase-02-evidence.md) has the detail.

## Using it

To learn the program, start with [the quick start](docs/quick-start.md); [the user guide](docs/user-guide.md) covers
every screen, and says what has not been tried yet.


- `CHECK FILES.bat`: drag a folder of finished chapters (or single files) onto it to check them against ACX's
  requirements. Nothing is changed or uploaded.
- `OPEN NARRATE.bat`: builds the checker the first time, then opens it.
- `RUN TESTS.bat`: runs every automated test and keeps a copy of the results in `test-results\`.
- `TEST MY MICROPHONE.bat`: records 10 seconds from a microphone you choose and plays it back.

You need Rust and Node.js; [docs/setup.md](docs/setup.md) has the details.

## The plan

[ROADMAP.md](ROADMAP.md) is the build checklist, phase by phase: the ACX checker first, then the Windows recorder,
then proofing, mastering and delivery. [docs/release-boundaries.md](docs/release-boundaries.md) says what belongs in
the checker preview and in the first narrator release. The product proposal is in
[docs/source/](docs/source/OpenStage_Narrate_Product_Proposal.docx).
