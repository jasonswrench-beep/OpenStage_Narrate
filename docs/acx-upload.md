# Handing the book to ACX (checklist 8.06)

OpenStage Narrate makes the files; you upload them to ACX yourself. The program never connects to ACX or to anything
else. This page says what the package holds, what to check before uploading, and what to upload.

ACX's requirements as the program checks them come from ACX's own pages: the
[audio submission requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements),
read on 2026-11-27, and the [cover art requirements](https://www.acx.com/help/article/cover-art-requirements), read on
2026-12-22.
ACX can change them; if what ACX's site asks for differs from this page, ACX is right. Every rule the program checks,
with its source, is listed in [checks.md](checks.md), in the `docs` folder of the program's source code.

## 1. Make the package

On the Book tab, **Master and deliver** opens mastering and delivery. Master every section, confirm what the panel
asks you to confirm (the credits, the cover, the file names, the sample, any continuation headings), and choose
**Make the package**. The program encodes each master to MP3 (44.1 kHz, 192 kbps constant bit rate, mono), then
checks the MP3s it actually wrote, not the masters.

It ends in one of three ways:

| The panel says | What it means |
|---|---|
| **Ready to upload** | Every file passed the machine checks and every confirmation and listening check is settled |
| **Made, but incomplete: something still needs you** | No file fails, but something waits on a person. The folder's name ends in `incomplete` and it holds `INCOMPLETE.txt` listing what. Do not upload it |
| **Not delivered: a file fails a check** | A file would be refused. Nothing is put in the delivery folder; the files are kept in `exports/staging/` to look at |

**Open the folder** shows the delivery.

## 2. What the delivery folder holds

Each package is a new folder in the book's `exports/delivery/`, numbered and dated, for example
`exports/delivery/003 2026-12-05T14-30-00Z`. Earlier packages are never changed.

| File | What it is | Upload it? |
|---|---|---|
| `01 Opening Credits.mp3`, `02 Chapter One.mp3` and so on | The opening credits, each chapter or section in listening order, the closing credits, and the retail sample, one MP3 each, named by the outline | **Yes**, each to its place (below) |
| `cover.jpg` (or `.png`, `.tif`) | The cover, if you chose one, under a plain name | **Yes**, as the cover |
| `check-report.txt`, `check-report.json` | The checker's report on these MP3s: every finding and the verdict | No. Keep it |
| `manifest.json` | What each file is, which master and edit it came from, its checksum, the program and rule versions | No. Keep it |
| `INCOMPLETE.txt` | Only in an incomplete package: what still needs you | No. Do not upload an incomplete package |

The file names are the outline's file names (Book details, the section's names), in characters ACX accepts. A
section split because it was too long becomes `... part 1`, `... part 2`, each beginning with the continuation
heading you recorded.

## 3. Before you upload

- The folder name does **not** end in `incomplete`, and there is no `INCOMPLETE.txt`.
- `check-report.txt` gives the verdict and lists anything a person had to settle. A meter cannot hear a misread
  line, a missing spoken chapter heading or mouth noise, so these are never shown as passed by measurement alone.
  The spoken headings and the sound count as settled when the whole book was signed off as approved and nothing
  changed after; the credits and the sample, when you confirmed them in the panel.
- Listen to the start and end of each file once more: the spoken heading at the start, room tone at both ends, and
  the closing credits making clear the book has ended.
- The opening credits name the same title, author and narrator as ACX's title page. The cover shows the same title and author;
  ACX does not ask for the narrator's name on it.
- The retail sample is from the book, no longer than five minutes, and has no explicit material.
- Optionally, run ACX's own checker on the title after uploading (ACX's
  [Audio Lab](https://www.acx.com/help/article/acx-audio-analysis-tool-faq-s)). OpenStage Narrate's measurements have
  not yet been compared with Audio Lab's (checklist 2.05 and 8.04): treat a file within about 0.1 dB of a limit as on
  the limit.

## 4. What to upload, and where

On ACX, upload to the title's production page:

1. **Each section file to its own place, in listening order**: the opening credits first, the chapters and other
   sections in the order of the file names, the closing credits last. ACX asks for each file to be uploaded
   individually and to hold one section.
2. **The retail sample** where ACX asks for the sample.
3. **The cover** where ACX asks for the cover art: square, at least 2400 by 2400 pixels and 72 dpi, RGB
   colour, JPG, PNG or TIF, at most 8 MB.

Upload the MP3s from the delivery folder exactly as they are. Do not open them in another program and save them
again: that encodes them again and changes their level, and the checks no longer describe them. The masters in
`masters/` are WAV files for your archive, not for ACX.

How ACX's site looks and which buttons it uses were not followed step by step for this page; it describes what to
upload, not ACX's screens.

## 5. After uploading

- **Keep the delivery you uploaded**, and note its number. Its `manifest.json` and `check-report.txt` record exactly
  what ACX received.
- **If ACX or a listener asks for a correction**: log it as a pickup, fix and proof the chapter, master it again and
  make a new package. A chapter whose master did not change is copied into the new package byte for byte, so only the
  corrected file is new. The panel's line for the latest delivery names the files made again; the new package's
  `manifest.json` (under `changes`) also lists the files added, removed and copied unchanged. Upload the files made
  again or added, to the same places as before.
- Back up the book, deliveries included ([backup-and-recovery.md](backup-and-recovery.md)).
