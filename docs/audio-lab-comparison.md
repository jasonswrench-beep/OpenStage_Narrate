# Comparing with ACX Audio Lab (checklist 2.05)

**State: started.** One real file compared (below); the comparison set is still to be run. It needs a person signed in to ACX. Audio Lab is ACX's own checker; the point is to
log every difference between its readings and ours on the same files, investigate each, and publish the ones that
stay. ACX's own help page says Audio Lab checks RMS, peak, bit rate and method, sample rate, mixed channels,
duplicates and spacing, and **not** the noise floor or editing errors.

## The files

```
cargo run --release -p narrate-prototype -- comparison-set C:\some\empty\folder
```

writes eleven MP3s, each testing one thing, and `audio-lab-comparison.csv` with our measurements of the MP3s as
written (not of the audio before encoding), with empty columns for Audio Lab's. On 2026-11-27 our values were:

| File | Tests | Our RMS | Our peak | Ours fails |
|---|---|---|---|---|
| 01 reference | inside every limit | −20.23 | −15.75 | nothing |
| 02 rms just loud | RMS just above −18 | −17.63 | −13.15 | RMS |
| 03 rms just quiet | RMS just below −23 | −23.33 | −18.85 | RMS |
| 04 peak just high | peak just above −3 | −18.45 | −2.76 | peak |
| 05 peak just under | peak just below −3 | −18.89 | −3.46 | nothing |
| 06 spacing short | 0.5 s each end | −19.18 | −15.75 | nothing (warning: under the recommended 1 s) |
| 07 spacing long | 6 s each end | −21.69 | −15.25 | head and tail room tone |
| 08 noise just loud | room tone −58.7 dB | −20.38 | −15.74 | noise floor (Audio Lab does not check this) |
| 09 low bitrate | 128 kbps CBR | −20.41 | −15.81 | bit rate |
| 10 48k | 48 kHz | −20.23 | −15.75 | sample rate |
| 11 stereo | stereo among mono | −20.23 | −15.75 | mixed channels (book) |

The levels were aimed **after** encoding: the first attempt, aimed before encoding, put "just loud" at −18.03 dB, on
the passing side, because LAME lowered it by about 0.27 dB.

## What to do

1. Sign in to ACX and open Audio Lab. Upload the eleven MP3s.
2. Copy Audio Lab's figures and errors into the empty columns of the CSV (download its Excel report if it offers one,
   and keep it beside the CSV).
3. For each difference: RMS or peak more than 0.1 dB apart, any difference in spacing, or a check one side fails and
   the other passes, write it in the "notes" column.
4. Bring the filled CSV back; each difference is then investigated (measurement method, decoder, window) and either
   fixed (a new measurement version) or written up in [checker-preview.md](checker-preview.md) as a known limit.

Record the date, the Audio Lab page used and anything it says about its version.

## Results

### 2026-11-27: Recording E (the owner's narration; see phase-02b-real-narration.md)

A 14-minute mono 192 kbps MP3, run through Audio Lab by the owner and through OpenStage Narrate
(narrate-measure-2, profile 2026.11.27). Audio Lab's report gives one decimal for levels.

| | Audio Lab | OpenStage Narrate (unrounded) | Agree |
|---|---|---|---|
| Run time | 0:14:14.49 | 854.49 s | Yes, to the hundredth |
| RMS | −24.0 dB | −24.0027 dB | Yes |
| Peak | −3.5 dB | −3.5239 dBFS | Yes |
| Bit rate | 192, VBR: N | 192 kbps CBR | Yes |
| Sample rate | 44.1 kHz | 44,100 Hz | Yes |
| Beginning/ending silence | not flagged | head 1.53 s, tail 1.28 s: pass | Yes |
| MP3-as-WAV file type | PASS | MP3 by its contents: pass | Yes |
| Noise floor | not reported | −72.05 dB RMS: pass | Audio Lab does not check it |

Every value Audio Lab reports matches ours. Both put the RMS outside the −23 to −18 dB range. What this does not
show: because Audio Lab rounds to 0.1 dB, it confirms our levels only to within ±0.05 dB, and a file this far from
every limit cannot show how the two checkers decide right at one. That is what the comparison set is for.

Change made from this comparison: reports now give durations to the hundredth of a second, as Audio Lab gives run
times ("14:14.49" rather than "14:14"), so the two can be compared directly.
