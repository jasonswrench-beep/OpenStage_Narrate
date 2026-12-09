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

// ---- Scrolling the text at a reading pace (owner's request, 2026-12-03) ------------------------------------------
// The text moves up at the narrator's pace in words a minute: the section's height over its words gives the distance
// per word. A guide, not a measurement: the narrator speeds it up or slows it down, and scrolling by hand still works.

export const PACE_DEFAULT = 150;
export const PACE_MIN = 60;
export const PACE_MAX = 300;
export const PACE_STEP = 10;

/** A pace held to the range, in steps of ten words a minute. */
export function clampPace(n: number): number {
  if (!Number.isFinite(n)) return PACE_DEFAULT;
  return Math.max(PACE_MIN, Math.min(PACE_MAX, Math.round(n / PACE_STEP) * PACE_STEP));
}

/** The pace from storage, or the default. */
export function readPace(raw: string | null): number {
  const n = Number(raw);
  return raw && Number.isFinite(n) && n > 0 ? clampPace(n) : PACE_DEFAULT;
}

/** How far the text moves each second (pixels) for a pace, a section's words and its height on screen. */
export function pacePixelsPerSecond(wordsPerMinute: number, wordCount: number, heightPx: number): number {
  if (wordCount <= 0 || heightPx <= 0) return 0;
  return (wordsPerMinute / 60) * (heightPx / wordCount);
}

/** The pace in words: "150 words a minute, scrolling". */
export function paceWords(wordsPerMinute: number, running: boolean, held: boolean): string {
  return `${wordsPerMinute} words a minute${running ? (held ? ", held while the take is paused" : ", scrolling") : ""}.`;
}

// ---- Getting a book ready to record (owner's request, 2026-12-03) -----------------------------------------------
// The steps from an imported manuscript to recording, each done or not from the project itself, so the narrator
// always sees what comes next. Checking how the manuscript was read is in the import preview, before anything exists.

export type ReadyKey = "import" | "details" | "credits" | "lock" | "room_tone" | "record";

export interface ReadyStep {
  key: ReadyKey;
  title: string;
  done: boolean;
  /** What to do, or what is done, in words. */
  detail: string;
}

export function readySteps(m: Manifest): ReadyStep[] {
  const has = (role: SectionRole) => m.sections.some((s) => s.role === role);
  const takes = m.takes.filter((t) => !t.discarded);
  const recorded = m.sections.filter((s) => takes.some((t) => t.kind === "reading" && t.section === s.id)).length;
  const missingCredits = [!has("opening_credits") && "opening", !has("closing_credits") && "closing"].filter(Boolean);
  const imported = !!m.current_revision;
  return [
    {
      key: "import",
      title: "Import the manuscript",
      done: imported,
      detail: imported
        ? "Imported. A later version of the manuscript comes in as a revised manuscript."
        : "Word (.docx), EPUB, Markdown or plain text. An older Word .doc: open it in Word and save it as .docx first. A PDF cannot be read reliably: use the file it was made from.",
    },
    {
      key: "details",
      title: "Add the author and narrator",
      done: !!m.author.trim() && !!m.narrator.trim(),
      detail: m.author.trim() && m.narrator.trim() ? `${m.title} by ${m.author}, narrated by ${m.narrator}.` : "The credits and the delivery use them. Under Book details.",
    },
    {
      key: "credits",
      title: "Add the opening and closing credits",
      done: missingCredits.length === 0,
      detail: missingCredits.length === 0
        ? "Both are in the outline."
        : `No manuscript has them: ACX requires opening and closing credits, recorded as files of their own. Missing: the ${missingCredits.join(" and ")} credits.`,
    },
    {
      key: "lock",
      title: "Lock the text for recording",
      done: imported && m.recording_revision === m.current_revision,
      detail: imported && m.recording_revision === m.current_revision ? "Locked: takes are recorded against this revision." : "Once the text is approved. Takes then match the text they were read from, even after a revised manuscript comes in.",
    },
    {
      key: "room_tone",
      title: "Record room tone",
      done: takes.some((t) => t.kind === "room_tone"),
      detail: takes.some((t) => t.kind === "room_tone") ? "Recorded." : "About a minute of the room with you sitting still and quiet, in the booth. The editor fills gaps with it.",
    },
    {
      key: "record",
      title: "Record each section",
      done: m.sections.length > 0 && recorded === m.sections.length,
      detail: `${recorded} of ${m.sections.length} section(s) have a take.`,
    },
  ];
}

/** Suggested words for a credits section, from the book's details; a gap is shown where a detail is missing. */
export function creditsWords(m: Manifest, role: SectionRole): string | null {
  const author = m.author.trim() || "[the author]";
  const narrator = m.narrator.trim() || "[the narrator]";
  if (role === "opening_credits") return `${m.title}. Written by ${author}. Narrated by ${narrator}.`;
  // The copyright line, when there is one, is said last before "The end", ending with one full stop.
  const copyright = (m.copyright ?? "").trim().replace(/[.\s]+$/, "");
  if (role === "closing_credits") return `This has been ${m.title}, written by ${author}, narrated by ${narrator}.${copyright ? ` ${copyright}.` : ""} The end.`;
  return null;
}
