// Proof-listening on the Book tab (checklist phase 06): listening to a chapter against its approved text at normal
// speed or faster with the pitch kept, the passage being heard marked in the text, a problem logged in a few keys at
// the place it was heard (6.01, 6.02); the pickup queue with its filters and one action to the audio and the text
// (6.03); fixing a pickup through the editor's pickup workflow (6.04); the pickup packet (6.05); and signoffs (6.06).
//
// Its keys (J, K, L, I, 1) work anywhere on the Book tab while it is open, except in a field or the editor's waveform.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookView, Exported, Op, PickupKind, PickupRow, PickupStatus, ProjectView, ProofView, Section, SuggestDone } from "./booktypes.ts";
import { frameClock, isTyping } from "./boothview.ts";
import { button, el, say, type Child } from "./dom.ts";
import { fixPickup } from "./editor.ts";
import { opening, passageAt } from "./editview.ts";
import { contextFor, filterQueue, KIND_WORDS, PROOF_KEYS, queueSummary, reviewRequired, rowWords, SPEEDS, speedWords, signoffWords, STATUS_WORDS, suggestWords, type StatusFilter } from "./proofview.ts";

export interface ProofHooks {
  setView(v: BookView): void;
  render(): void;
  project(): ProjectView | null;
  /** The section shown on the Book tab. */
  section(): Section | null;
  /** Shows a section, and a passage in it. */
  showSection(section: string): void;
  goToPassage(section: string, block: string): void;
  showing(): boolean;
}

let hooks: ProofHooks;
let open = localStorage.getItem("narrate-proof") === "open";
let pv: ProofView | null = null;
let pvFor: string | null = null;
let stale = true;
let fetching = false;
let at = 0;
let speed = Number(localStorage.getItem("narrate-speed")) || 1;
let playing = false;
let follow = localStorage.getItem("narrate-follow") !== "off";
/** The problem being logged: where, and the passage there. */
let logging: { position: number; block: string | null } | null = null;
let filter: { chapter: "this" | "all"; status: StatusFilter; kind: PickupKind | "all" } = { chapter: "this", status: "unresolved", kind: "all" };
/** A pickup whose reason (to accept or dismiss) is being written. */
let reasonFor: { id: string; status: "accepted" | "dismissed" } | null = null;
let heardBlock: string | null = null;
/** The section being scanned for issues (checklist 7b.09), and what the last scan did, in words. */
let scanning: string | null = null;
let scanned: { section: string; words: string } | null = null;

const now = () => new Date().toISOString();
const who = () => localStorage.getItem("narrate-name") || "";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    say(e instanceof Error ? e.message : String(e));
    return undefined;
  }
}

export function proofOpen(): boolean {
  return open;
}

export function proofBookChanged(): void {
  stale = true;
}

async function refresh(section: string): Promise<void> {
  if (fetching) return;
  fetching = true;
  try {
    const v = await call<ProofView>("proof_view", { section });
    if (!v) return;
    const moved = pvFor !== section;
    pv = v;
    pvFor = section;
    stale = false;
    if (moved) {
      at = v.review?.section === section ? Math.min(v.review.position, v.length) : 0;
      logging = null;
    }
  } finally {
    fetching = false;
  }
  hooks.render();
}

async function apply(op: Op, done?: string): Promise<boolean> {
  const v = await call<BookView>("book_apply", { op });
  if (!v) return false;
  stale = true;
  hooks.setView(v);
  if (done) say(done);
  return true;
}

function setOpen(on: boolean): void {
  open = on;
  localStorage.setItem("narrate-proof", on ? "open" : "closed");
  stale = true;
  hooks.render();
  say(on ? "Proof-listening is open, above the text." : "Closed proof-listening.");
}

export function proofToggleButton(): HTMLElement {
  return button(open ? "Close proof-listening" : "Proof-listen", () => setOpen(!open), { "aria-expanded": String(open), "data-key": "proof-toggle" });
}

// ---- Listening (6.01) ------------------------------------------------------------------------------------------

function rate(): number {
  return pv?.rate ?? 44100;
}

async function listenFrom(position: number, words?: string): Promise<void> {
  const s = hooks.section();
  if (!s || !pv) return;
  at = Math.max(0, Math.min(pv.length, Math.round(position)));
  const ok = await call("proof_play", { section: s.id, from: at, speed });
  if (ok !== undefined) say(words ?? `Listening from ${frameClock(at, rate())}, at ${speedWords(speed)}.`);
}

async function pause(): Promise<void> {
  await call("stop_playback");
}

async function toggle(): Promise<void> {
  if (playing) return pause();
  await listenFrom(at);
}

async function saveReview(): Promise<void> {
  const s = hooks.section();
  if (!s || !pv) return;
  await call<BookView>("book_apply", { op: { op: "set_review_place", section: s.id, position: at, speed } });
}

async function jump(seconds: number): Promise<void> {
  if (!pv) return;
  const to = Math.max(0, Math.min(pv.length, at + seconds * rate()));
  if (playing) await listenFrom(to, `${seconds < 0 ? "Back" : "On"} ${Math.abs(seconds)} seconds: ${frameClock(to, rate())}.`);
  else {
    at = to;
    updateState();
    say(`At ${frameClock(at, rate())}.`);
  }
}

async function setSpeed(s: number, announce = true): Promise<void> {
  speed = s;
  localStorage.setItem("narrate-speed", String(s));
  if (playing) await listenFrom(at, `Now at ${speedWords(s)}.`);
  else {
    hooks.render();
    if (announce) say(`Listening speed: ${speedWords(s)}.`);
  }
}

function stateWords(): string {
  if (!pv) return "";
  const here = passageAt(pv.links, at);
  const text = here ? textOf(here.link.block) : "";
  const where = `${frameClock(at, rate())} of ${frameClock(pv.length, rate())}${here ? `, in passage ${here.index + 1} (“${opening(text)}”)` : ""}`;
  return `${playing ? "Listening" : "Paused"} at ${where}. ${speed === 1 ? "Normal speed." : `${speed} times as fast, the pitch kept.`}`;
}

function textOf(block: string): string {
  return hooks.project()?.blocks.find((b) => b.id === block)?.text ?? "";
}

/** The words above the controls, and the passage being heard marked in the text, without drawing the page again. */
function updateState(): void {
  const st = document.getElementById("proof-state");
  if (st) st.textContent = stateWords();
  markHeard();
}

function markHeard(): void {
  if (!pv) return;
  const here = passageAt(pv.links, at)?.link.block ?? null;
  for (const e of document.querySelectorAll(".passage--heard")) {
    e.classList.remove("passage--heard");
    e.removeAttribute("aria-current");
  }
  if (!here) return;
  const p = document.querySelector<HTMLElement>(`[data-block="${CSS.escape(here)}"]`);
  if (!p) return;
  p.classList.add("passage--heard");
  p.setAttribute("aria-current", "location");
  if (follow && playing && here !== heardBlock) p.scrollIntoView({ block: "center" });
  heardBlock = here;
}

// ---- Logging a problem (6.02) ----------------------------------------------------------------------------------

async function startLog(): Promise<void> {
  if (!pv) return;
  if (!pv.length) return say("This section has no edited audio to proof yet. Make its edit from its takes in the editor first.");
  if (playing) await pause();
  // The listener presses after hearing: log a moment earlier, where the problem most likely was.
  const position = Math.max(0, at - Math.round(0.5 * rate()));
  const here = passageAt(pv.links, position);
  logging = { position, block: here?.link.block ?? null };
  hooks.render();
  window.setTimeout(() => document.getElementById("log-kind")?.focus(), 0);
  say(`Logging a problem at ${frameClock(position, rate())}${here ? `, in passage ${here.index + 1}` : ""}. Choose what it is and the words to read, then Save.`);
}

function value(id: string): string {
  return (document.getElementById(id) as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null)?.value.trim() ?? "";
}

async function saveLog(): Promise<void> {
  const s = hooks.section();
  if (!s || !logging) return;
  const name = value("log-by");
  if (!name) return say("Say who is listening (your name or role), so the pickup says who logged it.");
  localStorage.setItem("narrate-name", name);
  const text = { kind: value("log-kind") as PickupKind, replacement: value("log-read"), context_before: value("log-before"), context_after: value("log-after"), note: value("log-note"), clip: (document.getElementById("log-clip") as HTMLInputElement | null)?.checked ?? true };
  if (!text.replacement && !text.note) return say("Write the words to read, or a note on what you heard.");
  const ok = await apply({ op: "add_pickup", section: s.id, position: logging.position, span: Math.round(rate() * Number(value("log-span") || "0")), block: logging.block, text, by: name, at: now() }, `Logged at ${frameClock(logging.position, rate())}. Press K to listen on.`);
  if (ok) {
    logging = null;
    window.setTimeout(() => document.querySelector<HTMLElement>('[data-key="proof-listen"]')?.focus(), 0);
  }
}

function logForm(): HTMLElement {
  const l = logging!;
  const passage = l.block ? textOf(l.block) : "";
  const kind = el("select", { id: "log-kind", "data-key": "log-kind" }, ...(Object.keys(KIND_WORDS) as PickupKind[]).map((k) => el("option", { value: k }, KIND_WORDS[k])));
  const read = el("input", { type: "text", id: "log-read", autocomplete: "off" });
  const before = el("input", { type: "text", id: "log-before", autocomplete: "off" });
  const after = el("input", { type: "text", id: "log-after", autocomplete: "off" });
  const found = el("span", { class: "muted", id: "log-found", "aria-live": "polite" }, "");
  read.addEventListener("input", () => {
    const c = contextFor(passage, read.value);
    if (c) {
      before.value = c.before;
      after.value = c.after;
      found.textContent = "Found in the passage: the words around it are filled in.";
    } else found.textContent = read.value.trim() ? "Not found in the passage as written: fill in the words around it." : "";
  });
  const form = el(
    "form",
    { class: "log-form", "aria-labelledby": "log-heading" },
    el("h4", { id: "log-heading" }, `A problem at ${frameClock(l.position, rate())}`),
    passage && el("p", { class: "log-passage" }, el("strong", {}, "The passage: "), passage),
    el("div", { class: "field" }, el("label", { for: "log-kind" }, "What is it"), kind),
    el("div", { class: "field" }, el("label", { for: "log-read" }, "The words to read (exactly as they should be heard)"), read, found),
    el("div", { class: "field-row" }, el("div", { class: "field" }, el("label", { for: "log-before" }, "Words just before"), before), el("div", { class: "field" }, el("label", { for: "log-after" }, "Words just after"), after)),
    el("div", { class: "field" }, el("label", { for: "log-note" }, "Note (what you heard, a voice, a pronunciation)"), el("input", { type: "text", id: "log-note", autocomplete: "off" })),
    el("div", { class: "field-row" }, el("div", { class: "field" }, el("label", { for: "log-span" }, "How long it lasts (seconds; 0 for a point)"), el("input", { type: "number", id: "log-span", value: "0", min: "0", max: "60", step: "0.1", class: "number-input" })), el("div", { class: "field" }, el("label", { for: "log-by" }, "Listened by"), el("input", { type: "text", id: "log-by", value: who(), autocomplete: "name" }))),
    el("label", { class: "inline-label" }, el("input", { type: "checkbox", id: "log-clip", checked: true }), " Include a clip of it in the pickup packet"),
    el("div", { class: "actions" }, el("button", { type: "submit", class: "button button--primary", "data-key": "log-save" }, "Save the pickup"), button("Cancel", () => {
      logging = null;
      hooks.render();
      say("Not logged.");
    }, { "data-key": "log-cancel" })),
  );
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    void saveLog();
  });
  form.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      logging = null;
      hooks.render();
    }
  });
  return form;
}

// ---- The queue (6.03, 6.04) ------------------------------------------------------------------------------------

async function goTo(r: PickupRow): Promise<void> {
  if (r.place.position === null) return say("Its place cannot be found in the chapter. Show the text instead.");
  if (hooks.section()?.id !== r.pickup.section) {
    hooks.showSection(r.pickup.section);
    await refresh(r.pickup.section);
  }
  await listenFrom(Math.max(0, r.place.position - 2 * r.rate), `Listening from two seconds before pickup ${r.pickup.id}, at ${speedWords(speed)}.`);
}

async function setStatus(id: string, status: PickupStatus, reason = ""): Promise<void> {
  const by = who() || "Listener";
  const words: Record<string, string> = { verified: "Verified: the fix was heard in place.", accepted: "Accepted as read, with its reason.", dismissed: "Dismissed, with its reason. It stays in the list.", open: "Reopened." };
  if (await apply({ op: "set_pickup_status", pickup: id, status, reason, by, at: now() }, words[status])) reasonFor = null;
}

// ---- Issues the scan suggests (7b.09) ---------------------------------------------------------------------------

async function suggestIssues(section: string): Promise<void> {
  if (scanning) return;
  scanning = section;
  scanned = null;
  hooks.render();
  say("Scanning this chapter for issues to listen to…");
  try {
    const d = await call<SuggestDone>("proof_suggest", { section });
    if (!d) return;
    scanned = { section, words: suggestWords(d) };
    say(scanned.words);
  } finally {
    scanning = null;
    stale = true;
    await refresh(section);
    focusWhenDrawn("suggest");
  }
}

async function acceptSuggestion(id: string): Promise<void> {
  await apply({ op: "accept_suggestion", pickup: id, by: who() || "Listener", at: now() }, "Accepted: it stays open, to be fixed.");
}

/** Focuses an element once the queue has been drawn again with it (after a change, the queue is fetched afresh). */
function focusWhenDrawn(key: string, tries = 60): void {
  const e = document.querySelector<HTMLElement>(`[data-key="${key}"]`);
  if (e) e.focus();
  else if (tries > 0) window.setTimeout(() => focusWhenDrawn(key, tries - 1), 50);
}

async function repairSuggestion(r: PickupRow): Promise<void> {
  say(`Repairing pickup ${r.pickup.id}…`);
  const v = await call<BookView>("proof_repair", { pickup: r.pickup.id, by: who() });
  if (!v) return;
  stale = true;
  hooks.setView(v);
  say(`Repaired: ${r.repair}. It is placed; listen to it, then verify it.`);
  focusWhenDrawn(`verify-${r.pickup.id}`);
}

function fix(r: PickupRow): void {
  const pos = r.place.position;
  if (pos === null) return say("Its place cannot be found in the chapter, so there is nothing to select. Show the text and record it in the booth instead.");
  if (hooks.section()?.id !== r.pickup.section) hooks.showSection(r.pickup.section);
  const len = Math.max(r.pickup.span, r.rate);
  fixPickup({ pickup: r.pickup.id, words: r.pickup.replacement, section: r.pickup.section, from: Math.max(0, pos - Math.round(r.rate / 2)), to: pos + len });
}

function queueItem(r: PickupRow): HTMLElement {
  const p = r.pickup;
  const review = reviewRequired(r);
  const reasonInput = reasonFor?.id === p.id && el("input", { type: "text", id: `reason-${p.id}`, autocomplete: "off", "aria-label": reasonFor.status === "accepted" ? "Why it is kept as read" : "Why it is not a problem" });
  return el(
    "li",
    { class: `pickup pickup--${p.status}${r.attention ? " needs-review" : ""}${review ? " pickup--suggested" : ""}`, "data-pickup": p.id },
    el("p", { class: "pickup-words" }, el("strong", {}, `${p.id}. `), rowWords(r)),
    (p.context_before || p.context_after) && p.replacement && el("p", { class: "muted" }, `In the script: …${p.context_before} [${p.replacement}] ${p.context_after}…`),
    r.attention && el("p", { class: "callout callout--warning" }, `Needs attention: ${r.attention}.`),
    el(
      "div",
      { class: "actions" },
      button("Go and listen", () => void goTo(r), { class: "button button--small", "data-key": `go-${p.id}` }),
      p.block && button("Show the text", () => hooks.goToPassage(p.section, p.block!), { class: "button button--small" }),
      review && button("Accept: it needs fixing", () => void acceptSuggestion(p.id), { class: "button button--small", "data-key": `take-${p.id}` }),
      r.repair && button(`Repair: ${r.repair}`, () => void repairSuggestion(r), { class: "button button--small button--primary", "data-key": `repair-${p.id}` }),
      !review && (p.status === "open" || p.status === "recorded") && button("Record its fix", () => fix(r), { class: "button button--small", "data-key": `fix-${p.id}` }),
      p.status === "placed" && button("Verify: the fix sounds right", () => void setStatus(p.id, "verified"), { class: "button button--small button--primary", "data-key": `verify-${p.id}` }),
      !review && (p.status === "open" || p.status === "recorded") && button("Accept as read…", () => {
        reasonFor = { id: p.id, status: "accepted" };
        hooks.render();
        window.setTimeout(() => document.getElementById(`reason-${p.id}`)?.focus(), 0);
      }, { class: "button button--small", "data-key": `accept-${p.id}` }),
      (p.status === "open" || p.status === "recorded") && button("Dismiss…", () => {
        reasonFor = { id: p.id, status: "dismissed" };
        hooks.render();
        window.setTimeout(() => document.getElementById(`reason-${p.id}`)?.focus(), 0);
      }, { class: "button button--small", "data-key": `dismiss-${p.id}` }),
      !["open"].includes(p.status) && button("Reopen", () => void setStatus(p.id, "open"), { class: "button button--small", "data-key": `reopen-${p.id}` }),
    ),
    reasonInput &&
      el(
        "div",
        { class: "actions" },
        el("label", { for: `reason-${p.id}` }, reasonFor!.status === "accepted" ? "Why it is kept as read: " : "Why it is not a problem: "),
        reasonInput,
        button("Save", () => {
          const reason = (document.getElementById(`reason-${p.id}`) as HTMLInputElement).value.trim();
          if (!reason) return say("Write the reason first; it stays with the book.");
          void setStatus(p.id, reasonFor!.status, reason);
        }, { class: "button button--small button--primary", "data-key": `reason-save-${p.id}` }),
        button("Cancel", () => {
          reasonFor = null;
          hooks.render();
        }, { class: "button button--small" }),
      ),
    el("details", {}, el("summary", {}, `History (${p.history.length})`), el("ul", {}, ...p.history.map((h) => el("li", {}, `${h.at.slice(0, 16).replace("T", " ")}: ${h.what}${h.by ? `, by ${h.by}` : ""} (edit revision ${h.edit_revision})`)))),
  );
}

async function exportPacket(rows: PickupRow[]): Promise<void> {
  const r = await call<Exported | null>("proof_export", { ids: rows.map((x) => x.pickup.id) });
  if (r) say(`The pickup packet is in ${r.folder}: ${r.files.length} file(s), with pickups.csv and pickups.txt.`);
}

function queue(s: Section): HTMLElement {
  const all = pv?.pickups ?? [];
  const rows = filterQueue(all, filter.chapter === "this" ? s.id : null, filter.status, filter.kind);
  const chapterSel = el("select", { id: "q-chapter" }, el("option", { value: "this", selected: filter.chapter === "this" }, "This chapter"), el("option", { value: "all", selected: filter.chapter === "all" }, "The whole book"));
  const statusSel = el("select", { id: "q-status" }, ...([["unresolved", "To deal with"], ["review", "Review required (suggested)"], ["all", "All"], ...Object.entries(STATUS_WORDS)] as [string, string][]).map(([v, w]) => el("option", { value: v, selected: filter.status === v }, w)));
  const kindSel = el("select", { id: "q-kind" }, el("option", { value: "all" }, "Every kind"), ...(Object.keys(KIND_WORDS) as PickupKind[]).map((k) => el("option", { value: k, selected: filter.kind === k }, KIND_WORDS[k].split(" (")[0]!)));
  chapterSel.addEventListener("change", () => ((filter = { ...filter, chapter: chapterSel.value as "this" | "all" }), hooks.render()));
  statusSel.addEventListener("change", () => ((filter = { ...filter, status: statusSel.value as StatusFilter }), hooks.render()));
  kindSel.addEventListener("change", () => ((filter = { ...filter, kind: kindSel.value as PickupKind | "all" }), hooks.render()));
  return el(
    "section",
    { class: "proof-queue", "aria-labelledby": "queue-heading" },
    el("h4", { id: "queue-heading" }, "Pickups"),
    el("p", { id: "queue-summary" }, `Whole book: ${queueSummary(all)} Shown: ${rows.length}.`),
    el(
      "div",
      { class: "actions" },
      button(scanning === s.id ? "Scanning this chapter…" : "Suggest issues to listen to", () => void suggestIssues(s.id), { disabled: scanning !== null || !pv?.length, "data-key": "suggest", "aria-describedby": "suggest-hint" }),
      el("span", { class: "muted", id: "suggest-hint" }, "Scans this chapter for clicks, plosives, loud breaths, noises in pauses, clipping, long pauses and abrupt cuts. Each goes to the queue for a listener to accept, repair or dismiss, but only the 20 loudest clicks and 20 strongest plosives; a dismissed one is not suggested again."),
    ),
    scanned?.section === s.id && el("p", { id: "suggest-result", role: "status" }, scanned.words),
    el("div", { class: "actions" }, el("label", { class: "inline-label", for: "q-chapter" }, "Show "), chapterSel, el("label", { class: "inline-label", for: "q-status" }, " Status "), statusSel, el("label", { class: "inline-label", for: "q-kind" }, " Kind "), kindSel),
    rows.length ? el("ol", { class: "pickup-list" }, ...rows.map(queueItem)) : el("p", { class: "muted" }, "No pickups to show."),
    el("div", { class: "actions" }, button(`Export the pickup packet (${rows.length} shown)…`, () => void exportPacket(rows), { disabled: rows.length === 0, "data-key": "export" }), el("span", { class: "muted" }, "A CSV for a spreadsheet, a readable list, and clips around the pickups that ask for one, in a new folder.")),
  );
}

// ---- Signoff (6.06) --------------------------------------------------------------------------------------------

async function sign(section: string | null, approved: boolean): Promise<void> {
  const by = value("sign-by");
  if (!by) return say("Say who is signing off.");
  localStorage.setItem("narrate-name", by);
  const what = section ? "This chapter" : "The book";
  await apply({ op: "sign_off", section, by, role: value("sign-role"), approved, notes: value("sign-notes"), at: now() }, `${what} is signed off as ${approved ? "approved" : "needing work"}.`);
}

function signoff(s: Section): HTMLElement {
  return el(
    "details",
    { class: "proof-signoff", open: !!(pv?.chapter?.stale || pv?.book.stale) },
    el("summary", { "data-key": "signoff" }, "Signoff"),
    el("p", { id: "chapter-signoff" }, signoffWords(pv?.chapter ?? null, s.spoken_heading)),
    el("p", { id: "book-signoff" }, signoffWords(pv?.book ?? null, "The book")),
    el(
      "div",
      { class: "field-row" },
      el("div", { class: "field" }, el("label", { for: "sign-by" }, "Reviewed by"), el("input", { type: "text", id: "sign-by", value: who(), autocomplete: "name" })),
      el("div", { class: "field" }, el("label", { for: "sign-role" }, "Role"), el("input", { type: "text", id: "sign-role", value: "proof-listener", autocomplete: "off" })),
    ),
    el("div", { class: "field" }, el("label", { for: "sign-notes" }, "Notes"), el("input", { type: "text", id: "sign-notes", autocomplete: "off" })),
    el(
      "div",
      { class: "actions" },
      button(`Approve ${s.spoken_heading}`, () => void sign(s.id, true), { class: "button button--primary", "data-key": "sign-chapter" }),
      button(`${s.spoken_heading} needs work`, () => void sign(s.id, false), { "data-key": "sign-chapter-work" }),
      button("Approve the book", () => void sign(null, true), { "data-key": "sign-book" }),
      button("The book needs work", () => void sign(null, false), { "data-key": "sign-book-work" }),
    ),
    el("p", { class: "muted" }, "Approval is refused while pickups are still to be dealt with. A signoff stops standing when the audio it covered is edited, or a pickup is logged or a deviation accepted there, and says so here."),
  );
}

// ---- The panel -------------------------------------------------------------------------------------------------

export function proofPanel(_p: ProjectView, s: Section): HTMLElement | null {
  if (!open) return null;
  if (stale || pvFor !== s.id) window.setTimeout(() => void refresh(s.id), 0);
  if (!pv || pvFor !== s.id) return el("section", { class: "proof", "aria-labelledby": "proof-heading" }, el("h3", { id: "proof-heading" }, `Proof-listening: ${s.spoken_heading}`), el("p", { class: "muted" }, "Reading the chapter…"));
  const speedSel = el("select", { id: "proof-speed", "data-key": "proof-speed" }, ...SPEEDS.map((x) => el("option", { value: String(x), selected: x === speed }, x === 1 ? "Normal (1×)" : `${x}×`)));
  speedSel.addEventListener("change", () => void setSpeed(Number(speedSel.value)));
  const hasAudio = pv.length > 0;
  const children: Child[] = [
    el("h3", { id: "proof-heading" }, `Proof-listening: ${s.spoken_heading}`),
    !hasAudio && el("p", { class: "callout" }, "This section has no edited audio yet. Make its edit from its takes in the editor, then proof it here."),
    hasAudio && el("p", { id: "proof-state", class: "proof-state", "aria-live": "polite" }, stateWords()),
    hasAudio &&
      el(
        "div",
        { class: "actions" },
        button(playing ? "Pause (K)" : "Listen (K)", () => void toggle(), { class: "button button--primary", "aria-keyshortcuts": "K", "data-key": "proof-listen" }),
        button("Back 5 s (J)", () => void jump(-5), { class: "button button--small", "aria-keyshortcuts": "J", "data-key": "proof-back" }),
        button("On 5 s (L)", () => void jump(5), { class: "button button--small", "aria-keyshortcuts": "L", "data-key": "proof-on" }),
        el("label", { class: "inline-label", for: "proof-speed" }, "Speed "),
        speedSel,
        button("Normal speed (1)", () => void setSpeed(1), { class: "button button--small", disabled: speed === 1, "aria-keyshortcuts": "1", "data-key": "proof-normal" }),
        button("Log a problem here (I)", () => void startLog(), { class: "button button--record", "aria-keyshortcuts": "I", "data-key": "proof-log" }),
        button(follow ? "Following the text: on" : "Following the text: off", () => {
          follow = !follow;
          localStorage.setItem("narrate-follow", follow ? "on" : "off");
          hooks.render();
        }, { class: "button button--small", "aria-pressed": String(follow), "data-key": "proof-follow" }),
      ),
    hasAudio && el("p", { class: "muted small" }, `Keys anywhere on the Book tab, except in a field: ${PROOF_KEYS.map(([, k, w]) => `${k} ${w}`).join("; ")}. The passage being heard is marked in the text.`),
    logging && logForm(),
    queue(s),
    hasAudio && signoff(s),
  ];
  window.setTimeout(markHeard, 0);
  return el("section", { class: `proof${logging ? " proof--logging" : ""}`, "aria-labelledby": "proof-heading" }, ...children);
}

function onKey(e: KeyboardEvent): void {
  if (!open || !hooks.showing() || !pv || logging) return;
  const t = e.target as HTMLElement;
  if (e.ctrlKey || e.altKey || e.metaKey || isTyping(t) || t.closest?.("#wave")) return;
  const k = PROOF_KEYS.find(([key]) => key === e.key.toLowerCase());
  if (!k) return;
  e.preventDefault();
  if (e.repeat) return;
  switch (k[0]) {
    case "k":
      return void toggle();
    case "j":
      return void jump(-5);
    case "l":
      return void jump(5);
    case "i":
      return void startLog();
    case "1":
      return void setSpeed(1);
  }
}

export async function initProof(h: ProofHooks): Promise<void> {
  hooks = h;
  document.addEventListener("keydown", onKey);
  await listen<{ playing: boolean; tag: string | null; position: number }>("playback", (e) => {
    const { tag, position, playing: on } = e.payload;
    if (tag !== "proof") {
      if (playing) {
        playing = false;
        hooks.render();
      }
      return;
    }
    at = Math.round(position * rate());
    const was = playing;
    playing = on;
    if (was !== playing) {
      if (!playing) void saveReview();
      hooks.render();
    } else updateState();
  });
}

export function proofClosed(): void {
  pv = null;
  pvFor = null;
  logging = null;
  reasonFor = null;
}
