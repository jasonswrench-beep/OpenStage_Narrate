# Keeping a book safe: backup and recovery (checklist 8.06)

A book in OpenStage Narrate is one folder. Everything that belongs to the book is inside it: the manuscript, every
recording, every edit, the masters and every delivery. Nothing is kept online, and nothing about the book is kept
anywhere else on the computer. This page says how to back the folder up, how to move it, and what the program does
after a crash, a full disk or a missing file. Where it says something was tested, the record of the test is in
`docs/phase-08-evidence.md` in the program's source code, under the checklist number given.

## What is in the folder

| In the folder | What it is | If it were lost |
|---|---|---|
| `project.json` | The book: its outline, notes, takes, edits, pickups, signoffs, masters | The book cannot be opened. **Essential** |
| `project.journal` | Changes made since the last save | The last few changes. Keep it with `project.json` |
| `manuscript/` | Each imported manuscript, byte for byte, and its passages | The text you read and recorded against. **Essential** |
| `takes/`, `roomtone/` | Every recording, never changed once made | The recordings themselves. **Essential, and the largest part** |
| `repairs/` | Short stretches the editor rebuilt from the audio either side, never changed once made | The repairs kept in the edits. **Essential**, but small |
| `references/` | Pronunciation clips and other reference audio you added | Those clips |
| `edits/` | `edits/peaks/` and `edits/spectro/` are the waveform and spectrogram drawing caches | Nothing: it is made again when needed |
| `masters/` | Each chapter master (WAV) | Nothing that cannot be made again from the takes and edits, but mastering takes time |
| `exports/` | `exports/delivery/` holds every package you made, each in its own numbered folder | The files you uploaded. Keep at least the delivery you uploaded |
| `reports/` | Pickup packets and other reports | Those reports |
| `.lock` | Held while the book is open | Nothing: it is made again on opening |

How much room it takes: a recording is about 494 MB per hour of audio (48 kHz, 24-bit, one channel; 16-bit takes
half). Masters take about as much again. Each delivery adds about 85 MB per finished hour, and every delivery holds
every file. An eight-hour book with its masters and one delivery measured about 8.6 GB.

## Backing up

1. **Close the book first** (Close project), or close the program. While a book is open its folder is held, and a
   copy made then can catch a change half written. The program protects the book itself from that, but a backup made
   of a closed book is simply whole.
2. **Copy the whole folder** to another drive: an external drive, a second internal drive, or a folder your cloud
   storage program copies. Copy the folder, not some of its contents.
3. **Keep more than one copy, on more than one device.** A copy on the same drive does not survive that drive
   failing. Back up at the end of each recording day; recordings cannot be made again without you.
4. **Check a backup now and then** by opening the copy (Open a project..., then choose the copied folder). It should
   open showing your latest work, with nothing reported missing.

If space is short, `edits/peaks/` and `edits/spectro/` can be left out of a backup, and so can `masters/` (master again after restoring).
Never leave out `takes/`, `roomtone/`, `repairs/`, `manuscript/`, `project.json` or `project.journal`.

Do not let a cloud storage program sync the folder **while the book is open and you are recording**: it reads files
as they are being written, and on a full or slow disk it competes with the recorder. Pause it, or copy to it after
the session.

## Moving a book to another folder, drive or computer

Close the book, copy or move the whole folder, and open it from its new place with **Open a project...**. Every path
inside the book is relative to its folder, so it opens as it was, with its takes, masters and deliveries. The list of
recent books on the start screen still names the old place until you open the book from the new one.

Tested: a book copied while the program had been killed, with a change not yet saved, opened in its new folder with
that change, and made its next package from its own earlier delivery; the original was untouched
(`docs/phase-08-evidence.md`, 8.03).

## When something goes wrong

### The program stopped (a crash, a power cut, it was ended in Task Manager)

Open the book again. The program puts it back as it was at the moment it stopped:

- **Changes are not lost.** Each change is written to `project.journal` and stored on the disk before it is made, so
  opening replays any change that was not yet saved. A change cut off halfway by the crash is left out, and the
  opening says so.
- **A take that was being recorded is recovered.** The book's page shows **Recovered after the program stopped**:
  how much of the take was recovered into a copy (`takes/t-41-recovered.wav`). The original file is kept as it was,
  and the passages you marked before it stopped are kept. Listen to it, then keep it or **Set it aside**.
- **Mastering that was stopped** keeps every master finished before it stopped. Master again to make the rest.
  A master the stop cut off halfway stays in `masters/` under its own name; it is not part of the book and is never
  used. Delete it from the folder if you need the space, with the book closed.
- **A package that was stopped** is kept in `exports/staging/`. Make the package again: the files already finished
  are kept, and only the rest are made. Earlier deliveries are never changed.

Tested by killing the program without warning while it saved, recorded, mastered and made a package
(`docs/phase-08-evidence.md`, 8.03).

### The disk filled up

The program warns before it happens: the book's page, the booth and the delivery panel say when the disk is getting
full and how many minutes of recording are left.

If it does fill:

- **While recording**, the take stops by itself and keeps everything recorded up to that moment.
- **Changes you make** are kept in the journal. The book's page says **Not saved yet** and saves them with your next
  change once there is room.
- **Mastering and making the package** stop and say why. Nothing already made is lost.

Make room (on that drive, not inside the book's folder: never delete takes to make room), then carry on. Tested on a
small drive filled for real (`docs/phase-08-evidence.md`, 8.03).

### The microphone was unplugged or stopped

The take ends, keeps what was recorded, and the status line says the input stopped. Plug it back in, open the input
again under **Input, output and keys**, and record the rest. Tested with the program's test signal; not yet with a
real microphone.

### "This project is already open in another window or program"

Only one window can change a book at a time. Close the other window. If no other window is open, the program that
had it may still be closing; wait a moment and open it again. Windows lets go of a book when the program that had it
ends, even after a crash.

### "Missing from the project's folder"

The book names a file that is not in its folder: usually a recording or master deleted or moved by hand, or a backup
that left something out. The program reports it and changes nothing to hide it. Put the file back from a backup
(same name, same place in the folder). A missing master can also be made again by mastering that section.

### "Not saved yet"

The disk is full (above). Your changes are kept and will be saved.

## Updating and uninstalling the program

- **Updating**: run the new version's installer. Your books are never inside the program's folder, so an update
  does not touch them, and your list of recent books and booth settings are kept. Close the program first. A book
  made in an older version opens in a newer one; a newer version can change a book's format when it opens it, and an
  older version then refuses it rather than misreading it. Back up before updating. Tested from 0.0.1 to 0.0.2
  (`docs/phase-08-evidence.md`, 8.06).
- **The version already installed**: the installer asks what to do with it. Either choice keeps your books. With
  "Uninstall before installing", the older version's uninstaller opens first: leave "Delete the application data"
  unticked to keep your list of recent books and booth settings (your books are not affected either way).
- **If the update fails**: when the installer says OpenStage Narrate could not be updated, the old program is still
  in place and works, and Settings, Apps still shows its version. Restart the computer, then run the installer
  again. If it first asks to Abort, Retry or Ignore because a file could not be written, Ignore lets it try again
  for half a minute and then explain; Abort stops at once. Neither touches your books.
- **Uninstalling** removes the program, its shortcuts and its entry in Settings, Apps. It keeps your books and your
  settings (in `%APPDATA%\com.openstageauthor.narrate`). Delete that folder too only if you want the recent list
  and booth settings gone.
