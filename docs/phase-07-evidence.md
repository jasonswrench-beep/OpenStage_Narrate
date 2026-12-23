# Phase 07 evidence: mastering and ACX delivery

Kept apart, as everywhere: implemented, verified in a test, verified on real hardware, verified with a retailer.
Everything here so far is the engine, tested with generated audio. Nobody was recorded and nothing was listened to.

## The encoder (decision D3), 2026-11-30

The owner chose LAME as a separate DLL (`libmp3lame.dll`, loaded at run time, LGPL, replaceable). See
`docs/decisions.md` D3, which also records the new check for a permissive encoder.

## How these were checked

The owner asked on 2026-11-30 for no full test runs that day, to save usage: each change was checked with the tests
that cover it (named below), not `RUN TESTS.bat`. The full run followed on 2026-12-01 at `bcb087f`, and everything
passed: the engine and prototypes (unit tests 107 passed, 2 timing tests ignored as always; every integration test
file; both crash tests, on a generated signal), the page's 27 Node tests, the type check, and the window's Rust tests
(7). The log is `test-results\2026-12-01_145859.txt` (not committed).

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

## 7.04 The asset list (engine): implemented, verified in a test

`core/src/project/assets.rs`, `build`: opening credits, the book in outline order, closing credits, and the retail
sample apart, each with its delivery file names, titles, lengths and whether its master is current. What stops
delivery is listed in words: missing or extra credits or samples, a sample over the profile's 5 minutes, a sample
that uses the representative checkpoint (the audition) take, a section not recorded, not mastered or changed since,
a file over the profile's 120 minutes, file names empty, clashing, or not sorting in listening order. What a person
confirms (credits by listening, cover, file names, sample content by listening, and continuation headings when a
section is split) is recorded with a fingerprint, so a confirmation stops standing when what it covered changes. The
list is ready only with no problems and every confirmation standing; the encoded files are still checked in 7.07.

`core/tests/assets.rs`: a complete five-section package in listening order needs its four confirmations before it is
ready; a re-mastered chapter leaves the credits confirmed and a changed opening credits master does not; the
checkpoint take in the sample, lost closing credits, a misordered outline, a clashing name and a long sample are each
reported.

There is no cover image in the project yet: the cover is confirmed by a person; checking its size and format is
7.09's.

## 7.05 Splitting long sections (engine): implemented, verified in a test

`assets::suggest_split` divides a section over the profile's file limit into parts of about equal length, each
break in the longest pause in the stretch before it (a minute, or a tenth of the limit if shorter), every part under
the limit by that margin, each with a suggested heading ("Chapter One, continued"). Nothing is set until the person
sets the points (`set_split`), which requires a heading for each later part. The asset list previews the parts'
file names, lengths and order; the unsplit master is unchanged. An edit after splitting asks for the points to be
checked again.

`core/tests/assets.rs`, with a copy of the ACX profile whose file limit is half a minute (so no hours of audio are
needed): a 40-second chapter gets one split inside a pause, the parts are named and timed, each under the limit, the
master is the same record as before, and an edit makes the split need checking.

**Not done for 7.04 and 7.05:** the window, and listening. The suggestion prefers pauses, not passage boundaries;
that may need refining once real readings are split.

## 7.06 Encoding MP3s (engine): implemented, verified in a test

**The DLL.** `tools/build-lame-dll.ps1` builds `libmp3lame.dll` from the LAME 3.100 source cargo had already downloaded
for the prototype (mp3lame-sys 0.1.11), with the same files and flags that crate uses on Windows, plus LAME's decoder,
so the DLL has LAME's standard exports (`include/lame.def`) and any libmp3lame 3.100 or later can replace it. It sets
the compiler's paths itself, because `vcvars64.bat` failed here on a long PATH. Built 2026-11-30 with Visual Studio
18's MSVC: 550,912 bytes, SHA-256 e37cfcc92029073028980b14a3f557542db1a0c4152407a5e1b1dacb34be3101, in `target\lame\`
with LAME's licence (`LAME-COPYING.txt`) and `BUILD.txt`. It is a build product and is not committed. Nothing was
downloaded.

**The encoder.** `core/src/encode.rs` loads LAME at run time (`libloading`, ISC) and never links it; without the DLL
the error says it is not installed. A stretch of a master is read a second at a time, converted to 44.1 kHz with a new
streaming form of the engine's resampler (`resample::Stream`, the same output as the whole-buffer one), and encoded
as 192 kbps CBR mono at LAME quality 2 with its Info tag (the Phase 00 prototype's settings). Progress after every
second; cancelling removes the partial file; an existing file is never written over. The written file is then
scanned frame by frame: MPEG-1 Layer III, 44.1 kHz, mono, constant 192 kbps, the Info tag, no damage, and its length
against the source. `core/src/project/export.rs` makes the jobs from the asset list (each part of each section, in
listening order, the sample last) only from current masters, and encodes them in turn with one progress count.

`core/tests/encoding.rs` (3 tests, against the built DLL): a missing DLL is said in words; a 48 kHz master stretch
becomes a file that passes the frame scan, decodes at 44.1 kHz mono with its level within 0.3 dB of the source's
?20 dB RMS, and is byte for byte the same when made again; no overwrite; a cancelled job leaves nothing. A package of
credits, a chapter split in two, and a sample encodes to five files in listening order, each the right length, and
is refused once a chapter's master is out of date. `resample` unit tests: streaming equals whole-buffer within 1e-5.

`RUN TESTS.bat` now builds the DLL when it is missing; that step did not run in the 2026-12-01 full run, as the DLL was already built.

**Not done:** the window (progress bar, cancel button, choosing the folder); 7.07's full checker on the encoded files;
7.08's staging and manifest; shipping the DLL beside the packaged program (phase 08); listening to the MP3s.

## 7.07 Final-file validation (engine): implemented, verified in a test

`core/src/project/delivery.rs`, `validate`: the checker from phases 01 and 02 runs on the actual encoded MP3s
(frames and decoded samples) as a package, with the roles, order and titles from the asset list. Every finding that
is not a pass is placed: its file, its section, and where to listen, in seconds in the file and in frames of the
section's edit (for the editor). The profile's listening checks stay "review required" unless a person has settled
them: credits and sample by the asset list's confirmations, chapter headers and overall quality by the book's
signoff (phase 06) while it is approved and still stands. Nothing that needs listening is ever shown as a pass by
itself.

## 7.08 Protected exports (engine): implemented, verified in a test

`delivery::deliver`: encodes into `exports/staging/`, checks it, writes `manifest.json` (every file with what it was
made from, settings, encoder version, checksums, the verdict, whether complete and why not), and promotes it with one
rename into `exports/delivery/NNN <time>`. A machine failure keeps it in staging, unpromoted. Waiting on a person
promotes it marked incomplete (folder name, manifest, `INCOMPLETE.txt`). Cancelling keeps the finished files and
their record; a retry keeps those that still have their checksums. A file whose job fingerprint matches one in the
latest delivery is copied byte for byte rather than encoded again. Earlier deliveries are never touched; numbers are
never reused.

`core/tests/delivery.rs` (2 tests, with the built DLL, 48 kHz generated readings with room tone, mastered through a
delivery preset at the suggested level): with nothing confirmed, no machine check fails, the package is promoted
marked incomplete and every remaining issue is a listening check; once confirmed and signed off, a second delivery is
complete, has no open issue, settles four listening checks, and copies every file from the first. After Chapter Two
is corrected and re-mastered, a third delivery makes only Chapter Two again; every other MP3 is byte for byte the
same. A run cancelled during the third file keeps two, and the retry keeps them unchanged (same bytes, same
modification time). A chapter turned down 10 dB fails its loudness check on the MP3: the package stays in staging,
unpromoted, with the failure placed in `02 Chapter One.mp3`, section s-2. A missing closing credits stops a run before
encoding.

**Partly shown for 7.09:** replacing one chapter leaves the other MP3s byte for byte unchanged (the masters too: an
unchanged section is never re-mastered). Still to do there: the sample and report following a change, and checking a
cover's size and format.

**Not done for 7.07 and 7.08:** the window (the issue list with "listen here", the progress and cancel, choosing a
folder outside the project to copy a delivery to); listening; a real reading.

## 7.09 Replacing one chapter, and the cover (engine): implemented, verified in a test

Replacing a chapter: re-master it and deliver again; the delivery copies every unchanged file byte for byte from the
latest delivery and says what changed (`changes`: the previous delivery, files made again, added, removed and
unchanged). Each delivery also carries the checker's report (`check-report.txt`, `check-report.json`). The retail
sample's confirmation now covers every section that plays the same takes, so a corrected chapter the sample was cut
from asks for the sample to be listened to again. The retail sample may now be cut from the book's own takes (before,
every section could only use its own; ACX expects the sample to come from the book).

The cover: `core/src/cover.rs` reads a JPEG, PNG or TIFF's format, pixel size and colour channels from its bytes;
`assets::set_cover` copies it into `references/` (never over a file) and records it; the asset list checks it against
the profile's new `cover` rules (JPG/PNG/TIF, square, at least 2400 ? 2400, 24-bit RGB, at most 8 MB) and lists what
a person looks at (title and author shown, no logos, barcodes or jacket pictures, sharp text). The cover confirmation
stands for one picture only. The delivery copies it beside the files as `cover.<ext>`. **The source:** ACX's cover
art page (help.acx.com), seen only through a search summary on 2026-11-30, so it is recorded as not yet confirmed and
the requirements are warnings until someone reads the page and sets `verified`. The 72 dpi minimum is not checked
(pixel size is what matters for a picture shown on screen). Profile version 2026.11.30; `docs/checks.md` regenerated.

Tests: `cover.rs` unit tests (2); `core/tests/assets.rs` (a CMYK 1600 ? 2400 cover gives three warnings and three
looks, the confirmation stands for that picture and not its replacement, the first picture is kept; a sample cut
from Chapter One's take needs listening again after Chapter One changes, not after Chapter Two); `core/tests/delivery.rs`
(the third delivery's `changes` name only `03 Chapter Two.mp3` as made again and four unchanged; the cover and the
report are in the folder). The golden tests (14), the docs test, the editing and proofing gates and the timeline
unit tests still pass.

## 7.10 The full audio round trip (engine, generated audio): implemented, verified in a test

`core/tests/roundtrip.rs`: a 48 kHz take, edited (a cut inside speech with a 10 ms crossfade), mastered through a
delivery preset (high-pass, limiter at -4 dBFS) at the suggested trim (+18.21 dB, no limiting, nothing flagged),
rendered to a 24-bit WAV and encoded with the built DLL. Measured by the checker, master against MP3 (2026-11-30):

| | Master (WAV) | MP3 |
|---|---|---|
| RMS | -20.000 dB | -20.265 dB |
| Sample peak | -8.070 dBFS | -8.335 dBFS |
| Room tone | -66.58 dB | -67.62 dB |
| Head / tail | 1.00 s / 2.99 s | 1.00 s / 2.99 s |

The MP3 is 0.27 dB quieter, as phase 00 measured for encoding (which is why the MP3, not the WAV, is what is
checked). No machine check fails on the MP3. The decoded MP3 lines up with the master with no offset (LAME's Info tag
is honoured), and around the join every 10 ms window above -50 dB is within 1 dB of the master's. Checking the MP3
again gives the same values and findings.

**A real voice (2026-12-21), with the owner's go-ahead.** `a_real_voice_take_when_one_is_named` was run on three of
the owner's private recordings (in `fixtures/private/`, never committed): Recording A (mono, 48 kHz, 16-bit, 14.8
minutes) as it is, and Recordings B (14.8 minutes) and D (21.5 minutes) through mono copies made in a scratch folder.
B and D are stereo 32-bit float with the two channels identical sample for sample, so the copies lose nothing. Each
went in as a take and through the Delivery preset at the suggested level to a WAV master and an MP3 from the built
LAME DLL. Each MP3 was then checked as the file to upload. Release build, 25 to 36 s each. All three passed.

| | Trim / limiting | Master RMS | MP3 RMS | Master peak | MP3 peak | Room tone master / MP3 | Head / tail |
|---|---|---|---|---|---|---|---|
| A | 7.09 / 5.97 dB | −20.238 dB | −20.502 dB | −4.001 dBFS | −4.180 dBFS | −73.50 / −73.85 dB | 0.43 / 1.26 s |
| B | 14.46 / 6.74 dB | −20.624 dB | −20.888 dB | −4.001 dBFS | −3.948 dBFS | −91.86 / −96.26 dB | 0.45 / 1.07 s |
| D | 12.91 / 7.71 dB | −21.036 dB | −21.301 dB | −4.001 dBFS | −3.453 dBFS | −71.35 / −71.69 dB | 1.10 / 1.66 s |

- **Level:** each MP3 is 0.265 dB quieter than its master, as phase 00 measured and as the generated take showed.
  All three are inside ACX's −23 to −18 dB.
- **Peaks:** encoding raised B's peak by 0.05 dB and D's by 0.55 dB. D's MP3 is at −3.45 dBFS, under the −3 dBFS limit
  but with only 0.45 dB to spare. The limiter's 1 dB margin under −3 dBFS held on all three, though D used more than
  half of it. This is why the MP3, not the master, is what is checked.
- **Room tone:** within 0.4 dB for A and D. B's is very quiet (−92 dB, the recording's gaps are close to digital
  silence) and the MP3 measures 4.4 dB lower there, far under ACX's −60 dB either way.
- **Spacing:** head and tail are the same to the sample in master and MP3. A's and B's heads (0.43 and 0.45 s) are
  under ACX's 0.5 s, so the MP3 check warns. That is the recordings' own spacing, which this test does not edit.
- **Needs listening:** B and D needed more than 6 dB of limiting, and the plan says so ("the loudest moments would be
  turned down by 6.7 dB, which may be heard"). Whether that is audible is for a listener.
- **A join on a real voice (added the same day).** The test now takes a phrase out the way a narrator would: from
  the middle of the first pause (0.3 s or longer) after a third of the take to the middle of the first one at least 8 s
  later, with a 10 ms crossfade. The cuts took out 16.68 s of A (at 301.12 s), 19.27 s of B (at 304.84 s) and 12.84 s
  of D (at 444.15 s). Within a second of each join the decoded MP3 is within 0.30, 0.30 and 0.31 dB of the master in
  every 10 ms window above −50 dB (120, 161 and 109 windows). The largest jump between neighbouring samples within
  25 ms of the join is 0.00104, 0.00190 and 0.00078. Within a second of it, the speech jumps by more than that one time
  in 1000: 0.067, 0.054 and 0.088. So no click was added, and the test now checks this. The 0.1 s at each join is 9 to
  34 dB above the quietest window nearby. Compared with the take on both sides of the cut, that is the pause's own
  breath and word endings: in B and D the master follows the take within about 2 dB window by window. In A the
  high-pass filter changes the pause too much for that comparison, but there is no step at the join. Level, peaks,
  room tone and spacing came out as in the table, within 0.2 dB. Each recording's run took 25 to 40 s.
- **Not covered:** these are finished files exported from another program, not takes recorded through this program's
  booth. So 7.10 is verified on real voices, joins included, but not on audio recorded through the program. Whether a
  join sounds natural is for a listener.

## Stage 2: the window (2026-11-30): implemented, partly checked

`app/src-tauri/src/deliver.rs` (commands `deliver_view`, `deliver_master`, `deliver_suggest`, `deliver_suggest_split`,
`deliver_listen`, `deliver_cover`, `deliver_run`, `deliver_cancel`, and `dev_deliver_cover_path` in development
builds; each listed in `build.rs` and granted in `capabilities/default.json`). The package is made on a thread of its
own from a copy of the manifest, with "deliver-progress" and "deliver-finished" events. The MP3 encoder is looked for
beside the program, and in development builds also in `target\lame\`. `app/src/deliver.ts` is the panel on the Book
tab ("Master and deliver"); its words are in `deliverview.ts`, tested under Node (5 tests).

Checked: `tsc --noEmit`, the page's Node tests (26 in all), the Rust side compiled in development and release, and
`npx tauri build --no-bundle` (built 2026-11-30). **Not checked:** the window was not opened, looked at, driven or
read by a screen reader. It may list audio devices when it starts, and the owner's rule is to ask first; no drive
script exists for it yet (`tools/dev/drive-deliver.mjs` is next). The packaged program does not yet carry the DLL
(phase 08).

### The window driven (2026-12-01): verified in a drive script

`narrate-project demo-book FOLDER` (new) makes a small book recorded with generated audio (credits, two chapters, a
sample; nobody is recorded). `tools/dev/drive-deliver.mjs` drives the Deliver panel in a development build, started
with a fresh WebView2 data folder (`WEBVIEW2_USER_DATA_FOLDER`) so the page could not remember an open booth: the
booth was never opened and no input device was listed; the output was silenced. Through the panel's own buttons: the
Delivery preset added and chosen; the level suggested and used for all five sections (+18.5 to +19.7 dB); every
section mastered (each master measures -20.00 dB RMS); listening as mastered (level-matched, -18.4 dB); the cover
(from a path: a drive cannot use the file dialog) passes its checks with its three looks listed; the four
confirmations made; the book signed off; the package made, ready to upload, with five MP3s, the cover and the
reports; Chapter Two changed, mastered and delivered again, and only `03 Chapter Two.mp3` made again, the panel
saying so. **All 25 checks pass.**

Found and fixed while driving: delivery paths were written with mixed separators (`exports/delivery\001 ...`), now
joined part by part; the cover's looks read "Look: look:"; a state and the next sentence ran together without a full
stop. The script's own first run read a result from before its second package; it now waits for the old result to
clear.

The suite's checker (`openstage-a11y`, release build from openstage-core) on a snapshot with the panel open:
**0 failures**; the one review item is the inactive tab's `tabindex="-1"` (the ARIA tabs pattern, as in phase 06).
Left for a person: NVDA, keyboard only.

Screenshots: `docs/evidence/phase-07-deliver.png` (ready, before making the package), `phase-07-package.png` (made).

### The encoder ships beside the program (2026-12-01): implemented, checked in a build

`tauri.conf.json` lists `libmp3lame.dll`, `LAME-COPYING.txt` and `LAME-SOURCE.txt` (new: where the source is, that it
is unchanged LAME 3.100, how it was built, the offer of the source, and that it may be replaced) as resources, so
they sit beside `openstage-narrate.exe`, where the program looks. `app/build.mjs` builds the DLL first when it is
missing. Checked: after `npx tauri build --no-bundle` the three files are beside the release program, and the encoding
tests pass with the rebuilt DLL (SHA-256 5f565ef0..., differing from the first build's only by the compiler's time
stamps). Not checked: the NSIS installer (phase 08), and the release program itself encoding (it was not started).

### Two gaps closed (2026-12-01)

The Deliver panel has its own name field for confirmations (shared with proof-listening's, so a name is written
once); a confirmation without a name says so and moves to the field. Suggested split points can be moved by hand
before they are set: each has a time (minutes:seconds, read by `parseClock`, tested under Node) and its continuation
heading. The drive script now writes its name in the field: **27 of 27 pass.** Splitting itself cannot be driven on
the demo book (its sections are far under ACX's 120 minutes, and the window uses the ACX profile); it is tested in
the engine (`core/tests/assets.rs`).

### Splitting and cancelling driven (2026-12-02): verified in a drive script

`narrate-project demo-book FOLDER --long` (new) makes the same book with Chapter Two over two hours: one ten-minute
generated take used twelve times (2:05:29), so the take on disk stays at 90 MB. `node tools/dev/drive-deliver.mjs
PORT BOOK SHOTS --long` drives it in a development build started the same way (fresh WebView2 folder, booth never
opened, no input device listed, output silenced; built with `CARGO_PROFILE_DEV_OPT_LEVEL=2`, as the unoptimised
build is too slow for two hours of audio). Through the panel's own buttons:

- the panel says `03 Chapter Two` is over ACX's 120-minute limit for a file; one split point is suggested, in a pause,
  at 1:02:43; it is moved by hand to 1:02:42 and set, and the split lands exactly there (3762.00 s): two parts of
  62.7 and 62.8 minutes, the second starting "Chapter Two, continued"; the length no longer stops the package, and
  "I listened to the start of each part" joins the confirmations;
- every section mastered at -20.00 dB RMS (Chapter Two's level suggestion measures two hours, so it takes a while);
- the package started, cancelled once it had made progress: "Not made: cancelled", nothing delivered, the finished
  `01 Opening Credits.mp3` kept in staging; made again: six MP3s, Chapter Two in two parts, every file under the
  limit (made in 984 s, the encoding and the checks on two hours of MP3 in this development build).

The package is delivered but **flagged incomplete**, for one reason only: `03 Chapter Two part 1.mp3` ends with
0.59 s of room tone, under the 1 s ACX recommends (a warning, with "Listen here" at 1:02:41). That is right: the demo's
pauses are all 0.6 s, so no split in it can leave more. In a real reading the narrator moves the point into a longer
pause. The script expected "Ready to upload" at first; it now expects the package delivered and, if incomplete, only
for that tail. The second run's result meets that; the script was corrected after the run and has not been rerun
whole (18 minutes).

Found and fixed: once split points were set, the suggestions stayed open and still showed the suggested time (1:02:43)
beside the set one (1:02:42), even after the panel was closed and opened. They now close when the points are set, and
the parts list shows the points. Checked in the rebuilt window on the split book: suggested again, set, the
suggestions closed, the parts list read the new times; the page's 27 Node tests and `tsc --noEmit` pass. The first
drive run also caught the script giving the two-hour level suggestion only 8 s; it now waits.

Screenshots (taken before that fix, so the suggestions are still open in them): `docs/evidence/phase-07-split.png`
(ready, split set), `phase-07-split-package.png` (delivered, incomplete for the short tail).

## 2026-12-22: the cover rules against ACX's own page (7.09)

**State: the page read; the rules implemented, verified in tests and in a development build (`drive-deliver.mjs`, all 32 checks). Not yet: a real
cover, or ACX's own upload.**

ACX's page is now https://www.acx.com/help/article/cover-art-requirements (the old help.acx.com address redirects
there). Read on 2026-12-22 and compared with the profile rule by rule. Profile version 2026.12.22; `verified` set;
`docs/checks.md` regenerated.

| Rule | Before | Now |
|---|---|---|
| Outside a measured requirement | Warning (source not confirmed) | Fail: it stops the package |
| Colour | Exactly 24-bit RGB | RGB of 24 bits or more, as the page says "minimum". Transparency, which the page does not mention, is a warning. CMYK, greyscale and 256-colour pictures fail |
| Resolution | Not checked | Under 72 dpi fails; a file that does not say is a warning |
| For a person to look at | Three lines | Eight, and one piece of advice: keep clear of the "Only from Audible" corner |
| The confirmation | Title, author and narrator | Title and author: the page does not ask for the narrator |

- Resolution is read from a JPEG's JFIF header or Exif data, a PNG's `pHYs` and a TIFF's tags. 72 dpi stored as a whole
  number a centimetre (28) or a metre (2834 or 2835) counts as 72.
- The page does not say how it counts a megabyte; 8 MB stays 8,000,000 bytes, the stricter reading.
- **Leave the cover out** is new in the panel: a failing cover now stops the package, and there was no way to take one
  out. The picture stays in the project.
- A cover added before this keeps its earlier confirmation, and is asked to be chosen again, as its resolution was not
  read then.
- Fixed on the way: a TIFF with two channels had its bits per channel read from the wrong place.
- Tests: `cover.rs` (6), `core/tests/assets.rs` (a failing cover stops the package; left out, it does not),
  `deliverview.test.ts` ("Fails" in words).
