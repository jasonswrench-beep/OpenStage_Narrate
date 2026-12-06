import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklist 8.03 on the release program: the program is killed without warning (TerminateProcess) while it masters
// and while it makes the package, started again, and the book opened from the recent list; then a project copied to
// another folder after a crash is opened there. PASS or FAIL for each check, and a report.
//
// The book: `narrate-project demo-book FOLDER --hours 2` (generated audio; nobody is recorded). The program is started
// by this script with a fresh WebView2 data folder (the page cannot remember an open booth; no input device is listed)
// and a DevTools port, on the second screen. Nothing is played. The owner's recent list is put back at the end.
//   node tools/dev/drive-recovery.mjs EXE PROJECT PORT REPORT.json

const [exe, project, port, out] = process.argv.slice(2);
const appData = join(process.env.APPDATA, "com.openstageauthor.narrate");
const recentFile = join(appData, "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-recovery-webview-${process.pid}`);
const copy = `${project} copy`;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const sha = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const files = (dir) => {
  const outList = [];
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else outList.push(p);
    }
  };
  if (existsSync(dir)) walk(dir);
  return outList;
};
const snapshot = (dir) => Object.fromEntries(files(dir).map((f) => [f.slice(dir.length), `${sha(f)} ${statSync(f).mtimeMs}`]));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const deliveries = (root) => (existsSync(join(root, "exports", "delivery")) ? readdirSync(join(root, "exports", "delivery")).sort() : []);
const staging = (root) => join(root, "exports", "staging");
const doneCount = (root) => {
  try {
    return JSON.parse(readFileSync(join(staging(root), "done.json"), "utf8")).length;
  } catch {
    return 0;
  }
};

// ---- The program --------------------------------------------------------------------------------------------------

let proc = null;
let ws = null;
let id = 0;
const pending = new Map();

function putFirst(folder) {
  mkdirSync(appData, { recursive: true });
  const list = recentBefore ? JSON.parse(recentBefore).filter((p) => p !== folder) : [];
  writeFileSync(recentFile, JSON.stringify([folder, ...list], null, 2));
}

async function start(folder) {
  putFirst(folder);
  proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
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
  const opener = `Open ${basename(folder)}`;
  if (!(await click(opener, "body"))) throw new Error(`no "${opener}" button on the start screen`);
  if (!(await until(`!!document.querySelector(".reader .passage")`, 120000))) throw new Error("the book did not open");
  return (await inv("book_view")).project;
}

/** Kills the program without warning, as a crash or a power cut would end it. */
async function kill() {
  try {
    ws.close();
  } catch {}
  const pid = proc.pid;
  proc.kill(); // TerminateProcess on Windows
  for (let i = 0; i < 100; i++) {
    try {
      process.kill(pid, 0);
      await wait(100);
    } catch {
      break;
    }
  }
  await wait(500);
}

/** Closes the program through its window (the project is saved and closed first, by the page's button). */
async function quit() {
  await click("Close project", "body");
  await wait(500);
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
const untilFs = async (fn, ms) => {
  for (let t = 0; t < ms; t += 20) {
    if (fn()) return true;
    await wait(20);
  }
  return false;
};
const click = (words, scope) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const panelText = () => ev(`document.querySelector(".deliver")?.innerText ?? ""`);
const pkgText = () => ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`);
async function openPanel() {
  await click("Close delivery", "header");
  await click("Master and deliver", "header");
  if (!(await until(`!!document.getElementById("dl-sections")`, 120000))) throw new Error("the delivery panel did not open");
  await wait(1000);
}
async function signOff(notes) {
  await setValue("#dl-name", "Recovery script");
  for (let i = 0; i < 8; i++) {
    if (!(await click("I ", ".deliver"))) if (!(await click("The names are right", ".deliver"))) break;
    await wait(400);
  }
  await inv("book_apply", { op: { op: "sign_off", section: null, by: "Recovery script", role: "proof-listener", approved: true, notes, at: new Date().toISOString() } });
}
const rows = () => ev(`document.querySelectorAll(".deliver-row").length`);
const masteredRows = () => ev(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1`);
async function makePackage() {
  await click("Make the package", ".deliver");
  await until(`!document.querySelector(".deliver [aria-label='The package']")`, 5000);
  if (!(await until(`/Ready to upload|Made, but incomplete|failed|stopped/i.test(document.querySelector(".deliver [aria-label='The package']")?.innerText ?? "")`, 1800000))) throw new Error("the package did not finish");
  return (await pkgText()).split("\n")[0];
}
const mastersOnDisk = (root) => (existsSync(join(root, "masters")) ? readdirSync(join(root, "masters")).filter((n) => n.toLowerCase().endsWith(".wav")) : []);
const readManifest = (root) => JSON.parse(readFileSync(join(root, "project.json"), "utf8"));

// ---- The scenarios ------------------------------------------------------------------------------------------------

try {
  if (existsSync(copy)) rmSync(copy, { recursive: true, force: true });
  if (deliveries(project).length || readManifest(project).masters.length) throw new Error("use a newly made book: this one has masters or deliveries already");

  // 1. Levels set; mastering every section; killed once three sections are mastered.
  let p = await start(project);
  const sections = p.manifest.sections;
  for (const s of sections) {
    const plan = await inv("deliver_suggest", { section: s.id });
    await inv("book_apply", { op: { op: "set_trim", section: s.id, trim_db: plan.trim_db } });
  }
  await openPanel();
  const n = await rows();
  await click("Master every section", ".deliver");
  // Killed as soon as the first master is recorded (in the journal), while the chapters are still being made.
  const journaled = () => (readFileSync(join(project, "project.journal"), "utf8").match(/"add_master"/g) ?? []).length;
  const started = await untilFs(() => journaled() >= 1, 600000);
  await kill();
  const recordedAtKill = journaled();
  check("killed while mastering", started && recordedAtKill < n, `${recordedAtKill} of ${n} masters recorded when it was killed`);
  const leftAtKill = mastersOnDisk(project);
  const leftOnDisk = leftAtKill.length;
  const leftHashes = Object.fromEntries(leftAtKill.map((n) => [n, sha(join(project, "masters", n))]));

  // 2. Opened again: what was finished is recorded and whole; mastering again clears what the kill left.
  p = await start(project);
  const report = p.openReport ?? p.open_report;
  const recorded = p.manifest.masters;
  check("the book opens after the kill", true, `report: ${JSON.stringify(report)}`);
  check("masters finished before the kill are recorded", recorded.length >= 1, `${recorded.length} recorded, ${leftOnDisk} file(s) were in masters/`);
  check("every recorded master is whole", recorded.every((m) => sha(join(project, m.file)) === m.sha256));
  await openPanel();
  await click("Master every section", ".deliver");
  const all = await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === ${n}`, 1800000);
  const manifest2 = (await inv("book_view")).project.manifest;
  check("mastering again finishes every section", all, `${await masteredRows()} of ${n}`);
  const leftovers = leftAtKill.filter((n) => !recorded.some((m) => m.file === `masters/${n}`));
  check("files the kill left in masters/ are kept, not written over", leftovers.every((n) => sha(join(project, "masters", n)) === leftHashes[n]), `${leftovers.length} left over; ${mastersOnDisk(project).length} files, ${manifest2.masters.length} recorded`);
  check("every master recorded now is whole", manifest2.masters.every((m) => sha(join(project, m.file)) === m.sha256));

  // 3. The package; killed once three files are finished.
  await signOff("first package");
  await openPanel();
  const ready = (await panelText()).includes("Ready: nothing stops the package");
  check("the package is ready to make", ready);
  await click("Make the package", ".deliver");
  const three = await untilFs(() => doneCount(project) >= 3, 1800000);
  await kill();
  const kept = JSON.parse(readFileSync(join(staging(project), "done.json"), "utf8"));
  const keptTimes = Object.fromEntries(kept.map(([name]) => [name, statSync(join(staging(project), name)).mtimeMs]));
  check("killed while making the package", three && kept.length < n, `${kept.length} of ${n} files finished`);
  check("nothing half made was promoted", deliveries(project).length === 0);

  // 4. Opened again; the package made: the finished files are kept, not made again.
  await start(project);
  await openPanel();
  const first = await makePackage();
  const d1 = deliveries(project);
  check("the package is made after the kill", d1.length === 1, `${first}; ${d1.join(", ")}`);
  const d1path = join(project, "exports", "delivery", d1[0] ?? "none");
  check("files finished before the kill are kept", Object.entries(keptTimes).every(([name, t]) => existsSync(join(d1path, name)) && statSync(join(d1path, name)).mtimeMs === t), Object.keys(keptTimes).join(", "));
  const before1 = snapshot(d1path);

  // 5. One chapter changed and mastered again; the second package killed while that chapter is encoded.
  const ch1 = sections.find((s) => s.role === "chapter");
  await inv("book_apply", { op: { op: "edit", section: ch1.id, edit: { edit: "gain", from: 48000, to: 96000, gain_db: -1 } } });
  await openPanel();
  await click("Master every section", ".deliver");
  await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === ${n}`, 1800000);
  await signOff("Chapter 1 corrected");
  await openPanel();
  await click("Make the package", ".deliver");
  const copied = await untilFs(() => doneCount(project) >= n - 1, 600000);
  await wait(300);
  await kill();
  check("killed while making the second package", copied && doneCount(project) < n, `${doneCount(project)} of ${n} files finished`);
  check("the first delivery is untouched by the kill", same(snapshot(d1path), before1));

  // 6. Opened again; the second package made; the first still untouched.
  await start(project);
  await openPanel();
  const second = await makePackage();
  const d2 = deliveries(project);
  const v = await inv("deliver_view");
  const changes = v.latest?.manifest.changes;
  check("the second package is made after the kill", d2.length === 2, `${second}; made again: ${changes?.made_again.join(", ")}; unchanged: ${changes?.unchanged.length}`);
  check("only the changed chapter was made again", changes?.made_again.length === 1 && changes?.unchanged.length === n - 1);
  check("the first delivery is untouched after the retry", same(snapshot(d1path), before1));

  // 7. A change, then killed. (The window saves each change at once; a change left in the journal is tested in core/tests/recovery.rs.)
  await inv("book_apply", { op: { op: "rename", section: ch1.id, spoken_heading: null, retail_title: "Chapter 1: The Recovered Title", file_name: null } });
  await kill();
  const originalBefore = snapshot(project);

  // 8. The project copied to another folder as the crash left it, and opened there.
  const copyAll = (from, to) => {
    mkdirSync(to, { recursive: true });
    for (const e of readdirSync(from, { withFileTypes: true })) {
      if (e.isDirectory()) copyAll(join(from, e.name), join(to, e.name));
      else copyFileSync(join(from, e.name), join(to, e.name));
    }
  };
  copyAll(project, copy);
  p = await start(copy);
  check("the copy opens with the last change before the kill", p.manifest.sections.some((s) => s.retail_title === "Chapter 1: The Recovered Title"), `report: ${JSON.stringify(p.openReport ?? p.open_report)}`);
  await openPanel();
  const third = await makePackage();
  const v3 = await inv("deliver_view");
  const ch3 = v3.latest?.manifest.changes;
  check("the copy makes its package from its own earlier delivery", deliveries(copy).length === 3 && ch3?.made_again.length === 0, `${third}; unchanged: ${ch3?.unchanged.length}`);
  await quit();
  check("the original project is not touched by the copy", same(snapshot(project), originalBefore));
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    proc?.kill();
  } catch {}
} finally {
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  rmSync(webview, { recursive: true, force: true });
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ project, when: new Date().toISOString(), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
