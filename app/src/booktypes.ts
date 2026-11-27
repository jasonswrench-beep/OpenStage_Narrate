// The book project's shapes as the Rust side sends them. The manifest keeps the engine's own names (snake_case), as in
// project.json; the window's wrappers are camelCase.

export type SectionRole = "opening_credits" | "front_matter" | "chapter" | "back_matter" | "closing_credits" | "retail_sample";

export type Flag = { flag: "tracked_changes" | "footnote" | "comment" | "table" | "image" | "uncertain_order" | "list_item" | "added_heading" };

export type BlockKind = { kind: "heading"; level: number } | { kind: "paragraph" } | { kind: "scene_break" } | { kind: "table" };

export type Block = BlockKind & { id: string; text: string; flags?: Flag[]; origin?: string };
export type Draft = BlockKind & { text: string; flags: Flag[]; origin: string | null };

export interface Section {
  id: string;
  role: SectionRole;
  spoken_heading: string;
  retail_title: string;
  file_name: string;
  file_name_set: boolean;
  blocks: string[];
}

export type NoteKind =
  | { kind: "pronunciation"; word: string; respelling: string }
  | { kind: "character"; name: string }
  | { kind: "viewpoint" }
  | { kind: "general" };

export type NoteTarget = { to: "book" } | { to: "section"; id: string } | { to: "block"; id: string };

export type Note = NoteKind & { id: string; applies_to: NoteTarget; text: string; reference?: string; link?: string };

export interface ReadingPosition {
  section: string;
  block: string;
  offset: number;
}

export interface RevisionInfo {
  id: string;
  number: number;
  imported_at: string;
  source: { file: string; original_name: string; kind: string; sha256: string; bytes: number };
  blocks_file: string;
  locked: boolean;
}

export interface MediaRef {
  id: string;
  kind: string;
  file: string;
}

export interface Manifest {
  id: string;
  title: string;
  author: string;
  narrator: string;
  created: string;
  modified: string;
  revisions: RevisionInfo[];
  current_revision: string | null;
  recording_revision: string | null;
  sections: Section[];
  notes: Note[];
  reading: ReadingPosition | null;
  media: MediaRef[];
}

export interface OpenReport {
  replayed: number;
  discarded_partial_line: boolean;
  missing: string[];
  leftover_temp: boolean;
}

export interface ProjectView {
  folder: string;
  manifest: Manifest;
  blocks: Block[];
  orphanedNotes: string[];
  openReport: OpenReport | null;
}

export interface ProposedSection {
  spoken_heading: string;
  role: SectionRole;
  start: number;
}

export interface Preview {
  kind: string;
  original_name: string;
  drafts: Draft[];
  sections: ProposedSection[];
  title: string | null;
  notices: string[];
}

export interface Changes {
  unchanged: number;
  changed: { id: string; before: string; after: string }[];
  added: string[];
  removed: { id: string; text: string }[];
}

export interface BookView {
  project: ProjectView | null;
  preview: { preview: Preview; isRevision: boolean } | null;
  lastImport: { revision: string; changes: Changes | null } | null;
  recent: { name: string; folder: string }[];
  notice: string | null;
}

/** The engine's operations, as JSON. */
export type Op =
  | { op: "set_details"; title: string; author: string; narrator: string }
  | { op: "add_section"; index: number; role: SectionRole; spoken_heading: string }
  | { op: "split_section"; section: string; at_block: string; spoken_heading: string }
  | { op: "merge_with_next"; section: string }
  | { op: "remove_empty_section"; section: string }
  | { op: "rename"; section: string; spoken_heading: string | null; retail_title: string | null; file_name: string | null }
  | { op: "move_section"; section: string; to: number }
  | { op: "set_role"; section: string; role: SectionRole }
  | { op: "add_note"; kind: NoteKind; applies_to: NoteTarget; text: string; reference: string | null; link: string | null }
  | { op: "edit_note"; note: string; kind: NoteKind; applies_to: NoteTarget; text: string; reference: string | null; link: string | null }
  | { op: "remove_note"; note: string }
  | { op: "set_reading"; position: ReadingPosition }
  | { op: "lock_revision"; revision: string };
