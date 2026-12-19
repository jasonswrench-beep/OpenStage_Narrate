//! Checklist 7b.07 in the engine: mains hum found in the approved room tone and removed in mastering at those
//! frequencies only; nothing done when there is none. The audio is generated (a voice-like tone, room noise and a
//! buzz); nobody is recorded.

use narrate_core::project::masters;
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{Op, Project};
use narrate_core::profile::Profile;
use narrate_core::record::Finished;
use narrate_core::wav::{self, WavFormat, WavReader};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;
/// Room noise of about −70 dB RMS.
const NOISE: f64 = 0.00055;
/// A ground-loop buzz at 60 Hz mains: (harmonic, rms). From −50 dBFS down.
const BUZZ: [(usize, f64); 6] = [(1, 0.003), (2, 0.0008), (3, 0.0016), (4, 0.0004), (5, 0.0009), (7, 0.0005)];
const MAINS: f64 = 60.0;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/hum").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

fn noise(seed: u32) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0) * NOISE * 3f64.sqrt()
    }
}

fn buzz(i: usize) -> f64 {
    let t = i as f64 / RATE as f64;
    BUZZ.iter().map(|&(h, rms)| rms * std::f64::consts::SQRT_2 * (2.0 * std::f64::consts::PI * h as f64 * MAINS * t + h as f64).sin()).sum()
}

/// A second of room, then phrases of a voice-like tone (140 Hz and its harmonics, in syllables) with pauses of a
/// second; the buzz under all of it when `hum`.
fn reading(hum: bool) -> Vec<f32> {
    let mut n = noise(11);
    let r = RATE as usize;
    let mut x: Vec<f64> = (0..r).map(|_| n()).collect();
    for _ in 0..4 {
        for k in 0..2 * r {
            let t = k as f64 / RATE as f64;
            let syllable = (std::f64::consts::PI * 4.0 * t).sin().abs();
            let voice: f64 = (1..=20).map(|h| (2.0 * std::f64::consts::PI * 140.0 * h as f64 * t).sin() / h as f64).sum();
            x.push(0.05 * syllable * voice + n());
        }
        for _ in 0..r {
            x.push(n());
        }
    }
    x.iter().enumerate().map(|(i, v)| (v + if hum { buzz(i) } else { 0.0 }) as f32).collect()
}

fn room_tone(hum: bool) -> Vec<f32> {
    let mut n = noise(23);
    (0..5 * RATE as usize).map(|i| (n() + if hum { buzz(i + 12345) } else { 0.0 }) as f32).collect()
}

fn take(p: &mut Project, kind: TakeKind, samples: &[f32]) -> String {
    let section = (kind == TakeKind::Reading).then_some("s-1");
    let (id, path) = takes::begin(p, NewTake { kind, section, device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), samples).unwrap();
    takes::finish(p, &id, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

fn book(root: &Path, hum: bool) -> Project {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Chapter One".into(), retail_title: "Chapter One".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let reading = take(&mut p, TakeKind::Reading, &reading(hum));
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![reading] }).unwrap();
    p.save().unwrap();
    p
}

fn add_room_tone(p: &mut Project, hum: bool) {
    let rt = take(p, TakeKind::RoomTone, &room_tone(hum));
    p.apply(Op::SetRoomTone { take: rt, setup: RoomToneSetup { microphone: "Test".into(), gain: String::new(), position: String::new(), approved: true } }).unwrap();
}

fn preset(remove_hum: bool) -> Preset {
    Preset {
        name: "Home".into(),
        narrator: "Test narrator".into(),
        setup: "Test signal".into(),
        high_pass_hz: Some(80.0),
        remove_hum,
        eq: Vec::new(),
        noise_reduction: None,
        expander: None,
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

/// The level (dB, rms) of the tone at `hz` in `x`, measured over a Hann window: well above the noise in so narrow a
/// band, a line's level is read exactly.
fn line_db(x: &[f32], hz: f64) -> f64 {
    let n = x.len();
    let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
    for (k, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos();
        let a = 2.0 * std::f64::consts::PI * hz * k as f64 / RATE as f64;
        re += w * v as f64 * a.cos();
        im += w * v as f64 * a.sin();
        wsum += w;
    }
    20.0 * ((re * re + im * im).sqrt() / wsum * std::f64::consts::SQRT_2).max(1e-12).log10()
}

fn rms_db(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).max(1e-20).log10()
}

fn master(p: &mut Project) -> Master {
    masters::render(p, "s-1").unwrap();
    p.manifest.masters.last().unwrap().clone()
}

#[test]
fn hum_found_in_the_room_tone_is_removed_at_its_frequencies_only() {
    let root = dir("hummy");
    let mut p = book(&root, true);
    let profile = Profile::acx();

    // Without an approved room tone the hum removal cannot run, and says so.
    use_preset(&mut p, preset(true));
    let waiting = masters::suggest(&p, "s-1", &profile).unwrap();
    assert!(waiting.attention.iter().any(|w| w.contains("the preset's hum removal needs an approved room tone") && w.contains("it does not run")), "{:?}", waiting.attention);
    assert!(waiting.hum_removed_hz.is_empty() && !waiting.hum_looked_for);

    // With one, the buzz is found in it: the suggestion and the master name the frequencies, 60 Hz and its
    // harmonics 2, 3, 4, 5 and 7, and no others.
    add_room_tone(&mut p, true);
    let plan = masters::suggest(&p, "s-1", &profile).unwrap();
    let expect: Vec<f64> = BUZZ.iter().map(|&(h, _)| h as f64 * MAINS).collect();
    let near = |got: &[f64]| got.len() == expect.len() && got.iter().zip(&expect).all(|(g, e)| (g - e).abs() < 0.05 * e / MAINS);
    assert!(near(&plan.hum_removed_hz), "{:?}", plan.hum_removed_hz);
    let with = master(&mut p);
    assert!(near(&with.hum_removed_hz), "{:?}", with.hum_removed_hz);
    assert!(with.room_tone.is_some());

    // The same chapter mastered without hum removal, to compare.
    use_preset(&mut p, preset(false));
    let without = master(&mut p);
    assert!(without.hum_removed_hz.is_empty() && without.room_tone.is_none());
    let (a, b) = (read_all(&root.join(&with.file)), read_all(&root.join(&without.file)));
    assert_eq!(a.len(), b.len());

    // In the pauses, each line of the buzz is more than 25 dB lower than without (the high-pass has already lowered
    // 60 Hz itself, by less): the first second after its first quarter (as the notches settle), and the last
    // pause from 0.4 s after the reading stops. The voice's third harmonic (420 Hz) falls on the 7th harmonic's
    // notch, which rings on for a moment after the voice stops: measured just below.
    let r = RATE as usize;
    for (from, to) in [(r / 4, r), (a.len() - 6 * r / 10, a.len())] {
        for &(h, _) in &BUZZ {
            let hz = h as f64 * MAINS;
            let cut = line_db(&b[from..to], hz) - line_db(&a[from..to], hz);
            assert!(cut > 25.0, "harmonic {h} at {hz} Hz only {cut:.1} dB lower");
        }
    }
    // That ringing: the worst case, a voice held at one pitch with a harmonic on a notch for the whole phrase. It
    // stands over the hum it replaced for at most the first 0.2 s, and is below it after.
    let ring = |from: usize, to: usize| (line_db(&a[a.len() - r + from..a.len() - r + to], 420.0), line_db(&b[a.len() - r + from..a.len() - r + to], 420.0));
    let (first, second, after) = (ring(0, r / 10), ring(r / 10, r / 5), ring(r / 5, 2 * r / 5));
    eprintln!("ringing at 420 Hz after the reading stops, with and without: 0 to 0.1 s {first:.1?}, 0.1 to 0.2 s {second:.1?}, 0.2 to 0.4 s {after:.1?}");
    assert!(after.0 < after.1, "{after:?}");
    // The reading loses only that harmonic: at most 0.5 dB, phrase by phrase (a steady 140 Hz voice whose third
    // harmonic, at a third of the fundamental's level, sits on the 420 Hz notch throughout: the most a notch can
    // take from a voice; a voice that moves in pitch passes through a 4 Hz notch in moments).
    for k in 0..4 {
        let at = r + k * 3 * r;
        let change = rms_db(&a[at..at + 2 * r]) - rms_db(&b[at..at + 2 * r]);
        eprintln!("phrase {k}: {change:.2} dB");
        assert!(change.abs() < 0.5, "phrase {k} changed by {change:.2} dB");
    }
}

#[test]
fn with_no_hum_in_the_room_tone_nothing_is_done() {
    let root = dir("clean");
    let mut p = book(&root, false);
    add_room_tone(&mut p, false);
    use_preset(&mut p, preset(true));
    let profile = Profile::acx();
    let plan = masters::suggest(&p, "s-1", &profile).unwrap();
    assert!(plan.hum_removed_hz.is_empty() && plan.hum_looked_for && plan.room_tone.is_some() && plan.attention.iter().all(|w| !w.contains("hum")), "{plan:?}");
    let with = master(&mut p);
    assert!(with.hum_removed_hz.is_empty() && with.room_tone.is_some());
    use_preset(&mut p, preset(false));
    let without = master(&mut p);
    // Not a sample differs: the hum removal did nothing at all.
    assert_eq!(with.sha256, without.sha256);
    assert_eq!(read_all(&root.join(&with.file)), read_all(&root.join(&without.file)));
}
