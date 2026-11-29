import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Drives proof-listening (phase 06, stage 2) in a development build, with the booth's test signal in place of a
// microphone and the output silenced (nobody is recorded, nothing is heard). Phase "proof" records a chapter, makes its
// edit, listens faster, logs pickups, accepts a deviation, fixes a pickup through the editor, verifies it, writes the
// packet and signs off; then the program is killed, started again, and phase "after" checks what was kept.
//   node tools/dev/drive-proof.mjs PORT SCRATCH MANUSCRIPT.md SHOTS [proof|after]

const [port, scratch, manuscript, shots, phase = "proof"] = process.argv.slice(2);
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
const clickKey = (k) => ev(`(() => { const b = document.querySelector('[data-key="${k}"]'); if (!b || b.disabled) return false; b.click(); return true; })()`);
const clickText = (sel, text) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(sel)})].find(e => e.textContent.trim().startsWith(${JSON.stringify(text)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const setValue = (selector, value) => ev(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const key = async (k, code, vk) => {
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: vk, text: k.length === 1 ? k : undefined });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk });
  await wait(80);
};
const letter = (c) => key(c, /\d/.test(c) ? `Digit${c}` : `Key${c.toUpperCase()}`, c.toUpperCase().charCodeAt(0));
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
const show = (sel) => ev(`document.querySelector(${JSON.stringify(sel)})?.scrollIntoView({ block: "start" })`);
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
const book = async () => JSON.parse(await inv("book_view"));
const pickups = async () => (await book()).project.manifest.pickups ?? [];
const state = () => ev(`document.getElementById("proof-state")?.textContent ?? ""`);
const status = () => ev(`document.getElementById("status")?.textContent ?? ""`);
const blur = () => ev(`document.activeElement?.blur(); document.body.focus(); true`);

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
const root = join(scratch, "Proof test");

if (phase === "proof") {
  rmSync(scratch, { recursive: true, force: true });
  mkdirSync(scratch, { recursive: true });
  await inv("dev_book_open_path", { path: root });
  await until(`document.body.innerText.includes("No manuscript yet")`);
  await inv("dev_book_import_path", { path: manuscript });
  await until(`!!document.getElementById("preview-heading")`);
  await clickText("button", "Import");
  await until(`!!document.querySelector(".reader")`);
  await clickText("button", "Lock revision");
  await until(`document.body.innerText.includes("locked.")`);
  const chapter = (await book()).project.manifest.sections.find((s) => s.spoken_heading.startsWith("Chapter"));
  const S = chapter.id;
  await ev(`document.querySelector('[data-key="outline-${S}"]').click()`);

  // A reading of the chapter from the test signal: four passages marked, about a second and a half each.
  if (!(await ev(`!!document.getElementById("booth-heading")`))) await clickText("button", "Open the recording booth");
  await until(`!!document.getElementById("booth-heading")`);
  await inv("dev_booth_test_signal");
  await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`);
  await ev(`document.querySelectorAll(".passage")[0].focus()`);
  await letter("r");
  await until(`document.getElementById("booth-state")?.textContent === "Recording this section."`);
  for (let i = 0; i < 3; i++) {
    await wait(1500);
    await letter("n");
  }
  await wait(1500);
  await letter("s");
  await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`);
  // Its edit, made in the editor.
  if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
  await until(`!!document.querySelector('[data-key="make-edit"]')`);
  await clickKey("make-edit");
  check("the chapter's edit is made", await until(`!!document.getElementById("wave-canvas")`));
  await clickKey("editor-toggle");

  // Proof-listening.
  if (!(await ev(`!!document.getElementById("proof-heading")`))) await clickKey("proof-toggle");
  check("proof-listening opens", await until(`(document.getElementById("proof-state")?.textContent ?? "").startsWith("Paused at 0:00.0")`), await state());
  await setValue("#proof-speed", "1.5");
  check("a faster speed is chosen, the pitch kept", await until(`(document.getElementById("proof-state")?.textContent ?? "").includes("1.5 times as fast, the pitch kept")`), await state());
  await blur();
  await letter("k");
  check("K listens", await until(`(document.querySelector('[data-key="proof-listen"]')?.textContent ?? "").startsWith("Pause")`, 5000));
  await wait(2500);
  check("the place moves on as it plays", /^Listening at 0:0[2-5]/.test(await state()), await state());
  check("the passage being heard is marked in the text", await ev(`(() => { const p = document.querySelector(".passage--heard"); return !!p && p.getAttribute("aria-current") === "location"; })()`));
  await shot("proof-1-listening.png");
  await letter("k");
  check("K pauses", await until(`(document.querySelector('[data-key="proof-listen"]')?.textContent ?? "").startsWith("Listen")`, 5000));
  check("the review place and speed are kept", await until(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => { const r = v.project.manifest.review; return !!r && r.position > 0 && r.speed === 1.5; })`, 4000));
  await letter("1");
  check("1 goes back to normal speed in one action", await until(`(document.getElementById("proof-state")?.textContent ?? "").includes("Normal speed.")`), await state());

  // J and L move five seconds while paused.
  await letter("j");
  check("J goes back five seconds", (await state()).startsWith("Paused at 0:00.0"), await state());
  await letter("l");
  check("L goes on five seconds", (await state()).startsWith("Paused at 0:05.0"), await state());
  // Log a wrong name with I, half a second before where it was pressed: the passage's words around it are filled in.
  await letter("i");
  check("I opens the log form at the place heard", await until(`!!document.getElementById("log-kind")`));
  check("the log form shows the passage", await ev(`!!document.querySelector(".log-passage")`));
  const passage = await ev(`document.querySelector(".log-passage").textContent.replace("The passage: ", "")`);
  const word = passage.split(/\s+/).filter((w) => /^[A-Z][a-z]{3,}$/.test(w))[0] ?? passage.split(/\s+/)[2];
  await setValue("#log-kind", "misread");
  await setValue("#log-read", word);
  check("the words around it are found in the passage", (await ev(`document.getElementById("log-found").textContent`)).startsWith("Found in the passage") && (await ev(`document.getElementById("log-before").value + document.getElementById("log-after").value`)).length > 0, word);
  await setValue("#log-note", "heard as a different name");
  await setValue("#log-by", "Second listener");
  await clickKey("log-save");
  check("the pickup is logged and listed", await until(`(document.getElementById("queue-summary")?.textContent ?? "").startsWith("Whole book: 1 pickup(s), 1 to deal with")`), await ev(`document.getElementById("queue-summary")?.textContent`));
  let ks = await pickups();
  const misread = ks[0];
  check("it is tied to the passage and the take", !!misread.block && !!misread.heard?.take && misread.replacement === word, JSON.stringify({ block: misread.block, heard: misread.heard }));

  // A deviation: logged, then accepted as read with its reason.
  await blur();
  await letter("l");
  await letter("i");
  await until(`!!document.getElementById("log-kind")`);
  await setValue("#log-kind", "addition");
  await setValue("#log-note", "\"mind you\" added at the end of the line");
  await clickKey("log-save");
  await until(`(document.getElementById("queue-summary")?.textContent ?? "").startsWith("Whole book: 2 pickup(s)")`);
  ks = await pickups();
  const deviation = ks.find((k) => k.kind === "addition");
  await clickKey(`accept-${deviation.id}`);
  await until(`!!document.getElementById("reason-${deviation.id}")`);
  await clickKey(`reason-save-${deviation.id}`);
  check("a deviation needs its reason", (await status()).includes("Write the reason first") || (await wait(200), (await status()).includes("Write the reason first")));
  await setValue(`#reason-${deviation.id}`, "The author likes it: it is in character.");
  await clickKey(`reason-save-${deviation.id}`);
  check("the deviation is accepted with its reason", await until(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => v.project.manifest.pickups.find(k => k.id === "${deviation.id}").status === "accepted")`));
  await setValue("#q-status", "all");
  check("it stays listed, with the reason", await until(`document.body.innerText.includes("Accepted as read: The author likes it: it is in character.")`));
  await show("#queue-heading");
  await wait(300);
  await shot("proof-2-queue.png");

  // Fix the wrong name through the editor's pickup workflow: recorded, placed, verified.
  await clickKey(`fix-${misread.id}`);
  check("Record its fix opens the editor on its stretch", await until(`!!document.getElementById("fixing") && (document.getElementById("wave-place")?.textContent ?? "").includes("Selected")`), await ev(`document.getElementById("wave-place")?.textContent`));
  await clickKey("pickup");
  await until(`(document.getElementById("editor-state")?.textContent ?? "").startsWith("Recording a pickup")`, 4000);
  await wait(2000);
  await clickKey("pickup-stop");
  check("its fix is recorded against the pickup", await until(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => v.project.manifest.pickups.find(k => k.id === "${misread.id}").status === "recorded")`, 6000));
  await until(`!!document.querySelector('[data-key="pickup-accept"]')`, 4000);
  await clickKey("pickup-accept");
  check("accepting it places the pickup, with its edit", await until(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => v.project.manifest.pickups.find(k => k.id === "${misread.id}").status === "placed")`, 6000));
  ks = await pickups();
  check("its history keeps each step", ks.find((k) => k.id === misread.id).history.map((h) => h.what.split(/[ :]/)[0]).join(",") === "logged,recorded,placed", ks.find((k) => k.id === misread.id).history.map((h) => h.what).join(" | "));
  await clickKey("editor-toggle");
  await until(`!!document.querySelector('[data-key="verify-${misread.id}"]')`);
  await clickKey(`go-${misread.id}`);
  check("Go and listen plays from two seconds before it", await until(`(document.querySelector('[data-key="proof-listen"]')?.textContent ?? "").startsWith("Pause")`, 5000));
  await inv("stop_playback");
  await clickKey(`verify-${misread.id}`);
  check("the fix is verified", await until(`window.__TAURI_INTERNALS__.invoke("book_view").then(v => v.project.manifest.pickups.find(k => k.id === "${misread.id}").status === "verified")`));

  // The packet.
  const out = join(scratch, "packets");
  mkdirSync(out, { recursive: true });
  const exported = JSON.parse(await inv("dev_proof_export_path", { path: out, ids: [] }));
  const csv = readFileSync(join(exported.folder, "pickups.csv"), "utf8").replace(/^﻿/, "").trim().split("\r\n");
  check("the packet: a CSV with both pickups", csv.length === 3 && csv[0].startsWith("pickup,chapter number"), `${csv.length} lines`);
  check("and a readable list and clips", exported.files.includes("pickups.txt") && exported.files.filter((f) => f.startsWith("clips/")).length === 2, exported.files.join(", "));

  // Signoff: the chapter and the book, then an edit makes them stale.
  await ev(`document.querySelector(".proof-signoff").open = true`);
  await setValue("#sign-by", "Second listener");
  await clickKey("sign-chapter");
  check("the chapter is approved", await until(`(document.getElementById("chapter-signoff")?.textContent ?? "").startsWith(${JSON.stringify(chapter.spoken_heading + ": Approved by Second listener (proof-listener)")})`), await ev(`document.getElementById("chapter-signoff")?.textContent`));
  await clickKey("sign-book");
  check("and the book", await until(`(document.getElementById("book-signoff")?.textContent ?? "").startsWith("The book: Approved by Second listener")`), await ev(`document.getElementById("book-signoff")?.textContent`));
  check("the agreed deviation stands with it", (await ev(`document.getElementById("chapter-signoff").textContent`)).includes("1 agreed deviation(s) stand with it"));
  // Another edit, in the editor: a split half a second in.
  await clickKey("editor-toggle");
  await until(`!!document.getElementById("wave")`);
  await ev(`document.getElementById("wave").focus()`);
  await key("Home", "Home", 36);
  for (let i = 0; i < 5; i++) await key("ArrowRight", "ArrowRight", 39);
  await letter("s");
  await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Split")`);
  await clickKey("editor-toggle");
  check("after another edit the signoff says it no longer stands", await until(`(document.getElementById("chapter-signoff")?.textContent ?? "").includes("It no longer stands: " + ${JSON.stringify(chapter.spoken_heading)} + " has been edited since it was signed off")`), await ev(`document.getElementById("chapter-signoff")?.textContent`));
  await ev(`document.querySelector(".proof-signoff").open = true`);
  await show(".proof-signoff");
  await wait(300);
  await shot("proof-3-signoff.png");
  writeFileSync(join(scratch, "expected.json"), JSON.stringify({ section: S, pickups: await pickups(), signoffs: (await book()).project.manifest.signoffs, review: (await book()).project.manifest.review }));
  console.log(`${failures === 0 ? "All" : "Not all"} proofing checks passed (${failures} failed). Kill the program now, start it again, and run phase "after".`);
} else {
  const expected = JSON.parse(readFileSync(join(scratch, "expected.json"), "utf8"));
  await inv("dev_book_open_path", { path: root });
  await until(`!!document.querySelector(".reader")`);
  await ev(`document.querySelector('[data-key="outline-${expected.section}"]').click()`);
  if (!(await ev(`!!document.getElementById("proof-heading")`))) await clickKey("proof-toggle");
  await until(`!!document.getElementById("queue-summary")`);
  const m = (await book()).project.manifest;
  check("after a forced stop every pickup and its history is there", JSON.stringify(m.pickups) === JSON.stringify(expected.pickups));
  check("every signoff is there, unchanged", JSON.stringify(m.signoffs) === JSON.stringify(expected.signoffs));
  check("the signoff is still known to be out of date", await until(`(document.getElementById("chapter-signoff")?.textContent ?? "").includes("It no longer stands")`));
  check("listening carries on from the saved place and speed", m.review && m.review.speed === 1 && (await state()).startsWith("Paused at 0:0") && !(await state()).startsWith("Paused at 0:00.0"), await state());
  await shot("proof-4-reopened.png");
  console.log(`${failures === 0 ? "All" : "Not all"} after-reopening checks passed (${failures} failed).`);
}
ws.close();
process.exit(failures ? 1 : 0);
