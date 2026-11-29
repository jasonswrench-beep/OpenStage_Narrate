# Phase 06 evidence: manual proofing and pickups

## Stage 1, the engine (2026-11-27)

Pickups, the queue, placing fixes, signoffs, the pickup packet and faster listening, with no window yet. Stage 2 is
the proof-listening workspace: the approved text beside the chapter's playback, quick issue logging, the queue, the
packet export and signoff. Everything here is tested with generated audio; nobody was recorded and nothing was heard.

The phase 04 and 05 gates (real microphones, listening to joins) are still open; this phase was started at the owner's
request before them.

| Task | State | Evidence |
|---|---|---|
| 6.01 Proof-listening workspace | **Done** (engine and window) | The review place and speed (`Op::SetReviewPlace`); pitch-preserving listening from 0.5 to 3 times (`core/src/stretch.rs`). The workspace is stage 2 |
| 6.02 Pickup record | **Done, tested** | `core/src/project/model.rs` (`Pickup`), `proof.rs`: chapter and passage ids, the take and frame heard (which never move), the edit revision and time when logged, the exact words to read with the script's words around them, the kind, a note, the status and its history; clips and agreed deviations (accepted as read, with the reason) |
| 6.03 Pickup queue | **Done** (engine and window) | `proof::queue`: book order, filtered by chapter, status and kind; open, recorded, placed, verified (and accepted, dismissed); each pickup's place now, from its fix, the audio it was logged against, or its passage. Moving to the script and audio in one action is stage 2 |
| 6.04 Recording and editing | **Done** (engine and window) | `Op::PickupRecorded`, `Op::PlacePickup` (the edit and the pickup in one journal line: a bounded replacement, insert, punch-in, or a deletion); the replaced take kept; a placed or verified pickup whose fix was undone, or whose audio changed after verifying, asks for attention |
| 6.05 Pickup packet | **Done** (engine and window) | `core/src/project/packet.rs`: `pickups.csv` (UTF-8, quoted, no formulas), `pickups.txt` by chapter, and `clips/<id>.wav` three seconds either side; stable ids, timecode to the millisecond and the exact frame with its rate, take and frame, edit and text revisions, words to read with context, status and reason. Never written over an earlier packet. Choosing where is stage 2 |
| 6.06 Signoff | **Done** (engine and window) | `Op::SignOff` for a chapter or the book: who, role, when, approved or needing work, the edit revisions reviewed, unresolved pickups, accepted deviations. Approval is refused while pickups are unresolved. A signoff no longer stands after an edit, a new or reopened pickup, or a newly accepted deviation, and says why. Mastered exports are phase 07 |
| 6.07 Proofing without alignment | **Done, tested** | `core/tests/proofing.rs`, below |

## Tests

- `proof.rs` (2): a pickup keeps its place through an earlier edit, is recorded, placed (with the edit, in one line)
  and verified, asks for attention when its fix is undone and not after redo, and its history keeps each step's edit
  revision; logging needs words; the queue's book order and filters; a deviation and a dismissal need reasons and
  stay listed; chapter and book signoffs, approval refused with an open pickup, and staleness after a new pickup and
  an edit, saying why.
- `packet.rs` (1): timecodes, and CSV cells quoted, never a formula.
- `stretch.rs` (1, and 1 run by hand): 0.75, 1.25, 1.5 and 2 times keep the pitch within 3 Hz and the level within
  10 %, at the length promised; normal speed is the audio itself. Three minutes at 48 kHz stretch in 1.2 s (release).
- `core/tests/proofing.rs` (checklist 6.07): the benchmark manuscript imported and locked; both chapters "read" in one
  take each (a second per passage, passages marked). A listener logs a **wrong name** (Misread: "Marisol", heard as
  "Marigold"), a **missing phrase** (the script's own words), a **line read twice**, and a **deviation** ("mind you"
  added), each found in its passage from where it was heard, with the script's words around it. The author accepts the
  deviation with a reason. The narrator records two fixes and places them as a bounded replacement (0.1 s longer) and
  an insert; the repeated line is cut. The later pickup moves with the longer replacement before it; each fix is heard
  in place sample for sample; all three are verified and nothing is left open. The packet: four rows with the exact
  frame, timecode, "its fix", the words and the status; the readable list with the deviation's reason; clips of the
  right length; not written twice. Both chapters and the book signed off, with the deviation standing. Another edit
  in chapter one: its signoff and the book's no longer stand, chapter two's does. After the program stops without
  saving, every signoff, pickup history and the deviation are as they were.

## A correction to phase 04

Running every test at once, the phase 04 crash test (`prototype/tests/take_crash.rs`) failed: it expected every frame
handed to the take's writer to survive the program being killed, but frames still in the ring between the device and
the writer (milliseconds' worth) are lost, and under load the writer was behind. The guarantee is for frames written.
The recorder now counts those (`Levels::written_frames`), `narrate-proto record-take` prints them, and the test checks
that every frame written was recovered and says how many handed over were not. `docs/phase-04-evidence.md` is
corrected. It passes alone and with the whole suite.

## Stage 2, the proof-listening window (2026-11-27)

"Proof-listen" on the Book tab opens the workspace above the chapter's text (the approved text, shown as always).

- **Listening (6.01)**: Listen and Pause (K), back and on five seconds (J, L), the speed (0.75 to 2.5 times; faster
  keeps the voice at its own pitch) and Normal speed (1), one action away. The state line says the time, the passage
  being heard and the speed; that passage is marked in the text ("Heard now", a dashed outline, `aria-current`) and
  the text follows it unless that is turned off. Pausing keeps the place and speed in the project; reopening carries
  on from there. Up to three minutes play at a time.
- **Logging (6.02)**: I (or the button) pauses and opens a short form at the place heard, half a second earlier (the
  listener presses after hearing): what it is, the exact words to read, the words before and after (filled in from
  the passage when the words to read are found in it), a note, how long it lasts, who is listening, and whether the
  packet gets a clip. The passage is shown in the form.
- **The queue (6.03)**: every pickup in book order, filtered by this chapter or the whole book, by status (to deal
  with, all, or one) and by kind; each in words with its place now, the script around it, anything needing attention,
  and its history with edit revisions. Go and listen (two seconds before it, at the chosen speed), Show the text.
- **Fixing (6.04)**: Record its fix opens the editor on the pickup's stretch, selected, with a note of the words to
  read; the editor's pickup workflow records it (the pickup marked recorded), auditions both joins, and on accepting
  places it in the same operation as the edit (marked placed). Verify, Accept as read and Dismiss (both asking for the
  reason, which stays with the book), Reopen.
- **The packet (6.05)**: Export the pickup packet writes the pickups shown into a new folder inside one the person
  chooses (never over another).
- **Signoff (6.06)**: the chapter's and the book's latest signoff in words, with why it no longer stands if it does
  not; Approve or Needs work for the chapter and for the book, with who, role and notes.
- While proof-listening or the editor is open, the booth scrolls with the page rather than covering them.

### Driven in the window

`tools/dev/drive-proof.mjs` (development build; the booth's test signal in place of a microphone, the output silenced:
nobody was recorded and nothing was heard). It records Chapter One with four passages marked and makes its edit; then:
proof-listening opens at the start; 1.5 times is chosen; K listens and the place moves on, the passage heard marked in
the text; K pauses and the place and speed are kept in the project; 1 is normal speed again; J and L move five
seconds; I opens the form with the passage, the words around the words to read are found, the pickup is saved and
tied to its passage and take; a second pickup is accepted as read only once a reason is given, and stays listed with
it; Record its fix opens the editor on the stretch, the fix is recorded (pickup recorded) and accepted (pickup placed,
with the edit), its history reads logged, recorded, placed; Go and listen plays; it is verified. The packet: a CSV
with both pickups, the readable list and two clips. The chapter and the book are approved with the deviation standing;
a split in the editor afterwards makes the chapter's signoff say it no longer stands. **All 32 checks pass.** The
program was then killed, the old process confirmed gone, started again and driven with `after`: every pickup and its
history, every signoff unchanged, the signoff still out of date, and listening carrying on from the saved place.
**All 4 checks pass.** The editor's own drive script was run again too (45 and 3 checks pass).

Found and fixed while driving: a pickup's take was entered as recorded twice (the Stop button and the drawing that
notices the booth has stopped both found it); it is now found once.

### Accessibility

The suite's checker with proof-listening open, the queue and signoff showing: **0 failures**; the one review item is
the inactive tab's `tabindex="-1"` (the ARIA tabs pattern). The passage heard is said in words ("Heard now") and by
`aria-current`, not colour alone: #1d7454 5.71:1 on white, #7fd8b0 10.47:1 on the dark reading colours. Left for a
person: NVDA, keyboard only.

Screenshots: `docs/evidence/phase-06-listening.png`, `phase-06-queue.png`, `phase-06-signoff.png`,
`phase-06-reopened.png`.

### Checks before the commit (2026-11-28)

`RUN TESTS.bat`: the engine and prototypes, the window's TypeScript tests, the type check and the window's Rust side
all pass (log `test-results/2026-11-28_211648.txt`, not committed). `npx tauri build --no-bundle` builds the release
program. The window was not looked at again after this build; the screenshots above are from the drive run.

## Not yet done: the gate

> A second listener can proof both benchmark chapters, hand off the pickup list, and verify the corrected recording
> without relying on speech recognition.

Shown with generated audio: the workflow from listening to logging, fixing, verifying, the packet and signoff. **Not
done:** a second person proof-listening real readings of both benchmark chapters by ear and handing the list to the
narrator. That needs the owner (and a second listener); TESTING-TODO, phase 06.

## Next

The owner's sessions for the open gates (phases 04, 05 and 06). Then phase 07, mastering and ACX delivery.
