# OpenStage Narrate: the cover picture and the copyright

These steps were checked against the code of OpenStage Narrate on `main` (commit `113ec44`, version 0.0.4), and the
copyright field added on 9 December 2026 (commit `3488e6b`), which is not yet released. The cover
steps come from reading the code; the copyright steps were also tried in a development build.

**Narrate has a cover feature.** You add a cover picture in the **Mastering and delivery** panel. Narrate checks its
size and format and puts a copy in the package.

**Copyright: from the next version, Book details has a Copyright field.** The released 0.0.4 has none. The line you
type is said in the suggested closing credits; an audiobook has no copyright page. See "Set the copyright line" below.

## Before you start

The **Master and deliver** button appears only after you have imported the book's manuscript into the project.

## Add or change the cover picture

1. Open OpenStage Narrate.
2. Click the **Book** tab.
3. Open your project.
4. Click **Master and deliver**. The **Mastering and delivery** panel opens.
5. Scroll down to the heading **The package**, then to its heading **The cover**. With no picture yet, it says
   "No cover picture yet."
6. Click **Choose the cover...**. (If a cover is already there, the button says **Choose another cover...**.)
7. In the window **Choose the cover picture**, pick a JPEG, PNG or TIFF picture and click **Open**.
8. The panel says "Cover added." Under **The cover** it now shows the picture's name and the copy Narrate keeps in the
   project, in its `references` folder. The original picture is not changed or moved.
9. Read the lines under **The cover**:
   - **Passes**: a check the picture meets.
   - **Fails** (after 0.0.4; a warning before): something ACX refuses, for example it is smaller than 2400 by 2400
     pixels, not square, CMYK, under 72 dpi, or over 8 MB. The package cannot be made until you choose another picture
     or click **Leave the cover out**.
   - **Warning**: worth fixing, but it does not stop the package: the picture has transparency, or does not say its dpi.
   - **Look**: things only a person can judge, such as that it shows the title and the author's name, matching the
     credits; that the text is sharp; and that it has no Audible logo, barcode, website, price or watermark.
10. Under **What you confirm**, type your name in **Your name, for what you confirm** (only needed once).
11. Beside "Look at the cover: ...", click **I looked at the cover**. It then says
    "Confirmed by" and your name.

To change the cover later, repeat steps 4 to 11 and click **Choose another cover...**. A new cover undoes the earlier
confirmation: the line says "Confirmed before, but it has changed since." Look again and click **I looked at the
cover** again.

If you add no cover, **Worth fixing** says "no cover picture has been added, so its size and format are not checked".
That is a warning, not a stop.

## Where the cover ends up

When you make the package (under **Make the package**, at the bottom of the same panel), Narrate copies the cover beside the
audio files, named `cover.jpg`, `cover.png` or `cover.tif`. You still upload the cover to ACX yourself.

## Set the copyright line (after 0.0.4)

1. On the **Book** tab, with your project open, click **Book details**.
2. In **Copyright (optional)**, type the line as you will say it, for example "Copyright 2026 by the author".
3. Click **Save the details**.
4. If the book has no credits yet, under **Steps to get ready** click **Add the credits to the outline**.
5. In the outline, click **Closing Credits**. The box **Suggested words to read** ends with your copyright line, just
   before "The end."
6. Record the closing credits. If you change the line after confirming the credits, the package panel asks you to
   listen to them again: click **I listened to the credits** once you have.

## Where this comes from in the code

- The cover block and its buttons: `packageBlock()` in `app/src/deliver.ts`.
- The **Master and deliver** button and the panel heading: `deliverToggleButton()` and `deliverPanel()` in
  `app/src/deliver.ts`.
- The picker window: `deliver_cover` in `app/src-tauri/src/deliver.rs`.
- Copying into the project: `set_cover` in `core/src/project/assets.rs`.
- The cover rules: `"cover"` in `core/profiles/acx.json`, checked by `core/src/cover.rs`.
- The cover in the package: `core/src/project/delivery.rs`.
- The credits: `addCredits()` in `app/src/book.ts`; the suggested words, `creditsWords()` in `app/src/bookview.ts`.
- The copyright field: `detailsForm()` in `app/src/book.ts`; the closing credits, `creditsWords()` in
  `app/src/bookview.ts`; kept as `copyright` in the manifest (`core/src/project/model.rs`).
