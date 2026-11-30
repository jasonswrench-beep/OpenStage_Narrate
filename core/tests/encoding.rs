//! Phase 07 in the engine: encoding MP3s through LAME loaded at run time (7.06). The audio is generated; nobody is
//! recorded. These tests need `libmp3lame.dll`: build it with `tools/build-lame-dll.ps1` (it goes to target\lame\),
//! or name another with NARRATE_LAME.

use narrate_core::encode::{self, Lame, Mp3Settings};
use narrate_core::measure;
use narrate_core::mp3;
use narrate_core::profile::Profile;
use narrate_core::project::assets;
use narrate_core::project::export;
use narrate_core::project::masters;
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/encoding").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn lame() -> Lame {
    let path = std::env::var_os("NARRATE_LAME").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/lame").join(Lame::FILE));
    Lame::load(&path).unwrap_or_else(|e| panic!("{e}. Build it with: powershell -ExecutionPolicy Bypass -File tools\\build-lame-dll.ps1"))
}

/// A 1 kHz tone at -20 dB RMS, with quiet stretches: easy to measure after encoding.
fn tone(rate: u32, secs: f64) -> Vec<f32> {
    (0..(secs * rate as f64) as usize)
        .map(|i| {
            let t = i as f64 / rate as f64;
            if t % 3.0 < 2.5 { (0.1 * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32 } else { 0.0 }
        })
        .collect()
}

#[test]
fn a_missing_encoder_is_said_in_words() {
    let e = Lame::load(Path::new("C:/nowhere/libmp3lame.dll")).err().unwrap();
    assert!(e.contains("is not installed"), "{e}");
}

#[test]
fn a_48_khz_master_becomes_a_192_kbps_cbr_mono_mp3_at_44_1_khz() {
    let d = dir("one");
    let lame = lame();
    assert!(lame.version().starts_with("3.100"), "{}", lame.version());
    let src = tone(48000, 12.0);
    let master = d.join("master.wav");
    wav::write_all(&master, WavFormat::pcm(48000, 1, 24), &src).unwrap();
    let out = d.join("01 Chapter One.mp3");
    // Two seconds in to ten seconds in: a stretch of the master, as a split part would be.
    let mut calls = 0;
    let e = encode::encode_wav(&lame, &Mp3Settings::default(), &master, 2 * 48000, 10 * 48000, &out, |done, total| {
        calls += 1;
        assert!(done <= total);
        true
    })
    .unwrap();
    assert!(e.problems.is_empty(), "{:?}", e.problems);
    assert!(calls >= 8, "progress after every second ({calls})");
    assert_eq!(e.source_seconds, 8.0);
    assert!((e.seconds - 8.0).abs() < 0.1);

    // Decoded, the level is the source's (ACX's checks are made on this, never on the WAV).
    let dec = mp3::decode(&out).unwrap();
    assert_eq!((dec.sample_rate, dec.channels), (44100, 1));
    let mid = &dec.samples[44100..2 * 44100];
    assert!((measure::rms_db(mid) + 20.0).abs() < 0.3, "{}", measure::rms_db(mid));

    // The same settings make the same file again.
    let again = d.join("again.mp3");
    encode::encode_wav(&lame, &Mp3Settings::default(), &master, 2 * 48000, 10 * 48000, &again, |_, _| true).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&again).unwrap());

    // Never over an existing file; a cancelled job leaves nothing behind.
    assert!(encode::encode_wav(&lame, &Mp3Settings::default(), &master, 0, 48000, &out, |_, _| true).unwrap_err().contains("could not create"));
    let cancelled = d.join("cancelled.mp3");
    let err = encode::encode_wav(&lame, &Mp3Settings::default(), &master, 0, 10 * 48000, &cancelled, |done, _| done < 2 * 48000).unwrap_err();
    assert_eq!(err, "cancelled");
    assert!(!cancelled.exists());
}

fn device(rate: u32) -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

#[test]
fn the_package_is_encoded_in_listening_order_from_current_masters_only() {
    let d = dir("package");
    let root = d.join("book");
    let mut p = Project::create(&root, "Book").unwrap();
    p.commit_direct(|m| {
        for (role, h) in [(SectionRole::OpeningCredits, "Opening Credits"), (SectionRole::Chapter, "Chapter One"), (SectionRole::ClosingCredits, "Closing Credits"), (SectionRole::RetailSample, "Retail Sample")] {
            let id = m.new_id("s");
            m.sections.push(Section { id, role, spoken_heading: h.into(), retail_title: h.into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
    for (id, secs) in ids.iter().zip([4.0, 9.0, 3.0, 5.0]) {
        let s = tone(48000, secs);
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(id), device: device(48000), sample_rate: 48000, bits: 24 }).unwrap();
        wav::write_all(&path, WavFormat::pcm(48000, 1, 24), &s).unwrap();
        takes::finish(&mut p, &take, &Finished { frames: s.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
        p.apply(Op::CreateTimeline { section: id.clone(), takes: vec![take] }).unwrap();
        p.save().unwrap();
        masters::render(&mut p, id).unwrap();
    }
    // Chapter One is split in two.
    p.apply(Op::SetSplit { section: "s-2".into(), points: vec![SplitPoint { at: 5 * 48000, heading: "Chapter One, continued".into() }] }).unwrap();
    p.save().unwrap();
    let list = assets::build(&p.manifest, &Profile::acx()).unwrap();
    let jobs = export::jobs(&p, &list).unwrap();
    let names: Vec<&str> = jobs.iter().map(|j| j.file_name.as_str()).collect();
    assert_eq!(names, ["01 Opening Credits.mp3", "02 Chapter One part 1.mp3", "02 Chapter One part 2.mp3", "03 Closing Credits.mp3", "04 Retail Sample.mp3"]);

    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut last = 0;
    let done = export::encode_all(&p, &jobs, &lame(), &Mp3Settings::default(), &out, |_, d, _| {
        assert!(d >= last, "progress only goes forward");
        last = d;
        true
    })
    .unwrap();
    assert_eq!(done.len(), 5);
    for (e, want) in done.iter().zip([4.0, 5.0, 4.0, 3.0, 5.0]) {
        assert!(e.problems.is_empty(), "{}: {:?}", e.file.display(), e.problems);
        assert_eq!(e.source_seconds, want, "{}", e.file.display());
    }

    // After an edit, Chapter One's master is not current, and nothing is encoded until it is mastered again.
    p.apply(Op::Edit { section: "s-2".into(), edit: Edit::Gain { from: 0, to: 48000, gain_db: -1.0 } }).unwrap();
    let list = assets::build(&p.manifest, &Profile::acx()).unwrap();
    assert!(export::jobs(&p, &list).unwrap_err().contains("Chapter One"));
}
