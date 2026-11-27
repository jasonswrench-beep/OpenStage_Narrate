# Phase 00 evidence

What was run, on what, and what it showed. Kept apart: **implemented**, **verified in a test**, **verified on real
hardware**, and **verified with a retailer** (ROADMAP.md, "Checkpoint to carry between builds").

Machine for everything below: the owner's Windows 11 Home computer (10.0.26200), Rust 1.99.0, Node 24.22.1,
2026-11-27. Library versions: `narrate-proto versions` (cpal 0.15.3, LAME 3.100 via mp3lame-encoder 0.2.5,
Symphonia 0.5.5, rubato 0.16.2).

## 0.02: the program starts from the build (verified on this computer)

`npx tauri build --no-bundle` in `app/` built `openstage-narrate.exe` (5.8 MB, release). Started with WebView2's
DevTools port open (`tools/dev/read-window.mjs`), the window loaded `http://tauri.localhost/`, called `engine_check`,
and the engine wrote, read back and measured its reference tone: −20.00 dB RMS and −16.99 dB peak, as expected.
Screenshot: `docs/evidence/phase-00-window.png`.

Not yet done: a build from a **fresh clone** (the gate's wording). The GitHub workflow
(`.github/workflows/windows.yml`) does exactly that on a clean Windows runner once the repository is pushed.

## 0.04: the Windows audio path (implemented; real microphone not yet tried)

`narrate-proto devices` on this computer (WASAPI) found five inputs. The default input is a **Shure MV7 (USB)**.
Every input offers only its mixer format in shared mode: 48 kHz, 2 channels, F32 (one virtual device offers 44.1 kHz).
So a 44.1 kHz project will nearly always receive 48 kHz from Windows. The prototype records the device's own rate,
keeps one chosen channel, and writes 24-bit WAV; conversion is a separate step (decision D6).

- **Conversion, verified in a test**: `tone-1k-rms20-48k-mono-24.wav` → 44.1 kHz with rubato's FFT resampler:
  exactly 441,000 frames (10.000 s), RMS −20.000 dB in and out, peak −16.990 → −16.989 dB, 13 ms for 10 s of audio.
  `cargo test -p narrate-prototype` checks level, length and phase alignment.
- **Recording from a device**: the capture path (callback → lock-free ring buffer → writer thread → crash-safe WAV)
  was run end to end with the generated source (`--synth`). **It has not recorded from a real microphone**: that needs
  a person at the mic. `TEST MY MICROPHONE.bat` does it in one go. Still to do: the MV7 (USB) and an XLR interface.
- Playback converts the file's rate to the output's (48 kHz here) without changing the file. Not yet listened to.

## 0.05: a recording survives an interruption (verified in a test)

`prototype/tests/crash.rs` starts a real recording process, kills it without warning (TerminateProcess: no final
header, no destructors), makes a recovered copy, and compares every recovered sample with the generated signal.

Two runs, three kills each:

| Killed after | Header said (frames) | Recovered (frames) | Generated but not on disk |
|---|---|---|---|
| ~0.7 s | 0 | 31,227 / 31,480 | ≤ 13 ms |
| ~2.3 s | 89,654 / 89,745 | 102,415 / 101,607 | ≤ 17 ms |
| ~4.1 s | 178,615 / 178,070 | 181,383 / 181,728 | ≤ 8 ms |

What this shows:

- Every recovered sample matched the generated signal to 24-bit precision: nothing shifted, nothing corrupted.
- The header lags the audio by up to one checkpoint (1 s). A player that trusts the header plays up to a second less
  than was recorded; recovery reads past it. A take killed before its first checkpoint (header still 0) is recovered
  too.
- A **process crash** loses at most what was still in the ring buffer: one writer period, about 20 ms. Written audio
  stays in Windows' cache even when the process dies.
- A **power cut** or Windows crash can lose up to the sync interval (5 s; the writer calls `sync_data` every 5 s).
  Not tested: it needs the power pulled.
- Recovery writes a new file and never changes the original (takes are immutable); a test checks the original's
  length is unchanged.

## 0.06: the MP3 round trip (verified in a test run; listening not done)

`narrate-proto mp3-roundtrip` encodes with LAME 3.100 (192 kbps CBR, 44.1 kHz, quality 2, LAME Info tag), writes the
file, then reads the **file on disk** with two independent readers: our frame scanner (`core/src/mp3.rs`) and
Symphonia's decoder. A third decoder (FFmpeg 8.1.1) was used to cross-check levels.

| Source | Audio frames | Frame check | Gapless length | RMS change | Peak change |
|---|---|---|---|---|---|
| chapter-shape (mono, 11 s) | 423 | all 192 kbps CBR, 44.1 kHz, mono, Info tag, no damage | exact | −0.265 dB | −0.258 dB |
| 1 kHz tone (mono, 10 s) | 384 | same | exact | −0.265 dB | −0.263 dB |
| 1 kHz tone (stereo 16-bit) | 384 | all CBR, joint stereo | exact | −0.265 dB | −0.259 dB |
| pink noise (mono, 10 s) | n/a | same | exact | −0.281 dB | −0.437 dB |

Findings:

1. **The first build lost the end of the file.** Flushing with LAME's "no gap" call (meant for joining files)
   left the last frames out: 2,365 samples short. Fixed by using the normal flush; now the decoded length equals the
   source to the sample when the LAME tag's delay and padding are honoured. Phase 07 must keep that test.
2. **Encoding lowers the level by about a quarter of a decibel.** The same −0.265 dB on every tone and −0.28 dB RMS
   / −0.44 dB peak on noise. Symphonia and FFmpeg decode the same values, and FFmpeg's own LAME build at every quality
   setting shows the same loss, so it comes from the encoding, not from our code or one decoder. The cause inside
   LAME was not pinned down. Consequences: mastering (7.03) must aim with this margin in mind, and the checker must
   measure the **decoded MP3**, never the WAV it came from (the proposal already requires that).
3. Our frame scanner and Symphonia agree on rate, channels and frame count; the scanner correctly treats the LAME
   Info frame as a tag, not audio, and treats padding differences as CBR.

Encoder and redistribution: see decision D3 (open). Not yet done: listening to the MP3s.

## 0.07: the benchmark (script ready; tool comparison pending)

The script exists in Markdown, Word and EPUB (`fixtures/benchmark/`; `docs/benchmark.md` has the tasks and the
record sheet). No session has been run in any tool. The hands-on comparison is **pending**: it needs a person, the
microphone and the tools' trial versions.

## 0.08: test data (generated audio done; speech and long texts pending)

Five generated fixtures plus a 30-minute one on request, each with expected values worked out from its description
and a test that measures every one (`docs/fixtures.md`). Human speech, the 300-page manuscript and the
eight-hour corpus are not yet in hand.

## Gate status

| Gate requirement | State |
|---|---|
| Launch a Windows development build from a fresh checkout | Built and launched from this working copy; fresh-clone build waits for the first push (CI) |
| Recover a playable interrupted WAV | Done, sample-exact, in an automated test |
| Inspect an independently decoded CBR MP3 | Done: two decoders plus our frame scanner |
| Record which hardware was exercised and what still needs confirmation | This file. Real microphones (USB and XLR) still to do |
