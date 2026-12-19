import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives the noise reduction (checklist 7b.01) in a development build, on a book made with
// `narrate-project demo-book FOLDER --noisy` (generated audio in a noisy room, with an approved room tone: nobody is
// recorded), with the output silenced (nothing is heard). The script starts the program itself, with a fresh WebView2
// data folder (the page cannot remember an open booth, so the booth is never opened and no input device is listed) and
// a DevTools port, on the second screen, and puts the owner's recent-projects list back at the end.
//   node tools/dev/drive-noise.mjs EXE PROJECT PORT SHOTS
//
// Through the panel's own buttons: the Delivery preset; the suggested level says the room is too noisy; noise
// reduction and the expander set in the preset's editor; the suggestion again, now with the room tone before and
// after; the level used; Chapter One mastered, its file's room tone under ACX's -60 dB; listening as mastered with the
// noise reduction bypassed. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-noise-webview-${process.pid}`);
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
execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 860, 0x0014) | Out-Null`]);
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
const text = () => ev(`document.querySelector(".deliver")?.innerText ?? ""`);
const status = () => ev(`document.getElementById("status")?.textContent ?? ""`);
const click = (words, scope = ".deliver") => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const tick = (selector, on) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; if (e.checked !== ${on}) e.click(); return e.checked === ${on}; })()`);
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
const view = async () => JSON.parse(await inv("deliver_view"));

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
await inv("dev_book_open_path", { path: project });
await until(`!!document.querySelector(".reader")`);
check("the Master and deliver button is in the book's header", await click("Master and deliver", "header"));
check("the panel shows the sections", await until(`!!document.getElementById("dl-sections")`));
let v = await view();
const row = `.deliver-row:nth-child(${v.sections.findIndex((s) => s.heading === "Chapter One") + 1})`;
const suggestion = `${row} [aria-label^='Suggested level']`;

// The Delivery preset alone: the room is too noisy for the level to be raised.
check("Add a delivery preset", await click("Add a delivery preset"));
await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz")`);
check("the book is mastered with it", await setValue("#dl-book-preset", "named:Delivery"));
await until(`document.querySelector(".deliver").innerText.includes("Preset: Delivery")`);
await click("Suggest the level", row);
check("a level is suggested", await until(`!!document.querySelector(${JSON.stringify(suggestion)})`, 20000));
let words = await ev(`document.querySelector(${JSON.stringify(suggestion)}).innerText`);
check("without noise reduction it says the room is too noisy", words.includes("reduce the noise"), words.split("\n").find((w) => w.includes("reduce the noise")) ?? words);
await shot("noise-1-too-noisy.png");

// Noise reduction and the expander, set in the preset's editor.
check("Change the preset", await click("Change", ".deliver [aria-labelledby='dl-presets']"));
check("the editor has the noise reduction's fields", await until(`!!document.getElementById("pre-nr") && !!document.getElementById("pre-exp") && !!document.getElementById("pre-exr")`, 5000));
const labelled = await ev(`["pre-nr","pre-exp","pre-exr"].every(i => document.querySelector("label[for=" + i + "]")?.textContent.length > 0 && document.getElementById(i).getAttribute("aria-describedby"))`);
check("each new field has a label and a hint", labelled);
await shot("noise-2-editor.png");
await setValue("#pre-nr", "18");
await setValue("#pre-exp", "6");
await setValue("#pre-exr", "6");
check("Save the preset", await click("Save the preset"));
check("the preset says what it does", await until(`document.querySelector(".deliver").innerText.includes("noise reduction up to −18.0 dB, expander 2:1 from 6 dB above the room tone")`, 5000));

// The suggestion again: the room tone before and after, nothing needing a person.
await click("Suggest the level", row);
await until(`document.querySelector(${JSON.stringify(suggestion)})?.innerText.includes("Room tone as recorded") ?? false`, 20000);
words = await ev(`document.querySelector(${JSON.stringify(suggestion)})?.innerText ?? ""`);
const line = words.split("\n").find((w) => w.startsWith("Room tone as recorded")) ?? "";
console.log(`      ${line}`);
console.log(`      ${words.split("\n").find((w) => w.startsWith("The noise reduction")) ?? ""}`);
const [before, after] = [...line.matchAll(/−(\d+\.\d) dB/g)].map((m) => -Number(m[1]));
check("the room tone is said before and after", before > -58 && before < -52 && after <= -62, `${before} → ${after}`);
check("nothing needs a person", !words.includes("Needs you"), words);
await shot("noise-3-suggested.png");
check("Use this level", await click("Use this level", row));
await wait(500);

// Mastered: the file itself is under the noise-floor limit, and records the room tone it learned from.
check("Master Chapter One", await click("Master", row));
check("it is mastered", await until(`document.querySelector(${JSON.stringify(row)})?.innerText.includes("Mastered, matches its edit") ?? false`, 60000));
v = await view();
const m = v.sections.find((s) => s.heading === "Chapter One").master;
check("the master's room tone is under −60 dB", m.measured.noise_floor_db !== null && m.measured.noise_floor_db < -60, `${m.measured.noise_floor_db?.toFixed(1)} dB, level ${m.measured.rms_db.toFixed(1)} dB RMS, peak ${m.measured.sample_peak_db.toFixed(1)} dBFS`);
check("the master records the room tone it was learned from", !!m.room_tone, m.room_tone);
check("the voice was barely changed", m.voice_change_db > -1, `${m.voice_change_db?.toFixed(2)} dB`);
check("the row says no listening is needed for the voice", !(await ev(`document.querySelector(${JSON.stringify(row)}).innerText`)).includes("turned the voice down"));

// Listening with the noise reduction bypassed.
check("Bypass noise reduction", await tick("#dl-bypass-noise_reduction", true));
check("Listen as mastered (silenced)", await click("Listen as mastered", row));
check("it says the noise reduction is bypassed", await until(`document.getElementById("status").textContent.includes("without noise reduction")`, 10000), await status());
await click("Stop", row);
await shot("noise-4-mastered.png");

console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
ws.close();
proc.kill();
await wait(1500);
restore();
rmSync(webview, { recursive: true, force: true });
process.exit(failures ? 1 : 0);
