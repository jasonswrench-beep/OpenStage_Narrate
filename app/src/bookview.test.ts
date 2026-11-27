import { test } from "node:test";
import assert from "node:assert/strict";
import { blockMap, noteTitle, notesFor, readingMinutes, readPrefs, search, sectionWords } from "./bookview.ts";
import type { Block, Manifest, Note } from "./booktypes.ts";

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
