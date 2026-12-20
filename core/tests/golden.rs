//! The golden fixtures (checklist 1.10, and the Phase 01 gate): files built to sit just below, exactly at and just
//! above every ACX limit, malformed files, quiet speech, abrupt cuts, mixed channels and duplicate chapters, run
//! through the checker with no window. Every expectation is worked out from how the file was built.
//!
//! 32-bit float WAVs are used so levels are exact; the MP3 cases (bit rate, CBR/VBR, 48 kHz MP3) are in
//! prototype/tests/golden_mp3.rs, because making MP3s needs the encoder, which the engine does not carry.

use narrate_core::analysis::Region;
use narrate_core::check::{self, CheckOptions, FileOverride, Manifest, ManifestEntry, Role};
use narrate_core::fixtures::{Fixture, Segment};
use narrate_core::profile::{CheckKind, Comparator, Profile};
use narrate_core::report::{Finding, Purpose, Report, Status, Verdict};
use narrate_core::wav::{self, SampleKind, WavFormat};
use std::path::{Path, PathBuf};

const ROOM_DB: f64 = -65.0;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/golden").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn float(rate: u32, channels: u16) -> WavFormat {
    WavFormat { sample_rate: rate, channels, bits_per_sample: 32, kind: SampleKind::Float }
}

fn write(dir: &Path, name: &str, format: WavFormat, segments: Vec<Segment>) -> PathBuf {
    let p = dir.join(name);
    let f = Fixture { name: "golden", purpose: "", format, segments, large: false };
    f.write(&p).unwrap();
    p
}

fn room(seconds: f64) -> Segment {
    Segment::Noise { seconds, rms_db: ROOM_DB, seed: (seconds * 1000.0) as u64 + 3 }
}
fn tone(seconds: f64, rms_db: f64) -> Segment {
    Segment::Sine { seconds, hz: 1000.0, rms_db }
}

/// A chapter shape: room tone, reading (a 1 kHz tone), room tone.
fn chapter(head: f64, reading: f64, tail: f64, reading_db: f64) -> Vec<Segment> {
    vec![room(head), tone(reading, reading_db), room(tail)]
}

/// The reading level that makes a whole chapter measure exactly `target_db` RMS.
fn reading_db_for(target_db: f64, head: f64, reading: f64, tail: f64) -> f64 {
    let ms = |db: f64| 10f64.powf(db / 10.0);
    let total = head + reading + tail;
    10.0 * ((ms(target_db) * total - ms(ROOM_DB) * (head + tail)) / reading).log10()
}

fn run(paths: &[PathBuf], opts: &CheckOptions) -> Report {
    check::check(paths, &Profile::acx(), opts)
}
fn master() -> CheckOptions {
    CheckOptions { purpose: Purpose::Master, ..Default::default() }
}

fn find<'a>(r: &'a Report, file: Option<&str>, rule: &str) -> &'a Finding {
    match file {
        Some(file) => r.files.iter().find(|f| f.file == file).unwrap_or_else(|| panic!("no file {file}")).findings.iter().find(|x| x.rule_id == rule),
        None => r.book.iter().find(|x| x.rule_id == rule),
    }
    .unwrap_or_else(|| panic!("no finding {rule}"))
}

fn status(r: &Report, file: &str, rule: &str) -> Status {
    find(r, Some(file), rule).status
}

/// The promises every report must keep (checklist 1.10, 1.09).
fn assert_honest(r: &Report) {
    let profile = Profile::acx();
    for f in r.all_findings() {
        let rule = profile.rule(&f.rule_id).unwrap();
        if matches!(f.status, Status::Fail | Status::Warning | Status::ReviewRequired) {
            assert!(!f.action.is_empty(), "{} has no action", f.rule_id);
            assert!(!f.expected.is_empty(), "{} has no expected value", f.rule_id);
        }
        if f.status == Status::Fail {
            assert!(f.measured.is_some() || f.note.is_some(), "{} failed without saying what was found", f.rule_id);
            if rule.scope == narrate_core::profile::Scope::File {
                assert!(f.file.is_some(), "{} failed without naming its file", f.rule_id);
            }
        }
        if rule.check == CheckKind::Listening {
            assert!(matches!(f.status, Status::ReviewRequired | Status::NotApplicable), "a listening check showed {:?}", f.status);
        }
    }
    let any = |s: Status| r.all_findings().any(|f| f.status == s);
    match r.summary.verdict {
        Verdict::Pass => assert!(!any(Status::Fail) && !any(Status::Warning) && !any(Status::ReviewRequired)),
        Verdict::PassWithWarnings => assert!(!any(Status::Fail) && !any(Status::ReviewRequired) && any(Status::Warning)),
        Verdict::ReviewRequired => assert!(!any(Status::Fail) && any(Status::ReviewRequired)),
        Verdict::Fail => assert!(any(Status::Fail)),
    }
}

#[test]
fn rms_edges() {
    let d = dir("rms");
    let cases = [(-17.99, Status::Fail), (-18.0, Status::Pass), (-18.01, Status::Pass), (-22.99, Status::Pass), (-23.0, Status::Pass), (-23.01, Status::Fail)];
    let paths: Vec<PathBuf> = cases
        .iter()
        .map(|(target, _)| {
            let reading = reading_db_for(*target, 1.5, 6.0, 2.0);
            write(&d, &format!("rms {target}.wav"), float(44100, 1), chapter(1.5, 6.0, 2.0, reading))
        })
        .collect();
    let r = run(&paths, &master());
    for (target, want) in cases {
        let f = find(&r, Some(&format!("rms {target}.wav")), "acx.file.rms");
        assert!((f.measured_value.unwrap() - target).abs() < 1e-4, "{target}: measured {:?}", f.measured_value);
        assert_eq!(f.status, want, "RMS {target}: {:?}", f.measured);
    }
    assert_honest(&r);
}

#[test]
fn peak_edges() {
    let d = dir("peak");
    let cases = [(-2.99, Status::Fail), (-3.0, Status::Pass), (-3.01, Status::Pass)];
    let paths: Vec<PathBuf> = cases
        .iter()
        .map(|(p, _)| write(&d, &format!("peak {p}.wav"), float(44100, 1), vec![room(1.5), tone(3.0, -20.0), Segment::Impulse { peak_db: *p }, tone(3.0, -20.0), room(2.0)]))
        .collect();
    let r = run(&paths, &master());
    for (p, want) in cases {
        let f = find(&r, Some(&format!("peak {p}.wav")), "acx.file.peak");
        assert!((f.measured_value.unwrap() - p).abs() < 1e-4);
        assert_eq!(f.status, want, "peak {p}");
        // The finding says where to listen: around the impulse at 4.5 s.
        let region = f.region.unwrap();
        assert!(region.start_seconds <= 4.5 && region.end_seconds >= 4.5, "{region:?}");
    }
    assert_honest(&r);
}

/// Checklist 7b.10: a true peak over -3 dB while every sample passes is a warning, never a failure; with the samples
/// themselves over, only the sample peak's check speaks.
#[test]
fn true_peak_edges() {
    let d = dir("truepeak");
    let body = |extra: Vec<Segment>| {
        let mut v = vec![room(1.5), tone(3.0, -20.0)];
        v.extend(extra);
        v.extend([tone(3.0, -20.0), room(2.0)]);
        v
    };
    let imp = |db: f64| Segment::Impulse { peak_db: db };
    // Two equal samples side by side: the waveform between them rises about 2 dB over them.
    let cases = [
        ("pair -4.5", vec![imp(-4.5), imp(-4.5)], Status::Warning, Status::Pass),
        ("pair -6.5", vec![imp(-6.5), imp(-6.5)], Status::Pass, Status::Pass),
        ("single -3.5", vec![imp(-3.5)], Status::Pass, Status::Pass),
        ("single -2.5", vec![imp(-2.5)], Status::NotApplicable, Status::Fail),
    ];
    let paths: Vec<PathBuf> = cases.iter().map(|(n, x, ..)| write(&d, &format!("{n}.wav"), float(44100, 1), body(x.clone()))).collect();
    let r = run(&paths, &master());
    for (n, _, want_true, want_sample) in &cases {
        let t = find(&r, Some(&format!("{n}.wav")), "acx.file.true_peak");
        let s = find(&r, Some(&format!("{n}.wav")), "acx.file.peak");
        assert_eq!(t.status, *want_true, "{n}: true peak {:?} {:?}", t.measured, t.note);
        assert_eq!(s.status, *want_sample, "{n}: sample peak {:?}", s.measured);
        if t.status != Status::NotApplicable {
            let tp = t.measured_value.unwrap();
            assert!(tp >= s.measured_value.unwrap() - 1e-9, "{n}: the true peak is never under the sample peak");
            // It says where to listen: around the impulse at 4.5 s.
            let region = t.region.unwrap();
            assert!(region.start_seconds <= 4.5 && region.end_seconds >= 4.5, "{n}: {region:?}");
        }
    }
    let pair = find(&r, Some("pair -4.5.wav"), "acx.file.true_peak");
    let tp = pair.measured_value.unwrap();
    assert!(tp > -3.0 && tp < -1.5, "two samples at -4.5 dB peak at {tp} dBTP between them");
    assert_eq!(find(&r, Some("pair -4.5.wav"), "acx.file.peak").status, Status::Pass);
    assert_honest(&r);
}

#[test]
fn noise_floor_edges() {
    let d = dir("noise");
    let mut opts = master();
    // Exactly at the limit: measured over the region a person chose (the whole room-tone stretch).
    let exact = [(-59.9, Status::Fail), (-60.0, Status::Pass), (-60.1, Status::Pass)];
    // Clearly either side: found automatically.
    let auto = [(-59.0, Status::Fail), (-61.0, Status::Pass)];
    let mut paths = Vec::new();
    for (db, _) in exact.iter().chain(auto.iter()) {
        let name = format!("noise {db}.wav");
        paths.push(write(
            &d,
            &name,
            float(44100, 1),
            vec![Segment::Noise { seconds: 2.0, rms_db: *db, seed: 21 }, tone(5.0, -20.0), Segment::Noise { seconds: 2.0, rms_db: *db, seed: 22 }],
        ));
        if exact.iter().any(|e| e.0 == *db) {
            opts.overrides.insert(name, FileOverride { room_tone: Some(Region::new(0.0, 2.0)), content: None });
        }
    }
    let r = run(&paths, &opts);
    for (db, want) in exact.iter().chain(auto.iter()) {
        let f = find(&r, Some(&format!("noise {db}.wav")), "acx.file.noise_floor");
        assert_eq!(f.status, *want, "noise {db}: {:?} {:?}", f.measured, f.note);
    }
    for (db, _) in exact {
        let f = find(&r, Some(&format!("noise {db}.wav")), "acx.file.noise_floor");
        assert!((f.measured_value.unwrap() - db).abs() < 1e-4);
        assert_eq!(f.note.as_deref(), Some("room tone chosen by a person"));
    }
    assert_honest(&r);
}

#[test]
fn room_tone_spacing_edges() {
    let d = dir("spacing");
    let cases = [(0.9, Status::Warning), (1.0, Status::Pass), (5.0, Status::Pass), (5.1, Status::Fail)];
    let mut paths = Vec::new();
    for (s, _) in cases {
        paths.push(write(&d, &format!("head {s}.wav"), float(44100, 1), chapter(s, 4.0, 2.0, -20.0)));
        paths.push(write(&d, &format!("tail {s}.wav"), float(44100, 1), chapter(2.0, 4.0, s, -20.0)));
    }
    let r = run(&paths, &master());
    for (s, want) in cases {
        let h = find(&r, Some(&format!("head {s}.wav")), "acx.file.head_room_tone");
        assert_eq!(h.status, want, "head {s}: {:?} {:?}", h.measured, h.note);
        assert!((h.measured_value.unwrap() - s).abs() < 1e-9);
        assert_eq!(status(&r, &format!("head {s}.wav"), "acx.file.tail_room_tone"), Status::Pass);
        let t = find(&r, Some(&format!("tail {s}.wav")), "acx.file.tail_room_tone");
        assert_eq!(t.status, want, "tail {s}: {:?}", t.measured);
    }
    assert_honest(&r);
}

#[test]
fn quiet_speech_abrupt_cuts_and_digital_silence() {
    let d = dir("shapes");
    let quiet = write(&d, "quiet.wav", float(44100, 1), vec![Segment::Noise { seconds: 1.5, rms_db: -80.0, seed: 4 }, tone(5.0, -38.0), Segment::Noise { seconds: 2.0, rms_db: -80.0, seed: 5 }]);
    let abrupt = write(&d, "abrupt.wav", float(44100, 1), vec![tone(5.0, -20.0)]);
    let silent = write(&d, "silent ends.wav", float(44100, 1), vec![Segment::Silence { seconds: 1.5 }, tone(5.0, -20.0), room(2.0)]);
    let r = run(&[quiet, abrupt, silent], &master());

    // Quiet reading: too quiet overall, but its edges are still found with confidence.
    assert_eq!(status(&r, "quiet.wav", "acx.file.rms"), Status::Fail);
    assert_eq!(status(&r, "quiet.wav", "acx.file.head_room_tone"), Status::Pass);
    assert_eq!(status(&r, "quiet.wav", "acx.file.noise_floor"), Status::Pass);

    // Cut off at both ends: no room tone, no noise floor to measure.
    assert_eq!(status(&r, "abrupt.wav", "acx.file.head_room_tone"), Status::Warning);
    assert_eq!(status(&r, "abrupt.wav", "acx.file.tail_room_tone"), Status::Warning);
    assert_eq!(status(&r, "abrupt.wav", "acx.file.noise_floor"), Status::ReviewRequired);

    // Digital silence at the head: reported, never counted as a measured noise floor.
    assert_eq!(status(&r, "silent ends.wav", "acx.file.digital_silence"), Status::Warning);
    let nf = find(&r, Some("silent ends.wav"), "acx.file.noise_floor");
    assert_eq!(nf.status, Status::Pass);
    let region = nf.region.unwrap();
    assert!(region.start_seconds >= 6.5, "the noise floor came from the room tone, not the silence: {region:?}");
    assert_eq!(status(&r, "silent ends.wav", "acx.file.head_room_tone"), Status::Pass);
    assert_honest(&r);
}

#[test]
fn intermittent_noise_needs_listening() {
    let d = dir("intermittent");
    let p = write(&d, "knock.wav", float(44100, 1), vec![room(1.0), Segment::Sine { seconds: 0.03, hz: 2500.0, rms_db: -30.0 }, room(1.0), tone(5.0, -20.0), room(2.0)]);
    let mut opts = master();
    opts.overrides.insert("knock.wav".into(), FileOverride { room_tone: Some(Region::new(0.0, 2.03)), content: None });
    let r = run(&[p], &opts);
    let f = find(&r, Some("knock.wav"), "acx.file.noise_floor");
    assert_eq!(f.status, Status::ReviewRequired);
    assert!(f.measured.as_ref().unwrap().contains("sudden sound"));
    assert_honest(&r);
}

#[test]
fn malformed_files_are_reported_not_fatal() {
    let d = dir("malformed");
    let good = write(&d, "Chapter 01.wav", float(44100, 1), chapter(1.5, 4.0, 2.0, -20.0));
    let text = d.join("Chapter 02.mp3");
    std::fs::write(&text, "not audio at all").unwrap();
    let renamed = d.join("Chapter 03.mp3");
    std::fs::copy(&good, &renamed).unwrap();
    let empty = d.join("Chapter 04.mp3");
    std::fs::write(&empty, b"").unwrap();
    let cut = d.join("Chapter 05.wav");
    let bytes = std::fs::read(&good).unwrap();
    std::fs::write(&cut, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let odd = write(&d, "Café ch6.wav", float(44100, 1), chapter(1.5, 4.0, 2.0, -20.0));

    let r = run(&[good, text, renamed, empty, cut, odd], &CheckOptions::default());
    assert_eq!(r.files.len(), 6, "every file is in the report");
    assert_eq!(status(&r, "Chapter 01.wav", "acx.file.format"), Status::Fail, "a WAV is not a delivery file");
    assert_eq!(status(&r, "Chapter 02.mp3", "acx.file.format"), Status::Fail);
    assert_eq!(status(&r, "Chapter 02.mp3", "acx.file.rms"), Status::NotApplicable);
    assert_eq!(status(&r, "Chapter 03.mp3", "acx.file.format"), Status::Fail);
    assert!(find(&r, Some("Chapter 03.mp3"), "acx.file.name").measured.as_ref().unwrap().contains("named .mp3 but is WAV"));
    assert_eq!(status(&r, "Chapter 04.mp3", "acx.file.integrity"), Status::Fail);
    let cutf = find(&r, Some("Chapter 05.wav"), "acx.file.integrity");
    assert_eq!(cutf.status, Status::Fail);
    assert!(cutf.measured.as_ref().unwrap().contains("cut short"));
    assert_ne!(status(&r, "Chapter 05.wav", "acx.file.rms"), Status::NotApplicable, "what is there is still measured");
    assert_eq!(status(&r, "Café ch6.wav", "acx.file.name"), Status::Fail);
    // A copy under another name is a duplicate.
    assert!(find(&r, None, "acx.book.duplicates").measured.as_ref().unwrap().contains("Chapter 01.wav = Chapter 03.mp3"));
    assert_eq!(r.summary.verdict, Verdict::Fail);
    assert_honest(&r);
}

#[test]
fn mixed_channels_and_duplicate_chapters() {
    let d = dir("book");
    let a = write(&d, "Chapter 1.wav", float(44100, 1), chapter(1.5, 4.0, 2.0, -20.0));
    let b = write(&d, "Chapter 2.wav", float(44100, 2), chapter(1.5, 4.0, 2.0, -21.0));
    let c = write(&d, "Chapter 3.wav", float(44100, 1), chapter(1.5, 4.0, 2.0, -20.0));
    let r = run(&[a.clone(), b, c], &master());
    let ch = find(&r, None, "acx.book.channels");
    assert_eq!(ch.status, Status::Fail);
    assert_eq!(ch.measured.as_deref(), Some("mono: Chapter 1.wav, Chapter 3.wav; stereo: Chapter 2.wav"));
    // Chapters 1 and 3 hold the same audio (built from the same description).
    assert_eq!(find(&r, None, "acx.book.duplicates").status, Status::Fail);
    assert_honest(&r);

    // One file alone: the book rules that need several files do not apply, and nothing guesses.
    let r = run(&[a], &master());
    assert_eq!(find(&r, None, "acx.book.channels").status, Status::NotApplicable);
    assert_eq!(find(&r, None, "acx.book.order").status, Status::NotApplicable);
    assert_eq!(find(&r, None, "acx.review.headers").status, Status::ReviewRequired);
    assert_eq!(r.summary.verdict, Verdict::ReviewRequired, "a clean master still needs listening; never an unconditional pass");
    assert_honest(&r);
}

#[test]
fn package_roles_order_and_sample() {
    let d = dir("package");
    let at8k = |name: &str, seconds: f64| write(&d, name, float(8000, 1), chapter(1.5, seconds, 2.0, -20.0 - seconds / 100.0));
    let files = [
        at8k("00 Opening Credits.wav", 8.0),
        at8k("01 Prologue.wav", 10.0),
        at8k("02 Chapter One.wav", 12.0),
        at8k("03 Closing Credits.wav", 6.0),
        at8k("Sample.wav", 296.4), // 1.5 + 296.4 + 2 = 299.9 s: under five minutes
    ];
    let entry = |file: &str, role| ManifestEntry { file: file.into(), role, title: None };
    let manifest = Manifest {
        files: vec![
            entry("00 Opening Credits.wav", Role::OpeningCredits),
            entry("01 Prologue.wav", Role::Section),
            entry("02 Chapter One.wav", Role::Section),
            entry("03 Closing Credits.wav", Role::ClosingCredits),
            entry("Sample.wav", Role::RetailSample),
        ],
    };
    let opts = CheckOptions { purpose: Purpose::Master, manifest: Some(manifest.clone()), overrides: Default::default() };
    let r = run(&files, &opts);
    for rule in ["acx.book.order", "acx.book.sections", "acx.book.credits", "acx.book.sample"] {
        assert_eq!(find(&r, None, rule).status, Status::Pass, "{rule}: {:?}", find(&r, None, rule).measured);
    }
    assert_eq!(r.files[1].role.as_deref(), Some("section"));
    assert_honest(&r);

    // Listed in a different order from how the files sort, a missing chapter, and no closing credits.
    let mut wrong = manifest.clone();
    wrong.files.swap(1, 2);
    wrong.files.push(entry("04 Chapter Two.wav", Role::Section));
    wrong.files.retain(|e| e.role != Role::ClosingCredits);
    wrong.files.push(entry("03 Closing Credits.wav", Role::Section));
    let opts = CheckOptions { purpose: Purpose::Master, manifest: Some(wrong), overrides: Default::default() };
    let r = run(&files, &opts);
    assert_eq!(find(&r, None, "acx.book.order").status, Status::Fail);
    let sections = find(&r, None, "acx.book.sections");
    assert_eq!(sections.status, Status::Fail);
    assert!(sections.measured.as_ref().unwrap().contains("04 Chapter Two.wav (section) is listed but missing"));
    assert_eq!(find(&r, None, "acx.book.credits").measured.as_deref(), Some("no closing credits file"));
    assert_honest(&r);

    // A sample of 5:00.10 is too long.
    let long = write(&d, "Long sample.wav", float(8000, 1), chapter(1.5, 296.6, 2.0, -20.0));
    let mut m = manifest.clone();
    m.files[4].file = "Long sample.wav".into();
    let mut with_long = files[..4].to_vec();
    with_long.push(long);
    let r = run(&with_long, &CheckOptions { purpose: Purpose::Master, manifest: Some(m), overrides: Default::default() });
    let s = find(&r, None, "acx.book.sample");
    assert_eq!(s.status, Status::Fail, "{:?}", s.measured);
    assert_eq!(s.file.as_deref(), Some("Long sample.wav"));
    assert_honest(&r);
}

#[test]
fn duration_limit_is_exact() {
    // A 1 kHz sample rate keeps a two-hour file small (14 MB at 16-bit); the rule does not care about the rate.
    let d = dir("duration");
    let fmt = WavFormat::pcm(1000, 1, 16);
    let at = d.join("exactly 120 min.wav");
    let over = d.join("120 min and 10 ms.wav");
    let one_khz_tone = |s: f64| Segment::Sine { seconds: s, hz: 50.0, rms_db: -20.0 };
    Fixture { name: "d", purpose: "", format: fmt, segments: vec![one_khz_tone(7200.0)], large: true }.write(&at).unwrap();
    Fixture { name: "d", purpose: "", format: fmt, segments: vec![one_khz_tone(7200.01)], large: true }.write(&over).unwrap();
    let r = run(&[at, over], &master());
    assert_eq!(status(&r, "exactly 120 min.wav", "acx.file.duration"), Status::Pass);
    assert_eq!(status(&r, "120 min and 10 ms.wav", "acx.file.duration"), Status::Fail);
    assert_honest(&r);
}

#[test]
fn same_file_same_profile_same_result() {
    let d = dir("repeat");
    let p = write(&d, "Chapter 1.wav", float(44100, 1), chapter(1.2, 5.0, 2.4, -19.5));
    let q = write(&d, "Chapter 2.wav", float(44100, 1), vec![room(0.4), tone(5.0, -24.0), room(6.0)]);
    let paths = [p, q];
    let a = serde_json::to_string(&run(&paths, &CheckOptions::default())).unwrap();
    let b = serde_json::to_string(&run(&paths, &CheckOptions::default())).unwrap();
    assert_eq!(a, b);
    assert!(a.contains("\"profile_version\":\"2026.12.20\"") && a.contains("\"measurement_version\":\"narrate-measure-2\""));
}

#[test]
fn a_custom_profile_changes_the_limits_and_says_so() {
    let d = dir("custom");
    let p = write(&d, "Chapter 1.wav", float(44100, 1), chapter(1.5, 5.0, 2.0, -14.0)); // about -16.3 dB RMS overall
    let mut custom = Profile::acx().custom_copy("Louder partner");
    custom.rules.iter_mut().find(|r| r.id == "acx.file.rms").unwrap().comparator = Comparator::Between { min: -20.0, max: -14.0 };
    let r = check::check(std::slice::from_ref(&p), &custom, &master());
    assert_eq!(status(&r, "Chapter 1.wav", "acx.file.rms"), Status::Pass);
    assert!(r.profile_custom && r.profile_name.contains("custom: Louder partner"));
    let r = run(&[p], &master());
    assert_eq!(status(&r, "Chapter 1.wav", "acx.file.rms"), Status::Fail);
}

#[test]
fn folders_are_opened_in_name_order_and_skip_non_audio() {
    let d = dir("folder");
    for n in ["Chapter 10.wav", "Chapter 2.wav", "Chapter 1.wav"] {
        wav::write_all(&d.join(n), WavFormat::pcm(44100, 1, 16), &[0.1; 441]).unwrap();
    }
    std::fs::write(d.join("cover.jpg"), b"\xFF\xD8\xFF\xE0 not audio").unwrap();
    std::fs::write(d.join("notes.txt"), b"hello").unwrap();
    let paths = check::collect_paths(std::slice::from_ref(&d));
    let names: Vec<String> = paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["Chapter 1.wav", "Chapter 2.wav", "Chapter 10.wav"]);
}

#[test]
fn file_mode_judges_each_file_as_what_it_is() {
    let d = dir("by-file");
    let mono = write(&d, "Chapter 1.wav", float(44100, 1), chapter(1.5, 4.0, 2.0, -20.0));
    let stereo = write(&d, "Chapter 2.wav", float(44100, 2), chapter(1.5, 4.0, 2.0, -20.0));
    let opts = CheckOptions { purpose: Purpose::ByFile, ..Default::default() };
    let r = run(&[mono, stereo], &opts);
    // A WAV in file mode is a master: its format is not a failure.
    assert_eq!(status(&r, "Chapter 1.wav", "acx.file.format"), Status::NotApplicable);
    assert_eq!(r.files[0].checked_as, Purpose::Master);
    // Nobody said these are one book: mixed channels warn, and credits and sample are not asked about.
    assert_eq!(find(&r, None, "acx.book.channels").status, Status::Warning);
    assert_eq!(find(&r, None, "acx.review.credits").status, Status::NotApplicable);
    assert_eq!(find(&r, None, "acx.review.sample").status, Status::NotApplicable);
    assert_eq!(find(&r, None, "acx.review.quality").status, Status::ReviewRequired);
    assert_eq!(r.summary.verdict, Verdict::ReviewRequired);
    assert_honest(&r);
}
