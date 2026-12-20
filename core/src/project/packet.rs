//! The pickup packet (checklist 6.05): what a narrator or editor needs to put each correction in the right place,
//! as a CSV for a spreadsheet, a readable list, and short playable clips around the pickups that ask for one.
//!
//! Every row carries its stable ids (pickup, section, passage), the place in the chapter now as a timecode to the
//! millisecond and as a frame with its rate (exact), the recording it refers to (take and frame, which never move),
//! the edit revision, the words to read with the words around them, and where it stands.

use super::model::*;
use super::proof::{self, Found};
use crate::render::Renderer;
use std::fmt::Write as _;
use std::path::Path;

/// Seconds of audio either side of a pickup in its clip.
pub const CLIP_CONTEXT_SECONDS: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Row {
    pub id: String,
    /// The section's place in the book (1 for the first) and its names.
    pub chapter_number: usize,
    pub chapter: String,
    pub file_name: String,
    pub section: String,
    pub block: String,
    /// The place in the chapter now, as a frame at `rate` and as h:mm:ss.mmm; empty if it cannot be found.
    pub frame: Option<u64>,
    pub rate: u32,
    pub timecode: String,
    pub found: Found,
    pub span_ms: u64,
    pub take: String,
    pub take_frame: Option<u64>,
    pub edit_revision: u64,
    pub text_revision: String,
    pub kind: String,
    pub replacement: String,
    pub context_before: String,
    pub context_after: String,
    pub note: String,
    pub status: String,
    pub resolution: String,
    pub clip: Option<String>,
}

/// h:mm:ss.mmm, truncated to the millisecond (the frame is exact).
pub fn timecode(frame: u64, rate: u32) -> String {
    let ms = frame * 1000 / rate.max(1) as u64;
    format!("{}:{:02}:{:02}.{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000)
}

/// The rows for these pickups (all, if `ids` is empty), in book order.
pub fn rows(m: &Manifest, ids: &[String]) -> Vec<Row> {
    proof::queue(m, None, &[], &[])
        .into_iter()
        .filter(|p| ids.is_empty() || ids.contains(&p.id))
        .map(|p| {
            let section = m.section(&p.section);
            let tl = m.timeline(&p.section);
            let rate = tl.map(|t| t.sample_rate).unwrap_or(m.timebase.sample_rate);
            let place = proof::place_of(m, p);
            let source = match place.found {
                Found::Fix => p.placed.clone(),
                _ => p.heard.clone(),
            };
            Row {
                id: p.id.clone(),
                chapter_number: m.section_index(&p.section).map(|i| i + 1).unwrap_or(0),
                chapter: section.map(|s| s.spoken_heading.clone()).unwrap_or_default(),
                file_name: section.map(|s| s.file_name.clone()).unwrap_or_default(),
                section: p.section.clone(),
                block: p.block.clone().unwrap_or_default(),
                frame: place.position,
                rate,
                timecode: place.position.map(|f| timecode(f, rate)).unwrap_or_default(),
                found: place.found,
                span_ms: p.span * 1000 / rate.max(1) as u64,
                take: source.as_ref().map(|s| s.take.clone()).unwrap_or_default(),
                take_frame: source.map(|s| s.frame),
                edit_revision: tl.map(|t| t.revision).unwrap_or(0),
                text_revision: p.text_revision.clone().unwrap_or_default(),
                kind: proof::kind_words(p.kind).into(),
                replacement: p.replacement.clone(),
                context_before: p.context_before.clone(),
                context_after: p.context_after.clone(),
                note: p.note.clone(),
                status: match p.suggested.as_ref().filter(|s| !s.reviewed) {
                    Some(s) => format!("{}, review required (suggested by the scan: {})", proof::status_words(p.status), proof::issue_words(s.issue)),
                    None => proof::status_words(p.status).into(),
                },
                resolution: p.resolution.clone(),
                clip: None,
            }
        })
        .collect()
}

fn cell(s: &str) -> String {
    // A leading =, +, - or @ would be a formula in a spreadsheet: keep it text.
    let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

pub const CSV_HEADER: &str = "pickup,chapter number,chapter,file,section id,passage id,timecode,frame,sample rate,place found from,length (ms),take,take frame,edit revision,text revision,problem,read this,before,after,note,status,reason,clip";

/// The CSV (comma-separated, double quotes, CRLF line ends, as spreadsheets expect).
pub fn csv(rows: &[Row]) -> String {
    let mut out = String::from(CSV_HEADER);
    out.push_str("\r\n");
    for r in rows {
        let found = match r.found {
            Found::Fix => "its fix",
            Found::Heard => "the audio it was logged against",
            Found::Passage => "its passage (the audio was edited)",
            Found::Nowhere => "not found",
        };
        let cells = [
            r.id.clone(),
            r.chapter_number.to_string(),
            r.chapter.clone(),
            r.file_name.clone(),
            r.section.clone(),
            r.block.clone(),
            r.timecode.clone(),
            r.frame.map(|f| f.to_string()).unwrap_or_default(),
            r.rate.to_string(),
            found.into(),
            r.span_ms.to_string(),
            r.take.clone(),
            r.take_frame.map(|f| f.to_string()).unwrap_or_default(),
            r.edit_revision.to_string(),
            r.text_revision.clone(),
            r.kind.clone(),
            r.replacement.clone(),
            r.context_before.clone(),
            r.context_after.clone(),
            r.note.clone(),
            r.status.clone(),
            r.resolution.clone(),
            r.clip.clone().unwrap_or_default(),
        ];
        out.push_str(&cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// The readable list, chapter by chapter.
pub fn readable(m: &Manifest, rows: &[Row]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Pickups for {}", m.title);
    let open = rows.iter().filter(|r| matches!(r.status.as_str(), "open" | "recorded" | "placed")).count();
    let _ = writeln!(out, "{} pickup(s), {} still to be dealt with.", rows.len(), open);
    let mut chapter = String::new();
    for r in rows {
        if r.section != chapter {
            chapter = r.section.clone();
            let _ = writeln!(out, "\n{} ({}, file \"{}\")", r.chapter, r.chapter_number, r.file_name);
        }
        let at = if r.timecode.is_empty() { "place not found".to_string() } else { format!("at {}", r.timecode) };
        let _ = writeln!(out, "\n  {} {}: {} ({})", r.id, at, r.kind, r.status);
        if !r.replacement.is_empty() {
            let _ = writeln!(out, "    Read: …{} [{}] {}…", r.context_before, r.replacement, r.context_after);
        }
        if !r.note.is_empty() {
            let _ = writeln!(out, "    Note: {}", r.note);
        }
        if !r.resolution.is_empty() {
            let _ = writeln!(out, "    Reason: {}", r.resolution);
        }
        if !r.take.is_empty() {
            let _ = writeln!(out, "    Recording: take {} frame {} ({} Hz), edit revision {}; passage {}", r.take, r.take_frame.unwrap_or(0), r.rate, r.edit_revision, r.block);
        }
        if let Some(c) = &r.clip {
            let _ = writeln!(out, "    Clip: {c}");
        }
    }
    out
}

/// Writes the packet into `dir` (which must not exist yet, or be empty): `pickups.csv`, `pickups.txt` and, for each
/// pickup that asks for one and can be found, `clips/<id>.wav` (three seconds either side, as the chapter sounds now).
/// Returns the files written, relative to `dir`.
pub fn write(root: &Path, m: &Manifest, ids: &[String], dir: &Path) -> Result<Vec<String>, String> {
    if dir.exists() && std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{} is not empty; choose a new folder for the packet", dir.display()));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let mut rows = rows(m, ids);
    let mut files = Vec::new();
    for r in rows.iter_mut() {
        let Some(p) = m.pickup(&r.id) else { continue };
        let (Some(at), Some(tl)) = (r.frame, m.timeline(&r.section)) else { continue };
        if !p.clip {
            continue;
        }
        let pad = (CLIP_CONTEXT_SECONDS * r.rate as f64) as u64;
        let from = at.saturating_sub(pad);
        let to = (at + p.span + pad).min(super::timeline::length(&tl.segments));
        let mut buf = vec![0f32; to.saturating_sub(from) as usize];
        Renderer::new(root, m, tl).render(from, &mut buf)?;
        let name = format!("clips/{}.wav", r.id);
        std::fs::create_dir_all(dir.join("clips")).map_err(|e| e.to_string())?;
        crate::wav::write_all(&dir.join(&name), crate::wav::WavFormat::pcm(r.rate, 1, 24), &buf).map_err(|e| format!("could not write {name}: {e}"))?;
        r.clip = Some(format!("{name} (from {})", timecode(from, r.rate)));
        files.push(name);
    }
    // A byte-order mark, so spreadsheet programs read the file as UTF-8.
    let mut csv_bytes = vec![0xEF, 0xBB, 0xBF];
    csv_bytes.extend(csv(&rows).into_bytes());
    std::fs::write(dir.join("pickups.csv"), csv_bytes).map_err(|e| format!("could not write pickups.csv: {e}"))?;
    std::fs::write(dir.join("pickups.txt"), readable(m, &rows)).map_err(|e| format!("could not write pickups.txt: {e}"))?;
    files.insert(0, "pickups.txt".into());
    files.insert(0, "pickups.csv".into());
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecodes_and_csv_cells() {
        assert_eq!(timecode(44_100 * 3723 + 22_050, 44_100), "1:02:03.500");
        assert_eq!(timecode(1, 48_000), "0:00:00.000");
        assert_eq!(cell("plain"), "plain");
        assert_eq!(cell("a, b"), "\"a, b\"");
        assert_eq!(cell("say \"Marisol\""), "\"say \"\"Marisol\"\"\"");
        assert_eq!(cell("=SUM(A1)"), "'=SUM(A1)", "never a formula");
        assert_eq!(cell("two\nlines"), "\"two\nlines\"");
    }
}
