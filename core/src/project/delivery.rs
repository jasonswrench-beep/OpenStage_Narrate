//! Final-file validation (checklist 7.07) and protected exports (7.08).
//!
//! The package is encoded into `exports/staging/`, checked there with the same checker a person runs on any files
//! (the actual MP3s: frames, decoded samples), and given a manifest. Only then is the folder renamed into
//! `exports/delivery/` under a new number, so a delivery folder is always whole; earlier deliveries are never touched.
//! A package with a machine failure is never promoted. One still waiting on a person (a confirmation, a signoff) is
//! promoted but marked incomplete, in its manifest and a note beside the files.
//!
//! After an interruption the staging folder is kept: a retry keeps every file it finished that still has the
//! checksum it was recorded with, and makes the rest. A file whose source, stretch and settings are the same as a
//! file in the latest delivery is copied from it byte for byte instead of being encoded again, so replacing one
//! chapter leaves the others exactly as they were.

use super::assets::{self, AssetList, Group};
use super::export::{self, Job};
use super::model::*;
use super::proof;
use super::store::{sha_hex, write_atomic, Project};
use crate::check::{self, CheckOptions, ManifestEntry, Role};
use crate::encode::{self, Lame, Mp3Settings};
use crate::profile::Profile;
use crate::report::{Purpose, Report, Status};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const STAGING: &str = "exports/staging";
pub const DELIVERIES: &str = "exports/delivery";
pub const MANIFEST: &str = "manifest.json";
pub const FORMAT: &str = "openstage-narrate-delivery";
const DONE: &str = "done.json";

/// A folder inside the project, joined part by part so the path is written with the system's own separators.
pub fn folder_in(root: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
}

/// A finding tied to its file, its section, and where to listen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    /// The file (None for the package as a whole).
    pub file: Option<String>,
    pub section: Option<String>,
    pub status: Status,
    pub rule_id: String,
    /// The finding in words: the rule, what was measured, what to do.
    pub words: String,
    /// Where to listen in the file, in seconds, and the same place in the section's edit, in frames.
    pub file_seconds: Option<f64>,
    pub edit_frame: Option<u64>,
}

/// The checker's report on the encoded files, with every finding that is not a pass placed in the book.
#[derive(Debug, Clone)]
pub struct Validation {
    pub report: Report,
    pub issues: Vec<Issue>,
    /// Listening checks a person has settled: which rule, by what (a confirmation, the book's signoff).
    pub settled: Vec<(String, String)>,
}

impl Validation {
    pub fn fails(&self) -> usize {
        self.issues.iter().filter(|i| i.status == Status::Fail).count()
    }
}

fn role(g: Group) -> Role {
    match g {
        Group::OpeningCredits => Role::OpeningCredits,
        Group::Body => Role::Section,
        Group::ClosingCredits => Role::ClosingCredits,
        Group::RetailSample => Role::RetailSample,
    }
}

/// The check's package list: every file, in listening order, with its role and title.
fn package_list(list: &AssetList) -> check::Manifest {
    let files = list
        .listening
        .iter()
        .chain(&list.samples)
        .flat_map(|a| a.parts.iter().map(move |p| ManifestEntry { file: format!("{}.mp3", p.file_name), role: role(a.group), title: Some(p.title.clone()) }))
        .collect();
    check::Manifest { files }
}

/// Which listening rules people have already settled, and how.
fn settled(m: &Manifest, list: &AssetList) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let confirmed = |item: AssetCheck| list.confirmations.iter().find(|c| c.item == item).and_then(|c| c.by.clone());
    if let Some((by, at)) = confirmed(AssetCheck::Credits) {
        out.push(("acx.review.credits".into(), format!("credits confirmed by {by}, {at}")));
    }
    if let Some((by, at)) = confirmed(AssetCheck::SampleContent) {
        out.push(("acx.review.sample".into(), format!("sample confirmed by {by}, {at}")));
    }
    if let Ok(s) = proof::book_approval(m) {
        for rule in ["acx.review.headers", "acx.review.quality"] {
            out.push((rule.into(), format!("the book was signed off by {} ({}), {}", s.by, s.role, s.at)));
        }
    }
    out
}

/// Checks the encoded files in `folder` as a package (checklist 7.07).
pub fn validate(m: &Manifest, list: &AssetList, jobs: &[Job], folder: &Path, profile: &Profile) -> Validation {
    let paths: Vec<PathBuf> = jobs.iter().map(|j| folder.join(&j.file_name)).collect();
    let opts = CheckOptions { purpose: Purpose::Delivery, manifest: Some(package_list(list)), ..Default::default() };
    let mut report = check::check(&paths, profile, &opts);
    report.checked_at = Some(crate::report::utc_now());
    let settled = settled(m, list);
    let mut issues = Vec::new();
    for f in report.all_findings() {
        if matches!(f.status, Status::Pass | Status::NotApplicable) || settled.iter().any(|(r, _)| r == &f.rule_id) {
            continue;
        }
        let job = f.file.as_ref().and_then(|n| jobs.iter().find(|j| &j.file_name == n));
        let file_seconds = f.region.map(|r| r.start_seconds);
        let edit_frame = match (job, file_seconds) {
            (Some(j), Some(s)) => {
                let rate = m.timeline(&j.section).map(|t| t.sample_rate).unwrap_or(44100) as f64;
                Some(j.from + (s * rate).round() as u64)
            }
            _ => None,
        };
        let mut words = f.rule_title.clone();
        if let Some(x) = &f.measured {
            words.push_str(&format!(": {x}"));
        }
        if !f.action.is_empty() {
            words.push_str(&format!(". {}", f.action));
        }
        issues.push(Issue { file: f.file.clone(), section: job.map(|j| j.section.clone()), status: f.status, rule_id: f.rule_id.clone(), words, file_seconds, edit_frame });
    }
    Validation { report, issues, settled }
}

// ---- Delivery ---------------------------------------------------------------------------------------------------

/// One delivered file and everything it was made from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeliveredFile {
    pub file: String,
    pub role: String,
    pub section: String,
    pub title: String,
    /// The master and the stretch of it, and what the master came from.
    pub master: String,
    pub master_file: String,
    pub master_sha256: String,
    pub from: u64,
    pub to: u64,
    pub edit_revision: u64,
    pub text_revision: Option<String>,
    pub preset: Option<String>,
    pub trim_db: f64,
    pub seconds: f64,
    pub bytes: u64,
    pub sha256: String,
    /// The job's fingerprint: the same means the same file.
    pub job: String,
    /// Copied unchanged from an earlier delivery, rather than encoded again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeliveryManifest {
    pub format: String,
    pub version: u32,
    pub project: String,
    pub title: String,
    pub author: String,
    pub narrator: String,
    /// The book's copyright line, when one is set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copyright: String,
    pub created: String,
    pub program: String,
    pub profile: String,
    pub measurement_version: String,
    pub settings: Mp3Settings,
    pub lame_version: String,
    pub files: Vec<DeliveredFile>,
    /// The checker's verdict on the encoded files, before settled listening checks are taken into account.
    pub check_verdict: String,
    /// Ready to upload: no machine failure, nothing waiting on a person.
    pub complete: bool,
    /// Why not, in words.
    pub incomplete: Vec<String>,
    /// Listening checks people settled, and how.
    pub settled: Vec<(String, String)>,
    /// Worth fixing but not a refusal (from the asset list), in words.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// The cover picture, copied beside the files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<DeliveredCover>,
    /// What changed since the latest delivery before this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Changes>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeliveredCover {
    pub file: String,
    pub sha256: String,
    pub info: Option<crate::cover::CoverInfo>,
}

/// A delivery compared with the one before it (checklist 7.09).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Changes {
    pub previous: String,
    /// Files made again (their source or settings changed), new files, and files no longer in the package.
    pub made_again: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Files copied unchanged, byte for byte.
    pub unchanged: Vec<String>,
}

pub const REPORT_TEXT: &str = "check-report.txt";
pub const REPORT_JSON: &str = "check-report.json";

/// What a delivery run did.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// The delivery folder, or the staging folder if it was not promoted.
    pub folder: PathBuf,
    pub promoted: bool,
    pub manifest: DeliveryManifest,
    pub validation: Validation,
}

/// What makes a file what it is: its name, the master's bytes, the stretch, and the encoder and its settings.
fn fingerprint(j: &Job, master_sha: &str, settings: &Mp3Settings, lame_version: &str) -> String {
    sha_hex(format!("{}|{}|{}|{}|{}|{}|{}|{}", j.file_name, master_sha, j.from, j.to, settings.sample_rate, settings.kbps, settings.quality, lame_version).as_bytes())
}

fn file_sha(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha_hex(&b))
}

/// The latest delivery's folder, if there is one.
pub fn latest(root: &Path) -> Option<PathBuf> {
    let dir = folder_in(root, DELIVERIES);
    let mut names: Vec<String> = std::fs::read_dir(&dir).ok()?.filter_map(|e| e.ok()).filter(|e| e.path().join(MANIFEST).exists()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names.pop().map(|n| dir.join(n))
}

pub fn read_manifest(folder: &Path) -> Result<DeliveryManifest, String> {
    let text = std::fs::read_to_string(folder.join(MANIFEST)).map_err(|e| format!("{} has no delivery manifest: {e}", folder.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}'s manifest cannot be read: {e}", folder.display()))
}

/// Encodes, checks and (if nothing fails) promotes the package (checklist 7.08). `progress` is told the file's index
/// and the frames done and in all, and returns false to cancel; staging is then kept for a retry.
pub fn deliver(p: &Project, profile: &Profile, lame: &Lame, settings: &Mp3Settings, progress: impl FnMut(usize, u64, u64) -> bool + Send) -> Result<Outcome, String> {
    deliver_from(p.root(), &p.manifest, profile, lame, settings, progress)
}

/// As `deliver`, from the project's folder and a copy of its manifest, so it can run on a thread of its own while the
/// project stays open. It writes only under `exports/`; the manifest is never changed.
pub fn deliver_from(root: &Path, m: &Manifest, profile: &Profile, lame: &Lame, settings: &Mp3Settings, mut progress: impl FnMut(usize, u64, u64) -> bool + Send) -> Result<Outcome, String> {
    let list = assets::build(m, profile)?;
    if !list.problems.is_empty() {
        return Err(format!("the package cannot be made yet: {}", list.problems.join("; ")));
    }
    let jobs = export::jobs_from(m, &list)?;
    let lame_version = lame.version();
    let staging = folder_in(root, STAGING);
    std::fs::create_dir_all(&staging).map_err(|e| format!("could not make {}: {e}", staging.display()))?;

    // What an interrupted run finished: file name → (job fingerprint, checksum). Anything else in staging goes.
    let mut done: Vec<(String, String, String)> = std::fs::read_to_string(staging.join(DONE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let previous = latest(root).and_then(|f| read_manifest(&f).ok().map(|x| (f, x)));
    const CANCELLED: &str = "cancelled; the files finished so far are kept for the next try";
    let total: u64 = jobs.iter().map(|j| j.to - j.from).sum();
    // First, one at a time: what each file is made from, and the files that need no encoding (finished by an
    // interrupted run, or unchanged since the last delivery and copied from it).
    let mut plan = Vec::with_capacity(jobs.len());
    let mut to_encode = Vec::new();
    let mut before = 0u64;
    for (i, j) in jobs.iter().enumerate() {
        let master = m.masters.iter().find(|x| x.file == j.master).ok_or("a master is missing from the project")?;
        let fp = fingerprint(j, &master.sha256, settings, &lame_version);
        let target = staging.join(&j.file_name);
        let kept_sha = done.iter().find(|(n, f, sha)| n == &j.file_name && f == &fp && file_sha(&target).as_deref() == Some(sha)).map(|(_, _, sha)| sha.clone());
        let kept = kept_sha.is_some();
        // A file an interrupted run copied from the latest delivery is still that delivery's file, byte for byte.
        let mut copied_from = kept_sha.and_then(|sha| {
            previous.as_ref().and_then(|(folder, man)| man.files.iter().any(|f| f.job == fp && f.sha256 == sha).then(|| folder.file_name().map(|n| n.to_string_lossy().into_owned())).flatten())
        });
        if !kept {
            done.retain(|(n, _, _)| n != &j.file_name);
            let _ = std::fs::remove_file(&target);
            let reuse = previous.as_ref().and_then(|(folder, man)| man.files.iter().find(|f| f.job == fp && plain_file(&f.file)).map(|f| (folder.join(&f.file), f.sha256.clone(), folder)));
            match reuse {
                Some((src, sha, folder)) if file_sha(&src).as_deref() == Some(&sha) => {
                    std::fs::copy(&src, &target).map_err(|e| format!("could not copy {}: {e}", src.display()))?;
                    copied_from = folder.file_name().map(|n| n.to_string_lossy().into_owned());
                    let sha = file_sha(&target).ok_or("a file just copied cannot be read")?;
                    done.push((j.file_name.clone(), fp.clone(), sha));
                    write_atomic(&staging.join(DONE), serde_json::to_string(&done).map_err(|e| e.to_string())?.as_bytes())?;
                }
                _ => to_encode.push(i),
            }
        }
        if kept || copied_from.is_some() {
            before += j.to - j.from;
            if !progress(i, before, total) {
                return Err(CANCELLED.into());
            }
        }
        plan.push((master, fp, target, copied_from));
    }
    // Then the files to encode, several at once (crate::par). Progress is the frames done across all of them; a
    // cancel stops every file being made, and the files finished before it are recorded for the next try.
    struct Shared<'a, F> {
        progress: F,
        each: Vec<u64>,
        done: &'a mut Vec<(String, String, String)>,
    }
    let shared = std::sync::Mutex::new(Shared { progress, each: vec![0; jobs.len()], done: &mut done });
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let results = crate::par::map(&to_encode, crate::par::threads(), |_, &i| -> Result<(), String> {
        use std::sync::atomic::Ordering::Relaxed;
        if cancel.load(Relaxed) {
            return Err(CANCELLED.into());
        }
        let (j, (_, fp, target, _)) = (&jobs[i], &plan[i]);
        let tell = |d: u64| {
            let mut s = shared.lock().unwrap();
            s.each[i] = d;
            let now = before + s.each.iter().sum::<u64>();
            if !(s.progress)(i, now, total) {
                cancel.store(true, Relaxed);
            }
            !cancel.load(Relaxed)
        };
        let e = encode::encode_wav(lame, settings, &root.join(&j.master), j.from, j.to, target, |d, _| tell(d))?;
        if !e.problems.is_empty() {
            return Err(format!("{} did not come out as asked: {}", j.file_name, e.problems.join("; ")));
        }
        let sha = file_sha(target).ok_or("a file just made cannot be read")?;
        let mut s = shared.lock().unwrap();
        s.done.push((j.file_name.clone(), fp.clone(), sha));
        write_atomic(&staging.join(DONE), serde_json::to_string(&*s.done).map_err(|e| e.to_string())?.as_bytes())?;
        drop(s);
        if !tell(j.to - j.from) {
            return Err(CANCELLED.into());
        }
        Ok(())
    });
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    if let Some(e) = results.into_iter().find_map(|r| r.err()) {
        return Err(e);
    }
    let mut files = Vec::new();
    for (j, (master, fp, target, copied_from)) in jobs.iter().zip(plan) {
        let target = &target;
        let sec = m.section(&j.section).ok_or("a section is missing")?;
        let part = list.listening.iter().chain(&list.samples).find(|a| a.section == j.section).and_then(|a| a.parts.iter().find(|x| format!("{}.mp3", x.file_name) == j.file_name));
        let bytes = std::fs::metadata(&target).map(|x| x.len()).unwrap_or(0);
        files.push(DeliveredFile {
            file: j.file_name.clone(),
            role: role(assets_group(sec.role)).words().into(),
            section: j.section.clone(),
            title: part.map(|x| x.title.clone()).unwrap_or_default(),
            master: master.id.clone(),
            master_file: master.file.clone(),
            master_sha256: master.sha256.clone(),
            from: j.from,
            to: j.to,
            edit_revision: master.edit_revision,
            text_revision: master.text_revision.clone(),
            preset: master.preset.as_ref().map(|x| x.name.clone()),
            trim_db: master.trim_db,
            seconds: part.map(|x| x.seconds).unwrap_or(0.0),
            bytes,
            sha256: file_sha(&target).unwrap_or_default(),
            job: fp,
            copied_from,
        });
    }
    // Anything in staging that is not part of this package (an older run's files) is removed before checking.
    if let Ok(rd) = std::fs::read_dir(&staging) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n != DONE && !jobs.iter().any(|j| j.file_name == n) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // The cover goes beside the files, under a plain name.
    let cover = match &m.cover {
        Some(c) => {
            let ext = Path::new(&c.file).extension().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let name = format!("cover.{ext}");
            std::fs::copy(root.join(&c.file), staging.join(&name)).map_err(|e| format!("could not copy the cover: {e}"))?;
            Some(DeliveredCover { file: name, sha256: c.sha256.clone(), info: c.info.clone() })
        }
        None => None,
    };
    let changes = previous.as_ref().map(|(folder, man)| {
        let now: Vec<&str> = files.iter().map(|f| f.file.as_str()).collect();
        let before: Vec<&str> = man.files.iter().map(|f| f.file.as_str()).collect();
        Changes {
            previous: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            made_again: files.iter().filter(|f| f.copied_from.is_none() && before.contains(&f.file.as_str())).map(|f| f.file.clone()).collect(),
            added: now.iter().filter(|n| !before.contains(n)).map(|n| n.to_string()).collect(),
            removed: before.iter().filter(|n| !now.contains(n)).map(|n| n.to_string()).collect(),
            unchanged: files.iter().filter(|f| f.copied_from.is_some()).map(|f| f.file.clone()).collect(),
        }
    });

    let validation = validate(m, &list, &jobs, &staging, profile);
    let mut incomplete: Vec<String> = validation.issues.iter().map(|i| format!("{}{}", i.file.as_ref().map(|f| format!("{f}: ")).unwrap_or_default(), i.words)).collect();
    for c in list.confirmations.iter().filter(|c| c.by.is_none()) {
        incomplete.push(format!("not yet confirmed: {}", c.what));
    }
    let manifest = DeliveryManifest {
        format: FORMAT.into(),
        version: 1,
        project: m.id.clone(),
        title: m.title.clone(),
        author: m.author.clone(),
        narrator: m.narrator.clone(),
        copyright: m.copyright.clone(),
        created: crate::report::utc_now(),
        program: format!("OpenStage Narrate {}", crate::version()),
        profile: profile.display_name(),
        measurement_version: crate::analysis::MEASUREMENT_VERSION.into(),
        settings: settings.clone(),
        lame_version,
        files,
        check_verdict: format!("{:?}", validation.report.summary.verdict),
        complete: incomplete.is_empty(),
        incomplete,
        settled: validation.settled.clone(),
        warnings: list.warnings.clone(),
        cover,
        changes,
    };
    write_atomic(&staging.join(REPORT_TEXT), crate::report::to_text(&validation.report).as_bytes())?;
    write_atomic(&staging.join(REPORT_JSON), serde_json::to_vec_pretty(&validation.report).map_err(|e| e.to_string())?.as_slice())?;
    let fails = validation.fails() > 0;
    write_atomic(&staging.join(MANIFEST), serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?.as_slice())?;
    if fails {
        return Ok(Outcome { folder: staging, promoted: false, manifest, validation });
    }
    if !manifest.complete {
        let note = format!("INCOMPLETE: not ready to upload.\r\n\r\n{}\r\n", manifest.incomplete.join("\r\n"));
        write_atomic(&staging.join("INCOMPLETE.txt"), note.as_bytes())?;
    }
    // Promote: one rename, so a delivery folder is never seen half made.
    let dir = folder_in(root, DELIVERIES);
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    // One more than the highest number there, so a deleted delivery's number is never given again.
    let n = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter_map(|e| e.file_name().to_string_lossy().split(' ').next().and_then(|x| x.parse::<u32>().ok())).max().unwrap_or(0))
        .unwrap_or(0)
        + 1;
    let name = format!("{n:03} {}{}", manifest.created.replace(':', "-"), if manifest.complete { "" } else { " incomplete" });
    let folder = dir.join(name);
    // Windows refuses to move a folder while anything has one of its files open, and a virus scanner often opens new
    // files for a moment; so the move is tried again for a few seconds before giving up. Until it succeeds, the record
    // of finished files stays in staging, so a retry keeps them.
    let mut tries = 0;
    loop {
        match std::fs::rename(&staging, &folder) {
            Ok(()) => break,
            Err(e) if tries < 40 && matches!(e.kind(), std::io::ErrorKind::PermissionDenied) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => return Err(format!("the package was made but could not be moved into {}: {e}; it is still in {}, and making the package again keeps its files", dir.display(), staging.display())),
        }
    }
    let _ = std::fs::remove_file(folder.join(DONE));
    Ok(Outcome { folder, promoted: true, manifest, validation })
}

/// A file name with no folder in it: an earlier delivery's manifest names only files beside it.
fn plain_file(name: &str) -> bool {
    !name.contains(':') && Path::new(name).file_name().is_some_and(|n| n == std::ffi::OsStr::new(name))
}

fn assets_group(r: SectionRole) -> Group {
    match r {
        SectionRole::OpeningCredits => Group::OpeningCredits,
        SectionRole::ClosingCredits => Group::ClosingCredits,
        SectionRole::RetailSample => Group::RetailSample,
        _ => Group::Body,
    }
}
