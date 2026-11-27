# The two release boundaries (checklist 0.01)

Recorded 2026-11-27 from the product proposal (`docs/source/OpenStage_Narrate_Product_Proposal.docx`) and the build
checklist (`ROADMAP.md`). Anything not listed under a release is out of it until agreed with the owner.

Three things are in scope for both releases and are not traded away: **human narration** (the narrator's own recorded
voice is the production audio; nothing synthesises speech), **offline operation** (no account, no network, no
telemetry; everything works with the network cable out), and **ACX delivery** (Audible through ACX is the first and
only fully tested destination).

## Release 1: the ACX checker preview (phases 01 and 02)

Someone who has finished audio from any recorder can check it against ACX's published requirements and get a report.

**In:**

- Opening WAV and MP3 files and folders (picker and drag and drop), judged by their contents, not their names.
- Per-file measurements: actual sample rate, channels, duration, size, MP3 bitrate and CBR/VBR from the frames, RMS,
  sample peak, noise floor from a representative quiet region, head and tail room tone.
- Book-level checks when a folder is a package: consistent channels, order, duplicates, roles (opening and closing
  credits, retail sample) assigned by the person, never guessed from a file name.
- Five result states: pass, fail, warning, review required, not applicable. A check that needs a person to listen is
  never shown as a pass.
- A versioned ACX profile, pinned in every report, and a findings view with playback of the region a finding is about.
- PDF and JSON reports, with file fingerprints, profile version and measurement version.
- A documented comparison with ACX Audio Lab on the same files.
- A signed Windows installer, per user, that runs on a clean install under a standard account.

**Out:** recording, editing, manuscripts, mastering, MP3 encoding (the checker reads MP3s; it does not make them),
destinations other than ACX, macOS.

## Release 2: Windows narrator 1.0 (phases 03 to 08)

A narrator can open a manuscript, record a whole book against it, correct a line later, and find every file needed
to submit it. An editor starting from recorded audio uses the same checker and delivery logic.

**In:** everything in release 1, plus:

- Book projects: one portable, schema-versioned folder; safe save; import of TXT, Markdown, Word and EPUB with a
  structure review; the outline; the reading workspace; performance notes; locked recording revisions.
- The recording booth: device setup, crash-safe capture to lossless WAV (24-bit where the device supports it), room
  tone, script anchors, keyboard and pedal commands, failure handling.
- Editing: the chapter timeline over immutable takes, punch and roll, bounded pickups, room-tone fills, undo after
  reopening.
- Manual proofing: the proof-listening workspace, the pickup queue and packet (CSV and readable list), sign-off.
- Mastering and ACX export: lossless masters, reversible mastering, CBR MP3 encoding, final-file validation,
  protected exports, single-chapter replacement.
- The pilot with two real narrators on two microphone paths, and release evidence.

**Out:** speech recognition or automatic alignment (phase 09), any destination other than ACX (phase 10), macOS and
specialist features (phase 11), multiple narrators on one project, PDF import, spectral repair.

## Working decisions, not yet confirmed

These are used as they stand so work can go on. Each needs the owner's confirmation before the release it affects
(see `docs/decisions.md`):

| Item | Working value | Needed by |
|---|---|---|
| Product name | OpenStage Narrate | Checker preview |
| Installer identity | `com.openstageauthor.narrate`, per-user NSIS | Checker preview |
| Repository | `jasonswrench-beep/openstage-narrate` (not yet created) | First push |
| Project file extension | none chosen (project is a folder with a manifest) | Phase 03 |
| Dependencies | Tauri 2, Rust engine, cpal, Symphonia, rubato; encoder open (D3) | Each phase that adds one |
