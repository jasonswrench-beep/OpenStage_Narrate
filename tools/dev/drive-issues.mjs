import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Drives suggesting issues for listening (checklist 7b.09) in a development build, on a book made with
// `narrate-project demo-book FOLDER --issues` (generated audio: Chapter One with a click, a plosive, a loud breath, a
// knock in a pause, clipping, a 4 s pause and a cut inside a sound; nobody is recorded), with the output silenced. The
// script starts the program itself, with a fresh WebView2 data folder (so the booth is never opened and no input
// device is listed) and a DevTools port, on the second screen, and puts the owner's recent-projects list back at the
// end.
//   node tools/dev/drive-issues.mjs EXE PROJECT PORT SHOTS [--many]
// With --many, on a book with far more clicks and plosives than one scan suggests (`demo-book FOLDER --many`): only the
// 20 loudest clicks and 20 strongest plosives are sent, how many were left out is said, and scanning again adds none.
//
// Chapter One's proof-listening: the scan sends seven suggestions to the queue, each review required, said in words;
// the packet says so too; scanning again sends none; a dismissed click (with its reason) is not suggested again; the
// abrupt cut is accepted (it has no repair here, so it is fixed in the editor or by a pickup); the other five are
// repaired, each placed and offered for verifying, the long pause shortened by 2 s and the rest keeping the timing;
// one is verified; undoing a repair asks for attention, redoing it clears that; no take changes. PASS or FAIL for
// each step.

const [exe, project, port, shots, many] = process.argv.slice(2);
const recentFile = join(process.env.APPDATA, "com.openstageauthor.narrate", "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-issues-webview-${process.pid}`);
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

const takeHashes = () => {
  const dir = join(project, "takes");
  return Object.fromEntries(readdirSync(dir).filter((f) => f.endsWith(".wav")).map((f) => [f, createHash("sha256").update(readFileSync(join(dir, f))).digest("hex")]));
};
const hashesBefore = takeHashes();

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
const clickKey = (key) => ev(`(() => { const b = document.querySelector('[data-key="${key}"]'); if (!b || b.disabled) return false; b.click(); return true; })()`);
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
const book = async () => JSON.parse(await inv("book_view"));
const status = () => ev(`document.getElementById("status").textContent`);
const statusIs = (re, ms = 15000) => until(`${re}.test(document.getElementById("status").textContent)`, ms);
const result = () => ev(`document.getElementById("suggest-result")?.textContent ?? ""`);
const rowText = (k) => ev(`document.querySelector('[data-pickup="${k}"] .pickup-words')?.textContent ?? ""`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
await inv("dev_book_open_path", { path: project });
await until(`!!document.querySelector(".reader")`);
const one = (await book()).project.manifest.sections.find((s) => s.spoken_heading === "Chapter One");
await ev(`document.querySelector('[data-key="outline-${one.id}"]').click()`);
await until(`document.querySelector(".outline-item--current")?.textContent.includes("Chapter One")`);
if (!(await ev(`!!document.getElementById("proof-heading")`))) await clickKey("proof-toggle");
check("proof-listening opens on Chapter One, with Suggest issues to listen to and its hint", await until(`!!document.querySelector('[data-key="suggest"]') && !!document.getElementById("suggest-hint")`, 15000));
check("the button is described by its hint", await ev(`document.querySelector('[data-key="suggest"]').getAttribute("aria-describedby") === "suggest-hint"`));
const length0 = (await book()).project.manifest.timelines.find((t) => t.section === one.id).segments.reduce((a, s) => a + s.len, 0);

if (many === "--many") {
  const sent = async (issue) => (await book()).project.manifest.pickups.filter((p) => p.suggested?.issue === issue).length;
  await clickKey("suggest");
  check("the scan says how many it found, sent and left out", await until(`/^The scan found \\d+ possible issue\\(s\\): \\d+ sent to the queue, each marked review required\\. .*left out: a scan suggests only .*To see more, use Find in the editor\\.$/.test(document.getElementById("suggest-result")?.textContent ?? "")`, 120000), await result());
  check("20 clicks were sent", (await sent("click")) === 20, `${await sent("click")}`);
  check("no more than 20 plosives were sent", (await sent("plosive")) <= 20, `${await sent("plosive")}`);
  await until(`(document.getElementById("queue-summary")?.textContent ?? "").includes("review required")`, 5000);
  await shot("issues-many.png");
  const before = (await book()).project.manifest.pickups.length;
  await clickKey("suggest");
  check("scanning again adds none, and says so", await until(`(document.getElementById("suggest-result")?.textContent ?? "").includes(": none sent to the queue; ${before} already suggested. ")`, 120000), await result());
  check("the queue is as it was", (await book()).project.manifest.pickups.length === before, `${before}`);
  ws.close();
  proc.kill();
  await wait(1500);
  console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
  restore();
  removeWebview();
  process.exit(failures ? 1 : 0);
}

// The scan: seven suggestions, each review required, said in words.
await clickKey("suggest");
check("the scan sends seven suggestions to the queue, said in words", await until(`document.getElementById("suggest-result")?.textContent === "The scan found 7 possible issue(s): 7 sent to the queue, each marked review required."`, 60000), await result());
check("the status line says it too", await until(`document.getElementById("status").textContent === document.getElementById("suggest-result")?.textContent`, 3000), await status());
const pickups = (await book()).project.manifest.pickups;
const byIssue = Object.fromEntries(pickups.filter((p) => p.suggested).map((p) => [p.suggested.issue, p.id]));
check("one of each issue", ["click", "plosive", "loud_breath", "noise_spike", "clipping", "long_pause", "abrupt_cut"].every((i) => byIssue[i]), JSON.stringify(byIssue));
check("the queue says seven are review required", await until(`(document.getElementById("queue-summary")?.textContent ?? "").includes("7 to deal with (7 suggested by the scan, review required)")`, 5000), await ev(`document.getElementById("queue-summary")?.textContent`));
const words = await Promise.all(Object.values(byIssue).map(rowText));
for (const w of words) console.log(`      ${w}`);
check("each row says what the scan found and Review required, in words", words.every((w) => w.includes("Suggested by the scan: ") && w.endsWith("Review required: listen, then accept, repair or dismiss it.")));
check("the long pause is said with its length", (await rowText(byIssue.long_pause)).includes("A pause of 4.0 s"), await rowText(byIssue.long_pause));
check("a suggestion offers Accept, Repair and Dismiss, not Record its fix", await ev(`(() => { const k = ${JSON.stringify(byIssue.plosive)}; const has = (x) => !!document.querySelector('[data-key="' + x + '-' + k + '"]'); return has("take") && has("repair") && has("dismiss") && !has("fix") && !has("accept"); })()`));
check("the abrupt cut offers no repair here", await ev(`!document.querySelector('[data-key="repair-${byIssue.abrupt_cut}"]') && !!document.querySelector('[data-key="take-${byIssue.abrupt_cut}"]')`));
await setValue("#q-status", "review");
check("the Review required filter shows the seven", await until(`document.querySelectorAll(".pickup-list > li").length === 7`, 3000));
await setValue("#q-status", "unresolved");
await shot("issues-1-suggested.png");

// The packet says review required.
const out = join(shots, "packet");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const exported = JSON.parse(await inv("dev_proof_export_path", { path: out, ids: Object.values(byIssue) }));
const csv = readFileSync(join(exported.folder, "pickups.csv"), "utf8");
check("the pickup packet marks each as review required", (csv.match(/open, review required \(suggested by the scan: /g) ?? []).length === 7, `${(csv.match(/review required/g) ?? []).length} found`);

// Scanning again sends none.
await clickKey("suggest");
check("scanning again sends nothing", await until(`document.getElementById("suggest-result")?.textContent === "The scan found 7 possible issue(s): none sent to the queue; 7 already suggested."`, 60000), await result());

// The click is dismissed with a reason; scanning again does not bring it back.
const click = byIssue.click;
await clickKey(`dismiss-${click}`);
await until(`!!document.getElementById("reason-${click}")`, 3000);
await clickKey(`reason-save-${click}`);
check("a dismissal without a reason is refused", await statusIs(`/^Write the reason first/`, 3000), await status());
await ev(`document.getElementById("reason-${click}").value = "Part of the word"`);
await clickKey(`reason-save-${click}`);
check("Dismissed, with its reason", await statusIs(`/^Dismissed, with its reason\\./`, 5000), await status());
await clickKey("suggest");
check("scanning again: the dismissed click stays dismissed", await until(`document.getElementById("suggest-result")?.textContent === "The scan found 7 possible issue(s): none sent to the queue; 7 already suggested (1 of them dismissed, which stay dismissed)."`, 60000), await result());
check("still seven suggestions in the book", (await book()).project.manifest.pickups.filter((p) => p.suggested).length === 7);

// The abrupt cut is accepted: it stays open, to be fixed.
await clickKey(`take-${byIssue.abrupt_cut}`);
check("Accept: it stays open, to be fixed", await statusIs(`/^Accepted: it stays open, to be fixed\\.$/`, 5000), await status());
check("the accepted cut is no longer review required, and offers Record its fix", await until(`(document.querySelector('[data-pickup="${byIssue.abrupt_cut}"] .pickup-words')?.textContent ?? "").endsWith(" Open.") && !!document.querySelector('[data-key="fix-${byIssue.abrupt_cut}"]')`, 5000), await rowText(byIssue.abrupt_cut));

// The other five are repaired, each placed and offered for verifying.
for (const issue of ["plosive", "loud_breath", "noise_spike", "clipping", "long_pause"]) {
  const k = byIssue[issue];
  const before = (await book()).project.manifest.timelines.find((t) => t.section === one.id).segments.reduce((a, s) => a + s.len, 0);
  await clickKey(`repair-${k}`);
  const ok = await statusIs(`/^Repaired: .*\\. It is placed; listen to it, then verify it\\.$/`, 30000);
  check(`${issue}: repaired, said`, ok, await status());
  check(`${issue}: placed, Verify offered and focused`, await until(`(document.querySelector('[data-pickup="${k}"] .pickup-words')?.textContent ?? "").endsWith("Fix placed.") && document.activeElement?.dataset.key === "verify-${k}"`, 5000), await rowText(k));
  const after = (await book()).project.manifest.timelines.find((t) => t.section === one.id).segments.reduce((a, s) => a + s.len, 0);
  if (issue === "long_pause") check("the long pause is shortened by 2 s", Math.abs(before - after - 2 * 48000) < 48000 * 0.02, `${(before - after) / 48000} s`);
  else check(`${issue}: the timing is kept`, before === after);
}
await clickKey(`verify-${byIssue.noise_spike}`);
check("the knock's repair is verified", await statusIs(`/^Verified: the fix was heard in place\\.$/`, 5000), await status());
await clickKey(`go-${byIssue.loud_breath}`);
check("Go and listen plays from two seconds before the breath (silenced)", await statusIs(new RegExp(`^Listening from two seconds before pickup ${byIssue.loud_breath}`).toString(), 5000), await status());
await clickKey("proof-listen");
check("the queue says nothing is review required now", await until(`!(document.getElementById("queue-summary")?.textContent ?? "").includes("review required")`, 5000), await ev(`document.getElementById("queue-summary")?.textContent`));
await shot("issues-2-dealt-with.png");

// Undoing a repair asks for attention; redoing it clears that.
await inv("book_apply", { op: { op: "undo", section: one.id } });
const pv = JSON.parse(await inv("proof_view", { section: one.id }));
const pauseRow = pv.pickups.find((r) => r.pickup.id === byIssue.long_pause);
check("undoing the shortened pause asks for attention", (pauseRow.attention ?? "").startsWith("its repair is no longer in the chapter"), pauseRow.attention);
await inv("book_apply", { op: { op: "redo", section: one.id } });
const pv2 = JSON.parse(await inv("proof_view", { section: one.id }));
check("redoing it clears that", pv2.pickups.find((r) => r.pickup.id === byIssue.long_pause).attention === null);
const length1 = (await book()).project.manifest.timelines.find((t) => t.section === one.id).segments.reduce((a, s) => a + s.len, 0);
check("the chapter is 2 s shorter in all", Math.abs(length0 - length1 - 2 * 48000) < 48000 * 0.02, `${(length0 - length1) / 48000} s`);

ws.close();
proc.kill();
await wait(1500);
const hashesAfter = takeHashes();
const same = Object.keys(hashesBefore).length === Object.keys(hashesAfter).length && Object.entries(hashesBefore).every(([f, h]) => hashesAfter[f] === h);
check("no take was changed", same, `${Object.keys(hashesBefore).length} take(s)`);
console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
restore();
removeWebview();
process.exit(failures ? 1 : 0);
