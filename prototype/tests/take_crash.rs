//! Checklist 4.08: kill the program in the middle of a take in a book project, open the project again, and find the
//! take recovered with its anchors.
//!
//! `narrate-proto record-take --synth` records the generated test signal into a project, placing the next passage
//! every half second. The test kills it without warning (TerminateProcess on Windows: no destructors, no final
//! header, no save), then opens the project as the program would and checks that:
//!  - the take is marked recovered and its recovered copy is a valid WAV, sample for sample the test signal;
//!  - at least every frame the writer had reported written was recovered (frames handed to the writer but still in
//!    its ring when the program was killed, a few milliseconds' worth, are lost: the count says how many);
//!  - the anchors placed before the kill are there, inside the recovered audio;
//!  - the take's original file is left as the crash left it.

use narrate_core::project::model::{Section, SectionRole, TakeStatus};
use narrate_core::project::store::Project;
use narrate_core::record::test_signal_sample;
use narrate_core::wav;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn killing_the_program_mid_take_loses_nothing_already_written() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/take-crash");
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut p = Project::create(&dir, "Crash test").unwrap();
        p.commit_direct(|m| {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: (1..=20).map(|i| format!("b-{i}")).collect() });
            Ok(())
        })
        .unwrap();
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_narrate-proto"))
        .args(["record-take"])
        .arg(&dir)
        .args(["--synth", "--seconds", "600", "--anchor-every", "0.5", "--progress"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the recorder");
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let l2 = lines.clone();
    let stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            l2.lock().unwrap().push(line);
        }
    });
    let reported = || lines.lock().unwrap().iter().filter_map(|l| l.strip_prefix("recorded ")).filter_map(|r| r.split(' ').next()?.parse::<u64>().ok()).max().unwrap_or(0);
    let t0 = Instant::now();
    while reported() < 48000 * 2 {
        assert!(t0.elapsed() < Duration::from_secs(30), "the recorder never got going: {:?}", lines.lock().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(700));
    child.kill().unwrap();
    child.wait().unwrap();
    reader.join().unwrap();
    let lines = lines.lock().unwrap().clone();
    let reported = lines.iter().filter_map(|l| l.strip_prefix("recorded ")).filter_map(|r| r.split(' ').next()?.parse::<u64>().ok()).max().unwrap();
    let written = lines.iter().filter_map(|l| l.split(" written ").nth(1)).filter_map(|r| r.split(' ').next()?.parse::<u64>().ok()).max().unwrap();
    let anchors_printed = lines.iter().filter(|l| l.starts_with("anchor ")).count();
    let id = lines.iter().find_map(|l| l.strip_prefix("take ")).unwrap().to_string();

    let original = dir.join(format!("takes/{id}.wav"));
    let original_len = std::fs::metadata(&original).unwrap().len();
    let (p, report) = Project::open(&dir).expect("the project opens after the crash");
    assert_eq!(report.recovered_takes.len(), 1, "{report:?}");
    let t = p.manifest.take(&id).unwrap();
    let TakeStatus::Recovered { recovered_file, header_frames } = &t.status else { panic!("{:?}", t.status) };
    assert!(t.frames >= written, "recovered {} frames but {written} had been written", t.frames);
    println!("handed over {reported}, written {written}, recovered {} frames ({} handed over at the last report were not recovered)", t.frames, reported.saturating_sub(t.frames));
    assert!(*header_frames <= t.frames);
    assert_eq!(std::fs::metadata(&original).unwrap().len(), original_len, "the original take file is not changed");

    let w = wav::read(&dir.join(recovered_file)).unwrap();
    assert!(w.issues.is_empty(), "{:?}", w.issues);
    assert_eq!(w.frames(), t.frames);
    let step = wav::quantisation_step(w.format);
    // The signal runs from the moment the input opens (the meter is live before recording), so the file starts
    // part-way into it. It repeats every 1200 samples (440 Hz at 48 kHz); find where, then check every sample.
    let off = (0..1200u64)
        .find(|&o| (0..64).all(|n| (w.samples[n] - test_signal_sample(n as u64 + o, 48000)).abs() <= step))
        .expect("the recovered audio is the test signal");
    for (n, &x) in w.samples.iter().enumerate() {
        assert!((x - test_signal_sample(n as u64 + off, 48000)).abs() <= step, "sample {n} differs: nothing may be lost or shifted inside the take");
    }
    // Anchors journaled before the kill are replayed; one printed just before the kill may not have reached the disk.
    assert!(t.anchors.len() >= 4 && t.anchors.len() + 1 >= anchors_printed, "{} anchors kept, {anchors_printed} placed", t.anchors.len());
    assert!(t.anchors.iter().all(|a| a.frame <= t.frames));
    assert!(t.anchors.windows(2).all(|w| w[0].frame < w[1].frame));
    println!(
        "reported {reported}, recovered {} ({:.2} s), header said {header_frames}, anchors {} of {anchors_printed}",
        t.frames,
        t.frames as f64 / 48000.0,
        t.anchors.len()
    );
    drop(p);
    // A second open finds nothing more to recover and keeps the recovered take.
    let (p, report) = Project::open(&dir).unwrap();
    assert!(report.recovered_takes.is_empty());
    assert!(report.missing.is_empty(), "{:?}", report.missing);
    assert!(matches!(p.manifest.take(&id).unwrap().status, TakeStatus::Recovered { .. }));
}
