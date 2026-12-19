import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives finding and softening plosives (checklist 7b.05) in a development build, on a book made with
// `narrate-project demo-book FOLDER --plosives` (generated audio and generated thumps: nobody is recorded), with the
// output silenced. The script starts the program itself, with a fresh WebView2 data folder (so the booth is never
// opened and no input device is listed) and a DevTools port, on the second screen, and puts the owner's
// recent-projects list back at the end.
//   node tools/dev/drive-plosives.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor, the Plosives group: the five thumps found and listed, the chapter unchanged; one heard before
// and after (a softening tried, not kept); one softened, then the rest at once, each its own edit; one taken back
// out of order while the others stay; a softened one heard before and after; one selected in the waveform; the list
// going stale after another change; searching again once all are softened finds none, and the softenings left no
// mouth clicks; Chapter Two has none. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-plosives-webview-${process.pid}`);
// The WebView2 processes let go of their folder a moment after the program closes: try for a few seconds, and leave
// it (in the temporary folder) rather than fail a run that passed.
const removeWebview = () => {
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {
    console.log(`(the WebView2 folder ${webview} was still in use and is left in the temporary folder)`);
  }
};
const restore = () => {
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  else rmSync(recentFile, { force: true });
};
// Stopped by an error: the list is put back at once, then the program closed.
const stopped = (e) => {
  console.log(`FAIL  the script stopped: ${e?.message ?? e}`);
  restore();
  proc.kill();
  setTimeout(() => {
    removeWebview();
    process.exit(1);
  }, 1500);
};
process.on("unhandledRejection", stopped);
process.on("uncaughtException", stopped);
const proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 900, 0x0014) | Out-Null`]);
let targets = [];
for (let i = 0; i < 120 && !targets.some((t) => t.type === "page"); i++) {
  try {
    targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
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
const inv = (cmd, args) => ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})}).then(r => JSON.stringify(r), e => "ERROR " + e)`);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (expr, ms = 15000) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const clickKey = (key) => ev(`(() => { const b = document.querySelector('[data-key="${key}"]'); if (!b) return false; b.click(); return true; })()`);
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
// A real key press in the focused element, through DevTools (so the page's own key handler runs).
const KEYCODES = { ArrowRight: 39, ArrowLeft: 37, "+": 187, Escape: 27, Home: 36 };
const press = async (key, shift = false) => {
  const base = { key, code: key.startsWith("Arrow") ? key : key === "+" ? "Equal" : key, windowsVirtualKeyCode: KEYCODES[key], modifiers: shift ? 8 : 0 };
  await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...base });
  if (key === "+") await send("Input.dispatchKeyEvent", { type: "char", text: "+", ...base });
  await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
};
// A real drag with the mouse across a fraction of an element's width.
const drag = async (selector, from, to) => {
  await ev(`document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: "center" })`);
  await wait(200);
  const r = JSON.parse(await ev(`JSON.stringify(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`));
  const y = r.top + r.height / 2;
  const at = (f) => r.left + r.width * f;
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at(from), y, button: "left", buttons: 1, clickCount: 1 });
  for (let k = 1; k <= 5; k++) await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(from + ((to - from) * k) / 5), y, button: "left", buttons: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at(to), y, button: "left", buttons: 0, clickCount: 1 });
};
const valueText = () => ev(`document.getElementById("wave").getAttribute("aria-valuetext")`);
const book = async () => JSON.parse(await inv("book_view"));
const view = async (section) => JSON.parse(await inv("edit_view", { section }));
const status = () => ev(`document.getElementById("status").textContent`);
const setKind = (k) => ev(`(() => { const s = document.getElementById("repair-kind"); s.value = ${JSON.stringify(k)}; s.dispatchEvent(new Event("change")); return s.value; })()`);
const peaksAt = async (section, from, to) => JSON.parse(await inv("edit_peaks", { section, from, to, columns: 20 }));

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
await inv("dev_book_open_path", { path: project });
await until(`!!document.querySelector(".reader")`);
const one = (await book()).project.manifest.sections.find((s) => s.spoken_heading === "Chapter One");
const folder = (await book()).project.folder;
await ev(`document.querySelector('[data-key="outline-${one.id}"]').click()`);
await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter One")`);
if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
check("the editor opens on Chapter One, with the Plosives group", await until(`!!document.getElementById("wave-canvas") && !!document.querySelector('[data-key="plosives-find"]')`, 30000));
await wait(1000);
const v0 = await view(one.id);
const items = () => ev(`[...document.querySelectorAll("#plosives-list li span")].map(s => s.textContent)`);
const summary = () => ev(`document.getElementById("plosives-summary")?.textContent ?? ""`);
const softened = (v) => v.segments.filter((s) => s.softened);
const statusIs = (re, ms = 15000) => until(`${re}.test(document.getElementById("status").textContent)`, ms);

await clickKey("plosives-find");
check("Find searches the chapter and lists the five plosives", await until(`document.querySelectorAll("#plosives-list li").length === 5`, 30000), String(await ev(`document.querySelectorAll("#plosives-list li").length`)));
const found = await items();
const times = found.map((t) => /at (\d:\d\d\.\d\d)/.exec(t)?.[1]);
check("at the places the thumps were put (1.0, 3.6, 7.0, 8.8 and 11.4 s)", JSON.stringify(times) === JSON.stringify(["0:00.99", "0:03.59", "0:06.99", "0:08.79", "0:11.39"]), JSON.stringify(times));
check("each in words: how long, how far it stands out, how far softening turns it down; not softened", found.every((t) => /^Plosive \d at \d:\d\d\.\d\d, \d+ ms, its low end \d+ dB over the sound around it; softening turns it down by \d+ dB\. Not softened\.$/.test(t)), found[0]);
check("the summary says so, and the status line too", (await summary()) === "Found 5 plosives: listen to each before and after. 0 softened." && (await until(`document.getElementById("status").textContent === document.getElementById("plosives-summary")?.textContent`, 3000)), `${await summary()} / ${await status()}`);
check("finding changes nothing in the chapter", (await view(one.id)).revision === v0.revision);
await shot("plosives-1-found.png");

// Plosive 2, before and after: after tries a softening without keeping it.
await clickKey("plosive-2-before");
check("Before plays a second either side, as it is", await statusIs(`/^Listening before: plosive 2, a second either side, as it is\\.$/`, 3000), await status());
await clickKey("plosive-2-after");
check("After plays it with a softening tried, not kept", await statusIs(`/^Listening after: plosive 2, a second either side, with a softening tried \\(not kept\\)\\.$/`, 10000), await status());
check("the chapter is still unchanged; the tried softening's file is in repairs", (await view(one.id)).revision === v0.revision && existsSync(join(folder, "repairs")) && readdirSync(join(folder, "repairs")).filter((f) => f.includes("-soft-")).length === 1);

// Soften plosive 2 alone, then the rest at once.
await clickKey("plosive-2-soften");
check("Soften it softens plosive 2 as one edit", await statusIs(`/^Plosive 2 softened, as its own edit\\.$/`), await status());
await until(`/Softened\\.$/.test(document.querySelectorAll("#plosives-list li span")[1]?.textContent ?? "")`, 5000);
const v1 = await view(one.id);
check("its line says Softened, its button is now Take it back, the summary counts it", /Softened\.$/.test((await items())[1]) && (await ev(`!!document.querySelector('[data-key="plosive-2-back"]')`)) && /1 softened\.$/.test(await summary()), await summary());
check("one piece of softened audio, the chapter as long as it was, one more edit, named", softened(v1).length === 1 && v1.length === v0.length && v1.undoCount === v0.undoCount + 1 && /^Undo: Soften the plosive of \d+ ms at 0:03\.\d$/.test(await ev(`document.querySelector('[data-key="undo"]').textContent`)), await ev(`document.querySelector('[data-key="undo"]').textContent`));
check("Soften all offers the other four", (await ev(`document.querySelector('[data-key="plosives-soften-all"]')?.textContent`)) === "Soften all 4");
await clickKey("plosives-soften-all");
check("they are softened, said", await statusIs(`/^Softened 4 plosives, each as its own edit\\./`, 20000), await status());
await until(`/5 softened\\.$/.test(document.getElementById("plosives-summary")?.textContent ?? "")`, 5000);
const v2 = await view(one.id);
check("all five softened: five pieces, each its own edit, the length unchanged", softened(v2).length === 5 && v2.undoCount === v0.undoCount + 5 && v2.length === v0.length, `${softened(v2).length} pieces, ${v2.undoCount - v0.undoCount} edits`);
check("and the offer to soften them is gone", !(await ev(`!!document.querySelector('[data-key="plosives-soften-all"]')`)));
await shot("plosives-2-softened.png");

// Plosive 3 taken back on its own (not the latest edit).
await clickKey("plosive-3-back");
check("Take it back brings plosive 3 back, said", await statusIs(`/^Plosive 3 is back as it was; the other softenings stay\\.$/`, 10000), await status());
await until(`/4 softened\\.$/.test(document.getElementById("plosives-summary")?.textContent ?? "")`, 5000);
const v3 = await view(one.id);
const states = (await items()).map((t) => (/Softened\.$/.test(t) ? "S" : "N")).join("");
check("plosive 3 is not softened; the other four are", states === "SSNSS" && softened(v3).length === 4, states);
check("as one more edit, named", v3.undoCount === v2.undoCount + 1 && /^Undo: Take back the softening of \d+ ms at 0:0[67]\.\d$/.test(await ev(`document.querySelector('[data-key="undo"]').textContent`)), await ev(`document.querySelector('[data-key="undo"]').textContent`));
await clickKey("plosive-1-before");
check("Before on a softened plosive plays it as it was", await statusIs(`/^Listening before: plosive 1, a second either side, as it was\\.$/`, 3000), await status());
await clickKey("plosive-1-after");
check("After plays it softened", await statusIs(`/^Listening after: plosive 1, a second either side, softened\\.$/`, 3000), await status());

await ev(`document.querySelector('[aria-label="Select plosive 4"]').click()`);
await wait(600);
const vt = await ev(`document.getElementById("wave").getAttribute("aria-valuetext")`);
check("Select it selects plosive 4 in the waveform, with the focus there", /Selected 0:08\.\d\d to 0:08\.\d\d \(\d+ ms\)\./.test(vt) && (await ev(`document.activeElement?.id === "wave"`)), vt);

await clickKey("undo");
await until(`/The chapter has changed since the search; find them again\\./.test(document.getElementById("plosives-summary")?.textContent ?? "")`, 5000);
check("a change made elsewhere (undo) makes the list stale, in words", (await summary()) === "The chapter has changed since the search; find them again." && !(await ev(`!!document.getElementById("plosives-list")`)), await summary());
check("undo brought plosive 3's softening back", softened(await view(one.id)).length === 5);
await clickKey("plosives-find");
check("searching again once all are softened finds none", await until(`document.getElementById("plosives-summary")?.textContent === "No plosives found in this chapter."`, 30000), await summary());
await clickKey("clicks-find");
check("and the softenings left no mouth clicks", await until(`document.getElementById("clicks-summary")?.textContent === "No mouth clicks found in this chapter."`, 30000), await ev(`document.getElementById("clicks-summary")?.textContent ?? ""`));
for (const s of (await book()).project.manifest.sections.filter((s) => s.spoken_heading === "Chapter Two")) {
  await ev(`document.querySelector('[data-key="outline-${s.id}"]').click()`);
  await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter Two")`);
  await until(`!!document.querySelector('[data-key="plosives-find"]')`, 30000);
  await wait(800);
  await clickKey("plosives-find");
  check("Chapter Two, with no thumps put in it, has none found", await until(`document.getElementById("plosives-summary")?.textContent === "No plosives found in this chapter."`, 30000), await summary());
}
await shot("plosives-3-none.png");

console.log(failures ? `${failures} FAILED` : "ALL PASS");
proc.kill();
await wait(1500);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
