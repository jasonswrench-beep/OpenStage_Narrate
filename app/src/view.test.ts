import { test } from "node:test";
import assert from "node:assert/strict";
import { clock, duration, fileHeadline, listenRange, sortFindings, worst } from "./view.ts";
import type { FileReport, Finding, Status } from "./types.ts";

const finding = (status: Status, region: [number, number] | null = null): Finding => ({
  rule_id: `r.${status}`,
  rule_title: status,
  status,
  file: "a.mp3",
  measured: null,
  measured_value: null,
  expected: "",
  action: "",
  region: region ? { start_seconds: region[0], end_seconds: region[1] } : null,
  note: null,
});

const file = (contents: string, checked_as: FileReport["checked_as"], statuses: Status[]): FileReport => ({
  file: "a",
  path: "a",
  file_bytes: 1,
  file_sha256: "",
  contents,
  sample_rate: 44100,
  channels: 1,
  duration_seconds: 9.5,
  rms_db: null,
  sample_peak_db: null,
  true_peak_db: null,
  noise_floor_db: null,
  head_seconds: null,
  tail_seconds: null,
  role: null,
  checked_as,
  findings: statuses.map((s) => finding(s)),
});

test("problems come first and the worst status wins", () => {
  const f = [finding("pass"), finding("not_applicable"), finding("warning"), finding("fail")];
  assert.deepEqual(sortFindings(f).map((x) => x.status), ["fail", "warning", "pass", "not_applicable"]);
  assert.equal(worst(f), "fail");
  assert.equal(worst([finding("pass"), finding("not_applicable")]), "pass");
});

test("a file's headline says what it is and where it stands", () => {
  assert.equal(fileHeadline(file("MP3", "delivery", ["pass", "pass"])), "Passes every machine check for ACX.");
  assert.equal(fileHeadline(file("MP3", "delivery", ["fail", "warning", "warning"])), "1 failed, 2 warnings.");
  assert.match(fileHeadline(file("WAV", "master", ["pass"])), /^Lossless master: its levels and spacing pass\. Export it as MP3/);
  assert.match(fileHeadline(file("WAV", "master", ["review_required"])), /^Lossless master: 1 to review\. Its MP3 must be checked too/);
  assert.match(fileHeadline(file("not audio this program reads", "delivery", ["fail"])), /^Not a file this program can check/);
});

test("times and listening ranges", () => {
  assert.equal(clock(3.24), "0:03.2");
  assert.equal(clock(75.5), "1:15.5");
  assert.equal(duration(9.5), "9.5 s");
  assert.equal(duration(3725), "1:02:05");
  assert.deepEqual(listenRange(finding("fail", [0.2, 0.4])), { start: 0, end: 2 });
  assert.deepEqual(listenRange(finding("fail", [10, 12])), { start: 9, end: 13 });
  assert.equal(listenRange(finding("fail")), null);
});
