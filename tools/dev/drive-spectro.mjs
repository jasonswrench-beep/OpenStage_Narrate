import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives the spectrogram (checklist 7b.02) in a development build, on a book made with
// `narrate-project demo-book FOLDER --noisy` (generated audio: nobody is recorded), with the output silenced. The
// script starts the program itself, with a fresh WebView2 data folder (so the booth is never opened and no input
// device is listed) and a DevTools port, on the second screen, and puts the owner's recent-projects list back at the
// end.
//   node tools/dev/drive-spectro.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor: the spectrogram below the waveform, in the same focusable element; its shades (speech dark,
// the room light); a selection made with the keys shown in both and said in words; a selection dragged on the
// spectrogram, the same; zoom; hiding and showing it; the command's answer. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-spectro-webview-${process.pid}`);
const restore = () => {
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  else rmSync(recentFile, { force: true });
};
process.on("unhandledRejection", (e) => {
  console.log(`FAIL  the script stopped: ${e?.message ?? e}`);
  proc.kill();
  setTimeout(() => {
    restore();
    process.exit(1);
  }, 1500);
});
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
const KEYCODES = { ArrowRight: 39, ArrowLeft: 37, "+": 187, Escape: 27 };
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
// The spectrogram canvas's pixels: how many shades, how many dark and light, and the colour at a place.
const pixels = (expr) => ev(`(() => { const c = document.getElementById("spectro-canvas"); if (!c) return null; const g = c.getContext("2d"); const d = g.getImageData(0, 0, c.width, c.height).data; ${expr} })()`);
const valueText = () => ev(`document.getElementById("wave").getAttribute("aria-valuetext")`);
const book = async () => JSON.parse(await inv("book_view"));

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
await inv("dev_book_open_path", { path: project });
await until(`!!document.querySelector(".reader")`);
const one = (await book()).project.manifest.sections.find((s) => s.spoken_heading === "Chapter One");
await ev(`document.querySelector('[data-key="outline-${one.id}"]').click()`);
await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter One")`);
if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
check("the editor opens on Chapter One", await until(`!!document.getElementById("wave-canvas")`, 30000));
check("the spectrogram is drawn below the waveform", await until(`!!document.getElementById("spectro-canvas") && document.getElementById("spectro-canvas").width > 100`, 30000));
await wait(1500);
check(
  "it is inside the waveform's one focusable element, hidden from screen readers itself",
  await ev(`(() => { const w = document.getElementById("wave"), s = document.getElementById("spectro-canvas"); return w.contains(s) && s.getAttribute("aria-hidden") === "true" && w.getAttribute("tabindex") === "0" && w.getAttribute("role") === "slider"; })()`),
);
check("the element's name says it has both", (await ev(`document.getElementById("wave").getAttribute("aria-label")`)).includes("waveform and spectrogram"));
check("the help under it says what the spectrogram shows", (await ev(`document.getElementById("wave-help").textContent`)).includes("Selecting in either selects in both"));
const shades = await pixels(`const seen = new Set(); let dark = 0, light = 0; for (let i = 0; i < d.length; i += 4) { seen.add(d[i] << 16 | d[i + 1] << 8 | d[i + 2]); const l = d[i] + d[i + 1] + d[i + 2]; if (l < 300) dark++; else if (l > 600) light++; } return { shades: seen.size, dark: dark / (d.length / 4), light: light / (d.length / 4) };`);
check("it has many shades, dark (speech) and light (the room) both", shades.shades > 40 && shades.dark > 0.02 && shades.light > 0.1, `${shades.shades} shades; ${(shades.dark * 100).toFixed(1)}% dark, ${(shades.light * 100).toFixed(1)}% light`);
const bytes = JSON.parse(await ev(`window.__TAURI_INTERNALS__.invoke("edit_spectrogram", { section: ${JSON.stringify(one.id)}, from: 0, to: 480000, columns: 200 }).then(b => JSON.stringify({ n: b.byteLength, bands: new DataView(b).getUint32(0, true) }), e => JSON.stringify({ error: String(e) }))`));
check("the command sends the bands and 200 columns", bytes.bands === 96 && bytes.n === 4 + 97 * 4 + 8 + 200 * 96, JSON.stringify(bytes));
const cache = await ev(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => v.project.folder)`);
await shot("spectro-1-chapter.png");

// A selection with the keys: shown in both, said in words.
await ev(`document.getElementById("wave").focus()`);
const before = await valueText();
for (let k = 0; k < 10; k++) await press("ArrowRight");
for (let k = 0; k < 20; k++) await press("ArrowRight", true);
await wait(600);
const keyed = await valueText();
check("Shift with the arrows selects, and the words say so", keyed !== before && /Selected .+ \(2\.0 s\)/.test(keyed), keyed);
const bar = await pixels(`let n = 0; for (let x = 0; x < c.width; x++) { const i = (2 * c.width + x) * 4; if (d[i] === 31 && d[i + 1] === 95 && d[i + 2] === 191) n++; } return n;`);
check("the selection is drawn on the spectrogram (its bar along the top)", bar > 10, `${bar} columns`);
const waveSel = await ev(`(() => { const c = document.getElementById("wave-canvas"), d = c.getContext("2d").getImageData(0, 1, c.width, 1).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] === 220 && d[i + 1] === 232 && d[i + 2] === 247) n++; return n; })()`);
check("and on the waveform, the same stretch", Math.abs(waveSel - bar) <= 4, `${waveSel} columns on the waveform, ${bar} on the spectrogram`);
await shot("spectro-2-keys.png");

// A selection dragged across the spectrogram: the same selection, the same words.
await drag("#spectro-canvas", 0.3, 0.5);
await wait(600);
const dragged = await valueText();
check("dragging across the spectrogram selects", /Selected/.test(dragged) && dragged !== keyed, dragged);
check("it puts the focus on the waveform's element, so the keys go on from there", await ev(`document.activeElement?.id === "wave"`));
check("the words under it are the same as the element's", (await ev(`document.getElementById("wave-place").textContent`)) === dragged);
await press("Escape");
await wait(300);
check("Escape clears it, in both", /Nothing selected/.test(await valueText()) && (await pixels(`let n = 0; for (let x = 0; x < c.width; x++) { const i = (2 * c.width + x) * 4; if (d[i] === 31 && d[i + 1] === 95 && d[i + 2] === 191) n++; } return n;`)) === 0);

// Zoom: the spectrogram follows the waveform's view.
const sig = () => pixels(`let h = 0; for (let i = 0; i < d.length; i += 4 * 97) h = (h * 31 + d[i]) >>> 0; return h;`);
const s0 = await sig();
await press("+");
await press("+");
await press("+");
await wait(1500);
check("zooming in draws the spectrogram again, closer", (await sig()) !== s0);
await shot("spectro-3-zoomed.png");

// Hiding and showing it.
await clickKey("spectrogram");
await until(`!document.getElementById("spectro-canvas")`, 5000);
check("Spectrogram: hidden takes it away and says so", !(await ev(`!!document.getElementById("spectro-canvas")`)) && (await ev(`document.querySelector('[data-key="spectrogram"]').getAttribute("aria-pressed")`)) === "false" && (await ev(`document.getElementById("wave").getAttribute("aria-label")`)).startsWith("The chapter's audio. The cursor"));
await clickKey("spectrogram");
check("and it comes back", await until(`!!document.getElementById("spectro-canvas") && document.querySelector('[data-key="spectrogram"]').getAttribute("aria-pressed") === "true"`, 5000));
check("the spectrograms are cached in the project's edits/spectro folder", existsSync(join(cache, "edits", "spectro")) && (await import("node:fs")).readdirSync(join(cache, "edits", "spectro")).some((f) => f.endsWith(".spectro")));

console.log(failures ? `${failures} FAILED` : "ALL PASS");
proc.kill();
await wait(1500);
restore();
rmSync(webview, { recursive: true, force: true });
process.exit(failures ? 1 : 0);
