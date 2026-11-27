// Words and ordering for the findings view (checklist 2.03), kept apart from the page so they can be tested without
// a window. Every state is said in words; colour only repeats it.

import type { FileReport, Finding, Report, Role, Status, Verdict } from "./types.ts";

export const STATUS_WORDS: Record<Status, string> = {
  fail: "Fail",
  review_required: "Review required",
  warning: "Warning",
  pass: "Pass",
  not_applicable: "Not applicable",
};

/** Problems first: the order findings are listed in. */
export const STATUS_ORDER: Status[] = ["fail", "review_required", "warning", "pass", "not_applicable"];

export const VERDICT_WORDS: Record<Verdict, string> = {
  fail: "Not ready: some checks failed",
  review_required: "No check failed, but some need a person to listen or decide",
  pass_with_warnings: "Passes, with warnings to consider",
  pass: "Passes every check",
};

export const ROLE_WORDS: Record<Role, string> = {
  opening_credits: "Opening credits",
  section: "Section (chapter)",
  closing_credits: "Closing credits",
  retail_sample: "Retail sample",
};

export function sortFindings(findings: Finding[]): Finding[] {
  return [...findings].sort((a, b) => STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status));
}

/** The most serious status among findings (ignoring "not applicable" unless that is all there is). */
export function worst(findings: Finding[]): Status {
  for (const s of STATUS_ORDER) if (findings.some((f) => f.status === s)) return s;
  return "not_applicable";
}

export function count(findings: Finding[], status: Status): number {
  return findings.filter((f) => f.status === status).length;
}

/** One line on where a file stands, in the terms of what it is (checklist 2.02). */
export function fileHeadline(f: FileReport): string {
  const fails = count(f.findings, "fail");
  const reviews = count(f.findings, "review_required");
  const warnings = count(f.findings, "warning");
  const problems = [
    fails ? `${fails} failed` : "",
    reviews ? `${reviews} to review` : "",
    warnings ? `${warnings} ${warnings === 1 ? "warning" : "warnings"}` : "",
  ].filter(Boolean);
  if (f.contents !== "MP3" && f.contents !== "WAV") return "Not a file this program can check: see below.";
  if (f.checked_as === "master") {
    return problems.length
      ? `Lossless master: ${problems.join(", ")}. Its MP3 must be checked too before upload.`
      : "Lossless master: its levels and spacing pass. Export it as MP3 and check the MP3 before upload.";
  }
  return problems.length ? `${problems.join(", ")}.` : "Passes every machine check for ACX.";
}

export function clock(seconds: number): string {
  const m = Math.floor(seconds / 60);
  const s = seconds - m * 60;
  return `${m}:${s.toFixed(1).padStart(4, "0")}`;
}

export function regionLabel(f: Finding): string | null {
  if (!f.region) return null;
  return `${clock(f.region.start_seconds)} to ${clock(f.region.end_seconds)}`;
}

/** What to listen to for a finding: its region, with a second of context either side, at least two seconds long. */
export function listenRange(f: Finding): { start: number; end: number } | null {
  if (!f.region) return null;
  const start = Math.max(0, f.region.start_seconds - 1);
  const end = Math.max(start + 2, f.region.end_seconds + 1);
  return { start, end };
}

export function bytes(n: number | null): string {
  if (n === null) return "";
  if (n < 1_000_000) return `${Math.max(1, Math.round(n / 1000))} KB`;
  return `${(n / 1_000_000).toFixed(1)} MB`;
}

export function duration(seconds: number | null): string {
  if (seconds === null) return "";
  if (seconds < 60) return `${seconds.toFixed(1)} s`;
  const t = Math.round(seconds);
  const h = Math.floor(t / 3600);
  const m = Math.floor(t / 60) % 60;
  const s = t % 60;
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
}

export function facts(f: FileReport): string {
  const parts = [f.contents];
  if (f.sample_rate) parts.push(`${(f.sample_rate / 1000).toLocaleString("en-US")} kHz`);
  if (f.channels) parts.push(f.channels === 1 ? "mono" : f.channels === 2 ? "stereo" : `${f.channels} channels`);
  if (f.duration_seconds !== null) parts.push(duration(f.duration_seconds));
  parts.push(bytes(f.file_bytes));
  if (f.role) parts.push(f.role);
  return parts.filter(Boolean).join(", ");
}

/** The counts line for a report. */
export function countsLine(r: Report): string {
  const s = r.summary;
  return `${s.fail} failed, ${s.review_required} need review, ${s.warning} ${s.warning === 1 ? "warning" : "warnings"}, ${s.pass} passed`;
}

/** What the person must hear before upload: every review-required finding, file by file, then the book's. */
export function toReview(r: Report): Finding[] {
  return [...r.files.flatMap((f) => f.findings), ...r.book].filter((f) => f.status === "review_required");
}
