# Phase 04 evidence: the recording booth

## Stage 1, the engine (2026-11-27)

The recorder and takes in the project, with no window yet. Stage 2 is the booth window (device setup, meters,
monitoring, keys and pedals, room tone and checkpoint screens). Everything here is tested with a generated signal;
nothing was recorded from a person's microphone.

| Task | State | Evidence |
|---|---|---|
| 4.01 Device setup | **Done in the window; real input not yet tried** | See stage 2 |
| 4.02 Bounded capture path | **Done, tested** | `core/src/record.rs`: the device callback only meters and copies one channel into a preallocated 10-second ring; a writer thread writes the WAV (header every second, to disk every five). Takes are entered before recording with time, device, section, locked revision and sample rate, and never changed after (`takes.rs`) |
| 4.03 Playback and monitoring | **Done in the window; needs real hardware** | See stage 2 |
| 4.04 Recording state and levels | **Done** (engine and window) | See stage 2 |
| 4.05 Room tone | **Done in the window; listening back not yet heard** | See stage 2 |
| 4.06 Text positions | **Done** (engine and window) | Anchors (passage and frame, one per passage per take), journaled as they are placed; from a passage to its audio (`audio_for`) and from a place in the audio to its passage (`passage_at`); set-aside takes skipped |
| 4.07 Fast commands | **Done in the window; no pedal tried yet** | See stage 2 |
| 4.08 Capture failures | **Done** (engine and window) | A lost device or a full disk ends the take with the audio so far and the reason; frames lost to an overrun are counted and marked at their place; a take left open by a crash is recovered on opening, keeping its anchors, without changing the original file. Recovery options shown in the window are stage 2 |
| 4.09 Checkpoint | **Done** (model and window) | A take can carry a checkpoint review (pending, approved, needs work) and notes, apart from the retail sample |

## Tests

- `record.rs` (6): record, pause, resume and stop are exact to the sample; one channel of a stereo device; overruns
  counted and placed; a lost device and a full disk end the take with what is there; the test signal records in real
  time.
- `takes.rs` (3): a take with anchors and an issue mark; a crash during a take recovered on opening (anchors replayed
  from the journal, every frame recovered, the header shown to have lagged); room tone, checkpoint and set-aside
  surviving a crash.
- `prototype/tests/take_crash.rs`: `narrate-proto record-take --synth` records into a project, placing a passage every
  half second, and is **killed** (TerminateProcess) after about 2.7 seconds. On opening: the recorder had reported
  123,784 frames; 132,843 were recovered (2.77 s) although the header said 96,521; every recovered sample is the test
  signal; all 6 anchors were kept; the original take file was unchanged; a second open finds nothing more to recover.
  **Corrected on 2026-11-27 (phase 06):** the test compared the recovery with the frames handed to the writer, which
  claims too much. Frames still in the ring between the device and the writer when the program is killed (a few
  milliseconds' worth) are lost; only frames the writer has written are certain to survive. Under the load of the
  whole test suite running at once, the writer was behind and the test failed. The recorder now also counts the
  frames written (`Levels::written_frames`); the test checks that every frame written was recovered, and prints how
  many handed over were not (in the runs since: none; handed over 122,838, written 122,050, recovered 131,765).

## On real hardware

Not yet. `narrate-proto record-take PROJECT` records from a real input with the same recorder (TESTING-TODO,
phase 04). The window's device setup comes in stage 2.

## Next (as stage 1 ended)

Stage 2: the booth window (4.01, 4.03, 4.04, 4.05, 4.06, 4.07, 4.09 on screen), then the gate on both hardware paths
with the owner.

## Stage 2, the booth window (2026-11-27)

The booth opens on the Book tab, above the section's text, so the narrator reads where they always read. Its live
part (the state, the meter and the buttons) stays at the top while the text scrolls.

- **Input and output (4.01).** The computer's inputs and outputs are listed with their rate and channels; the person
  chooses the microphone or interface, the channel the microphone is on, 24 or 16 bits, and the output for listening
  back and monitoring. One channel is recorded as mono at the input's own rate; when that differs from the project's
  44,100 Hz the window says so ("Takes keep the input's own rate, labelled; they are converted when the chapter is
  mastered"), and a 16-bit input recorded as 24-bit is said to hold 16-bit detail. The input is only opened when the
  person asks: opening the booth never turns on a microphone. The choice is remembered (`booth.json` in the program's
  settings folder, not in the project).
- **Listening back and monitoring (4.03).** Each take plays from the start, from a place chosen on a slider, from a
  passage ("Listen from here"), or from an issue mark; Pause remembers the place and Carry on resumes from it.
  "Hear the input in headphones" sends the input to the output through a small ring of its own (`attach_monitor` in
  the recorder): it can drop audio from the headphones when the computer is busy, never from the take, and it is off
  until asked for. When the output cannot run at the input's rate, the window says monitoring is not available and
  suggests the interface's own headphone output. Listening back never reaches a recording.
- **State and levels (4.04).** "Not listening", "Listening, not recording", "Recording this section", "Paused at
  1:23.4", "The take ended: ..." are words on the state line, announced when they change. The meter shows level and
  peak as bars and in words ("Peak −6.0 dBFS. Level −9.0 dB. No clipping."); while recording, the time, the take's
  highest peak and its headroom, and any audio lost because the computer fell behind. A recording booth has a red edge
  and background, a paused one amber; the words say the same.
- **Room tone (4.05).** "Record room tone" records a take kept apart; each has its microphone, gain and position, an
  approval ("I listened to it: it is clean room tone to use"), listening back, and its level measured from the file
  next to ACX's −60 dB RMS noise floor, in words.
- **Text and audio (4.06).** Starting a take marks the passage in focus as its start; "Passage in focus starts now"
  and "Next passage" mark more as the reading goes on. A marked passage offers "Listen from here (take 1, 0:01.2)"; an
  issue mark offers "Go to the passage and listen", which shows the passage and plays from two seconds before. The
  reading place is the same one the workspace keeps.
- **Keys and pedals (4.07).** R record, P pause or carry on, S stop, M mark an issue, A mark the passage in focus, N
  next passage, from anywhere on the Book tab while the booth is open, never while typing in a field, list or note.
  Each can be changed by pressing Change and then the key or pedal; Tab, Enter, Escape and the arrows cannot be taken.
  Buttons name their key and carry `aria-keyshortcuts`.
- **Failures (4.08).** A take that ends by itself (the input lost, the disk full) is finished in the project with the
  audio so far and the reason, said once. After the program stops mid-take, opening the project shows "Recovered after
  the program stopped" with the recovered length, Listen and Set it aside; earlier takes are untouched.
- **Checkpoint (4.09).** Any take can be made the checkpoint excerpt with a review (not reviewed yet, approved, needs
  work) and notes on the setup; "Check its file" sends it to the Check files tab. It is kept apart from the retail
  sample.
- Takes can be set aside (the file is kept) and kept again. Every take is measured from its file: headroom, level,
  samples at full scale.

### Driven in the window

`tools/dev/drive-booth.mjs` drives a development build through the booth's own buttons and keys, with the generated
test signal in place of a microphone (`dev_booth_test_signal`, development builds only; no one was recorded). It
imports the benchmark, locks it, opens the booth and then: R typed in the search field does not record; R records;
N marks the next passage; M marks an issue; P pauses and P carries on; S stops. The take is complete in the project,
holds about two seconds, has its two passages marked in order (the first at frame 0), an issue and a pause, the test
signal's device and the locked revision, and is measured from its file. A key is changed as for a pedal (Page Down).
Room tone is recorded, given its setup and approved; a checkpoint review is saved; the take goes to Check files. The
state stays in view while the text scrolls. **All 29 checks pass.**

The script ends with a take recording. The program was then **killed** (Stop-Process -Force), started again and
driven with `after`: the project opens, "Recovered after the program stopped" is shown, the take is marked recovered
with its copy, every frame up to the kill was recovered past where the header had reached (3,714,811 frames against
a header at 3,685,996 in the last run), its two passage marks are kept, and the earlier takes are untouched. **All 7
checks pass.**

Not driven, to keep the test silent: listening back and monitoring (they make sound). Listening uses the same player
the checker's playback scenarios already drive.

Also tested: the recorder's monitor ring (on only when asked, never changing the take) and the take's highest peak
(`record.rs`, 7 tests); a booth take from the test signal with anchors, a pause and an issue, the input refusing to
change mid-take, monitoring refused for the test signal with the reason (`app/src-tauri/src/booth.rs`); the booth's
words, times, format labels, keys, collisions and typing (`app/src/boothview.test.ts`, 5 tests).

### Accessibility

The suite's checker on the booth while recording, with the setup open: **0 failures**; the one review item is the
inactive tab's `tabindex="-1"` (the ARIA tabs pattern, as in phase 03). Colours measured: recording edge #b44248
4.26:1 on the track and 5.51:1 on white (white on the Record button 5.51:1); paused edge #8b5918 5.93:1; text on the
recording and paused backgrounds 12.2:1 and 12.8:1; meter level #5a6980 4.31:1, peak #1d7454 4.41:1, near full scale
#8b5918 4.58:1, after clipping #b44248 4.26:1, each on the #dce3eb track. Left for a person: NVDA, keyboard only.

Screenshots: `docs/evidence/phase-04-listening.png`, `phase-04-recording.png`, `phase-04-takes.png`,
`phase-04-recovered.png`.

### Not yet done: real hardware (the gate)

> Record, stop, and resume a chapter against its script on both hardware paths. Reopen successfully after a forced
> interruption and verify that headroom, recorded room tone, and source position are inspectable.

In the window, with the test signal: recording, stopping and resuming against the script, reopening after a forced
interruption, and headroom, room tone and source positions all inspectable. **Not done:** the two hardware paths (a
USB microphone and an audio interface), monitoring latency, a device unplugged mid-take, listening back, and a pedal.
Those need the owner at the microphone (TESTING-TODO, phase 04). 4.01, 4.03, 4.05 and 4.07 stay unticked until then.

## The take's waveform while recording (2026-12-03)

The owner recorded the benchmark book on a USB microphone (Shure MV7, WASAPI, 48 kHz) and found nothing in the booth
showed the take arriving except the narrow meter: recorders are expected to draw the waveform as it records. Added to
4.04 at the owner's request:

- **Implemented.** While a take records, the booth draws its last 30 seconds, newest at the right, one column per tenth
  of a second, each the highest peak the meter read over that time (`trailAdd` in `boothview.ts`; a slow read spreads
  its peak over every column it covers, so no peak is lost; paused time adds nothing). Mirrored about a centre line on
  the meter's scale (−60 dBFS to full), a mark every five seconds of the take. The same in words, announced when it
  changes: "Sound is reaching the take", or after five seconds with no peak above −45 dBFS, "Nothing louder than
  −45.0 dBFS for the last 5 seconds. If you are reading, check that the microphone is on and the right input is
  chosen." Colours on its white background: waveform #2f4a6d 9.05:1, centre line and marks #5a6980 5.57:1.
- **Verified in a test.** `boothview.test.ts`: columns, no lost peak, a new take starting again, the words and the
  five-second threshold. Type check and the page's 29 tests pass; the window builds.
- **Not verified:** the drawing itself in the running window. The drive script opens the booth's input, so it waits
  for the owner's go-ahead; the owner's next take is the first look at it.

The same session, measured from the take files with `narrate-check` (not listened to): four takes, Prologue 0:44
(−26.7 dB RMS, the end 0.01 s after the last sound), a 2-second near-silent Prologue take (−87.7 dB RMS, a false
start), Chapter One 2:07 (−24.4 dB RMS), Chapter Two 1:17 (−24.3 dB RMS, 0.3 s before the reading). No peak or
noise-floor failure. This is one hardware path recorded, not the gate: the interface path, monitoring, unplugging and
a pedal are still to do.

**Seen by the owner (2026-12-03):** the waveform draws while recording. The owner also found the booth scrolled away
with the text: with the editor or proofing panel open (they stay open between sessions), the booth scrolled with the
page so it never covered the editor's waveform. Now the booth stays pinned while it records a take itself (a punch-in
or pickup the editor started still scrolls), and passages brought into view stop below the booth at its real height
rather than a fixed 240 px. Checked on a copy of the page in a browser, editor open and closed: the booth stays at
56 px from the top with the page scrolled 2,056 px. Not yet seen in the window with a real take.

## Next

The owner's hardware session for the gate. Then phase 05, editing and retakes.
