# Decisions

Each has a status: **decided** (by the owner), **working** (used until confirmed), or **open** (must be settled before
the phase that needs it). Newest at the bottom.

## D1. Layout: a Rust engine, a thin window (working, 2026-11-27)

The proposal puts audio, project operations and export in Rust, and the interface in TypeScript. So:

- `core/` is the engine (`narrate-core`): every read, write and measurement of audio. Tested with `cargo test`, no
  window. The checker, the recorder and the export all call it, so there is one implementation of each measurement.
- `app/` is the Tauri window, laid out like OpenStage Package Doctor's (`src/`, `web/`, `build.mjs`, `src-tauri/`),
  with the suite's shared look (`app/src/openstage-ui.css`, version 1, copied unchanged from OpenStage Author's
  `design/` master). It reaches the engine only through named commands that `build.rs` lists and the main window's
  capability grants.
- `prototype/` holds Phase 00's command-line prototypes. It is never shipped.

Unlike Package Doctor, the engine is Rust rather than TypeScript, because the measurements must be shared with the
real-time recorder and the export.

## D2. The product colour (working, 2026-11-27)

The icon's lemon (`#FAF448`) on the navy bar. Words and buttons in the product colour use a deep olive (`#665C00`,
6.8:1 with white), since lemon cannot carry text on white. Measurements are in `app/src/app.css`.

## D3. The MP3 encoder (decided by the owner, 2026-11-30: option 1, LAME as a separate DLL)

**Decision.** Release 2 encodes with LAME loaded at run time from `libmp3lame.dll` beside the program, never linked
into it. The DLL stays LGPL-2.0 and can be replaced by the user; its source is offered and its notice is in `NOTICE`.
The program and `narrate-core` stay Apache-2.0, and `narrate-core` keeps no encoder (D7): encoding sits behind an
interface the engine defines and the DLL fills. With no DLL, everything but the MP3 export still works and the export
says why it cannot run.

**On macOS, for now (the owner, 2026-12-06):** the Mac program ships only our own build, `libmp3lame.dylib`, signed
with the program; a library from anywhere else is refused under the hardened runtime (no
`com.apple.security.cs.disable-library-validation`). Its licence and source notice are shipped as on Windows, but not
the line inviting a replacement. Whether a narrator may put another build in its place on a Mac is left open
(`docs/macos-port.md`).

Checked again on 2026-11-30 for option 3: `rusty_mp3` (Apache-2.0, pure Rust, first released 2026-07) encodes CBR at
192 kbps, but it was four months old, from one vendor, described as a Rust rebuild of FFmpeg without saying what was
carried over, and slightly behind LAME on its author's own PEAQ figures at 192 kbps. `shine-rs` is LGPL. Not chosen;
worth a look again later.

The text as it stood before the decision:

ACX requires CBR MP3, so release 2 must encode MP3. The checker (release 1) only decodes, with nanomp3 (MIT or
Apache-2.0; decision D9).

The Phase 00 prototype uses **LAME 3.100**, built from source and linked statically through the `mp3lame-encoder`
crate. It produced correct 44.1 kHz 192 kbps CBR files (see `docs/phase-00-evidence.md`). LAME is LGPL-2.0, and the
suite has so far avoided LGPL and GPL code in shipped programs (Package Doctor avoids FFmpeg for that reason).
The options:

1. **LAME as a separate DLL** (`libmp3lame.dll`) loaded at run time, with its source offered and the notice in
   NOTICE. This is the usual way an LGPL library is shipped beside a program under another licence. The program is
   still Apache-2.0; the DLL stays LGPL and can be replaced by the user.
2. **LAME linked statically.** Simpler to build, but LGPL then requires that users can relink the program against
   their own LAME (object files or source supplied). Not recommended.
3. **A permissively licensed encoder.** None of production quality was found for MP3 at the time of writing; to be
   checked again before phase 07.
4. **The person's own encoder** (for example an installed LAME). Keeps the program clean but adds a setup step for
   every narrator. Not recommended.

Recommendation: option 1. The owner decides before phase 07.

## D4. Measurement convention (fixed in 1.03 as narrate-measure-1; to be calibrated in 2.05)

Decibels relative to full scale, where samples all at ±1.0 measure 0 dB, so a full-scale sine is −3.01 dB RMS
(the convention ACX's published figures follow). RMS over all samples of all channels; sample peak, not true peak.
Decisions use unrounded values, with a 0.0001 dB tolerance at limits. The full method is `docs/measurement.md`; checklist 2.05 compares it with ACX Audio Lab.

## D5. Naming other products (working, 2026-11-27)

The proposal compares OpenStage Narrate with named products to set the bar for the build. Those comparisons stay in
the internal documents (`ROADMAP.md`, `docs/`). The program's own words, the README and release notes follow the
suite's rule: no tool is described as an alternative to a named product. ACX, Audible and the retailers are named,
since they are destinations, not competitors.

## D6. Capture rate (working, 2026-11-27)

Windows shared mode gives the device's mixer rate, usually 48 kHz, and the projects are 44.1 kHz. The recorder keeps
the take at the rate the device delivered (an immutable original) and converts to the project rate with a
high-quality resampler (rubato's FFT resampler) when the take enters the timeline. Measured in the prototype: a 48 kHz
tone converted to 44.1 kHz kept its level to within 0.001 dB and its length to the sample. Exclusive-mode WASAPI at
44.1 kHz is not needed for release 2 and is not planned.

## D7. The checker's engine has no encoder (working, 2026-11-27)

`narrate-core` reads and decodes MP3 but cannot write it, so the checker preview (release 1) ships with no LGPL
code at all. The MP3 golden tests that need real encoded files live in `prototype/`, which uses LAME and is never
shipped. Phase 07 adds encoding as decision D3 settles.

## D8. ACX's room-tone wording (decided by the source, 2026-11-27)

ACX's requirements page, read on 2026-11-27, recommends 1 to 5 seconds of room tone at the start and end of each
file and allows no more than 5. Under 1 second is a warning; over 5 seconds a failure when the boundary is trusted,
and review required when it is not.

## D9. The MP3 decoder is nanomp3 (decided by evidence, 2026-11-27)

The first real narration showed Symphonia 0.5.5 refusing 443 valid, near-silent frames of a 320 kbps MP3 that FFmpeg
decodes cleanly, so the checker called a good file damaged. nanomp3 0.2.0 (a bit-exact, pure-Rust port of minimp3,
MIT or Apache-2.0) decoded every file in agreement with FFmpeg and seeks to the exact sample. It replaces Symphonia in
the engine (measurement version narrate-measure-2), which also removes the program's only MPL component. Because it
skips non-frame bytes silently, our own frame scanner remains the judge of damage.

## D10. Half-made masters stay where they are (decided by the owner, 2026-12-06)

When mastering is stopped part way (a kill, a crash, an update over the open program), the file it was writing stays
in `masters/` under its own name. It is never recorded in the book, never used and never written over; mastering again
makes the missing masters under new names. The program does not clear these files away. The backup guide tells the
narrator they may delete them by hand, with the book closed, if the space is needed.
