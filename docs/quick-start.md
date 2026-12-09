# Quick start: from manuscript to ACX files in OpenStage Narrate

This guide takes you from a manuscript to the MP3 files ACX asks for, in the order you will do it. Each step is told
in full in [the user guide](user-guide.md). Everything happens on the **Book** tab, and everything about the book is
kept in one folder.

You need a Windows computer, a microphone, headphones, the manuscript as Word (.docx), EPUB, Markdown or plain text,
and the cover picture.

## 1. Make the book

Open **OpenStage Narrate**. On **Book projects**, type the **Book title** and choose **Make a new project...**, then a
folder to keep it in (Documents is fine). The program makes the book's own folder inside it, named after the title.

## 2. Bring in the manuscript

Choose **Import the manuscript...**, or drop the file on the window. The preview shows the chapters the program found.
Nothing is saved until you press Import.

- Aim for one row per chapter: **Merge with next** joins two rows; to start a chapter the program missed, choose its
  first passage in the text and press **Start a section at the chosen passage**.
- Give each row its **Role** (Front matter, Chapter or section, Back matter...).
- Look at **To look at before recording**: tables, footnotes and pictures a narrator must decide how to read.

Press **Import**.

## 3. Get it ready to record

The book's page lists **Getting the book ready to record**. Follow it:

1. **Book details**: the title, author and narrator, and a copyright line if you want one. **Save the details**.
2. **Add the credits to the outline**: ACX asks for opening and closing credits as files of their own. The credits
   sections suggest the words to read.
3. **Lock the text for recording**, once the text is approved.

Add notes as you prepare: in the text, choose a passage and **Add a note to this passage** (a pronunciation, a
character, a point of view), with a clip of how a name is said if you have one.

## 4. Set up the booth and record room tone

**Open the recording booth**. Under **Input, output and keys**, choose your **Microphone or interface**, the
**Channel** it is on, **24-bit**, and your **Headphones**, then **Open the input**.

Speak at your reading level and watch the meter: it says the peak and level in words, and warns above −3 dBFS.

Press **Record room tone**, sit still and quiet for about a minute, then **Stop**. Listen to it in **Room tone** and tick
**I listened to it: it is clean room tone to use**.

## 5. Record

Choose a chapter in the **Outline**, and the passage you start at. Then, with the keys:

| Key | |
|---|---|
| R | Record this section |
| P | Pause, and carry on |
| S | Stop |
| M | Mark an issue to fix later |
| N | Next passage (marks it as starting now) |

Read from the text under the booth. Stopping keeps the take; a take is never changed or overwritten. Record each
chapter the same way. **Takes of this section** lists them, with **Listen**.

## 6. Edit

**Edit the audio**, then **Make the chapter's edit from these takes**. In the waveform, Shift with the arrow keys
selects, **Delete** removes, **S** splits, and **Space** listens. Fix a misread:

- with **Punch and roll**: put the cursor just before it and read on as the lead-in ends (the booth's input must be
  open);
- later, by selecting it and **Record a pickup of the selection**, hearing both joins before you **Accept the pickup**.

**Add at the start** and **Add at the end**, under room tone, give each chapter the pause ACX asks for at each end.
Every edit can be undone, even after closing the book.

## 7. Proof-listen

**Proof-listen** plays the chapter beside its text. **K** listens and pauses, **J** and **L** go back and on 5
seconds, and **I** logs a problem where you heard it: say what it is and the words as they should be heard. Faster
speeds keep the voice's pitch.

Fix each pickup with **Record its fix**, listen, and **Verify: the fix sounds right**. When nothing is left to deal
with, **Approve** the chapter under **Signoff**.

## 8. Master and deliver

**Master and deliver**:

1. **Add a delivery preset** (a high-pass filter and a limiter at −4 dBFS), then **Suggest the level** for each
   chapter and **Use this level**: ACX asks for −23 to −18 dB RMS, and the program aims near −20.
2. **Master every section that needs it**, and listen to them with **Listen as mastered**.
3. **Choose the cover...**, and confirm what you listened to and looked at under **What you confirm**.
4. **Make the package**. It makes the MP3s (44.1 kHz, 192 kbps, mono) and checks each file it wrote.

When it says **Ready to upload**, **Open the folder**. The files are numbered in listening order. Upload them to ACX
exactly as they are; the guide **Handing the book to ACX**, installed with the program, says how.

## Keep it safe

Close the book and copy its whole folder to another drive now and then. The takes are the part you cannot make again.
**Keeping a book safe**, installed with the program, says more.

## Already have finished files?

The **Check files** tab checks WAV and MP3 files from any recorder against ACX's requirements: add them, choose **As one
book**, give each a role, and **Check**. Each finding says what was found, what ACX expects, and where to listen.
