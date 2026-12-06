import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, existsSync, fsyncSync, mkdirSync, openSync, readdirSync, readFileSync, rmSync, statSync, statfsSync, writeFileSync, writeSync } from "node:fs";
import { basename, dirname, join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklists 8.02 and 8.03 through the window: the warnings when the disk is nearly full (the book's page, the
// delivery panel), then the disk really fills while the program changes a book, closes and opens it, masters it and
// makes its package. Run on the small virtual drive (tools/dev/small-disk.ps1), never on a disk in use:
// the script fills the drive with a file of zeros, `filler.bin`, beside the project, and deletes it at the end.
// PASS or FAIL for each check, and a report.
//
// The book: `narrate-project demo-book FOLDER` on that drive (generated audio; nobody is recorded). The program is
// started with a fresh WebView2 data folder (no input device is listed; the booth is never opened), a DevTools port,
// NARRATE_THREADS=2 (so some sections finish mastering before the disk is full), on the second screen. Nothing is
// played. The owner's recent list is put back at the end.
//   node tools/dev/drive-full-disk.mjs EXE PROJECT PORT REPORT.json

const [exe, project, port, out] = process.argv.slice(2);
const appData = join(process.env.APPDATA, "com.openstageauthor.narrate");
const recentFile = join(appData, "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-full-disk-webview-${process.pid}`);
const fillerFile = join(dirname(project), "filler.bin");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const sha = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const files = (dir) => {
  const list = [];
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else list.push(p);
    }
  };
  if (existsSync(dir)) walk(dir);
  return list;
};
const snapshot = (dir) => Object.fromEntries(files(dir).map((f) => [f.slice(dir.length), `${sha(f)} ${statSync(f).mtimeMs}`]));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const deliveries = () => (existsSync(join(project, "exports", "delivery")) ? readdirSync(join(project, "exports", "delivery")).sort() : []);
const readManifest = () => JSON.parse(readFileSync(join(project, "project.json"), "utf8"));
const journalBytes = () => statSync(join(project, "project.journal")).size;
const kb = (n) => `${(n / 1024).toFixed(0)} KB`;

// ---- Filling the disk ---------------------------------------------------------------------------------------------

const free = () => {
  const s = statfsSync(dirname(project));
  return s.bavail * s.bsize;
};
/** Deletes the filler (on a full NTFS volume, shortening a file did not free its space; deleting it did). */
function empty() {
  rmSync(fillerFile, { force: true });
}
/** Fills the disk until about `bytes` are free. */
function leave(bytes) {
  empty();
  let todo = free() - bytes;
  const chunk = Buffer.alloc(4 << 20);
  const fd = openSync(fillerFile, "w");
  try {
    while (todo > 0) {
      const n = Math.min(todo, chunk.length);
      try {
        writeSync(fd, chunk, 0, n);
      } catch {
        break;
      }
      todo -= n;
    }
    fsyncSync(fd);
  } finally {
    closeSync(fd);
  }
  return free();
}

// ---- The program --------------------------------------------------------------------------------------------------

let proc = null;
let ws = null;
let id = 0;
const pending = new Map();

async function start() {
  mkdirSync(appData, { recursive: true });
  const list = recentBefore ? JSON.parse(recentBefore).filter((p) => p !== project) : [];
  writeFileSync(recentFile, JSON.stringify([project, ...list], null, 2));
  proc = spawn(exe, [], { env: { ...process.env, NARRATE_THREADS: "2", WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
  // The window on the second screen.
  execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 860, 0x0014) | Out-Null`]);
  let targets = [];
  for (let i = 0; i < 120 && !targets.some((t) => t.type === "page"); i++) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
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

/** Opens the book from the start screen's recent list, by its button; returns what the status line says. */
async function openBook() {
  const opener = `Open ${basename(project)}`;
  if (!(await click(opener, "body"))) throw new Error(`no "${opener}" button on the start screen`);
  if (!(await until(`!!document.querySelector(".reader .passage")`, 120000))) throw new Error("the book did not open");
  return said();
}

async function quit() {
  execFileSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${proc.pid}).CloseMainWindow() | Out-Null`]);
  for (let i = 0; i < 100 && proc.exitCode === null; i++) await wait(100);
  try {
    ws.close();
  } catch {}
}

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
const click = (words, scope) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
/** What the status line says once it has settled (it is emptied and written again 50 ms later). */
const said = async () => {
  await wait(400);
  return ev(`document.getElementById("status").textContent`);
};
const banner = () => ev(`[...document.querySelectorAll(".callout--warning")].map(e => e.innerText).find(t => t.startsWith("Not saved yet")) ?? ""`);
const shownTitle = async () => (await inv("book_view")).project?.manifest.title;

/** Changes the title through the book's details form, as a person would; returns what the status line says. */
async function saveTitle(title) {
  if (!(await ev(`!!document.getElementById("details-title")`))) await click("Book details", "body");
  await until(`!!document.getElementById("details-title")`, 5000);
  await setValue("#details-title", title);
  await click("Save the details", "body");
  return said();
}

const panelText = () => ev(`document.querySelector(".deliver")?.innerText ?? ""`);
const pkgText = () => ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`);
async function openPanel() {
  await click("Close delivery", "header");
  await click("Master and deliver", "header");
  if (!(await until(`!!document.getElementById("dl-sections")`, 120000))) throw new Error("the delivery panel did not open");
  await wait(1000);
}
async function signOff(notes) {
  await setValue("#dl-name", "Full-disk script");
  for (let i = 0; i < 12; i++) {
    if (!(await click("I ", ".deliver"))) if (!(await click("The names are right", ".deliver"))) break;
    await wait(400);
  }
  await inv("book_apply", { op: { op: "sign_off", section: null, by: "Full-disk script", role: "proof-listener", approved: true, notes, at: new Date().toISOString() } });
}
const rows = () => ev(`document.querySelectorAll(".deliver-row").length`);
const masteredRows = () => ev(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1`);
/** Masters every section that needs it with the panel's button; returns what the status line says at the end. */
async function masterAll() {
  await click("Master every section", ".deliver");
  await until(`/Every section is mastered|Not every section was mastered/.test(document.getElementById("status").textContent)`, 1800000);
  return said();
}
async function makePackage() {
  await click("Make the package", ".deliver");
  await until(`!document.querySelector(".deliver [aria-label='The package']")`, 5000);
  if (!(await until(`/Ready to upload|Made, but incomplete|Not made|Not delivered/i.test(document.querySelector(".deliver [aria-label='The package']")?.innerText ?? "")`, 1800000))) throw new Error("the package did not finish");
  return (await pkgText()).split("\n")[0];
}
const mastersOnDisk = () => (existsSync(join(project, "masters")) ? readdirSync(join(project, "masters")).filter((n) => n.toLowerCase().endsWith(".wav")) : []);

// ---- The checks ---------------------------------------------------------------------------------------------------

try {
  if (deliveries().length || readManifest().masters.length) throw new Error("use a newly made book: this one has masters or deliveries already");
  if (statfsSync(dirname(project)).blocks * statfsSync(dirname(project)).bsize > 4 * 2 ** 30) throw new Error("this drive is larger than 4 GB: run it on the small virtual drive only");

  await start();
  await openBook();
  const sections = (await inv("book_view")).project.manifest.sections;
  for (const s of sections) {
    const plan = await inv("deliver_suggest", { section: s.id });
    await inv("book_apply", { op: { op: "set_trim", section: s.id, trim_db: plan.trim_db } });
  }

  // 0. Little room left (8.02): the book's page says how much recording fits, the delivery panel whether mastering
  // and the package fit. Free space is read when the page is drawn from the program, so the book is opened again.
  const MB = 1 << 20;
  const RESERVE = 64 * MB; // core/src/space.rs
  const reopen = async () => {
    await click("Close project", "body");
    await until(`!document.querySelector(".reader")`, 10000);
    await openBook();
  };
  const roomBanner = () => ev(`[...document.querySelectorAll(".callout--warning")].map(e => e.innerText).find(t => /^The disk is (getting|nearly) full/.test(t)) ?? ""`);
  check("no warning with room to spare", (await roomBanner()) === "", `${kb(free())} free`);
  leave(RESERVE + 30 * 60 * 144000);
  await reopen();
  const low = await roomBanner();
  check("about half an hour of recording left: the book's page says the disk is getting full", /^The disk is getting full: .* about (29|30) minutes of recording/.test(low), low);
  leave(RESERVE + 5 * 60 * 144000);
  await reopen();
  const veryLow = await roomBanner();
  check("about five minutes left: it says the disk is nearly full", /^The disk is nearly full: .* about (4|5) minutes of recording/.test(veryLow), veryLow);
  const masterNeed = (await inv("deliver_view")).sections.filter((r) => r.has_edit ?? r.hasEdit).reduce((t, r) => t + 44 + Math.round(r.seconds * r.rate) * 3, 0);
  leave(RESERVE + Math.round(masterNeed / 2));
  await openPanel();
  const roomWords = await ev(`[...document.querySelectorAll(".deliver .callout--warning")].map(e => e.innerText).join(" | ")`);
  check("the delivery panel says mastering will not fit, before it is tried", /Mastering what needs it needs about .* make room first/.test(roomWords), roomWords);
  empty();
  await openPanel();
  check("with room, the panel says nothing of it", !/needs about/.test(await panelText()));
  await reopen();
  check("and the book's page says nothing either", (await roomBanner()) === "");

  // 1. Changes on a full disk: each one is written to the journal, but the project cannot be saved. The disk is
  // filled to the last byte: NTFS keeps a small journal inside its file record, needing no space of its own, and
  // frees the old manifest as the new one replaces it, so with even a few kilobytes free every save still fits.
  let left = leave(0);
  let first = "";
  let kept = 0;
  let refused = "";
  for (let i = 1; i <= 400; i++) {
    const words = await saveTitle(`Full Disk ${i}`);
    if (i === 1) first = words;
    if ((await shownTitle()) === `Full Disk ${i}`) kept = i;
    else {
      refused = words;
      break;
    }
  }
  check("a change the disk cannot save is made, kept and said so", /made and kept, but the project could not be saved/.test(first), `${kb(left)} free; said: ${first}`);
  check("the page says it is not saved yet, and does not say saved", (await banner()) !== "" && !/Saved the book's details/.test(first), await banner());
  check("once the journal is full too, the change is refused and not shown", kept >= 1 && /the change was not made/.test(refused) && (await shownTitle()) === `Full Disk ${kept}`, `${kept} change(s) kept; then: ${refused}`);
  check("nothing was saved to the manifest meanwhile", readManifest().title !== `Full Disk ${kept}` && journalBytes() > 0, `saved title: ${readManifest().title}; journal ${journalBytes()} bytes`);

  // 2. Closed and opened again while the disk is still full.
  await click("Close project", "body");
  const closing = await said();
  const closed = await until(`!document.querySelector(".reader")`, 10000);
  check("the project closes on a full disk, and says its changes are kept", closed && /Closed\. Its last changes could not be saved/.test(closing), closing);
  const opening = await openBook();
  check("it opens again on the full disk with every kept change", (await shownTitle()) === `Full Disk ${kept}` && /recovered\. They could not be saved yet/.test(opening), opening);
  check("the page says it is not saved yet after opening", (await banner()) !== "");
  // With SHOT=file.png, a picture of the window as it is now, to look at.
  if (process.env.SHOT) writeFileSync(process.env.SHOT, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));

  // 3. Room again: the next change saves everything.
  empty();
  const saving = await saveTitle("The Lamplighter's Ledger");
  check("with room, the next change saves them all", readManifest().title === "The Lamplighter's Ledger" && journalBytes() === 0 && (await banner()) === "", `said: ${saving}`);

  // 4. A first delivery, with room.
  await openPanel();
  const n = await rows();
  const firstMaster = await masterAll();
  check("every section is mastered with room", (await masteredRows()) === n, `${firstMaster}`);
  await signOff("first package");
  await openPanel();
  const pkg1 = await makePackage();
  const d1 = deliveries();
  check("the first package is made", d1.length === 1 && /Ready to upload|Made, but incomplete/.test(pkg1), pkg1);
  const d1path = join(project, "exports", "delivery", d1[0] ?? "none");
  const before1 = snapshot(d1path);

  // 5. Every section changed, then mastered with room for about two and a half masters.
  const biggest = Math.max(...readManifest().masters.map((m) => statSync(join(project, m.file)).size));
  const view = (await inv("book_view")).project;
  for (const s of view.manifest.sections) {
    if (!readManifest().masters.some((m) => m.section === s.id)) continue;
    await inv("book_apply", { op: { op: "edit", section: s.id, edit: { edit: "gain", from: 4800, to: 9600, gain_db: -1 } } });
  }
  await openPanel();
  const mastersBefore = new Set(mastersOnDisk());
  left = leave(Math.round(2.5 * biggest));
  const mastering = await masterAll();
  await wait(1500);
  // What the program holds: the masters that finished are recorded in its journal even if the save at the end failed.
  const m5 = (await inv("book_view")).project.manifest;
  const newRecorded = m5.masters.filter((m) => !mastersBefore.has(basename(m.file)));
  const strays = mastersOnDisk().filter((f) => !mastersBefore.has(f) && !m5.masters.some((m) => basename(m.file) === f));
  check("mastering on a full disk says what happened", /Not every section was mastered: .*(space|disk)/i.test(mastering) && /The ones that finished are kept/.test(mastering), `${kb(left)} free; said: ${mastering}`);
  check("the page says the masters are not saved yet, if the save at the end failed", readManifest().masters.length === m5.masters.length || (await banner()) !== "", `${m5.masters.length} recorded, ${readManifest().masters.length} saved`);
  check("the panel shows the sections that finished as mastered", (await masteredRows()) === newRecorded.length && newRecorded.length >= 1 && newRecorded.length < n, `${newRecorded.length} of ${n} mastered`);
  check("every recorded master is whole, and nothing half made is left", m5.masters.every((m) => sha(join(project, m.file)) === m.sha256) && strays.length === 0, strays.join(", "));
  empty();
  const again = await masterAll();
  check("with room, mastering again makes the rest", (await masteredRows()) === n, again);
  check("the first delivery is untouched", same(snapshot(d1path), before1));

  // 6. The package on a full disk.
  await signOff("second package");
  await openPanel();
  const d1size = files(d1path).reduce((t, f) => t + statSync(f).size, 0);
  left = leave(Math.round(0.4 * d1size));
  const pkg2 = await makePackage();
  check("the package on a full disk is not made, and says why", /^Not made: .*(space|disk)/i.test(pkg2) && deliveries().length === 1, `${kb(left)} free; ${pkg2}`);
  check("the first delivery is untouched after it", same(snapshot(d1path), before1));
  empty();
  await openPanel();
  const pkg3 = await makePackage();
  check("with room, the package is made", deliveries().length === 2 && /Ready to upload|Made, but incomplete/.test(pkg3), pkg3);
  check("the first delivery is still untouched", same(snapshot(d1path), before1));
  await click("Close project", "body");
  await wait(500);
  await quit();
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    proc?.kill();
  } catch {}
} finally {
  empty();
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ project, when: new Date().toISOString(), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
