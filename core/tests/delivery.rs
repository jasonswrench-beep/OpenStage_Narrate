//! Phase 07 in the engine: final-file validation (7.07) and protected exports (7.08), from a project through mastering,
//! the suggested level, encoding with the built LAME DLL, the checker on the MP3s, and promotion. The audio is
//! generated; nobody is recorded or listened to. Needs `libmp3lame.dll` (tools/build-lame-dll.ps1).

use narrate_core::encode::{Lame, Mp3Settings};
use narrate_core::profile::Profile;
use narrate_core::project::delivery::{self, DELIVERIES, STAGING};
use narrate_core::project::masters;
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::report::Status;
use narrate_core::targets::Targets;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/delivery").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn lame() -> Lame {
    let path = std::env::var_os("NARRATE_LAME").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/lame").join(Lame::FILE));
    Lame::load(&path).unwrap_or_else(|e| panic!("{e}. Build it with: powershell -ExecutionPolicy Bypass -File tools\\build-lame-dll.ps1"))
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

/// A reading as a booth would capture it: a second of quiet room tone, phrases (three harmonics with a syllable-like
/// swell) with pauses of room tone between them, and three seconds of room tone at the end.
fn reading(phrases: usize, seed: u32) -> Vec<f32> {
    let mut s = seed.wrapping_mul(2654435761) | 1;
    let mut noise = move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.0001
    };
    let r = RATE as usize;
    let mut x: Vec<f32> = (0..r).map(|_| noise()).collect();
    for k in 0..phrases {
        for i in 0..2 * r {
            let t = i as f32 / RATE as f32;
            let swell = 0.55 + 0.45 * (std::f32::consts::TAU * 3.0 * t).sin();
            let f = 170.0 + 15.0 * k as f32;
            let v = 0.03 * swell * ((std::f32::consts::TAU * f * t).sin() + 0.5 * (std::f32::consts::TAU * 2.0 * f * t).sin() + 0.25 * (std::f32::consts::TAU * 4.0 * f * t).sin());
            x.push(v + noise());
        }
        let pause = if k + 1 == phrases { 3 * r } else { 6 * r / 10 };
        x.extend((0..pause).map(|_| noise()));
    }
    x
}

const SECTIONS: [(SectionRole, &str, usize); 5] = [
    (SectionRole::OpeningCredits, "Opening Credits", 2),
    (SectionRole::Chapter, "Chapter One", 4),
    (SectionRole::Chapter, "Chapter Two", 3),
    (SectionRole::ClosingCredits, "Closing Credits", 2),
    (SectionRole::RetailSample, "Retail Sample", 3),
];

/// A book recorded, edited, given a delivery preset and the suggested level, and mastered.
fn book(root: &Path) -> Project {
    let mut p = Project::create(root, "The Lamplighter's Ledger").unwrap();
    p.apply(Op::SetDetails { title: "The Lamplighter's Ledger".into(), author: "A. Writer".into(), narrator: "N. Reader".into(), copyright: String::new() }).unwrap();
    p.commit_direct(|m| {
        for (role, h, _) in SECTIONS {
            let id = m.new_id("s");
            m.sections.push(Section { id, role, spoken_heading: h.into(), retail_title: h.into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let acx = Profile::acx();
    let t = Targets::from_profile(&acx).unwrap();
    p.apply(Op::SavePreset {
        preset: Preset { name: "Delivery".into(), narrator: "N. Reader".into(), setup: "test signal".into(), high_pass_hz: Some(80.0), remove_hum: false, eq: Vec::new(), noise_reduction: None, expander: None, compressor: None, de_esser: None, gain_db: 0.0, limiter: Some(Limiter { ceiling_db: t.ceiling_db, release_ms: 100.0, lookahead_ms: 5.0 }) },
    })
    .unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Delivery".into()) }).unwrap();
    p.save().unwrap();
    narrate_core::project::assets::set_cover(&mut p, &cover_jpeg(), "Cover.jpg").unwrap();
    let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
    for (n, (id, (_, _, phrases))) in ids.iter().zip(SECTIONS).enumerate() {
        let s = reading(phrases, n as u32 + 1);
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(id), device: device(), sample_rate: RATE, bits: 24 }).unwrap();
        wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &s).unwrap();
        takes::finish(&mut p, &take, &Finished { frames: s.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
        p.apply(Op::CreateTimeline { section: id.clone(), takes: vec![take] }).unwrap();
        p.save().unwrap();
        let plan = masters::suggest(&p, id, &acx).unwrap();
        assert!(plan.attention.is_empty(), "{id}: {:?}", plan.attention);
        p.apply(Op::SetTrim { section: id.clone(), trim_db: plan.trim_db }).unwrap();
        p.save().unwrap();
        masters::render(&mut p, id).unwrap();
    }
    p
}

/// The start of a 3000 x 3000 RGB JPEG: enough for the cover check, which reads the frame header.
fn cover_jpeg() -> Vec<u8> {
    let mut b = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\0\x01\x02\x01\x01\x2C\x01\x2C\0\0\xFF\xC0\x00\x11\x08".to_vec();
    b.extend(3000u16.to_be_bytes());
    b.extend(3000u16.to_be_bytes());
    b.push(3);
    b.extend([0u8; 9]);
    b
}

fn confirm_and_sign(p: &mut Project) {
    for item in [AssetCheck::Credits, AssetCheck::Cover, AssetCheck::FileNames, AssetCheck::SampleContent] {
        p.apply(Op::ConfirmAsset { item, by: "Proof listener".into(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
    }
    p.apply(Op::SignOff { section: None, by: "Proof listener".into(), role: "proof-listener".into(), approved: true, notes: String::new(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
    p.save().unwrap();
}

fn deliveries(root: &Path) -> usize {
    std::fs::read_dir(root.join(DELIVERIES)).map(|r| r.count()).unwrap_or(0)
}

#[test]
fn a_package_is_checked_promoted_and_replaced_one_chapter_at_a_time() {
    let root = dir("whole");
    let mut p = book(&root);
    let acx = Profile::acx();
    let lame = lame();
    let set = Mp3Settings::default();

    // Nothing confirmed yet: the machine checks pass, so it is promoted, but marked incomplete.
    let first = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    let fails: Vec<&delivery::Issue> = first.validation.issues.iter().filter(|i| i.status == Status::Fail).collect();
    assert!(fails.is_empty(), "{fails:#?}");
    assert!(first.promoted);
    assert!(!first.manifest.complete);
    assert!(first.manifest.incomplete.iter().any(|w| w.starts_with("not yet confirmed")), "{:?}", first.manifest.incomplete);
    assert!(first.validation.issues.iter().all(|i| i.status == Status::ReviewRequired), "{:#?}", first.validation.issues);
    assert!(first.folder.join("INCOMPLETE.txt").exists());
    assert!(first.folder.file_name().unwrap().to_string_lossy().ends_with("incomplete"));
    assert!(!root.join(STAGING).exists(), "staging became the delivery");
    assert_eq!(first.manifest.files.len(), 5);
    let f = &first.manifest.files[1];
    assert_eq!((f.file.as_str(), f.role.as_str(), f.preset.as_deref()), ("02 Chapter One.mp3", "section", Some("Delivery")));
    assert!(f.trim_db > 0.0 && f.bytes > 0 && f.copied_from.is_none());

    // Confirmed and signed off: complete, and every file is the first delivery's, copied byte for byte.
    confirm_and_sign(&mut p);
    let second = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    assert!(second.manifest.complete, "{:?}", second.manifest.incomplete);
    assert!(second.validation.issues.is_empty(), "{:#?}", second.validation.issues);
    assert_eq!(second.manifest.settled.len(), 4);
    assert!(second.manifest.files.iter().all(|f| f.copied_from.is_some()));
    assert!(!second.folder.join("INCOMPLETE.txt").exists());
    // The first delivery is untouched.
    assert!(first.folder.join(delivery::MANIFEST).exists());
    assert_eq!(deliveries(&root), 2);

    // Chapter Two is corrected: only its file changes; every other file is byte for byte the same.
    p.apply(Op::Edit { section: "s-3".into(), edit: Edit::Gain { from: RATE as u64, to: 2 * RATE as u64, gain_db: -1.0 } }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-3").unwrap();
    p.apply(Op::SignOff { section: None, by: "Proof listener".into(), role: "proof-listener".into(), approved: true, notes: "Chapter Two corrected".into(), at: "2026-11-30T13:00:00Z".into() }).unwrap();
    p.save().unwrap();
    let third = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    assert!(third.manifest.complete, "{:?}", third.manifest.incomplete);
    let changes = third.manifest.changes.clone().unwrap();
    assert_eq!(changes.previous, second.folder.file_name().unwrap().to_string_lossy());
    assert_eq!(changes.made_again, ["03 Chapter Two.mp3"]);
    assert_eq!(changes.unchanged.len(), 4);
    assert!(changes.added.is_empty() && changes.removed.is_empty());
    // The cover and the checker's report are beside the files.
    let cover = third.manifest.cover.clone().unwrap();
    assert_eq!(std::fs::read(third.folder.join(&cover.file)).unwrap(), cover_jpeg());
    assert_eq!(cover.info.unwrap().width, 3000);
    assert!(std::fs::read_to_string(third.folder.join(delivery::REPORT_TEXT)).unwrap().contains("03 Chapter Two.mp3"));
    assert!(third.folder.join(delivery::REPORT_JSON).exists());
    assert!(third.manifest.warnings.is_empty(), "{:?}", third.manifest.warnings);
    for f in &third.manifest.files {
        let old = std::fs::read(second.folder.join(&f.file)).unwrap();
        let new = std::fs::read(third.folder.join(&f.file)).unwrap();
        if f.section == "s-3" {
            assert!(f.copied_from.is_none());
            assert_ne!(old, new, "Chapter Two was made again");
        } else {
            assert!(f.copied_from.is_some(), "{}", f.file);
            assert_eq!(old, new, "{} is unchanged", f.file);
        }
    }
}

#[test]
fn an_interrupted_run_keeps_what_it_finished_and_a_failing_one_is_not_promoted() {
    let root = dir("interrupted");
    let mut p = book(&root);
    let acx = Profile::acx();
    let lame = lame();
    let set = Mp3Settings::default();

    // Cancelled once two files are finished. Several files are encoded at once, so which two finish first is not
    // fixed: whatever was finished is kept in staging with its record, and nothing is promoted.
    let err = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| {
        let record = root.join(STAGING).join("done.json");
        std::fs::read_to_string(record).map(|t| t.matches(".mp3").count()).unwrap_or(0) < 2
    })
    .unwrap_err();
    assert!(err.contains("cancelled"), "{err}");
    assert_eq!(deliveries(&root), 0);
    let staged = root.join(STAGING);
    let record: Vec<(String, String, String)> = serde_json::from_str(&std::fs::read_to_string(staged.join("done.json")).unwrap()).unwrap();
    assert!(record.len() >= 2, "{record:?}");
    let kept: Vec<(String, Vec<u8>, std::time::SystemTime)> =
        record.iter().map(|(n, _, _)| (n.clone(), std::fs::read(staged.join(n)).unwrap(), std::fs::metadata(staged.join(n)).unwrap().modified().unwrap())).collect();
    // Nothing is left half made beside them.
    let mp3s = std::fs::read_dir(&staged).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".mp3")).count();
    assert_eq!(mp3s, kept.len(), "only finished files are left in staging");

    // The retry keeps the finished files as they were and makes the rest.
    let out = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    assert!(out.promoted);
    for (name, bytes, when) in &kept {
        assert_eq!(&std::fs::read(out.folder.join(name)).unwrap(), bytes, "{name}");
        assert_eq!(&std::fs::metadata(out.folder.join(name)).unwrap().modified().unwrap(), when, "{name} was not made again");
    }

    // A chapter turned down too far fails the loudness check on its MP3: the package stays in staging, unpromoted,
    // with the failure placed in its file.
    p.apply(Op::SetTrim { section: "s-2".into(), trim_db: -10.0 }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-2").unwrap();
    let bad = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    assert!(!bad.promoted);
    assert_eq!(bad.folder, root.join(STAGING));
    assert!(bad.folder.join(delivery::MANIFEST).exists());
    assert_eq!(deliveries(&root), 1);
    let fail = bad.validation.issues.iter().find(|i| i.status == Status::Fail).expect("a failure");
    assert_eq!(fail.file.as_deref(), Some("02 Chapter One.mp3"));
    assert_eq!(fail.section.as_deref(), Some("s-2"));
    assert!(!bad.manifest.complete);

    // The asset list's own problems stop a run before anything is encoded.
    p.apply(Op::SetRole { section: "s-4".into(), role: SectionRole::BackMatter }).unwrap();
    p.save().unwrap();
    assert!(delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap_err().contains("no closing credits"));
}

#[test]
fn files_encoded_at_once_are_the_same_as_files_encoded_alone() {
    // Several MP3s are made at once (each its own LAME session); each must come out byte for byte as it does alone.
    let root = dir("parallel");
    let p = book(&root);
    let (acx, lame, set) = (Profile::acx(), lame(), Mp3Settings::default());
    let out = delivery::deliver(&p, &acx, &lame, &set, |_, _, _| true).unwrap();
    assert!(out.promoted);
    assert!(out.manifest.files.len() >= 3);
    let alone = root.join("alone");
    std::fs::create_dir_all(&alone).unwrap();
    for f in &out.manifest.files {
        let one = alone.join(&f.file);
        narrate_core::encode::encode_wav(&lame, &set, &root.join(&f.master_file), f.from, f.to, &one, |_, _| true).unwrap();
        assert_eq!(std::fs::read(&one).unwrap(), std::fs::read(out.folder.join(&f.file)).unwrap(), "{}", f.file);
    }
}