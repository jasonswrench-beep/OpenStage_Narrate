import { test } from "node:test";
import assert from "node:assert/strict";
import { blockMap, clampPace, creditsWords, noteTitle, notesFor, pacePixelsPerSecond, paceWords, readingMinutes, readPace, readPrefs, readySteps, search, sectionWords } from "./bookview.ts";
import type { Block, Manifest, Note, Take } from "./booktypes.ts";

const blocks: Block[] = [
  { id: "b-1", kind: "heading", level: 1, text: "Prologue" },
  { id: "b-2", kind: "paragraph", text: "The ledger arrived on a Tuesday, for Marisol Achterberg." },
  { id: "b-3", kind: "heading", level: 1, text: "Chapter One" },
  { id: "b-4", kind: "paragraph", text: "Forty-one lamps. Teodor swept the step." },
];

const note = (n: Partial<Note> & Pick<Note, "kind" | "applies_to">): Note => ({ id: "n", text: "", ...n }) as Note;

const m = {
  sections: [
    { id: "s-1", role: "chapter", spoken_heading: "Prologue", retail_title: "Prologue", file_name: "01 Prologue", file_name_set: false, blocks: ["b-1", "b-2"] },
    { id: "s-2", role: "chapter", spoken_heading: "Chapter One", retail_title: "Chapter One", file_name: "02 Chapter One", file_name_set: false, blocks: ["b-3", "b-4"] },
  ],
  notes: [
    note({ id: "n-1", kind: "pronunciation", word: "Achterberg", respelling: "AHKH-ter-berg", applies_to: { to: "book" } }),
    note({ id: "n-2", kind: "viewpoint", applies_to: { to: "section", id: "s-2" } }),
    note({ id: "n-3", kind: "general", applies_to: { to: "block", id: "b-4" } }),
    note({ id: "n-4", kind: "character", name: "Teodor", applies_to: { to: "book" } }),
  ],
} as unknown as Manifest;

test("search finds text in reading order, with its surroundings", () => {
  const hits = search(m, blockMap(blocks), "LAMPS");
  assert.equal(hits.length, 1);
  assert.equal(hits[0]!.section.id, "s-2");
  assert.equal(hits[0]!.match, "lamps");
  assert.equal(hits[0]!.before, "Forty-one ");
  assert.equal(search(m, blockMap(blocks), "a").length, 0, "one letter is too little to search for");
});

test("a chapter's notes: its own, its passages', and the pronunciations and characters it mentions", () => {
  const byId = blockMap(blocks);
  assert.deepEqual(notesFor(m, m.sections[0]!, byId).map((n) => n.id), ["n-1"]);
  assert.deepEqual(notesFor(m, m.sections[1]!, byId).map((n) => n.id), ["n-2", "n-3", "n-4"]);
  assert.equal(noteTitle(m.notes[0]!), "Say “Achterberg” as “AHKH-ter-berg”");
});

test("word counts, reading time and stored preferences", () => {
  assert.equal(sectionWords(m.sections[1]!, blockMap(blocks)), 8);
  assert.equal(readingMinutes(9300), 60);
  assert.deepEqual(readPrefs(null), { size: 20, spacing: 1.6, contrast: "normal" });
  assert.deepEqual(readPrefs('{"size":28,"contrast":"dark","spacing":9}'), { size: 28, spacing: 1.6, contrast: "dark" });
  assert.deepEqual(readPrefs("not json"), { size: 20, spacing: 1.6, contrast: "normal" });
});

test("scrolling at a pace: the range, storage, and distance per second", () => {
  assert.equal(readPace(null), 150);
  assert.equal(readPace("abc"), 150);
  assert.equal(readPace("173"), 170);
  assert.equal(readPace("9999"), 300);
  assert.equal(clampPace(20), 60);
  // 150 words a minute over 300 words in 1,200 pixels: 2.5 words a second, 4 pixels a word.
  assert.equal(pacePixelsPerSecond(150, 300, 1200), 10);
  assert.equal(pacePixelsPerSecond(150, 0, 1200), 0);
  assert.equal(paceWords(150, false, false), "150 words a minute.");
  assert.equal(paceWords(150, true, true), "150 words a minute, held while the take is paused.");
});

test("getting ready to record: each step done from the project itself", () => {
  const take = (t: Partial<Take>): Take => ({ id: "t", kind: "reading", section: null, discarded: false, ...t }) as Take;
  const base = { ...m, title: "The Lamplighter's Ledger", author: "", narrator: "", current_revision: "rev-1", recording_revision: null, takes: [] } as unknown as Manifest;
  let steps = readySteps(base);
  assert.deepEqual(steps.map((s) => [s.key, s.done]), [["import", true], ["details", false], ["credits", false], ["lock", false], ["room_tone", false], ["record", false]]);
  assert.match(steps[2]!.detail, /Missing: the opening and closing credits\./);
  assert.equal(steps[5]!.detail, "0 of 2 section(s) have a take.");
  assert.equal(readySteps({ ...base, current_revision: null })[0]!.done, false);
  assert.match(readySteps({ ...base, current_revision: null })[0]!.detail, /save it as \.docx first/);

  const ready = {
    ...base,
    author: "A. Writer",
    narrator: "N. Reader",
    recording_revision: "rev-1",
    sections: [{ ...m.sections[0]!, id: "s-0", role: "opening_credits" }, ...m.sections, { ...m.sections[0]!, id: "s-9", role: "closing_credits" }],
    takes: [take({ kind: "room_tone" }), take({ section: "s-0" }), take({ section: "s-1" }), take({ section: "s-2" }), take({ section: "s-9", discarded: true })],
  } as unknown as Manifest;
  steps = readySteps(ready);
  assert.deepEqual(steps.map((s) => s.done), [true, true, true, true, true, false], "a discarded take does not count");
  assert.equal(steps[5]!.detail, "3 of 4 section(s) have a take.");
});

test("suggested words for the credits, with gaps for missing details", () => {
  const book = { ...m, title: "The Lamplighter's Ledger", author: "A. Writer", narrator: "" } as unknown as Manifest;
  assert.equal(creditsWords(book, "opening_credits"), "The Lamplighter's Ledger. Written by A. Writer. Narrated by [the narrator].");
  assert.equal(creditsWords(book, "closing_credits"), "This has been The Lamplighter's Ledger, written by A. Writer, narrated by [the narrator]. The end.");
  assert.equal(creditsWords(book, "chapter"), null);
});

test("the closing credits end with the copyright line when there is one", () => {
  const book = { ...m, title: "The Lamplighter's Ledger", author: "A. Writer", narrator: "N. Reader", copyright: "Copyright 2026 by A. Writer." } as unknown as Manifest;
  assert.equal(creditsWords(book, "closing_credits"), "This has been The Lamplighter's Ledger, written by A. Writer, narrated by N. Reader. Copyright 2026 by A. Writer. The end.");
  assert.equal(creditsWords(book, "opening_credits"), "The Lamplighter's Ledger. Written by A. Writer. Narrated by N. Reader.");
  assert.equal(creditsWords({ ...book, copyright: "  " }, "closing_credits"), "This has been The Lamplighter's Ledger, written by A. Writer, narrated by N. Reader. The end.");
});
