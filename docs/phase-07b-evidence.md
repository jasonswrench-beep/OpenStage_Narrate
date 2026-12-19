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

**Next unblocked task:** 7b.02, the spectrogram.
