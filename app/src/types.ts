// The shapes the Rust side sends. The report keeps the engine's own field names (snake_case), so the JSON the window
// shows is the JSON a person can save; the session is the window's own (camelCase).

export type Status = "fail" | "review_required" | "warning" | "pass" | "not_applicable";
export type Purpose = "delivery" | "master" | "by_file";
export type Verdict = "fail" | "review_required" | "pass_with_warnings" | "pass";
export type Role = "opening_credits" | "section" | "closing_credits" | "retail_sample";
export type Mode = "files" | "package";

export interface Region {
  start_seconds: number;
  end_seconds: number;
}

export interface Finding {
  rule_id: string;
  rule_title: string;
  status: Status;
  file: string | null;
  measured: string | null;
  measured_value: number | null;
  expected: string;
  action: string;
  region: Region | null;
  note: string | null;
}

export interface FileReport {
  file: string;
  path: string;
  file_bytes: number;
  file_sha256: string;
  contents: string;
  sample_rate: number | null;
  channels: number | null;
  duration_seconds: number | null;
  rms_db: number | null;
  sample_peak_db: number | null;
  true_peak_db: number | null;
  noise_floor_db: number | null;
  head_seconds: number | null;
  tail_seconds: number | null;
  role: string | null;
  checked_as: Purpose;
  findings: Finding[];
}

export interface Summary {
  verdict: Verdict;
  fail: number;
  review_required: number;
  warning: number;
  pass: number;
  not_applicable: number;
}

export interface Report {
  tool: string;
  engine_version: string;
  profile_id: string;
  profile_version: string;
  profile_name: string;
  profile_custom: boolean;
  measurement_version: string;
  purpose: Purpose;
  checked_at: string | null;
  package: boolean;
  files: FileReport[];
  book: Finding[];
  summary: Summary;
}

export interface FileView {
  name: string;
  folder: string;
  role: Role | null;
  bytes: number | null;
  missing: boolean;
}

export interface SessionView {
  files: FileView[];
  mode: Mode;
  running: boolean;
  hasReport: boolean;
  stale: string[];
  unchecked: string[];
  notice: string | null;
}

export interface Progress {
  done: number;
  total: number;
  current: string | null;
}
