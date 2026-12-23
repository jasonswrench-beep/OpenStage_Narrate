# OpenStage Narrate 0.0.5: release notes (draft)

Not published. Lines marked TO FILL IN wait for the signed files; "Tested" must be read again on the day, against what
was really run.

---

OpenStage Narrate 0.0.5 adds repair and clean-up: finding and fixing clicks, thumps, loud breaths, hum and room noise in
your own recording. It is still an early release for trying the program, not yet for producing a book you depend on.

**Back up your books before updating.** 0.0.5 changes a book's format when it opens it, and 0.0.4 and earlier then
refuse that book. Close the book and copy its whole folder.

## What is new in 0.0.5

**In the editor**

- **A spectrogram** under the waveform, to see a noise as well as hear it.
- **Repair the selection**: turn it down, replace it with matching room tone, or rebuild up to 30 ms from the audio
  either side. You hear it with and without the repair before you keep it.
- **Find mouth clicks, plosives and breaths.** Each is listed with Before and After, repaired as an edit of its own,
  and taken back on its own. Breaths are lowered, never cut.
- **Pickups and sessions**: see when a pickup recorded on another day sounds different from the reading around it, and
  match its level and tone.

**In proof-listening**

- **Suggest issues to listen to** scans a chapter and puts what it finds in the pickup list, marked Review required.
  Nothing is changed until you decide.

**In mastering**

- **Noise reduction** and a gentle **expander**, learned from the room tone you approved.
- **Remove mains hum** at 50 or 60 Hz and its harmonics. It changes nothing when there is no hum loud enough to matter.
- **Equalisation**, up to five bands.
- A warning when the peak between samples goes over ACX's limit. It does not stop the package.

These are off until you turn them on in a preset, and your recordings are never changed.

**The ACX package**

- **The cover is checked against ACX's page as read on 22 December 2026.** A cover that is not square, is under 2400 by
  2400 pixels, is over 8 MB, is under 72 dpi, is not a JPG, PNG or TIF, or is CMYK, greyscale or 256-colour now
  **fails and stops the package**. In 0.0.4 it was a warning. **Leave the cover out** makes the package without one.
  For a book that already has a cover, choose the picture again so its dpi can be read.
- **A copyright line** in Book details, said in the suggested closing credits.
- The package panel says beforehand when the book's signoff no longer stands.

**Recording**

- A take that reaches 4 GB (about 8 hours at 48 kHz), the most a WAV file can hold, now ends cleanly and keeps
  everything. The booth warns in the last ten minutes.

**Installing**

- An update now makes the Start menu and desktop shortcuts when both are missing.
- Uninstalling keeps trying when Windows is still using a file, so the program file is no longer left behind.

Everything 0.0.4 does is still here. The
[user guide](https://github.com/jasonswrench-beep/OpenStage_Narrate/blob/main/docs/user-guide.md) describes every
screen. It works offline: no account, no network, no telemetry. Nothing synthesises speech.

## Installing on Windows

Run `OpenStage-Narrate-0.0.5-Setup.exe`. It installs for you alone, with no administrator password. If an earlier
version is installed, it updates it in place; your books and settings stay where they are. To remove it, use Settings,
Apps, Installed apps; your books are not removed.

## Installing on a Mac

For Macs with Apple silicon (M1 and later) on macOS 11 or later. Open `OpenStage-Narrate-0.0.5-mac-apple-silicon.dmg`.
If a licence page appears, click **Agree**. Drag **OpenStage Narrate** onto **Applications**, eject the disk image, and
open the program from Applications.

## Signed

TO FILL IN once signed: who signed each file, and the SHA-256 of the Windows setup and the Mac disk image.

## Tested, and not tried yet

- **Windows 11:** the program's own tests pass on this version. A book made with 0.0.4 opens in it with everything kept.
  TO FILL IN: the installer and update tests on the signed setup.
- **Mac:** TO FILL IN: the same tests on GitHub's Mac for the tagged version. No person has yet used the Mac version on
  a real Mac.
- **The repairs** were measured on generated defects and on real narration. One listener compared some of them and heard
  no change to the voice. **No second listener has judged them yet**, and the lists can include sounds too quiet to
  hear, or miss some. Listen before keeping a repair.

**Not tried yet by a person, on either system:**

- Recording with real microphones and audio interfaces, monitoring, a foot pedal, room tone in a real room, and a real
  microphone unplugged during a take.
- Punch and roll and pickups on a real reading; proof-listening by a second listener.
- A book recorded in the booth with a real voice and taken through to an accepted ACX upload, its cover included. The
  program's measurements have not been checked against files ACX has accepted; treat a value within about 0.1 dB of a
  limit as on the limit.
- Windows 10, a standard (not administrator) account, a screen reader, high contrast and large text sizes.

Not in this version: speech recognition, destinations other than ACX, more than one narrator in a book, PDF
manuscripts, and Intel Macs.

Apache License 2.0. The MP3 encoder is LAME 3.100 (LGPL), shipped as its own file beside the program with its licence
and source; the libraries inside the program and their licences are listed in `NOTICE`.
