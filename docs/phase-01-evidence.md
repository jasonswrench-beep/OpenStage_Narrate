# Phase 01 evidence: audio inspection and ACX rules

2026-11-27, the owner's Windows 11 computer, Rust 1.99.0. States kept apart: implemented, verified in a test,
verified on real hardware, verified with a retailer.

## The gate

> Run the golden fixtures without a UI. The same file and pinned profile give repeatable results, and every rule
> failure points to the affected file and condition.

| Requirement | Evidence |
|---|---|
| Golden fixtures run without a UI | `core/tests/golden.rs` (13 cases, WAV) and `prototype/tests/golden_mp3.rs` (MP3 made with LAME) call the engine directly; `narrate-check` runs the same engine from the command line. All pass. |
| Repeatable | `same_file_same_profile_same_result` checks twice and compares the JSON byte for byte; the report pins `profile_version` 2026.11.27 and `measurement_version` narrate-measure-1. |
| Every failure points to its file and condition | `assert_honest` runs on every golden report: each fail, warning or review names its rule, its file (for file rules), what was found, what was expected and what to do. |
| Warnings and human checks never show as passes | Also in `assert_honest`: listening rules are only ever review required or not applicable, and the verdict is never "Pass" while any warning or review remains. A clean master on its own gets "review required". |

**Verified in tests.** Not yet compared with ACX Audio Lab (that is checklist 2.05) or run on a real narrator's
files.

## The ACX profile (1.06, 1.07)

The rules come from ACX's current help pages, read in a browser on 2026-11-27 (the old URLs in the proposal now
redirect to a page that no longer exists; the new ones are in the profile):

- RMS −23 to −18 dB; peak no higher than −3 dB; noise floor no higher than −60 dB RMS.
- 192 kbps or higher CBR, 44.1 kHz MP3; all files mono or all stereo; no more than 120 minutes per file.
- Room tone: 1 to 5 seconds at each end is **recommended**, and more than 5 seconds is **not allowed**. This matches
  the proposal (my memory of an older ACX wording, 0.5 to 1 s at the head, is out of date).
- One section per file with its spoken header; separate opening and closing credits; a retail sample of 5 minutes
  or less; standard US letters and numbers in file names.
- ACX's own page says Audio Lab checks RMS, peak, bit rate and method, sample rate, mixed channels, duplicates and
  spacing, and **not** the noise floor or editing errors. So both stay visible in our report.

**The 170 MB guidance** from the proposal is **not** on ACX's requirements page. It is in the profile as a warning
with no verified source, until its source is found.

The profile is data (`core/profiles/acx.json`); `docs/checks.md` is generated from it and a test fails if it is
stale. A custom copy is labelled custom, with what it was based on, in every report.

## Test results

| Area | Tests | What they establish |
|---|---|---|
| Intake (1.01) | 2 unit | WAV named .mp3, text named .mp3, empty, missing, cut short, RIFF with garbage: all reported as issues, none crash; what is there is still measured |
| MP3 frames (1.02) | 4 unit + MP3 golden | Padded CBR stays CBR (real LAME output with 626- and 627-byte frames); VBR from frames (and its Xing tag); 128 kbps CBR; ID3, junk bytes and a cut-off frame |
| Measurement (1.03) | 4 unit | Convention; streaming in odd block sizes gives identical results; true peak sees 3 dB between samples; region RMS |
| Room tone (1.04) | 6 unit | Steady room tone found and measured; digital silence reported, never a noise-floor pass; continuous reading declined; a knock in a chosen region needs listening; hum measured; a chosen region measured exactly |
| Spacing (1.05) | 7 unit | Exact head and tail; soft first word kept; a click not taken for the first word (and only that end loses confidence); abrupt ends; digital-silence ends; low separation; a person's boundaries |
| Profile (1.06) | 3 unit | Complete rules with sources and dates; custom copies labelled; duplicate rule ids refused |
| Thresholds (1.10) | golden | RMS −17.99 fail / −18.00 pass / −18.01 pass / −22.99 pass / −23.00 pass / −23.01 fail; peak −2.99 fail / −3.00 / −3.01 pass; noise −59.9 fail / −60.0 / −60.1 pass (chosen region), −59 fail / −61 pass (automatic); head and tail 0.9 s warning / 1.0 / 5.0 pass / 5.1 fail; 120:00 pass / 120:00.01 fail |
| Book (1.08) | golden | Mixed mono and stereo; duplicate chapters (and a WAV copied under an .mp3 name); package order, missing and unlisted sections, credits, a 4:59.9 sample passes and a 5:00.1 sample fails |

## Performance

A 30-minute, 227 MB mono 24-bit WAV: checked in about 2.7 s with a peak working set of about 11 MB (sampled every
0.1 s, so approximate).

## Example output

`docs/evidence/phase-01-checker-report.txt` is the text report for the MP3 golden folder;
`docs/evidence/phase-01-checker-report-one-file.json` is the JSON for the compliant file.

## What is not done

- Comparison with ACX Audio Lab on the same files (2.05), which will confirm or correct the RMS convention.
- Real narration: every fixture is generated. The room-tone finder and spacing estimate have not met a real voice,
  breaths or a real room.
- The 170 MB guidance's source.

## Next

Phase 02: the checker preview's window (open files and folders, findings view with playback, PDF and JSON reports,
the Audio Lab comparison, the clean-install test).
