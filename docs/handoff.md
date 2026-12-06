# Handoff: what still needs to be completed (2026-12-06)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says what is left and in what order, so a fresh
session can resume. What was done, and how it was checked, is in `docs/phase-NN-evidence.md`; checks only a person can
do are in `TESTING-TODO.md`. The last work commit is the booth's accessibility checks (2026-12-06; see "Last verified
task"); the tree is clean and `RUN TESTS.bat` passed before it.

## Where it stands, in one paragraph

Phases 00 to 07 are built and tested in code: the ACX checker, book projects and manuscript import, the recording
booth, the editor, proofing and pickups, mastering and ACX delivery. Every test so far used generated audio, so every
gate from phase 04 on stays open until real hardware and a person listening have been used. Phase 08 (Windows pilot and
release) is about half done in code: the installer, version updates (with the program closed, open and idle, and open
and mastering), a long book timed and made faster, recovery after kills, full disks and an unplugged input with the
test signal, accessibility by script on every screen (the booth included), and the two guides that ship beside the program.
Phases 09 to 11 have not started. Nothing has been pushed (there is no remote) and nothing has been signed.

## 1. Code work that can be done now

In this order. Each needs `RUN TESTS.bat` before its commit, and window changes need a build and a look.

1. **Half-made masters** left in `masters/` when mastering is stopped part way (a kill, an update over the open
   program): today they stay, never written over, as phase 07 decided. **The owner decides** whether the program
   clears them away; if yes, build it then.
2. **The installer: an update across a change to the project format**, when there is one (there has been none).
   The update through the installer's pages and a program file that cannot be replaced were checked on 2026-12-06
   (`docs/phase-08-evidence.md`, 8.06).
3. **Before a release (8.07):** a release tag, built from a clean tagged commit by `tools/build-installer.ps1`, with
   the tested versions, the hardware, the fixture results and the known limits recorded. Signing waits for the
   owner's decision on a certificate. Any open data-loss or incorrect-export issue must be fixed before it.
4. **Possible follow-ups the owner has not asked for:** suggesting every level at once (95 s now, one section at a
   time), and checking each file as soon as it is encoded. Ask before starting either.

## 2. The owner's checks (need a person or real hardware, not code)

From `TESTING-TODO.md`, grouped by what each unblocks.

- **Phase 07 gate:** look at the Deliver panel by keyboard and NVDA; listen to the Delivery preset on a real voice,
  stage by stage; judge the working values (the limiter 1 dB under −3 dBFS; more than 6 dB of limiting flagged); a
  real voice round trip (`NARRATE_REAL_TAKE`, 7.10); read ACX's cover page and confirm the cover rules in
  `core/profiles/acx.json` (then raise the profile's version); a proof-listener approving a two-chapter package that
  then passes ACX's own upload checks. When these pass, tick 7.01 to 7.10.
- **8.01, the pilot:** two narrators (a first-time author-narrator and a working narrator) make the same two-chapter
  package on different microphone paths.
- **8.02, long recordings:** sustained capture from a real microphone, and low free space during a real session.
- **8.03:** a real microphone unplugged mid-take (the test signal case passes).
- **8.04, calibration:** pilot MP3s through ACX Audio Lab, differences documented by rule; an end-to-end proof-listen.
- **8.05, accessibility:** a whole session with NVDA and the keyboard alone; Windows text size at 200% and high
  contrast on every screen, the booth included; whether the spoken status while recording and packaging is right.
- **8.06, the installer:** install by hand with the keyboard and NVDA; a clean computer or Windows Sandbox, a standard
  account, offline (`docs/clean-install-test.md`); Windows 10 if one is available (does WebView2 arrive?); decide on a
  code-signing certificate. Read the two guides as a narrator would (`docs/backup-and-recovery.md`,
  `docs/acx-upload.md`).
- **The 2026-12-03 features** in the real program on the owner's book: pacing, the steps panel, the credits. That
  book still needs take t-33 discarded, room tone, author and narrator, the credits added and recorded, and the
  revision locked.
- **Older open gates:** 0.02 to 0.04, 0.07, 0.08 (the XLR interface and a 48 kHz device; the benchmark comparison;
  test data); 2.05 to 2.07 (Audio Lab comparison, a clean offline install, shipping the checker preview, which needs
  the owner's go-ahead); 4.01, 4.03, 4.05, 4.07 (USB microphone and interface, monitoring latency, room tone on a real
  room, a pedal); 5.04, 5.09 (joins and punch and roll heard on a real reading; the timed comparison tasks).

## 3. Later phases (not started)

1. **Phase 09, optional offline speech alignment:** suggestions into the pickup queue, never replacing the listener's
   decision. Whether it builds on the shared core's speech engine (C5) or its own whisper.cpp is the owner's decision
   (section 5).
2. **Phase 10, other retailers:** each verified against its own intake before it is offered. ACX stays the only tested
   destination until then.
3. **Phase 11, macOS:** `docs/macos-port.md` lists what the code needs. The clean close on quit (item 9) is done on
   Windows and needs checking with Cmd+Q on a Mac. The most important open item is the book lock (item 4); the
   largest is a way to drive the Mac window for automated tests. Decision D3 (the encoder) needs the owner again for
   Apple's signing.

## 4. Housekeeping on this computer

- **Test books on D:** `D:\Claude\narrate-recovery-2h` and `D:\Claude\narrate-recovery-2h copy` (about 3 GB
  together) can be deleted, with the owner's word. `D:\Claude\narrate-long-book-8h` is the owner's remade eight-hour
  book for 8.02; keep it.
- **Installers in `app\src-tauri\target\release\bundle\nsis\`:** the 0.0.1 one is from `v0.0.1-test.6` (`44195ea`,
  the same code as `main`). The 0.0.2 one is a test build from a side branch: **never give it to anyone.** Rebuild from
  a tagged `main` before the owner installs by hand.
- **Local test branches and tags, never merged or pushed:** branches `update-test-0.0.2`, `update-test-0.0.2b`,
  `update-test-0.0.2c`, `update-test-0.0.2d`, `update-test-0.0.2e` (version 0.0.2 for the update tests only); tags
  `v0.0.1-test.1` to `v0.0.1-test.6` and `v0.0.2-test.1` to `v0.0.2-test.5`. They can be deleted once the update tests are no longer needed; nothing depends
  on them. The test installers they made are in the session's temporary folder and may be gone.
- **PATH:** the owner's PATH is longer than the command shell allows. Builds and tests run with a short PATH for the
  process: `$env:PATH = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" +
  [Environment]::GetEnvironmentVariable("PATH","Machine")`, then `"" | & ".\RUN TESTS.bat"` from PowerShell.

## 5. What the shared core means for Narrate

`openstage-core` (`C:\Dev\openstage-core`) holds the formats, packages and test sets more than one OpenStage tool uses.
Narrate has no section there and no open requests to it.

- **Accessibility (phase 08):** report with A11Y-1's rule ids and status words; the checker `openstage-a11y` is
  already used here.
- **Speech alignment (phase 09):** models live in `%ProgramData%\Voice Models`, runtimes ship inside the app's own
  installer, nothing is found on `PATH`; the core plans C5 (one shared speech engine) and C8 (one local AI runtime; a
  model only suggests, a person decides).
- **Shared changes** are made in the core first, with a new revision. `openstage-ui.css` comes from
  `openstage-author`, not the core.

## 6. Rules to keep (from `CLAUDE.md` and the owner)

- **Microphone and camera:** ask the owner before anything that uses or lists them, including drive scripts that
  open the booth. Tests use the generated test signal only.
- **Windows:** program windows Claude starts go on the owner's second screen unless it is a live demo. Start
  installers from PowerShell or Node, never Git Bash (it turns `/S` into a path).
- **Private material:** the owner's narration in `fixtures/private/` is never committed or pushed; evidence files
  carry no personal paths.
- **Commits:** check the identity before and after each commit; no attribution lines; look at the full staged list.
  Nothing is pushed.
- **Releases:** commit and tag first, then build; never sign a build whose commit is not tagged.
- **Progress records:** keep implemented, tested, verified on hardware and verified with a retailer apart. Never claim
  hardware or listening that did not happen.
- **Downloads:** ask the owner first.

## Last verified task

2026-12-06: the installer's remaining checks that need no person (8.06). An update through the installer's pages,
both answers to "Already Installed" (26 of 26, three and two runs), and a program file that cannot be replaced (held
by another program: the installer closes it; not writable: exit code 2 after 30 s, the old program stays). Fixed:
Settings, Apps showed the new version after a refused update (`e10688e`; 18 of 18, three runs). Before that, the
booth's accessibility checks (8.05, `dabd56a`). **Next unblocked task:** before a release (8.07, section 1 item 3),
once the owner decides on the release and signing; the half-made masters wait for the owner's decision.
