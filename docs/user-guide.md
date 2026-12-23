# OpenStage Narrate user guide

OpenStage Narrate is a free program for recording and producing an audiobook in your own voice, from the manuscript to
the files you upload to Audible through ACX. You bring in the book, read it on screen while you record, fix a line
without losing the rest, listen through and log what needs recording again, and make the MP3s ACX asks for, each one
checked as it was actually written. It runs on your own computer, needs no account and no internet, and keeps
everything in one folder per book.

This guide follows the program as it is today, version 0.0.5. Where something is not built yet, or has not been tried
yet, it says so; the list is at the end. For a short first walk through, read [the quick start](quick-start.md).

## Contents

1. [Before you start](#before-you-start)
2. [Installing and opening it](#installing-and-opening-it)
3. [The window](#the-window)
4. [Making or opening a book](#making-or-opening-a-book)
5. [Importing the manuscript](#importing-the-manuscript)
6. [The book's page](#the-books-page)
7. [Reading on screen](#reading-on-screen)
8. [Notes](#notes)
9. [Revised manuscripts and the locked text](#revised-manuscripts-and-the-locked-text)
10. [The recording booth](#the-recording-booth)
11. [Room tone](#room-tone)
12. [Editing the audio](#editing-the-audio)
13. [Punch and roll, and pickups](#punch-and-roll-and-pickups)
14. [Proof-listening](#proof-listening)
15. [Signing off](#signing-off)
16. [Mastering](#mastering)
17. [Making the package for ACX](#making-the-package-for-acx)
18. [Checking audio files](#checking-audio-files)
19. [ACX's requirements, as the program checks them](#acxs-requirements-as-the-program-checks-them)
20. [The book's folder, backups and moving it](#the-books-folder-backups-and-moving-it)
21. [When something goes wrong](#when-something-goes-wrong)
22. [The keyboard and screen readers](#the-keyboard-and-screen-readers)
23. [Privacy: what stays on your computer](#privacy-what-stays-on-your-computer)
24. [What is not built or not tried yet](#what-is-not-built-or-not-tried-yet)

## Before you start

- **A book is one folder.** The manuscript, every take, your notes, the edits, the masters and every package you make
  are inside it. Copy the folder to back the book up or move it. Nothing about the book is kept anywhere else.
- **Recordings are never changed.** Each take is a WAV file that nothing overwrites. Editing, mastering and pickups are
  instructions laid over the takes, so any of them can be undone, and the reading as you recorded it is always there.
- **Every change is saved as you make it.** There is no Save to remember. If the program or the computer stops, the
  book opens again as it was, and a take that was being recorded is recovered (see
  [When something goes wrong](#when-something-goes-wrong)).
- **Nothing synthesises speech.** The voice in the files you deliver is your own recorded voice.
- **ACX is the destination.** The rules the program checks are ACX's published requirements, kept as data with the
  date they were read. Other shops are not covered yet.
- **Results are said in words.** Every check gives one of five results: Pass, Fail, Warning, Review required, or Not
  applicable. Anything that needs a person to listen is never shown as a pass.
- **What you need:** a Windows computer, a microphone (USB, or an audio interface), headphones, and disk space: about
  half a gigabyte for each hour of recording at 24 bits, and about the same again for the masters. An 8-hour book with
  its masters and one package came to about 8.6 GB.

## Installing and opening it

On Windows, run `OpenStage-Narrate-0.0.5-Setup.exe`. It installs for you alone, with no administrator password, and brings
Microsoft's web view if the computer does not have it. The setup and every program in it are signed by Jason Wrench.
To check the signature: right-click the file, Properties, Digital Signatures.

Open **OpenStage Narrate** from the Start menu or the desktop.

On a Mac with Apple silicon, open the disk image, drag **OpenStage Narrate** onto **Applications**, and open it from
there. The Mac version has the same features; where this guide says Ctrl, press Cmd.

Four guides are installed with the program: this one, the quick start, **Keeping a book safe** and **Handing the book
to ACX**. The **Guides** button at the right of the navy bar lists them, on either tab, and opens each one in your web
browser.

To update, run the newer setup: your books and settings stay where they are. Back up your books first: version 0.0.5
changes a book's format when it opens it, and 0.0.4 and earlier then refuse that book. To remove the program, use Settings,
Apps, Installed apps. Your books are not removed.

## The window

The navy bar at the top has two tabs:

- **Book**: your book projects. Everything from the manuscript to the package happens here.
- **Check files**: checks finished audio files against ACX's requirements, whatever recorded them. See
  [Checking audio files](#checking-audio-files).

Left and Right arrow move between the tabs, and the program remembers the last one you used. A status line at the
bottom of the window says the result of each thing you do, once.

There is no Settings screen. Each choice is made where it is used (the microphone in the booth, the text size in the
reader) and the program remembers it.

## Making or opening a book

The Book tab opens on **Book projects**.

- **Make a new project:** type the **Book title**, then **Make a new project...** and choose a folder to keep it in,
  such as Documents. The program makes a new folder for the book inside the one you chose, named after the title
  (with "2", "3" added if that name is taken), and opens it.
- **Open a project...** opens a book's folder.
- **Recent projects** lists the last six books you opened. Press **Open** beside one.

Below, **From manuscript to recording** lists the four first steps: make the project, import the manuscript, check how
it was read, then follow the steps on the book's page.

Only one window can change a book at a time. If a book is open somewhere else, the program says the project is
already open in another window or program, and does not open it twice.

## Importing the manuscript

Choose **Import the manuscript...** on the book's page, or drop the manuscript file on the Book tab.

The program reads **Word (.docx), EPUB, Markdown and plain text**. An older Word file (.doc) must be saved as .docx
first. A PDF cannot be read reliably, so it is not offered.

The program finds the chapters from the manuscript's own structure: Word's heading styles, EPUB's table of contents,
Markdown's `#` headings, or lines such as "Chapter 3" and "Prologue" in plain text. Then it shows a **preview**.
Nothing is saved until you press **Import**, and the manuscript file itself is only read, never changed.

In the preview:

1. **Sections** lists one row per section found: its number, its **Spoken heading** (what you will say, which you can
   change here), its **Role**, and its passages and words. Aim for one row per chapter. **Merge with next** joins a
   row to the one below it.
2. To start a section where the program missed one, choose the passage in **The text** (Up and Down, or a click), type
   the **New section's spoken heading**, and press **Start a section at the chosen passage**.
3. Give each row its **Role**: Opening credits, Front matter, Chapter or section, Back matter, Closing credits, or
   Retail sample.
4. Look at **To look at before recording**. These are passages the program could not read for certain: tracked
   changes (read as accepted), a footnote reference, a comment, a table, a picture, an uncertain reading order, a list
   item, a heading taken from the table of contents. **Show it** takes you to each one.
5. Press **Import** (or **Cancel**).

If no headings were found, the whole manuscript is one section; split it where each chapter starts. The manuscript
is copied into the book's folder exactly as it was.

The credits are not in most manuscripts. ACX asks for opening and closing credits as files of their own, so add them
after importing, from the book's page.

## The book's page

After the import, the book's page shows the title, "by" the author and "narrated by" the narrator, and a row of
buttons:

- **Book details**: the title, author and narrator, and, if you want one, the copyright line as you will say it (such
  as "Copyright 2026 by the author"), which the suggested closing credits say before "The end." **Save the details**.
- **Open the recording booth**, **Edit the audio**, **Proof-listen** and **Master and deliver**: the four stages of
  the work, each opening a panel above the text. They show once a manuscript is imported.
- **Import a revised manuscript...**
- **Close project**

**Getting the book ready to record** lists six steps, each marked Done, Next or To do, with a button for the next one:

1. Import the manuscript.
2. Add the author and narrator.
3. Add the opening and closing credits. **Add the credits to the outline** adds an Opening Credits section first and
   a Closing Credits section last, with suggested words to read.
4. Lock the text for recording (see [the locked text](#revised-manuscripts-and-the-locked-text)).
5. Record room tone: about a minute of the room with you sitting still and quiet.
6. Record each section: it counts how many have a take.

When every step is done it says **The book is ready to record**. **Hide these steps** puts the list away, and
**Steps to get ready** brings it back.

The page also shows, when they apply: a take recovered after the program stopped, a warning when the disk is getting
full, changes not saved yet because the disk is full, files missing from the book's folder, and what changed in a
revised manuscript.

### The outline

**Outline** lists the sections, each with its role, its words and about how long it will take to read (the program
counts 9,300 words an hour). Choose one to read it.

**Change this section...** opens its details:

- **Spoken heading** (what is said), **Retail title** (what the shop shows), and **File name** (made from the heading;
  type to set your own). **Save the names**.
- **Role**, **Move up**, **Move down**, **Merge with the next section**, **Remove this empty section**.
- **Add a section after this one**.

## Reading on screen

The section's text is under its heading, one passage per paragraph, with the section's number, role and file name.

- **Up** and **Down** move from passage to passage; **Home** and **End** go to the first and last; **Page Up** and
  **Page Down** go to the previous and next section. The passage with the focus is your **reading position**. It is
  saved as you go, and the book opens there next time.
- **Smaller text** and **Larger text** (14 to 40 pixels), **Line spacing** (Close, Normal, Wide) and **Colours**
  (Normal, High contrast, Dark).
- **This section only** hides the outline; **Show the outline** brings it back.
- **Find in the book** finds words anywhere in the book (two letters or more).
- **Scroll the text** moves the text up at a reading pace, from 60 to 300 words a minute (150 to start). **Slower**
  and **Faster** change it; **Escape** or **Stop scrolling** stops it. It holds while a take is paused and stops at the
  end of the section.
- Under the reading position: **Add a note to this passage**, **Listen from here** (once the passage has been
  recorded), and **Start a new section here**.
- **Previous** and **Next** at the bottom go to the next section.

The credits sections show **Suggested words to read**, made from the book's details: "Title. Written by author.
Narrated by narrator." at the start, and "This has been title, written by author, narrated by narrator. The end." at
the close.

## Notes

Notes are for you: they are never part of the spoken text. **Notes for this section** lists them beside the text.

**Add a note...** asks:

- **Kind**: Pronunciation, Character, Point of view, or General.
- **Applies to**: the whole book, this section, or the passage at the reading position.
- For a pronunciation, **The word as written** and **How to say it** (a respelling). It is shown as: Say "word" as
  "respelling".
- For a character, **Character's name**.
- **Note**, and **A link for looking it up** if you like.
- **Attach a clip...**: a WAV or MP3 of how a name is said, copied into the book's folder.

**Save the note**. In the list, each note has **Play the clip**, **Change** and **Remove**.

## Revised manuscripts and the locked text

When the author sends changes, choose **Import a revised manuscript...**. The preview works as before, and the program
matches the new text to the old: passages that are the same keep their place, notes and takes. After the import,
**What changed in this revision** counts the passages unchanged, changed, added and removed, and lists the changes.
**Manuscript revisions** lists every revision.

**Lock the text for recording** once the text is approved. The book's page then says which revision you are recording
against. You can record before locking, but the booth warns that the take records against the text as it is now.

## The recording booth

**Open the recording booth** opens the booth above the text. Read from the text below it as you record.

### Input, output and keys

1. **Microphone or interface**: choose your microphone, or the Windows default.
2. **Channel the microphone is on**: Channel 1 (left, or the only one) or Channel 2 (right). On an interface, choose
   the input the microphone is plugged into. One channel is recorded, as mono, as ACX asks.
3. **Bits per sample in the take**: 24-bit (recommended) or 16-bit.
4. **Headphones or speakers**, for listening back and hearing the input.
5. **Open the input**. The booth says it is listening; nothing is recorded until you press Record.

Below, the booth says the input's own rate and format, and how the takes are kept. Takes keep the input's rate, and
are converted to the book's 44,100 Hz when the chapter is mastered. **Look again for devices** finds a microphone
plugged in after the program opened.

### The level

The meter shows the peak and the level from −60 to 0 dBFS, and says them in words: "Peak −12.4 dBFS. Level −24.0 dB.
No clipping." It turns hot above −3 dBFS and says when samples reach full scale. While recording it adds how long the
take is and the headroom left under the highest peak.

The waveform shows the last 30 seconds. If nothing louder than −45 dBFS arrives for 5 seconds, the booth says so and
asks you to check the microphone is on and the right input chosen.

**Hear the input in headphones** lets you hear yourself. It is never recorded, and it comes with a short delay;
monitor through your interface's own headphone socket if you have one.

### Recording

Choose the passage you start at in the text, then:

| Button | Key | What it does |
|---|---|---|
| Record this section | R | Starts a take. The passage in focus is marked as the start. |
| Pause / Carry on | P | Nothing is recorded while paused. The pause is marked. |
| Stop | S | Ends the take and keeps it in the book. |
| Mark an issue | M | Marks this moment, to look at when editing. |
| Passage in focus starts now | A | Marks where a passage starts in the take, so the text and audio stay linked. |
| Next passage | N | Moves the focus to the next passage and, while recording, marks it as starting now. |
| Scroll the text | T | Starts or stops the reading pace. |

The keys work anywhere on the Book tab while the booth is open, except while you are typing in a box. To change one,
or to use a foot pedal that sends a key, press **Change** beside it in the keys table and then the new key or pedal.
**Back to the usual keys** restores R, P, S, M, A and N. Tab, Enter, Escape, the arrows, Home, End and the modifier
keys cannot be used.

The booth must be stopped before it closes.

### Takes

**Takes of this section** lists every take: its number, date, length and state (complete, still recording,
interrupted, or recovered), its level and headroom, and any marks in it (issues, pauses, audio lost because the
computer fell behind). For each take:

- **Listen**, **Pause**, **Stop**, and **From** to choose where to listen from.
- For each mark, **Go to the passage and listen**, or **Remove**.
- **Use as the checkpoint excerpt...**: ACX may ask for a few minutes early on to check your sound. Mark one here and
  review it (not reviewed yet, approved, needs work, with notes). It is kept apart from the retail sample.
- **Check its file**: sends the take to the Check files tab.
- **Set it aside** (or **Keep it**): a take set aside is not used, but its file is always kept.

## Room tone

Room tone is the sound of your room with nobody speaking. ACX asks for a little at the start and end of every file,
and the editor uses it to fill gaps.

In the booth, press **Record room tone**, sit still and quiet for about a minute, then **Stop**. Under **Room tone**,
write the microphone, the gain set on the interface and where the microphone was, so you can match it later. The
program measures its level and reminds you that ACX asks for a noise floor of −60 dB RMS or lower. Listen to it, and
tick **I listened to it: it is clean room tone to use** to approve it.

Record room tone again whenever the setup changes: another microphone, another gain, another room.

## Editing the audio

**Edit the audio** opens the editor for the section you are reading. The first time, **Make the chapter's edit from
these takes** puts the takes you ticked end to end. The takes are never changed, and every edit can be undone.

The editor shows the section's waveform and says how long it is, in how many pieces, and how many passages are placed
in the audio. Below the waveform is its spectrogram: the same stretch of time by pitch, low at the bottom, louder
sounds darker, marked at 100 Hz, 300 Hz, 1 kHz, 3 kHz and 10 kHz. Steady room noise shows as an even pale wash, hum
as a line along the bottom, and a click as a thin dark stripe from bottom to top. **Spectrogram: shown** hides it and
shows it again. The first time a long chapter is shown, working out its spectrogram takes a few seconds (about three
for an hour of audio); after that it is kept with the book.

**Ripple** decides what removing audio does. With **Ripple: on**, the gap closes; with **Ripple: off**, the removed
stretch becomes silence and the rest stays where it was.

**Undo** and **Redo** say what they will undo or redo; Ctrl+Z and Ctrl+Y also work. Undo works after the book is
closed and opened again.

### Moving and selecting in the waveform

| Key | What it does |
|---|---|
| Left / Right | Move 0.1 s (with Ctrl, 1 s) |
| Page Up / Page Down | Move 10 s |
| Home / End | The start or end of the view (with Ctrl, of the chapter) |
| [ and ] | The previous or next join |
| Shift with any of these | Select |
| Space | Listen, or stop |
| Delete | Delete the selection |
| S | Split here |
| + and − | Zoom in and out |
| Escape | Clear the selection |

You can also click and drag on the waveform or the spectrogram: they are one place on the page, so a selection made
in either is the selection in both, and the keys and the words said are the same. **Scrubbing: on** plays a fifth of a second at each move. **Whole
chapter** shows it all. **Move the cursor to the nearest pause** and **Move the selection's ends to pauses** look up
to 3 seconds either way.

### Edits

- **Split here**, and **Delete the selection**.
- **Pick up the selection to move it**, then **Put the moved stretch at the cursor** (or **Do not move it**).
- **Gain (dB)**, from −24 to 24, with **Set the selection's gain**.
- Trim a piece's start or end 0.1 s earlier or later.
- **Fade in** and **Fade out** (milliseconds), with **Set this piece's fades**.
- At a join: **Crossfade (ms)**, **Set the crossfade**, and **Listen to the join**.

### Repairing a selection

Under **Repair the selection**, choose a repair, then press **Try it and listen**:

- **Turn it down by a set amount**, by the dB you give (6 to start with): for a breath, a rustle or a loud click you
  would rather keep quieter than remove. It is taken from the gain each piece already has.
- **Replace it with matching room tone**: for a noise in a pause. The room tone is matched to the nearby pauses.
- **Rebuild it from the audio either side**: for a click or a tick inside a word, up to 30 ms. The program learns
  the sound just before and just after the selection and carries each across it. Zoom in to select so little: at the
  closest zoom the waveform shows a fifth of a second.

Trying a repair changes nothing yet. You hear it in place, from two seconds before the selection to two after.
**Listen with the repair** and **Listen without it** compare the two as often as you like. Then press **Keep the
repair**, or **Do not keep it**. A kept repair is one edit, and **Undo** takes it back. Moving the selection or
editing the chapter drops a repair you were trying, so what you keep is always what you heard.

A rebuilt stretch is kept as a small file in the book's `repairs\` folder. The recordings themselves are never
changed.

### Mouth clicks

Under **Mouth clicks**, press **Find mouth clicks**. The program searches the whole chapter as it is edited and lists
each short click or lip smack it finds, loudest first: where it is, how long, and how loud it is against the speech
around it ("27 dB under the speech around it"). A click can stand out sharply in a silent pause and still be far too
quiet to hear, so the list starts with the ones a listener is likeliest to notice. The start of a consonant ("t", "k", "p") is never listed; nor is a sound longer than 4 ms.

Each click is marked one of two ways:

- **A rebuild is clearly cleaner**: rebuilding the audio there from either side was tried on the sound just next to
  it and came out close to what was there. These are usually clicks in a pause or a breath.
- **A rebuild may not be cleaner here, so listen before keeping one**: usually a click inside a word, where the voice
  changes too fast to rebuild faithfully every time.

For each click, **Before** and **After** play a second either side of it, without and with the repair (for a click
not yet repaired, After tries a rebuild without keeping it). **Select it** selects the click in the waveform, to zoom
in or use another repair. **Repair it** rebuilds just that click, as its own edit.

**Repair the N marked clearly cleaner** repairs all of the first kind at once, each still as its own edit. Any repaired
click can be heard before and after, and **Take it back** puts that one click back as it was, keeping every other
repair and edit, even ones made later. **Undo** also works, newest first.

If you edit the chapter after a search, the list says so: press **Find them again**. The search takes a few
seconds for a half-hour chapter. What it finds still wants your ears: it never repairs anything by itself.

### Plosives

A p or b can send a puff of breath at the microphone, heard as a thump. Under **Plosives**, press **Find plosives**.
The program lists each thump it finds (the 200 strongest, if there are more): where it is, how long, how far its low end stands over the sound around it,
and how far softening would turn it down. A deep voice starting a word is not listed: its low end carries on into
the word, where a thump's dies away.

Softening turns down only the low end of the thump (below 150 Hz) and only for as long as the thump lasts. The
consonant itself and everything else in the word stay exactly as they were. For each plosive, **Before** and
**After** play a second either side of it, without and with the softening (for one not yet softened, After tries it
without keeping it). **Select it** selects it in the waveform. **Soften it** softens just that one, as its own edit,
and **Soften all** softens every one in the list not yet softened, each still as its own edit. **Take it back** puts
one plosive back as it was, keeping every other softening and edit.

Listen to each before and after: the list is what the program measured, not a judgement that a softening sounds
better. If you edit the chapter after a search, the list says so: press **Find them again**.

### Breaths

Under **Breaths**, press **Find breaths**. The program lists each breath it finds between phrases: where it is, how
long, and how loud it is against the speech around it. A breath louder than that speech says so, in its line and in
the count above the list. Breaths are lowered, never cut: cutting them would change the timing of your read.

Set **Lower by (dB)**: 6 dB unless you change it, anywhere from 1 to 40. For each breath, **Before** and **After**
play a second either side of it, as it is and lowered by that amount (for one not yet lowered, After tries it
without keeping it). **Select it** selects it in the waveform. **Lower it** lowers just that one, as its own edit,
and **Lower all** lowers every one in the list not yet lowered, each still as its own edit. **Take it back** puts one
breath back as it was, keeping every other lowering and edit. Each line says how far that breath is lowered.

A breath is told from a word by having no pitch and by sounding lower than an s or a sh. A very short h or f, or a
long rumble, is not listed. Listen to each before and after: the list is what the program measured, and how much
breath a listener should hear is your call.

### Pickups and sessions

A pickup recorded on another day rarely sounds quite like the reading around it: you sit a little differently, your
voice is warmer or tired, the room is noisier. Under **Pickups and sessions**, press **Compare sessions and pickups**.

The program groups the chapter's takes into **recording sessions** (takes on the same input, each started within two
hours of the one before) and compares each session's room tone with the session most of the chapter comes from. A
session whose room tone is 3 dB louder or quieter, or which sounds different (5 dB more or less in one part of the
range), says so, with **Check:**; listen at its joins, and if it bothers you, fill the pauses with room tone from the
main session. A session with too little pause in the chapter to measure says it could not be compared.

Each placed pickup is listed with how its speech differs from the speech around it (up to 8 seconds either side):
how much louder or quieter, and how much more or less low end, warmth, middle, presence and air. The program suggests
a **match**: a level change and up to five bands of equalisation over the pickup, which would leave its tone within a
fraction of a dB of the audio around it. **Before** and **After** play the pickup with a second either side, as
recorded and matched (After tries the match without keeping it). **Match it** keeps it as one edit, over the take,
which is not changed; the pickup is still placed and can still be verified. **Take the match back** returns it to how
it was recorded, as one more edit, and undo works as for any edit. A pickup with too little speech, or too little
speech around it, is not matched, and says why. The suggestion is measured, not heard: listen before keeping it, and
after.

### Room tone in the edit

- **Fill the selection with room tone** replaces a noise with room tone.
- **Seconds to add**, then **Add at the start**, **Add at the end** or **Add at the cursor**, for the pause ACX asks
  for at each end, or a longer pause.

The program matches the room tone to the level of the nearby pauses and pieces long stretches together from different
parts of your room tone; it warns if the same stretch would be heard twice. It needs room tone recorded at the
chapter's rate.

### Passages and issues

**Passages in the audio** lists the section's passages with where they are, **Go to it** and **Show the text**. A
passage the program could not place is marked **To check**.

**Issues marked while recording** lists the moments you marked with M: **Go to it**, **Listen from 2 s before**, and
**Dealt with**.

## Punch and roll, and pickups

Both record into the edit from the booth's input, so open the input in the booth first.

**Punch and roll** is for a misread you catch as you record. Put the cursor just before the mistake, set the
**Pre-roll** (3 seconds to start) and the **Crossfade**, and press **Punch and roll from** the cursor. The audio before
the cursor plays in your headphones; read on from where it stops. **Stop and put it in** places the new reading (the
booth's Stop key works too), or **Cancel** keeps the old one. The program then says whether the pre-roll's sound can be
heard in the new take.

A **pickup** replaces a stretch later, perhaps with a longer or shorter reading. Select the stretch, press **Record a
pickup of the selection**, read, and **Stop the pickup**. Before accepting it you can **Hear the first join**, **Hear
the second join**, **Hear it in place**, move its start or end, and set the crossfades. The program says how much
longer or shorter the section becomes. **Accept the pickup** places it, or **Keep the old reading**. A longer pickup
needs ripple on.

## Proof-listening

**Proof-listen** listens through a section's edit to find what needs fixing. The section needs an edit first.

| Key | What it does |
|---|---|
| K | Listen or pause |
| J | Back 5 seconds |
| L | On 5 seconds |
| I | Log a problem here |
| 1 | Normal speed |

The keys work anywhere on the Book tab except in a box. The speed can be 0.75 to 2.5 times; away from normal speed the
voice keeps its pitch. With **Following the text: on**, the passage you hear is marked and kept in view. The program
remembers where you stopped.

### Logging a problem

Press **I** when you hear it. The place is set half a second before the key, and **A problem at** opens:

- **What is it**: Misread, Words left out, Words added, Read twice, Mispronounced, Noise, Pacing, Performance, An edit
  can be heard, or Something else.
- **The words to read**, exactly as they should be heard, with the **Words just before** and **Words just after**
  filled in when the program finds them in the passage.
- **Note**, **How long it lasts** (0 for a point), **Listened by**, and whether to **Include a clip of it in the
  pickup packet**.

**Save the pickup**.

### The pickups

**Pickups** lists them, for this chapter or the whole book, by status and kind. A pickup is Open, Fix recorded, Fix
placed, Verified, Accepted as read, or Dismissed. For each:

- **Go and listen** (from 2 seconds before) and **Show the text**.
- **Record its fix**: opens the editor with the stretch selected, to record a pickup over it.
- **Verify: the fix sounds right**, once you have listened to the fix.
- **Accept as read...** or **Dismiss...**, each with a reason.
- **Reopen**, and **History**.

If the audio around a pickup is edited later, the pickup says it needs attention.

### Issues the program suggests

**Suggest issues to listen to** scans the chapter for mouth clicks, plosives, breaths louder than the speech, short
noises in pauses (a knock, a chair), clipping, pauses of 3 seconds or more, and cuts placed inside a sound (a word cut
off, or starting part-way). Each goes into **Pickups** as a suggestion, saying what was found and **Review required**.
Nothing is changed until you decide. Listen to each (**Go and listen**), then:

- **Accept: it needs fixing**: it stays open, to be fixed like any pickup (**Record its fix**, or in the editor).
- **Repair**: fixes it here as one edit: a click or clipped peaks rebuilt from the audio either side, a plosive
  softened, a breath lowered by 6 dB, a noise turned down to the room, or a long pause shortened to 2 seconds. It is
  then placed: listen, and **Verify** it. An abrupt cut has no repair here.
- **Dismiss...**, with a reason, when it is not a problem. Scanning again does not suggest it again.

At most 20 clicks (the loudest against the speech) and 20 plosives (the strongest) are suggested at a time, because a
chapter can have hundreds, most too quiet to notice. The page says how many were left out. To see more, press **Find
mouth clicks** or **Find plosives** in the editor, or scan again after repairing some: the next loudest take their
places. The other kinds are all suggested, however many there are.

Scanning again only adds what is new. A chapter is not approved while a suggestion waits to be reviewed. The scan
finding nothing does not mean the chapter is clean: it still needs listening. The **Status** list has **Review
required (suggested)** to show only these, and the pickup packet marks them too.

**Export the pickup packet...** writes the pickups shown into a new folder you choose: `pickups.csv` for a
spreadsheet, `pickups.txt` to read, and a short clip of each (3 seconds either side) in `clips`. It is for a narrator
recording the fixes somewhere else, or for a producer.

## Signing off

Under **Signoff**, fill in **Reviewed by**, **Role** and **Notes**, then **Approve** the chapter (or say it **needs
work**), and when every chapter is approved, **Approve the book**.

A chapter cannot be approved while a pickup in it is still to be dealt with. A signoff that was given before a later
edit, a new pickup or an accepted change says it no longer stands, and why.

## Mastering

**Master and deliver** opens **Mastering and delivery**.

A master is a chapter's edit made into one 24-bit mono WAV file at 44,100 Hz, ready for encoding. Masters are made
from the edit, never overwrite each other, and can be made again at any time; the unprocessed performance is always
one choice away.

**Presets**: without one, a master is the performance as edited. **Add a delivery preset** adds a high-pass filter at
80 Hz and a limiter at −4 dBFS (which leaves room under ACX's −3 dBFS for the MP3 encoding). **Change** a preset to set
whether it removes mains hum, its high-pass (20 to 300 Hz), noise reduction, expander, equalisation, compressor,
de-esser, gain and limiter ceiling; they run in that order. **Equalisation** has up to five bands, each Off, a low
shelf (everything below its frequency raised or lowered), a peak (a band around its frequency; a higher width number
is narrower) or a high shelf (everything above), by −15 to +15 dB. **Remove mains hum** looks in the approved room tone for the hum of the mains
supply (50 or 60 Hz, and its harmonics: the buzz of a ground loop or a nearby power supply). Where it finds some, it
removes only those frequencies, each with a narrow notch, and the section names them, both in the suggested level and
once mastered; where it finds none, it changes nothing at all, and says so. Hum heard only in the takes and not in the
room tone is not found: record the room tone with everything set up as for the reading. The **noise reduction** learns the room's steady noise (fans, hiss, a computer) from the room tone you
recorded and approved for this setup, and lowers it by no more than the amount you set; speech well above the noise is
left as it is. The **expander** gently lowers the gaps between phrases, opening a set number of dB above the room
tone. These three need an approved room tone at the chapter's sample rate; without one they do not run, and the
section says so. They cannot remove sudden sounds (a door, a car), and too much reduction can make a voice sound thin or watery:
when it turns the voice itself down by more than 1 dB the section is marked for listening. **The book is
mastered with** chooses the book's preset, and each section can have its own.

**Sections** lists each section's state (No recording yet, Not mastered yet, Mastered, or Changed since it was
mastered) and its measured level, peak and room tone. For each:

- **Master** (or **Master again**).
- **Suggest the level**: proposes a gain to bring the section near −20 dB RMS, ACX's usual target, says how much the
  limiter would then do and what happens to the room tone (as recorded and after any noise reduction), and names
  anything that needs you. **Use this level**
  takes it.
- **Listen as mastered** and **Listen unprocessed**. While listening as mastered you can match the level to the
  unprocessed performance for a fair comparison, and bypass each stage of the preset.

**Master every section that needs it** masters them all.

## Making the package for ACX

The package is the set of MP3 files you upload, made from the masters.

**The package** says whether it is ready: nothing stops it; it can be made but some things still need you to confirm
them; or something stops it. It lists the files in listening order, the retail sample (kept apart), what stops the
package, and what is worth fixing.

- **A section over 120 minutes** is too long for one file. **Suggest where to split** proposes pauses to split at;
  each part after the first needs a spoken heading recorded for it ("Chapter 12, part 2").
- **The cover**: **Choose the cover...** (JPEG, PNG or TIFF). It is checked: square, at least 2400 by 2400 pixels,
  RGB colour of at least 24 bits (not CMYK), at least 72 dpi, at most 8 MB. A line that says **Fails** stops the
  package. **Warning** does not: the picture has transparency, or does not say its dpi. **Look** lines are for you to
  judge. **Leave the cover out** makes the package without one; the picture stays in the project.
- **What you confirm**: your name, then that you listened to the credits, looked at the cover, checked the names,
  listened to the sample, and listened to each part's start. A confirmation goes out of date when what it covered
  changes.

**Make the package** encodes the masters with the LAME MP3 encoder (44.1 kHz, 192 kbps constant bit rate, mono), then
checks every MP3 it actually wrote. **Cancel** stops it. It ends in one of three ways:

- **Ready to upload**.
- **Made, but incomplete**: something still needs you. The folder's name ends in "incomplete", with an
  `INCOMPLETE.txt` saying what.
- **Not delivered**: a file fails a check. The files stay in `exports\staging` and the problem is listed, with
  **Listen here**.

Each package is a new numbered folder in `exports\delivery`, holding the MP3s (`01 Opening Credits.mp3` and so on),
the cover, the check report (as text and JSON) and a manifest listing every file and checksum. An unchanged chapter is
copied exactly into a new package, and an earlier package is never changed. **Open the folder** shows it.

For uploading to ACX, read **Handing the book to ACX**, installed with the program: upload the MP3s exactly as they are, the
opening credits first, then the sections in order, the closing credits, the sample and the cover. Opening and saving
an MP3 in another program encodes it again and undoes the check.

## Checking audio files

The **Check files** tab checks finished WAV and MP3 files against ACX's requirements, whatever recorded them. Nothing
is changed and nothing leaves the computer.

1. **Add files...** (Ctrl+O) or **Add a folder...** (Ctrl+Shift+O), or drop them on the window.
2. Choose **How to check them**:
   - **Each file on its own**: a WAV is checked as a lossless master, an MP3 as a file to upload.
   - **As one book**: every file is a file to upload, and the list's order is the listening order (**Up**, **Down**).
     Give each a **Role**: Opening credits, Section (chapter), Closing credits, or Retail sample. The program never
     guesses roles from file names; **Mark the rest as sections** does the rest at once.
3. **Check**. A long check can be cancelled.

The result starts with a verdict: Passes every check; Passes, with warnings to consider; No check failed, but some need
a person to listen or decide; or Not ready: some checks failed. Then the counts, and each file with its format, rate,
channels, length and size.

**Show the checks** for a file lists its findings, problems first: what was found, what was expected, where, and what
to do, with **Listen** to hear that place (with a second either side). **Play from the start** plays its first 30
seconds; Escape stops. **The book as a whole** lists the checks of the whole set.

**Save the report as PDF...** or **Save as JSON...**. If a file changes after it was checked, the program says so and
offers **Check again**, and does not save a report of the old results.

## ACX's requirements, as the program checks them

These come from ACX's published requirements, read on 27 November 2026 (the cover's on 22 December), and are kept in
the program as a versioned profile (2026.12.22). Every report names the profile and the measurement version it used.

| What | ACX asks |
|---|---|
| File type | MP3, judged by its contents, not its name |
| Sample rate | 44,100 Hz |
| Bit rate | 192 kbps or more, constant (CBR) |
| Level (RMS) | Between −23 and −18 dB RMS (aim near −20) |
| Peak | No higher than −3 dBFS |
| True peak (between samples) | A warning, not a failure, when every sample is within −3 dB but the waveform between them rises over it |
| Noise floor | −60 dB RMS or lower |
| Room tone at the start and end | At least about 1 second, no more than 5 |
| Length | 120 minutes at most per file |
| Channels | All mono or all stereo |
| Credits | Opening and closing credits, each a file of its own |
| Retail sample | 5 minutes at most |
| Cover | Square, at least 2400 by 2400 pixels and 72 dpi, RGB of 24 bits or more, JPG, PNG or TIF, at most 8 MB |

Some checks need a person: that the spoken headings match, that the credits are right, that the sample is suitable,
that the sound is clean. The program marks them Review required, never Pass. `docs/checks.md` lists every rule.

The program's measurements have not yet been checked against files ACX has accepted. Until they are, treat a value
within about 0.1 dB of a limit as on the limit.

## The book's folder, backups and moving it

| In the book's folder | What it is |
|---|---|
| `project.json` and `project.journal` | The book, and the changes not yet folded into it. Keep them together. |
| `manuscript\` | Each imported manuscript, exactly as it was |
| `takes\` and `roomtone\` | Every recording. The largest part, and the part you cannot make again. |
| `repairs\` | Short stretches the editor rebuilt (Repair the selection). Small; keep them with the takes. |
| `references\` | Clips attached to notes |
| `edits\peaks\` and `edits\spectro\` | The waveforms and spectrograms, which can be made again |
| `masters\` | The masters, which can be made again |
| `exports\delivery\` | Every package |
| `.lock` | Present while the book is open |

**To back up a book**, close it in the program and copy the whole folder, to more than one place. `edits\peaks`,
`edits\spectro` and `masters` can be left out. Do not let a cloud service sync the folder while you record.

**To move a book**, close it and move the folder. Everything inside is found by its place in the folder, so it opens
as it was. Open it once from its new place so the recent list follows it.

The **Keeping a book safe** guide, installed with the program, says more.

## When something goes wrong

- **The program or the computer stopped.** Open the book again. Every change is kept; a change cut off halfway is
  left out and reported. A take that was recording is recovered into a copy (its name ends in "recovered"), with the
  passages marked before it stopped, and the book's page says how much was recovered. The original file is kept as it
  was.
- **The microphone was unplugged, or stopped.** The take ends and keeps everything up to that moment. Open the input
  again under **Input, output and keys** and carry on.
- **A very long take.** One take can hold 4 GB: about 8 hours at 48 kHz, or 2 hours at 192 kHz. The booth warns in the
  last ten minutes. A take that reaches the limit stops and keeps everything; start another to go on.
- **The disk is filling up.** The book's page and the booth warn when there is less than an hour of recording left,
  and again under ten minutes. A take that reaches a full disk stops and keeps what it recorded. Changes not saved yet
  are kept and saved once there is room. Mastering and the package say beforehand if they will not fit, and stop
  without losing anything if the disk fills. Never delete takes to make room.
- **Files are missing from the book's folder.** The book's page names them. Nothing is changed to hide it: put them
  back from a backup.
- **The book is open somewhere else.** Close it there. If that program stopped, Windows lets the book go.
- **Mastering or the package was stopped.** The masters already made are kept, and a package carries on from the
  files it had finished.

## The keyboard and screen readers

Everything in the window can be done with the keyboard. Each screen has one main heading with sections under it, every
state is said in words (never by colour alone), and the status line announces each result once. The booth's,
editor's and proof-listening keys are listed beside their buttons. The reader has a high-contrast and a dark colour
scheme, and its text goes up to 40 pixels.

## Privacy: what stays on your computer

The program connects to nothing: no account, no internet, no telemetry. Your books are where you put them. The program
keeps only your list of recent books and the booth's settings, in `%APPDATA%\com.openstageauthor.narrate`.

## What is not built or not tried yet

Not built, and not in this version:

- Speech recognition or lining up the text and audio automatically.
- Destinations other than ACX.
- More than one narrator in a book.
- Importing a PDF manuscript; spectral repair.
- A version for Macs with Intel processors.
- A Settings screen.

Built and tested by the program's own tests with generated audio, but **not yet tried by a person**:

- Recording with real microphones and audio interfaces, monitoring, a foot pedal, and room tone in a real room.
- Punch and roll and pickups on a real reading, and proof-listening by a second listener.
- A book recorded in the booth with a real voice and taken through to the package, and a cover through ACX's own upload.
- The program's measurements, checked against files ACX has accepted.
- Windows 10, a clean install on a standard account, a screen reader, high contrast and large Windows text sizes, and
  an unplugged real microphone.

The noise and hum reduction, and the click, plosive and breath repairs, have been measured on real narration. One
listener compared some of them and heard no change to the voice; no second listener has judged them yet. Listen to each
repair before you keep it.

The installer and updating over an earlier version have been tested on Windows 11.
