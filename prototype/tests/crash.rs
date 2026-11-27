//! Checklist 0.05: stop the process during a capture, then recover the playable audio already written, and measure
//! how much recent audio was lost.
//!
//! The recorder runs as a separate process recording the generated tone (--synth), so the expected content of every
//! sample is known. It prints "written N" after each write. The test kills it without warning (on Windows,
//! TerminateProcess: no destructors, no final header), recovers a copy, and checks that:
//!  - the original file is left exactly as the crash left it;
//!  - the copy is a valid WAV holding at least every frame the recorder reported written;
//!  - every recovered sample equals the generated signal (to 24-bit precision), so nothing is shifted or corrupted.
//! The loss is reported as the frames generated but not yet written when the process died.

use narrate_core::wav;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn synth_sample(n: u64) -> f32 {
    (0.5 * (std::f64::consts::TAU * 440.0 * n as f64 / 44100.0).sin()) as f32
}

fn one_crash(name: &str, run_for: Duration) -> (u64, u64, f64) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    let recovered = dir.join("take-recovered.wav");

    let mut child = Command::new(env!("CARGO_BIN_EXE_narrate-proto"))
        .args(["record", "--synth", "--seconds", "600", "--progress", "--out"])
        .arg(&take)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the recorder");
    let last_written = Arc::new(AtomicU64::new(0));
    let lw = last_written.clone();
    let stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(n) = line.strip_prefix("written ") {
                lw.store(n.trim().parse().unwrap(), Ordering::SeqCst);
            }
        }
    });

    // Wait until recording has really started, then for the chosen time.
    let t0 = Instant::now();
    while last_written.load(Ordering::SeqCst) == 0 {
        assert!(t0.elapsed() < Duration::from_secs(20), "the recorder never wrote anything");
        std::thread::sleep(Duration::from_millis(5));
    }
    let at_start = last_written.load(Ordering::SeqCst);
    let started = Instant::now();
    std::thread::sleep(run_for);
    // Audio the source had produced by the moment of the kill: what was written when the clock started, plus the
    // time since. An estimate (it includes up to one writer period of audio not yet handed over at the start).
    let generated_estimate = at_start + (started.elapsed().as_secs_f64() * 44100.0) as u64;
    child.kill().unwrap();
    child.wait().unwrap();
    reader.join().unwrap();
    let reported = last_written.load(Ordering::SeqCst);

    let original_len = std::fs::metadata(&take).unwrap().len();
    let report = wav::recover(&take, &recovered).expect("recover");
    assert_eq!(std::fs::metadata(&take).unwrap().len(), original_len, "recovery must not change the original");
    assert!(report.recovered_frames >= reported, "recovered {} frames but the recorder had written {reported}", report.recovered_frames);

    let w = wav::read(&recovered).unwrap();
    assert!(w.issues.is_empty(), "recovered copy has issues: {:?}", w.issues);
    assert_eq!(w.format, wav::WavFormat::pcm(44100, 1, 24));
    let step = wav::quantisation_step(w.format);
    for (n, &x) in w.samples.iter().enumerate() {
        assert!((x - synth_sample(n as u64)).abs() <= step, "sample {n} differs: {x} vs {}", synth_sample(n as u64));
    }
    let lost_ms = generated_estimate.saturating_sub(report.recovered_frames) as f64 / 44.1;
    (report.header_data_bytes / 3, report.recovered_frames, lost_ms)
}

#[test]
fn killed_recording_is_recovered_sample_exact() {
    let mut lines = Vec::new();
    for (i, ms) in [700u64, 2300, 4100].into_iter().enumerate() {
        let (header_frames, recovered, lost_ms) = one_crash(&format!("crash-{i}"), Duration::from_millis(ms));
        lines.push(format!(
            "killed after ~{ms} ms: header said {header_frames} frames, recovered {recovered} frames ({:.3} s), at most ~{lost_ms:.0} ms of generated audio not on disk",
            recovered as f64 / 44100.0
        ));
    }
    for l in &lines {
        println!("{l}");
    }
}
