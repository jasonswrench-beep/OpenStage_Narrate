//! Checking files against a profile (checklist 1.07 and 1.08): measure each file once, apply each rule with the
//! profile's own limits, then the rules about the book as a whole.
//!
//! Decisions use unrounded values. One tolerance applies: a level within `DB_TOLERANCE` (0.0001 dB) of a limit, or a
//! time within `SECONDS_TOLERANCE`, counts as at the limit, so floating-point rounding in a decoder cannot turn an
//! exact −18.00 dB into a failure. That is a hundred times finer than any meter shows. Values near a limit are
//! printed with four decimals so the reason for the result is visible.

use crate::analysis::Region;
use crate::intake::{self, Container, Intake, IntakeIssue};
use crate::mp3::BitrateMode;
use crate::profile::{CheckKind, Comparator, Profile, Rule, Scope, Severity};
use crate::report::{self, FileReport, Finding, Purpose, Report, Status};
use crate::roomtone::{self, NoiseFloor, RoomTone};
use crate::spacing::{self, Confidence, Spacing};
use crate::wav::WavIssue;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DB_TOLERANCE: f64 = 1e-4;
pub const SECONDS_TOLERANCE: f64 = 1e-6;

/// What a person set for one file after listening.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FileOverride {
    /// The region of room tone to measure the noise floor from.
    pub room_tone: Option<Region>,
    /// Where the reading starts and ends, for head and tail spacing.
    pub content: Option<Region>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    OpeningCredits,
    Section,
    ClosingCredits,
    RetailSample,
}

impl Role {
    pub fn words(self) -> &'static str {
        match self {
            Role::OpeningCredits => "opening credits",
            Role::Section => "section",
            Role::ClosingCredits => "closing credits",
            Role::RetailSample => "retail sample",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManifestEntry {
    /// The file's name (not its path).
    pub file: String,
    pub role: Role,
    #[serde(default)]
    pub title: Option<String>,
}

/// A package list: every file the book needs, in listening order, with its role. Roles are given by a person,
/// never guessed from file names.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub files: Vec<ManifestEntry>,
}

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub purpose: Purpose,
    pub manifest: Option<Manifest>,
    /// Keyed by file name.
    pub overrides: HashMap<String, FileOverride>,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self { purpose: Purpose::Delivery, manifest: None, overrides: HashMap::new() }
    }
}

/// Everything measured about one file.
#[derive(Debug, Clone)]
pub struct Measured {
    pub intake: Intake,
    pub room: Option<RoomTone>,
    pub spacing: Option<Spacing>,
}

pub fn measure_file(path: &Path, ov: &FileOverride) -> Measured {
    measure_file_with(path, ov, &|| false).expect("never cancelled")
}

/// As `measure_file`, but stops early and returns None when `cancelled` says so (it is asked between pieces).
pub fn measure_file_with(path: &Path, ov: &FileOverride, cancelled: &dyn Fn() -> bool) -> Option<Measured> {
    let intake = intake::inspect_with(path, cancelled)?;
    let (room, spacing) = match &intake.analysis {
        Some(a) => {
            let mut room = roomtone::find(a);
            if let Some(r) = ov.room_tone {
                room.noise_floor = roomtone::measure_region(a, r);
            }
            let sp = match ov.content {
                Some(c) => spacing::chosen(a, c),
                None => spacing::estimate(a, room.noise_floor.rms_db()),
            };
            (Some(room), Some(sp))
        }
        None => (None, None),
    };
    Some(Measured { intake, room, spacing })
}

// ---- Formatting -------------------------------------------------------------------------------------------------

/// A duration to the hundredth of a second, as ACX Audio Lab shows run times ("14:14.49", "2:00:00.00").
pub fn format_duration(s: f64) -> String {
    if (s * 100.0).round() < 6000.0 {
        return format!("{s:.2} s");
    }
    let total = (s * 100.0).round() as u64;
    let (cs, secs) = (total % 100, total / 100);
    let (h, m, sec) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{sec:02}.{cs:02}") } else { format!("{m}:{sec:02}.{cs:02}") }
}

fn clock(s: f64) -> String {
    let m = (s / 60.0).floor();
    format!("{}:{:05.2}", m as u64, s - m * 60.0)
}

pub fn format_region(r: Region) -> String {
    format!("{} to {}", clock(r.start_seconds), clock(r.end_seconds))
}

/// A number with two decimals, or four when it is within 0.01 of a limit (so a near miss is visible).
fn num(v: f64, limits: &[f64]) -> String {
    let near = limits.iter().any(|l| (v - l).abs() < 0.01);
    let s = if near { format!("{v:.4}") } else { format!("{v:.2}") };
    s.replace('-', "\u{2212}")
}

fn limit_num(v: f64) -> String {
    let s = if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v}") };
    s.replace('-', "\u{2212}")
}

fn expected_words(rule: &Rule) -> String {
    let u = rule.units.as_deref().map(|u| format!(" {u}")).unwrap_or_default();
    match &rule.comparator {
        Comparator::None => rule.requirement.trim_end_matches('.').to_string(),
        Comparator::Equals { value } => match value {
            serde_json::Value::String(s) => s.to_uppercase(),
            v => format!("{v}{u}"),
        },
        Comparator::AtMost { value } => format!("no more than {}{u}", limit_num(*value)),
        Comparator::AtLeast { value } => format!("at least {}{u}", limit_num(*value)),
        Comparator::Between { min, max } => format!("between {} and {}{u}", limit_num(*min), limit_num(*max)),
        Comparator::Spacing { recommended_min, max } => {
            format!("{} to {}{u} (more than {}{u} is not allowed)", limit_num(*recommended_min), limit_num(*max), limit_num(*max))
        }
    }
}

// ---- Findings ---------------------------------------------------------------------------------------------------

struct F<'a> {
    rule: &'a Rule,
    file: Option<String>,
}

impl F<'_> {
    fn make(&self, status: Status, measured: Option<(String, Option<f64>)>, action: Option<String>, region: Option<Region>, note: Option<String>) -> Finding {
        let action = match status {
            Status::Pass | Status::NotApplicable => action.unwrap_or_default(),
            _ => action.unwrap_or_else(|| self.rule.guidance.clone()),
        };
        Finding {
            rule_id: self.rule.id.clone(),
            rule_title: self.rule.title.clone(),
            status,
            file: self.file.clone(),
            measured: measured.as_ref().map(|m| m.0.clone()),
            measured_value: measured.and_then(|m| m.1),
            expected: expected_words(self.rule),
            action,
            region,
            note,
        }
    }
    fn na(&self, why: &str) -> Finding {
        self.make(Status::NotApplicable, None, None, None, Some(why.to_string()))
    }
    fn severity(&self) -> Status {
        match self.rule.severity {
            Severity::Fail => Status::Fail,
            Severity::Warning => Status::Warning,
        }
    }
    /// Applies a numeric comparator.
    fn compare(&self, v: f64, tol: f64, shown: String, region: Option<Region>, note: Option<String>) -> Finding {
        let ok = match self.rule.comparator {
            Comparator::AtMost { value } => v <= value + tol,
            Comparator::AtLeast { value } => v >= value - tol,
            Comparator::Between { min, max } => v >= min - tol && v <= max + tol,
            _ => true,
        };
        let status = if ok { Status::Pass } else { self.severity() };
        self.make(status, Some((shown, Some(v))), None, region, note)
    }
}

fn limits(c: &Comparator) -> Vec<f64> {
    match *c {
        Comparator::AtMost { value } | Comparator::AtLeast { value } => vec![value],
        Comparator::Between { min, max } => vec![min, max],
        Comparator::Spacing { recommended_min, max } => vec![recommended_min, max],
        _ => vec![],
    }
}

fn name_ok(name: &str) -> (bool, Vec<char>) {
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let bad: Vec<char> = stem.chars().filter(|c| !(c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))).collect();
    (bad.iter().all(|c| c.is_ascii()), bad)
}

fn issue_words(i: &IntakeIssue) -> (Status, String) {
    match i {
        IntakeIssue::Empty => (Status::Fail, "the file is empty".into()),
        IntakeIssue::Unreadable { reason } => (Status::Fail, format!("it could not be read ({reason})")),
        IntakeIssue::WavDamaged { issue: WavIssue::DataShorterThanHeader { header_bytes, available_bytes } } => (
            Status::Fail,
            format!("it is cut short: the header promises {header_bytes} bytes of audio but only {available_bytes} are there"),
        ),
        IntakeIssue::WavDamaged { issue: WavIssue::HeaderSizeUnset { .. } } => {
            (Status::Fail, "its header was never finished, as when a recording stops without being saved".into())
        }
        IntakeIssue::WavDamaged { issue: WavIssue::PartialFrame { extra_bytes } } => {
            (Status::Warning, format!("it ends partway through a sample ({extra_bytes} stray bytes were ignored)"))
        }
        IntakeIssue::WavDamaged { issue: WavIssue::RiffSizeMismatch { .. } } => {
            (Status::Warning, "its header gives the wrong total size (usually harmless)".into())
        }
        IntakeIssue::Mp3Truncated => (Status::Fail, "its last MP3 frame is cut off".into()),
        IntakeIssue::Mp3UnsyncedBytes { bytes } => {
            (Status::Warning, format!("{bytes} bytes between frames belong to no frame (damage, or a tag this program does not know)"))
        }
        _ => (Status::Pass, String::new()),
    }
}

/// The file rules for one measured file.
/// How a file is judged under a purpose: in file mode a WAV is a master and anything else a file to upload.
pub fn purpose_for(purpose: Purpose, container: Container) -> Purpose {
    match (purpose, container) {
        (Purpose::ByFile, Container::Wav) => Purpose::Master,
        (Purpose::ByFile, _) => Purpose::Delivery,
        (p, _) => p,
    }
}

pub fn evaluate_file(m: &Measured, profile: &Profile, purpose: Purpose) -> Vec<Finding> {
    let i = &m.intake;
    let purpose = purpose_for(purpose, i.container);
    let a = i.analysis.as_ref();
    let master = purpose == Purpose::Master;
    let mut out = Vec::new();
    for rule in profile.rules.iter().filter(|r| r.scope == Scope::File) {
        let f = F { rule, file: Some(i.file_name.clone()) };
        let lim = limits(&rule.comparator);
        let unread = "the file could not be read, so this was not measured";
        let finding = match rule.id.as_str() {
            "acx.file.format" => match (i.container, master) {
                (Container::Unknown, _) => {
                    let unopened = i.issues.iter().find_map(|x| match x {
                        IntakeIssue::Unreadable { reason } if i.file_bytes == 0 => Some(format!("a file that could not be opened ({reason})")),
                        _ => None,
                    });
                    let what = unopened.unwrap_or_else(|| if i.file_bytes == 0 { "an empty file".into() } else { "not audio this program reads".into() });
                    f.make(Status::Fail, Some((what, None)), None, None, None)
                }
                (Container::Wav, true) => f.na("a lossless master is not uploaded; check the MP3 made from it too"),
                (Container::Mp3, _) => f.make(Status::Pass, Some(("MP3".into(), None)), None, None, None),
                (Container::Wav, false) => f.make(f.severity(), Some(("WAV (a lossless master, not a delivery file)".into(), None)), None, None, None),
            },
            "acx.file.integrity" if i.container == Container::Unknown && i.file_bytes > 0 => f.na("the file is not audio, so it was not decoded"),
            "acx.file.integrity" => {
                let problems: Vec<(Status, String)> = i.issues.iter().map(issue_words).filter(|(s, _)| *s != Status::Pass).collect();
                if problems.is_empty() {
                    f.make(Status::Pass, None, None, None, None)
                } else {
                    let worst = problems.iter().map(|p| p.0).min().unwrap();
                    let words = problems.iter().map(|p| p.1.clone()).collect::<Vec<_>>().join("; ");
                    f.make(worst, Some((words, None)), None, None, None)
                }
            }
            "acx.file.name" => {
                if master {
                    f.na("a master's name is not uploaded")
                } else {
                    let (ascii_only, bad) = name_ok(&i.file_name);
                    let misleading = i.issues.iter().find_map(|x| match x {
                        IntakeIssue::MisleadingExtension { extension, contents } => Some(format!("it is named .{extension} but is {}", contents.word())),
                        IntakeIssue::UnexpectedExtension { extension } if i.container != Container::Unknown => {
                            Some(format!("its extension .{extension} is not .mp3"))
                        }
                        _ => None,
                    });
                    if let Some(m) = misleading {
                        f.make(f.severity(), Some((m, None)), Some(format!("Rename the file so its extension matches what it is. {}", rule.guidance)), None, None)
                    } else if !bad.is_empty() {
                        let chars: String = bad.iter().collect();
                        let status = if ascii_only { Status::Warning } else { f.severity() };
                        f.make(status, Some((format!("the name contains {chars:?}"), None)), None, None, None)
                    } else {
                        f.make(Status::Pass, None, None, None, None)
                    }
                }
            }
            "acx.file.sample_rate" => match (a, master) {
                (_, true) => f.na("checked on the MP3 made from this master"),
                (None, _) => f.na(unread),
                (Some(a), _) => {
                    let ok = matches!(&rule.comparator, Comparator::Equals { value } if value.as_f64() == Some(a.sample_rate as f64));
                    f.make(if ok { Status::Pass } else { f.severity() }, Some((format!("{} Hz", a.sample_rate), Some(a.sample_rate as f64))), None, None, None)
                }
            },
            "acx.file.bitrate" => match (&i.mp3, master) {
                (_, true) => f.na("checked on the MP3 made from this master"),
                (None, _) => f.na("only an MP3 has a bit rate"),
                (Some(scan), _) => {
                    let min = match rule.comparator {
                        Comparator::AtLeast { value } => value,
                        _ => 0.0,
                    };
                    match &scan.bitrate_mode {
                        BitrateMode::Cbr { kbps } => {
                            let ok = *kbps as f64 >= min;
                            f.make(if ok { Status::Pass } else { f.severity() }, Some((format!("{kbps} kbps CBR"), Some(*kbps as f64))), None, None, None)
                        }
                        BitrateMode::Vbr { min_kbps, max_kbps } => f.make(
                            f.severity(),
                            Some((format!("variable bit rate, {min_kbps} to {max_kbps} kbps"), None)),
                            None,
                            None,
                            scan.tag.map(|t| format!("the file's {t:?} tag was also read")),
                        ),
                        BitrateMode::Inconclusive { reason } => f.make(
                            Status::ReviewRequired,
                            Some(("could not be determined".into(), None)),
                            Some("Export the file again as CBR and check it again.".into()),
                            None,
                            Some(reason.clone()),
                        ),
                    }
                }
            },
            "acx.file.rms" => match a {
                None => f.na(unread),
                Some(a) => f.compare(a.rms_db, DB_TOLERANCE, format!("{} dB RMS", num(a.rms_db, &lim)), None, None),
            },
            "acx.file.peak" => match a {
                None => f.na(unread),
                Some(a) => {
                    let r = Region::new((a.sample_peak_seconds - 0.5).max(0.0), (a.sample_peak_seconds + 0.5).min(a.duration_seconds));
                    let note = (a.clipped_samples > 0).then(|| format!("{} samples at full scale (clipped)", a.clipped_samples));
                    f.compare(a.sample_peak_db, DB_TOLERANCE, format!("{} dBFS", num(a.sample_peak_db, &lim)), Some(r), note)
                }
            },
            // Checklist 7b.10: a warning only, and only while the samples themselves pass; over the limit, the sample
            // peak's failure says it.
            "acx.file.true_peak" => match a {
                None => f.na(unread),
                Some(a) => {
                    let sample_limit = profile.rule("acx.file.peak").and_then(|r| match r.comparator {
                        Comparator::AtMost { value } => Some(value),
                        _ => None,
                    });
                    match sample_limit {
                        Some(l) if a.sample_peak_db > l + DB_TOLERANCE => {
                            f.na("the samples themselves are over the peak limit: see the sample peak's check")
                        }
                        _ => {
                            let r = Region::new((a.true_peak_seconds - 0.5).max(0.0), (a.true_peak_seconds + 0.5).min(a.duration_seconds));
                            let over = a.true_peak_db - a.sample_peak_db;
                            let note = Some(format!(
                                "sample peak {} dBFS; the waveform between samples rises {} dB higher",
                                num(a.sample_peak_db, &[]),
                                num(over.max(0.0), &[])
                            ));
                            f.compare(a.true_peak_db, DB_TOLERANCE, format!("{} dBTP", num(a.true_peak_db, &lim)), Some(r), note)
                        }
                    }
                }
            },
            "acx.file.noise_floor" => match &m.room {
                None => f.na(unread),
                Some(rt) => match &rt.noise_floor {
                    NoiseFloor::Measured { rms_db, region, source } => {
                        let how = match source {
                            roomtone::RegionSource::Automatic => "room tone found automatically",
                            roomtone::RegionSource::Chosen => "room tone chosen by a person",
                        };
                        f.compare(*rms_db, DB_TOLERANCE, format!("{} dB RMS", num(*rms_db, &lim)), Some(*region), Some(how.into()))
                    }
                    NoiseFloor::Intermittent { rms_db, loudest_window_db, region, .. } => f.make(
                        Status::ReviewRequired,
                        Some((format!("{} dB RMS, with a sudden sound up to {} dB", num(*rms_db, &lim), num(*loudest_window_db, &[])), Some(*rms_db))),
                        Some("Listen to this stretch. If it holds a click or knock, choose a steadier stretch of room tone to measure, or remove the sound.".into()),
                        Some(*region),
                        None,
                    ),
                    NoiseFloor::Insufficient { reason, region, .. } => f.make(
                        Status::ReviewRequired,
                        None,
                        Some("Choose at least half a second of room tone in this file and check again.".into()),
                        *region,
                        Some(reason.clone()),
                    ),
                },
            },
            "acx.file.digital_silence" => match &m.room {
                None => f.na(unread),
                Some(rt) if rt.digital_silence.is_empty() => f.make(Status::Pass, None, None, None, None),
                Some(rt) => {
                    let total: f64 = rt.digital_silence.iter().map(|r| r.seconds()).sum();
                    f.make(
                        f.severity(),
                        Some((format!("{} stretch(es) of pure digital silence, {} in all", rt.digital_silence.len(), format_duration(total)), Some(total))),
                        None,
                        Some(rt.digital_silence[0]),
                        None,
                    )
                }
            },
            "acx.file.head_room_tone" | "acx.file.tail_room_tone" => match (&m.spacing, a) {
                (Some(sp), Some(a)) => spacing_finding(&f, sp, a.duration_seconds, rule.id.ends_with("head_room_tone")),
                _ => f.na(unread),
            },
            "acx.file.duration" => match a {
                None => f.na(unread),
                Some(a) => f.compare(a.duration_seconds / 60.0, SECONDS_TOLERANCE / 60.0, format_duration(a.duration_seconds), None, None),
            },
            "acx.file.size" => {
                if master {
                    f.na("a master is not uploaded")
                } else {
                    let mb = i.file_bytes as f64 / 1_000_000.0;
                    f.compare(mb, 0.0, format!("{mb:.1} MB"), None, Some("1 MB = 1,000,000 bytes".into()))
                }
            }
            other => f.na(&format!("this program does not know how to check rule {other}")),
        };
        out.push(finding);
    }
    out
}

fn spacing_finding(f: &F, sp: &Spacing, duration: f64, head: bool) -> Finding {
    let (seconds, region) = match sp.content {
        Some(c) if head => (sp.head_seconds, Region::new(0.0, c.start_seconds)),
        Some(c) => (sp.tail_seconds, Region::new(c.end_seconds, duration)),
        None => {
            return f.make(Status::ReviewRequired, None, Some("Listen to the file and mark where the reading starts and ends.".into()), None, sp.head_note.clone());
        }
    };
    let Comparator::Spacing { recommended_min, max } = f.rule.comparator else {
        return f.na("this rule needs a spacing comparator");
    };
    let shown = format!("{} s", num(seconds, &[recommended_min, max]));
    let (confidence, end_note) = if head { (sp.head_confidence, &sp.head_note) } else { (sp.tail_confidence, &sp.tail_note) };
    if confidence == Confidence::Low {
        return f.make(
            Status::ReviewRequired,
            Some((shown, Some(seconds))),
            Some(format!("Listen to the {} and mark where the reading {} if this is wrong.", if head { "start" } else { "end" }, if head { "starts" } else { "ends" })),
            Some(region),
            end_note.clone(),
        );
    }
    let note = (confidence == Confidence::Chosen).then(|| "boundary set by a person".to_string());
    let status = if seconds > max + SECONDS_TOLERANCE {
        f.severity()
    } else if seconds < recommended_min - SECONDS_TOLERANCE {
        Status::Warning
    } else {
        Status::Pass
    };
    let action = (status == Status::Warning).then(|| {
        format!("ACX recommends at least {} s of room tone here; add room tone {} the reading.", limit_num(recommended_min), if head { "before" } else { "after" })
    });
    f.make(status, Some((shown, Some(seconds))), action, (region.seconds() > 0.0).then_some(region), note)
}

// ---- The book ---------------------------------------------------------------------------------------------------

/// Compares names as people sort them: "Chapter 2" before "Chapter 10".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<(bool, String)> {
        let mut v: Vec<(bool, String)> = Vec::new();
        for c in s.to_lowercase().chars() {
            let d = c.is_ascii_digit();
            match v.last_mut() {
                Some((ld, t)) if *ld == d => t.push(c),
                _ => v.push((d, c.to_string())),
            }
        }
        v
    }
    let (pa, pb) = (parts(a), parts(b));
    for (x, y) in pa.iter().zip(&pb) {
        let o = match (x.0, y.0) {
            (true, true) => {
                let (xs, ys) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
                xs.len().cmp(&ys.len()).then(xs.cmp(ys))
            }
            _ => x.1.cmp(&y.1),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    pa.len().cmp(&pb.len())
}

/// The book rules. With `Purpose::ByFile` (each file on its own) nobody has said the files are one book, so a
/// mismatch that would refuse a book is a warning, and the credit and sample reviews do not apply.
pub fn evaluate_book(files: &[Measured], profile: &Profile, manifest: Option<&Manifest>, purpose: Purpose) -> Vec<Finding> {
    let single_files = purpose == Purpose::ByFile && manifest.is_none();
    let mut out = Vec::new();
    let readable: Vec<&Measured> = files.iter().filter(|m| m.intake.readable()).collect();
    let names: Vec<&str> = files.iter().map(|m| m.intake.file_name.as_str()).collect();
    let roles: HashMap<&str, Role> = manifest.map(|m| m.files.iter().map(|e| (e.file.as_str(), e.role)).collect()).unwrap_or_default();
    let has_role = |r: Role| roles.values().any(|x| *x == r);
    let no_package = "no package list gives the files roles and an order, so this was not checked";

    for rule in profile.rules.iter().filter(|r| r.scope == Scope::Book) {
        let f = F { rule, file: None };
        if rule.check == CheckKind::Listening {
            let applies = match rule.id.as_str() {
                "acx.review.credits" => (manifest.is_none() && !single_files) || has_role(Role::OpeningCredits) || has_role(Role::ClosingCredits),
                "acx.review.sample" => (manifest.is_none() && !single_files) || has_role(Role::RetailSample),
                _ => true,
            };
            out.push(if !files.is_empty() && applies {
                f.make(Status::ReviewRequired, None, None, None, Some("a person must listen; no measurement can confirm this".into()))
            } else {
                f.na("the package has no file this applies to")
            });
            continue;
        }
        let finding = match rule.id.as_str() {
            "acx.book.channels" => {
                if readable.len() < 2 {
                    f.na("there is only one readable file")
                } else {
                    let mut by: std::collections::BTreeMap<u16, Vec<&str>> = Default::default();
                    for m in &readable {
                        by.entry(m.intake.analysis.as_ref().unwrap().channels).or_default().push(&m.intake.file_name);
                    }
                    if by.len() == 1 {
                        let c = *by.keys().next().unwrap();
                        f.make(Status::Pass, Some((format!("all {}", if c == 1 { "mono" } else { "stereo" }), None)), None, None, None)
                    } else {
                        let words = by
                            .iter()
                            .map(|(c, n)| format!("{}: {}", if *c == 1 { "mono".to_string() } else if *c == 2 { "stereo".into() } else { format!("{c} channels") }, n.join(", ")))
                            .collect::<Vec<_>>()
                            .join("; ");
                        if single_files {
                            f.make(Status::Warning, Some((words, None)), None, None, Some("checked as single files: if they are one book, ACX will refuse mixed channels".into()))
                        } else {
                            f.make(f.severity(), Some((words, None)), None, None, None)
                        }
                    }
                }
            }
            "acx.book.duplicates" => {
                if files.len() < 2 {
                    f.na("there is only one file")
                } else {
                    let mut groups: Vec<String> = Vec::new();
                    let mut by_audio: HashMap<&str, Vec<&str>> = HashMap::new();
                    let mut by_file: HashMap<&str, Vec<&str>> = HashMap::new();
                    for m in files {
                        if !m.intake.file_sha256.is_empty() {
                            by_file.entry(&m.intake.file_sha256).or_default().push(&m.intake.file_name);
                        }
                        if let Some(a) = &m.intake.analysis {
                            if a.frames > 0 {
                                by_audio.entry(&a.audio_sha256).or_default().push(&m.intake.file_name);
                            }
                        }
                    }
                    let mut seen = std::collections::HashSet::new();
                    for g in by_file.values().chain(by_audio.values()).filter(|g| g.len() > 1) {
                        let mut g = g.clone();
                        g.sort();
                        let key = g.join(" = ");
                        if seen.insert(key.clone()) {
                            groups.push(key);
                        }
                    }
                    groups.sort();
                    if groups.is_empty() {
                        f.make(Status::Pass, None, None, None, None)
                    } else {
                        f.make(f.severity(), Some((format!("the same audio in {}", groups.join("; ")), None)), None, None, None)
                    }
                }
            }
            "acx.book.order" => match manifest {
                None => f.na(no_package),
                Some(m) => {
                    let mut actual: Vec<&str> = names.iter().copied().filter(|n| roles.get(n).is_some_and(|r| *r != Role::RetailSample)).collect();
                    actual.sort_by(|a, b| natural_cmp(a, b));
                    let expected: Vec<&str> = m.files.iter().filter(|e| e.role != Role::RetailSample && names.contains(&e.file.as_str())).map(|e| e.file.as_str()).collect();
                    if actual == expected {
                        f.make(Status::Pass, None, None, None, None)
                    } else {
                        f.make(
                            f.severity(),
                            Some((format!("sorted by name: {}", actual.join(", ")), None)),
                            Some(format!("{} The package order is: {}.", rule.guidance, expected.join(", "))),
                            None,
                            None,
                        )
                    }
                }
            },
            "acx.book.sections" => match manifest {
                None => f.na(no_package),
                Some(m) => {
                    let mut problems = Vec::new();
                    let listed: Vec<&str> = m.files.iter().map(|e| e.file.as_str()).collect();
                    for e in &m.files {
                        if !names.contains(&e.file.as_str()) {
                            problems.push(format!("{} ({}) is listed but missing", e.file, e.title.as_deref().unwrap_or(e.role.words())));
                        }
                    }
                    for (i, l) in listed.iter().enumerate() {
                        if listed[..i].contains(l) {
                            problems.push(format!("{l} is listed twice"));
                        }
                    }
                    for n in &names {
                        if !listed.contains(n) {
                            problems.push(format!("{n} is not in the package list"));
                        }
                    }
                    if !m.files.iter().any(|e| e.role == Role::Section) {
                        problems.push("the package has no sections".into());
                    }
                    if problems.is_empty() {
                        f.make(Status::Pass, None, None, None, None)
                    } else {
                        f.make(f.severity(), Some((problems.join("; "), None)), None, None, None)
                    }
                }
            },
            "acx.book.credits" => match manifest {
                None => f.na(no_package),
                Some(m) => {
                    let count = |r: Role| m.files.iter().filter(|e| e.role == r && names.contains(&e.file.as_str())).count();
                    let (o, c) = (count(Role::OpeningCredits), count(Role::ClosingCredits));
                    if o == 1 && c == 1 {
                        f.make(Status::Pass, None, None, None, None)
                    } else {
                        let w = |n: usize, what: &str| match n {
                            0 => format!("no {what} file"),
                            1 => String::new(),
                            n => format!("{n} {what} files"),
                        };
                        let words = [w(o, "opening credits"), w(c, "closing credits")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ");
                        f.make(f.severity(), Some((words, None)), None, None, None)
                    }
                }
            },
            "acx.book.sample" => match manifest {
                None => f.na(no_package),
                Some(m) => {
                    let samples: Vec<&Measured> = m
                        .files
                        .iter()
                        .filter(|e| e.role == Role::RetailSample)
                        .filter_map(|e| files.iter().find(|x| x.intake.file_name == e.file))
                        .collect();
                    match samples.as_slice() {
                        [] => f.make(f.severity(), Some(("no retail sample file".into(), None)), None, None, None),
                        [s] => match &s.intake.analysis {
                            None => f.make(Status::ReviewRequired, Some(("the sample could not be read".into(), None)), None, None, None),
                            Some(a) => {
                                let mut fi = f.compare(a.duration_seconds / 60.0, SECONDS_TOLERANCE / 60.0, format_duration(a.duration_seconds), None, None);
                                fi.file = Some(s.intake.file_name.clone());
                                fi
                            }
                        },
                        _ => f.make(f.severity(), Some((format!("{} retail samples", samples.len()), None)), Some("Keep one retail sample.".into()), None, None),
                    }
                }
            },
            other => f.na(&format!("this program does not know how to check rule {other}")),
        };
        out.push(finding);
    }
    out
}

// ---- Putting it together ----------------------------------------------------------------------------------------

/// Files to check from what a person gave: files as they are, folders opened one level down. Inside a folder, only
/// files that are WAV or MP3 by name or by contents are taken (a cover picture or a text file is left out), sorted
/// as people sort names.
pub fn collect_paths(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in inputs {
        if p.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect())
                .unwrap_or_default();
            inside.retain(|f| {
                let ext = f.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                matches!(ext.as_str(), "wav" | "wave" | "mp3") || {
                    let mut head = [0u8; 12];
                    std::fs::File::open(f).and_then(|mut h| std::io::Read::read(&mut h, &mut head)).is_ok_and(|n| n >= 4)
                        && (head.starts_with(b"RIFF") || head.starts_with(b"ID3"))
                }
            });
            inside.sort_by(|a, b| natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
            out.extend(inside);
        } else {
            out.push(p.clone());
        }
    }
    out
}

pub fn check(paths: &[PathBuf], profile: &Profile, opts: &CheckOptions) -> Report {
    let none = FileOverride::default();
    // Each file is measured on its own, so several are measured at once; the report keeps the files' order.
    let measured: Vec<Measured> = crate::par::map(paths, crate::par::threads(), |_, p| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        measure_file(p, opts.overrides.get(&name).unwrap_or(&none))
    });
    report_from(measured, profile, opts)
}

pub fn report_from(measured: Vec<Measured>, profile: &Profile, opts: &CheckOptions) -> Report {
    let roles: HashMap<String, Role> = opts.manifest.as_ref().map(|m| m.files.iter().map(|e| (e.file.clone(), e.role)).collect()).unwrap_or_default();
    let files: Vec<FileReport> = measured
        .iter()
        .map(|m| {
            let i = &m.intake;
            let a = i.analysis.as_ref();
            FileReport {
                file: i.file_name.clone(),
                path: i.path.clone(),
                file_bytes: i.file_bytes,
                file_sha256: i.file_sha256.clone(),
                contents: i.container.word().to_string(),
                sample_rate: a.map(|a| a.sample_rate),
                channels: a.map(|a| a.channels),
                duration_seconds: a.map(|a| a.duration_seconds),
                rms_db: a.map(|a| a.rms_db),
                sample_peak_db: a.map(|a| a.sample_peak_db),
                true_peak_db: a.map(|a| a.true_peak_db),
                noise_floor_db: m.room.as_ref().and_then(|r| r.noise_floor.rms_db()),
                head_seconds: m.spacing.as_ref().filter(|s| s.content.is_some()).map(|s| s.head_seconds),
                tail_seconds: m.spacing.as_ref().filter(|s| s.content.is_some()).map(|s| s.tail_seconds),
                role: roles.get(&i.file_name).map(|r| r.words().to_string()),
                checked_as: purpose_for(opts.purpose, i.container),
                findings: evaluate_file(m, profile, opts.purpose),
            }
        })
        .collect();
    let book = evaluate_book(&measured, profile, opts.manifest.as_ref(), opts.purpose);
    let all: Vec<&Finding> = files.iter().flat_map(|f| f.findings.iter()).chain(book.iter()).collect();
    let summary = report::summarise(&all);
    Report {
        tool: "OpenStage Narrate".into(),
        engine_version: crate::version().into(),
        profile_id: profile.id.clone(),
        profile_version: profile.version.clone(),
        profile_name: profile.display_name(),
        profile_custom: profile.custom,
        measurement_version: crate::analysis::MEASUREMENT_VERSION.into(),
        purpose: opts.purpose,
        checked_at: None,
        package: opts.manifest.is_some(),
        files,
        book,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_as_people_expect() {
        let mut v = vec!["Chapter 10.mp3", "Chapter 2.mp3", "chapter 1.mp3", "Chapter 02b.mp3"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["chapter 1.mp3", "Chapter 2.mp3", "Chapter 02b.mp3", "Chapter 10.mp3"]);
    }

    #[test]
    fn durations_show_hundredths_like_audio_lab() {
        assert_eq!(format_duration(854.49), "14:14.49");
        assert_eq!(format_duration(7200.0), "2:00:00.00");
        assert_eq!(format_duration(59.999), "1:00.00");
        assert_eq!(format_duration(119.996), "2:00.00");
    }

    #[test]
    fn numbers_near_a_limit_show_more_digits() {
        assert_eq!(num(-18.00004, &[-23.0, -18.0]), "\u{2212}18.0000");
        assert_eq!(num(-20.5, &[-23.0, -18.0]), "\u{2212}20.50");
    }

    #[test]
    fn file_names() {
        assert_eq!(name_ok("Chapter 01 - The Ledger.mp3"), (true, vec![]));
        assert_eq!(name_ok("Teodor's Shop.mp3"), (true, vec!['\'']));
        assert!(!name_ok("Café.mp3").0);
    }
}
