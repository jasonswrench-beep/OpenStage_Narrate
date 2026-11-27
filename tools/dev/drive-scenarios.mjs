// Drives a development build through the checker's harder paths (development check only): cancelling a check,
// a file changing after it was checked, and playback. Prints PASS or FAIL for each.
//   node tools/dev/drive-scenarios.mjs PORT LONG.wav SHORT_FOLDER SCRATCH_FOLDER
import { appendFileSync, copyFileSync, mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";

const [port, longFile, shortFolder, scratch] = process.argv.slice(2);
let targets;
for (let i = 0; i < 60; i++) {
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
  if (d.result.exceptionDetails) throw new Error(JSON.stringify(d.result.exceptionDetails));
  return d.result.result.value;
};
const inv = (cmd, args) => ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})}).then(r => JSON.stringify(r))`);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const redraw = () => ev(`window.dispatchEvent(new Event("focus")); new Promise(r => setTimeout(r, 500))`);
const text = () => ev(`document.getElementById("main").innerText`);
const until = async (expr, ms = 60000) => {
  for (let t = 0; t < ms; t += 200) {
    if (await ev(expr)) return true;
    await wait(200);
  }
  return false;
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
await wait(1500);
// The checker is under the "Check files" tab.
await ev(`document.getElementById("tab-checker")?.click()`);

// 1. Cancel partway: the long file is checked first, and cancelled while it is being read.
await inv("clear_files");
await inv("dev_add_paths", { paths: [longFile, shortFolder] });
await inv("set_mode", { mode: "files" });
await redraw();
await ev(`document.querySelector('[data-key="check"]').click()`);
check("a running check shows its progress and a Cancel button", await until(`!!document.querySelector("progress") && !!document.querySelector('[data-key="cancel"]')`, 5000));
await wait(300);
await ev(`document.querySelector('[data-key="cancel"]').click()`);
check("cancelling ends the check", await until(`!document.querySelector("progress")`, 30000));
const afterCancel = await text();
check("the files not reached are named", /The check was cancelled before \d+ file/.test(afterCancel));
check("saving is blocked after a cancel", await ev(`[...document.querySelectorAll("button")].find(b => b.textContent.startsWith("Save the report"))?.disabled ?? true`));
check("the list of files is kept", (await ev(`document.querySelectorAll("table.files tbody tr").length`)) > 1);

// 2. A file that changes after it was checked makes the report stale.
rmSync(scratch, { recursive: true, force: true });
mkdirSync(scratch, { recursive: true });
const copy = join(scratch, "Chapter 9.mp3");
copyFileSync(join(shortFolder, "Chapter 01 cbr192.mp3"), copy);
await inv("clear_files");
await inv("dev_add_paths", { paths: [copy] });
await redraw();
await ev(`document.querySelector('[data-key="check"]').click()`);
check("a complete check finishes", await until(`!!document.getElementById("results-heading") && !document.querySelector("progress")`));
check("saving is allowed for a current report", !(await ev(`[...document.querySelectorAll("button")].find(b => b.textContent.startsWith("Save the report")).disabled`)));
appendFileSync(copy, Buffer.from("changed after checking"));
await redraw();
const afterChange = await text();
check("a changed file is reported as changed", afterChange.includes("Chapter 9.mp3 changed, or was replaced or moved, since it was checked"));
check("saving is blocked for a stale report", await ev(`[...document.querySelectorAll("button")].find(b => b.textContent.startsWith("Save the report")).disabled`));
check("the export command refuses too", (await ev(`window.__TAURI_INTERNALS__.invoke("export_report", { kind: "pdf" }).then(() => "saved", e => String(e))`)).includes("changed since it was checked"));

// 3. Playback: one second of the file's room tone (-70 dB), so the real output path runs without being heard.
await ev(`window.__playEvents = []; window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: "playback", target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback(e => window.__playEvents.push(e.payload)) })`);
await inv("play", { file: 0, start: 0, end: 1 });
check("playback starts and ends on the real output", await until(`window.__playEvents.length >= 2`, 15000), await ev(`JSON.stringify(window.__playEvents)`));
check("playback reports no error", await ev(`window.__playEvents.every(e => !e.error)`));

console.log(failures ? `${failures} scenario check(s) failed` : "All scenario checks passed");
process.exit(failures ? 1 : 0);
