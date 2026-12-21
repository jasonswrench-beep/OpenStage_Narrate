// Words, positions and keys for editing a section's audio, kept apart from the page so they can be tested without a
// window. Every place is said as a time and, where there is one, the passage being read there.

import type { Bleed, Breath, BreathScan, Click, ClickScan, EditView, MarkLink, MatchScan, PassageLink, PickupMatch, Plosive, PlosiveScan, SegmentView, SessionRoom } from "./booktypes.ts";
import { db, eqWords } from "./deliverview.ts";
import { frameClock } from "./boothview.ts";
import type { Keys } from "./keys.ts";

/** The part of the chapter the waveform shows, in frames. */
export interface Window {
  from: number;
  to: number;
}

/** Where the cursor is and what is selected (the selection always runs forwards). */
export interface Place {
  at: number;
  sel: [number, number] | null;
}

/** The smallest stretch the waveform zooms in to: a fifth of a second. */
export const MIN_WINDOW_SECONDS = 0.2;

export function seconds(frames: number, rate: number): string {
  const s = frames / Math.max(1, rate);
  return s < 1 ? `${Math.round(s * 1000)} ms` : `${s.toFixed(1)} s`;
}

export function clampTo(at: number, length: number): number {
  return Math.max(0, Math.min(length, Math.round(at)));
}

/** Moves the cursor (and, with Shift, the selection with it) for a key in the waveform. Returns null for other keys. */
export function moveFor(key: string, ctrl: boolean, shift: boolean, p: Place, v: EditView, w: Window): Place | null {
  const r = v.rate;
  const step = ctrl ? r : r / 10;
  let to: number;
  switch (key) {
    case "ArrowLeft":
      to = p.at - step;
      break;
    case "ArrowRight":
      to = p.at + step;
      break;
    case "PageUp":
      to = p.at - 10 * r;
      break;
    case "PageDown":
      to = p.at + 10 * r;
      break;
    case "Home":
      to = ctrl ? 0 : w.from;
      break;
    case "End":
      to = ctrl ? v.length : w.to;
      break;
    case "[":
      to = joinBefore(v, p.at) ?? 0;
      break;
    case "]":
      to = joinAfter(v, p.at) ?? v.length;
      break;
    default:
      return null;
  }
  to = clampTo(to, v.length);
  if (!shift) return { at: to, sel: null };
  const anchor = p.sel ? (p.at === p.sel[0] ? p.sel[1] : p.sel[0]) : p.at;
  return { at: to, sel: to === anchor ? null : [Math.min(anchor, to), Math.max(anchor, to)] };
}

/** The joins: where each segment after the first starts, except splits (the same take carrying on). */
export function joins(v: EditView): number[] {
  const out: number[] = [];
  for (let i = 1; i < v.segments.length; i++) {
    const a = v.segments[i - 1]!;
    const b = v.segments[i]!;
    const carriesOn = a.take !== null && a.take === b.take && a.sourceStart + a.len === b.sourceStart && a.gainDb === b.gainDb;
    if (!carriesOn) out.push(b.start);
  }
  return out;
}

export function joinBefore(v: EditView, at: number): number | null {
  const j = joins(v).filter((x) => x < at);
  return j.length ? j[j.length - 1]! : null;
}

export function joinAfter(v: EditView, at: number): number | null {
  return joins(v).find((x) => x > at) ?? null;
}

/** The segment heard at a place (the last one at the very end). */
export function segmentAt(v: EditView, at: number): SegmentView | null {
  return v.segments.find((s) => at >= s.start && at < s.start + s.len) ?? v.segments[v.segments.length - 1] ?? null;
}

/** The segment that starts at the join nearest a place, within `within` frames. */
export function joinNear(v: EditView, at: number, within: number): SegmentView | null {
  let best: SegmentView | null = null;
  for (const s of v.segments.slice(1)) if (Math.abs(s.start - at) <= within && (!best || Math.abs(s.start - at) < Math.abs(best.start - at))) best = s;
  return best;
}

/** A window `factor` times as wide (under 1 zooms in), around a place, kept inside the chapter. */
export function zoom(w: Window, factor: number, around: number, v: EditView): Window {
  const min = Math.min(v.length, Math.round(MIN_WINDOW_SECONDS * v.rate));
  const width = Math.max(min, Math.min(v.length, Math.round((w.to - w.from) * factor)));
  const frac = w.to > w.from ? (around - w.from) / (w.to - w.from) : 0.5;
  let from = Math.round(around - width * Math.max(0, Math.min(1, frac)));
  from = Math.max(0, Math.min(v.length - width, from));
  return { from, to: from + width };
}

/** The window moved just enough to show a place. */
export function follow(w: Window, at: number, v: EditView): Window {
  const width = w.to - w.from;
  if (at >= w.from && at <= w.to) return w;
  const from = Math.max(0, Math.min(v.length - width, at < w.from ? at - width / 10 : at - (width * 9) / 10));
  return { from: Math.round(from), to: Math.round(from) + width };
}

/** The passage being read at a place: the last placed passage at or before it. */
export function passageAt(links: PassageLink[], at: number): { link: PassageLink; index: number } | null {
  let best: { link: PassageLink; index: number } | null = null;
  links.forEach((link, index) => {
    if (link.position !== null && link.position <= at && (!best || link.position >= best.link.position!)) best = { link, index };
  });
  return best;
}

/** The first words of a passage, for saying where the cursor is. */
export function opening(text: string, words = 6): string {
  const w = text.trim().split(/\s+/);
  return w.length <= words ? w.join(" ") : `${w.slice(0, words).join(" ")}…`;
}

/** A time to the hundredth of a second ("0:01.67"), for places closer together than tenths can tell apart. */
export function fineClock(frame: number, rate: number): string {
  const hundredths = Math.round((frame / Math.max(1, rate)) * 100);
  return `${Math.floor(hundredths / 6000)}:${String(Math.floor((hundredths % 6000) / 100)).padStart(2, "0")}.${String(hundredths % 100).padStart(2, "0")}`;
}

export function placeWords(p: Place, v: EditView, texts: Map<string, string>): string {
  const here = passageAt(v.links, p.at);
  const passage = here ? `, in passage ${here.index + 1} (“${opening(texts.get(here.link.block) ?? "")}”)` : "";
  // A selection under a second (a click to repair) is told in hundredths, so its ends are not the same time.
  const short = !!p.sel && p.sel[1] - p.sel[0] < v.rate;
  const at = (f: number) => (short ? fineClock(f, v.rate) : frameClock(f, v.rate));
  const sel = p.sel ? ` Selected ${at(p.sel[0])} to ${at(p.sel[1])} (${seconds(p.sel[1] - p.sel[0], v.rate)}).` : " Nothing selected.";
  return `At ${at(p.at)} of ${frameClock(v.length, v.rate)}${passage}.${sel}`;
}

export function rippleWords(on: boolean): string {
  return on ? "Ripple is on: removing audio closes the gap, and a longer replacement moves what follows later." : "Ripple is off: nothing after an edit moves. Removed audio leaves silence; a longer replacement is refused.";
}

export function linkSummary(v: EditView): string {
  const placed = v.links.filter((l) => l.position !== null && !l.review).length;
  const check = v.links.filter((l) => l.review).length;
  const none = v.links.filter((l) => l.position === null && !l.review).length;
  const parts = [`${placed} of ${v.links.length} passage(s) placed in the audio`];
  if (check) parts.push(`${check} to check`);
  if (none) parts.push(`${none} not marked in any take`);
  return `${parts.join("; ")}.`;
}

export function issueWords(m: MarkLink, rate: number): string {
  const where = m.position === null ? " (its audio was cut out)" : ` at ${frameClock(m.position, rate)}`;
  const kind = m.kind === "issue" ? "Issue" : m.kind === "overrun" ? "Audio lost (the computer fell behind)" : "Pause in recording";
  return `${kind}${where}${m.note ? `: ${m.note}` : ""}${m.resolved ? ". Dealt with." : "."}`;
}

/** What accepting a replacement does to the chapter's length. */
export function lengthChangeWords(oldLen: number, newLen: number, rate: number, ripple: boolean): string {
  const d = newLen - oldLen;
  if (d === 0) return "The same length as what it replaces; nothing after it moves.";
  if (d > 0) return ripple ? `${seconds(d, rate)} longer than what it replaces; everything after it moves ${seconds(d, rate)} later.` : `${seconds(d, rate)} longer than what it replaces. Ripple is off, so it cannot be accepted: turn ripple on first.`;
  return ripple ? `${seconds(-d, rate)} shorter than what it replaces; everything after it moves ${seconds(-d, rate)} earlier.` : `${seconds(-d, rate)} shorter than what it replaces; with ripple off the difference is left as silence.`;
}

export function bleedWords(b: Bleed): string {
  if (b.audible) return `The cue may be in the new take: it matches the recording during the pre-roll (${Math.round(b.correlation * 100)}%, about ${Math.abs(b.level_db).toFixed(0)} dB down). Listen to the join for an echo of the old reading.`;
  return "No cue was found in the new take's pre-roll.";
}

/** The pause nearest a place (its middle), from a list of pauses. */
export function nearestPause(pauses: [number, number][], at: number): number | null {
  let best: number | null = null;
  for (const [a, b] of pauses) {
    const mid = Math.round((a + b) / 2);
    if (best === null || Math.abs(mid - at) < Math.abs(best - at)) best = mid;
  }
  return best;
}

/** A selection grown or shrunk so each end sits in the middle of the nearest pause. */
export function snapSelection(sel: [number, number], pauses: [number, number][]): [number, number] {
  const a = nearestPause(pauses, sel[0]) ?? sel[0];
  const b = nearestPause(pauses, sel[1]) ?? sel[1];
  return a < b ? [a, b] : sel;
}

/** The editor's keys inside the waveform, for the help line and `aria-keyshortcuts`, in the platform's words. */
export const waveKeys = (k: Keys): [string, string][] => [
  ["Left, Right", `move a tenth of a second (with ${k.mod}, a second)`],
  ["Page Up, Page Down", "move ten seconds"],
  ["Home, End", `the start or end of the view (with ${k.mod}, of the chapter)`],
  ["[ and ]", "the previous or next join"],
  ["Shift with any of these", "select"],
  ["Space", "listen from the cursor, or to the selection; again to stop"],
  ["Scrubbing on", "each move is heard, a fifth of a second from the cursor"],
  ["Delete", "delete the selection"],
  ["S", "split here"],
  ["+ and −", "zoom in and out"],
  ["Escape", "clear the selection"],
  [`${k.mod}+Z, ${k.redo}`, "undo and redo"],
];

// ---- The spectrogram (checklist 7b.02) -------------------------------------------------------------------------

/** A spectrogram as `edit_spectrogram` sends it: per column, each band's level, lowest band first. */
export interface Spectro {
  bands: number;
  /** The bands' edges in Hz (one more than the bands), spaced evenly on the mel scale. */
  edges: number[];
  floorDb: number;
  stepDb: number;
  columns: number;
  data: Uint8Array;
}

export function parseSpectrogram(buf: ArrayBuffer): Spectro {
  const d = new DataView(buf);
  const bands = d.getUint32(0, true);
  const edges: number[] = [];
  for (let i = 0; i <= bands; i++) edges.push(d.getFloat32(4 + i * 4, true));
  const at = 4 + (bands + 1) * 4;
  const floorDb = d.getFloat32(at, true);
  const stepDb = d.getFloat32(at + 4, true);
  const data = new Uint8Array(buf, at + 8);
  return { bands, edges, floorDb, stepDb, columns: bands ? Math.floor(data.length / bands) : 0, data };
}

/** The levels drawn white and darkest (dB per frequency bin): working values, chosen by looking. Room tone in a
 * quiet booth is near the light end; speech near the dark end. */
export const SPECTRO_QUIET_DB = -100;
export const SPECTRO_LOUD_DB = -30;

/** From white through mid blue to the playhead's navy (#0d1b30), so the cursor (#b44248) and its white edges stand
 * out on every shade. */
const STOPS: [number, number, number][] = [
  [255, 255, 255],
  [143, 169, 207],
  [13, 27, 48],
];

/** The colour a stored level is drawn in. */
export function shade(v: number, s: Pick<Spectro, "floorDb" | "stepDb">): [number, number, number] {
  const db = v === 0 ? -Infinity : s.floorDb + v * s.stepDb;
  const t = Math.max(0, Math.min(1, (db - SPECTRO_QUIET_DB) / (SPECTRO_LOUD_DB - SPECTRO_QUIET_DB)));
  const x = t * (STOPS.length - 1);
  const i = Math.min(STOPS.length - 2, Math.floor(x));
  const f = x - i;
  const a = STOPS[i]!;
  const b = STOPS[i + 1]!;
  return [Math.round(a[0] + (b[0] - a[0]) * f), Math.round(a[1] + (b[1] - a[1]) * f), Math.round(a[2] + (b[2] - a[2]) * f)];
}

/** The band drawn at row `y` (0 at the top) of a spectrogram `height` rows tall: the bands share the height evenly,
 * lowest at the bottom. */
export function bandAt(bands: number, y: number, height: number): number {
  return Math.max(0, Math.min(bands - 1, Math.floor(((height - 1 - y) / height) * bands)));
}

/** Where a frequency is drawn (rows from the top), or null if it is above the highest band. */
export function freqY(edges: number[], hz: number, height: number): number | null {
  const bands = edges.length - 1;
  for (let b = 0; b < bands; b++) {
    const lo = edges[b]!;
    const hi = edges[b + 1]!;
    if (hz >= lo && hz < hi) return height * (1 - (b + (hz - lo) / (hi - lo)) / bands);
  }
  return null;
}

export function hzWords(hz: number): string {
  return hz >= 1000 ? `${hz / 1000} kHz` : `${hz} Hz`;
}

/** The frequencies marked on the spectrogram's left edge: each label `gap` rows tall, so a mark too near the edges
 * or the one below it (at a high rate the low ones crowd together) is left out. */
export function freqTicks(edges: number[], height: number, gap = 14): { y: number; label: string }[] {
  const out: { y: number; label: string }[] = [];
  for (const hz of [100, 300, 1000, 3000, 10000]) {
    const y = freqY(edges, hz, height);
    if (y === null || y > height - gap / 2 || y < gap / 2) continue;
    if (out.length && out[out.length - 1]!.y - y < gap) continue;
    out.push({ y, label: hzWords(hz) });
  }
  return out;
}

export function spectroWords(on: boolean): string {
  return on
    ? "The spectrogram is shown below the waveform: the same stretch of time, by pitch, low at the bottom, louder darker. Selecting in either selects in both; the keys and words are the same."
    : "The spectrogram is hidden.";
}

// ---- Repairing a selection (7b.03) -----------------------------------------------------------------------------

export type RepairKind = "turn_down" | "room_tone" | "rebuild";

/** The longest span rebuilt from the audio either side: the engine's `timeline::MAX_REBUILD_SECONDS`. */
export const MAX_REBUILD_SECONDS = 0.03;

export const REPAIR_KINDS: [RepairKind, string][] = [
  ["turn_down", "Turn it down by a set amount"],
  ["room_tone", "Replace it with matching room tone"],
  ["rebuild", `Rebuild it from the audio either side (up to ${MAX_REBUILD_SECONDS * 1000} ms)`],
];

/** Why this repair cannot be tried on the selection, or null when it can. */
export function repairRefusal(kind: RepairKind, sel: [number, number] | null, rate: number, hasRoomTone: boolean): string | null {
  if (!sel || sel[1] <= sel[0]) return "Select the stretch to repair first: Shift with the arrow keys in the waveform, or drag across it.";
  if (kind === "rebuild" && sel[1] - sel[0] > MAX_REBUILD_SECONDS * rate + 0.5) {
    const ms = ((sel[1] - sel[0]) / rate) * 1000;
    const size = ms < 1000 ? `${ms.toFixed(1)} ms` : seconds(sel[1] - sel[0], rate);
    return `Only a very short span can be rebuilt: up to ${MAX_REBUILD_SECONDS * 1000} ms, and this selection is ${size}. Select less (zoom in to see it), or replace it with room tone.`;
  }
  if (kind === "room_tone" && !hasRoomTone) return "There is no room tone at this chapter's rate. Record room tone in the booth first.";
  return null;
}

/** Where a repair is listened to: from two seconds before the selection to two after, within the chapter. */
export function repairListenRange(sel: [number, number], rate: number, length: number): [number, number] {
  return [Math.max(0, sel[0] - 2 * rate), Math.min(length, sel[1] + 2 * rate)];
}

/** Whether a repair tried earlier still applies: the same selection of the chapter as it is now. */
export function repairStillFits(t: { sel: [number, number]; revision: number }, sel: [number, number] | null, revision: number): boolean {
  return !!sel && t.revision === revision && t.sel[0] === sel[0] && t.sel[1] === sel[1];
}

// ---- Mouth clicks (7b.04) ---------------------------------------------------------------------------------------

/** The most clicks listed at once; a chapter with more says so. */
export const CLICKS_SHOWN = 200;

/** The piece of rebuilt audio over a click, if it has been repaired. */
export function clickRepair(c: Click, segments: SegmentView[]): SegmentView | null {
  return segments.find((s) => s.repair && !s.softened && s.start < c.to && s.start + s.len > c.from) ?? null;
}

/** A click's loudness against the speech in words, as the engine says it (`declick::loudness_words`). */
export function loudnessWords(db: number): string {
  const n = Math.round(Math.abs(db));
  return n === 0 ? "as loud as the speech around it" : `${n} dB ${db < 0 ? "under" : "over"} the speech around it`;
}

/** The clicks loudest first, as the list shows them: the ones a listener meets first are reviewed first. */
export function clicksByLoudness(clicks: Click[]): Click[] {
  return [...clicks].sort((a, b) => b.loudnessDb - a.loudnessDb || a.from - b.from);
}

/** A click in words: where, how long, how loud against the speech, whether a rebuild is clearly cleaner, and its
 * state. */
export function clickWords(c: Click, index: number, rate: number, repaired: boolean): string {
  const ms = (((c.to - c.from) / rate) * 1000).toFixed(1);
  const judged = c.clear ? "a rebuild is clearly cleaner" : "a rebuild may not be cleaner here, so listen before keeping one";
  return `Click ${index + 1} at ${fineClock(c.from, rate)}, ${ms} ms, ${loudnessWords(c.loudnessDb)}; ${judged}. ${repaired ? "Repaired." : "Not repaired."}`;
}

/** What a search found, and how many are repaired now. */
export function clickSummary(scan: ClickScan, segments: SegmentView[]): string {
  const n = scan.clicks.length;
  if (n === 0) return "No mouth clicks found in this chapter.";
  const clear = scan.clicks.filter((c) => c.clear).length;
  const repaired = scan.clicks.filter((c) => clickRepair(c, segments)).length;
  const kinds = clear === n ? "a rebuild is clearly cleaner for each" : clear === 0 ? "each to be judged by listening" : `${clear} marked clearly cleaner, ${n - clear} to be judged by listening`;
  const shown = n > CLICKS_SHOWN ? ` The ${CLICKS_SHOWN} loudest are listed.` : "";
  return `Found ${n} ${n === 1 ? "click" : "clicks"}: ${kinds}. ${repaired} repaired.${shown}`;
}

/** The clicks marked clearly cleaner and not yet repaired: what "repair them" repairs. */
export function clicksToRepair(scan: ClickScan, segments: SegmentView[]): Click[] {
  return scan.clicks.filter((c) => c.clear && !clickRepair(c, segments));
}

/** Where a click is listened to: a second either side, within the chapter. */
export function clickListenRange(c: { from: number; to: number }, rate: number, length: number): [number, number] {
  return [Math.max(0, c.from - rate), Math.min(length, c.to + rate)];
}

// ---- Plosives (7b.05) ------------------------------------------------------------------------------------------

/** The piece of softened audio over a plosive, if it has been softened. */
export function plosiveSoftened(p: Plosive, segments: SegmentView[]): SegmentView | null {
  return segments.find((s) => s.softened && s.start < p.to && s.start + s.len > p.from) ?? null;
}

/** A plosive in words: where, how long, how far its low end stands out, how far softening turns it down, its state. */
export function plosiveWords(p: Plosive, index: number, rate: number, softened: boolean): string {
  const ms = Math.round(((p.to - p.from) / rate) * 1000);
  return `Plosive ${index + 1} at ${fineClock(p.from, rate)}, ${ms} ms, its low end ${Math.round(p.strengthDb)} dB over the sound around it; softening turns it down by ${Math.round(p.cutDb)} dB. ${softened ? "Softened." : "Not softened."}`;
}

/** The plosives the list shows, in the chapter's order: all of them, or the strongest when there are more than it
 * lists. */
export function plosivesListed(plosives: Plosive[]): Plosive[] {
  if (plosives.length <= CLICKS_SHOWN) return plosives;
  return [...plosives].sort((a, b) => b.strengthDb - a.strengthDb || a.from - b.from).slice(0, CLICKS_SHOWN).sort((a, b) => a.from - b.from);
}

/** What a search found, and how many are softened now. */
export function plosiveSummary(scan: PlosiveScan, segments: SegmentView[]): string {
  const n = scan.plosives.length;
  if (n === 0) return "No plosives found in this chapter.";
  const done = scan.plosives.filter((p) => plosiveSoftened(p, segments)).length;
  const shown = n > CLICKS_SHOWN ? ` The ${CLICKS_SHOWN} strongest are listed.` : "";
  return `Found ${n} ${n === 1 ? "plosive" : "plosives"}: listen to each before and after. ${done} softened.${shown}`;
}

/** The plosives not yet softened: what "soften them all" softens. */
export function plosivesToSoften(scan: PlosiveScan, segments: SegmentView[]): Plosive[] {
  return scan.plosives.filter((p) => !plosiveSoftened(p, segments));
}

// ---- Breaths (7b.06) -------------------------------------------------------------------------------------------

/** How far breaths are lowered unless the person says otherwise, and the most. */
export const BREATH_LOWER_DB = 6;
export const BREATH_LOWER_MAX_DB = 40;

/** A piece of a breath a turn-down lowered, if it is lowered (taking it back brings the whole breath back). */
export function breathLowered(b: Breath, segments: SegmentView[]): SegmentView | null {
  return segments.find((s) => s.loweredDb !== null && s.start < b.to && s.start + s.len > b.from) ?? null;
}

function dbWords(db: number): string {
  const r = Math.round(db);
  return r < 0 ? `−${-r} dB` : `${r} dB`;
}

/** A breath in words: where, how long, how loud against the speech around it, whether louder, its state. */
export function breathWords(b: Breath, index: number, rate: number, loweredDb: number | null): string {
  const ms = Math.round(((b.to - b.from) / rate) * 1000);
  const against = b.speechDb === null ? "with no speech near it" : `against the speech around it at ${dbWords(b.speechDb)}`;
  const loud = b.loud ? " Louder than the speech around it." : "";
  const state = loweredDb === null ? "Not lowered." : `Lowered by ${Math.round(loweredDb)} dB.`;
  return `Breath ${index + 1} at ${fineClock(b.from, rate)}, ${ms} ms, at ${dbWords(b.levelDb)} ${against}.${loud} ${state}`;
}

/** What a search found: how many, how many louder than the speech, how many lowered now. */
export function breathSummary(scan: BreathScan, segments: SegmentView[]): string {
  const n = scan.breaths.length;
  if (n === 0) return "No breaths found in this chapter.";
  const loud = scan.breaths.filter((b) => b.loud).length;
  const done = scan.breaths.filter((b) => breathLowered(b, segments)).length;
  const shown = n > CLICKS_SHOWN ? ` The first ${CLICKS_SHOWN} are listed.` : "";
  const louder = loud === 0 ? "None is louder than the speech around it." : `${loud} louder than the speech around it.`;
  return `Found ${n} ${n === 1 ? "breath" : "breaths"}: listen to each before and after. ${louder} ${done} lowered.${shown}`;
}

/** The breaths not yet lowered: what "lower them all" lowers. */
export function breathsToLower(scan: BreathScan, segments: SegmentView[]): Breath[] {
  return scan.breaths.filter((b) => !breathLowered(b, segments));
}

/** The amount typed for lowering breaths, in dB, or why it cannot be used. */
export function breathLowerAmount(text: string): number | string {
  const v = Number(text.trim());
  if (text.trim() === "" || !Number.isFinite(v) || v < 1 || v > BREATH_LOWER_MAX_DB) return `Lower breaths by 1 to ${BREATH_LOWER_MAX_DB} dB.`;
  return v;
}

// ---- Pickups matched to their session (7b.08) ------------------------------------------------------------------

/** The five bands a match measures and works on, in words. */
export const MATCH_BAND_WORDS = ["low (below 200 Hz)", "low-mid (200 to 600 Hz)", "mid (600 Hz to 1.6 kHz)", "presence (1.6 to 4.5 kHz)", "air (above 4.5 kHz)"];
/** Tone differences under this, in a band, are not mentioned (as the engine leaves them alone). */
export const MATCH_BAND_DB = 1;

/** How a pickup's tone differs from the audio around it, band by band: "5.7 dB less presence (1.6 to 4.5 kHz)". */
export function toneWords(aroundMinusPickup: number[]): string {
  const parts = aroundMinusPickup
    .map((d, i) => ({ d, i }))
    .filter(({ d }) => Math.abs(d) >= MATCH_BAND_DB)
    .sort((a, b) => Math.abs(b.d) - Math.abs(a.d))
    .map(({ d, i }) => `${Math.abs(d).toFixed(1)} dB ${d > 0 ? "less" : "more"} ${MATCH_BAND_WORDS[i]}`);
  return parts.length ? `it has ${parts.join(", ")}` : "its tone is within 1 dB of it in every band";
}

/** A placed pickup and its match, in words: how it differs, what is suggested or kept, and that it needs listening. */
export function matchWords(pm: PickupMatch, rate: number): string {
  const where = `Pickup ${pm.pickup} at ${fineClock(pm.from, rate)} to ${fineClock(pm.to, rate)}`;
  const s = pm.suggestion;
  if (!s) return `${where}: cannot be matched: ${pm.refusal ?? "nothing was measured"}.`;
  const level = Math.abs(s.levelBeforeDb) < 0.25 ? "its speech is as loud as the audio around it" : `its speech is ${Math.abs(s.levelBeforeDb).toFixed(1)} dB ${s.levelBeforeDb > 0 ? "quieter" : "louder"} than the audio around it`;
  const differs = `${where}: ${level}; ${toneWords(s.toneBeforeDb)}.`;
  const kept = pm.matched ? ` Matched: level ${db(pm.matched.gain_db)}${pm.matched.eq?.length ? `, ${eqWords(pm.matched.eq)}` : ""}. Needs listening.` : "";
  if (pm.matched) return `${where}, as it was recorded: ${level}; ${toneWords(s.toneBeforeDb)}.${kept}`;
  if (s.gainDb === 0 && s.eq.length === 0) return `${differs} It already matches; nothing to change.`;
  const left = Math.max(...s.toneAfterDb.map((d) => Math.abs(d)));
  return `${differs} Suggested: level ${db(s.gainDb)}${s.eq.length ? `, ${eqWords(s.eq)}` : ""}, which leaves the tone within ${left < 0.1 ? "0.1" : left.toFixed(1)} dB in every band. Listen before keeping it.`;
}

/** A recording session's room tone in the chapter, in words. */
export function sessionWords(s: SessionRoom): string {
  const when = s.started.replace("T", " ").replace(/:\d\d(\.\d+)?Z$/, " UTC");
  const head = `Session ${s.session}, started ${when} on ${s.device}: ${s.seconds.toFixed(1)} s of this chapter`;
  if (s.unsure) return `${head}. Its room tone could not be compared: ${s.unsure}. Listen at its joins.`;
  const room = s.roomDb === null ? "" : `, room tone ${db(s.roomDb)}`;
  if (s.main) return `${head}${room}. Most of the chapter; the others are compared with it.`;
  if (s.warning) return `${head}${room}. Check: ${s.warning}.`;
  return `${head}${room}. Its room tone matches the main session's (${Math.abs(s.levelDiffDb ?? 0).toFixed(1)} dB apart in level).`;
}

/** What a comparison found, in one line. */
export function matchSummary(scan: MatchScan): string {
  const n = scan.sessions.length;
  const warned = scan.sessions.filter((s) => s.warning).length;
  const unsure = scan.sessions.filter((s) => s.unsure).length;
  const sessions = n <= 1 ? "The chapter comes from one recording session." : `The chapter comes from ${n} recording sessions${warned ? `; ${warned} ${warned === 1 ? "differs" : "differ"} in room tone` : "; their room tone matches"}${unsure ? `; ${unsure} could not be compared` : ""}.`;
  const p = scan.pickups.length;
  const matched = scan.pickups.filter((x) => x.matched).length;
  const pickups = p === 0 ? "No pickups are placed in it." : `${p} placed ${p === 1 ? "pickup" : "pickups"}, ${matched} matched.`;
  return `${sessions} ${pickups}`;
}

/** The second either side of a pickup's piece, for hearing it with its joins. */
export function matchListenRange(pm: PickupMatch, rate: number, length: number): [number, number] {
  return [Math.max(0, pm.from - rate), Math.min(length, pm.to + rate)];
}
