// The words of the Deliver panel (checklist phase 07): what a master's state, a preset, the suggested level, the
// package's readiness, progress and an issue are, in plain words. No page here, so it is tested under Node.

import type { AssetList, DeliveryIssue, EqBand, EqShape, MasterRow, Plan, Preset, Stage } from "./booktypes.ts";

/** A level in dB, with a real minus sign and one decimal. */
export function db(x: number, unit = "dB"): string {
  const s = Math.abs(x) < 0.05 ? "0.0" : x.toFixed(1).replace("-", "−");
  return `${x > 0.05 ? "+" : ""}${s} ${unit}`;
}

/** One line about the cover: what it is, in a word, and the words themselves. */
export function coverWords(c: AssetList["cover"][number]): string {
  const word = { pass: "Passes", fail: "Fails", warning: "Warning", review_required: "Look", not_applicable: "Not applicable" }[c.status];
  return `${word}: ${c.words.replace(/^look: /, "")}`;
}

/** A length as minutes and seconds ("4:07"), or hours ("1:02:30"). */
export function clock(seconds: number): string {
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** Reads a time as a person writes it ("4:07", "1:02:30.5", "95"), in seconds; null if it is not one. */
export function parseClock(text: string): number | null {
  const parts = text.trim().split(":");
  if (parts.length > 3 || parts.some((p) => !/^\d+(\.\d+)?$/.test(p))) return null;
  return parts.reduce((s, p) => s * 60 + Number(p), 0);
}

export function stateWords(r: MasterRow): string {
  if (!r.hasEdit) return "No recording yet";
  switch (r.state) {
    case "current":
      return "Mastered, matches its edit";
    case "stale":
      return "Changed since it was mastered: master it again";
    default:
      return "Not mastered yet";
  }
}

/** What the file measured, in a line. */
export function measuredWords(r: MasterRow): string {
  const m = r.master?.measured;
  if (!m) return "";
  const floor = m.noise_floor_db === null ? "room tone not measured cleanly" : `room tone ${db(m.noise_floor_db)}`;
  const voice = r.master?.voice_change_db;
  const changed = voice !== null && voice !== undefined && -voice > AUDIBLE_VOICE_CHANGE_DB ? ` Needs listening: the noise reduction turned the voice down by ${(-voice).toFixed(1)} dB.` : "";
  const p = r.master?.preset;
  const roomStages = p ? roomStageWords(p) : "";
  const skipped = roomStages && !r.master?.room_tone ? ` The ${roomStages} did not run: there was no approved room tone at this chapter's rate.` : "";
  const hum = p?.remove_hum && r.master?.room_tone ? ` ${humWords(r.master.hum_removed_hz ?? [], "removed")}` : "";
  return `Level ${db(m.rms_db)} RMS, peak ${db(m.sample_peak_db, "dBFS")}, ${floor}.${hum}${changed}${skipped}`;
}

/** The stages of a preset set from the room tone, in words ("hum removal and noise reduction"); empty if none. */
export function roomStageWords(p: Preset): string {
  const s = [p.remove_hum && "hum removal", p.noise_reduction && "noise reduction", p.expander && "expander"].filter((x): x is string => typeof x === "string");
  return s.length <= 1 ? (s[0] ?? "") : `${s.slice(0, -1).join(", ")} and ${s[s.length - 1]}`;
}

/** A frequency as people say it: whole hertz when it is within a twentieth of one, else to a tenth. */
export function hzWords(hz: number): string {
  const tenth = Math.round(hz * 10) / 10;
  return Number.isInteger(tenth) ? String(tenth) : tenth.toFixed(1);
}

/** The hum removed (or to be removed: `verb`), or that none was found (7b.07). */
export function humWords(hz: number[], verb: "removed" | "to be removed"): string {
  if (hz.length === 0) return "No mains hum loud enough to matter was found in the room tone, so the hum removal changes nothing.";
  const list = hz.map(hzWords);
  const said = list.length === 1 ? list[0] : `${list.slice(0, -1).join(", ")} and ${list[list.length - 1]}`;
  return `Mains hum found in the room tone, ${verb} at ${said} Hz only.`;
}

/** The engine's working value (targets::AUDIBLE_VOICE_CHANGE_DB): a larger change to the voice needs listening. */
export const AUDIBLE_VOICE_CHANGE_DB = 1.0;

export const STAGE_WORDS: Record<Stage, string> = {
  hum: "Hum removal",
  high_pass: "High-pass",
  noise_reduction: "Noise reduction",
  expander: "Expander",
  eq: "Equalisation",
  compressor: "Compressor",
  de_esser: "De-esser",
  gain: "Gain and trim",
  limiter: "Limiter",
};

/** The stages a preset uses, in the order they run. */
export function presetStages(p: Preset): Stage[] {
  const out: Stage[] = [];
  if (p.remove_hum) out.push("hum");
  if (p.high_pass_hz) out.push("high_pass");
  if (p.noise_reduction) out.push("noise_reduction");
  if (p.expander) out.push("expander");
  if (p.eq?.some((b) => b.gain_db !== 0)) out.push("eq");
  if (p.compressor) out.push("compressor");
  if (p.de_esser) out.push("de_esser");
  out.push("gain");
  if (p.limiter) out.push("limiter");
  return out;
}

export function presetWords(p: Preset): string {
  const parts: string[] = [];
  if (p.remove_hum) parts.push("mains hum removed where the room tone has it");
  if (p.high_pass_hz) parts.push(`high-pass ${p.high_pass_hz} Hz`);
  if (p.noise_reduction) parts.push(`noise reduction up to ${db(-p.noise_reduction.reduction_db)}`);
  if (p.expander) parts.push(`expander ${p.expander.ratio}:1 from ${p.expander.above_room_tone_db} dB above the room tone, up to ${db(-p.expander.range_db)}`);
  if (p.eq?.length) parts.push(`equalisation ${eqWords(p.eq)}`);
  if (p.compressor) parts.push(`compressor ${p.compressor.ratio}:1 above ${db(p.compressor.threshold_db)}`);
  if (p.de_esser) parts.push(`de-esser from ${p.de_esser.frequency_hz} Hz, up to ${db(-p.de_esser.max_reduction_db)}`);
  parts.push(`gain ${db(p.gain_db)}`);
  if (p.limiter) parts.push(`limiter at ${db(p.limiter.ceiling_db, "dBFS")}`);
  return parts.join(", ");
}

export const EQ_SHAPE_WORDS: Record<EqShape, string> = { low_shelf: "low shelf", peak: "peak", high_shelf: "high shelf" };
/** The most bands of equalisation, as the engine allows. */
export const EQ_BANDS = 5;

/** Bands of equalisation in words: "low shelf 150 Hz −2.0 dB, peak 2800 Hz +1.5 dB". */
export function eqWords(bands: EqBand[]): string {
  return bands.map((b) => `${EQ_SHAPE_WORDS[b.shape]} ${Math.round(b.hz)} Hz ${db(b.gain_db)}${b.shape === "peak" && b.q !== 1 ? ` (width ${b.q})` : ""}`).join(", ");
}

/** The equalisation typed in the preset's editor, band by band ("off" leaves a band out), or what is wrong with it. */
export function eqFromFields(rows: { shape: string; hz: string; gain: string; q: string }[]): EqBand[] | string {
  const out: EqBand[] = [];
  for (const [i, r] of rows.entries()) {
    if (r.shape === "off") continue;
    const n = i + 1;
    if (!(r.shape in EQ_SHAPE_WORDS)) return `Band ${n}: choose its shape, or off.`;
    const hz = Number(r.hz.trim()), gain = Number(r.gain.trim()), q = r.q.trim() === "" ? 1 : Number(r.q.trim());
    if (r.hz.trim() === "" || !Number.isFinite(hz) || hz < 20 || hz > 20000) return `Band ${n}: its frequency is 20 to 20000 Hz.`;
    if (r.gain.trim() === "" || !Number.isFinite(gain) || Math.abs(gain) > 15) return `Band ${n}: its gain is −15 to +15 dB.`;
    if (r.shape === "peak" && (!Number.isFinite(q) || q < 0.3 || q > 10)) return `Band ${n}: its width (Q) is 0.3 to 10.`;
    out.push({ shape: r.shape as EqShape, hz, gain_db: gain, q: r.shape === "peak" ? q : 1 });
  }
  return out;
}

/** A starting preset for delivery to ACX: rumble removed, the level set by each chapter's trim, peaks held 1 dB
 * under ACX's −3 dBFS. */
export function deliveryPreset(name: string, narrator: string): Preset {
  return { name, narrator, setup: "", high_pass_hz: 80, noise_reduction: null, expander: null, compressor: null, de_esser: null, gain_db: 0, limiter: { ceiling_db: -4, release_ms: 100, lookahead_ms: 5 } };
}

export function planWords(p: Plan, current: number): string[] {
  const out = [`Suggested level trim ${db(p.trim_db)} (now ${db(current)}): about ${db(p.expected_rms_db)} RMS.`];
  out.push(p.limiting_db > 0.05 ? `The limiter will turn the loudest moment down by ${p.limiting_db.toFixed(1)} dB.` : "The limiter will not need to act.");
  if (p.floor_before_db !== null && p.expected_floor_db !== null) out.push(`Room tone as recorded: ${db(p.floor_before_db)}; after noise reduction and the level change: about ${db(p.expected_floor_db)}.`);
  else if (p.expected_floor_db !== null) out.push(`Room tone after the change: about ${db(p.expected_floor_db)}.`);
  if (p.hum_looked_for) out.push(humWords(p.hum_removed_hz, "to be removed"));
  if (p.voice_change_db !== null) out.push(`The noise reduction changed the voice's own level by ${db(p.voice_change_db)}.`);
  for (const a of p.attention) out.push(`Needs you: ${a}.`);
  return out;
}

export function readyWords(l: AssetList, encoderFound: boolean): string {
  const waiting = l.confirmations.filter((c) => !c.by).length;
  if (!encoderFound) return "The MP3 encoder is not installed, so the package cannot be made.";
  if (l.problems.length) return `${l.problems.length} thing(s) stop the package from being made.`;
  const missing: string[] = [];
  if (waiting) missing.push(`${waiting} thing(s) still need you to confirm them.`);
  // The same rule the package's check uses: only a standing approval of the book settles the spoken headings and the sound.
  if (l.book_signoff) missing.push(`${l.book_signoff.charAt(0).toUpperCase()}${l.book_signoff.slice(1)}, so the spoken headings and the sound are not settled: approve the book in Proof-listening, under Signoff.`);
  if (missing.length) return `The package can be made, but it will be marked incomplete. ${missing.join(" ")}`;
  return "Ready: nothing stops the package, everything is confirmed, and the book's approval stands.";
}

export function progressWords(done: number, total: number, file: string | null): string {
  const pct = total > 0 ? Math.floor((100 * done) / total) : 0;
  return `${pct} percent${file ? `: ${file}` : ""}.`;
}

export function issueWords(i: DeliveryIssue): string {
  const where = i.file ? `${i.file}${i.file_seconds !== null ? ` at ${clock(i.file_seconds)}` : ""}: ` : "The package: ";
  const what = i.status === "fail" ? "Fails" : i.status === "review_required" ? "Needs listening" : "Warning";
  return `${what}. ${where}${i.words}`;
}
