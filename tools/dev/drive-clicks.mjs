import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives finding and repairing mouth clicks (checklist 7b.04) in a development build, on a book made with
// `narrate-project demo-book FOLDER --clicks` (generated audio and generated clicks: nobody is recorded), with the
// output silenced. The
// script starts the program itself, with a fresh WebView2 data folder (so the booth is never opened and no input
// device is listed) and a DevTools port, on the second screen, and puts the owner's recent-projects list back at the
// end.
//   node tools/dev/drive-clicks.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor, the Mouth clicks group: the five clicks found and listed, the chapter unchanged; one heard
// before and after (a rebuild tried, not kept); one repaired, then the rest at once, each its own edit; one taken
// back out of order while the others stay; a repaired one heard before; one selected in the waveform; the list
// going stale after another change; searching again once all are repaired finds none. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-clicks-webview-${process.pid}`);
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
check("the editor opens on Chapter One, with the Mouth clicks group", await until(`!!document.getElementById("wave-canvas") && !!document.querySelector('[data-key="clicks-find"]')`, 30000));
await wait(1000);
const v0 = await view(one.id);
const items = () => ev(`[...document.querySelectorAll("#clicks-list li span")].map(s => s.textContent)`);
const summary = () => ev(`document.getElementById("clicks-summary")?.textContent ?? ""`);
const repairs = (v) => v.segments.filter((s) => s.repair);

await clickKey("clicks-find");
check("Find searches the chapter and lists the five clicks", await until(`document.querySelectorAll("#clicks-list li").length === 5`, 30000), String(await ev(`document.querySelectorAll("#clicks-list li").length`)));
const found = await items();
const times = found.map((t) => /at (\d:\d\d\.\d\d)/.exec(t)?.[1]);
check("at the places the clicks were put (0.95, 3.3, 4.5, 5.9 and 9.4 s)", JSON.stringify([...times].sort()) === JSON.stringify(["0:00.95", "0:03.30", "0:04.50", "0:05.90", "0:09.40"]), JSON.stringify(times));
// Loudest against the speech first (7b.11): "N dB over" counts as +N, "as loud as" 0, "N dB under" −N.
const loudness = found.map((t) => { const m = /(\d+) dB (under|over) the speech/.exec(t); return m ? (m[2] === "under" ? -1 : 1) * Number(m[1]) : 0; });
check("listed loudest first", loudness.every((v, i) => i === 0 || v <= loudness[i - 1]), JSON.stringify(loudness));
// Where the third and fourth listed are, to one decimal ("0:04.5") and to the second ("0:05").
const third = times[2].slice(0, -1);
const fourth = times[3].slice(0, 4);
check("each in words, marked clearly cleaner, not repaired", found.every((t) => /^Click \d at \d:\d\d\.\d\d, \d+\.\d ms, (\d+ dB (under|over)|as loud as) the speech around it; a rebuild is clearly cleaner\. Not repaired\.$/.test(t)), found[0]);
// (The status line is written a moment after it is cleared, so a screen reader says it again.)
check("the summary says so, and the status line too", (await summary()) === "Found 5 clicks: a rebuild is clearly cleaner for each. 0 repaired." && (await until(`document.getElementById("status").textContent === document.getElementById("clicks-summary")?.textContent`, 3000)), `${await summary()} / ${await status()}`);
check("finding changes nothing in the chapter", (await view(one.id)).revision === v0.revision);
await shot("clicks-1-found.png");

// Click 2, before and after: after tries a rebuild without keeping it.
await clickKey("click-2-before");
await wait(400);
check("Before plays a second either side, as it is", /^Listening before: click 2, a second either side, as it is\.$/.test(await status()), await status());
await clickKey("click-2-after");
check("After plays it with a rebuild tried, not kept", await until(`/^Listening after: click 2, a second either side, with a rebuild tried \\(not kept\\)\\.$/.test(document.getElementById("status").textContent)`, 10000), await status());
check("the chapter is still unchanged; the tried rebuild's file is in repairs", (await view(one.id)).revision === v0.revision && existsSync(join(folder, "repairs")) && readdirSync(join(folder, "repairs")).length === 1);

// Repair click 2 alone, then the rest at once.
await clickKey("click-2-repair");
check("Repair it repairs click 2 as one edit", await until(`/^Click 2 repaired, as its own edit\\.$/.test(document.getElementById("status").textContent)`, 15000), await status());
await until(`/Repaired\\.$/.test(document.querySelectorAll("#clicks-list li span")[1]?.textContent ?? "")`, 5000);
const v1 = await view(one.id);
check("its line says Repaired, its button is now Take it back, the summary counts it", /Repaired\.$/.test((await items())[1]) && (await ev(`!!document.querySelector('[data-key="click-2-back"]')`)) && /1 repaired\.$/.test(await summary()), await summary());
check("one piece of rebuilt audio, the chapter as long as it was, one more edit", repairs(v1).length === 1 && v1.length === v0.length && v1.undoCount === v0.undoCount + 1);
check("the list stays current after its own repair", (await summary()) !== "The chapter has changed since the search; find them again.");
check("Repair the clearly cleaner offers the other four", (await ev(`document.querySelector('[data-key="clicks-repair-clear"]')?.textContent`)) === "Repair the 4 marked clearly cleaner");
await clickKey("clicks-repair-clear");
check("they are repaired, said", await until(`/^Repaired 4 clicks, each as its own edit\\./.test(document.getElementById("status").textContent)`, 20000), await status());
await until(`/5 repaired\\.$/.test(document.getElementById("clicks-summary")?.textContent ?? "")`, 5000);
const v2 = await view(one.id);
check("all five repaired: five pieces of rebuilt audio, each its own edit, the length unchanged", repairs(v2).length === 5 && v2.undoCount === v0.undoCount + 5 && v2.length === v0.length && /5 repaired\.$/.test(await summary()), `${repairs(v2).length} pieces, ${v2.undoCount - v0.undoCount} edits`);
check("and the offer to repair them is gone", !(await ev(`!!document.querySelector('[data-key="clicks-repair-clear"]')`)));
await shot("clicks-2-repaired.png");

// Click 3 taken back on its own (not the latest edit).
await clickKey("click-3-back");
check("Take it back brings click 3 back, said", await until(`/^Click 3 is back as it was; the other repairs stay\\.$/.test(document.getElementById("status").textContent)`, 10000), await status());
await until(`/4 repaired\\.$/.test(document.getElementById("clicks-summary")?.textContent ?? "")`, 5000);
const v3 = await view(one.id);
const states = (await items()).map((t) => (/Repaired\.$/.test(t) ? "R" : "N")).join("");
check("click 3 is not repaired; the other four are", states === "RRNRR" && repairs(v3).length === 4, states);
check("as one more edit, named", v3.undoCount === v2.undoCount + 1 && new RegExp(`^Undo: Take back the rebuild of \\d+ ms at ${third.replace(".", "\\.")}$`).test(await ev(`document.querySelector('[data-key="undo"]').textContent`)), await ev(`document.querySelector('[data-key="undo"]').textContent`));
await clickKey("click-1-before");
await wait(400);
check("Before on a repaired click plays it as it was", /^Listening before: click 1, a second either side, as it was\.$/.test(await status()), await status());
await clickKey("click-1-after");
await wait(400);
check("After plays it repaired", /^Listening after: click 1, a second either side, repaired\.$/.test(await status()), await status());

// Select it: the waveform shows it closely, selected.
await ev(`document.querySelector('[aria-label="Select click 4"]').click()`);
await wait(600);
const vt = await ev(`document.getElementById("wave").getAttribute("aria-valuetext")`);
check("Select it selects click 4 in the waveform, in hundredths, with the focus there", new RegExp(`Selected ${fourth}\\.\\d\\d to ${fourth}\\.\\d\\d \\(\\d ms\\)\\.`).test(vt) && (await ev(`document.activeElement?.id === "wave"`)), vt);

// Another change makes the list stale; undo it, then all five are repaired again (undo brought back the take-back's
// repair) and a new search finds none.
await clickKey("undo");
await until(`/The chapter has changed since the search; find them again\\./.test(document.querySelector(".editor").textContent)`, 5000);
check("a change made elsewhere (undo) makes the list stale, in words", (await summary()) === "The chapter has changed since the search; find them again." && !(await ev(`!!document.getElementById("clicks-list")`)), await summary());
check("undo brought click 3's repair back", repairs(await view(one.id)).length === 5);
await clickKey("clicks-find");
check("searching again once all are repaired finds none", await until(`document.getElementById("clicks-summary")?.textContent === "No mouth clicks found in this chapter."`, 30000), await summary());
for (const s of (await book()).project.manifest.sections.filter((s) => s.id !== one.id && s.spoken_heading === "Chapter Two")) {
  await ev(`document.querySelector('[data-key="outline-${s.id}"]').click()`);
  await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter Two")`);
  await until(`!!document.querySelector('[data-key="clicks-find"]')`, 30000);
  await wait(800);
  await clickKey("clicks-find");
  check("Chapter Two, with no clicks put in it, has none found", await until(`document.getElementById("clicks-summary")?.textContent === "No mouth clicks found in this chapter."`, 30000), await summary());
}
await shot("clicks-3-none.png");

console.log(failures ? `${failures} FAILED` : "ALL PASS");
proc.kill();
await wait(1500);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
