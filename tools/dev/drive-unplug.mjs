import { spawn, execFileSync } from "node:child_process";
import { rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklist 8.03 in the booth: an input unplugged during a take, both as drivers report it (an error) and as some do
// not (the sound simply stops), and while only listening. The generated test signal stands in for a microphone and is
// "unplugged" by a development command: nobody is recorded, and no input of the computer is opened (the booth's setup
// only lists them). A development build (the dev_* commands), with a fresh WebView2 data folder and a DevTools port,
// on the second screen, on a book made by `narrate-project demo-book`. PASS or FAIL for each check, and a report.
//   node tools/dev/drive-unplug.mjs DEBUG-EXE PROJECT PORT REPORT.json

const [exe, project, port, out] = process.argv.slice(2);
const webview = join(process.env.TEMP, `narrate-unplug-webview-${process.pid}`);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};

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
const status = () => ev(`document.getElementById("status").textContent`);
const state = () => ev(`document.getElementById("booth-state")?.textContent ?? ""`);
const listening = () => until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`, 10000);
const takes = async () => (await inv("book_view")).project.manifest.takes;
const recordButton = () => ev(`[...document.querySelectorAll("button")].some(b => b.textContent.trim() === "Record this section" && b.offsetParent !== null)`);

// Records for a moment, unplugs the test signal, and checks the take ended by itself with its audio kept.
async function unplugDuringTake(how, words) {
  await inv("dev_booth_test_signal");
  await listening();
  const before = (await takes()).length;
  await click("Record this section");
  const recording = await until(`(document.getElementById("booth-state")?.textContent ?? "").startsWith("Recording")`, 5000);
  check(`${how}: recording`, recording, await state());
  await wait(1500);
  await inv("dev_booth_unplug", { how });
  // An error is noticed at once; silence after two seconds without sound (record.rs STALL).
  const ended = await until(`document.getElementById("status").textContent.startsWith("The take ended:")`, 8000);
  const said = await status();
  check(`${how}: the take ends by itself and the status line says why`, ended && said.includes(words), said);
  check(`${how}: it says the audio is kept and to open the input again`, said.includes("The audio up to that point is kept.") && said.includes("Open the input again"), said);
  check(`${how}: the booth is no longer listening, and no Record button is offered`, (await state()).startsWith("Not listening") && !(await recordButton()), await state());
  check(`${how}: the setup is open to choose the input again`, await ev(`!!document.querySelector(".booth-setup")?.open`));
  const all = await takes();
  const t = all[all.length - 1];
  check(`${how}: one take was added, recorded as interrupted with the reason`, all.length === before + 1 && t.status.state === "interrupted" && t.status.reason.includes(words), JSON.stringify(t?.status));
  check(`${how}: it holds the audio before the unplugging`, t.frames > 48000 && t.frames < 48000 * 4, `${t.frames} frames`);
  const info = await inv("booth_take_info", { take: t.id });
  check(`${how}: its file is complete and reads as long as the take`, info.issues.length === 0 && Math.abs(info.seconds - t.frames / 48000) < 0.001 && info.peakDb > -7, JSON.stringify(info));
  return t;
}

try {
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
  const earlier = await takes();
  const chapter = (await inv("book_view")).project.manifest.sections.find((s) => s.spoken_heading.startsWith("Chapter"));
  await ev(`document.querySelector('[data-key="outline-${chapter.id}"]').click()`);
  await wait(300);
  if (!(await ev(`!!document.getElementById("booth-heading")`))) await click("Open the recording booth");
  await until(`!!document.getElementById("booth-heading")`, 10000);

  const a = await unplugDuringTake("with_error", "unplugged");
  const b = await unplugDuringTake("silently", "stopped sending sound");

  // Lost while only listening: the input is closed and the narrator told, and nothing is added to the book.
  await inv("dev_booth_test_signal");
  await listening();
  const count = (await takes()).length;
  await inv("dev_booth_unplug", { how: "with_error" });
  const told = await until(`document.getElementById("status").textContent.includes("Nothing was being recorded.")`, 5000);
  check("lost while listening: the status line says so", told && (await status()).includes("unplugged"), await status());
  check("lost while listening: the booth is no longer listening", (await state()).startsWith("Not listening"), await state());
  check("lost while listening: no take is added", (await takes()).length === count);

  // Opened again, it records as before.
  await inv("dev_booth_test_signal");
  check("opened again, it listens", await listening(), await state());
  await click("Record this section");
  await until(`(document.getElementById("booth-state")?.textContent ?? "").startsWith("Recording")`, 5000);
  await wait(1000);
  await click("Stop");
  await listening();
  const all = await takes();
  const c = all[all.length - 1];
  check("and a new take is complete", c.status.state === "complete" && c.frames > 48000 / 2, JSON.stringify(c.status));

  // Everything survives closing and opening the book again: the earlier takes and the interrupted ones.
  await click("Close the booth");
  await wait(300);
  await inv("book_close");
  await inv("dev_book_open_path", { path: project });
  await until(`!!document.querySelector(".reader .passage")`, 60000);
  const again = await takes();
  const same = (x) => {
    const y = again.find((t) => t.id === x.id);
    return y && y.frames === x.frames && JSON.stringify(y.status) === JSON.stringify(x.status);
  };
  check("reopened: the book's earlier takes are unchanged", earlier.every(same), `${earlier.length} earlier takes`);
  check("reopened: both interrupted takes and the new one are there as they were", [a, b, c].every(same));
  const report = (await inv("book_view")).project.openReport;
  check("reopened: nothing was recovered or lost on opening", !!report && report.recovered_takes.length === 0 && report.missing.length === 0, JSON.stringify(report));

  execFileSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${proc.pid}).CloseMainWindow() | Out-Null`]);
  for (let i = 0; i < 100 && proc.exitCode === null; i++) await wait(100);
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    proc?.kill();
  } catch {}
} finally {
  try {
    ws?.close();
  } catch {}
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ when: new Date().toISOString(), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);
