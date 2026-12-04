//! Checklist 8.03 in the engine: a real process is killed without warning (TerminateProcess on Windows: no
//! destructors, no save) while it saves, masters and makes the package, and the project is opened again as the
//! program would. Also a project copied after a crash. The audio is generated; nobody is recorded or listened to.
//! Needs `libmp3lame.dll` (tools/build-lame-dll.ps1).
//!
//! Each test runs its own work in a second copy of this test program (the same test, started again with
//! `RECOVERY_CHILD` set), so the process that is killed runs the engine exactly as the program does.

use narrate_core::encode::{Lame, Mp3Settings};
use narrate_core::profile::Profile;
use narrate_core::project::delivery::{self, DELIVERIES, STAGING};
use narrate_core::project::masters::{self, MasterState};
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{Op, Project};
use narrate_core::record::Finished;
use narrate_core::targets::Targets;
use narrate_core::wav::{self, WavFormat};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const RATE: u32 = 48000;
const CHAPTERS: usize = 8;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/recovery").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn lame() -> Lame {
    let path = std::env::var_os("NARRATE_LAME").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/lame").join(Lame::FILE));
    Lame::load(&path).unwrap_or_else(|e| panic!("{e}. Build it with: powershell -ExecutionPolicy Bypass -File tools\\build-lame-dll.ps1"))
}

// ---- The book ---------------------------------------------------------------------------------------------------

/// A reading: room tone, phrases with pauses between them, room tone at the end.
fn reading(phrases: usize, seed: u32) -> Vec<f32> {
    let mut s = seed.wrapping_mul(2654435761) | 1;
    let mut noise = move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.0001
    };
    let r = RATE as usize;
    let mut x: Vec<f32> = (0..r).map(|_| noise()).collect();
    for k in 0..phrases {
        for i in 0..2 * r {
            let t = i as f32 / RATE as f32;
            let swell = 0.55 + 0.45 * (std::f32::consts::TAU * 3.0 * t).sin();
            let f = 170.0 + 7.0 * (k % 20) as f32;
            let v = 0.03 * swell * ((std::f32::consts::TAU * f * t).sin() + 0.5 * (std::f32::consts::TAU * 2.0 * f * t).sin() + 0.25 * (std::f32::consts::TAU * 4.0 * f * t).sin());
            x.push(v + noise());
        }
        let pause = if k + 1 == phrases { 3 * r } else { 6 * r / 10 };
        x.extend((0..pause).map(|_| noise()));
    }
    x
}

/// A book of opening credits, eight chapters of about a minute and a half, closing credits and a sample, recorded,
/// given the suggested level, mastered, confirmed and signed off, and delivered once.
fn book(root: &Path) -> Project {
    let mut p = Project::create(root, "The Lamplighter's Ledger").unwrap();
    p.apply(Op::SetDetails { title: "The Lamplighter's Ledger".into(), author: "A. Writer".into(), narrator: "N. Reader".into() }).unwrap();
    let mut sections = vec![(SectionRole::OpeningCredits, "Opening Credits".to_string(), 2)];
    sections.extend((1..=CHAPTERS).map(|n| (SectionRole::Chapter, format!("Chapter {n}"), 34)));
    sections.push((SectionRole::ClosingCredits, "Closing Credits".into(), 2));
    sections.push((SectionRole::RetailSample, "Retail Sample".into(), 3));
    p.commit_direct(|m| {
        for (role, h, _) in &sections {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: *role, spoken_heading: h.clone(), retail_title: h.clone(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        }
        Ok(())
    })
    .unwrap();
    let acx = Profile::acx();
    let t = Targets::from_profile(&acx).unwrap();
    p.apply(Op::SavePreset {
        preset: Preset { name: "Delivery".into(), narrator: "N. Reader".into(), setup: "test signal".into(), high_pass_hz: Some(80.0), compressor: None, de_esser: None, gain_db: 0.0, limiter: Some(Limiter { ceiling_db: t.ceiling_db, release_ms: 100.0, lookahead_ms: 5.0 }) },
    })
    .unwrap();
    p.apply(Op::ChoosePreset { section: None, choice: PresetChoice::Named("Delivery".into()) }).unwrap();
    p.save().unwrap();
    narrate_core::project::assets::set_cover(&mut p, &cover_jpeg(), "Cover.jpg").unwrap();
    let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
    let device = DeviceInfo { host: "test".into(), name: "Test signal".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    for (n, (id, (_, _, phrases))) in ids.iter().zip(&sections).enumerate() {
        let s = reading(*phrases, n as u32 + 1);
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(id), device: device.clone(), sample_rate: RATE, bits: 24 }).unwrap();
        wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &s).unwrap();
        takes::finish(&mut p, &take, &Finished { frames: s.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
        p.apply(Op::CreateTimeline { section: id.clone(), takes: vec![take] }).unwrap();
        p.save().unwrap();
        let plan = masters::suggest(&p, id, &acx).unwrap();
        p.apply(Op::SetTrim { section: id.clone(), trim_db: plan.trim_db }).unwrap();
    }
    p.save().unwrap();
    masters::render_all(&mut p, &ids, |_, _| {}).unwrap();
    for item in [AssetCheck::Credits, AssetCheck::Cover, AssetCheck::FileNames, AssetCheck::SampleContent] {
        p.apply(Op::ConfirmAsset { item, by: "Proof listener".into(), at: "2026-12-04T12:00:00Z".into() }).unwrap();
    }
    p.apply(Op::SignOff { section: None, by: "Proof listener".into(), role: "proof-listener".into(), approved: true, notes: String::new(), at: "2026-12-04T12:00:00Z".into() }).unwrap();
    p.save().unwrap();
    let first = delivery::deliver(&p, &acx, &lame(), &Mp3Settings::default(), |_, _, _| true).unwrap();
    assert!(first.promoted && first.manifest.complete, "{:?}", first.manifest.incomplete);
    p
}

fn cover_jpeg() -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 8];
    b.extend(3000u16.to_be_bytes());
    b.extend(3000u16.to_be_bytes());
    b.push(3);
    b.extend([0u8; 9]);
    b
}

/// Every chapter's level lowered a little: each chapter's master is out of date, and each file must be made again.
fn change_every_chapter(p: &mut Project) -> Vec<String> {
    let chapters: Vec<String> = p.manifest.sections.iter().filter(|s| s.role == SectionRole::Chapter).map(|s| s.id.clone()).collect();
    for id in &chapters {
        let trim = p.manifest.trim_for(id) - 0.5;
        p.apply(Op::SetTrim { section: id.clone(), trim_db: trim }).unwrap();
    }
    p.save().unwrap();
    chapters
}

/// Every file under a folder, with its checksum and when it was last written.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (String, SystemTime)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.insert(path.strip_prefix(folder).unwrap().to_path_buf(), (format!("{:x}", Sha256::digest(&bytes)), e.metadata().unwrap().modified().unwrap()));
            }
        }
    }
    out
}

fn sha_file(path: &Path) -> String {
    format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
}

// ---- Running the work in a process of its own, and killing it ---------------------------------------------------

/// In the second copy of the test program: the work to be interrupted. Returns true there (the test then ends).
fn child_work() -> bool {
    let Ok(work) = std::env::var("RECOVERY_CHILD") else { return false };
    let root = PathBuf::from(std::env::var("RECOVERY_DIR").unwrap());
    let say = |s: String| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{s}").unwrap();
        out.flush().unwrap();
    };
    let (mut p, _) = Project::open(&root).unwrap();
    match work.as_str() {
        // Change the title and save, over and over: the kill lands anywhere in a change or a save.
        "save" => {
            for n in 1u64.. {
                p.apply(Op::SetDetails { title: format!("Title {n}"), author: "A. Writer".into(), narrator: "N. Reader".into() }).unwrap();
                say(format!("journaled {n}"));
                p.save().unwrap();
                say(format!("saved {n}"));
            }
        }
        // Master every section, several at once.
        "master" => {
            let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
            masters::render_all(&mut p, &ids, |done, all| say(format!("mastered {done} of {all}"))).unwrap();
            say("finished".into());
        }
        // Make the package.
        "deliver" => {
            delivery::deliver(&p, &Profile::acx(), &lame(), &Mp3Settings::default(), |_, done, all| {
                say(format!("encoded {done} of {all}"));
                true
            })
            .unwrap();
            say("finished".into());
        }
        // One change, not saved, and then nothing until the program is killed.
        "change" => {
            let id = p.manifest.sections.iter().find(|s| s.role == SectionRole::Chapter).unwrap().id.clone();
            p.apply(Op::Rename { section: id, spoken_heading: None, retail_title: Some("Chapter 1: The Revised Title".into()), file_name: None }).unwrap();
            say("changed".into());
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        other => panic!("no such work: {other}"),
    }
    true
}

struct Running {
    child: Child,
    lines: Arc<Mutex<Vec<String>>>,
}

impl Running {
    /// Starts this test again in a process of its own, doing `work` on the project in `root`.
    fn start(test: &str, work: &str, root: &Path, threads: usize) -> Running {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture", "--test-threads=1"])
            .env("RECOVERY_CHILD", work)
            .env("RECOVERY_DIR", root)
            .env("NARRATE_THREADS", threads.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the second copy of the test");
        let lines = Arc::new(Mutex::new(Vec::new()));
        let l2 = lines.clone();
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                l2.lock().unwrap().push(line);
            }
        });
        Running { child, lines }
    }

    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    /// Waits until `ready` is true of the lines written so far. (Match a line by its end: the test harness writes the
    /// test's name at the start of the first one.)
    fn wait_for(&mut self, what: &str, ready: impl Fn(&[String]) -> bool) {
        let t0 = Instant::now();
        while !ready(&self.lines()) {
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("the work ended ({status}) before {what}: {:?}", self.lines());
            }
            assert!(t0.elapsed() < Duration::from_secs(300), "never {what}: {:?}", self.lines());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Kills the process without warning, and waits until it is gone (so its handles are closed).
    fn kill(mut self) -> Vec<String> {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        self.lines()
    }
}

fn last_number(lines: &[String], prefix: &str) -> Option<u64> {
    lines.iter().filter_map(|l| l.find(prefix).map(|at| &l[at + prefix.len()..])).filter_map(|r| r.split(' ').next()?.parse().ok()).max()
}

// ---- The scenarios ----------------------------------------------------------------------------------------------

/// Killed while changing and saving, thirty times at random moments: the project always opens, and holds every change
/// the program had reported making (and at most the one it was in the middle of).
#[test]
fn killed_while_saving_the_project_always_opens_with_every_change() {
    if child_work() {
        return;
    }
    let root = dir("save");
    drop(Project::create(&root, "Title 0").unwrap());
    let mut seed = 0x2545F491u32;
    let mut leftovers = 0;
    for round in 0..30 {
        let mut r = Running::start("killed_while_saving_the_project_always_opens_with_every_change", "save", &root, 1);
        r.wait_for("a change was made", |l| l.iter().any(|x| x.contains("journaled ")));
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        std::thread::sleep(Duration::from_micros(500 + (seed >> 8) as u64 % 40_000));
        let lines = r.kill();
        let reported = last_number(&lines, "journaled ").unwrap();
        let (p, report) = Project::open(&root).unwrap_or_else(|e| panic!("round {round}: the project would not open: {e}"));
        leftovers += report.leftover_temp as usize;
        let n: u64 = p.manifest.title.strip_prefix("Title ").unwrap().parse().unwrap();
        // Each run starts again from 1; the title is the last change journaled, or the one after it.
        assert!(n == reported || n == reported + 1, "round {round}: the title is {n}, the program had reported {reported}");
        assert!(!root.join("project.json.tmp").exists(), "round {round}: a temporary manifest was left");
    }
    eprintln!("30 kills while saving; {leftovers} left a temporary manifest, removed on opening");
}

/// Killed while mastering every section: the masters finished before it are recorded (in order) and whole, what it
/// was making is cleared away, mastering again makes only what is missing, and the earlier delivery is untouched.
#[test]
fn killed_while_mastering_keeps_the_finished_masters() {
    if child_work() {
        return;
    }
    let root = dir("master");
    let mut p = book(&root);
    change_every_chapter(&mut p);
    let delivered = delivery::latest(&root).unwrap();
    let before = snapshot(&delivered);
    let masters_before = p.manifest.masters.len();
    drop(p);

    let mut r = Running::start("killed_while_mastering_keeps_the_finished_masters", "master", &root, 2);
    r.wait_for("three masters were made", |l| last_number(l, "mastered ").unwrap_or(0) >= 3);
    let lines = r.kill();
    assert!(!lines.iter().any(|l| l.ends_with("finished")), "the kill came after the end: {lines:?}");
    let made = last_number(&lines, "mastered ").unwrap();

    let (mut p, report) = Project::open(&root).unwrap();
    let recorded = p.manifest.masters.len() - masters_before;
    assert!(report.replayed >= 1 && recorded >= 1, "masters finished before the kill are recorded: {recorded} of {made} made");
    assert!(recorded <= made as usize);
    for m in &p.manifest.masters {
        assert_eq!(sha_file(&root.join(&m.file)), m.sha256, "{} is whole", m.file);
    }
    // The order is the outline's: the newest masters are for the first sections.
    let ids: Vec<String> = p.manifest.sections.iter().map(|s| s.id.clone()).collect();
    let chapters: Vec<&String> = ids.iter().filter(|id| p.manifest.section(id).unwrap().role == SectionRole::Chapter).collect();
    let current: Vec<bool> = chapters.iter().map(|id| matches!(masters::state(&p.manifest, id), MasterState::Current(_))).collect();
    assert!(current.windows(2).all(|w| w[0] || !w[1]), "recorded in the outline's order: {current:?}");

    // What the kill left half made in masters/ is not recorded, and is kept as it is (never written over).
    let leftovers: BTreeMap<PathBuf, (String, SystemTime)> = snapshot(&root.join("masters")).into_iter().filter(|(f, _)| !p.manifest.masters.iter().any(|m| Path::new(&m.file).file_name() == f.file_name())).collect();

    // Master again: only what is out of date.
    let todo: Vec<String> = ids.iter().filter(|id| !matches!(masters::state(&p.manifest, id), MasterState::Current(_))).cloned().collect();
    assert!(!todo.is_empty());
    masters::render_all(&mut p, &todo, |_, _| {}).unwrap();
    let now = snapshot(&root.join("masters"));
    assert!(leftovers.iter().all(|(f, v)| now.get(f) == Some(v)), "files left by the kill are not written over");
    assert_eq!(now.len(), p.manifest.masters.len() + leftovers.len());
    assert!(ids.iter().all(|id| matches!(masters::state(&p.manifest, id), MasterState::Current(_))));
    assert_eq!(snapshot(&delivered), before, "the earlier delivery is untouched");
    eprintln!("killed after {made} masters were made; {recorded} were recorded; {} made again", todo.len());
}

/// Killed while making the package: the earlier delivery is untouched, the files finished before the kill are kept
/// for the retry (not encoded again), and the retry is promoted as the next delivery.
#[test]
fn killed_while_making_the_package_keeps_the_finished_files() {
    if child_work() {
        return;
    }
    let root = dir("deliver");
    let mut p = book(&root);
    let chapters = change_every_chapter(&mut p);
    masters::render_all(&mut p, &chapters, |_, _| {}).unwrap();
    let first = delivery::latest(&root).unwrap();
    let before = snapshot(&first);
    drop(p);

    let staging = root.join(STAGING);
    let done_mp3s = |staging: &Path| -> usize {
        let text = std::fs::read_to_string(staging.join("done.json")).unwrap_or_default();
        serde_json::from_str::<Vec<(String, String, String)>>(&text).unwrap_or_default().len()
    };
    let mut r = Running::start("killed_while_making_the_package_keeps_the_finished_files", "deliver", &root, 2);
    // The credits and the sample are copied from the first delivery; wait for two chapters to be encoded as well.
    r.wait_for("two chapters were encoded", |_| done_mp3s(&staging) >= 3 + 2);
    let lines = r.kill();
    assert!(!lines.iter().any(|l| l.ends_with("finished")), "the kill came after the end");
    assert_eq!(snapshot(&first), before, "the earlier delivery is untouched by the kill");
    assert_eq!(std::fs::read_dir(root.join(DELIVERIES)).unwrap().count(), 1, "nothing half made was promoted");
    let kept: Vec<(String, String, String)> = serde_json::from_str(&std::fs::read_to_string(staging.join("done.json")).unwrap()).unwrap();
    let kept_times: Vec<(String, SystemTime)> = kept.iter().map(|(n, _, _)| (n.clone(), std::fs::metadata(staging.join(n)).unwrap().modified().unwrap())).collect();

    let (p, _) = Project::open(&root).unwrap();
    let again = delivery::deliver(&p, &Profile::acx(), &lame(), &Mp3Settings::default(), |_, _, _| true).unwrap();
    assert!(again.promoted && again.manifest.complete, "{:?}", again.manifest.incomplete);
    for (name, at) in &kept_times {
        assert_eq!(std::fs::metadata(again.folder.join(name)).unwrap().modified().unwrap(), *at, "{name} was kept, not made again");
    }
    let made_again = again.manifest.changes.as_ref().unwrap().made_again.len();
    assert_eq!(made_again, CHAPTERS, "every chapter is new in the second delivery");
    assert_eq!(snapshot(&first), before, "the earlier delivery is untouched by the retry");
    assert!(!staging.exists());
    eprintln!("killed with {} of {} files finished; all kept", kept.len(), again.manifest.files.len());
}

/// A project copied to another folder after the program was killed with a change not yet saved: the copy opens, the
/// change comes back, its deliveries and masters are found, and an unchanged file is copied from its own earlier
/// delivery. The original is not touched.
#[test]
fn a_project_copied_after_a_crash_opens_and_delivers_elsewhere() {
    if child_work() {
        return;
    }
    let root = dir("copy-original");
    drop(book(&root));
    let mut r = Running::start("a_project_copied_after_a_crash_opens_and_delivers_elsewhere", "change", &root, 1);
    r.wait_for("the change was made", |l| l.iter().any(|x| x.ends_with("changed")));
    r.kill();
    let original = snapshot(&root);

    // Copied as Windows would: everything, the crashed program's lock file too.
    let copy = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/recovery/copied elsewhere/The Book");
    let _ = std::fs::remove_dir_all(copy.parent().unwrap());
    copy_all(&root, &copy);
    let (p, report) = Project::open(&copy).unwrap();
    assert_eq!(report.replayed, 1, "the unsaved change comes back in the copy");
    assert!(report.missing.is_empty(), "{:?}", report.missing);
    assert!(p.manifest.sections.iter().any(|s| s.retail_title == "Chapter 1: The Revised Title"));
    let again = delivery::deliver(&p, &Profile::acx(), &lame(), &Mp3Settings::default(), |_, _, _| true).unwrap();
    assert!(again.promoted && again.folder.starts_with(&copy));
    let changes = again.manifest.changes.as_ref().unwrap();
    assert!(changes.made_again.is_empty() && changes.unchanged.len() == again.manifest.files.len(), "{changes:?}");
    drop(p);
    assert_eq!(snapshot(&root), original, "the original project is not touched");

    // And a copy that has lost a master says so when it is opened.
    let lost = p_master(&copy);
    std::fs::remove_file(copy.join(&lost)).unwrap();
    let (_, report) = Project::open(&copy).unwrap();
    assert_eq!(report.missing, vec![lost]);
}

fn p_master(root: &Path) -> String {
    let (p, _) = Project::open(root).unwrap();
    p.manifest.masters.last().unwrap().file.clone()
}

fn copy_all(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_all(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}
