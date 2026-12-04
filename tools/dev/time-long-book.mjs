import { execFileSync, execFile } from "node:child_process";
import { readdirSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

// Times a long book in the release program (checklist 8.02, on generated audio): opening it, moving between
// chapters, the editor's waveform (the first time, cached, and zoomed in at places along the chapter, as scrubbing
// asks for it), the delivery panel, suggesting every level, mastering everything, making the package, then changing
// one chapter and making it again. It records the program's memory and the project's size on disk after each step.
//
// The book: `narrate-project demo-book FOLDER --hours 8` (generated audio; nobody is recorded). The program: the
// release build, started with a fresh WebView2 data folder (WEBVIEW2_USER_DATA_FOLDER, so the page cannot remember an
// open booth and no input device is listed) and WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=PORT,
// with the book first in its recent projects. Nothing is played: the script never presses a Listen or Play button.
//   node tools/dev/time-long-book.mjs PORT PROJECT PID REPORT.json

const [port, project, pid, out] = process.argv.slice(2);
let targets;
for (let i = 0; i < 120; i++) {
  try {
    targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    if (targets.some((t) => t.type === "page")) break;
  } catch {}
  await new Promise((r) => setTimeout(r, 250));
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pending = new Map();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (pending.has(d.id)) {
    pending.get(d.id)(d);
    pending.delete(d.id);
  }
};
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
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (expr, ms) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const click = (words, scope) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const panel = () => ev(`document.querySelector(".deliver")?.innerText ?? ""`);
const pkg = () => ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`);

// The program's memory: its working set now, sampled every second for the highest, and Windows' own peak at the end.
let highest = 0;
const workingSet = () => {
  try {
    const csv = execFileSync("tasklist", ["/FI", `PID eq ${pid}`, "/FO", "CSV", "/NH"], { encoding: "utf8" });
    return Number(csv.split('","')[4].replace(/[^0-9]/g, "")) * 1024;
  } catch {
    return 0;
  }
};
const sampler = setInterval(() => {
  execFile("tasklist", ["/FI", `PID eq ${pid}`, "/FO", "CSV", "/NH"], { encoding: "utf8" }, (e, csv) => {
    if (!e && csv.includes('","')) highest = Math.max(highest, Number(csv.split('","')[4].replace(/[^0-9]/g, "")) * 1024);
  });
}, 1000);
const size = (path) => {
  let n = 0;
  try {
    for (const e of readdirSync(path, { withFileTypes: true })) n += e.isDirectory() ? size(join(path, e.name)) : statSync(join(path, e.name)).size;
  } catch {}
  return n;
};
const disk = () => Object.fromEntries(readdirSync(project, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => [e.name, size(join(project, e.name))]));
const mb = (b) => `${(b / 1048576).toFixed(0)} MB`;

const steps = [];
const step = async (name, fn) => {
  const t0 = performance.now();
  const detail = await fn();
  const seconds = (performance.now() - t0) / 1000;
  const heap = (await send("Runtime.getHeapUsage")).result?.usedSize ?? 0;
  const s = { name, seconds: Math.round(seconds * 1000) / 1000, program_memory: workingSet(), page_heap: heap, detail: detail ?? "" };
  steps.push(s);
  console.log(`${seconds.toFixed(2).padStart(8)} s  ${name}${detail ? `: ${detail}` : ""}  (program ${mb(s.program_memory)}, page ${mb(heap)})`);
  return detail;
};

const diskBefore = disk();
console.log(`The book on disk: ${Object.entries(diskBefore).map(([k, v]) => `${k} ${mb(v)}`).join(", ")}`);
await wait(1000);
await ev(`document.getElementById("tab-book").click()`);
const title = await ev(`[...document.querySelectorAll("button")].map(b => b.textContent.trim()).find(t => t.startsWith("Open ") && t !== "Open a project...") ?? ""`);
const opener = `Open ${basename(project)}`;
if (title !== opener) throw new Error(`the first recent project is "${title}", not the long book`);

await step("open the book from the recent list", async () => {
  await click(opener, "body");
  if (!(await until(`!!document.querySelector(".reader .passage")`, 120000))) throw new Error("the book did not open");
  return `${await ev(`document.querySelectorAll(".outline-item").length`)} sections`;
});
const m = (await inv("book_view")).project.manifest;
const sections = m.sections;
const chapter = (n) => sections.find((s) => s.spoken_heading === `Chapter ${n}`);
const last = sections.filter((s) => s.role === "chapter").length;

for (const n of [8, last, 1]) {
  await step(`show Chapter ${n} in the reader`, async () => {
    await ev(`document.querySelector('[data-key="outline-${chapter(n).id}"]').click()`);
    await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter ${n}") && !!document.querySelector(".reader .passage")`, 60000);
    return `${await ev(`document.querySelectorAll(".reader .passage").length`)} passages`;
  });
}
await step("scroll the reader to the end of the chapter and back", async () => {
  await ev(`window.scrollTo(0, document.body.scrollHeight); new Promise(r => requestAnimationFrame(() => { window.scrollTo(0, 0); requestAnimationFrame(r); }))`);
});

// The editor on Chapter 8: its view, the whole chapter's waveform (peaks made, then from the cache), and zoomed-in
// windows at twenty places along it, as scrubbing and zooming ask for them.
const ch8 = chapter(8);
await ev(`document.querySelector('[data-key="outline-${ch8.id}"]').click()`);
await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter 8")`, 60000);
await step("open the editor on Chapter 8", async () => {
  await click("Edit the audio", "body");
  await until(`!!document.querySelector(".editor canvas")`, 120000);
});
const view = await step("the editor's view of Chapter 8 (edit_view)", async () => {
  const v = await inv("edit_view", { section: ch8.id });
  return `${(v.length / v.rate / 60).toFixed(1)} minutes`;
});
const ev8 = await inv("edit_view", { section: ch8.id });
const total = ev8.length;
await step("Chapter 8's whole waveform, 1,600 columns", async () => { await inv("edit_peaks", { section: ch8.id, from: 0, to: total, columns: 1600 }); });
await step("the same again (cached)", async () => { await inv("edit_peaks", { section: ch8.id, from: 0, to: total, columns: 1600 }); });
await step("scrubbing: 10-second windows at 20 places, 1,600 columns each", async () => {
  const each = [];
  for (let i = 0; i < 20; i++) {
    const from = Math.floor(((i * 7919) % 20) / 20 * (total - 480000));
    const t0 = performance.now();
    await inv("edit_peaks", { section: ch8.id, from, to: from + 480000, columns: 1600 });
    each.push(performance.now() - t0);
  }
  return `slowest ${Math.max(...each).toFixed(0)} ms, median ${each.sort((a, b) => a - b)[10].toFixed(0)} ms`;
});
await click("Close the editor", "body");

// Delivery: the panel, a level suggested for every section and used, everything mastered.
await step("open the delivery panel", async () => {
  await click("Master and deliver", "header");
  await until(`!!document.getElementById("dl-sections")`, 120000);
});
const rows = await ev(`document.querySelectorAll(".deliver-row").length`);
await step(`suggest and use the level for all ${rows} sections`, async () => {
  let used = 0;
  const each = [];
  for (let i = 0; i < rows; i++) {
    const t0 = performance.now();
    await click("Suggest the level", `.deliver-row:nth-child(${i + 1})`);
    if (await until(`!!document.querySelector(".deliver-row:nth-child(${i + 1}) [aria-label^='Suggested level']")`, 600000)) {
      each.push(performance.now() - t0);
      if (await click("Use this level", `.deliver-row:nth-child(${i + 1})`)) used++;
      await wait(300);
    }
  }
  return `${used} of ${rows} used; slowest ${(Math.max(...each) / 1000).toFixed(1)} s`;
});
await step("master every section", async () => {
  await click("Master every section", ".deliver");
  if (!(await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === ${rows}`, 3600000))) throw new Error("mastering did not finish");
});
const afterMaster = disk();

// The confirmations, by their buttons, and a proof-listener's sign-off (as in drive-deliver.mjs).
await setValue("#dl-name", "Timing script");
for (let i = 0; i < 8; i++) {
  if (!(await click("I ", ".deliver"))) if (!(await click("The names are right", ".deliver"))) break;
  await wait(400);
}
await inv("book_apply", { op: { op: "sign_off", section: null, by: "Timing script", role: "proof-listener", approved: true, notes: "", at: new Date().toISOString() } });
await click("Close delivery", "header");
await click("Master and deliver", "header");
await until(`!!document.getElementById("dl-sections")`, 120000);
await wait(1500);
const ready = (await panel()).includes("Ready: nothing stops the package");

await step("make the package (encode and check every MP3)", async () => {
  if (!ready) throw new Error(`the package is not ready: ${(await panel()).slice(0, 600)}`);
  await click("Make the package", ".deliver");
  if (!(await until(`/Ready to upload|Made, but incomplete|failed|stopped/i.test(document.querySelector(".deliver [aria-label='The package']")?.innerText ?? "")`, 7200000))) throw new Error("the package did not finish");
  return (await pkg()).split("\n")[0];
});
const afterPackage = disk();

// One chapter changed: mastered again and the package made again; only its file should be made again.
await step("change Chapter 8 (1 dB down for a second)", async () => {
  await inv("book_apply", { op: { op: "edit", section: ch8.id, edit: { edit: "gain", from: 48000, to: 96000, gain_db: -1 } } });
});
await click("Close delivery", "header");
await click("Master and deliver", "header");
await until(`!!document.getElementById("dl-sections")`, 120000);
await step("master the changed chapter again", async () => {
  await click("Master every section", ".deliver");
  if (!(await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === ${rows}`, 3600000))) throw new Error("mastering did not finish");
});
await inv("book_apply", { op: { op: "sign_off", section: null, by: "Timing script", role: "proof-listener", approved: true, notes: "Chapter 8 corrected", at: new Date().toISOString() } });
await click("Close delivery", "header");
await click("Master and deliver", "header");
await until(`!!document.getElementById("dl-sections")`, 120000);
await wait(1500);
await step("make the package again", async () => {
  await click("Make the package", ".deliver");
  await until(`!document.querySelector(".deliver [aria-label='The package']")`, 10000);
  if (!(await until(`/Ready to upload|Made, but incomplete|failed|stopped/i.test(document.querySelector(".deliver [aria-label='The package']")?.innerText ?? "")`, 7200000))) throw new Error("the package did not finish");
  const v = await inv("deliver_view");
  const ch = v.latest?.manifest.changes;
  return `${(await pkg()).split("\n")[0]}; made again: ${ch?.made_again.join(", ") ?? "?"}; unchanged: ${ch?.unchanged.length ?? "?"}`;
});
await click("Close delivery", "header");

// Closed and opened again, with everything made.
await step("close the book", async () => {
  // Through the page's own button, so the page draws the start screen again.
  if (!(await click("Close project", "body"))) throw new Error("no Close project button");
  if (!(await until(`!document.querySelector(".reader") && [...document.querySelectorAll("button")].some(b => b.textContent.trim() === ${JSON.stringify(opener)})`, 120000))) throw new Error("the book did not close");
});
await step("open it again", async () => {
  await click(opener, "body");
  if (!(await until(`!!document.querySelector(".reader .passage")`, 120000))) throw new Error("the book did not open");
});

clearInterval(sampler);
let peak = 0;
try {
  peak = Number(execFileSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${pid}).PeakWorkingSet64`], { encoding: "utf8" }).trim());
} catch {}
const diskAfter = disk();
const report = { project, when: new Date().toISOString(), steps, memory: { highest_sampled: highest, windows_peak: peak }, disk: { before: diskBefore, after_mastering: afterMaster, after_package: afterPackage, at_end: diskAfter } };
writeFileSync(out, JSON.stringify(report, null, 2));
console.log(`Program memory: highest sampled ${mb(highest)}, Windows' peak ${mb(peak)}`);
for (const [label, d] of Object.entries(report.disk)) console.log(`Disk ${label}: ${Object.entries(d).map(([k, v]) => `${k} ${mb(v)}`).join(", ")}; all ${mb(Object.values(d).reduce((a, b) => a + b, 0))}`);
ws.close();
process.exit(0);
