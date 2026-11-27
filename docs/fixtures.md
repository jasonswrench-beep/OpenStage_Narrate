# Test audio and scripts (checklist 0.08)

Three kinds, kept apart because they come from different places and have different rules.

## 1. Generated audio (for exact measurements)

Made by the engine (`core/src/fixtures.rs`), so they need no licence and are never committed. Regenerate with:

```
cargo run --release -p narrate-prototype -- fixtures target/fixtures
```

That writes the WAVs and `fixtures.json`, which gives each file's purpose, format, segments and the values a
measurement must find. The expected values are worked out from the description, not by measuring the file, so the
tests (`cargo test -p narrate-core`) check the measurements against something independent.

| File | Duration | What it is for |
|---|---|---|
| `tone-1k-rms20-44k1-mono-24.wav` | 10 s | Level reference: 1 kHz sine, −20 dB RMS, −16.99 dBFS peak. |
| `tone-1k-rms20-48k-mono-24.wav` | 10 s | The same at 48 kHz, for the 48 → 44.1 kHz conversion. |
| `tone-1k-rms20-44k1-stereo-16.wav` | 10 s | 16-bit stereo, for channel checks and the stereo MP3 path. |
| `chapter-shape-44k1-mono-24.wav` | 11 s | 1 s room tone (noise at −65 dB RMS), 8 s tone at −20 dB, 2 s room tone. |
| `digital-silence-44k1-mono-24.wav` | 5 s | Pure digital silence, which must never count as a measured noise floor. |
| `long-chapter-30min-44k1-mono-24.wav` | 30 min, ~238 MB | Memory and disk tests. Only with `--large`. |

Phase 01 adds the threshold-edge files (just below, at and just above each ACX limit; checklist 1.10).

## 2. Human speech (for editing, QC and listening)

**Not in the repository yet.** Generated tones cannot test edits, room-tone matching or how a check sounds. Two
sources, in order of preference:

1. **Recordings made for this project** of the benchmark script (below), on the owner's own microphones. Record each
   once on the USB path and once on the XLR path, with 30 seconds of room tone first. Keep the raw takes out of the
   repository (`.gitignore` covers `fixtures/speech/`) unless they are released under the project's licence on purpose.
2. **Public-domain readings** (for example LibriVox, whose recordings are dedicated to the public domain) for a long
   chapter and for voices other than the owner's. Note the source URL and the reader in a `SOURCES.md` beside them.

## 3. Scripts

`fixtures/benchmark/the-lamplighters-ledger.md` is the benchmark script for checklist 0.07: a title, a prologue, two
chapters, one marked scene break, and a recurring character with a name that needs a pronunciation note (Marisol
Achterberg). It is original to this project, so it can be recorded and shared freely. `python tools/make_benchmark.py`
builds the Word (`.docx`, with Heading styles) and EPUB 3 (with a navigation document and spine) copies from it; both
are committed so they can be opened without running anything. About 640 words, roughly four and a half minutes read
aloud.

The 300-page manuscript for phase 03 and the eight-finished-hour corpus for phase 08 are still to be found (a
public-domain novel is the likely source).
