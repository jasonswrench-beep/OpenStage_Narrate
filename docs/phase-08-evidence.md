# Phase 08 evidence: Windows pilot and release

Phase 08 was started on 2026-12-04 at the owner's request, before the phase 07 gate closed (the gate still waits on
the owner's listening and a proof-listener). The first piece is the installer (part of 8.06).

## 8.06 (part): the Windows installer

**State: implemented; installed, started, reinstalled and uninstalled on the development computer. Not yet tried on
a clean computer, under a standard account, on Windows 10, or signed.**

### What it is

- NSIS, per user (`installMode: currentUser`): installs into `%LOCALAPPDATA%\OpenStage Narrate` with no
  administrator rights and no UAC prompt. Version 0.0.1, identifier `com.openstageauthor.narrate` (working values,
  `docs/release-boundaries.md`).
- Beside `openstage-narrate.exe`: `libmp3lame.dll` (LAME 3.100, decision D3), `LAME-COPYING.txt`, `LAME-SOURCE.txt`,
  `LICENSE.txt` and `NOTICE.txt`. The release program looks for the encoder beside itself only.
- WebView2: the bootstrapper is embedded, for Windows 10 computers that lack it (Windows 11 has it).
- Shortcuts: Start menu and desktop. An entry in Settings, Apps with publisher, version and an uninstaller.
- Not signed. Windows SmartScreen is expected to warn when it is run from a download.

### How to build it

`tools/build-installer.ps1` builds it under the release rules: it refuses unless `git status --porcelain` prints
nothing and `git describe --exact-match --tags HEAD` names a tag, builds the encoder if it is missing, runs
`npx tauri build` with a short PATH, and prints the installer's path, size, SHA-256 and tag. It does not sign.

### What was done (2026-12-04, Windows 11 Home build 26200)

| Step | Result |
|---|---|
| Build at `ba2f628` (tag `v0.0.1-test.1`, local) | The first try stopped: Tauri refuses the bundle category `AudioVideo`; changed to `Music` (Windows ignores it). Then `OpenStage Narrate_0.0.1_x64-setup.exe`, 4.55 MiB, SHA-256 `A81F9F8C…AB5437F`. |
| Silent install (`/S`) | 3 seconds, no prompt. The seven files above; `libmp3lame.dll` byte for byte the one built. The program differs from the built one in three bytes only: Tauri's marker for how it was installed (`NSS` against `UNK`). Start menu and desktop shortcuts; the Settings entry (OpenStage Narrate, 0.0.1, Jason S. Wrench). |
| Start the installed program | The Book tab's start screen, with the recent projects kept from development builds (same identifier, so the same saved settings). |
| The encoder in the installed program | A generated test project ("Editor test") opened; `deliver_view` reported `{"found":true,"version":"3.100"}`. The booth was not opened; no input device was listed. |
| Install again over the top | Worked with the program closed; the recent projects survived. |
| Silent uninstall | The program folder, both shortcuts and the Settings entry removed; the saved settings (`%LOCALAPPDATA%\com.openstageauthor.narrate`) kept, as intended. |
| Build with the script at `492c385` (tag `v0.0.1-test.2`, local) | It refused first with changes uncommitted; then, committed and tagged, built the installer: 4.55 MiB, SHA-256 `68B74C2E…F3345B0C`. Not installed again (same configuration as the build above). |

The account used is in the Administrators group but was not elevated; the install asked for nothing. This is not the
same as a standard account.

### Not yet checked

- A clean computer (or Windows Sandbox), a standard account, offline: `docs/clean-install-test.md` (2.06).
- Windows 10 without WebView2 (the embedded bootstrapper).
- An update to a higher version (0.0.1 then 0.0.2), with a project opened in each: only the same version over the
  top was tried.
- The installer's own pages run by hand (the licence page, the folder choice), with the keyboard and NVDA.
- Signing: needs a certificate and the owner's decision; only from a release tag.

The two test tags are local and were never pushed. A real release takes a new version and its own tag.
