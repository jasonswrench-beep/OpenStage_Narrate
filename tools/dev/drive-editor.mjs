import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Drives the audio editor (phase 05, stage 2) in a development build, with the generated test signal in place of a
// microphone and the output silenced (nobody is recorded, nothing is heard). Phase "edit" records, edits, punches
// in and accepts a pickup; then the program is killed, started again, and phase "after" checks undo after reopening.
//   node tools/dev/drive-editor.mjs PORT SCRATCH MANUSCRIPT.md SHOTS [edit|after]

const [port, scratch, manuscript, shots, phase = "edit"] = process.argv.slice(2);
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
const MOD = { ctrl: 2, shift: 8 };
const key = async (k, code, vk, mods = []) => {
  const modifiers = mods.reduce((a, m) => a | MOD[m], 0);
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers, text: k.length === 1 && !mods.includes("ctrl") ? k : undefined });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, modifiers });
  await wait(60);
};
const right = (mods) => key("ArrowRight", "ArrowRight", 39, mods);
const letter = (c, mods) => key(c, `Key${c.toUpperCase()}`, c.toUpperCase().charCodeAt(0), mods);
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
};
let failures = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
  if (!ok) failures++;
};
const book = async () => JSON.parse(await inv("book_view"));
const view = async (section) => JSON.parse(await inv("edit_view", { section }));
const placeWords = () => ev(`document.getElementById("wave-place")?.textContent ?? ""`);
const undoLabel = () => ev(`document.querySelector('[data-key="undo"]')?.textContent ?? ""`);
const state = () => ev(`document.getElementById("editor-state")?.textContent ?? ""`);
const status = () => ev(`document.getElementById("status")?.textContent ?? ""`);
const focusWave = () => ev(`(() => { const w = document.getElementById("wave"); w?.focus(); return document.activeElement === w; })()`);
const lengthIs = async (section, frames, ms = 4000) => {
  for (let t = 0; t < ms; t += 100) {
    if ((await view(section)).length === frames) return true;
    await wait(100);
  }
  return false;
};

mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
await inv("dev_silent_output", { on: true });
const root = join(scratch, "Editor test");

if (phase === "edit") {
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

  // A take from the test signal, with three passages marked and an issue.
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
  await letter("m");
  await wait(1500);
  await letter("s");
  await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`);
  // And room tone (the same test signal, standing in for it).
  await clickKey("booth-room-tone");
  await wait(3000);
  await letter("s");
  await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`);
  const takes = (await book()).project.manifest.takes;
  check("a reading and a room tone take to edit", takes.length === 2, takes.map((t) => `${t.id} ${t.kind} ${t.frames}`).join(", "));

  // Open the editor and make the chapter's edit from its take.
  if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
  check("the editor opens", await until(`!!document.getElementById("editor-heading")`));
  check("it offers the section's takes", await until(`document.body.innerText.includes("Make the chapter's edit from these takes")`));
  await clickKey("make-edit");
  check("the edit is made and the waveform shown", await until(`!!document.getElementById("wave-canvas")`));
  let v = await view(S);
  const rate = v.rate;
  const len0 = v.length;
  check("the chapter is the take's length", len0 === takes[0].frames, `${len0}`);
  check("the waveform is drawn", await until(`(() => { const c = document.getElementById("wave-canvas"); if (!c || !c.width) return false; const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; for (let i = 0; i < d.length; i += 4) if (d[i] < 100 && d[i + 2] > 90 && d[i + 2] < 130) return true; return false; })()`));
  check("ripple is shown, on", (await ev(`document.querySelector('[data-key="ripple"]').getAttribute("aria-pressed")`)) === "true" && (await ev(`document.getElementById("ripple-words").textContent`)).startsWith("Ripple is on"));
  check("passages are placed in the audio", (await state()).includes("4 of"), await state());

  // Keys in the waveform: a tenth of a second, a second with Ctrl, Shift selects.
  check("the waveform takes the focus", await focusWave());
  for (let i = 0; i < 10; i++) await right();
  check("Right moves a tenth of a second", (await placeWords()).startsWith("At 0:01.0"), await placeWords());
  await right(["ctrl", "shift"]);
  check("Ctrl+Shift+Right selects a second", (await placeWords()).includes("Selected 0:01.0 to 0:02.0 (1.0 s)"), await placeWords());
  check("the cursor's passage is named", (await placeWords()).includes("in passage 2 (“Fenwick Cross"), await placeWords());
  check("the slider's value says the same", (await ev(`document.getElementById("wave").getAttribute("aria-valuetext")`)) === (await placeWords()));
  // R in the waveform does not start a take (the booth's keys stay out of it).
  await letter("r");
  await wait(300);
  check("the booth's keys do not act in the waveform", (await ev(`document.getElementById("booth-state")?.textContent`)) === "Listening, not recording.");

  // Delete with ripple on: the chapter is a second shorter; undo and redo.
  await key("Delete", "Delete", 46);
  check("Delete removes the selection and closes the gap", await lengthIs(S, len0 - rate));
  check("undo names the edit", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Delete 0:01.0 to 0:02.0")`), await undoLabel());
  await focusWave();
  await letter("z", ["ctrl"]);
  check("Ctrl+Z undoes it", await lengthIs(S, len0));
  await letter("y", ["ctrl"]);
  check("Ctrl+Y redoes it", await lengthIs(S, len0 - rate));
  await clickKey("undo");
  await lengthIs(S, len0);

  // Ripple off: the deletion leaves silence and nothing moves.
  await clickKey("ripple");
  await until(`document.querySelector('[data-key="ripple"]')?.getAttribute("aria-pressed") === "false"`);
  await focusWave();
  await right(["ctrl", "shift"]);
  await key("Delete", "Delete", 46);
  await wait(500);
  v = await view(S);
  check("with ripple off, a deletion leaves silence of the same length", v.length === len0 && v.segments.some((s) => s.take === null), `${v.length} ${v.segments.map((s) => s.take).join(",")}`);
  await clickKey("undo");
  await lengthIs(S, len0);
  await clickKey("ripple");
  await until(`document.querySelector('[data-key="ripple"]')?.getAttribute("aria-pressed") === "true"`);

  // Split, gain, fades.
  await focusWave();
  await letter("s");
  await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Split at 0:01.0")`);
  check("S splits at the cursor", (await view(S)).segments.length === 2);
  await focusWave();
  await right(["ctrl", "shift"]);
  await setValue("#gain-db", "-6");
  await clickKey("gain");
  check("the selection's gain is set", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Gain -6.0 dB")`), await undoLabel());
  v = await view(S);
  check("the piece is 6 dB down", v.segments.some((s) => s.gainDb === -6));

  // Room tone: fill the selection, and add a second at the chapter's start.
  await clickKey("rt-fill");
  check("room tone fills the selection", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Room tone over")`), await undoLabel());
  v = await view(S);
  check("the fill keeps the chapter's length", v.length === len0 && v.segments.some((s) => s.roomTone));
  await setValue("#rt-seconds", "1");
  await clickKey("rt-start");
  check("room tone is added at the start", await lengthIs(S, len0 + rate));
  const show = (sel) => ev(`document.querySelector(${JSON.stringify(sel)})?.scrollIntoView({ block: "start" })`);
  await show("#editor-heading");
  await wait(300);
  await shot("editor-1-edits.png");

  // Listening (silent): Space plays from the cursor and stops.
  await focusWave();
  await key(" ", "Space", 32);
  check("Space listens", await until(`(document.querySelector('[data-key="edit-play"]')?.textContent ?? "").startsWith("Stop listening")`, 5000));
  await focusWave();
  await key(" ", "Space", 32);
  check("and Space again stops", await until(`!(document.querySelector('[data-key="edit-play"]')?.textContent ?? "").startsWith("Stop listening")`, 5000));

  // Scrubbing (silent): moving the cursor plays a fifth of a second from it.
  await clickKey("scrub");
  await until(`document.querySelector('[data-key="scrub"]')?.getAttribute("aria-pressed") === "true"`);
  // The fifth of a second can start and stop between two looks, so watch for it.
  await ev(`window.__heard = false; new MutationObserver(() => { if ((document.querySelector('[data-key="edit-play"]')?.textContent ?? "").startsWith("Stop listening")) window.__heard = true; }).observe(document.body, { subtree: true, childList: true, characterData: true }); true`);
  await focusWave();
  await right();
  check("scrubbing plays from the cursor as it moves", await until(`window.__heard === true`, 3000));
  await clickKey("scrub");
  await inv("stop_playback");
  await wait(300);

  // Punch and roll from 3.0 s, with a second of pre-roll.
  v = await view(S);
  const before = v.length;
  await ev(`window.scrollTo(0, 0)`);
  await focusWave();
  await key("Home", "Home", 36, ["ctrl"]);
  for (let i = 0; i < 3; i++) await right(["ctrl"]);
  await setValue("#punch-preroll", "1");
  await clickKey("punch");
  check("the punch-in records", await until(`(document.getElementById("editor-state")?.textContent ?? "").startsWith("Punching in at 0:03.0")`, 6000), await state());
  check("the booth shows it recording", await until(`document.getElementById("booth-state")?.textContent === "Recording this section."`, 3000));
  await show("#editor-heading");
  await wait(300);
  await shot("editor-2-punch.png");
  await wait(2500);
  await clickKey("punch-stop");
  check("the punch-in is put in", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Punch in at 0:03.0")`, 6000), await undoLabel());
  await wait(400);
  check("the result is said: cue and lost audio", /cue|Cue/.test(await status()) && (await status()).includes("lost"), await status());
  v = await view(S);
  const punchTake = v.segments[v.segments.length - 1];
  check("from the punch point on, the new take", punchTake.start === 3 * rate && punchTake.take !== takes[0].id, `${punchTake.start} ${punchTake.take}`);
  // The take's frame at the punch point: the second of pre-roll, after however long the output took to start.
  check("the new take is lined up: the pre-roll, from when the cue started", punchTake.sourceStart >= rate && punchTake.sourceStart < rate * 1.5, `${punchTake.sourceStart} (the cue started ${((punchTake.sourceStart - rate) / rate * 1000).toFixed(0)} ms after recording)`);
  check("passages after the punch point are flagged to check", v.links.some((l) => l.review), JSON.stringify(v.links.map((l) => l.review)));
  await clickKey("undo");
  check("undo brings the earlier reading back", await lengthIs(S, before));

  // A pickup of 1.0 to 2.0 s (of the chapter as it now is), recorded, auditioned, accepted.
  await focusWave();
  await key("Home", "Home", 36, ["ctrl"]);
  await right(["ctrl"]);
  await right(["ctrl", "shift"]);
  await clickKey("pickup");
  check("the pickup records", await until(`(document.getElementById("editor-state")?.textContent ?? "").startsWith("Recording a pickup")`, 4000), await state());
  await wait(2000);
  await clickKey("pickup-stop");
  check("the pickup is offered with its length", await until(`!!document.getElementById("pickup-length")`, 6000));
  const words = await ev(`document.getElementById("pickup-length").textContent`);
  check("it says what accepting does to what follows", /longer|shorter|same length/.test(words), words);
  await clickKey("pickup-join-1");
  check("the first join is auditioned (silently)", await until(`(document.querySelector('[data-key="edit-play"]')?.textContent ?? "").startsWith("Stop listening")`, 5000));
  await inv("stop_playback");
  await clickKey("pickup-end-earlier");
  await wait(300);
  await ev(`document.querySelector('[data-key="pickup-accept"]').scrollIntoView({ block: "center" })`);
  await wait(300);
  await shot("editor-3-pickup.png");
  v = await view(S);
  const beforePickup = v.length;
  await clickKey("pickup-accept");
  check("the pickup is accepted", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "").startsWith("Undo: Replace 0:01.0 to 0:02.0")`, 5000), await undoLabel());
  v = await view(S);
  check("the chapter's length follows the accepted pickup", v.length !== beforePickup || words.includes("same length"), `${beforePickup} → ${v.length}`);

  // The issue marked while recording: listed, gone to, dealt with.
  check("the issue is listed", await until(`document.body.innerText.includes("Issues marked while recording: 1 to deal with")`), "");
  const issueBox = await ev(`document.querySelector('.editor-list input[type="checkbox"]')?.id ?? ""`);
  await clickKey(`${issueBox}-go`);
  check("going to the issue selects the two seconds before it", (await placeWords()).includes("Selected"), await placeWords());
  await ev(`document.getElementById(${JSON.stringify(issueBox)}).click()`);
  check("it can be marked dealt with", await until(`document.body.innerText.includes("Issues marked while recording: 0 to deal with")`));
  v = await view(S);
  writeFileSync(join(scratch, "expected.json"), JSON.stringify({ section: S, length: v.length, undo: v.undo, undoCount: v.undoCount }));
  await show(".editor-list");
  await wait(300);
  await shot("editor-4-lists.png");
  console.log(`${failures === 0 ? "All" : "Not all"} editing checks passed (${failures} failed). Kill the program now, start it again, and run phase "after".`);
} else {
  const expected = JSON.parse((await import("node:fs")).readFileSync(join(scratch, "expected.json"), "utf8"));
  await inv("dev_book_open_path", { path: root });
  await until(`!!document.querySelector(".reader")`);
  await ev(`document.querySelector('[data-key="outline-${expected.section}"]').click()`);
  if (!(await ev(`!!document.getElementById("editor-heading")`))) await clickKey("editor-toggle");
  await until(`!!document.getElementById("wave-canvas")`);
  const v = await view(expected.section);
  check("after a forced stop the edit is all there", v.length === expected.length && v.undoCount === expected.undoCount, `${v.length}/${expected.length}, ${v.undoCount}/${expected.undoCount} edits`);
  check("and undo still names the last edit", await until(`(document.querySelector('[data-key="undo"]')?.textContent ?? "") === "Undo: " + ${JSON.stringify(expected.undo)}`), await undoLabel());
  await clickKey("undo");
  await wait(500);
  const u = await view(expected.section);
  check("undo after reopening takes the pickup back", u.undoCount === expected.undoCount - 1 && (u.redo ?? "").startsWith("Replace"), `${u.undoCount} ${u.redo}`);
  await shot("editor-5-reopened.png");
  console.log(`${failures === 0 ? "All" : "Not all"} after-reopening checks passed (${failures} failed).`);
}
ws.close();
process.exit(failures ? 1 : 0);
