import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives matching a pickup to its session (checklist 7b.08) in a development build, on a book made with
// `narrate-project demo-book FOLDER --pickup` (generated audio: Chapter One read one evening, and a pickup of its
// third phrase recorded the next day, warmer, duller and quieter over a louder room, logged and placed; nobody is
// recorded), with the output silenced. The script starts the program itself, with a fresh WebView2 data folder (so
// the booth is never opened and no input device is listed) and a DevTools port, on the second screen, and puts the
// owner's recent-projects list back at the end.
//   node tools/dev/drive-match.mjs EXE PROJECT PORT SHOTS
//
// Chapter One's editor, the Pickups and sessions group: comparing changes nothing; two sessions, the pickup's warned
// about for its louder, different room tone; the pickup in words, with its level and tone against the audio around
// it and the match suggested; heard before and after (tried, not kept); matched as one edit, said, the chapter's
// length and the pickup's place unchanged; compared again, it says Matched and needs listening; heard before (the
// match left out) and after; taken back as one more edit; undo brings the match back. Then the delivery panel: the
// preset's equalisation, a wrong band refused in words, two bands saved and said in the preset's words, and listening
// with the equalisation bypassed. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-match-webview-${process.pid}`);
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
await ev(`document.querySelector('[data-key="outline-${one.id}"]').click()`);
await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter One")`);
if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
check("the editor opens on Chapter One, with the Pickups and sessions group", await until(`!!document.getElementById("wave-canvas") && !!document.querySelector('[data-key="match-find"]')`, 30000));
await wait(1000);
const v0 = await view(one.id);
const pickup = (await book()).project.manifest.pickups[0];
const summary = () => ev(`document.getElementById("match-summary")?.textContent ?? ""`);
const sessionsText = () => ev(`[...document.querySelectorAll("#sessions-list li")].map(s => s.textContent)`);
const pickupText = () => ev(`document.querySelector('#matches-list li span')?.textContent ?? ""`);
const statusIs = (re, ms = 15000) => until(`${re}.test(document.getElementById("status").textContent)`, ms);
const undoText = () => ev(`[...document.querySelectorAll("button")].find(b => b.textContent.startsWith("Undo"))?.textContent ?? ""`);
const k = pickup.id;

// Compared: two sessions, the pickup's warned about; the pickup and the match suggested, in words.
await clickKey("match-find");
check("Compare finds two sessions and the placed pickup", await until(`document.getElementById("match-summary")?.textContent.startsWith("The chapter comes from 2 recording sessions")`, 30000), await summary());
check("the summary says one differs and none is matched, and the status line says it too", (await summary()) === "The chapter comes from 2 recording sessions; 1 differs in room tone. 1 placed pickup, 0 matched." && (await until(`document.getElementById("status").textContent === document.getElementById("match-summary")?.textContent`, 3000)), await summary());
const ss = await sessionsText();
console.log(`      ${ss.join("\n      ")}`);
check("session 1 is the main one", /^Session 1, started .* UTC on Generated audio \(demo book\): \d+\.\d s of this chapter, room tone −\d+\.\d dB\. Most of the chapter; the others are compared with it\.$/.test(ss[0] ?? ""), ss[0]);
check("session 2 (the next day) is warned about: louder room tone, and it sounds different", /^Session 2, started .* UTC on .*: \d\.\d s of this chapter, room tone −\d+\.\d dB\. Check: its room tone is \d+\.\d dB louder than session 1's, and it sounds different: \d+\.\d dB (more|less) around \d+ Hz; listen at the joins between them\.$/.test(ss[1] ?? ""), ss[1]);
check("its line is marked for review, in words as well", await ev(`document.querySelector('[data-key="session-2"]').classList.contains("needs-review")`));
let words = await pickupText();
console.log(`      ${words}`);
check("the pickup in words: its level and tone against the audio around it, and the match suggested", new RegExp(`^Pickup ${k} at 0:05\\.65 to 0:08\\.75: its speech is \\d\\.\\d dB (quieter|louder) than the audio around it; it has .*presence.*\\. Suggested: level [+−]\\d+\\.\\d dB, .*low shelf 150 Hz −\\d\\.\\d dB.*, which leaves the tone within \\d\\.\\d dB in every band\\. Listen before keeping it\\.$`).test(words), words);
check("comparing changes nothing in the chapter", (await view(one.id)).revision === v0.revision);
await shot("match-1-compared.png");

// Heard before and after, the match tried and not kept.
await clickKey(`match-${k}-before`);
check("Before plays it with a second either side, as recorded", await statusIs(`/^Listening before: pickup ${k}, a second either side, as recorded\\.$/`, 5000), await status());
await clickKey(`match-${k}-after`);
check("After plays it matched, tried and not kept", await statusIs(`/^Listening after: pickup ${k}, a second either side, matched \\(tried, not kept\\)\\.$/`, 10000), await status());
check("the chapter is still unchanged", (await view(one.id)).revision === v0.revision);

// Matched, as one edit.
await clickKey(`match-${k}-keep`);
check("Match it matches it as one edit, said", await statusIs(`/^Pickup ${k} matched to the audio around it, as one edit\\./`, 20000), await status());
check("the list is compared again and says it is matched", await until(`document.getElementById("match-summary")?.textContent.endsWith("1 placed pickup, 1 matched.")`, 30000), await summary());
const v1 = await view(one.id);
words = await pickupText();
check("its line says as recorded, Matched with the level and bands, and Needs listening", new RegExp(`^Pickup ${k} at 0:05\\.65 to 0:08\\.75, as it was recorded: .* Matched: level [+−]\\d+\\.\\d dB, .*\\. Needs listening\\.$`).test(words), words);
check("one more edit, named, the chapter as long as it was", v1.undoCount === v0.undoCount + 1 && v1.length === v0.length && /^Undo: Match 0:05\.7 to 0:08\.8 to the audio around it$/.test(await undoText()), await undoText());
const placed = (await book()).project.manifest.pickups[0];
check("the pickup is still placed, its fix still in the chapter", placed.status === "placed" && v1.segments.some((s) => s.take === placed.take));
check("its button is now Take the match back", await ev(`!!document.querySelector('[data-key="match-${k}-back"]') && !document.querySelector('[data-key="match-${k}-keep"]')`));
await shot("match-2-matched.png");
await clickKey(`match-${k}-before`);
check("Before now plays it with the match left out", await statusIs(`/^Listening before: pickup ${k}, a second either side, as recorded\\.$/`, 10000), await status());
await clickKey(`match-${k}-after`);
check("After plays it matched, as kept", await statusIs(`/^Listening after: pickup ${k}, a second either side, matched\\.$/`, 5000), await status());

// Taken back, then undo brings it back.
await clickKey(`match-${k}-back`);
check("Take the match back, said", await statusIs(`/^Pickup ${k} is back as it was recorded; the match is taken back\\.$/`, 20000), await status());
check("compared again: not matched, the match offered again", await until(`document.getElementById("match-summary")?.textContent.endsWith("1 placed pickup, 0 matched.") && !!document.querySelector('[data-key="match-${k}-keep"]')`, 30000), await summary());
const v2 = await view(one.id);
check("as one more edit, named", v2.undoCount === v1.undoCount + 1 && /^Undo: Take back the match, 0:05\.7 to 0:08\.8$/.test(await undoText()), await undoText());
await ev(`[...document.querySelectorAll("button")].find(b => b.textContent.startsWith("Undo"))?.click()`);
check("Undo brings the match back, and the list says it is out of date", await until(`document.getElementById("match-summary")?.textContent === "The chapter has changed since the comparison; compare again."`, 10000), await summary());
await clickKey("match-find");
check("compared again, it is matched", await until(`document.getElementById("match-summary")?.textContent.endsWith("1 placed pickup, 1 matched.")`, 30000), await summary());

// The preset's equalisation, in the delivery panel.
const click = (words, scope = ".deliver") => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const tick = (selector, on) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; if (e.checked !== ${on}) e.click(); return e.checked === ${on}; })()`);
check("the Master and deliver button is in the book's header", await click("Master and deliver", "header"));
check("the panel shows the sections", await until(`!!document.getElementById("dl-sections")`));
check("Add a delivery preset", await click("Add a delivery preset"));
await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz")`);
await setValue("#dl-book-preset", "named:Delivery");
await until(`document.querySelector(".deliver").innerText.includes("Preset: Delivery")`);
check("Change the preset", await click("Change", ".deliver [aria-labelledby='dl-presets']"));
check("the editor has five equalisation bands, each off, with a legend and a hint", await until(`document.querySelectorAll("[id^=pre-eq][id$=-shape]").length === 5 && [...document.querySelectorAll("[id^=pre-eq][id$=-shape]")].every(s => s.value === "off")`, 5000) && (await ev(`[...document.querySelectorAll(".deliver legend")].some(l => l.textContent === "Equalisation") && !!document.getElementById("pre-eq-hint")`)));
check("each band's fields are labelled", await ev(`["shape","hz","gain","q"].every(p => [1,2,3,4,5].every(n => document.querySelector("label[for=pre-eq" + n + "-" + p + "]")?.textContent.trim().length > 0))`));
await setValue("#pre-eq1-shape", "peak");
await setValue("#pre-eq1-hz", "3000");
await setValue("#pre-eq1-gain", "20");
await click("Save the preset");
check("a band's gain out of range is refused, in words", await statusIs(`/^Band 1: its gain is −15 to \\+15 dB\\.$/`, 3000), await status());
await setValue("#pre-eq1-gain", "1.5");
await setValue("#pre-eq1-q", "1.4");
await setValue("#pre-eq2-shape", "low_shelf");
await setValue("#pre-eq2-hz", "120");
await setValue("#pre-eq2-gain", "-2");
await shot("match-3-eq-editor.png");
check("Save the preset", await click("Save the preset"));
check("the preset says its equalisation", await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz, equalisation peak 3000 Hz +1.5 dB (width 1.4), low shelf 120 Hz −2.0 dB, gain 0.0 dB")`, 5000), await ev(`[...document.querySelectorAll(".deliver li")].find(l => l.textContent.startsWith("Delivery"))?.textContent ?? ""`));
const row = `.deliver-row:nth-child(${(await ev(`[...document.querySelectorAll(".deliver-row h4")].findIndex(h => h.textContent.startsWith("Chapter One"))`)) + 1})`;
check("Bypass equalisation is offered for listening", await tick("#dl-bypass-eq", true));
check("Listen as mastered (silenced)", await click("Listen as mastered", row));
check("it says the equalisation is bypassed", await statusIs(`/without equalisation/`, 10000), await status());
await click("Stop", row);
await shot("match-4-preset.png");

console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
ws.close();
proc.kill();
await wait(1500);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
