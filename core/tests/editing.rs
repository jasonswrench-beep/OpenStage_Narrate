//! Phase 05's gate in the engine: a punch-and-roll retake and a bounded pickup (longer and shorter) in a real
//! project, with the rest of the chapter checked sample by sample, and undo after reopening restoring the earlier
//! performance exactly. The audio is generated; nobody is recorded.

use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::{self, Edit};
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::{self, Renderer};
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 8000;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/editing").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Sample k of reading n: one 24-bit step per count, so every rendered sample can be traced to its take.
fn tagged(n: u64, k: u64) -> f32 {
    ((n * 1_000_000 + k) as f64 / (1u64 << 23) as f64) as f32
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

/// Records a take into the project the way the booth does (entered first, then finished), from given samples.
fn record(p: &mut Project, samples: &[f32]) -> String {
    let (id, path) = takes::begin(p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), samples).unwrap();
    takes::finish(p, &id, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

fn book(root: &Path) -> Project {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: vec!["b-1".into(), "b-2".into(), "b-3".into(), "b-4".into()] });
        Ok(())
    })
    .unwrap();
    p
}

fn heard(p: &Project) -> Vec<f32> {
    let tl = p.manifest.timeline("s-1").unwrap();
    let mut r = Renderer::new(p.root(), &p.manifest, tl);
    let mut out = vec![0f32; r.length() as usize];
    r.render(0, &mut out).unwrap();
    out
}

fn positions(p: &Project) -> Vec<Option<u64>> {
    timeline::passage_links(&p.manifest, p.manifest.timeline("s-1").unwrap()).iter().map(|l| l.position).collect()
}

#[test]
fn punch_and_roll_then_undo_after_reopening() {
    let root = dir("punch");
    let original;
    {
        let mut p = book(&root);
        // The first reading: 20 seconds, a passage every 5.
        let a = record(&mut p, &(0..20 * RATE as u64).map(|k| tagged(1, k)).collect::<Vec<_>>());
        for (i, b) in ["b-1", "b-2", "b-3", "b-4"].iter().enumerate() {
            p.apply(Op::AddAnchor { take: a.clone(), block: b.to_string(), frame: i as u64 * 5 * RATE as u64 }).unwrap();
        }
        p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![a.clone()] }).unwrap();
        original = heard(&p);
        p.save().unwrap();

        // A slip at 12 s. Punch in at 11 s, a phrase boundary, after three seconds of pre-roll: the cue plays 8 to
        // 11 s in the headphones while the new take records; the narrator comes in at the punch point.
        let at = 11 * RATE as u64;
        let preroll = 3 * RATE as u64;
        let mut cue = vec![0f32; preroll as usize];
        Renderer::new(p.root(), &p.manifest, p.manifest.timeline("s-1").unwrap()).render(at - preroll, &mut cue).unwrap();
        // What the microphone heard: quiet during the pre-roll (no cue in it), then the new reading of 10 s.
        let new: Vec<f32> = (0..preroll).map(|_| 0.0).chain((0..10 * RATE as u64).map(|k| tagged(2, k))).collect();
        let bleed = render::cue_bleed(&cue, &new[..preroll as usize], RATE);
        assert!(!bleed.audible, "no cue in the take: {bleed:?}");
        let b = record(&mut p, &new);
        p.apply(Op::AddAnchor { take: b.clone(), block: "b-4".into(), frame: preroll + 4 * RATE as u64 }).unwrap();
        p.apply(Op::Edit { section: "s-1".into(), edit: Edit::PunchIn { at, take: b.clone(), start: preroll, crossfade: 0 } }).unwrap();

        let out = heard(&p);
        let tl = p.manifest.timeline("s-1").unwrap();
        let xf = tl.segments[1].crossfade;
        assert_eq!(xf, 40, "the default 5 ms crossfade, from audio either side of the join");
        assert_eq!(out.len() as u64, at + 10 * RATE as u64, "the chapter ends where the new take ends");
        let h = (xf / 2) as usize;
        assert!((0..at as usize - h).all(|k| out[k] == original[k]), "before the punch-in, the first reading untouched");
        assert!((at as usize + h..out.len()).all(|k| out[k] == tagged(2, k as u64 - at)), "after it, the new reading from its first frame, aligned to the punch point");
        assert_eq!(positions(&p), vec![Some(0), Some(5 * RATE as u64), Some(10 * RATE as u64), Some(15 * RATE as u64)], "b-4 is placed from the new take's own anchor");
        // The program stops without saving: the punch-in is in the journal.
        drop(p);
    }
    let (mut p, report) = Project::open(&root).unwrap();
    assert!(report.replayed >= 2, "{report:?}");
    assert_eq!(p.manifest.timeline("s-1").unwrap().undo.len(), 1);
    p.apply(Op::Undo { section: "s-1".into() }).unwrap();
    assert_eq!(heard(&p), original, "undo after reopening gives back the earlier performance, every sample");
    p.apply(Op::Redo { section: "s-1".into() }).unwrap();
    p.save().unwrap();
    drop(p);
    let (mut p, _) = Project::open(&root).unwrap();
    p.apply(Op::Undo { section: "s-1".into() }).unwrap();
    assert_eq!(heard(&p), original, "and after a save and another reopening");
}

#[test]
fn bounded_pickups_longer_and_shorter() {
    let root = dir("pickup");
    let mut p = book(&root);
    let a = record(&mut p, &(0..20 * RATE as u64).map(|k| tagged(1, k)).collect::<Vec<_>>());
    for (i, b) in ["b-1", "b-2", "b-3", "b-4"].iter().enumerate() {
        p.apply(Op::AddAnchor { take: a.clone(), block: b.to_string(), frame: i as u64 * 5 * RATE as u64 }).unwrap();
    }
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![a.clone()] }).unwrap();
    let original = heard(&p);
    let r = RATE as u64;

    // Passage b-2 (5 to 10 s) reread as its own take, with a second either side the narrator read for context.
    for (label, n, reading) in [("longer", 2u64, 6 * r), ("shorter", 3, 4 * r)] {
        let pickup = record(&mut p, &(0..reading + 2 * r).map(|k| tagged(n, k)).collect::<Vec<_>>());
        p.apply(Op::AddAnchor { take: pickup.clone(), block: "b-2".into(), frame: r }).unwrap();
        let edit = Edit::Replace { from: 5 * r, to: 10 * r, take: pickup.clone(), start: r, len: reading, crossfade: 0 };
        let (trial, joins) = timeline::preview(&p.manifest, "s-1", &edit).unwrap();
        assert_eq!(joins, vec![5 * r, 5 * r + reading], "{label}: both joins, to audition first");
        // Auditioning a join: two seconds either side, rendered from the trial timeline without accepting it.
        for j in &joins {
            let mut around = vec![0f32; 4 * r as usize];
            Renderer::new(p.root(), &p.manifest, &trial).render(j - 2 * r, &mut around).unwrap();
            assert!(around.iter().all(|x| x.is_finite() && *x != 0.0), "{label}: audio on both sides of the join");
        }
        assert_eq!(heard(&p), original, "{label}: auditioning changes nothing");
        p.apply(Op::Edit { section: "s-1".into(), edit }).unwrap();

        let out = heard(&p);
        let xf = p.manifest.timeline("s-1").unwrap().segments[1].crossfade as usize / 2;
        let (j1, j2) = (5 * r as usize, (5 * r + reading) as usize);
        assert_eq!(out.len(), (15 * r + reading) as usize, "{label}");
        assert!((0..j1 - xf).all(|k| out[k] == original[k]), "{label}: the performance before is untouched");
        assert!((j1 + xf..j2 - xf).all(|k| out[k] == tagged(n, k as u64 - 5 * r + r)), "{label}: the pickup");
        assert!((j2 + xf..out.len()).all(|k| out[k] == original[k + 10 * r as usize - j2]), "{label}: the performance after is untouched, moved");
        assert_eq!(positions(&p), vec![Some(0), Some(5 * r), Some(5 * r + reading), Some(10 * r + reading)], "{label}: later passages follow the accepted length");
        p.apply(Op::Undo { section: "s-1".into() }).unwrap();
        assert_eq!(heard(&p), original, "{label}: undo restores the first reading");
    }
    // Ripple off: a longer pickup is refused rather than covering what follows.
    p.apply(Op::SetRipple { section: "s-1".into(), ripple: false }).unwrap();
    let t = p.manifest.takes.last().unwrap().id.clone();
    let err = p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Replace { from: 5 * r, to: 6 * r, take: t, start: 0, len: 2 * r, crossfade: 0 } }).unwrap_err();
    assert!(err.contains("ripple is off"), "{err}");
}
