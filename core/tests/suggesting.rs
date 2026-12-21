//! Checklist 7b.09 in the engine: a scan of a chapter suggests clicks, plosives, loud breaths, noises in pauses,
//! clipping, long pauses and abrupt cuts, each sent to the pickup queue marked review required; a listener accepts,
//! repairs or dismisses each; scanning again does not bring back what was already suggested, dismissed included,
//! even after an edit moves everything; a clean reading suggests nothing; no take is changed. The audio is generated
//! (a voice-like tone in syllables, room noise, and each issue made on purpose); nobody is recorded.

use narrate_core::project::model::*;
use narrate_core::project::proof::{self, Found};
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::{self, Edit};
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::suggest;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/suggesting").join(name);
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

/// Where each phrase starts: a second of room, then phrases of 1.5 s (six syllables) with 0.7 s pauses; with
/// `long_pause`, the pause after the eighth phrase lasts 4.1 s.
fn phrase_starts(n: usize, long_pause: bool) -> Vec<f64> {
    (0..n).map(|k| 1.0 + 2.2 * k as f64 + if long_pause && k >= 8 { 3.4 } else { 0.0 }).collect()
}

/// A reading of `n` phrases over a quiet room (about −70 dB), two seconds of room at the end: a voice gliding about
/// 140 Hz (20 harmonics) in syllables of a quarter second that swell from nothing and back.
fn reading(n: usize, long_pause: bool, seed: u32) -> Vec<f64> {
    let starts = phrase_starts(n, long_pause);
    let len = at(starts[n - 1] + 1.5 + 2.0);
    let mut room = noise(seed);
    let mut phase = 0.0;
    (0..len)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let f = 140.0 * (1.0 + 0.15 * (std::f64::consts::TAU * (0.7 + seed as f64 * 0.13) * t).sin());
            phase += std::f64::consts::TAU * f / RATE as f64;
            let v = match starts.iter().find(|&&s| t >= s && t < s + 1.5) {
                Some(&s) => {
                    let u = t - s;
                    let swell = (std::f64::consts::PI * (u % 0.25) / 0.25).sin().powi(2);
                    0.05 * swell * (1..=20).map(|h| (h as f64 * phase).sin() / h as f64).sum::<f64>()
                }
                None => 0.0,
            };
            v + 0.0005 * room()
        })
        .collect()
}

/// The issues made on purpose, in seconds of the reading (before the cut).
const CLICK: f64 = 2.9; // in the pause after the first phrase
const PLOSIVE: f64 = 5.4; // as the third phrase starts
const BREATH: (f64, f64) = (7.15, 0.35); // in the pause before the fourth
const KNOCK: (f64, f64) = (9.5, 0.06); // in the pause before the fifth
const CLIPPED: (f64, f64) = (12.6, 0.006); // inside the sixth
const LONG_PAUSE: (f64, f64) = (17.9, 22.0); // after the eighth
const CUT: (f64, f64) = (24.8, 25.05); // inside the tenth: deleted, so the join is inside a sound

fn add_click(x: &mut [f64], seconds: f64, amp: f64) {
    let s = at(seconds);
    for i in 0..at(0.0008) {
        let t = i as f64;
        x[s + i] += amp * (-t / (at(0.0008) as f64 / 3.0)).exp() * (std::f64::consts::TAU * 4000.0 * t / RATE as f64).sin();
    }
}

fn add_plosive(x: &mut [f64], seconds: f64, amp: f64) {
    let s = at(seconds);
    let n = at(0.05);
    for i in 0..n {
        let u = i as f64 / n as f64;
        let t = 5.0 * u;
        let fade = if u > 0.7 { 0.5 * (1.0 + (std::f64::consts::PI * (u - 0.7) / 0.3).cos()) } else { 1.0 };
        x[s + i] += amp * t * t * (2.0 * (1.0 - t)).exp() * fade * (std::f64::consts::TAU * 60.0 * i as f64 / RATE as f64).cos();
    }
}

fn with_issues(x: &mut [f64]) {
    // A click: a ring at 4 kHz dying away in under a millisecond.
    add_click(x, CLICK, 0.03);
    // A plosive: a 60 Hz pulse of breath rising and dying away over 50 ms.
    add_plosive(x, PLOSIVE, 0.12);
    // A breath louder than the speech: noise through two broad resonances, rising and falling.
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
    // A knock on the desk: a thud at 900 Hz with some rattle, gone in 60 ms.
    let (s, n) = (at(KNOCK.0), at(KNOCK.1));
    let mut rattle = noise(99);
    for i in 0..n {
        let t = i as f64 / RATE as f64;
        let rise = (i as f64 / at(0.001) as f64).min(1.0);
        x[s + i] += 0.1 * rise * (-t / 0.015).exp() * ((std::f64::consts::TAU * 900.0 * t).sin() + 0.5 * rattle());
    }
    // Clipping: 6 ms of the voice turned up into full scale.
    let (s, n) = (at(CLIPPED.0), at(CLIPPED.1));
    for v in &mut x[s..s + n] {
        *v = (*v * 60.0).clamp(-1.0, 1.0);
    }
}

fn take(p: &mut Project, section: &str, samples: &[f64]) -> String {
    let device = DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    let (id, path) = takes::begin(p, NewTake { kind: TakeKind::Reading, section: Some(section), device, sample_rate: RATE, bits: 24 }).unwrap();
    let x: Vec<f32> = samples.iter().map(|&v| v as f32).collect();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &x).unwrap();
    takes::finish(p, &id, &Finished { frames: x.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

/// Chapter One with every issue, and its cut made; Chapter Two read cleanly.
fn book(root: &Path) -> Project {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        for name in ["Chapter One", "Chapter Two"] {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: name.into(), retail_title: name.into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let mut one = reading(11, true, 1);
    with_issues(&mut one);
    let t1 = take(&mut p, "s-1", &one);
    let t2 = take(&mut p, "s-2", &reading(8, false, 2));
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![t1] }).unwrap();
    p.apply(Op::CreateTimeline { section: "s-2".into(), takes: vec![t2] }).unwrap();
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Delete { from: at(CUT.0) as u64, to: at(CUT.1) as u64 } }).unwrap();
    p.save().unwrap();
    p
}

fn sha(path: &Path) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(std::fs::read(path).unwrap()))
}

fn scan_and_send(p: &mut Project, section: &str) -> suggest::Scan {
    let s = suggest::scan(p.root(), &p.manifest, section).unwrap();
    p.apply(Op::Suggest { section: section.into(), edit_revision: s.edit_revision, found: s.found.clone(), by: "Scan".into(), at: "2026-12-19T10:00:00Z".into() }).unwrap();
    s
}

fn suggestions(p: &Project) -> Vec<(Issue, PickupStatus, bool)> {
    p.manifest.pickups.iter().filter_map(|k| k.suggested.as_ref().map(|s| (s.issue, k.status, s.reviewed))).collect()
}

fn pickup_of(p: &Project, issue: Issue) -> String {
    p.manifest.pickups.iter().find(|k| k.suggested.as_ref().is_some_and(|s| s.issue == issue)).unwrap().id.clone()
}

fn repair(p: &mut Project, issue: Issue) -> Result<(), String> {
    let k = pickup_of(p, issue);
    let op = suggest::repair_op(p.root(), &p.manifest, &k, "2026-12-19T11:00:00Z")?;
    p.apply(Op::RepairSuggestion { pickup: k, repair: Box::new(op), by: "Listener".into(), at: "2026-12-19T11:00:00Z".into() })
}

#[test]
fn every_kind_of_issue_is_suggested_once_and_dealt_with() {
    let root = dir("issues");
    let mut p = book(&root);
    let takes: Vec<(PathBuf, String)> = p.manifest.takes.iter().map(|t| (root.join(&t.file), sha(&root.join(&t.file)))).collect();

    let s = scan_and_send(&mut p, "s-1");
    let found: Vec<(Issue, f64, f64)> = s.found.iter().map(|f| (f.issue, f.from as f64 / RATE as f64, f.to as f64 / RATE as f64)).collect();
    println!("floor {:.1} dB", s.floor_db);
    for f in &s.found {
        println!("  {:?} {:.3}..{:.3}: {}", f.issue, f.from as f64 / RATE as f64, f.to as f64 / RATE as f64, f.words);
    }
    let near = |issue: Issue, from: f64, to: f64| found.iter().filter(|(i, a, b)| *i == issue && *a < to + 0.03 && *b > from - 0.03).count();
    assert_eq!(near(Issue::Click, CLICK, CLICK + 0.001), 1, "{found:?}");
    assert_eq!(near(Issue::Plosive, PLOSIVE, PLOSIVE + 0.05), 1, "{found:?}");
    assert_eq!(near(Issue::LoudBreath, BREATH.0, BREATH.0 + BREATH.1), 1, "{found:?}");
    assert_eq!(near(Issue::NoiseSpike, KNOCK.0, KNOCK.0 + KNOCK.1), 1, "{found:?}");
    assert_eq!(near(Issue::Clipping, CLIPPED.0, CLIPPED.0 + CLIPPED.1), 1, "{found:?}");
    assert_eq!(near(Issue::LongPause, LONG_PAUSE.0 + 0.1, LONG_PAUSE.1 - 0.1), 1, "{found:?}");
    assert_eq!(near(Issue::AbruptCut, CUT.0, CUT.0), 1, "{found:?}");
    assert_eq!(found.len(), 7, "nothing else is suggested: {found:?}");
    let pause = s.found.iter().find(|f| f.issue == Issue::LongPause).unwrap();
    let pause_seconds = (pause.to - pause.from) as f64 / RATE as f64;
    assert!((pause_seconds - (LONG_PAUSE.1 - LONG_PAUSE.0)).abs() < 0.05, "the whole pause: {}", pause.words);

    // In the queue, each marked review required, open, with the right kind of problem.
    let sug = suggestions(&p);
    assert_eq!(sug.len(), 7);
    assert!(sug.iter().all(|&(_, st, reviewed)| st == PickupStatus::Open && !reviewed));
    let cut = p.manifest.pickup(&pickup_of(&p, Issue::AbruptCut)).unwrap().clone();
    assert_eq!((cut.kind, cut.history[0].what.as_str()), (PickupKind::Edit, "suggested by the scan (an abrupt cut): review required"));
    assert_eq!(p.manifest.pickup(&pickup_of(&p, Issue::LongPause)).unwrap().kind, PickupKind::Pacing);
    assert!(proof::review_required(&cut));
    assert!(p.apply(Op::SignOff { section: Some("s-1".into()), by: "Listener".into(), role: "proof-listener".into(), approved: true, notes: String::new(), at: "t".into() }).is_err(), "not approved while suggestions wait");

    // Scanning again repeats nothing.
    scan_and_send(&mut p, "s-1");
    assert_eq!(suggestions(&p).len(), 7, "scanning again adds nothing");

    // The click is dismissed; an edit at the head moves everything; scanning again does not bring it back.
    let click = pickup_of(&p, Issue::Click);
    assert!(p.apply(Op::SetPickupStatus { pickup: click.clone(), status: PickupStatus::Dismissed, reason: " ".into(), by: "Listener".into(), at: "t".into() }).is_err(), "a dismissal says why");
    p.apply(Op::SetPickupStatus { pickup: click.clone(), status: PickupStatus::Dismissed, reason: "Part of the word".into(), by: "Listener".into(), at: "t".into() }).unwrap();
    assert!(!proof::review_required(p.manifest.pickup(&click).unwrap()), "dismissing reviews it");
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Delete { from: at(0.2) as u64, to: at(0.5) as u64 } }).unwrap();
    let again = scan_and_send(&mut p, "s-1");
    assert_eq!(again.found.len(), 7, "the scan still finds them all, 0.3 s earlier");
    assert_eq!(suggestions(&p).len(), 7, "but nothing is suggested twice, the dismissed click included");
    assert_eq!(p.manifest.pickup(&click).unwrap().status, PickupStatus::Dismissed);
    let stale = Op::Suggest { section: "s-1".into(), edit_revision: again.edit_revision - 1, found: again.found.clone(), by: "Scan".into(), at: "t".into() };
    assert!(p.apply(stale).unwrap_err().contains("scan it again"), "a scan of an older edit is refused");

    // The abrupt cut is accepted: it needs fixing in the editor; it has no repair here.
    let cut = pickup_of(&p, Issue::AbruptCut);
    assert!(repair(&mut p, Issue::AbruptCut).unwrap_err().contains("editor"));
    p.apply(Op::AcceptSuggestion { pickup: cut.clone(), by: "Listener".into(), at: "t".into() }).unwrap();
    let c = p.manifest.pickup(&cut).unwrap();
    assert_eq!((c.status, proof::review_required(c)), (PickupStatus::Open, false));
    assert!(p.apply(Op::AcceptSuggestion { pickup: cut.clone(), by: "Listener".into(), at: "t".into() }).is_err(), "accepted once");

    // The rest are repaired, each as one edit, and placed: then verified by listening like any fix.
    for issue in [Issue::Plosive, Issue::LoudBreath, Issue::NoiseSpike, Issue::Clipping, Issue::LongPause] {
        let before = timeline::length(&p.manifest.timeline("s-1").unwrap().segments);
        repair(&mut p, issue).unwrap_or_else(|e| panic!("{issue:?}: {e}"));
        let k = p.manifest.pickup(&pickup_of(&p, issue)).unwrap().clone();
        assert_eq!((k.status, proof::place_of(&p.manifest, &k).found), (PickupStatus::Placed, Found::Fix), "{issue:?}");
        assert!(k.history.last().unwrap().what.starts_with("repaired: "), "{:?}", k.history);
        let after = timeline::length(&p.manifest.timeline("s-1").unwrap().segments);
        if issue == Issue::LongPause {
            let cut = (before - after) as f64 / RATE as f64;
            assert!((cut - (pause_seconds - suggest::KEEP_PAUSE_SECONDS)).abs() < 0.01, "the pause is shortened to 2 s: {cut} s cut");
        } else {
            assert_eq!(before, after, "{issue:?} keeps the timing");
        }
    }
    let spike = pickup_of(&p, Issue::NoiseSpike);
    p.apply(Op::SetPickupStatus { pickup: spike.clone(), status: PickupStatus::Verified, reason: String::new(), by: "Listener".into(), at: "t".into() }).unwrap();

    // Scanning the repaired chapter finds none of the repaired ones again, and suggests nothing new.
    let after = suggest::scan(p.root(), &p.manifest, "s-1").unwrap();
    for f in &after.found {
        println!("after repair: {:?} {:.3}: {}", f.issue, f.from as f64 / RATE as f64, f.words);
    }
    for issue in [Issue::Plosive, Issue::NoiseSpike, Issue::Clipping, Issue::LongPause] {
        assert!(!after.found.iter().any(|f| f.issue == issue), "{issue:?} is gone: {:?}", after.found);
    }
    p.apply(Op::Suggest { section: "s-1".into(), edit_revision: after.edit_revision, found: after.found, by: "Scan".into(), at: "t".into() }).unwrap();
    assert_eq!(suggestions(&p).len(), 7);

    // Undoing the last repair takes its fix out, and the pickup asks for attention.
    p.apply(Op::Undo { section: "s-1".into() }).unwrap();
    let pause = p.manifest.pickup(&pickup_of(&p, Issue::LongPause)).unwrap().clone();
    assert!(proof::attention(&p.manifest, &pause).unwrap().contains("its repair is no longer in the chapter"));
    p.apply(Op::Redo { section: "s-1".into() }).unwrap();
    assert_eq!(proof::attention(&p.manifest, p.manifest.pickup(&pickup_of(&p, Issue::LongPause)).unwrap()), None, "redone, it is back");
    // A turn-down taken back on its own (the knock's, verified) asks for listening again too.
    let piece = p.manifest.pickup(&spike).unwrap().suggested.as_ref().unwrap().pieces.iter().find(|id| narrate_core::project::timeline::turned_down(p.manifest.timeline("s-1").unwrap()).contains_key(*id)).cloned().unwrap();
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::UndoRebuild { segment: piece } }).unwrap();
    assert!(proof::attention(&p.manifest, p.manifest.pickup(&spike).unwrap()).unwrap().contains("its repair is no longer in the chapter"));

    // Saved and opened again, the suggestions are as they were; no take changed.
    p.save().unwrap();
    let before = suggestions(&p);
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(suggestions(&p), before);
    assert_eq!(p.manifest.schema, SCHEMA);
    for (path, hash) in &takes {
        assert_eq!(&sha(path), hash, "{} is unchanged", path.display());
    }
}

#[test]
fn a_clean_reading_suggests_nothing() {
    let root = dir("clean");
    let mut p = book(&root);
    let s = scan_and_send(&mut p, "s-2");
    assert!(s.found.is_empty(), "{:?}", s.found);
    assert!(suggestions(&p).is_empty());
}

/// A chapter with more clicks and plosives than one scan suggests: the loudest and strongest are sent, the rest are
/// counted, every other kind is sent whatever there is, and the next scan offers the next ones once some are repaired.
#[test]
fn only_the_loudest_clicks_and_strongest_plosives_are_suggested() {
    let root = dir("too-many");
    let mut p = book(&root);
    // 25 phrases, a click in each pause and a plosive as each phrase starts, each a little louder than the last in an
    // order of its own, so the loudest are spread over the chapter.
    let n = 25;
    let mut x = reading(n, false, 3);
    for (k, &s) in phrase_starts(n, false).iter().enumerate() {
        add_click(&mut x, s + 1.9, 0.02 * 1.12f64.powi((k * 7 % n) as i32));
        add_plosive(&mut x, s, 0.1 * 1.06f64.powi((k * 11 % n) as i32));
    }
    let t = take(&mut p, "s-2", &x);
    let end = timeline::length(&p.manifest.timeline("s-2").unwrap().segments);
    p.apply(Op::Edit { section: "s-2".into(), edit: Edit::Replace { from: 0, to: end, take: t, start: 0, len: x.len() as u64, crossfade: 0 } }).unwrap();

    let of = |s: &suggest::Scan, issue: Issue| s.found.iter().filter(|f| f.issue == issue).map(|f| f.from).collect::<Vec<_>>();
    let all = suggest::scan_all(p.root(), &p.manifest, "s-2").unwrap();
    assert_eq!((all.clicks_left, all.plosives_left), (0, 0));
    assert_eq!((of(&all, Issue::Click).len(), of(&all, Issue::Plosive).len()), (n, n), "each one made is found");

    let s = scan_and_send(&mut p, "s-2");
    assert_eq!((of(&s, Issue::Click).len(), s.clicks_left), (suggest::CLICKS_SENT, n - suggest::CLICKS_SENT));
    assert_eq!((of(&s, Issue::Plosive).len(), s.plosives_left), (suggest::PLOSIVES_SENT, n - suggest::PLOSIVES_SENT));
    assert_eq!(suggestions(&p).len(), s.found.len());
    // Nothing left out is louder (or stronger) than anything sent, by the number in the scan's own words; and the
    // quietest made is left out while the loudest made is sent.
    let measured = |f: &Suggestion| -> i32 {
        let number: i32 = f.words.split_whitespace().find_map(|w| w.parse().ok()).unwrap();
        if f.words.contains(" under ") { -number } else { number }
    };
    for (issue, step) in [(Issue::Click, 7), (Issue::Plosive, 11)] {
        let (sent, left): (Vec<&Suggestion>, Vec<&Suggestion>) = all.found.iter().filter(|f| f.issue == issue).partition(|f| s.found.contains(f));
        let made = |f: &&Suggestion| ((f.from as f64 / RATE as f64 - 0.95) / 2.2) as usize * step % n;
        assert!(left.iter().map(|f| measured(f)).max() <= sent.iter().map(|f| measured(f)).min(), "{issue:?}");
        assert!(left.iter().any(|f| made(f) == 0) && sent.iter().any(|f| made(f) == n - 1), "{issue:?}");
    }

    // Scanning again sends nothing more while those wait.
    scan_and_send(&mut p, "s-2");
    assert_eq!(suggestions(&p).len(), s.found.len());
    // One repaired: the next scan offers the next loudest in its place.
    repair(&mut p, Issue::Click).unwrap();
    let again = scan_and_send(&mut p, "s-2");
    assert_eq!((of(&again, Issue::Click).len(), again.clicks_left), (suggest::CLICKS_SENT, n - suggest::CLICKS_SENT - 1));
    assert_eq!(suggestions(&p).iter().filter(|x| x.0 == Issue::Click).count(), suggest::CLICKS_SENT + 1);
}
