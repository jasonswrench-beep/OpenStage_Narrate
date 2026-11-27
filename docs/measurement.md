# How things are measured

Measurement version **`narrate-measure-2`** (`core/src/analysis.rs`, `MEASUREMENT_VERSION`). Every report carries it.
Any change to a method that could change a result must change the version, so an old report can always be explained.

## What is measured

Everything is measured on the **decoded audio of the file that exists**: the WAV's samples, or the MP3 decoded by
nanomp3 (a bit-exact Rust port of minimp3) with the encoder's delay and padding removed (gapless), so the samples are
what a listener hears. On real narration it agrees with FFmpeg to 0.0001 dB. (narrate-measure-1 used Symphonia, which
refused valid near-silent frames of a real 320 kbps file; see [phase-02b-real-narration.md](phase-02b-real-narration.md).) Nothing
is taken from export settings, tags or file names. Encoding to MP3 changes the level (about −0.27 dB with LAME
3.100; see `phase-00-evidence.md`), so a WAV master's figures never stand for its MP3's.

The file is read once, in pieces, so a two-hour chapter is never held in memory (a 30-minute chapter: about 2.7 s and
11 MB on the development computer).

## Levels (checklist 1.03)

- **Units.** Decibels relative to full scale: samples all at ±1.0 measure 0 dB. A full-scale sine wave measures
  −3.01 dB RMS and 0 dBFS peak. This is the convention ACX's published figures follow; it is confirmed or corrected
  against ACX Audio Lab in checklist 2.05.
- **RMS** is the root mean square of every sample of every channel of the whole file, start to end, room tone
  included. No gating, no weighting.
- **Sample peak** is the largest absolute decoded sample. It decides the peak rule.
- **True peak** is a diagnostic for mastering only and never decides a rule: the signal interpolated 4× by a 96-tap
  Blackman-windowed sinc (approximating ITU-R BS.1770 Annex 2). It shows how far peaks between samples can exceed the
  sample peak.
- Decisions use the **unrounded** value. A value within **0.0001 dB** of a limit counts as at the limit (so
  floating-point rounding in a decoder cannot turn an exact −18.00 dB into a failure); times use 0.000001 s. Reports
  print two decimals, or four when a value is within 0.01 of a limit, so a near miss is visible.

## The level timeline

The mean square of every **10 ms** window is kept. Room tone, spacing and any region a person chooses are measured
from it, so regions are measured to the nearest 10 ms.

## Noise floor and room tone (checklist 1.04)

The noise floor is the RMS of a stretch of room tone.

- **Chosen by a person**: the region they give, measured exactly.
- **Found automatically**: the quietest half-second (compared every 0.1 s), widened over neighbouring half-seconds
  within 3 dB of it. Half-seconds touching digital silence are left out, since silence would pull the reading down.
  If that stretch holds a sudden sound, the next quietest stretches are tried in turn (up to 40, within 6 dB of the
  quietest), and the first steady one is measured: one tick in one gap does not make a room noisy.

The finder declines rather than guesses. The outcomes:

| Outcome | When | Result |
|---|---|---|
| Measured | Steady room tone found | Pass or fail against −60 dB |
| Intermittent | Every quiet stretch tried has a 10 ms window more than 12 dB above its own level (a click, a knock) | Review required, with the region to play |
| Insufficient | No half-second is at least 12 dB below the file's RMS, or the file is shorter than half a second, or the only quiet parts are digital silence | Review required: choose a region |

**Digital silence** (every sample zero for 0.1 s or more) is reported separately as a warning. It is never a
noise-floor pass, because it says nothing about the room.

## Head and tail spacing (checklist 1.05)

How long the room tone lasts before the first audible content and after the last.

- The threshold for "audible" sits above the room tone by half the gap between room tone and reading, but **never
  more than 12 dB above the room tone**, so a soft first word or a quiet entrance counts as reading.
- A boundary must be followed (at the start) or preceded (at the end) by mostly audible windows, so a lone click is
  not taken for the first word.
- An end that is already within 6 dB of the reading's level in its first or last 10 ms is an abrupt start or end:
  0 s, certain.
- A sustained sound before the first word or after the last, such as a breath or a page turn, is audible, so it
  counts as part of the reading: room tone at the head ends where any sound begins.
- **Each end has its own confidence.** It is low when the reading is less than 20 dB above the room tone, or when a
  short sound outside the reading comes within 30 dB of the reading's level (a cut-off word or a loud click). Real
  rooms flicker by 10 to 20 dB in single 10 ms windows; that does not count. A low-confidence end gets review
  required, never a pass or fail.
- A person can set the boundaries after listening; the result then says so.

ACX recommends 1 to 5 seconds at each end and does not allow more than 5. Under 1 second is a warning (a
recommendation); over 5 is a failure when the boundary is trusted.

## MP3 frames (checklist 1.02)

Our own scanner reads every frame header in the file: MPEG version, layer, bit rate, sample rate, padding and
channel mode. Rules:

- **CBR** when every audio frame has the same bit rate. Padding (192 kbps at 44.1 kHz alternates 626- and 627-byte
  frames) is not a bit-rate change.
- **VBR** when audio frames differ in bit rate.
- **Inconclusive** with fewer than 3 audio frames, or none: review required.
- A Xing, Info or VBRI tag in the first frame is recognised and not counted as audio. The tag is reported, but the
  decision comes from the frames.
- Damage is reported: bytes between frames that belong to no frame, and a last frame cut short.
