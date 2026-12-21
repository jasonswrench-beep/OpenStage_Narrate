import { test } from "node:test";
import assert from "node:assert/strict";
import { contextFor, filterQueue, queueSummary, reviewRequired, rowWords, signoffWords, speedWords, suggestWords } from "./proofview.ts";
import type { Pickup, PickupRow, PickupStatus, SignoffState } from "./booktypes.ts";

const pickup = (id: string, section: string, status: PickupStatus, extra: Partial<Pickup> = {}): Pickup => ({
  id,
  section,
  block: "b-3",
  text_revision: "rev-1",
  heard: { take: "t-1", frame: 1000 },
  span: 0,
  logged_position: 1000,
  logged_revision: 0,
  kind: "misread",
  replacement: "Marisol",
  context_before: "",
  context_after: "",
  note: "",
  clip: true,
  status,
  take: null,
  placed: null,
  verified: null,
  history: [],
  ...extra,
});
const row = (p: Pickup, position: number | null = 62_340, found: "fix" | "heard" | "passage" | "nowhere" = "heard"): PickupRow => ({ pickup: p, place: { position, found }, attention: null, chapter: p.section === "s-1" ? "Chapter One" : "Chapter Two", rate: 1000, repair: null });

test("the script's words either side of the words to read", () => {
  const text = "There was only a name, written in a careful slanting hand: Marisol Achterberg.";
  assert.deepEqual(contextFor(text, "careful slanting"), { before: "a name, written in a", after: "hand: Marisol Achterberg." });
  assert.deepEqual(contextFor(text, "marisol", 2), { before: "slanting hand:", after: "Achterberg." }, "case and punctuation do not matter");
  assert.equal(contextFor(text, "Marigold"), null);
  assert.equal(contextFor(text, "  "), null);
});

test("the queue filters and says each pickup in words", () => {
  const rows = [row(pickup("k-1", "s-1", "open")), row(pickup("k-2", "s-1", "verified", { kind: "noise", replacement: "" })), row(pickup("k-3", "s-2", "accepted", { resolution: "the author prefers it", kind: "addition", replacement: "" }), null, "nowhere"), row(pickup("k-4", "s-2", "placed"))];
  assert.deepEqual(filterQueue(rows, null, "unresolved", "all").map((r) => r.pickup.id), ["k-1", "k-4"]);
  assert.deepEqual(filterQueue(rows, "s-1", "all", "all").map((r) => r.pickup.id), ["k-1", "k-2"]);
  assert.deepEqual(filterQueue(rows, null, "all", "noise").map((r) => r.pickup.id), ["k-2"]);
  assert.deepEqual(filterQueue(rows, null, "accepted", "all").map((r) => r.pickup.id), ["k-3"]);
  assert.equal(rowWords(rows[0]!), "Chapter One, at 1:02.3. Misread. Read: “Marisol”. Open.");
  assert.equal(rowWords(rows[2]!), "Chapter Two, its place cannot be found. Words added. Accepted as read: the author prefers it.");
  assert.equal(rowWords(row(pickup("k-5", "s-1", "open"), 5000, "passage")), "Chapter One, at 0:05.0 (where its passage starts; the audio it was heard in was edited). Misread. Read: “Marisol”. Open.");
  assert.equal(queueSummary(rows), "4 pickup(s), 2 to deal with.");
});

test("signoffs and speeds in words", () => {
  const latest = { section: "s-1", by: "Second listener", role: "proof-listener", at: "2026-11-27T14:00:00Z", approved: true, notes: "", revisions: [["s-1", 4]] as [string, number][], unresolved: [], deviations: ["k-3"] };
  const s: SignoffState = { latest, stale: null };
  assert.equal(signoffWords(s, "Chapter One"), "Chapter One: Approved by Second listener (proof-listener) on 2026-11-27. 1 agreed deviation(s) stand with it.");
  assert.match(signoffWords({ latest, stale: "Chapter One has been edited since it was signed off" }, "Chapter One"), /It no longer stands: Chapter One has been edited/);
  assert.equal(signoffWords({ latest: null, stale: null }, "The book"), "The book has not been signed off.");
  assert.equal(speedWords(1), "normal speed");
  assert.equal(speedWords(1.5), "1.5 times as fast, the voice at its own pitch");
});

const none = { found: 0, added: 0, already: 0, dismissed: 0, clicksLeft: 0, plosivesLeft: 0, clicksSent: 20, plosivesSent: 20 };

test("7b.09: what a scan left out is said", () => {
  assert.equal(suggestWords({ ...none, found: 1117, added: 82, clicksLeft: 687, plosivesLeft: 348 }), "The scan found 1117 possible issue(s): 82 sent to the queue, each marked review required. 687 quieter click(s) and 348 weaker plosive(s) left out: a scan suggests only the 20 loudest clicks and the 20 strongest plosives. To see more, use Find in the editor.");
  assert.equal(suggestWords({ ...none, found: 21, already: 20, clicksLeft: 1 }), "The scan found 21 possible issue(s): none sent to the queue; 20 already suggested. 1 quieter click(s) left out: a scan suggests only the 20 loudest clicks. To see more, use Find in the editor.");
});

test("7b.09: suggestions from the scan are review required until a listener deals with them, in words", () => {
  const knock = pickup("k-6", "s-1", "open", { kind: "noise", replacement: "", note: "A sound of 60 ms in a pause, 45 dB over the room", suggested: { issue: "noise_spike", reviewed: false } });
  const cut = pickup("k-7", "s-1", "open", { kind: "edit", replacement: "", note: "The audio after the join starts part-way through a sound", suggested: { issue: "abrupt_cut", reviewed: true } });
  const dismissed = pickup("k-8", "s-1", "dismissed", { kind: "noise", replacement: "", resolution: "part of the word", suggested: { issue: "click", reviewed: true } });
  const rows = [row(knock), row(cut), row(dismissed), row(pickup("k-1", "s-1", "open"))];
  assert.deepEqual(rows.map(reviewRequired), [true, false, false, false]);
  assert.equal(rowWords(rows[0]!), "Chapter One, at 1:02.3. Noise. Suggested by the scan: a noise in a pause. A sound of 60 ms in a pause, 45 dB over the room. Review required: listen, then accept, repair or dismiss it.");
  assert.equal(rowWords(rows[1]!), "Chapter One, at 1:02.3. An edit can be heard. Suggested by the scan: an abrupt cut. The audio after the join starts part-way through a sound. Open.");
  assert.deepEqual(filterQueue(rows, null, "review", "all").map((r) => r.pickup.id), ["k-6"]);
  assert.deepEqual(filterQueue(rows, null, "unresolved", "all").map((r) => r.pickup.id), ["k-6", "k-7", "k-1"], "a suggestion is to be dealt with; a dismissed one is not");
  assert.equal(queueSummary(rows), "4 pickup(s), 3 to deal with (1 suggested by the scan, review required).");
  assert.equal(suggestWords({ ...none, found: 7, added: 7 }), "The scan found 7 possible issue(s): 7 sent to the queue, each marked review required.");
  assert.equal(suggestWords({ ...none, found: 7, already: 7, dismissed: 1 }), "The scan found 7 possible issue(s): none sent to the queue; 7 already suggested (1 of them dismissed, which stay dismissed).");
  assert.equal(suggestWords(none), "The scan found nothing to suggest in this chapter. It still needs listening.");
});
