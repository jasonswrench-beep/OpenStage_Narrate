// The words of the Deliver panel (checklist phase 07): what a master's state, a preset, the suggested level, the
// package's readiness, progress and an issue are, in plain words. No page here, so it is tested under Node.

import type { AssetList, DeliveryIssue, MasterRow, Plan, Preset, Stage } from "./booktypes.ts";

/** A level in dB, with a real minus sign and one decimal. */
export function db(x: number, unit = "dB"): string {
  const s = Math.abs(x) < 0.05 ? "0.0" : x.toFixed(1).replace("-", "−");
  return `${x > 0.05 ? "+" : ""}${s} ${unit}`;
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
  const skipped = p && (p.noise_reduction || p.expander) && !r.master?.room_tone ? " The noise reduction and expander did not run: there was no approved room tone at this chapter's rate." : "";
  return `Level ${db(m.rms_db)} RMS, peak ${db(m.sample_peak_db, "dBFS")}, ${floor}.${changed}${skipped}`;
}

/** The engine's working value (targets::AUDIBLE_VOICE_CHANGE_DB): a larger change to the voice needs listening. */
export const AUDIBLE_VOICE_CHANGE_DB = 1.0;

export const STAGE_WORDS: Record<Stage, string> = {
  high_pass: "High-pass",
  noise_reduction: "Noise reduction",
  expander: "Expander",
  compressor: "Compressor",
  de_esser: "De-esser",
  gain: "Gain and trim",
  limiter: "Limiter",
};

/** The stages a preset uses, in the order they run. */
export function presetStages(p: Preset): Stage[] {
  const out: Stage[] = [];
  if (p.high_pass_hz) out.push("high_pass");
  if (p.noise_reduction) out.push("noise_reduction");
  if (p.expander) out.push("expander");
  if (p.compressor) out.push("compressor");
  if (p.de_esser) out.push("de_esser");
  out.push("gain");
  if (p.limiter) out.push("limiter");
  return out;
}

export function presetWords(p: Preset): string {
  const parts: string[] = [];
  if (p.high_pass_hz) parts.push(`high-pass ${p.high_pass_hz} Hz`);
  if (p.noise_reduction) parts.push(`noise reduction up to ${db(-p.noise_reduction.reduction_db)}`);
  if (p.expander) parts.push(`expander ${p.expander.ratio}:1 from ${p.expander.above_room_tone_db} dB above the room tone, up to ${db(-p.expander.range_db)}`);
  if (p.compressor) parts.push(`compressor ${p.compressor.ratio}:1 above ${db(p.compressor.threshold_db)}`);
  if (p.de_esser) parts.push(`de-esser from ${p.de_esser.frequency_hz} Hz, up to ${db(-p.de_esser.max_reduction_db)}`);
  parts.push(`gain ${db(p.gain_db)}`);
  if (p.limiter) parts.push(`limiter at ${db(p.limiter.ceiling_db, "dBFS")}`);
  return parts.join(", ");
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
