# OpenStage Narrate Build Checklist

Build the **ACX checker first**, then a **Windows recorder that follows the manuscript**, then the workflow that turns recorded chapters into a reviewed delivery package. Do a small Windows audio and recovery prototype early. That exposes device and file-writing problems while the checker is still being built.

This checklist turns the [OpenStage Narrate Product Proposal](docs/source/OpenStage_Narrate_Product_Proposal.docx) into implementation work. **OpenStage Narrate** is the working name. The first production release targets a single human narrator on Windows and runs offline. Use manual script-to-audio links and proofing from the first release. Add local speech recognition once that workflow is reliable.

## Build order

| Phase | Build | What the phase makes possible |
|---|---|---|
| 00 | Foundation and risk prototypes | Launch, capture, and reopen a test recording on Windows. Establish the Hindenburg comparison tasks. |
| 01 | Audio inspection and ACX rules | Measure a finished file and distinguish a failed limit from a check that needs listening. |
| 02 | Standalone checker | Open files from any recorder, compare them with ACX Audio Lab, and release a checker preview. |
| 03 | Book project and manuscript | Import a script, approve its structure, and reopen at the right passage. |
| 04 | Recording booth | Record chapters and room tone safely with real microphones. |
| 05 | Editing and retakes | Correct a read while recording and replace a passage after recording. |
| 06 | Manual proofing and pickups | Track corrections against the script, listen again, and sign off. |
| 07 | Mastering and ACX export | Create lossless masters and validate the actual encoded delivery files. |
| 07b | Repair and clean-up | Lower room noise and repair clicks, plosives, breaths and hum, so a home recording can meet ACX without another program. |
| 08 | Windows pilot and release | Take a manuscript through a complete audiobook package and verify installation and recovery. |
| 09 | Optional offline alignment | Suggest possible misreads and omissions for a person to verify. |
| 10 | Wider distribution | Add tested export presets one destination at a time. |
| 11 | macOS and extensions | Verify the same workflow on macOS and evaluate specialist features. |

**Progress** is recorded in `docs/phase-00-evidence.md`, `docs/phase-01-evidence.md` and so on; a box is ticked only when its result has been demonstrated or a test passes.

**How to use it.** Work top to bottom within each phase unless a task names a different dependency. Consider a task done when its stated result can be demonstrated or a relevant test passes. A **gate** is the evidence needed to call a phase complete. After the Windows release, phases 09, 10, and 11 can proceed independently when their prerequisites are met. They appear in the recommended product order.

## Phase 00 — Foundation and risk prototypes

**Depends on** The product proposal.

**Result** A development build, recorded technical decisions, and a working hardware test.

- [x] **0.01 — Define the two release boundaries.** Record what belongs in the checker preview and what belongs in Windows narrator 1.0. Keep human narration, offline operation, and ACX delivery in scope. Mark the app name, installer identity, project extension, and dependency choices as working decisions until confirmed.
- [ ] **0.02 — Set up the desktop application.** Scaffold Tauri with a TypeScript interface and a Rust core. Pin toolchain and dependency versions, document the setup, and get a Windows development build to launch from a clean checkout.
- [ ] **0.03 — Set up repeatable builds and tests.** Add a Windows build and test job, fixture generation, and a place for test results. Keep generated audio and private manuscripts out of source control unless they are intentionally licensed fixtures.
- [ ] **0.04 — Prototype the Windows audio path.** With CPAL/WASAPI as the proposed starting point, select one input, record to WAV, play it back, and show the actual channel and sample rate. Try a USB mic and an XLR audio interface. Include a device at 48 kHz and confirm how conversion into a 44.1 kHz project would work.
- [x] **0.05 — Prove a recording can survive an interruption.** Stop the process during a test capture. Reopen and recover the playable audio already written. Measure how much recent audio can be lost and document the expected behavior.
- [x] **0.06 — Prototype the MP3 round trip.** Encode one WAV as 44.1 kHz, 192 kbps CBR MP3, then decode and inspect the result. Evaluate LAME or another candidate against output behavior, Windows packaging, and redistribution needs. Record the encoder and decoder versions.
- [ ] **0.07 — Establish the Hindenburg benchmark.** Create one short, rights-cleared script in Word and EPUB with a prologue, two chapters, a scene break, and a recurring character. Use it to compare chapter navigation, punch and roll, a longer pickup in the middle of a chapter, and batch export. Record version, elapsed time, actions, and audio results. Compare the tasks even if a Hindenburg trial is unavailable and mark its hands-on evidence pending.
- [ ] **0.08 — Establish test data.** Prepare generated tones for exact measurements, human speech for editing and QC, and a longer chapter for memory and disk tests. Document duration, expected properties, and how to regenerate or obtain each fixture.

**Gate.** Launch a Windows development build from a fresh checkout, recover a playable interrupted WAV, and inspect an independently decoded CBR MP3. Record which hardware was exercised and what still needs confirmation.

## Phase 01 — Audio inspection and ACX rules

**Depends on** Phase 00 audio and encode prototypes.

**Result** A reusable engine that checks the delivered file, not just the export settings.

- [x] **1.01 — Build lossless and encoded audio intake.** Read WAV and MP3 by file contents. Extract actual sample rate, channel count, duration, and file size. Report truncation, missing frames, unsupported extensions, and misleading extensions without crashing.
- [x] **1.02 — Identify MP3 bitrate and mode.** Inspect stream frames and available headers to distinguish CBR, VBR, and inconclusive evidence. Test a low-bitrate CBR, a compliant CBR, a VBR, and a padded CBR to catch false VBR detections.
- [x] **1.03 — Define the measurement convention.** Implement whole-file RMS and sample peak on decoded PCM with documented units and reference. Keep sample peak separate from any oversampled true-peak diagnostic. Use unrounded measurements for decisions, and show enough digits to explain a near-threshold result.
- [x] **1.04 — Measure representative room tone.** Analyze a selected quiet region and record its time range. Add an automatic candidate finder that can decline ambiguous files. Distinguish real room tone, digital silence, insufficient evidence, and intermittent noise requiring review. Provide playback of the measured region.
- [x] **1.05 — Estimate head and tail spacing.** Locate the first and last audible content with a confidence indication. Let the user audition or manually correct the boundaries. Preserve quiet openings such as a soft first word or an intentionally delayed entrance.
- [x] **1.06 — Build versioned profiles.** Give every rule a stable ID, source, verification date, measurement method version, units, comparator, severity, and repair guidance. Pin the profile version in results, and allow a copy to be labeled as a custom profile.
- [x] **1.07 — Implement the ACX technical rules.** Implement 44.1 kHz MP3 at 192 kbps or higher CBR, consistent channels across files, −23 to −18 dB RMS, sample peaks no higher than −3 dBFS, noise floor no higher than −60 dB RMS where measurable, and a 120-minute maximum per file. Treat the proposal’s 170 MB checklist guidance separately. Treat less than one second of room tone as a recommendation and over five seconds as a failure when the boundary is reliable.
- [x] **1.08 — Add book-level rules.** Compare channels, file order, duplicate audio or files, expected sections, and opening, closing, and sample roles when a package manifest exists. Keep a separate review step for spoken headings, credits, sample content, and listening quality. A single imported file can be evaluated without package information.
- [x] **1.09 — Define result states.** Support pass, fail, warning, review required, and not applicable. For each finding, include the file, rule, measured value, expected value, and a plain-language action. Use a timestamp or region when the user can listen to the source of the finding.
- [x] **1.10 — Test every rule’s boundaries.** Include just below, exactly at, and just above thresholds, plus malformed files, quiet speech, abrupt cuts, mixed channel layouts, and duplicate chapters. Verify that warnings and unresolved human checks never appear as unconditional passes.

**Gate.** Run the golden fixtures without a UI. The same file and pinned profile give repeatable results, and every rule failure points to the affected file and condition.

## Phase 02 — Standalone ACX checker preview

**Depends on** Phase 01.

**Result** An independently usable checker for audio recorded anywhere.

- [x] **2.01 — Open files and folders.** Support file selection and drag and drop, plus folder intake for multi-file checks. Expose discovered files and their order. Handle unreadable or duplicate files, cancellation, and partial success while keeping the rest of the batch available.
- [x] **2.02 — Add file and package modes.** In file mode, inspect standalone WAV or MP3 and distinguish a WAV master from an ACX-ready file. In package mode, assign section roles and verify the expected running order. Avoid guessing which file contains credits based on a filename alone.
- [x] **2.03 — Build the findings view.** Show a book summary, a per-file result list, and records with observed value, limit, and repair guidance. Add basic file or region playback where available, including audition of a noise or spacing region.
- [x] **2.04 — Export PDF and JSON reports.** Include checked files, sizes or fingerprints, scope, profile version, measurement version, and findings. Include checks requiring human review. Recheck when the user replaces a source file or its content changes.
- [ ] **2.05 — Compare with ACX Audio Lab.** Run the same cleaned or generated test files through both checkers. Log each difference with the exact file and settings. Investigate measured differences and document those the preview cannot resolve. Keep independent checks for noise floor and editing quality visible.
- [ ] **2.06 — Test offline and on a clean Windows install.** Verify the preview starts without an account or network connection. Exercise a single file, a batch, cancellation, unsupported input, and report export under a standard user account.
- [ ] **2.07 — Ship the checker preview.** Package the build with a short workflow from opening a folder to interpreting the report. Publish known limitations with the exact build and profile versions. Collect baseline performance on a representative set of chapters.

**Gate.** A user can check a finished folder produced elsewhere, identify which files need work, and export a report offline. The ACX comparison and remaining differences are documented.

## Phase 03 — Book project and manuscript

**Depends on** Phase 00. Start after the checker preview for the recommended sequence.

**Result** One portable book project that can be imported, reopened, and revised.

- [x] **3.01 — Define the project format.** Store a schema-versioned manifest and relative paths for manuscript versions, raw takes, voice references, room tone, edits, masters, exports, and reports. Give chapters, paragraphs, and takes stable IDs. Define one project timeline timebase and store source-media sample coordinates separately.
- [x] **3.02 — Implement safe save and reopen.** Journal pending changes and commit the manifest atomically. Open safely after a partial write, flag missing media, and prevent conflicting writers. Verify a copied project opens from a different folder without changing its originals.
- [x] **3.03 — Import plain text and Markdown.** Make these the first functioning import paths. Preserve paragraph order and scene breaks, support manual sections, and present the extracted text before committing it.
- [x] **3.04 — Import Word and EPUB.** Use Word headings and EPUB spine/navigation to propose structure. Expose ambiguous notes, tables, tracked edits, or reading order for review. Confirm the import preview can be corrected without modifying the source file.
- [x] **3.05 — Build the book outline.** Add, split, merge, rename, reorder, and assign roles to chapters and front/back matter. Keep a spoken heading, a retailer title, and a generated filename as separate fields. Preserve identifiers for unaffected sections when order changes.
- [x] **3.06 — Build the reading workspace.** Add chapter search, readable type controls, contrast settings, keyboard navigation, and a chapter-only reading view. Save the last chapter and text position and restore both when the project reopens. Added at the owner's request (2026-12-03): the text scrolls at a reading pace the narrator sets in words a minute, from the booth or the reading controls, holding while a take is paused; and the book's page lists the steps from import to recording (details, credits with suggested words, locking, room tone, a take of each section), with guides on the start and import screens.
- [x] **3.07 — Add performance notes.** Store pronunciations, author-supplied audio, character and viewpoint notes, and playable reference clips. Show notes differently from spoken text and keep notes out of the proofing transcript.
- [x] **3.08 — Lock a recording revision.** Capture the approved text with stable paragraph IDs. Import a revised manuscript as a new version, identify changed or removed passages, and preserve the version attached to existing takes, notes, and pickups.
- [x] **3.09 — Add manuscript and portability fixtures.** Test TXT, Markdown, Word, EPUB, an awkwardly structured chapter, a 300-page manuscript, and a moved project. Ensure Unicode spoken text survives import and editing independently of retailer filename rules.

**Gate.** Use the benchmark manuscript to create and approve an ordered two-chapter project. Restart, reopen in another folder, and recover the same outline, notes, and reading position.

## Phase 04 — Recording booth

**Depends on** Phase 00 hardware prototype and Phase 03 project storage and stable IDs.

**Result** Trustworthy chapter capture before building edits.

- [ ] **4.01 — Build device setup.** Enumerate inputs and outputs, select one capture channel, and display source and project rates. Default to mono and a 44.1 kHz project, with lossless PCM WAV capture and 24-bit resolution where supported. Preserve and label the actual capture format where it differs.
- [x] **4.02 — Implement a bounded capture path.** Use a preallocated audio buffer and a disk-writing worker. Keep I/O and analysis off the audio callback. Save immutable original takes with recording time, device settings, chapter, script revision, and source sample coordinates.
- [ ] **4.03 — Build playback and monitoring.** Implement scrub, play, pause, and stop, with an explicit input-monitor toggle. Keep headphone cue playback out of the recorded file. Verify device changes and audio latency with real hardware.
- [x] **4.04 — Show recording state and input levels.** Include input peak, short-term level, clipping, and visible armed, recording, paused, and interrupted states. Give these states text or accessible labels in addition to color. Added at the owner's request (2026-12-03): the take's waveform drawn while it records, with words when nothing is reaching it.
- [ ] **4.05 — Capture and label room tone.** Allow a new room-tone clip per session or setup, with listen-back and approval. Record the microphone, gain notes, and mic position so the narrator can match later pickups.
- [x] **4.06 — Mark text positions while recording.** Link the current script block to a take and source offset using a keyboard action. Support jump-to-audio from a linked passage and jump-to-text from marked positions. Preserve the reading place after stopping or reopening.
- [ ] **4.07 — Add fast recording commands.** Make Record, Pause, Resume, Stop, Mark Issue, and Place Script Anchor accessible by keyboard. Prevent collisions with typing in notes, and verify keyboard-emulating pedals can trigger assigned actions.
- [x] **4.08 — Handle capture failures.** Detect disconnects, overruns, disk-full errors, and interruptions. Stop or clearly mark an affected span, preserve the valid audio, and show recovery options on reopening. Keep previous takes usable if a new capture fails.
- [x] **4.09 — Add the representative checkpoint workflow.** Save a spoken performance excerpt with setup notes and a review status. Initially use the checker preview for file inspection. Wire it to the full delivery path in Phase 07. Store the checkpoint separately from the public retail preview.

**Gate.** Record, stop, and resume a chapter against its script on both hardware paths. Reopen successfully after a forced interruption and verify that headroom, recorded room tone, and source position are inspectable.

## Phase 05 — Editing and retakes

**Depends on** Phase 04 capture and playback.

**Result** A narrator can correct a read quickly and restore the prior take.

- [x] **5.01 — Build the chapter timeline.** Reference immutable source takes from editable segments. Support alternate takes and commit each edit as a journaled operation. Provide one renderer for preview and later master rendering so sample boundaries agree.
- [x] **5.02 — Display and navigate the waveform.** Cache decimated peaks, then support zoom, scrub, range selection, and text-to-audio navigation. Use chunked reading so long files stay responsive.
- [x] **5.03 — Add essential edits.** Implement split, trim, delete, move, gain, short fades, and optional ripple editing. Show ripple state and preserve source material. Verify undo, redo, and undo after reopening.
- [ ] **5.04 — Implement punch and roll.** Start from a selected phrase boundary, cue prior audio in headphones, and record a replacement after adjustable pre-roll, initially three seconds. Preview or set a short crossfade. Retain the previous take and validate alignment without dropped frames or cue bleed.
- [x] **5.05 — Implement bounded pickups.** Rerecord a selected passage as a separate take. Audition both joins, then explicitly accept a longer or shorter replacement. Preserve both surrounding performances and recalculate downstream chapter positions from the accepted edit.
- [x] **5.06 — Add room-tone editing.** Insert matching tone at a join, a chapter head, or a chapter tail. Use fades and audition the surrounding speech. Avoid repeated audible patterns and preserve intentional pauses.
- [x] **5.07 — Keep script links stable across edits.** Resolve anchors from source take offsets and edit revisions into the current timeline. If the referenced audio was replaced, flag the anchor for review where it cannot be mapped confidently. Verify behavior after ripple changes and undo.
- [x] **5.08 — Support continuous takes.** Allow a narrator to mark an error, continue recording, and later jump to that place to keep the preferred reading. Reuse the same markers and segment operations as the retake workflow.
- [ ] **5.09 — Run the Hindenburg comparison tasks.** Time a routine retake and a bounded replacement with the benchmark script. Check reading focus, number of actions, ability to recover the old take, and audible edit quality. Record any hands-on evidence still missing from the Hindenburg comparison.

**Gate.** Demonstrate a punch-and-roll retake and a separate bounded pickup using longer and shorter replacements. Both joins sound clean, the rest of the chapter survives, and undo restores the earlier performance after reopening.

## Phase 06 — Manual proofing and pickups

**Depends on** Phase 05 stable script-to-audio navigation.

**Result** A proof-listener can review the whole book and hand a narrator an actionable pickup list.

- [x] **6.01 — Build the proof-listening workspace.** Display the approved text, current chapter and playback, quick issue creation, and saved review position. Support normal speed and pitch-preserving faster review. Keep normal-speed playback one action away for checking edits.
- [x] **6.02 — Define the pickup record.** Store the stable chapter and text IDs, audio revision and source location, current time, exact replacement text, surrounding context, reason, and status. Allow context clips and agreed deviations from the script.
- [x] **6.03 — Build the pickup queue.** Filter and navigate by chapter, status, or issue type. Provide open, recorded, placed, and verified states. Move from a pickup to the script and audio in one action.
- [x] **6.04 — Connect pickups to recording and editing.** Rerecord through the bounded replacement workflow. Preview the joins, preserve the replaced take, then update the pickup revision and its current position. Reopen related approval if the underlying passage changes.
- [x] **6.05 — Export a pickup packet.** Provide a readable list and CSV with stable IDs, timecodes, replacement text, context, and status. Include playable context clips where chosen. Keep exact time and granularity suitable for an editor to reproduce where the correction belongs.
- [x] **6.06 — Add chapter and book signoff.** Record who or what role reviewed the chapter, the edit revision reviewed, unresolved issues, and the reason for accepted deviations. Mark approval and the affected export or sample stale after a relevant change.
- [x] **6.07 — Test proofing without automated alignment.** Work against a two-chapter script containing a wrong name, missing phrase, duplicate line, and an intentional deviation. Log and resolve the errors, preserve the approved deviation, and verify review history after another edit.

**Gate.** A second listener can proof both benchmark chapters, hand off the pickup list, and verify the corrected recording without relying on speech recognition.

## Phase 07 — Mastering and ACX delivery

**Depends on** Phases 01–02 validation and Phases 05–06 rendering and review.

**Result** A portable, validated Audible submission package from lossless chapter masters.

- [ ] **7.01 — Render stable lossless masters.** Render committed edits and room-tone settings as chapter WAVs. Record the script and audio revision, mastering preset, and source format. Keep original recordings plus editable sessions available for future corrections.
- [ ] **7.02 — Add reversible mastering.** Start with gain and a limiter, then add optional high-pass filtering, light compression, and de-essing as needed. Provide per-stage bypass and level-matched A/B. Save presets per narrator and setup, with chapter overrides and a way back to the unprocessed performance.
- [ ] **7.03 — Apply delivery targets.** Use roughly −20 dB RMS as the ACX mastering starting point and leave margin below the −3 dBFS final peak limit before encoding. Surface files needing manual adjustment when loudness and peak targets cannot both be met without audibly changing the read.
- [ ] **7.04 — Build and preview the asset list.** Assemble ordered chapter and section files, separate opening and closing credits, and a separate retail excerpt from the book, up to five minutes. Keep the audition or representative checkpoint out of the retail set. Confirm spoken and displayed credits, cover, file names, and clean sample content.
- [ ] **7.05 — Split long sections safely.** Suggest a natural break before the duration limit, allow the narrator to confirm or adjust it, and require a continuation heading. Preview exact filenames, lengths, and order. Preserve the original unsplit WAV master.
- [ ] **7.06 — Encode batch MP3s from the masters.** Export consistent mono or stereo, 44.1 kHz, and at least 192 kbps CBR per ACX. Verify the actual frames after encoding. Support longer jobs, progress, cancellation, and repeatable output settings.
- [ ] **7.07 — Run final-file validation.** Reuse the checker on actual encoded files and validate the complete package. Use human review for spoken chapter headers, credits, sample content, and listening quality. Link each issue to the right file and audition point.
- [ ] **7.08 — Protect successful exports.** Stage and validate separate outputs before promoting them to the delivery folder. Explicitly flag an incomplete package. On interruption, preserve the last completed export and allow retry. Include a manifest linking files to revisions, settings, durations, roles, and checksums.
- [ ] **7.09 — Replace one chapter cleanly.** Re-render and validate the affected chapter, then update its manifest entry and any affected sample or report. Verify unrelated MP3s and WAVs remain byte-for-byte unchanged. Validate cover dimensions and format if the user supplies a cover.
- [ ] **7.10 — Test the full audio round trip.** From a real voice take, render a WAV and derive the MP3. Compare decoded levels, joins, room tone, and spacing to the expected profile. Re-import the final file and confirm the same checks and result. Run on 2026-12-21 on three of the owner's finished recordings (Recordings A, B, D): each passed, the MP3 0.265 dB under its master and inside ACX's limits, the encoded peak up to 0.55 dB higher than the master's; a phrase taken out between two pauses left no click, and the MP3 kept the join's levels within 0.31 dB (`docs/phase-07-evidence.md`). A take recorded through the program, and listening to the joins, are still open.

**Gate.** Produce a two-chapter ACX package with separate credits and retail sample. Every encoded file passes applicable machine checks, a proof-listener approves the package, and one chapter can be replaced without disturbing the rest.

## Phase 07b — Repair and clean-up

**Depends on** Phase 05 timeline and range selection, Phase 07 mastering chain (7.02), and 4.05 room tone per session.

**Result** A narrator in a home room can bring a file that fails on noise or extra sounds within ACX's limits inside the program, and every repair can be heard, compared and undone.

Added at the owner's request (2026-12-18), after comparing the program with two ACX recording guides (Greenlit Audio's *Record It Right* and Starsurfer Media's *ACX-Ready Toolkit*) and with the repair tools narrators commonly use (iZotope RX, a REAPER plug-in chain, AudLit's clean-up). Both guides name the noise floor and mouth, breath and plosive sounds among the commonest rejections. Before this phase the program could measure them but not fix them, and raising a chapter's level raised its noise with it. Repairs follow the same rules as edits: takes stay untouched, every repair is an operation that can be undone after reopening, and anything that needs listening is never shown as a pass.

- [ ] **7b.01 — Reduce steady room noise.** Learn the noise from the session's approved room tone and reduce it as a mastering stage before compression, with a limit on how far it reduces. Add a gentle downward expander for the gaps between phrases. Show the noise floor before and after, bypass and level-matched A/B like the other stages, and flag a chapter for listening when the reduction is strong enough to change the voice. Keep the limits and the "audible" threshold as working values tuned by listening.
- [x] **7b.02 — Show a spectrogram.** Draw a chapter's spectrogram in the editor beside the waveform, cached and read in chunks like the peaks so long chapters stay responsive. Give its selection the same keyboard access and words for screen readers as the waveform's.
- [x] **7b.03 — Repair a selected range.** Turn down a selection by a set amount, replace it with matching room tone, or rebuild a very short span from the audio on either side. Each repair is an edit over the untouched take, auditioned with its surroundings before it is kept.
- [x] **7b.04 — Repair mouth clicks.** Find short clicks and lip smacks between and inside words, and repair them without dulling the consonants around them. List what was found and repaired so each can be heard before and after, and kept or undone one at a time.
- [x] **7b.05 — Soften plosives.** Find the low-frequency bursts of p and b sounds and reduce only the burst, leaving the rest of the word unchanged.
- [x] **7b.06 — Lower breaths.** Find breaths and turn them down by a set amount instead of cutting them, so the timing of the read stays as it was. Flag a breath louder than the speech around it.
- [x] **7b.07 — Remove hum.** Detect mains hum (50 or 60 Hz and its harmonics) in the room tone and remove only the frequencies found. Do nothing when no hum is found.
- [x] **7b.08 — Match pickups to their session.** Add a few bands of equalisation to the mastering preset. Offer to match a pickup's tone and level to the audio around its joins. Warn when a session's room tone differs from the others in the chapter in level or character.
- [x] **7b.09 — Suggest issues for listening.** Scan a chapter for clicks, plosives, loud breaths, noise spikes, clipping, unusually long pauses and abrupt cuts. Send each one to the pickup queue as a suggestion marked review required, which a listener accepts, repairs or dismisses. Running the scan again does not repeat a suggestion already dismissed.
- [x] **7b.10 — Warn on true peak.** When a file's sample peak passes ACX's −3 dB but its true peak is higher, say so as a warning, not a failure. Add the rule to `core/profiles/acx.json` and raise the profile's version.
- [ ] **7b.11 — Test every repair against known defects.** Add generated fixtures with known noise, hum, clicks, plosives and breaths and the expected result of each repair. Then try each repair on the owner's own narration (Recording A, B…) and record what a person heard, kept apart from what the tests measured. Started 2026-12-20: the generated half is done (`core/tests/repairs.rs`): each repair against a clean original, with expected results as working values. It found that hum removal also takes away a voice held on a mains harmonic (`docs/phase-07b-evidence.md`). On 2026-12-20 every repair was tried on the owner's narration (`core/examples/listening_kit.rs`): measured, with a listening kit made; on real speech the finders fire 1 to 43 times a minute, and the hum notch rings after words. The owner's half, heard, is open.

**Gate.** On the generated fixtures, each repair reaches its expected result and leaves speech within a set difference of the clean original. A real home recording that fails the noise floor passes after repair, and a proof-listener judges the voice natural. Every repair is undone correctly after reopening, and no take is changed.

## Phase 08 — Windows pilot and release

**Depends on** Phases 07 and 07b.

**Result** A first production build validated on a realistic book and clean Windows installations.

- [ ] **8.01 — Run the two-chapter pilot.** Have a first-time author-narrator and a working narrator produce the same short package offline, using different microphone paths. Include manuscript import, room tone, a retake, a pickup, proofing, and delivery. Record friction and failure points by task.
- [ ] **8.02 — Test long recordings and long books.** Run sustained capture and use an eight-finished-hour corpus and 300-page script. Time opening, scrubbing, rendering, and re-exporting. Check memory, disk growth, and the ability to finish a session with limited free space. Started 2026-12-04: an eight-hour book of generated audio with a 300-page manuscript (`narrate-project demo-book --hours 8`) timed in the release program (`tools/dev/time-long-book.mjs`); mastering, encoding and checking now run several at once, so the package went from 468 s to 83 s on the development computer (`docs/phase-08-evidence.md`). Then the warnings for little free disk (2026-12-05, `core/src/space.rs`): the book's page and the booth say how much recording fits when under an hour, and the delivery panel whether mastering and the package fit; checked through the program on a 1.5 GB virtual drive (the booth's with the generated test signal). Sustained takes on 2026-12-21, from a generated input (`core/examples/sustained_take.rs`): an hour in real time at 48 and 96 kHz and takes filled to a WAV's 4 GB, every sample right; a take at that limit now ends well and is warned of. The long book timed again with phase 07b's tools; the click search runs on several cores. Real recordings, a sustained take from a real microphone and a typical laptop are still open.
- [ ] **8.03 — Run recovery scenarios on the packaged app.** Test an unplugged mic, a full disk, a crash during save, a crash during export, and recovering from a copied project. Verify prior commits and previous export versions survive. Started 2026-12-04: five faults found and fixed (a failed save, a change cut off in the journal, masters recorded only at the end, a kept file's "copied" record, the package's move refused while a file was briefly open); real processes killed while saving, mastering and making the package in `core/tests/recovery.rs`, and the release program killed while mastering and making the package and a copied project opened, 20 of 20 (`tools/dev/drive-recovery.mjs`, `docs/phase-08-evidence.md`). Then a disk that really fills, on a 1.5 GB virtual drive: five more faults fixed (opening on a full disk, a take's recovery, a failed save left in memory, a take reported empty), and changes, recording, mastering and the package each ran out of room and lost nothing finished (`a_disk_that_really_fills_loses_nothing_finished`). Then a full disk through the release program's window: four window faults fixed (a kept change shown as failed, "Saved" said over the warning, closing on a full disk, mastering that stopped part way), 20 of 20 twice (`tools/dev/drive-full-disk.mjs`). Then an unplugged input (2026-12-05), with the test signal unplugged in a development build: an input that goes quiet without an error and one lost while only listening are now noticed, and a WAV's pad byte is counted in its header; 24 of 24 twice (`tools/dev/drive-unplug.mjs`). A real microphone unplugged is still open (the owner's).
- [ ] **8.04 — Confirm delivery calibration.** Compare a sample of pilot MP3s with ACX Audio Lab. Document discrepancies by rule. Conduct an end-to-end proof-listen and confirm credits, metadata, chapter order, sample, room tone, and changed joins. Record whether the evidence is local, Audio Lab, or an authorized live submission.
- [ ] **8.05 — Verify accessibility and keyboard workflow.** Test keyboard-only navigation, focus return to the manuscript, control labels and states, text scaling, and visible status during capture and export. Resolve issues that prevent a narrator from completing the core session. Started 2026-12-05: every screen but the booth checked by script (`tools/dev/drive-a11y.mjs`): the suite's checker 0 failures, Tab round every control with a visible focus, text at 200% and 400%, focus back on the button after closing a panel; three faults fixed (the navy bar at 400%, long paths, a verdict left on the status line), 59 of 59 three times (`docs/phase-08-evidence.md`). The booth on 2026-12-06 (the test signal, with the owner's go-ahead): passes the same checks; a fourth fault fixed (the file checker lost the keyboard's place when it drew its results again), 68 of 68 three times. Again on 2026-12-20, after phase 07b's editor groups: one fault fixed (the repair group too wide at 400%), 68 of 68 three times. The person's checks (NVDA, keyboard-only session, Windows text size, high contrast) are still open.
- [ ] **8.06 — Package and document the release.** Resolve the release name, installer identity, signing, and redistribution notices. Verify clean install, update, and uninstall under normal user conditions. Test that existing projects still open after an update and document backup, recovery, and the ACX upload handoff. Started 2026-12-04 at the owner's request, before the phase 07 gate: the per-user NSIS installer with the encoder beside the program, built by `tools/build-installer.ps1` only from a clean, tagged commit, and installed, reinstalled and uninstalled on the development computer (`docs/phase-08-evidence.md`). A version update (0.0.1 to 0.0.2, a book opened and changed in each) passed on this computer on 2026-12-05 (`tools/dev/drive-update.mjs`), also with the program open and mastering (`--open`). The program now saves the book however it ends, the installer's close included, and the installer checks that it replaced the program file (2026-12-05, `--open-idle`). Backup and recovery, and the ACX upload handoff, are written (`docs/backup-and-recovery.md`, `docs/acx-upload.md`, 2026-12-05) and ship beside the program as web pages. On 2026-12-06: the update through the installer's own pages (both answers to "Already Installed", 26 of 26 each), and a program file that cannot be replaced (the installer gives up with exit code 2 and the old program stays); one fault fixed, Settings, Apps showing the new version after a refused update (`tools/dev/drive-locked-update.mjs`, 18 of 18 three times). Clean install, Windows 10, a standard account and signing are still open.
- [ ] **8.07 — Record the release evidence.** Tag the build and capture tested versions, hardware, fixture results, pilot findings, known limits, and sample reports. Resolve any open data-loss or incorrect-export issue before release. Mark live retailer acceptance separately if it has been verified for an authorized title.

**Gate.** Two pilot users can finish the full workflow on a clean Windows install. Recovery and portable-project tests pass, and a complete package can be checked, proofed, exported, and revised.

## Phase 09 — Optional offline manuscript alignment

**Depends on** Phase 06 proofing and a stable Windows desktop release.

**Result** Automated suggestions that feed the existing human proofing workflow.

- [ ] **9.01 — Evaluate local models.** Benchmark a candidate such as whisper.cpp for accuracy, speed, installed size, memory, and redistribution terms. Include fictional names, different accents, quiet reads, and changed script revisions.
- [ ] **9.02 — Add an optional local worker.** Run recognition chapter by chapter with progress, pause or cancel, and resumable jobs. Keep UI and recording responsive. Start, record, and proof manually without the model installed.
- [ ] **9.03 — Align recognition to approved text.** Use timestamps and stable paragraph references. Suggest likely omissions, inserts, repeats, and long gaps with a confidence indication and an auditionable range.
- [ ] **9.04 — Send suggestions to the pickup queue.** Let the reviewer accept, dismiss, or correct each suggestion and preserve the source revision. Avoid duplicate suggestions when rerunning a chapter. Resolve uncertain mappings through manual review.
- [ ] **9.05 — Validate accuracy and privacy.** Measure useful detections and false alerts using a set scored by humans, and record job time and model version. Verify the workflow with network access disabled. Keep the real recorded voice as the production audio.

**Gate.** The feature improves review on the pilot set, can be disabled, and leaves final editorial approval with the listener.

## Phase 10 — Wider distribution

**Depends on** Phase 07 profiles and package delivery.

**Result** Tested destinations released individually from the same archival masters.

- [ ] **10.01 — Add route-aware packaging.** Keep one source edition and assign a single delivery route per outlet. Version rules by destination and route. Test destination-specific files rather than treating a stricter rule from one route as universal.
- [ ] **10.02 — Add Spotify for Authors.** Verify accepted audio formats, chapter structure, levels, spacing, cover, and sample guidance against the intake route. Test an ordered two-chapter package with separate credits and preview.
- [ ] **10.03 — Add Google Play Books.** Verify manual upload formats and sequence first. Add automated-feed naming only when that flow is in scope and tested separately. Confirm the preview and chapter rules for the chosen route.
- [ ] **10.04 — Add Kobo Writing Life.** Validate MP3 and per-file and total size limits. Include a separate optional preview and test presentation order.
- [ ] **10.05 — Add Author’s Republic.** Verify the distinction between its track limits and its published direction to split longer chapters. Implement route-specific spacing and sample rules only after confirming and testing the intake.
- [ ] **10.06 — Verify Voices by INaudio intake.** Confirm the current detailed sheet in the partner account, test supported compressed and lossless options, and document the exact delivery route. Offer a generic handoff until the preset passes a package test.
- [ ] **10.07 — Verify Apple Books and library partners.** Implement only verified partner-specific handoffs. Account for outlets already served by ACX or an aggregator and test metadata, previews, file order, and any route-specific splits.

**Gate per destination.** Pin the published or authorized partner rules and record evidence from a complete representative package. Label a preset provisional until that evidence exists.

## Phase 11 — macOS and specialist features

**Depends on** Stable Windows recording and delivery.

**Result** Platform parity on macOS, with specialist features driven by actual production needs.

- [ ] **11.01 — Port capture and playback to macOS.** Verify CoreAudio device selection and microphone permissions, native and project rate conversion, headphone cueing, latency, and interruption recovery. Exercise real hardware. What the current code needs for macOS, found by reading it on 2026-12-05 (nothing built on a Mac yet): `docs/macos-port.md`.
- [ ] **11.02 — Package and test macOS.** Verify clean installation, signing and notarization for the chosen distribution, offline use, Windows project interchange, and round-trip export measurements on supported hardware.
- [ ] **11.03 — Improve import and restoration where needed.** Evaluate PDF with extractable text and a reading-order preview. The spectrogram, breath attenuation and de-clicking moved to phase 07b (2026-12-18); here, evaluate any further restoration that real pilot defects call for, such as de-reverb or rebuilding clipped peaks, and confirm that repair leaves the surrounding read natural.
- [ ] **11.04 — Evaluate specialist workflows separately.** Consider DAW marker interchange, multiple human narrators, billing or session timers, and accessible talking-book delivery such as EPUB 3 media overlays or DAISY. Give each feature its own intake requirements and test instead of assuming a shared retail export covers it.

**Gate.** A macOS user can deliver the same benchmark book from a project copied from Windows, with successful capture, recovery, pickups, and ACX checks.

## Checkpoint to carry between builds

At the end of a work session, record the last verified task ID, build or commit if applicable, evidence, any open blocker, and the next unblocked task. Keep **implemented**, **verified in a test**, **verified on real hardware**, and **verified with a retailer** distinct where they apply. This lets someone resume from the last proven result.
