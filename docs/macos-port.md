# What the code needs for a macOS version (notes for phase 11)

Written 2026-12-05, at `10d18f0`, for checklist 11.01 (capture and playback on macOS) and 11.02 (packaging and
testing on macOS). **Nothing here was built or run on a Mac.** The list comes from reading the code: a full review,
with the main findings checked again in the code (marked *checked*). Items marked *to verify* are likely but need a
Mac to confirm. File and line references are as of that commit.

Brought up to date 2026-12-06, at `7f79ed1`: the commits since `10d18f0` (the installer's update handling, the signed
release, the guides) were read for what they add. None of the items below was fixed by them except item 9; the new
pieces are in section 2 (*installer and updates*, *signing a release*, *the guides*) and section 4.

The short answer: the engine, the project format and the audio handling are already portable, so a book made on
Windows should open on a Mac. About a dozen places assume Windows. Most are small fixes; the microphone permission,
the encoder's packaging and signing, and the automated window tests are the larger pieces.

## 1. Would break or be wrong on macOS

| # | What | Where | Why | Size |
|---|---|---|---|---|
| 1 | **The window loads blank** (*checked*) | `app/src-tauri/tauri.conf.json`, `security.csp` | The content policy allows the script, style sheet and logo only from `http://tauri.localhost`, the page's origin on Windows. On macOS the origin is `tauri://localhost`, so `main.js` and `style.css` are refused. Use `'self'`, or list both origins. `connect-src ipc:` already covers macOS | Small |
| 2 | **The MP3 encoder is not found** (*checked*) | `core/src/encode.rs:47` (`Lame::FILE = "libmp3lame.dll"`), `app/src-tauri/src/deliver.rs:46` (`lame_path`) | The name is the Windows one, and the program looks beside its own executable. In a `.app` the executable is in `Contents/MacOS` and resources in `Contents/Resources`: use Tauri's `resource_dir()` and `libmp3lame.dylib` on macOS. `libloading` itself is portable | Small |
| 3 | **A release build stops** | `app/build.mjs:9`, `tauri.conf.json` resources | The encoder is built only on Windows, and the bundle lists `target/lame/libmp3lame.dll` as a required resource. A `tauri.macos.conf.json` overlay with the Mac files | Small |
| 4 | **Two windows can change one book at once** (*checked*) | `core/src/project/store.rs:59` (`take_lock`) | The one-writer lock is Windows' share mode (`share_mode(0)`, error 32). On macOS the `.lock` file is opened but locks nothing, and the test "already open" (`store.rs:334`) would fail. Use an advisory lock (`flock`; `File::try_lock` needs Rust 1.89, the workspace pins 1.85 in `Cargo.toml:14`, or the `fs4` crate). A book on a shared drive opened from Windows and a Mac at once is not protected by either kind of lock | Small to medium; **the most important**, as it guards against damaging a book |
| 5 | **No low-disk warnings** (*checked*) | `core/src/space.rs:34` | `free_bytes` returns an error on anything but Windows, and its callers drop the error, so the 8.02 warnings vanish without a word. `statvfs` (`f_bavail`) or `fs4` | Small |
| 6 | **The engine's tests do not compile** (*checked*) | `core/tests/recovery.rs:475` | A helper calls `GetDiskFreeSpaceExW` with no Windows-only guard | Small |
| 7 | **"Open the folder" fails** (*checked*) | `app/src-tauri/src/deliver.rs:181` | Runs `explorer`; on macOS `open`, or the opener plugin | Trivial |
| 8 | **The microphone is refused, or records silence** | `app/src-tauri/` (no `Info.plist`, no entitlements); first use at `booth.rs:265,282` | macOS needs `NSMicrophoneUsageDescription` and, under the hardened runtime, the `com.apple.security.device.audio-input` entitlement. If permission is refused, CoreAudio often delivers silent buffers with no error: the meter reads nothing and a take records digital silence. The quiet-input check (`record.rs`, `STALL`) does not catch it, because buffers keep arriving. Check the permission before arming the input and say so in words | Medium |
| 9 | **Quitting skips the clean close** (**fixed on Windows 2026-12-05, `84d1d4a`**; *to verify* on a Mac) | `app/src-tauri/src/lib.rs` (`finish_on_exit`) | The take was finished and the book saved only on the window's `CloseRequested`, which Cmd+Q and the app menu's Quit likely bypass, as the installer's close did on Windows. The program now does it on `RunEvent::Exit` too, waiting at most 2 seconds for each lock (`docs/phase-08-evidence.md`, 8.06). On a Mac, check that Cmd+Q reaches it, and what closing the last window does (a Mac program often keeps running with no window; the book must still be saved and its lock let go) | Done; check on a Mac |
| 10 | **Keys and words for Windows** | `app/src/checker.ts:413` (Ctrl+O only; `aria-keyshortcuts="Control+O"`), `editor.ts:306` (Ctrl with arrows, which on a Mac switches desktops), help text in `editview.ts:195-206`, "The Windows default" in `booth.ts:379,383` | Cmd where a Mac expects it, other jumps where Ctrl+arrows are taken, words for the platform | Small |
| 11 | **Monitoring could change a device's rate for every program** (*to verify*) | `app/src-tauri/src/booth.rs:174-181` | The headphone output is opened at the input's rate. On CoreAudio that may change the device's rate system-wide; with one USB interface for input and output, it could disturb the recording. A rate changed in Audio MIDI Setup during a take may also go on without an error, unlike Windows. Real hardware (11.01) | Medium |

## 2. Works, but needs a Mac counterpart

- **The encoder as a `.dylib`** (decision D3). `tools/build-lame-dll.ps1` uses Microsoft's compiler and LAME's
  Windows configuration. A Mac build needs clang and a Mac `config.h`, for Apple silicon only (from
  2026-12-07, like the rest of the suite); LAME's x86-only `vector/xmm_quantize_sub.c` is left out on Apple silicon.
- **D3 meets Apple's signing.** D3 lets a person replace the encoder. In a signed `.app`, a replaced library breaks
  the seal, and under the hardened runtime a library not signed by our team is refused unless the app has
  `com.apple.security.cs.disable-library-validation`. Likely answer: ship our own signed build, and allow a library
  from outside the app (Homebrew's, say) with that entitlement. **D3 needs the owner's decision again for macOS.**
- **Packaging.** `tauri.conf.json` builds NSIS only, embeds the WebView2 bootstrapper, and leaves `icon.icns` out of
  the icon list (the file exists). A Mac build needs the `app` and `dmg` targets, `bundle.macOS` (entitlements,
  minimum system version, signing identity), Developer ID signing, notarization and stapling.
- **Installer and updates** (added 2026-12-06). The 8.06 work is Windows' own: `installer-hooks.nsh` (named in
  `tauri.conf.json` as `installerHooks`) checks the program file was replaced and sets Settings, Apps back to the
  installed version when an update fails; `drive-update.mjs`, `drive-locked-update.mjs`, `installer-pages.ps1` and
  `installer-pages.mjs` test it through NSIS. A Mac program is a `.app` dragged from a disk image into Applications,
  with no installer pages, no uninstaller and no Settings, Apps entry. What still has to be shown on a Mac: one
  version installed, a book changed, the next version dragged over it, the book opened again; the same while the
  program is open and mastering (macOS lets a running `.app` be replaced; the running program keeps what it has already
  loaded but may read later files, such as the encoder or the guides, from the new copy: *to verify*); and a copy that cannot be replaced (a read-only Applications folder, a program in
  use from another account). Decision D10 (half-made masters stay) applies unchanged.
- **Signing a release** (added 2026-12-06). The signed release (`BUILD SIGNED NARRATE RELEASE.bat`, master in
  `.local\`) uses the suite's Azure Artifact Signing account, which signs Windows programs only. A Mac release needs
  an Apple Developer Program membership and a Developer ID Application certificate; signing the encoder `.dylib`, the
  program and the `.app` under the hardened runtime with the entitlements of item 8 (and of D3); submitting it with
  `notarytool`, stapling the result, and signing and notarizing the disk image. It is a shell script of its own,
  run on a Mac, with the same rules as the Windows one: build only the newest tag in a clean checkout, and refuse to
  sign unless `git describe --exact-match --tags HEAD` prints the tag and `git status --porcelain` prints nothing.
  The Apple account's details stay out of git, as the Azure ones do.
- **Saving is slower to disk.** Rust's `sync_all` uses `F_FULLFSYNC` on macOS, a true flush to the drive. The journal
  syncs every change (`store.rs:206`) and the recorder every 5 s: time both, especially on USB drives. `write_atomic`
  (`store.rs:80`) renames over the old manifest atomically on APFS, but never syncs the folder (minor).
- **The automated window tests.** Every `tools/dev/*.mjs` script drives the window through WebView2's DevTools port
  and places it with PowerShell. WKWebView has no such port, and `tauri-driver` does not support macOS. Driving the
  Mac window needs a new approach, for example a hook in development builds only. **The largest piece.**
- **Scripts.** The `.bat` files, `tools/build-installer.ps1`, `tools/dev/small-disk.ps1` (a Mac version would use
  `hdiutil`) and the Windows-only CI (`.github/workflows/windows.yml`) need Mac versions.
- **The guides.** `docs/backup-and-recovery.md` gives only Windows' place for the settings (`%APPDATA%`); Tauri's
  `app_config_dir()` is `~/Library/Application Support/com.openstageauthor.narrate` on macOS. Since 2026-12-06 it
  also describes updating through the Windows installer (uninstalling first or not, "Delete the application data",
  Settings, Apps, Abort, Retry or Ignore); the Mac needs its own words for installing, updating and removing the
  program. `docs/acx-upload.md` is to be read for Windows wording too. Both ship beside the program (`guides.ts`), so
  the Mac build ships the Mac wording.
- **Looks.** "Segoe UI" (`openstage-ui.css`, `guides.ts`) falls back to the system font, which is fine. Safari does
  not support `forced-colors`; macOS's "Increase contrast" is `prefers-contrast`.

## 3. Already portable

- **Books move between Windows and macOS.** Every path in the manifest is relative and written with `/`
  (`store.rs:247`); delivery folder names replace `:`.
- **File names.** `safe_file_name` (`ops.rs:472`) makes plain ASCII names, and duplicates are compared without
  regard to case (`assets.rs:283`), so a case-sensitive APFS volume is safe.
- **Audio.** The capture and playback code takes the device's own rate, any channel count and F32, I16, I32 or U16
  samples, and converts (`booth.rs`, `playback.rs`, `prototype/src/audio.rs`). Nothing assumes WASAPI.
- **A full disk** is also recognised by `ErrorKind::StorageFull` (`record.rs:378`).
- **Crash tests.** `child.kill()` is SIGKILL on a Mac, so the kill tests in `prototype/tests/` and `core/tests/recovery.rs`
  work as they are (apart from item 6). The retry when Windows briefly holds a file (`delivery.rs:474`) does no harm.
- **Text.** The CRLF line ends in `INCOMPLETE.txt` and the pickup CSV read fine on a Mac; imports accept either.
- **The window.** Settings use `app_config_dir()`; drag and drop goes through Tauri; the dialogs are asynchronous;
  the page uses nothing Safari lacks.

## Suggested order, when phase 11 starts

1. The two that protect books: the lock (4) and the clean close on quit (9). The clean close is done (on Windows);
   check it with Cmd+Q on a Mac.
2. What stops the program working at all: the content policy (1), the encoder's name and place (2, 3), the
   microphone permission and its refused case (8).
3. The disk warnings (5), "Open the folder" (7), the test that does not compile (6), keys and words (10).
4. The encoder's Mac build and the D3 decision for macOS; packaging, signing and notarization.
5. A way to drive the Mac window for the automated tests; then real hardware for 11.01, including monitoring (11).
6. The installer and update tests in their Mac form, and the guides' Mac wording (section 2).

## Status (2026-12-06): the first Mac work, implemented, not verified

The owner started phase 11 on 2026-12-06, ahead of phases 09 and 10, after adding the Apple signing secrets to the
GitHub repository. **Nothing below has run on a Mac**: the engine was compiled for `aarch64-apple-darwin` on Windows
(library and every test, no errors), and the Windows tests passed after the change. The window and the encoder
script need a Mac even to compile; GitHub's macOS run (`.github/workflows/macos.yml`) is the first place they will.

| Item | Done | Verified |
|---|---|---|
| 1, content policy | `tauri://localhost/...` beside `http://tauri.localhost/...` for the script, style sheet and logo | Windows: built; the window not yet looked at (the sandbox did not let it start) |
| 2, encoder's name and place | `Lame::FILE` is `libmp3lame.dylib` on macOS; `lame_path` looks in `Contents/Resources` | No |
| 3, release build | `tauri.windows.conf.json` and `tauri.macos.conf.json` each name their encoder; `build.mjs` builds the dylib on a Mac | Windows: the build still copies `libmp3lame.dll` |
| 4, the book's lock | `flock` (exclusive, non-blocking) on macOS and Linux; a drive that cannot lock still opens the book; the crash test copies the project on every system | Windows tests pass; the "already open" test has not run on a Mac |
| 5, free space | `statvfs` (`f_bavail` × `f_frsize`); its test runs on every system | Compiles for a Mac |
| 6, test helper | uses `space::free_bytes` | Compiles for a Mac |
| 7, "Open the folder" | `open` on a Mac (an application bundle is refused, as `open` would launch it), `xdg-open` elsewhere | No |
| 8, microphone | `Info.plist` (`NSMicrophoneUsageDescription`), `entitlements.plist` (`audio-input` only), and `macos.rs`: AVFoundation is asked before the booth opens the input; denied or restricted is said in words | No. Not caught: a refusal the first time macOS asks, while the input is already open; *to verify* |
| 10, keys and words | `keys.ts`: Cmd on a Mac (Cmd+O, Cmd+Shift+O, Cmd+Z, Cmd+Shift+Z, Cmd with arrows and Home, End), help lines and `aria-keyshortcuts` to match; "The macOS default" | Node tests (`keys.test.ts`) |
| Encoder for a Mac | `tools/build-lame-dylib.sh`: LAME's configure, arm64 only (from 2026-12-07; universal before), exports checked, `LAME-SOURCE.txt` without D3's "you may replace this file" until D3 is decided for macOS | No |
| Packaging | `app` and `dmg`, Apple silicon only (from 2026-12-07, like the suite's other Mac programs; universal before), macOS 11 or later, hardened runtime, `icon.icns` | No |
| Signing | `macos.yml`'s `sign` job, for a pushed `v*` tag only: refuses unless HEAD is exactly the tag, the program's version is the tag's and the checkout is clean (before and after the build); a keychain of the run's own; the encoder signed, the program signed and notarized by Tauri, the disk image signed, notarized and stapled; every signature and Gatekeeper checked; the disk image, `OpenStage-Narrate-<version>-mac-apple-silicon.dmg` with its SHA-256, kept as the run's artifact for 30 days and added by the `release` job (which runs none of the project's code) to the tag's **draft** release; a published release is never changed. Publishing is the owner's The team ID is read from the certificate's name, so no `APPLE_TEAM_ID` secret is needed | No |

**First run on a Mac (GitHub's macOS runner, Apple silicon), 2026-12-06, run 47732568843 at `086d478`:** passed with
no change needed. The encoder built as a universal dylib (arm64 and x86_64); 169 engine and prototype tests passed (2
ignored on every system, as on Windows), among them the lock's "already open" test with `flock`, crash recovery,
free space with `statvfs`, and MP3 encoding through the dylib; the window's 39 Node tests and 10 Rust tests passed; an
unsigned universal app was built with `libmp3lame.dylib` and the guides in `Contents/Resources` and the microphone
text in `Info.plist`. That is verified in a test on a Mac; not on real hardware, not signed, and the window was not
opened (a runner has no screen or microphone to look at it with). The D3 choice for macOS, for now, is recorded in
`docs/decisions.md`.

**First signed build, 2026-12-07:** 0.0.4 for Apple silicon from `v0.0.4`, run 47965246653: signed, notarized
(Accepted), stapled and checked by Gatekeeper on the runner; the disk image is on the draft release v0.0.4, not
published. Not yet installed or opened on a real Mac.

Still open: item 9 and 11 on a Mac; D3 for macOS; saving speed; driving the Mac window; the installer and update
tests in their Mac form; the guides' Mac wording; real hardware (11.01).

## 4. What phase 11 needs from the owner (added 2026-12-06)

- **A Mac** with Apple silicon (the suite builds for nothing else), with Xcode's
  command-line tools. Building, signing, notarizing and recording cannot be done from the Windows computer. The
  engine can be compiled for a Mac there but not run: on 2026-12-06,
  `cargo check -p narrate-core --target aarch64-apple-darwin --all-targets` passed for the library and every test
  but `recovery.rs`, which stopped on item 6 alone (`std::os::windows`, `encode_wide`). The window (`app/src-tauri`)
  and the prototype use `cpal`, whose CoreAudio bindings need Apple's SDK, so they are expected to need a Mac even to
  compile (not tried).
- **An Apple Developer Program membership** (yearly fee) and a Developer ID certificate, for signing and notarization.
- **The D3 decision for macOS** (section 2).
- **The order of work.** Phase 11 comes after phases 09 and 10 in `ROADMAP.md`, and phase 08 still has open items
  (`docs/handoff.md`). Doing any of this earlier is a change to the build order, agreed with the owner first. The
  fixes in section 1 (items 1 to 7 and 10) could go in on Windows ahead of the phase, checked only by compiling for a
  Mac target, and recorded as implemented, not verified.
