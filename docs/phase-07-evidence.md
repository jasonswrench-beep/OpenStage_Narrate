# Phase 07 evidence: mastering and ACX delivery

Kept apart, as everywhere: implemented, verified in a test, verified on real hardware, verified with a retailer.
Everything here so far is the engine, tested with generated audio. Nobody was recorded and nothing was listened to.

## The encoder (decision D3), 2026-11-30

The owner chose LAME as a separate DLL (`libmp3lame.dll`, loaded at run time, LGPL, replaceable). See
`docs/decisions.md` D3, which also records the new check for a permissive encoder.

## How these were checked

The owner asked on 2026-11-30 for no full test runs that day, to save usage: each change was checked with the tests
that cover it (named below), not `RUN TESTS.bat`. A full run is owed before the phase is called done.

## 7.01 Lossless chapter masters (engine): implemented, verified in a test

`core/src/project/masters.rs`. A section's edit is rendered by the one renderer, through the chosen preset if any, to
a new 24-bit WAV in `masters/`, read back, hashed and recorded (`Master`: edit and text revision, the preset's
settings, the takes' format, rate, length, SHA-256). Manifest schema 5. A file already there is never written over (a
number is added); an older master is never changed; takes and edits stay, so a chapter can be corrected and mastered
again. A master is current while its edit revision and preset still match, stale after either changes.

`core/tests/mastering.rs`: the master equals the edit sample for sample (to 24-bit precision); an edit makes it
stale and a new master leaves the first file byte for byte unchanged; both survive reopening; a leftover file of the
same name is not written over; a section with no edit is refused.

## 7.02 Reversible mastering (engine): implemented, verified in a test

`core/src/mastering.rs`: high-pass (Butterworth, 2nd order), compressor, de-esser (wideband), gain, and a lookahead
limiter that lets no sample past its ceiling; per-stage bypass; the limiter's delay removed so a master lines up with
the edit; `level_match_db` for a level-matched A/B. Presets in the project with narrator and setup, the book's choice
and per-chapter overrides including unprocessed (`save_preset`, `remove_preset`, `choose_preset`).

Unit tests in `mastering.rs` (5): an empty or fully bypassed chain changes nothing, sample for sample; the limiter
holds every sample under −3 dBFS through 12 dB of gain and bursts, with no time shift; the high-pass takes 20 Hz down
and leaves 1 kHz; the compressor and de-esser turn down only what is loud; level matching and range checks.
`core/tests/mastering.rs`: a preset master stays under its −3.5 dBFS ceiling and records the settings; changing the
preset or choosing unprocessed makes it stale; a chosen preset cannot be removed; an out-of-range setting is refused.

**Not done:** listening. Whether a preset sounds right on a real voice needs the owner's ears. The window (choosing a
preset, A/B, bypass while listening) is not built yet.

## 7.03 Delivery targets (engine): implemented, verified in a test

`core/src/targets.rs`. The limits are read from the profile (`acx.file.rms` −23 to −18 dB, `acx.file.peak` −3 dBFS,
`acx.file.noise_floor` −60 dB); the target is the middle of the range (−20 dB RMS). Working values of this program,
not ACX's, to be tuned by listening: the limiter's ceiling sits 1 dB under the peak limit (−4 dBFS) for what encoding
adds; the room tone should stay 2 dB under its limit; more than 6 dB of limiting is flagged as likely to be heard.
`masters::suggest` measures the chapter as it would be mastered (preset, no trim, no limiter) and plans the trim; it
says in words when loudness and the noise floor cannot both be met (then it stops at the edge of the range), when no
clean room tone was found, when a limiter is missing, and when limiting would be heavy. The person sets the trim
(`set_trim`). Every master records the written file's own RMS, sample peak and room tone.

Unit tests in `targets.rs` (5) and `core/tests/mastering.rs` (a quiet reading raised by the suggested trim: the
file's own level within 0.5 dB of the plan, peak at or under −4 dBFS, nothing to flag; a changed trim makes the
master stale). Found while testing: rounding to 24 bits could put a sample a hair over the ceiling; the limiter now
aims 0.001 dB under it.
