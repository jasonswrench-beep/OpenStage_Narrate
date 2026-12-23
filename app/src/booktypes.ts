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
  /** The book's copyright line as it is said in the closing credits; empty when there is none. */
  copyright: string;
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
  not_saved: string | null;
}

export interface ProjectView {
  folder: string;
  manifest: Manifest;
  blocks: Block[];
  orphanedNotes: string[];
  openReport: OpenReport | null;
  /** Why the last changes are not saved yet (a full disk); they are kept, and saved once there is room. */
  unsaved: string | null;
  /** The room left on the project's disk, as recording time at 48 kHz, 24-bit; null if it could not be read. */
  room: Room | null;
}

/** Room on the disk for recording (checklist 8.02). */
export interface Room {
  free_bytes: number;
  minutes: number;
  level: "enough" | "low" | "very_low";
  /** Said when the level is not enough. */
  words: string | null;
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
  | { op: "set_details"; title: string; author: string; narrator: string; copyright: string }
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
  | { op: "accept_suggestion"; pickup: string; by: string; at: string }
  | { op: "sign_off"; section: string | null; by: string; role: string; approved: boolean; notes: string; at: string }
  | { op: "set_review_place"; section: string; position: number; speed: number }
  | { op: "save_preset"; preset: Preset }
  | { op: "remove_preset"; name: string }
  | { op: "choose_preset"; section: string | null; choice: PresetChoice }
  | { op: "set_trim"; section: string; trim_db: number }
  | { op: "set_split"; section: string; points: SplitPoint[] }
  | { op: "set_cover"; cover: null }
  | { op: "confirm_asset"; item: AssetCheck; by: string; at: string };

// ---- Mastering and delivery (phase 07) ----
export interface Preset {
  name: string;
  narrator: string;
  setup: string;
  high_pass_hz?: number | null;
  /** Removes mains hum found in the approved room tone (7b.07); left out when off. */
  remove_hum?: boolean;
  /** A few bands of equalisation (7b.08), after the expander; left out when none. */
  eq?: EqBand[];
  noise_reduction?: { reduction_db: number } | null;
  expander?: { above_room_tone_db: number; ratio: number; range_db: number; release_ms: number } | null;
  compressor?: { threshold_db: number; ratio: number; attack_ms: number; release_ms: number; makeup_db: number } | null;
  de_esser?: { frequency_hz: number; threshold_db: number; max_reduction_db: number } | null;
  gain_db: number;
  limiter?: { ceiling_db: number; release_ms: number; lookahead_ms: number } | null;
}
export type PresetChoice = { use: "book" } | { use: "unprocessed" } | { use: "named"; preset: string };
export type Stage = "hum" | "high_pass" | "noise_reduction" | "expander" | "eq" | "compressor" | "de_esser" | "gain" | "limiter";
export interface Measured {
  rms_db: number;
  sample_peak_db: number;
  noise_floor_db: number | null;
}
export interface Master {
  id: string;
  section: string;
  file: string;
  edit_revision: number;
  text_revision: string | null;
  preset: Preset | null;
  source: string;
  trim_db?: number;
  sample_rate: number;
  frames: number;
  sha256: string;
  rendered_at: string;
  measured?: Measured | null;
  room_tone?: string | null;
  voice_change_db?: number | null;
  /** The frequencies mains hum was removed at (7b.07); left out when none. */
  hum_removed_hz?: number[];
}
export interface MasterRow {
  section: string;
  heading: string;
  role: SectionRole;
  state: "none" | "current" | "stale";
  master: Master | null;
  preset: string | null;
  choice: PresetChoice | null;
  trimDb: number;
  hasEdit: boolean;
  seconds: number;
  rate: number;
}
export interface Plan {
  trim_db: number;
  expected_rms_db: number;
  limiting_db: number;
  expected_floor_db: number | null;
  attention: string[];
  floor_before_db: number | null;
  room_tone: string | null;
  voice_change_db: number | null;
  hum_removed_hz: number[];
  hum_looked_for: boolean;
}
export interface SplitPoint {
  at: number;
  heading: string;
}
export interface SplitSuggestion {
  point: SplitPoint;
  pause: [number, number] | null;
}
export type AssetCheck = "credits" | "cover" | "file_names" | "sample_content" | "continuation_headings";
export type Ready = { state: "current"; master: string } | { state: "stale"; master: string } | { state: "not_mastered" } | { state: "not_recorded" };
export interface Part {
  file_name: string;
  title: string;
  from: number;
  to: number;
  seconds: number;
  heading: string | null;
}
export interface Asset {
  section: string;
  group: "opening_credits" | "body" | "closing_credits" | "retail_sample";
  spoken_heading: string;
  ready: Ready;
  parts: Part[];
}
export type Status = "fail" | "review_required" | "warning" | "pass" | "not_applicable";
export interface AssetList {
  listening: Asset[];
  samples: Asset[];
  problems: string[];
  warnings: string[];
  confirmations: { item: AssetCheck; what: string; by: [string, string] | null; out_of_date: boolean }[];
  cover: { status: Status; words: string }[];
  /** Why the book's signoff does not settle the spoken headings and the sound; null when an approved signoff stands. */
  book_signoff: string | null;
}
export interface DeliveryIssue {
  file: string | null;
  section: string | null;
  status: Status;
  rule_id: string;
  words: string;
  file_seconds: number | null;
  edit_frame: number | null;
}
export interface DeliveryManifest {
  created: string;
  files: { file: string; seconds: number; bytes: number; copied_from?: string | null }[];
  complete: boolean;
  incomplete: string[];
  check_verdict: string;
  lame_version: string;
  changes?: { previous: string; made_again: string[]; added: string[]; removed: string[]; unchanged: string[] } | null;
}
export interface DeliverView {
  sections: MasterRow[];
  presets: Preset[];
  bookPreset: string | null;
  list: AssetList;
  encoder: { found: boolean; version: string | null; problem: string | null };
  latest: { folder: string; manifest: DeliveryManifest } | null;
  running: boolean;
  cover: { file: string; original_name: string; sha256: string } | null;
  fileLimitSeconds: number;
  sampleLimitSeconds: number;
  /** Said when mastering what needs it, or making the package, will not fit on the disk. */
  masterRoom: string | null;
  packageRoom: string | null;
}
export interface DeliverFinished {
  folder: string | null;
  promoted: boolean;
  complete: boolean;
  issues: DeliveryIssue[];
  error: string | null;
}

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
  /** Set when the scan suggested it (checklist 7b.09). */
  suggested?: Suggested;
}
export type Issue = "click" | "plosive" | "loud_breath" | "noise_spike" | "clipping" | "long_pause" | "abrupt_cut";
export interface Suggested {
  issue: Issue;
  reviewed: boolean;
  pieces?: string[];
}
/** What a scan sent to the queue (checklist 7b.09). */
export interface SuggestDone {
  found: number;
  added: number;
  already: number;
  dismissed: number;
  /** Found but not sent, past the most of each one scan sends. */
  clicksLeft: number;
  plosivesLeft: number;
  clicksSent: number;
  plosivesSent: number;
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
  /** What repairing a suggestion does, when it can be repaired here (an open suggestion). */
  repair: string | null;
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
  | { edit: "insert_room_tone"; at: number; len: number; take: string | null; gain_db: number }
  | { edit: "turn_down"; from: number; to: number; by_db: number }
  | { edit: "rebuild"; from: number; to: number; take: string; start: number }
  | { edit: "undo_rebuild"; segment: string }
  | { edit: "match"; from: number; to: number; tone: ToneMatch | null };

/** One band of equalisation (7b.08). */
export type EqShape = "low_shelf" | "peak" | "high_shelf";
export interface EqBand {
  shape: EqShape;
  hz: number;
  gain_db: number;
  q: number;
}
/** A pickup's piece matched to the audio around it (7b.08). */
export interface ToneMatch {
  pickup: string;
  gain_db: number;
  eq?: EqBand[];
}
export interface MatchSuggestion {
  gainDb: number;
  eq: EqBand[];
  levelBeforeDb: number;
  /** Per band (low, low-mid, mid, presence, air): how much more of it the audio around has than the pickup. */
  toneBeforeDb: number[];
  toneAfterDb: number[];
  pickupSpeechSeconds: number;
  aroundSpeechSeconds: number;
}
export interface PickupMatch {
  pickup: string;
  from: number;
  to: number;
  matched: ToneMatch | null;
  suggestion: MatchSuggestion | null;
  refusal: string | null;
}
/** One recording session's room tone in a chapter (7b.08). */
export interface SessionRoom {
  session: number;
  started: string;
  device: string;
  seconds: number;
  main: boolean;
  roomDb: number | null;
  roomSeconds: number;
  bandsDb: number[];
  levelDiffDb: number | null;
  characterHz: number | null;
  characterDiffDb: number | null;
  warning: string | null;
  unsure: string | null;
}
export interface MatchScan {
  revision: number;
  pickups: PickupMatch[];
  sessions: SessionRoom[];
}

/** A mouth click found (7b.04): the span to rebuild, how far it stands out, and whether a rebuild is clearly
 * cleaner than leaving it. */
export interface Click {
  from: number;
  to: number;
  strengthDb: number;
  /** How loud it is against the speech around it (dB, negative under it): the list is ranked by it. */
  loudnessDb: number;
  clear: boolean;
}

/** A search for clicks, and the edit revision it was made on. */
export interface ClickScan {
  revision: number;
  clicks: Click[];
}

/** A plosive found (checklist 7b.05): its span in frames of the edited audio, how far its low end stands over the
 * sound around it, and how far softening turns it down (dB). */
export interface Plosive {
  from: number;
  to: number;
  strengthDb: number;
  cutDb: number;
}

/** A search for plosives, and the edit revision it was made on. */
export interface PlosiveScan {
  revision: number;
  plosives: Plosive[];
}

/** A breath found (7b.06): its span, its level and the speech's around it (dBFS), and whether it is louder. */
export interface Breath {
  from: number;
  to: number;
  levelDb: number;
  /** null when there is no speech near it. */
  speechDb: number | null;
  loud: boolean;
}

export interface BreathScan {
  revision: number;
  breaths: Breath[];
}

export interface SegmentView {
  id: string;
  start: number;
  len: number;
  take: string | null;
  sourceStart: number;
  roomTone: boolean;
  /** Rebuilt from the audio either side (7b.03). */
  repair: boolean;
  /** A plosive softened (7b.05), rather than a span rebuilt. */
  softened: boolean;
  /** How far a turn-down lowered it (a breath lowered, 7b.06, or a selection turned down, 7b.03), or null. */
  loweredDb: number | null;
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

export type TakeKind = "reading" | "room_tone" | "repair";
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
  /** The input was lost while nothing was being recorded, and has been closed: why, once. */
  inputLost: string | null;
  settings: BoothSettings;
  /** The recording time left on the project's disk, while armed. */
  room: Room | null;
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
