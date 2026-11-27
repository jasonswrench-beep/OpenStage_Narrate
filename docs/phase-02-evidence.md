# Phase 02 evidence: the ACX checker preview

2026-11-27, the owner's Windows 11 computer. States kept apart: implemented, verified in a test, verified on this
computer, verified with a retailer.

| Task | State | Evidence |
|---|---|---|
| 2.01 Open files and folders | **Verified on this computer** (development build, driven by script) | Picker, folder picker and drop are handled on the Rust side; folders come in name order, non-audio files are left out, repeats are not added twice (`session.rs` tests). Cancelling keeps the list and the finished results, and a cancel before any file finished says so (scenario test). Unreadable files are reported while the rest are checked (Phase 01 golden tests). |
| 2.02 File and package modes | **Verified on this computer** | File mode judges a WAV as a master and an MP3 as an upload, with book rules softened to warnings (golden test `file_mode_judges_each_file_as_what_it_is`). Package mode needs a role for every file and never guesses one; the list order is the listening order. Both were driven in the window. |
| 2.03 Findings view | **Verified on this computer**; playback heard by nobody | Verdict, counts, each file's headline and findings (problems first, with what was found, what was expected, what to do and where), passed checks on request, the book's findings. Playback of a region runs on the real sound output (scenario test, on −70 dB room tone so it was not heard); MP3 seeking matches a full decode (golden MP3 test). |
| 2.04 PDF and JSON reports | **Verified in tests** | Both name every file with its size and SHA-256, the scope, the profile and measurement versions and every result, including the checks for a person. The PDF is tagged (structure tree, title, language, page numbers as artifacts); pypdf reads it in strict mode and Ghostscript renders it. A file changed after checking blocks saving, in the window and in the command (scenario test). The save dialog itself was not driven. |
| 2.05 Compare with ACX Audio Lab | **Started** | One real file compared on 2026-11-27: every value Audio Lab reports (run time, RMS, peak, bit rate and method, sample rate, spacing, file type) matches ours, within Audio Lab's 0.1 dB rounding; see [audio-lab-comparison.md](audio-lab-comparison.md). Still to run: the eleven-file comparison set at the limits (`narrate-proto comparison-set`). |
| 2.06 Offline and clean install | **Prepared, not run** | [clean-install-test.md](clean-install-test.md). Known so far: the page's own network requests are refused by its content policy; no account; per-user installer. |
| 2.07 Ship the preview | **Not done; waiting for the owner** | Workflow and known limits are written ([checker-preview.md](checker-preview.md)). Building and signing a release installer needs a tagged commit under the release rules, and the owner's go-ahead. |

## The window, driven

Tools in `tools/dev/` drive the development build through WebView2's DevTools port: `drive-checker.mjs` (add files,
check in a mode, read the page, screenshot) and `drive-scenarios.mjs` (12 checks: progress and cancel, a cancel before
any file finished, saving blocked after a cancel, the list kept, a complete check, saving allowed, a changed file
reported, saving blocked in the page and refused by the command, playback starting and ending on the real output with
no error). All 12 pass. The development-only command they use (`dev_add_paths`) is absent from the release build;
calling it there is refused ("Command dev_add_paths not found").

Screenshots: `docs/evidence/phase-02-start.png` (release build) and `docs/evidence/phase-02-results.png` (file mode on
the MP3 golden set; the full-page capture draws the fixed top bar and status line over the content, which the real
window does not).

## Accessibility

The suite's own checker (`openstage-a11y` from openstage-core), run on snapshots of the live page (the start page, and
a results view with a finding list open): **0 failures**. It found one real fault on the way, now fixed: a file's
"Show the checks" button pointed `aria-controls` at a region that was absent while collapsed. Left for a person:
reading order with a screen reader, colour never being the only signal, and a keyboard-only pass (TESTING-TODO).

## Security shape

The page has no file-system, dialog or shell permission. Every path comes from a picker, folder picker or drop
handled in Rust; the page names files only by their place in the list or report. The save dialog runs in Rust, so the
page cannot choose where a file is written. Every command is listed in `build.rs` and granted only to the main window.

## Release build

`npx tauri build --no-bundle` gives `openstage-narrate.exe`, 7.6 MB, which starts and shows the start page.
