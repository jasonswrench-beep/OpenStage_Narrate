import { test } from "node:test";
import assert from "node:assert/strict";
import { clock, coverWords, db, hzWords, humWords, parseClock, deliveryPreset, roomStageWords, issueWords, measuredWords, planWords, presetStages, presetWords, progressWords, readyWords, stateWords } from "./deliverview.ts";
import type { AssetList, MasterRow } from "./booktypes.ts";

const row = (extra: Partial<MasterRow> = {}): MasterRow => ({ section: "s-2", heading: "Chapter One", role: "chapter", state: "current", master: null, preset: "Delivery", choice: null, trimDb: 0, hasEdit: true, seconds: 600, rate: 48000, ...extra });
const list = (extra: Partial<AssetList> = {}): AssetList => ({ listening: [], samples: [], problems: [], warnings: [], confirmations: [], cover: [], book_signoff: null, ...extra });

test("levels and lengths read as people say them", () => {
  assert.equal(db(-20.04), "−20.0 dB");
  assert.equal(db(18.21), "+18.2 dB");
  assert.equal(db(0.01), "0.0 dB");
  assert.equal(db(-4, "dBFS"), "−4.0 dBFS");
  assert.equal(clock(247), "4:07");
  assert.equal(clock(3750), "1:02:30");
});

test("a cover that stops the package is said to fail, not to warn", () => {
  assert.equal(coverWords({ status: "fail", words: "1600 × 2400 pixels is not square" }), "Fails: 1600 × 2400 pixels is not square");
  assert.equal(coverWords({ status: "warning", words: "the file does not say" }), "Warning: the file does not say");
  assert.equal(coverWords({ status: "review_required", words: "look: Text is sharp." }), "Look: Text is sharp.");
  assert.equal(coverWords({ status: "pass", words: "300 dpi" }), "Passes: 300 dpi");
});

test("a master's state is said in words, never colour alone", () => {
  assert.equal(stateWords(row()), "Mastered, matches its edit");
  assert.equal(stateWords(row({ state: "stale" })), "Changed since it was mastered: master it again");
  assert.equal(stateWords(row({ state: "none" })), "Not mastered yet");
  assert.equal(stateWords(row({ hasEdit: false })), "No recording yet");
  const m = { id: "ma-1", section: "s-2", file: "masters/x.wav", edit_revision: 0, text_revision: null, preset: null, source: "", sample_rate: 48000, frames: 1, sha256: "", rendered_at: "", measured: { rms_db: -20, sample_peak_db: -6.5, noise_floor_db: null } };
  assert.equal(measuredWords(row({ master: m })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone not measured cleanly.");
  // Noise reduction (7b.01): a change to the voice needs listening; stages that could not run are said.
  const nr = { ...deliveryPreset("Home", ""), noise_reduction: { reduction_db: 12 }, expander: null };
  const reduced = { ...m, preset: nr, room_tone: "t-3", voice_change_db: -1.6, measured: { rms_db: -20, sample_peak_db: -6.5, noise_floor_db: -66 } };
  assert.equal(measuredWords(row({ master: reduced })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone −66.0 dB. Needs listening: the noise reduction turned the voice down by 1.6 dB.");
  assert.equal(measuredWords(row({ master: { ...reduced, voice_change_db: -0.3 } })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone −66.0 dB.");
  assert.match(measuredWords(row({ master: { ...reduced, room_tone: null, voice_change_db: null } })), /did not run: there was no approved room tone/);
});

test("presets: the delivery starting point and its stages in order", () => {
  const p = deliveryPreset("Delivery", "N. Reader");
  assert.deepEqual(presetStages(p), ["high_pass", "gain", "limiter"]);
  assert.equal(presetWords(p), "high-pass 80 Hz, gain 0.0 dB, limiter at −4.0 dBFS");
  const home = { ...p, noise_reduction: { reduction_db: 12 }, expander: { above_room_tone_db: 6, ratio: 2, range_db: 6, release_ms: 150 } };
  assert.deepEqual(presetStages(home), ["high_pass", "noise_reduction", "expander", "gain", "limiter"]);
  assert.equal(presetWords(home), "high-pass 80 Hz, noise reduction up to −12.0 dB, expander 2:1 from 6 dB above the room tone, up to −6.0 dB, gain 0.0 dB, limiter at −4.0 dBFS");
});

test("the suggested level says what needs a person", () => {
  const w = planWords({ trim_db: 18.2, expected_rms_db: -20, limiting_db: 0, expected_floor_db: -67, attention: ["no clear room tone was found"], floor_before_db: null, room_tone: null, voice_change_db: null, hum_removed_hz: [], hum_looked_for: false }, 0);
  assert.equal(w[0], "Suggested level trim +18.2 dB (now 0.0 dB): about −20.0 dB RMS.");
  assert.equal(w[1], "The limiter will not need to act.");
  assert.equal(w[3], "Needs you: no clear room tone was found.");
  // With noise reduction: the room tone before and after, and how much the voice changed.
  const n = planWords({ trim_db: 15.3, expected_rms_db: -20, limiting_db: 0, expected_floor_db: -62, attention: [], floor_before_db: -55, room_tone: "t-3", voice_change_db: -0.02, hum_removed_hz: [], hum_looked_for: false }, 0);
  assert.equal(n[2], "Room tone as recorded: −55.0 dB; after noise reduction and the level change: about −62.0 dB.");
  assert.equal(n[3], "The noise reduction changed the voice's own level by 0.0 dB.");
});

test("readiness, progress and issues", () => {
  assert.match(readyWords(list(), false), /not installed/);
  assert.match(readyWords(list({ problems: ["x"] }), true), /1 thing\(s\) stop/);
  assert.match(readyWords(list({ confirmations: [{ item: "cover", what: "", by: null, out_of_date: false }] }), true), /marked incomplete/);
  assert.match(readyWords(list(), true), /^Ready/);
  // Everything confirmed, but the book's approval does not stand: never "Ready", and it says why.
  const stale = readyWords(list({ book_signoff: "the book's signoff no longer stands: Chapter One has been edited since it was signed off" }), true);
  assert.doesNotMatch(stale, /Ready/);
  assert.match(stale, /marked incomplete\. The book's signoff no longer stands: Chapter One has been edited/);
  assert.match(stale, /approve the book in Proof-listening/);
  const both = readyWords(list({ book_signoff: "the book has not been signed off", confirmations: [{ item: "cover", what: "", by: null, out_of_date: false }] }), true);
  assert.match(both, /1 thing\(s\) still need you to confirm them\. The book has not been signed off/);
  assert.equal(progressWords(50, 200, "02 Chapter One.mp3"), "25 percent: 02 Chapter One.mp3.");
  assert.equal(issueWords({ file: "02 Chapter One.mp3", section: "s-2", status: "fail", rule_id: "acx.file.rms", words: "RMS level: −26.1 dB", file_seconds: 0, edit_frame: 0 }), "Fails. 02 Chapter One.mp3 at 0:00: RMS level: −26.1 dB");
});

test("a time written by a person", () => {
  assert.equal(parseClock("4:07"), 247);
  assert.equal(parseClock("1:02:30.5"), 3750.5);
  assert.equal(parseClock(" 95 "), 95);
  assert.equal(parseClock("4:x7"), null);
  assert.equal(parseClock(""), null);
});
test("hum removal (7b.07): the stage, the frequencies in words, none found, and when it could not run", () => {
  const p = { ...deliveryPreset("Home", ""), remove_hum: true };
  assert.deepEqual(presetStages(p), ["hum", "high_pass", "gain", "limiter"]);
  assert.equal(presetWords(p), "mains hum removed where the room tone has it, high-pass 80 Hz, gain 0.0 dB, limiter at −4.0 dBFS");
  assert.equal(hzWords(59.996), "60");
  assert.equal(hzWords(119.83), "119.8");
  assert.equal(humWords([59.996, 119.99, 179.99, 239.98, 299.98, 419.97], "removed"), "Mains hum found in the room tone, removed at 60, 120, 180, 240, 300 and 420 Hz only.");
  assert.equal(humWords([49.9], "to be removed"), "Mains hum found in the room tone, to be removed at 49.9 Hz only.");
  assert.equal(humWords([], "removed"), "No mains hum loud enough to matter was found in the room tone, so the hum removal changes nothing.");
  assert.equal(roomStageWords(p), "hum removal");
  assert.equal(roomStageWords({ ...p, noise_reduction: { reduction_db: 12 }, expander: { above_room_tone_db: 6, ratio: 2, range_db: 6, release_ms: 150 } }), "hum removal, noise reduction and expander");
  assert.equal(roomStageWords(deliveryPreset("D", "")), "");
  const m = { id: "ma-1", section: "s-2", file: "masters/x.wav", edit_revision: 0, text_revision: null, preset: p, source: "", sample_rate: 48000, frames: 1, sha256: "", rendered_at: "", measured: { rms_db: -20, sample_peak_db: -6.5, noise_floor_db: -66 } };
  assert.equal(measuredWords(row({ master: { ...m, room_tone: "t-3", hum_removed_hz: [60, 120] } })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone −66.0 dB. Mains hum found in the room tone, removed at 60 and 120 Hz only.");
  assert.equal(measuredWords(row({ master: { ...m, room_tone: "t-3" } })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone −66.0 dB. No mains hum loud enough to matter was found in the room tone, so the hum removal changes nothing.");
  assert.equal(measuredWords(row({ master: { ...m, room_tone: null } })), "Level −20.0 dB RMS, peak −6.5 dBFS, room tone −66.0 dB. The hum removal did not run: there was no approved room tone at this chapter's rate.");
  const plan = { trim_db: 1, expected_rms_db: -20, limiting_db: 0, expected_floor_db: -70, attention: [], floor_before_db: null, room_tone: "t-3", voice_change_db: null, hum_removed_hz: [60, 120, 180], hum_looked_for: true };
  assert.ok(planWords(plan, 0).includes("Mains hum found in the room tone, to be removed at 60, 120 and 180 Hz only."));
  assert.ok(planWords({ ...plan, hum_removed_hz: [] }, 0).includes("No mains hum loud enough to matter was found in the room tone, so the hum removal changes nothing."));
  assert.ok(!planWords({ ...plan, hum_looked_for: false, hum_removed_hz: [] }, 0).some((w) => w.includes("hum")));
});

test("equalisation (7b.08): in the preset's words and stages, and read from the editor's fields", async () => {
  const { eqFromFields, eqWords } = await import("./deliverview.ts");
  const p = { ...deliveryPreset("Home", ""), eq: [{ shape: "low_shelf" as const, hz: 150, gain_db: -2, q: 1 }, { shape: "peak" as const, hz: 2800, gain_db: 1.5, q: 2 }] };
  assert.deepEqual(presetStages(p), ["high_pass", "eq", "gain", "limiter"]);
  assert.equal(presetWords(p), "high-pass 80 Hz, equalisation low shelf 150 Hz −2.0 dB, peak 2800 Hz +1.5 dB (width 2), gain 0.0 dB, limiter at −4.0 dBFS");
  assert.equal(eqWords([{ shape: "high_shelf", hz: 6000, gain_db: 3, q: 1 }]), "high shelf 6000 Hz +3.0 dB");
  const off = { shape: "off", hz: "", gain: "", q: "" };
  assert.deepEqual(eqFromFields([{ shape: "low_shelf", hz: "150", gain: "-2", q: "" }, off, { shape: "peak", hz: "2800", gain: "1.5", q: "2" }, off, off]), p.eq);
  assert.deepEqual(eqFromFields([off, off, off, off, off]), []);
  assert.equal(eqFromFields([{ shape: "peak", hz: "10", gain: "3", q: "1" }]), "Band 1: its frequency is 20 to 20000 Hz.");
  assert.equal(eqFromFields([off, { shape: "peak", hz: "1000", gain: "20", q: "1" }]), "Band 2: its gain is −15 to +15 dB.");
  assert.equal(eqFromFields([{ shape: "peak", hz: "1000", gain: "3", q: "0.1" }]), "Band 1: its width (Q) is 0.3 to 10.");
  assert.deepEqual(eqFromFields([{ shape: "high_shelf", hz: "6000", gain: "2", q: "0.1" }]), [{ shape: "high_shelf", hz: 6000, gain_db: 2, q: 1 }], "a shelf's width is not used");
  assert.deepEqual(presetStages({ ...p, eq: [] }), ["high_pass", "gain", "limiter"]);
});
