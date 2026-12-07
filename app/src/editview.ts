// Words, positions and keys for editing a section's audio, kept apart from the page so they can be tested without a
// window. Every place is said as a time and, where there is one, the passage being read there.

import type { Bleed, EditView, MarkLink, PassageLink, SegmentView } from "./booktypes.ts";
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

export function placeWords(p: Place, v: EditView, texts: Map<string, string>): string {
  const here = passageAt(v.links, p.at);
  const passage = here ? `, in passage ${here.index + 1} (“${opening(texts.get(here.link.block) ?? "")}”)` : "";
  const sel = p.sel ? ` Selected ${frameClock(p.sel[0], v.rate)} to ${frameClock(p.sel[1], v.rate)} (${seconds(p.sel[1] - p.sel[0], v.rate)}).` : " Nothing selected.";
  return `At ${frameClock(p.at, v.rate)} of ${frameClock(v.length, v.rate)}${passage}.${sel}`;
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
