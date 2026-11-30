//! Lossless chapter masters (checklist 7.01). A master is a section's edited audio rendered by the one renderer to a
//! new 24-bit WAV in `masters/`, recorded in the manifest with the edit revision, text revision, preset and source
//! format it came from. Takes and edits are left as they are, so a chapter can always be corrected and mastered
//! again; an older master's file is never changed or replaced.

use super::model::*;
use super::ops::{safe_file_name, Op};
use super::store::Project;
use crate::mastering::Chain;
use crate::render::Renderer;
use crate::wav::{SafeWavWriter, WavFormat, WavReader};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// Whether a section's newest master still matches its edit.
#[derive(Debug, Clone, PartialEq)]
pub enum MasterState<'a> {
    /// No master has been made.
    None,
    /// The newest master was made from the edit as it is now.
    Current(&'a Master),
    /// The chapter has been edited since (or the preset changed): the master no longer matches it.
    Stale(&'a Master),
}

/// The state of a section's newest master, against its edit now and the preset chosen for it now (the settings, not
/// only the name: a preset changed since makes the master stale).
pub fn state<'a>(m: &'a Manifest, section: &str) -> MasterState<'a> {
    let Some(master) = m.latest_master(section) else { return MasterState::None };
    let edit = m.timeline(section).map(|t| t.revision);
    if edit == Some(master.edit_revision) && master.preset.as_ref() == m.preset_for(section) {
        MasterState::Current(master)
    } else {
        MasterState::Stale(master)
    }
}

/// The takes' formats, in words, each distinct one once, in the order they first play.
fn source_words(m: &Manifest, tl: &Timeline) -> String {
    let mut seen: Vec<String> = Vec::new();
    for s in &tl.segments {
        if let Source::Take { take, .. } = &s.source {
            if let Some(t) = m.take(take) {
                let w = format!("{} Hz, mono, {}-bit", t.sample_rate, t.bits);
                if !seen.contains(&w) {
                    seen.push(w);
                }
            }
        }
    }
    if seen.is_empty() {
        "silence only".into()
    } else {
        seen.join("; ")
    }
}

/// A file name in `masters/` that is not taken: the section's delivery name and edit revision, with a number added
/// if a file of that name is already there (a master left by an interrupted run is never written over).
fn free_name(root: &Path, m: &Manifest, section: &Section, revision: u64) -> String {
    let base = if section.file_name.is_empty() { safe_file_name(&section.spoken_heading) } else { section.file_name.clone() };
    let base = if base.is_empty() { section.id.clone() } else { base };
    let mut n = 1;
    loop {
        let name = if n == 1 { format!("masters/{base} r{revision}.wav") } else { format!("masters/{base} r{revision} ({n}).wav") };
        if !root.join(&name).exists() && !m.masters.iter().any(|x| x.file == name) {
            return name;
        }
        n += 1;
    }
}

/// The chapter, a second at a time, through the preset's chain (if any) into a new 24-bit mono WAV.
fn write(r: &mut Renderer, preset: Option<&Preset>, path: &Path) -> Result<u64, String> {
    let Some(preset) = preset else { return r.write_wav(path) };
    let rate = r.sample_rate();
    let total = r.length();
    let mut chain = Chain::new(preset, rate, &[]);
    let mut w = SafeWavWriter::create(path, WavFormat::pcm(rate, 1, 24)).map_err(|e| format!("could not create {}: {e}", path.display()))?;
    let mut buf = vec![0f32; rate as usize];
    let mut out = Vec::with_capacity(rate as usize * 2);
    let mut at = 0;
    while at < total {
        let n = (total - at).min(rate as u64) as usize;
        r.render(at, &mut buf[..n])?;
        out.clear();
        chain.process(&buf[..n], &mut out);
        w.write(&out).map_err(|e| e.to_string())?;
        at += n as u64;
    }
    out.clear();
    chain.finish(&mut out);
    w.write(&out).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("could not read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Renders a section's edit, as it is now, through the preset chosen for it (none: unprocessed) to a new master and
/// records it (saved at once). Returns the master's id.
pub fn render(p: &mut Project, section: &str) -> Result<String, String> {
    let m = &p.manifest;
    let preset = m.preset_for(section).cloned();
    let sec = m.section(section).ok_or_else(|| format!("there is no section {section}"))?.clone();
    let tl = m.timeline(section).ok_or_else(|| format!("{} has no edit to master yet", sec.spoken_heading))?;
    if tl.segments.is_empty() {
        return Err(format!("{} has no audio to master", sec.spoken_heading));
    }
    let root = p.root().to_path_buf();
    let file = free_name(&root, m, &sec, tl.revision);
    std::fs::create_dir_all(root.join("masters")).map_err(|e| format!("could not make the masters folder: {e}"))?;
    let path = root.join(&file);
    let mut r = Renderer::new(&root, m, tl);
    let expected = r.length();
    let frames = write(&mut r, preset.as_ref(), &path)?;
    // Read back what was written: a master is only recorded once its file is whole.
    let back = WavReader::open(&path).map_err(|e| format!("the master just written cannot be read: {e}"))?;
    if frames != expected || back.frames() != expected || back.format.channels != 1 || back.format.sample_rate != tl.sample_rate {
        return Err(format!("the master {file} did not come out whole ({} of {expected} frames)", back.frames()));
    }
    let op = Op::AddMaster {
        section: section.into(),
        file,
        edit_revision: tl.revision,
        preset,
        source: source_words(m, tl),
        sample_rate: tl.sample_rate,
        frames,
        sha256: file_sha256(&path)?,
        at: crate::report::utc_now(),
    };
    p.apply(op)?;
    p.save()?;
    Ok(p.manifest.masters.last().map(|x| x.id.clone()).unwrap_or_default())
}
