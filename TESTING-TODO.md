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
