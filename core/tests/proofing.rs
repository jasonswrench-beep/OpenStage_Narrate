//! Checklist 6.07: proofing without automated alignment. The benchmark's two chapters are "recorded" (generated
//! audio, a second per passage; nobody is recorded) with four problems a proof-listener logs by ear: a wrong name, a
//! missing phrase, a line read twice, and a deviation the author accepts. The narrator records and places the fixes
//! through the bounded replacement workflow, the listener verifies them and signs off, a pickup packet is written,
//! and after another edit the signoff no longer stands while every record of the review is kept, also after
//! reopening.

use narrate_core::project::import;
use narrate_core::project::model::*;
use narrate_core::project::packet;
use narrate_core::project::proof::{self, PickupText};
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::Renderer;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 8000;
const R: u64 = RATE as u64;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/proofing").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Sample k of recording n: one 24-bit step per count, so a rendered sample can be traced to its take.
fn tagged(n: u64, k: u64) -> f32 {
    ((n * 1_000_000 + k) as f64 / (1u64 << 23) as f64) as f32
}

fn record(p: &mut Project, section: &str, n: u64, frames: u64) -> String {
    let device = DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    let (id, path) = takes::begin(p, NewTake { kind: TakeKind::Reading, section: Some(section), device, sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &(0..frames).map(|k| tagged(n, k)).collect::<Vec<_>>()).unwrap();
    takes::finish(p, &id, &Finished { frames, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

fn words(text: &str, from: usize, count: usize) -> String {
    text.split_whitespace().skip(from).take(count).collect::<Vec<_>>().join(" ")
}

fn heard(p: &Project, section: &str, from: u64, n: usize) -> Vec<f32> {
    let tl = p.manifest.timeline(section).unwrap();
    let mut out = vec![0f32; n];
    Renderer::new(p.root(), &p.manifest, tl).render(from, &mut out).unwrap();
    out
}

#[test]
fn proofing_two_chapters_by_ear() {
    let root = dir("lamplighter");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/benchmark/the-lamplighters-ledger.md");
    let mut p = Project::create(&root, "Untitled").unwrap();
    let c = import::commit(&mut p, &source, &import::preview(&source).unwrap()).unwrap();
    p.apply(Op::LockRevision { revision: c.revision.clone() }).unwrap();
    let blocks = p.blocks(&c.revision).unwrap();
    let text = |id: &str| blocks.iter().find(|b| b.id == id).unwrap().text.clone();
    let chapter = |name: &str| p.manifest.sections.iter().find(|s| s.spoken_heading == name).unwrap().clone();
    let (one, two) = (chapter("Chapter One"), chapter("Chapter Two"));

    // Each chapter read in one take: a second per passage, its passages marked as the narrator read.
    for (s, n) in [(&one, 1u64), (&two, 2)] {
        let t = record(&mut p, &s.id, n, s.blocks.len() as u64 * R);
        for (i, b) in s.blocks.iter().enumerate() {
            p.apply(Op::AddAnchor { take: t.clone(), block: b.clone(), frame: i as u64 * R }).unwrap();
        }
        p.apply(Op::CreateTimeline { section: s.id.clone(), takes: vec![t] }).unwrap();
    }

    // The second listener, reading along, logs four things by ear.
    let listener = "Second listener";
    let log = |p: &mut Project, section: &Section, position: u64, span: u64, block: usize, kind, replacement: String, note: &str| {
        let b = &section.blocks[block];
        let t = text(b);
        p.apply(Op::AddPickup {
            section: section.id.clone(),
            position,
            span,
            block: None,
            text: PickupText { kind, replacement, context_before: words(&t, 0, 4), context_after: words(&t, 8, 4), note: note.into(), clip: true },
            by: listener.into(),
            at: "2026-11-27T10:00:00Z".into(),
        })
        .unwrap();
        let k = p.manifest.pickups.last().unwrap().clone();
        assert_eq!(k.block.as_deref(), Some(b.as_str()), "the passage is found from where it was heard");
        k.id
    };
    let wrong_name = log(&mut p, &one, 2 * R + 3000, 2400, 2, PickupKind::Misread, "Marisol".into(), "read as \"Marigold\"");
    let missing = log(&mut p, &one, 3 * R + 4000, 0, 3, PickupKind::Omission, words(&text(&one.blocks[3]), 4, 4), "these words were left out");
    let twice = log(&mut p, &two, 2 * R, R, 2, PickupKind::Repetition, String::new(), "the line is read twice; keep the second");
    let deviation = log(&mut p, &two, 4 * R + 2000, 1600, 4, PickupKind::Addition, String::new(), "\"mind you\" added after the line");
    assert_eq!(proof::queue(&p.manifest, None, &[PickupStatus::Open], &[]).len(), 4);
    assert_eq!(p.manifest.pickup(&missing).unwrap().text_revision.as_deref(), Some(c.revision.as_str()), "tied to the locked text");

    // The author accepts the deviation, with a reason.
    p.apply(Op::SetPickupStatus { pickup: deviation.clone(), status: PickupStatus::Accepted, reason: "The author likes it: it is in character.".into(), by: "Author".into(), at: "2026-11-27T11:00:00Z".into() }).unwrap();

    // The narrator records the two fixes as pickups and places them as bounded replacements; the repeated line is
    // cut. Each placement is one journal line with its edit.
    let fix_name = record(&mut p, &one.id, 3, R + R / 2);
    let fix_missing = record(&mut p, &one.id, 4, R);
    let at = "2026-11-27T12:00:00Z";
    for (k, t) in [(&wrong_name, &fix_name), (&missing, &fix_missing)] {
        p.apply(Op::PickupRecorded { pickup: k.clone(), take: t.clone(), by: "Narrator".into(), at: at.into() }).unwrap();
    }
    let pos = |p: &Project, k: &str| proof::place_of(&p.manifest, p.manifest.pickup(k).unwrap()).position.unwrap();
    let a = pos(&p, &wrong_name);
    // The name and its phrase (0.3 s) replaced by the pickup's reading of it, 0.1 s longer.
    p.apply(Op::PlacePickup { pickup: wrong_name.clone(), edit: Edit::Replace { from: a, to: a + 2400, take: fix_name.clone(), start: 2000, len: 3200, crossfade: 0 }, by: "Narrator".into(), at: at.into() }).unwrap();
    let b = pos(&p, &missing);
    assert_eq!(b, 3 * R + 4000 + 800, "the later pickup moved with the longer replacement before it");
    p.apply(Op::PlacePickup { pickup: missing.clone(), edit: Edit::Insert { at: b, take: fix_missing.clone(), start: 1000, len: 5000, crossfade: 0 }, by: "Narrator".into(), at: at.into() }).unwrap();
    let d = pos(&p, &twice);
    p.apply(Op::PlacePickup { pickup: twice.clone(), edit: Edit::Delete { from: d, to: d + R }, by: "Editor".into(), at: at.into() }).unwrap();

    // The listener hears each fix in place: the chapter holds the pickup's own samples there.
    let check_fix = |p: &Project, section: &str, at: u64, n: u64, from: u64, len: usize| {
        let h = heard(p, section, at + 100, len - 200);
        assert!(h.iter().enumerate().all(|(i, x)| *x == tagged(n, from + 100 + i as u64)), "the fix is heard where the pickup now is");
    };
    check_fix(&p, &one.id, pos(&p, &wrong_name), 3, 2000, 3200);
    check_fix(&p, &one.id, pos(&p, &missing), 4, 1000, 5000);
    let after_cut = heard(&p, &two.id, d + 100, 100);
    assert!(after_cut.iter().enumerate().all(|(i, x)| *x == tagged(2, d + R + 100 + i as u64)), "the second reading follows straight on");
    for k in [&wrong_name, &missing, &twice] {
        p.apply(Op::SetPickupStatus { pickup: k.clone(), status: PickupStatus::Verified, reason: String::new(), by: listener.into(), at: "2026-11-27T13:00:00Z".into() }).unwrap();
        assert_eq!(proof::attention(&p.manifest, p.manifest.pickup(k).unwrap()), None);
    }
    assert!(proof::queue(&p.manifest, None, &[PickupStatus::Open, PickupStatus::Recorded, PickupStatus::Placed], &[]).is_empty(), "nothing left to deal with");

    // The pickup packet: four rows, exact places, words to read with their context, clips.
    let out = root.join("exports/pickups-1");
    let files = packet::write(p.root(), &p.manifest, &[], &out).unwrap();
    assert_eq!(files.iter().filter(|f| f.starts_with("clips/")).count(), 4);
    let csv = String::from_utf8(std::fs::read(out.join("pickups.csv")).unwrap()).unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').trim_end().split("\r\n").collect();
    assert_eq!(lines.len(), 5, "a header and four pickups");
    assert!(lines[0].starts_with("pickup,chapter number,chapter,file"));
    let row = lines.iter().find(|l| l.starts_with(&format!("{wrong_name},"))).unwrap();
    assert!(row.contains(&format!(",{},{},8000,its fix,", packet::timecode(pos(&p, &wrong_name), RATE), pos(&p, &wrong_name))), "{row}");
    assert!(row.contains(",Marisol,") && row.contains(",verified,"), "{row}");
    let list = std::fs::read_to_string(out.join("pickups.txt")).unwrap();
    assert!(list.contains("Reason: The author likes it: it is in character.") && list.contains("Chapter Two"), "{list}");
    let clip = wav::read(&out.join(format!("clips/{wrong_name}.wav"))).unwrap();
    assert_eq!(clip.frames(), pos(&p, &wrong_name) + 2400 + 3 * R, "three seconds after; before, back to the chapter's start (it is 2.4 s in)");
    let late = wav::read(&out.join(format!("clips/{twice}.wav"))).unwrap();
    assert_eq!(late.frames(), 2 * R + R + 3 * R, "from the start (it is 2 s in) to three seconds past its one-second span");
    assert!(packet::write(p.root(), &p.manifest, &[], &out).is_err(), "never written over an earlier packet");

    // Signoffs: both chapters and the book, with the accepted deviation and its reason standing.
    for s in [&one, &two] {
        p.apply(Op::SignOff { section: Some(s.id.clone()), by: listener.into(), role: "proof-listener".into(), approved: true, notes: String::new(), at: "2026-11-27T14:00:00Z".into() }).unwrap();
    }
    p.apply(Op::SignOff { section: None, by: "Author".into(), role: "rights holder".into(), approved: true, notes: "Approved for mastering.".into(), at: "2026-11-27T15:00:00Z".into() }).unwrap();
    assert_eq!(proof::signoff_state(&p.manifest, Some(&two.id)).latest.unwrap().deviations, vec![deviation.clone()]);
    assert!(proof::signoff_state(&p.manifest, None).stale.is_none());

    // Another edit in chapter one: its approval and the book's no longer stand; chapter two's does.
    p.apply(Op::Edit { section: one.id.clone(), edit: Edit::Gain { from: 0, to: R, gain_db: -1.0 } }).unwrap();
    assert!(proof::signoff_state(&p.manifest, Some(&one.id)).stale.unwrap().contains("Chapter One has been edited since it was signed off"));
    assert!(proof::signoff_state(&p.manifest, None).stale.is_some());
    assert!(proof::signoff_state(&p.manifest, Some(&two.id)).stale.is_none());
    let history_before: Vec<Vec<PickupEvent>> = p.manifest.pickups.iter().map(|k| k.history.clone()).collect();

    // Everything survives the program stopping without a save.
    let signoffs = p.manifest.signoffs.clone();
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(p.manifest.signoffs, signoffs, "every signoff kept as it was");
    assert_eq!(p.manifest.pickups.iter().map(|k| k.history.clone()).collect::<Vec<_>>(), history_before, "and every pickup's history");
    let dev = p.manifest.pickup(&deviation).unwrap();
    assert_eq!((dev.status, dev.resolution.as_str()), (PickupStatus::Accepted, "The author likes it: it is in character."), "the deviation is preserved");
    let name = p.manifest.pickup(&wrong_name).unwrap();
    let steps: Vec<&str> = name.history.iter().map(|e| e.what.as_str()).collect();
    assert_eq!(steps[0], "logged (misread)");
    assert!(steps[1].starts_with("recorded in take") && steps[2].starts_with("placed: Replace") && steps[3].starts_with("verified"), "{steps:?}");
    assert!(proof::signoff_state(&p.manifest, Some(&one.id)).stale.is_some(), "and the signoff is still known to be out of date");
}
