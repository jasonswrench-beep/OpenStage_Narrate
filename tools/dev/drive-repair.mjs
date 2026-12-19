import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives repairing a selection (checklist 7b.03) in a development build, on a book made with
// `narrate-project demo-book FOLDER --noisy` (generated audio: nobody is recorded), with the output silenced. The
// script starts the program itself, with a fresh WebView2 data folder (so the booth is never opened and no input
// device is listed) and a DevTools port, on the second screen, and puts the owner's recent-projects list back at the
// end.
//   node tools/dev/drive-repair.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor, the Repair group: a rebuild refused on too long a selection; a 10 ms span dragged on the
// zoomed waveform, rebuilt, listened to with and without, kept, its repair take and file, the audio changed only in
// the span, undo; turning a stretch down and filling one with room tone, each tried and kept; a tried repair dropped
// when the selection moves. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-repair-webview-${process.pid}`);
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
    rmSync(webview, { recursive: true, force: true });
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
check("the editor opens on Chapter One, with the Repair group", await until(`!!document.getElementById("wave-canvas") && !!document.getElementById("repair-kind")`, 30000));
await wait(1000);
const v0 = await view(one.id);
const rate = v0.rate;
check(
  "the group offers the three repairs, and Try",
  (await ev(`[...document.getElementById("repair-kind").options].map(o => o.textContent).join(" | ")`)) === "Turn it down by a set amount | Replace it with matching room tone | Rebuild it from the audio either side (up to 30 ms)" && (await ev(`!!document.querySelector('[data-key="repair-try"]')`)),
);

// Too long a selection to rebuild: refused, in words, with what to do instead.
await ev(`document.getElementById("wave").focus()`);
await press("Home");
for (let k = 0; k < 15; k++) await press("ArrowRight");
await press("ArrowRight", true);
await wait(300);
await setKind("rebuild");
await clickKey("repair-try");
await wait(600);
const refused = await status();
check("a 100 ms selection is refused for a rebuild, saying why and what to do", /up to 30 ms, and this selection is 100\.0 ms\. Select less .* or replace it with room tone/.test(refused), refused);
check("and nothing is being tried", !(await ev(`!!document.getElementById("repair-state")`)));

// A 10 ms span: zoom in to the smallest view, then drag across a twentieth of it.
await ev(`document.getElementById("wave").focus()`);
await press("Escape");
for (let k = 0; k < 8; k++) await press("+");
await wait(1500);
await drag("#wave-canvas", 0.45, 0.5);
await wait(600);
const sel = await valueText();
const ms = Number(/\((\d+) ms\)/.exec(sel)?.[1]);
check("dragging across the zoomed waveform selects about 10 ms", ms >= 5 && ms <= 15, sel);
await setKind("rebuild");
await clickKey("repair-try");
check("Try works the rebuild out and says what is tried", await until(`/^Trying: Rebuild \\d+ ms at \\d:\\d\\d\\.\\d from the audio either side\\.$/.test(document.getElementById("repair-state")?.textContent ?? "")`, 15000), await ev(`document.getElementById("repair-state")?.textContent`));
check("and plays it with two seconds either side (said)", await until(`/Listening with it, from two seconds before to two after/.test(document.getElementById("status").textContent)`, 5000), await status());
const repairsDir = join(folder, "repairs");
const filesTried = existsSync(repairsDir) ? readdirSync(repairsDir) : [];
check("its file is written in the project's repairs folder", filesTried.length === 1 && filesTried[0].endsWith(".wav"), filesTried.join(", "));
check("but the chapter is unchanged until it is kept", (await view(one.id)).revision === v0.revision);
await clickKey("repair-without");
await wait(400);
check("Listen without it plays the chapter as it is", /Listening without the repair/.test(await status()));
await clickKey("repair-with");
await wait(400);
check("Listen with the repair plays it again", /Listening with the repair, two seconds either side/.test(await status()));
await shot("repair-1-tried.png");
const beforeKeep = await view(one.id);
await clickKey("repair-keep");
await until(`!document.getElementById("repair-state")`, 10000);
await wait(800);
const after = await view(one.id);
const rebuilt = after.segments.find((s) => s.repair);
check("Keep the repair makes it one edit, said, with undo offered", !!rebuilt && after.revision > beforeKeep.revision && /^Kept: Rebuild/.test(await status()) && /^Undo: Rebuild/.test(await ev(`document.querySelector('[data-key="undo"]').textContent`)), await status());
check("the rebuilt piece is the span, from a repair take, with the length unchanged", !!rebuilt && rebuilt.len >= 0.005 * rate && rebuilt.len <= 0.015 * rate && after.length === beforeKeep.length);
const m1 = (await book()).project.manifest;
const take = m1.takes.find((t) => t.id === rebuilt?.take);
check("the repair take is in the project, kind repair, its file the one written", take?.kind === "repair" && take.file === `repairs/${filesTried[0]}` && take.bits === 32);
const pIn = await peaksAt(one.id, rebuilt.start - rate, rebuilt.start + rebuilt.len + rate);
check("the waveform still draws there", Array.isArray(pIn) && pIn.length === 20);
// The piece under the cursor says what it is: a click inside the span (the view is still the closest zoom).
await drag("#wave-canvas", 0.475, 0.475);
await until(`/rebuilt audio/.test(document.querySelector(".editor").textContent)`, 3000);
check("the piece under the cursor is called rebuilt audio", await ev(`/rebuilt audio/.test(document.querySelector(".editor").textContent)`));
await shot("repair-2-kept.png");
await clickKey("undo");
await wait(1000);
const undone = await view(one.id);
check("undo takes the rebuild back; the repair take stays in the project", !undone.segments.some((s) => s.repair) && (await book()).project.manifest.takes.some((t) => t.kind === "repair"));

// Turning a stretch down, and filling one with room tone.
await clickKey("zoom-all");
await wait(800);
await ev(`document.getElementById("wave").focus()`);
await press("Escape");
await press("Home");
for (let k = 0; k < 20; k++) await press("ArrowRight");
for (let k = 0; k < 5; k++) await press("ArrowRight", true);
await wait(300);
await setKind("turn_down");
check("Turn it down shows its amount", await until(`!!document.getElementById("repair-db")`, 3000));
await ev(`document.getElementById("repair-db").value = "9"`);
await clickKey("repair-try");
check("trying it says what it is", await until(`/^Trying: Turn down 0:02\.0 to 0:02\.5 by 9\.0 dB\.$/.test(document.getElementById("repair-state")?.textContent ?? "")`, 10000), await ev(`document.getElementById("repair-state")?.textContent`));
await clickKey("repair-keep");
await until(`!document.getElementById("repair-state")`, 10000);
await wait(800);
const down = await view(one.id);
const g = down.segments.filter((s) => s.start >= 2 * rate - 1 && s.start + s.len <= 2.5 * rate + 1);
check("kept: the stretch is 9 dB lower than it was", g.length > 0 && g.every((s) => Math.abs(s.gainDb + 9) < 1e-9), JSON.stringify(g.map((s) => s.gainDb)));

await ev(`document.getElementById("wave").focus()`);
for (let k = 0; k < 10; k++) await press("ArrowRight", true);
await wait(300);
await setKind("room_tone");
await clickKey("repair-try");
check("room tone is tried over the selection", await until(`/^Trying: Room tone over/.test(document.getElementById("repair-state")?.textContent ?? "")`, 10000), await ev(`document.getElementById("repair-state")?.textContent`));
// Moving the selection drops the repair being tried.
await ev(`document.getElementById("wave").focus()`);
await press("ArrowRight", true);
await wait(400);
check("moving the selection drops the repair being tried, at once, and the focus stays in the waveform", !(await ev(`!!document.getElementById("repair-state")`)) && (await ev(`document.activeElement?.id === "wave"`)));
await press("ArrowLeft", true);
await wait(300);
await clickKey("repair-try");
await until(`!!document.getElementById("repair-state")`, 10000);
await clickKey("repair-keep");
await until(`!document.getElementById("repair-state")`, 10000);
await wait(800);
const rt = await view(one.id);
check("kept: room tone fills it, and the chapter is as long as it was", rt.segments.some((s) => s.roomTone) && rt.length === v0.length);
await shot("repair-3-down-and-room-tone.png");

console.log(failures ? `${failures} FAILED` : "ALL PASS");
proc.kill();
await wait(1500);
restore();
rmSync(webview, { recursive: true, force: true });
process.exit(failures ? 1 : 0);
