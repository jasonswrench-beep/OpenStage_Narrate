//! The asset list (checklist 7.04) and splitting long sections (7.05): what the delivered package will hold, in
//! listening order, with the opening and closing credits and the retail sample apart, every file name, title and
//! length, what stops delivery (in words), and what a person still has to confirm by listening or looking.
//!
//! The limits come from the profile (`acx.file.duration`, `acx.book.sample`). Nothing here changes audio: a split is
//! a list of points over the unsplit master, which stays whole; the export cuts the parts.

use super::masters::{self, MasterState};
use super::model::*;
use super::store::{sha_hex, Project};
use super::ops::Op;
use crate::cover::CoverFinding;
use crate::profile::{Comparator, Profile};
use crate::render::{self, Renderer};
use crate::report::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    OpeningCredits,
    Body,
    ClosingCredits,
    RetailSample,
}

/// Whether a section's audio is ready to deliver.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "state", content = "master", rename_all = "snake_case")]
pub enum Ready {
    /// Its newest master matches its edit, preset and trim.
    Current(String),
    /// Mastered, but changed since.
    Stale(String),
    NotMastered,
    NotRecorded,
}

/// One delivery file: a whole section, or a part of a split one.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Part {
    pub file_name: String,
    pub title: String,
    /// Frames of the section's edit (and master).
    pub from: u64,
    pub to: u64,
    pub seconds: f64,
    /// The continuation heading the part starts with (parts after the first).
    pub heading: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Asset {
    pub section: String,
    pub group: Group,
    pub spoken_heading: String,
    pub ready: Ready,
    /// The files it is delivered as, in order (none until it has audio).
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Confirmation {
    pub item: AssetCheck,
    /// What to check, in words.
    pub what: &'static str,
    /// Who confirmed it and when, if they did and it still stands.
    pub by: Option<(String, String)>,
    /// Confirmed once, but what it covered has changed since.
    pub out_of_date: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AssetList {
    /// Opening credits, the book in outline order, closing credits.
    pub listening: Vec<Asset>,
    pub samples: Vec<Asset>,
    /// What stops delivery, in words.
    pub problems: Vec<String>,
    /// Worth fixing, but not a refusal (or a requirement whose source is not yet confirmed).
    pub warnings: Vec<String>,
    pub confirmations: Vec<Confirmation>,
    /// The cover against the profile (empty when there is no cover, or the profile has no cover rules).
    pub cover: Vec<CoverFinding>,
    /// Why the book's signoff does not settle the spoken headings and the sound, in words; `None` when an approved
    /// signoff of the book stands. Without one the package is made, but marked incomplete.
    pub book_signoff: Option<String>,
}

impl AssetList {
    /// Nothing stops delivery, every confirmation stands and the book's approval stands. Even then, the files
    /// themselves are checked once encoded (7.07); this is the plan, not the delivered package.
    pub fn ready(&self) -> bool {
        self.problems.is_empty() && self.confirmations.iter().all(|c| c.by.is_some()) && self.book_signoff.is_none()
    }
}

fn limit_minutes(p: &Profile, id: &str) -> Result<f64, String> {
    match p.rule(id).map(|r| &r.comparator) {
        Some(Comparator::AtMost { value }) => Ok(*value),
        _ => Err(format!("the profile has no limit for {id}")),
    }
}

fn group(role: SectionRole) -> Group {
    match role {
        SectionRole::OpeningCredits => Group::OpeningCredits,
        SectionRole::ClosingCredits => Group::ClosingCredits,
        SectionRole::RetailSample => Group::RetailSample,
        SectionRole::FrontMatter | SectionRole::Chapter | SectionRole::BackMatter => Group::Body,
    }
}

fn minutes(seconds: f64) -> String {
    format!("{:.1}", seconds / 60.0)
}

fn asset(m: &Manifest, s: &Section, problems: &mut Vec<String>) -> Asset {
    let ready = match masters::state(m, &s.id) {
        MasterState::Current(x) => Ready::Current(x.id.clone()),
        MasterState::Stale(x) => Ready::Stale(x.id.clone()),
        MasterState::None if m.timeline(&s.id).is_some() => Ready::NotMastered,
        MasterState::None => Ready::NotRecorded,
    };
    let mut parts = Vec::new();
    if let Some(tl) = m.timeline(&s.id) {
        let len: u64 = tl.segments.iter().map(|x| x.len).sum();
        let rate = tl.sample_rate as f64;
        let split = m.splits.iter().find(|x| x.section == s.id);
        let points: Vec<&SplitPoint> = split.map(|x| x.points.iter().collect()).unwrap_or_default();
        if split.is_some_and(|x| x.edit_revision != tl.revision) {
            problems.push(format!("{} was edited after its split points were set: check them and set them again", s.spoken_heading));
        }
        let mut bounds: Vec<(u64, Option<String>)> = vec![(0, None)];
        bounds.extend(points.iter().filter(|p| p.at < len).map(|p| (p.at, Some(p.heading.clone()))));
        let many = bounds.len() > 1;
        for (i, (from, heading)) in bounds.iter().enumerate() {
            let to = bounds.get(i + 1).map(|b| b.0).unwrap_or(len);
            let (file_name, title) = if many {
                (format!("{} part {}", s.file_name, i + 1), format!("{}, part {}", s.retail_title, i + 1))
            } else {
                (s.file_name.clone(), s.retail_title.clone())
            };
            parts.push(Part { file_name, title, from: *from, to, seconds: (to - from) as f64 / rate, heading: heading.clone() });
        }
    }
    Asset { section: s.id.clone(), group: group(s.role), spoken_heading: s.spoken_heading.clone(), ready, parts }
}

/// The takes a section's edit plays.
fn takes_used<'a>(m: &'a Manifest, section: &str) -> Vec<&'a Take> {
    let Some(tl) = m.timeline(section) else { return Vec::new() };
    let mut out: Vec<&Take> = Vec::new();
    for s in &tl.segments {
        if let Source::Take { take, .. } = &s.source {
            if let Some(t) = m.take(take) {
                if !out.iter().any(|x| x.id == t.id) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// What a confirmation covers, as a hash: once it changes, the confirmation no longer stands.
pub fn fingerprint(m: &Manifest, item: AssetCheck) -> String {
    let book = format!("{}\n{}\n{}", m.title, m.author, m.narrator);
    let master_of = |id: &str| m.latest_master(id).map(|x| x.sha256.clone()).unwrap_or_default();
    let roles = |r: SectionRole| m.sections.iter().filter(move |s| s.role == r);
    let text = match item {
        AssetCheck::Cover => format!("{book}\n{}", m.cover.as_ref().map(|c| c.sha256.as_str()).unwrap_or("no cover")),
        AssetCheck::Credits => {
            let mut t = book;
            // Said in the closing credits. Left out while empty, so confirmations made before the field existed stand.
            if !m.copyright.is_empty() {
                t.push_str(&format!("
copyright {}", m.copyright));
            }
            for s in roles(SectionRole::OpeningCredits).chain(roles(SectionRole::ClosingCredits)) {
                t.push_str(&format!("\n{} {}", s.id, master_of(&s.id)));
            }
            t
        }
        AssetCheck::FileNames => {
            let mut t = String::new();
            for s in &m.sections {
                t.push_str(&format!("{}|{:?}|{}|{}\n", s.id, s.role, s.file_name, s.retail_title));
            }
            t.push_str(&serde_json::to_string(&m.splits).unwrap_or_default());
            t
        }
        // The sample, and every section that plays the same takes: a change there may mean the sample no longer
        // matches the book, so it is listened to again.
        AssetCheck::SampleContent => {
            let mut t = String::new();
            for s in roles(SectionRole::RetailSample) {
                t.push_str(&format!("{} {}\n", s.id, master_of(&s.id)));
                let mine: Vec<&str> = takes_used(m, &s.id).iter().map(|x| x.id.as_str()).collect();
                for o in m.sections.iter().filter(|o| o.id != s.id) {
                    if takes_used(m, &o.id).iter().any(|x| mine.contains(&x.id.as_str())) {
                        t.push_str(&format!("shares takes with {} {}\n", o.id, master_of(&o.id)));
                    }
                }
            }
            t
        }
        AssetCheck::ContinuationHeadings => {
            let mut t = serde_json::to_string(&m.splits).unwrap_or_default();
            for sp in &m.splits {
                t.push_str(&format!("\n{} {}", sp.section, master_of(&sp.section)));
            }
            t
        }
    };
    sha_hex(text.as_bytes())
}

const CHECKS: &[(AssetCheck, &str)] = &[
    (AssetCheck::Credits, "Listen to the opening and closing credits: the title, author and narrator are said as the retailer will show them, and the closing credits make clear the book has ended."),
    (AssetCheck::Cover, "Look at the cover: it shows the same title and author, and nothing listed under Look above is wrong with it."),
    (AssetCheck::FileNames, "The file names and titles are right, and in listening order."),
    (AssetCheck::SampleContent, "Listen to the whole retail sample: it is from the book and has no explicit material."),
    (AssetCheck::ContinuationHeadings, "Listen to the start of each part after a split: it begins with its continuation heading."),
];

/// The package as it stands (checklist 7.04).
pub fn build(m: &Manifest, profile: &Profile) -> Result<AssetList, String> {
    let file_limit = limit_minutes(profile, "acx.file.duration")? * 60.0;
    let sample_limit = limit_minutes(profile, "acx.book.sample")? * 60.0;
    let mut problems = Vec::new();
    let mut all: Vec<Asset> = m.sections.iter().map(|s| asset(m, s, &mut problems)).collect();
    let samples: Vec<Asset> = all.iter().filter(|a| a.group == Group::RetailSample).cloned().collect();
    all.retain(|a| a.group != Group::RetailSample);
    let count = |g: Group| all.iter().filter(|a| a.group == g).count();
    for (g, words) in [(Group::OpeningCredits, "opening credits"), (Group::ClosingCredits, "closing credits")] {
        match count(g) {
            0 => problems.push(format!("there are no {words}: they are a file of their own (mark a section's role as {words})")),
            1 => {}
            n => problems.push(format!("{n} sections are marked as {words}; there should be one")),
        }
    }
    if count(Group::Body) == 0 {
        problems.push("there is nothing to deliver between the credits".into());
    }
    // Listening order: the opening credits, the book in outline order, the closing credits.
    let rank = |g: Group| match g {
        Group::OpeningCredits => 0,
        Group::Body => 1,
        _ => 2,
    };
    all.sort_by_key(|a| rank(a.group)); // stable: outline order within each group
    let listening = all;

    match samples.len() {
        0 => problems.push("there is no retail sample: make one of 5 minutes or less, preferably from the start of the book (a section with the role retail sample)".into()),
        1 => {}
        n => problems.push(format!("{n} sections are marked as the retail sample; there should be one")),
    }
    for s in &samples {
        let secs: f64 = s.parts.iter().map(|p| p.seconds).sum();
        if secs > sample_limit {
            problems.push(format!("the retail sample is {} minutes; it must be {} or less", minutes(secs), minutes(sample_limit)));
        }
        for t in takes_used(m, &s.section) {
            if t.checkpoint.is_some() {
                problems.push(format!("the retail sample uses take {}, the representative checkpoint (the audition), which is kept out of the retail set", t.id));
            }
        }
    }

    for a in listening.iter().chain(&samples) {
        match &a.ready {
            Ready::Current(_) => {}
            Ready::Stale(_) => problems.push(format!("{} has changed since it was mastered: master it again", a.spoken_heading)),
            Ready::NotMastered => problems.push(format!("{} has not been mastered", a.spoken_heading)),
            Ready::NotRecorded => problems.push(format!("{} has no recording yet", a.spoken_heading)),
        }
        for p in &a.parts {
            if p.seconds > file_limit {
                problems.push(format!("{} is {} minutes, over the {}-minute limit for a file: split it at a pause", p.file_name, minutes(p.seconds), minutes(file_limit)));
            }
        }
    }

    // File names: present, distinct, and sorting in listening order.
    let names: Vec<&str> = listening.iter().flat_map(|a| a.parts.iter().map(|p| p.file_name.as_str())).collect();
    let mut seen: Vec<String> = Vec::new();
    for n in names.iter().copied().chain(samples.iter().flat_map(|a| a.parts.iter().map(|p| p.file_name.as_str()))) {
        if n.trim().is_empty() {
            problems.push("a file has no name".into());
        } else if seen.contains(&n.to_lowercase()) {
            problems.push(format!("two files are named {n}"));
        } else {
            seen.push(n.to_lowercase());
        }
    }
    for w in names.windows(2) {
        if w[0].to_lowercase() >= w[1].to_lowercase() {
            problems.push(format!("{} would sort after {}, so the files would not be in listening order: rename them, or move the section in the outline", w[0], w[1]));
        }
    }

    let mut warnings = Vec::new();
    let mut cover = Vec::new();
    if let (Some(c), Some(rules)) = (&m.cover, &profile.cover) {
        cover = crate::cover::check(c.info.as_ref(), rules);
        for f in &cover {
            match f.status {
                Status::Fail => problems.push(format!("cover: {}", f.words)),
                Status::Warning => warnings.push(format!("cover: {}", f.words)),
                _ => {}
            }
        }
    } else if m.cover.is_none() && profile.cover.is_some() {
        warnings.push("no cover picture has been added, so its size and format are not checked".into());
    }

    let split = !m.splits.is_empty();
    let confirmations = CHECKS
        .iter()
        .filter(|(item, _)| *item != AssetCheck::ContinuationHeadings || split)
        .map(|(item, what)| {
            let last = m.asset_confirmations.iter().rev().find(|c| c.item == *item);
            let stands = last.is_some_and(|c| c.fingerprint == fingerprint(m, *item));
            Confirmation { item: *item, what, by: last.filter(|_| stands).map(|c| (c.by.clone(), c.at.clone())), out_of_date: last.is_some() && !stands }
        })
        .collect();
    let book_signoff = super::proof::book_approval(m).err();
    Ok(AssetList { listening, samples, problems, warnings, confirmations, cover, book_signoff })
}

/// Copies a cover picture into the project (never over another file) and records it with what its bytes say
/// (checklist 7.09). A picture this program cannot read is kept and recorded, and the asset list says so.
pub fn set_cover(p: &mut Project, bytes: &[u8], original_name: &str) -> Result<(), String> {
    let info = crate::cover::inspect(bytes);
    let ext = info.as_ref().map(|i| match i.format.as_str() {
        "jpeg" => "jpg",
        other => other,
    });
    let ext = ext.unwrap_or("bin");
    let mut n = 1;
    let file = loop {
        let name = format!("references/cover {n}.{ext}");
        if !p.root().join(&name).exists() {
            break name;
        }
        n += 1;
    };
    let file = p.store_new_file(&file, bytes)?;
    p.apply(Op::SetCover { cover: Some(CoverRef { file, original_name: original_name.into(), sha256: sha_hex(bytes), info }) })?;
    p.save()
}

/// A suggested place to split.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SplitSuggestion {
    pub point: SplitPoint,
    /// The pause it falls in, or None if none was found nearby (then a person chooses by listening).
    pub pause: Option<(u64, u64)>,
}

/// Where a section too long for one file could be split (checklist 7.05): parts of about equal length, each break in
/// the longest pause in the stretch just before it, and every part under the profile's limit with a margin. Nothing
/// is set: the narrator confirms or moves the points (`Op::SetSplit`). Empty when the section fits in one file.
pub fn suggest_split(p: &Project, section: &str, profile: &Profile) -> Result<Vec<SplitSuggestion>, String> {
    let m = &p.manifest;
    let sec = m.section(section).ok_or_else(|| format!("there is no section {section}"))?;
    let tl = m.timeline(section).ok_or("a section is split once it has an edit")?;
    let rate = tl.sample_rate as u64;
    let limit = (limit_minutes(profile, "acx.file.duration")? * 60.0 * rate as f64) as u64;
    let len: u64 = tl.segments.iter().map(|s| s.len).sum();
    if len <= limit {
        return Ok(Vec::new());
    }
    // A margin under the limit, and the stretch searched for a pause: a minute, or a tenth of the limit if shorter.
    let reach = (60 * rate).min(limit / 10).max(1);
    let usable = limit - reach;
    let n = len.div_ceil(usable);
    let mut r = Renderer::new(p.root(), m, tl);
    let mut out = Vec::new();
    let mut prev = 0u64;
    for k in 1..n {
        let t = (len * k / n).min(prev + usable);
        let from = t.saturating_sub(reach).max(prev + 1);
        let pauses = render::pauses(&mut r, from, t)?;
        let best = pauses.iter().copied().max_by_key(|&(a, b)| (b - a, a));
        let at = best.map(|(a, b)| (a + b) / 2).unwrap_or(t);
        out.push(SplitSuggestion { point: SplitPoint { at, heading: format!("{}, continued", sec.spoken_heading) }, pause: best });
        prev = at;
    }
    Ok(out)
}
