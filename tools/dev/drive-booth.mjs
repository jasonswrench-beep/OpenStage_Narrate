import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [port, scratch, manuscript, shots, phase = "record"] = process.argv.slice(2);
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

// Drives the booth (phase 04, stage 2) with the generated test signal in place of a microphone: nothing is
// recorded from a person. Phase "record" ends with a take left recording; kill the program, start it, run "after".
//   node tools/dev/drive-booth.mjs PORT SCRATCH MANUSCRIPT.md SHOTS [record|after]
mkdirSync(shots, { recursive: true });
await wait(1500);
await ev(`document.getElementById("tab-book").click()`);
const root = join(scratch, "Booth test");
const book = async () => JSON.parse(await inv("book_view"));
const letter = (c) => key(c, `Key${c.toUpperCase()}`, c.toUpperCase().charCodeAt(0));
const state = () => ev(`document.getElementById("booth-state")?.textContent ?? ""`);
const stateIs = (s, ms) => until(`document.getElementById("booth-state")?.textContent === ${JSON.stringify(s)}`, ms);
const focusPassage = (n) => ev(`(() => { const p = document.querySelectorAll(".passage")[${n}]; p?.focus(); return !!p; })()`);

if (phase === "record") {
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
  await ev(`document.querySelector('[data-key="outline-${chapter.id}"]').click()`);

  // Open the booth: the setup lists the computer's inputs and outputs (listed only, never opened).
  // The booth remembers whether it was open; open it if it is not.
  if (!(await ev(`!!document.getElementById("booth-heading")`))) await clickText("button", "Open the recording booth");
  check("the booth opens", await until(`!!document.getElementById("booth-heading")`));
  check("the booth says it is not listening yet", await until(`(document.getElementById("booth-state")?.textContent ?? "").startsWith("Not listening")`), await state());
  check("the setup lists inputs and outputs", await ev(`document.querySelectorAll("#booth-input option").length >= 1 && document.querySelectorAll("#booth-output option").length >= 1`));
  const t0 = await text();
  check("one channel is recorded as mono, and the project's rate is said", t0.includes("One channel is recorded as mono") && t0.includes("44,100 Hz"));

  await inv("dev_booth_test_signal");
  check("listening to the test signal, not recording", await stateIs("Listening, not recording."), await state());
  check("the meter's words", await until(`(document.getElementById("meter-words")?.textContent ?? "").startsWith("Peak −6.0 dBFS")`, 3000), await ev(`document.getElementById("meter-words")?.textContent`));
  check("the setup folds away once the input is open", await ev(`!document.querySelector(".booth-setup").open`));
  await ev(`document.querySelector(".booth-setup").open = true`);
  check("the format is labelled where it differs from the project", (await text()).includes("The project's rate is 44,100 Hz. Takes keep the input's own rate"));
  await shot("booth-1-listening.png");

  // Typing never records: R in the search field.
  await ev(`document.getElementById("find").focus()`);
  await letter("r");
  await wait(300);
  check("R typed in a field does not record", (await state()) === "Listening, not recording.");
  await setValue("#find", "");

  // Record with the keys: R, N (next passage), M (an issue), P (pause), P (carry on), S (stop).
  await focusPassage(0);
  await letter("r");
  check("R records", await stateIs("Recording this section."), await state());
  await wait(900);
  check("the take line shows time and headroom", (await ev(`document.getElementById("take-line")?.textContent ?? ""`)).includes("dB of headroom"));
  await ev(`window.scrollBy(0, 700)`);
  await wait(200);
  check("the state stays in view while the text scrolls", await ev(`(() => { const r = document.getElementById("booth-state").getBoundingClientRect(); return r.top >= 40 && r.bottom < innerHeight; })()`));
  await shot("booth-2-recording.png");
  await letter("n");
  await wait(500);
  await letter("m");
  await wait(300);
  await letter("p");
  check("P pauses, and says where", await until(`(document.getElementById("booth-state")?.textContent ?? "").startsWith("Paused at")`), await state());
  await wait(400);
  await letter("p");
  check("P carries on", await stateIs("Recording this section."));
  await wait(600);
  await letter("s");
  check("S stops", await stateIs("Listening, not recording."), await state());
  let m = (await book()).project.manifest;
  const t = m.takes.find((x) => x.kind === "reading");
  check("the take is complete, in the project", t && t.status.state === "complete" && t.section === chapter.id, JSON.stringify(t?.status));
  check("two passages are marked, in order", t.anchors.length === 2 && t.anchors[0].frame === 0 && t.anchors[1].frame > 0 && t.anchors[1].block === chapter.blocks[1], JSON.stringify(t.anchors));
  check("an issue and a pause are marked", JSON.stringify(t.marks.map((x) => x.kind)) === '["issue","pause"]', JSON.stringify(t.marks));
  check("the take holds about two seconds", t.frames > 48000 * 1.5 && t.frames < 48000 * 3, String(t.frames));
  check("the take records the device and the locked revision", t.device.name.startsWith("Test signal") && t.revision === m.recording_revision);
  check("the take is measured from its file", await until(`document.querySelector(".take-list")?.innerText.includes("dB of headroom")`, 5000));
  check("the issue can be gone to", (await text()).includes("Issue marked at"));
  await focusPassage(1);
  check("a marked passage offers its audio", await until(`[...document.querySelectorAll("button")].some(b => b.textContent.startsWith("Listen from here (take 1"))`, 3000));
  await shot("booth-3-takes.png");

  // A pedal: give Next passage the Page Down key, then go back to the usual keys.
  await ev(`document.querySelector('[data-key="key-next"]').click()`);
  await key("PageDown", "PageDown", 34);
  check("a key can be changed (as for a pedal)", await until(`[...document.querySelectorAll(".keys td")].some(td => td.textContent === "Page Down")`, 2000));
  await ev(`[...document.querySelectorAll("button")].find(b => b.textContent === "Back to the usual keys").click()`);

  // Room tone: record a second of it with the button, give its setup and approve it.
  await clickText("button", "Record room tone");
  check("room tone records", await stateIs("Recording room tone."));
  await wait(1000);
  await clickText("button", "Stop");
  await stateIs("Listening, not recording.");
  m = (await book()).project.manifest;
  const rt = m.takes.find((x) => x.kind === "room_tone");
  await setValue(`#rt-mic-${rt.id}`, "Large-diaphragm condenser");
  await setValue(`#rt-gain-${rt.id}`, "Gain at 11 o'clock");
  await setValue(`#rt-pos-${rt.id}`, "Booth, 20 cm, slightly off axis");
  await ev(`document.getElementById("rt-ok-${rt.id}").checked = true`);
  await clickText("button", "Save the room tone's setup");
  await wait(500);
  m = (await book()).project.manifest;
  const rt2 = m.takes.find((x) => x.id === rt.id);
  check("room tone keeps its setup and approval", rt2.room_tone?.approved === true && rt2.room_tone.position.startsWith("Booth"), JSON.stringify(rt2.room_tone));
  check("room tone's level is measured and compared with ACX's floor in words", await until(`document.body.innerText.includes("Room tone level")`, 5000));

  // The checkpoint excerpt, then its file inspected with the checker.
  await clickText("button", "Use as the checkpoint excerpt");
  await setValue("#cp-review", "needs_work");
  await ev(`document.getElementById("cp-notes").value = "Too close to the microphone; plosives on P."`);
  await clickText("button", "Save the review");
  await wait(400);
  m = (await book()).project.manifest;
  check("the checkpoint review is saved", m.takes.find((x) => x.id === t.id).checkpoint?.review === "needs_work");
  await clickText("button", "Check its file");
  check("the take goes to Check files", await until(`document.getElementById("tab-checker").getAttribute("aria-selected") === "true" && document.getElementById("checker-view").innerText.includes("${t.id}")`, 5000));
  await ev(`document.getElementById("tab-book").click()`);
  await wait(300);
  await ev(`document.getElementById("booth-heading")?.scrollIntoView()`);
  await shot("booth-4-room-tone.png");

  // Leave a take recording: the program is then killed from outside, and phase "after" checks the recovery.
  await focusPassage(2);
  await letter("r");
  await stateIs("Recording this section.");
  await wait(2500);
  await letter("n");
  await wait(1500);
  m = (await book()).project.manifest;
  console.log(`RECORDING ${m.takes[m.takes.length - 1].id}`);
} else {
  await inv("dev_book_open_path", { path: root });
  check("the project opens after the program was killed", await until(`!!document.querySelector(".reader")`));
  check("the recovered take is reported", await until(`document.getElementById("recovered-heading") !== null`), (await text()).slice(0, 300));
  const m = (await book()).project.manifest;
  const last = m.takes[m.takes.length - 1];
  check("the take is marked recovered, with a copy", last.status.state === "recovered" && last.status.recovered_file.endsWith("-recovered.wav"), JSON.stringify(last.status));
  // At least the four seconds recorded before phase "record" ended; more if the kill came later. The header lags.
  check("everything recorded before the kill was recovered, past the header", last.frames > 48000 * 3.5 && last.frames > last.anchors[1]?.frame && last.frames >= last.status.header_frames, `${last.frames} frames, header ${last.status.header_frames}`);
  check("its two passage marks were kept", last.anchors.length === 2, JSON.stringify(last.anchors));
  check("earlier takes are untouched", m.takes.filter((x) => x.id !== last.id).every((x) => x.status.state === "complete"));
  check("the recovered take offers listening and setting aside", (await text()).includes("Set it aside"));
  await shot("booth-5-recovered.png");
}
console.log(failures === 0 ? "ALL PASS" : `${failures} FAILED`);
ws.close();
process.exit(failures === 0 ? 0 : 1);
