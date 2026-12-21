//! Checklist 7.10, the full audio round trip in the engine: a take, edited (a cut with a crossfade), mastered through a
//! delivery preset at the suggested level, rendered to a WAV, encoded to MP3 with the built LAME DLL; then the MP3's
//! decoded level, joins, room tone and spacing compared with the master's, and the delivered file checked again to give
//! the same result.
//!
//! The take is generated: nobody is recorded. A real voice take is used only when NARRATE_REAL_TAKE names a mono WAV
//! (the owner's private recordings, never committed): it takes a phrase out between two pauses and checks the join
//! too. Otherwise that test says so and does nothing. Needs `libmp3lame.dll` (tools/build-lame-dll.ps1).

use narrate_core::check::{self, CheckOptions};
use narrate_core::encode::{self, Lame, Mp3Settings};
use narrate_core::mp3;
use narrate_core::profile::Profile;
use narrate_core::project::masters;
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::report::{FileReport, Purpose, Status};
use narrate_core::resample;
use narrate_core::targets::Targets;
use narrate_core::wav::{self, WavFormat, WavReader};
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/roundtrip").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn lame() -> Lame {
    let path = std::env::var_os("NARRATE_LAME").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/lame").join(Lame::FILE));
    Lame::load(&path).unwrap_or_else(|e| panic!("{e}. Build it with: powershell -ExecutionPolicy Bypass -File tools\\build-lame-dll.ps1"))
}

/// A reading at 48 kHz: a second of room tone, eight phrases with pauses, three seconds of room tone at the end.
fn reading() -> Vec<f32> {
    let rate = 48000usize;
    let mut s = 12345u32;
    let mut noise = move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.0001
    };
    let mut x: Vec<f32> = (0..rate).map(|_| noise()).collect();
    for k in 0..8 {
        for i in 0..2 * rate {
            let t = i as f32 / rate as f32;
            let f = 160.0 + 12.0 * k as f32;
            let swell = 0.55 + 0.45 * (std::f32::consts::TAU * 3.0 * t).sin();
            x.push(0.03 * swell * ((std::f32::consts::TAU * f * t).sin() + 0.5 * (std::f32::consts::TAU * 2.0 * f * t).sin() + 0.25 * (std::f32::consts::TAU * 4.0 * f * t).sin()) + noise());
        }
        let pause = if k == 7 { 3 * rate } else { 6 * rate / 10 };
        x.extend((0..pause).map(|_| noise()));
    }
    x
}

fn read_all(path: &Path) -> (u32, Vec<f32>) {
    let mut r = WavReader::open(path).unwrap();
    let rate = r.format.sample_rate;
    let mut out = Vec::new();
    while r.read_frames(rate as usize, &mut out).unwrap() > 0 {}
    (rate, out)
}

fn file_report(path: &Path, purpose: Purpose) -> FileReport {
    let opts = CheckOptions { purpose, ..Default::default() };
    check::check(&[path.to_path_buf()], &Profile::acx(), &opts).files.remove(0)
}

/// 10 ms window levels (dB).
fn levels(x: &[f32], rate: u32) -> Vec<f64> {
    x.chunks((rate / 100) as usize).map(|c| 10.0 * (c.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / c.len() as f64).max(1e-20).log10()).collect()
}

/// The encoder's delay in samples: where the decoded MP3 best lines up with the master (searched up to 4000).
fn delay(master: &[f32], decoded: &[f32]) -> usize {
    let span = &master[44100..44100 * 3];
    (0..4000)
        .max_by(|&a, &b| {
            let c = |d: usize| span.iter().zip(&decoded[44100 + d..]).map(|(x, y)| (*x as f64) * (*y as f64)).sum::<f64>();
            c(a).total_cmp(&c(b))
        })
        .unwrap()
}

/// Runs a take through the whole path and compares; returns the master's and the MP3's reports.
fn round_trip(root: &Path, take_samples: &[f32], rate: u32, cut: Option<(u64, u64)>) -> (FileReport, FileReport, PathBuf, PathBuf) {
    let mut p = Project::create(root, "Round trip").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Chapter One".into(), retail_title: "Chapter One".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let device = DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device, sample_rate: rate, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(rate, 1, 24), take_samples).unwrap();
    takes::finish(&mut p, &take, &Finished { frames: take_samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![take] }).unwrap();
    if let Some((from, to)) = cut {
        p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Delete { from, to } }).unwrap();
        let seg = p.manifest.timeline("s-1").unwrap().segments[1].id.clone();
        p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Crossfade { segment: seg, frames: (rate / 100) as u64 } }).unwrap();
    }
    let acx = Profile::acx();
    let t = Targets::from_profile(&acx).unwrap();
    p.apply(Op::SavePreset {
        preset: Preset { name: "Delivery".into(), narrator: String::new(), setup: String::new(), high_pass_hz: Some(80.0), remove_hum: false, eq: Vec::new(), noise_reduction: None, expander: None, compressor: None, de_esser: None, gain_db: 0.0, limiter: Some(Limiter { ceiling_db: t.ceiling_db, release_ms: 100.0, lookahead_ms: 5.0 }) },
    })
    .unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Delivery".into()) }).unwrap();
    p.save().unwrap();
    let plan = masters::suggest(&p, "s-1", &acx).unwrap();
    println!("plan: trim {:.2} dB, limiting {:.2} dB, attention {:?}", plan.trim_db, plan.limiting_db, plan.attention);
    p.apply(Op::SetTrim { section: "s-1".into(), trim_db: plan.trim_db }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-1").unwrap();
    let master = root.join(&p.manifest.latest_master("s-1").unwrap().file);
    let mp3 = root.join("01 Chapter One.mp3");
    let (_, total) = (rate, WavReader::open(&master).unwrap().frames());
    let e = encode::encode_wav(&lame(), &Mp3Settings::default(), &master, 0, total, &mp3, |_, _| true).unwrap();
    assert!(e.problems.is_empty(), "{:?}", e.problems);
    (file_report(&master, Purpose::Master), file_report(&mp3, Purpose::Delivery), master, mp3)
}

#[test]
fn a_take_through_editing_mastering_and_encoding_keeps_its_level_joins_room_tone_and_spacing() {
    let root = dir("generated");
    // Cut from the middle of the third phrase to the middle of the fourth: one join inside speech.
    let cut_from = 48000 + 2 * 2 * 48000 + 2 * 28800 + 48000;
    let cut = (cut_from as u64, (cut_from + 2 * 48000 + 28800) as u64);
    let (wav_r, mp3_r, master, mp3) = round_trip(&root, &reading(), 48000, Some(cut));

    // The MP3 meets the profile's machine checks.
    let fails: Vec<_> = mp3_r.findings.iter().filter(|f| f.status == Status::Fail).collect();
    assert!(fails.is_empty(), "{fails:#?}");
    // Level, peak, room tone and spacing, MP3 against master (unrounded values).
    let (a, b) = (wav_r.rms_db.unwrap(), mp3_r.rms_db.unwrap());
    println!("RMS master {a:.3} dB, MP3 {b:.3} dB; peak {:.3} / {:.3}; floor {:?} / {:?}; head {:?} / {:?}; tail {:?} / {:?}", wav_r.sample_peak_db.unwrap(), mp3_r.sample_peak_db.unwrap(), wav_r.noise_floor_db, mp3_r.noise_floor_db, wav_r.head_seconds, mp3_r.head_seconds, wav_r.tail_seconds, mp3_r.tail_seconds);
    assert!((a - b).abs() < 0.5, "level {a} against {b}");
    assert!(mp3_r.sample_peak_db.unwrap() <= -3.0);
    assert!((wav_r.noise_floor_db.unwrap() - mp3_r.noise_floor_db.unwrap()).abs() < 2.0);
    assert!((wav_r.head_seconds.unwrap() - mp3_r.head_seconds.unwrap()).abs() < 0.06);
    assert!((wav_r.tail_seconds.unwrap() - mp3_r.tail_seconds.unwrap()).abs() < 0.06);

    // The join: the decoded MP3, lined up with the master at 44.1 kHz, has the same level window by window around it.
    let (rate, m) = read_all(&master);
    let m44 = resample::resample(&m, 1, rate, 44100).unwrap();
    let dec = mp3::decode(&mp3).unwrap().samples;
    let d = delay(&m44, &dec);
    println!("encoder delay {d} samples");
    let join = (cut.0 as f64 * 44100.0 / 48000.0) as usize;
    let (lm, ld) = (levels(&m44[join - 22050..join + 22050], 44100), levels(&dec[join - 22050 + d..join + 22050 + d], 44100));
    let worst = lm.iter().zip(&ld).filter(|(x, _)| **x > -50.0).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
    assert!(worst < 1.0, "levels around the join differ by up to {worst:.2} dB");

    // Re-checking the delivered file gives the same result, value for value.
    let again = file_report(&mp3, Purpose::Delivery);
    assert_eq!(again.rms_db, mp3_r.rms_db);
    assert_eq!(again.noise_floor_db, mp3_r.noise_floor_db);
    assert_eq!(again.findings.iter().map(|f| (&f.rule_id, f.status, &f.measured)).collect::<Vec<_>>(), mp3_r.findings.iter().map(|f| (&f.rule_id, f.status, &f.measured)).collect::<Vec<_>>());
}

/// Where a real take pauses: runs of 10 ms windows within 6 dB of its quietest tenth, at least 0.3 s long, as
/// (start, end) in frames.
fn pauses(x: &[f32], rate: u32) -> Vec<(usize, usize)> {
    let w = (rate / 100) as usize;
    let lv = levels(x, rate);
    let mut sorted = lv.clone();
    sorted.sort_by(f64::total_cmp);
    let quiet = sorted[sorted.len() / 10] + 6.0;
    let mut out = Vec::new();
    let mut start = None;
    for (i, &l) in lv.iter().chain(std::iter::once(&f64::INFINITY)).enumerate() {
        match (l <= quiet, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= 30 {
                    out.push((s * w, i * w));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

#[test]
fn a_real_voice_take_when_one_is_named() {
    let Some(path) = std::env::var_os("NARRATE_REAL_TAKE").map(PathBuf::from) else {
        println!("NARRATE_REAL_TAKE is not set: no real voice was used (generated audio only)");
        return;
    };
    let (rate, samples) = read_all(&path);
    // The edit a narrator makes most: a phrase taken out, cut from the middle of one pause to the middle of a later
    // one. The first pause after a third of the take, the second the first at least 8 s after it.
    let ps = pauses(&samples, rate);
    let mid = |p: &(usize, usize)| (p.0 + p.1) / 2;
    let first = ps.iter().find(|p| mid(p) >= samples.len() / 3).expect("a pause after a third of the take");
    let second = ps.iter().find(|p| mid(p) >= mid(first) + 8 * rate as usize).expect("a pause 8 s later");
    let cut = (mid(first) as u64, mid(second) as u64);
    println!("cut {:.2} s to {:.2} s ({:.2} s taken out; pauses {:.2} s and {:.2} s long)", cut.0 as f64 / rate as f64, cut.1 as f64 / rate as f64, (cut.1 - cut.0) as f64 / rate as f64, (first.1 - first.0) as f64 / rate as f64, (second.1 - second.0) as f64 / rate as f64);
    // A folder per take, so several can run at once.
    let root = dir(&format!("real-{}", path.file_stem().unwrap().to_string_lossy()));
    let (wav_r, mp3_r, master, mp3) = round_trip(&root, &samples, rate, Some(cut));
    println!("master: RMS {:?} peak {:?} floor {:?} head {:?} tail {:?}", wav_r.rms_db, wav_r.sample_peak_db, wav_r.noise_floor_db, wav_r.head_seconds, wav_r.tail_seconds);
    println!("MP3:    RMS {:?} peak {:?} floor {:?} head {:?} tail {:?}", mp3_r.rms_db, mp3_r.sample_peak_db, mp3_r.noise_floor_db, mp3_r.head_seconds, mp3_r.tail_seconds);
    for f in mp3_r.findings.iter().filter(|f| f.status != Status::Pass) {
        println!("{:?} {}: {:?}", f.status, f.rule_id, f.measured);
    }
    assert!((wav_r.rms_db.unwrap() - mp3_r.rms_db.unwrap()).abs() < 0.5);
    assert!(mp3_r.sample_peak_db.unwrap() <= -3.0);

    // The join, a second either side: the decoded MP3 lined up with the master at 44.1 kHz, window by window. The
    // levels at the join are printed beside the room's: a short pause carries breath and word endings, so they are
    // not compared.
    let (mrate, m) = read_all(&master);
    let m44 = resample::resample(&m, 1, mrate, 44100).unwrap();
    let dec = mp3::decode(&mp3).unwrap().samples;
    let d = delay(&m44, &dec);
    let join = (cut.0 as f64 * 44100.0 / rate as f64) as usize;
    let (lm, ld) = (levels(&m44[join - 44100..join + 44100], 44100), levels(&dec[join - 44100 + d..join + 44100 + d], 44100));
    let speech: Vec<_> = lm.iter().zip(&ld).filter(|(x, _)| **x > -50.0).collect();
    let worst = speech.iter().map(|(x, y)| (*x - *y).abs()).fold(0.0, f64::max);
    let at = &lm[95..105];
    let around = lm[..90].iter().chain(&lm[110..]).copied().fold(f64::INFINITY, f64::min);
    println!("encoder delay {d} samples; {} windows of speech within a second of the join, MP3 against master up to {worst:.2} dB; at the join {:.1} to {:.1} dB, the quietest window around it {around:.1} dB", speech.len(), at.iter().copied().fold(f64::INFINITY, f64::min), at.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    assert!(worst < 1.0, "levels around the join differ by up to {worst:.2} dB");

    // No click: in the master, no jump between neighbouring samples within 25 ms of the join is larger than the
    // speech within a second of it makes 999 times in 1000.
    let j = (cut.0 as f64 * mrate as f64 / rate as f64) as usize;
    let steps = |a: usize, b: usize| m[a..b].windows(2).map(|w| (w[1] - w[0]).abs()).collect::<Vec<f32>>();
    let at_join = steps(j - mrate as usize / 40, j + mrate as usize / 40).into_iter().fold(0.0, f32::max);
    let mut all = steps(j - mrate as usize, j + mrate as usize);
    all.sort_by(f32::total_cmp);
    let usual = all[all.len() * 999 / 1000];
    println!("largest step within 25 ms of the join {at_join:.5}; the speech around it {usual:.5} (999 in 1000)");
    assert!(at_join <= usual, "a step of {at_join} at the join, against {usual} in the speech around it");
}
