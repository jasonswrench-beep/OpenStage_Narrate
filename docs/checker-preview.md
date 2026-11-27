# Checking audiobook files for ACX: the preview (checklist 2.07)

OpenStage Narrate's first release checks finished audio, recorded anywhere, against ACX's published requirements. It
works offline, needs no account, and never changes a file.

## From a folder to a report

1. **Add the files.** Choose **Add files...** or **Add a folder...** (Ctrl+O, Ctrl+Shift+O), or drop files or a
   folder on the window. A folder brings in the WAV and MP3 files inside it, in name order ("Chapter 2" before
   "Chapter 10"); other files, such as a cover picture, are left out. A file already in the list is not added twice.
2. **Choose how to check them.**
   - **Each file on its own** (the default): a WAV is checked as a lossless master (levels, peaks, noise and spacing;
     its MP3 must be checked too before upload); an MP3 is checked as a file to upload.
   - **As one book**: every file is an upload. Give each a role (opening credits, section, closing credits, retail
     sample) and put them in listening order with **Up** and **Down**. The program never guesses a role from a file
     name; **Mark the rest as sections** is there when most files are chapters.
3. **Check.** A long book takes a few seconds per chapter. **Cancel** stops it; the list stays, and so do the results
   for the files already checked.
4. **Read the results.** The verdict comes first, in words:
   - *Not ready: some checks failed*: at least one file will be refused.
   - *No check failed, but some need a person to listen or decide*: the usual best result. A meter cannot hear a
     misread line, mouth noise or a missing chapter heading, so the report never says "pass" while those remain.
   - *Passes, with warnings to consider*, and *Passes every check*.

   Each file shows what is wrong first, with what was found, what ACX asks for, what to do and **Listen**, which plays
   the place the finding is about (with a second either side). **Show the passed checks too** lists everything.
5. **Fix and check again.** If a file is changed, replaced or moved after it was checked, the results say so and the
   report cannot be saved until the files are checked again.
6. **Save the report** as a PDF (for people) or JSON (for programs). It names every file with its size and SHA-256
   fingerprint, the profile and measurement versions, every result, and every check a person still has to make.

## How sure to be

- The checks measure the files themselves: what is inside an MP3, not its name or its settings. How each value is
  measured is in [measurement.md](measurement.md); every rule and its source is in [checks.md](checks.md).
- Encoding to MP3 lowers the level slightly (about 0.27 dB with LAME). Check the MP3s you will upload, not only
  their WAV masters.
- When a measurement cannot be trusted (no clear room tone, a click near the first word), the result is **review
  required** with the place to listen, never a guess.

## Known limits of this preview

- **Not yet compared with ACX Audio Lab** (checklist 2.05). RMS can be measured in more than one way; until the
  comparison is done, a file within about 0.1 dB of a limit should be treated as on the limit.
- **Every test file is generated.** The room-tone finder and spacing estimate have not yet been tried on a range of
  real narration, rooms and microphones.
- Playback plays up to two minutes from the chosen point.
- The PDF is tagged (headings and paragraphs in reading order, title, language, page numbers as artifacts) but uses
  the standard Helvetica fonts unembedded, so it is not full PDF/UA. Characters outside Western European sets show
  as "?" in the PDF (the JSON keeps them).
- Only ACX is checked. Other retailers come later (checklist phase 10).
- Windows only. Not yet tried on a clean installation or under a standard user account (checklist 2.06).
- The 170 MB file-size guidance has no confirmed ACX source and is only a warning.

## Performance (development computer)

A 30-minute 227 MB mono WAV: about 2.7 s and 11 MB of memory (release build). Each finished MP3 chapter of a few
minutes: well under a second.
