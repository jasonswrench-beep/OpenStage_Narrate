// The recording booth on the Book tab (checklist phase 04): choosing the input and output (4.01), listening back to
// takes with play, pause, stop and a place to start from, and the input in the headphones (4.03), the recording state
// and levels in words (4.04), room tone with its setup and approval (4.05), marking where passages start and going
// between the text and the audio (4.06), keys and pedals for every recording action (4.07), what happens after a
// failure (4.08) and the checkpoint excerpt (4.09).
//
// The booth sits above the section's text, so the narrator reads where they always read. The meter is read about ten
// times a second and only its own elements change; the state line changes (and is announced) only when the state
// does. Keys never act while a field, list or note is being typed in.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookView, BoothSettings, BoothView, Checkpoint, Devices, Manifest, ProjectView, Review, RoomToneSetup, Section, Take, TakeInfo, TakeKind } from "./booktypes.ts";
import { ACTION_WORDS, ACTIONS, actionFor, assign, audioFor, clock, db, formatWords, frameClock, headroomWords, isTyping, keyLabel, levelWords, markWords, meterFraction, newTrail, passageAt, readKeys, roomToneTakes, stateWords, takesOf, takeWords, trailAdd, trailColumns, trailWords, TRAIL_RATE, TRAIL_SECONDS, type Action, type Keys } from "./boothview.ts";
import { button, el, say, type Child } from "./dom.ts";
import { KEYS as PLATFORM } from "./keys.ts";
import { editorStop, editorWantsStop } from "./editor.ts";
import { paceControls, pacingHold, pacingStop, pacingToggle } from "./pacing.ts";

export interface BookHooks {
  setView(v: BookView): void;
  render(): void;
  /** The section shown and the passage in focus. */
  position(): { section: Section; block: string | null } | null;
  /** Moves to the next passage of the section; returns it, or null at the end. */
  next(): string | null;
  /** Shows a passage (in any section) and puts it in focus. */
  goToPassage(section: string, block: string): void;
  project(): ProjectView | null;
  showing(): boolean;
}

let hooks: BookHooks;
let open = localStorage.getItem("narrate-booth") === "open";
let bv: BoothView | null = null;
let devices: Devices | null = null;
let showSetup = false;
let keys: Keys = readKeys(localStorage.getItem("narrate-keys"));
/** The action waiting for its new key, while "Change" is pressed. */
let capturing: Action | null = null;
let poll: number | undefined;
let lastState = "";
/** Where take playback is: which take, where, and whether it is playing. */
let playback: { take: string; position: number; playing: boolean } | null = null;
const infos = new Map<string, TakeInfo | string>();
let checkpointFor: string | null = null;
let busy = false;
/** The take's waveform as it is recorded (drawn while recording, kept apart from the page's drawing). */
const trail = newTrail();
// The waveform's colours, each with its contrast on its white background:
const TRAIL_WAVE = "#2f4a6d"; // 9.05:1, as the editor's waveform
const TRAIL_LINE = "#5a6980"; // 5.57:1, the centre line and the time marks

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    say(e instanceof Error ? e.message : String(e));
    return undefined;
  }
}

export function boothOpen(): boolean {
  return open;
}

function recording(): boolean {
  return !!bv?.take;
}

export function boothArmed(): boolean {
  return open && !!bv?.armed;
}

export function boothRecording(): boolean {
  return recording();
}

function setBooth(v: BoothView | undefined): void {
  if (!v) return;
  bv = v;
  lastState = stateWords(bv);
  if (v.ended) say(`The take ended: ${v.ended} The audio up to that point is kept.${v.armed ? "" : " Open the input again (under Input, output and keys) to go on recording."}`);
  if (v.inputLost) say(`${v.inputLost} Nothing was being recorded. Open the input again (under Input, output and keys) to go on.`);
}

/** Runs a booth action that changes the project; the page is drawn again with focus where it was. */
/** For the editor's pickups: a booth action whose result updates the booth and the book. */
export function boothCommand(cmd: string, args: Record<string, unknown>, done?: string): Promise<boolean> {
  return act(cmd, args, done);
}

async function act(cmd: string, args: Record<string, unknown>, done?: string): Promise<boolean> {
  if (busy) return false;
  busy = true;
  try {
    const r = await call<{ booth: BoothView; book: BookView }>(cmd, args);
    if (!r) return false;
    setBooth(r.booth);
    hooks.setView(r.book);
    if (done) say(done);
    return true;
  } finally {
    busy = false;
  }
}

async function apply(op: Record<string, unknown>, done?: string): Promise<boolean> {
  const v = await call<BookView>("book_apply", { op });
  if (!v) return false;
  hooks.setView(v);
  if (done) say(done);
  return true;
}

// ---- Opening and the meter ---------------------------------------------------------------------------------------

async function setOpen(on: boolean): Promise<void> {
  if (!on && recording()) return say("Stop the take before closing the booth.");
  open = on;
  localStorage.setItem("narrate-booth", on ? "open" : "closed");
  if (on) {
    devices = (await call<Devices>("booth_devices")) ?? null;
    setBooth(await call<BoothView>("booth_levels"));
    showSetup = !bv?.armed;
  } else {
    await call("booth_disarm");
    bv = null;
  }
  schedule();
  hooks.render();
  say(on ? "The recording booth is open, above the text." : "Closed the recording booth.");
}

function schedule(): void {
  window.clearInterval(poll);
  poll = undefined;
  if (open && bv?.armed) poll = window.setInterval(() => void tick(), 100);
}

async function tick(): Promise<void> {
  if (busy) return;
  let v: BoothView;
  try {
    v = await invoke<BoothView>("booth_levels");
  } catch {
    return;
  }
  const before = lastState;
  const roomBefore = bv?.room?.level ?? "enough";
  setBooth(v);
  // The disk's room: said once when it gets low or lower, and drawn again; the minutes left are updated in place.
  const roomNow = v.room?.level ?? "enough";
  if (roomNow !== roomBefore) {
    if (v.room?.words && roomNow !== "enough") say(v.room.words);
    hooks.render();
    return;
  }
  pacingHold(v.levels?.state === "paused");
  if (v.take && v.levels && v.levels.state !== "paused") trailAdd(trail, v.take.id, v.levels.recorded_seconds, v.levels.peak_db);
  if (stateWords(v) !== before || v.ended || v.inputLost) {
    if (!v.armed) schedule();
    hooks.render();
    return;
  }
  drawMeter();
}

function drawMeter(): void {
  const l = bv?.levels;
  const peak = document.getElementById("meter-peak");
  const rms = document.getElementById("meter-rms");
  const words = document.getElementById("meter-words");
  const take = document.getElementById("take-line");
  const room = document.getElementById("booth-room");
  if (room && bv?.room?.words) room.textContent = bv.room.words;
  if (!l || !peak || !rms || !words) return;
  peak.style.width = `${(meterFraction(l.peak_db) * 100).toFixed(1)}%`;
  rms.style.width = `${(meterFraction(l.rms_db) * 100).toFixed(1)}%`;
  const meter = peak.parentElement!;
  meter.classList.toggle("meter--hot", l.peak_db > -3);
  meter.classList.toggle("meter--clip", l.clipped > 0);
  words.textContent = levelWords(l);
  if (take) take.textContent = recording() ? `Recorded ${clock(l.recorded_seconds)}. ${headroomWords(l.take_peak_db)}${l.overrun_frames > 0 ? ` ${l.overrun_frames.toLocaleString("en-US")} frame(s) lost because the computer fell behind; the place is marked.` : ""}` : "";
  drawTrail();
}

/** The take so far, the newest at the right: the last thirty seconds, a column per tenth of a second, mirrored about
 * a centre line on the meter's scale, with a mark every five seconds of the take. Its words say the same. */
function drawTrail(): void {
  const canvas = document.getElementById("booth-wave") as HTMLCanvasElement | null;
  const words = document.getElementById("booth-wave-words");
  const current = !!bv?.take && trail.take === bv.take.id;
  const said = trailWords(current ? trail : newTrail());
  if (words && words.textContent !== said) words.textContent = said;
  if (!canvas || !current) return;
  const ratio = window.devicePixelRatio || 1;
  const w = Math.max(100, Math.floor((canvas.parentElement?.clientWidth ?? 600) * ratio));
  const h = Math.floor(72 * ratio);
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  const g = canvas.getContext("2d");
  if (!g) return;
  const count = TRAIL_SECONDS * TRAIL_RATE;
  const step = w / count;
  const mid = h / 2;
  g.fillStyle = "#ffffff";
  g.fillRect(0, 0, w, h);
  const line = Math.max(1, Math.round(ratio));
  const cols = trailColumns(trail, count);
  const first = trail.peaks.length - cols.length; // the take's column at the left of what is drawn
  const left = w - cols.length * step; // a take shorter than the window starts part way across
  g.fillStyle = TRAIL_LINE;
  g.fillRect(0, Math.floor(mid), w, line);
  for (let i = 0; i < cols.length; i++) {
    if ((first + i) % (5 * TRAIL_RATE) === 0) g.fillRect(Math.floor(left + i * step), 0, line, Math.round(6 * ratio));
  }
  g.fillStyle = TRAIL_WAVE;
  const barWidth = Math.max(1, step > 3 ? step - 1 : step);
  for (let i = 0; i < cols.length; i++) {
    const half = Math.max(cols[i]! * (mid - 2 * ratio), ratio / 2);
    g.fillRect(left + i * step, mid - half, barWidth, half * 2);
  }
}

// ---- Actions (4.07) ----------------------------------------------------------------------------------------------

async function run(a: Action): Promise<void> {
  const pos = hooks.position();
  if (!pos) return;
  const l = bv?.levels;
  switch (a) {
    case "record":
      if (recording()) return say("A take is already being recorded.");
      return record("reading");
    case "pause":
      if (!recording()) return say("No take is being recorded.");
      if (l?.state === "paused") await act("booth_resume", {}, "Carrying on.");
      else await act("booth_pause", {}, "Paused. Nothing is recorded until you carry on.");
      return;
    case "stop":
      // A punch-in or pickup started in the editor is finished there.
      if (editorWantsStop()) return editorStop();
      if (!recording()) return say("No take is being recorded.");
      if (await act("booth_stop", {}, "Stopped. The take is saved in the project.")) pacingStop();
      return;
    case "scroll":
      pacingToggle();
      return;
    case "mark":
      if (!recording()) return say("Marks are made while recording.");
      await act("booth_mark", {}, `Issue marked at ${clock(l?.recorded_seconds ?? 0)}.`);
      return;
    case "anchor":
      if (!recording()) return say("Passages are marked while recording.");
      if (!pos.block) return say("Put a passage in focus first.");
      await act("booth_anchor", { block: pos.block }, "Marked: this passage starts now.");
      return;
    case "next": {
      const block = hooks.next();
      if (!block) return say("That is the last passage of the section.");
      if (recording()) await act("booth_anchor", { block }, "Next passage, marked as starting now.");
      return;
    }
  }
}

async function record(kind: TakeKind): Promise<void> {
  const pos = hooks.position();
  if (!bv?.armed) return say("Open the input first (under Input, output and keys).");
  const m = hooks.project()?.manifest;
  if (kind === "reading" && m && !m.recording_revision) say("This revision is not locked. The take records against the text as it is now; lock the revision before recording the book.");
  const block = kind === "reading" ? (pos?.block ?? pos?.section.blocks[0] ?? null) : null;
  showSetup = false;
  await act("booth_record", { kind, section: kind === "reading" ? pos?.section.id : null, block }, kind === "room_tone" ? "Recording room tone. Stay still and quiet; stop after about a minute." : "Recording. The passage in focus is marked as the start.");
}

/** The booth's keys, from anywhere on the Book tab, except while typing. */
function onKey(e: KeyboardEvent): void {
  if (!open || !hooks.showing() || !hooks.project()) return;
  if (capturing) {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      capturing = null;
      say("Kept the key as it was.");
    } else {
      const next = assign(keys, capturing, e.key);
      if (typeof next === "string") return say(next);
      keys = next;
      localStorage.setItem("narrate-keys", JSON.stringify(keys));
      say(`${ACTION_WORDS[capturing]}: ${keyLabel(keys[capturing])}.`);
      capturing = null;
    }
    hooks.render();
    return;
  }
  // The editor's waveform has keys of its own.
  if (e.ctrlKey || e.altKey || e.metaKey || isTyping(e.target as HTMLElement) || (e.target as HTMLElement).closest?.("#wave")) return;
  const a = actionFor(keys, e.key);
  if (!a) return;
  e.preventDefault();
  e.stopPropagation();
  if (!e.repeat) void run(a);
}

// ---- Drawing -----------------------------------------------------------------------------------------------------

export function toggleButton(): HTMLElement {
  return button(open ? "Close the booth" : "Open the recording booth", () => void setOpen(!open), { class: open ? "button" : "button button--primary", "aria-expanded": String(open), "data-key": "booth-toggle" });
}

function keyed(a: Action, label: string, onClick: () => void, attrs: Record<string, string | boolean | undefined> = {}): HTMLButtonElement {
  const k = keys[a];
  return button(k ? `${label} (${keyLabel(k)})` : label, onClick, { ...attrs, "aria-keyshortcuts": k ? (k === " " ? "Space" : keyLabel(k).replace(/ /g, "")) : undefined, "data-key": `booth-${a}` });
}

/** The booth, above the section's text: the live part (state, meter, actions) stays at the top while the text
 * scrolls; the setup follows it and folds away once the input is open. */
export function boothBar(p: ProjectView): HTMLElement[] {
  if (!open) return [];
  const l = bv?.levels;
  const rec = recording();
  const paused = l?.state === "paused";
  const take = bv?.take ? p.manifest.takes.find((t) => t.id === bv!.take!.id) : undefined;
  const meter = el("div", { class: "meter", "aria-hidden": "true" }, el("div", { class: "meter-rms", id: "meter-rms" }), el("div", { class: "meter-peak", id: "meter-peak" }));
  const box = el(
    "section",
    // Pinned under the navy bar while the text scrolls; with the editor or proofing open it scrolls with the page, so it
    // never covers the editor's waveform, except while the booth itself records (the narrator is reading).
    { class: `booth booth-live${rec ? (paused ? " booth--paused" : " booth--recording") : ""}${rec && !editorWantsStop() ? " booth--pinned" : ""}`, "aria-labelledby": "booth-heading" },
    el("h3", { id: "booth-heading" }, "Recording booth"),
    el("p", { id: "booth-state", class: "booth-state", "aria-live": "polite" }, stateWords(bv)),
    bv?.armed && meter,
    bv?.armed && el("p", { id: "meter-words", class: "meter-words" }, l ? levelWords(l) : ""),
    bv?.room?.words && el("p", { id: "booth-room", class: "callout callout--warning" }, bv.room.words),
    rec && el("div", { class: "booth-wave", "aria-hidden": "true" }, el("canvas", { id: "booth-wave", class: "booth-wave-canvas" })),
    rec && el("p", { id: "booth-wave-words", class: "booth-wave-words", "aria-live": "polite" }, ""),
    rec && el("p", { id: "take-line", class: "muted" }, ""),
    take && el("p", { class: "muted" }, `${take.anchors.length} passage(s) marked in this take${take.marks.some((m) => m.kind === "issue") ? `, ${take.marks.filter((m) => m.kind === "issue").length} issue(s)` : ""}.`),
    bv?.armed &&
      el(
        "div",
        { class: "actions booth-actions" },
        !rec && keyed("record", "Record this section", () => void run("record"), { class: "button button--record" }),
        rec && keyed("pause", paused ? "Carry on" : "Pause", () => void run("pause"), { class: "button button--primary" }),
        rec && keyed("stop", "Stop", () => void run("stop")),
        rec && keyed("mark", "Mark an issue", () => void run("mark")),
        rec && keyed("anchor", "Passage in focus starts now", () => void run("anchor")),
        rec && keyed("next", "Next passage", () => void run("next")),
        !rec && button("Record room tone", () => void record("room_tone"), { "data-key": "booth-room-tone" }),
      ),
    bv?.armed && paceControls(keys.scroll ? keyLabel(keys.scroll) : undefined),
    bv?.armed &&
      el(
        "p",
        {},
        button(l?.monitoring ? "Stop hearing the input" : "Hear the input in headphones", () => void call<BoothView>("booth_monitor", { on: !l?.monitoring }).then((v) => {
          if (!v) return;
          setBooth(v);
          hooks.render();
          say(v.levels?.monitoring ? "The input is in the headphones. It is never part of the take." : "The input is no longer in the headphones.");
        }), { class: "button button--small", "aria-pressed": String(!!l?.monitoring), disabled: !!bv.monitorProblem, "data-key": "booth-monitor" }),
        " ",
        el("span", { class: "muted" }, bv.monitorProblem ?? (l?.monitoring ? "The program sends the input to the headphones, with a delay; your interface's own headphone output has none." : "Off. Listening back and monitoring go to the output only; neither is ever recorded.")),
      ),
  );
  window.setTimeout(() => {
    // Passages brought into view by the keys stop below the pinned booth, however tall it is now.
    if (box.isConnected) document.documentElement.style.setProperty("--nr-booth-height", `${box.offsetHeight}px`);
    drawMeter();
  }, 0);
  return [box, setup(p)];
}

function setup(p: ProjectView): HTMLElement {
  const s: BoothSettings = bv?.settings ?? devices?.settings ?? { input: null, channel: 0, bits: 24, output: null };
  const inputs = devices?.inputs ?? [];
  const chosen = inputs.find((d) => d.name === s.input) ?? inputs.find((d) => d.isDefault);
  const input = el("select", { id: "booth-input", disabled: recording() }, el("option", { value: "", selected: !s.input }, `The ${PLATFORM.system} default${inputs.find((d) => d.isDefault) ? ` (${inputs.find((d) => d.isDefault)!.name})` : ""}`), ...inputs.map((d) => el("option", { value: d.name, selected: d.name === s.input }, d.problem ? `${d.name} (cannot be used: ${d.problem})` : `${d.name}: ${d.rate.toLocaleString("en-US")} Hz, ${d.channels} channel(s)`)));
  const channel = el("select", { id: "booth-channel", disabled: recording() }, ...Array.from({ length: Math.max(1, chosen?.channels ?? 1) }, (_, i) => el("option", { value: String(i), selected: i === s.channel }, `Channel ${i + 1}${i === 0 ? " (left, or the only one)" : i === 1 ? " (right)" : ""}`)));
  const bits = el("select", { id: "booth-bits", disabled: recording() }, el("option", { value: "24", selected: s.bits === 24 }, "24-bit (recommended)"), el("option", { value: "16", selected: s.bits === 16 }, "16-bit"));
  const outputs = devices?.outputs ?? [];
  const output = el("select", { id: "booth-output" }, el("option", { value: "", selected: !s.output }, `The ${PLATFORM.system} default`), ...outputs.map((d) => el("option", { value: d.name, selected: d.name === s.output }, d.name)));
  input.addEventListener("change", () => {
    const d = inputs.find((x) => x.name === input.value) ?? inputs.find((x) => x.isDefault);
    channel.replaceChildren(...Array.from({ length: Math.max(1, d?.channels ?? 1) }, (_, i) => el("option", { value: String(i) }, `Channel ${i + 1}`)));
  });
  const settings = (): BoothSettings => ({ input: input.value || null, channel: Number(channel.value), bits: Number(bits.value), output: output.value || null });
  const projectRate = p.manifest.timebase?.sample_rate ?? 44100;
  const details = el(
    "details",
    { class: "booth booth-setup", open: showSetup || !bv?.armed },
    el("summary", { "data-key": "booth-setup" }, "Input, output and keys"),
    el("p", { class: "muted" }, `One channel is recorded as mono, as ACX asks. The project's rate is ${projectRate.toLocaleString("en-US")} Hz.`),
    el("div", { class: "field" }, el("label", { for: "booth-input" }, "Microphone or interface"), input),
    el("div", { class: "field" }, el("label", { for: "booth-channel" }, "Channel the microphone is on"), channel),
    el("div", { class: "field" }, el("label", { for: "booth-bits" }, "Bits per sample in the take"), bits),
    el("div", { class: "field" }, el("label", { for: "booth-output" }, "Headphones or speakers (listening back and monitoring)"), output),
    el(
      "div",
      { class: "actions" },
      button(bv?.armed ? "Use these" : "Open the input", () => void choose(settings()), { class: "button button--primary", disabled: recording(), "data-key": "booth-use" }),
      bv?.armed && button("Close the input", () => void call<BoothView>("booth_disarm").then((v) => {
        setBooth(v);
        schedule();
        hooks.render();
        say("Closed the input.");
      }), { disabled: recording(), "data-key": "booth-close-input" }),
      button("Look again for devices", () => void call<Devices>("booth_devices").then((d) => {
        if (!d) return;
        devices = d;
        showSetup = true;
        hooks.render();
        say(`Found ${d.inputs.length} input(s) and ${d.outputs.length} output(s).`);
      }), { "data-key": "booth-rescan" }),
    ),
    bv?.armed && el("ul", { class: "format-words" }, ...formatWords(bv.armed, s.bits, projectRate).map((w) => el("li", {}, w))),
    keysTable(),
  );
  details.addEventListener("toggle", () => (showSetup = details.open));
  return details;
}

async function choose(s: BoothSettings): Promise<void> {
  const v = await call<BoothView>("booth_choose", { settings: s });
  if (!v) return;
  setBooth(v);
  if (!v.armed) {
    const armed = await call<BoothView>("booth_arm");
    if (!armed) return hooks.render();
    setBooth(armed);
  }
  showSetup = false;
  schedule();
  hooks.render();
  say(`Listening to ${bv?.armed?.name}. Nothing is recorded until you press Record.`);
}

function keysTable(): HTMLElement {
  return el(
    "div",
    { class: "keys" },
    el("h4", {}, "Keys and pedals"),
    el("p", { class: "muted" }, "These work anywhere on the Book tab while the booth is open, except while you type in a field or a note. A pedal that sends a key can be given any action: press Change, then the pedal."),
    el(
      "table",
      { class: "files" },
      el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Action"), el("th", { scope: "col" }, "Key"), el("th", { scope: "col" }, el("span", { class: "visually-hidden" }, "Change")))),
      el(
        "tbody",
        {},
        ...ACTIONS.map((a) =>
          el(
            "tr",
            {},
            el("td", {}, ACTION_WORDS[a]),
            el("td", {}, capturing === a ? "Press the new key or pedal (Escape keeps the old one)" : keys[a] ? keyLabel(keys[a]) : "None"),
            el("td", {}, button(capturing === a ? "Waiting..." : "Change", () => {
              capturing = a;
              hooks.render();
              say(`Press the key or pedal for: ${ACTION_WORDS[a]}. Escape keeps the old one.`);
            }, { class: "button button--small", "aria-label": `Change the key for: ${ACTION_WORDS[a]}`, "data-key": `key-${a}` })),
          ),
        ),
      ),
    ),
    button("Back to the usual keys", () => {
      keys = readKeys(null);
      localStorage.removeItem("narrate-keys");
      hooks.render();
      say("The keys are back to R, P, S, M, A and N.");
    }, { class: "button button--small" }),
  );
}

// ---- Takes, listening back and the way between text and audio ---------------------------------------------------

function measure(t: Take): void {
  if (infos.has(t.id) || bv?.take?.id === t.id) return;
  infos.set(t.id, "Measuring...");
  void invoke<TakeInfo>("booth_take_info", { take: t.id })
    .then((i) => infos.set(t.id, i))
    .catch((e) => infos.set(t.id, `Could not be measured: ${e}`))
    .finally(() => hooks.render());
}

function infoWords(t: Take): string {
  const i = infos.get(t.id);
  if (!i) return "";
  if (typeof i === "string") return i;
  const level = t.kind === "room_tone" ? `Room tone level ${db(i.rmsDb, "dB RMS")}, measured on this take (ACX asks for a noise floor of −60 dB RMS or lower).` : `Level ${db(i.rmsDb, "dB RMS")}.`;
  return `${headroomWords(i.peakDb)} ${level}${i.clipped ? ` ${i.clipped.toLocaleString("en-US")} sample(s) at full scale.` : ""}${i.issues.length ? " The file needed recovery." : ""}`;
}

function play(t: Take, from: number): void {
  void call("booth_play_take", { take: t.id, from });
  playback = { take: t.id, position: from, playing: true };
}

function listenControls(t: Take, label: string): Child[] {
  const seconds = t.frames / Math.max(1, t.sample_rate);
  const here = playback?.take === t.id ? playback : null;
  const slider = el("input", { type: "range", min: "0", max: String(Math.max(0.1, seconds).toFixed(1)), step: "0.1", value: String((here?.position ?? 0).toFixed(1)), "aria-label": `Where to listen from in ${label}`, "aria-valuetext": clock(here?.position ?? 0), "data-key": `seek-${t.id}` });
  slider.addEventListener("change", () => play(t, Number(slider.value)));
  return [
    here?.playing
      ? button("Pause", () => {
          void call("stop_playback");
          if (playback) playback.playing = false;
        }, { class: "button button--small", "aria-label": `Pause ${label}`, "data-key": `pause-${t.id}` })
      : button(here && here.position > 0 ? `Carry on from ${clock(here.position)}` : "Listen", () => play(t, here?.position ?? 0), { class: "button button--small", "aria-label": here && here.position > 0 ? `Carry on listening to ${label} from ${clock(here.position)}` : `Listen to ${label}`, "data-key": `listen-${t.id}` }),
    here && button("Stop", () => {
      void call("stop_playback");
      playback = null;
      hooks.render();
    }, { class: "button button--small", "aria-label": `Stop listening to ${label}` }),
    el("label", { class: "inline-label" }, "From ", slider),
    el("span", { class: "muted", id: `pos-${t.id}` }, here ? `${here.playing ? "Playing" : "Paused"} at ${clock(here.position)} of ${clock(seconds)}` : `${clock(seconds)} long`),
  ];
}

/** The section's takes and the book's room tone, after the text. */
export function takesPanel(p: ProjectView, s: Section): HTMLElement | null {
  const m = p.manifest;
  const takes = takesOf(m, s.id);
  const tones = roomToneTakes(m);
  if (!open && takes.length === 0) return null;
  takes.forEach(measure);
  if (open) tones.forEach(measure);
  return el(
    "section",
    { class: "takes", "aria-labelledby": "takes-heading" },
    el("h3", { id: "takes-heading" }, `Takes of this section (${takes.length})`),
    takes.length === 0 && el("p", { class: "muted" }, "None yet. Open the booth and press Record: the passage in focus is marked as the start."),
    el("ol", { class: "take-list" }, ...takes.map((t, i) => takeItem(m, t, i + 1))),
    open && el("h3", {}, `Room tone (${tones.length})`),
    open && tones.length === 0 && el("p", { class: "muted" }, "Record about a minute of the room, silent, with the microphone, gain and position you read with. Record it again whenever the setup changes, so pickups can be matched."),
    open && el("ol", { class: "take-list" }, ...tones.map((t, i) => roomToneItem(t, i + 1))),
  );
}

function takeItem(m: Manifest, t: Take, n: number): HTMLElement {
  const label = `take ${n}`;
  const rate = t.sample_rate;
  const issues = t.marks.filter((x) => x.kind !== "pause");
  return el(
    "li",
    { class: `take${t.discarded ? " take--aside" : ""}` },
    el("p", {}, el("strong", {}, takeWords(t, n)), " ", el("span", { class: "muted" }, `${t.device.name}, ${t.sample_rate.toLocaleString("en-US")} Hz, ${t.bits}-bit. ${t.anchors.length} passage(s) marked.`)),
    infos.has(t.id) && el("p", { class: "muted" }, infoWords(t)),
    el("div", { class: "actions" }, ...listenControls(t, label)),
    issues.length > 0 &&
      el(
        "ul",
        { class: "mark-list" },
        ...issues.map((mk) => {
          const block = passageAt(t, mk.frame);
          return el("li", {}, markWords(mk, rate), " ", block && button("Go to the passage and listen", () => {
            if (t.section) hooks.goToPassage(t.section, block);
            play(t, Math.max(0, mk.frame / rate - 2));
          }, { class: "button button--small", "aria-label": `Go to the passage and listen: ${markWords(mk, rate)}` }), mk.kind === "issue" && button("Remove", () => void apply({ op: "remove_mark", take: t.id, index: t.marks.indexOf(mk) }, "Removed the mark."), { class: "button button--small", "aria-label": `Remove the mark: ${markWords(mk, rate)}` }));
        }),
      ),
    t.checkpoint && el("p", { class: "callout" }, `Checkpoint excerpt: ${REVIEW_WORDS[t.checkpoint.review]}.${t.checkpoint.notes ? ` ${t.checkpoint.notes}` : ""}`),
    checkpointFor === t.id && checkpointForm(t),
    el(
      "div",
      { class: "actions" },
      button(t.checkpoint ? "Change the checkpoint review..." : "Use as the checkpoint excerpt...", () => {
        checkpointFor = t.id;
        hooks.render();
      }, { class: "button button--small", "aria-label": `${t.checkpoint ? "Change the checkpoint review of" : "Use as the checkpoint excerpt:"} ${label}`, "data-key": `cp-${t.id}` }),
      button("Check its file", () => void call("booth_check_take", { take: t.id }).then(() => say("Added the take to Check files.")), { class: "button button--small", "aria-label": `Check the file of ${label} in Check files` }),
      button(t.discarded ? "Keep it" : "Set it aside", () => void apply({ op: "set_discarded", take: t.id, discarded: !t.discarded }, t.discarded ? "Kept the take." : "Set the take aside. Its file is kept."), { class: "button button--small", "aria-label": `${t.discarded ? "Keep" : "Set aside"} ${label}` }),
    ),
  );
  void m;
}

const REVIEW_WORDS: Record<Review, string> = { pending: "not reviewed yet", approved: "approved", needs_work: "needs work" };

function checkpointForm(t: Take): HTMLElement {
  const cp: Checkpoint = t.checkpoint ?? { review: "pending", notes: "" };
  const review = el("select", { id: "cp-review" }, ...(Object.keys(REVIEW_WORDS) as Review[]).map((r) => el("option", { value: r, selected: cp.review === r }, REVIEW_WORDS[r])));
  const notes = el("textarea", { id: "cp-notes", rows: "3" }, cp.notes);
  return el(
    "div",
    { class: "checkpoint-form" },
    el("h4", {}, "The checkpoint excerpt"),
    el("p", { class: "muted" }, "A representative stretch, checked before recording the whole book: the setup, the level, the sound. It is kept apart from the retail sample. For now its file is inspected with Check files; the full delivery check comes later."),
    el("div", { class: "field" }, el("label", { for: "cp-review" }, "Review"), review),
    el("div", { class: "field" }, el("label", { for: "cp-notes" }, "Notes on the setup and what to change"), notes),
    el(
      "div",
      { class: "actions" },
      button("Save the review", () => void apply({ op: "set_checkpoint", take: t.id, checkpoint: { review: review.value, notes: notes.value.trim() } }, "Saved the checkpoint review.").then((ok) => {
        if (ok) {
          checkpointFor = null;
          hooks.render();
        }
      }), { class: "button button--primary", "data-key": `cp-save-${t.id}` }),
      t.checkpoint && button("Not the checkpoint", () => void apply({ op: "set_checkpoint", take: t.id, checkpoint: null }, "This take is no longer the checkpoint excerpt.").then(() => (checkpointFor = null))),
      button("Cancel", () => {
        checkpointFor = null;
        hooks.render();
      }),
    ),
  );
}

function roomToneItem(t: Take, n: number): HTMLElement {
  const setup: RoomToneSetup = t.room_tone ?? { microphone: "", gain: "", position: "", approved: false };
  const id = (k: string) => `rt-${k}-${t.id}`;
  const box = el(
    "li",
    { class: `take${t.discarded ? " take--aside" : ""}` },
    el("p", {}, el("strong", {}, takeWords(t, n)), " ", el("span", { class: `badge ${setup.approved ? "badge--pass" : "badge--review_required"}` }, setup.approved ? "Approved" : "Not approved yet")),
    infos.has(t.id) && el("p", { class: "muted" }, infoWords(t)),
    el("div", { class: "actions" }, ...listenControls(t, `room tone ${n}`)),
    el("div", { class: "field" }, el("label", { for: id("mic") }, "Microphone"), el("input", { type: "text", id: id("mic"), value: setup.microphone })),
    el("div", { class: "field" }, el("label", { for: id("gain") }, "Gain (as set on the interface)"), el("input", { type: "text", id: id("gain"), value: setup.gain })),
    el("div", { class: "field" }, el("label", { for: id("pos") }, "Microphone position and distance"), el("input", { type: "text", id: id("pos"), value: setup.position })),
    el("div", { class: "field field--check" }, el("input", { type: "checkbox", id: id("ok"), checked: setup.approved }), el("label", { for: id("ok") }, "I listened to it: it is clean room tone to use")),
  );
  box.append(
    el(
      "div",
      { class: "actions" },
      button("Save the room tone's setup", () => {
        const v = (k: string) => (box.querySelector<HTMLInputElement>(`#${CSS.escape(id(k))}`)?.value ?? "").trim();
        const approved = box.querySelector<HTMLInputElement>(`#${CSS.escape(id("ok"))}`)?.checked ?? false;
        void apply({ op: "set_room_tone", take: t.id, setup: { microphone: v("mic"), gain: v("gain"), position: v("pos"), approved } }, approved ? "Saved and approved the room tone." : "Saved the room tone's setup.");
      }, { class: "button button--small button--primary", "aria-label": `Save the setup of room tone ${n}` }),
      button(t.discarded ? "Keep it" : "Set it aside", () => void apply({ op: "set_discarded", take: t.id, discarded: !t.discarded }), { class: "button button--small", "aria-label": `${t.discarded ? "Keep" : "Set aside"} room tone ${n}` }),
    ),
  );
  return box;
}

/** On a passage: listen to where it starts in its latest take (from the text to the audio). */
export function passageAudio(m: Manifest, block: string): HTMLElement | null {
  const found = audioFor(m, block);
  if (!found || recording()) return null;
  const { take, frame } = found;
  const n = takesOf(m, take.section ?? "").indexOf(take) + 1;
  return button(`Listen from here (take ${n}, ${frameClock(frame, take.sample_rate)})`, () => play(take, frame / take.sample_rate), { class: "button button--small" });
}

/** After a crash: the takes that were recovered when the project opened, with what to do about them. */
export function recoveredBanner(p: ProjectView): HTMLElement | null {
  const found = p.openReport?.recovered_takes ?? [];
  const takes = found.map((r) => ({ r, t: p.manifest.takes.find((t) => t.id === r.take) })).filter((x) => x.t && !x.t.discarded);
  if (takes.length === 0) return null;
  return el(
    "section",
    { class: "callout callout--warning", "aria-labelledby": "recovered-heading" },
    el("h2", { id: "recovered-heading" }, "Recovered after the program stopped"),
    el("ul", {}, ...takes.map(({ r, t }) => {
      const section = p.manifest.sections.find((s) => s.id === t!.section);
      return el(
        "li",
        {},
        r.failed
          ? `A take${section ? ` of ${section.spoken_heading}` : ""} could not be recovered: ${r.failed}`
          : `A ${t!.kind === "room_tone" ? "room tone take" : `take of ${section?.spoken_heading ?? "a section"}`} was being recorded: ${clock(r.seconds)} of it was recovered into a copy; the original file is kept as it was. The passages marked before it stopped are kept.`,
        " ",
        !r.failed && el("span", { class: "actions" }, ...listenControls(t!, "the recovered take"), button("Set it aside", () => void apply({ op: "set_discarded", take: t!.id, discarded: true }, "Set the recovered take aside. Its files are kept."), { class: "button button--small" })),
      );
    })),
  );
}

export async function initBooth(h: BookHooks): Promise<void> {
  hooks = h;
  document.addEventListener("keydown", onKey, true);
  await listen<{ playing: boolean; error: string | null; tag: string | null; position: number }>("playback", (e) => {
    const { tag, position, playing } = e.payload;
    if (!tag || tag.startsWith("edit")) return; // the editor's own listening
    if (!playing && playback?.take !== tag) return; // stopped with Stop: nothing to carry on from
    const wasPlaying = playback?.playing;
    playback = { take: tag, position, playing: playing || false };
    if (!playing && playback.position <= 0) playback = null;
    const pos = document.getElementById(`pos-${tag}`);
    if (pos && playing && wasPlaying) {
      pos.textContent = `Playing at ${clock(position)}`;
      const slider = document.querySelector<HTMLInputElement>(`[data-key="seek-${CSS.escape(tag)}"]`);
      if (slider && document.activeElement !== slider) {
        slider.value = position.toFixed(1);
        slider.setAttribute("aria-valuetext", clock(position));
      }
    } else hooks.render();
  });
  // Development builds: the drive scripts switch the booth to the test signal.
  await listen("booth-changed", async () => {
    setBooth(await call<BoothView>("booth_levels"));
    showSetup = false;
    schedule();
    hooks.render();
  });
  await listen("book-takes-changed", async () => {
    const v = await call<BookView>("book_view");
    if (v) hooks.setView(v);
  });
  if (open && hooks.project()) {
    devices = (await call<Devices>("booth_devices")) ?? null;
    setBooth(await call<BoothView>("booth_levels"));
    showSetup = !bv?.armed;
    schedule();
  }
}

/** The project closed: the Rust side has stopped any take; the booth forgets the input. */
export function projectClosed(): void {
  bv = null;
  playback = null;
  infos.clear();
  schedule();
}
