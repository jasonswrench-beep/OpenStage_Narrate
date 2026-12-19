import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives the hum removal (checklist 7b.07) in a development build, on a book made with
// `narrate-project demo-book FOLDER --hum` (generated audio with a 60 Hz mains buzz, and an approved room tone with the
// same buzz: nobody is recorded), with the output silenced (nothing is heard). The script starts the program itself,
// with a fresh WebView2 data folder (so the booth is never opened and no input device is listed) and a DevTools port,
// on the second screen, and puts the owner's recent-projects list back at the end.
//   node tools/dev/drive-hum.mjs EXE PROJECT PORT SHOTS
//
// Through the panel's own controls: the Delivery preset; hum removal ticked in the preset's editor (a labelled box
// with its hint); the suggestion naming the frequencies found; Chapter One mastered, its record and its row naming
// the frequencies removed; listening as mastered with the hum removal bypassed; hum removal ticked off again, which
// makes the master out of date. PASS or FAIL for each step.

const [exe, project, port, shots] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-hum-webview-${process.pid}`);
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
const FOUND = "Mains hum found in the room tone, to be removed at 60, 120, 180, 240, 300 and 420 Hz only.";
const REMOVED = "Mains hum found in the room tone, removed at 60, 120, 180, 240, 300 and 420 Hz only.";

check("Add a delivery preset", await click("Add a delivery preset"));
await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz")`);
check("the book is mastered with it", await setValue("#dl-book-preset", "named:Delivery"));
await until(`document.querySelector(".deliver").innerText.includes("Preset: Delivery")`);
await click("Suggest the level", row);
check("a level is suggested", await until(`!!document.querySelector(${JSON.stringify(suggestion)})`, 20000));
let words = await ev(`document.querySelector(${JSON.stringify(suggestion)}).innerText`);
check("without hum removal the suggestion says nothing of hum", !words.includes("hum"), words);

// Hum removal ticked in the preset's editor.
check("Change the preset", await click("Change", ".deliver [aria-labelledby='dl-presets']"));
check("the editor has the hum removal box, off", await until(`document.getElementById("pre-hum")?.type === "checkbox" && document.getElementById("pre-hum").checked === false`, 5000));
check("it has a label and a hint", await ev(`document.querySelector("label[for=pre-hum]")?.textContent.trim() === "Remove mains hum" && document.getElementById(document.getElementById("pre-hum").getAttribute("aria-describedby"))?.textContent.includes("found in the approved room tone")`));
await shot("hum-1-editor.png");
check("tick it", await tick("#pre-hum", true));
check("Save the preset", await click("Save the preset"));
check("the preset says what it does, hum removal first", await until(`document.querySelector(".deliver").innerText.includes("Delivery: mains hum removed where the room tone has it, high-pass 80 Hz")`, 5000));

// The suggestion again: the frequencies found in the room tone.
await click("Suggest the level", row);
check("the suggestion names the frequencies found in the room tone", await until(`document.querySelector(${JSON.stringify(suggestion)})?.innerText.includes(${JSON.stringify(FOUND)}) ?? false`, 20000), (await ev(`document.querySelector(${JSON.stringify(suggestion)})?.innerText ?? ""`)).split("\n").find((w) => w.includes("hum")) ?? "");
words = await ev(`document.querySelector(${JSON.stringify(suggestion)})?.innerText ?? ""`);
check("nothing needs a person", !words.includes("Needs you"), words);
await shot("hum-2-suggested.png");
check("Use this level", await click("Use this level", row));
await wait(500);

// Mastered: the record and the row name the frequencies removed.
check("Master Chapter One", await click("Master", row));
check("it is mastered", await until(`document.querySelector(${JSON.stringify(row)})?.innerText.includes("Mastered, matches its edit") ?? false`, 60000));
v = await view();
let m = v.sections.find((s) => s.heading === "Chapter One").master;
const hz = m.hum_removed_hz ?? [];
check("the master records the six frequencies removed", hz.length === 6 && hz.every((f, i) => Math.abs(f - [60, 120, 180, 240, 300, 420][i]) < 0.05 * (i + 1)), JSON.stringify(hz.map((f) => f.toFixed(2))));
check("and the room tone they were found in", !!m.room_tone, m.room_tone);
check("the row says so in words", (await ev(`document.querySelector(${JSON.stringify(row)}).innerText`)).includes(REMOVED));

// Listening with the hum removal bypassed.
check("Bypass hum removal", await tick("#dl-bypass-hum", true));
check("Listen as mastered (silenced)", await click("Listen as mastered", row));
check("it says the hum removal is bypassed", await until(`document.getElementById("status").textContent.includes("without hum removal")`, 10000), await status());
await click("Stop", row);
await tick("#dl-bypass-hum", false);
await shot("hum-3-mastered.png");

// Hum removal off again: the preset changed, so the master no longer matches.
check("Change the preset again", await click("Change", ".deliver [aria-labelledby='dl-presets']"));
check("the box is ticked, as saved", await until(`document.getElementById("pre-hum")?.checked === true`, 5000));
await tick("#pre-hum", false);
check("Save the preset", await click("Save the preset"));
check("the preset no longer removes hum", await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz")`, 5000));
check("Chapter One's master is out of date", await until(`document.querySelector(${JSON.stringify(row)})?.innerText.includes("Changed since it was mastered") ?? false`, 5000));

console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
ws.close();
proc.kill();
await wait(1500);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
