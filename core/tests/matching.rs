//! Checklist 7b.08 in the engine: a pickup recorded another day is matched in tone and level to the audio around its
//! joins, as one edit that keeps the take untouched, survives reopening and is taken back exactly; and a session
//! whose room tone differs from the rest of the chapter is warned about. The audio is generated (a voice-like tone in
//! syllables, room noise); nobody is recorded.

use narrate_core::eq::Eq;
use narrate_core::project::model::*;
use narrate_core::project::proof::{self, Found, PickupText};
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::Renderer;
use narrate_core::sessions;
use narrate_core::tonematch;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;
const R: usize = RATE as usize;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/matching").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

/// Uniform noise at `rms`; with `warm`, most of it below a few hundred hertz (a fan, a different room).
fn room(seed: u32, rms: f64, warm: bool) -> impl FnMut() -> f64 {
    let mut s = seed;
    let mut low = 0.0;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        let white = ((s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0) * 3f64.sqrt();
        if warm {
            low += 0.02 * (white - low);
            rms * (0.3 * white + 6.0 * low)
        } else {
            rms * white
        }
    }
}

/// `pause` seconds of room, then `phrases` phrases of 1.6 s with 0.4 s pauses, then `pause` seconds of room: a voice
/// gliding about 140 Hz (20 harmonics, in syllables), its pitch varied by `seed` so each reading is its own words.
fn reading(phrases: usize, pause: f64, seed: u64, mut noise: impl FnMut() -> f64) -> Vec<f64> {
    let lead = (pause * RATE as f64) as usize;
    let n = 2 * lead + phrases * 2 * R - (0.4 * RATE as f64) as usize;
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let speaking = i >= lead && i < n - lead && ((i - lead) % (2 * R)) < (1.6 * RATE as f64) as usize;
            let t = i as f64 / RATE as f64;
            let f = 140.0 * (1.0 + 0.15 * (2.0 * std::f64::consts::PI * (0.7 + seed as f64 * 0.13) * t).sin());
            phase += 2.0 * std::f64::consts::PI * f / RATE as f64;
            let v = if speaking {
                let u = ((i - lead) % (2 * R)) as f64 / RATE as f64;
                let swell = (std::f64::consts::PI * (u % 0.25) / 0.25).sin().powi(2);
                0.05 * swell * (1..=20).map(|h| (h as f64 * phase).sin() / h as f64).sum::<f64>()
            } else {
                0.0
            };
            v + noise()
        })
        .collect()
}

/// The same voice another day: `db` quieter, warmer (+5 dB below about 180 Hz) and duller (−4 dB of presence).
fn another_day(x: &[f64], db: f64) -> Vec<f64> {
    let day = [EqBand { shape: EqShape::LowShelf, hz: 180.0, gain_db: 5.0, q: 1.0 }, EqBand { shape: EqShape::Peak, hz: 2800.0, gain_db: -4.0, q: 1.0 }];
    let mut e = Eq::new(&day, RATE).unwrap();
    x.iter().map(|&v| e.run(v) * 10f64.powf(-db / 20.0)).collect()
}

fn take(p: &mut Project, samples: &[f64], started: &str) -> String {
    let (id, path) = takes::begin(p, NewTake { kind: TakeKind::Reading, section: Some("s-1"), device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    let x: Vec<f32> = samples.iter().map(|&v| v as f32).collect();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &x).unwrap();
    takes::finish(p, &id, &Finished { frames: x.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    let (id2, started) = (id.clone(), started.to_string());
    p.commit_direct(move |m| {
        m.takes.iter_mut().find(|t| t.id == id2).unwrap().started = started;
        Ok(())
    })
    .unwrap();
    id
}

/// A chapter read one evening (ten phrases in a quiet room), and a pickup for its fifth phrase recorded the next
/// day, placed over it as a narrator would place it: logged, recorded, placed with its own room either side.
/// With `next_day` false the pickup is from the same evening, the same voice and room.
fn book(root: &Path, next_day: bool) -> (Project, String) {
    let mut p = Project::create(root, "Book").unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "Chapter One".into(), retail_title: "Chapter One".into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let main = take(&mut p, &reading(10, 1.0, 1, room(7, 0.0003, false)), "2026-12-18T18:00:00Z");
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![main] }).unwrap();
    // The fifth phrase runs from 1 + 4 × 2 = 9 s for 1.6 s; the pickup replaces 8.6 s to 11 s (its pauses with it).
    let (from, to) = ((8.6 * RATE as f64) as u64, (11.0 * RATE as f64) as u64);
    p.apply(Op::AddPickup {
        section: "s-1".into(),
        position: 9 * R as u64,
        span: (1.6 * RATE as f64) as u64,
        block: None,
        text: PickupText { kind: PickupKind::Misread, replacement: "the right words".into(), context_before: String::new(), context_after: String::new(), note: String::new(), clip: false },
        by: "Listener".into(),
        at: "2026-12-18T20:00:00Z".into(),
    })
    .unwrap();
    let k = p.manifest.pickups.last().unwrap().id.clone();
    let fix = if next_day { another_day(&reading(1, 0.4, 2, room(9, 0.0009, true)), 4.0) } else { reading(1, 0.4, 2, room(9, 0.0003, false)) };
    let started = if next_day { "2026-12-19T20:00:00Z" } else { "2026-12-18T18:30:00Z" };
    let t = take(&mut p, &fix, started);
    p.apply(Op::PickupRecorded { pickup: k.clone(), take: t.clone(), by: "Narrator".into(), at: started.into() }).unwrap();
    p.apply(Op::PlacePickup { pickup: k.clone(), edit: Edit::Replace { from, to, take: t, start: 0, len: fix.len() as u64, crossfade: 480 }, by: "Narrator".into(), at: started.into() }).unwrap();
    p.save().unwrap();
    (p, k)
}

fn render(p: &Project, from: u64, to: u64) -> Vec<f32> {
    let tl = p.manifest.timeline("s-1").unwrap();
    let mut r = Renderer::new(p.root(), &p.manifest, tl);
    let mut out = vec![0f32; (to - from) as usize];
    r.render(from, &mut out).unwrap();
    out
}

fn whole(p: &Project) -> Vec<f32> {
    let n = narrate_core::project::timeline::length(&p.manifest.timeline("s-1").unwrap().segments);
    render(p, 0, n)
}

fn sha(path: &Path) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(std::fs::read(path).unwrap()))
}

#[test]
fn a_pickup_from_another_day_is_matched_to_the_audio_around_it() {
    let root = dir("another-day");
    let (mut p, k) = book(&root, true);
    let pickup_take = p.manifest.pickup(&k).unwrap().take.clone().unwrap();
    let take_file = root.join(&p.manifest.takes.iter().find(|t| t.id == pickup_take).unwrap().file);
    let take_sha = sha(&take_file);

    // The sessions: the evening's reading, and the next day's pickup, whose room is louder and warmer.
    let rooms = sessions::compare(p.root(), &p.manifest, "s-1").unwrap();
    assert_eq!(rooms.len(), 2, "{rooms:?}");
    assert!(rooms[0].main && !rooms[1].main);
    let next = &rooms[1];
    let w = next.warning.as_deref().unwrap_or_else(|| panic!("the pickup's session is warned about: {next:?}"));
    assert!(w.contains("louder than session 1's") && w.contains("sounds different"), "{w}");
    eprintln!("session 2: room tone {:+.1} dB against session 1, {:+.1} dB around {} Hz; {w}", next.level_diff_db.unwrap(), next.character_diff_db.unwrap(), next.character_hz.unwrap());

    // The match: measured, then applied as one edit.
    let found = tonematch::scan(p.root(), &p.manifest, "s-1").unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let pm = &found[0];
    assert_eq!(pm.pickup, k);
    assert!(pm.matched.is_none());
    let s = pm.suggestion.as_ref().unwrap_or_else(|| panic!("{:?}", pm.refusal));
    eprintln!("suggested: level {:+.1} dB, {}; tone before {:?}, after {:?}; level before {:+.2} dB", s.gain_db, narrate_core::eq::words(&s.eq), s.tone_before_db.iter().map(|d| (d * 10.0).round() / 10.0).collect::<Vec<_>>(), s.tone_after_db.iter().map(|d| (d * 100.0).round() / 100.0).collect::<Vec<_>>(), s.level_before_db);
    assert!(s.tone_before_db.iter().any(|d| d.abs() > 3.0), "{s:?}");
    assert!(s.tone_after_db.iter().all(|d| d.abs() < 1.0), "{s:?}");
    assert!(s.gain_db > 1.0, "the pickup is brought up: {s:?}");
    let before_match = whole(&p);
    let revision = p.manifest.timeline("s-1").unwrap().revision;
    p.apply(Op::Edit { section: "s-1".into(), edit: tonematch::edit(pm).unwrap() }).unwrap();
    p.save().unwrap();
    let tl = p.manifest.timeline("s-1").unwrap();
    assert_eq!(tl.revision, revision + 1, "one edit");
    assert!(tl.undo.last().unwrap().label.starts_with("Match 0:08.6 to 0:11.0 to the audio around it"), "{}", tl.undo.last().unwrap().label);
    assert_eq!(proof::place_of(&p.manifest, p.manifest.pickup(&k).unwrap()).found, Found::Fix, "the pickup's fix is still found");
    assert_eq!(sha(&take_file), take_sha, "the take is untouched");

    // Measured again from the chapter as it now is: it matches, and nothing more is suggested.
    let again = tonematch::scan(p.root(), &p.manifest, "s-1").unwrap();
    assert_eq!(again[0].matched.as_ref().map(|t| t.pickup.as_str()), Some(k.as_str()));
    let after = whole(&p);
    let speech_db = |x: &[f32]| {
        let loud: Vec<f64> = x.chunks(R / 50).map(|c| c.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / c.len() as f64).filter(|&ms| ms > 1e-5).collect();
        10.0 * (loud.iter().sum::<f64>() / loud.len() as f64).log10()
    };
    let (pa, pb) = ((9.0 * RATE as f64) as usize, (10.6 * RATE as f64) as usize);
    let (around, pickup_before, pickup_after) = (speech_db(&after[7 * R..(8.6 * RATE as f64) as usize]), speech_db(&before_match[pa..pb]), speech_db(&after[pa..pb]));
    eprintln!("speech: around {around:.2} dB; the pickup {pickup_before:.2} dB before the match, {pickup_after:.2} dB after");
    // It was 4 dB quieter but warmer, and most of a voice's energy is low, so its speech was about 1 dB under.
    assert!((pickup_before - around).abs() > 0.8, "{pickup_before} against {around}");
    assert!((pickup_after - around).abs() < 0.5, "{pickup_after} against {around}");
    // Outside the match and its joins' crossfades, nothing changed.
    let j = 480;
    assert_eq!(&after[..(8.6 * RATE as f64) as usize - j], &before_match[..(8.6 * RATE as f64) as usize - j]);
    assert_eq!(&after[11 * R + j..], &before_match[11 * R + j..]);

    // A frame sounds the same rendered alone, in short pieces from anywhere, or with the whole chapter.
    for (from, len) in [(9 * R, 4800), (9 * R + 777, 333), (10 * R + 1, 48000), (8 * R, 2 * R)] {
        assert_eq!(render(&p, from as u64, (from + len) as u64), after[from..from + len], "from {from}");
    }
    let mut r = Renderer::new(p.root(), &p.manifest, p.manifest.timeline("s-1").unwrap());
    let mut pieces = Vec::new();
    let mut at = 0;
    while at < after.len() {
        let n = 1000.min(after.len() - at);
        let mut b = vec![0f32; n];
        r.render(at as u64, &mut b).unwrap();
        pieces.extend(b);
        at += n;
    }
    assert_eq!(pieces, after, "rendered a piece at a time, as listening does");

    // Reopened, the match is still there; undo and redo; then taken back on its own, exactly.
    drop(p);
    let (mut p, _) = Project::open(&root).unwrap();
    assert_eq!(whole(&p), after);
    p.apply(Op::Undo { section: "s-1".into() }).unwrap();
    assert_eq!(whole(&p), before_match);
    p.apply(Op::Redo { section: "s-1".into() }).unwrap();
    assert_eq!(whole(&p), after);
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Match { from: pm.from, to: pm.to, tone: None } }).unwrap();
    assert_eq!(p.manifest.timeline("s-1").unwrap().undo.last().unwrap().label, "Take back the match, 0:08.6 to 0:11.0");
    let back = whole(&p);
    assert_eq!(&back[..(8.6 * RATE as f64) as usize - j], &before_match[..(8.6 * RATE as f64) as usize - j]);
    assert_eq!(&back[(8.6 * RATE as f64) as usize + j..11 * R - j], &before_match[(8.6 * RATE as f64) as usize + j..11 * R - j], "the pickup sounds as it did");
    assert_eq!(proof::place_of(&p.manifest, p.manifest.pickup(&k).unwrap()).found, Found::Fix);
    assert_eq!(sha(&take_file), take_sha);

    // A match out of range is refused in words.
    let bad = Edit::Match { from: pm.from, to: pm.to, tone: Some(ToneMatch { pickup: k.clone(), gain_db: 30.0, eq: vec![] }) };
    assert!(p.apply(Op::Edit { section: "s-1".into(), edit: bad }).unwrap_err().contains("up to"));
}

#[test]
fn a_pickup_from_the_same_session_needs_nothing_and_is_not_warned_about() {
    let root = dir("same-session");
    let (p, _) = book(&root, false);
    let rooms = sessions::compare(p.root(), &p.manifest, "s-1").unwrap();
    assert_eq!(rooms.len(), 1, "one session: {rooms:?}");
    assert!(rooms[0].main && rooms[0].warning.is_none() && rooms[0].room_db.is_some(), "{rooms:?}");
    let found = tonematch::scan(p.root(), &p.manifest, "s-1").unwrap();
    let s = found[0].suggestion.as_ref().unwrap();
    eprintln!("same session: level {:+.1} dB, {}", s.gain_db, narrate_core::eq::words(&s.eq));
    assert!(s.gain_db.abs() < 1.0 && s.eq.iter().all(|b| b.gain_db.abs() < 2.0), "{s:?}");
}
