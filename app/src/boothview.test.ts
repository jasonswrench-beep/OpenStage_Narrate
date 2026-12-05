import { test } from "node:test";
import assert from "node:assert/strict";
import { actionFor, assign, audioFor, clock, db, DEFAULT_KEYS, formatWords, headroomWords, isTyping, keyLabel, levelWords, markWords, meterFraction, newTrail, passageAt, readKeys, stateWords, takeWords, trailAdd, trailColumns, trailQuietSeconds, trailWords } from "./boothview.ts";
import type { BoothView, DeviceInfo, Levels, Manifest, Take } from "./booktypes.ts";

const levels = (l: Partial<Levels>): Levels => ({ state: "idle", peak_db: -12, rms_db: -24, clipped: 0, take_peak_db: -200, monitoring: false, recorded_frames: 0, written_frames: 0, recorded_seconds: 0, overrun_frames: 0, interrupted: null, ...l });
const device: DeviceInfo = { host: "WASAPI", name: "USB Microphone", device_rate: 48000, device_channels: 2, sample_format: "I16", channel: 1 };
const booth = (b: Partial<BoothView>): BoothView => ({ armed: device, monitorProblem: null, take: null, levels: levels({}), ended: null, inputLost: null, settings: { input: null, channel: 1, bits: 24, output: null }, room: null, ...b });

test("the take's waveform: one column per tenth of a second, no peak lost, a new take starts again", () => {
  const t = newTrail();
  trailAdd(t, "t-1", 0, -20);
  assert.deepEqual(t.peaks, [-20]);
  trailAdd(t, "t-1", 0.05, -10); // the same tenth: the higher peak stays
  assert.deepEqual(t.peaks, [-10]);
  trailAdd(t, "t-1", 0.35, -30); // a slow read covers three more columns
  assert.deepEqual(t.peaks, [-10, -30, -30, -30]);
  trailAdd(t, "t-1", 0.35, -6); // paused or read twice: no new column, the peak is kept
  assert.deepEqual(t.peaks, [-10, -30, -30, -6]);
  trailAdd(t, "t-1", 0.4, -Infinity);
  assert.deepEqual(t.peaks, [-10, -30, -30, -6, -200]);
  assert.deepEqual(trailColumns(t, 2), [0.9, 0]);
  assert.equal(trailColumns(t, 100).length, 5);
  trailAdd(t, "t-2", 0, -40);
  assert.deepEqual(t.peaks, [-40]);
});

test("the waveform in words: waiting, sound, and a take with nothing reaching it", () => {
  const t = newTrail();
  assert.equal(trailWords(t), "Waiting for the first sound of the take.");
  trailAdd(t, "t-1", 0, -12);
  trailAdd(t, "t-1", 2, -12);
  assert.equal(trailWords(t), "Sound is reaching the take.");
  trailAdd(t, "t-1", 6.9, -80); // a pause shorter than five seconds is not reported
  assert.equal(trailQuietSeconds(t), 4.9);
  assert.equal(trailWords(t), "Sound is reaching the take.");
  trailAdd(t, "t-1", 7.5, -80);
  assert.match(trailWords(t), /^Nothing louder than −45\.0 dBFS for the last 5 seconds\. If you are reading, check that the microphone is on/);
  trailAdd(t, "t-1", 7.6, -15);
  assert.equal(trailWords(t), "Sound is reaching the take.");
});

test("levels, times and headroom in words", () => {
  assert.equal(db(-12.345), "−12.3 dBFS");
  assert.equal(db(-200), "silence");
  assert.equal(meterFraction(-60), 0);
  assert.equal(meterFraction(0), 1);
  assert.equal(meterFraction(-30), 0.5);
  assert.equal(clock(83.44), "1:23.4");
  assert.equal(clock(3723.4), "1:02:03.4");
  assert.equal(headroomWords(-4.21), "Highest peak −4.2 dBFS, 4.2 dB of headroom.");
  assert.match(headroomWords(0), /no headroom left/);
  assert.equal(levelWords(levels({ clipped: 3 })), "Peak −12.0 dBFS. Level −24.0 dB. Clipping: 3 sample(s) at full scale.");
});

test("every state is said in words", () => {
  assert.match(stateWords(null), /^Not listening/);
  assert.equal(stateWords(booth({})), "Listening, not recording.");
  assert.equal(stateWords(booth({ take: { id: "t-1", kind: "reading", section: "s-1" }, levels: levels({ state: "recording" }) })), "Recording this section.");
  assert.equal(stateWords(booth({ take: { id: "t-1", kind: "room_tone", section: null }, levels: levels({ state: "paused", recorded_seconds: 12.34 }) })), "Paused at 0:12.3 (recording room tone).");
});

test("the capture format is labelled where it differs from the project", () => {
  const w = formatWords(device, 24, 44100);
  assert.equal(w[0], "USB Microphone: 48,000 Hz, 2 channel(s), 16-bit samples.");
  assert.equal(w[1], "Takes keep channel 2 as mono, 24-bit WAV at 48,000 Hz.");
  assert.match(w[2]!, /project's rate is 44,100 Hz/);
  assert.match(w[3]!, /holds 16-bit detail/);
  assert.equal(formatWords({ ...device, device_rate: 44100, sample_format: "F32" }, 24, 44100).length, 2);
});

const take = (t: Partial<Take>): Take => ({ id: "t-1", kind: "reading", section: "s-1", revision: "rev-1", file: "takes/t-1.wav", started: "2026-11-27T14:03:22.5Z", device, sample_rate: 48000, bits: 24, frames: 48000 * 65, status: { state: "complete" }, anchors: [], marks: [], discarded: false, ...t });

test("takes, marks and the way between text and audio", () => {
  assert.equal(takeWords(take({}), 1), "Take 1, 2026-11-27 14:03 UTC, 1:05.0, complete.");
  assert.match(takeWords(take({ status: { state: "interrupted", reason: "The input stopped" }, discarded: true }), 2), /interrupted: The input stopped, set aside\.$/);
  assert.equal(markWords({ frame: 48000 * 42, kind: "issue", note: "" }, 48000), "Issue marked at 0:42.0");
  const a = take({ id: "t-1", anchors: [{ block: "b-1", frame: 0 }, { block: "b-2", frame: 96000 }] });
  const b = take({ id: "t-2", anchors: [{ block: "b-2", frame: 4800 }], discarded: true });
  const m = { takes: [a, b] } as unknown as Manifest;
  assert.deepEqual(audioFor(m, "b-2"), { take: a, frame: 96000 }, "a set-aside take is skipped");
  assert.equal(audioFor(m, "b-9"), null);
  assert.equal(passageAt(a, 100000), "b-2");
  assert.equal(passageAt(a, 95999), "b-1");
});

test("keys: defaults, changes, collisions and typing", () => {
  assert.equal(actionFor(DEFAULT_KEYS, "R"), "record");
  const k = assign(DEFAULT_KEYS, "next", "PageDown");
  assert.ok(typeof k !== "string");
  assert.equal(actionFor(k, "PageDown"), "next");
  const k2 = assign(k, "mark", "PageDown");
  assert.ok(typeof k2 !== "string");
  assert.equal(k2.next, "", "a key does one thing");
  assert.match(assign(DEFAULT_KEYS, "stop", "Tab") as string, /cannot be given an action/);
  assert.equal(readKeys('{"record":"F9","pause":"F9"}').pause, "p", "a repeated key falls back to the default");
  assert.equal(readKeys('{"record":"Enter"}').record, "r", "reserved keys are refused");
  assert.equal(readKeys("not json").stop, "s");
  assert.equal(keyLabel("PageDown"), "Page Down");
  assert.equal(keyLabel(" "), "Space");
  assert.equal(isTyping({ tagName: "INPUT", type: "text" }), true);
  assert.equal(isTyping({ tagName: "TEXTAREA" }), true);
  assert.equal(isTyping({ tagName: "INPUT", type: "checkbox" }), false);
  assert.equal(isTyping({ tagName: "P", isContentEditable: false }), false);
  assert.equal(isTyping({ tagName: "DIV", isContentEditable: true }), true);
});
