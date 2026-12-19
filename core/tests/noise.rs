//! Checklist 7b.01 in the engine: steady room noise reduced in mastering, learned from the approved room tone. The
//! audio is generated (a voice-like tone in white noise); nobody is recorded.

use narrate_core::analysis::analyse;
use narrate_core::project::masters::{self, MasterState};
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::profile::Profile;
use narrate_core::roomtone::{self, NoiseFloor};
use narrate_core::wav::{self, WavFormat, WavReader};
use std::path::{Path, PathBuf};

const RATE: u32 = 44100;
/// White noise of this amplitude is about −55 dB RMS: ACX's −60 dB limit fails once the reading is raised.
const NOISE: f32 = 0.0031;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/noise").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

fn noise(seed: u32) -> impl FnMut() -> f32 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * NOISE
    }
}

/// A second of room, then phrases of a voice-like tone (140 Hz and its harmonics, in syllables) with pauses.
fn noisy_reading() -> Vec<f32> {
    let mut n = noise(11);
    let r = RATE as usize;
    let mut x: Vec<f32> = (0..r).map(|_| n()).collect();
    for _ in 0..8 {
        for k in 0..2 * r {
            let t = k as f64 / RATE as f64;
            let syllable = (std::f64::consts::PI * 4.0 * t).sin().abs();
            let voice: f64 = (1..=20).map(|h| (2.0 * std::f64::consts::PI * 140.0 * h as f64 * t).sin() / h as f64).sum();
            x.push((0.035 * syllable * voice) as f32 + n());
        }
        for _ in 0..r {
            x.push(n());
        }
    }
    x
}

fn take(p: &mut Project, kind: TakeKind, samples: &[f32]) -> String {
    let section = (kind == TakeKind::Reading).then_some("s-1");
    let (id, path) = takes::begin(p, NewTake { kind, section, device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), samples).unwrap();
    takes::finish(p, &id, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

fn approve(p: &mut Project, id: &str) {
    p.apply(Op::SetRoomTone { take: id.into(), setup: RoomToneSetup { microphone: "Test".into(), gain: String::new(), position: String::new(), approved: true } }).unwrap();
}

fn book(root: &Path) -> (Project, String) {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Chapter One".into(), retail_title: "Chapter One".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let reading = take(&mut p, TakeKind::Reading, &noisy_reading());
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![reading.clone()] }).unwrap();
    p.save().unwrap();
    (p, reading)
}

fn preset(reduction: Option<f64>) -> Preset {
    Preset {
        name: "Home".into(),
        narrator: "Test narrator".into(),
        setup: "Test signal".into(),
        high_pass_hz: Some(80.0), remove_hum: false, eq: Vec::new(),
        noise_reduction: reduction.map(|reduction_db| NoiseReduction { reduction_db }),
        expander: reduction.map(|_| Expander { above_room_tone_db: 6.0, ratio: 2.0, range_db: 6.0, release_ms: 150.0 }),
        compressor: None,
        de_esser: None,
        gain_db: 0.0,
        limiter: Some(Limiter { ceiling_db: -4.0, release_ms: 100.0, lookahead_ms: 5.0 }),
    }
}

fn use_preset(p: &mut Project, pr: Preset) {
    p.apply(Op::SavePreset { preset: pr }).unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Home".into()) }).unwrap();
}

fn read_all(path: &Path) -> Vec<f32> {
    let mut r = WavReader::open(path).unwrap();
    let mut out = Vec::new();
    while r.read_frames(RATE as usize, &mut out).unwrap() > 0 {}
    out
}

#[test]
fn a_noisy_room_passes_the_noise_floor_after_reduction_learned_from_its_room_tone() {
    let root = dir("noisy");
    let (mut p, reading) = book(&root);
    let profile = Profile::acx();
    let take_bytes = std::fs::read(root.join(&p.manifest.take(&reading).unwrap().file)).unwrap();

    // Without noise reduction the level cannot be raised without the room tone going over −60 dB.
    use_preset(&mut p, preset(None));
    let plain = masters::suggest(&p, "s-1", &profile).unwrap();
    assert!(plain.attention.iter().any(|w| w.contains("reduce the noise")), "{:?}", plain.attention);
    assert_eq!(plain.floor_before_db, None, "nothing to compare without the stage");

    // With it but no approved room tone, it cannot run, and says so.
    use_preset(&mut p, preset(Some(18.0)));
    let rt = take(&mut p, TakeKind::RoomTone, &(0..5 * RATE).map({
        let mut n = noise(23);
        move |_| n()
    }).collect::<Vec<f32>>());
    let waiting = masters::suggest(&p, "s-1", &profile).unwrap();
    assert!(waiting.attention.iter().any(|w| w.contains("approved room tone")), "{:?}", waiting.attention);
    assert_eq!(waiting.room_tone, None);

    // Approved, the noise is learned from it: the room tone before and after, and no change to the voice to speak of.
    approve(&mut p, &rt);
    let plan = masters::suggest(&p, "s-1", &profile).unwrap();
    assert_eq!(plan.room_tone.as_deref(), Some(rt.as_str()));
    let before = plan.floor_before_db.unwrap();
    assert!((before + 55.0).abs() < 2.0, "room tone as recorded {before}");
    let after = plan.expected_floor_db.unwrap();
    assert!(after < -62.0, "room tone after reduction and trim {after}");
    let voice = plan.voice_change_db.unwrap();
    assert!(voice > -narrate_core::targets::AUDIBLE_VOICE_CHANGE_DB, "voice changed by {voice} dB");
    assert!(plan.attention.is_empty(), "{:?}", plan.attention);

    // Mastered with the suggested trim: the file itself meets the level and the noise floor.
    p.apply(Op::SetTrim { section: "s-1".into(), trim_db: plan.trim_db }).unwrap();
    masters::render(&mut p, "s-1").unwrap();
    let m = p.manifest.latest_master("s-1").unwrap().clone();
    assert_eq!(m.room_tone.as_deref(), Some(rt.as_str()));
    let got = read_all(&root.join(&m.file));
    assert_eq!(got.len() as u64, p.manifest.take(&reading).unwrap().frames, "the stage's delay is made up");
    let a = analyse(&got, RATE, 1);
    let floor = match roomtone::find(&a).noise_floor {
        NoiseFloor::Measured { rms_db, .. } => rms_db,
        other => panic!("room tone not measured: {other:?}"),
    };
    assert!(floor < -60.0, "master's room tone {floor}");
    assert!((-23.0..=-18.0).contains(&a.rms_db), "master's level {}", a.rms_db);
    assert!(a.sample_peak_db <= -4.0 + 1e-3);
    assert!(m.voice_change_db.unwrap() > -1.0);
    println!("7b.01: room tone {before:.1} dB as recorded, {after:.1} dB expected after; voice {voice:.2} dB; master: room tone {floor:.1} dB, level {:.1} dB RMS, peak {:.1} dBFS, trim {:.1} dB", a.rms_db, a.sample_peak_db, plan.trim_db);
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Current(_)));

    // No take was changed; a newer approved room tone makes the master stale, and both survive reopening.
    assert_eq!(std::fs::read(root.join(&p.manifest.take(&reading).unwrap().file)).unwrap(), take_bytes);
    let rt2 = take(&mut p, TakeKind::RoomTone, &(0..3 * RATE).map({
        let mut n = noise(31);
        move |_| n()
    }).collect::<Vec<f32>>());
    approve(&mut p, &rt2);
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(_)));
    p.save().unwrap();
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(p.manifest.latest_master("s-1").unwrap().room_tone.as_deref(), Some(rt.as_str()));
    assert!(matches!(masters::state(&p.manifest, "s-1"), MasterState::Stale(_)));
}
