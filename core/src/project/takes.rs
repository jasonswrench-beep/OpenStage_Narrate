//! Takes in a project (checklists 4.02, 4.06 and 4.08): starting one, finishing it, recovering one a crash left
//! open, and finding the audio for a passage or the passage for a place in the audio.
//!
//! A take is entered in the manifest, and saved, before recording starts (status `Recording`), so a crash leaves a
//! record of it. Anchors and issue marks are journaled as they are made. Opening a project finds any take still marked
//! `Recording`, recovers its audio into a new file (`wav::recover`, never changing the original) and keeps its anchors.

use super::model::*;
use super::store::Project;
use crate::record::Finished;
use crate::wav;

pub struct NewTake<'a> {
    pub kind: TakeKind,
    pub section: Option<&'a str>,
    pub device: DeviceInfo,
    pub sample_rate: u32,
    pub bits: u16,
}

/// Enters a new take in the project (saved at once) and returns its id and the full path to record into.
pub fn begin(p: &mut Project, t: NewTake) -> Result<(String, std::path::PathBuf), String> {
    if let Some(s) = t.section {
        if p.manifest.section(s).is_none() {
            return Err(format!("there is no section {s}"));
        }
    }
    let folder = if t.kind == TakeKind::RoomTone { "roomtone" } else { "takes" };
    let revision = p.manifest.recording_revision.clone().or_else(|| p.manifest.current_revision.clone());
    let mut made = None;
    p.commit_direct(|m| {
        let id = m.new_id("t");
        let file = format!("{folder}/{id}.wav");
        m.takes.push(Take {
            id: id.clone(),
            kind: t.kind,
            section: t.section.map(String::from),
            revision: if t.kind == TakeKind::Reading { revision } else { None },
            file: file.clone(),
            started: crate::report::utc_now(),
            device: t.device,
            sample_rate: t.sample_rate,
            bits: t.bits,
            frames: 0,
            status: TakeStatus::Recording,
            anchors: Vec::new(),
            marks: Vec::new(),
            room_tone: (t.kind == TakeKind::RoomTone).then(RoomToneSetup::default),
            checkpoint: None,
            discarded: false,
        });
        made = Some((id, file));
        Ok(())
    })?;
    let (id, file) = made.unwrap();
    let path = p.root().join(&file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("could not make {}: {e}", parent.display()))?;
    }
    Ok((id, path))
}

/// Records how a take ended: its length, whether it was interrupted, and where audio was lost. Saved at once.
pub fn finish(p: &mut Project, take: &str, f: &Finished) -> Result<(), String> {
    let take = take.to_string();
    let f = f.clone();
    p.commit_direct(move |m| {
        let t = m.takes.iter_mut().find(|t| t.id == take).ok_or("there is no such take")?;
        t.frames = f.frames;
        t.status = match &f.interrupted {
            None => TakeStatus::Complete,
            Some(r) => TakeStatus::Interrupted { reason: r.clone() },
        };
        for &at in &f.overruns_at {
            t.marks.push(Mark { frame: at, kind: MarkKind::Overrun, note: format!("{} frame(s) lost in this recording", f.overrun_frames), resolved: false });
        }
        t.marks.sort_by_key(|x| x.frame);
        Ok(())
    })
}

/// A take a crash left open, recovered when the project was opened.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Recovered {
    pub take: String,
    pub seconds: f64,
    /// The recovery could not read the file at all (it holds nothing usable).
    pub failed: Option<String>,
}

/// Recovers every take still marked as recording. Called by `Project::open`.
pub fn recover_open_takes(p: &mut Project) -> Result<Vec<Recovered>, String> {
    let open: Vec<Take> = p.manifest.takes.iter().filter(|t| t.status == TakeStatus::Recording).cloned().collect();
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut updates = Vec::new();
    for t in open {
        let source = p.root().join(&t.file);
        let stem = t.file.trim_end_matches(".wav");
        let mut recovered_file = format!("{stem}-recovered.wav");
        let mut n = 2;
        while p.root().join(&recovered_file).exists() {
            recovered_file = format!("{stem}-recovered-{n}.wav");
            n += 1;
        }
        match wav::recover(&source, &p.root().join(&recovered_file)) {
            Ok(r) => {
                out.push(Recovered { take: t.id.clone(), seconds: r.recovered_seconds, failed: None });
                updates.push((t.id.clone(), r.recovered_frames, TakeStatus::Recovered { recovered_file, header_frames: r.header_data_bytes / r.format.block_align() as u64 }));
            }
            // The take's file is there but the copy could not be written (a full disk): leave the take as it is, to
            // be recovered the next time the project is opened. Nothing is lost.
            Err(wav::WavError::Io(e)) if source.exists() => {
                out.push(Recovered { take: t.id.clone(), seconds: 0.0, failed: Some(format!("the recovered copy could not be written now ({e}); the recording is kept, and recovering it is tried again the next time the project is opened")) });
            }
            Err(e) => {
                out.push(Recovered { take: t.id.clone(), seconds: 0.0, failed: Some(e.to_string()) });
                updates.push((t.id.clone(), 0, TakeStatus::Interrupted { reason: format!("the program stopped while recording, and nothing could be recovered ({e})") }));
            }
        }
    }
    if updates.is_empty() {
        return Ok(out);
    }
    let made: Vec<std::path::PathBuf> = updates.iter().filter_map(|(_, _, s)| match s {
        TakeStatus::Recovered { recovered_file, .. } => Some(p.root().join(recovered_file)),
        _ => None,
    }).collect();
    let committed = p.commit_direct(move |m| {
        for (id, frames, status) in updates {
            if let Some(t) = m.takes.iter_mut().find(|t| t.id == id) {
                t.frames = frames;
                t.status = status;
                // An anchor placed after the last audio that survived points at nothing: keep it at the end.
                for a in t.anchors.iter_mut() {
                    a.frame = a.frame.min(frames);
                }
            }
        }
        Ok(())
    });
    if let Err(e) = committed {
        // Not recorded in the project (a full disk): take the copies away again; the takes stay open and are
        // recovered the next time the project is opened.
        for f in made {
            let _ = std::fs::remove_file(f);
        }
        for r in out.iter_mut().filter(|r| r.failed.is_none()) {
            r.failed = Some(format!("it was found, but the project could not be saved now ({e}); the recording is kept, and recovering it is tried again the next time the project is opened"));
        }
    }
    Ok(out)
}

/// The latest take that reads a passage, and where in it the passage starts (checklist 4.06: from the text to the
/// audio). Set-aside takes are skipped.
pub fn audio_for<'m>(m: &'m Manifest, block: &str) -> Option<(&'m Take, u64)> {
    m.takes.iter().rev().filter(|t| !t.discarded).find_map(|t| t.anchors.iter().find(|a| a.block == block).map(|a| (t, a.frame)))
}

/// The passage being read at a place in a take: the last anchor at or before it (from the audio to the text).
pub fn passage_at(t: &Take, frame: u64) -> Option<&str> {
    t.anchors.iter().filter(|a| a.frame <= frame).max_by_key(|a| a.frame).map(|a| a.block.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ops::Op;
    use crate::record::{test_signal_sample, Recorder};
    use std::path::{Path, PathBuf};

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/takes").join(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn device() -> DeviceInfo {
        DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: 48000, device_channels: 1, sample_format: "F32".into(), channel: 0 }
    }

    /// A project with one two-passage section.
    fn project(root: &Path) -> Project {
        let mut p = Project::create(root, "Book").unwrap();
        p.commit_direct(|m| {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: vec!["b-1".into(), "b-2".into()] });
            Ok(())
        })
        .unwrap();
        p
    }

    fn feed(input: &mut crate::record::CaptureInput, from: u64, n: u64) {
        let b: Vec<f32> = (from..from + n).map(|i| test_signal_sample(i, 48000)).collect();
        input.process(&b, |x| x);
    }

    /// A project folder from elsewhere whose manifest points a take, a section's file name or a pickup outside the
    /// folder is refused when opened, before the take recovery writes anything beside the file it names.
    #[test]
    fn a_manifest_naming_files_outside_the_folder_is_refused() {
        let root = dir("outside");
        let away = dir("outside-away");
        std::fs::create_dir_all(&away).unwrap();
        let victim = away.join("someone else.wav");
        crate::wav::write_all(&victim, crate::wav::WavFormat::pcm(48000, 1, 24), &[0.1f32; 4800]).unwrap();
        {
            let mut p = project(&root);
            begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: 48000, bits: 24 }).unwrap();
            p.save().unwrap();
        }
        let manifest = root.join("project.json");
        let good = std::fs::read_to_string(&manifest).unwrap();
        let set = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
            edit(&mut v);
            std::fs::write(&manifest, serde_json::to_vec(&v).unwrap()).unwrap();
        };
        let absolute = victim.to_string_lossy().into_owned();
        let climbing = format!("../outside-away/someone else.wav");
        for bad in [absolute.as_str(), climbing.as_str(), r"takes\..\..\x.wav", "C:x.wav", "/x.wav"] {
            set(&|v| v["takes"][0]["file"] = bad.into());
            let e = Project::open(&root).unwrap_err();
            assert!(e.contains("outside the project folder"), "{bad}: {e}");
        }
        let left: Vec<_> = std::fs::read_dir(&away).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1, "nothing was written beside the named file: {left:?}");
        for bad in [r"..\..\Music\song", "C:/Users/x/song", "a.b"] {
            set(&|v| {
                v["sections"][0]["file_name"] = bad.into();
                v["sections"][0]["file_name_set"] = true.into();
            });
            assert!(Project::open(&root).unwrap_err().contains("file name that is not allowed"), "{bad}");
        }
        // The folder as it was still opens, and recovers the take that was left recording.
        std::fs::write(&manifest, &good).unwrap();
        let (p, _) = Project::open(&root).unwrap();
        assert_eq!(p.manifest.sections[0].file_name, "01 One");
    }

    #[test]
    fn a_take_with_anchors_and_an_issue() {
        let root = dir("normal");
        let mut p = project(&root);
        let (rec, mut input) = Recorder::new(48000, 1, 0);
        let (id, path) = begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: 48000, bits: 24 }).unwrap();
        assert_eq!(p.manifest.take(&id).unwrap().status, TakeStatus::Recording, "entered before recording starts");
        rec.start(path, 24).unwrap();
        p.apply(Op::AddAnchor { take: id.clone(), block: "b-1".into(), frame: rec.position() }).unwrap();
        feed(&mut input, 0, 48000);
        std::thread::sleep(std::time::Duration::from_millis(50));
        p.apply(Op::AddMark { take: id.clone(), frame: rec.position(), kind: MarkKind::Issue, note: String::new() }).unwrap();
        p.apply(Op::AddAnchor { take: id.clone(), block: "b-2".into(), frame: rec.position() }).unwrap();
        feed(&mut input, 48000, 24000);
        let f = rec.stop().unwrap();
        finish(&mut p, &id, &f).unwrap();
        let t = p.manifest.take(&id).unwrap().clone();
        assert_eq!((t.frames, &t.status), (72000, &TakeStatus::Complete));
        assert_eq!(t.anchors.iter().map(|a| (a.block.as_str(), a.frame)).collect::<Vec<_>>(), vec![("b-1", 0), ("b-2", 48000)]);
        assert_eq!(t.marks[0].frame, 48000);
        assert_eq!(audio_for(&p.manifest, "b-2"), Some((&t, 48000)));
        assert_eq!(passage_at(&t, 60000), Some("b-2"));
        assert_eq!(passage_at(&t, 100), Some("b-1"));
        assert!(p.apply(Op::AddAnchor { take: id, block: "b-99".into(), frame: 0 }).is_err());
    }

    #[test]
    fn a_crash_during_a_take_is_recovered_on_opening() {
        let root = dir("crash");
        let id;
        {
            let mut p = project(&root);
            let (rec, mut input) = Recorder::new(48000, 1, 0);
            let (tid, path) = begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: 48000, bits: 24 }).unwrap();
            id = tid;
            rec.start(path, 24).unwrap();
            p.apply(Op::AddAnchor { take: id.clone(), block: "b-1".into(), frame: 0 }).unwrap();
            feed(&mut input, 0, 96000);
            std::thread::sleep(std::time::Duration::from_millis(1200)); // past a header checkpoint
            p.apply(Op::AddAnchor { take: id.clone(), block: "b-2".into(), frame: rec.position() }).unwrap();
            feed(&mut input, 96000, 24000);
            std::thread::sleep(std::time::Duration::from_millis(100));
            // The program dies: the recorder and project are never finished or saved.
            std::mem::forget(rec);
            std::mem::forget(p);
        }
        // What a crashed program leaves behind, copied (this process still holds the forgotten handles).
        let copy = dir("crash-copy");
        copy_tree(&root, &copy);
        let (p, report) = Project::open(&copy).unwrap();
        assert_eq!(report.replayed, 2, "the anchors were in the journal");
        assert_eq!(report.recovered_takes.len(), 1);
        let t = p.manifest.take(&id).unwrap();
        let TakeStatus::Recovered { recovered_file, header_frames } = &t.status else { panic!("{:?}", t.status) };
        assert_eq!(t.frames, 120000, "every frame handed over was recovered");
        assert!(*header_frames < t.frames, "the header lagged; recovery read past it");
        let w = wav::read(&copy.join(recovered_file)).unwrap();
        assert_eq!(w.frames(), 120000);
        assert!(w.issues.is_empty());
        assert_eq!(t.playable_file(), recovered_file);
        assert_eq!(t.anchors.len(), 2, "anchors placed before the crash are kept");
        assert!(copy.join(&t.file).exists(), "the original take file is kept unchanged");
    }

    #[test]
    fn room_tone_checkpoint_and_set_aside_survive_a_crash() {
        let root = dir("roomtone");
        let mut p = project(&root);
        let (rt, _) = begin(&mut p, NewTake { kind: TakeKind::RoomTone, section: None, device: device(), sample_rate: 48000, bits: 24 }).unwrap();
        let (rd, _) = begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: 48000, bits: 24 }).unwrap();
        assert!(p.manifest.take(&rt).unwrap().file.starts_with("roomtone/"));
        assert!(p.manifest.take(&rd).unwrap().file.starts_with("takes/"));
        let f = Finished { frames: 48000, interrupted: None, overruns_at: vec![], overrun_frames: 0 };
        finish(&mut p, &rt, &f).unwrap();
        finish(&mut p, &rd, &f).unwrap();
        let setup = RoomToneSetup { microphone: "Large diaphragm".into(), gain: "11 o'clock".into(), position: "Booth, 20 cm".into(), approved: true };
        p.apply(Op::SetRoomTone { take: rt.clone(), setup: setup.clone() }).unwrap();
        assert!(p.apply(Op::SetRoomTone { take: rd.clone(), setup: setup.clone() }).is_err(), "only room tone has a setup");
        let cp = Checkpoint { review: Review::NeedsWork, notes: "Too close; plosives".into() };
        p.apply(Op::SetCheckpoint { take: rd.clone(), checkpoint: Some(cp.clone()) }).unwrap();
        p.apply(Op::AddAnchor { take: rd.clone(), block: "b-1".into(), frame: 0 }).unwrap();
        p.apply(Op::SetDiscarded { take: rd.clone(), discarded: true }).unwrap();
        assert_eq!(audio_for(&p.manifest, "b-1"), None, "a set-aside take is not offered");
        std::mem::forget(p); // crash: the journal holds the four changes
        let copy = dir("roomtone-copy");
        copy_tree(&root, &copy);
        let (p, report) = Project::open(&copy).unwrap();
        assert_eq!(report.replayed, 4);
        assert!(report.recovered_takes.is_empty(), "finished takes are not recovered");
        assert_eq!(p.manifest.take(&rt).unwrap().room_tone.as_ref(), Some(&setup));
        let t = p.manifest.take(&rd).unwrap();
        assert_eq!((t.checkpoint.as_ref(), t.discarded), (Some(&cp), true));
        assert!(report.missing.len() == 2, "neither take wrote a file in this test: {:?}", report.missing);
    }

    fn copy_tree(from: &Path, to: &Path) {
        let _ = std::fs::remove_dir_all(to);
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let t = to.join(e.file_name());
            if e.path().is_dir() {
                copy_tree(&e.path(), &t);
            } else if e.file_name() != LOCK {
                std::fs::copy(e.path(), t).unwrap();
            }
        }
    }
}
