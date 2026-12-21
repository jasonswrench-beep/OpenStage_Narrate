//! Development aid for checklist 7b.11's second half (and 7b.01): tries every repair on one real recording and writes
//! a listening kit, so a person can hear each repair before and after, and what the program measured.
//!
//!   cargo run --release -p narrate-core --example listening_kit -- AUDIO LABEL OUT-FOLDER
//!
//! AUDIO is a WAV or MP3 of a narrator's reading (mixed to mono). It becomes one chapter of a new book in
//! OUT-FOLDER/book, with room tone gathered from the reading's own quietest pauses and approved (a narrator would
//! record it; the kit has only the reading). Then, as a narrator would in the program:
//!   1. the chapter is scanned for issues (7b.09) and each suggestion repaired with its own repair; a few of each kind
//!      are written as clips: the stretch as it was, a short silence, then the same stretch repaired;
//!   2. the chapter is mastered four ways, as it is, with noise reduction and the expander (7b.01), with hum removal
//!      (7b.07), and with both, and three 20-second stretches of each are written at one listening level. Where hum
//!      is found, two alternatives to the program's 4 Hz notch are tried on the as-recorded master, for the owner to
//!      compare by ear (they are not in the program): a notch 10 Hz wide, which rings for a shorter time, and hum
//!      taken out only in the pauses, by fitting and subtracting a sine at each hum frequency, which never touches
//!      the voice and cannot ring.
//!
//! OUT-FOLDER/report.md says what was found, repaired and measured. The recording, the book and the clips are the
//! narrator's and stay out of git (fixtures/private).
use narrate_core::analysis::{self, Analysis};
use narrate_core::project::model::*;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{masters, Op, Project};
use narrate_core::record::Finished;
use narrate_core::render::Renderer;
use narrate_core::wav::{self, WavFormat, WavReader};
use narrate_core::{hum, roomtone, suggest};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Clips written for each kind of issue, spread through the chapter.
const CLIPS_PER_KIND: usize = 5;
/// Context either side of a repair in its clip (s).
const CONTEXT: f64 = 2.0;
/// The silence between "as it was" and "repaired" in a clip (s).
const GAP: f64 = 0.75;
/// The mastered stretches: their length (s) and how many.
const STRETCH: f64 = 20.0;
const STRETCHES: usize = 3;
/// Room tone gathered from pauses: windows within this of the noise floor, in runs at least this long, up to this much.
const ROOM_WITHIN_DB: f64 = 3.0;
const ROOM_RUN_S: f64 = 0.3;
const ROOM_MOST_S: f64 = 20.0;
/// The wider notch tried beside the program's (`hum::WIDTH_HZ`), Hz at -3 dB.
const WIDE_NOTCH_HZ: f64 = 10.0;
/// Hum taken out only in pauses: a 10 ms window is a pause when within this of the gathered room tone's level; the
/// pause is kept this far from speech, at least this long, faded in and out over this, and fitted in windows this long.
const PAUSE_WITHIN_DB: f64 = 15.0;
const PAUSE_MARGIN_S: f64 = 0.01;
const PAUSE_SHORTEST_S: f64 = 0.06;
const PAUSE_FADE_S: f64 = 0.01;
const FIT_S: f64 = 0.2;

fn db(ms: f64) -> f64 {
    10.0 * ms.max(1e-20).log10()
}

fn energy(x: &[f32]) -> f64 {
    x.iter().map(|&v| v as f64 * v as f64).sum()
}

fn level_db(x: &[f32]) -> f64 {
    db(energy(x) / x.len().max(1) as f64)
}

fn clock(s: f64) -> String {
    format!("{}:{:04.1}", (s / 60.0) as u64, s % 60.0)
}

fn file_clock(s: f64) -> String {
    format!("{:02}m{:04.1}s", (s / 60.0) as u64, s % 60.0)
}

/// The recording as mono samples and its rate.
fn read_mono(path: &Path) -> (Vec<f32>, u32) {
    let (rate, ch, x) = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        let d = narrate_core::mp3::decode(path).expect("the MP3 decodes");
        (d.sample_rate, d.channels, d.samples)
    } else {
        let mut r = WavReader::open(path).expect("the WAV opens");
        let f = r.format;
        let mut out = Vec::new();
        while r.read_frames(1 << 16, &mut out).expect("the WAV reads") > 0 {}
        (f.sample_rate, f.channels, out)
    };
    let ch = ch.max(1) as usize;
    (x.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect(), rate)
}

/// Room tone from the reading's own pauses: the runs of 10 ms windows near the noise floor, joined with short fades.
fn gather_room(x: &[f32], rate: u32, a: &Analysis, floor_db: f64) -> Vec<f32> {
    let run = (ROOM_RUN_S / a.window_seconds).round() as usize;
    let w = (a.window_seconds * rate as f64).round() as usize;
    let fade = (0.005 * rate as f64) as usize;
    let mut out = Vec::new();
    let mut start = None;
    for i in 0..=a.window_count() {
        let quiet = i < a.window_count() && a.window_sums[i] > 0.0 && a.window_db(i) <= floor_db + ROOM_WITHIN_DB;
        match (quiet, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= run {
                    // Leave a window at each end, where the pause meets a sound.
                    let piece = &x[(s + 1) * w..((i - 1) * w).min(x.len())];
                    let n = piece.len();
                    out.extend(piece.iter().enumerate().map(|(k, &v)| {
                        let g = (k.min(n - 1 - k) as f32 / fade as f32).min(1.0);
                        v * g
                    }));
                }
                start = None;
            }
            _ => {}
        }
        if out.len() as f64 >= ROOM_MOST_S * rate as f64 {
            break;
        }
    }
    out
}

fn device(rate: u32) -> DeviceInfo {
    DeviceInfo { host: "file".into(), name: "The narrator's recording".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 }
}

fn take(p: &mut Project, kind: TakeKind, section: Option<&str>, x: &[f32], rate: u32) -> String {
    let (id, path) = takes::begin(p, NewTake { kind, section, device: device(rate), sample_rate: rate, bits: 24 }).unwrap();
    wav::write_all(&path, WavFormat::pcm(rate, 1, 24), x).unwrap();
    takes::finish(p, &id, &Finished { frames: x.len() as u64, interrupted: None, overruns_at: vec![], overrun_frames: 0 }).unwrap();
    id
}

fn render(p: &Project, from: u64, n: usize) -> Vec<f32> {
    let tl = p.manifest.timeline("s-1").unwrap();
    let mut r = Renderer::new(p.root(), &p.manifest, tl);
    let n = n.min(r.length().saturating_sub(from) as usize);
    let mut buf = vec![0f32; n];
    r.render(from, &mut buf).unwrap();
    buf
}

fn length(p: &Project) -> u64 {
    let tl = p.manifest.timeline("s-1").unwrap();
    Renderer::new(p.root(), &p.manifest, tl).length()
}

fn write_clip(path: &Path, rate: u32, x: &[f32]) {
    // Clips are listened to, never delivered: keep any peak from wrapping.
    let y: Vec<f32> = x.iter().map(|v| v.clamp(-1.0, 1.0)).collect();
    wav::write_all(path, WavFormat::pcm(rate, 1, 24), &y).unwrap();
}

fn issue_word(i: Issue) -> &'static str {
    match i {
        Issue::Click => "click",
        Issue::Plosive => "plosive",
        Issue::LoudBreath => "loud-breath",
        Issue::NoiseSpike => "noise-spike",
        Issue::Clipping => "clipping",
        Issue::LongPause => "long-pause",
        Issue::AbruptCut => "abrupt-cut",
    }
}

/// A second-order filter (RBJ's cookbook).
fn biquad(x: &[f32], rate: u32, kind: &str, hz: f64, q: f64) -> Vec<f32> {
    let w = std::f64::consts::TAU * hz / rate as f64;
    let (c, al) = (w.cos(), w.sin() / (2.0 * q));
    let (b, a) = match kind {
        "low" => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
        "high" => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al]),
        _ => ([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al]),
    };
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    x.iter()
        .map(|&v| {
            let v = v as f64;
            let y = (b[0] * v + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2) / a[0];
            (x2, x1, y2, y1) = (x1, v, y1, y);
            y as f32
        })
        .collect()
}

fn band(x: &[f32], rate: u32, kind: &str, hz: f64) -> Vec<f32> {
    biquad(&biquad(x, rate, kind, hz, 0.707), rate, kind, hz, 0.707)
}

/// Third-octave band centres from 80 Hz to 8 kHz.
fn centres() -> Vec<f64> {
    (0..=20).map(|k| 80.0 * 2f64.powf(k as f64 / 3.0)).collect()
}

/// The speech: every 10 ms window of `x` within 30 dB of its loudest.
fn speech(x: &[f32], rate: u32) -> Vec<(usize, usize)> {
    let w = rate as usize / 100;
    let l: Vec<f64> = x.chunks(w).map(|c| energy(c) / c.len() as f64).collect();
    let top = l.iter().cloned().fold(0.0, f64::max);
    l.iter().enumerate().filter(|(_, &v)| v > top * 1e-3).map(|(i, _)| (i * w, ((i + 1) * w).min(x.len()))).collect()
}

/// Each third-octave band's energy over the windows given.
fn bands(x: &[f32], rate: u32, at: &[(usize, usize)]) -> Vec<f64> {
    centres()
        .iter()
        .map(|&f| {
            let y = biquad(&biquad(x, rate, "band", f, 4.32), rate, "band", f, 4.32);
            at.iter().map(|&(a, b)| energy(&y[a..b])).sum()
        })
        .collect()
}

fn read_all(path: &Path) -> Vec<f32> {
    let mut r = WavReader::open(path).unwrap();
    let mut out = Vec::new();
    while r.read_frames(1 << 16, &mut out).unwrap() > 0 {}
    out
}

/// A notch (the same band-stop as `hum.rs`) at each frequency, `width` Hz wide at -3 dB.
fn notches(x: &[f32], rate: u32, at: &[f64], width: f64) -> Vec<f32> {
    let mut y: Vec<f64> = x.iter().map(|&v| v as f64).collect();
    for &hz in at.iter().filter(|&&hz| hz < rate as f64 / 2.0 - width) {
        let w = std::f64::consts::TAU * hz / rate as f64;
        let alpha = w.sin() * (width / hz) / 2.0;
        let (a0, c) = (1.0 + alpha, -2.0 * w.cos());
        let (b, a) = ([1.0 / a0, c / a0, 1.0 / a0], [c / a0, (1.0 - alpha) / a0]);
        let mut s = [0.0; 2];
        for v in y.iter_mut() {
            let o = b[0] * *v + s[0];
            s[0] = b[1] * *v - a[0] * o + s[1];
            s[1] = b[2] * *v - a[1] * o;
            *v = o;
        }
    }
    y.into_iter().map(|v| v as f32).collect()
}

/// The pauses: runs of 10 ms windows within `PAUSE_WITHIN_DB` of `room_db`, kept `PAUSE_MARGIN_S` from speech and
/// at least `PAUSE_SHORTEST_S` long, in samples.
fn pauses(x: &[f32], rate: u32, room_db: f64) -> Vec<(usize, usize)> {
    let w = rate as usize / 100;
    let quiet: Vec<bool> = x.chunks(w).map(|c| level_db(c) < room_db + PAUSE_WITHIN_DB).collect();
    let (margin, shortest) = ((PAUSE_MARGIN_S * rate as f64) as usize, (PAUSE_SHORTEST_S * rate as f64) as usize);
    let mut out = Vec::new();
    let mut i = 0;
    while i < quiet.len() {
        if !quiet[i] {
            i += 1;
            continue;
        }
        let s = i;
        while i < quiet.len() && quiet[i] {
            i += 1;
        }
        let (a, b) = (s * w + margin, (i * w).min(x.len()).saturating_sub(margin));
        if b > a && b - a >= shortest {
            out.push((a, b));
        }
    }
    out
}

/// Hum taken out only in the pauses: in each window of `FIT_S` (overlapping by half), a sine at each hum frequency
/// (refined within 0.4 Hz, as mains drifts) is fitted by least squares and subtracted, faded in and out at the
/// pause's ends. Speech is left exactly as it was; a fitted sine has no filter to ring.
fn hum_in_pauses(x: &[f32], rate: u32, at: &[f64], runs: &[(usize, usize)]) -> Vec<f32> {
    let mut y = x.to_vec();
    let fit = (FIT_S * rate as f64) as usize;
    let fade = ((PAUSE_FADE_S * rate as f64) as usize).max(1);
    for &(s, e) in runs {
        let n = e - s;
        let len = fit.min(n);
        let hop = (len / 2).max(1);
        let mut model = vec![0.0f64; n];
        let mut weight = vec![0.0f64; n];
        let mut starts: Vec<usize> = (0..).map(|k| k * hop).take_while(|&o| o + len <= n).collect();
        if starts.last() != Some(&(n - len)) {
            starts.push(n - len);
        }
        for o in starts {
            let mut r: Vec<f64> = x[s + o..s + o + len].iter().map(|&v| v as f64).collect();
            let mut m = vec![0.0f64; len];
            for &hz in at {
                let mut best = (0.0, hz, 0.0, 0.0);
                for k in -4..=4 {
                    let f = hz + k as f64 * 0.1;
                    let w = std::f64::consts::TAU * f / rate as f64;
                    let (mut c, mut sn) = (0.0, 0.0);
                    for (j, v) in r.iter().enumerate() {
                        let ph = w * j as f64;
                        c += v * ph.cos();
                        sn += v * ph.sin();
                    }
                    if c * c + sn * sn > best.0 {
                        best = (c * c + sn * sn, f, c, sn);
                    }
                }
                let (_, f, c, sn) = best;
                let w = std::f64::consts::TAU * f / rate as f64;
                let (a, b) = (2.0 * c / len as f64, 2.0 * sn / len as f64);
                for (j, (v, mv)) in r.iter_mut().zip(m.iter_mut()).enumerate() {
                    let h = a * (w * j as f64).cos() + b * (w * j as f64).sin();
                    *v -= h;
                    *mv += h;
                }
            }
            for j in 0..len {
                let wt = 1e-3 + 0.5 - 0.5 * (std::f64::consts::TAU * (j as f64 + 0.5) / len as f64).cos();
                model[o + j] += m[j] * wt;
                weight[o + j] += wt;
            }
        }
        for j in 0..n {
            let g = (j.min(n - 1 - j) as f64 / fade as f64).min(1.0);
            y[s + j] -= (g * model[j] / weight[j]) as f32;
        }
    }
    y
}

/// The ring after words: each word end (100 ms of speech, then 400 ms of pause), the level of the band around the
/// lowest hum frequency over 0-50, 50-100, 100-300 and 300-400 ms after it, averaged in dB over the word ends.
fn ring(x: &[f32], rate: u32, hz: f64, ends: &[usize]) -> [f64; 4] {
    let y = biquad(&biquad(x, rate, "band", hz, 4.0), rate, "band", hz, 4.0);
    let ms = |m: usize| m * rate as usize / 1000;
    let spans = [(0, 50), (50, 100), (100, 300), (300, 400)];
    let mut out = [0.0; 4];
    for (k, &(a, b)) in spans.iter().enumerate() {
        let v: Vec<f64> = ends.iter().filter(|&&e| e + ms(b) <= y.len()).map(|&e| level_db(&y[e + ms(a)..e + ms(b)])).collect();
        out[k] = v.iter().sum::<f64>() / v.len().max(1) as f64;
    }
    out
}

/// Word ends: 10 ms windows where at least 100 ms over `room_db + 10` is followed by at least 400 ms under it.
fn word_ends(x: &[f32], rate: u32, room_db: f64) -> Vec<usize> {
    let w = rate as usize / 100;
    let loud: Vec<bool> = x.chunks(w).map(|c| level_db(c) > room_db + 10.0).collect();
    (10..loud.len().saturating_sub(40)).filter(|&i| loud[i - 10..i].iter().all(|&l| l) && loud[i..i + 40].iter().all(|&l| !l)).map(|i| i * w).collect()
}

fn preset(name: &str, nr: bool, remove_hum: bool) -> Preset {
    Preset {
        name: name.into(),
        narrator: String::new(),
        setup: "listening kit".into(),
        high_pass_hz: Some(80.0),
        remove_hum,
        eq: Vec::new(),
        // The values the window's tests use for a home room (12 dB at most; a gentle expander).
        noise_reduction: nr.then_some(NoiseReduction { reduction_db: 12.0 }),
        expander: nr.then_some(Expander { above_room_tone_db: 6.0, ratio: 2.0, range_db: 6.0, release_ms: 150.0 }),
        compressor: None,
        de_esser: None,
        gain_db: 0.0,
        // No limiter: what differs between the masters is the repair alone.
        limiter: None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [audio, label, out] = &args[..] else {
        eprintln!("listening_kit AUDIO LABEL OUT-FOLDER");
        std::process::exit(2);
    };
    let out = PathBuf::from(out);
    let started = std::time::Instant::now();
    let (x, rate) = read_mono(Path::new(audio));
    let seconds = x.len() as f64 / rate as f64;
    let mut r = String::new();
    writeln!(r, "# Recording {label}: listening kit\n").unwrap();
    writeln!(r, "{:.1} minutes, {rate} Hz, mixed to mono. Made by `core/examples/listening_kit.rs`.\n", seconds / 60.0).unwrap();

    // ---- The book --------------------------------------------------------------------------------------------------
    let book = out.join("book");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(out.join("edits")).unwrap();
    std::fs::create_dir_all(out.join("mastering")).unwrap();
    let a = analysis::analyse(&x, rate, 1);
    let rt = roomtone::find(&a);
    let floor = rt.noise_floor.rms_db();
    let mut p = Project::create(&book, &format!("Recording {label}")).unwrap();
    p.commit_direct(|m| {
        let id = m.new_id("s");
        m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: format!("Recording {label}"), retail_title: label.clone(), file_name: String::new(), file_name_set: false, blocks: vec![] });
        Ok(())
    })
    .unwrap();
    let reading = take(&mut p, TakeKind::Reading, Some("s-1"), &x, rate);
    p.apply(Op::CreateTimeline { section: "s-1".into(), takes: vec![reading] }).unwrap();
    p.apply(Op::SetRipple { section: "s-1".into(), ripple: true }).unwrap();
    writeln!(r, "## Room tone\n").unwrap();
    match &rt.noise_floor {
        roomtone::NoiseFloor::Measured { rms_db, region, .. } => writeln!(r, "Noise floor measured: {rms_db:.1} dB RMS (steady, at {}).", clock(region.start_seconds)).unwrap(),
        roomtone::NoiseFloor::Intermittent { rms_db, region, .. } => writeln!(r, "Noise floor {rms_db:.1} dB RMS, but the quietest stretch (at {}) holds sudden noise.", clock(region.start_seconds)).unwrap(),
        roomtone::NoiseFloor::Insufficient { reason, .. } => writeln!(r, "No clear room tone: {reason}.").unwrap(),
    }
    if !rt.digital_silence.is_empty() {
        writeln!(r, "Digital silence (every sample zero) in {} stretch(es).", rt.digital_silence.len()).unwrap();
    }
    let room = floor.map(|f| gather_room(&x, rate, &a, f)).unwrap_or_default();
    let mut hum_found = hum::Hum::default();
    let room_db = level_db(&room);
    if room.len() as f64 >= 0.5 * rate as f64 {
        let id = take(&mut p, TakeKind::RoomTone, None, &room, rate);
        p.apply(Op::SetRoomTone { take: id, setup: RoomToneSetup { microphone: "as recorded".into(), gain: String::new(), position: String::new(), approved: true } }).unwrap();
        hum_found = hum::detect(&room, rate);
        write_clip(&out.join("mastering").join("room-tone-gathered.wav"), rate, &room);
        writeln!(r, "Room tone gathered from the reading's pauses: {:.1} s at {:.1} dB RMS (`mastering/room-tone-gathered.wav`), approved for the kit.", room.len() as f64 / rate as f64, level_db(&room)).unwrap();
        match hum_found.mains_hz {
            Some(m) => writeln!(
                r,
                "Mains hum found in it: {m:.2} Hz mains, lines at {}; {:.1} dBFS all together, so the program {} it (it removes hum from {} dBFS).",
                hum_found.lines.iter().map(|l| format!("{:.1} Hz ({:.1} dBFS, {:.1} dB over the bands beside it)", l.hz, l.level_db, l.above_db)).collect::<Vec<_>>().join(", "),
                hum_found.level_db(),
                if hum_found.worth_removing() { "removes" } else { "leaves" },
                hum::REMOVE_FROM_DB
            )
            .unwrap(),
            None => writeln!(r, "No mains hum found in it, so hum removal does nothing.").unwrap(),
        }
    } else {
        writeln!(r, "Not enough quiet pause to gather room tone ({:.2} s), so noise reduction and hum removal cannot be tried.", room.len() as f64 / rate as f64).unwrap();
    }
    p.save().unwrap();

    // ---- 1. Scan and repair -----------------------------------------------------------------------------------------
    let take_bytes = std::fs::read(book.join(&p.manifest.takes[0].file)).unwrap();
    let length_before = length(&p);
    let s = suggest::scan_all(p.root(), &p.manifest, "s-1").unwrap();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &s.found {
        *counts.entry(issue_word(f.issue)).or_default() += 1;
    }
    writeln!(r, "\n## Issues found and repaired (7b.04 to 7b.06, 7b.09)\n").unwrap();
    writeln!(r, "The scan's floor: {:.1} dB. Found {} issue(s): {}.\n", s.floor_db, s.found.len(), if counts.is_empty() { "none".into() } else { counts.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ") }).unwrap();
    p.apply(Op::Suggest { section: "s-1".into(), edit_revision: s.edit_revision, found: s.found.clone(), by: "Listening kit".into(), at: "2026-12-20T12:00:00Z".into() }).unwrap();
    let pickups: Vec<(String, Issue, u64)> = p
        .manifest
        .pickups
        .iter()
        .filter_map(|k| k.suggested.as_ref().map(|g| (k.id.clone(), g.issue, 0)))
        .collect();
    // Which of each kind get a clip: across the range of how strongly each stood out (the first number in the scan's
    // words, "21 dB over ..."; for a click, its loudness against the speech), weakest to strongest, so listening
    // shows where a finder's threshold belongs. Clip 1 is the weakest.
    let strength = |id: &str| -> f64 {
        let note = &p.manifest.pickup(id).unwrap().note;
        // A click's words give its loudness against the speech, under it or over it.
        let n = note.split_whitespace().find_map(|w| w.parse::<f64>().ok()).unwrap_or(0.0);
        if note.contains(" under the speech") { -n } else { n }
    };
    let mut by_kind: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, (_, issue, _)) in pickups.iter().enumerate() {
        by_kind.entry(issue_word(*issue)).or_default().push(i);
    }
    let mut clip_of: BTreeMap<usize, usize> = BTreeMap::new();
    for list in by_kind.values_mut() {
        list.sort_by(|&a, &b| strength(&pickups[a].0).total_cmp(&strength(&pickups[b].0)));
        let n = list.len();
        let k = n.min(CLIPS_PER_KIND);
        for j in 0..k {
            let at = if k == 1 { 0 } else { j * (n - 1) / (k - 1) };
            clip_of.insert(list[at], j + 1);
        }
    }
    let words: BTreeMap<String, String> = p.manifest.pickups.iter().map(|k| (k.id.clone(), k.note.clone())).collect();
    for (kind, list) in &by_kind {
        let v: Vec<f64> = list.iter().map(|&i| strength(&pickups[i].0)).collect();
        let q = |f: f64| v[((v.len() - 1) as f64 * f).round() as usize];
        writeln!(r, "- {kind}: {} found, {:.1} per minute; how far each stood out (the scan's first number): weakest {:.1}, quartiles {:.1} / {:.1} / {:.1}, strongest {:.1}", v.len(), v.len() as f64 / (seconds / 60.0), q(0.0), q(0.25), q(0.5), q(0.75), q(1.0)).unwrap();
    }
    writeln!(r).unwrap();
    writeln!(r, "| Clip | Issue | At | What the scan measured | Repair | What changed |").unwrap();
    writeln!(r, "|---|---|---|---|---|---|").unwrap();
    let mut repaired: BTreeMap<&str, usize> = BTreeMap::new();
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    let ctx = (CONTEXT * rate as f64) as u64;
    for (i, (id, issue, _)) in pickups.iter().enumerate() {
        let k = p.manifest.pickup(id).unwrap().clone();
        let place = narrate_core::project::proof::place_of(&p.manifest, &k);
        let Some(from) = place.position else { continue };
        let to = from + k.span;
        let a0 = from.saturating_sub(ctx);
        let n = (to + ctx - a0) as usize;
        let before = render(&p, a0, n);
        let len0 = length(&p);
        let op = match suggest::repair_op(p.root(), &p.manifest, id, "2026-12-20T12:30:00Z") {
            Ok(op) => op,
            Err(e) => {
                *refused.entry(format!("{}: {e}", issue_word(*issue))).or_default() += 1;
                continue;
            }
        };
        p.apply(Op::RepairSuggestion { pickup: id.clone(), repair: Box::new(op), by: "Listening kit".into(), at: "2026-12-20T12:30:00Z".into() }).unwrap();
        *repaired.entry(issue_word(*issue)).or_default() += 1;
        let Some(&j) = clip_of.get(&i) else { continue };
        let shorter = len0 - length(&p);
        let after = render(&p, a0, n - shorter as usize);
        let (fa, ta) = ((from - a0) as usize, (to - a0) as usize);
        let changed = match issue {
            Issue::Plosive => {
                let (lb, la) = (band(&before, rate, "low", 150.0), band(&after, rate, "low", 150.0));
                let (hb, ha) = (band(&before, rate, "high", 250.0), band(&after, rate, "high", 250.0));
                format!("below 150 Hz {:.1} dB lower; above 250 Hz {:+.2} dB", db(energy(&lb[fa..ta]) / energy(&la[fa..ta]).max(1e-30)), db(energy(&ha[fa..ta]) / energy(&hb[fa..ta]).max(1e-30)))
            }
            Issue::LongPause => format!("{:.2} s shorter", shorter as f64 / rate as f64),
            Issue::Click | Issue::Clipping => {
                let pk = |y: &[f32]| y.iter().fold(0f32, |m, v| m.max(v.abs())) as f64;
                format!("its peak {:.1} dB lower (the span's level {:.1} dB lower)", 20.0 * (pk(&before[fa..ta]) / pk(&after[fa..ta]).max(1e-9)).log10(), level_db(&before[fa..ta]) - level_db(&after[fa..ta]))
            }
            _ => format!("the span {:.1} dB lower", level_db(&before[fa..ta]) - level_db(&after[fa..ta])),
        };
        let at_s = from as f64 / rate as f64;
        let name = format!("{}-{j}-at-{}.wav", issue_word(*issue), file_clock(at_s));
        let mut clip = before.clone();
        clip.extend(std::iter::repeat_n(0.0, (GAP * rate as f64) as usize));
        clip.extend(&after);
        write_clip(&out.join("edits").join(&name), rate, &clip);
        writeln!(
            r,
            "| `edits/{name}` | {} | {} | {} | {} | {changed} |",
            issue_word(*issue),
            clock(at_s),
            words.get(id).map(|w| w.replace('|', "/")).unwrap_or_default(),
            suggest::repair_words(*issue).unwrap_or("none")
        )
        .unwrap();
    }
    writeln!(r, "\nEach clip: the stretch as it was ({CONTEXT} s either side), {GAP} s of silence, then the same stretch repaired. For each kind, clip 1 is the weakest found and the last the strongest, with the others between.\n").unwrap();
    writeln!(r, "Repaired: {}.", if repaired.is_empty() { "none".into() } else { repaired.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ") }).unwrap();
    for (why, n) in &refused {
        writeln!(r, "Not repaired ({n}): {why}.").unwrap();
    }
    let again = suggest::scan_all(p.root(), &p.manifest, "s-1").unwrap();
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &again.found {
        *left.entry(issue_word(f.issue)).or_default() += 1;
    }
    writeln!(r, "Scanned again after the repairs: {} found ({}).", again.found.len(), if left.is_empty() { "none".into() } else { left.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ") }).unwrap();
    writeln!(r, "Chapter length {:.2} s before, {:.2} s after.", length_before as f64 / rate as f64, length(&p) as f64 / rate as f64).unwrap();
    p.save().unwrap();
    assert_eq!(std::fs::read(book.join(&p.manifest.takes[0].file)).unwrap(), take_bytes, "the reading's take changed");
    writeln!(r, "The reading's take is unchanged, byte for byte.").unwrap();

    // ---- 2. Mastering -----------------------------------------------------------------------------------------------
    writeln!(r, "\n## Mastering: noise reduction (7b.01) and hum removal (7b.07)\n").unwrap();
    let has_room = p.manifest.takes.iter().any(|t| t.kind == TakeKind::RoomTone);
    let variants: Vec<(&str, bool, bool)> = if has_room {
        let mut v = vec![("as-recorded", false, false), ("noise-reduction", true, false)];
        if hum_found.mains_hz.is_some() {
            v.push(("hum-removal", false, true));
            v.push(("both", true, true));
        }
        v
    } else {
        vec![("as-recorded", false, false)]
    };
    let mut mastered: Vec<(String, Vec<f32>, Option<Master>)> = Vec::new();
    for (name, nr, h) in &variants {
        p.apply(Op::SavePreset { preset: preset(name, *nr, *h) }).unwrap();
        p.apply(Op::ChoosePreset { section: Some("s-1".into()), choice: PresetChoice::Named(name.to_string()) }).unwrap();
        masters::render(&mut p, "s-1").unwrap();
        let m = p.manifest.latest_master("s-1").unwrap().clone();
        mastered.push((name.to_string(), read_all(&book.join(&m.file)), Some(m)));
    }
    // The two alternatives to the program's notch, on the as-recorded master, at the frequencies the program removed.
    let removed: Vec<f64> = mastered.iter().find(|(n, ..)| n == "hum-removal").and_then(|(_, _, m)| m.as_ref()).map(|m| m.hum_removed_hz.clone()).unwrap_or_default();
    if !removed.is_empty() {
        let plain = mastered[0].1.clone();
        mastered.push(("hum-wide-notch".into(), notches(&plain, rate, &removed, WIDE_NOTCH_HZ), None));
        let runs = pauses(&plain, rate, room_db);
        let covered: usize = runs.iter().map(|&(a, b)| b - a).sum();
        mastered.push(("hum-in-pauses".into(), hum_in_pauses(&plain, rate, &removed, &runs), None));
        writeln!(
            r,
            "Two alternatives to the program's hum removal (a {:.0} Hz notch) are made by the kit from the as-recorded master: `hum-wide-notch`, a notch {WIDE_NOTCH_HZ:.0} Hz wide at the same frequencies, and `hum-in-pauses`, a sine fitted and subtracted at each frequency only in the pauses ({} pauses, {:.0}% of the chapter), the speech left as it was.\n",
            hum::WIDTH_HZ,
            runs.len(),
            100.0 * covered as f64 / plain.len() as f64
        )
        .unwrap();
    }
    let plain = &mastered[0].1;
    let sp = speech(plain, rate);
    let plain_bands = bands(plain, rate, &sp);
    let top = plain_bands.iter().cloned().fold(0.0, f64::max);
    writeln!(r, "Each master: a high-pass at 80 Hz, no limiter, no level change, so they differ only by the stage tried.\n").unwrap();
    writeln!(r, "| Master | Level (dB RMS) | Noise floor found (dB) | Quietest tenth (dB) | Voice level change (dB) | Largest change of a speech band (dB) | Hum removed at |").unwrap();
    writeln!(r, "|---|---|---|---|---|---|---|").unwrap();
    // The pauses: the quietest tenth of the as-recorded master's 10 ms windows, their average level in dB.
    let w = rate as usize / 100;
    let mut quiet: Vec<(f64, usize)> = plain.chunks(w).enumerate().map(|(i, c)| (energy(c) / c.len() as f64, i)).collect();
    quiet.sort_by(|a, b| a.0.total_cmp(&b.0));
    let quiet: Vec<usize> = quiet.iter().filter(|q| q.0 > 0.0).take(quiet.len() / 10).map(|&(_, i)| i).collect();
    let pause_db = |y: &[f32]| quiet.iter().map(|&i| level_db(&y[i * w..((i + 1) * w).min(y.len())])).sum::<f64>() / quiet.len().max(1) as f64;
    let sp_energy = |y: &[f32]| sp.iter().map(|&(a, b)| energy(&y[a..b])).sum::<f64>();
    for (name, y, m) in &mastered {
        let b = bands(y, rate, &sp);
        let worst = b.iter().zip(&plain_bands).filter(|(_, &pb)| pb > top * 1e-3).map(|(a, pb)| db(a / pb)).fold(0.0f64, |w, d| if d.abs() > w.abs() { d } else { w });
        writeln!(
            r,
            "| {name} | {} | {} | {:.1} | {} | {worst:+.2} | {} |",
            match m {
                Some(m) => format!("{:.1}", m.measured.as_ref().map(|v| v.rms_db).unwrap_or(f64::NAN)),
                None => format!("{:.1} (kit)", level_db(y)),
            },
            match m {
                Some(m) => m.measured.as_ref().and_then(|v| v.noise_floor_db).map(|f| format!("{f:.1}")).unwrap_or("none clear".into()),
                None => "–".into(),
            },
            pause_db(y),
            match m {
                Some(m) => m.voice_change_db.map(|v| format!("{v:.2}")).unwrap_or("–".into()),
                None => format!("{:.2} (kit)", db(sp_energy(y) / sp_energy(plain))),
            },
            match m {
                Some(m) if m.hum_removed_hz.is_empty() => "–".into(),
                Some(m) => m.hum_removed_hz.iter().map(|h| format!("{h:.0}")).collect::<Vec<_>>().join(", ") + " Hz",
                None => "the same (kit)".into(),
            }
        )
        .unwrap();
    }
    if hum_found.mains_hz.is_some() {
        // The finding of 7b.11's generated half: a voice held on a mains harmonic loses some of that band.
        let hums: Vec<&(String, Vec<f32>, Option<Master>)> = mastered.iter().filter(|(n, ..)| n.starts_with("hum-")).collect();
        if !hums.is_empty() {
            writeln!(r, "\nThe low speech bands with each hum removal, against as recorded (where the notches can touch the voice):\n").unwrap();
            writeln!(r, "| Third octave | {} |", hums.iter().map(|(n, ..)| n.as_str()).collect::<Vec<_>>().join(" | ")).unwrap();
            writeln!(r, "|---|{}", "---|".repeat(hums.len())).unwrap();
            let hb: Vec<Vec<f64>> = hums.iter().map(|(_, y, _)| bands(y, rate, &sp)).collect();
            for (k, f) in centres().iter().enumerate().take(6) {
                writeln!(r, "| {f:.0} Hz | {} |", hb.iter().map(|b| format!("{:+.2} dB", db(b[k] / plain_bands[k]))).collect::<Vec<_>>().join(" | ")).unwrap();
            }
            if let Some(&low) = removed.iter().min_by(|a, b| a.total_cmp(b)) {
                let ends = word_ends(plain, rate, room_db);
                writeln!(r, "\nThe ring after words: the band around {low:.0} Hz after {} word ends (100 ms of speech, then 400 ms of pause), average dB:\n", ends.len()).unwrap();
                writeln!(r, "| Master | 0-50 ms | 50-100 ms | 100-300 ms | 300-400 ms |").unwrap();
                writeln!(r, "|---|---|---|---|---|").unwrap();
                for (n, y, _) in std::iter::once(&mastered[0]).chain(hums.iter().copied()) {
                    let v = ring(y, rate, low, &ends);
                    writeln!(r, "| {n} | {:.1} | {:.1} | {:.1} | {:.1} |", v[0], v[1], v[2], v[3]).unwrap();
                }
            }
        }
    }
    // Three stretches, spread through the chapter, at one listening level (the as-recorded master's speech at -20 dB
    // RMS, or lower if a peak would pass -1 dB).
    let n = (STRETCH * rate as f64) as usize;
    let total = plain.len();
    let starts: Vec<usize> = (0..STRETCHES).map(|k| ((k + 1) * total / (STRETCHES + 1)).saturating_sub(n / 2).min(total.saturating_sub(n))).collect();
    let sp_level = db(sp.iter().map(|&(a, b)| energy(&plain[a..b])).sum::<f64>() / sp.iter().map(|&(a, b)| b - a).sum::<usize>().max(1) as f64);
    let peak = mastered.iter().flat_map(|(_, y, _)| starts.iter().flat_map(move |&s| y[s..(s + n).min(y.len())].iter())).fold(0f32, |m, v| m.max(v.abs())) as f64;
    let gain_db = (-20.0 - sp_level).min(-1.0 - 20.0 * peak.max(1e-9).log10());
    let g = 10f32.powf(gain_db as f32 / 20.0);
    writeln!(r, "\nListening stretches ({STRETCH} s each, all at the same gain, {gain_db:+.1} dB, so they can be compared directly):\n").unwrap();
    for (k, &s0) in starts.iter().enumerate() {
        let names: Vec<String> = mastered
            .iter()
            .map(|(name, y, _)| {
                let f = format!("stretch-{}-at-{}-{name}.wav", k + 1, file_clock(s0 as f64 / rate as f64));
                write_clip(&out.join("mastering").join(&f), rate, &y[s0..(s0 + n).min(y.len())].iter().map(|v| v * g).collect::<Vec<_>>());
                format!("`mastering/{f}`")
            })
            .collect();
        writeln!(r, "- {} to {}: {}", clock(s0 as f64 / rate as f64), clock((s0 + n) as f64 / rate as f64), names.join(", ")).unwrap();
    }
    p.save().unwrap();
    writeln!(r, "\nMade in {:.0} s.", started.elapsed().as_secs_f64()).unwrap();
    std::fs::write(out.join("report.md"), &r).unwrap();
    println!("{r}");
}
