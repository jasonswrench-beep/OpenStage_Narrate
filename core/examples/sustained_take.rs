//! Development aid for checklist 8.02: a very long take, recorded with the program's own recorder into a book project
//! from a generated input. No audio device is opened and nobody is recorded.
//!
//!   cargo run --release -p narrate-core --example sustained_take -- NEW-FOLDER --minutes N [--rate 48000]
//!   cargo run --release -p narrate-core --example sustained_take -- NEW-FOLDER --fill [--rate 48000]
//!
//! With `--minutes`, the input is paced by the clock in 10 ms buffers, as a device delivers them, and the booth's work
//! goes on beside it: the levels read ten times a second, a passage marked every 20 seconds. With `--fill`, the input
//! comes as fast as the disk takes it until the take ends by itself at the most a WAV file can hold, to check a take of
//! that length without waiting eight hours.
//!
//! Every sample is a pure function of its frame number and never repeats in step with the buffers, so a lost, repeated
//! or moved sample is found. The take is then read back and every sample checked, the project closed and opened
//! again, and the take's waveform made. The report is JSON on standard output.
use narrate_core::peaks;
use narrate_core::project::model::{DeviceInfo, Section, SectionRole, TakeKind, TakeStatus};
use narrate_core::project::ops::Op;
use narrate_core::project::store::Project;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::record::{Recorder, State};
use narrate_core::wav::WavReader;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ANCHOR_SECONDS: u64 = 20;

/// The 24-bit code of frame `n`: well mixed bits of its number, at up to half scale.
fn code(n: u64) -> i32 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z >> 40) as i32 - (1 << 23)) / 2
}

fn sample(n: u64) -> f32 {
    code(n) as f32 / 8_388_608.0
}

fn main() {
    if let Err(e) = run() {
        eprintln!("sustained_take: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<f64>().ok());
    let folder = PathBuf::from(args.first().filter(|a| !a.starts_with("--")).ok_or("give a new folder for the project")?);
    let rate = value("--rate").unwrap_or(48000.0) as u32;
    let fill = args.iter().any(|a| a == "--fill");
    let minutes = value("--minutes");
    if fill == minutes.is_some() {
        return Err("give either --minutes N or --fill".into());
    }

    let mut p = Project::create(&folder, "Sustained take")?;
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: (1..=2000).map(|i| format!("b-{i}")).collect() });
        Ok(())
    })?;
    let section = p.manifest.sections[0].id.clone();
    let device = DeviceInfo { host: "generated".into(), name: "Generated input (sustained take)".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    let (id, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(&section), device, sample_rate: rate, bits: 24 })?;

    let (rec, mut input) = Recorder::new(rate, 1, 0);
    let rec = Arc::new(rec);
    rec.start(path.clone(), 24)?;
    let started = Instant::now();

    // The input, on a thread of its own, from the take's first frame. `late` is the worst it fell behind the clock.
    let stop = Arc::new(AtomicBool::new(false));
    let late = Arc::new(AtomicU64::new(0));
    let feeder = {
        let (stop, late, rec) = (stop.clone(), late.clone(), rec.clone());
        std::thread::spawn(move || {
            let mut block = vec![0f32; rate as usize / 100];
            let (mut n, start) = (0u64, Instant::now());
            while !stop.load(Ordering::Relaxed) {
                let ready = if fill {
                    // Never more than eight seconds ahead of the disk, so nothing is lost to the ring (ten seconds) filling.
                    rec.position().saturating_sub(rec.levels().written_frames) < 8 * rate as u64 || rec.state() == State::Idle
                } else {
                    let due = (start.elapsed().as_secs_f64() * rate as f64) as u64;
                    late.fetch_max(due.saturating_sub(n), Ordering::Relaxed);
                    due >= n + block.len() as u64
                };
                if !ready {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                for (i, x) in block.iter_mut().enumerate() {
                    *x = sample(n + i as u64);
                }
                input.process(&block, |x| x);
                n += block.len() as u64;
            }
            n
        })
    };

    let (mut next_anchor, mut anchors) = (0u64, 0usize);
    let (mut slowest_anchor, mut most_behind) = (0f64, 0u64);
    let finished = loop {
        if let Some(f) = rec.take_ended() {
            break f;
        }
        if minutes.is_some_and(|m| started.elapsed().as_secs_f64() >= m * 60.0) {
            break rec.stop().ok_or("the take had already ended")?;
        }
        let at = rec.position();
        if at >= next_anchor {
            let t = Instant::now();
            p.apply(Op::AddAnchor { take: id.clone(), block: format!("b-{}", anchors + 1), frame: at })?;
            slowest_anchor = slowest_anchor.max(t.elapsed().as_secs_f64());
            anchors += 1;
            next_anchor += ANCHOR_SECONDS * rate as u64;
        }
        let l = rec.levels();
        most_behind = most_behind.max(l.recorded_frames.saturating_sub(l.written_frames));
        std::thread::sleep(Duration::from_millis(if fill { 5 } else { 100 }));
    };
    let recorded_in = started.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    let delivered = feeder.join().map_err(|_| "the input's thread failed")?;
    let t = Instant::now();
    takes::finish(&mut p, &id, &finished)?;
    let finish_seconds = t.elapsed().as_secs_f64();
    p.save()?;
    drop(p);

    // Read back a stretch at a time: every sample where it belongs.
    let mut r = WavReader::open(&path).map_err(|e| e.to_string())?;
    let file_frames = r.frames();
    let (mut n, mut wrong, mut first_wrong) = (0u64, 0u64, None);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_frames(1 << 16, &mut buf).map_err(|e| e.to_string())? == 0 {
            break;
        }
        for &x in &buf {
            if (x * 8_388_608.0) as i32 != code(n) {
                wrong += 1;
                first_wrong.get_or_insert(n);
            }
            n += 1;
        }
    }
    let issues = format!("{:?}", r.issues);

    let t = Instant::now();
    let (p, opened) = Project::open(&folder)?;
    let open_seconds = t.elapsed().as_secs_f64();
    let take = p.manifest.take(&id).ok_or("the take is not in the project")?.clone();
    let t = Instant::now();
    let peaks_frames = peaks::for_take(p.root(), &take)?.range(0, take.frames);
    let peaks_seconds = t.elapsed().as_secs_f64();

    let ok = wrong == 0 && r.issues.is_empty() && file_frames == finished.frames && take.frames == file_frames && finished.overrun_frames == 0 && take.anchors.len() == anchors && opened.recovered_takes.is_empty() && (fill || take.status == TakeStatus::Complete);
    let report = serde_json::json!({
        "ok": ok,
        "rate": rate,
        "bits": 24,
        "paced_by_the_clock": !fill,
        "recorded_in_seconds": recorded_in,
        "delivered_frames": delivered,
        "file_frames": file_frames,
        "file_hours": file_frames as f64 / rate as f64 / 3600.0,
        "file_bytes": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        "file_issues": issues,
        "wrong_samples": wrong,
        "first_wrong": first_wrong,
        "lost_frames": finished.overrun_frames,
        "ended": finished.interrupted,
        "anchors": anchors,
        "slowest_anchor_ms": slowest_anchor * 1000.0,
        "input_worst_late_ms": late.load(Ordering::Relaxed) as f64 / rate as f64 * 1000.0,
        "writer_most_behind_ms": most_behind as f64 / rate as f64 * 1000.0,
        "ring_ms": narrate_core::record::RING_SECONDS * 1000,
        "finish_ms": finish_seconds * 1000.0,
        "project_open_ms": open_seconds * 1000.0,
        "peaks_seconds": peaks_seconds,
        "peaks_range": [peaks_frames.0, peaks_frames.1],
    });
    println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    if ok {
        Ok(())
    } else {
        Err("the take is not as it should be; see the report".into())
    }
}
