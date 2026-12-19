//! narrate-project: book projects from the command line, until the window has them (checklist phase 03).

use narrate_core::project::import::{self, Preview};
use narrate_core::project::*;
use std::path::PathBuf;

const HELP: &str = "\
narrate-project: OpenStage Narrate book projects

  narrate-project new FOLDER [TITLE]        Make a new project in an empty or new folder
  narrate-project preview MANUSCRIPT        Show how a manuscript would be read (writes nothing)
  narrate-project import FOLDER MANUSCRIPT  Import it: the first time builds the outline; later, a revision
  narrate-project show FOLDER               The project: details, outline, notes, reading position, revisions
  narrate-project lock FOLDER               Lock the current revision as the text to record against
  narrate-project demo-book FOLDER          A small book recorded with generated audio (nobody is recorded), for
                                            trying mastering and delivery: credits, two chapters and a sample
  narrate-project demo-book FOLDER --long   The same with Chapter Two over two hours (one ten-minute take used
                                            12 times), for splitting a long section and cancelling a package
  narrate-project demo-book FOLDER --noisy  The same in a noisy room (steady noise about -55 dB, over ACX's -60
                                            once the level is raised) with an approved room tone, for trying the
                                            noise reduction (checklist 7b.01)
  narrate-project demo-book FOLDER --clicks The same with five generated mouth clicks in Chapter One (three in
                                            pauses, two inside phrases), for finding and repairing them (7b.04)
  narrate-project demo-book FOLDER --plosives
                                            The same with five generated p and b thumps in Chapter One (four as
                                            phrases start, one inside a phrase), for softening them (7b.05)
  narrate-project demo-book FOLDER --breaths
                                            The same with five generated breaths in Chapter One's pauses, one of
                                            them louder than the speech, for lowering them (7b.06)
  narrate-project demo-book FOLDER --hum    The same with a 60 Hz mains buzz (harmonics 1 to 5 and 7, from about
                                            -50 dB) under every take, and five seconds of the same room approved as
                                            room tone, for removing hum (7b.07)
  narrate-project demo-book FOLDER --hours N
                                            A long book (checklist 8.02): credits, 2N chapters of 30 minutes, each
                                            its own take on disk, and a manuscript of about 300 pages. Generated
                                            audio, written as it is made; about 0.5 GB of takes for each hour

Manuscripts: plain text (.txt), Markdown (.md), Word (.docx) or EPUB (.epub). They are only read.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("new") if args.len() >= 2 => new(&args[1], args.get(2).map(String::as_str).unwrap_or("Untitled")),
        Some("preview") if args.len() == 2 => import::preview(&PathBuf::from(&args[1])).map(|p| print_preview(&p)),
        Some("import") if args.len() == 3 => import_into(&args[1], &args[2]),
        Some("show") if args.len() == 2 => show(&args[1]),
        Some("lock") if args.len() == 2 => lock(&args[1]),
        Some("demo-book") if args.len() == 2 => demo_book(&args[1], false, false, false, false, false, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--long" => demo_book(&args[1], true, false, false, false, false, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--noisy" => demo_book(&args[1], false, true, false, false, false, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--clicks" => demo_book(&args[1], false, false, true, false, false, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--plosives" => demo_book(&args[1], false, false, false, true, false, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--breaths" => demo_book(&args[1], false, false, false, false, true, false),
        Some("demo-book") if args.len() == 3 && args[2] == "--hum" => demo_book(&args[1], false, false, false, false, false, true),
        Some("demo-book") if args.len() == 4 && args[2] == "--hours" => match args[3].parse::<u32>() {
            Ok(h) if (1..=24).contains(&h) => long_book(&args[1], h),
            _ => Err("--hours takes a whole number from 1 to 24".into()),
        },
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = r {
        eprintln!("narrate-project: {e}");
        std::process::exit(1);
    }
}

fn new(folder: &str, title: &str) -> Result<(), String> {
    let p = Project::create(&PathBuf::from(folder), title)?;
    println!("Made the project \"{}\" in {}", p.manifest.title, p.root().display());
    Ok(())
}

fn flag_words(f: &Flag) -> &'static str {
    match f {
        Flag::TrackedChanges => "tracked changes",
        Flag::Footnote => "footnote",
        Flag::Comment => "comment",
        Flag::Table => "table",
        Flag::Image => "picture",
        Flag::UncertainOrder => "reading order uncertain",
        Flag::ListItem => "list item",
        Flag::AddedHeading => "heading added from the table of contents",
    }
}

fn print_preview(p: &Preview) {
    println!("{} ({:?}), {} passage(s)", p.original_name, p.kind, p.drafts.len());
    if let Some(t) = &p.title {
        println!("Title: {t}");
    }
    for n in &p.notices {
        println!("Note: {n}");
    }
    println!("\nProposed sections:");
    for (i, s) in p.sections.iter().enumerate() {
        let r = p.section_range(i);
        let words: usize = p.drafts[r.clone()].iter().map(|d| d.text.split_whitespace().count()).sum();
        println!("  {:>2}. {} ({:?}): {} passage(s), {} words", i + 1, s.spoken_heading, s.role, r.len(), words);
    }
    let flagged = p.flagged();
    if !flagged.is_empty() {
        println!("\nTo look at before recording:");
        for (i, f) in flagged {
            let d = &p.drafts[i];
            let excerpt: String = d.text.chars().take(70).collect();
            println!("  [{}] {}: {excerpt}", flag_words(f), d.origin.as_deref().unwrap_or(""));
        }
    }
}

fn import_into(folder: &str, manuscript: &str) -> Result<(), String> {
    let (mut p, _) = Project::open(&PathBuf::from(folder))?;
    let path = PathBuf::from(manuscript);
    let pv = import::preview(&path)?;
    print_preview(&pv);
    let c = import::commit(&mut p, &path, &pv)?;
    println!("\nImported as {}.", c.revision);
    if let Some(ch) = c.changes {
        println!("Compared with the previous revision: {} unchanged, {} changed, {} added, {} removed.", ch.unchanged, ch.changed.len(), ch.added.len(), ch.removed.len());
        for x in &ch.changed {
            println!("  changed: \"{}\"\n       now: \"{}\"", x.before, x.after);
        }
        for x in &ch.removed {
            println!("  removed: \"{}\"", x.text);
        }
    }
    Ok(())
}

fn show(folder: &str) -> Result<(), String> {
    let (p, report) = Project::open(&PathBuf::from(folder))?;
    let m = &p.manifest;
    println!("{} by {} (narrated by {})", m.title, if m.author.is_empty() { "?" } else { &m.author }, if m.narrator.is_empty() { "?" } else { &m.narrator });
    if report.replayed > 0 {
        println!("Recovered {} change(s) made after the last save.", report.replayed);
    }
    for f in &report.missing {
        println!("Missing: {f}");
    }
    for r in &m.revisions {
        let mark = if m.recording_revision.as_ref() == Some(&r.id) { " (locked, recording against this)" } else if r.locked { " (locked)" } else { "" };
        let cur = if m.current_revision.as_ref() == Some(&r.id) { " (current)" } else { "" };
        println!("Revision {}: {} imported {}{mark}{cur}", r.number, r.source.original_name, r.imported_at);
    }
    println!("\nOutline:");
    for (i, s) in m.sections.iter().enumerate() {
        println!("  {:>2}. {:<40} {:?}, {} passage(s), file \"{}\"", i + 1, s.spoken_heading, s.role, s.blocks.len(), s.file_name);
    }
    if !m.notes.is_empty() {
        println!("\nNotes:");
        for n in &m.notes {
            println!("  {:?} on {:?}: {}", n.kind, n.applies_to, n.text);
        }
    }
    if let Some(r) = &m.reading {
        println!("\nReading at {} in {}", r.block, m.section(&r.section).map(|s| s.spoken_heading.as_str()).unwrap_or("?"));
    }
    Ok(())
}

fn lock(folder: &str) -> Result<(), String> {
    let (mut p, _) = Project::open(&PathBuf::from(folder))?;
    let rev = p.manifest.current_revision.clone().ok_or("the project has no manuscript yet")?;
    p.apply(Op::LockRevision { revision: rev.clone() })?;
    p.save()?;
    println!("Locked {rev}: recordings are made against this text.");
    Ok(())
}

/// A small book with every section "recorded" from generated audio: speech-like phrases (three harmonics with a
/// syllable-like swell) and pauses over quiet room tone, a second of room tone at the head and three at the tail. For
/// trying mastering and delivery, and for the drive scripts; nobody is recorded.
/// With `long`, Chapter Two is one ten-minute take used twelve times over, so it runs past ACX's 120-minute file limit
/// (for splitting, and a package slow enough to cancel) while the take on disk stays small. With `noisy`, the room's
/// steady noise is about -55 dB RMS (white), and five seconds of the same room are recorded and approved as room tone.
/// With `clicks`, Chapter One has five mouth clicks (`DEMO_CLICKS`); with `plosives`, five thumps (`DEMO_PLOSIVES`);
/// with `breaths`, five breaths in its pauses (`DEMO_BREATHS`). With `hum`, a 60 Hz mains buzz (`DEMO_HUM`) is under
/// every take, and five seconds of the quiet room with the same buzz are recorded and approved as room tone.
fn demo_book(folder: &str, long: bool, noisy: bool, clicks: bool, plosives: bool, breaths: bool, hum: bool) -> Result<(), String> {
    use narrate_core::project::model::*;
    use narrate_core::project::takes::{self, NewTake};
    use narrate_core::record::Finished;
    use narrate_core::wav::{self, WavFormat};
    const RATE: u32 = 48000;
    let mut p = Project::create(&PathBuf::from(folder), "The Lamplighter's Ledger")?;
    p.apply(Op::SetDetails { title: "The Lamplighter's Ledger".into(), author: "A. Writer".into(), narrator: "N. Reader".into(), copyright: String::new() })?;
    p.save()?;
    let text = "# Opening Credits\n\nThe Lamplighter's Ledger. Written by A. Writer. Narrated by N. Reader.\n\n\
# Chapter One\n\nThe lamps along the harbour were lit one by one, and the ledger lay open on the counter.\n\n\
# Chapter Two\n\nBy morning the tide had turned, and with it the fortunes of the house.\n\n\
# Closing Credits\n\nThis has been The Lamplighter's Ledger. The end.\n\n\
# Retail Sample\n\nThe lamps along the harbour were lit one by one.\n";
    let manuscript = std::env::temp_dir().join(format!("narrate-demo-{}.md", std::process::id()));
    std::fs::write(&manuscript, text).map_err(|e| e.to_string())?;
    let pv = import::preview(&manuscript)?;
    let imported = import::commit(&mut p, &manuscript, &pv);
    let _ = std::fs::remove_file(&manuscript);
    let rev = imported?.revision;
    p.apply(Op::LockRevision { revision: rev })?;
    let plan: [(&str, SectionRole, usize); 5] = [
        ("Opening Credits", SectionRole::OpeningCredits, 2),
        ("Chapter One", SectionRole::Chapter, 5),
        ("Chapter Two", SectionRole::Chapter, 4),
        ("Closing Credits", SectionRole::ClosingCredits, 2),
        ("Retail Sample", SectionRole::RetailSample, 3),
    ];
    let device = DeviceInfo { host: "generated".into(), name: "Generated audio (demo book)".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    for (n, (heading, role, phrases)) in plan.iter().enumerate() {
        let id = p.manifest.sections.iter().find(|s| s.spoken_heading == *heading).map(|s| s.id.clone()).ok_or_else(|| format!("the demo manuscript has no section {heading}"))?;
        p.apply(Op::SetRole { section: id.clone(), role: *role })?;
        let long_one = long && *heading == "Chapter Two";
        let mut samples = demo_reading(RATE, if long_one { 240 } else { *phrases }, n as u32 + 1, if noisy { NOISY_ROOM } else { QUIET_ROOM }, clicks || plosives || breaths);
        if clicks && *heading == "Chapter One" {
            add_clicks(&mut samples, RATE);
        }
        if plosives && *heading == "Chapter One" {
            add_plosives(&mut samples, RATE);
        }
        if breaths && *heading == "Chapter One" {
            add_breaths(&mut samples, RATE);
        }
        if hum {
            add_hum(&mut samples, RATE, 0);
        }
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(&id), device: device.clone(), sample_rate: RATE, bits: 24 })?;
        wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &samples).map_err(|e| e.to_string())?;
        takes::finish(&mut p, &take, &Finished { frames: samples.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 })?;
        let uses = if long_one { 12 } else { 1 };
        p.apply(Op::CreateTimeline { section: id, takes: vec![take; uses] })?;
        p.save()?;
    }
    if noisy || hum {
        let mut s = 977u32;
        let level = if noisy { NOISY_ROOM } else { QUIET_ROOM };
        let mut room: Vec<f32> = (0..5 * RATE)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * level
            })
            .collect();
        if hum {
            add_hum(&mut room, RATE, 7 * RATE as usize);
        }
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::RoomTone, section: None, device: device.clone(), sample_rate: RATE, bits: 24 })?;
        wav::write_all(&path, WavFormat::pcm(RATE, 1, 24), &room).map_err(|e| e.to_string())?;
        takes::finish(&mut p, &take, &Finished { frames: room.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 })?;
        p.apply(Op::SetRoomTone { take, setup: RoomToneSetup { microphone: "Generated audio".into(), gain: String::new(), position: String::new(), approved: true } })?;
        p.save()?;
    }
    let extra = match (noisy, clicks, plosives, breaths, hum) {
        (true, ..) => ", a noisy room with approved room tone",
        (_, true, ..) => ", five mouth clicks in Chapter One",
        (_, _, true, ..) => ", five p and b thumps in Chapter One",
        (_, _, _, true, _) => ", five breaths in Chapter One's pauses",
        (.., true) => ", a 60 Hz mains hum with approved room tone",
        _ => "",
    };
    println!("Made the demo book in {} ({} sections, generated audio{extra}).", p.root().display(), plan.len());
    Ok(())
}

/// The demo's mouth clicks in Chapter One: (seconds, ring in Hz, milliseconds, peak). Chapter One is a second of
/// room tone, then phrases of two seconds with 0.6 s pauses: 0.95 s is just before the first phrase, 3.3 and 5.9 s
/// are in pauses, 4.5 and 9.4 s are inside phrases.
const DEMO_CLICKS: [(f64, f64, f64, f32); 5] = [(0.95, 3000.0, 1.0, 0.02), (3.3, 4500.0, 0.6, 0.03), (4.5, 4000.0, 1.2, 0.04), (5.9, 3500.0, 2.0, 0.015), (9.4, 5000.0, 0.8, 0.05)];

/// Adds the demo's clicks: a ring dying away, as a mouth click sounds.
fn add_clicks(x: &mut [f32], rate: u32) {
    for (at, f, ms, peak) in DEMO_CLICKS {
        let start = (at * rate as f64) as usize;
        let n = (ms / 1000.0 * rate as f64) as usize;
        for i in 0..n.min(x.len().saturating_sub(start)) {
            let t = i as f64;
            x[start + i] += peak * ((-t / (n as f64 / 3.0)).exp() * (std::f64::consts::TAU * f * t / rate as f64).sin()) as f32;
        }
    }
}

/// The demo's plosives in Chapter One: (seconds, thump in Hz, milliseconds, peak). Phrases start at 1.0, 3.6, 6.2,
/// 8.8 and 11.4 s; four thumps come as a phrase starts, as a p or b begins a sentence, and one (7.0 s) inside a
/// phrase.
const DEMO_PLOSIVES: [(f64, f64, f64, f32); 5] = [(1.0, 60.0, 50.0, 0.12), (3.6, 45.0, 70.0, 0.08), (7.0, 70.0, 40.0, 0.1), (8.8, 50.0, 90.0, 0.15), (11.4, 80.0, 35.0, 0.06)];

/// Adds the demo's plosives: a pulse of breath on the microphone, rising smoothly over a few milliseconds and dying
/// away to nothing (t² e^(2(1−t)), the last 30% faded out: an abrupt start or end would itself be a click).
fn add_plosives(x: &mut [f32], rate: u32) {
    for (at, f, ms, peak) in DEMO_PLOSIVES {
        let start = (at * rate as f64) as usize;
        let n = (ms / 1000.0 * rate as f64) as usize;
        for i in 0..n.min(x.len().saturating_sub(start)) {
            let u = i as f64 / n as f64;
            let t = 5.0 * u;
            let fade = if u > 0.7 { 0.5 * (1.0 + (std::f64::consts::PI * (u - 0.7) / 0.3).cos()) } else { 1.0 };
            x[start + i] += peak * (t * t * (2.0 * (1.0 - t)).exp() * fade * (std::f64::consts::TAU * f * i as f64 / rate as f64).cos()) as f32;
        }
    }
}

/// The demo's breaths in Chapter One: (seconds, length in seconds, rms). Phrases run from 1.0, 3.6, 6.2, 8.8 and
/// 11.4 s for two seconds each; each breath is in the pause before a phrase and ends 0.1 s before it. The one at
/// 8.25 s is louder than the speech (whose rms is about 0.017).
const DEMO_BREATHS: [(f64, f64, f64); 5] = [(0.55, 0.35, 0.004), (3.15, 0.35, 0.006), (5.75, 0.3, 0.003), (8.25, 0.45, 0.03), (10.9, 0.4, 0.005)];

/// Adds the demo's breaths: noise through two broad resonances (900 and 2000 Hz), rising and falling smoothly.
fn add_breaths(x: &mut [f32], rate: u32) {
    let mut s = 4242u32;
    let r = rate as f64;
    for (at, len, rms) in DEMO_BREATHS {
        let n = (len * r) as usize;
        let w: Vec<f64> = (0..n)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0
            })
            .collect();
        let band = |f: f64, bw: f64| {
            let p = (-std::f64::consts::PI * bw / r).exp();
            let (a1, a2) = (2.0 * p * (std::f64::consts::TAU * f / r).cos(), -p * p);
            let mut y = vec![0.0; n];
            for i in 0..n {
                y[i] = (1.0 - p) * w[i] + a1 * if i > 0 { y[i - 1] } else { 0.0 } + a2 * if i > 1 { y[i - 2] } else { 0.0 };
            }
            y
        };
        let (b1, b2) = (band(900.0, 600.0), band(2000.0, 900.0));
        let y: Vec<f64> = b1.iter().zip(&b2).map(|(a, b)| a + b).collect();
        let level = (y.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
        let start = (at * r) as usize;
        for i in 0..n.min(x.len().saturating_sub(start)) {
            x[start + i] += (rms / level * y[i] * (std::f64::consts::PI * i as f64 / n as f64).sin()) as f32;
        }
    }
}

/// The demo's mains hum: a 60 Hz ground-loop buzz, (harmonic, rms), the fundamental and odd harmonics strongest.
const DEMO_HUM: [(usize, f64); 6] = [(1, 0.003), (2, 0.0008), (3, 0.0016), (4, 0.0004), (5, 0.0009), (7, 0.0005)];

/// Adds the demo's hum, from `offset` samples into its cycle (the room tone is recorded at another moment).
fn add_hum(x: &mut [f32], rate: u32, offset: usize) {
    for (i, v) in x.iter_mut().enumerate() {
        let t = (i + offset) as f64 / rate as f64;
        *v += DEMO_HUM.iter().map(|&(h, rms)| rms * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * h as f64 * 60.0 * t + h as f64).sin()).sum::<f64>() as f32;
    }
}

/// The demo's room noise: quiet (about -85 dB RMS), or noisy (about -55 dB, white).
const QUIET_ROOM: f32 = 0.0001;
const NOISY_ROOM: f32 = 0.0031;

fn demo_reading(rate: u32, phrases: usize, seed: u32, room: f32, smooth: bool) -> Vec<f32> {
    let mut x = Vec::new();
    demo_reading_into(rate, phrases, seed, room, smooth, |chunk| {
        x.extend_from_slice(chunk);
        Ok(())
    })
    .expect("collecting in memory cannot fail");
    x
}

/// The generated reading, handed over a phrase at a time (a second of room tone first, three at the end), so a long
/// take can be written as it is made. With `smooth`, each phrase fades in and out over 20 ms instead of starting and
/// stopping at once (a hard edge is itself a click, which the click demo leaves out).
fn demo_reading_into(rate: u32, phrases: usize, seed: u32, room: f32, smooth: bool, mut out: impl FnMut(&[f32]) -> Result<(), String>) -> Result<u64, String> {
    let mut s = seed.wrapping_mul(2654435761) | 1;
    let mut noise = move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        ((s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * room
    };
    let r = rate as usize;
    let mut frames = 0u64;
    let mut x: Vec<f32> = (0..r).map(|_| noise()).collect();
    for k in 0..phrases {
        for i in 0..2 * r {
            let t = i as f32 / rate as f32;
            let swell = 0.55 + 0.45 * (std::f32::consts::TAU * 3.0 * t).sin();
            let f = 170.0 + 15.0 * (k % 8) as f32;
            let v = 0.03 * swell * ((std::f32::consts::TAU * f * t).sin() + 0.5 * (std::f32::consts::TAU * 2.0 * f * t).sin() + 0.25 * (std::f32::consts::TAU * 4.0 * f * t).sin());
            let edge = if smooth { (i.min(2 * r - 1 - i) as f32 / (0.02 * rate as f32)).min(1.0) } else { 1.0 };
            x.push(v * edge + noise());
        }
        let pause = if k + 1 == phrases { 3 * r } else { 6 * r / 10 };
        x.extend((0..pause).map(|_| noise()));
        out(&x)?;
        frames += x.len() as u64;
        x.clear();
    }
    if phrases == 0 {
        out(&x)?;
        frames += x.len() as u64;
    }
    Ok(frames)
}

/// A long book for checklist 8.02: opening and closing credits, `2 × hours` chapters of 30 minutes (each its own take,
/// so the takes on disk are as long as the book), a retail sample, and a manuscript of about 300 pages (about 4,700
/// words a chapter at 16 chapters). Generated audio and generated text; nobody is recorded.
fn long_book(folder: &str, hours: u32) -> Result<(), String> {
    use narrate_core::project::model::*;
    use narrate_core::project::takes::{self, NewTake};
    use narrate_core::record::Finished;
    use narrate_core::wav::{SafeWavWriter, WavFormat};
    const RATE: u32 = 48000;
    const TITLE: &str = "The Long Ledger";
    let started = std::time::Instant::now();
    let chapters = 2 * hours as usize;
    let mut p = Project::create(&PathBuf::from(folder), TITLE)?;
    p.apply(Op::SetDetails { title: TITLE.into(), author: "A. Writer".into(), narrator: "N. Reader".into(), copyright: String::new() })?;
    p.save()?;
    // The manuscript: 75,000 words over the chapters, in passages of about 50 words.
    let words_per_chapter = 75_000 / chapters;
    let mut text = format!("# Opening Credits\n\n{TITLE}. Written by A. Writer. Narrated by N. Reader.\n\n");
    let mut g = Words::new(7);
    for c in 1..=chapters {
        text.push_str(&format!("# Chapter {c}\n\n"));
        let mut written = 0;
        while written < words_per_chapter {
            let (passage, n) = g.passage(50);
            text.push_str(&passage);
            text.push_str("\n\n");
            written += n;
        }
    }
    text.push_str(&format!("# Closing Credits\n\nThis has been {TITLE}. The end.\n\n# Retail Sample\n\nThe lamps along the harbour were lit one by one.\n"));
    let manuscript = std::env::temp_dir().join(format!("narrate-long-{}.md", std::process::id()));
    std::fs::write(&manuscript, &text).map_err(|e| e.to_string())?;
    let pv = import::preview(&manuscript)?;
    let imported = import::commit(&mut p, &manuscript, &pv);
    let _ = std::fs::remove_file(&manuscript);
    let rev = imported?.revision;
    p.apply(Op::LockRevision { revision: rev })?;
    p.save()?;
    // A phrase and its pause last 2.6 s: 692 of them make a 30-minute chapter.
    let mut plan: Vec<(String, SectionRole, usize)> = vec![("Opening Credits".into(), SectionRole::OpeningCredits, 2)];
    plan.extend((1..=chapters).map(|c| (format!("Chapter {c}"), SectionRole::Chapter, 692)));
    plan.push(("Closing Credits".into(), SectionRole::ClosingCredits, 2));
    plan.push(("Retail Sample".into(), SectionRole::RetailSample, 3));
    let device = DeviceInfo { host: "generated".into(), name: "Generated audio (long book)".into(), device_rate: RATE, device_channels: 1, sample_format: "F32".into(), channel: 0 };
    let mut total = 0u64;
    for (n, (heading, role, phrases)) in plan.iter().enumerate() {
        let id = p.manifest.sections.iter().find(|s| &s.spoken_heading == heading).map(|s| s.id.clone()).ok_or_else(|| format!("the manuscript has no section {heading}"))?;
        p.apply(Op::SetRole { section: id.clone(), role: *role })?;
        let (take, path) = takes::begin(&mut p, NewTake { kind: TakeKind::Reading, section: Some(&id), device: device.clone(), sample_rate: RATE, bits: 24 })?;
        let mut w = SafeWavWriter::create(&path, WavFormat::pcm(RATE, 1, 24)).map_err(|e| e.to_string())?;
        let frames = demo_reading_into(RATE, *phrases, n as u32 + 1, QUIET_ROOM, false, |chunk| w.write(chunk).map_err(|e| e.to_string()))?;
        w.finish().map_err(|e| e.to_string())?;
        takes::finish(&mut p, &take, &Finished { frames, interrupted: None, overruns_at: vec![], overrun_frames: 0 })?;
        p.apply(Op::CreateTimeline { section: id, takes: vec![take] })?;
        p.save()?;
        total += frames;
        println!("  {heading}: {:.1} minutes", frames as f64 / RATE as f64 / 60.0);
    }
    println!(
        "Made the long book in {} ({} sections, {:.2} hours of generated audio, {} passages) in {:.0} s.",
        p.root().display(),
        plan.len(),
        total as f64 / RATE as f64 / 3600.0,
        p.manifest.sections.iter().map(|s| s.blocks.len()).sum::<usize>(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Plain generated prose for the long book's manuscript: sentences of common words, the same for the same seed.
struct Words(u32);

impl Words {
    const LIST: [&'static str; 48] = [
        "the", "lamp", "harbour", "ledger", "was", "and", "of", "a", "light", "by", "morning", "tide", "she", "he",
        "turned", "slowly", "along", "quiet", "street", "counter", "house", "wind", "over", "water", "they", "found",
        "old", "letter", "under", "door", "night", "kept", "every", "name", "small", "boat", "into", "rain", "glass",
        "before", "page", "his", "her", "long", "road", "said", "nothing", "again",
    ];

    fn new(seed: u32) -> Self {
        Words(seed | 1)
    }

    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as usize % n
    }

    /// About `target` words in sentences of 6 to 17 words; the text and its word count.
    fn passage(&mut self, target: usize) -> (String, usize) {
        let mut out = String::new();
        let mut count = 0;
        while count < target {
            let len = 6 + self.next(12);
            for i in 0..len {
                let w = Self::LIST[self.next(Self::LIST.len())];
                if i == 0 {
                    let mut c = w.chars();
                    out.extend(c.next().map(|f| f.to_ascii_uppercase()));
                    out.push_str(c.as_str());
                } else {
                    out.push(' ');
                    out.push_str(w);
                }
            }
            out.push_str(". ");
            count += len;
        }
        (out.trim_end().to_string(), count)
    }
}