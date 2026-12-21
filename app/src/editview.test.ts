import { test } from "node:test";
import assert from "node:assert/strict";
import { bandAt, bleedWords, follow, freqTicks, freqY, issueWords, joinAfter, joinBefore, joinNear, joins, lengthChangeWords, linkSummary, moveFor, nearestPause, passageAt, placeWords, parseSpectrogram, rippleWords, segmentAt, shade, snapSelection, spectroWords, zoom, MAX_REBUILD_SECONDS, REPAIR_KINDS, repairListenRange, repairRefusal, repairStillFits, clickListenRange, clicksByLoudness, loudnessWords, clickRepair, clickSummary, clicksToRepair, clickWords, CLICKS_SHOWN, plosiveSoftened, plosivesListed, plosiveSummary, plosivesToSoften, plosiveWords, breathLowerAmount, breathLowered, breathsToLower, breathSummary, breathWords } from "./editview.ts";
import type { Breath, BreathScan, Click, ClickScan, EditView, Plosive, PlosiveScan, SegmentView } from "./booktypes.ts";

const seg = (id: string, start: number, len: number, take: string | null, sourceStart: number, gainDb = 0): SegmentView => ({ id, start, len, take, sourceStart, roomTone: false, repair: false, softened: false, loweredDb: null, gainDb, fadeIn: 0, fadeOut: 0, crossfade: 0 });

// A 30-second chapter at 1 kHz: t-1 split at 10 s (not a join), then a cut at 20 s (a join) to t-1 later on.
const view: EditView = {
  section: "s-1",
  rate: 1000,
  length: 30_000,
  ripple: true,
  revision: 3,
  segments: [seg("g-1", 0, 10_000, "t-1", 0), seg("g-2", 10_000, 10_000, "t-1", 10_000), seg("g-3", 20_000, 10_000, "t-1", 25_000)],
  links: [
    { block: "b-1", position: 0, take: "t-1", review: null },
    { block: "b-2", position: 12_000, take: "t-1", review: null },
    { block: "b-3", position: 21_000, take: "t-1", review: "the audio this passage was linked to was cut or replaced: place it again" },
    { block: "b-4", position: null, take: null, review: null },
  ],
  marks: [],
  undo: "Delete 0:20.0 to 0:25.0",
  redo: null,
  undoCount: 1,
  repeatedRoomTone: [],
  roomTone: null,
  punch: null,
};

test("joins leave out splits, and the cursor moves between them", () => {
  assert.deepEqual(joins(view), [20_000]);
  assert.equal(joinAfter(view, 5000), 20_000);
  assert.equal(joinBefore(view, 25_000), 20_000);
  assert.equal(joinBefore(view, 15_000), null);
  assert.equal(joinNear(view, 19_990, 50)?.id, "g-3");
  assert.equal(segmentAt(view, 10_000)?.id, "g-2");
  assert.equal(segmentAt(view, 30_000)?.id, "g-3", "the very end belongs to the last piece");
  // A gain change between two pieces of the same take is a join.
  const gained = { ...view, segments: [seg("a", 0, 100, "t-1", 0), seg("b", 100, 100, "t-1", 100, -3)] };
  assert.deepEqual(joins(gained), [100]);
});

test("keys move the cursor and select", () => {
  const w = { from: 0, to: 30_000 };
  assert.deepEqual(moveFor("ArrowRight", false, false, { at: 1000, sel: null }, view, w), { at: 1100, sel: null });
  assert.deepEqual(moveFor("ArrowRight", true, true, { at: 1000, sel: null }, view, w), { at: 2000, sel: [1000, 2000] });
  assert.deepEqual(moveFor("ArrowLeft", true, true, { at: 2000, sel: [1000, 2000] }, view, w), { at: 1000, sel: null }, "back to the anchor: nothing selected");
  assert.deepEqual(moveFor("ArrowLeft", false, true, { at: 1000, sel: [1000, 2000] }, view, w), { at: 900, sel: [900, 2000] }, "the other end moves");
  assert.deepEqual(moveFor("End", true, false, { at: 0, sel: null }, view, w), { at: 30_000, sel: null });
  assert.deepEqual(moveFor("PageUp", false, false, { at: 3000, sel: null }, view, w), { at: 0, sel: null }, "kept inside the chapter");
  assert.deepEqual(moveFor("]", false, false, { at: 0, sel: null }, view, w), { at: 20_000, sel: null });
  assert.equal(moveFor("x", false, false, { at: 0, sel: null }, view, w), null);
});

test("zooming keeps the place under the cursor and stays inside the chapter", () => {
  const z = zoom({ from: 0, to: 30_000 }, 0.5, 15_000, view);
  assert.deepEqual(z, { from: 7500, to: 22_500 });
  assert.deepEqual(zoom({ from: 0, to: 30_000 }, 0.001, 0, view), { from: 0, to: 200 }, "no closer than a fifth of a second");
  assert.deepEqual(zoom(z, 10, 15_000, view), { from: 0, to: 30_000 });
  assert.deepEqual(follow({ from: 0, to: 1000 }, 5000, view), { from: 4100, to: 5100 });
});

test("the place in words, with its passage", () => {
  const texts = new Map([["b-2", "The lamplighter came down the hill at dusk, as always"]]);
  assert.equal(passageAt(view.links, 15_000)?.index, 1);
  assert.equal(placeWords({ at: 15_000, sel: [12_000, 14_500] }, view, texts), "At 0:15.0 of 0:30.0, in passage 2 (“The lamplighter came down the hill…”). Selected 0:12.0 to 0:14.5 (2.5 s).");
  // A selection under a second is told in hundredths (a click to repair).
  assert.match(placeWords({ at: 1_670, sel: [1_670, 1_680] }, view, texts), /^At 0:01\.67 of 0:30\.0.*Selected 0:01\.67 to 0:01\.68 \(10 ms\)\.$/);
  assert.equal(linkSummary(view), "2 of 4 passage(s) placed in the audio; 1 to check; 1 not marked in any take.");
  assert.match(rippleWords(false), /nothing after an edit moves/);
});

test("pickups, punch-ins and pauses in words", () => {
  assert.equal(lengthChangeWords(5000, 6200, 1000, true), "1.2 s longer than what it replaces; everything after it moves 1.2 s later.");
  assert.match(lengthChangeWords(5000, 6200, 1000, false), /cannot be accepted/);
  assert.equal(lengthChangeWords(5000, 4500, 1000, true), "500 ms shorter than what it replaces; everything after it moves 500 ms earlier.");
  assert.equal(bleedWords({ correlation: 0.05, level_db: -70, delay_frames: 0, audible: false }), "No cue was found in the new take's pre-roll.");
  assert.match(bleedWords({ correlation: 0.8, level_db: -40, delay_frames: 4800, audible: true }), /80%, about 40 dB down/);
  assert.equal(nearestPause([[1000, 1200], [5000, 5600]], 4000), 5300);
  assert.deepEqual(snapSelection([1300, 4000], [[1000, 1200], [5000, 5600]]), [1100, 5300]);
  assert.equal(issueWords({ take: "t-1", index: 0, kind: "issue", note: "", resolved: false, position: 12_340 }, 1000), "Issue at 0:12.3.");
  assert.equal(issueWords({ take: "t-1", index: 0, kind: "issue", note: "flubbed", resolved: true, position: null }, 1000), "Issue (its audio was cut out): flubbed. Dealt with.");
});

test("the spectrogram as sent, its shades and its frequency marks", () => {
  // Two bands (0–100 Hz, 100–4000 Hz), floor -127.5 dB, step 0.5 dB, two columns.
  const buf = new ArrayBuffer(4 + 3 * 4 + 8 + 4);
  const d = new DataView(buf);
  d.setUint32(0, 2, true);
  [0, 100, 4000].forEach((e, i) => d.setFloat32(4 + i * 4, e, true));
  d.setFloat32(16, -127.5, true);
  d.setFloat32(20, 0.5, true);
  new Uint8Array(buf, 24).set([0, 255, 55, 195]);
  const s = parseSpectrogram(buf);
  assert.equal(s.bands, 2);
  assert.deepEqual(s.edges, [0, 100, 4000]);
  assert.equal(s.columns, 2);
  assert.deepEqual([...s.data], [0, 255, 55, 195]);
  // The floor and anything quieter than the quiet end are white; 0 dB and anything louder than the loud end navy.
  assert.deepEqual(shade(0, s), [255, 255, 255]);
  assert.deepEqual(shade(55, s), [255, 255, 255]); // -100 dB
  assert.deepEqual(shade(195, s), [13, 27, 48]); // -30 dB
  assert.deepEqual(shade(255, s), [13, 27, 48]);
  assert.deepEqual(shade(125, s), [143, 169, 207]); // -65 dB, half way
  // Lowest band at the bottom.
  assert.equal(bandAt(2, 99, 100), 0);
  assert.equal(bandAt(2, 0, 100), 1);
  assert.equal(freqY(s.edges, 100, 100), 50);
  assert.equal(freqY(s.edges, 5000, 100), null);
  assert.deepEqual(freqTicks(s.edges, 100, 1).map((t) => t.label), ["100 Hz", "300 Hz", "1 kHz", "3 kHz"]);
  // 100 Hz is 50 rows up, 300 Hz 49.7: too close together for two labels 14 rows tall.
  assert.deepEqual(freqTicks(s.edges, 100).map((t) => t.label), ["100 Hz", "3 kHz"]);
  assert.match(spectroWords(true), /Selecting in either selects in both/);
});

test("a repair: what can be tried on a selection, where it is heard, and when a tried one no longer fits", () => {
  const r = 48000;
  assert.deepEqual(REPAIR_KINDS.map(([k]) => k), ["turn_down", "room_tone", "rebuild"]);
  assert.match(repairRefusal("turn_down", null, r, true)!, /^Select the stretch to repair/);
  assert.equal(repairRefusal("turn_down", [100, 90000], r, false), null);
  assert.equal(repairRefusal("rebuild", [1000, 1000 + MAX_REBUILD_SECONDS * r], r, true), null);
  assert.match(repairRefusal("rebuild", [1000, 1000 + MAX_REBUILD_SECONDS * r + 1], r, true)!, /up to 30 ms, and this selection is 30\.0 ms/);
  assert.match(repairRefusal("rebuild", [0, r], r, true)!, /this selection is 1\.0 s\. Select less/);
  assert.match(repairRefusal("room_tone", [0, r], r, false)!, /Record room tone in the booth first/);
  assert.equal(repairRefusal("room_tone", [0, r], r, true), null);
  assert.deepEqual(repairListenRange([r, 2 * r], r, 10 * r), [0, 4 * r]);
  assert.deepEqual(repairListenRange([9 * r, 9.5 * r], r, 10 * r), [7 * r, 10 * r]);
  const t = { sel: [10, 20] as [number, number], revision: 4 };
  assert.equal(repairStillFits(t, [10, 20], 4), true);
  assert.equal(repairStillFits(t, [10, 21], 4), false, "the selection moved");
  assert.equal(repairStillFits(t, [10, 20], 5), false, "the chapter was edited");
  assert.equal(repairStillFits(t, null, 4), false);
});

test("mouth clicks: in words, which are repaired, which a repair-all repairs, and where each is heard", () => {
  const r = 48_000;
  const c = (from: number, len: number, clear: boolean, loudnessDb = -27.4): Click => ({ from, to: from + len, strengthDb: 27.4, loudnessDb, clear });
  const [c1, c2, c3] = [c(80_160, 115, true), c(96_000, 70, false), c(200_000, 90, true)];
  const clicks = [c1, c2, c3];
  const scan: ClickScan = { revision: 7, clicks };
  const rebuilt = { ...seg("g-9", 80_160, 115, "t-9", 2880), repair: true };
  const segments = [seg("g-1", 0, 80_160, "t-1", 0), rebuilt, seg("g-2", 80_275, 300_000, "t-1", 80_275)];
  assert.equal(clickRepair(c1, segments)?.id, "g-9");
  assert.equal(clickRepair(c2, segments), null);
  assert.equal(clickWords(c1, 0, r, true), "Click 1 at 0:01.67, 2.4 ms, 27 dB under the speech around it; a rebuild is clearly cleaner. Repaired.");
  assert.equal(clickWords(c2, 1, r, false), "Click 2 at 0:02.00, 1.5 ms, 27 dB under the speech around it; a rebuild may not be cleaner here, so listen before keeping one. Not repaired.");
  assert.equal(clickSummary(scan, segments), "Found 3 clicks: 2 marked clearly cleaner, 1 to be judged by listening. 1 repaired.");
  assert.equal(clickSummary({ revision: 1, clicks: [] }, segments), "No mouth clicks found in this chapter.");
  assert.equal(clickSummary({ revision: 1, clicks: [c1] }, []), "Found 1 click: a rebuild is clearly cleaner for each. 0 repaired.");
  assert.match(clickSummary({ revision: 1, clicks: Array.from({ length: CLICKS_SHOWN + 1 }, (_, i) => c(i * 1000, 50, false)) }, []), /each to be judged by listening\. 0 repaired\. The 200 loudest are listed\.$/);
  // Loudest first, then by place; the engine's words for loudness.
  const ranked = clicksByLoudness([c(10, 50, true, -40), c(20, 50, true, -6), c(5, 50, true, -6)]);
  assert.deepEqual(ranked.map((k) => k.from), [5, 20, 10]);
  assert.equal(loudnessWords(3.6), "4 dB over the speech around it");
  assert.equal(loudnessWords(-0.2), "as loud as the speech around it");
  // Repair-all takes only the clearly cleaner ones not yet repaired.
  assert.deepEqual(clicksToRepair(scan, segments), [c3]);
  assert.deepEqual(clickListenRange(c1, r, 300_000), [32_160, 128_275]);
  assert.deepEqual(clickListenRange(c(100, 50, true), r, 20_000), [0, 20_000]);
});

test("plosives: in words, which are softened, which soften-all softens; a softening is not a click's repair", () => {
  const r = 48_000;
  const p = (from: number, len: number): Plosive => ({ from, to: from + len, strengthDb: 25.6, cutDb: 22.2 });
  const [p1, p2] = [p(47_400, 3480), p(172_200, 4440)];
  const scan: PlosiveScan = { revision: 3, plosives: [p1, p2] };
  const softened = { ...seg("g-9", 47_400, 3480, "t-9", 16_800), repair: true, softened: true };
  const segments = [seg("g-1", 0, 47_400, "t-1", 0), softened, seg("g-2", 50_880, 300_000, "t-1", 50_880)];
  assert.equal(plosiveSoftened(p1, segments)?.id, "g-9");
  assert.equal(plosiveSoftened(p2, segments), null);
  // A softened piece is not taken for a click's repair, nor a rebuilt one for a softening.
  assert.equal(clickRepair({ from: 48_000, to: 48_100, strengthDb: 20, loudnessDb: -30, clear: true }, segments), null);
  assert.equal(plosiveSoftened(p1, [{ ...softened, softened: false }]), null);
  assert.equal(plosiveWords(p1, 0, r, true), "Plosive 1 at 0:00.99, 73 ms, its low end 26 dB over the sound around it; softening turns it down by 22 dB. Softened.");
  assert.equal(plosiveWords(p2, 1, r, false), "Plosive 2 at 0:03.59, 93 ms, its low end 26 dB over the sound around it; softening turns it down by 22 dB. Not softened.");
  assert.equal(plosiveSummary(scan, segments), "Found 2 plosives: listen to each before and after. 1 softened.");
  assert.equal(plosiveSummary({ revision: 1, plosives: [] }, segments), "No plosives found in this chapter.");
  assert.equal(plosiveSummary({ revision: 1, plosives: [p1] }, []), "Found 1 plosive: listen to each before and after. 0 softened.");
  assert.deepEqual(plosivesToSoften(scan, segments), [p2]);
  // More than the list shows: the strongest, still in the chapter's order; the weakest are the ones left off.
  const many = Array.from({ length: CLICKS_SHOWN + 2 }, (_, i) => ({ ...p(i * 10_000, 3000), strengthDb: 10 + ((i * 7) % (CLICKS_SHOWN + 2)) }));
  const listed = plosivesListed(many);
  assert.equal(listed.length, CLICKS_SHOWN);
  assert.ok(listed.every((k, i) => i === 0 || k.from > listed[i - 1]!.from));
  assert.deepEqual(many.filter((k) => !listed.includes(k)).map((k) => k.strengthDb).sort(), [10, 11]);
  assert.match(plosiveSummary({ revision: 1, plosives: many }, []), /The 200 strongest are listed\.$/);
  assert.equal(plosivesListed([p1, p2]).length, 2);
});

test("breaths: in words, the loud ones flagged, which are lowered, which lower-all lowers, the amount", () => {
  const rate = 48000;
  const b1 = { from: 25440, to: 44400, levelDb: -48.2, speechDb: -36.4, loud: false };
  const b2 = { from: 394800, to: 419280, levelDb: -31.0, speechDb: -36.0, loud: true };
  const b3 = { from: 500000, to: 510000, levelDb: -50, speechDb: null, loud: false };
  const scan: BreathScan = { revision: 4, breaths: [b1, b2, b3] };
  // b1 lowered in two pieces either side of a join; b2 and b3 not.
  const segments = [seg("a", 0, 30000, "t-1", 0), { ...seg("b", 30000, 10000, "t-1", 30000), loweredDb: 6 }, { ...seg("c", 40000, 4400, "t-2", 0), loweredDb: 6 }, seg("d", 44400, 600000, "t-2", 4400)];
  assert.equal(breathLowered(b1, segments)?.id, "b");
  assert.equal(breathLowered(b2, segments), null);
  assert.equal(breathWords(b1, 0, rate, 6), "Breath 1 at 0:00.53, 395 ms, at \u221248 dB against the speech around it at \u221236 dB. Lowered by 6 dB.");
  assert.equal(breathWords(b2, 1, rate, null), "Breath 2 at 0:08.23, 510 ms, at \u221231 dB against the speech around it at \u221236 dB. Louder than the speech around it. Not lowered.");
  assert.equal(breathWords(b3, 2, rate, null), "Breath 3 at 0:10.42, 208 ms, at \u221250 dB with no speech near it. Not lowered.");
  assert.equal(breathSummary(scan, segments), "Found 3 breaths: listen to each before and after. 1 louder than the speech around it. 1 lowered.");
  assert.equal(breathSummary({ revision: 4, breaths: [b1] }, []), "Found 1 breath: listen to each before and after. None is louder than the speech around it. 0 lowered.");
  assert.equal(breathSummary({ revision: 4, breaths: [] }, []), "No breaths found in this chapter.");
  assert.deepEqual(breathsToLower(scan, segments), [b2, b3]);
  assert.equal(breathLowerAmount("6"), 6);
  assert.equal(breathLowerAmount(" 12.5 "), 12.5);
  for (const bad of ["", "0", "-3", "41", "six"]) assert.equal(breathLowerAmount(bad), "Lower breaths by 1 to 40 dB.");
});

test("pickups and sessions (7b.08): how a pickup differs, what is suggested or kept, and each session's room tone", async () => {
  const { matchListenRange, matchSummary, matchWords, sessionWords, toneWords } = await import("./editview.ts");
  const suggestion = { gainDb: 4.5, eq: [{ shape: "low_shelf" as const, hz: 150, gain_db: -6.8, q: 1 }, { shape: "peak" as const, hz: 2800, gain_db: 3.7, q: 1 }], levelBeforeDb: 1.31, toneBeforeDb: [-1, 2, 3.6, 5.7, 3.6], toneAfterDb: [-0.02, -0.01, 0.13, 0.03, -0.16], pickupSpeechSeconds: 1.5, aroundSpeechSeconds: 9 };
  const pm = { pickup: "k-3", from: 412800, to: 528000, matched: null, suggestion, refusal: null };
  assert.equal(toneWords([0.2, -0.5, 0.9, 0, 0]), "its tone is within 1 dB of it in every band");
  assert.equal(toneWords([-1.2, 0, 0, 5.7, 0]), "it has 5.7 dB less presence (1.6 to 4.5 kHz), 1.2 dB more low (below 200 Hz)");
  assert.equal(
    matchWords(pm, 48000),
    "Pickup k-3 at 0:08.60 to 0:11.00: its speech is 1.3 dB quieter than the audio around it; it has 5.7 dB less presence (1.6 to 4.5 kHz), 3.6 dB less mid (600 Hz to 1.6 kHz), 3.6 dB less air (above 4.5 kHz), 2.0 dB less low-mid (200 to 600 Hz), 1.0 dB more low (below 200 Hz). Suggested: level +4.5 dB, low shelf 150 Hz −6.8 dB, peak 2800 Hz +3.7 dB, which leaves the tone within 0.2 dB in every band. Listen before keeping it.",
  );
  const kept = { ...pm, matched: { pickup: "k-3", gain_db: 4.5, eq: suggestion.eq } };
  assert.match(matchWords(kept, 48000), /^Pickup k-3 at 0:08\.60 to 0:11\.00, as it was recorded: .* Matched: level \+4\.5 dB, low shelf 150 Hz −6\.8 dB, peak 2800 Hz \+3\.7 dB\. Needs listening\.$/);
  assert.match(matchWords({ ...pm, suggestion: { ...suggestion, gainDb: 0, eq: [], levelBeforeDb: 0.1, toneBeforeDb: [0, 0, 0, 0, 0] } }, 48000), /as loud as the audio around it; its tone is within 1 dB of it in every band\. It already matches; nothing to change\.$/);
  assert.equal(matchWords({ ...pm, suggestion: null, refusal: "the pickup has too little speech to measure" }, 48000), "Pickup k-3 at 0:08.60 to 0:11.00: cannot be matched: the pickup has too little speech to measure.");
  assert.deepEqual(matchListenRange(pm, 48000, 500000), [364800, 500000]);

  const room = { session: 1, started: "2026-12-18T18:00:00Z", device: "Test signal", seconds: 18.4, main: true, roomDb: -70.2, roomSeconds: 5, bandsDb: [], levelDiffDb: null, characterHz: null, characterDiffDb: null, warning: null, unsure: null };
  assert.equal(sessionWords(room), "Session 1, started 2026-12-18 18:00 UTC on Test signal: 18.4 s of this chapter, room tone −70.2 dB. Most of the chapter; the others are compared with it.");
  const other = { ...room, session: 2, started: "2026-12-19T20:00:00Z", main: false, seconds: 2.4, roomDb: -65.3, levelDiffDb: 4.9, warning: "its room tone is 4.9 dB louder than session 1's; listen at the joins between them" };
  assert.equal(sessionWords(other), "Session 2, started 2026-12-19 20:00 UTC on Test signal: 2.4 s of this chapter, room tone −65.3 dB. Check: its room tone is 4.9 dB louder than session 1's; listen at the joins between them.");
  assert.match(sessionWords({ ...other, warning: null, levelDiffDb: -0.4 }), /Its room tone matches the main session's \(0\.4 dB apart in level\)\.$/);
  assert.match(sessionWords({ ...other, roomDb: null, unsure: "its audio in this chapter has no clear pauses to measure the room tone in" }), /could not be compared: its audio .*\. Listen at its joins\.$/);
  assert.equal(matchSummary({ revision: 3, pickups: [pm, kept], sessions: [room, other] }), "The chapter comes from 2 recording sessions; 1 differs in room tone. 2 placed pickups, 1 matched.");
  assert.equal(matchSummary({ revision: 3, pickups: [], sessions: [room] }), "The chapter comes from one recording session. No pickups are placed in it.");
});
