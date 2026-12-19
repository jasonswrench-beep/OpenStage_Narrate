import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives finding and lowering breaths (checklist 7b.06) in a development build, on a book made with
// `narrate-project demo-book FOLDER --breaths` (generated audio and generated breaths: nobody is recorded), with the
// output silenced. The script starts the program itself, with a fresh WebView2 data folder (so the booth is never
// opened and no input device is listed) and a DevTools port, on the second screen, and puts the owner's
// recent-projects list back at the end.
//   node tools/dev/drive-breaths.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor, the Breaths group: the five breaths found and listed, only the loud one flagged, the chapter
// unchanged; one heard before and after (a lowering tried, not kept); an amount out of range refused; one lowered by
// 9 dB, then the rest at once by 6, each its own edit, the chapter's length unchanged; one taken back out of order
// while the others stay; a lowered one heard before and after; one selected in the waveform; the list going stale
// after another change; searching again finds the five lowered, none louder than the speech now, and the lowerings
// left no mouth clicks or plosives; Chapter Two has none. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-breaths-webview-${process.pid}`);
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
check("the editor opens on Chapter One, with the Breaths group", await until(`!!document.getElementById("wave-canvas") && !!document.querySelector('[data-key="breaths-find"]')`, 30000));
await wait(1000);
const v0 = await view(one.id);
const items = () => ev(`[...document.querySelectorAll("#breaths-list li span")].map(s => s.textContent)`);
const summary = () => ev(`document.getElementById("breaths-summary")?.textContent ?? ""`);
const lowered = (v) => v.segments.filter((s) => s.loweredDb !== null);
const statusIs = (re, ms = 15000) => until(`${re}.test(document.getElementById("status").textContent)`, ms);
const setDb = (text) => ev(`(() => { const i = document.getElementById("breaths-db"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new Event("input")); return i.value; })()`);
const undoText = () => ev(`document.querySelector('[data-key="undo"]').textContent`);

await clickKey("breaths-find");
check("Find searches the chapter and lists the five breaths", await until(`document.querySelectorAll("#breaths-list li").length === 5`, 30000), String(await ev(`document.querySelectorAll("#breaths-list li").length`)));
const found = await items();
const times = found.map((t) => { const m = /at (\d):(\d\d\.\d\d)/.exec(t); return m ? Number(m[1]) * 60 + Number(m[2]) : NaN; });
const put = [0.55, 3.15, 5.75, 8.25, 10.9];
check("at the places the breaths were put (0.55, 3.15, 5.75, 8.25 and 10.9 s, each found from a little before)", times.every((t, i) => t <= put[i] && t > put[i] - 0.06), JSON.stringify(times));
check("each in words: how long, how loud against the speech around it; not lowered", found.every((t) => /^Breath \d at \d:\d\d\.\d\d, \d+ ms, at \u2212\d+ dB against the speech around it at \u2212\d+ dB\.( Louder than the speech around it\.)? Not lowered\.$/.test(t)), found[0]);
check("only breath 4, put in louder than the speech, says so", found.map((t) => t.includes("Louder than the speech")).join() === "false,false,false,true,false", found[3]);
check("the summary says so, and the status line too", (await summary()) === "Found 5 breaths: listen to each before and after. 1 louder than the speech around it. 0 lowered." && (await until(`document.getElementById("status").textContent === document.getElementById("breaths-summary")?.textContent`, 3000)), `${await summary()} / ${await status()}`);
check("finding changes nothing in the chapter", (await view(one.id)).revision === v0.revision);
await shot("breaths-1-found.png");

// Breath 2, before and after: after tries the lowering without keeping it.
await clickKey("breath-2-before");
check("Before plays a second either side, as it is", await statusIs(`/^Listening before: breath 2, a second either side, as it is\\.$/`, 3000), await status());
await clickKey("breath-2-after");
check("After plays it lowered by the amount set, not kept", await statusIs(`/^Listening after: breath 2, a second either side, lowered by 6 dB \\(tried, not kept\\)\\.$/`, 10000), await status());
check("the chapter is still unchanged", (await view(one.id)).revision === v0.revision);

// An amount out of range is refused; then breath 2 lowered by 9 dB alone, and the rest at once by 6.
await setDb("0");
await clickKey("breath-2-lower");
check("an amount of 0 dB is refused, in words, and nothing changes", (await statusIs(`/^Lower breaths by 1 to 40 dB\\.$/`, 3000)) && (await view(one.id)).revision === v0.revision && (await ev(`document.activeElement?.id === "breaths-db"`)), await status());
await setDb("9");
await clickKey("breath-2-lower");
check("Lower it lowers breath 2 by 9 dB as one edit", await statusIs(`/^Breath 2 lowered by 9 dB, as its own edit\\.$/`), await status());
await until(`/Lowered by 9 dB\\.$/.test(document.querySelectorAll("#breaths-list li span")[1]?.textContent ?? "")`, 5000);
const v1 = await view(one.id);
check("its line says Lowered by 9 dB, its button is now Take it back, the summary counts it", /Lowered by 9 dB\.$/.test((await items())[1]) && (await ev(`!!document.querySelector('[data-key="breath-2-back"]')`)) && /1 lowered\.$/.test(await summary()), await summary());
check("its piece lowered 9 dB, the chapter as long as it was, one more edit, named", lowered(v1).length >= 1 && lowered(v1).every((s) => s.loweredDb === 9) && v1.length === v0.length && v1.undoCount === v0.undoCount + 1 && /^Undo: Turn down 0:03\.\d to 0:03\.\d by 9\.0 dB$/.test(await undoText()), await undoText());
await setDb("6");
check("Lower all offers the other four", (await ev(`document.querySelector('[data-key="breaths-lower-all"]')?.textContent`)) === "Lower all 4");
await clickKey("breaths-lower-all");
check("they are lowered, said", await statusIs(`/^Lowered 4 breaths by 6 dB, each as its own edit\\./`, 20000), await status());
await until(`/5 lowered\\.$/.test(document.getElementById("breaths-summary")?.textContent ?? "")`, 5000);
const v2 = await view(one.id);
check("all five lowered, each its own edit, the length unchanged", v2.undoCount === v0.undoCount + 5 && v2.length === v0.length && (await items()).every((t) => /Lowered by (6|9) dB\.$/.test(t)), `${v2.undoCount - v0.undoCount} edits`);
check("and the offer to lower them is gone", !(await ev(`!!document.querySelector('[data-key="breaths-lower-all"]')`)));
await shot("breaths-2-lowered.png");

// Breath 3 taken back on its own (not the latest edit).
await clickKey("breath-3-back");
check("Take it back brings breath 3 back, said", await statusIs(`/^Breath 3 is back as it was; the other lowerings stay\\.$/`, 10000), await status());
await until(`/4 lowered\\.$/.test(document.getElementById("breaths-summary")?.textContent ?? "")`, 5000);
const v3 = await view(one.id);
const states = (await items()).map((t) => (/Lowered by \d+ dB\.$/.test(t) ? "L" : "N")).join("");
check("breath 3 is not lowered; the other four are", states === "LLNLL", states);
check("as one more edit, named, the length unchanged", v3.undoCount === v2.undoCount + 1 && v3.length === v0.length && /^Undo: Take back the turn-down of \d+ ms at 0:05\.\d$/.test(await undoText()), await undoText());
await clickKey("breath-1-before");
check("Before on a lowered breath plays it as it was", await statusIs(`/^Listening before: breath 1, a second either side, as it was\\.$/`, 3000), await status());
await clickKey("breath-1-after");
check("After plays it lowered", await statusIs(`/^Listening after: breath 1, a second either side, lowered by 6 dB\\.$/`, 3000), await status());

await ev(`document.querySelector('[aria-label="Select breath 4"]').click()`);
await wait(600);
const vt = await ev(`document.getElementById("wave").getAttribute("aria-valuetext")`);
check("Select it selects breath 4 in the waveform, with the focus there", /Selected 0:08\.\d+ to 0:08\.\d+/.test(vt) && (await ev(`document.activeElement?.id === "wave"`)), vt);

await clickKey("undo");
await until(`/The chapter has changed since the search; find them again\\./.test(document.getElementById("breaths-summary")?.textContent ?? "")`, 5000);
check("a change made elsewhere (undo) makes the list stale, in words", (await summary()) === "The chapter has changed since the search; find them again." && !(await ev(`!!document.getElementById("breaths-list")`)), await summary());
await clickKey("breaths-find");
check("searching again finds the five, all lowered, and none louder than the speech now", await until(`document.getElementById("breaths-summary")?.textContent === "Found 5 breaths: listen to each before and after. None is louder than the speech around it. 5 lowered."`, 30000), await summary());
await clickKey("clicks-find");
check("the lowerings left no mouth clicks", await until(`document.getElementById("clicks-summary")?.textContent === "No mouth clicks found in this chapter."`, 30000), await ev(`document.getElementById("clicks-summary")?.textContent ?? ""`));
await clickKey("plosives-find");
check("and no plosives", await until(`document.getElementById("plosives-summary")?.textContent === "No plosives found in this chapter."`, 30000), await ev(`document.getElementById("plosives-summary")?.textContent ?? ""`));
await shot("breaths-3-again.png");
for (const s of (await book()).project.manifest.sections.filter((s) => s.spoken_heading === "Chapter Two")) {
  await ev(`document.querySelector('[data-key="outline-${s.id}"]').click()`);
  await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter Two")`);
  await until(`!!document.querySelector('[data-key="breaths-find"]')`, 30000);
  await wait(800);
  await clickKey("breaths-find");
  check("Chapter Two, with no breaths put in it, has none found", await until(`document.getElementById("breaths-summary")?.textContent === "No breaths found in this chapter."`, 30000), await summary());
}

console.log(failures ? `${failures} FAILED` : "ALL PASS");
proc.kill();
await wait(1500);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
