import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

// Checklist 8.06: a book made and mastered in an older version, opened in a newer one whose book format is newer. Runs
// two copies of the program from folders of their own (each with libmp3lame.dll beside it), so nothing is installed and
// an installed copy is not touched. The older copy opens the book, takes a note and a reading place and masters every
// section; the newer one must open it with everything kept, its masters still current; the older one must then refuse
// it in words and leave it alone. PASS or FAIL for each check, and a report.
//
// The book: the older version's own `narrate-project demo-book FOLDER` (generated audio; nobody is recorded). The booth
// is never opened and nothing is played. The owner's recent list is put back at the end.
//   node tools/dev/drive-old-book.mjs OLD-EXE NEW-EXE PROJECT PORT REPORT.json
// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";
const [oldExe, newExe, project, port, out] = process.argv.slice(2);
const appData = join(process.env.APPDATA, "com.openstageauthor.narrate");
const recentFile = join(appData, "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-old-book-webview-${process.pid}`);
const NOTE = "Added by the old-book test in the older version.";
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const ps = (command) => execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const versionOf = (path) => ps(`(Get-Item '${path.replace(/'/g, "''")}').VersionInfo.ProductVersion`);
const hashes = (dir) => {
  const list = {};
  const go = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) go(p);
      else if (e.name !== ".lock") list[p.slice(dir.length + 1)] = createHash("sha256").update(readFileSync(p)).digest("hex");
    }
  };
  go(dir);
  return list;
};
const saved = () => JSON.parse(readFileSync(join(project, "project.json"), "utf8"));

let proc = null;
let ws = null;
let id = 0;
let starts = 0;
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

async function start(exe) {
  mkdirSync(appData, { recursive: true });
  const list = recentBefore ? JSON.parse(recentBefore).filter((p) => p !== project) : [];
  writeFileSync(recentFile, JSON.stringify([project, ...list], null, 2));
  const thisPort = Number(port) + starts;
  proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: join(webview, String(starts++)), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${thisPort}` }, stdio: "ignore" });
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
    pending.get(d.id)?.(d);
    pending.delete(d.id);
  };
  await wait(1000);
  await ev(`document.getElementById("tab-book").click()`);
  if (!(await until(`[...document.querySelectorAll("button")].some(b => b.textContent.trim().startsWith(${JSON.stringify(`Open ${basename(project)}`)}))`, 10000))) throw new Error("the start screen does not offer the book");
  await click(`Open ${basename(project)}`);
}
const opened = async () => {
  if (!(await until(`!!document.querySelector(".reader .passage")`, 30000))) throw new Error("the book did not open");
  return (await inv("book_view")).project;
};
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
/** Everything the older book holds is in the newer one with the same value; what the newer one added is listed. */
const compare = (a, b, path = "", lost = [], added = []) => {
  if (a && b && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const p = path ? `${path}.${Array.isArray(a) ? "*" : k}` : k;
      if (!(k in b)) lost.push(p);
      else if (!(k in a)) added.push(p);
      else compare(a[k], b[k], p, lost, added);
    }
  } else if (typeof a === "number" && typeof b === "number" && Math.abs(a - b) <= 1e-12 * Math.abs(a)) {
    // Reading a decimal back can move its last digit (serde_json without float_roundtrip); nothing compares these.
  } else if (a !== b) lost.push(`${path} (${JSON.stringify(a)} is now ${JSON.stringify(b)})`);
  return { lost: [...new Set(lost)], added: [...new Set(added)] };
};

let oldVersion, newVersion;
try {
  [oldVersion, newVersion] = [versionOf(oldExe), versionOf(newExe)];
  await start(oldExe);
  const m = (await opened()).manifest;
  const chapter = m.sections.find((s) => s.spoken_heading.startsWith("Chapter"));
  const place = { section: chapter.id, block: chapter.blocks[Math.min(2, chapter.blocks.length - 1)], offset: 0 };
  await inv("book_apply", { op: { op: "add_note", kind: { kind: "general" }, applies_to: { to: "book" }, text: NOTE, reference: null, link: null } });
  await inv("book_apply", { op: { op: "set_reading", position: place } });
  await click("Master and deliver");
  await until(`!!document.querySelector(".deliver")`, 10000);
  const rows = (d) => d.sections.filter((x) => x.hasEdit).map((x) => `${x.heading}: ${x.state}`);
  const d1 = await inv("deliver_master", { section: null });
  check(`${oldVersion}: opens the book, takes a note and masters every section`, rows(d1).length > 0 && rows(d1).every((r) => r.endsWith(": current")), rows(d1).join(", "));
  check(`${oldVersion}: closes`, await quit());
  const old = saved();
  const filesOld = hashes(project);

  await start(newExe);
  const p2 = await opened();
  const r = p2.openReport;
  check(`${newVersion}: opens it with nothing replayed, recovered or missing`, r.replayed === 0 && r.recovered_takes.length === 0 && r.missing.length === 0 && !r.leftover_temp, JSON.stringify(r));
  await click("Master and deliver");
  await until(`!!document.querySelector(".deliver")`, 10000);
  const d2 = await inv("deliver_view");
  check(`${newVersion}: every master made in ${oldVersion} is still current`, JSON.stringify(rows(d2)) === JSON.stringify(rows(d1)), rows(d2).join(", "));
  check(`${newVersion}: the MP3 encoder is found`, d2.encoder?.found, JSON.stringify(d2.encoder));
  // One change, so that the book is saved in the newer format.
  await inv("book_apply", { op: { op: "add_note", kind: { kind: "general" }, applies_to: { to: "book" }, text: "Added in the newer version.", reference: null, link: null } });
  check(`${newVersion}: closes`, await quit());
  const now = saved();
  const strip = ({ schema, generation, modified, next_id, ...x }) => ({ ...x, notes: x.notes.filter((n) => n.text !== "Added in the newer version.") });
  const c = compare(strip(old), strip(now));
  check(`${newVersion}: nothing in the book was lost or changed`, c.lost.length === 0, c.lost.length ? c.lost.join("; ") : `format ${old.schema} to ${now.schema}; new fields: ${c.added.join(", ") || "none"}`);
  check(`${newVersion}: the book is saved in a newer format`, now.schema > old.schema, `${old.schema} to ${now.schema}`);
  const filesNew = hashes(project);
  const audio = Object.keys(filesOld).filter((f) => /^(takes|roomtone|masters|manuscript)/.test(f));
  check(`${newVersion}: every take, master and manuscript is byte for byte as it was`, audio.length > 0 && audio.every((f) => filesNew[f] === filesOld[f]), `${audio.length} files`);

  await start(oldExe);
  await until(`/newer version of the program/.test(document.body.innerText) || !!document.querySelector(".reader .passage")`, 15000);
  const words = await ev(`(document.body.innerText.match(/[^\\n]*newer version of the program[^\\n]*/) ?? [""])[0]`);
  check(`${oldVersion}: refuses the updated book in words`, words !== "" && !(await ev(`!!document.querySelector(".reader .passage")`)), words);
  check(`${oldVersion}: closes`, await quit());
  check(`${oldVersion}: left the updated book as it was`, JSON.stringify(hashes(project)) === JSON.stringify(filesNew));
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
  else rmSync(recentFile, { force: true });
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}
const failed = results.filter((x) => !x.ok).length;
writeFileSync(out, JSON.stringify({ when: new Date().toISOString(), oldVersion, newVersion, results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
