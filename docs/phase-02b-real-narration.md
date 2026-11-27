# The first real narration (2026-11-27)

The owner gave six recordings of their own narration: three WAV and three MP3, 14 to 21 minutes each, 1.1 GB in all.
They are kept in `fixtures/private/narration/`, which git ignores; a pre-commit hook refuses any audio, archive or
file over 5 MB. In this document they are called **Recordings A to F**; the key to the labels is private.

Until now every test file was generated. Real narration found three faults in the engine, all fixed here, and none
in the level measurements themselves.

## The levels are right

FFmpeg 8.1.1 (`astats`) was used as an independent meter. RMS and sample peak agree with ours to within 0.001 dB on
every file decoded the same way:

| | Ours RMS | FFmpeg RMS | Ours peak | FFmpeg peak |
|---|---|---|---|---|
| A (WAV, 48 kHz mono) | −26.843 | −26.843 | −5.892 | −5.891 |
| B (WAV, 48 kHz stereo) | −34.331 | −34.331 | −10.927 | −10.927 |
| C (MP3, 44.1 kHz stereo) | −32.515 | −32.515 | −2.933 | −2.933 |
| D (WAV, 48 kHz stereo) | −32.818 | −32.818 | −9.715 | −9.715 |
| E (MP3, 44.1 kHz mono) | −24.003 | −24.003 | −3.524 | −3.524 |
| F (MP3, 44.1 kHz stereo, 320 kbps) | −20.749 (after the fix below) | −20.749 | −0.037 | −0.037 |

## Fault 1: the MP3 decoder refused valid frames (fixed: new decoder)

Recording F was reported as damaged: "443 part(s) could not be decoded". It is not damaged. FFmpeg decodes it with no
warning at all, and our own frame scanner found 34,827 clean frames. Symphonia 0.5.5 rejected 443 frames with
"invalid main_data offset", dropping 11.6 s of audio, which also shifted the RMS by 0.055 dB. The frames it refused
turned out to be pure digital silence: Symphonia's reader fails when a granule's data would start exactly at the end
of the bit reservoir, which a silent channel with zero bits does legitimately.

The engine now decodes MP3 with **nanomp3** 0.2.0, a bit-exact, pure-Rust port of minimp3 (MIT or Apache-2.0).
On all six recordings and the golden files it agrees with FFmpeg to 0.0001 dB, decodes F's full 909.77 s, trims
LAME's encoder delay exactly (a 9.5 s golden file decodes to exactly 418,950 samples), and seeks sample-accurately
(the golden MP3 test compares a seeked stretch with a full decode). Like minimp3 it skips bytes that are not frames,
so damage is reported by our own frame scanner. This also removes the program's only MPL-licensed component.
Measurement version: **narrate-measure-2**.

## Fault 2: room-tone flicker sent most edges to review (fixed: a stricter doubt rule)

Eight of twelve file ends were "review required" because of "short sounds outside the reading". Listing them showed
they were almost all single 10 ms windows 12 to 20 dB above very quiet room tone, and 40 dB or more below the reading:
ordinary flicker, nothing that moves where the reading starts. The rule now doubts an edge only for a sound outside
the reading that is within 30 dB of the reading's level (a cut-off word or a loud click). A sustained sound such as a
breath before the first word stands well above the room tone, so it already counts as the start of the reading.
Result: 11 of 12 ends are confident. The twelfth (C's end) holds a 10 ms sound 0.04 s after the last word, at the
reading's quiet level, which deserves a listen.

## Fault 3: one tick hid steady room tone (fixed: try the next stretch)

On F the noise-floor finder chose a half-second containing a tick and asked for review, although the file has steady
room tone elsewhere. The finder now tries the quietest stretches in turn (up to 40, within 6 dB of the quietest) and
measures the first steady one; only when every quiet stretch holds a sudden sound is the room called intermittent.
F now measures −73.6 dB from a steady stretch.

## What the check now says about the recordings

These are the owner's working files, not delivery masters, so failures are expected; the point is whether each
finding is true.

| | Result |
|---|---|
| A | RMS −26.84 dB (too quiet); 0.43 s at the head (under the recommended 1 s) |
| B | RMS −34.33 dB (too quiet); 0.46 s at the head. Room tone −99 dB: far quieter than any real room, which suggests noise reduction or a gate (not a rule, but worth a listen for gaps that drop to nothing) |
| C | RMS −32.52 dB; peak −2.93 dBFS, 0.07 dB over the −3 dB limit at 2:45; 0.11 s at the head; the tail needs a listen (above) |
| D | RMS −32.82 dB; everything else passes. Room tone −83.7 dB |
| E | RMS −24.00 dB, 1 dB under the range; everything else passes |
| F | Peak −0.04 dBFS at 3:03 (true peak −0.02 dBTP: at risk of clipping in encoding); 32 stretches of pure digital silence, 10.2 s in all, the first at 1:03.5; 0.11 s at the head and 0.35 s at the tail |

Checked as single files, the set mixes mono (A, E) and stereo (B, C, D, F), which would be refused within one book.

Six files, 1.1 GB, were checked in 29 seconds.

## Still not done

Nobody has listened to the places these findings point to. That is the real test of the noise-floor regions and the
spacing, and it is in TESTING-TODO.
