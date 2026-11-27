# Phase 04 evidence: the recording booth

## Stage 1, the engine (2026-11-27)

The recorder and takes in the project, with no window yet. Stage 2 is the booth window (device setup, meters,
monitoring, keys and pedals, room tone and checkpoint screens). Everything here is tested with a generated signal;
nothing was recorded from a person's microphone.

| Task | State | Evidence |
|---|---|---|
| 4.01 Device setup | **Not started** (stage 2) | The take records the device's host, name, own rate, channel count, sample format and the channel kept; the window to choose them is stage 2 |
| 4.02 Bounded capture path | **Done, tested** | `core/src/record.rs`: the device callback only meters and copies one channel into a preallocated 10-second ring; a writer thread writes the WAV (header every second, to disk every five). Takes are entered before recording with time, device, section, locked revision and sample rate, and never changed after (`takes.rs`) |
| 4.03 Playback and monitoring | **Not started** (stage 2) | |
| 4.04 Recording state and levels | **Engine done** | `Levels`: state (idle, recording, paused), peak, short-term level, clipped samples, recorded time, frames lost, interrupted. Shown in the window in stage 2 |
| 4.05 Room tone | **Model done** | Room-tone takes kept apart (`roomtone/`), with microphone, gain notes, position and approval; listen-back is stage 2 |
| 4.06 Text positions | **Engine done** | Anchors (passage and frame, one per passage per take), journaled as they are placed; from a passage to its audio (`audio_for`) and from a place in the audio to its passage (`passage_at`); set-aside takes skipped |
| 4.07 Fast commands | **Not started** (stage 2) | Pause and resume are exact to the frame, ready for keys and pedals |
| 4.08 Capture failures | **Engine done** | A lost device or a full disk ends the take with the audio so far and the reason; frames lost to an overrun are counted and marked at their place; a take left open by a crash is recovered on opening, keeping its anchors, without changing the original file. Recovery options shown in the window are stage 2 |
| 4.09 Checkpoint | **Model done** | A take can carry a checkpoint review (pending, approved, needs work) and notes, apart from the retail sample |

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

## On real hardware

Not yet. `narrate-proto record-take PROJECT` records from a real input with the same recorder (TESTING-TODO,
phase 04). The window's device setup comes in stage 2.

## Next

Stage 2: the booth window (4.01, 4.03, 4.04, 4.05, 4.06, 4.07, 4.09 on screen), then the gate on both hardware paths
with the owner.
