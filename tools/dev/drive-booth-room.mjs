import { spawn, execFileSync } from "node:child_process";
import { closeSync, fsyncSync, openSync, rmSync, statfsSync, writeFileSync, writeSync } from "node:fs";
import { dirname, join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklist 8.02 in the booth: the recording time left on a disk that is nearly full, with the generated test signal
// in place of a microphone (nobody is recorded; inputs are listed by the booth's setup, never opened). Run on the
// small virtual drive (tools/dev/small-disk.ps1) only: the script fills it with `filler.bin` beside the project and
// deletes it at the end. A development build (the dev_* commands), started with a fresh WebView2 data folder and a
// DevTools port, on the second screen. PASS or FAIL for each check, and a report.
//   node tools/dev/drive-booth-room.mjs DEBUG-EXE PROJECT PORT REPORT.json

const [exe, project, port, out] = process.argv.slice(2);
const webview = join(process.env.TEMP, `narrate-booth-room-webview-${process.pid}`);
const fillerFile = join(dirname(project), "filler.bin");
const MB = 1 << 20;
const RESERVE = 64 * MB; // core/src/space.rs
const PER_SECOND = 48000 * 3; // the test signal's rate, 24-bit takes
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};

const free = () => {
  const s = statfsSync(dirname(project));
  return s.bavail * s.bsize;
};
const empty = () => rmSync(fillerFile, { force: true });
function leave(bytes) {
  empty();
  let todo = free() - bytes;
  const chunk = Buffer.alloc(4 << 20);
  const fd = openSync(fillerFile, "w");
  try {
    while (todo > 0) {
      const n = Math.min(todo, chunk.length);
      try {
        writeSync(fd, chunk, 0, n);
      } catch {
        break;
      }
      todo -= n;
    }
    fsyncSync(fd);
  } finally {
    closeSync(fd);
  }
  return free();
}

let proc = null;
let ws = null;
let id = 0;
const pending = new Map();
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
const until = async (expr, ms) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const click = (words) => ev(`(() => { const b = [...document.querySelectorAll("button")].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const roomText = () => ev(`document.getElementById("booth-room")?.textContent ?? ""`);
const status = () => ev(`document.getElementById("status").textContent`);
const state = () => ev(`document.getElementById("booth-state")?.textContent ?? ""`);

try {
  if (statfsSync(dirname(project)).blocks * statfsSync(dirname(project)).bsize > 4 * 2 ** 30) throw new Error("this drive is larger than 4 GB: run it on the small virtual drive only");
  proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
  execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 860, 0x0014) | Out-Null`]);
  let targets = [];
  for (let i = 0; i < 120 && !targets.some((t) => t.type === "page"); i++) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    } catch {}
    await wait(250);
  }
  ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (pending.has(d.id)) {
      pending.get(d.id)(d);
      pending.delete(d.id);
    }
  };
  await wait(1000);
  await ev(`document.getElementById("tab-book").click()`);
  await inv("dev_book_open_path", { path: project });
  if (!(await until(`!!document.querySelector(".reader .passage")`, 60000))) throw new Error("the book did not open");

  // The booth, listening to the test signal.
  if (!(await ev(`!!document.getElementById("booth-heading")`))) await click("Open the recording booth");
  await until(`!!document.getElementById("booth-heading")`, 10000);
  await inv("dev_booth_test_signal");
  check("the booth listens to the test signal", await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`, 10000), await state());
  await wait(1500);
  check("no word of the disk with room to spare", (await roomText()) === "", `${(free() / MB).toFixed(0)} MB free`);

  // About half an hour's room: the booth says so, and the status line says it once, when it first gets low (the
  // booth reads the disk every second, so it may see the drive part way through filling).
  leave(RESERVE + 30 * 60 * PER_SECOND);
  await until(`/about (29|30) minutes/.test(document.getElementById("booth-room")?.textContent ?? "")`, 5000);
  const low = await roomText();
  check("about half an hour left: the booth says the disk is getting full", /^The disk is getting full: .* about (29|30) minutes of recording/.test(low), low);
  check("and the status line says it", await until(`document.getElementById("status").textContent.startsWith("The disk is getting full")`, 2000), await status());

  // A little over three minutes: nearly full; then recording, the minutes left go down in place.
  leave(RESERVE + 183 * PER_SECOND);
  await until(`/nearly full.*about 3 minutes/.test(document.getElementById("booth-room")?.textContent ?? "")`, 5000);
  const veryLow = await roomText();
  check("about three minutes left: it says the disk is nearly full, and that a take stops by itself when it is full", /^The disk is nearly full: .* about 3 minutes of recording\. A take stops by itself when the disk is full/.test(veryLow), veryLow);
  check("and the status line says that once", await until(`document.getElementById("status").textContent.startsWith("The disk is nearly full")`, 2000), await status());
  await click("Record room tone");
  check("recording room tone from the test signal", await until(`(document.getElementById("booth-state")?.textContent ?? "").startsWith("Recording")`, 5000), await state());
  await until(`/about 2 minutes/.test(document.getElementById("booth-room")?.textContent ?? "")`, 15000);
  const during = await roomText();
  check("while it records, the time left goes down where it is shown", /about 2 minutes of recording/.test(during), during);
  await click("Stop");
  check("the take stops", await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`, 10000), await state());

  // Room again: the word goes away.
  empty();
  check("with room again, the booth says nothing of the disk", await until(`!document.getElementById("booth-room")`, 5000), await roomText());
  await click("Close the booth");
  await wait(500);
  execFileSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${proc.pid}).CloseMainWindow() | Out-Null`]);
  for (let i = 0; i < 100 && proc.exitCode === null; i++) await wait(100);
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    proc?.kill();
  } catch {}
} finally {
  empty();
  try {
    ws?.close();
  } catch {}
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ project, when: new Date().toISOString(), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
