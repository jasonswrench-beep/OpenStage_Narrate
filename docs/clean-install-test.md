# Clean-install and offline test (checklist 2.06)

**State: prepared, not run.** It needs a Windows computer (or a Windows Sandbox or virtual machine) that has never
had a development tool installed, and a standard (not administrator) Windows account.

What is already known from development builds: the window's content policy allows it to contact only itself (its
own `fetch` is refused, as was seen while testing), the program makes no network requests of its own, and it has no
account or sign-in. The installer is per user (no administrator rights) and brings WebView2 if Windows 10 lacks it.

## Steps

1. Build the installer from a tagged commit (the release rules: commit everything, tag, then build; signing only from
   the tagged commit). `npx tauri build` in `app/` makes the NSIS installer.
2. On the clean computer, signed in as a **standard user**, **with the network cable out or Wi-Fi off**, run the
   installer. Note any prompt.
3. Open OpenStage Narrate from the Start menu. Then, each time noting what happens:
   - **Single file**: add one MP3, check it, open its findings, press **Listen**.
   - **Batch**: add a folder of at least ten chapters (the comparison set from
     [audio-lab-comparison.md](audio-lab-comparison.md) will do), check them.
   - **Cancellation**: add a long file (`narrate-proto fixtures DIR --large` makes a 30-minute one) and press
     **Cancel** partway.
   - **Unsupported input**: add a text file renamed `.mp3`, an empty file and a cover picture by dropping them.
   - **Report export**: save the PDF and the JSON to Documents; open the PDF in the computer's PDF reader and, if
     possible, with NVDA.
   - **A changed file**: after a check, replace one file and come back to the window.
4. Uninstall from Settings, Apps. Check that the program's folder is gone.
5. Write down the Windows version, the account type, and every step's result in
   [TESTING-TODO.md](../TESTING-TODO.md), then tick 2.06.
