# Handoff: what still needs to be completed (2026-12-07)

OpenStage Narrate follows `ROADMAP.md` (phases 00 to 11). This memo says what is left and in what order, so a fresh
session can resume. What was done, and how it was checked, is in `docs/phase-NN-evidence.md`; checks only a person can
do are in `TESTING-TODO.md`. The last work commit is the booth's accessibility checks (2026-12-06; see "Last verified
task"); the tree is clean and `RUN TESTS.bat` passed before it.

## 2026-12-23: 0.0.5 is prepared, not tagged

Version, user guide, README and draft release notes (`docs/release-notes-0.0.5.md`) are done and every automated check
passes (`docs/phase-08-evidence.md`, the same date). What is left, in order, each on the owner's word: tag `v0.0.5`;
build the installer from it and test the update from 0.0.4 (the owner's installed 0.0.4 is in the way of
`drive-update.mjs`); push the tag, which makes GitHub sign the Mac build and add it to a draft release; the owner signs
the Windows setup with the .bat; fill in the notes; publish; update the Hub catalog. A short chapter recorded by the
owner in the booth is best done before publishing.

## 2026-12-07: done today, and what waits on the owner

Done:
- Update tests on the signed 0.0.3: 11 runs (over 0.0.2 and 0.0.1, silent and through the pages, held and unwritable files), every check passing, nothing left installed (`docs/phase-08-evidence.md`). Nothing broken, so nothing to fix.
- 0.0.3 published as the Latest release, with the signed setup and its `.sha256.txt`; the tag `v0.0.3` (re-annotated, never pushed before, same commit `313222e`) pushed; the downloaded asset matches the SHA-256 and its signature is valid.
- `docs/user-guide.md` and `docs/quick-start.md`, linked from the README.
- The video course: 8 videos in 3 parts, planned in `C:\Dev\Training Videos\OpenStage Narrate`, rehearsed, recorded into `C:\Dev\OpenStage_Studio\renders\nar-*`, joined with the OpenStage intro and outro in `Final videos`, with thumbnails and YouTube descriptions. Nothing approved, exported or uploaded.
- Local only, never pushed: the demo build (`C:\Dev\openstage-narrate-demo`, branch `studio-demo-hook`, `6b81cca`) and Studio's program entry (`hook-frames`, `68ee021`).

Waits on the owner:
- Review the 8 videos in Studio's Review page, and decide the 23 flags (all the shared demo folder `C:\Users\Public\Documents\Narrate demo`); listen to video 7 near its start for the word "minus" (the course's `HANDOFF.md`).
- The Hub catalog (needs the hub key's password): 1. double-click `C:\Dev\OpenStage-Hub\Update OpenStage Catalog.bat`; 2. check that its table lists OpenStage Narrate 0.0.3 as stable, from `OpenStage-Narrate-0.0.3-Setup.exe`, signed by Jason Wrench (Narrate's entry is already in `brands/openstage/apps.json`, nothing to change there); 3. type the hub key's password when asked; 4. let it sign, check and upload; 5. open OpenStage Hub and see Narrate's row offer Install 0.0.3.
- SmartScreen on a fresh download: download the setup from the release page in a browser, run it, and note whether Windows warns.
- Wording in the program: fixed on main after 0.0.3, in the next release. The start page now says the book gets its own folder inside the one picked; "About this build" no longer says checker preview; a **Guides** button in the navy bar opens the quick start, the user guide and the two other guides, which now all ship with the program.

## Where it stands, in one paragraph

Phases 00 to 07 are built and tested in code: the ACX checker, book projects and manuscript import, the recording
booth, the editor, proofing and pickups, mastering and ACX delivery. Every test so far used generated audio, so every
gate from phase 04 on stays open until real hardware and a person listening have been used. Phase 08 (Windows pilot and
release) is about half done in code: the installer, version updates (with the program closed, open and idle, and open
and mastering), a long book timed and made faster, recovery after kills, full disks and an unplugged input with the
test signal, accessibility by script on every screen (the booth included), and the two guides that ship beside the program.
Phases 09 to 11 have not started. `main` is on GitHub, public, at https://github.com/jasonswrench-beep/OpenStage_Narrate
(first pushed 2026-12-06). **0.0.3, signed, is published as the Latest release** (2026-12-07); its tag `v0.0.3` is
the only tag pushed. A user guide and a quick start are in `docs/`.

## 1. Code work that can be done now

In this order. Each needs `RUN TESTS.bat` before its commit, and window changes need a build and a look.

1. **The installer: an update across a change to the project format**, when there is one (there has been none).
   The update through the installer's pages and a program file that cannot be replaced were checked on 2026-12-06
   (`docs/phase-08-evidence.md`, 8.06).
2. **Before a release (8.07):** a release tag, built from a clean tagged commit by `tools/build-installer.ps1`, with
   the tested versions, the hardware, the fixture results and the known limits recorded. Any open data-loss or
   incorrect-export issue must be fixed before it. **Signing** uses the suite's Azure Artifact Signing account (the
   `OPENSTAGE_SIGN_*` settings and `OPENSTAGE_SIGN_TOOLS`, as for the owner's other programs). The owner builds a
   signed release by double-clicking `BUILD SIGNED NARRATE RELEASE.bat` on his desktop (the master copy is in
   `.local\`, never committed, since it names his Azure directory). It builds the newest `v*.*.*` tag in a clean checkout
   of its own (`C:\Dev\OpenStage Narrate-release-build`), signs in to Azure in the browser, signs the program, the MP3
   encoder DLL, the uninstaller and the setup (timestamped), checks every signature, signs out, and keeps the setup in
   `target\release-signed\v<version>\`. Narrate has no update key, so it asks no password. Tested on 2026-12-06 with
   `NARRATE_RELEASE_CHECK_ONLY=1` (every check, stopping before the sign-in): passes on `v0.0.2`, refuses a dirty
   checkout. **Signed 0.0.3 built on 2026-12-06** by the owner with the .bat: `target\release-signed\v0.0.3\`, SHA-256
   `70A06F73…F4DEC0BFC49`, every file inside signed and timestamped (`docs/phase-08-evidence.md`, 8.06). **Update-tested as signed on
   2026-12-07** (eleven runs, every check passing) and **published on 2026-12-07** as the Latest release,
   https://github.com/jasonswrench-beep/OpenStage_Narrate/releases/tag/v0.0.3, with its `.sha256.txt`; the asset
   downloaded back matches the SHA-256 and its signature is valid. **`v0.0.3`** (`313222e`, on the branch `release/0.0.3`,
   merged into `main` by `709162a`; the tag is pushed), version 0.0.3 with the security review's fix (`9181097`: a
   project's manifest cannot reach files outside its folder), the LAME DLL built from relative file names (`5f61fac`)
   and the engine reporting 0.0.3 in reports and delivery manifests (`313222e`, the same change as `5ca0abd` on
   `main`). By the owner's decision it leaves out the macOS work (`086d478`), which goes in a later version. The tests
   passed in a clean checkout of it and the .bat's checks pass on it. `v0.0.1` and `v0.0.2` lack that fix and are not to be released. GitHub's
   test run is green from `9801fa4` (it now builds the MP3 encoder DLL first).
3. **Possible follow-ups the owner has not asked for:** suggesting every level at once (95 s now, one section at a
   time), and checking each file as soon as it is encoded. Ask before starting either.

## 2. The owner's checks (need a person or real hardware, not code)

From `TESTING-TODO.md`, grouped by what each unblocks.

- **Phase 07 gate:** look at the Deliver panel by keyboard and NVDA; listen to the Delivery preset on a real voice,
  stage by stage; judge the working values (the limiter 1 dB under −3 dBFS; more than 6 dB of limiting flagged); a
  real voice round trip (`NARRATE_REAL_TAKE`, 7.10); a proof-listener approving a two-chapter package that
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
3. **Phase 11, macOS: started 2026-12-06 at the owner's word**, ahead of phases 09 and 10, once he had put the Apple
   signing secrets in the GitHub repository (`APPLE_ID`, `APPLE_PASSWORD`, `APPLE_CERTIFICATE`,
   `APPLE_CERTIFICATE_PASSWORD`). The code fixes of `docs/macos-port.md` (items 1 to 8 and 10), the Mac encoder
   (`tools/build-lame-dylib.sh`), the bundle settings and `.github/workflows/macos.yml` are **implemented, not
   verified**: nothing has run on a Mac; the engine compiles for one. "Status" in `docs/macos-port.md` says what is
   left. Next: push, so GitHub's macOS run builds and tests it (the owner's word first: pushing publishes); then a
   new version and tag for the first signed Mac build (`v0.0.3` predates the Mac work); decision D3 for macOS;
   a way to drive the Mac window; real hardware (11.01).

## 4. Housekeeping on this computer

- **Test books on D:** `D:\Claude\narrate-recovery-2h` and its copy (the generated test book, about 5.4 GB) were
  moved to the Recycle Bin on 2026-12-06 at the owner's word. `D:\Claude\narrate-long-book-8h` is the owner's remade
  eight-hour book for 8.02; keep it.
- **Installers in `app\src-tauri\target\release\bundle\nsis\`:** both rebuilt on 2026-12-06 from tagged `main`
  by `tools/build-installer.ps1`, at the owner's word, with release tags (local, not pushed, **not signed**):
  0.0.1 from `v0.0.1` (built at `4e4cedc`, now `df866e0`), SHA-256
  `D5FA131AFB6DAE1F98F6B9DB9ABE82ACB85F08A505B1B258162CAA4164560FE1`; 0.0.2 from `v0.0.2` (built at `af61e04`, now
  `973d9a5`, the version change only), SHA-256
  `31C2D139374A91E129C60CEA8535430E379AF8D9D508F52B2D84AF1AA5EEF387`. `main` is version 0.0.2 from then on. The
  update tests on these two builds passed after the owner's recording (all 10 runs; `docs/phase-08-evidence.md`,
  8.06). A first run during the recording failed when 0.0.1 did not close (cause not shown); if that happens again,
  find out why before a release. The rest of 8.07 (the record of tested versions, hardware,
  fixture results and known limits, and signing) still waits for the owner.
- **History rewritten before the first push (2026-12-06, at the owner's word):** three evidence files
  (`docs/evidence/phase-08-update-locked.json`, `-pages.json`, `-pages-keep.json`) held the owner's Windows user
  folder. Every commit from `4a49b13` on was rewritten with `C:\Users\<user>` in its place and nothing else changed;
  the unpushed tags moved with them (`v0.0.1` from `4e4cedc` to `df866e0`, `v0.0.2` from `af61e04` to `973d9a5`).
  The two unsigned installers above were built before the rewrite, from trees identical but for those files. Commit
  IDs from `4a49b13` on quoted in older notes are the old ones. The history before the rewrite is kept in
  `C:\Dev\OpenStage-Narrate-before-path-rewrite.bundle`.
- **Local test branches and tags:** the update tests' branches (`update-test-0.0.2` to `update-test-0.0.2e`) and
  tags (`v0.0.1-test.1` to `.6`, `v0.0.2-test.1` to `.5`) were deleted on 2026-12-06 at the owner's word. The commits
  they named, until Git clears them away: branches `a535367`, `f7cbb43`, `4fdc412`, `312b80b`, `86b1e8b`; tags
  0.0.1 `a9f9571`, `2304b7b`, `3abe452`, `c1b5e2b`, `84d1d4a`, `44195ea`; tags 0.0.2 `a535367`, `f7cbb43`, `5466963`,
  `72b2672`, `3859505`.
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
  Push `main` only when the owner says; tags go up with a release, and a pushed tag never moves. Before any push,
  look through what is going up for private material and personal paths: the repository is public.
- **Releases:** commit and tag first, then build; never sign a build whose commit is not tagged.
- **Progress records:** keep implemented, tested, verified on hardware and verified with a retailer apart. Never claim
  hardware or listening that did not happen.
- **Downloads:** ask the owner first.

## Last verified task

2026-12-07, last: the first signed Mac build, **0.0.4 for Apple silicon**, from `v0.0.4` (`55e6b70`; the Mac and
Windows tests passed on that commit before it was tagged). GitHub run 47965246653: tests passed; the program, the
encoder dylib and the disk image signed by "Developer ID Application: Jason Wrench (5TXPT7BQN2)", notarized
(Accepted), stapled, Gatekeeper "Notarized Developer ID"; the program is arm64 only.
`OpenStage-Narrate-0.0.4-mac-apple-silicon.dmg` (3,560,755 bytes, SHA-256
`91223f274669ba59bf548077bac0bbb01cea90918ad5fa4932a867b238f784d1`) and its `.sha256` are on the **draft** release
v0.0.4; downloaded back, it matches. Not published (the owner's word first). Verified on GitHub's Mac runner, not on
real hardware: nobody has installed or opened it on a Mac yet. No Windows 0.0.4 is built: the owner's
`BUILD SIGNED NARRATE RELEASE.bat` makes it, one signed build at a time. Later that evening the owner built it:
`OpenStage-Narrate-0.0.4-Setup.exe` (4,897,656 bytes, SHA-256
`748ddac1bce0540fe1ec3b53062fef53a65e59b41038cbeb5d7698ee2f695839`), from `v0.0.4` (`55e6b70`), signed by Jason
Wrench and timestamped, all 8 programs inside signed (7 by Jason Wrench, 1 by Microsoft); added with its
`.sha256.txt` to the draft release v0.0.4, and downloaded back it matches. Release notes written on the draft; **0.0.4 published as the Latest release** at the owner's word
(2026-12-08 02:33 UTC), with the Windows setup, the Mac disk image and their SHA-256 files; both installers,
downloaded without signing in, match. The Hub's Mac entry for Narrate is `011ee64` on `narrate-mac-entry`
(openstage-hub pull request 4, not merged). **Next:** the owner runs `Update OpenStage Catalog.bat` again so the
catalog lists 0.0.4 for Windows and the Mac (the first run, before publishing, still found 0.0.3); the owner installs
the Mac build on his Mac.


2026-12-06, last: the first signed build, 0.0.3 from `v0.0.3` (`313222e`), every file signed and timestamped (8.06).
Next: install the signed 0.0.3 and run the update tests on it, then the rest of 8.07 with the owner.

2026-12-06: the installer's remaining checks that need no person (8.06). An update through the installer's pages,
both answers to "Already Installed" (26 of 26, three and two runs), and a program file that cannot be replaced (held
by another program: the installer closes it; not writable: exit code 2 after 30 s, the old program stays). Fixed:
Settings, Apps showed the new version after a refused update (`e10688e`; 18 of 18, three runs). Before that, the
booth's accessibility checks (8.05, `dabd56a`). **Next unblocked task:** before a release (8.07, section 1 item 2),
once the owner decides on the release and signing. The owner decided on 2026-12-06 that half-made masters stay
where they are (decision D10).
