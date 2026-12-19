//! Lossless chapter masters (checklist 7.01). A master is a section's edited audio rendered by the one renderer to a
//! new 24-bit WAV in `masters/`, recorded in the manifest with the edit revision, text revision, preset and source
//! format it came from. Takes and edits are left as they are, so a chapter can always be corrected and mastered
//! again; an older master's file is never changed or replaced.

use super::model::*;
use super::ops::{safe_file_name, Op};
use super::store::Project;
use crate::analysis::Analyzer;
use crate::mastering::{self, Chain, Room, Stage};
use crate::profile::Profile;
use crate::render::Renderer;
use crate::roomtone::{self, NoiseFloor};
use crate::targets::{self, Plan, Targets};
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
    let rate = m.timeline(section).map(|t| t.sample_rate).unwrap_or(0);
    let room = room_tone_for(m, m.preset_for(section), rate).map(|t| t.id.clone());
    if edit == Some(master.edit_revision) && master.preset.as_ref() == m.preset_for(section) && master.trim_db == m.trim_for(section) && master.room_tone == room {
        MasterState::Current(master)
    } else {
        MasterState::Stale(master)
    }
}

/// Whether a preset has a stage that is set from the room tone (checklists 7b.01 and 7b.07).
fn needs_room(p: Option<&Preset>) -> bool {
    p.is_some_and(|p| p.remove_hum || p.noise_reduction.is_some() || p.expander.is_some())
}

/// The room tone a preset's hum removal, noise reduction and expander are set from: the newest approved room tone at the
/// chapter's rate that is not set aside. None when the preset needs none, or none has been approved.
pub fn room_tone_for<'a>(m: &'a Manifest, p: Option<&Preset>, rate: u32) -> Option<&'a Take> {
    if !needs_room(p) {
        return None;
    }
    m.takes.iter().rev().find(|t| {
        t.kind == TakeKind::RoomTone && t.sample_rate == rate && !t.discarded && t.frames > 0 && t.status != TakeStatus::Recording && t.room_tone.as_ref().is_some_and(|r| r.approved)
    })
}

/// The room learned for a section's preset, and its take; None when the preset needs none. Err says, in words, why a
/// preset that needs one cannot have it (then those stages do not run).
pub fn room_for(root: &Path, m: &Manifest, section: &str) -> Result<Option<(String, Room)>, String> {
    let p = m.preset_for(section);
    if !needs_room(p) {
        return Ok(None);
    }
    let rate = m.timeline(section).map(|t| t.sample_rate).ok_or("that section has no edit yet")?;
    let t = room_tone_for(m, p, rate).ok_or_else(|| format!("the preset's {} {} an approved room tone recorded at this chapter's rate ({rate} Hz); until one is approved {} not run", room_stages(p.unwrap()), if room_stage_count(p.unwrap()) == 1 { "needs" } else { "need" }, if room_stage_count(p.unwrap()) == 1 { "it does" } else { "they do" }))?;
    let w = crate::wav::read(&root.join(t.playable_file())).map_err(|e| format!("the room tone cannot be read: {e}"))?;
    let margin = (super::timeline::ROOM_TONE_MARGIN_SECONDS * rate as f64) as usize;
    let inner = if w.samples.len() > 4 * margin { &w.samples[margin..w.samples.len() - margin] } else { &w.samples[..] };
    let room = mastering::learn_room(p.unwrap(), inner, rate).map_err(|e| format!("the noise could not be learned from the room tone: {e}"))?;
    Ok(Some((t.id.clone(), room)))
}

/// The stages of a preset set from the room tone, in words ("hum removal and noise reduction").
fn room_stages(p: &Preset) -> String {
    let s: Vec<&str> = [(p.remove_hum, "hum removal"), (p.noise_reduction.is_some(), "noise reduction"), (p.expander.is_some(), "expander")].iter().filter(|(on, _)| *on).map(|(_, w)| *w).collect();
    match s.len() {
        0 => String::new(),
        1 => s[0].into(),
        n => format!("{} and {}", s[..n - 1].join(", "), s[n - 1]),
    }
}

fn room_stage_count(p: &Preset) -> usize {
    [p.remove_hum, p.noise_reduction.is_some(), p.expander.is_some()].iter().filter(|x| **x).count()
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

/// Runs the chapter, a second at a time, through a chain, handing each processed stretch to `sink`. With no preset
/// and no trim the chain changes nothing.
fn run(r: &mut Renderer, chain: &mut Chain, mut sink: impl FnMut(&[f32]) -> Result<(), String>) -> Result<(), String> {
    let rate = r.sample_rate();
    let total = r.length();
    let mut buf = vec![0f32; rate as usize];
    let mut out = Vec::with_capacity(rate as usize * 2);
    let mut at = 0;
    while at < total {
        let n = (total - at).min(rate as u64) as usize;
        r.render(at, &mut buf[..n])?;
        out.clear();
        chain.process(&buf[..n], &mut out);
        sink(&out)?;
        at += n as u64;
    }
    out.clear();
    chain.finish(&mut out);
    sink(&out)
}

/// Writes the chapter through its chain into a new 24-bit mono WAV.
fn write(r: &mut Renderer, chain: &mut Chain, path: &Path) -> Result<u64, String> {
    let mut w = SafeWavWriter::create(path, WavFormat::pcm(r.sample_rate(), 1, 24)).map_err(|e| format!("could not create {}: {e}", path.display()))?;
    run(r, chain, |s| w.write(s).map_err(|e| e.to_string()))?;
    w.finish().map_err(|e| e.to_string())
}

/// Reads a written file back whole and measures it: its frames, and its level, peak and room tone.
fn measure_file(path: &Path) -> Result<(u64, u32, u16, Measured), String> {
    let mut rd = WavReader::open(path).map_err(|e| format!("the master just written cannot be read: {e}"))?;
    let (rate, channels) = (rd.format.sample_rate, rd.format.channels);
    let mut an = Analyzer::new(rate, channels);
    let mut buf = Vec::with_capacity(rate as usize);
    let mut frames = 0u64;
    loop {
        buf.clear();
        let got = rd.read_frames(rate as usize, &mut buf).map_err(|e| format!("the master just written cannot be read: {e}"))?;
        if got == 0 {
            break;
        }
        frames += got as u64;
        an.push(&buf);
    }
    let a = an.finish();
    let floor = roomtone::find(&a).noise_floor;
    let noise_floor_db = match floor {
        NoiseFloor::Measured { rms_db, .. } => Some(rms_db),
        _ => None,
    };
    Ok((frames, rate, channels, Measured { rms_db: a.rms_db, sample_peak_db: a.sample_peak_db, noise_floor_db }))
}

/// The level trim and limiter the delivery targets call for, from the chapter as it would be mastered now but without
/// its trim or limiter (checklist 7.03). Nothing is changed; setting the trim is the person's choice (`Op::SetTrim`).
pub fn suggest(p: &Project, section: &str, profile: &Profile) -> Result<Plan, String> {
    let m = &p.manifest;
    let tl = m.timeline(section).ok_or("that section has no edit yet")?;
    let preset = m.preset_for(section);
    let (room, room_problem) = match room_for(p.root(), m, section) {
        Ok(r) => (r, None),
        Err(e) => (None, Some(e)),
    };
    let mut r = Renderer::new(p.root(), m, tl);
    let mut an = Analyzer::new(r.sample_rate(), 1);
    // The chapter as recorded too, for its room tone before any stage.
    let mut raw = needs_room(preset).then(|| Analyzer::new(tl.sample_rate, 1));
    let mut chain = Chain::new(preset, room.as_ref().map(|(_, r)| r), 0.0, tl.sample_rate, &[Stage::Limiter]);
    let rate = r.sample_rate();
    let total = r.length();
    let mut buf = vec![0f32; rate as usize];
    let mut out = Vec::with_capacity(rate as usize * 2);
    let mut at = 0;
    while at < total {
        let n = (total - at).min(rate as u64) as usize;
        r.render(at, &mut buf[..n])?;
        if let Some(raw) = &mut raw {
            raw.push(&buf[..n]);
        }
        out.clear();
        chain.process(&buf[..n], &mut out);
        an.push(&out);
        at += n as u64;
    }
    out.clear();
    chain.finish(&mut out);
    an.push(&out);
    let a = an.finish();
    let floor = roomtone::find(&a).noise_floor;
    let t = Targets::from_profile(profile)?;
    let mut plan = targets::plan(&a, &floor, &t, preset.and_then(|x| x.limiter.as_ref()).map(|l| l.ceiling_db));
    if let Some(raw) = raw {
        plan.floor_before_db = match roomtone::find(&raw.finish()).noise_floor {
            NoiseFloor::Measured { rms_db, .. } => Some(rms_db),
            _ => None,
        };
    }
    plan.hum_looked_for = preset.is_some_and(|p| p.remove_hum) && room.is_some();
    plan.room_tone = room.map(|(id, _)| id);
    plan.voice_change_db = chain.voice_change_db();
    plan.hum_removed_hz = chain.hum_removed_hz().to_vec();
    plan.attention.extend(room_problem);
    plan.attention.extend(targets::voice_change_words(plan.voice_change_db));
    Ok(plan)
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
    let op = make(p.root(), &p.manifest, section)?;
    p.apply(op)?;
    p.save()?;
    Ok(p.manifest.masters.last().map(|x| x.id.clone()).unwrap_or_default())
}

/// Masters several sections, several at once (crate::par): each master's file is made and read back on a thread of
/// its own. They are recorded in the sections' order, each as soon as it and every one before it is finished (the
/// journal keeps it through a crash), and the project is saved at the end. `done` is told how many are finished and
/// how many in all. If any fails, the ones that came out whole are still recorded and the first error is returned.
pub fn render_all(p: &mut Project, sections: &[String], done: impl Fn(usize, usize) + Sync) -> Result<Vec<String>, String> {
    let mut sections = sections.to_vec();
    let mut seen = std::collections::HashSet::new();
    sections.retain(|s| seen.insert(s.clone()));
    let sections = &sections[..];
    let finished = std::sync::atomic::AtomicUsize::new(0);
    let (root, m) = (p.root().to_path_buf(), p.manifest.clone());
    let (tx, rx) = std::sync::mpsc::channel::<(usize, Result<Op, String>)>();
    let mut ids = Vec::new();
    let mut first_error = None;
    std::thread::scope(|scope| -> Result<(), String> {
        let (root, m, done, finished) = (&root, &m, &done, &finished);
        scope.spawn(move || {
            crate::par::map(sections, crate::par::threads(), |i, s| {
                let r = make(root, m, s);
                done(finished.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, sections.len());
                let _ = tx.send((i, r));
            });
        });
        // Record in order: hold any that finish early until the ones before them have.
        let mut waiting: Vec<Option<Result<Op, String>>> = (0..sections.len()).map(|_| None).collect();
        let mut next = 0;
        for (i, r) in rx {
            waiting[i] = Some(r);
            while next < waiting.len() {
                let Some(r) = waiting[next].take() else { break };
                match r {
                    Ok(op) => {
                        p.apply(op)?;
                        ids.push(p.manifest.masters.last().map(|x| x.id.clone()).unwrap_or_default());
                    }
                    Err(e) => first_error = first_error.take().or(Some(e)),
                }
                next += 1;
            }
        }
        Ok(())
    })?;
    p.save()?;
    first_error.map_or(Ok(ids), Err)
}

/// Makes a section's master file, reads it back and measures it; the operation that records it. Reads the project
/// only, so several sections can be mastered at once. A file that does not come out whole is removed again.
fn make(root: &Path, m: &Manifest, section: &str) -> Result<Op, String> {
    let mut made = None;
    let r = make_file(root, m, section, &mut made);
    if let (Err(_), Some(path)) = (&r, made) {
        let _ = std::fs::remove_file(path);
    }
    r
}

fn make_file(root: &Path, m: &Manifest, section: &str, made: &mut Option<std::path::PathBuf>) -> Result<Op, String> {
    let preset = m.preset_for(section).cloned();
    let sec = m.section(section).ok_or_else(|| format!("there is no section {section}"))?.clone();
    let tl = m.timeline(section).ok_or_else(|| format!("{} has no edit to master yet", sec.spoken_heading))?;
    if tl.segments.is_empty() {
        return Err(format!("{} has no audio to master", sec.spoken_heading));
    }
    let root = root.to_path_buf();
    let file = free_name(&root, m, &sec, tl.revision);
    std::fs::create_dir_all(root.join("masters")).map_err(|e| format!("could not make the masters folder: {e}"))?;
    let path = root.join(&file);
    *made = Some(path.clone());
    let trim_db = m.trim_for(section);
    // A preset that needs room tone and has none is mastered without those stages; the suggestion says why.
    let room = room_for(&root, m, section).ok().flatten();
    let mut r = Renderer::new(&root, m, tl);
    let expected = r.length();
    let mut chain = Chain::new(preset.as_ref(), room.as_ref().map(|(_, r)| r), trim_db, tl.sample_rate, &[]);
    let frames = write(&mut r, &mut chain, &path)?;
    let voice_change_db = chain.voice_change_db();
    let hum_removed_hz = chain.hum_removed_hz().to_vec();
    // Read back what was written: a master is only recorded once its file is whole, and its levels are the file's.
    let (back, rate, channels, measured) = measure_file(&path)?;
    if frames != expected || back != expected || channels != 1 || rate != tl.sample_rate {
        return Err(format!("the master {file} did not come out whole ({back} of {expected} frames)"));
    }
    Ok(Op::AddMaster {
        section: section.into(),
        file,
        edit_revision: tl.revision,
        preset,
        trim_db,
        measured: Some(measured),
        source: source_words(m, tl),
        sample_rate: tl.sample_rate,
        frames,
        sha256: file_sha256(&path)?,
        at: crate::report::utc_now(),
        room_tone: room.map(|(id, _)| id),
        voice_change_db,
        hum_removed_hz,
    })
}
