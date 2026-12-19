//! Phase 07 in the engine: lossless chapter masters (7.01). The audio is generated; nobody is recorded.

use narrate_core::project::masters::{self, MasterState};
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::Renderer;
use narrate_core::targets::{self, Targets};
use narrate_core::wav::{self, WavFormat, WavReader};
use std::path::{Path, PathBuf};

const RATE: u32 = 8000;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/mastering").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

fn book(root: &Path) -> (Project, String) {
    let samples: Vec<f32> = (0..6 * RATE as u64).map(|k| 0.25 * ((k as f32) * 0.05).sin()).collect();
    book_with(root, &samples)
}

fn book_with(root: &Path, samples: &[f32]) -> (Project, String) {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Chapter One".into(), retail_title: "Chapter One".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    // Recorded the way the booth enters a take.
    let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), samples).unwrap();
    takes::finish(&mut p, &take, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![take.clone()] }).unwrap();
    p.save().unwrap();
    (p, take)
}

fn heard(p: &Project) -> Vec<f32> {
    let tl = p.manifest.timeline("s-1").unwrap();
    let mut r = Renderer::new(p.root(), &p.manifest, tl);
    let mut out = vec![0f32; r.length() as usize];
    r.render(0, &mut out).unwrap();
    out
}

fn read_all(path: &Path) -> Vec<f32> {
    let mut r = WavReader::open(path).unwrap();
    let mut out = Vec::new();
    while r.read_frames(RATE as usize, &mut out).unwrap() > 0 {}
    out
}

#[test]
fn a_master_matches_its_edit_and_a_new_edit_makes_a_new_one() {
    let root = dir("round");
    let (mut p, _) = book(&root);
    assert_eq!(masters::state(&p.manifest, "s-1"), MasterState::None);

    let first = masters::render(&mut p, "s-1").unwrap();
    let m1 = p.manifest.masters.iter().find(|x| x.id == first).unwrap().clone();
    assert_eq!(m1.file, "masters/01 Chapter One r0.wav");
    assert_eq!(m1.edit_revision, 0);
    assert_eq!(m1.preset, None);
    assert_eq!(m1.source, "8000 Hz, mono, 24-bit");
    assert_eq!(m1.frames, 6 * RATE as u64);
    assert!(p.manifest.media.iter().any(|x| x.kind == MediaKind::Master && x.file == m1.file));
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Current(x) if x.id == first));

    // The file is the edit, sample for sample (to 24-bit precision).
    let want = heard(&p);
    let got = read_all(&root.join(&m1.file));
    assert_eq!(got.len(), want.len());
    let worst = got.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
    assert!(worst <= 1.0 / (1u32 << 23) as f32, "differs by {worst}");
    let bytes1 = std::fs::read(root.join(&m1.file)).unwrap();

    // An edit makes the master stale; mastering again makes a new file and leaves the first untouched.
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -3.0 } }).unwrap();
    p.save().unwrap();
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(x) if x.id == first));
    let second = masters::render(&mut p, "s-1").unwrap();
    let m2 = p.manifest.latest_master("s-1").unwrap().clone();
    assert_eq!(m2.id, second);
    assert_ne!(m2.file, m1.file);
    assert_eq!(m2.edit_revision, p.manifest.timeline("s-1").unwrap().revision);
    assert_eq!(std::fs::read(root.join(&m1.file)).unwrap(), bytes1);
    let got2 = read_all(&root.join(&m2.file));
    assert!(got2[..100].iter().zip(&got[..100]).any(|(a, b)| (a - b).abs() > 1e-4), "the gain is in the new master");

    // Both are kept after reopening, and the newest is current.
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(p.manifest.masters.len(), 2);
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Current(x) if x.id == second));
}

#[test]
fn a_leftover_file_is_never_written_over_and_no_edit_is_refused() {
    let root = dir("leftover");
    let (mut p, _) = book(&root);
    // A file left by an interrupted run, with the name the master would take.
    std::fs::create_dir_all(root.join("masters")).unwrap();
    std::fs::write(root.join("masters/01 Chapter One r0.wav"), b"left over").unwrap();
    masters::render(&mut p, "s-1").unwrap();
    assert_eq!(p.manifest.latest_master("s-1").unwrap().file, "masters/01 Chapter One r0 (2).wav");
    assert_eq!(std::fs::read(root.join("masters/01 Chapter One r0.wav")).unwrap(), b"left over");

    // A section with no edit cannot be mastered, and a preset is not built yet.
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Two".into(), retail_title: "Two".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let two = p.manifest.sections[1].id.clone();
    assert!(masters::render(&mut p, &two).unwrap_err().contains("no edit"));
}

#[test]
fn a_preset_masters_under_its_ceiling_and_changing_the_choice_makes_it_stale() {
    let root = dir("preset");
    let (mut p, _) = book(&root);
    let loud = Preset {
        name: "Booth".into(),
        narrator: "Test narrator".into(),
        setup: "Test signal".into(),
        high_pass_hz: Some(80.0), remove_hum: false, eq: Vec::new(),
        noise_reduction: None,
        expander: None,
        compressor: None,
        de_esser: None,
        gain_db: 12.0,
        limiter: Some(Limiter { ceiling_db: -3.5, release_ms: 100.0, lookahead_ms: 5.0 }),
    };
    p.apply(Op::SavePreset { preset: loud.clone() }).unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Booth".into()) }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-1").unwrap();
    let m = p.manifest.latest_master("s-1").unwrap().clone();
    assert_eq!(m.preset.as_ref(), Some(&loud));
    let got = read_all(&root.join(&m.file));
    assert_eq!(got.len(), m.frames as usize);
    let peak = got.iter().fold(0f32, |a, &v| a.max(v.abs()));
    assert!(peak as f64 <= 10f64.powf(-3.5 / 20.0) + 1e-6, "peak {peak}");
    assert!(peak > 0.5, "the gain was applied ({peak})");
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Current(_)));

    // Changing the preset's settings, or choosing unprocessed for the chapter, makes the master stale.
    let mut changed = loud.clone();
    changed.gain_db = 6.0;
    p.apply(Op::SavePreset { preset: changed }).unwrap();
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(_)));
    p.apply(Op::SavePreset { preset: loud }).unwrap();
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Current(_)));
    p.apply(Op::ChoosePreset { section: Some("s-1".into()), choice: PresetChoice::Unprocessed }).unwrap();
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(_)));
    assert!(p.manifest.preset_for("s-1").is_none());

    // A preset in use cannot be removed; a setting out of range is refused.
    assert!(p.apply(Op::RemovePreset { name: "Booth".into() }).unwrap_err().contains("book's preset"));
    let mut bad = p.manifest.presets[0].clone();
    bad.limiter.as_mut().unwrap().ceiling_db = 3.0;
    assert!(p.apply(Op::SavePreset { preset: bad }).is_err());
}
/// A quiet reading in a quiet room: room tone, then phrases with pauses between, one loud moment.
fn quiet_reading() -> Vec<f32> {
    let mut seed = 7u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.0003
    };
    let r = RATE as usize;
    let mut x: Vec<f32> = (0..r).map(|_| noise()).collect();
    for phrase in 0..10 {
        for k in 0..2 * r {
            let s = 0.04 * ((k as f32) * 0.07).sin() * (1.0 + 0.5 * ((k as f32) * 0.0021).sin());
            x.push(s + noise());
        }
        if phrase == 4 {
            let n = x.len();
            x[n - r] = 0.2;
        }
        for _ in 0..r {
            x.push(noise());
        }
    }
    x
}

#[test]
fn the_suggested_trim_brings_a_quiet_chapter_to_the_targets() {
    let root = dir("targets");
    let (mut p, _) = book_with(&root, &quiet_reading());
    let profile = narrate_core::profile::Profile::acx();
    let t = Targets::from_profile(&profile).unwrap();
    p.apply(Op::SavePreset {
        preset: Preset { name: "Delivery".into(), narrator: String::new(), setup: String::new(), high_pass_hz: Some(80.0), remove_hum: false, eq: Vec::new(), noise_reduction: None, expander: None, compressor: None, de_esser: None, gain_db: 0.0, limiter: Some(Limiter { ceiling_db: t.ceiling_db, release_ms: 100.0, lookahead_ms: 5.0 }) },
    })
    .unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Delivery".into()) }).unwrap();
    p.save().unwrap();

    let plan = masters::suggest(&p, "s-1", &profile).unwrap();
    assert!(plan.attention.is_empty(), "{:?}", plan.attention);
    assert!(plan.trim_db > 10.0, "a quiet reading is raised ({})", plan.trim_db);
    p.apply(Op::SetTrim { section: "s-1".into(), trim_db: plan.trim_db }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-1").unwrap();

    // The file's own measurements, not the plan's, are what count.
    let m = p.manifest.latest_master("s-1").unwrap();
    assert_eq!(m.trim_db, plan.trim_db);
    let got = m.measured.clone().unwrap();
    assert!((got.rms_db - plan.expected_rms_db).abs() < 0.5, "{} against {}", got.rms_db, plan.expected_rms_db);
    assert!(got.sample_peak_db <= t.ceiling_db + 1e-4, "peak {}", got.sample_peak_db);
    assert!(targets::assess(got.rms_db, got.sample_peak_db, got.noise_floor_db, &t).is_empty(), "{:?}", targets::assess(got.rms_db, got.sample_peak_db, got.noise_floor_db, &t));

    // A different trim makes the master stale.
    p.apply(Op::SetTrim { section: "s-1".into(), trim_db: 0.0 }).unwrap();
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(_)));
}