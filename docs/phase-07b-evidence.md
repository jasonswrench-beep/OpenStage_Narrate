# Phase 07b evidence: repair and clean-up

Kept apart, as everywhere: implemented, verified in a test, verified on real hardware, verified with a retailer.
Everything here so far is tested with generated audio. Nobody was recorded and nothing was listened to.

## 7b.01 Reduce steady room noise: implemented, verified in a test and in the window (2026-12-18)

**Engine.** `core/src/denoise.rs`:

- The noise is learned from room tone: the mean power in each band of 43 ms Hann frames. The loudest tenth of the
  frames is left out, so a stray sound in the room tone does not count as noise. At least 0.5 s and at most 30 s of
  room tone are used.
- The noise reduction works in frames three-quarters overlapped. Each band gets a Wiener gain from its
  signal-to-noise ratio, smoothed from frame to frame with Ephraim and Malah's decision-directed estimate, which keeps
  the leftover noise from warbling. No band is turned down further than the preset's limit.
- The downward expander opens quickly and holds for 60 ms before it closes, so word endings and breaths are not
  chopped.

`realfft` (already in the program through rubato) does the transforms. `NOTICE` says so.

**In the chain.** `core/src/mastering.rs` runs the stages in this order: high-pass, noise reduction, expander,
compressor, de-esser, gain, limiter.

- Each new stage can be bypassed for listening.
- The noise reduction's delay is made up, as the limiter's is, so a master still lines up sample for sample with the
  edit.
- `learn_room` learns the room tone as it sounds after the high-pass.
- The expander's threshold is a set number of dB above the room tone's level as it reaches the expander, which is
  after the noise reduction.

**Which room tone.** `core/src/project/masters.rs` uses the newest approved room-tone take at the chapter's rate that
is not set aside.

- With none, the two stages do not run, and the suggestion says why.
- A master records the take as `room_tone`, and approving a newer one makes the master stale.
- A master also records `voice_change_db`: the change in level of the frames 20 dB or more above the noise, which is
  how much the voice itself was turned down.
- Manifest schema 7, because a schema-6 program would drop the new fields.

**Before and after.** The suggested level now gives the room tone as recorded and after noise reduction and the level
change. It flags a chapter for listening when the voice was turned down by more than 1 dB. That threshold,
`targets::AUDIBLE_VOICE_CHANGE_DB`, and the preset limits (reduction 0 to 30 dB; expander 0 to 30 dB above the room
tone, 1:1 to 4:1, at most 20 dB) are working values, still to be tuned by listening.

**Tests.**

Unit tests in `denoise.rs` (4):

- With no reduction allowed, the output is the input, in time.
- Steady noise is lowered by 10 to 12.5 dB at a 12 dB limit, and a tone above it is kept with its noise 6 dB lower.
- Room tone that is too short, or digital silence, is refused.
- The expander lowers only what is under its threshold, by exactly its range.

`core/tests/noise.rs`: a voice-like reading in white noise at −55 dB RMS, at 44.1 kHz.

- With high-pass and limiter only, the suggestion says to reduce the noise or record again.
- With noise reduction but no approved room tone, it says one is needed.
- With the room tone approved, the run printed: room tone −55.0 dB as recorded, −62.0 dB expected; voice −0.02 dB;
  trim +15.3 dB.
- The master measured room tone −62.0 dB, level −20.0 dB RMS and peak −4.9 dBFS, and had the take's length.
- The take was unchanged, byte for byte.
- A newer approved room tone makes the master stale, and this survives reopening.

Full run 2026-12-18:

- `cargo test --release --workspace`: all pass (125 unit tests, 2 timing tests ignored as always, every integration
  file, both crash tests).
- Page: Node tests 43/43; `tsc --noEmit` clean.
- Window: Rust tests 11/11.
- `npx tauri build --no-bundle` built.

**The window.** `narrate-project demo-book FOLDER --noisy` (new) makes the demo book in a −55 dB room, with an approved
room tone. `tools/dev/drive-noise.mjs` (new) drives a development build on it.

How it was run:

- The program had a fresh WebView2 folder, so the booth was never opened and no input device was listed.
- Its window was on screen two (the owner said screen two was free).
- The output was silenced, and the owner's recent-projects list was put back afterwards.

All 25 steps passed:

- Without noise reduction, the room tone would reach −39.0 dB.
- The three new fields each have a label and a hint.
- The suggestion said "Room tone as recorded: −55.0 dB; after noise reduction and the level change: about −62.0 dB"
  and the voice changed by 0.0 dB.
- Chapter One's master measured room tone −62.0 dB, level −22.4 dB RMS, voice −0.03 dB.
- Listening with the noise reduction bypassed said so.

The demo's quiet voice brings the level only to −22.4 dB with an 18 dB limit, because the room tone keeps its 2 dB
margin. That is inside ACX's range, but near its edge.

**Not done.** No real recording has been through it, and nobody has listened. Whether the voice sounds natural, and
the working values, are for 7b.11 (Recordings A, B…). One room tone serves the whole chapter: a chapter recorded over
several sessions uses the newest approved room tone, not each session's own. The box is left unticked, like 7.01 to
7.10, until a person has listened.

## 7b.02 Show a spectrogram: implemented, verified in a test and in the window (2026-12-18)

**Engine.** `core/src/spectro.rs`, built like the waveform's peaks:

- Each take's spectrogram is worked out once and cached in `edits/spectro/`. It has a column every 512 frames: a Hann
  frame of about 21 ms (1024 at 44.1 and 48 kHz), its power per bin averaged into 96 bands spaced on the mel scale
  from 0 Hz to half the rate, in 0.5 dB steps. A second level keeps the loudest of every 16 columns, for whole-chapter
  views.
- The view reads only the columns it needs from the cache file, a stretch at a time. A cache that is damaged, or was
  made from another file or with other settings, is worked out again.
- A chapter's column is the loudest of the take columns it covers, each moved by its segment's gain. Both sides of a
  crossfade are included, and silence is at the floor, as on the waveform.

**Tests.** Unit tests in `spectro.rs` (4):

- Every band has a bin, at 22.05, 44.1, 48 and 96 kHz.
- A 1 kHz tone at −6 dB is in its band at −12 to −5 dB, and 60 dB or more above every band an octave away. The coarse
  level keeps the loudest.
- White noise is level within 4 dB across the bands above 300 Hz.
- The cache is written and opened again; stretches read alone match one read of the whole; the chapter's view
  follows a delete and a −12 dB gain (within 0.6 dB); the coarse level is used zoomed out; a damaged cache is worked
  out again.

Timing (`spectro::tests::long_chapter_stays_responsive`, release, one hour at 44.1 kHz with 199 edits):

- The first pass took 3.4 s and made a 31.6 MB cache.
- After that, the whole chapter in 1,600 columns took 6.6 ms, ten seconds 1.1 ms, and ten minutes 1.8 ms.
- The waveform's peaks on the same chapter: first pass 0.7 s, whole chapter 5.3 ms.

**The window.** `edit_spectrogram` sends the bands' edges and the columns as bytes. It is granted like `edit_peaks`.

- The spectrogram is drawn below the waveform, inside the same focusable element, with `aria-hidden` on its canvas.
  A selection made in either is the selection in both, with the same keys and the same words.
- The element's name says it holds both; the help line says what the spectrogram shows.
- **Spectrogram: shown / hidden** is a toggle button with `aria-pressed`, and it is remembered.
- Shades run from white through #8fa9cf to #0d1b30, between −100 and −30 dB per bin. Those two levels are working
  values, chosen by looking.
- Every line on it (cursor, selection edges, joins, playhead) has a white edge and a black edge outside that, so one of
  them shows on every shade: black on white 21:1, black on #8fa9cf 8.74:1, white on navy 17.26:1. The selection edge
  #1f5fbf is 6.09:1 on white.
- Frequencies are marked at 100 Hz, 300 Hz, 1 kHz, 3 kHz and 10 kHz, leaving out any that would crowd another.

`app/src/editview.test.ts` covers reading the bytes, the shades, the bands' rows, the frequency marks and the words.
The full suite ran 2026-12-18 and passed: `cargo test --release --workspace`, Node 44/44, `tsc --noEmit`, window Rust
11/11. `npx tauri build --no-bundle` built.

`tools/dev/drive-spectro.mjs` (new) drove a development build on `narrate-project demo-book FOLDER --noisy`. It used a
fresh WebView2 folder (the booth was never opened), put the window on screen two and silenced the output. All 18
steps passed:

- The spectrogram has 224 shades: 3.7% dark (the speech) and 28.2% light (the room).
- Shift+Right selected 0:01.0 to 0:03.0, and the words said so. Both the spectrogram (82 columns) and the waveform
  (86) drew it.
- Dragging across the spectrogram with the mouse selected, put the focus on the element, and said the same words.
- Escape cleared the selection in both; zooming in drew the spectrogram again; hiding and showing worked.
- The cache was in `edits/spectro/`.

The first screenshots showed the 100 Hz and 300 Hz marks overlapping; crowded marks are now left out, and the second
run's screenshots are clean.

**Not done.** No screen reader was run on it: the words are the waveform's, which phase 05 checked. Nothing was
recorded or listened to, and none was needed for this task. The shading's two levels may want tuning on real
recordings (7b.11).

## 7b.03 Repair a selected range: implemented, verified in a test and in the window (2026-12-19)

**The three repairs.** Each is an edit over the untouched takes, tried and heard before it is kept.

- **Turn it down** (`Edit::TurnDown`): lowers each piece of the selection by a set amount from the gain it already
  has, never below −24 dB. Its joins get the 5 ms straight ramp a gain change already had.
- **Room tone**: the existing fill (5.06), matched to the nearby pauses.
- **Rebuild** (`core/src/repair.rs`, `Edit::Rebuild`, `Op::Rebuild`): up to 30 ms, from the audio either side.
  - The chapter is rendered around the span as it is heard (gains and crossfades included), with 60 ms either side.
  - Two methods are tried on audio already known: linear prediction (Burg, up to 80 coefficients), and repeating the
    last period of the sound (2.5 to 20 ms, found by normalised correlation). The end of the audio before the span is
    predicted from what came before it; the start of the audio after it from what came after. Prediction is used only
    if its error there is under a quarter of repetition's, because it fades toward silence in noise and still scores
    well on squared error.
  - Each side's guess is carried across the span and the two are crossfaded. The weights are scaled by how alike the
    guesses are, so the level holds for one sound seen from both sides and for unrelated noise.
  - The context, the rebuilt span and the context after are written once into `repairs/` as a repair take: a new kind
    of take, 32-bit float, one channel, named by section, span and a hash of its audio. `Op::Rebuild` enters the take
    and makes the edit in one journaled step. It is refused if the chapter was edited after the repair was worked out,
    and the same file kept again reuses its take. The edit's joins have no crossfade, since one would let the defect
    through; the rebuilt audio carries on from each side.
- Repair takes play, draw and render like any take. Places that list readings or room tone leave them out.

**What was tried and dropped.** A least-squares rebuild (Janssen, Veldhuis and Vries) was exact on clean tones and far
worse once a little noise was added. Prediction alone was worse beyond a millisecond or two. Measured against the
clean vowel, as dB of closeness:

| Span (noisy vowel, noise ±0.01) | Prediction alone (80 coefficients, both sides) | As built |
|---|---|---|
| 2 ms | 4 | 32 |
| 10 ms | 0 | 34 |
| 30 ms | 0 | 34 |

The span was first limited to 50 ms. A pitch falling 60 Hz a second came back at 6.6 dB there, so the limit is 30 ms
(`MAX_REBUILD_SECONDS`, a working value).

**Tests.**

- `repair.rs` (5 tests):
  - A vowel with room noise is rebuilt within 25 dB of the clean sound at 1 to 30 ms.
  - A falling pitch is rebuilt within 20 dB up to 10 ms and within 10 dB at 20 and 30 ms (measured: 25 to 37, then 17
    to 19, then 11.5 to 13.4).
  - Room noise is refilled within 2 dB of its level, at 2, 20 and 50 ms.
  - A 2 ms click is removed, within 0.02 of the clean sound, with no step at either end.
  - At a chapter's start only the audio after is used; with neither side it is refused.
  - Through the project: the rebuild is rendered from the chapter heard at −6 dB. It is clean through the span, and
    nothing before it changes. The same rebuild is one file. Keeping it enters one repair take, and keeping it again
    uses the same take. Undo brings the click back, and a repair worked out before an edit is refused. Too long, and a
    take that is not a repair, are both refused.
- `timeline.rs`: turning down is from each piece's own gain, its label, the −24 dB floor, and refusing 0 or less.
- `editview.test.ts`:
  - The three repairs, the refusals (no selection; a rebuild over 30 ms, said to a tenth of a millisecond; no room
    tone), the range heard, and when a tried repair no longer fits.
  - A selection under a second is told in hundredths ("Selected 0:01.67 to 0:01.68 (10 ms)"), since in tenths both
    ends of a 10 ms span were the same time.

The full suite ran 2026-12-19 and passed: `cargo test --release --workspace` (186), Node 45/45, `tsc --noEmit`, window
Rust 11/11. `npx tauri build --no-bundle` built, and `clippy` shows no new warnings.

**The window.** A **Repair the selection** group sits between Edit and Room tone.

- Its controls: the repair (a list), the amount for turning down, and **Try it and listen**. Trying changes nothing:
  `edit_rebuild_try` writes the file and holds the operation in the program, so the page never handles its name. The
  turn-down and room-tone repairs are previewed as edits.
- **Listen with the repair** and **Listen without it** play from two seconds before the selection to two after;
  `edit_play` takes `rebuild` for the one held. **Keep the repair** (`edit_rebuild_keep`, or the edit through
  `book_apply`) and **Do not keep it** finish the try.
- A tried repair is dropped as soon as the selection moves or the chapter changes. Its line goes without redrawing the
  page, so the focus stays in the waveform.
- A rebuild's label gives its length and where it starts ("Rebuild 10 ms at 0:01.7 from the audio either side"), since
  in tenths its two ends read the same. The piece under the cursor is called "rebuilt audio".

`tools/dev/drive-repair.mjs` (new) drove a development build on `narrate-project demo-book FOLDER --noisy`. It used a
fresh WebView2 folder (the booth was never opened), put the window on screen two and silenced the output. All 23
steps passed on the final run:

- A 100 ms rebuild was refused in words.
- A 10 ms span was selected by dragging on the closest zoom. It was tried, with its file written and the chapter
  unchanged, heard with and without, and kept as one edit with undo offered. It is a repair take, the length is
  unchanged, and undo takes it back.
- A 9 dB turn-down and a room-tone fill were each tried and kept.
- Moving the selection dropped a tried repair, and the focus stayed in the waveform.
- `drive-spectro.mjs` was run again afterwards and still passed all 18 steps.

Found and fixed while driving:

- At first the tried line stayed after the selection moved (the panel was not redrawn). Keep then refused, which was
  safe but confusing.
- The first run of the script stopped on a missing helper, and the recent-projects list was not put back: the test
  book was left at its top. It was taken out by hand, leaving the list as it was. The script now restores the list
  the moment it stops on any error, and each later run was checked against a copy of the list.

**Not done.**

- Nothing was listened to. The rebuild's quality on real narration, the 30 ms limit and the choice between the two
  methods are working values for 7b.11 (the owner's recordings, heard).
- No screen reader was run. The new controls are a labelled list, a number field and buttons, and the status line
  says each step.
- A file in `repairs/` that is tried and not kept stays in the folder, unnamed by the project. It is small, and the
  format document says it can be deleted.

## 7b.04 Repair mouth clicks: implemented, verified in a test and in the window (2026-12-19)

**What was built.**

- **Finding** (`core/src/declick.rs`, `scan`):
  - The chapter's edited audio is rendered in 10 s stretches and learned as a linear predictor (Burg, order 16,
    20 ms blocks). The predictor's error, the residual, is followed sample by sample. Speech is mostly predicted
    well; a click stands far out.
  - A candidate is a residual more than 8 times its level over the 25 ms around it. That level is the median of
    5 ms pieces, so a click does not raise its own bar.
  - Three things in speech that also stand out are left alone:
    - The voice's own pulses: a click must be at least twice any other residual within 25 ms.
    - Consonant onsets: the residual just after is over 3 times what it was just before.
    - Anything longer than 4 ms.
  - The span follows the click's ring past the burst while it stands out:
    - Outside a voice, by its high frequencies.
    - Inside one, by how far the audio differs from itself one pitch period earlier, against the most it did in the
      two periods before.
  - Each span is then checked by rebuilding it in a copy and searching again. Anything left next to it is taken in,
    up to the 30 ms rebuild limit.
  - Each click is marked **clearly cleaner** when rebuilding known audio just beside it, at six offsets, came out
    well under the click: the worst of the six, by a factor of 2.
- **Repairing**:
  - Each click is a 7b.03 rebuild over a repair take, as its own edit (`edit_repair_clicks` writes and applies them
    one at a time).
  - **Take it back** is a new edit, `undo_rebuild`. It finds the change that entered that repair segment in the
    history and puts back the pieces it replaced, at the same place, with any gain change made over it since. Every
    other repair and every later edit stays.
  - Undo still takes back the newest edit.
- **Changes to the 7b.03 rebuild**, found while repairing the demo's clicks, whose voice is a very steady tone:
  - Each end of a rebuilt span now meets the audio beside it without a step. It is moved by a smooth correction
    where a one-sample prediction says it is off by more than that prediction's own usual error.
  - Linear prediction no longer needs a 2× lower error than repeating a period, except where its guess has faded
    more than 3 dB under the audio. Before, a period repeated at the wrong loudness was chosen over a closer
    prediction.
  - The 7b.03 tests and `drive-repair.mjs` (all 23 steps) pass unchanged.
- **The window**: a **Mouth clicks** group in the editor.
  - **Find mouth clicks** gives a summary and a list.
  - Each click is in words: where, how long, how far over the sound around it, whether a rebuild is clearly
    cleaner, and whether it is repaired.
  - Each has **Select it**, **Before**, **After**, and **Repair it** or **Take it back**. **Repair the N marked
    clearly cleaner** repairs those at once, each as its own edit.
  - The list says when the chapter has changed since the search.
- `narrate-project demo-book FOLDER --clicks` puts five clicks in Chapter One:
  - 0.6 to 2.0 ms long, from 0.015 to 0.05 in level.
  - Its phrases fade in and out over 20 ms, so their edges are not clicks.

**Verified in a test** (`cargo test -p narrate-core declick`, 48 and 44.1 kHz):

- Generated speech: vowels from glottal pulses through three formants, stop and hiss consonants, and room noise.
  - With no clicks, nothing is found.
  - With nine clicks placed, in pauses and inside vowels, all nine are found, each span covering its onset. No span
    touches a consonant, and none is longer than 4 ms plus the margins.
- Inside a vowel peaking at 0.35, clicks down to 0.02 (24.9 dB under the vowel) are found at both rates. In a
  noiseless vowel, a 0.05 click is found and the vowel alone gives nothing.
- A 10 ms burst is not a click.
- Each of the nine was repaired as its own edit through the project:
  - The five in pauses came out 15.6 to 29.1 dB less, and all were marked clearly cleaner.
  - The four inside vowels came out 21.3, −0.5, 0.1 and −2.8 dB less. None was marked clearly cleaner: a rebuild
    inside a fast-changing vowel is not faithful every time. That is why the mark exists, and why those four are
    left to listening.
  - The test holds every click marked clearly cleaner to more than 10 dB less.
  - No sample outside the spans changed, and the consonants are identical.
  - Searching again finds nothing over a repair marked clearly cleaner.
- After a later gain edit, taking back one repair brings that click back exactly as it was. The search finds it
  again, the other repairs stay, and the gain edit stays. A segment that is not a repair is refused.
- Speed: a 60 s chapter at 48 kHz is searched in 0.34 s, about 20 s per hour of audio.

**Verified in the window.** `tools/dev/drive-clicks.mjs` (new) drove a development build on `narrate-project demo-book
FOLDER --clicks`:

- It used a fresh WebView2 folder; the booth was never opened. The window was on screen two and the output silenced.
- The recent-projects list was put back after each run, checked against a copy.
- All 27 steps passed on the final run:
  - The search found the five clicks at the places they were put, each in words and marked clearly cleaner, with
    the summary also said on the status line. Finding changed nothing.
  - Before and After played for a click not yet repaired, After with a rebuild tried and not kept. The chapter was
    still unchanged.
  - One click was repaired as its own edit, and its line and button changed. The button then offered the other
    four, and they were repaired: five pieces of rebuilt audio, five edits, the length unchanged.
  - One was taken back, as one more edit named in words, and the other four stayed. Before and After played it as
    it was and repaired.
  - Select it selected a click in the waveform, in hundredths, with the focus there.
  - Undo made the list out of date, in words, and brought the taken-back repair back.
  - Searching again with all five repaired found none.
  - Chapter Two, which has no clicks, found none.
- Screenshots: `clicks-1-found.png`, `clicks-2-repaired.png`, `clicks-3-none.png` (not committed).

Found and fixed while driving:

- **Searching again after all five were repaired found two "clicks", at the edges of two repairs.** The demo's voice
  is a steady tone. The rebuild there had repeated a period at the loudness it had before the click, while the tone
  was swelling, leaving a step at the span's end.
  - The rebuild's choice of method was the cause; it is now fixed in the rebuild (above).
  - So is the end-matching.
  - A click's ring inside a voice is now followed.
  - Each span is now checked by repairing it in a copy.
- **The status-line check failed although the status was right.** The status line is written 50 ms after it is
  cleared, so a screen reader says it again; the script now waits for it.

**Not done.**

- Nothing was listened to. Every threshold is a working value, measured on generated speech and clicks:
  - The 8× residual, 2× isolation and 3× onset ratios.
  - The 4 ms longest click.
  - The 2× bar for clearly cleaner.
  - 7b.11 tunes them on the owner's recordings, heard.
- Real voices are untested: creaky voice, breathy onsets, plosives that pop, and lip smacks that run longer than
  4 ms. Some of these will be found that should not be, or missed.
- Inside a word a rebuild is often no better than the click, by measurement; the list says so and leaves it to
  listening. A better repair inside words (for example, spectral interpolation) would be new work, agreed first.
- No screen reader was run. The list is an ordered list of words with labelled buttons, and the status line says
  each step.

## 7b.05 Soften plosives: implemented, verified in a test and in the window (2026-12-19)

**What was built.**

- **Finding** (`core/src/deplosive.rs`, `scan`):
  - The chapter's edited audio is read in 10 s stretches and split into a low band (below 150 Hz, a Butterworth
    low-pass run forwards then backwards, so nothing moves in time) and the rest. The low band's level is measured
    every 2.5 ms over 10 ms.
  - A plosive is a peak of the low band (the highest within 40 ms) that:
    - rises at least 12 dB over the low band from 80 to 20 ms before it;
    - is at least half as loud as the rest of the sound there;
    - lasts at most 250 ms, where its extent ends once the low band is down to one and a half times the level that
      follows (or 18 dB under its peak);
    - stands at least 8 dB over the low band either side, the larger of the two. "After" is measured from 60 to
      260 ms past the peak, by when the burst has died away and the word goes on. This is what keeps a deep voice
      starting a vowel from being taken for one: its low band carries on into the vowel.
- **Softening** (`deplosive::prepare`, `soften`):
  - The output is the audio less a part of its own low band, constant over the burst with 5 ms raised-cosine ramps
    at each end. The low band comes down to the level either side of it.
  - Above 150 Hz the audio is as it was, and outside the span nothing changes. So the consonant's own burst (high
    frequencies) keeps its edge.
  - The result is checked with the finder. While it still finds a plosive there, it is turned down 6 dB more, to
    40 dB at most. A voice starting under a burst can hold the low band up.
  - The list gives the cut actually made.
- **Through the project**:
  - A softening is a repair take in `repairs/` (`-soft-` in its name, device "A plosive softened"), entered by the
    new `Op::Soften` with the new `Edit::Soften` (at most 250 ms).
  - `undo_rebuild` takes one back as it does a rebuild, labelled "Take back the softening of …".
  - `repair::Prepared` carries which kind it is, so a softening is tried and heard through the same path as a
    rebuild.
- **The window**:
  - A **Plosives** group in the editor, beside Mouth clicks: Find plosives, a summary and a list. Each entry is in
    words (where, how long, how far its low end stands over the sound around it, how far softening turns it down,
    whether it is softened), with Select it, Before, After, and Soften it or Take it back. **Soften all N** softens
    the rest, each as its own edit.
  - Commands `edit_find_plosives`, `edit_soften_try` and `edit_soften_plosives`.
  - The editor's pieces now say which are softened, so a softening is not shown as a click's repair or the other way
    round.
- `narrate-project demo-book FOLDER --plosives` puts five thumps in Chapter One: 35 to 90 ms long, 45 to 80 Hz,
  four as phrases start and one inside a phrase.

**Verified in a test** (`cargo test -p narrate-core deplosive`, 48 and 44.1 kHz):

- Generated words: a p or t (a sharp burst and breath) or an s, then a vowel. The voice pitches run from 85 to
  220 Hz, with the fundamental itself as loud as the rest of the vowel (a chest voice, the hardest case). Some words
  start with emphasis, 6 dB louder for the first 80 ms.
  - With no thumps, nothing is found at either rate.
  - With five thumps on the consonants, all five are found at both rates, each span covering its thump and not much
    longer.
- Before the 85 Hz chest voice, thumps are found down to those standing 8.5 to 8.6 dB over the vowel's own low band.
- Softened, the five thumps came out 8.0 to 14.6 dB less. Each comes down to the low band of the voice it overlaps,
  not under it. The test asks for more than 6 dB.
  - Above 500 Hz the words are unchanged to within 2% over each span.
  - Outside the spans not a sample changed.
  - Searching again finds none, and softening made no mouth click that was not there before.
- Through a project: each was softened as its own edit, the chapter's length unchanged, and searching again found
  none. After a later gain edit, the second was taken back: it is back exactly as it was and is the only one found
  again, and the gain edit stays.
- A span over 250 ms and a place with no burst are refused; so is a 400 ms hum.
- Speed: the 16 s demo chapter is searched in about 36 ms with each softening worked out, under 10 s per hour.

**Verified in the window.** `tools/dev/drive-plosives.mjs` (new) drove a development build on `narrate-project
demo-book FOLDER --plosives`:

- It used a fresh WebView2 folder; the booth was never opened. The window was on screen two and the output silenced.
- The recent-projects list was put back, checked against a copy.
- All 27 steps passed:
  - The five were found at the places put, in words, with the summary also on the status line, and finding changed
    nothing.
  - Before and After played, After with a softening tried and not kept (its file in `repairs/`, the chapter
    unchanged).
  - One was softened as its own edit, named "Soften the plosive of 92 ms at 0:03.6"; then Soften all 4.
  - The third was taken back as one more edit, named, and the other four stayed. A softened one was heard before and
    after, and one was selected in the waveform.
  - Undo made the list out of date, in words.
  - Searching again with all five softened found none, and the Mouth clicks search then found none either.
  - Chapter Two found none.
- `drive-clicks.mjs` was run again (the take-back label and the click list's check changed): all 27 steps passed.
- Screenshots: `plosives-1-found.png`, `plosives-2-softened.png`, `plosives-3-none.png` (not committed).

Found and fixed while building it:

- **A thump followed straight away by a deep voice was not found.** Its extent ran on into the vowel's low band past
  the length limit. The extent now ends where the low band is down to the level that follows, and the thump is
  measured against that level.
- **A softened thump was found again where a phrase started under it.** The finder and the softening measured the
  sound after it over different windows. Softening now checks itself with the finder, and the limit is 40 dB, not 30.
- **The first generated thumps started and stopped abruptly.** That was itself a click: the click search found five
  before any softening and three more after it (the high-frequency kink at a thump's start, which softening rightly
  keeps). The generated thump now rises and dies away smoothly, as breath on a microphone does, in the tests and the
  demo book. The test now checks that softening adds no click.
- **The drive scripts' last step**, removing their temporary WebView2 folder, could fail while WebView2 was still
  closing. It now retries for a few seconds and never fails a run (both scripts).

**Not done.**

- Nothing was listened to. These are working values, measured on generated speech and thumps, for 7b.11 on the
  owner's recordings, heard:
  - the 150 Hz cutoff;
  - the 12 dB rise, the 8 dB strength and the half-as-loud rule;
  - the 250 ms longest;
  - the 40 dB limit.
- Real plosives are untested: thumps that clip, a p whose burst merges into a deep voice, wind or handling noise
  (these may be found as plosives), and voices deeper than 85 Hz.
- No screen reader was run. The list is an ordered list of words with labelled buttons, and the status line says
  each step.

## 7b.06 Lower breaths: implemented, verified in a test and in the window (2026-12-19)

**What was built.**

- **Finding** (`core/src/breaths.rs`, `scan`): the chapter's edited audio is read in 10 s stretches and measured every
  5 ms over 30 ms:
  - its level;
  - whether it is voiced: the audio brought down to about 4 kHz matches itself one pitch period later, 70 to
    400 Hz, closely (0.6);
  - how high its sound is: the frequency of a tone with the same ratio of change to level.
- A breath is a run of frames that are:
  - unvoiced;
  - at least 6 dB over the room. The room is the level the quietest 3% of the 10 s around reach, so breaths filling
    most of the pauses are not taken for it;
  - lower than 4.5 kHz (an s or a sh is higher);
  - 0.12 to 1 s long. Shorter is an h or f; longer is noise for another repair.
- The span reaches 20 ms past either end, but never into a voiced frame, so the next word is not touched.
- A breath louder than the speech around it is flagged: its level at its loudest (the top tenth of its frames)
  against the rms of the voiced audio within 2 s either side.
- **Lowering**:
  - A breath is lowered by the ordinary turn-down edit (`Edit::TurnDown`), never cut, so the read keeps its timing.
    Each is its own edit.
  - `undo_rebuild` now also takes back a turn-down. Where the turn-down crossed a join between pieces, all the pieces
    it lowered that are still there together come back, as one edit, with any later gain change over them kept.
    This matters because breaths sit in pauses, where joins usually are.
  - `timeline::turned_down` says which pieces of an edit a turn-down lowered, and by how much, from the edit history.
- **The window**:
  - A **Breaths** group in the editor, after Plosives: Find breaths, a **Lower by (dB)** amount (6 unless changed,
    1 to 40; anything else is refused in words), a summary and a list.
  - Each entry is in words: where, how long, its level and the speech's around it, "Louder than the speech around
    it." when it is, and "Lowered by N dB." or "Not lowered." It has Select it, Before, After, and Lower it or Take it
    back. **Lower all N** lowers the rest, each as its own edit.
  - Commands `edit_find_breaths` and `edit_lower_breaths`. The editor's pieces carry `loweredDb`.
- `narrate-project demo-book FOLDER --breaths` puts five generated breaths in Chapter One's pauses, 0.3 to 0.45 s
  long, the one at 8.25 s louder than the speech.

**Verified in a test** (`cargo test -p narrate-core breaths`, 48 and 44.1 kHz):

- **Generated reading**:
  - Phrases of words: a stop or an s, a vowel at 100 to 210 Hz, sometimes an s at the end, with a pause between
    phrases and room noise under all of it (room −62 dBFS, speech −21 dBFS).
  - With no breaths, nothing is found at either rate. No s, t or word end is taken for a breath.
  - With five breaths (noise through 900 and 2000 Hz resonances, 0.2 to 0.6 s, from 0.1 to 1.4 times the speech's
    rms), all five are found at both rates. Each span covers its breath but for its faint ends and reaches no
    consonant.
  - Only the loud one is flagged.
- **A breath in every pause**, filling most of it, is still found every time. This failed on the demo book before
  the room was measured from the quietest 3%, not the quietest tenth.
- **Faint, short and long**:
  - A breath 10 dB over the room (−52 dBFS) is found; at 8 dB over it, none is.
  - An 80 ms burst is not a breath, and neither is a 1.4 s stretch of the same noise.
- **Through a project**, with the audio in two takes joined in the middle of the second breath:
  - Each breath was lowered 9 dB as its own edit, and the chapter kept its length.
  - Every word and consonant is sample for sample as it was, nothing away from the breaths changed, and each breath
    is exactly 9 dB down inside its span.
  - The second, lowered in two pieces either side of the join, was taken back after a later gain edit as one edit,
    "Take back the turn-down of 400 ms at …". Both pieces came back exactly as they were, the other four stayed
    lowered, and `turned_down` said so before and after.
  - A piece nothing turned down is refused.
- **Speed**: the 16 s demo chapter is searched in about 54 ms, about 12 s per hour.

**Verified in the window.** `tools/dev/drive-breaths.mjs` (new) drove a development build on `narrate-project
demo-book FOLDER --breaths`:

- It used a fresh WebView2 folder; the booth was never opened. The window was on screen two and the output silenced.
- The recent-projects list was put back, checked against a copy.
- All 29 steps passed:
  - The five were found at the places put, in words, only the fourth flagged as louder than the speech, with the
    summary also on the status line. Finding changed nothing.
  - Before and After played, After with the lowering tried and not kept.
  - An amount of 0 dB was refused in words, with the focus put on the amount.
  - The second was lowered by 9 dB as its own edit, named "Turn down 0:03.1 to 0:03.5 by 9.0 dB". Then Lower all 4
    lowered the rest by 6; the length was unchanged throughout.
  - The third was taken back as one more edit, named, and the others stayed. A lowered one was heard before and
    after, and one was selected in the waveform.
  - Undo made the list out of date, in words.
  - Searching again found the five, all lowered and none louder than the speech now. The Mouth clicks and Plosives
    searches then found none.
  - Chapter Two found none.
- `drive-plosives.mjs` (27 steps), `drive-clicks.mjs` (27) and `drive-repair.mjs` (23) were run again, since the
  take-back and the editor's pieces changed: all passed.
- Screenshots: `breaths-1-found.png`, `breaths-2-lowered.png`, `breaths-3-again.png` (not committed).

Found and fixed while building it:

- **The quietest demo breath was missed.** In the demo, breaths fill most of each pause, so the quietest tenth of
  the chapter was breaths, not room, and the room read 30 dB too high. The room is now the quietest 3%, and a test
  puts a breath in every pause.
- **Taking back a turn-down that crossed a join brought back only one of its pieces.** It now brings back every piece
  that turn-down lowered, as one edit.
- **The search took about a minute per hour of audio.** The room's level was sorted afresh for every frame; it is now
  worked out every 0.1 s, and the voicing check runs at 4 kHz. Results were unchanged.

**Not done.**

- Nothing was listened to. These are working values, measured on generated speech and breaths, for 7b.11 on the
  owner's recordings, heard:
  - the 6 dB over the room;
  - the 4.5 kHz limit;
  - the 0.6 voicing match;
  - the 0.12 to 1 s lengths;
  - the 6 dB default;
  - what counts as louder than the speech.
- Real breaths are untested: a breath that runs into a word, a voiced or whistling breath, mouth noise with it, a
  noisy room, and a breathy delivery where breaths and words blur. A sigh or a breathy laugh that is part of the
  performance may be listed; the list asks for listening, and nothing is lowered unless pressed.
- No screen reader was run. The list is an ordered list of words with labelled buttons, and the status line says
  each step.

## 7b.07 Remove hum: implemented, verified in a test and in the window (2026-12-19)

**Engine.** `core/src/hum.rs`:

- **Finding it.** A fine spectrum of the approved room tone, as recorded: Hann windows of about 0.68 s (32768 samples
  at 48 kHz, bands under 1.5 Hz wide), averaged, with a room tone shorter than one window zero-padded. For 50 and
  60 Hz, harmonics 1 to 20 below the Nyquist limit are looked at, each within ±0.5 Hz per harmonic, to allow for the
  mains running off its nominal frequency.
- **What counts as a line.** A peak there that is a local maximum, lies where that harmonic should, and stands 10 dB
  over the median of the bands 6 to 25 Hz away.
- **When hum is found.** Mains hum is found when at least two of its own lines stand out (multiples of 300 Hz,
  which both families share, do not count), or when the fundamental alone stands 20 dB out. The family with more
  lines wins. The mains frequency is then measured from all its lines, and each line is placed at a whole multiple of
  it.
- **Removing it.** A notch filter 4 Hz wide at each line found and nowhere else. With nothing found there is no filter
  at all, so the audio passes through untouched.
- **In the chain.** It is the first stage of mastering, before the high-pass, set by a preset's `remove_hum`. When it
  is on, the noise reduction's profile is learned from the room tone after the notches. It needs the same approved
  room tone as the noise reduction: without one it does not run, and the section says so. A master records the
  frequencies removed as `hum_removed_hz`; the suggestion gives them beforehand (`Plan.hum_removed_hz` and
  `hum_looked_for`). It can be bypassed for listening, like the other stages.
- **Schema 8**, since a schema-7 program would drop `remove_hum` and `hum_removed_hz`.

**Window.** In the preset's editor, a box **Remove mains hum** with its hint. The preset's description names it
first. The suggested level and the mastered section say, for example, "Mains hum found in the room tone, removed at
60, 120, 180, 240, 300 and 420 Hz only.", or "No mains hum was found in the room tone, so the hum removal changes
nothing." Hum removal can be bypassed while listening as mastered.

**Tests.**

- Unit tests in `hum.rs` (4):
  - Hum is found at 44.1 and 48 kHz. The mains frequency was measured within 0.03 Hz at 50.12 and 59.9 Hz.
  - A fan's tone at 57 Hz is not taken for hum, and a clean room has none.
  - A fundamental alone is found at 0.00004 RMS (about −88 dBFS) and not at 0.000005.
  - Lines at −90 dBFS under −70 dB of room noise are found, and so are room tones of 1 s and 0.5 s.
  - The notches cut each line by over 30 dB after a second.
  - Steady vowels changed by 0.02 dB. A voice gliding between 100 and 200 Hz, whose harmonics sweep through every
    notch, changed by 0.34 dB (bound 0.5).
  - With no hum there is nothing to run.
- `core/tests/hum.rs` (2), a project at 48 kHz with a 60 Hz buzz (harmonics 1 to 5 and 7) under a reading and its
  approved room tone, mastered with and without hum removal:
  - Before a room tone is approved, the suggestion says the hum removal waits for one.
  - The plan and the master both name 60, 120, 180, 240, 300 and 420 Hz (measured at 59.996 Hz times the harmonic).
  - Every line is cut by over 25 dB, in the opening room tone and in the last pause, measured with and without on
    the same master. The cuts measured ranged from 37.6 to 53 dB.
  - The worst case is a voice held at one pitch whose harmonic sits on a notch for a whole phrase: a steady 140 Hz
    voice, whose third harmonic is 420 Hz. That phrase lost 0.39 dB (bound 0.5), all of it that one harmonic.
    After the phrase stops, the notch rings at 420 Hz:
    - −49.1 dB over the first 0.1 s (against −66.2 dB of hum without the removal);
    - −59.9 dB over the next 0.1 s;
    - −75.4 dB from 0.2 to 0.4 s, under the hum it replaced.
  - With no hum in the room tone, the master with hum removal is identical to the one without, sample for sample and
    by SHA-256.
- `deliverview.test.ts`: the stage, the preset's words, the frequencies in words, none found, could not run, and the
  plan's line (49 page tests in all).

**In the window.**

- `narrate-project demo-book FOLDER --hum` makes the book. `tools/dev/drive-hum.mjs` drove it in a development build,
  with the output silenced: 28 steps, all passed.
  - The editor's box is off at first, labelled and with its hint. Ticked and saved, the preset reads "mains hum
    removed where the room tone has it, high-pass 80 Hz, ...".
  - The suggestion names the six frequencies.
  - Chapter One was mastered, recording 60.00, 119.99, 179.99, 239.98, 299.98 and 419.97 Hz and its room tone, and
    the row names the frequencies.
  - Listening said "without hum removal" when bypassed.
  - Ticking the box off again made the master out of date.
- `drive-noise.mjs` (23 steps) and `drive-deliver.mjs` (28) were run again, since the chain and the preset's editor
  changed: all passed.
- Screenshots: `hum-1-editor.png`, `hum-2-suggested.png`, `hum-3-mastered.png` (not committed).

Found and fixed while building it:

- **A fan's 57 Hz tone was taken for 60 Hz hum.** The search window caught the skirt of the tone. A line must now be
  a peak of its own, where the harmonic should be.
- **The ringing.** A voice harmonic on a notch rings briefly in it once the voice stops. It is measured and bounded
  above instead of hidden by moving the window.

**Not done.**

- Nothing was listened to. These are working values, measured on generated hum, for 7b.11 on the owner's recordings,
  heard:
  - the 10 dB a line must stand out;
  - the two lines, or 20 dB for a fundamental alone;
  - the ±0.5 Hz per harmonic;
  - the 4 Hz notch width;
  - harmonics up to the 20th.
- Real hum is untested: a ground loop, a mains frequency that wanders during a session, hum that comes and goes (a
  fridge, a light dimmer), hum in the takes but not in the room tone (not found, as the guide says), and a buzz with
  harmonics past the 20th.
- No screen reader was run. The box has a label and a hint tied to it, and the results are sentences in the section.
- Clippy on Rust 1.99 warns about 11 places in older code (`cover.rs`, `delivery.rs`, `mastering.rs`, `spectro.rs`,
  `takes.rs`, `tests/recovery.rs`, the prototype). None is from 7b.07, and they were left as they are.

**Checks.** 205 workspace tests, 11 window tests and 49 page tests pass, and `tsc` is clean. The development and
release builds were made.

**Next unblocked task:** 7b.08, matching pickups to their session.

## 7b.08 Match pickups to their session: implemented, verified in a test and in the window (2026-12-19)

**What it does.**

- **Equalisation in the preset.** A preset may have up to five bands (`core/src/eq.rs`). Each band is a low shelf, a
  peak or a high shelf (RBJ cookbook biquads), set by frequency, a gain from −15 to +15 dB and, for a peak, a width.
  It runs after the expander and before the compressor, can be bypassed while listening, and a band at 0 dB runs no
  filter at all.
- **Sessions.** `core/src/sessions.rs` groups a chapter's takes into recording sessions: the same input, each take
  started within two hours of the previous one's end; repairs are left out. It compares each session's room tone with
  the main session, the one with the most of the chapter:
  - room frames are those within 4 dB of the session's 5th percentile;
  - a session needs 15 dB between speech and room, and at least 0.5 s of room, to be measured;
  - it is warned about at 3 dB of level, or 5 dB in one octave with the mean difference set aside;
  - a session too short to measure says so and asks for listening.
- **Matching a pickup.** `core/src/tonematch.rs` compares the pickup's speech with up to 8 s of speech either side,
  using long-term spectra of speech frames only, in five bands (low, low-mid, mid, presence, air):
  - It suggests a level and only the bands that differ by at least 1 dB from the median difference, at most 8 dB each,
    fitted against the bands left alone so the answer is unique.
  - The match is kept as one `match` edit: a `tone_match` on the pickup's pieces, applied by the one renderer. The take
    is not changed, so the pickup is still placed and can be verified.
  - Taking the match back is one more edit, and undo works as for any edit.
- Schema 9: a preset's `eq` and a segment's `tone_match`.

**Evidence.**

- `core/tests/matching.rs`, a pickup from another day: the reading was made one evening over a quiet room. The pickup
  was recorded the next day 4 dB quieter, with a low shelf at 180 Hz +5 dB and a peak at 2800 Hz −4 dB, over a warmer,
  louder room, and placed over 8.6 to 11 s.
  - Session 2 was warned about: its room tone 4.9 dB louder, and 17.1 dB more around 63 Hz.
  - The suggestion was level +4.5 dB, low shelf 150 Hz −6.8 dB, peak 350 Hz −1.0 dB, peak 2800 Hz +3.7 dB. The tone
    went from up to 5.7 dB off in a band to within 0.16 dB.
  - Speech level around the pickup was −30.72 dB. The pickup measured −31.76 dB before the match and −30.58 dB after.
  - The pickup is still found as its fix, and the take's hash is unchanged.
  - A matched chapter rendered in chunks is identical to one rendered whole.
  - Reopening the project, undo and redo all keep the match. Taking it back restores the audio exactly. A 30 dB match
    is refused.
- `core/tests/matching.rs`, one session: no warning, and the suggestion is small (level +0.0 dB, high shelf 6000 Hz
  +1.7 dB; bounded below 2 dB).
- `mastering.rs`: the equalisation stage shapes the tone as set, and with every band at 0 dB the audio passes through
  untouched. The unit tests in `eq.rs`, `tonematch.rs` and `sessions.rs` pass.
- `narrate-project demo-book FOLDER --pickup` places a pickup of Chapter One's third phrase recorded the next day.
  `tools/dev/drive-match.mjs` drove it in a development build, with the output silenced: 36 steps, all passed.
  - Two sessions. Session 2's room tone is 13.9 dB louder and 9.1 dB less around 8000 Hz; it is marked Check.
  - The pickup: 1.7 dB quieter than the speech around it, and 5.2 dB less presence. Suggested: level +3.9 dB, low
    shelf 150 Hz −6.5 dB, peak 2800 Hz +4.1 dB, leaving the tone within 0.1 dB in every band.
  - Heard before and after, matched, compared again (Matched, Needs listening), heard again, taken back, and undone.
  - The preset's equalisation: a 20 dB band refused in words, two bands saved and said in the preset's words, and
    listening with the equalisation bypassed.
- `drive-hum.mjs` (28 steps), `drive-noise.mjs` (23), `drive-breaths.mjs` (29) and `drive-deliver.mjs` (28) were run
  again, since the renderer, the editor and the presets changed: all passed.
- Screenshots: `match-1-compared.png`, `match-2-matched.png`, `match-3-eq-editor.png`, `match-4-preset.png` (not
  committed).

Found and fixed while building it:

- **The first fit was not unique.** Band shares do not change when every band moves together, so the fit could lower
  one band and raise the rest. Bands are now taken from the median difference and fitted against the ones left alone.
- **The demo's warm room was unmeasurable.** Its noise changed too slowly to be steady over 10 ms frames, so the
  session came out "could not be compared". It now uses a room whose noise is steady over 10 ms, as a real room's
  is.
- **"More air" that a match could not fix.** The first demo voice stopped near 3 kHz, so its air band held only the
  room. The voice now has harmonics up to about 10 kHz.

**Not done.**

- Nothing was listened to. These are working values, measured on generated audio, for 7b.11 on the owner's
  recordings, heard:
  - the two-hour session gap;
  - 3 dB of room-tone level and 5 dB of character for a warning;
  - the five bands and their crossovers;
  - 1 dB before a band is used;
  - 8 dB per band and 12 dB of level at most;
  - 8 s of context and 0.5 s of speech.
- Real recordings are untested: a different microphone position, a tired voice, a pickup recorded on another
  interface (a different session by its device name), and a pickup in a passage read with a different intent, where
  a match would be wrong.
- No screen reader was run. The group's results are sentences, and every button names its pickup.
- Clippy warns about the same 11 places in older code as at 7b.07, and the window about one older function with nine
  arguments (`deliver.rs`). None is from 7b.08.

**Checks.** 213 workspace tests, 11 window tests and 51 page tests pass, and `tsc` is clean. The development and
release builds were made.

**Next unblocked task:** 7b.09, suggesting issues for listening.

## 7b.09 Suggest issues for listening: implemented, verified in a test and in the window (2026-12-20)

**What it does.**

- `core/src/suggest.rs` scans a chapter's edited audio, as heard:
  - Clicks, plosives and loud breaths come from the 7b.04 to 7b.06 finders (only breaths louder than the speech).
  - A noise in a pause: 30 to 100 ms at least 20 dB over the floor, with near-floor audio for 0.15 s either side.
  - Clipping: three samples in a row at full scale, or held at one value from 0.25 up.
  - A long pause: 3 s or more near the floor, not the head or tail; a sound under 30 ms does not end it.
  - An abrupt cut: a join where the take on either side is still sounding (20 dB over the floor) just before and
    just after the cut, as recorded. Joins within one take and repair takes do not count.
  - Where two findings overlap, one is kept: clipping, a noise, a plosive, a breath, then a click.
- `Op::Suggest` sends what was found to the pickup queue as open pickups marked review required (`Pickup.suggested`).
  It leaves out any finding already suggested for the same recording (take and frames, within 50 ms) or at the same
  place now, whatever its status, so a dismissed suggestion is not suggested again. It is refused if the chapter
  changed after the scan.
- A listener accepts (`Op::AcceptSuggestion`: it stays open, to be fixed), repairs, or dismisses with a reason.
- Repairs (`Op::RepairSuggestion`, the repair and the pickup placed in one journal line): a click or clipping up to
  30 ms is rebuilt, a plosive softened, a breath lowered by 6 dB, a noise turned down by how far it stands over the
  audio around it (6 to 40 dB), and a long pause shortened to 2 s (with ripple on). An abrupt cut has no repair here.
- A repaired suggestion is placed and verified by listening like any fix. It records the segments its repair put in;
  when none is left (an undo, or the repair taken back on its own) it asks for attention.
- Unreviewed suggestions are unresolved, so a chapter is not approved while one waits. The pickup packet says
  "review required".
- Manifest schema 10, since a schema-9 program would take a suggestion for a pickup a person logged.
- The window: **Suggest issues to listen to** in proof-listening, with its result in words and a **Review required
  (suggested)** filter. Each suggestion's row says what was found and offers Accept, Repair (saying what it does)
  and Dismiss; after a repair, focus moves to Verify.

**Evidence.**

- `core/tests/suggesting.rs` (generated audio):
  - One of each issue made on purpose in a chapter of eleven phrases: the scan finds exactly those seven, each at
    its place, and a clean chapter suggests nothing.
  - Scanning again adds nothing. A dismissed click is not suggested again after an edit at the head moves
    everything 0.3 s, and a scan of an older edit revision is refused.
  - Accepting, and the five repairs: each placed and found as its fix, the pause shortened by its length less 2 s
    (to within 10 ms), the others keeping the chapter's length. After the repairs, the plosive, noise, clipping and
    long pause are not found again.
  - Undo, and taking one turn-down back on its own, ask for attention; redo clears it.
  - After reopening the project, the suggestions are as they were, and no take changed (SHA-256).
- `narrate-project demo-book FOLDER --issues` (new) puts one of each in Chapter One; the other sections suggest
  nothing. `demo-book` options are now one struct (`Demo`), and an unknown option is refused. Every option was run
  again and still makes its book.
- `tools/dev/drive-issues.mjs` (new) drove a development build, with the output silenced: 41 steps, all passed.
  - Seven suggestions, said in words in the result, the status line and each row; the packet marks all seven.
  - Scanning again: "none sent to the queue; 7 already suggested", then "(1 of them dismissed, which stay dismissed)"
    after dismissing the click (a dismissal without a reason refused).
  - The cut accepted, offering Record its fix. Five repaired, each placed with Verify focused; the pause 2 s
    shorter, the rest keeping the timing. One verified; undo asks for attention and redo clears it.
  - No take changed.
- `drive-match.mjs` (36 steps) was run again, since pickups' places changed: all passed. `drive-proof.mjs` was not
  run, as it opens the booth.
- Screenshots: `issues-1-suggested.png`, `issues-2-dealt-with.png` (not committed).

Found and fixed while building it:

- **A turn-down's undo went unnoticed.** A turn-down or a shortened pause leaves the same recording heard, so the
  fix's take frame was still found after it was undone. A repair now records the segments whose sound it changed
  (for a cut, the pieces at its join).
- **The test voice clicked.** It stopped each phrase mid-syllable, and the click finder rightly found eight clicks
  in the "clean" chapter. Phrases now end where a syllable does.
- **Clipping missed in the demo.** It was put where the demo voice is quietest, so turning it up did not reach full
  scale. It is now at a syllable's swell.

**Not done.**

- Nothing was listened to, and real recordings are untested. Working values for 7b.11, on the owner's recordings:
  - 20 dB over the floor and 30 to 100 ms for a noise;
  - 0.15 s of quiet either side;
  - 3 s for a long pause, shortened to 2 s;
  - 20 dB for a cut inside a sound;
  - 0.25 for a flattened peak.
  Real readings have short words between pauses and soft word endings that may be suggested wrongly. A suggestion
  is only a suggestion: nothing changes until a listener decides.
- A long pause that is meant (a scene break) will be suggested; dismissing it keeps it from coming back.
- No screen reader was run. Every result is a sentence, and each button names its action.

**Checks.** 215 workspace tests, 11 window tests and 52 page tests pass, and `tsc` is clean. Clippy warns about the
same older places as at 7b.08 and nothing new. The development and release builds were made.

**Next unblocked task:** 7b.10, warning on true peak.

## 7b.10 Warn on true peak: implemented, verified in a test and in the window (2026-12-20)

**What it does.**

- A new rule in `core/profiles/acx.json`, `acx.file.true_peak`: true peak at most -3 dBTP, severity warning. The
  profile's version is now `2026.12.20`. `MEASUREMENT_VERSION` is unchanged, because true peak was already measured
  the same way; only where it is was added.
- The rule speaks only while the samples pass. When the sample peak is over -3 dB, the true-peak finding is not
  applicable and says to see the sample peak's failure, so one problem is not reported twice.
- The warning names the true peak, the sample peak and how far between the samples rises over it. It points to about
  a second around the true peak, to listen to, and says what to do: a lower limiter ceiling, then master again.
- `analysis.rs` now records where the true peak is (`true_peak_seconds`). The sample peak's finding no longer carries
  the true peak as a note.
- ACX gives its limit as "peak values" without saying how they are measured. The rule's requirement says so, and it
  quotes the same ACX source as the sample peak.

**Evidence.**

- `true_peak_edges` in `core/tests/golden.rs`, on generated files:
  - Two equal samples at -4.5 dB: the sample peak passes, and the true peak (about -2.6 dBTP) is a warning.
  - The same at -6.5 dB, and one sample at -3.5 dB: both pass.
  - One sample at -2.5 dB: the sample peak fails, and the true peak is not applicable.
  - The true peak is never under the sample peak, and each finding points to where the impulse is.
- `docs/checks.md` regenerated from the profile. The guide's requirements table has the new line.
- In the window (development build, on the second screen), the file checker was run on two generated WAVs.
  - "Chapter 01 - between samples.wav" shows **Warning: True peak no higher than -3 dB**: "Found −2.58 dBTP",
    "sample peak −4.50 dBFS; the waveform between samples rises 1.92 dB higher", at 0:04.0 to 0:05.0.
  - The clean file passes.
  - The report names profile 2026.12.20. A warning never blocks the package, since only failures do.
- `drive-deliver.mjs` was run again on a fresh demo book: mastering, the package and replacing a chapter all
  passed. The checker then measured the five delivered MP3s at −6.9 to −8.1 dBTP, passing both peak rules.
- Screenshot: `checker-true-peak.png` (not committed).

**Found on the way.** `record::tests::a_lost_device_ends_the_take_and_keeps_its_audio` failed once, while the window
was building at the same time. It then failed again, with `a_full_disk_ends_the_take_and_keeps_what_was_written`, in
a full run with nothing else running. The cause was in the recorder, not only the test, and is fixed (see 7b.11's
"Also fixed").

**Not done.** The rule has not been compared with ACX Audio Lab or with files ACX has accepted (8.04). Whether ACX
counts true peak at all is not known; until it is, this stays a warning.

**Checks.** 216 workspace tests (one new), 52 page tests pass. Clippy warns about the same older places and nothing
new. The development build was made.

**Next unblocked task:** 7b.11's first half, generated fixtures with the expected result of each repair. Its second
half, trying each repair on the owner's narration and recording what a person heard, needs the owner.

## 7b.11 Test every repair against known defects: the generated half verified in a test (2026-12-20); the owner's half open

**What it does.** `core/tests/repairs.rs` makes one clean reading (generated: a voice in syllables over a quiet room,
nobody recorded). It adds known defects to a copy, repairs the copy as a narrator would, and measures the result
against the clean original. The expected results are named constants in the test (`expected`): working values set
from these measures with a margin. They are not what a person heard.

- **Edit repairs, against the clean original sample for sample.** A click in a pause, a click inside a word, a
  plosive and a loud breath. The scan finds the four and nothing else; the clean reading suggests nothing. Each is
  repaired with its own repair, through the queue. Outside what the repairs touched, every sample is unchanged.
  Afterwards the scan finds nothing, the result is the same after reopening, and no take changed.
- **Mastering repairs, against the clean reading mastered the same way without the stage.** Room noise at about
  −55 dB, mains hum (60 Hz and three harmonics), and both together, each with its approved room tone. There is no
  limiter, so what differs is the repair alone. The speech's tone is compared band by band (third octaves), as
  heard. A waveform difference is also reported but not judged, since it counts the phase shift a notch gives the
  voice near it, which is not heard.

**Measured (release build):**

| Repair | Expected | Measured |
|---|---|---|
| Click in a pause, rebuilt | at least 20 dB of it removed | 23.4 dB |
| Click inside a word, rebuilt | at least 15 dB | 18.5 dB |
| Plosive, softened: burst below 150 Hz | at least 10 dB lower | 11.8 dB |
| Plosive: the word above 250 Hz over the burst | changed at most 1 dB | 0.26 dB |
| Breath, lowered | 6 dB, within 0.5 dB | 6.00 dB |
| Edit repairs: speech against the clean original | at most −40 dB | −31.1 dB before, −41.9 dB after |
| Noise reduction: the pauses | at least 10 dB lower, under −60 dB | −48.9 to −70.7 dB (with hum: −42.7 to −70.7) |
| Noise reduction: the speech's tone | each band within 1 dB | 0.49 dB (0.19 before) |
| Hum removal: each line in the pauses | at least 20 dB lower | 41.0 to 52.6 dB (with noise: 57.7 to 78.5) |
| Hum removal: the speech's tone | each band within 1 dB | 0.09 dB (0.34 before) |
| Noise and hum: the speech's tone | each band within 1 dB | 0.49 dB |
| Every case: each phrase's level | within 0.5 dB | 0.02 to 0.06 dB |

**Found.**

- **Hum removal takes away a voice held on a mains harmonic.** The first test voice glided down to 119 Hz and lingered
  there, on the 120 Hz notch. With 60 Hz hum removed:
  - one band of its speech fell 2.43 dB, and its phrases 0.78 dB;
  - its waveform moved further from the clean reading (−10.1 dB) than with the hum left in (−19.0 dB).

  A low voice near 100 or 120 Hz (50 or 60 Hz mains) could be dulled the same way. The test now uses a voice from
  135 to 165 Hz, which keeps off the mains lines. The finding is recorded here and in `TESTING-TODO.md`. Whether it
  is heard on a real voice is for the owner's half. Changing hum removal (narrower notches, or none where the voice
  is stronger than the hum) would be new work, to be agreed first.
- **A click inside a word is rebuilt less exactly than one in a pause** (18.5 against 23.4 dB), since the voice changes
  on either side. Its expected result is lower to match: 15 dB.
- Noise reduction moves the speech's tone a little more than the noise itself did (0.49 against 0.19 dB, the largest
  band). It stays within the 1 dB expected.

**Not done (needs the owner).** Trying each repair on the owner's narration (Recording A, B…) and recording what a
person heard, apart from these measures. This is also where the hum finding and the working values are judged. It
is listed in `TESTING-TODO.md` under Phase 07b. 7b.11 stays open until then, as does the phase gate's "a real home
recording ... and a proof-listener judges the voice natural".

**Also fixed: a take that ends by itself could be seen as ended before its reason was there** (`core/src/record.rs`).
When the input was lost or the disk filled, the writer thread marked the recorder Idle first, then finished the file,
and only then stored the ended take with its reason.
- Anything that saw Idle in that moment found no take. If the narrator pressed Stop then, the booth would say "The take
  had already ended." and lose the reason (the take itself is still recovered when the book is next opened).
- The writer now holds the ended take locked from before it marks Idle until the take is in place, so a Stop or the
  meter waits that moment and finds it.
- A Stop that arrives just after the take ended by itself now returns that take, not an empty one.
- The two tests now wait for the recorder to be Idle (up to two seconds), not a fixed 80 ms.
- The recorder's tests passed 12 times in a row after the fix (one in six failed before it).
- Checked in the window on 2026-12-20, with the owner's go-ahead (see below): `drive-unplug.mjs`, 24 of 24 on three
  fresh books.

**Checks.** 218 workspace tests pass, three full runs in a row; a fourth printed nothing (its errors were not kept, and
the next run, kept whole, passed). The 11 window tests pass. Clippy has nothing new (the same 11 older places, and the
window's one).

**Next unblocked task:** none left in phase 07b without the owner. 7b.01 and 7b.11 wait on listening to the owner's
recordings, and phase 08's open items need people, hardware or a clean computer (`TESTING-TODO.md`).

## 2026-12-20: the booth checked after the recorder fix, and accessibility after 07b

With the owner's go-ahead, both scripts that open the booth were run on the development build of commit `982c5bb`
(plus the fix below), on the second screen, each on a fresh `narrate-project demo-book`. The booth used the generated
test signal (`dev_booth_test_signal`): no microphone was opened or recorded.

- **`tools/dev/drive-unplug.mjs`: 24 of 24, three runs in a row**, each on a new book. An input unplugged with an
  error and one that goes silent, each 1.5 s into a take: the take ends by itself, the status line says why and that
  the audio is kept, the take is recorded as interrupted with its reason and about 1.6 s of complete audio; lost while
  only listening, no take is added; opened again, a complete take; reopened, nothing recovered or lost. This is the
  recorder fix above seen through the window.
- **`tools/dev/drive-a11y.mjs --booth`** (the suite's checker `openstage-a11y` 0.1.0, a development build from
  openstage-core): the first run was **67 of 68**. The editor at 400% was 115 pixels wider than the window. The cause
  was 7b.03's "Repair the selection" group. Its list of repairs is as wide as its longest choice ("Rebuild it from the
  audio either side (up to 30 ms)"), and a fieldset is at least as wide as what it holds, so neither could narrow.
  Fixed in `app/src/app.css`: a list inside a labelled choice may shrink to the line, and the label wraps, and the
  editor's groups may be narrower than their contents (`min-inline-size: 0`). After the fix: **68 of 68, three runs in
  a row**. The editor's Tab round is now 74 stops (spectrogram, repairs and the 07b lists included) and the booth's
  39. Every screen still has 0 failures from the suite's checker, with the inactive tab to review as before.

Not shown: a real microphone unplugged, and the person's checks (NVDA, a keyboard-only session, Windows text size,
high contrast). Those stay with the owner (`TESTING-TODO.md`).

## 2026-12-20: every repair tried on the owner's narration (7b.11, second half, measured; not yet heard)

At the owner's request, a listening kit: every finder and repair run on Recordings A to F (the owner's narration,
`docs/phase-02b-real-narration.md`), with clips to hear each before and after. The kit maker is
`core/examples/listening_kit.rs` (a development example, never shipped). It makes each recording one chapter of a new
book, gathers room tone from the reading's own quietest pauses (a narrator would record it; the kit has only the
reading) and approves it, then does what a narrator would in the program: scans the chapter (7b.09), repairs every
suggestion with its own repair, and masters the chapter as recorded, with noise reduction and the expander (12 dB at
most), with hum removal, and with both (high-pass at 80 Hz, no limiter). The kit, its clips and its books stay in
`fixtures/private/` with a listening sheet. **Everything below was measured; nothing has been heard yet.** 7b.11 and
7b.01 stay open until the owner has listened.

**What the finders found** (per minute of reading; "stood out" is the scan's own measure: dB over the sound around for
clicks and thumps, dB louder than the speech around for breaths):

| | Length | Clicks | Plosives | Loud breaths | Found again after the repairs |
|---|---|---|---|---|---|
| A | 14.8 min | 5.8 | 13.3 | 1.3 | 52 |
| B | 14.8 min | 15.1 | 26.2 | 2.3 | 98 |
| C | 20.5 min | 21.8 | 21.5 | 5.3 | 137 |
| D | 21.5 min | 33.2 | 10.8 | 2.4 | 106 |
| E | 14.2 min | 1.1 | 43.1 | 1.6 | 103 |
| F | 15.2 min | 30.4 | 23.7 | 2.8 | 136 |

- Thousands of issues in under two hours of reading. The finders' values were set on generated speech, and on real
  narration they fire often: a narrator would not review 40 plosives a minute. Whether these are real problems is
  for listening. The kit's clips for each kind run from the weakest found to the strongest (clicks stood out 18 to
  46 dB, plosives 8 to 53 dB, breaths 0.1 to 12.8 dB louder), so the owner's answers say where each threshold
  belongs. The thresholds are not changed until then.
- Every suggestion was repaired but six plosives ("no low burst here standing over the sound around it": the scan
  and the softening measure a little differently). A scan after the repairs still finds 52 to 137 per chapter, mostly
  near the threshold.
- Plosives softened lost 5 to 18 dB of their burst below 150 Hz; the word above 250 Hz changed by 0.3 dB at most.
  Breaths came down 5.7 to 6.0 dB (6 dB set). Rebuilt clicks lost up to 13 dB of peak. The weakest click in D came
  out 1.6 dB *higher* in peak: there the "click" sat in speech, and the rebuilt span's peak is the speech's.
- The timing of every chapter was kept, and every reading's take was unchanged, byte for byte.

**Noise reduction (7b.01)**: tried on A, C, D, E and F. B's room is at −99 dB, too quiet and too short in its pauses
(0.33 s gathered) to learn from. The steady room tone the master measured came down 9.9 to 17.9 dB (A −80.6 to −96.4,
C −68.9 to −86.8, D −84.3 to −100.0, E −74.9 to −89.4, F −74.0 to −83.9); the quietest tenth of the chapter by 3 to 10
dB. The voice's own level changed 0.00 dB, and no third-octave band of the speech moved more than 0.04 dB.

**Hum removal (7b.07)** found 60 Hz mains hum in D (lines at 120, 841 and 1201 Hz) and F (120, 360, 480 and 840 Hz)
and none in the others. Two findings:

- **The voice loses about 0.7 dB around 127 Hz** (the third octave at 127 Hz: D −0.75, F −0.71; at 101 Hz −0.4),
  the same effect as the generated test's held 119 Hz voice, here on real speech.
- **New: the 120 Hz notch rings after each word.** With hum removal the quietest tenth of the chapter came out 5 to 7
  dB *louder* (D −80.5 to −75.8 dB, F −73.2 to −66.3), although the steady room tone measured lower. The difference
  between the masters, in the pauses, lies at 105 to 125 Hz. Averaged over 232 word ends in D followed by quiet, it is
  −70 dB in the first 50 ms after the word (the pause there is −67 dB), −75 dB at 50 to 100 ms (the pause −74), and
  −85 dB by 300 ms: a narrow notch (4 Hz) rings for about a tenth of a second after a sound in its band ends. The
  generated tests measured the hum lines in the pauses and the speech's tone, not this. Whether it is heard, a low
  tail after each word, is a question in the listening sheet; what to do about it (a wider and shorter notch, hum
  removal only in the pauses, or leaving it) is the owner's decision with the 0.7 dB above.

**Two alternatives added to the kit (2026-12-20, at the owner's request).** For D and F the kit now also makes, from
the as-recorded master and at the frequencies the program removed, `hum-wide-notch` (the same notch 10 Hz wide) and
`hum-in-pauses` (at each frequency a sine fitted by least squares in 0.2 s windows, frequency refined within 0.4 Hz,
subtracted only in pauses: 10 ms windows within 15 dB of the gathered room tone, kept 10 ms from speech, at least
60 ms long, faded over 10 ms; 7 to 8% of the chapter). Neither is in the program. Measured:

| | Voice level | 127 Hz third octave | 120 Hz band after a word, 0–50 / 50–100 / 100–300 / 300–400 ms |
|---|---|---|---|
| D as recorded | | | −82.3 / −87.5 / −86.3 / −86.0 dB (10 word ends) |
| D 4 Hz notch (the program) | not measured (level −33.0 dB RMS both) | −0.75 dB | −79.7 / −88.2 / −94.4 / −101.0 |
| D 10 Hz notch | −0.15 | −1.82 | −83.5 / −95.4 / −100.9 / −103.2 |
| D in pauses | 0.00 | 0.00 | −86.4 / −100.7 / −102.0 / −102.2 |
| F as recorded | | | −73.4 / −90.5 / −112.4 / −125.4 (21 word ends) |
| F 4 Hz notch (the program) | not measured (−21.0 to −21.1 dB RMS) | −0.71 | −68.3 / −73.6 / −82.1 / −94.3 |
| F 10 Hz notch | −0.22 | −1.78 | −73.5 / −80.5 / −93.0 / −115.4 |
| F in pauses | 0.00 | 0.00 | −75.2 / −93.8 / −104.0 / −108.8 |

(The word-end measure here takes 100 ms of speech then 400 ms of pause, stricter than the probe above, so fewer word
ends.) The wider notch rings for a shorter time but takes more than twice as much of the voice's low band. Taking hum
out only in pauses leaves the voice exactly as it was and does not ring, and lowers D's pause hum about 16 dB; it
leaves the hum under the words and in the shortest gaps. F's long pauses held almost no hum (the hum is under the
speech), and there the subtraction left a fitted tone at about −105 dB where there was −112 to −125: inaudible, but a
version in the program would subtract only a fit clearly above the noise. Which to keep, if any, is the owner's choice
by ear (section 3 of the listening sheet).

**Checks.** The kit maker builds without warnings; each recording took 1 to 4.5 minutes. The kit itself is the check
for listening.

**The owner's listening (2026-12-20).** A short set of 14 clips (`listen-first/`: clicks, plosives and breaths from
F, weakest, middle and strongest; A's room as recorded and noise-reduced; D's stretch 1 as recorded and three ways
of removing hum), on the owner's own playback, by one listener who says his hearing may be limited. Heard and
measured are kept apart:

| Clips | Heard | Measured: what the repair changed (original minus repaired) |
|---|---|---|
| Clicks 1, 2 (F) | click barely heard | −92 and −98 dB RMS over the clip, peak −48 and −55 dBFS |
| Click 5 (F, "strongest") | seen in an editor, not heard; the word after it ("some", by the owner) sounds the same repaired | −69 dB RMS, one 1 to 4 ms peak at −25 dBFS |
| Plosives 1, 3, 5 (F) | no difference heard | −38 to −51 dB RMS, all below 150 Hz |
| Breaths 1, 5 (F) | no difference heard | −43 and −50 dB RMS (the breath lowered 6 dB, a fraction of the clip) |
| A as recorded / noise-reduced | not judged separately ("identical") | −77 dB RMS: A's room is already at −68 dB |
| D as recorded / three hum removals | no difference heard | 4 Hz notch −41, 10 Hz notch −37, in pauses −91 dB RMS |

What this settles: no repair was heard to change the voice. What it does not settle: whether what the finders flag
is audible to a listener with full hearing, so their thresholds are unchanged. The click finder's strength (how
far a burst stands over the residual right around it) put an inaudible click in a near-silent gap as the strongest;
a strength measured against the speech would rank them better (not yet changed).

**Hum removed only when loud enough to matter (2026-12-20, decided with the owner).** The room tones' hum lines,
measured: A −87, C −73 (not found: it does not stand out of C's −68 dB room), D −87, E −78, F −82 dBFS, all lines
together. D's and F's were found because the bands are narrow enough for a line far too quiet to hear to stand
well out of the noise beside it; the notches then changed the voice more than the hum they took out (the table
above). `hum::detect` now measures each line's level (`Line.level_db`, within 1.5 dB on generated hum), and the
notches run only when all the lines together reach `REMOVE_FROM_DB`, −75 dBFS: 15 dB under ACX's −60 dB floor, where
hum would add a tenth of a dB to a floor at the limit (a working value). With D and F the program now removes
nothing. The delivery panel says "No mains hum loud enough to matter was found in the room tone".

**Clicks ranked by loudness against the speech (2026-12-21).** The click finder's strength (a burst over the
residual right around it) measures how sure it is that a burst is a click, not how loud the click is: the owner's
"strongest" click sat in a near-silent gap and could not be heard. Each click now also carries `loudness_db`, its
burst's peak over the speech around it (within `SPEECH_SECONDS`, 1 s either side, the level a tenth of the 20 ms blocks
reach), said as "27 dB under the speech around it". The editor lists clicks loudest first (the 200 loudest when there
are more), the suggestions say it, and the listening kit picks its clips by it. Nothing is found or left out
differently: the finder's thresholds are unchanged.

- Tested: on generated speech with nine clicks of five sizes in pauses and in words, the largest made is the loudest
  measured and the smallest the quietest, at 44.1 and 48 kHz (`clicks_are_found_and_speech_is_not`); the words and
  the order in `editview.test.ts`.
- In the window: `drive-clicks.mjs` now checks the list is loudest first and finds each click by its place in it
  (28 steps). Of eight runs, seven passed every step; one counted 27 passes and its output was not kept, and the
  next six runs all passed.
- On Recording F: 461 clicks, from 63 to 15 dB under the speech (quartiles 41, 35, 30 dB under). None is as loud
  as the speech. The loudest is now `listen-first/15-click-loudest-against-speech.wav` (13:38.5), for the owner or a
  second listener.

**The click finder corrected at 44.1 kHz, and near the seams (2026-12-21).** Found while timing long chapters for
checklist 8.02. Two faults:

- **The level a click is judged against was looked up in the wrong place at 44.1 kHz.** It is made in pieces of 5 ms,
  220 samples there, and was looked up in steps of 221: 45 ms out by the end of each ten seconds read. At 48 kHz
  both are 240, so nothing changed there, and the tests' short audio never showed it. One length now serves both.
- **The loudness against the speech was wrong near a seam.** A chapter is read ten seconds at a time with 0.1 s of
  overlap, but the measure (new that day) needs a second of speech either side. The overlap is now 1.1 s.

Each has a test that fails with its fault put back (`a_click_is_judged_by_the_sound_around_it_however_late_in_a_piece`,
`where_the_pieces_meet_makes_no_difference`). On Recording F as recorded, against a search of the whole chapter in one
piece (728 clicks): 478 of them found before, 712 after. The listening kit was remade for every recording:

| | Rate | Clicks before | Clicks now | A minute now |
|---|---|---|---|---|
| C | 44.1 kHz | 446 | 583 | 28.4 |
| E | 44.1 kHz | 16 | 26 | 1.8 |
| F | 44.1 kHz | 461 | 681 | 44.9 |
| A, B, D | 48 kHz | 86, 223, 713 | the same | 5.8, 15.1, 33.2 |

The figures for C, E and F's clicks above (and "15 dB under", F's loudest) are from before the fix. F's loudest is now
6 dB under the speech (3:03.1), and D's is 9 dB over it (3:56.9): `listen-first/` 16 and 17. The owner heard clicks from
F's old list only. Whether the clicks found are audible is still for a listener; the thresholds are unchanged.

The search also runs on several cores now: a half-hour chapter in 4.5 s instead of 21.2 (the scan for issues to
listen to, 12.9 s instead of 29.9), with the same clicks on one core or several.

**Suggestions limited (2026-12-21, the owner's decision).** F's 15 minutes gave 1,117 suggestions, and a book cannot be
approved while any is not dealt with. One scan now suggests at most the 20 clicks loudest against the speech and the 20
strongest plosives (`suggest::CLICKS_SENT`, `PLOSIVES_SENT`); every other kind is still sent whatever there is. The page
says how many were left out and where to find them. A problem outside those 20 does not reach the queue by itself: the
editor's lists have it, and a scan after repairs offers the next loudest. The listening kit still uses every finding
(`scan_all`). The editor's plosive list, which showed the first 200 in the chapter, now shows the 200 strongest.

- Tested: 25 clicks and 25 plosives made in one chapter, 20 of each sent, nothing left out measuring above anything
  sent, none added by scanning again, one more offered after a repair
  (`only_the_loudest_clicks_and_strongest_plosives_are_suggested`); the page's words in `proofview.test.ts` and
  `editview.test.ts`.
- In the window: `drive-issues.mjs` 41 of 41, and 7 of 7 with its new `--many`, on `demo-book FOLDER --many`: 40 found,
  23 sent (20 clicks and 3 plosives), 17 quieter clicks said to be left out, none added by scanning again.
