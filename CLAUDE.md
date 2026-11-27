# OpenStage Narrate

Windows-first, offline audiobook recording and production for a single human narrator, delivering to Audible through
ACX. Part of the OpenStage suite. Apache 2.0.

The build order is `ROADMAP.md` (the OpenStage Narrate Build Checklist, November 2026). Work top to bottom within a
phase; a task is done when its result can be demonstrated or a test passes; a phase is done at its gate. Anything not
on `ROADMAP.md` is agreed with the owner first. The product proposal is `docs/source/OpenStage_Narrate_Product_Proposal.docx`.

## Layout

- `core/`: the engine, `narrate-core` (Rust). Every read, write and measurement of audio, and the checker.
  `intake.rs` (identify a file by its contents, never stop on a bad one), `analysis.rs` (one streaming pass: RMS,
  sample peak, true-peak diagnostic, 10 ms level timeline, audio fingerprint; `MEASUREMENT_VERSION`), `roomtone.rs`
  (noise floor: measured, intermittent or insufficient; digital silence apart), `spacing.rs` (head and tail, a
  confidence per end, boundaries a person sets), `profile.rs` + `profiles/acx.json` (the versioned rules as data),
  `check.rs` (applies file and book rules; package manifest; overrides), `report.rs` (five statuses, findings, verdict,
  text report). `wav.rs` (tolerant streaming reader, crash-safe writer, `recover`), `mp3.rs` (frame scanner,
  streaming Symphonia decode), `fixtures.rs` (generated audio with expected values). `src/bin/narrate-check.rs` is the
  command line. `tests/golden.rs` is the Phase 01 gate; `tests/docs.rs` keeps `docs/checks.md` in step with the
  profile (`UPDATE_DOCS=1 cargo test -p narrate-core --test docs` rewrites it).
- `prototype/`: Phase 00's command-line prototypes, `narrate-proto`, and `tests/golden_mp3.rs` (MP3 golden files
  made with LAME). Never shipped; the engine itself has no encoder (decision D7). `audio.rs` is the capture shape the
  recorder will use (cpal callback → rtrb ring buffer → writer thread); `tests/crash.rs` kills a real recording process
  and checks recovery sample by sample.
- `app/`: the Tauri window, laid out like OpenStage Package Doctor's. `src/` TypeScript, bundled by `build.mjs` into
  `web/`; `src/openstage-ui.css` is the suite's shared look, version 1, copied unchanged from
  `openstage-author/design/openstage-ui.css` (change the master first); `src/app.css` is this product's styles.
  `src-tauri/` is the Rust side: each command is listed in `build.rs` and granted only in `capabilities/default.json`.
  `src-tauri` is **not** in the root Cargo workspace (`exclude`), like the other OpenStage programs.
- `fixtures/benchmark/`: the benchmark script; `tools/make_benchmark.py` rebuilds its Word and EPUB copies.
- `tools/dev/`: `read-window.mjs` and `shot-window.mjs` read or screenshot the running program's page through
  WebView2's DevTools port (set `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9337` before starting it).
- `docs/`: `release-boundaries.md` (0.01), `decisions.md`, `setup.md`, `fixtures.md`, `benchmark.md`, and
  `phase-00-evidence.md`.

## Rules

- **Human narration, offline, ACX first.** Nothing synthesises speech; nothing needs a network or an account; no
  telemetry. ACX is the only tested destination until phase 10.
- **Check the file that exists.** Every check of delivered audio reads the actual file (frames, decoded samples), never
  the export settings or the file name. Encoding MP3 lowers the level by about 0.27 dB (phase-00 evidence), so a
  WAV's measurement never stands in for its MP3's.
- **Takes are immutable.** Nothing overwrites a recording: `SafeWavWriter::create` and `recover` refuse to. Edits are
  operations over untouched originals.
- **Honest results.** Pass, fail, warning, review required, not applicable. Anything that needs listening is never
  shown as a pass. Decisions use unrounded values. When a measurement is unsure (no clear room tone, a click near a
  boundary) the result is review required, not a guess.
- **Rules are data.** Limits live in `core/profiles/acx.json` with their source URL and the date checked; change the
  profile's version when a rule changes, and `MEASUREMENT_VERSION` when a method changes. Keep source quotes short.
- **Keep the states apart** in every record of progress: implemented, verified in a test, verified on real hardware,
  verified with a retailer. Never claim hardware or listening that did not happen.
- **Wording** (decision D5): the program, README and release notes do not describe it as an alternative to a named
  product. Comparisons with other tools stay in `ROADMAP.md` and `docs/`.
- **Accessibility of the window**: everything by keyboard and screen reader; states always in words, never colour
  alone; contrast measured and written beside each colour.
- **Private material stays out of git**: recordings of people, manuscripts that are not ours, generated audio
  (`.gitignore`).
- **Licences**: every component that ships is listed in `NOTICE`. No GPL; LGPL only as decided in D3.

## Checks before a commit

`RUN TESTS.bat` (or the three commands in `docs/setup.md`) must pass. After changing the window, build it
(`npx tauri build --no-bundle` in `app/`) and look at it.

## End of a work session

Record in `docs/phase-NN-evidence.md` (or the phase's notes) the last verified task, the commit, the evidence, any
blocker, and the next unblocked task.
