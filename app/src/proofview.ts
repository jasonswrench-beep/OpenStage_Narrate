// Words, filters and the script's context for proof-listening, kept apart from the page so they can be tested without a
// window. Every status is said in words.

import type { Issue, PickupKind, PickupRow, PickupStatus, SignoffState, SuggestDone } from "./booktypes.ts";
import { frameClock } from "./boothview.ts";

export const KIND_WORDS: Record<PickupKind, string> = {
  misread: "Misread (a wrong word or name)",
  omission: "Words left out",
  addition: "Words added",
  repetition: "Read twice",
  mispronunciation: "Mispronounced",
  noise: "Noise (click, mouth noise, a sound in the room)",
  pacing: "Pacing (a pause too long or short)",
  performance: "Performance (tone, emphasis, a voice)",
  edit: "An edit can be heard",
  other: "Something else",
};

export const STATUS_WORDS: Record<PickupStatus, string> = {
  open: "Open",
  recorded: "Fix recorded",
  placed: "Fix placed",
  verified: "Verified",
  accepted: "Accepted as read",
  dismissed: "Dismissed",
};

/** What the scan for issues finds (checklist 7b.09), in words. */
export const ISSUE_WORDS: Record<Issue, string> = {
  click: "a mouth click",
  plosive: "a plosive (a p or b thump)",
  loud_breath: "a loud breath",
  noise_spike: "a noise in a pause",
  clipping: "clipping",
  long_pause: "a long pause",
  abrupt_cut: "an abrupt cut",
};

/** A suggestion nobody has reviewed yet (accepted, repaired or dismissed). */
export function reviewRequired(r: PickupRow): boolean {
  return !!r.pickup.suggested && !r.pickup.suggested.reviewed;
}

/** What a scan did, in words. Finding nothing is not a pass: the chapter still needs listening. */
export function suggestWords(d: SuggestDone): string {
  if (d.found === 0) return "The scan found nothing to suggest in this chapter. It still needs listening.";
  const sent = d.added ? `${d.added} sent to the queue, each marked review required` : "none sent to the queue";
  const already = d.already ? `; ${d.already} already suggested${d.dismissed ? ` (${d.dismissed} of them dismissed, which stay dismissed)` : ""}` : "";
  const kinds = [
    d.clicksLeft ? { left: `${d.clicksLeft} quieter click(s)`, most: `the ${d.clicksSent} loudest clicks` } : null,
    d.plosivesLeft ? { left: `${d.plosivesLeft} weaker plosive(s)`, most: `the ${d.plosivesSent} strongest plosives` } : null,
  ].filter((k) => k !== null);
  const left = kinds.length ? ` ${kinds.map((k) => k.left).join(" and ")} left out: a scan suggests only ${kinds.map((k) => k.most).join(" and ")}. To see more, use Find in the editor.` : "";
  return `The scan found ${d.found} possible issue(s): ${sent}${already}.${left}`;
}

/** The speeds offered; 1 is always one action away. */
export const SPEEDS = [0.75, 1, 1.25, 1.5, 1.75, 2, 2.5];

export function speedWords(speed: number): string {
  return speed === 1 ? "normal speed" : `${speed} times as fast, the voice at its own pitch`;
}

const words = (t: string) => t.trim().split(/\s+/).filter(Boolean);

/** The script's words either side of the words to read, found in the passage (or null if they are not in it). */
export function contextFor(passage: string, replacement: string, count = 5): { before: string; after: string } | null {
  const w = words(passage);
  const r = words(replacement).map((x) => x.toLowerCase().replace(/[^\p{L}\p{N}']/gu, ""));
  if (!r.length) return null;
  const clean = w.map((x) => x.toLowerCase().replace(/[^\p{L}\p{N}']/gu, ""));
  for (let i = 0; i + r.length <= clean.length; i++) {
    if (r.every((x, j) => clean[i + j] === x)) {
      return { before: w.slice(Math.max(0, i - count), i).join(" "), after: w.slice(i + r.length, i + r.length + count).join(" ") };
    }
  }
  return null;
}

export type StatusFilter = "unresolved" | "review" | "all" | PickupStatus;

export function unresolved(s: PickupStatus): boolean {
  return s === "open" || s === "recorded" || s === "placed";
}

/** The queue, filtered: by chapter (or all), by status (to deal with, all, or one), by kind (or all). */
export function filterQueue(rows: PickupRow[], section: string | null, status: StatusFilter, kind: PickupKind | "all"): PickupRow[] {
  const byStatus = (r: PickupRow) => status === "all" || (status === "unresolved" ? unresolved(r.pickup.status) : status === "review" ? reviewRequired(r) : r.pickup.status === status);
  return rows.filter((r) => (section === null || r.pickup.section === section) && byStatus(r) && (kind === "all" || r.pickup.kind === kind));
}

/** One pickup in words, for its line in the queue. */
export function rowWords(r: PickupRow): string {
  const p = r.pickup;
  const at = r.place.position === null ? "its place cannot be found" : `at ${frameClock(r.place.position, r.rate)}${r.place.found === "passage" ? " (where its passage starts; the audio it was heard in was edited)" : ""}`;
  const read = p.replacement ? ` Read: “${p.replacement}”.` : "";
  const note = p.note ? ` ${p.note}.` : "";
  const scan = p.suggested ? ` Suggested by the scan: ${ISSUE_WORDS[p.suggested.issue]}.` : "";
  const status = reviewRequired(r) ? "Review required: listen, then accept, repair or dismiss it" : STATUS_WORDS[p.status];
  return `${r.chapter}, ${at}. ${KIND_WORDS[p.kind].split(" (")[0]}.${scan}${read}${note} ${status}${p.resolution ? `: ${p.resolution}` : ""}.`.replace(/\.\./g, ".");
}

export function queueSummary(rows: PickupRow[]): string {
  const open = rows.filter((r) => unresolved(r.pickup.status)).length;
  const attention = rows.filter((r) => r.attention).length;
  const review = rows.filter(reviewRequired).length;
  return `${rows.length} pickup(s), ${open} to deal with${review ? ` (${review} suggested by the scan, review required)` : ""}${attention ? `, ${attention} needing attention` : ""}.`;
}

/** A signoff's state in words. */
export function signoffWords(s: SignoffState | null, what: string): string {
  const l = s?.latest;
  if (!l) return `${what} has not been signed off.`;
  const verdict = l.approved ? "Approved" : "Needs work";
  const by = `by ${l.by}${l.role ? ` (${l.role})` : ""} on ${l.at.slice(0, 10)}`;
  const devs = l.deviations.length ? ` ${l.deviations.length} agreed deviation(s) stand with it.` : "";
  const open = !l.approved && l.unresolved.length ? ` ${l.unresolved.length} pickup(s) were open.` : "";
  const stale = s!.stale ? ` It no longer stands: ${s!.stale}.` : "";
  return `${what}: ${verdict} ${by}.${devs}${open}${stale}`;
}

/** The proof-listener's keys (outside fields and the editor's waveform). */
export const PROOF_KEYS: [string, string, string][] = [
  ["k", "K", "listen or pause"],
  ["j", "J", "back five seconds"],
  ["l", "L", "on five seconds"],
  ["i", "I", "log a problem here"],
  ["1", "1", "normal speed"],
];
