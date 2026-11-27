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
| 5.02 Waveform | **Done** (engine and window) | `core/src/peaks.rs`: each take's peaks (lowest and highest of every 256 frames) worked out once, a stretch at a time, and cached in `edits/peaks/`; a chapter at any zoom from them, and from the rendered audio when closer than the peaks go. Zoom, scrub and selection on screen are stage 2 |
| 5.03 Essential edits | **Done** (engine and window) | Split, trim, delete, move, gain, fades, crossfades, ripple on and off; undo and redo exact, also after reopening. Showing the ripple state is stage 2 |
| 5.04 Punch and roll | **Done in the window; real hardware not yet tried** | `punch_in`: from the punch point on, the new take from the frame recorded as the cue reached it; the old take kept. Pauses near a place, for choosing the phrase boundary (`render::pauses`); cue bleed in the pre-roll measured (`render::cue_bleed`). The cue and recording together are stage 2 |
| 5.05 Bounded pickups | **Done** (engine and window) | `replace` with a take of any length, both joins returned by `preview` to audition before accepting; later passages follow the accepted length |
| 5.06 Room tone editing | **Done** (engine and window); not yet listened to | A selection filled with room tone of the same length (the pause kept as long as it was), or room tone added at a head, tail or join; pieces from different places in the clip, joined by 50 ms crossfades, so a long fill does not loop one stretch; the same stretch heard twice in a chapter is reported; the gain to match the chapter's own pauses (`render::room_tone_gain`) |
| 5.07 Stable script links | **Done, tested** | Passages are placed in the edited audio from the takes' anchors; the newest take still heard wins; links to cut or replaced audio, or audio heard twice, are flagged for review with an estimate. Checked after ripple deletes, longer and shorter pickups, and undo |
| 5.08 Continuous takes | **Done** (engine and window) | Issue marks placed in the edited audio (`mark_links`), marked resolved (`Op::ResolveMark`); the same delete and replace edits as retakes. Jumping to them is stage 2 |
| 5.09 Comparison tasks | Not started | Needs a person: timing a retake and a pickup with the benchmark script |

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

## Stage 2, the editing window (2026-11-27)

"Edit the audio" on the Book tab opens the editor above the section's text, beside the booth. If the section has no
edit yet, it lists the section's takes and makes the edit from the ones chosen.

- **The waveform (5.02)** is one focusable element (a slider whose value says the cursor's time, the passage being
  read there and the selection). Left and Right move a tenth of a second, a second with Ctrl; Page Up and Down ten
  seconds; Home and End; `[` and `]` the joins; Shift selects; the mouse clicks and drags the same. Zoom in, out and
  the whole chapter; the view follows the cursor. Passages are numbered along the top, issue marks along the bottom,
  joins dashed. Scrubbing, when on, plays a fifth of a second from the cursor as it moves. The peaks come from the
  engine's cache, so only the part shown is drawn.
- **Edits (5.03)**: split (S), delete (Delete), pick up a stretch and put it at the cursor, gain on the selection,
  trim the piece under the cursor a tenth of a second at either end, its fades, the crossfade at the nearest join and
  "Listen to the join". **Ripple** is a button that says on or off, with what that means beside it at all times.
  Undo and Redo name the edit (“Undo: Delete 0:01.0 to 0:02.0”), with Ctrl+Z and Ctrl+Y.
- **Listening**: Space listens from the cursor or to the selection (up to three minutes; press again to stop),
  rendered by the engine, so what is heard is what the master will hold. "Move the cursor to the nearest pause" and
  "Move the selection's ends to pauses" put edits at phrase boundaries.
- **Punch and roll (5.04)**: with the booth's input open, put the cursor at a pause before the slip, choose the
  pre-roll (3 s) and the crossfade (10 ms), and punch in. A take starts and, at once, the pre-roll plays in the
  headphones and stops at the punch point; the narrator reads on and presses Stop (the button, or the booth's Stop
  key). The take is lined up from the moment the output first played (the recorder's frames then, less the cue's),
  put into the chapter from the punch point on, and its pre-roll checked for the cue; the result is said, with any
  audio lost. Cancel keeps the chapter as it was and sets the take aside.
- **Pickups (5.05)**: select the stretch, record a pickup (anchored to its passage), stop. Its reading is found
  between its first and last pause; each end can be moved a tenth of a second. "Hear the first join", "Hear the second
  join" and "Hear it in place" play the edit tried, not made; the words say what accepting does ("1.0 s longer than
  what it replaces; everything after it moves 1.0 s later"). Accept, or keep the old reading (the take stays).
- **Room tone (5.06)**: fill the selection (its level matched to the pauses nearby), or add seconds at the start, the
  end or the cursor. A stretch of room tone heard twice in the chapter is pointed out.
- **Passages and issues (5.07, 5.08)**: the passages in reading order with their time, "Go to it" and "Show the
  text", and those to check marked in words. Issues marked while recording, with "Go to it" (selecting the two
  seconds before), "Listen from 2 s before" and "Dealt with".
- While the editor is open the booth scrolls with the page rather than staying on top, so it never covers the
  waveform. The booth's keys do not act in the waveform, which has keys of its own.

### Driven in the window

`tools/dev/drive-editor.mjs` drives a development build with the booth's test signal in place of a microphone and the
output silenced (`dev_silent_output`, development builds only): nobody was recorded and nothing was heard. It records a
take with three passages and an issue, and a room tone, makes the chapter's edit, and then: the waveform is drawn;
Right, Ctrl and Shift move and select, and the words and the slider's value name the passage; the booth's R does not
act in the waveform; Delete closes the gap, Ctrl+Z and Ctrl+Y undo and redo it; with ripple off a deletion leaves
silence of the same length; S splits; gain −6 dB; room tone fills the selection (same length) and adds a second at the
start; Space listens and stops; scrubbing plays as the cursor moves. **Punch and roll** at 3.0 s with a second of
pre-roll: recording shown in the editor and the booth; stopped and put in; the result said; the new take from the punch
point, lined up (the cue started 119 ms after the recording in the last run, and the punch point was placed that far
in); the passages after it flagged to check; undo brings the earlier reading back. **A pickup** of a second: recorded,
offered with what it does to the length, its first join auditioned, its end moved, accepted, undo naming it. The issue
listed, gone to, marked dealt with. **All 45 checks pass.** The program was then killed (Stop-Process -Force), started
again and driven with `after`: the edit is all there (length and five edits), Undo still names the pickup, and undo
after reopening takes it back. **All 3 checks pass.**

With the test signal (a steady tone) the cue check reports the cue as found in the take, since the tone is in both;
the check itself is tested with broadband audio in the engine.

### Accessibility

The suite's checker on the editor with the booth, the pickup accepted and both lists open: **0 failures**; the one
review item is the inactive tab's `tabindex="-1"` (the ARIA tabs pattern). The waveform is a slider with its place in
words; every action is a button with words; ripple, scrubbing and the issues' state are said in words, not colour.
The waveform's colours, measured on white and on the selection (#dce8f7): wave #2f4a6d 9.05:1 and 7.29:1; cursor
#b44248 5.51:1 and 4.44:1; joins #5a6980 5.57:1 and 4.49:1; passages #1d7454 5.71:1 and 4.60:1; issues #8b5918
5.93:1 and 4.78:1; playhead #0d1b30 17.26:1 and 13.92:1. Left for a person: NVDA, keyboard only.

Screenshots: `docs/evidence/phase-05-edits.png`, `phase-05-punch.png`, `phase-05-pickup.png`, `phase-05-passages.png`,
`phase-05-reopened.png`.

### Not yet done: listening and real hardware (the gate)

> Demonstrate a punch-and-roll retake and a separate bounded pickup using longer and shorter replacements. Both joins
> sound clean, the rest of the chapter survives, and undo restores the earlier performance after reopening.

Shown with generated audio, sample by sample (stage 1) and in the window (stage 2): the punch-in and the pickups
(longer and shorter), the rest of the chapter untouched, undo after reopening. **Not done:** whether the joins sound
clean, which needs someone listening to a real reading; punch and roll on a real microphone and headphones (the
output's own latency to the ear is not measured; only when the output started is); the comparison tasks (5.09).
These need the owner (TESTING-TODO, phase 05). 5.04 and 5.09 stay unticked, and the gate is open.

## Next

The owner's listening and hardware session for the phase 05 gate (and the phase 04 one). Then phase 06, manual proofing
and pickups.
