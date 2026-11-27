// Words and look-ups for the book screens, kept apart from the page so they can be tested without a window.

import type { Block, Flag, Manifest, Note, Section, SectionRole } from "./booktypes.ts";

export const ROLE_WORDS: Record<SectionRole, string> = {
  opening_credits: "Opening credits",
  front_matter: "Front matter",
  chapter: "Chapter or section",
  back_matter: "Back matter",
  closing_credits: "Closing credits",
  retail_sample: "Retail sample",
};

export const FLAG_WORDS: Record<Flag["flag"], string> = {
  tracked_changes: "Tracked changes (read as accepted)",
  footnote: "Refers to a footnote",
  comment: "Has a comment",
  table: "A table: decide how to read it",
  image: "A picture was here",
  uncertain_order: "Reading order uncertain",
  list_item: "A list item",
  added_heading: "Heading added from the table of contents",
};

export function words(text: string): number {
  return text.split(/\s+/).filter(Boolean).length;
}

/** About how long a section takes to read aloud, at the 9,300 words an hour ACX uses for estimates. */
export function readingMinutes(wordCount: number): number {
  return Math.round((wordCount / 9300) * 60);
}

export function blockMap(blocks: Block[]): Map<string, Block> {
  return new Map(blocks.map((b) => [b.id, b]));
}

export function sectionWords(section: Section, byId: Map<string, Block>): number {
  return section.blocks.reduce((n, id) => n + words(byId.get(id)?.text ?? ""), 0);
}

export interface Hit {
  section: Section;
  block: Block;
  /** The text around the match. */
  before: string;
  match: string;
  after: string;
}

/** Finds text in the book, case-insensitively, in reading order. At most `limit` hits. */
export function search(m: Manifest, byId: Map<string, Block>, query: string, limit = 50): Hit[] {
  const q = query.trim().toLocaleLowerCase();
  if (q.length < 2) return [];
  const hits: Hit[] = [];
  for (const section of m.sections) {
    for (const id of section.blocks) {
      const block = byId.get(id);
      if (!block) continue;
      const at = block.text.toLocaleLowerCase().indexOf(q);
      if (at < 0) continue;
      hits.push({
        section,
        block,
        before: (at > 40 ? "…" : "") + block.text.slice(Math.max(0, at - 40), at),
        match: block.text.slice(at, at + q.length),
        after: block.text.slice(at + q.length, at + q.length + 40) + (at + q.length + 40 < block.text.length ? "…" : ""),
      });
      if (hits.length >= limit) return hits;
    }
  }
  return hits;
}

/** The notes that belong with a section: its own, its passages', and pronunciations of words that appear in it. */
export function notesFor(m: Manifest, section: Section, byId: Map<string, Block>): Note[] {
  const ids = new Set(section.blocks);
  const text = section.blocks.map((id) => byId.get(id)?.text ?? "").join(" ").toLocaleLowerCase();
  return m.notes.filter((n) => {
    if (n.applies_to.to === "section") return n.applies_to.id === section.id;
    if (n.applies_to.to === "block") return ids.has(n.applies_to.id);
    if (n.kind === "pronunciation") return text.includes(n.word.toLocaleLowerCase());
    return n.kind === "character" ? text.includes(n.name.toLocaleLowerCase()) : false;
  });
}

/** How a note is introduced, in words. */
export function noteTitle(n: Note): string {
  switch (n.kind) {
    case "pronunciation":
      return `Say “${n.word}” as “${n.respelling}”`;
    case "character":
      return `Character: ${n.name}`;
    case "viewpoint":
      return "Point of view";
    default:
      return "Note";
  }
}

/** The passage a section starts at, for the reading position. */
export function firstPassage(section: Section): string | undefined {
  return section.blocks[0];
}

export interface ReadingPrefs {
  size: number;
  spacing: number;
  contrast: "normal" | "high" | "dark";
}

export const DEFAULT_PREFS: ReadingPrefs = { size: 20, spacing: 1.6, contrast: "normal" };

/** Reading preferences from storage, with anything missing or out of range set to the default. */
export function readPrefs(raw: string | null): ReadingPrefs {
  try {
    const p = JSON.parse(raw ?? "{}") as Partial<ReadingPrefs>;
    return {
      size: typeof p.size === "number" && p.size >= 14 && p.size <= 40 ? p.size : DEFAULT_PREFS.size,
      spacing: typeof p.spacing === "number" && p.spacing >= 1.2 && p.spacing <= 2.4 ? p.spacing : DEFAULT_PREFS.spacing,
      contrast: p.contrast === "high" || p.contrast === "dark" ? p.contrast : "normal",
    };
  } catch {
    return { ...DEFAULT_PREFS };
  }
}
