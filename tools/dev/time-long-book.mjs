import { execFileSync, execFile, spawn } from "node:child_process";
import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Times a long book in the release program (checklist 8.02, on generated audio): opening it, moving between
// chapters, the editor's waveform (the first time, cached, and zoomed in at places along the chapter, as scrubbing
// asks for it), its spectrogram and the finders of phase 07b, the delivery panel, suggesting every level, mastering
// everything, making the package, then changing one chapter and making it again, and last mastering everything with
// every stage on (hum, noise reduction, expander, equaliser, compressor, de-esser, limiter). It records the program's memory and the project's size on disk after each step.
//
// The book: `narrate-project demo-book FOLDER --hours 8` (generated audio; nobody is recorded), new for each run. The
// program: the release build, which the script starts with a fresh WebView2 data folder (so the page cannot remember an
// open booth and no input device is listed) and the book first in its recent projects; the owner's list is put back at
// the end. Nothing is played: the script never presses a Listen or Play button.
//   node tools/dev/time-long-book.mjs EXE PROJECT PORT REPORT.json

const [exe, project, port, out] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-long-webview-${process.pid}`);
const restore = () => {
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  else rmSync(recentFile, { force: true });
};
const leave = async (code) => {
  proc.kill();
  await new Promise((r) => setTimeout(r, 1500));
  restore();
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
  process.exit(code);
};
const stopped = (e) => {
  console.log(`FAIL  the script stopped: ${e?.message ?? e}`);
  void leave(1);
};
process.on("unhandledRejection", stopped);
process.on("uncaughtException", stopped);
writeFileSync(recentFile, JSON.stringify([project]));
const proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
const pid = proc.pid;
execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 900, 0x0014) | Out-Null`]);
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
// Phase 07b's tools on the same half-hour chapter: its spectrogram (worked out, then from the cache, then as
// scrubbing asks for it), each finder, and the scan that sends its issues to the pickup queue. The page must keep
// answering while a chapter is scanned: the longest wait for an answer from the program is measured beside each.
const spectro = (from, to) => ev(`window.__TAURI_INTERNALS__.invoke("edit_spectrogram", ${JSON.stringify({ section: ch8.id, from, to, columns: 1200 })}).then((r) => r.byteLength ?? r.length)`);
await step("Chapter 8's spectrogram, 1,200 columns", () => spectro(0, total).then((n) => `${n} bytes`));
await step("the same again (cached)", () => spectro(0, total).then((n) => `${n} bytes`));
await step("scrubbing the spectrogram: 10-second windows at 20 places", async () => {
  const each = [];
  for (let i = 0; i < 20; i++) {
    const from = Math.floor(((i * 7919) % 20) / 20 * (total - 480000));
    const t0 = performance.now();
    await spectro(from, from + 480000);
    each.push(performance.now() - t0);
  }
  return `slowest ${Math.max(...each).toFixed(0)} ms, median ${each.sort((a, b) => a - b)[10].toFixed(0)} ms`;
});
const answering = async (job) => {
  let done = false, longest = 0;
  const watched = job.finally(() => (done = true));
  while (!done) {
    const t0 = performance.now();
    await inv("edit_view", { section: ch8.id });
    longest = Math.max(longest, performance.now() - t0);
    await wait(20);
  }
  return [await watched, `longest wait for another answer ${longest.toFixed(0)} ms`];
};
for (const [cmd, list, words] of [["edit_find_clicks", "clicks", "find mouth clicks"], ["edit_find_plosives", "plosives", "find plosives"], ["edit_find_breaths", "breaths", "find breaths"]]) {
  await step(`${words} in Chapter 8`, async () => {
    const [r, waits] = await answering(inv(cmd, { section: ch8.id }));
    return `${r[list].length} found; ${waits}`;
  });
}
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

// Every mastering stage on (the owner's preset would have fewer), for the longest a book takes to master.
await inv("book_apply", { op: { op: "save_preset", preset: { name: "Every stage", narrator: "", setup: "", high_pass_hz: 80, remove_hum: true, noise_reduction: { reduction_db: 10 }, expander: { above_room_tone_db: 10, ratio: 1.5, range_db: 8, release_ms: 200 }, eq: [{ shape: "low_shelf", hz: 120, gain_db: -1, q: 1 }, { shape: "peak", hz: 300, gain_db: -1, q: 1 }, { shape: "peak", hz: 3000, gain_db: 1, q: 1 }, { shape: "high_shelf", hz: 9000, gain_db: 1, q: 1 }], compressor: { threshold_db: -24, ratio: 2, attack_ms: 10, release_ms: 150, makeup_db: 0 }, de_esser: { frequency_hz: 6000, threshold_db: -30, max_reduction_db: 4 }, gain_db: 0, limiter: { ceiling_db: -4, release_ms: 100, lookahead_ms: 5 } } } });
await inv("book_apply", { op: { op: "choose_preset", section: null, choice: { use: "named", preset: "Every stage" } } });
await click("Master and deliver", "header");
await until(`!!document.getElementById("dl-sections")`, 120000);
await step("master every section with every stage on", async () => {
  await click("Master every section", ".deliver");
  if (!(await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === ${rows}`, 3600000))) throw new Error("mastering did not finish");
  const hum = (await inv("book_view")).project.manifest.masters.filter((x) => x.hum_removed_hz?.length).length;
  return `hum removed in ${hum} masters`;
});
await click("Close delivery", "header");

// Last, because every suggestion must be dealt with before the book can be signed off (the generated phrases start and
// stop at once, and each hard edge is a click).
await step("suggest issues to listen to in Chapter 8", async () => {
  const [r, waits] = await answering(inv("proof_suggest", { section: ch8.id }));
  return `${r.found} found, ${r.added} added; ${waits}`;
});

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
await leave(0);
