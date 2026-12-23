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
//
// With --long, on a book made with `narrate-project demo-book FOLDER --long` (Chapter Two over two hours): the panel
// says Chapter Two is too long for one file, a split is suggested, its time moved by hand and set, every section is
// mastered, then the package is cancelled partway and made again from where it stopped, with Chapter Two in two parts.
//   node tools/dev/drive-deliver.mjs PORT PROJECT SHOTS --long

const [port, project, shots] = process.argv.slice(2);
const long = process.argv.includes("--long");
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
  // A two-hour chapter (--long) takes a while to measure.
  if (await until(`!!document.querySelector(".deliver-row:nth-child(${i + 1}) [aria-label^='Suggested level']")`, long ? 300000 : 8000)) {
    const words = await ev(`document.querySelector(".deliver-row:nth-child(${i + 1}) [aria-label^='Suggested level']").innerText`);
    if (i === 0) console.log(`      ${words.split("\n")[0]}`);
    if (await click("Use this level", `.deliver-row:nth-child(${i + 1})`)) used++;
    await wait(300);
  }
}
check("a level was suggested and used for every section", used === rows, `${used} of ${rows}`);
v = await view();
check("every section has a trim", v.sections.every((s) => s.trimDb > 5), v.sections.map((s) => s.trimDb.toFixed(1)).join(", "));

// Splitting (--long): Chapter Two is over the limit; a split is suggested, moved by hand, and set.
if (long) {
  const limit = v.fileLimitSeconds;
  check("the panel says Chapter Two is too long for one file", (await text()).includes(`03 Chapter Two is 1`) && (await text()).includes("limit for a file: split it at a pause"));
  check("Suggest where to split Chapter Two", await click("Suggest where to split Chapter Two"));
  check("one split point is suggested, in a pause", await until(`document.querySelector(".deliver").innerText.includes("Suggested in a pause.")`, 60000));
  const ch2 = v.sections.find((s) => s.heading === "Chapter Two");
  const at = `#dl-split-${ch2.section}-0-at`;
  const suggested = await ev(`document.querySelector(${JSON.stringify(at)}).value`);
  const parts = suggested.split(":").map(Number);
  const secs = parts.reduce((s, p) => s * 60 + p, 0);
  console.log(`      suggested at ${suggested} (limit ${limit / 60} minutes)`);
  check("the suggestion leaves the first part under the limit", secs < limit && secs > limit / 2, suggested);
  // Moved by hand: one second earlier, written as hours:minutes:seconds.
  const moved = secs - 1;
  const typed = `${Math.floor(moved / 3600)}:${String(Math.floor((moved % 3600) / 60)).padStart(2, "0")}:${String(moved % 60).padStart(2, "0")}`;
  await setValue(at, typed);
  check("Use these split points", await click("Use these split points"));
  await until(`document.getElementById("status").textContent.startsWith("Split points set")`, 5000);
  check("the suggestions close once the points are set", !(await ev(`!!document.querySelector(${JSON.stringify(at)})`)));
  v = await view();
  const split = v.list.listening.find((a) => a.section === ch2.section);
  check("Chapter Two is now two files, the second starting with its continuation heading", split.parts.length === 2 && split.parts[1].heading === "Chapter Two, continued" && split.parts.every((p) => p.seconds < limit), split.parts.map((p) => `${p.file_name} ${(p.seconds / 60).toFixed(1)} min`).join("; "));
  check("the split is where it was typed", Math.abs(split.parts[0].seconds - moved) < 0.01, `${split.parts[0].seconds.toFixed(2)} s, typed ${typed}`);
  check("nothing about the file's length stops the package now", !v.list.problems.some((p) => p.includes("limit for a file")), v.list.problems.join(" | "));
  check("the continuation heading is a confirmation to make", v.list.confirmations.some((c) => c.item === "continuation_headings"));
}

// Master everything, then listen.
check("Master every section that needs it", await click("Master every section"));
check("every section is mastered and matches its edit", await until(`document.querySelector(".deliver").innerText.split("Mastered, matches its edit").length - 1 === 5`, long ? 900000 : 60000));
v = await view();
const levels = v.sections.map((s) => s.master?.measured?.rms_db);
check("each master measures near -20 dB RMS", levels.every((x) => Math.abs(x + 20) < 0.6), levels.map((x) => x?.toFixed(2)).join(", "));
check("Listen as mastered (silenced)", await click("Listen as mastered", ".deliver-row:nth-child(2)"));
check("it says what is playing", await until(`document.getElementById("status").textContent.startsWith("Playing")`, 5000), await status());
await click("Stop", ".deliver-row:nth-child(2)");

// The cover (from a path, as the drive script cannot use the file dialog) and the confirmations.
const cover = join(shots, "..", "drive-cover.jpg");
const jpegOf = (w) => Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0, 1, 2, 1, 0x01, 0x2c, 0x01, 0x2c, 0, 0, 0xff, 0xc0, 0x00, 0x11, 8, 0x0b, 0xb8, w >> 8, w & 0xff, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
// First one that is not square: it stops the package, until it is left out.
writeFileSync(cover, jpegOf(2000));
check("a cover that is not square is added", !(await inv("dev_deliver_cover_path", { path: cover })).startsWith("ERROR"));
await reopen();
check("it fails, and is said to stop the package", (await text()).includes("Fails: 2000 × 3000 pixels is not square") && (await text()).includes("cover: 2000 × 3000 pixels is not square") && (await text()).includes("stop the package from being made"));
check("Leave the cover out", (await click("Leave the cover out")) && (await until(`document.body.textContent.includes("No cover picture yet.")`, 5000)));
check("then the cover no longer stops it", !(await text()).includes("is not square"));
writeFileSync(cover, jpegOf(3000));
check("the cover is added", !(await inv("dev_deliver_cover_path", { path: cover })).startsWith("ERROR"));
await reopen();
check("the cover's checks pass and its looks are listed", (await text()).includes("Passes: square, 3000 × 3000 pixels") && (await text()).includes("Passes: 300 dpi") && (await text()).includes("Look: The cover shows"));
check("a confirmation without a name asks for one", (await click("I listened to the credits")) && (await until(`document.getElementById("status").textContent.startsWith("Write your name")`, 3000)));
check("the name is written in the panel", await setValue("#dl-name", "Drive script"));
let confirmed = 0;
for (let i = 0; i < 6; i++) {
  if (!(await click("I "))) if (!(await click("The names are right"))) break;
  confirmed++;
  await wait(400);
}
check("every confirmation was made through its button", (await view()).list.confirmations.every((c) => c.by), `${confirmed} made`);
await reopen();
check("before the book's approval, the panel says it will be marked incomplete and why", !(await text()).includes("Ready: nothing stops the package") && (await text()).includes("so the spoken headings and the sound are not settled"));
await inv("book_apply", { op: { op: "sign_off", section: null, by: "Drive script", role: "proof-listener", approved: true, notes: "", at: new Date().toISOString() } });
await reopen();
check("the package is ready", (await text()).includes("Ready: nothing stops the package"));
await shot(long ? "phase-07-split.png" : "phase-07-deliver.png");

// Cancelling (--long): stopped partway, then made again; the files finished before the cancel are not made again.
if (long) {
  check("Make the package", await click("Make the package"));
  check("it makes progress", await until(`(() => { const p = document.querySelector(".deliver progress"); return !!p && Number(p.value) > 0; })()`, 120000));
  check("Cancel", await click("Cancel", ".deliver .actions"));
  check("it stops and says the finished files are kept", await until(`document.querySelector(".deliver [aria-label='The package']")?.innerText.includes("cancelled") ?? false`, 120000), await ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`));
  v = await view();
  check("nothing was delivered", !v.latest, JSON.stringify(v.latest?.folder ?? null));
  const staging = join(project, "exports", "staging");
  const before = readdirSync(staging, { recursive: true }).filter((n) => String(n).endsWith(".mp3"));
  console.log(`      kept in staging: ${before.join(", ") || "none"}`);
  check("Make the package again", await click("Make the package"));
  const t0 = Date.now();
  // The demo's pauses are 0.6 s, so the first part ends with less than the 1 s of room tone ACX recommends: the
  // package is delivered but flagged incomplete for that alone (checklist 7.08). A real reading splits in a longer pause.
  const made = await until(`/Ready to upload|Made, but incomplete/.test(document.querySelector(".deliver [aria-label='The package']")?.innerText ?? "")`, 900000);
  const said = await ev(`document.querySelector(".deliver [aria-label='The package']")?.innerText ?? ""`);
  console.log(`      made in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
  v = await view();
  const why = v.latest?.manifest.incomplete ?? [];
  check("it is delivered; if incomplete, only for the short room tone at the split", made && why.every((w) => w.includes("part 1.mp3") && w.includes("Room tone at the end")), `${said.split("\n")[0]} ${JSON.stringify(why)}`);
  if (!v.latest) {
    console.log(`${failures} FAILED (nothing was delivered)`);
    process.exit(1);
  }
  const mp3s = readdirSync(v.latest.folder).filter((n) => n.endsWith(".mp3")).sort();
  check("the delivery holds six MP3s, Chapter Two in two parts", mp3s.length === 6 && mp3s.filter((n) => n.includes("Chapter Two")).length === 2, mp3s.join(", "));
  const files = v.latest.manifest.files;
  const rate = (f) => v.sections.find((s) => s.section === f.section)?.rate ?? 48000;
  const lengths = files.map((f) => [f.file, (f.to - f.from) / rate(f)]);
  check("every file in the delivery is under the limit", lengths.every(([, s]) => s > 0 && s < v.fileLimitSeconds), lengths.map(([n, s]) => `${n} ${(s / 60).toFixed(1)} min`).join("; "));
  await shot("phase-07-split-package.png");
  console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
  ws.close();
  process.exit(failures ? 1 : 0);
}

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
