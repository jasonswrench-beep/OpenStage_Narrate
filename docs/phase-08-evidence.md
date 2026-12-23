# Phase 08 evidence: Windows pilot and release

Phase 08 was started on 2026-12-04 at the owner's request, before the phase 07 gate closed (the gate still waits on
the owner's listening and a proof-listener). The first pieces: the installer (part of 8.06), and timing a long book
in the release program, which led to mastering, encoding and checking running several at once (part of 8.02).

## 8.06 (part): the Windows installer

**State: implemented; installed, started, reinstalled, updated from one version to the next and uninstalled on the
development computer. Not yet tried on a clean computer, under a standard account, on Windows 10, or signed.**

### What it is

- NSIS, per user (`installMode: currentUser`): installs into `%LOCALAPPDATA%\OpenStage Narrate` with no
  administrator rights and no UAC prompt. Version 0.0.1, identifier `com.openstageauthor.narrate` (working values,
  `docs/release-boundaries.md`).
- Beside `openstage-narrate.exe`: `libmp3lame.dll` (LAME 3.100, decision D3), `LAME-COPYING.txt`, `LAME-SOURCE.txt`,
  `LICENSE.txt` and `NOTICE.txt`. The release program looks for the encoder beside itself only. From 2026-12-05,
  also the two guides as web pages, `Keeping a book safe.html` and `Handing the book to ACX.html` (below).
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
- The installer's own pages run by hand (the licence page, the folder choice), with the keyboard and NVDA.
- Signing: needs a certificate and the owner's decision; only from a release tag.

The two test tags are local and were never pushed. A real release takes a new version and its own tag.

### A version update (2026-12-05)

**State: verified on the development computer, through the installed release program; three runs in a row passed
every check.** `tools/dev/drive-update.mjs` installs the older installer silently, opens a book in the installed
program and changes it (a note and the reading place), closes it, installs the newer installer over it, checks the
program, its encoder, its saved settings and the book, opens the book in the new version, and uninstalls. The book
is `narrate-project demo-book` (generated audio; nobody is recorded), a fresh one for each run. The program ran with
a fresh WebView2 data folder and a DevTools port, on the second screen; nothing was played and the booth was not
opened. The script refuses to run if the program is already installed, and puts the recent list back afterwards.

The two versions, each built by `tools/build-installer.ps1` from its own clean, tagged commit:

| Version | Commit, tag (local) | Installer SHA-256 |
|---|---|---|
| 0.0.1 | `3abe452`, `v0.0.1-test.3` | `0C7B19CF…D17A4A2E` |
| 0.0.2 | `a535367`, `v0.0.2-test.1` | `3FD2DC6E…F65A071E` |

0.0.2 differs from 0.0.1 only in its version number. It is a commit on the local branch `update-test-0.0.2`, never
merged into `main`, so `main` stays at 0.0.1 until a real release chooses its version.

What the 25 checks found (the last run: `docs/evidence/phase-08-update.json`):

- 0.0.1 installs in about a second, with no prompt. It has the seven files, the version in the program file and in
  Settings, Apps, and Start menu and desktop shortcuts. The book opens, takes the note and the reading place, and the
  encoder beside the program is found (LAME 3.100).
- 0.0.2 installs over it in about a second, with no prompt. Afterwards there are the same seven files and nothing
  left over, the program file says 0.0.2, there is still one Settings entry (now 0.0.2), the shortcuts still lead to
  the program, the saved settings (the recent books) are unchanged, and the installer did not touch the book.
- In 0.0.2 the start screen offers the book from the recent list. It opens with its manifest exactly as 0.0.1 saved
  it on closing, with the note and the reading place. Nothing was replayed, recovered or missing on opening, every
  take is byte for byte as it was, and the encoder is found.
- Uninstalled, the program folder, both shortcuts and the Settings entry go within about 4 s; the uninstaller
  returns at once and removes them after. The saved settings and the book stay.

What went wrong on the way, and is not the program's fault:

- A first uninstall started from Git Bash turned the switch `/S` into a path, so the uninstaller opened its window
  instead of running silently. It waited on the owner's screen until it was closed (nothing was uninstalled by it).
  While it was open, two runs found a file left in the program folder after uninstalling. With it closed, none did.
  Start installers and uninstallers from PowerShell or Node, never from Git Bash.
- The script's first versions waited too little for the uninstaller, compared the book with a copy read before
  closing (closing saves, so `generation` and `modified` change), and tried to read the book's `.lock` while the book
  was open. All three are fixed.
- **Seen once, not explained:** in one run (the first after that window was closed) the program file still read
  0.0.1 the moment the 0.0.2 installer returned. The rest of that run passed, including the book in 0.0.2. The
  script now reads the version at once and then for up to 15 s, and three more runs read 0.0.2 at once.

### The release documents (2026-12-05)

**State: written; checked against the code, not yet read by a narrator.** `docs/backup-and-recovery.md` (what is in
a book's folder and what matters, backing up and moving a book, and what the program does after a crash, a full disk,
an unplugged input, a locked or incomplete book, an update and an uninstall) and `docs/acx-upload.md` (making the
package, what the delivery folder holds, what to check, what to upload to ACX and where, and what to do after). Each
statement about the program was checked against the code and the tests named in this file; the ACX requirements are
the profile's, with their sources (read 2026-11-27). ACX's own upload screens were not followed.

They ship beside the program as web pages (the owner's choice, 2026-12-05): `app/src/guides.ts` turns each Markdown
file into a plain page when the window is built (`build.mjs`, into `target/guides/`), and `tauri.conf.json` lists them
as resources. The pages load nothing and set no colours (the browser's own, light or dark); a link to the other guide
goes to its page, a link to a file that does not ship keeps only its words. `app/src/guides.test.ts` checks the
conversion and that no Markdown is left in either page. The suite's checker (`openstage-a11y` 0.1.0, A11Y-1): 0
failures and nothing to review on both pages.

Built by `tools/build-installer.ps1` at `c1b5e2b` (tag `v0.0.1-test.4`, local; installer SHA-256 `B45B5601…792C4A13`;
the first try stopped because Windows held the previous installer file open, the second built), installed silently on
this computer: the nine files, both pages byte for byte the ones built; uninstalled silently: the folder, the Settings
entry and the shortcuts gone. Not tried: an update from an installer without the guides to one with them.

### An update with the program open, and to a version with the guides (2026-12-05)

A second 0.0.2, with the guides (`f7cbb43`, tag `v0.0.2-test.2` on the local branch `update-test-0.0.2b`, never
merged; installer SHA-256 `FA9942A4…02CE3FE525`), installed over 0.0.1 without them (`v0.0.1-test.3`).

- **Program closed** (`drive-update.mjs`, as before): 25 of 25. The two guides arrive with the update; nothing else
  changes (`docs/evidence/phase-08-update.json`).
- **Program open** (`drive-update.mjs --open`, a one-hour generated book): 0.0.1 open on the book, a note added just
  before, and every section being mastered when the 0.0.2 installer runs silently. 26 of 26, twice
  (`docs/evidence/phase-08-update-open.json`).
  - Tauri's installer finds the running program through Windows' Restart Manager and closes it (by force if it does
    not close; a non-silent install asks first, "OpenStage Narrate is running! Click OK to kill it"). Here the program
    ended with exit code 0, but without its own close: the book was not saved and mastering stopped part way.
  - 0.0.2 then opened the book with both notes, the last replayed from the journal (`replayed: 1`), nothing missing
    and nothing to recover; every take byte for byte as it was. One master had been recorded and was whole; four
    files in `masters/` were half made and unrecorded, as after a crash. Mastering again finished all five sections.

So an update over an open program loses nothing, but it is a crash as far as the book is concerned. The guide tells a
person to close the program first.

Not covered: an update across a change to the project format (there has been none), an update through the
installer's own pages rather than silently, and an update during a recording (the release program cannot record
without a microphone; the take would be recovered as after any crash, `docs/phase-08-evidence.md` 8.03).

### The program now saves the book however it ends (2026-12-05)

**Why the close was skipped.** Windows' Restart Manager (used by the installer, and by a shutdown or sign-out) ends a
program with `WM_ENDSESSION`. Tauri's window library answers it by ending the event loop and then the process, so the
window's close event, where the program finished the take and saved the book, never came. Only Tauri's `RunEvent::Exit`
does. The same is likely on macOS for Cmd+Q (`docs/macos-port.md`, item 9).

**The change** (`84d1d4a`). On `RunEvent::Exit` the program finishes any take and saves the open book
(`finish_on_exit` in `app/src-tauri/src/lib.rs`), as the window's close already did. It waits at most 2 seconds for each
lock: if mastering or another long task holds the book, it does not wait for it, and the journal keeps the last
changes as after a crash. Two tests: the book is saved and the journal emptied, a second call doing no harm; and with
the book held, it returns within the wait and leaves the journal.

**A second fault the test found** (`44195ea`). In one run the installer returned success with the old 0.0.1 program
file still in place after 17 seconds: Windows was still holding it as the program ended, and the silent install
skipped the copy without a word. The installer now compares the version of the program file installed with its own
(`app/src-tauri/installer-hooks.nsh`), copies it again every half second for up to 30 seconds, and otherwise says so
and ends with exit code 2 rather than reporting success.

**Checked** with 0.0.1 from `v0.0.1-test.6` (`44195ea`, installer SHA-256 `31F8E545…5F283806AC35BB`) and 0.0.2 from
`v0.0.2-test.3` (`4fdc412` on the local branch `update-test-0.0.2c`, never merged; `F1840180…0DFD670440`):

| Run | Before the change (`v0.0.1-test.3` to `v0.0.2-test.2`) | After |
|---|---|---|
| Open, idle, the reading place just moved (in the journal only): `--open-idle`, twice | Journal 93 bytes left; opening replayed 1 change | Journal empty and the place in `project.json` as soon as the installer closed the program; opening replayed nothing. 27 of 27, twice (`docs/evidence/phase-08-update-open-idle.json`) |
| Open and mastering a one-hour book: `--open` | Replayed 1; half-made masters unrecorded | The same, by design (mastering holds the book; the close does not wait). Nothing lost; mastering again finished every section. 26 of 26 (`docs/evidence/phase-08-update-open-master.json`) |
| Closed | 25 of 25 | 25 of 25 |

In every run the new program's version was right as soon as the installer returned.

Not covered: a take being recorded when the program is ended (needs a microphone); Windows shutting down or signing
out (the same message as the installer's, not tried); a version file that cannot be replaced for 30 seconds (the
message and exit code 2 were not seen; checked on 2026-12-06, below).

### An update through the installer's pages, and a program file that cannot be replaced (2026-12-06)

**State: verified on the development computer; one fault found and fixed.** The windows were on the first screen
(`NARRATE_TEST_SCREEN=1`), the second being in use. The first tries put the installer on the second screen, where the
owner, recording there, clicked through it by hand twice; those runs are not counted.

**Through the pages.** `drive-update.mjs --pages` installs 0.0.2 over 0.0.1 with the program closed through the
installer's own pages instead of silently: `installer-pages.ps1` reads each page's words, buttons and boxes (plain
Win32 controls; UI Automation sees them only as panes) and presses one button, and every page is recorded. Each
choice is left as offered, but for "Run OpenStage Narrate" on the last page, unticked because the script starts the
program itself; the program's own licence (Apache 2.0) is accepted with "I Agree". The pages a person sees:

1. Welcome → Next. 2. Licence Agreement → I Agree. 3. **Already Installed**: "Uninstall before installing" (chosen
by default) or "Do not uninstall" → Next. 4. With the default, **the older version's uninstaller** opens in its
own window, with "Delete the application data" unticked → Uninstall, then Close. 5. Choose Install Location → Next.
6. Installation Complete → Next. 7. Completing: "Run OpenStage Narrate" and "Create desktop shortcut", both ticked →
Finish.

The same 26 checks as the silent update (the program, its files, Settings, the shortcuts, the saved settings, the
book opened in 0.0.2 exactly as 0.0.1 saved it, every take byte for byte, the encoder, the uninstall): **26 of 26,
three runs in a row** with "Uninstall before installing" (about 65 s, most of it the uninstall in between), and
**26 of 26, twice** with "Do not uninstall" (`--pages-keep`), installers `v0.0.1-test.6` and `v0.0.2-test.3`
(`docs/evidence/phase-08-update-pages.json`, `-pages-keep.json`). The guide now says what the "Already Installed"
page and the uninstaller's box mean for a person's books and settings (`docs/backup-and-recovery.md`).

**A program file that cannot be replaced** (`tools/dev/drive-locked-update.mjs`):

- **Held by another program.** Tauri's installer asks Windows' Restart Manager which programs hold the program file
  and closes them (by force; a normal install first asks "…is running! Click OK to kill it", naming OpenStage
  Narrate whatever the program is). So a program holding the file never blocks an update: a helper holding it open
  was closed and 0.0.2 installed in about 2 s. A console program is closed with its console: the test's first
  helper shared the test's console, and the test and the shell running it went too. The helper now has its own.
- **A file that cannot be written and no program to close** (as with a virus scanner's lock), made by denying this
  account writing and deleting the file (`icacls`; a read-only file is no test, the installer replaces it).
  Silently, the hook tried for 31.3 to 31.4 s, ended with **exit code 2**, and 0.0.1 stayed. With the denial taken away
  after 5 s instead, the hook's copy went through about 5 s in.
- **Through the pages**, NSIS's own copy fails first, with its standard question: "Error opening file for writing …
  Click Abort to stop the installation, Retry to try again, or Ignore to skip this file". That comes from Tauri's
  template, before our hook, and is not ours to reword without replacing the template. With **Ignore**, the hook
  tries for 30 s and shows its message ("OpenStage Narrate could not be updated: Windows is still using the old
  program file. Restart the computer, then run this installer again. Your books are not affected.") and the
  installer ends with exit code 2. With **Abort** it stops at once (exit code 2). Either way 0.0.1 stays.

**Found and fixed:** after a refused update, **Settings, Apps said 0.0.2** while 0.0.1 was installed: Tauri writes
the entry before the hook runs. The hook now records what Settings showed before installing (`NSIS_HOOK_PREINSTALL`)
and writes it back when it gives up. (A first fix wrote back the old program file's own version, but that file
cannot be read while it cannot be written, so Settings stayed at 0.0.2; built and caught as `v0.0.2-test.4`.)
With the fix (`e10688e`; 0.0.2 built from `v0.0.2-test.5`, `86b1e8b` on the local branch `update-test-0.0.2e`, never
merged; installer SHA-256 `39E6B8FF…29959C9E4`): **18 of 18, three runs in a row**
(`docs/evidence/phase-08-update-locked.json`).

Not covered: the Retry answer (it asks again for as long as the file cannot be written); a real virus scanner's
lock; a standard account and a clean computer (still open above).

### The update tests again, on installers built from tagged `main` (2026-12-06)

**State: verified on the development computer.** Both installers rebuilt by `tools/build-installer.ps1` from release
tags on `main`, at the owner's word, not signed: 0.0.1 from `v0.0.1` (built at `4e4cedc`, now `df866e0`, SHA-256 `D5FA131A…4560FE1`) and
0.0.2 from `v0.0.2` (built at `af61e04`, now `973d9a5`, the version change only, SHA-256 `31C2D139…EEF387`). Windows on the first screen.

- **A first silent run, 17:19, while the owner was recording a course: 23 of 25.** 0.0.1 did not close when asked,
  and Windows' Restart Manager logged it "could not be shut down" when the installer tried; the update still went
  through (33 s) with the book, its takes, the note and the reading place intact, and 0.0.2 closed normally. The
  uninstall then left `openstage-narrate.exe` behind (held), and the remaining runs refused to start. 49 s after the
  Restart Manager message, Elgato's audio control server crashed and restarted itself. Not shown to be the cause.
  The leftover file was deleted and the rest held until the recording was over.
- **After the recording, 18:16 to 18:35:** silent **25 of 25, two runs**; through the pages, "Uninstall before
  installing", **26 of 26, three runs**; "Do not uninstall", **26 of 26, two runs**; a program file that cannot be
  replaced (`drive-locked-update.mjs`), **18 of 18, three runs** (silent give-up 31.7 s; a 5 s denial waited 5.4 s).
  0.0.1 closed when asked every time, and nothing was left installed after any run.

Not shown: why 0.0.1 did not close in the first run. If it happens again, it is to be found before a release.

### The first signed build: 0.0.3 (2026-12-06)

**State: built and signed on the development computer; the signed installer itself not yet installed or tested.**
The owner ran `BUILD SIGNED NARRATE RELEASE.bat` from his desktop. It built the tag `v0.0.3` (commit `313222e`) in
the clean release checkout (`git describe --exact-match --tags HEAD` prints `v0.0.3`; `git status --porcelain` prints
nothing), signed in to Azure, signed and checked every file, signed out, and ended with IT WORKED.

- `OpenStage-Narrate-0.0.3-Setup.exe`: 4,882,040 bytes, SHA-256 `70A06F73CA0F206CF8A5030392BB64C90B66A8B2214B956530B22F4DEC0BFC49`,
  file and product version 0.0.3. Signature valid, signer Jason Wrench (issuer Microsoft ID Verified CS EOC CA 04),
  timestamped by Microsoft's public time stamping authority.
- Unpacked with 7-Zip and checked file by file: `openstage-narrate.exe`, `libmp3lame.dll`, `uninstall.exe` and the
  four installer plug-in DLLs are signed by Jason Wrench and timestamped; the WebView2 bootstrapper is Microsoft's.
  The suite's `check_signatures.py` agrees ("Every program is signed and timestamped as it should be", exit 0). No
  file inside names the user folder or the build checkout.

### The update tests on the signed 0.0.3 (2026-12-07)

**State: verified on the development computer (Windows 11), with the signed setup itself.** The same scripts as above,
the newer setup now `target\release-signed\v0.0.3\OpenStage-Narrate-0.0.3-Setup.exe` (SHA-256 `70A06F73…F4DEC0BFC49`)
and the older one the unsigned 0.0.2 from `v0.0.2` (`31C2D139…EEF387`), windows on the second screen, at the owner's
word (he was away; nothing used a microphone). Each run starts with nothing installed and ends with nothing installed.

| Run | Checks | Result |
|---|---|---|
| 0.0.2 → 0.0.3, silent (`drive-update.mjs`), ×2 | 25 | 25 of 25, both |
| 0.0.2 → 0.0.3 through the installer's pages (`--pages`), ×3 | 26 | 26 of 26, all three |
| The same, "Do not uninstall" (`--pages-keep`), ×2 | 26 | 26 of 26, both |
| 0.0.1 → 0.0.3, silent | 25 | 25 of 25 |
| A program file held or not writable (`drive-locked-update.mjs`), ×3 | 18 | 18 of 18, all three |

Each update run installs the older version, changes a book in it (`narrate-project demo-book`, generated audio),
installs 0.0.3 over it, and checks the program, its encoder, the guides, the shortcuts, Settings, Apps, the saved
settings and the book byte for byte, then uninstalls. The locked runs: a file held by another program is replaced
(0.8 to 0.9 s); writing denied gives up with exit code 2 after 31.3 s, leaving Settings, Apps at 0.0.2, and installs
once the denial is gone; a 5 s denial is waited out (5.2 s); through the pages, Ignore and Abort both end with an error
and say so (33 to 69 s).

Not yet done with the signed installer: what Windows SmartScreen says to a fresh download from the release page.

## 8.02 (part): a long book, timed in the release program

**State: an eight-hour book of generated audio timed in the release program; verified in a test that files made
several at once match files made alone. Not yet: a real eight-hour recording, sustained capture, a 300-page real
manuscript, a typical narrator's computer. The warnings for little free disk are implemented, tested, and checked
through the program on a real (virtual) drive, the booth's with the generated test signal.**

### The book and how it was timed (2026-12-04)

- `narrate-project demo-book FOLDER --hours 8`: opening and closing credits, 16 chapters of 30 minutes (each its own
  take on disk, 48 kHz 24-bit mono), a retail sample, and a manuscript of about 75,000 words (about 300 pages, about
  86 passages a chapter). 8.02 hours, 3.87 GB of takes; made in 50 to 106 s. Generated audio and text; nobody is
  recorded.
- It was kept on drive D: (`D:\Claude\narrate-long-book-8h`), because C: had 38 GB free.
- `tools/dev/time-long-book.mjs` drives the release program (`openstage-narrate.exe`, no development commands) over
  WebView2's DevTools port: the book is opened from the recent list, so it was put first in that list for the runs
  and the owner's list restored afterwards. The program ran with a fresh WebView2 data folder (the page could not
  remember an open booth; no input device was listed), on the second screen. Nothing was played.
- Computer: Intel Core i9-13900K (24 cores, 32 threads), Windows 11 Home 26200, the book on drive D: (an 18 TB drive; its type was not checked). A
  narrator's laptop has far fewer cores: the 4-thread run stands in for one, but was still on this processor.

### What it found

Everything a narrator does while reading and editing is quick on an eight-hour book, and the program's memory stays
small. The slow steps were mastering and making the package, which ran one section and one file at a time. They now
run several at once (`core/src/par.rs`: one thread fewer than the cores, at most 8; `NARRATE_THREADS` sets it).

| Step (eight-hour book) | One at a time | 4 threads | 8 threads |
|---|---|---|---|
| Open the book from the recent list | 0.11 s | | 0.12 s |
| Show a chapter in the reader (about 86 passages) | 0.03 to 0.05 s | | 0.02 to 0.04 s |
| Open the editor on a 30-minute chapter | 0.13 s | | 0.12 s |
| Its whole waveform (1,600 columns), then from the cache | 0.01 s, 0.01 s | | 0.01 s, 0.01 s |
| Scrubbing: 10-second windows at 20 places | median 13 ms, slowest 48 ms | | median 8 ms, slowest 51 ms |
| Open the delivery panel | 0.13 s | | 0.14 s |
| Suggest and use the level, all 19 sections (one at a time by design) | 118 s | 95 s | 94 s |
| **Master every section** | **134 s** | **52 s** | **44 s** |
| **Make the package (encode and check 19 MP3s)** | **468 s** | **139 s** | **83 s** |
| Change one chapter and master it again | 8 s | 8 s | 8 s |
| **Make the package again (one file re-encoded, 18 reused)** | **166 s** | **68 s** | **51 s** |
| Close the book; open it again | not measured (see below) | | 0.11 s; 0.11 s |
| The program's peak memory (Windows' own figure) | 101 MB | 227 MB | 393 MB |

- The level suggestions read each chapter once; the differences between runs come from Windows' file cache (each
  run's book had just been written).
- Making the package again is now mostly the one changed chapter's encoding, which a single thread still does alone,
  and the check of all 19 files, which now runs several at once.
- On disk: takes 3.97 GB, masters 3.97 GB (4.21 GB after the changed chapter's second master), each delivery 0.66 GB
  (every delivery holds every file, so the second added another 0.66 GB): 9.5 GB in all, the same in every run.
- The one-at-a-time run's "close the book" (33.6 s) and "open it again" were not real: the script closed the book
  behind the page, which never redrew, so it waited out its 30 s and then found the old page. The script now uses
  the page's **Close project** button.
- The window stayed responsive to the script throughout, but mastering holds the book while it runs (as before): the
  page cannot change the book until it finishes.

The raw timings: `docs/evidence/phase-08-long-book-1-thread.json`, `-4-threads.json`, `-8-threads.json`.

### The change, and how it was checked

- **Mastering** (`masters::render_all`): each section's master is made and read back on a thread of its own, then
  they are recorded in the outline's order and the project saved once. A failure still records the masters that came
  out whole. A crash during mastering now loses the record of that run's masters (their files stay and are made
  again next time); before, each was recorded as it finished.
- **Encoding** (`delivery::deliver_from`): kept and unchanged files are decided first, one at a time; the rest are
  encoded several at once. Progress is the frames done across all of them; a cancel stops every file being made and
  keeps every file finished before it. LAME sessions start one at a time (it fills shared tables the first time).
- **The check** (`check::check`): each file is measured on a thread of its own; the report keeps the files' order.
- **The page**: progress from several files no longer redraws the panel each time; "Mastered N of M" as each
  finishes.
- **Tests**: `par.rs` (results in the jobs' order even when later jobs finish first); `core/tests/delivery.rs`
  `files_encoded_at_once_are_the_same_as_files_encoded_alone` (every MP3 of a package made at once is byte for byte
  the file made alone); the cancel test now cancels after two files are finished, whichever they are, and checks
  that only finished files are left and the retry keeps them unchanged. `RUN TESTS.bat` passed.

### Little free disk: the warnings (2026-12-05)

A session can be finished with little room because nothing finished is lost when the disk fills (8.03); what was
missing was being told beforehand. Only warnings: nothing is refused.

- **The engine** (`core/src/space.rs`): the free space where the project lives (`GetDiskFreeSpaceExW`, what this user
  may write), 64 MB kept aside for saving and checks, and the rest as recording time: 144 000 bytes a second at
  48 kHz, 24-bit, one channel (about 494 MB an hour; 16-bit takes half). Under 60 minutes the disk is "getting full";
  under 10, "nearly full", with the reminder that a take stops by itself when the disk is full and keeps what was
  recorded. What mastering needs (three bytes a frame, as the masters are written) and the package (the MP3s at
  192 kbps, and room for one more of the largest beside them) is compared with the space free. Unit tests for the
  edges, the words and the sizes, and a real reading of the free space.
- **The book's page**: a warning at the top while less than an hour of recording fits (read when the page is drawn
  from the program: opening, any change).
- **The booth**: while the input is open, the recording time left at the input's rate and the takes' bits, read at
  most once a second and updated in place; said once on the status line when it gets low or lower.
- **The delivery panel**: under its buttons, whether mastering what needs it, and the package, will fit.

Through the release program on the 1.5 GB virtual drive (`tools/dev/drive-full-disk.mjs`, its first part; two runs,
26 of 26 each, together with the full-disk checks of 8.03): no warning with room to spare; with about half an hour
of recording's room, "The disk is getting full: 311 MB free, about 29 minutes of recording"; with about five,
"nearly full ... about 4 minutes" (the drive's own saves take a little); with half of what mastering needs, the panel
said "Mastering what needs it needs about 8.0 MB, and 68 MB is free" before anything was tried; with room again,
neither page said anything.

The booth, with the owner's go-ahead (2026-12-05): a development build on the same drive, the generated 440 Hz test
signal in place of a microphone (the setup lists the inputs; none is opened), `tools/dev/drive-booth-room.mjs`, two
runs of 10 of 10: nothing said with room to spare; filled to about half an hour, "getting full ... about 29 minutes"
in the booth, and said once on the status line when it first got low (one run caught the drive part way through
filling, at 35 minutes: the booth reads the disk every second); filled to a little over three minutes, "nearly full
... about 3 minutes ... A take stops by itself when the disk is full", said once; recording room tone from the test
signal, the time left went down to "about 2 minutes" in place; the take stopped normally; with room again the booth
said nothing. The first run's two failures were the script reading the booth before the drive had finished filling.

## 8.03 (part): recovery when the program is killed, a disk fills, or a project is copied

**State: implemented and verified in a test (the engine, real processes killed) and on the release program on this
computer (killed while mastering and while making the package, a copied project). Not yet: an unplugged microphone
(needs the owner's hardware), the installed program on a clean computer. A disk that really fills is verified in the
engine and through the release program's window, on a real (virtual) drive.**

### What was found and changed (2026-12-04)

Reading the save, mastering and delivery code for what a crash or a full disk would do found four faults, and a full test run a fifth; all fixed:

1. **A save that failed lost later changes after a crash.** `Project::save` counted the new generation before the
   manifest was written. If writing failed (a full disk), the changes made after it went into the journal under a
   generation the saved manifest never reached, so opening after a crash silently dropped them. Now a failed save
   changes nothing, and a half-written temporary manifest is removed.
2. **A change cut off by a full disk could make the journal unreadable.** If only part of a change's line reached the
   journal, the next change was written after it, and opening then stopped at "the journal is damaged". Now the whole
   line is written at once, and if it fails the journal is cut back to where it was and the change is refused.
3. **Mastering recorded nothing until every section was done** (since the change for 8.02), so a crash lost the record
   of every finished master, and their files stayed in `masters/` unrecorded (on an eight-hour book, up to 4 GB).
   Now each master is recorded, in the outline's order, as soon as it and the ones before it are finished, and a file
   that fails to come out whole (an error, not a kill) is removed again. What a kill leaves half made stays in
   `masters/`, unrecorded and never written over (the phase 07 rule; `core/tests/mastering.rs`); clearing it away
   automatically would change that rule, so it is the owner's decision.
4. **A file kept from an interrupted package lost its "copied unchanged" record; moving a finished package failed if a file was briefly held open (now tried again for ten seconds).** It was listed as made again,
   though it was the earlier delivery's file byte for byte. It is now recorded as copied.

5. **Moving the finished package into `exports/delivery` could fail once.** In one full run, right after a kill,
   Windows refused the move ("Access is denied"): something had one of the new files open for a moment, most likely
   the virus scanner. The package then stayed in staging, and its record of finished files had already been removed,
   so making it again would have encoded every file again. Now the move is tried again for up to ten seconds, and the
   record is removed only once the move has worked.

Also: opening a project now reports a missing master or cover, once each.

During this work drive C: filled up (0 MB free) and two test runs failed for that reason alone; the build folders
were deleted at the owner's word and the tests run again from a clean build.

### In the engine: real processes killed (`core/tests/recovery.rs`)

Each test starts a second copy of itself to do the work, kills it without warning (TerminateProcess: no destructors,
no save), then opens the project as the program would. Generated audio: a book of credits, eight chapters of about a
minute and a half and a sample, mastered and delivered once.

| Scenario | Result |
|---|---|
| Killed while changing and saving, 30 times at random moments | Opened every time, with every change reported made (and at most the one in progress); 16 kills left a temporary manifest, removed on opening |
| Killed while mastering every section (2 threads) | Killed after 3 masters were made: all 3 recorded and whole, in order; mastering again made the other 6 under new names, the files the kill left half made kept as they were; the earlier delivery untouched |
| Killed while making the package | Killed with 5 of 11 files finished: none promoted; all 5 kept by the retry, byte for byte and unrewritten; the earlier delivery untouched, before and after |
| Copied after a crash with a change not saved | The copy (lock file and all, in a folder with a space) opened with the change, found its masters and deliveries, and made its package from its own earlier delivery; the original untouched; a master removed from the copy is reported when it is opened |

And in `store.rs`: a save that fails (a folder in the way of the temporary manifest, standing in for a full disk)
leaves the saved manifest as it was and loses no change after a crash; a change the journal cannot take is refused
and leaves the journal as it was.

### On the release program (`tools/dev/drive-recovery.mjs`)

The release build (`openstage-narrate.exe`, no development commands), started and killed by the script, on a two-hour
generated book (`narrate-project demo-book FOLDER --hours 2`, 7 sections), with a fresh WebView2 data folder and the
window on the second screen; the book opened from the recent list each time (put first for the run, the owner's list
restored afterwards). Nothing was played; the booth was not opened. **20 of 20 checks passed** (2026-12-04,
`docs/evidence/phase-08-recovery.json`):

- Killed while mastering, with 1 of 7 masters recorded: the book opened (one change recovered from the journal), the
  recorded master whole; mastering again finished all 7 under new names, and the 6 files the kill left half made were
  kept, not written over (13 files in `masters/`, 7 recorded).
- Killed while making the package, with 3 of 7 files finished: nothing promoted; opened again, the package was made
  and promoted, the 3 finished files kept as they were.
- One chapter changed and mastered again; killed while it was being encoded (6 of 7 files done): the first delivery
  untouched; the retry made only that chapter again and copied the other 6; the first delivery still untouched.
- A change, then killed; the project copied to another folder as the crash left it, opened there from the recent list:
  the change there, its package made from its own earlier deliveries (all 7 files unchanged; marked incomplete only
  because renaming a chapter's title asks for the file-names confirmation again); the original not touched.

The window saves each change at once, so a change left only in the journal could not be produced from the window;
that case is the engine test above.

The first run of the script stopped one check short: on a two-hour book, mastering finished before the script's kill.
The script now kills as soon as the first master is recorded. A later version cleared unrecorded files from
`masters/` when mastering started; the full run caught that this broke the phase 07 rule above, so it was taken out
and the script now checks that those files are kept.

### A disk that really fills (2026-12-04)

A virtual drive of 1.5 GB (`tools/dev/small-disk.ps1`, run once with the owner's approval of the administrator
prompt; it made the drive, waited for the test, then detached and deleted it) held a book like the one above, and
`a_disk_that_really_fills_loses_nothing_finished` in `core/tests/recovery.rs` filled it four times with a file of
zeros, leaving each step only part of the room it needed. The test runs only when `NARRATE_SMALL_DISK` names a folder
on such a drive; in `RUN TESTS.bat` it says so and checks nothing.

Reading the code for what a real full disk would do found five more faults before the test ran; all fixed:

1. **A project with unsaved changes would not open on a full disk.** Opening replays the journal and then saves; the
   save failed and so did opening. Now the project opens, the changes stay in the journal, the opening report says
   they could not be saved yet (`not_saved`, shown in the window's notice), and the next save commits them. A line
   the crash cut off is now taken out of the journal when the project opens, so a change made before that save
   starts a line of its own.
2. **A take left open by a crash was marked "nothing could be recovered" when only its copy could not be written.**
   Recovery copies the take; on a full disk the copy failed and the take was recorded as lost (and its half copy
   left behind). Now the half copy is removed, the take stays open, and recovery is tried again the next time the
   project opens.
3. **Opening failed if the recovered takes could not be recorded.** Now the copies are removed and the takes are
   left for the next opening.
4. **A change saved straight to the manifest stayed made in memory when the save failed** (entering or finishing a
   take). Now the change is undone in memory as well, so what the program shows is what is on disk.
5. **A take ended by a full disk could be reported as holding nothing.** If finishing its file failed, the recorder
   reported 0 frames. Now it reports the frames written, and the file is cut back to its last whole write before the
   header is finished.

What the test showed, the same in three runs:

| Step | When the disk filled | Checked |
| --- | --- | --- |
| Changes | after 121 changes; the next was refused whole | the save failed; the program stopped; the project **opened on the still-full disk** with all 121; the next change refused; with room again, saved, everything there |
| Recording (the generated tone, no microphone) | after 21.7 s | the take ended with the reason "the disk is full"; the file holds every frame reported, the tone unbroken; finishing the take could not be saved, and an opening on the full disk left it open ("tried again"); with room, it was recovered with every frame |
| Mastering, two at a time | after 2 of 8 chapters | the 2 recorded and whole; nothing half made left in `masters/`; mastering again made the other 6; the earlier delivery untouched |
| Making the package | after 3 files | nothing promoted; the earlier delivery untouched; the 3 files kept whole; with room, the package was made and promoted, every chapter new, the earlier delivery still untouched |

With every core mastering at once (the program's default), the first run made none of the 8 before the disk filled:
all of them ran out together. Nothing half made was recorded either way.

Found on the way: on an NTFS drive with no free space at all, cutting a file shorter did not give its space back
(free space stayed at 0); deleting the file did. The test's filler is deleted and made again for that reason.

The test was not run against the old engine (it reads the new `not_saved` field); the faults above come from reading
the code, and each is a step the test now passes.

### A full disk through the window (2026-12-05)

The release program on the same kind of 1.5 GB virtual drive (made with the owner's administrator prompt, removed
again after), with the small demo book (generated audio; the booth never opened, nothing played), driven through its
own buttons by `tools/dev/drive-full-disk.mjs` (`NARRATE_THREADS=2`, the window on the second screen). It refuses a
drive over 4 GB.

Found and changed before the run, by reading the window's code:

1. **A change kept, but shown as failed.** A change that reached the journal when the project could not be saved was
   reported as an error, and the page went on showing the book without it, though the program had made it. Now it is
   shown as made, the status line says it is kept but not saved, and a warning stays on the book's page ("Not saved
   yet: ...") until a save works (`unsaved` in the project's view). The warning also follows an opening that could not
   save, and mastering whose save at the end failed.
2. **"Saved" said over the warning.** A message that follows a change ("Saved the book's details") was said a moment
   after the notice and replaced it. `warn` in `dom.ts` keeps the status line for a quarter of a second, so the message
   the same code says next does not cover it; the first run held it 1.5 s and hid the answer to the next click, so it
   was shortened.
3. **"Close project" on a full disk** reported an error, but had closed the project anyway, while the page still showed
   it. It now closes, and says the last changes are kept and recovered at the next opening.
4. **Mastering that stopped part way** did not tell the page, so the panel did not show the sections that had finished.
   It now does, and the message says the finished ones are kept.

Results, the same in two runs (20 of 20 each; the two runs before them found fault 2's long hold and two mistakes of
the script's own):

| Step | What the window did |
| --- | --- |
| Changes, the disk filled to the last byte | 6 title changes made and kept (the journal lives inside NTFS's own record of the file, so it needs no free space at first), each said as "made and kept, but the project could not be saved"; the warning on the page; the 7th refused, "the change was not made", and not shown; nothing in the saved manifest |
| Close, then open, on the full disk | closed, saying the changes are kept; opened from the recent list with all 6 ("could not be saved yet"); the warning again |
| Room again | the next change saved everything; the journal empty; the warning gone |
| Mastering, room for about 2.5 masters | "Not every section was mastered: ... not enough space on the disk ... The ones that finished are kept"; 3 of 5 shown mastered, each whole, nothing half made left; the save at the end failed, so they were kept in the journal and the warning shown; with room, mastering again made the other 2; the first delivery untouched |
| The package, 568 KB free | "Not made: There is not enough space on the disk"; nothing promoted; the first delivery untouched; with room, made and promoted |

With 16 KB free, the first run's changes all saved: NTFS frees the old manifest as the new one replaces it, so the
script fills the disk completely.

### An unplugged input, with the test signal (2026-12-05)

The engine already ended a take when the device reported an error (`a_lost_device_ends_the_take_and_keeps_its_audio`,
phase 04). Three things were missing, and one older fault turned up:

- **An input that goes quiet without an error was never noticed.** Some Windows drivers stop calling back when a USB
  microphone is unplugged and report nothing; the take stayed "Recording" with nothing coming in. The recorder now
  counts the buffers the device delivers, and the writer thread treats two seconds with none, once the input has
  started, as a lost input (`record.rs`, `STALL`): the take ends with the audio so far and the words "The input
  stopped sending sound: it may have been unplugged, switched off or taken by another program." Devices call back
  every few milliseconds, so two seconds is never an ordinary pause; an input that has not started yet is not counted.
- **An input lost while only listening** left a meter that had stopped. The booth now closes it and the page says so
  once ("... Nothing was being recorded. Open the input again ..."); nothing is added to the book.
- **After a take ended this way** the page now also says to open the input again, since the booth has closed it.
- **The older fault: a WAV with an odd number of audio bytes** (24-bit mono with an odd number of frames, so about
  half of all takes and masters) was finished with its pad byte written but not counted in the RIFF size, so reading
  it gave "its header gives the wrong total size (usually harmless)", a warning in Check files. The writer now counts
  the pad (`wav.rs`, `odd_length_audio_is_padded_and_the_pad_counted`). Files written before keep the warning; their
  audio is whole.

To try it without a microphone, the test signal can be "unplugged" in both ways (`TestSignal::unplug`, and the
development command `dev_booth_unplug`). Tests: `an_input_that_goes_quiet_ends_the_take_and_keeps_its_audio`,
`an_input_lost_while_listening_refuses_the_next_take` (engine), and
`an_unplugged_input_ends_the_take_keeps_it_and_closes_the_input` (the window's Rust: both ways during a take, then
while listening, then opened again). Through the development window, `tools/dev/drive-unplug.mjs` on a fresh
`demo-book`, 24 of 24 on two fresh books (a first run had two failures from a wrong field name in the script):

| Case | What the window did |
|---|---|
| Unplugged with an error, 1.5 s into a take | the take ended at once; "The take ended: The input stopped: ... The audio up to that point is kept. Open the input again ..."; booth "Not listening", no Record button, the setup open; the take interrupted with that reason, 1.61 s, its file complete (no issues, peak −6 dBFS) |
| Unplugged silently, 1.5 s into a take | the same after two seconds, with "The input stopped sending sound ..." |
| Lost while listening | "... Nothing was being recorded. Open the input again ..."; not listening; no take added |
| Opened again | listened and recorded a complete take |
| The book closed and opened again | the five earlier takes, both interrupted takes and the new one as they were; nothing recovered on opening |

What this does not show: a real microphone or interface unplugged (which of the two ways its driver uses, and whether
cpal reports it). That stays with the owner (`TESTING-TODO.md`, phase 04).

### Not yet checked

- **A real microphone unplugged** (also 4.05): the owner's interface and USB microphone. The program's side is checked
  with the test signal, both ways (above).
- Copying a project **while it is open** (not tried): the `.lock` file is held without sharing, so Windows is expected
  to refuse to copy it and a copy in Explorer to stop there. Close the project first.

## 8.05 (part): accessibility, the parts a script can measure

**State: every screen checked by script on a development build: all but the booth on 2026-12-05, the booth on
2026-12-06 with the owner's go-ahead and the generated test signal. The suite's checker, the keyboard, text at 200% and
400%, and the focus after closing a panel; four faults fixed. Not yet: everything only a person can judge: NVDA, a
keyboard-only session, Windows high contrast and text size.**

`tools/dev/drive-a11y.mjs` starts a development build on the demo book (generated audio; nothing played, no input
opened) and goes through nine screens: the file checker before and after a check, the book's start screen, the book,
its details, the editor, proof-listening, mastering and delivery, and the import preview of a revised manuscript. On
each:

1. **The suite's checker** (`openstage-a11y` 0.1.0, A11Y-1 revision 1.0, built from openstage-core at `a11y-v0.1.0`)
   on a standalone copy of the page: **0 failures on every screen**; the one item to review on each is the inactive
   tab's `tabindex="-1"` (the ARIA tabs pattern: arrow keys move between the tabs, as in phases 02 to 07).
2. **The keyboard**: Tab from the top goes round every control and comes back to the first (no trap; 7 to 81 stops);
   every control it reaches shows a focus ring (an outline or the focus shadow); no visible control that can be used
   is left out (the contents of a folded `details` and the unchosen radio buttons of a group are rightly skipped).
3. **Text scaling**: the page laid out as a 1200-pixel window at 200% and 400% (600 and 300 pixels to the page):
   nothing wider than the window, no words cut off.
4. **Focus after closing** the book details, the editor, proof-listening and delivery by the keyboard: back on the
   button that opened it each time.

Found and fixed:

- **At 400%, the navy bar ran past the window** (the program's name, both tabs, "Add files..." and "Add a folder..."
  on one line 208 pixels too wide). On a narrow window it now wraps onto as many lines as it needs (and is not
  pinned, as before).
- **A long folder path in the recent projects list** could not break, so at 400% the start screen was wider than the
  window. Long words and paths now break where they must (`overflow-wrap: break-word` on the page).
- **The checker's verdict stayed on the status line over the book** after changing tabs ("Not ready: some checks
  failed..." under the book's page). The status line is cleared when the tab changes.

The script's own first runs counted folded and unchosen controls as missed, treated text hidden for the eye on
purpose (read by screen readers) as cut off, and once walked the checker's results while they were still being
drawn; each was corrected and the run repeated. Results: 59 of 59, three runs in a row
(`docs/evidence/phase-08-a11y.json`; at 200%: `phase-08-a11y-book-200.png`, `-deliver-200.png`, `-checker-200.png`).

### The booth (2026-12-06)

With the owner's go-ahead, `drive-a11y.mjs --booth` opens the booth on the demo book, puts it on the generated test
signal (`dev_booth_test_signal`; opening the booth lists the inputs, and no microphone is opened or recorded) and
checks that it says "Listening, not recording." before the same four checks. The booth: **0 failures** from the
suite's checker (the one item to review is the inactive tab, as on every screen); Tab round 38 stops and back, each
with a focus ring, none left out; at 200% and 400% nothing wider than the window and no words cut off
(`docs/evidence/phase-08-a11y-booth-200.png`). Closed and opened again by the keyboard, the focus is back on "Open the
recording booth".

Found and fixed on the way, in the file checker:

- **Drawing the results again lost the keyboard's place.** The checker draws its page again when the window comes
  back into focus (a file may have changed, checklist 2.04) and when the session changes, and the redraw dropped the
  focus to the top of the page: someone working through the results by keyboard who switched to another window and
  back started again from the top. The Book tab already kept the focus across a redraw; the checker now does the
  same, and its last unnamed buttons (clear the list, mark the rest as sections, check again, save the report, play
  from the start) have keys so the focus can find them again. A new check puts the focus on "Hide the checks for
  t-17.wav", brings the window back and finds the focus still there; on the build before the fix it fell to the page.

The first booth runs also showed why the walk had once failed on the checker's results: that redraw cleared the marks
the script put on each control as it went, so the first never came back. The walk now knows a control by its key, id
or words (and its order among controls with the same words), which survive a redraw; it lists its stops when it
fails. Results: **68 of 68, three runs in a row**, and again on the final build (`docs/evidence/phase-08-a11y.json`), the stop counts on every other
screen as before.

### Not yet checked

- **For a person** (`TESTING-TODO.md`, phase 08): a whole session with NVDA and the keyboard alone, from opening a
  book to the package; Windows' own text size at 200% and high contrast; the status during recording and export as
  heard, not only as written.

## 2026-12-08: the package panel warns when the book's signoff does not stand

Found while making the user guide: the panel said "Ready: nothing stops the package, and everything is confirmed",
and the package was then made incomplete, because the book's approval no longer stood (the package's check settles
the spoken headings and the sound only on a standing approval of the book). Fixed: `proof::book_approval` is the one
rule, used by the package's check and by the asset list, which now carries `book_signoff` (why not, in words) and is
not `ready()` without it. The panel says the package will be marked incomplete and why: not signed off, signed off as
needing work, or the signoff no longer stands (with what changed), and where to approve the book.

- Tests: `core/tests/assets.rs` (all three reasons; approval makes it ready; an edit after it does not),
  `app/src/deliverview.test.ts` (the words). Engine, window Rust, 42 TypeScript tests and the type check pass.
- `tools/dev/drive-deliver.mjs` on a demo book (generated audio, output silenced, booth never opened): a new check
  that the panel warns before the book is approved; **26 of 26 pass**. Looked at in the development build after a
  "needs work" signoff: the warning is the panel's first line.
- `RUN TESTS.bat` could not start from the session's shell (its PATH too long for `cmd`); its four steps were run
  directly instead.

## 2026-12-09: the book's copyright line (owner's request)

Book details has an optional **Copyright** field, written as it is said ("Copyright 2026 by A. Writer"). The
suggested closing credits say it just before "The end."; the opening credits are unchanged. It is kept in the manifest
as `copyright`, which raises the schema to 6 (a schema-5 program would drop it when saving; 0.0.4 refuses a project
saved by this version rather than lose it). A change journalled before the field existed still reads. Changing the
line makes the credits confirmation out of date (they are listened to again); while it is empty, confirmations made
before stand, and the cover's is never touched. The delivery manifest carries it when there is one.

- Tests: `core/tests/assets.rs` (kept and trimmed, credits heard again, cover not, reopened at schema 6; an old
  `set_details` change reads), `app/src/bookview.test.ts` (the closing credits with and without it). Engine and
  prototypes, window Rust, the TypeScript tests and the type check pass.
- Driven in a development build on the second screen (benchmark manuscript, no audio device): the field and its
  hint, saved to `project.json` at schema 6, shown again on reopening Book details, and said in the Closing Credits'
  suggested words. Looked at in screenshots.
- Not done: the user guide made with OpenExplainer (7 December) describes 0.0.4 and does not mention the field.

## 2026-12-21: sustained takes, and the long book timed again after phase 07b (8.02)

**State: verified in a test with generated audio; no microphone was opened. Not yet: a sustained take from a real
microphone, a real eight-hour book, a typical narrator's computer.**

### Sustained takes

`core/examples/sustained_take.rs` records into a book project with the program's own recorder, from a generated input
whose samples never repeat, so any sample lost, repeated or moved is found; it then reads every sample back.

| Take (24-bit, one channel) | Length | Samples wrong or lost | Writer most behind | Marking a passage, slowest |
|---|---|---|---|---|
| 48 kHz, in real time | 1 hour | 0 | 3.8 s | 3.0 s |
| 96 kHz, in real time, beside it | 1 hour | 0 | 3.9 s | 2.9 s |
| 48 kHz, as fast as the disk takes it | 8.29 hours (4 GB) | 0 | (fed ahead) | 9 ms |
| 192 kHz, the same | 2.07 hours (4 GB) | 0 | (fed ahead) | 18 ms |

- The hour ran while the computer built programs, made books and kits, and mastered. The writer once fell almost four
  seconds behind, most likely waiting for the busy disk; the recorder holds ten. Marking a passage once took three
  seconds; its place in the take is read before that wait.
- Raw figures: `docs/evidence/phase-08-sustained-takes.json`.

**A take that reaches 4 GB, the most a WAV file can hold** (8.3 hours at 48 kHz, 2.1 at 192), now ends well:

- It is filled to the limit; before, the last buffer was dropped. The narrator is told the take reached 4 GB, that
  everything is kept, and to start another; before, "writing the take failed".
- The largest 24-bit take was one byte too long for its header once its pad byte was counted (and a recovered copy's
  size would have wrapped to 0). The limit now counts the pad.
- The booth warns in a take's last ten minutes (`space::room_in_take`), where it warns of a full disk. Tested in the
  engine; not yet seen in the window.
- Tests: `a_file_at_its_limit_is_filled_and_complete`, `a_take_near_the_most_a_file_can_hold`.

### The long book again

The release program on a new eight-hour generated book, now with approved room tone (`time-long-book.mjs`, which starts
the program itself). The same computer as on 4 December, with the real-time hour above still recording beside it.

| Step | 4 December | Now |
|---|---|---|
| Open the book; open the editor on a 30-minute chapter | 0.12 s; 0.12 s | 0.12 s; 0.11 s |
| Scrubbing the waveform; the spectrogram (slowest) | 51 ms; none yet | 29 ms; 33 ms |
| Find clicks, plosives, breaths in a 30-minute chapter | none yet | 4.5 s, 2.8 s, 5.6 s |
| Suggest issues to listen to in it | none yet | 12.9 s |
| Suggest and use the level, 19 sections | 94 s | 107 s |
| Master every section | 44 s | 44 s |
| The same with every stage on | none yet | 61 s |
| Make the package; again after one change | 83 s; 51 s | 98 s; 57 s |
| Master the one changed chapter | 8 s | 16 s |
| Peak memory | 393 MB | 405 MB |

- The program went on answering during every search (longest wait 156 ms).
- The slower steps were not looked into: the hour's recording ran beside them, and each was timed once.
- Mastering with another preset keeps the first masters, so the book grew to 13.5 GB from 4.0 GB of takes.
- The click search took 21 s and the scan 30 s before the search ran on several cores; the timing also led to two
  faults in the click finder (`docs/phase-07b-evidence.md`, the same date).
- Raw figures: `docs/evidence/phase-08-long-book-dec21.json`.

Checks: the engine and prototype tests, the window's Rust and TypeScript tests and the type check pass;
`drive-clicks.mjs` 28 of 28. The limit on suggestions was then made (the same
notes). **Next unblocked task:** none left in 8.02 without the owner.

## 2026-12-23: 0.0.5 prepared (8.06, 8.07)

**State: verified in a test on Windows 11 with generated audio. Not tagged, no installer built, not signed, not
published.** An installer is built only from a tagged commit, so its tests wait for the tag.

- The version is 0.0.5 in every file that carries it. The user guide and README follow it, and
  `docs/release-notes-0.0.5.md` is the draft of the release notes, with what must be filled in marked.
- On the 0.0.5 working tree: engine and prototypes 228 passed, 0 failed (3 timing tests ignored as always); window Rust
  11; the page's tests and the type check pass. `npx tauri build --no-bundle` builds.
- GitHub's Windows and Mac runs both passed on `cd73b44`, the commit before this work. The two Mac runs before it are
  shown as failed because GitHub had no Mac to give them; no test ran in them.
- **A book from 0.0.4** (`tools/dev/drive-old-book.mjs`, new; 12 of 12): made by 0.0.4's own code and mastered in the
  0.0.4 program, then opened in the 0.0.5 release program. Its format goes from 5 to 10. Nothing in it was lost, its
  masters are still current, and every take, master and manuscript is byte for byte as it was. 0.0.4 then refuses the
  book in words and leaves it alone. Raw results: `docs/evidence/phase-08-old-book-005.json`.
  - The first run failed on one stored peak whose last digit had moved (4e-15 dB): reading a decimal back can do that
    (`serde_json` without `float_roundtrip`), and nothing compares those values. The script now allows it.
- **Accessibility** (`drive-a11y.mjs`, without the booth; 61 of 61). The delivery panel is now measured with a failing
  cover on it, so **Leave the cover out** is covered.
- **Not done:** the installer and the update from 0.0.4. `drive-update.mjs` refuses to run while Narrate is installed,
  and the owner has 0.0.4 installed on this computer. The booth's accessibility run needs the owner's go-ahead.

### Later the same day: the installer, and the update from 0.0.4

**State: verified in a test on Windows 11, with the unsigned installer built from the local tag `v0.0.5` (`85fe7d7`),
SHA-256 `A2B89B17…329940E`, over the published signed 0.0.4. The tag is not pushed.**

| 0.0.4 to 0.0.5 (`drive-update.mjs`) | Checks |
|---|---|
| Silent, program closed | 25 of 25 |
| Silent, program open and idle | 26 of 27 |
| Silent, program open and mastering a one-hour book | 26 of 26 |
| Through the installer's pages | 26 of 26 |
| Through the pages, keeping the old version in place | 25 of 26 |

- **Every update worked**: the program, its version, its entry in Settings, its shortcuts and settings, and the 0.0.4
  book with every take unchanged. Both failures are the uninstall at the end of the run.
- **Found: the uninstaller can leave the program file behind.** `openstage-narrate.exe` stayed alone in its folder,
  while the shortcuts and the Settings entry were gone. It happened twice in the runs with 0.0.5's uninstaller, and the
  first uninstall of 0.0.4 that day also left the folder. The uninstaller (Tauri's) tries once to delete the file, and a
  file in use at that moment stays. What held it was not seen; a virus scanner is likely. Books and settings are not
  touched. Installing again works. Fixed after these runs: the uninstaller now tries again for up to 30 seconds
  (`installer-hooks.nsh`), tested by `drive-locked-uninstall.mjs` (new).
- `drive-update.mjs` now allows a newer book format, with the comparison `drive-old-book.mjs` uses (`same-book.mjs`).
- The runs were made in the owner's own Terminal, not in Claude's shell: the desktop app keeps a private copy of the
  registry and of new program folders, which hides an installed copy. The owner's 0.0.4 was taken off with their
  go-ahead and put back; its files, entry, shortcuts and settings match what was recorded before.
- `target/lame/libmp3lame.dll` was from before `5f61fac` and was built again first; the delivery and MP3 tests pass
  with it. `build-installer.ps1` builds it only when it is missing.
- Raw results: `docs/evidence/phase-08-update-005.json`.

### And again with the uninstaller fixed

**State: verified in a test on Windows 11, with the unsigned installer built from the local tag `v0.0.5`, moved to
`df6a3a9` (never pushed), SHA-256 `38349E14…87A1944`.**

- **The uninstall with its file held** (`drive-locked-uninstall.mjs`: deleting is denied, so there is no program to
  close). 0.0.4: 4 of 7, the program file left behind, so the test shows the fault. 0.0.5: 7 of 7. Denied for 5 s,
  everything goes after 8.0 s. Denied throughout, it gives up after 35.2 s with only that file left, and installing
  again and uninstalling then removes it.
- **The five updates from 0.0.4 again:** 25 of 25, 27 of 27, 26 of 26, 26 of 26 and 26 of 26, every uninstall clean.
- Not seen: the message the uninstaller shows when it gives up while run through its pages.
- The owner's 0.0.4 was put back, and matches what was recorded before.
- Raw results: `docs/evidence/phase-08-update-005-fixed.json`.

**Next, each on the owner's word:** push `main` and the tag; sign; fill in the release notes; publish.
