# Tests only a person can run

The automated tests (`RUN TESTS.bat`) cover what a computer can check alone. These need a person, a microphone, or
ears.

## Phase 00 (open now)

- [ ] **USB microphone (0.04).** Run `TEST MY MICROPHONE.bat` with the Shure MV7. Note what `device_format` says,
      the levels, any `overrun_samples`, and whether the playback sounds right (no clicks, right speed and pitch).
- [ ] **XLR interface (0.04).** The same through an audio interface, choosing the input the mic is plugged into with
      the channel question. Note the interface's name and its formats from the `devices` list.
- [ ] **Unplug during a take (0.05, 4.08 groundwork).** Start a 30-second `record` from the USB mic and unplug it
      halfway. The summary should show `interrupted` with the reason, and the WAV should hold the audio before the
      unplug. Note what happened.
- [ ] **Listen to the round-trip MP3s (0.06).** `narrate-proto fixtures target\fixtures`, then
      `narrate-proto mp3-roundtrip` on the chapter-shape file and on a speech take; listen to both at normal speed.
- [ ] **The benchmark (0.07).** Run the tasks in `docs/benchmark.md` in a narration tool's trial and in one adjacent
      tool, filling in the record sheet.
- [ ] **Speech fixtures (0.08).** Record the benchmark script on the USB and the XLR path, 30 seconds of room tone
      first, into `fixtures/speech/` (kept out of the repository).
- [ ] **Fresh-clone build (0.02 gate).** On a second computer, or after the first push, clone and double-click
      `OPEN NARRATE.bat`.

## Phase 01 (the checking engine)

- [ ] **Real finished chapters.** Drag a folder of a real audiobook's finished MP3s onto `CHECK FILES.bat`. For each
      finding, listen at the place it gives: is the problem real? Is anything you can hear missing from the report?
      Note especially the noise floor's chosen region and the head and tail times.
- [ ] **A real voice's edges.** On a few chapters with soft first words, breaths before the first word, or a page
      turn in the room tone, compare the head and tail times with where you hear the reading start and end.
- [ ] **ACX Audio Lab (2.05, but worth starting now).** Upload the same files to Audio Lab and write down its RMS,
      peak and spacing beside ours (`--json` gives the unrounded values). Any difference over 0.1 dB is a finding.

## Phase 02 (the checker preview)

- [ ] **Hear it.** Open a real chapter, press **Listen** on a few findings and **Play from the start**: is it the
      right place, the right speed and pitch, and do Escape and **Stop playback** stop it?
- [ ] **Drop and pick.** Drop a folder, then single files, on the window; use both pickers; try a folder with a cover
      picture and a text file in it.
- [ ] **Save both reports** to Documents and open the PDF in your usual reader. Is anything missing or hard to read?
- [ ] **Keyboard only.** Add files, choose a mode, give roles, reorder, check, open a file's checks, listen and save,
      all without the mouse. Is the focus always visible, and where you expect it after each step?
- [ ] **NVDA.** The verdict is read when a check ends; headings make sense (h2 sections, h3 groups, h4 files); each
      status is read as a word; the role menus are named for their file.
- [ ] **Windows high contrast.** Every state still shows.
- [x] **ACX Audio Lab, one real file (Recording E)**: every value matches (2026-11-27).
- [ ] **ACX Audio Lab, the comparison set (2.05)**: `narrate-proto comparison-set` into an empty folder, upload the
      eleven MP3s, and bring back Audio Lab's report; [docs/audio-lab-comparison.md](docs/audio-lab-comparison.md).
- [ ] **Clean install and offline (2.06)**: [docs/clean-install-test.md](docs/clean-install-test.md).

## The owner's narration (labels as in docs/phase-02b-real-narration.md; the key is private)

- [ ] **Recording C, 20:29.6**: is the sound just after the last word a cut-off word, a click, or nothing?
- [ ] **Recording C, 2:45**: the peak at −2.93 dBFS. Audible distortion, or just a loud word?
- [ ] **Recording F, 1:03.5 and the other 31 stretches**: the digital silence. Do the gaps sound like dropouts?
- [ ] **Recording B**: room tone at −99 dB. Do the pauses sound natural, or does the background vanish between
      sentences (a gate or heavy noise reduction)?
- [ ] **Each recording's noise-floor region** (in the JSON report): is it really room tone, with no breath or noise?
- [ ] **Each head and tail**: does the reading start and end where the report says (to about a hundredth of a second)?

## Phase 03 (book projects)

- [ ] **Your own manuscript.** Make a project and import a real manuscript (Word or EPUB). Are the chapters right? Is
      everything that should be flagged flagged, and nothing else? Correct a section in the preview and import.
- [ ] **Read a chapter at the microphone distance** with the text size and colours you would use: is it comfortable?
      Do the arrow keys and Page Up and Page Down do what you expect?
- [ ] **Close and reopen** the program: does it come back to the same passage?
- [ ] **Notes**: add a pronunciation note with a clip; is it clear at a glance which words are notes and which are text?
- [ ] **A revised manuscript**: import a second version with a few edits; is the list of changes right?
- [ ] **NVDA and keyboard only** on the Book tab: the tabs, the outline, the passages, the note form.

## Phase 04 (recording)

- [ ] **Record a take on your own microphone** from the command line (no window yet), for example 30 seconds of
      reading into a test project: `narrate-proto record-take PROJECT --seconds 30 --anchor-every 5 --progress`.
      Does it play back cleanly, at the level you expect? Is the device's name, rate and format right in
      `project.json`?
- [ ] **Unplug the microphone during a take**: the take should end with the audio so far and say the device was lost.
- [ ] **The booth on your microphone (the phase 04 gate).** Open a project, open the recording booth, choose your
      microphone and its channel, and press Use these. Does the meter move with your voice, and do the words match
      what you see? Record part of a chapter with the keys (R, N as you go, M at a slip, P, P, S). Then listen back
      from a marked passage and from the issue mark: does it land where you read it?
- [ ] **Both hardware paths**: once with a USB microphone and once with an audio interface (and its channel 2 if you
      use it).
- [ ] **Monitoring**: turn on "Hear the input in headphones". How long is the delay? Is it usable, or do you prefer
      your interface's own headphone output?
- [ ] **Room tone**: record a minute, listen back, give its setup, approve it. Is the level it shows believable?
- [ ] **A pedal**: give an action to your pedal (Change, then press the pedal). Does it work while you read?
- [ ] **Unplug the microphone mid-take** in the window: does it say the take ended and keep the audio? (The program's
      side is checked with the test signal, both when a driver reports the loss and when the sound just stops: it says
      so at once or after two seconds. Note which your microphone does, and how long it took. Then unplug it while only
      listening: the booth should say the input stopped.)
- [ ] **NVDA and keyboard only** in the booth: the state line, the buttons, the takes list.
- [ ] **A retake by punch and roll (the phase 05 gate).** Record part of a chapter, open "Edit the audio", put the
      cursor at a pause just before a sentence and press Punch and roll. Do you hear the three seconds before it in
      your headphones, and can you come in on time? Press Stop: does the join sound clean? Does it say whether the cue
      reached the microphone? Then Undo, close the program, open it again and Undo again.
- [ ] **A pickup, longer and shorter.** Select a sentence, record a pickup reading it a little slower, hear both joins,
      accept it. Then undo and do it again, reading faster. Do both joins sound clean, and does the rest of the chapter
      play as it did?
- [ ] **Room tone at a join and at the chapter's start**: can you hear where it was put?
- [ ] **The comparison tasks (5.09)**: time a routine retake and a pickup with the benchmark script; note how many
      actions each took and whether you lost your place in the text.
- [ ] **NVDA and keyboard only in the editor**: the waveform's words as the cursor moves, the edit buttons, the lists.
- [ ] **Proof both benchmark chapters (the phase 06 gate).** Record both chapters, make their edits, and have a second
      listener open "Proof-listen": listen at normal speed and faster, press I at each problem, write the words to
      read. Is the faster speed comfortable, with the voice natural? Does I land close enough to the problem?
- [ ] **Hand off the pickup list**: export the packet; open pickups.csv in a spreadsheet and pickups.txt; are the times
      and words enough to find each place? Do the clips play?
- [ ] **Fix and verify**: Record its fix for each pickup, hear both joins, accept, then Go and listen and Verify. Sign
      off both chapters and the book; edit something and see the signoff say it no longer stands.

## Phase 07 (mastering and delivery)

- [ ] **Look at the Deliver panel** (Book tab, "Master and deliver"): built 2026-11-30 but never opened. Can every
      part be reached by keyboard, and does NVDA read the states, the package's readiness and the progress?
- [ ] **Listen to the Delivery preset on your own voice**: "Listen as mastered" against "Listen unprocessed", levels
      matched, each stage bypassed in turn. Is anything audibly changed that should not be?
- [ ] **The suggested level on a real chapter**: does the trim land the file near −20 dB RMS, and are the program's
      working values right (the limiter 1 dB under ACX's −3 dBFS; more than 6 dB of limiting flagged as audible)?
- [x] **A real voice round trip (7.10)**: run on 2026-12-21 on Recordings A, B and D with your go-ahead; all three
      passed, a cut between two pauses included (`docs/phase-07-evidence.md`). Left for you: B and D needed 6.7 and 7.7 dB of limiting, which the program
      flags as possibly audible. Listen to their loudest moments as mastered.
- [ ] **ACX's cover page**: read https://help.acx.com/s/article/what-are-the-specifications-for-creating-the-cover-art-associated-to-my-audiobook
      and confirm the cover rules in `core/profiles/acx.json` (then set `verified`, make them fail rather than warn, and
      raise the profile's version).
- [ ] **The phase 07 gate**: a two-chapter package with separate credits and a retail sample; a proof-listener
      approves it; one chapter replaced without disturbing the rest; the package through ACX's own upload checks.

## Phase 07b (repair and clean-up)

- [ ] **Noise reduction on your own room (7b.01)**: master a chapter recorded in a noisy room with the reduction and
      the expander on, then listen as mastered against bypassed. Does the voice sound changed, and do the gaps sound
      natural? The 1 dB "voice changed" flag and the reduction's limits are working values until this is heard.
- [ ] **Each repair on your narration (7b.11, second half)**: the kit is ready (2026-12-20):
      `fixtures/private/listening-kit/README.md` is the listening sheet, with clips for every repair on Recordings A
      to F, weakest to strongest, and the mastered stretches. You listened to a short set (`listen-first/`, 14 clips)
      on 2026-12-20: clicks barely heard or not at all, and no difference heard before and after any plosive or
      breath repair, or noise reduction. So the repairs leave your voice as it was (heard), but whether each thing
      found is worth flagging could not be told by ear. The finders' thresholds stay as they are (everything they
      find is review required); still needed: one listener with good hearing, on full-range headphones, through
      `listen-first/` 01 to 08, 16 and 17 (the loudest clicks in Recordings F and D, found once the click finder
      was corrected at 44.1 kHz on 2026-12-21), and 15 (Recording F's loudest click against the speech, 15 dB under it, found once
      clicks were ranked that way on 2026-12-21).
- [x] **Hum removal rings after words (found 2026-12-20)**: decided 2026-12-20 with the owner, who heard no
      difference between the masters: hum is removed only when its lines together reach −75 dBFS
      (`hum::REMOVE_FROM_DB`). D's and F's hum (−87 and −82 dBFS) is left alone, so there is no notch to ring.
- [ ] **Hum removal on a low voice (7b.11 finding)**: on generated audio, a voice held near 120 Hz lost 2.4 dB of
      one band and 0.8 dB of level with the 60 Hz hum (or near 100 Hz with 50 Hz mains). If your voice sits there,
      is the loss heard? If so, hum removal needs changing before release (to be agreed).
- [x] **The booth after the recorder fix (2026-12-20)**: `tools/dev/drive-unplug.mjs` (the test signal, no
      microphone) run with your go-ahead, 24 of 24 three times (`docs/phase-07b-evidence.md`).
- [ ] **True peak against ACX Audio Lab (7b.10)**: for a file the program warns about, does Audio Lab see a peak over
      −3 dB? Until known, the true-peak rule stays a warning.

## Phase 08 (accessibility, 8.05)

- [ ] **A whole session with NVDA and the keyboard alone**: open the book, read a chapter, record a take (R, N, M, P,
      S), punch in, log and fix a pickup, sign off, master and make the package. Is every state read in words, and is
      the focus always where you expect it, above all back on the manuscript after recording?
- [ ] **Windows' own text size at 200%** (Settings, Accessibility, Text size) and **high contrast**: every screen,
      the booth included. Is anything cut off, overlapping or shown only by colour?
- [ ] **The status while recording and while making the package**, heard with NVDA: often enough to follow, never so
      often it talks over the reading?

## Phase 08 (the installer)

- [ ] **Install it yourself, by hand.** Run `app\src-tauri\target\release\bundle\nsis\OpenStage Narrate_0.0.1_x64-setup.exe`
      (or build it with `tools\build-installer.ps1`). Go through every page with the keyboard and NVDA, then open
      Narrate from the Start menu and open your book. Windows may warn that the program is unsigned.
- [ ] **A clean computer** (Windows Sandbox will do), a standard account, offline: `docs/clean-install-test.md`.
- [ ] **Windows 10**, if one is available: does the installer bring WebView2 when it is missing?
- [ ] **Signing**: decide whether to buy a code-signing certificate, and which kind, before a public release.
