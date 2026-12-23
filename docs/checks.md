# The checks

Generated from `core/profiles/acx.json` by `core/tests/docs.rs`; do not edit by hand.

Profile **ACX (Audible)**, version `2026.12.22`, measurement version `narrate-measure-2`. Sources, checked on the dates given:

- [ACX audio submission requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements) (checked 2026-11-27)
- [Check your audio quality (ACX Audio Lab)](https://www.acx.com/help/article/acx-audio-analysis-tool-faq-s) (checked 2026-11-27)

Every result is one of: **pass**, **fail**, **warning**, **review required** (a person must listen or decide), or **not applicable**. A check that needs listening is never shown as a pass. A report with any review left is never an unconditional pass.

How things are measured is in [measurement.md](measurement.md).

## Each file

### MP3 file (`acx.file.format`)

Each file must be an MP3, judged by what is inside it.

- Check: measured; method `container-by-contents`
- Limit: equals "mp3"
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must be a 192 kbps or higher CBR, 44.1kHz MP3."
- What to do: Export this chapter as an MP3 (192 kbps CBR, 44.1 kHz). Keep the WAV as your master.

### Complete and undamaged (`acx.file.integrity`)

The file must be complete: no cut-off end, no damaged frames, nothing the decoder cannot read.

- Check: measured; method `intake-issues`
- Outside the limit: fail
- Source: OpenStage Narrate's own check: a damaged file may be refused or may play wrongly.
- What to do: Export the file again from your master. If the damage is in the master, recover the take or record it again.

### File name (`acx.file.name`)

Use only standard US letters and numbers in file names, and an extension that matches the contents.

- Check: measured; method `file-name-characters`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Use only standard US alphabetical/numeric characters in file names"
- What to do: Rename the file using only letters A to Z, digits, spaces, hyphens and underscores, ending in .mp3.

### Sample rate 44.1 kHz (`acx.file.sample_rate`)

The audio must be at 44.1 kHz.

- Check: measured; method `decoded-sample-rate`; units Hz
- Limit: equals 44100
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must be a 192 kbps or higher CBR, 44.1kHz MP3."
- What to do: Export again at 44.1 kHz (44100 Hz).

### 192 kbps or higher, constant bit rate (`acx.file.bitrate`)

Every MP3 frame must have the same bit rate (CBR), of 192 kbps or more.

- Check: measured; method `mp3-frame-bitrates`; units kbps
- Limit: at least 192
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must be a 192 kbps or higher CBR, 44.1kHz MP3."
- What to do: Export again as constant bit rate (CBR) at 192 kbps or higher. Variable (VBR) and average (ABR) bit rates are not accepted.

### RMS between -23 and -18 dB (`acx.file.rms`)

The file's overall RMS level must be between -23 dB and -18 dB.

- Check: measured; method `rms-whole-file`; units dB RMS
- Limit: between -23 and -18
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "fall between the specific volume range of -23dB and -18dB RMS"
- What to do: Raise or lower the whole file's level in mastering (aim near -20 dB RMS), then check the peak again.

### Peaks no higher than -3 dB (`acx.file.peak`)

No sample may be higher than -3 dBFS.

- Check: measured; method `sample-peak`; units dBFS
- Limit: at most -3
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must have peak values no higher than -3dB"
- What to do: Use a limiter set to about -3.5 dB in mastering, or lower the level, and listen to the loudest passage afterwards.

### True peak no higher than -3 dB (`acx.file.true_peak`)

ACX gives its peak limit without saying how it is measured. When every sample is within -3 dB but the waveform between samples rises higher (the true peak), the file is not refused here, but a player, an encoder or a stricter meter may see a peak over the limit.

- Check: measured; method `true-peak`; units dBTP
- Limit: at most -3
- Outside the limit: warning
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must have peak values no higher than -3dB"
- What to do: Set the limiter's ceiling a little lower (about -3.5 dB, or lower if the warning stays), master and check again, and listen to the loudest passage.

### Noise floor no higher than -60 dB (`acx.file.noise_floor`)

The room tone's RMS must be no higher than -60 dB.

- Check: measured; method `room-tone-rms`; units dB RMS
- Limit: at most -60
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must have a noise floor no higher than -60dB RMS"
- What to do: Find the source of the noise in the room and record again, or reduce noise gently in editing and listen for artefacts. ACX Audio Lab does not check this, so it matters that this check does.

### Room tone, not digital silence (`acx.file.digital_silence`)

Gaps and the ends of the file should hold room tone, not pure digital silence.

- Check: measured; method `zero-sample-runs`; units s
- Outside the limit: warning
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "between 1 and 5 seconds of room tone at the beginning and end"
- What to do: Replace the silent stretch with room tone recorded in the same session, so the sound does not drop out.

### Room tone at the start: 1 to 5 seconds (`acx.file.head_room_tone`)

Between 1 and 5 seconds of room tone is recommended before the first word; more than 5 seconds is not allowed.

- Check: measured; method `head-spacing`; units s
- Limit: 1 or more recommended (below: warning); more than 5: fail
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Room tone spacing must not exceed 5 seconds."
- What to do: Trim or add room tone at the start so the first word comes after 1 to 5 seconds.

### Room tone at the end: 1 to 5 seconds (`acx.file.tail_room_tone`)

Between 1 and 5 seconds of room tone is recommended after the last word; more than 5 seconds is not allowed.

- Check: measured; method `tail-spacing`; units s
- Limit: 1 or more recommended (below: warning); more than 5: fail
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Room tone spacing must not exceed 5 seconds."
- What to do: Trim or add room tone at the end so 1 to 5 seconds follow the last word.

### No longer than 120 minutes (`acx.file.duration`)

Each file must be no longer than 120 minutes.

- Check: measured; method `decoded-duration`; units min
- Limit: at most 120
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must be no longer than 120 minutes."
- What to do: Split the section at a natural pause into two files, and give the second a continuation heading (for example "Chapter 12, continued").

### File size (guidance) (`acx.file.size`)

Files of 170 MB or less, as the product proposal records from ACX's production checklist.

- Check: measured; method `file-bytes`; units MB
- Limit: at most 170
- Outside the limit: warning
- Source: Not on ACX's audio submission requirements page when checked on 2026-11-27; kept as guidance until its source is confirmed.
- What to do: If ACX refuses the upload for its size, split the section into two files.

## The book as a whole

### All mono or all stereo (`acx.book.channels`)

Every file must have the same channel format.

- Check: measured; method `channel-counts`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "All files must be in the same channel format (all mono or all stereo)."
- What to do: Export every file in the same format; mono is usual for a single narrator.

### No duplicate files (`acx.book.duplicates`)

No two files may hold the same audio.

- Check: measured; method `file-and-audio-hashes`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/acx-audio-analysis-tool-faq-s](https://www.acx.com/help/article/acx-audio-analysis-tool-faq-s), checked 2026-11-27: "bitrate method, sample rate, mixed channels, duplicate files, and spacing"
- What to do: Check which chapter each file should be and replace the copy with the right recording.

### Files in listening order (`acx.book.order`)

The files are in the order the package lists.

- Check: measured; method `manifest-order`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Upload each file individually."
- What to do: Rename or reorder the files so they sort in listening order, and upload them in that order.

### Every expected section has a file (`acx.book.sections`)

Every section the package lists is present, once.

- Check: measured; method `manifest-sections`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must contain only one chapter or section."
- What to do: Add the missing file, or correct the package list.

### Opening and closing credits as separate files (`acx.book.credits`)

The opening and closing credits are each a file of their own.

- Check: measured; method `manifest-roles`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Opening and closing credits should be separate files."
- What to do: Record the opening credits (title, author, narrator) and closing credits as separate files.

### Retail sample of 5 minutes or less (`acx.book.sample`)

A retail sample is included and is 5 minutes or less.

- Check: measured; method `manifest-roles`; units min
- Limit: at most 5
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Include a retail sample of 5 minutes or less"
- What to do: Make a sample of 5 minutes or less, preferably the first five minutes of the book.

### Each file starts with its spoken heading (`acx.review.headers`)

Each file includes its section heading, spoken (for example "Prologue", "Chapter 1").

- Check: listening (always review required); method `listening`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Each file must include the section header"
- What to do: Listen to the start of every file and confirm the heading is spoken and matches the file.

### Credits say the right things (`acx.review.credits`)

Opening credits state the title, author(s) and narrator(s), matching the metadata and cover; closing credits make clear the book has ended.

- Check: listening (always review required); method `listening`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "must state the audiobook's title, author(s), and narrator(s)"
- What to do: Listen to both credits against the title's metadata and cover.

### The sample is clean and from the book (`acx.review.sample`)

The retail sample comes from the audiobook and contains no explicit material.

- Check: listening (always review required); method `listening`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "Samples must not contain any explicit (e.g., violent or pornographic) material."
- What to do: Listen to the whole sample.

### Consistent sound, no extra sounds (`acx.review.quality`)

Consistent levels, tone, noise, spacing and pronunciation; no plosives, pops, clicks, mouth noise or outtakes.

- Check: listening (always review required); method `listening`
- Outside the limit: fail
- Source: [https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements](https://www.acx.com/help/article/what-are-the-acx-audio-submission-requirements), checked 2026-11-27: "free of extra sounds like plosives, microphone pops, mouse clicks"
- What to do: Proof-listen to every file at normal speed. Editing errors and extra sounds are not something a meter can find.

## The cover picture

Read from the picture's own bytes when one is added to the project (checklist 7.09).

- Format: JPEG, PNG, TIFF
- Size: at least 2400 × 2400 pixels, square
- Colour: RGB of at least 24 bits (not CMYK or greyscale); a warning if it has transparency
- Resolution: at least 72 dpi; a warning if the file does not say
- File: at most 8 MB
- Outside a requirement: fail
- Source: [https://www.acx.com/help/article/cover-art-requirements](https://www.acx.com/help/article/cover-art-requirements), checked 2026-12-22: "At least 2400 x 2400 pixels ... At least 72 dpi resolution ... 24-bit (True Color) minimum"
- A person looks: The cover shows the audiobook's title and the author's name, matching the credits and the retail details. (always review required)
- A person looks: The picture itself is square: no borders added to a rectangle to make it so. (always review required)
- A person looks: Text is sharp, not pixelated or blurry. (always review required)
- A person looks: No Audible logo or badge, barcode, QR code, or picture of a book jacket. (always review required)
- A person looks: No picture or mention of CDs, other physical copies or other audio formats. (always review required)
- A person looks: No mention of another shop, an outside website, the running time or the price. (always review required)
- A person looks: No watermark, and no picture belonging to someone else. (always review required)
- A person looks: Nothing pornographic or offensive. (always review required)
- A person looks: Advice, not a rule: Audible may put an "Only from Audible" graphic on an exclusive title, reaching 41% of the way in from the lower right corner. Keep the title and names clear of it. (always review required)

