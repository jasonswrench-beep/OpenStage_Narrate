//! Checklist 7b.11, first half: every repair tried on generated audio with a known defect, and its result compared
//! with the clean original it was made from. Each defect is added to a copy of a clean reading, the copy is repaired
//! the way a narrator would repair it, and the repaired audio is measured against the clean reading:
//!
//! - **Mouth clicks** (7b.04, rebuilt), **a plosive** (7b.05, softened) and **a loud breath** (7b.06, lowered), each
//!   found by its finder, sent by the scan (7b.09) and repaired by its own repair. Outside what each repair touched
//!   the audio is the same, sample for sample; inside, the defect is gone, or lowered by the set amount.
//! - **Steady room noise** (7b.01) and **mains hum** (7b.07), removed in mastering, learned from the approved room
//!   tone. The master is compared with the clean reading mastered the same way without the stage.
//!
//! The limits in `expected` are working values, set from what this generated audio measures with a margin; they are
//! not what a person heard. Trying each repair on the owner's narration, and recording what was heard, is the second
//! half of 7b.11 and is kept apart from this. `REPAIRS_MEASURE=1` prints a limit not met instead of stopping, so every
//! measure can be seen in one run while the values are tuned. The audio is generated (a voice-like tone in syllables over a quiet room,
//! and each defect made on purpose); nobody is recorded.

use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{masters, Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::Renderer;
use narrate_core::suggest;
use narrate_core::wav::{self, WavFormat, WavReader};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;

/// An assertion, or with REPAIRS_MEASURE=1 only a printed line, so every measure can be seen in one run.
macro_rules! check {
    ($c:expr, $($m:tt)+) => {
        let met: bool = $c;
        if !met {
            let words = format!($($m)+);
            if std::env::var("REPAIRS_MEASURE").is_ok() { println!("  NOT MET: {words}"); } else { panic!("{words}"); }
        }
    };
    ($c:expr) => { check!($c, "{}", stringify!($c)) };
}

/// What each repair is expected to reach on these fixtures (working values; see the module's note).
mod expected {
    /// A click rebuilt: what is left of it, against the clean original, is at least this far under the click; in a
    /// pause, and inside a word (rebuilt from a voice that changes either side, so less exactly).
    pub const CLICK_IN_PAUSE_REDUCED_DB: f64 = 20.0;
    pub const CLICK_IN_WORD_REDUCED_DB: f64 = 15.0;
    /// A plosive softened: its burst below 150 Hz is at least this much lower.
    pub const PLOSIVE_LOW_REDUCED_DB: f64 = 10.0;
    /// ... and the word above 250 Hz over the burst changes by no more than this.
    pub const PLOSIVE_ABOVE_CHANGED_DB: f64 = 1.0;
    /// A breath lowered by the set amount (`breaths::DEFAULT_LOWER_DB`), to within this.
    pub const BREATH_LOWERED_WITHIN_DB: f64 = 0.5;
    /// After the edit repairs, the whole reading's speech differs from the clean original by no more than this
    /// (the difference's level against the speech's).
    pub const EDITS_SPEECH_DIFFERENCE_DB: f64 = -40.0;
    /// Noise reduction: the master's room tone is at least this much lower than the same master without it.
    pub const NOISE_FLOOR_LOWERED_DB: f64 = 10.0;
    /// Hum removal: each hum line in the master's pauses is at least this much lower.
    pub const HUM_LINE_LOWERED_DB: f64 = 20.0;
    /// After noise reduction or hum removal, no third-octave band of the speech differs from the clean reading
    /// mastered the same way by more than this. (A waveform difference would count the small phase shift a notch
    /// gives the voice near it, which is not heard; it is reported, not judged.)
    pub const MASTERED_TONE_WITHIN_DB: f64 = 1.0;
    /// ... and each phrase's level is within this of the clean reading's.
    pub const PHRASE_LEVEL_WITHIN_DB: f64 = 0.5;
}

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/repairs").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn at(s: f64) -> usize {
    (s * RATE as f64) as usize
}

fn noise(seed: u32) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        (s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0
    }
}

const PHRASES: usize = 8;
/// The voice's middle and how far it glides either side: 135 to 165 Hz, so no harmonic sits on a mains line below
/// 250 Hz (the hum's). A voice held on a hum line loses that part of itself with the hum; see the evidence (7b.11).
const VOICE: (f64, f64) = (150.0, 0.1);

/// Where each phrase starts: a second of room, then phrases of 1.5 s (six syllables) with 0.7 s pauses.
fn phrase_starts() -> Vec<f64> {
    (0..PHRASES).map(|k| 1.0 + 2.2 * k as f64).collect()
}

/// The clean reading: a voice gliding 10% either side of `hz` (20 harmonics) in syllables of a quarter second that
/// swell from nothing and back, over a quiet room (about −71 dB), two seconds of room at the end.
fn clean_reading(hz: f64, glide: f64) -> Vec<f64> {
    let starts = phrase_starts();
    let len = at(starts[PHRASES - 1] + 1.5 + 2.0);
    let mut room = noise(1);
    let mut phase = 0.0;
    (0..len)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let f = hz * (1.0 + glide * (std::f64::consts::TAU * 0.83 * t).sin());
            phase += std::f64::consts::TAU * f / RATE as f64;
            let v = match starts.iter().find(|&&s| t >= s && t < s + 1.5) {
                Some(&s) => {
                    let swell = (std::f64::consts::PI * ((t - s) % 0.25) / 0.25).sin().powi(2);
                    0.05 * swell * (1..=20).map(|h| (h as f64 * phase).sin() / h as f64).sum::<f64>()
                }
                None => 0.0,
            };
            v + 0.0005 * room()
        })
        .collect()
}

// The defects of the edit repairs, in seconds of the reading.
const CLICK_PAUSE: f64 = 2.9; // in the pause after the first phrase
const CLICK_WORD: f64 = 3.95; // inside the second phrase, where a syllable is quiet
const PLOSIVE: f64 = 5.4; // as the third phrase starts
const BREATH: (f64, f64) = (7.15, 0.35); // in the pause before the fourth

fn add_click(x: &mut [f64], at_s: f64) {
    let s = at(at_s);
    let n = at(0.0008);
    for i in 0..n {
        let t = i as f64;
        x[s + i] += 0.03 * (-t / (n as f64 / 3.0)).exp() * (std::f64::consts::TAU * 4000.0 * t / RATE as f64).sin();
    }
}

fn add_plosive(x: &mut [f64]) {
    let s = at(PLOSIVE);
    let n = at(0.05);
    for i in 0..n {
        let u = i as f64 / n as f64;
        let t = 5.0 * u;
        let fade = if u > 0.7 { 0.5 * (1.0 + (std::f64::consts::PI * (u - 0.7) / 0.3).cos()) } else { 1.0 };
        x[s + i] += 0.12 * t * t * (2.0 * (1.0 - t)).exp() * fade * (std::f64::consts::TAU * 60.0 * i as f64 / RATE as f64).cos();
    }
}

fn add_breath(x: &mut [f64]) {
    let (s, n) = (at(BREATH.0), at(BREATH.1));
    let mut w = noise(4242);
    let white: Vec<f64> = (0..n).map(|_| w()).collect();
    let band = |f: f64, bw: f64| {
        let r = RATE as f64;
        let p = (-std::f64::consts::PI * bw / r).exp();
        let (a1, a2) = (2.0 * p * (std::f64::consts::TAU * f / r).cos(), -p * p);
        let mut y = vec![0.0; n];
        for i in 0..n {
            y[i] = (1.0 - p) * white[i] + a1 * if i > 0 { y[i - 1] } else { 0.0 } + a2 * if i > 1 { y[i - 2] } else { 0.0 };
        }
        y
    };
    let (b1, b2) = (band(900.0, 600.0), band(2000.0, 900.0));
    let y: Vec<f64> = b1.iter().zip(&b2).map(|(a, b)| a + b).collect();
    let level = (y.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
    for i in 0..n {
        x[s + i] += 0.05 / level * y[i] * (std::f64::consts::PI * i as f64 / n as f64).sin();
    }
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

fn take(p: &mut Project, kind: TakeKind, section: Option<&str>, samples: &[f64]) -> String {
    let (id, path) = takes::begin(p, NewTake { kind, section, device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    let x: Vec<f32> = samples.iter().map(|&v| v as f32).collect();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &x).unwrap();
    takes::finish(p, &id, &Finished { frames: x.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

/// A book of two chapters read from the same reading: "Clean" as it is, "Repaired" with the defects added. Both
/// takes are written the same way, so they differ only by the defects.
fn book(root: &Path, defective: &[f64], clean: &[f64]) -> Project {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        for name in ["Clean", "Repaired"] {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: name.into(), retail_title: name.into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let c = take(&mut p, TakeKind::Reading, Some("s-1"), clean);
    let d = take(&mut p, TakeKind::Reading, Some("s-2"), defective);
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![c] }).unwrap();
    p.apply(Op::CreateTimeline { section: "s-2".into(), takes: vec![d] }).unwrap();
    p.save().unwrap();
    p
}

fn render(p: &Project, section: &str) -> Vec<f64> {
    let tl = p.manifest.timelines.iter().find(|t| t.section == section).unwrap();
    let mut r = Renderer::new(p.root(), &p.manifest, tl);
    let mut buf = vec![0.0f32; r.length() as usize];
    r.render(0, &mut buf).unwrap();
    buf.iter().map(|&v| v as f64).collect()
}

/// Prints a measure for the evidence as it is taken, and keeps it.
fn note(out: &mut Vec<String>, s: String) {
    println!("7b.11 {s}");
    out.push(s);
}

fn energy(x: &[f64]) -> f64 {
    x.iter().map(|v| v * v).sum()
}

fn db(ratio: f64) -> f64 {
    10.0 * ratio.max(1e-30).log10()
}

fn diff(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x - y).collect()
}

/// A second-order filter (RBJ's cookbook), run over the whole signal.
fn biquad(x: &[f64], kind: &str, hz: f64, q: f64) -> Vec<f64> {
    let w = std::f64::consts::TAU * hz / RATE as f64;
    let (c, al) = (w.cos(), w.sin() / (2.0 * q));
    let (b, a) = match kind {
        "low" => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
        "high" => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
        _ => ([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al]),
    };
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    x.iter()
        .map(|&v| {
            let y = (b[0] * v + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2) / a[0];
            (x2, x1, y2, y1) = (x1, v, y1, y);
            y
        })
        .collect()
}

/// Below `hz` (24 dB an octave).
fn below(x: &[f64], hz: f64) -> Vec<f64> {
    biquad(&biquad(x, "low", hz, 0.707), "low", hz, 0.707)
}

/// Above `hz` (24 dB an octave).
fn above(x: &[f64], hz: f64) -> Vec<f64> {
    biquad(&biquad(x, "high", hz, 0.707), "high", hz, 0.707)
}

/// Third-octave bands from 100 Hz to 8 kHz.
fn band_centres() -> Vec<f64> {
    (0..=19).map(|k| 100.0 * 2f64.powf(k as f64 / 3.0)).collect()
}

/// Each third-octave band's energy over the clean reading's speech: what the ear hears of the speech's tone,
/// whatever its phase.
fn band_energies(x: &[f64], speech: &[(usize, usize)]) -> Vec<f64> {
    band_centres()
        .iter()
        .map(|&f| {
            let y = biquad(&biquad(x, "band", f, 4.32), "band", f, 4.32);
            speech.iter().map(|&(a, b)| energy(&y[a..b])).sum()
        })
        .collect()
}

/// How far the speech's tone in `got` is from `clean`'s: the largest difference of any third-octave band that holds
/// speech (within 30 dB of the strongest band), in dB.
fn tone_difference(got: &[f64], clean: &[f64]) -> f64 {
    let speech = speech_windows(clean);
    let (g, c) = (band_energies(got, &speech), band_energies(clean, &speech));
    let top = c.iter().cloned().fold(0.0, f64::max);
    g.iter().zip(&c).filter(|(_, &cb)| cb > top * 1e-3).map(|(gb, cb)| db(gb / cb).abs()).fold(0.0, f64::max)
}

/// The speech of the clean reading: every 10 ms window within 30 dB of the loudest.
fn speech_windows(clean: &[f64]) -> Vec<(usize, usize)> {
    let w = at(0.01);
    let levels: Vec<f64> = clean.chunks(w).map(|c| energy(c) / c.len() as f64).collect();
    let top = levels.iter().cloned().fold(0.0, f64::max);
    levels.iter().enumerate().filter(|(_, &l)| l > top * 1e-3).map(|(i, _)| (i * w, ((i + 1) * w).min(clean.len()))).collect()
}

/// The difference between `got` and `clean` over the clean speech, in dB against the speech.
fn speech_difference(got: &[f64], clean: &[f64]) -> f64 {
    let (mut d, mut s) = (0.0, 0.0);
    for (a, b) in speech_windows(clean) {
        d += energy(&diff(&got[a..b], &clean[a..b]));
        s += energy(&clean[a..b]);
    }
    db(d / s)
}

#[test]
fn clicks_a_plosive_and_a_loud_breath_are_repaired_against_the_clean_original() {
    let root = dir("edits");
    let clean = clean_reading(VOICE.0, VOICE.1);
    let mut defective = clean.clone();
    add_click(&mut defective, CLICK_PAUSE);
    add_click(&mut defective, CLICK_WORD);
    add_plosive(&mut defective);
    add_breath(&mut defective);
    let mut p = book(&root, &defective, &clean);
    let takes_before: Vec<Vec<u8>> = p.manifest.takes.iter().map(|t| std::fs::read(root.join(&t.file)).unwrap()).collect();

    let c = render(&p, "s-1");
    let before = render(&p, "s-2");
    assert_eq!(c.len(), before.len());

    // The scan finds each defect, and nothing else.
    let s = suggest::scan(p.root(), &p.manifest, "s-2").unwrap();
    for f in &s.found {
        println!("  found {:?} {:.4}..{:.4} s: {}", f.issue, f.from as f64 / RATE as f64, f.to as f64 / RATE as f64, f.words);
    }
    let near = |issue: Issue, t: f64| s.found.iter().any(|f| f.issue == issue && (f.from as f64 / RATE as f64) < t + 0.06 && (f.to as f64 / RATE as f64) > t - 0.03);
    check!(near(Issue::Click, CLICK_PAUSE), "the click in the pause");
    check!(near(Issue::Click, CLICK_WORD), "the click inside the word");
    check!(near(Issue::Plosive, PLOSIVE), "the plosive");
    check!(near(Issue::LoudBreath, BREATH.0 + BREATH.1 / 2.0), "the breath");
    assert_eq!(s.found.len(), 4, "nothing else is suggested in the reading");
    check!(suggest::scan(p.root(), &p.manifest, "s-1").unwrap().found.is_empty(), "the clean reading suggests nothing");

    // Each repaired as a narrator would: sent to the queue, then each one's own repair.
    p.apply(Op::Suggest { section: "s-2".into(), edit_revision: s.edit_revision, found: s.found.clone(), by: "Scan".into(), at: "2026-12-20T10:00:00Z".into() }).unwrap();
    let ids: Vec<String> = p.manifest.pickups.iter().map(|k| k.id.clone()).collect();
    for k in &ids {
        let op = suggest::repair_op(p.root(), &p.manifest, k, "2026-12-20T11:00:00Z").unwrap();
        p.apply(Op::RepairSuggestion { pickup: k.clone(), repair: Box::new(op), by: "Listener".into(), at: "2026-12-20T11:00:00Z".into() }).unwrap();
    }
    let after = render(&p, "s-2");
    assert_eq!(after.len(), before.len(), "the timing of the read is kept");

    // Outside what the repairs touched, the audio is the same as recorded, sample for sample.
    let spans: Vec<(usize, usize)> = s.found.iter().map(|f| (f.from as usize, f.to as usize)).collect();
    let margin = at(0.05);
    let touched = |i: usize| spans.iter().any(|&(a, b)| i + margin >= a && i < b + margin);
    let changed_outside = (0..after.len()).filter(|&i| !touched(i) && after[i] != before[i]).count();
    assert_eq!(changed_outside, 0, "samples changed outside the repairs");

    // Each repair's result, against the clean original.
    let span_of = |issue: Issue, t: f64| {
        let f = s.found.iter().find(|f| f.issue == issue && (f.from as f64 / RATE as f64) < t + 0.06 && (f.to as f64 / RATE as f64) > t - 0.03).unwrap();
        (f.from as usize, f.to as usize)
    };
    let mut results = Vec::new();
    for (name, t, want) in [("click in a pause", CLICK_PAUSE, expected::CLICK_IN_PAUSE_REDUCED_DB), ("click inside a word", CLICK_WORD, expected::CLICK_IN_WORD_REDUCED_DB)] {
        let (a, b) = span_of(Issue::Click, t);
        let (a, b) = (a.saturating_sub(at(0.002)), b + at(0.002));
        let was = energy(&diff(&before[a..b], &c[a..b]));
        let left = energy(&diff(&after[a..b], &c[a..b]));
        let reduced = db(was / left);
        note(&mut results, format!("{name}: {reduced:.1} dB of the click removed (at least {want} expected)"));
        check!(reduced >= want, "{name}: only {reduced:.1} dB removed");
    }
    {
        let (a, b) = span_of(Issue::Plosive, PLOSIVE);
        let (lb, la) = (below(&before, 150.0), below(&after, 150.0));
        let (hb, ha) = (above(&before, 250.0), above(&after, 250.0));
        let low = db(energy(&lb[a..b]) / energy(&la[a..b]));
        let above = db(energy(&ha[a..b]) / energy(&hb[a..b])).abs();
        note(&mut results, format!(
            "plosive: its burst below 150 Hz {low:.1} dB lower (at least {} expected), above 250 Hz changed {above:.2} dB (at most {})",
            expected::PLOSIVE_LOW_REDUCED_DB,
            expected::PLOSIVE_ABOVE_CHANGED_DB
        ));
        check!(low >= expected::PLOSIVE_LOW_REDUCED_DB, "plosive lowered only {low:.1} dB");
        check!(above <= expected::PLOSIVE_ABOVE_CHANGED_DB, "the word above 250 Hz changed {above:.2} dB");
    }
    {
        let (a, b) = span_of(Issue::LoudBreath, BREATH.0 + BREATH.1 / 2.0);
        // Away from the turn-down's fades at its ends.
        let (a, b) = (a + at(0.03), b - at(0.03));
        let lowered = db(energy(&before[a..b]) / energy(&after[a..b]));
        let want = narrate_core::breaths::DEFAULT_LOWER_DB;
        note(&mut results, format!("breath: {lowered:.2} dB lower ({want} dB set, within {} expected)", expected::BREATH_LOWERED_WITHIN_DB));
        check!((lowered - want).abs() <= expected::BREATH_LOWERED_WITHIN_DB, "breath lowered {lowered:.2} dB");
    }
    let was = speech_difference(&before, &c);
    let now = speech_difference(&after, &c);
    note(&mut results, format!("speech against the clean original: {was:.1} dB before, {now:.1} dB after (at most {} expected)", expected::EDITS_SPEECH_DIFFERENCE_DB));
    check!(now <= expected::EDITS_SPEECH_DIFFERENCE_DB, "speech differs from the clean original by {now:.1} dB");
    check!(now < was);

    // Scanned again, none of them is found; the repairs survive reopening; no take changed.
    let again = suggest::scan(p.root(), &p.manifest, "s-2").unwrap();
    check!(again.found.is_empty(), "found after the repairs: {:?}", again.found.iter().map(|f| f.issue).collect::<Vec<_>>());
    p.save().unwrap();
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(render(&p, "s-2"), after, "the repaired reading is the same after reopening");
    for (t, bytes) in p.manifest.takes.iter().zip(&takes_before) {
        assert_eq!(&std::fs::read(root.join(&t.file)).unwrap(), bytes, "take {} changed", t.id);
    }
}

// The defects of the mastering repairs.
/// Steady room noise, white, about −55 dB RMS: over ACX's −60 dB once the level is raised.
const ROOM_NOISE_DB: f64 = -55.0;
/// Mains hum: 60 Hz and three harmonics, each line's RMS level.
const HUM: [(f64, f64); 4] = [(60.0, -48.0), (120.0, -54.0), (180.0, -56.0), (240.0, -62.0)];

fn room_noise(seed: u32) -> impl FnMut() -> f64 {
    let a = 10f64.powf(ROOM_NOISE_DB / 20.0) * 3f64.sqrt();
    let mut n = noise(seed);
    move || a * n()
}

fn hum(i: usize) -> f64 {
    let t = i as f64 / RATE as f64;
    HUM.iter().map(|&(hz, l)| 10f64.powf(l / 20.0) * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * hz * t + hz / 60.0).sin()).sum()
}

fn preset(name: &str, noise_reduction: bool, remove_hum: bool) -> Preset {
    Preset {
        name: name.into(),
        narrator: "Test narrator".into(),
        setup: "Test signal".into(),
        high_pass_hz: Some(80.0),
        remove_hum,
        eq: Vec::new(),
        noise_reduction: noise_reduction.then_some(NoiseReduction { reduction_db: 18.0 }),
        expander: noise_reduction.then_some(Expander { above_room_tone_db: 6.0, ratio: 2.0, range_db: 6.0, release_ms: 150.0 }),
        compressor: None,
        de_esser: None,
        gain_db: 0.0,
        // No limiter: the comparison stays linear, so what differs is the repair alone.
        limiter: None,
    }
}

/// The level (dB RMS) of the line at `hz` in `x`, read through a Hann window.
fn line_db(x: &[f64], hz: f64) -> f64 {
    let n = x.len();
    let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
    for (k, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
        let a = std::f64::consts::TAU * hz * k as f64 / RATE as f64;
        re += w * v * a.cos();
        im += w * v * a.sin();
        wsum += w;
    }
    20.0 * ((re * re + im * im).sqrt() / wsum * std::f64::consts::SQRT_2).max(1e-12).log10()
}

fn read_all(path: &Path) -> Vec<f64> {
    let mut r = WavReader::open(path).unwrap();
    let mut out = Vec::new();
    while r.read_frames(RATE as usize, &mut out).unwrap() > 0 {}
    out.into_iter().map(|v| v as f64).collect()
}

/// Masters `section` with preset `name` and the trim given; the master's samples.
fn master(p: &mut Project, section: &str, name: &str, trim_db: f64) -> Vec<f64> {
    p.apply(Op::ChoosePreset { section: Some(section.into()), choice: PresetChoice::Named(name.into()) }).unwrap();
    p.apply(Op::SetTrim { section: section.into(), trim_db }).unwrap();
    masters::render(p, section).unwrap();
    let m = p.manifest.latest_master(section).unwrap().clone();
    read_all(&p.root().join(&m.file))
}

/// The pauses between phrases, inside each by 0.1 s.
fn pauses() -> Vec<(usize, usize)> {
    phrase_starts().windows(2).map(|w| (at(w[0] + 1.5 + 0.1), at(w[1] - 0.1))).collect()
}

fn phrase_levels(x: &[f64]) -> Vec<f64> {
    phrase_starts().iter().map(|&s| db(energy(&x[at(s)..at(s + 1.5)]) / at(1.5) as f64)).collect()
}

/// One mastering repair against the clean reading mastered the same way without it. Returns the measures for the
/// evidence.
fn mastered_case(name: &str, with_noise: bool, with_hum: bool) -> Vec<String> {
    let root = dir(name);
    let clean = clean_reading(VOICE.0, VOICE.1);
    let mut n = room_noise(7);
    let defective: Vec<f64> = clean.iter().enumerate().map(|(i, &v)| v + if with_noise { n() } else { 0.0 } + if with_hum { hum(i) } else { 0.0 }).collect();
    let mut p = book(&root, &defective, &clean);
    // The room tone: the same quiet room as the reading, with the same noise or hum.
    let (mut quiet, mut rn) = (noise(31), room_noise(23));
    let room: Vec<f64> = (0..5 * RATE as usize)
        .map(|i| 0.0005 * quiet() + if with_noise { rn() } else { 0.0 } + if with_hum { hum(i + 12345) } else { 0.0 })
        .collect();
    let rt = take(&mut p, TakeKind::RoomTone, None, &room);
    p.apply(Op::SetRoomTone { take: rt, setup: RoomToneSetup { microphone: "Test".into(), gain: String::new(), position: String::new(), approved: true } }).unwrap();
    for pr in [preset("Plain", false, false), preset("Repair", with_noise, with_hum)] {
        p.apply(Op::SavePreset { preset: pr }).unwrap();
    }
    let trim = 6.0;
    let c = master(&mut p, "s-1", "Plain", trim);
    let unrepaired = master(&mut p, "s-2", "Plain", trim);
    let repaired = master(&mut p, "s-2", "Repair", trim);
    assert_eq!(c.len(), repaired.len(), "{name}: the stage's delay is made up");

    let mut out = Vec::new();
    if with_noise {
        let floor = |x: &[f64]| {
            let (e, n) = pauses().iter().fold((0.0, 0usize), |(e, n), &(a, b)| (e + energy(&x[a..b]), n + b - a));
            db(e / n as f64)
        };
        let (was, now) = (floor(&unrepaired), floor(&repaired));
        note(&mut out, format!("noise: the pauses {was:.1} dB RMS without the stage, {now:.1} dB with it ({:.1} dB lower, at least {} expected)", was - now, expected::NOISE_FLOOR_LOWERED_DB));
        check!(was - now >= expected::NOISE_FLOOR_LOWERED_DB, "{name}: noise lowered only {:.1} dB", was - now);
        check!(now < -60.0, "{name}: the master's pauses are {now:.1} dB, over ACX's −60 dB");
    }
    if with_hum {
        let pause: Vec<f64> = pauses().iter().flat_map(|&(a, b)| repaired[a..b].to_vec()).collect();
        let pause_was: Vec<f64> = pauses().iter().flat_map(|&(a, b)| unrepaired[a..b].to_vec()).collect();
        for &(hz, _) in &HUM {
            let (was, now) = (line_db(&pause_was, hz), line_db(&pause, hz));
            note(&mut out, format!("hum: {hz} Hz {was:.1} dB without the stage, {now:.1} dB with it ({:.1} dB lower, at least {} expected)", was - now, expected::HUM_LINE_LOWERED_DB));
            check!(was - now >= expected::HUM_LINE_LOWERED_DB, "{name}: the {hz} Hz line lowered only {:.1} dB", was - now);
        }
    }
    let (was, now) = (tone_difference(&unrepaired, &c), tone_difference(&repaired, &c));
    let (wave_was, wave_now) = (speech_difference(&unrepaired, &c), speech_difference(&repaired, &c));
    note(&mut out, format!(
        "{name}: speech's tone against the clean reading mastered the same way: largest band difference {was:.2} dB before, {now:.2} dB after (at most {} expected); waveform difference {wave_was:.1} dB before, {wave_now:.1} dB after",
        expected::MASTERED_TONE_WITHIN_DB
    ));
    check!(now <= expected::MASTERED_TONE_WITHIN_DB, "{name}: a band of the speech moved {now:.2} dB");
    check!(wave_now < wave_was, "{name}: the repair brought the speech no closer to the clean reading");
    let worst = phrase_levels(&repaired).iter().zip(phrase_levels(&c)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    note(&mut out, format!("{name}: phrase levels within {worst:.2} dB of the clean reading's (at most {} expected)", expected::PHRASE_LEVEL_WITHIN_DB));
    check!(worst <= expected::PHRASE_LEVEL_WITHIN_DB, "{name}: a phrase's level moved {worst:.2} dB");
    out
}

#[test]
fn room_noise_and_hum_are_removed_in_mastering_against_the_clean_original() {
    let mut all = Vec::new();
    all.extend(mastered_case("noise", true, false));
    all.extend(mastered_case("hum", false, true));
    all.extend(mastered_case("noise-and-hum", true, true));
    assert_eq!(all.len(), 16, "every measure was taken");
}
