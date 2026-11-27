# Phase 05 evidence: editing and retakes

## Stage 1, the engine (2026-11-27)

The chapter timeline, its edits and undo, the one renderer, waveform peaks, and the links from the text to the edited
audio, with no window yet. Stage 2 is the editing window: the waveform, selection and edits, punch and roll with the
cue in headphones, pickups with both joins auditioned, room tone at joins and ends. Everything here is tested with
generated audio; nobody was recorded and nothing was listened to.

The phase 04 gate (real microphones) is still open; this phase was started at the owner's request before it.

| Task | State | Evidence |
|---|---|---|
| 5.01 Chapter timeline | **Done, tested** | `core/src/project/timeline.rs`: segments over untouched takes; every edit is a journaled operation (`Op::Edit`) applied from the manifest alone; alternate takes are any take put in with `replace` or `insert`. `core/src/render.rs` is the one renderer for listening and for the master file (`write_wav`), read a stretch at a time |
| 5.02 Waveform | **Engine done** | `core/src/peaks.rs`: each take's peaks (lowest and highest of every 256 frames) worked out once, a stretch at a time, and cached in `edits/peaks/`; a chapter at any zoom from them, and from the rendered audio when closer than the peaks go. Zoom, scrub and selection on screen are stage 2 |
| 5.03 Essential edits | **Engine done** | Split, trim, delete, move, gain, fades, crossfades, ripple on and off; undo and redo exact, also after reopening. Showing the ripple state is stage 2 |
| 5.04 Punch and roll | **Engine done** | `punch_in`: from the punch point on, the new take from the frame recorded as the cue reached it; the old take kept. Pauses near a place, for choosing the phrase boundary (`render::pauses`); cue bleed in the pre-roll measured (`render::cue_bleed`). The cue and recording together are stage 2 |
| 5.05 Bounded pickups | **Engine done** | `replace` with a take of any length, both joins returned by `preview` to audition before accepting; later passages follow the accepted length |
| 5.06 Room tone editing | **Engine done** | A selection filled with room tone of the same length (the pause kept as long as it was), or room tone added at a head, tail or join; pieces from different places in the clip, joined by 50 ms crossfades, so a long fill does not loop one stretch; the same stretch heard twice in a chapter is reported; the gain to match the chapter's own pauses (`render::room_tone_gain`) |
| 5.07 Stable script links | **Done, tested** | Passages are placed in the edited audio from the takes' anchors; the newest take still heard wins; links to cut or replaced audio, or audio heard twice, are flagged for review with an estimate. Checked after ripple deletes, longer and shorter pickups, and undo |
| 5.08 Continuous takes | **Engine done** | Issue marks placed in the edited audio (`mark_links`), marked resolved (`Op::ResolveMark`); the same delete and replace edits as retakes. Jumping to them is stage 2 |
| 5.09 Comparison tasks | Not started | Needs the window and a person |

## Tests

- `timeline.rs` (8): ripple on closes the gap, off leaves silence and refuses a longer replacement; undo and redo of
  five kinds of edit restore the exact segments, and a new edit clears redo; longer and shorter pickups move later
  passages, the pickup's own anchor wins, undo puts the old reading back; links to cut audio are flagged with an
  estimate, audio heard twice is flagged, issue marks cut out are listed unplaced; punch-in replaces to the end and
  undo brings the earlier reading back; crossfades never reach past the audio there is; room tone fills keep the
  pause's length, start in different places, and a fill longer than the clip is reported as repeating; trim, fades
  and split.
- `render.rs` (5): every rendered sample traced to its take and frame (each test sample encodes where it came from),
  a split is not heard, rendering in pieces equals rendering at once; equal-power crossfades never dip, a gain change
  has no bump (straight lines between the same audio), a fade ends at silence, and undo gives back the same samples;
  the master file holds what is heard and is never written over a file; pauses found within 10 ms, and room tone
  6 dB quiet given about +6 dB; cue bleed 40 dB down found at its 100 ms delay, and room noise alone not taken for it.
- `peaks.rs` (1, and 1 run by hand): peaks are cached and read back the same, never narrower than what is heard at
  any zoom (40, 400 and 4,000 columns, after a gain change), a damaged cache is worked out again.
- `core/tests/editing.rs` (the gate, in the engine): in a real project, takes recorded the way the booth records
  them. **Punch and roll** at 11 s with three seconds of pre-roll: no cue in the take; before the punch point the
  first reading untouched and after it the new reading, sample for sample, aligned to the frame; the passage after
  it found from the new take's anchor. The program stops without saving; on reopening, undo gives back the earlier
  performance, every sample, and again after a save and another reopening. **Bounded pickups**, one 1 s longer and
  one 1 s shorter than the passage: both joins rendered from the trial before accepting (which changes nothing); after
  accepting, the performance before and after untouched sample for sample, later passages moved by the difference;
  undo restores the first reading; with ripple off, a longer pickup is refused.

**Responsiveness** (5.02, release build, `cargo test --release -p narrate-core long_chapter -- --ignored
--nocapture`): an hour-long chapter at 44.1 kHz with 199 edits. The first pass over the take for its peaks: 372 ms
(once; cached after). The whole chapter drawn in 1,600 columns: 3.5 ms. Ten seconds in 1,600 columns (drawn from the
rendered audio): 2.8 ms.

## Not yet done

Everything a person sees and hears: the waveform on screen, choosing a phrase boundary by ear, the cue in headphones
during a punch-in on real hardware, auditioning joins, whether joins sound clean (the gate needs listening), and the
comparison tasks (5.09).

## Next

Stage 2: the editing window, then the gate with the owner listening.
