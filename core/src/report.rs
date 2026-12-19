//! Results (checklist 1.09): five states, findings that say what was found and what to do, and the report that
//! pins the profile and measurement versions.

use crate::analysis::Region;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Fail,
    ReviewRequired,
    Warning,
    Pass,
    NotApplicable,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Pass => "Pass",
            Status::Fail => "Fail",
            Status::Warning => "Warning",
            Status::ReviewRequired => "Review required",
            Status::NotApplicable => "Not applicable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub rule_id: String,
    pub rule_title: String,
    pub status: Status,
    /// The file this is about (its name); None for a finding about the whole book.
    pub file: Option<String>,
    /// What was found, in words with units ("-17.42 dB RMS").
    pub measured: Option<String>,
    /// The unrounded number behind `measured`, when there is one.
    pub measured_value: Option<f64>,
    /// What the rule asks for ("between -23 and -18 dB RMS").
    pub expected: String,
    /// What to do, in plain words. Empty only for a pass.
    pub action: String,
    /// Where to listen, when the finding comes from part of the file.
    pub region: Option<Region>,
    /// Extra detail (how sure the measurement is, what was assumed).
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileReport {
    pub file: String,
    pub path: String,
    pub file_bytes: u64,
    pub file_sha256: String,
    /// "MP3", "WAV" or "not audio".
    pub contents: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub duration_seconds: Option<f64>,
    pub rms_db: Option<f64>,
    pub sample_peak_db: Option<f64>,
    /// Diagnostic only; decides nothing.
    pub true_peak_db: Option<f64>,
    pub noise_floor_db: Option<f64>,
    pub head_seconds: Option<f64>,
    pub tail_seconds: Option<f64>,
    /// The role the package gave this file, if any.
    pub role: Option<String>,
    /// How this file was judged: as a file to upload or as a master.
    pub checked_as: Purpose,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// At least one check failed.
    Fail,
    /// No check failed, but something must be listened to or decided by a person. Machine checks alone never give
    /// an unconditional pass.
    ReviewRequired,
    /// No failures and nothing left for a person, but warnings to consider.
    PassWithWarnings,
    Pass,
}

impl Verdict {
    pub fn words(self) -> &'static str {
        match self {
            Verdict::Fail => "Not ready: some checks failed",
            Verdict::ReviewRequired => "No check failed, but some need a person to listen or decide",
            Verdict::PassWithWarnings => "Passes, with warnings to consider",
            Verdict::Pass => "Passes every check",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub verdict: Verdict,
    pub fail: usize,
    pub review_required: usize,
    pub warning: usize,
    pub pass: usize,
    pub not_applicable: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// The files are meant to be uploaded as they are.
    Delivery,
    /// The files are lossless masters; format rules do not apply, levels do (and the MP3s must be checked too).
    Master,
    /// Each file on its own terms: a WAV as a master, anything else as a file to upload (checklist 2.02, file mode).
    ByFile,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub tool: String,
    pub engine_version: String,
    pub profile_id: String,
    pub profile_version: String,
    pub profile_name: String,
    pub profile_custom: bool,
    pub measurement_version: String,
    pub purpose: Purpose,
    /// When the check ran (UTC, ISO 8601), set by the program or command line; None in tests so results compare.
    pub checked_at: Option<String>,
    /// Whether a package manifest gave the files roles and an order.
    pub package: bool,
    pub files: Vec<FileReport>,
    pub book: Vec<Finding>,
    pub summary: Summary,
}

impl Report {
    pub fn all_findings(&self) -> impl Iterator<Item = &Finding> {
        self.files.iter().flat_map(|f| f.findings.iter()).chain(self.book.iter())
    }
}

pub fn summarise(findings: &[&Finding]) -> Summary {
    let count = |s: Status| findings.iter().filter(|f| f.status == s).count();
    let (fail, review, warning) = (count(Status::Fail), count(Status::ReviewRequired), count(Status::Warning));
    let verdict = if fail > 0 {
        Verdict::Fail
    } else if review > 0 {
        Verdict::ReviewRequired
    } else if warning > 0 {
        Verdict::PassWithWarnings
    } else {
        Verdict::Pass
    };
    Summary { verdict, fail, review_required: review, warning, pass: count(Status::Pass), not_applicable: count(Status::NotApplicable) }
}

/// The report as plain text: the verdict first, then each file's problems, then the book, then what was checked.
pub fn to_text(r: &Report) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "{}", r.summary.verdict.words());
    let _ = writeln!(
        s,
        "{} failed, {} need review, {} warnings, {} passed, {} not applicable",
        r.summary.fail, r.summary.review_required, r.summary.warning, r.summary.pass, r.summary.not_applicable
    );
    let _ = writeln!(
        s,
        "Profile: {}. Measurement: {}. Checked as {}.{}",
        r.profile_name,
        r.measurement_version,
        match r.purpose {
            Purpose::Delivery => "files to upload",
            Purpose::Master => "lossless masters",
            Purpose::ByFile => "each file on its own (WAVs as masters, MP3s as files to upload)",
        },
        if r.package { " With a package list." } else { "" }
    );
    for f in &r.files {
        let _ = writeln!(s, "\n{}  ({})", f.file, describe_file(f));
        let mut shown = f.findings.iter().filter(|x| x.status != Status::Pass && x.status != Status::NotApplicable).peekable();
        if shown.peek().is_none() {
            let _ = writeln!(s, "  Every machine check passed.");
        }
        for x in shown {
            write_finding(&mut s, x);
        }
    }
    if !r.book.is_empty() {
        let _ = writeln!(s, "\nThe book as a whole");
        for x in r.book.iter().filter(|x| x.status != Status::NotApplicable) {
            write_finding(&mut s, x);
        }
    }
    s
}

fn describe_file(f: &FileReport) -> String {
    let mut parts = vec![f.contents.clone()];
    if let Some(sr) = f.sample_rate {
        parts.push(format!("{} Hz", sr));
    }
    if let Some(c) = f.channels {
        parts.push(if c == 1 { "mono".into() } else if c == 2 { "stereo".into() } else { format!("{c} channels") });
    }
    if let Some(d) = f.duration_seconds {
        parts.push(crate::check::format_duration(d));
    }
    if let Some(role) = &f.role {
        parts.push(role.clone());
    }
    parts.join(", ")
}

fn write_finding(s: &mut String, x: &Finding) {
    s.push_str("  ");
    s.push_str(&finding_sentence(x));
    s.push('\n');
}

/// One finding in words: status, check, what was found against what was expected, where to listen, any note, and
/// what to do. The text report, the PDF and the window all use this.
pub fn finding_sentence(x: &Finding) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = write!(s, "{}: {}.", x.status.word(), x.rule_title);
    match (&x.measured, x.status) {
        (Some(m), Status::Pass) => {
            let _ = write!(s, " ({m})");
        }
        // A rule with no numeric limit states its requirement as a sentence.
        (Some(m), _) if x.expected.contains(' ') && x.expected.starts_with(char::is_uppercase) => {
            let _ = write!(s, " Found {m}. Required: {}.", x.expected);
        }
        (Some(m), _) => {
            let _ = write!(s, " Found {m}; expected {}.", x.expected);
        }
        (None, _) => {}
    }
    if let Some(r) = x.region {
        let _ = write!(s, " At {}.", crate::check::format_region(r));
    }
    if let Some(n) = &x.note {
        let _ = write!(s, " ({n})");
    }
    if !x.action.is_empty() {
        let _ = write!(s, " {}", x.action);
    }
    s
}

/// The current time in UTC as ISO 8601 ("2026-11-27T10:00:00Z"), without a date library.
pub fn utc_now() -> String {
    utc_at(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64)
}

/// A time in seconds since 1970 in UTC as ISO 8601, as `utc_now` writes it.
pub fn utc_at(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}
