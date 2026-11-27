# Phase 06 evidence: manual proofing and pickups

## Stage 1, the engine (2026-11-27)

Pickups, the queue, placing fixes, signoffs, the pickup packet and faster listening, with no window yet. Stage 2 is
the proof-listening workspace: the approved text beside the chapter's playback, quick issue logging, the queue, the
packet export and signoff. Everything here is tested with generated audio; nobody was recorded and nothing was heard.

The phase 04 and 05 gates (real microphones, listening to joins) are still open; this phase was started at the owner's
request before them.

| Task | State | Evidence |
|---|---|---|
| 6.01 Proof-listening workspace | **Engine done** | The review place and speed (`Op::SetReviewPlace`); pitch-preserving listening from 0.5 to 3 times (`core/src/stretch.rs`). The workspace is stage 2 |
| 6.02 Pickup record | **Done, tested** | `core/src/project/model.rs` (`Pickup`), `proof.rs`: chapter and passage ids, the take and frame heard (which never move), the edit revision and time when logged, the exact words to read with the script's words around them, the kind, a note, the status and its history; clips and agreed deviations (accepted as read, with the reason) |
| 6.03 Pickup queue | **Engine done** | `proof::queue`: book order, filtered by chapter, status and kind; open, recorded, placed, verified (and accepted, dismissed); each pickup's place now, from its fix, the audio it was logged against, or its passage. Moving to the script and audio in one action is stage 2 |
| 6.04 Recording and editing | **Engine done** | `Op::PickupRecorded`, `Op::PlacePickup` (the edit and the pickup in one journal line: a bounded replacement, insert, punch-in, or a deletion); the replaced take kept; a placed or verified pickup whose fix was undone, or whose audio changed after verifying, asks for attention |
| 6.05 Pickup packet | **Engine done** | `core/src/project/packet.rs`: `pickups.csv` (UTF-8, quoted, no formulas), `pickups.txt` by chapter, and `clips/<id>.wav` three seconds either side; stable ids, timecode to the millisecond and the exact frame with its rate, take and frame, edit and text revisions, words to read with context, status and reason. Never written over an earlier packet. Choosing where is stage 2 |
| 6.06 Signoff | **Engine done** | `Op::SignOff` for a chapter or the book: who, role, when, approved or needing work, the edit revisions reviewed, unresolved pickups, accepted deviations. Approval is refused while pickups are unresolved. A signoff no longer stands after an edit, a new or reopened pickup, or a newly accepted deviation, and says why. Mastered exports are phase 07 |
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

## Not yet done

The window (stage 2), and a second person proof-listening both benchmark chapters by ear for the gate.

## Next

Stage 2: the proof-listening workspace.
