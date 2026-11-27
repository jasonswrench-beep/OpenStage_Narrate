// Drives a development build through the Book tab (development check only), as a person would: the phase 03 gate in
// the window. Prints PASS or FAIL for each check and saves screenshots.
//   node tools/dev/drive-book.mjs PORT SCRATCH_FOLDER BENCHMARK.docx SCREENSHOT_FOLDER
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [port, scratch, docx, shots] = process.argv.slice(2);
let targets;
for (let i = 0; i < 60; i++) {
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
const until = async (expr, ms = 10000) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const clickText = (sel, text) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(sel)})].find(e => e.textContent.trim().startsWith(${JSON.stringify(text)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const key = async (k, code, vk) => {
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: vk });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk });
  await wait(80);
};
const text = () => ev(`document.getElementById("book-view").innerText`);
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
mkdirSync(shots, { recursive: true });
rmSync(scratch, { recursive: true, force: true });
mkdirSync(scratch, { recursive: true });
await wait(1500);

// The Book tab is the first tab.
await ev(`document.getElementById("tab-book").click()`);
check("the Book tab shows the start screen", (await text()).includes("Book projects"));
await shot("book-1-start.png");

// Make a project and preview the benchmark manuscript.
const root = join(scratch, "Lamplighter");
await inv("dev_book_open_path", { path: root });
await until(`document.body.innerText.includes("No manuscript yet")`);
await inv("dev_book_import_path", { path: docx });
check("the import preview shows", await until(`!!document.getElementById("preview-heading")`));
const preview = await text();
check("the preview proposes three sections", (await ev(`document.querySelectorAll("table.files tbody tr").length`)) === 3);
check("the preview finds the title", preview.includes("Title found: The Lamplighter's Ledger"));
check("nothing is flagged in the benchmark", preview.includes("To look at before recording (0)"));
// Correct the preview: give section 1 a different spoken heading, then put it back.
await setValue('[data-key="pv-heading-0"]', "The Prologue");
await until(`document.querySelector('[data-key="pv-heading-0"]')?.value === "The Prologue"`);
await setValue('[data-key="pv-heading-0"]', "Prologue");
await wait(300);
await shot("book-2-preview.png");
await ev(`document.querySelector('[data-key="import-commit"]').click()`);
check("importing opens the workspace", await until(`!!document.getElementById("reader-heading")`));
check("the reader shows the first section", (await ev(`document.getElementById("reader-heading").textContent`)) === "Prologue");
check("the outline lists three sections", (await ev(`document.querySelectorAll(".outline-item").length`)) === 3);

// Lock the revision.
await ev(`document.querySelector('[data-key="lock"]').click()`);
check("locking says so", await until(`document.body.innerText.includes("Recording against revision 1, locked.")`));

// Rename Chapter Two with the section tools.
await clickText(".outline-item", "3. Chapter Two");
await until(`document.getElementById("reader-heading").textContent === "Chapter Two"`);
await ev(`document.querySelector('[data-key="section-tools"]').click()`);
await until(`!!document.getElementById("sec-heading")`);
await setValue("#sec-heading", "Chapter Two: The Garden");
await clickText("button", "Save the names");
check("renaming changes the spoken heading", await until(`document.getElementById("reader-heading").textContent === "Chapter Two: The Garden"`));
check("the file name follows the heading", (await text()).includes("File: 03 Chapter Two The Garden"));
check("the retail title follows the heading", (await ev(`document.getElementById("sec-retail").value`)) === "Chapter Two: The Garden");

// A pronunciation note, through the form.
await clickText(".outline-item", "1. Prologue");
await until(`document.getElementById("reader-heading").textContent === "Prologue"`);
await clickText("button", "Add a note...");
await until(`!!document.getElementById("note-kind")`);
await setValue("#note-kind", "pronunciation");
await until(`!!document.getElementById("note-word")`);
await setValue("#note-target", "book");
await setValue("#note-word", "Achterberg");
await setValue("#note-respelling", "AHKH-ter-berg");
await setValue("#note-text", "ch as in loch");
await clickText("button", "Save the note");
check("the note appears with the section that names the word", await until(`document.body.innerText.includes("Say \\u201CAchterberg\\u201D as \\u201CAHKH-ter-berg\\u201D")`));
check("the note is not inside the spoken text", !(await ev(`[...document.querySelectorAll(".reading .passage")].some(p => p.textContent.includes("AHKH"))`)));

// Read with the keyboard: into the text, down three passages, then to the next section.
await ev(`document.querySelector(".reading .passage[tabindex='0']").focus()`);
for (let i = 0; i < 3; i++) await key("ArrowDown", "ArrowDown", 40);
const prologuePos = await ev(`document.activeElement.textContent.slice(0, 40)`);
check("arrow keys move the reading position", prologuePos.startsWith("She set the parcel"), prologuePos);
await key("PageDown", "PageDown", 34);
check("Page Down goes to the next section", await until(`document.getElementById("reader-heading").textContent === "Chapter One"`));
await key("ArrowDown", "ArrowDown", 40);
await key("ArrowDown", "ArrowDown", 40);
const where = await ev(`document.activeElement.textContent.slice(0, 50)`);
await wait(900); // the position is saved a moment after it settles

// Search, type size and colours.
await setValue("#find", "lamps");
check("search finds the word", await until(`document.querySelector(".search-results")?.innerText.includes("place(s) found")`));
await setValue("#find", "");
// Reading preferences are remembered between runs, so compare with what was there before.
const sizeBefore = parseFloat(await ev(`document.querySelector(".reading").style.fontSize`));
await ev(`document.querySelector('[data-key="larger"]').click()`);
const sizeAfter = parseFloat(await ev(`document.querySelector(".reading").style.fontSize`));
check("larger text", sizeBefore >= 14 && sizeAfter === Math.min(40, sizeBefore + 2), `${sizeBefore}px to ${sizeAfter}px`);
await setValue("#contrast", "dark");
check("dark colours", await until(`!!document.querySelector(".reading--dark")`));
await shot("book-3-workspace-dark.png");
await setValue("#contrast", "normal");
await ev(`document.querySelector('[data-key="smaller"]').click()`);
await shot("book-4-workspace.png");

// Close, then reopen from the recent list: everything comes back.
await clickText("button", "Close project");
check("closing returns to the start screen", await until(`document.body.innerText.includes("Recent projects")`));
await clickText("button", "Open Lamplighter");
check("reopening shows the section that was being read", await until(`document.getElementById("reader-heading")?.textContent === "Chapter One"`));
check("and the passage", (await ev(`document.querySelector(".passage--current")?.textContent.slice(0, 50)`)) === where, where);
check("the renamed section is kept", (await text()).includes("Chapter Two: The Garden"));
check("the lock is kept", (await text()).includes("Recording against revision 1, locked."));
await clickText(".outline-item", "1. Prologue");
check("the note is kept", await until(`document.body.innerText.includes("AHKH-ter-berg")`));
await clickText(".outline-item", "2. Chapter One");
await wait(900);
const atClose = await ev(`document.querySelector(".passage--current")?.textContent.slice(0, 50)`);
await inv("book_close");

// A copy in another folder opens the same.
const moved = join(scratch, "Somewhere else", "Lamplighter copy");
cpSync(root, moved, { recursive: true, filter: (src) => !src.endsWith(".lock") });
await inv("dev_book_open_path", { path: moved });
check("a copy in another folder opens at the same place", await until(`document.getElementById("reader-heading")?.textContent === "Chapter One"`));
check("with the same passage", (await ev(`document.querySelector(".passage--current")?.textContent.slice(0, 50)`)) === atClose, atClose);

// A reference clip, played through the project (the clip itself is brought in by the test command).
const clip = JSON.parse(await inv("dev_book_attach_path", { path: join(process.cwd(), "target", "fixtures", "tone-1k-rms20-44k1-mono-24.wav") }));
const add = await inv("book_apply", { op: { op: "add_note", kind: { kind: "character", name: "Teodor" }, applies_to: { to: "book" }, text: "dry, kind", reference: clip, link: null } });
check("a note can carry a reference clip from the project", !add.startsWith("ERROR"), add.slice(0, 80));
const outside = await inv("book_play_clip", { reference: "../../secret.wav" });
check("a clip from outside the project is refused", outside.startsWith("ERROR"), outside);
await inv("book_close");

console.log(failures ? `${failures} check(s) failed` : "All book checks passed");
process.exit(failures ? 1 : 0);
