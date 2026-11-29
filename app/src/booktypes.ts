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
  takes: Take[];
  timebase: { sample_rate: number };
  /** Each section's edited audio (phase 05); the editor reads the details through `edit_view`. */
  timelines?: { section: string; revision: number; ripple: boolean; sample_rate: number }[];
}

export interface OpenReport {
  replayed: number;
  discarded_partial_line: boolean;
  missing: string[];
  leftover_temp: boolean;
  recovered_takes: { take: string; seconds: number; failed: string | null }[];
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
  | { op: "lock_revision"; revision: string }
  | { op: "remove_mark"; take: string; index: number }
  | { op: "set_room_tone"; take: string; setup: RoomToneSetup }
  | { op: "set_checkpoint"; take: string; checkpoint: Checkpoint | null }
  | { op: "set_discarded"; take: string; discarded: boolean }
  | { op: "resolve_mark"; take: string; index: number; resolved: boolean }
  | { op: "create_timeline"; section: string; takes: string[] }
  | { op: "edit"; section: string; edit: Edit }
  | { op: "undo"; section: string }
  | { op: "redo"; section: string }
  | { op: "set_ripple"; section: string; ripple: boolean }
  | { op: "add_pickup"; section: string; position: number; span: number; block: string | null; text: PickupText; by: string; at: string }
  | { op: "edit_pickup"; pickup: string; text: PickupText; by: string; at: string }
  | { op: "set_pickup_status"; pickup: string; status: PickupStatus; reason: string; by: string; at: string }
  | { op: "pickup_recorded"; pickup: string; take: string; by: string; at: string }
  | { op: "place_pickup"; pickup: string; edit: Edit; by: string; at: string }
  | { op: "sign_off"; section: string | null; by: string; role: string; approved: boolean; notes: string; at: string }
  | { op: "set_review_place"; section: string; position: number; speed: number };

// ---- Proofing and pickups (phase 06) ----
export type PickupKind = "misread" | "omission" | "addition" | "repetition" | "mispronunciation" | "noise" | "pacing" | "performance" | "edit" | "other";
export type PickupStatus = "open" | "recorded" | "placed" | "verified" | "accepted" | "dismissed";
export interface TakeFrame {
  take: string;
  frame: number;
}
export interface PickupEvent {
  at: string;
  by: string;
  what: string;
  edit_revision: number;
}
export interface PickupText {
  kind: PickupKind;
  replacement: string;
  context_before: string;
  context_after: string;
  note: string;
  clip: boolean;
}
export interface Pickup extends PickupText {
  id: string;
  section: string;
  block: string | null;
  text_revision: string | null;
  heard: TakeFrame | null;
  span: number;
  logged_position: number;
  logged_revision: number;
  status: PickupStatus;
  resolution?: string;
  take: string | null;
  placed: TakeFrame | null;
  verified: TakeFrame | null;
  history: PickupEvent[];
}
export interface PickupPlace {
  position: number | null;
  found: "fix" | "heard" | "passage" | "nowhere";
}
export interface PickupRow {
  pickup: Pickup;
  place: PickupPlace;
  attention: string | null;
  chapter: string;
  rate: number;
}
export interface Signoff {
  section: string | null;
  by: string;
  role: string;
  at: string;
  approved: boolean;
  notes: string;
  revisions: [string, number][];
  unresolved: string[];
  deviations: string[];
}
export interface SignoffState {
  latest: Signoff | null;
  stale: string | null;
}
export interface ReviewPlace {
  section: string;
  position: number;
  speed: number;
}
export interface ProofView {
  pickups: PickupRow[];
  section: string | null;
  length: number;
  rate: number;
  links: PassageLink[];
  chapter: SignoffState | null;
  book: SignoffState;
  review: ReviewPlace | null;
}
export interface Exported {
  folder: string;
  files: string[];
}

/** One edit to a section's audio (phase 05). Positions are frames in the chapter before the edit. */
export type Edit =
  | { edit: "split"; at: number }
  | { edit: "delete"; from: number; to: number }
  | { edit: "trim"; segment: string; start: number; len: number }
  | { edit: "move"; from: number; to: number; dest: number }
  | { edit: "gain"; from: number; to: number; gain_db: number }
  | { edit: "fades"; segment: string; fade_in: number; fade_out: number }
  | { edit: "crossfade"; segment: string; frames: number }
  | { edit: "insert"; at: number; take: string; start: number; len: number; crossfade: number }
  | { edit: "replace"; from: number; to: number; take: string; start: number; len: number; crossfade: number }
  | { edit: "punch_in"; at: number; take: string; start: number; crossfade: number }
  | { edit: "room_tone"; from: number; to: number; take: string | null; gain_db: number }
  | { edit: "insert_room_tone"; at: number; len: number; take: string | null; gain_db: number };

export interface SegmentView {
  id: string;
  start: number;
  len: number;
  take: string | null;
  sourceStart: number;
  roomTone: boolean;
  gainDb: number;
  fadeIn: number;
  fadeOut: number;
  crossfade: number;
}
export interface PassageLink {
  block: string;
  position: number | null;
  take: string | null;
  review: string | null;
}
export interface MarkLink {
  take: string;
  index: number;
  kind: MarkKind;
  note: string;
  resolved: boolean;
  position: number | null;
}
export interface EditView {
  section: string;
  rate: number;
  length: number;
  ripple: boolean;
  revision: number;
  segments: SegmentView[];
  links: PassageLink[];
  marks: MarkLink[];
  undo: string | null;
  redo: string | null;
  undoCount: number;
  repeatedRoomTone: [number, number][];
  roomTone: string | null;
  punch: { at: number; preroll: number; take: string } | null;
}
export interface Tried {
  joins: number[];
  length: number;
  label: string;
}
export interface Bleed {
  correlation: number;
  level_db: number;
  delay_frames: number;
  audible: boolean;
}
export interface PunchDone {
  label: string;
  bleed: Bleed;
  overruns: number;
  book: BookView;
}

// ---- Takes and the booth (phase 04) ----

export interface DeviceInfo {
  host: string;
  name: string;
  device_rate: number;
  device_channels: number;
  sample_format: string;
  channel: number;
}

export type TakeKind = "reading" | "room_tone";
export type TakeStatus =
  | { state: "recording" }
  | { state: "complete" }
  | { state: "interrupted"; reason: string }
  | { state: "recovered"; recovered_file: string; header_frames: number };
export type MarkKind = "issue" | "overrun" | "pause";
export interface Mark {
  frame: number;
  kind: MarkKind;
  note: string;
  resolved?: boolean;
}
export interface Anchor {
  block: string;
  frame: number;
}
export interface RoomToneSetup {
  microphone: string;
  gain: string;
  position: string;
  approved: boolean;
}
export type Review = "pending" | "approved" | "needs_work";
export interface Checkpoint {
  review: Review;
  notes: string;
}
export interface Take {
  id: string;
  kind: TakeKind;
  section: string | null;
  revision: string | null;
  file: string;
  started: string;
  device: DeviceInfo;
  sample_rate: number;
  bits: number;
  frames: number;
  status: TakeStatus;
  anchors: Anchor[];
  marks: Mark[];
  room_tone?: RoomToneSetup | null;
  checkpoint?: Checkpoint | null;
  discarded: boolean;
}

export type RecorderState = "idle" | "recording" | "paused";
export interface Levels {
  state: RecorderState;
  peak_db: number;
  rms_db: number;
  clipped: number;
  take_peak_db: number;
  monitoring: boolean;
  recorded_frames: number;
  written_frames: number;
  recorded_seconds: number;
  overrun_frames: number;
  interrupted: string | null;
}
export interface BoothSettings {
  input: string | null;
  channel: number;
  bits: number;
  output: string | null;
}
export interface BoothView {
  armed: DeviceInfo | null;
  monitorProblem: string | null;
  take: { id: string; kind: TakeKind; section: string | null } | null;
  levels: Levels | null;
  ended: string | null;
  settings: BoothSettings;
}
export interface DeviceView {
  name: string;
  isDefault: boolean;
  rate: number;
  channels: number;
  format: string;
  problem: string | null;
}
export interface Devices {
  inputs: DeviceView[];
  outputs: DeviceView[];
  settings: BoothSettings;
}
export interface TakeInfo {
  seconds: number;
  peakDb: number;
  rmsDb: number;
  clipped: number;
  issues: string[];
}
