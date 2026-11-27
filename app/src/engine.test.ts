import { test } from "node:test";
import assert from "node:assert/strict";
import { db, selfTestWords, type EngineCheck } from "./engine.ts";

const check = (passed: boolean): EngineCheck => ({
  engineVersion: "0.0.1",
  libraries: [],
  selfTest: { expectedRmsDb: -20, measuredRmsDb: -20.000004, expectedPeakDb: -16.9897, measuredPeakDb: -16.98971, passed },
});

test("levels show two decimals and a real minus sign", () => {
  assert.equal(db(-20.000004), "−20.00 dB");
  assert.equal(db(0), "0.00 dB");
});

test("the self-test sentence says whether it passed, in words", () => {
  assert.match(selfTestWords(check(true)), /^The audio engine works: a test tone measured −20\.00 dB RMS/);
  assert.match(selfTestWords(check(false)), /^The audio engine gave a wrong answer/);
});
