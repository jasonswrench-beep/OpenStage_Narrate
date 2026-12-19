# Phase 07b evidence: repair and clean-up

Kept apart, as everywhere: implemented, verified in a test, verified on real hardware, verified with a retailer.
Everything here so far is tested with generated audio. Nobody was recorded and nothing was listened to.

## 7b.01 Reduce steady room noise: implemented, verified in a test and in the window (2026-12-18)

**Engine.** `core/src/denoise.rs`:

- The noise is learned from room tone: the mean power in each band of 43 ms Hann frames. The loudest tenth of the
  frames is left out, so a stray sound in the room tone does not count as noise. At least 0.5 s and at most 30 s of
  room tone are used.
- The noise reduction works in frames three-quarters overlapped. Each band gets a Wiener gain from its
  signal-to-noise ratio, smoothed from frame to frame with Ephraim and Malah's decision-directed estimate, which keeps
  the leftover noise from warbling. No band is turned down further than the preset's limit.
- The downward expander opens quickly and holds for 60 ms before it closes, so word endings and breaths are not
  chopped.

`realfft` (already in the program through rubato) does the transforms. `NOTICE` says so.

**In the chain.** `core/src/mastering.rs` runs the stages in this order: high-pass, noise reduction, expander,
compressor, de-esser, gain, limiter.

- Each new stage can be bypassed for listening.
- The noise reduction's delay is made up, as the limiter's is, so a master still lines up sample for sample with the
  edit.
- `learn_room` learns the room tone as it sounds after the high-pass.
- The expander's threshold is a set number of dB above the room tone's level as it reaches the expander, which is
  after the noise reduction.

**Which room tone.** `core/src/project/masters.rs` uses the newest approved room-tone take at the chapter's rate that
is not set aside.

- With none, the two stages do not run, and the suggestion says why.
- A master records the take as `room_tone`, and approving a newer one makes the master stale.
- A master also records `voice_change_db`: the change in level of the frames 20 dB or more above the noise, which is
  how much the voice itself was turned down.
- Manifest schema 7, because a schema-6 program would drop the new fields.

**Before and after.** The suggested level now gives the room tone as recorded and after noise reduction and the level
change. It flags a chapter for listening when the voice was turned down by more than 1 dB. That threshold,
`targets::AUDIBLE_VOICE_CHANGE_DB`, and the preset limits (reduction 0 to 30 dB; expander 0 to 30 dB above the room
tone, 1:1 to 4:1, at most 20 dB) are working values, still to be tuned by listening.

**Tests.**

Unit tests in `denoise.rs` (4):

- With no reduction allowed, the output is the input, in time.
- Steady noise is lowered by 10 to 12.5 dB at a 12 dB limit, and a tone above it is kept with its noise 6 dB lower.
- Room tone that is too short, or digital silence, is refused.
- The expander lowers only what is under its threshold, by exactly its range.

`core/tests/noise.rs`: a voice-like reading in white noise at −55 dB RMS, at 44.1 kHz.

- With high-pass and limiter only, the suggestion says to reduce the noise or record again.
- With noise reduction but no approved room tone, it says one is needed.
- With the room tone approved, the run printed: room tone −55.0 dB as recorded, −62.0 dB expected; voice −0.02 dB;
  trim +15.3 dB.
- The master measured room tone −62.0 dB, level −20.0 dB RMS and peak −4.9 dBFS, and had the take's length.
- The take was unchanged, byte for byte.
- A newer approved room tone makes the master stale, and this survives reopening.

Full run 2026-12-18:

- `cargo test --release --workspace`: all pass (125 unit tests, 2 timing tests ignored as always, every integration
  file, both crash tests).
- Page: Node tests 43/43; `tsc --noEmit` clean.
- Window: Rust tests 11/11.
- `npx tauri build --no-bundle` built.

**The window.** `narrate-project demo-book FOLDER --noisy` (new) makes the demo book in a −55 dB room, with an approved
room tone. `tools/dev/drive-noise.mjs` (new) drives a development build on it.

How it was run:

- The program had a fresh WebView2 folder, so the booth was never opened and no input device was listed.
- Its window was on screen two (the owner said screen two was free).
- The output was silenced, and the owner's recent-projects list was put back afterwards.

All 25 steps passed:

- Without noise reduction, the room tone would reach −39.0 dB.
- The three new fields each have a label and a hint.
- The suggestion said "Room tone as recorded: −55.0 dB; after noise reduction and the level change: about −62.0 dB"
  and the voice changed by 0.0 dB.
- Chapter One's master measured room tone −62.0 dB, level −22.4 dB RMS, voice −0.03 dB.
- Listening with the noise reduction bypassed said so.

The demo's quiet voice brings the level only to −22.4 dB with an 18 dB limit, because the room tone keeps its 2 dB
margin. That is inside ACX's range, but near its edge.

**Not done.** No real recording has been through it, and nobody has listened. Whether the voice sounds natural, and
the working values, are for 7b.11 (Recordings A, B…). One room tone serves the whole chapter: a chapter recorded over
several sessions uses the newest approved room tone, not each session's own. The box is left unticked, like 7.01 to
7.10, until a person has listened.

## 7b.02 Show a spectrogram: implemented, verified in a test and in the window (2026-12-18)

**Engine.** `core/src/spectro.rs`, built like the waveform's peaks:

- Each take's spectrogram is worked out once and cached in `edits/spectro/`. It has a column every 512 frames: a Hann
  frame of about 21 ms (1024 at 44.1 and 48 kHz), its power per bin averaged into 96 bands spaced on the mel scale
  from 0 Hz to half the rate, in 0.5 dB steps. A second level keeps the loudest of every 16 columns, for whole-chapter
  views.
- The view reads only the columns it needs from the cache file, a stretch at a time. A cache that is damaged, or was
  made from another file or with other settings, is worked out again.
- A chapter's column is the loudest of the take columns it covers, each moved by its segment's gain. Both sides of a
  crossfade are included, and silence is at the floor, as on the waveform.

**Tests.** Unit tests in `spectro.rs` (4):

- Every band has a bin, at 22.05, 44.1, 48 and 96 kHz.
- A 1 kHz tone at −6 dB is in its band at −12 to −5 dB, and 60 dB or more above every band an octave away. The coarse
  level keeps the loudest.
- White noise is level within 4 dB across the bands above 300 Hz.
- The cache is written and opened again; stretches read alone match one read of the whole; the chapter's view
  follows a delete and a −12 dB gain (within 0.6 dB); the coarse level is used zoomed out; a damaged cache is worked
  out again.

Timing (`spectro::tests::long_chapter_stays_responsive`, release, one hour at 44.1 kHz with 199 edits):

- The first pass took 3.4 s and made a 31.6 MB cache.
- After that, the whole chapter in 1,600 columns took 6.6 ms, ten seconds 1.1 ms, and ten minutes 1.8 ms.
- The waveform's peaks on the same chapter: first pass 0.7 s, whole chapter 5.3 ms.

**The window.** `edit_spectrogram` sends the bands' edges and the columns as bytes. It is granted like `edit_peaks`.

- The spectrogram is drawn below the waveform, inside the same focusable element, with `aria-hidden` on its canvas.
  A selection made in either is the selection in both, with the same keys and the same words.
- The element's name says it holds both; the help line says what the spectrogram shows.
- **Spectrogram: shown / hidden** is a toggle button with `aria-pressed`, and it is remembered.
- Shades run from white through #8fa9cf to #0d1b30, between −100 and −30 dB per bin. Those two levels are working
  values, chosen by looking.
- Every line on it (cursor, selection edges, joins, playhead) has a white edge and a black edge outside that, so one of
  them shows on every shade: black on white 21:1, black on #8fa9cf 8.74:1, white on navy 17.26:1. The selection edge
  #1f5fbf is 6.09:1 on white.
- Frequencies are marked at 100 Hz, 300 Hz, 1 kHz, 3 kHz and 10 kHz, leaving out any that would crowd another.

`app/src/editview.test.ts` covers reading the bytes, the shades, the bands' rows, the frequency marks and the words.
The full suite ran 2026-12-18 and passed: `cargo test --release --workspace`, Node 44/44, `tsc --noEmit`, window Rust
11/11. `npx tauri build --no-bundle` built.

`tools/dev/drive-spectro.mjs` (new) drove a development build on `narrate-project demo-book FOLDER --noisy`. It used a
fresh WebView2 folder (the booth was never opened), put the window on screen two and silenced the output. All 18
steps passed:

- The spectrogram has 224 shades: 3.7% dark (the speech) and 28.2% light (the room).
- Shift+Right selected 0:01.0 to 0:03.0, and the words said so. Both the spectrogram (82 columns) and the waveform
  (86) drew it.
- Dragging across the spectrogram with the mouse selected, put the focus on the element, and said the same words.
- Escape cleared the selection in both; zooming in drew the spectrogram again; hiding and showing worked.
- The cache was in `edits/spectro/`.

The first screenshots showed the 100 Hz and 300 Hz marks overlapping; crowded marks are now left out, and the second
run's screenshots are clean.

**Not done.** No screen reader was run on it: the words are the waveform's, which phase 05 checked. Nothing was
recorded or listened to, and none was needed for this task. The shading's two levels may want tuning on real
recordings (7b.11).

**Next unblocked task:** 7b.03, repairing a selected range.
