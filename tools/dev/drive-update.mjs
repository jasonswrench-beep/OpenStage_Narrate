import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { installByPages } from "./installer-pages.mjs";
import { compareBooks } from "./same-book.mjs";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklist 8.06: a version update of the installed program. Installs the older installer (silently, per user),
// opens a book in it and changes it, closes it, installs the newer installer over it, and checks that the program,
// its encoder, its saved settings and the book all came through; then uninstalls. PASS or FAIL for each check, and a
// report. Both installers must come from tools/build-installer.ps1 (a clean, tagged commit each).
//
// The book: `narrate-project demo-book FOLDER` (generated audio; nobody is recorded). The program is started with a
// fresh WebView2 data folder (the page cannot remember an open booth; no input device is listed) and a DevTools port,
// on the second screen. Nothing is played. The script refuses to run if the program is already installed, and puts
// the owner's recent list back at the end.
//   node tools/dev/drive-update.mjs OLD-SETUP NEW-SETUP OLD-VERSION NEW-VERSION PROJECT PORT REPORT.json [--open]
// With --open, the newer version is installed while the older one is open on the book, a change just made and every
// section being mastered (a book of an hour or more, so mastering is still running): the installer closes the
// program, and the book must come through with that change, its takes, and its finished masters whole. With
// --open-idle, nothing is running when the update starts: the program must save the book as the installer closes it.
// With --pages, the newer version is installed with the program closed, through the installer's own pages instead of
// silently (installer-pages.ps1 reads and presses them, the window on the second screen); the pages are recorded.
// "Already Installed" is left at "Uninstall before installing", or with --pages-keep set to "Do not uninstall".

const [oldSetup, newSetup, oldVersion, newVersion, project, port, out, flag] = process.argv.slice(2);
const open = flag === "--open" || flag === "--open-idle";
const byPages = flag === "--pages" || flag === "--pages-keep";
const keepOld = flag === "--pages-keep";
let pagesSeen = null;
const idle = flag === "--open-idle";
const installDir = join(process.env.LOCALAPPDATA, "OpenStage Narrate");
const exe = join(installDir, "openstage-narrate.exe");
const appData = join(process.env.APPDATA, "com.openstageauthor.narrate");
const recentFile = join(appData, "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-update-webview-${process.pid}`);
// Each start gets its own DevTools port and WebView2 folder: a closed program's web view can outlive it for a moment,
// and the script must never talk to that one.
let starts = 0;
const desktopLink = join(process.env.USERPROFILE, "Desktop", "OpenStage Narrate.lnk");
const startLink = join(process.env.APPDATA, "Microsoft", "Windows", "Start Menu", "Programs", "OpenStage Narrate.lnk");
const NOTE = "Added by the update test in the older version.";
const NOTE_OPEN = "Added by the update test just before the update, with the program open.";
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const sha = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const walk = (dir) => {
  const list = [];
  const go = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) go(p);
      else list.push(p);
    }
  };
  if (existsSync(dir)) go(dir);
  return list;
};
const hashes = (dir) => Object.fromEntries(walk(dir).filter((f) => basename(f) !== ".lock").map((f) => [f.slice(dir.length + 1), sha(f)]));
const ps = (command) => execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
/** The program's entries in Settings, Apps (this user's uninstall keys). */
const entries = () => {
  const json = ps(`@(Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.DisplayName -eq 'OpenStage Narrate' } | Select-Object DisplayName, DisplayVersion, Publisher, UninstallString) | ConvertTo-Json -Compress`);
  if (!json) return [];
  const v = JSON.parse(json);
  return Array.isArray(v) ? v : [v];
};
const fileVersion = (path) => ps(`(Get-Item '${path.replace(/'/g, "''")}').VersionInfo.ProductVersion`);
const linkTarget = (path) => ps(`(New-Object -ComObject WScript.Shell).CreateShortcut('${path.replace(/'/g, "''")}').TargetPath`);
const installed = () => (existsSync(installDir) ? readdirSync(installDir).sort() : []);
const EXPECTED = ["LAME-COPYING.txt", "LAME-SOURCE.txt", "LICENSE.txt", "NOTICE.txt", "libmp3lame.dll", "openstage-narrate.exe", "uninstall.exe"];
// Guides ship from 2026-12-05 on (app/src/guides.ts), the quick start and user guide after 0.0.3; an installer from
// before has only the files above.
const GUIDES = ["Handing the book to ACX.html", "Keeping a book safe.html", "Quick start.html", "User guide.html"];
const asExpected = () => EXPECTED.every((f) => installed().includes(f)) && installed().every((f) => EXPECTED.includes(f) || GUIDES.includes(f));

// ---- The program --------------------------------------------------------------------------------------------------

let proc = null;
let ws = null;
let id = 0;
const pending = new Map();
const send = (method, params = {}) => new Promise((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expression) => {
  const d = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (d.result.exceptionDetails) throw new Error(JSON.stringify(d.result.exceptionDetails).slice(0, 400));
  return d.result.result.value;
};
const inv = async (cmd, args) => {
  const r = await ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})}).then(r => JSON.stringify(r ?? null), e => "ERROR " + e)`);
  if (r.startsWith("ERROR")) throw new Error(`${cmd}: ${r}`);
  return JSON.parse(r);
};
const until = async (expr, ms) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const click = (words) => ev(`(() => { const b = [...document.querySelectorAll("button")].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);

/** Starts the installed program and waits for its page; the book is offered first on the start screen. */
async function start() {
  mkdirSync(appData, { recursive: true });
  const list = existsSync(recentFile) ? JSON.parse(readFileSync(recentFile, "utf8")).filter((p) => p !== project) : [];
  writeFileSync(recentFile, JSON.stringify([project, ...list], null, 2));
  const thisPort = Number(port) + starts;
  const folder = join(webview, String(starts++));
  proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: folder, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${thisPort}` }, stdio: "ignore" });
  ps(`Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 860, 0x0014) | Out-Null`);
  let targets = [];
  for (let i = 0; i < 120 && !targets.some((t) => t.type === "page"); i++) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${thisPort}/json`)).json();
    } catch {}
    await wait(250);
  }
  ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (pending.has(d.id)) {
      pending.get(d.id)(d);
      pending.delete(d.id);
    }
  };
  await wait(1000);
  await ev(`document.getElementById("tab-book").click()`);
}

async function openBook() {
  const opener = `Open ${basename(project)}`;
  if (!(await click(opener))) throw new Error(`no "${opener}" button on the start screen`);
  if (!(await until(`!!document.querySelector(".reader .passage")`, 60000))) throw new Error("the book did not open");
  return (await inv("book_view")).project.manifest;
}

/** Closes the book by the page's button and the program by its window, as a person would. */
async function quit() {
  await click("Close project");
  await wait(500);
  ps(`(Get-Process -Id ${proc.pid}).CloseMainWindow() | Out-Null`);
  for (let i = 0; i < 100 && proc.exitCode === null; i++) await wait(100);
  try {
    ws.close();
  } catch {}
  return proc.exitCode !== null;
}

/** Runs an installer silently and waits for it (NSIS installers run in place). */
const install = (setup) => {
  const t = Date.now();
  execFileSync(setup, ["/S"], { stdio: "ignore" });
  return (Date.now() - t) / 1000;
};

/** The uninstaller copies itself away and returns at once: wait up to 30 s for the folder, the shortcuts and the entry. */
async function uninstall() {
  const t = Date.now();
  execFileSync(join(installDir, "uninstall.exe"), ["/S"], { stdio: "ignore" });
  const gone = () => !existsSync(installDir) && !existsSync(startLink) && !existsSync(desktopLink) && entries().length === 0;
  while (Date.now() - t < 30000 && !gone()) await wait(250);
  return (Date.now() - t) / 1000;
}

// ---- The test -----------------------------------------------------------------------------------------------------

try {
  if (existsSync(installDir) || entries().length) throw new Error(`OpenStage Narrate is already installed (${installDir}): uninstall it first; this test does not touch an existing install`);

  // The older version.
  const s1 = install(oldSetup);
  check(`${oldVersion} installs silently, per user`, existsSync(exe), `${s1.toFixed(1)} s`);
  check(`${oldVersion}: the program and its files`, asExpected(), installed().join(", "));
  check(`${oldVersion}: the program's own version`, fileVersion(exe) === oldVersion, fileVersion(exe));
  const e1 = entries();
  check(`${oldVersion}: one entry in Settings, Apps, with its version`, e1.length === 1 && e1[0].DisplayVersion === oldVersion, JSON.stringify(e1));
  check(`${oldVersion}: Start menu and desktop shortcuts to the program`, existsSync(startLink) && existsSync(desktopLink) && linkTarget(startLink) === exe && linkTarget(desktopLink) === exe);

  await start();
  const m1 = await openBook();
  const chapter = m1.sections.find((s) => s.spoken_heading.startsWith("Chapter"));
  const place = { section: chapter.id, block: chapter.blocks[Math.min(2, chapter.blocks.length - 1)], offset: 0 };
  const lastPlace = { section: chapter.id, block: chapter.blocks[Math.min(4, chapter.blocks.length - 1)], offset: 0 };
  await inv("book_apply", { op: { op: "add_note", kind: { kind: "general" }, applies_to: { to: "book" }, text: NOTE, reference: null, link: null } });
  await inv("book_apply", { op: { op: "set_reading", position: place } });
  const before = (await inv("book_view")).project.manifest;
  check(`${oldVersion}: the book opens and takes a note and a reading place`, before.notes.some((n) => n.text === NOTE) && JSON.stringify(before.reading) === JSON.stringify(place), `${before.sections.length} sections, ${before.takes.length} takes`);
  const d1 = await inv("deliver_view");
  check(`${oldVersion}: the encoder beside the program is found`, d1.encoder?.found && d1.encoder?.version === "3.100", JSON.stringify(d1.encoder));
  const takesBefore = Object.entries(hashes(project)).filter(([f]) => f.startsWith("takes"));
  let saved = null;
  let bookBefore = null;
  let recentAfterOld;
  let s2;
  if (!open) {
    check(`${oldVersion}: the program closes`, await quit());
    recentAfterOld = readFileSync(recentFile, "utf8");
    // The book as the older version saved it on closing: what the newer one must open.
    saved = JSON.parse(readFileSync(join(project, "project.json"), "utf8"));
    bookBefore = hashes(project);
    // The newer version, installed over it with the program closed: silently, or through its pages.
    if (byPages) {
      const p = await installByPages(newSetup, { keepOld });
      pagesSeen = p.pages;
      s2 = p.seconds;
      check(`${newVersion}: the installer's pages go through to the end, and it ends with success`, p.code === 0, `exit code ${p.code}; pages: ${p.pages.map((x) => `“${x.texts.find((w) => !w.startsWith("Copyright")) ?? x.window}” → ${x.pressed ?? "nothing"}${x.by === "installer" ? "" : ` (${x.by})`}${x.unticked ? ` (unticked “${x.unticked}”)` : ""}${x.chose ? ` (chose “${x.chose}”)` : ""}`).join("; ")}`);
    } else s2 = install(newSetup);
  } else {
    // The newer version installed while the older one is open, a change just made, and mastering every section.
    // A silent install closes it through Windows' Restart Manager, by force if it does not close by itself.
    await inv("book_apply", { op: { op: "add_note", kind: { kind: "general" }, applies_to: { to: "book" }, text: NOTE_OPEN, reference: null, link: null } });
    recentAfterOld = readFileSync(recentFile, "utf8");
    if (!idle) {
      await click("Master and deliver");
      await until(`!!document.querySelector(".deliver")`, 10000);
      await ev(`(window.__TAURI_INTERNALS__.invoke("deliver_master", { section: null }).catch(() => {}), true)`);
      const masters = join(project, "masters");
      for (let i = 0; i < 100 && walk(masters).length === 0; i++) await wait(100);
      await wait(1500);
      check(`${oldVersion}: mastering is under way when the update starts`, walk(masters).length > 0, `${walk(masters).length} file(s) in masters/`);
    } else {
      // Moving the reading place is the one change saved only every few moves: until then it is in the journal alone.
      await inv("book_apply", { op: { op: "set_reading", position: lastPlace } });
      const journal = join(project, "project.journal");
      check(`${oldVersion}: the reading place just moved is in the journal, not yet saved`, existsSync(journal) && statSync(journal).size > 0, `journal ${existsSync(journal) ? statSync(journal).size : 0} bytes`);
    }
    const pid = proc.pid;
    s2 = install(newSetup);
    for (let i = 0; i < 100 && proc.exitCode === null && proc.signalCode === null; i++) await wait(100);
    let alive = true;
    try {
      process.kill(pid, 0);
    } catch {
      alive = false;
    }
    check(`${oldVersion}: the installer closed the running program`, !alive, `exit code ${proc.exitCode}`);
    try {
      ws.close();
    } catch {}
    if (idle) {
      const journal = join(project, "project.journal");
      const savedNow = readFileSync(join(project, "project.json"), "utf8");
      const readingNow = JSON.parse(savedNow).reading;
      check(`${oldVersion}: closed by the installer, it saved the book first (the journal empty, the reading place in project.json)`, (!existsSync(journal) || statSync(journal).size === 0) && JSON.stringify(readingNow) === JSON.stringify(lastPlace), `journal ${existsSync(journal) ? statSync(journal).size : 0} bytes`);
    }
  }
  check(`${newVersion} installs over ${oldVersion} ${byPages ? "through its pages" : "silently"}${open ? ", with the program open" : ""}`, existsSync(exe), `${s2.toFixed(1)} s`);
  // Read at once, then for up to 15 s: an installer that returned before its files were in place shows here.
  const atOnce = fileVersion(exe);
  const t2 = Date.now();
  while (Date.now() - t2 < 15000 && fileVersion(exe) !== newVersion) await wait(250);
  check(`${newVersion}: the program's own version, as soon as the installer returns`, atOnce === newVersion, atOnce === newVersion ? atOnce : `at once ${atOnce}; ${fileVersion(exe)} after waiting ${((Date.now() - t2) / 1000).toFixed(1)} s`);
  check(`${newVersion}: the program's files, nothing left over`, asExpected(), installed().join(", "));
  const e2 = entries();
  check(`${newVersion}: still one entry in Settings, Apps, now with the new version`, e2.length === 1 && e2[0].DisplayVersion === newVersion, JSON.stringify(e2));
  check(`${newVersion}: the shortcuts still lead to the program`, existsSync(startLink) && existsSync(desktopLink) && linkTarget(startLink) === exe && linkTarget(desktopLink) === exe);
  check(`${newVersion}: the saved settings (the recent books) were kept`, existsSync(recentFile) && readFileSync(recentFile, "utf8") === recentAfterOld);
  if (!open) check("the installer did not touch the book", JSON.stringify(hashes(project)) === JSON.stringify(bookBefore), `${Object.keys(bookBefore).length} files`);

  await start();
  check(`${newVersion}: the start screen offers the book from the recent list`, await ev(`[...document.querySelectorAll("button")].some(b => b.textContent.trim().startsWith(${JSON.stringify(`Open ${basename(project)}`)}))`));
  const after = await openBook();
  const r = (await inv("book_view")).project.openReport;
  if (!open) {
    // The book's format may be newer: then it is upgraded as it opens, which may add fields but lose nothing.
    const c = compareBooks({ ...saved, schema: 0 }, { ...after, schema: 0 });
    const upgraded = after.schema > saved.schema;
    check(`${newVersion}: the book opens with everything as it was (sections, passages, takes, edits)`, c.lost.length === 0 && after.schema >= saved.schema && (upgraded || c.added.length === 0), c.lost.length ? c.lost.join("; ") : `${after.sections.length} sections, ${after.takes.length} takes${upgraded ? `; format ${saved.schema} to ${after.schema}, new fields: ${c.added.join(", ") || "none"}` : ""}`);
    check(`${newVersion}: the note and the reading place made in ${oldVersion} are there`, after.notes.some((n) => n.text === NOTE) && JSON.stringify(after.reading) === JSON.stringify(place));
    check(`${newVersion}: nothing replayed, recovered or missing on opening`, !!r && r.replayed === 0 && r.recovered_takes.length === 0 && r.missing.length === 0 && !r.leftover_temp, JSON.stringify(r));
  } else {
    check(`${newVersion}: both notes and the reading place made in ${oldVersion} are there, the last made just before the update`, after.notes.some((n) => n.text === NOTE) && after.notes.some((n) => n.text === NOTE_OPEN) && JSON.stringify(after.reading) === JSON.stringify(idle ? lastPlace : place));
    check(`${newVersion}: the book opens with nothing recovered or missing${idle ? ", and nothing to replay" : ""}`, !!r && r.recovered_takes.length === 0 && r.missing.length === 0 && (!idle || r.replayed === 0), JSON.stringify(r));
    const recorded = after.masters ?? [];
    const whole = recorded.every((x) => existsSync(join(project, x.file)) && sha(join(project, x.file)) === x.sha256);
    const files = walk(join(project, "masters")).length;
    check(`${newVersion}: every master the stopped mastering recorded is whole`, whole, `${recorded.length} recorded, ${files} file(s) in masters/ (the rest half made, unrecorded)`);
    await click("Master and deliver");
    await until(`!!document.querySelector(".deliver")`, 10000);
    const d = await inv("deliver_master", { section: null });
    const rows = d.sections.filter((x) => x.hasEdit);
    check(`${newVersion}: mastering again finishes every section`, rows.length > 0 && rows.every((x) => x.state === "current"), rows.map((x) => `${x.heading}: ${x.state}`).join(", "));
  }
  const now = hashes(project);
  check(`${newVersion}: every take is byte for byte as it was`, takesBefore.length > 0 && takesBefore.every(([f, h]) => now[f] === h), `${takesBefore.length} take files`);
  const d2 = await inv("deliver_view");
  check(`${newVersion}: the encoder beside the program is found`, d2.encoder?.found && d2.encoder?.version === "3.100", JSON.stringify(d2.encoder));
  check(`${newVersion}: the program closes`, await quit());

  // Uninstalled: the program goes, the settings stay (as intended), the book is untouched.
  const s3 = await uninstall();
  check("uninstalled: the program folder, the shortcuts and the Settings entry are gone", !existsSync(installDir) && !existsSync(startLink) && !existsSync(desktopLink) && entries().length === 0, `${s3.toFixed(1)} s; left: ${JSON.stringify({ folder: installed(), startLink: existsSync(startLink), desktopLink: existsSync(desktopLink), entries: entries().length })}`);
  check("uninstalled: the saved settings are kept", existsSync(recentFile));
  check("uninstalled: the book is still there", existsSync(join(project, "project.json")));
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    proc?.kill();
  } catch {}
} finally {
  try {
    ws?.close();
  } catch {}
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ when: new Date().toISOString(), mode: byPages ? "closed, through the installer's pages" : open ? "open" : "closed", pages: pagesSeen, oldVersion, newVersion, oldSetup: { name: basename(oldSetup), sha256: sha(oldSetup) }, newSetup: { name: basename(newSetup), sha256: sha(newSetup) }, results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
