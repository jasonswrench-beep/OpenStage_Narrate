//! Phase 07 in the engine: the asset list (7.04) and splitting long sections (7.05). The audio is generated; nobody
//! is recorded.

use narrate_core::profile::{Comparator, Profile};
use narrate_core::project::assets::{self, Group, Ready};
use narrate_core::project::masters;
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::timeline::Edit;
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::wav::{self, WavFormat};
use std::path::{Path, PathBuf};

const RATE: u32 = 8000;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/assets").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device() -> DeviceInfo {
    DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

/// Speech-like audio: phrases of tone with quiet pauses, `secs` long.
fn reading(secs: u64) -> Vec<f32> {
    (0..secs * RATE as u64)
        .map(|k| {
            let t = k % (5 * RATE as u64);
            let noise = ((k.wrapping_mul(2654435761) >> 7) % 1000) as f32 / 1000.0 - 0.5;
            if t < 4 * RATE as u64 { 0.1 * ((k as f32) * 0.05).sin() } else { 0.0005 * noise }
        })
        .collect()
}

/// Records a take for a section and gives the section an edit of it.
fn record(p: &mut Project, section: &str, secs: u64) -> String {
    let samples = reading(secs);
    let (take, path) = takes::begin(p, NewTake { kind: TakeKind::Reading, section: Some(section), device: device(), sample_rate: RATE, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &samples).unwrap();
    takes::finish(p, &take, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    p.apply(Op::CreateTimeline { section: section.into(), takes: vec![take.clone()] }).unwrap();
    p.save().unwrap();
    take
}

/// Opening credits, two chapters, closing credits and a retail sample, each recorded and mastered.
fn package(root: &Path) -> Project {
    let mut p = Project::create(root, "The Lamplighter's Ledger").unwrap();
    p.apply(Op::SetDetails { title: "The Lamplighter's Ledger".into(), author: "A. Writer".into(), narrator: "N. Reader".into(), copyright: String::new() }).unwrap();
    p.commit_direct(|m| {
        for (role, h) in [
            (SectionRole::OpeningCredits, "Opening Credits"),
            (SectionRole::Chapter, "Chapter One"),
            (SectionRole::Chapter, "Chapter Two"),
            (SectionRole::ClosingCredits, "Closing Credits"),
            (SectionRole::RetailSample, "Retail Sample"),
        ] {
            let id = m.new_id("s");
            m.sections.push(Section { id, role, spoken_heading: h.into(), retail_title: h.into(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
    for (id, secs) in ids.iter().zip([10, 40, 30, 8, 20]) {
        record(&mut p, id, secs);
        masters::render(&mut p, id).unwrap();
    }
    p
}

fn confirm_all(p: &mut Project) {
    for item in [AssetCheck::Credits, AssetCheck::Cover, AssetCheck::FileNames, AssetCheck::SampleContent, AssetCheck::ContinuationHeadings] {
        p.apply(Op::ConfirmAsset { item, by: "Proof listener".into(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
    }
    p.save().unwrap();
}

/// The ACX profile with a shorter file limit, so a split can be tested without hours of audio.
fn short_files(minutes: f64) -> Profile {
    let mut p = Profile::acx().custom_copy("test: short files");
    p.rules.iter_mut().find(|r| r.id == "acx.file.duration").unwrap().comparator = Comparator::AtMost { value: minutes };
    p
}

#[test]
fn a_complete_package_in_listening_order_needs_its_confirmations() {
    let root = dir("complete");
    let mut p = package(&root);
    let acx = Profile::acx();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.problems.is_empty(), "{:?}", list.problems);
    let names: Vec<&str> = list.listening.iter().map(|a| a.parts[0].file_name.as_str()).collect();
    assert_eq!(names, ["01 Opening Credits", "02 Chapter One", "03 Chapter Two", "04 Closing Credits"]);
    assert_eq!(list.listening[0].group, Group::OpeningCredits);
    assert_eq!(list.samples.len(), 1);
    assert_eq!(list.samples[0].parts[0].seconds, 20.0);
    assert!(list.listening.iter().all(|a| matches!(a.ready, Ready::Current(_))));
    // Four things to confirm (no split, so not the continuation headings), none yet: not ready.
    assert_eq!(list.confirmations.len(), 4);
    assert!(!list.ready());

    confirm_all(&mut p);
    let list = assets::build(&p.manifest, &acx).unwrap();
    // Everything confirmed, but the book is not signed off: the spoken headings and the sound are not settled.
    assert_eq!(list.book_signoff.as_deref(), Some("the book has not been signed off"));
    assert!(!list.ready());
    let sign = |p: &mut Project, approved: bool| {
        p.apply(Op::SignOff { section: None, by: "Proof listener".into(), role: "proofer".into(), approved, notes: String::new(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
        p.save().unwrap();
    };
    sign(&mut p, false);
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.book_signoff.as_deref().is_some_and(|w| w.contains("needing work")), "{:?}", list.book_signoff);
    sign(&mut p, true);
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.ready(), "{:?} {:?}", list.confirmations, list.book_signoff);

    // Re-mastering a chapter leaves the credits confirmed; a changed opening credits master does not. The edit
    // leaves the book's signoff behind, and says why.
    p.apply(Op::Edit { section: "s-2".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -1.0 } }).unwrap();
    p.save().unwrap();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.problems.iter().any(|w| w.contains("Chapter One has changed since it was mastered")), "{:?}", list.problems);
    masters::render(&mut p, "s-2").unwrap();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.book_signoff.as_deref().is_some_and(|w| w.starts_with("the book's signoff no longer stands") && w.contains("edited since")), "{:?}", list.book_signoff);
    assert!(!list.ready());
    sign(&mut p, true);
    assert!(assets::build(&p.manifest, &acx).unwrap().ready());
    p.apply(Op::Edit { section: "s-1".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -1.0 } }).unwrap();
    masters::render(&mut p, "s-1").unwrap();
    let list = assets::build(&p.manifest, &acx).unwrap();
    let credits = list.confirmations.iter().find(|c| c.item == AssetCheck::Credits).unwrap();
    assert!(credits.by.is_none() && credits.out_of_date);
    assert!(list.confirmations.iter().find(|c| c.item == AssetCheck::Cover).unwrap().by.is_some());
}

#[test]
fn what_stops_delivery_is_said_in_words() {
    let root = dir("problems");
    let mut p = package(&root);
    let acx = Profile::acx();
    // The sample is made from the checkpoint take, and is too long; the closing credits are lost; Chapter Two is
    // moved before the opening credits.
    let sample_take = p.manifest.timeline("s-5").map(|t| match &t.segments[0].source {
        Source::Take { take, .. } => take.clone(),
        Source::Silence => unreachable!(),
    });
    p.apply(Op::SetCheckpoint { take: sample_take.unwrap(), checkpoint: Some(Checkpoint { review: Review::Approved, notes: String::new() }) }).unwrap();
    p.apply(Op::SetRole { section: "s-4".into(), role: SectionRole::BackMatter }).unwrap();
    p.apply(Op::MoveSection { section: "s-3".into(), to: 0 }).unwrap();
    p.apply(Op::Rename { section: "s-2".into(), spoken_heading: None, retail_title: None, file_name: Some("01 Chapter Two".into()) }).unwrap();
    p.save().unwrap();
    let words = assets::build(&p.manifest, &acx).unwrap().problems.join("\n");
    assert!(words.contains("there are no closing credits"), "{words}");
    assert!(words.contains("representative checkpoint"), "{words}");
    assert!(words.contains("would sort after"), "{words}");
    assert!(words.contains("two files are named"), "{words}");

    let mut strict = Profile::acx().custom_copy("test: short sample");
    strict.rules.iter_mut().find(|r| r.id == "acx.book.sample").unwrap().comparator = Comparator::AtMost { value: 0.25 };
    let words = assets::build(&p.manifest, &strict).unwrap().problems.join("\n");
    assert!(words.contains("the retail sample is 0.3 minutes; it must be 0.2 or less"), "{words}");
}

#[test]
fn a_long_section_is_split_at_pauses_without_touching_its_master() {
    let root = dir("split");
    let mut p = package(&root);
    // Files of at most half a minute: Chapter One (40 s) needs splitting, nothing else does.
    let profile = short_files(0.5);
    let list = assets::build(&p.manifest, &profile).unwrap();
    assert!(list.problems.iter().any(|w| w.contains("02 Chapter One is 0.7 minutes, over the 0.5-minute limit")), "{:?}", list.problems);
    assert!(assets::suggest_split(&p, "s-3", &profile).unwrap().is_empty());

    let suggested = assets::suggest_split(&p, "s-2", &profile).unwrap();
    assert_eq!(suggested.len(), 1);
    let s = &suggested[0];
    assert_eq!(s.point.heading, "Chapter One, continued");
    let (a, b) = s.pause.expect("a pause was found");
    assert!(a <= s.point.at && s.point.at <= b);
    // The pause is one of the quiet stretches (the last second of every five).
    assert!(s.point.at % (5 * RATE as u64) >= 4 * RATE as u64, "split at {}", s.point.at);

    // A heading is required; then the parts are previewed, each under the limit, and the master stays whole.
    assert!(p.apply(Op::SetSplit { section: "s-2".into(), points: vec![SplitPoint { at: s.point.at, heading: " ".into() }] }).is_err());
    let master_before = p.manifest.latest_master("s-2").unwrap().clone();
    p.apply(Op::SetSplit { section: "s-2".into(), points: vec![s.point.clone()] }).unwrap();
    p.save().unwrap();
    let list = assets::build(&p.manifest, &profile).unwrap();
    assert!(list.problems.is_empty(), "{:?}", list.problems);
    let ch1 = list.listening.iter().find(|a| a.section == "s-2").unwrap();
    let names: Vec<&str> = ch1.parts.iter().map(|x| x.file_name.as_str()).collect();
    assert_eq!(names, ["02 Chapter One part 1", "02 Chapter One part 2"]);
    assert_eq!(ch1.parts[1].heading.as_deref(), Some("Chapter One, continued"));
    assert!(ch1.parts.iter().all(|x| x.seconds <= 30.0));
    assert_eq!(ch1.parts[0].seconds + ch1.parts[1].seconds, 40.0);
    assert_eq!(p.manifest.latest_master("s-2").unwrap(), &master_before);
    assert!(matches!(ch1.ready, Ready::Current(_)));
    // The headings are one more thing to confirm by listening.
    assert!(list.confirmations.iter().any(|c| c.item == AssetCheck::ContinuationHeadings && c.by.is_none()));

    // After an edit, the split points need checking again.
    p.apply(Op::Edit { section: "s-2".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -1.0 } }).unwrap();
    masters::render(&mut p, "s-2").unwrap();
    let list = assets::build(&p.manifest, &profile).unwrap();
    assert!(list.problems.iter().any(|w| w.contains("edited after its split points were set")), "{:?}", list.problems);
}

#[test]
fn a_cover_is_checked_from_its_bytes_and_its_confirmation_follows_it() {
    let root = dir("cover");
    let mut p = package(&root);
    let acx = Profile::acx();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.warnings.iter().any(|w| w.contains("no cover picture")), "{:?}", list.warnings);
    // A 1600 x 2400 CMYK JPEG: not square, too small, not RGB. Each stops the package; that it
    // does not say its resolution is a warning.
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x14, 8];
    b.extend(2400u16.to_be_bytes());
    b.extend(1600u16.to_be_bytes());
    b.push(4);
    b.extend([0u8; 12]);
    assets::set_cover(&mut p, &b, "front.jpg").unwrap();
    assert_eq!(p.manifest.cover.as_ref().unwrap().file, "references/cover 1.jpg");
    let list = assets::build(&p.manifest, &acx).unwrap();
    let w = list.problems.join("\n");
    assert!(list.problems.len() == 3 && w.contains("not square") && w.contains("smaller than 2400") && w.contains("CMYK"), "{w}");
    assert!(list.warnings.len() == 1 && list.warnings[0].contains("does not say its resolution"), "{:?}", list.warnings);
    assert!(!list.ready());
    assert_eq!(list.cover.iter().filter(|f| f.status == narrate_core::report::Status::ReviewRequired).count(), acx.cover.as_ref().unwrap().look.len());

    // The cover confirmation stands for this picture only.
    p.apply(Op::ConfirmAsset { item: AssetCheck::Cover, by: "Rights holder".into(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
    assert!(assets::build(&p.manifest, &acx).unwrap().confirmations.iter().any(|c| c.item == AssetCheck::Cover && c.by.is_some()));
    let mut good = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\0\x01\x02\x01\x01\x2C\x01\x2C\0\0\xFF\xC0\x00\x11\x08".to_vec();
    good.extend(2400u16.to_be_bytes());
    good.extend(2400u16.to_be_bytes());
    good.push(3);
    good.extend([0u8; 9]);
    assets::set_cover(&mut p, &good, "front v2.jpg").unwrap();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.warnings.is_empty(), "{:?}", list.warnings);
    let c = list.confirmations.iter().find(|c| c.item == AssetCheck::Cover).unwrap();
    assert!(c.by.is_none() && c.out_of_date);
    assert!(root.join("references/cover 1.jpg").exists(), "the first picture is kept");

    // Taken out of the package, a cover no longer stops it; the picture stays in the project.
    assert!(list.problems.is_empty(), "{:?}", list.problems);
    p.apply(Op::SetCover { cover: None }).unwrap();
    let list = assets::build(&p.manifest, &acx).unwrap();
    assert!(list.cover.is_empty() && list.problems.is_empty() && list.warnings[0].contains("no cover picture"));
    assert!(root.join("references/cover 2.jpg").exists());
}

#[test]
fn the_copyright_line_is_kept_and_the_credits_are_heard_again_when_it_changes() {
    let root = dir("copyright");
    let mut p = package(&root);
    let acx = Profile::acx();
    let details = |copyright: &str| Op::SetDetails { title: "The Lamplighter's Ledger".into(), author: "A. Writer".into(), narrator: "N. Reader".into(), copyright: copyright.into() };
    let credits = |p: &Project| assets::build(&p.manifest, &acx).unwrap().confirmations.into_iter().find(|c| c.item == AssetCheck::Credits).unwrap();
    let cover = |p: &Project| assets::build(&p.manifest, &acx).unwrap().confirmations.into_iter().find(|c| c.item == AssetCheck::Cover).unwrap();
    p.apply(Op::ConfirmAsset { item: AssetCheck::Credits, by: "Proof listener".into(), at: "2026-12-09T12:00:00Z".into() }).unwrap();
    p.apply(Op::ConfirmAsset { item: AssetCheck::Cover, by: "Rights holder".into(), at: "2026-12-09T12:00:00Z".into() }).unwrap();
    assert!(credits(&p).by.is_some());

    // Saving the details again with no copyright line changes nothing a person confirmed.
    p.apply(details("  ")).unwrap();
    assert_eq!(p.manifest.copyright, "");
    assert!(credits(&p).by.is_some());

    // A copyright line is said in the closing credits, so they are listened to again; the cover does not show it.
    p.apply(details("  Copyright 2026 by A. Writer ")).unwrap();
    assert_eq!(p.manifest.copyright, "Copyright 2026 by A. Writer");
    let c = credits(&p);
    assert!(c.by.is_none() && c.out_of_date);
    assert!(cover(&p).by.is_some());
    p.save().unwrap();
    drop(p);
    let (p, _) = Project::open(&root).unwrap();
    assert_eq!(p.manifest.copyright, "Copyright 2026 by A. Writer");
    assert_eq!(p.manifest.schema, SCHEMA);
}

#[test]
fn a_change_journalled_before_the_copyright_field_still_reads() {
    let op: Op = serde_json::from_str(r#"{"op":"set_details","title":"T","author":"A","narrator":"N"}"#).unwrap();
    assert_eq!(op, Op::SetDetails { title: "T".into(), author: "A".into(), narrator: "N".into(), copyright: String::new() });
}

#[test]
fn the_sample_is_listened_to_again_when_a_chapter_it_shares_takes_with_changes() {
    let root = dir("sample");
    let mut p = package(&root);
    let acx = Profile::acx();
    // The sample is cut from Chapter One's take.
    let ch1_take = p.manifest.takes.iter().find(|t| t.section.as_deref() == Some("s-2")).unwrap().id.clone();
    p.commit_direct(|m| {
        m.timelines.retain(|t| t.section != "s-5");
        Ok(())
    })
    .unwrap();
    p.apply(Op::CreateTimeline { section: "s-5".into(), takes: vec![ch1_take] }).unwrap();
    p.save().unwrap();
    masters::render(&mut p, "s-5").unwrap();
    p.apply(Op::ConfirmAsset { item: AssetCheck::SampleContent, by: "Proof listener".into(), at: "2026-11-30T12:00:00Z".into() }).unwrap();
    let sample = |p: &Project| assets::build(&p.manifest, &acx).unwrap().confirmations.into_iter().find(|c| c.item == AssetCheck::SampleContent).unwrap();
    assert!(sample(&p).by.is_some());
    // Chapter Two changing does not touch the sample; Chapter One changing does.
    p.apply(Op::Edit { section: "s-3".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -1.0 } }).unwrap();
    masters::render(&mut p, "s-3").unwrap();
    assert!(sample(&p).by.is_some());
    p.apply(Op::Edit { section: "s-2".into(), edit: Edit::Gain { from: 0, to: RATE as u64, gain_db: -1.0 } }).unwrap();
    masters::render(&mut p, "s-2").unwrap();
    let s = sample(&p);
    assert!(s.by.is_none() && s.out_of_date);
}