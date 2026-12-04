// Words, look-ups and keys for the recording booth, kept apart from the page so they can be tested without a window.
// Every state is said in words; colour only repeats it.

import type { BoothView, DeviceInfo, Levels, Manifest, Mark, Take, TakeStatus } from "./booktypes.ts";

/** Below this the meter shows nothing (dBFS). */
export const METER_FLOOR = -60;

/** A level as words: "−12.3 dBFS", or "silence" below the meter's floor. */
export function db(value: number, unit = "dBFS"): string {
  if (!Number.isFinite(value) || value <= -199) return "silence";
  return `${value < 0 ? "−" : ""}${Math.abs(value).toFixed(1)} ${unit}`;
}

/** Where a level sits on the meter, from 0 (the floor or quieter) to 1 (full scale). */
export function meterFraction(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, (value - METER_FLOOR) / -METER_FLOOR));
}

// ---- The take's waveform while recording ---------------------------------------------------------------------------
// One column per tenth of a second of the take, each the highest peak (dBFS) the meter read over that time, so the
// narrator sees the take arriving as it is recorded. The meter's peak is the highest since it was last read, so a slow
// read loses no peak: it is spread over every column it covers. Paused time adds nothing.

/** Columns per second of the take. */
export const TRAIL_RATE = 10;
/** Seconds of the take shown, the newest at the right. */
export const TRAIL_SECONDS = 30;
/** A peak below this (dBFS) counts as nothing reaching the take: under speech, above most quiet rooms. */
export const TRAIL_QUIET_DB = -45;
/** How long the take must stay that quiet before the booth says so. */
export const TRAIL_QUIET_SECONDS = 5;

export interface Trail {
  take: string | null;
  /** Highest peak per column, dBFS. */
  peaks: number[];
}

export function newTrail(): Trail {
  return { take: null, peaks: [] };
}

/** Adds what the meter read, at the take's recorded length; a new take starts a new trail. */
export function trailAdd(t: Trail, take: string, recordedSeconds: number, peakDb: number): void {
  if (t.take !== take) {
    t.take = take;
    t.peaks = [];
  }
  const peak = Number.isFinite(peakDb) ? peakDb : -200;
  const upTo = Math.max(0, Math.floor(recordedSeconds * TRAIL_RATE));
  if (t.peaks.length > 0) t.peaks[t.peaks.length - 1] = Math.max(t.peaks[t.peaks.length - 1]!, peak);
  else t.peaks.push(peak);
  while (t.peaks.length <= upTo) t.peaks.push(peak);
}

/** The last `count` columns as heights from 0 to 1 (the meter's scale), oldest first. */
export function trailColumns(t: Trail, count: number): number[] {
  return t.peaks.slice(Math.max(0, t.peaks.length - count)).map(meterFraction);
}

/** Seconds at the end of the take with nothing above the quiet level. */
export function trailQuietSeconds(t: Trail): number {
  let n = 0;
  for (let i = t.peaks.length - 1; i >= 0 && t.peaks[i]! < TRAIL_QUIET_DB; i--) n++;
  return n / TRAIL_RATE;
}

/** The waveform in words, for everyone and for a screen reader. */
export function trailWords(t: Trail): string {
  if (t.peaks.length === 0) return "Waiting for the first sound of the take.";
  const quiet = trailQuietSeconds(t);
  if (quiet >= TRAIL_QUIET_SECONDS) {
    return `Nothing louder than ${db(TRAIL_QUIET_DB)} for the last ${Math.floor(quiet)} seconds. If you are reading, check that the microphone is on and the right input is chosen.`;
  }
  return "Sound is reaching the take.";
}

/** A time in a take: "1:23.4", or "1:02:03.4" past an hour. */
export function clock(seconds: number): string {
  const s = Math.max(0, seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rest = (s % 60).toFixed(1).padStart(4, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${rest}` : `${m}:${rest}`;
}

export function frameClock(frame: number, rate: number): string {
  return clock(frame / Math.max(1, rate));
}

/** What the booth is doing, in words (the status line). */
export function stateWords(b: BoothView | null): string {
  if (!b?.armed) return "Not listening. Open the input to see its level.";
  const l = b.levels;
  if (!l || l.state === "idle") return "Listening, not recording.";
  const what = b.take?.kind === "room_tone" ? "room tone" : "this section";
  if (l.state === "paused") return `Paused at ${clock(l.recorded_seconds)} (recording ${what}).`;
  return `Recording ${what}.`;
}

/** The meter's numbers, in words. */
export function levelWords(l: Levels): string {
  const clip = l.clipped === 0 ? "No clipping." : `Clipping: ${l.clipped.toLocaleString("en-US")} sample(s) at full scale.`;
  return `Peak ${db(l.peak_db)}. Level ${db(l.rms_db, "dB")}. ${clip}`;
}

/** The highest peak in the take so far, and its headroom (the distance below 0 dBFS). */
export function headroomWords(peakDb: number): string {
  if (!Number.isFinite(peakDb) || peakDb <= -199) return "Nothing louder than silence yet.";
  if (peakDb >= -0.01) return `Highest peak ${db(peakDb)}: no headroom left; the take reached full scale.`;
  return `Highest peak ${db(peakDb)}, ${Math.abs(peakDb).toFixed(1)} dB of headroom.`;
}

const FORMAT_WORDS: Record<string, string> = { F32: "32-bit float", I32: "32-bit", I16: "16-bit", U16: "16-bit (unsigned)" };

/** What the input gives and what a take will hold, said plainly, with the project's rate where it differs. */
export function formatWords(d: DeviceInfo, bits: number, projectRate: number): string[] {
  const out = [
    `${d.name}: ${d.device_rate.toLocaleString("en-US")} Hz, ${d.device_channels} channel(s), ${FORMAT_WORDS[d.sample_format] ?? d.sample_format} samples.`,
    `Takes keep channel ${d.channel + 1} as mono, ${bits}-bit WAV at ${d.device_rate.toLocaleString("en-US")} Hz.`,
  ];
  if (d.device_rate !== projectRate)
    out.push(`The project's rate is ${projectRate.toLocaleString("en-US")} Hz. Takes keep the input's own rate, labelled; they are converted when the chapter is mastered.`);
  if (bits === 24 && (d.sample_format === "I16" || d.sample_format === "U16"))
    out.push("The input gives 16-bit samples, so a 24-bit take holds 16-bit detail. Choose 16 bits to say so in the file, or use an input that gives more.");
  return out;
}

export function statusWords(s: TakeStatus): string {
  switch (s.state) {
    case "recording":
      return "still recording";
    case "complete":
      return "complete";
    case "interrupted":
      return `interrupted: ${s.reason}`;
    case "recovered":
      return "recovered after the program stopped while recording";
  }
}

export function markWords(m: Mark, rate: number): string {
  const at = frameClock(m.frame, rate);
  switch (m.kind) {
    case "issue":
      return `Issue marked at ${at}${m.note ? `: ${m.note}` : ""}`;
    case "pause":
      return `Paused at ${at}`;
    case "overrun":
      return `Audio lost at ${at} (the computer fell behind). ${m.note}`;
  }
}

/** A take, in one line. */
export function takeWords(t: Take, index: number): string {
  const when = t.started.replace("T", " ").replace(/:\d\d(\.\d+)?Z$/, " UTC");
  const kind = t.kind === "room_tone" ? "Room tone" : `Take ${index}`;
  return `${kind}, ${when}, ${frameClock(t.frames, t.sample_rate)}, ${statusWords(t.status)}${t.discarded ? ", set aside" : ""}.`;
}

/** The section's reading takes, oldest first. */
export function takesOf(m: Manifest, section: string): Take[] {
  return m.takes.filter((t) => t.kind === "reading" && t.section === section);
}

export function roomToneTakes(m: Manifest): Take[] {
  return m.takes.filter((t) => t.kind === "room_tone");
}

/** The latest take (not set aside) that reads a passage, and where the passage starts in it. */
export function audioFor(m: Manifest, block: string): { take: Take; frame: number } | null {
  for (let i = m.takes.length - 1; i >= 0; i--) {
    const t = m.takes[i]!;
    if (t.discarded) continue;
    const a = t.anchors.find((x) => x.block === block);
    if (a) return { take: t, frame: a.frame };
  }
  return null;
}

/** The passage being read at a place in a take: the last anchor at or before it. */
export function passageAt(t: Take, frame: number): string | null {
  let best: { block: string; frame: number } | null = null;
  for (const a of t.anchors) if (a.frame <= frame && (!best || a.frame >= best.frame)) best = a;
  return best?.block ?? null;
}

// ---- Keys and pedals (4.07) --------------------------------------------------------------------------------------

export type Action = "record" | "pause" | "stop" | "mark" | "anchor" | "next" | "scroll";

export const ACTION_WORDS: Record<Action, string> = {
  record: "Record this section",
  pause: "Pause or carry on",
  stop: "Stop the take",
  mark: "Mark an issue",
  anchor: "Mark the passage in focus as starting now",
  next: "Go to the next passage and mark it as starting now",
  scroll: "Start or stop scrolling the text at a reading pace",
};

export const ACTIONS: Action[] = ["record", "pause", "stop", "mark", "anchor", "next", "scroll"];

export type Keys = Record<Action, string>;

/** Single letters by default; a pedal that sends a key (often Page Down or a letter) can be given any action. */
export const DEFAULT_KEYS: Keys = { record: "r", pause: "p", stop: "s", mark: "m", anchor: "a", next: "n", scroll: "t" };

/** The name of a key as stored: a letter in lower case, otherwise the browser's key name ("PageDown", "F9", " "). */
export function keyName(key: string): string {
  return key.length === 1 ? key.toLowerCase() : key;
}

/** A key as shown: "R", "Page Down", "Space". */
export function keyLabel(key: string): string {
  if (key === " ") return "Space";
  if (key.length === 1) return key.toUpperCase();
  return key.replace(/([a-z])([A-Z])/g, "$1 $2");
}

/** Keys that cannot be given an action: they are how the window is used by keyboard. */
export const RESERVED = new Set(["Tab", "Enter", "Escape", "Shift", "Control", "Alt", "Meta", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"]);

export function readKeys(raw: string | null): Keys {
  const keys = { ...DEFAULT_KEYS };
  try {
    const stored = JSON.parse(raw ?? "{}") as Partial<Record<string, unknown>>;
    for (const a of ACTIONS) {
      const k = stored[a];
      if (typeof k === "string" && k.length > 0 && !RESERVED.has(k)) keys[a] = keyName(k);
    }
  } catch {
    /* defaults */
  }
  // Two actions on one key would be ambiguous: keep the first, give the other its default if that is free.
  const seen = new Set<string>();
  for (const a of ACTIONS) {
    if (seen.has(keys[a])) keys[a] = Object.values(keys).includes(DEFAULT_KEYS[a]) ? "" : DEFAULT_KEYS[a];
    if (keys[a]) seen.add(keys[a]);
  }
  return keys;
}

/** Gives an action a key; an action that had the key loses it. Returns the new keys, or an error in words. */
export function assign(keys: Keys, action: Action, key: string): Keys | string {
  const k = keyName(key);
  if (RESERVED.has(k)) return `${keyLabel(k)} is how the window is used by keyboard, so it cannot be given an action.`;
  const next = { ...keys };
  for (const a of ACTIONS) if (next[a] === k) next[a] = "";
  next[action] = k;
  return next;
}

export function actionFor(keys: Keys, key: string): Action | null {
  const k = keyName(key);
  return ACTIONS.find((a) => keys[a] === k) ?? null;
}

/** True when a key press is typing (into a field, a note, a list), which the booth's keys must never take. */
export function isTyping(target: { tagName?: string; isContentEditable?: boolean; type?: string } | null): boolean {
  if (!target) return false;
  if (target.isContentEditable) return true;
  const tag = (target.tagName ?? "").toUpperCase();
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") return !["button", "checkbox", "radio", "range", "submit"].includes((target.type ?? "text").toLowerCase());
  return false;
}
