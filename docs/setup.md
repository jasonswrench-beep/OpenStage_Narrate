# Setting up to build OpenStage Narrate (checklist 0.02)

## What you need

| Tool | Version used | Notes |
|---|---|---|
| Windows | 10 or 11 | The first release is Windows only |
| Rust | 1.99.0 (the crates need 1.85 or later) | https://rustup.rs, with the MSVC toolchain and the Visual Studio C++ build tools (LAME and Tauri compile C) |
| Node.js | 24 LTS (22.18 or later works) | https://nodejs.org |
| WebView2 | any current | Already on Windows 11; the installer brings it for Windows 10 |
| Python 3 | 3.11 | Only to rebuild the benchmark script's Word and EPUB copies (`pip install python-docx`) |

Pinned versions: Rust crates in `Cargo.lock` and `app/src-tauri/Cargo.lock`; npm packages exactly in
`app/package.json` and `app/package-lock.json` (Tauri CLI 2.13.1, @tauri-apps/api 2.13.0). Tauri moved from
2.12 to 2.13 in December 2026 for advisory GHSA-wrw7-89jp-8q8g in glib, which only Linux builds compile; the rest of
the suite is still on 2.12 until it follows.

## From a fresh checkout

Double-click `OPEN NARRATE.bat`. The first time it installs the window's packages and builds the program (a few
minutes); after that it opens at once, and rebuilds by itself when the code has changed.

By hand:

```
cd app
npm ci
npx tauri build --no-bundle
src-tauri\target\release\openstage-narrate.exe
```

## Tests

Double-click `RUN TESTS.bat`, or:

```
cargo test --release --workspace          (engine and prototypes, from the top folder)
cd app && node build.mjs && npm test && npx tsc --noEmit
cd app\src-tauri && cargo test --release
```

The crash test starts a real recording process and kills it, so it takes about 8 seconds.

The encoding tests (`core/tests/encoding.rs`) need the MP3 encoder, `libmp3lame.dll` (decision D3). Build it once from
the LAME 3.100 source cargo already downloaded for the prototype; it goes to `target\lame\` with LAME's licence and a
note of its checksum, and is never committed. `RUN TESTS.bat` and the window's build (`node build.mjs`, run by
`npx tauri build`) build it if it is missing, and the window's build copies it, `LAME-COPYING.txt` and
`LAME-SOURCE.txt` beside the program (`tauri.conf.json`, resources). It needs Visual Studio's C++ tools (x64). The
Microsoft compiler stamps build times into the DLL, so each build's checksum differs; the code does not.

```
powershell -ExecutionPolicy Bypass -File tools\build-lame-dll.ps1
```

## The prototypes

`cargo run --release -p narrate-prototype -- help` lists them: `devices`, `record`, `play`, `recover`, `resample`,
`inspect`, `mp3-roundtrip`, `fixtures`, `versions`. `TEST MY MICROPHONE.bat` runs the real-microphone check.
