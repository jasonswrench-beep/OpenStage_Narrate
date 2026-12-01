import { mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Drives mastering and delivery (phase 07, stage 2) in a development build, on a book made with
// `narrate-project demo-book` (generated audio: nobody is recorded), with the output silenced (nothing is heard). It
// never opens the booth. Start the program with a fresh WebView2 data folder (WEBVIEW2_USER_DATA_FOLDER), so the page
// does not remember an open booth and the program lists no input device.
//   node tools/dev/drive-deliver.mjs PORT PROJECT SHOTS
//
// Through the panel's own buttons: the Delivery preset, the suggested level for every section, mastering everything,
// listening as mastered, the cover, the confirmations, making the package; then a chapter is changed and the package
// made again, and only that chapter's file is made again. PASS or FAIL for each step.

const [port, project, shots] = process.argv.slice(2);
let targets;
for (let i = 0; i < 80; i++) {
  try {
    targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    if (targets.some((t) => t.type === "page")) break;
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
/** Clicks the first visible, enabled button in `scope` whose words start with `words`. */
const click = (words, scope = ".deliver") => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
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
const reopen = async () => {
  await click("Close delivery", "header");
  await click("Master and deliver", "header");
  await until(`!!document.getElementById("dl-sections")`);
  // The panel draws what it had, then reads the project again; give it time to.
  await wait(1200);
};

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
await ev(`localStorage.removeItem("narrate-name"); true`);
await inv("dev_book_open_path", { path: project });
await until(`!!document.querySelector(".reader")`);

// The panel opens from the Book tab's header.
check("the Master and deliver button is in the book's header", await click("Master and deliver", "header"));
check("the panel shows the sections", await until(`!!document.getElementById("dl-sections")`));
let v = await view();
check("the encoder is found", v.encoder.found, v.encoder.problem ?? v.encoder.version);
check("every section is said to be not mastered", (await text()).split("Not mastered yet").length - 1 === 5);
check("the package cannot be made yet, and says why", (await text()).includes("stop the package from being made"));

// A delivery preset, chosen for the book.
check("Add a delivery preset", await click("Add a delivery preset"));
check("the preset is listed with its stages", await until(`document.querySelector(".deliver").innerText.includes("Delivery: high-pass 80 Hz")`));
check("the book is mastered with it", await setValue("#dl-book-preset", "named:Delivery"));
await until(`document.querySelector(".deliver").innerText.includes("Preset: Delivery")`);

// The suggested level for every section, through each row's buttons.
const rows = await ev(`document.querySelectorAll(".deliver-row").length`);
let used = 0;
for (let i = 0; i < rows; i++) {
  await click("Suggest the level", `.deliver-row:nth-child(${i + 1})`);
  if (await until(`!!document.querySelector(".deliver-row:nth-child(${i + 1}) [aria-label^='Suggested level']")`, 8000)) {
    const words = await ev(`document.querySelector(".deliver-row:nth-child(${i + 1}) [aria-label^='Suggested level']").innerText`);
    if (i === 0) console.log(`      ${words.split("\n")[0]}`);
    if (await click("Use this level", `.deliver-row:nth-child(${i + 1})`)) used++;
    await wait(300);
  }
}
check("a level was suggested and used for every section", used === rows, `${used} of ${rows}`);
v = await view();
check("every section has a trim", v.sections.every((s) => s.trimDb > 5), v.sections.map((s) => s.trimDb.toFixed(1)).join(", "));

// Master everything, then listen.
check("Master every section that needs it", await click("Master every section"));
check("every section is mastered and matches its edit", await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === 5`, 60000));
v = await view();
const levels = v.sections.map((s) => s.master?.measured?.rms_db);
check("each master measures near -20 dB RMS", levels.every((x) => Math.abs(x + 20) < 0.6), levels.map((x) => x?.toFixed(2)).join(", "));
check("Listen as mastered (silenced)", await click("Listen as mastered", ".deliver-row:nth-child(2)"));
check("it says what is playing", await until(`document.getElementById("status").textContent.startsWith("Playing")`, 5000), await status());
await click("Stop", ".deliver-row:nth-child(2)");

// The cover (from a path, as the drive script cannot use the file dialog) and the confirmations.
const cover = join(shots, "..", "drive-cover.jpg");
const jpeg = Buffer.from([0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 8, 0x0b, 0xb8, 0x0b, 0xb8, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
writeFileSync(cover, jpeg);
check("the cover is added", !(await inv("dev_deliver_cover_path", { path: cover })).startsWith("ERROR"));
await reopen();
check("the cover's checks pass and its looks are listed", (await text()).includes("Passes: square, 3000 × 3000 pixels") && (await text()).includes("Look: The cover shows"));
check("a confirmation without a name asks for one", (await click("I listened to the credits")) && (await until(`document.getElementById("status").textContent.startsWith("Write your name")`, 3000)));
check("the name is written in the panel", await setValue("#dl-name", "Drive script"));
let confirmed = 0;
for (let i = 0; i < 6; i++) {
  if (!(await click("I "))) if (!(await click("The names are right"))) break;
  confirmed++;
  await wait(400);
}
check("every confirmation was made through its button", (await view()).list.confirmations.every((c) => c.by), `${confirmed} made`);
await inv("book_apply", { op: { op: "sign_off", section: null, by: "Drive script", role: "proof-listener", approved: true, notes: "", at: new Date().toISOString() } });
await reopen();
check("the package is ready", (await text()).includes("Ready: nothing stops the package"));
await shot("phase-07-deliver.png");

// Make the package.
check("Make the package", await click("Make the package"));
check("it finishes ready to upload", await until(`document.querySelector(".deliver [aria-label='The package']")?.innerText.includes("Ready to upload") ?? false`, 60000), await ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`));
v = await view();
check("the delivery holds five MP3s, the cover and the reports", v.latest && readdirSync(v.latest.folder).filter((n) => n.endsWith(".mp3")).length === 5 && readdirSync(v.latest.folder).includes("cover.jpg") && readdirSync(v.latest.folder).includes("check-report.txt"));
await shot("phase-07-package.png");

// Change Chapter Two, master it again, make the package again: only its file is made again.
const ch2 = v.sections.find((s) => s.heading === "Chapter Two").section;
await inv("book_apply", { op: { op: "edit", section: ch2, edit: { edit: "gain", from: 48000, to: 96000, gain_db: -1 } } });
await reopen();
check("Chapter Two is said to have changed", (await text()).includes("Changed since it was mastered"));
await click("Master every section");
await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === 5`, 60000);
await inv("book_apply", { op: { op: "sign_off", section: null, by: "Drive script", role: "proof-listener", approved: true, notes: "Chapter Two corrected", at: new Date().toISOString() } });
await reopen();
await click("Make the package");
await until(`!document.querySelector(".deliver [aria-label='The package']")`, 10000);
await until(`document.querySelector(".deliver [aria-label='The package']")?.innerText.includes("Ready to upload") ?? false`, 60000);
v = await view();
const ch = v.latest?.manifest.changes;
check("only Chapter Two was made again", ch && ch.made_again.length === 1 && ch.made_again[0].includes("Chapter Two") && ch.unchanged.length === 4, JSON.stringify(ch));
check("the panel says so", (await text()).includes("Made again: 03 Chapter Two.mp3"));

console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
ws.close();
process.exit(failures ? 1 : 0);
