// Editing a section's audio on the Book tab (checklist phase 05): the waveform with a cursor and a selection, zoom
// and listening (5.02), the essential edits with ripple shown at all times and undo and redo (5.03), punch and roll
// with its cue (5.04), pickups with both joins auditioned before accepting (5.05), room tone at joins and ends
// (5.06), passages found in the edited audio (5.07) and issue marks to come back to (5.08).
//
// The waveform is one focusable element: its keys move the cursor and select, its words say where the cursor is and
// in which passage, and every edit is also a button. Edits are operations sent through `book_apply`, so each is in
// the project's journal before it takes effect.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookView, Breath, BreathScan, Click, ClickScan, Edit, MatchScan, PickupMatch, Plosive, PlosiveScan, EditView, MarkLink, Op, ProjectView, PunchDone, Section, Tried } from "./booktypes.ts";
import { frameClock } from "./boothview.ts";
import { button, el, say, type Child } from "./dom.ts";
import { commandHeld, KEYS } from "./keys.ts";
import { BREATH_LOWER_DB, BREATH_LOWER_MAX_DB, breathLowerAmount, breathLowered, breathsToLower, breathSummary, breathWords, bandAt, bleedWords, clickListenRange, clicksByLoudness, clickRepair, clicksToRepair, clickSummary, clickWords, CLICKS_SHOWN, matchListenRange, matchSummary, matchWords, sessionWords, plosiveSoftened, plosivesListed, plosiveSummary, plosivesToSoften, plosiveWords, follow, freqTicks, issueWords, joinNear, lengthChangeWords, linkSummary, moveFor, nearestPause, opening, parseSpectrogram, placeWords, REPAIR_KINDS, repairListenRange, repairRefusal, repairStillFits, rippleWords, seconds, segmentAt, shade, snapSelection, spectroWords, waveKeys, zoom, type Place, type RepairKind, type Spectro, type Window } from "./editview.ts";

export interface EditorHooks {
  setView(v: BookView): void;
  render(): void;
  /** Shows a passage in the text and puts it in focus. */
  goToPassage(section: string, block: string): void;
  project(): ProjectView | null;
  boothArmed(): boolean;
  boothRecording(): boolean;
  /** Runs a booth action (record, stop) so the booth and the book both show its result. */
  boothCommand(cmd: string, args: Record<string, unknown>): Promise<boolean>;
}

let hooks: EditorHooks;
let open = localStorage.getItem("narrate-editor") === "open";
let ev: EditView | null = null;
/** The section the edit was last read for. */
let evFor: string | null = null;
let stale = true;
let fetching = false;
let place: Place = { at: 0, sel: null };
let win: Window = { from: 0, to: 0 };
let playhead: number | null = null;
let playing = false;
/** A stretch picked up to be moved, until it is put at the cursor. */
let moving: [number, number] | null = null;
/** A pickup: the stretch it replaces, and the take once recorded, with the part of it to use. */
let pickup: { section: string; from: number; to: number; recording: boolean; take: string | null; start: number; len: number } | null = null;
let peaks: { key: string; data: [number, number][] } | null = null;
/** The spectrogram for the view (checklist 7b.02), and whether it is shown. */
let spectro: { key: string; s: Spectro; img?: ImageData } | null = null;
let showSpectro = localStorage.getItem("narrate-spectrogram") !== "off";
/** The takes there were when a pickup started, to tell its take from the others. */
let pickupKnown = new Set<string>();
/** The proof pickup being fixed (phase 06): its recording and placing are recorded against it. */
let fixFor: { id: string; words: string } | null = null;
/** A place to show once the section's edit has been read (when proof-listening sends a pickup here). */
let pendingPlace: { section: string; place: Place } | null = null;

const now = () => new Date().toISOString();
const me = () => localStorage.getItem("narrate-name") || "Narrator";

/** Opens the editor on a pickup's stretch, ready to record its fix as a pickup (checklist 6.04). */
export function fixPickup(f: { pickup: string; words: string; section: string; from: number; to: number }): void {
  open = true;
  localStorage.setItem("narrate-editor", "open");
  fixFor = { id: f.pickup, words: f.words };
  pickup = null;
  pendingPlace = { section: f.section, place: { at: f.from, sel: [f.from, f.to] } };
  stale = true;
  hooks.render();
  say(`Fixing pickup ${f.pickup}: the editor shows its stretch, selected. Move the ends to pauses if needed, then record a pickup of the selection.`);
}
let busy = false;

// Colours, each with its contrast on the waveform's white background, and on the selection (#dce8f7):
const WAVE = "#2f4a6d"; // 9.05:1, 7.29:1
const SELECTION = "#dce8f7";
const CURSOR = "#b44248"; // 5.51:1, 4.44:1
const JOIN = "#5a6980"; // 5.57:1, 4.49:1
const PASSAGE = "#1d7454"; // 5.71:1, 4.60:1
const ISSUE = "#8b5918"; // 5.93:1, 4.78:1
const PLAYHEAD = "#0d1b30"; // 17.26:1, 13.92:1
// On the spectrogram every line has white edges (the contrast above is against them), then black ones; the
// selection's edges and bars:
const SELECTION_EDGE = "#1f5fbf"; // 6.09:1 on white

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    say(e instanceof Error ? e.message : String(e));
    return undefined;
  }
}

export function editorOpen(): boolean {
  return open;
}

/** The book's view changed: the edit is read again before it is drawn. */
export function bookChanged(): void {
  stale = true;
}

function section(): Section | null {
  const p = hooks.project();
  const id = ev?.section;
  return p?.manifest.sections.find((s) => s.id === id) ?? null;
}

async function refresh(sectionId: string): Promise<void> {
  if (fetching) return;
  fetching = true;
  try {
    const v = await call<EditView | null>("edit_view", { section: sectionId });
    const changedSection = evFor !== sectionId;
    ev = v ?? null;
    evFor = sectionId;
    stale = false;
    if (ev) {
      if (changedSection || win.to === 0 || win.to > ev.length) win = { from: 0, to: ev.length };
      place = { at: Math.min(place.at, ev.length), sel: place.sel && place.sel[1] <= ev.length ? place.sel : null };
      if (changedSection) place = { at: 0, sel: null };
      if (pendingPlace?.section === sectionId) {
        const p = pendingPlace.place;
        place = { at: Math.min(p.at, ev.length), sel: p.sel ? [Math.min(p.sel[0], ev.length), Math.min(p.sel[1], ev.length)] : null };
        win = zoom({ from: 0, to: ev.length }, Math.min(1, (20 * ev.rate) / Math.max(1, ev.length)), place.at, ev);
        pendingPlace = null;
      }
    } else if (changedSection) {
      place = { at: 0, sel: null };
    }
  } finally {
    fetching = false;
  }
  hooks.render();
}

async function apply(op: Op, done?: string): Promise<boolean> {
  if (busy) return false;
  busy = true;
  try {
    const v = await call<BookView>("book_apply", { op });
    if (!v) return false;
    stale = true;
    hooks.setView(v);
    if (done) say(done);
    return true;
  } finally {
    busy = false;
  }
}

async function edit(e: Edit, done: (label: string) => string = (l) => `${l}. Undo takes it back.`): Promise<boolean> {
  if (!ev) return false;
  const tried = await call<Tried>("edit_preview", { section: ev.section, edit: e });
  if (!tried) return false;
  return apply({ op: "edit", section: ev.section, edit: e }, done(tried.label));
}

async function setOpen(on: boolean): Promise<void> {
  if (!on && ev?.punch) return say("Finish or cancel the punch-in first.");
  open = on;
  localStorage.setItem("narrate-editor", on ? "open" : "closed");
  stale = true;
  hooks.render();
  say(on ? "The audio editor is open, above the text." : "Closed the audio editor.");
}

export function editToggleButton(): HTMLElement {
  return button(open ? "Close the editor" : "Edit the audio", () => void setOpen(!open), { class: "button", "aria-expanded": String(open), "data-key": "editor-toggle" });
}

// ---- Listening -------------------------------------------------------------------------------------------------

async function play(from: number, to: number | null, e: Edit | null = null, words?: string, rebuild = false): Promise<void> {
  if (!ev) return;
  if (hooks.boothRecording()) return say("Stop the take before listening.");
  const ok = await call("edit_play", { section: ev.section, from, to, edit: e, rebuild });
  if (ok !== undefined && words) say(words);
}

async function togglePlay(): Promise<void> {
  if (!ev) return;
  if (playing) {
    await call("stop_playback");
    return say("Stopped.");
  }
  if (place.sel) await play(place.sel[0], place.sel[1], null, `Listening to the selection, ${seconds(place.sel[1] - place.sel[0], ev.rate)}.`);
  else await play(place.at, null, null, `Listening from ${frameClock(place.at, ev.rate)}.`);
}

// ---- The waveform ----------------------------------------------------------------------------------------------

function setPlace(p: Place, announce = false, moved = false): void {
  if (!ev) return;
  place = p;
  win = follow(win, p.at, ev);
  updatePlace();
  if (announce) say(placeWords(place, ev, texts()));
  if (moved && scrub) scrubAt(p.at);
}

/** Scrubbing: as the cursor moves, a fifth of a second from it is heard (at most every 150 ms). */
let scrub = localStorage.getItem("narrate-scrub") === "on";
let lastScrub = 0;
function scrubAt(at: number): void {
  if (!ev || hooks.boothRecording() || Date.now() - lastScrub < 150) return;
  lastScrub = Date.now();
  void invoke("edit_play", { section: ev.section, from: at, to: Math.min(ev.length, at + Math.round(ev.rate / 5)), edit: null }).catch(() => {});
}

function texts(): Map<string, string> {
  return new Map((hooks.project()?.blocks ?? []).map((b) => [b.id, b.text]));
}

/** Updates the waveform and the words under it without drawing the page again. */
function updatePlace(): void {
  if (!ev) return;
  const wave = document.getElementById("wave");
  const words = document.getElementById("wave-place");
  const text = placeWords(place, ev, texts());
  if (wave) {
    wave.setAttribute("aria-valuenow", String(place.at));
    wave.setAttribute("aria-valuetext", text);
  }
  if (words) words.textContent = text;
  // A repair tried on another selection no longer applies: its line and buttons go (the page is not drawn again,
  // so the focus stays in the waveform).
  if (repairTry && !repairNow()) document.getElementById("repair-tried")?.remove();
  void drawWave();
}

function peaksKey(columns: number): string {
  return `${ev?.section}:${ev?.revision}:${ev?.length}:${win.from}:${win.to}:${columns}`;
}

async function drawWave(): Promise<void> {
  const canvas = document.getElementById("wave-canvas") as HTMLCanvasElement | null;
  if (!canvas || !ev) return;
  const ratio = window.devicePixelRatio || 1;
  const columns = Math.max(100, Math.floor((canvas.parentElement?.clientWidth ?? 800) * ratio));
  const height = Math.floor(140 * ratio);
  if (canvas.width !== columns) canvas.width = columns;
  if (canvas.height !== height) canvas.height = height;
  const key = peaksKey(columns);
  if (peaks?.key !== key) {
    const data = await call<[number, number][]>("edit_peaks", { section: ev.section, from: win.from, to: win.to, columns });
    if (!data) return;
    peaks = { key, data };
  }
  paint(canvas, peaks.data);
  await drawSpectro(columns);
}

const SPECTRO_HEIGHT = 120;

async function drawSpectro(columns: number): Promise<void> {
  const canvas = document.getElementById("spectro-canvas") as HTMLCanvasElement | null;
  if (!canvas || !ev) return;
  const ratio = window.devicePixelRatio || 1;
  const height = Math.floor(SPECTRO_HEIGHT * ratio);
  if (canvas.width !== columns) canvas.width = columns;
  if (canvas.height !== height) canvas.height = height;
  const key = peaksKey(columns);
  if (spectro?.key !== key) {
    const buf = await call<ArrayBuffer>("edit_spectrogram", { section: ev.section, from: win.from, to: win.to, columns });
    if (!buf) return;
    spectro = { key, s: parseSpectrogram(buf) };
  }
  paintSpectro(canvas, spectro.s);
}

function shadeImage(g: CanvasRenderingContext2D, s: Spectro, w: number, h: number): ImageData {
  const img = g.createImageData(w, h);
  const rowBand = Array.from({ length: h }, (_, y) => bandAt(s.bands, y, h));
  const cols = Math.min(w, s.columns);
  const colours = new Map<number, [number, number, number]>();
  const colour = (v: number) => {
    let c = colours.get(v);
    if (!c) colours.set(v, (c = shade(v, s)));
    return c;
  };
  for (let x = 0; x < w; x++) {
    const c = Math.min(cols - 1, Math.floor((x * cols) / w));
    for (let y = 0; y < h; y++) {
      const [r, gg, b] = c < 0 ? [255, 255, 255] : colour(s.data[c * s.bands + rowBand[y]!]!);
      const i = (y * w + x) * 4;
      img.data[i] = r;
      img.data[i + 1] = gg;
      img.data[i + 2] = b;
      img.data[i + 3] = 255;
    }
  }
  return img;
}

/** The spectrogram, with the same selection, joins, cursor and playhead as the waveform. The selection is shown by
 * its edges and a bar along the top and bottom (a fill would hide the shades under it). Every line has a white edge
 * and a black edge outside that, so on any shade one of them shows: on white the black (21:1), on the middle blue
 * (#8fa9cf) the black (8.74:1), on navy the white (17.26:1). */
function paintSpectro(canvas: HTMLCanvasElement, s: Spectro): void {
  if (!ev) return;
  const g = canvas.getContext("2d");
  if (!g) return;
  const w = canvas.width;
  const h = canvas.height;
  // The shades are worked out once per spectrogram and size; the lines over them every time.
  if (spectro?.s === s && spectro.img?.width === w && spectro.img.height === h) {
    g.putImageData(spectro.img, 0, 0);
  } else {
    const img = shadeImage(g, s, w, h);
    if (spectro?.s === s) spectro.img = img;
    g.putImageData(img, 0, 0);
  }
  const x = (f: number) => ((f - win.from) / Math.max(1, win.to - win.from)) * w;
  const line = (at: number, colour: string, width: number, dash: number[] = []) => {
    g.setLineDash(dash);
    for (const [c, wd] of [["#000000", width + 4], ["#ffffff", width + 2], [colour, width]] as const) {
      g.strokeStyle = c;
      g.lineWidth = wd;
      g.beginPath();
      g.moveTo(at, 0);
      g.lineTo(at, h);
      g.stroke();
    }
    g.setLineDash([]);
  };
  for (const seg of ev.segments.slice(1)) if (seg.start >= win.from && seg.start <= win.to) line(x(seg.start) + 0.5, JOIN, 1, [4, 4]);
  if (place.sel) {
    const a = x(place.sel[0]);
    const b = x(place.sel[1]);
    g.fillStyle = "#000000";
    g.fillRect(a, 0, Math.max(1, b - a), 7);
    g.fillRect(a, h - 7, Math.max(1, b - a), 7);
    g.fillStyle = "#ffffff";
    g.fillRect(a, 0, Math.max(1, b - a), 6);
    g.fillRect(a, h - 6, Math.max(1, b - a), 6);
    g.fillStyle = SELECTION_EDGE;
    g.fillRect(a, 1, Math.max(1, b - a), 4);
    g.fillRect(a, h - 5, Math.max(1, b - a), 4);
    line(a, SELECTION_EDGE, 2);
    line(b, SELECTION_EDGE, 2);
  }
  if (ev.punch) line(x(ev.punch.at), CURSOR, 3);
  line(x(place.at), CURSOR, 2);
  if (playhead !== null && playhead >= win.from && playhead <= win.to) line(x(playhead), PLAYHEAD, 2);
  // Frequencies along the left edge, on white.
  const ratio = window.devicePixelRatio || 1;
  g.font = `${Math.round(11 * ratio)}px system-ui, sans-serif`;
  g.textBaseline = "middle";
  for (const t of freqTicks(s.edges, h, 15 * ratio)) {
    const tw = g.measureText(t.label).width;
    g.fillStyle = "#ffffff";
    g.fillRect(0, t.y - 7 * ratio, tw + 8 * ratio, 14 * ratio);
    g.fillStyle = PLAYHEAD;
    g.fillRect(0, t.y, 3 * ratio, 1);
    g.fillText(t.label, 4 * ratio, t.y);
  }
}

function paint(canvas: HTMLCanvasElement, data: [number, number][]): void {
  if (!ev) return;
  const g = canvas.getContext("2d");
  if (!g) return;
  const w = canvas.width;
  const h = canvas.height;
  const x = (f: number) => ((f - win.from) / Math.max(1, win.to - win.from)) * w;
  g.fillStyle = "#ffffff";
  g.fillRect(0, 0, w, h);
  if (place.sel) {
    g.fillStyle = SELECTION;
    g.fillRect(x(place.sel[0]), 0, Math.max(1, x(place.sel[1]) - x(place.sel[0])), h);
  }
  g.fillStyle = WAVE;
  const mid = h / 2;
  data.forEach(([lo, hi], i) => {
    const top = mid - hi * (mid - 2);
    const bottom = mid - lo * (mid - 2);
    g.fillRect(i, top, 1, Math.max(1, bottom - top));
  });
  // Joins, dashed.
  g.strokeStyle = JOIN;
  g.setLineDash([4, 4]);
  for (const s of ev.segments.slice(1)) {
    if (s.start < win.from || s.start > win.to) continue;
    g.beginPath();
    g.moveTo(x(s.start) + 0.5, 0);
    g.lineTo(x(s.start) + 0.5, h);
    g.stroke();
  }
  g.setLineDash([]);
  // Passages along the top, numbered; issues along the bottom.
  g.font = `${Math.round(11 * (window.devicePixelRatio || 1))}px system-ui, sans-serif`;
  ev.links.forEach((l, i) => {
    if (l.position === null || l.position < win.from || l.position > win.to) return;
    g.fillStyle = PASSAGE;
    g.fillRect(x(l.position), 0, 2, 14);
    g.fillText(String(i + 1), x(l.position) + 4, 12);
  });
  g.fillStyle = ISSUE;
  for (const m of ev.marks) {
    if (m.position === null || m.position < win.from || m.position > win.to) continue;
    const at = x(m.position);
    g.beginPath();
    g.moveTo(at, h - 12);
    g.lineTo(at - 6, h);
    g.lineTo(at + 6, h);
    g.fill();
  }
  if (ev.punch) {
    g.fillStyle = CURSOR;
    g.fillRect(x(ev.punch.at) - 1, 0, 3, h);
  }
  g.fillStyle = CURSOR;
  g.fillRect(x(place.at) - 1, 0, 2, h);
  if (playhead !== null && playhead >= win.from && playhead <= win.to) {
    g.fillStyle = PLAYHEAD;
    g.fillRect(x(playhead), 0, 2, h);
  }
}

function onWaveKey(e: KeyboardEvent): void {
  if (!ev) return;
  if ((e.ctrlKey || e.metaKey) && (e.key === "z" || e.key === "y")) return; // the panel handles undo and redo
  const moved = moveFor(e.key, commandHeld(e), e.shiftKey, place, ev, win);
  if (moved) {
    e.preventDefault();
    e.stopPropagation();
    setPlace(moved, false, true);
    return;
  }
  const act = (f: () => void) => {
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) f();
  };
  switch (e.key) {
    case " ":
      return act(() => void togglePlay());
    case "Delete":
    case "Backspace":
      return act(() => void deleteSelection());
    case "s":
    case "S":
      return act(() => void split());
    case "+":
    case "=":
      return act(() => zoomBy(0.5));
    case "-":
    case "_":
      return act(() => zoomBy(2));
    case "Escape":
      return act(() => setPlace({ at: place.at, sel: null }, true));
  }
}

function zoomBy(f: number): void {
  if (!ev) return;
  win = zoom(win, f, place.at, ev);
  updatePlace();
  say(`Showing ${frameClock(win.from, ev.rate)} to ${frameClock(win.to, ev.rate)}.`);
}

function onPanelKey(e: KeyboardEvent): void {
  if (!(e.ctrlKey || e.metaKey) || !ev) return;
  const target = e.target as HTMLElement;
  if (target.matches("input, textarea, select")) return;
  if (e.key === "z" && !e.shiftKey) {
    e.preventDefault();
    void undo();
  } else if (e.key === "y" || (e.key === "z" && e.shiftKey)) {
    e.preventDefault();
    void redo();
  }
}

function pointer(canvas: HTMLCanvasElement): void {
  let down: number | null = null;
  const frameAt = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    return Math.round(win.from + ((e.clientX - r.left) / Math.max(1, r.width)) * (win.to - win.from));
  };
  canvas.addEventListener("pointerdown", (e) => {
    if (!ev) return;
    down = Math.max(0, Math.min(ev.length, frameAt(e)));
    canvas.setPointerCapture(e.pointerId);
    document.getElementById("wave")?.focus();
    setPlace({ at: down, sel: null });
  });
  canvas.addEventListener("pointermove", (e) => {
    if (down === null || !ev) return;
    const at = Math.max(0, Math.min(ev.length, frameAt(e)));
    setPlace({ at, sel: at === down ? null : [Math.min(at, down), Math.max(at, down)] }, false, true);
  });
  canvas.addEventListener("pointerup", () => {
    down = null;
    if (ev) say(placeWords(place, ev, texts()));
  });
}

// ---- Edits -----------------------------------------------------------------------------------------------------

function needSelection(): [number, number] | null {
  if (!place.sel) say("Select some audio first: Shift with the arrow keys in the waveform, or drag across it.");
  return place.sel;
}

async function deleteSelection(): Promise<void> {
  const s = needSelection();
  if (!s || !ev) return;
  if (await edit({ edit: "delete", from: s[0], to: s[1] })) place = { at: s[0], sel: null };
}

async function split(): Promise<void> {
  if (!ev) return;
  await edit({ edit: "split", at: place.at }, (l) => `${l}. Nothing is heard differently; each piece can now be changed on its own.`);
}

async function undo(): Promise<void> {
  if (!ev?.undo) return say("There is nothing to undo.");
  const label = ev.undo;
  await apply({ op: "undo", section: ev.section }, `Undid: ${label}.`);
}

async function redo(): Promise<void> {
  if (!ev?.redo) return say("There is nothing to redo.");
  const label = ev.redo;
  await apply({ op: "redo", section: ev.section }, `Redid: ${label}.`);
}

function numberIn(id: string, fallback: number): number {
  const v = Number((document.getElementById(id) as HTMLInputElement | null)?.value);
  return Number.isFinite(v) ? v : fallback;
}

async function snapToPauses(): Promise<void> {
  if (!ev) return;
  const r = ev.rate;
  if (place.sel) {
    const pauses = await call<[number, number][]>("edit_pauses", { section: ev.section, from: Math.max(0, place.sel[0] - 3 * r), to: Math.min(ev.length, place.sel[1] + 3 * r) });
    if (!pauses) return;
    if (!pauses.length) return say("There is no pause near the selection's ends.");
    setPlace({ at: place.at, sel: snapSelection(place.sel, pauses) }, true);
  } else {
    const pauses = await call<[number, number][]>("edit_pauses", { section: ev.section, from: Math.max(0, place.at - 3 * r), to: Math.min(ev.length, place.at + 3 * r) });
    const at = pauses && nearestPause(pauses, place.at);
    if (at === null || at === undefined) return say("There is no pause within three seconds of the cursor.");
    setPlace({ at, sel: null }, true);
  }
}

async function roomToneFill(): Promise<void> {
  const s = needSelection();
  if (!s || !ev) return;
  if (!ev.roomTone) return say("There is no room tone at this chapter's rate. Record room tone in the booth first.");
  const gain = await call<number | null>("edit_room_tone_gain", { section: ev.section, at: Math.round((s[0] + s[1]) / 2), take: null });
  const g = gain ?? 0;
  await edit({ edit: "room_tone", from: s[0], to: s[1], take: null, gain_db: g }, (l) => `${l}, ${gain === null ? "at its own level (there is no pause nearby to match)" : `${g >= 0 ? "+" : "−"}${Math.abs(g).toFixed(1)} dB to match the pauses around it`}.`);
}

async function roomToneAt(where: "start" | "end" | "cursor"): Promise<void> {
  if (!ev) return;
  if (!ev.roomTone) return say("There is no room tone at this chapter's rate. Record room tone in the booth first.");
  const secs = numberIn("rt-seconds", 1);
  if (!(secs > 0 && secs <= 30)) return say("Say how many seconds of room tone to add, up to 30.");
  const at = where === "start" ? 0 : where === "end" ? ev.length : place.at;
  const gain = await call<number | null>("edit_room_tone_gain", { section: ev.section, at, take: null });
  await edit({ edit: "insert_room_tone", at, len: Math.round(secs * ev.rate), take: null, gain_db: gain ?? 0 });
}

// ---- Repairing a selection (7b.03) -----------------------------------------------------------------------------

let repairKind: RepairKind = "turn_down";
/** A repair being tried: which, over which selection of which revision of the edit, and the edit itself (null for a
 * rebuild, which is held in the program until it is kept). */
let repairTry: { kind: RepairKind; sel: [number, number]; revision: number; label: string; edit: Edit | null } | null = null;

function repairNow(): typeof repairTry {
  if (repairTry && ev && !repairStillFits(repairTry, place.sel, ev.revision)) repairTry = null;
  return repairTry;
}

async function repairTryIt(): Promise<void> {
  if (!ev) return;
  const refusal = repairRefusal(repairKind, place.sel, ev.rate, !!ev.roomTone);
  if (refusal) return say(refusal);
  const sel = place.sel!;
  let e: Edit | null = null;
  let label: string;
  if (repairKind === "rebuild") {
    const tried = await call<Tried>("edit_rebuild_try", { section: ev.section, from: sel[0], to: sel[1] });
    if (!tried) return;
    label = tried.label;
  } else {
    if (repairKind === "turn_down") {
      const by = numberIn("repair-db", 6);
      if (!(by > 0 && by <= 48)) return say("Say how many dB to turn it down by: more than 0, up to 48.");
      e = { edit: "turn_down", from: sel[0], to: sel[1], by_db: by };
    } else {
      const gain = await call<number | null>("edit_room_tone_gain", { section: ev.section, at: Math.round((sel[0] + sel[1]) / 2), take: null });
      e = { edit: "room_tone", from: sel[0], to: sel[1], take: null, gain_db: gain ?? 0 };
    }
    const tried = await call<Tried>("edit_preview", { section: ev.section, edit: e });
    if (!tried) return;
    label = tried.label;
  }
  repairTry = { kind: repairKind, sel, revision: ev.revision, label, edit: e };
  hooks.render();
  await repairHear(true, `Trying: ${label}. Listening with it, from two seconds before to two after. Then keep it or not.`);
}

async function repairHear(withIt: boolean, words?: string): Promise<void> {
  const t = repairNow();
  if (!t || !ev) return say("Try a repair on the selection first.");
  const [from, to] = repairListenRange(t.sel, ev.rate, ev.length);
  const said = words ?? (withIt ? "Listening with the repair, two seconds either side." : "Listening without the repair, as the chapter is now.");
  if (!withIt) return play(from, to, null, said);
  await play(from, to, t.edit, said, t.edit === null);
}

async function repairKeep(): Promise<void> {
  const t = repairNow();
  if (!t || !ev) return say("The chapter or the selection changed since the repair was tried; try it again.");
  if (t.edit) {
    if (await apply({ op: "edit", section: ev.section, edit: t.edit }, `Kept: ${t.label}. Undo takes it back.`)) repairTry = null;
    return;
  }
  if (busy) return;
  busy = true;
  try {
    const v = await call<BookView>("edit_rebuild_keep", { section: ev.section });
    if (!v) return;
    repairTry = null;
    stale = true;
    hooks.setView(v);
    say(`Kept: ${t.label}. Undo takes it back.`);
  } finally {
    busy = false;
  }
}

// ---- Mouth clicks (7b.04) ---------------------------------------------------------------------------------------

/** The last search for clicks: in which section, on which edit revision (kept up to date through the repairs made
 * from the list, so only another change makes it stale), and what it found. */
let clickScan: { section: string; revision: number; scan: ClickScan } | null = null;
let clickSearching = false;

function clicksNow(): typeof clickScan {
  return clickScan && ev && clickScan.section === ev.section && clickScan.revision === ev.revision ? clickScan : null;
}

/** The new revision of the section after an edit made from the list, so the list stays current. */
function revisionIn(v: BookView, section: string): number | null {
  return v.project?.manifest.timelines?.find((t) => t.section === section)?.revision ?? null;
}

async function clicksFind(): Promise<void> {
  if (!ev || clickSearching) return;
  const section = ev.section;
  clickSearching = true;
  say("Searching the chapter for mouth clicks…");
  hooks.render();
  try {
    const scan = await call<ClickScan>("edit_find_clicks", { section });
    if (!scan || !ev || ev.section !== section) return;
    clickScan = { section, revision: scan.revision, scan };
    say(clickSummary(scan, ev.segments));
  } finally {
    clickSearching = false;
    hooks.render();
    document.getElementById("clicks-find")?.focus();
  }
}

/** Repairs these clicks, each as its own edit; then the list follows the new revision. */
async function clicksRepair(list: Click[], done: string): Promise<void> {
  const c = clicksNow();
  if (!c || !ev || busy || list.length === 0) return;
  busy = true;
  try {
    const v = await call<BookView>("edit_repair_clicks", { section: c.section, spans: list.map((k) => [k.from, k.to]) });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    repairTry = null;
    stale = true;
    hooks.setView(v);
    say(done);
  } finally {
    busy = false;
  }
}

/** Takes one repaired click back, whenever it was repaired. */
async function clickTakeBack(k: Click, index: number): Promise<void> {
  const c = clicksNow();
  const seg = ev && clickRepair(k, ev.segments);
  if (!c || !ev || !seg || busy) return;
  busy = true;
  try {
    const v = await call<BookView>("book_apply", { op: { op: "edit", section: c.section, edit: { edit: "undo_rebuild", segment: seg.id } } });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    stale = true;
    hooks.setView(v);
    say(`Click ${index + 1} is back as it was; the other repairs stay.`);
  } finally {
    busy = false;
  }
}

/** Plays a second either side of a click: before (as it was) or after (repaired, or with a rebuild tried). */
async function clickHear(k: Click, index: number, after: boolean): Promise<void> {
  if (!ev) return;
  const [from, to] = clickListenRange(k, ev.rate, ev.length);
  const seg = clickRepair(k, ev.segments);
  const what = `click ${index + 1}, a second either side`;
  if (seg) {
    if (after) return play(from, to, null, `Listening after: ${what}, repaired.`);
    return play(from, to, { edit: "undo_rebuild", segment: seg.id }, `Listening before: ${what}, as it was.`);
  }
  if (!after) return play(from, to, null, `Listening before: ${what}, as it is.`);
  // The program holds one rebuild being tried at a time: a selection's tried repair gives way to this one.
  if (repairTry) {
    repairTry = null;
    document.getElementById("repair-tried")?.remove();
  }
  const tried = await call<Tried>("edit_rebuild_try", { section: ev.section, from: k.from, to: k.to });
  if (!tried) return;
  await play(from, to, null, `Listening after: ${what}, with a rebuild tried (not kept).`, true);
}

/** Selects a click and shows it closely in the waveform. */
function clickSelect(k: Click, index: number): void {
  if (!ev) return;
  place = { at: k.from, sel: [k.from, k.to] };
  const half = Math.round(ev.rate / 4);
  win = { from: Math.max(0, k.from - half), to: Math.min(ev.length, k.to + half) };
  hooks.render();
  document.getElementById("wave")?.focus();
  say(`Click ${index + 1} selected.`);
}

// ---- Plosives (7b.05) ------------------------------------------------------------------------------------------

/** The last search for plosives, kept up to date through the softenings made from the list, as for clicks. */
let plosiveScan: { section: string; revision: number; scan: PlosiveScan } | null = null;
let plosiveSearching = false;

function plosivesNow(): typeof plosiveScan {
  return plosiveScan && ev && plosiveScan.section === ev.section && plosiveScan.revision === ev.revision ? plosiveScan : null;
}

async function plosivesFind(): Promise<void> {
  if (!ev || plosiveSearching) return;
  const section = ev.section;
  plosiveSearching = true;
  say("Searching the chapter for plosives…");
  hooks.render();
  try {
    const scan = await call<PlosiveScan>("edit_find_plosives", { section });
    if (!scan || !ev || ev.section !== section) return;
    plosiveScan = { section, revision: scan.revision, scan };
    say(plosiveSummary(scan, ev.segments));
  } finally {
    plosiveSearching = false;
    hooks.render();
    document.getElementById("plosives-find")?.focus();
  }
}

/** Softens these plosives, each as its own edit; then the list follows the new revision. */
async function plosivesSoften(list: Plosive[], done: string): Promise<void> {
  const c = plosivesNow();
  if (!c || !ev || busy || list.length === 0) return;
  busy = true;
  try {
    const v = await call<BookView>("edit_soften_plosives", { section: c.section, spans: list.map((k) => [k.from, k.to]) });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    repairTry = null;
    stale = true;
    hooks.setView(v);
    say(done);
  } finally {
    busy = false;
  }
}

/** Takes one softening back, whenever it was made. */
async function plosiveTakeBack(k: Plosive, index: number): Promise<void> {
  const c = plosivesNow();
  const seg = ev && plosiveSoftened(k, ev.segments);
  if (!c || !ev || !seg || busy) return;
  busy = true;
  try {
    const v = await call<BookView>("book_apply", { op: { op: "edit", section: c.section, edit: { edit: "undo_rebuild", segment: seg.id } } });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    stale = true;
    hooks.setView(v);
    say(`Plosive ${index + 1} is back as it was; the other softenings stay.`);
  } finally {
    busy = false;
  }
}

/** Plays a second either side of a plosive: before (as it was) or after (softened, or with a softening tried). */
async function plosiveHear(k: Plosive, index: number, after: boolean): Promise<void> {
  if (!ev) return;
  const [from, to] = clickListenRange(k, ev.rate, ev.length);
  const seg = plosiveSoftened(k, ev.segments);
  const what = `plosive ${index + 1}, a second either side`;
  if (seg) {
    if (after) return play(from, to, null, `Listening after: ${what}, softened.`);
    return play(from, to, { edit: "undo_rebuild", segment: seg.id }, `Listening before: ${what}, as it was.`);
  }
  if (!after) return play(from, to, null, `Listening before: ${what}, as it is.`);
  if (repairTry) {
    repairTry = null;
    document.getElementById("repair-tried")?.remove();
  }
  const tried = await call<Tried>("edit_soften_try", { section: ev.section, from: k.from, to: k.to });
  if (!tried) return;
  await play(from, to, null, `Listening after: ${what}, with a softening tried (not kept).`, true);
}

/** Selects a plosive and shows it in the waveform. */
function plosiveSelect(k: Plosive, index: number): void {
  if (!ev) return;
  place = { at: k.from, sel: [k.from, k.to] };
  const half = Math.round(ev.rate / 2);
  win = { from: Math.max(0, k.from - half), to: Math.min(ev.length, k.to + half) };
  hooks.render();
  document.getElementById("wave")?.focus();
  say(`Plosive ${index + 1} selected.`);
}

// ---- Breaths (7b.06) -------------------------------------------------------------------------------------------

/** The last search for breaths, kept up to date through the lowerings made from the list, as for clicks. */
let breathScan: { section: string; revision: number; scan: BreathScan } | null = null;
let breathSearching = false;
/** How far to lower breaths, as last typed (a valid amount only). */
let breathDb = BREATH_LOWER_DB;

function breathsNow(): typeof breathScan {
  return breathScan && ev && breathScan.section === ev.section && breathScan.revision === ev.revision ? breathScan : null;
}

async function breathsFind(): Promise<void> {
  if (!ev || breathSearching) return;
  const section = ev.section;
  breathSearching = true;
  say("Searching the chapter for breaths…");
  hooks.render();
  try {
    const scan = await call<BreathScan>("edit_find_breaths", { section });
    if (!scan || !ev || ev.section !== section) return;
    breathScan = { section, revision: scan.revision, scan };
    say(breathSummary(scan, ev.segments));
  } finally {
    breathSearching = false;
    hooks.render();
    document.getElementById("breaths-find")?.focus();
  }
}

/** The amount typed, or null after saying why it cannot be used. */
function breathAmount(): number | null {
  const input = document.getElementById("breaths-db") as HTMLInputElement | null;
  const a = breathLowerAmount(input?.value ?? String(breathDb));
  if (typeof a === "string") {
    say(a);
    input?.focus();
    return null;
  }
  breathDb = a;
  return a;
}

/** Lowers these breaths by the amount typed, each as its own edit; then the list follows the new revision. */
async function breathsLower(list: Breath[], done: (db: number) => string): Promise<void> {
  const c = breathsNow();
  if (!c || !ev || busy || list.length === 0) return;
  const db = breathAmount();
  if (db === null) return;
  busy = true;
  try {
    const v = await call<BookView>("edit_lower_breaths", { section: c.section, spans: list.map((b) => [b.from, b.to]), byDb: db });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    repairTry = null;
    stale = true;
    hooks.setView(v);
    say(done(db));
  } finally {
    busy = false;
  }
}

/** Takes one breath's lowering back, whenever it was made. */
async function breathTakeBack(b: Breath, index: number): Promise<void> {
  const c = breathsNow();
  const seg = ev && breathLowered(b, ev.segments);
  if (!c || !ev || !seg || busy) return;
  busy = true;
  try {
    const v = await call<BookView>("book_apply", { op: { op: "edit", section: c.section, edit: { edit: "undo_rebuild", segment: seg.id } } });
    if (!v) return;
    const rev = revisionIn(v, c.section);
    if (rev !== null) c.revision = rev;
    stale = true;
    hooks.setView(v);
    say(`Breath ${index + 1} is back as it was; the other lowerings stay.`);
  } finally {
    busy = false;
  }
}

/** Plays a second either side of a breath: before (as it was) or after (lowered, or with the amount typed tried). */
async function breathHear(b: Breath, index: number, after: boolean): Promise<void> {
  if (!ev) return;
  const [from, to] = clickListenRange(b, ev.rate, ev.length);
  const seg = breathLowered(b, ev.segments);
  const what = `breath ${index + 1}, a second either side`;
  if (seg) {
    if (after) return play(from, to, null, `Listening after: ${what}, lowered by ${Math.round(seg.loweredDb ?? 0)} dB.`);
    return play(from, to, { edit: "undo_rebuild", segment: seg.id }, `Listening before: ${what}, as it was.`);
  }
  if (!after) return play(from, to, null, `Listening before: ${what}, as it is.`);
  const db = breathAmount();
  if (db === null) return;
  await play(from, to, { edit: "turn_down", from: b.from, to: b.to, by_db: db }, `Listening after: ${what}, lowered by ${db} dB (tried, not kept).`);
}

/** Selects a breath and shows it in the waveform. */
function breathSelect(b: Breath, index: number): void {
  if (!ev) return;
  place = { at: b.from, sel: [b.from, b.to] };
  const half = Math.round(ev.rate / 2);
  win = { from: Math.max(0, b.from - half), to: Math.min(ev.length, b.to + half) };
  hooks.render();
  document.getElementById("wave")?.focus();
  say(`Breath ${index + 1} selected.`);
}

// ---- Pickups matched to their session (7b.08) ------------------------------------------------------------------

/** The last comparison of sessions and pickups, for the revision it measured. */
let matchScan: { section: string; revision: number; scan: MatchScan } | null = null;
let matchSearching = false;

function matchNow(): typeof matchScan {
  return matchScan && ev && matchScan.section === ev.section && matchScan.revision === ev.revision ? matchScan : null;
}

async function matchFind(focus = true, then?: string): Promise<void> {
  if (!ev || matchSearching) return;
  const section = ev.section;
  matchSearching = true;
  say("Comparing the chapter's recording sessions and its pickups…");
  hooks.render();
  try {
    const scan = await call<MatchScan>("edit_pickup_matches", { section });
    if (!scan || !ev || ev.section !== section) return;
    matchScan = { section, revision: scan.revision, scan };
    say(then ?? matchSummary(scan));
  } finally {
    matchSearching = false;
    hooks.render();
    if (focus) document.getElementById("match-find")?.focus();
  }
}

/** Keeps a pickup's match (worked out again from the chapter as it is), as one edit; then compares again. */
async function matchKeep(pm: PickupMatch): Promise<void> {
  const c = matchNow();
  if (!c || !ev || busy) return;
  busy = true;
  try {
    const v = await call<BookView>("edit_match_pickup", { section: c.section, pickup: pm.pickup });
    if (!v) return;
    stale = true;
    hooks.setView(v);
  } finally {
    busy = false;
  }
  await matchFind(false, `Pickup ${pm.pickup} matched to the audio around it, as one edit. Listen at its joins; take it back from the list, or undo.`);
}

/** Takes a pickup's match back, whenever it was made. */
async function matchTakeBack(pm: PickupMatch): Promise<void> {
  const c = matchNow();
  if (!c || !ev || busy) return;
  busy = true;
  try {
    const v = await call<BookView>("book_apply", { op: { op: "edit", section: c.section, edit: { edit: "match", from: pm.from, to: pm.to, tone: null } } });
    if (!v) return;
    stale = true;
    hooks.setView(v);
  } finally {
    busy = false;
  }
  await matchFind(false, `Pickup ${pm.pickup} is back as it was recorded; the match is taken back.`);
}

/** Plays a pickup with a second either side: as recorded (before) or matched (after: kept, or tried and not kept). */
async function matchHear(pm: PickupMatch, after: boolean): Promise<void> {
  if (!ev) return;
  const [from, to] = matchListenRange(pm, ev.rate, ev.length);
  const what = `pickup ${pm.pickup}, a second either side`;
  if (pm.matched) {
    if (after) return play(from, to, null, `Listening after: ${what}, matched.`);
    return play(from, to, { edit: "match", from: pm.from, to: pm.to, tone: null }, `Listening before: ${what}, as recorded.`);
  }
  if (!after) return play(from, to, null, `Listening before: ${what}, as recorded.`);
  const s = pm.suggestion;
  if (!s || (s.gainDb === 0 && s.eq.length === 0)) return say("There is no match to try for this pickup.");
  await play(from, to, { edit: "match", from: pm.from, to: pm.to, tone: { pickup: pm.pickup, gain_db: s.gainDb, eq: s.eq } }, `Listening after: ${what}, matched (tried, not kept).`);
}

/** Pickups and sessions (7b.08): each session's room tone compared, each placed pickup's match heard and kept or
 * taken back. */
function matchGroup(v: EditView, disabled: boolean): HTMLElement {
  const c = matchNow();
  const outdated = !!matchScan && matchScan.section === v.section && !c;
  const small = "button button--small";
  return el(
    "fieldset",
    { class: "editor-group", disabled },
    el("legend", {}, "Pickups and sessions"),
    el("p", { class: "muted" }, "Compares the room tone of each recording session in the chapter, and the tone and level of each placed pickup with the audio around it. A match is a level change and a few bands of equalisation over the pickup, as one edit; the take is not changed. Listen to each before and after."),
    el("div", { class: "actions" }, button(matchSearching ? "Comparing…" : c ? "Compare again" : "Compare sessions and pickups", () => void matchFind(), { class: small, id: "match-find", "data-key": "match-find", disabled: matchSearching })),
    outdated && el("p", { id: "match-summary" }, "The chapter has changed since the comparison; compare again."),
    c && el("p", { id: "match-summary" }, matchSummary(c.scan)),
    c && c.scan.sessions.length > 1 && el("ul", { id: "sessions-list" }, ...c.scan.sessions.map((s) => el("li", { class: s.warning || s.unsure ? "needs-review" : undefined, "data-key": `session-${s.session}` }, sessionWords(s)))),
    c &&
      c.scan.pickups.length > 0 &&
      el(
        "ol",
        { class: "clicks-list", id: "matches-list" },
        ...c.scan.pickups.map((pm) => {
          const id = pm.pickup;
          const can = !!pm.suggestion && !(pm.suggestion.gainDb === 0 && pm.suggestion.eq.length === 0);
          return el(
            "li",
            { "data-key": `match-${id}` },
            el("span", {}, matchWords(pm, v.rate)),
            " ",
            button("Before", () => void matchHear(pm, false), { class: small, "aria-label": `Listen before, pickup ${id}`, "data-key": `match-${id}-before` }),
            (pm.matched || can) && button("After", () => void matchHear(pm, true), { class: small, "aria-label": `Listen after, pickup ${id}`, "data-key": `match-${id}-after` }),
            pm.matched
              ? button("Take the match back", () => void matchTakeBack(pm), { class: small, "aria-label": `Take back the match of pickup ${id}`, "data-key": `match-${id}-back` })
              : can && button("Match it", () => void matchKeep(pm), { class: small, "aria-label": `Match pickup ${id}`, "data-key": `match-${id}-keep` }),
          );
        }),
      ),
  );
}

// ---- Punch and roll (5.04) -------------------------------------------------------------------------------------

async function punchStart(): Promise<void> {
  if (!ev) return;
  if (!hooks.boothArmed()) return say("Open the input in the recording booth first: the punch-in records from it.");
  const preroll = numberIn("punch-preroll", 3);
  const ok = await call("edit_punch_start", { section: ev.section, at: place.at, prerollSeconds: preroll });
  if (ok === undefined) return;
  stale = true;
  hooks.render();
  say(`Punching in at ${frameClock(place.at, ev.rate)}. The ${preroll} second${preroll === 1 ? "" : "s"} before it play${preroll === 1 ? "s" : ""} in your headphones; read on from there, then press Stop.`);
}

async function punchFinish(): Promise<void> {
  const done = await call<PunchDone>("edit_punch_finish", { crossfadeMs: numberIn("punch-crossfade", 10) });
  if (!done) return;
  stale = true;
  hooks.setView(done.book);
  say(`${done.label}. ${bleedWords(done.bleed)}${done.overruns ? ` Audio was lost in ${done.overruns} place(s) while recording; they are marked.` : " No audio was lost while recording."} Undo brings back the earlier reading.`);
}

async function punchCancel(): Promise<void> {
  const v = await call<BookView>("edit_punch_cancel");
  if (!v) return;
  stale = true;
  hooks.setView(v);
  say("Cancelled the punch-in. The chapter is as it was; the new take is kept, set aside.");
}

/** The booth's Stop, while a punch-in or a pickup is being recorded, finishes it here. */
export function editorWantsStop(): boolean {
  return open && (!!ev?.punch || !!pickup?.recording);
}

export async function editorStop(): Promise<void> {
  if (ev?.punch) return punchFinish();
  if (pickup?.recording) return pickupStop();
}

// ---- Pickups (5.05) --------------------------------------------------------------------------------------------

async function pickupRecord(): Promise<void> {
  const s = needSelection();
  if (!s || !ev) return;
  if (!hooks.boothArmed()) return say("Open the input in the recording booth first: the pickup records from it.");
  const link = ev.links.filter((l) => l.position !== null && l.position <= s[0]).pop();
  const known = new Set(hooks.project()?.manifest.takes.map((t) => t.id));
  pickup = { section: ev.section, from: s[0], to: s[1], recording: true, take: null, start: 0, len: 0 };
  pickupKnown = known;
  if (!(await hooks.boothCommand("booth_record", { kind: "reading", section: ev.section, block: link?.block ?? null }))) {
    pickup = null;
    return hooks.render();
  }
  say(`Recording a pickup of ${frameClock(s[0], ev.rate)} to ${frameClock(s[1], ev.rate)}. Read the passage, with a little before and after, then press Stop.`);
}

async function pickupStop(): Promise<void> {
  if (!pickup) return;
  if (hooks.boothRecording() && !(await hooks.boothCommand("booth_stop", {}))) return;
  await pickupTaken();
}

/** The pickup's take is recorded: find it, and where its reading is. */
async function pickupTaken(): Promise<void> {
  if (!pickup?.recording || !ev) return;
  // The take this pickup recorded: new since it started, and finished.
  const take = hooks.project()?.manifest.takes.find((t) => !pickupKnown.has(t.id) && t.section === pickup!.section && t.kind === "reading");
  if (!take || take.status.state === "recording") return;
  if (take.frames === 0) {
    pickup = null;
    hooks.render();
    return say("The pickup recorded nothing, so there is nothing to put in.");
  }
  // Found once: the Stop button and the drawing that notices the booth has stopped can both arrive here.
  pickup = { ...pickup, recording: false, take: take.id };
  const bounds = await call<[number, number]>("edit_pickup_bounds", { take: take.id });
  pickup = { ...pickup, recording: false, take: take.id, start: bounds?.[0] ?? 0, len: bounds?.[1] ?? take.frames };
  if (fixFor) await apply({ op: "pickup_recorded", pickup: fixFor.id, take: take.id, by: me(), at: now() });
  hooks.render();
  say(`The pickup is recorded (take ${take.id}). Listen to both joins, then accept it or keep the old reading.`);
}

function pickupEdit(): Edit | null {
  if (!pickup?.take) return null;
  return { edit: "replace", from: pickup.from, to: pickup.to, take: pickup.take, start: pickup.start, len: pickup.len, crossfade: Math.round((numberIn("pickup-crossfade", 10) / 1000) * (ev?.rate ?? 48000)) };
}

async function pickupHear(which: 0 | 1 | "all"): Promise<void> {
  const e = pickupEdit();
  if (!e || !ev || !pickup) return;
  const r = ev.rate;
  const tried = await call<Tried>("edit_preview", { section: ev.section, edit: e });
  if (!tried) return;
  if (which === "all") return play(Math.max(0, tried.joins[0]! - 2 * r), Math.min(tried.length, tried.joins[1]! + 2 * r), e, "Listening to the pickup in place, from two seconds before it to two after.");
  const j = tried.joins[which]!;
  await play(Math.max(0, j - 2 * r), Math.min(tried.length, j + 2 * r), e, `Listening to the ${which === 0 ? "first" : "second"} join: two seconds either side.`);
}

function pickupNudge(end: "start" | "end", by: number): void {
  if (!pickup?.take || !ev) return;
  const t = hooks.project()?.manifest.takes.find((x) => x.id === pickup!.take);
  if (!t) return;
  const d = Math.round(by * ev.rate);
  let { start, len } = pickup;
  if (end === "start") {
    const s = Math.max(0, Math.min(start + len - 1, start + d));
    len += start - s;
    start = s;
  } else len = Math.max(1, Math.min(t.frames - start, len + d));
  pickup = { ...pickup, start, len };
  hooks.render();
  say(`The pickup now uses ${frameClock(start, ev.rate)} to ${frameClock(start + len, ev.rate)} of its take.`);
}

async function pickupAccept(): Promise<void> {
  const e = pickupEdit();
  if (!e || !ev) return;
  if (fixFor) {
    const id = fixFor.id;
    if (await apply({ op: "place_pickup", pickup: id, edit: e, by: me(), at: now() }, `Accepted, and pickup ${id} is marked placed. Listen to it in place, then verify it. Undo brings back the old reading.`)) {
      pickup = null;
      fixFor = null;
    }
    return;
  }
  if (await edit(e, (l) => `Accepted. ${l}. Undo brings back the old reading.`)) pickup = null;
}

// ---- Drawing ---------------------------------------------------------------------------------------------------

/** Repairing the selection (7b.03): try a repair, hear it with and without, then keep it or not. */
function repairGroup(v: EditView, disabled: boolean): HTMLElement {
  const t = repairNow();
  const r = v.rate;
  const kind = el("select", { id: "repair-kind", "data-key": "repair-kind" }, ...REPAIR_KINDS.map(([k, w]) => el("option", { value: k, selected: k === repairKind }, w))) as HTMLSelectElement;
  kind.addEventListener("change", () => {
    repairKind = kind.value as RepairKind;
    hooks.render();
    document.getElementById("repair-kind")?.focus();
  });
  return el(
    "fieldset",
    { class: "editor-group", disabled },
    el("legend", {}, "Repair the selection"),
    el("p", { class: "muted" }, "Each repair is an edit over the untouched take. Try it, listen to it with two seconds either side and without it, then keep it or not; undo takes back a kept one."),
    el(
      "div",
      { class: "actions" },
      el("label", { class: "inline-label", for: "repair-kind" }, "Repair ", kind),
      repairKind === "turn_down" && num("repair-db", "By (dB)", 6, { min: "0.5", max: "48", step: "0.5" }),
      button("Try it and listen", () => void repairTryIt(), { class: "button button--small", "data-key": "repair-try" }),
    ),
    t &&
      el(
        "div",
        { class: "actions", id: "repair-tried" },
        el("span", { id: "repair-state" }, `Trying: ${t.label}.`),
        button("Listen with the repair", () => void repairHear(true), { class: "button button--small", "data-key": "repair-with" }),
        button("Listen without it", () => void repairHear(false), { class: "button button--small", "data-key": "repair-without" }),
        button("Keep the repair", () => void repairKeep(), { class: "button button--small button--primary", "data-key": "repair-keep" }),
        button("Do not keep it", () => {
          repairTry = null;
          hooks.render();
          say("The repair was not kept; the chapter is as it was.");
        }, { class: "button button--small", "data-key": "repair-drop" }),
      ),
  );
}

/** Mouth clicks (7b.04): find them, hear each before and after, repair or take back each on its own. */
function clicksGroup(v: EditView, disabled: boolean): HTMLElement {
  const c = clicksNow();
  const r = v.rate;
  const outdated = !!clickScan && clickScan.section === v.section && !c;
  const toRepair = c ? clicksToRepair(c.scan, v.segments) : [];
  const small = "button button--small";
  return el(
    "fieldset",
    { class: "editor-group", disabled },
    el("legend", {}, "Mouth clicks"),
    el("p", { class: "muted" }, "Finds short clicks and lip smacks in this chapter. Each repair rebuilds only the click from the audio either side, as its own edit, so the consonants around it keep their edges and each repair can be heard before and after and taken back on its own."),
    el(
      "div",
      { class: "actions" },
      button(clickSearching ? "Searching…" : c ? "Find them again" : "Find mouth clicks", () => void clicksFind(), { class: small, id: "clicks-find", "data-key": "clicks-find", disabled: clickSearching }),
      toRepair.length > 0 &&
        button(`Repair the ${toRepair.length} marked clearly cleaner`, () => void clicksRepair(toRepair, `Repaired ${toRepair.length} ${toRepair.length === 1 ? "click" : "clicks"}, each as its own edit. Take any back from the list, or undo.`), { class: `${small} button--primary`, "data-key": "clicks-repair-clear" }),
    ),
    outdated && el("p", { id: "clicks-summary" }, "The chapter has changed since the search; find them again."),
    c && el("p", { id: "clicks-summary" }, clickSummary(c.scan, v.segments)),
    c &&
      c.scan.clicks.length > 0 &&
      el(
        "ol",
        { class: "clicks-list", id: "clicks-list" },
        ...clicksByLoudness(c.scan.clicks).slice(0, CLICKS_SHOWN).map((k, i) => {
          const seg = clickRepair(k, v.segments);
          const n = i + 1;
          return el(
            "li",
            { "data-key": `click-${n}` },
            el("span", {}, clickWords(k, i, r, !!seg)),
            " ",
            button("Select it", () => clickSelect(k, i), { class: small, "aria-label": `Select click ${n}` }),
            button("Before", () => void clickHear(k, i, false), { class: small, "aria-label": `Listen before, click ${n}`, "data-key": `click-${n}-before` }),
            button("After", () => void clickHear(k, i, true), { class: small, "aria-label": `Listen after, click ${n}`, "data-key": `click-${n}-after` }),
            seg
              ? button("Take it back", () => void clickTakeBack(k, i), { class: small, "aria-label": `Take back the repair of click ${n}`, "data-key": `click-${n}-back` })
              : button("Repair it", () => void clicksRepair([k], `Click ${n} repaired, as its own edit.`), { class: small, "aria-label": `Repair click ${n}`, "data-key": `click-${n}-repair` }),
          );
        }),
      ),
  );
}

/** Plosives (7b.05): find them, hear each before and after, soften or take back each on its own. */
function plosivesGroup(v: EditView, disabled: boolean): HTMLElement {
  const c = plosivesNow();
  const r = v.rate;
  const outdated = !!plosiveScan && plosiveScan.section === v.section && !c;
  const toSoften = c ? plosivesToSoften(c.scan, v.segments) : [];
  const small = "button button--small";
  return el(
    "fieldset",
    { class: "editor-group", disabled },
    el("legend", {}, "Plosives"),
    el("p", { class: "muted" }, "Finds the thump of breath a p or b can put on the microphone. Softening turns down only the low end of the thump, as its own edit: the consonant and the rest of the word stay as they were, and each softening can be heard before and after and taken back on its own."),
    el(
      "div",
      { class: "actions" },
      button(plosiveSearching ? "Searching…" : c ? "Find them again" : "Find plosives", () => void plosivesFind(), { class: small, id: "plosives-find", "data-key": "plosives-find", disabled: plosiveSearching }),
      toSoften.length > 0 &&
        button(toSoften.length === 1 ? "Soften it" : `Soften all ${toSoften.length}`, () => void plosivesSoften(toSoften, `Softened ${toSoften.length} ${toSoften.length === 1 ? "plosive" : "plosives"}, each as its own edit. Take any back from the list, or undo.`), { class: `${small} button--primary`, "data-key": "plosives-soften-all" }),
    ),
    outdated && el("p", { id: "plosives-summary" }, "The chapter has changed since the search; find them again."),
    c && el("p", { id: "plosives-summary" }, plosiveSummary(c.scan, v.segments)),
    c &&
      c.scan.plosives.length > 0 &&
      el(
        "ol",
        { class: "clicks-list", id: "plosives-list" },
        ...plosivesListed(c.scan.plosives).map((k, i) => {
          const seg = plosiveSoftened(k, v.segments);
          const n = i + 1;
          return el(
            "li",
            { "data-key": `plosive-${n}` },
            el("span", {}, plosiveWords(k, i, r, !!seg)),
            " ",
            button("Select it", () => plosiveSelect(k, i), { class: small, "aria-label": `Select plosive ${n}` }),
            button("Before", () => void plosiveHear(k, i, false), { class: small, "aria-label": `Listen before, plosive ${n}`, "data-key": `plosive-${n}-before` }),
            button("After", () => void plosiveHear(k, i, true), { class: small, "aria-label": `Listen after, plosive ${n}`, "data-key": `plosive-${n}-after` }),
            seg
              ? button("Take it back", () => void plosiveTakeBack(k, i), { class: small, "aria-label": `Take back the softening of plosive ${n}`, "data-key": `plosive-${n}-back` })
              : button("Soften it", () => void plosivesSoften([k], `Plosive ${n} softened, as its own edit.`), { class: small, "aria-label": `Soften plosive ${n}`, "data-key": `plosive-${n}-soften` }),
          );
        }),
      ),
  );
}

/** Breaths (7b.06): find them, hear each before and after, lower or take back each on its own. */
function breathsGroup(v: EditView, disabled: boolean): HTMLElement {
  const c = breathsNow();
  const r = v.rate;
  const outdated = !!breathScan && breathScan.section === v.section && !c;
  const toLower = c ? breathsToLower(c.scan, v.segments) : [];
  const small = "button button--small";
  const amount = num("breaths-db", "Lower by (dB)", breathDb, { min: "1", max: String(BREATH_LOWER_MAX_DB), step: "1" });
  amount.querySelector("input")?.addEventListener("input", (e) => {
    const a = breathLowerAmount((e.target as HTMLInputElement).value);
    if (typeof a === "number") breathDb = a;
  });
  return el(
    "fieldset",
    { class: "editor-group", disabled },
    el("legend", {}, "Breaths"),
    el("p", { class: "muted" }, "Finds the breaths between phrases and says which are louder than the speech around them. Lowering turns a breath down by the amount you set, as its own edit; it never cuts it, so the read keeps its timing. Each can be heard before and after and taken back on its own."),
    el(
      "div",
      { class: "actions" },
      button(breathSearching ? "Searching…" : c ? "Find them again" : "Find breaths", () => void breathsFind(), { class: small, id: "breaths-find", "data-key": "breaths-find", disabled: breathSearching }),
      amount,
      toLower.length > 0 &&
        button(toLower.length === 1 ? "Lower it" : `Lower all ${toLower.length}`, () => void breathsLower(toLower, (db) => `Lowered ${toLower.length} ${toLower.length === 1 ? "breath" : "breaths"} by ${db} dB, each as its own edit. Take any back from the list, or undo.`), { class: `${small} button--primary`, "data-key": "breaths-lower-all" }),
    ),
    outdated && el("p", { id: "breaths-summary" }, "The chapter has changed since the search; find them again."),
    c && el("p", { id: "breaths-summary" }, breathSummary(c.scan, v.segments)),
    c &&
      c.scan.breaths.length > 0 &&
      el(
        "ol",
        { class: "clicks-list", id: "breaths-list" },
        ...c.scan.breaths.slice(0, CLICKS_SHOWN).map((b, i) => {
          const seg = breathLowered(b, v.segments);
          const n = i + 1;
          return el(
            "li",
            { "data-key": `breath-${n}` },
            el("span", {}, breathWords(b, i, r, seg ? seg.loweredDb : null)),
            " ",
            button("Select it", () => breathSelect(b, i), { class: small, "aria-label": `Select breath ${n}` }),
            button("Before", () => void breathHear(b, i, false), { class: small, "aria-label": `Listen before, breath ${n}`, "data-key": `breath-${n}-before` }),
            button("After", () => void breathHear(b, i, true), { class: small, "aria-label": `Listen after, breath ${n}`, "data-key": `breath-${n}-after` }),
            seg
              ? button("Take it back", () => void breathTakeBack(b, i), { class: small, "aria-label": `Take back the lowering of breath ${n}`, "data-key": `breath-${n}-back` })
              : button("Lower it", () => void breathsLower([b], (db) => `Breath ${n} lowered by ${db} dB, as its own edit.`), { class: small, "aria-label": `Lower breath ${n}`, "data-key": `breath-${n}-lower` }),
          );
        }),
      ),
  );
}

function num(id: string, label: string, value: number, attrs: Record<string, string> = {}): HTMLElement {
  return el("label", { class: "inline-label", for: id }, `${label} `, el("input", { type: "number", id, value: String(value), class: "number-input", ...attrs }));
}

/** The editor, above the section's text, for the section shown. */
export function editorPanel(p: ProjectView, s: Section): HTMLElement | null {
  if (!open) return null;
  const tl = p.manifest.timelines?.find((t) => t.section === s.id);
  if (stale || evFor !== s.id || (tl && ev?.revision !== tl.revision)) window.setTimeout(() => void refresh(s.id), 0);
  if (!tl) return createPanel(p, s);
  if (!ev || ev.section !== s.id) return el("section", { class: "editor", "aria-labelledby": "editor-heading" }, el("h3", { id: "editor-heading" }, `Editing ${s.spoken_heading}`), el("p", { class: "muted" }, "Reading the edit…"));
  const v = ev;
  const r = v.rate;
  const seg = segmentAt(v, place.at);
  const joinSeg = joinNear(v, place.at, Math.round(r / 2));
  const punching = !!v.punch;
  const recordingPickup = !!pickup?.recording;
  if (pickup?.recording && !hooks.boothRecording()) window.setTimeout(() => void pickupTaken(), 0);

  const canvas = el("canvas", { id: "wave-canvas", class: "wave-canvas", "aria-hidden": "true" });
  pointer(canvas);
  const wave = el(
    "div",
    {
      id: "wave",
      class: "wave",
      tabindex: "0",
      role: "slider",
      "aria-label": showSpectro ? "The chapter's audio, its waveform and spectrogram. The cursor's place" : "The chapter's audio. The cursor's place",
      "aria-valuemin": "0",
      "aria-valuemax": String(v.length),
      "aria-valuenow": String(place.at),
      "aria-valuetext": placeWords(place, v, texts()),
      "aria-describedby": "wave-help",
      "aria-keyshortcuts": "Space Delete S Escape",
      "data-key": "wave",
    },
    canvas,
  );
  if (showSpectro) {
    const sc = el("canvas", { id: "spectro-canvas", class: "spectro-canvas", "aria-hidden": "true" });
    pointer(sc);
    wave.append(sc);
  }
  wave.addEventListener("keydown", onWaveKey);

  const panel = el(
    "section",
    { class: `editor${punching ? " editor--recording" : ""}`, "aria-labelledby": "editor-heading" },
    el("h3", { id: "editor-heading" }, `Editing ${s.spoken_heading}`),
    el("p", { class: "editor-state", id: "editor-state", "aria-live": "polite" }, punching ? `Punching in at ${frameClock(v.punch!.at, r)}: recording. Read on, then press Stop.` : recordingPickup ? "Recording a pickup. Press Stop when you have read it." : `${frameClock(v.length, r)} long, in ${v.segments.length} piece(s). ${linkSummary(v)}`),
    el(
      "div",
      { class: "actions" },
      button(v.ripple ? "Ripple: on" : "Ripple: off", () => void apply({ op: "set_ripple", section: v.section, ripple: !v.ripple }, rippleWords(!v.ripple)), { class: "button button--small", "aria-pressed": String(v.ripple), "data-key": "ripple" }),
      el("span", { class: "muted", id: "ripple-words" }, rippleWords(v.ripple)),
    ),
    el(
      "div",
      { class: "actions" },
      button(v.undo ? `Undo: ${v.undo}` : "Nothing to undo", () => void undo(), { class: "button button--small", disabled: !v.undo || punching, "aria-keyshortcuts": `${KEYS.aria}+Z`, "data-key": "undo" }),
      button(v.redo ? `Redo: ${v.redo}` : "Nothing to redo", () => void redo(), { class: "button button--small", disabled: !v.redo || punching, "aria-keyshortcuts": KEYS.redoAria, "data-key": "redo" }),
    ),
    wave,
    el("p", { id: "wave-place", class: "wave-place" }, placeWords(place, v, texts())),
    el("p", { id: "wave-help", class: "muted small" }, `In the waveform: ${waveKeys(KEYS).map(([k, w]) => `${k}, ${w}`).join("; ")}.${showSpectro ? ` ${spectroWords(true)}` : ""}`),
    el(
      "div",
      { class: "actions" },
      button(playing ? "Stop listening (Space)" : place.sel ? "Listen to the selection (Space)" : "Listen from the cursor (Space)", () => void togglePlay(), { class: "button button--primary", "data-key": "edit-play" }),
      button("Zoom in (+)", () => zoomBy(0.5), { class: "button button--small", "data-key": "zoom-in" }),
      button("Zoom out (−)", () => zoomBy(2), { class: "button button--small", "data-key": "zoom-out" }),
      button(scrub ? "Scrubbing: on" : "Scrubbing: off", () => {
        scrub = !scrub;
        localStorage.setItem("narrate-scrub", scrub ? "on" : "off");
        hooks.render();
        say(scrub ? "Scrubbing is on: as the cursor moves, you hear a fifth of a second from it." : "Scrubbing is off.");
      }, { class: "button button--small", "aria-pressed": String(scrub), "data-key": "scrub" }),
      button(showSpectro ? "Spectrogram: shown" : "Spectrogram: hidden", () => {
        showSpectro = !showSpectro;
        localStorage.setItem("narrate-spectrogram", showSpectro ? "on" : "off");
        hooks.render();
        say(spectroWords(showSpectro));
      }, { class: "button button--small", "aria-pressed": String(showSpectro), "data-key": "spectrogram" }),
      button("Whole chapter", () => {
        win = { from: 0, to: v.length };
        updatePlace();
        say("Showing the whole chapter.");
      }, { class: "button button--small", "data-key": "zoom-all" }),
      button(place.sel ? "Move the selection's ends to pauses" : "Move the cursor to the nearest pause", () => void snapToPauses(), { class: "button button--small", "data-key": "snap" }),
    ),
    el(
      "fieldset",
      { class: "editor-group", disabled: punching || recordingPickup },
      el("legend", {}, "Edit"),
      el(
        "div",
        { class: "actions" },
        button("Split here (S)", () => void split(), { "data-key": "split" }),
        button("Delete the selection (Delete)", () => void deleteSelection(), { "data-key": "delete" }),
        moving ? button(`Put the moved stretch at the cursor`, () => void (async () => {
          const m = moving!;
          if (await edit({ edit: "move", from: m[0], to: m[1], dest: place.at })) moving = null;
        })(), { "data-key": "move-put" }) : button("Pick up the selection to move it", () => {
          const sel = needSelection();
          if (!sel) return;
          moving = sel;
          hooks.render();
          say(`Picked up ${frameClock(sel[0], r)} to ${frameClock(sel[1], r)}. Put the cursor where it goes, then press Put.`);
        }, { "data-key": "move-take" }),
        moving && button("Do not move it", () => {
          moving = null;
          hooks.render();
        }, { class: "button button--small" }),
      ),
      el(
        "div",
        { class: "actions" },
        num("gain-db", "Gain (dB)", -3, { min: "-24", max: "24", step: "0.5" }),
        button("Set the selection's gain", () => {
          const sel = needSelection();
          if (sel) void edit({ edit: "gain", from: sel[0], to: sel[1], gain_db: numberIn("gain-db", 0) });
        }, { class: "button button--small", "data-key": "gain" }),
      ),
      seg &&
        el(
          "div",
          { class: "actions" },
          el("span", {}, `The piece under the cursor: ${frameClock(seg.start, r)} to ${frameClock(seg.start + seg.len, r)}, ${seg.take ? `${seg.roomTone ? "room tone" : seg.repair ? "rebuilt audio" : "take"} ${seg.take}` : "silence"}${seg.gainDb ? `, ${seg.gainDb > 0 ? "+" : "−"}${Math.abs(seg.gainDb).toFixed(1)} dB` : ""}.`),
          seg.take && button("Start 0.1 s earlier", () => void edit({ edit: "trim", segment: seg.id, start: Math.max(0, seg.sourceStart - r / 10), len: seg.len + Math.min(seg.sourceStart, r / 10) }), { class: "button button--small", "data-key": "trim-start-earlier" }),
          seg.take && button("Start 0.1 s later", () => void edit({ edit: "trim", segment: seg.id, start: seg.sourceStart + r / 10, len: Math.max(1, seg.len - r / 10) }), { class: "button button--small", "data-key": "trim-start-later" }),
          seg.take && button("End 0.1 s earlier", () => void edit({ edit: "trim", segment: seg.id, start: seg.sourceStart, len: Math.max(1, seg.len - r / 10) }), { class: "button button--small", "data-key": "trim-end-earlier" }),
          seg.take && button("End 0.1 s later", () => void edit({ edit: "trim", segment: seg.id, start: seg.sourceStart, len: seg.len + r / 10 }), { class: "button button--small", "data-key": "trim-end-later" }),
        ),
      seg &&
        el(
          "div",
          { class: "actions" },
          num("fade-in", "Fade in (ms)", Math.round((seg.fadeIn / r) * 1000), { min: "0", max: "2000" }),
          num("fade-out", "Fade out (ms)", Math.round((seg.fadeOut / r) * 1000), { min: "0", max: "2000" }),
          button("Set this piece's fades", () => void edit({ edit: "fades", segment: seg.id, fade_in: Math.round((numberIn("fade-in", 0) / 1000) * r), fade_out: Math.round((numberIn("fade-out", 0) / 1000) * r) }), { class: "button button--small", "data-key": "fades" }),
        ),
      el(
        "div",
        { class: "actions" },
        joinSeg ? el("span", {}, `The join at ${frameClock(joinSeg.start, r)}: crossfade ${seconds(joinSeg.crossfade, r)}.`) : el("span", { class: "muted" }, "No join within half a second of the cursor ([ and ] go to the joins)."),
        joinSeg && num("crossfade-ms", "Crossfade (ms)", Math.max(10, Math.round((joinSeg.crossfade / r) * 1000)), { min: "0", max: "1000" }),
        joinSeg && button("Set the crossfade", () => void edit({ edit: "crossfade", segment: joinSeg.id, frames: Math.round((numberIn("crossfade-ms", 10) / 1000) * r) }), { class: "button button--small", "data-key": "crossfade" }),
        joinSeg && button("Listen to the join", () => void play(Math.max(0, joinSeg.start - 2 * r), Math.min(v.length, joinSeg.start + 2 * r), null, "Listening to the join: two seconds either side."), { class: "button button--small", "data-key": "join-listen" }),
      ),
    ),
    repairGroup(v, punching || recordingPickup),
    clicksGroup(v, punching || recordingPickup),
    plosivesGroup(v, punching || recordingPickup),
    breathsGroup(v, punching || recordingPickup),
    matchGroup(v, punching || recordingPickup),
    el(
      "fieldset",
      { class: "editor-group", disabled: punching || recordingPickup },
      el("legend", {}, "Room tone"),
      el("p", { class: "muted" }, v.roomTone ? `Uses room tone take ${v.roomTone}, matched to the level of the pauses nearby. Long stretches are pieced together from different parts of it.` : "No room tone at this chapter's rate yet: record it in the booth."),
      v.repeatedRoomTone.length > 0 && el("p", { class: "callout callout--warning" }, `The same stretch of room tone is heard twice: at ${v.repeatedRoomTone.map(([a, b]) => `${frameClock(a, r)} and ${frameClock(b, r)}`).join("; ")}. Listen for a repeating pattern, or record a longer room tone.`),
      el(
        "div",
        { class: "actions" },
        button("Fill the selection with room tone", () => void roomToneFill(), { "data-key": "rt-fill" }),
        num("rt-seconds", "Seconds to add", 1, { min: "0.1", max: "30", step: "0.1" }),
        button("Add at the start", () => void roomToneAt("start"), { class: "button button--small", "data-key": "rt-start" }),
        button("Add at the end", () => void roomToneAt("end"), { class: "button button--small", "data-key": "rt-end" }),
        button("Add at the cursor", () => void roomToneAt("cursor"), { class: "button button--small", "data-key": "rt-cursor" }),
      ),
    ),
    retakes(v),
    passagesList(v, s),
    issuesList(v),
  );
  panel.addEventListener("keydown", onPanelKey);
  window.setTimeout(() => void drawWave(), 0);
  return panel;
}

function retakes(v: EditView): HTMLElement {
  const r = v.rate;
  const punching = !!v.punch;
  const armed = hooks.boothArmed();
  const children: Child[] = [el("legend", {}, "Retakes")];
  if (fixFor) children.push(el("p", { class: "callout", id: "fixing" }, `Fixing pickup ${fixFor.id}${fixFor.words ? `: read “${fixFor.words}”` : ""}. Record a pickup of the selection; accepting it marks the pickup placed.`, " ", button("Stop fixing it", () => { fixFor = null; hooks.render(); }, { class: "button button--small" })));
  if (punching) {
    children.push(
      el("p", { class: "booth-state" }, `Recording the punch-in from ${frameClock(v.punch!.at, r)}.`),
      el("div", { class: "actions" }, button("Stop and put it in", () => void punchFinish(), { class: "button button--primary", "data-key": "punch-stop" }), button("Cancel (keep the old reading)", () => void punchCancel(), { "data-key": "punch-cancel" })),
    );
  } else if (pickup && pickup.section === v.section) {
    const pk = pickup;
    if (pk.recording) {
      children.push(el("p", { class: "booth-state" }, `Recording a pickup of ${frameClock(pk.from, r)} to ${frameClock(pk.to, r)}.`), el("div", { class: "actions" }, button("Stop the pickup", () => void pickupStop(), { class: "button button--primary", "data-key": "pickup-stop" })));
    } else if (pk.take) {
      children.push(
        el("p", {}, `Pickup take ${pk.take}, using ${frameClock(pk.start, r)} to ${frameClock(pk.start + pk.len, r)} of it, for ${frameClock(pk.from, r)} to ${frameClock(pk.to, r)} of the chapter.`),
        el("p", { id: "pickup-length" }, lengthChangeWords(pk.to - pk.from, pk.len, r, v.ripple)),
        el(
          "div",
          { class: "actions" },
          button("Hear the first join", () => void pickupHear(0), { "data-key": "pickup-join-1" }),
          button("Hear the second join", () => void pickupHear(1), { "data-key": "pickup-join-2" }),
          button("Hear it in place", () => void pickupHear("all"), { "data-key": "pickup-all" }),
        ),
        el(
          "div",
          { class: "actions" },
          button("Its start 0.1 s earlier", () => pickupNudge("start", -0.1), { class: "button button--small", "data-key": "pickup-start-earlier" }),
          button("Its start 0.1 s later", () => pickupNudge("start", 0.1), { class: "button button--small", "data-key": "pickup-start-later" }),
          button("Its end 0.1 s earlier", () => pickupNudge("end", -0.1), { class: "button button--small", "data-key": "pickup-end-earlier" }),
          button("Its end 0.1 s later", () => pickupNudge("end", 0.1), { class: "button button--small", "data-key": "pickup-end-later" }),
          num("pickup-crossfade", "Crossfades (ms)", 10, { min: "0", max: "1000" }),
        ),
        el(
          "div",
          { class: "actions" },
          button("Accept the pickup", () => void pickupAccept(), { class: "button button--primary", disabled: !v.ripple && pk.len > pk.to - pk.from, "data-key": "pickup-accept" }),
          button("Keep the old reading", () => {
            pickup = null;
            fixFor = null;
            hooks.render();
            say("Kept the old reading. The pickup take stays in the project.");
          }, { "data-key": "pickup-reject" }),
        ),
      );
    }
  } else {
    children.push(
      el("p", { class: "muted" }, armed ? "Punch and roll: put the cursor at a pause just before the slip, then punch in. The seconds before it play in your headphones; read on from the cursor. A pickup rerecords the selection as a take of its own; you hear both joins before accepting it." : "Open the input in the recording booth to punch in or record a pickup."),
      el(
        "div",
        { class: "actions" },
        num("punch-preroll", "Pre-roll (s)", 3, { min: "0", max: "10", step: "0.5" }),
        num("punch-crossfade", "Crossfade (ms)", 10, { min: "0", max: "1000" }),
        button(`Punch and roll from ${frameClock(place.at, r)}`, () => void punchStart(), { class: "button button--record", disabled: !armed, "data-key": "punch" }),
        button("Record a pickup of the selection", () => void pickupRecord(), { disabled: !armed, "data-key": "pickup" }),
      ),
    );
  }
  return el("fieldset", { class: "editor-group" }, ...children);
}

function passagesList(v: EditView, s: Section): HTMLElement {
  const t = texts();
  return el(
    "details",
    { class: "editor-list", open: v.links.some((l) => l.review) },
    el("summary", { "data-key": "passages" }, `Passages in the audio: ${linkSummary(v)}`),
    el(
      "ol",
      {},
      ...v.links.map((l) =>
        el(
          "li",
          { class: l.review ? "needs-review" : undefined },
          `“${opening(t.get(l.block) ?? "")}” `,
          l.position !== null ? `at ${frameClock(l.position, v.rate)}` : "not in the audio",
          l.review && el("strong", {}, ` To check: ${l.review}.`),
          " ",
          l.position !== null && button("Go to it", () => {
            setPlace({ at: l.position!, sel: null }, true);
            document.getElementById("wave")?.focus();
          }, { class: "button button--small", "data-key": `go-${l.block}` }),
          " ",
          button("Show the text", () => hooks.goToPassage(s.id, l.block), { class: "button button--small" }),
        ),
      ),
    ),
  );
}

function issuesList(v: EditView): HTMLElement | null {
  const issues = v.marks.filter((m) => m.kind !== "pause");
  if (!issues.length) return null;
  const open_ = issues.filter((m) => m.kind === "issue" && !m.resolved).length;
  return el(
    "details",
    { class: "editor-list", open: open_ > 0 },
    el("summary", { "data-key": "issues" }, `Issues marked while recording: ${open_} to deal with`),
    el("p", { class: "muted" }, "Go to an issue, keep the reading you want (delete the other, or replace it), then mark it dealt with."),
    el("ul", {}, ...issues.map((m) => issueItem(m, v))),
  );
}

function issueItem(m: MarkLink, v: EditView): HTMLElement {
  const r = v.rate;
  const id = `issue-${m.take}-${m.index}`;
  const box = el("input", { type: "checkbox", id, checked: m.resolved, "data-key": id });
  box.addEventListener("change", () => void apply({ op: "resolve_mark", take: m.take, index: m.index, resolved: box.checked }, box.checked ? "Marked as dealt with." : "Marked as still to deal with."));
  return el(
    "li",
    {},
    issueWords(m, r),
    " ",
    m.position !== null && button("Go to it", () => {
      setPlace({ at: Math.max(0, m.position! - 2 * r), sel: [Math.max(0, m.position! - 2 * r), m.position!] }, true);
      document.getElementById("wave")?.focus();
    }, { class: "button button--small", "data-key": `${id}-go` }),
    " ",
    m.position !== null && button("Listen from 2 s before", () => void play(Math.max(0, m.position! - 2 * r), null, null), { class: "button button--small" }),
    " ",
    m.kind === "issue" && el("label", { class: "inline-label", for: id }, box, " Dealt with"),
  );
}

function createPanel(p: ProjectView, s: Section): HTMLElement {
  const takes = p.manifest.takes.filter((t) => t.section === s.id && t.kind === "reading" && t.frames > 0 && t.status.state !== "recording");
  const boxes = takes.map((t, i) => {
    const b = el("input", { type: "checkbox", id: `make-${t.id}`, checked: !t.discarded, value: t.id });
    return el("li", {}, b, el("label", { for: `make-${t.id}` }, ` Take ${i + 1} (${t.id}), ${frameClock(t.frames, t.sample_rate)}, recorded ${t.started.slice(0, 16).replace("T", " ")}${t.discarded ? " (set aside)" : ""}`));
  });
  return el(
    "section",
    { class: "editor", "aria-labelledby": "editor-heading" },
    el("h3", { id: "editor-heading" }, `Editing ${s.spoken_heading}`),
    takes.length === 0
      ? el("p", {}, "This section has no takes yet. Record it in the booth, then edit it here.")
      : el(
          "div",
          {},
          el("p", {}, "The chapter's edit starts from its takes, end to end, in this order. The takes are never changed; every edit can be undone."),
          el("ul", { class: "plain-list" }, ...boxes),
          button("Make the chapter's edit from these takes", () => {
            const chosen = boxes.map((li) => li.querySelector("input")!).filter((b) => b.checked).map((b) => b.value);
            if (!chosen.length) return say("Choose at least one take.");
            void apply({ op: "create_timeline", section: s.id, takes: chosen }, "The chapter's edit is made. The waveform is below.");
          }, { class: "button button--primary", "data-key": "make-edit" }),
        ),
  );
}

export async function initEditor(h: EditorHooks): Promise<void> {
  hooks = h;
  await listen<{ playing: boolean; tag: string | null; position: number }>("playback", (e) => {
    const { tag, position, playing: on } = e.payload;
    const mine = tag === "edit" || tag === "edit-cue";
    if (!mine) {
      if (playing) {
        playing = false;
        playhead = null;
        hooks.render();
      }
      return;
    }
    const was = playing;
    playing = on && tag === "edit";
    playhead = on && ev ? Math.round(position * ev.rate) : null;
    if (was !== playing) hooks.render();
    else void drawWave();
  });
  window.addEventListener("resize", () => void drawWave());
}

/** The project closed: forget the edit being shown. */
export function editorClosed(): void {
  fixFor = null;
  clickScan = null;
  plosiveScan = null;
  breathScan = null;
  pendingPlace = null;
  ev = null;
  evFor = null;
  pickup = null;
  moving = null;
  peaks = null;
  spectro = null;
  repairTry = null;
  stale = true;
}
