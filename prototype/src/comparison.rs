//! The ACX Audio Lab comparison set (checklist 2.05): MP3s built to sit on either side of each limit Audio Lab
//! checks, measured by our engine, with a CSV log that has empty columns for Audio Lab's readings. Upload the MP3s to
//! Audio Lab, fill in its values, and every difference is visible beside ours.

use narrate_core::check::{self, CheckOptions};
use narrate_core::fixtures::{Fixture, Segment};
use narrate_core::profile::Profile;
use narrate_core::wav::{SampleKind, WavFormat};
use std::path::Path;

struct Case {
    name: &'static str,
    why: &'static str,
    rate: u32,
    channels: u16,
    kbps: u32,
    head: f64,
    reading_db: f64,
    tail: f64,
    room_db: f64,
    peak_db: Option<f64>,
}

const CASES: &[Case] = &[
    Case { name: "01 reference", why: "Comfortably inside every limit", rate: 44100, channels: 1, kbps: 192, head: 1.5, reading_db: -18.5, tail: 2.5, room_db: -70.0, peak_db: None },
    Case { name: "02 rms just loud", why: "Aimed at about -17.6 dB RMS after encoding: just above the -18 dB limit", rate: 44100, channels: 1, kbps: 192, head: 1.5, reading_db: -15.9, tail: 2.5, room_db: -70.0, peak_db: None },
    Case { name: "03 rms just quiet", why: "Aimed at about -23.3 dB RMS after encoding: just below the -23 dB limit", rate: 44100, channels: 1, kbps: 192, head: 1.5, reading_db: -21.6, tail: 2.5, room_db: -70.0, peak_db: None },
    Case { name: "04 peak just high", why: "A half-second burst aimed at about -2.8 dBFS peak after encoding", rate: 44100, channels: 1, kbps: 192, head: 1.5, reading_db: -21.0, tail: 2.5, room_db: -70.0, peak_db: Some(-2.5) },
    Case { name: "05 peak just under", why: "A half-second burst aimed at about -3.5 dBFS peak after encoding", rate: 44100, channels: 1, kbps: 192, head: 1.5, reading_db: -21.0, tail: 2.5, room_db: -70.0, peak_db: Some(-3.2) },
    Case { name: "06 spacing short", why: "0.5 s of room tone at each end (under the recommended 1 s)", rate: 44100, channels: 1, kbps: 192, head: 0.5, reading_db: -18.5, tail: 0.5, room_db: -70.0, peak_db: None },
    Case { name: "07 spacing long", why: "6 s of room tone at each end (over the 5 s limit)", rate: 44100, channels: 1, kbps: 192, head: 6.0, reading_db: -18.0, tail: 6.0, room_db: -70.0, peak_db: None },
    Case { name: "08 noise just loud", why: "Room tone at -58 dB RMS (Audio Lab does not check the noise floor)", rate: 44100, channels: 1, kbps: 192, head: 2.0, reading_db: -18.5, tail: 2.5, room_db: -58.0, peak_db: None },
    Case { name: "09 low bitrate", why: "128 kbps CBR", rate: 44100, channels: 1, kbps: 128, head: 1.5, reading_db: -18.5, tail: 2.5, room_db: -70.0, peak_db: None },
    Case { name: "10 48k", why: "48 kHz MP3", rate: 48000, channels: 1, kbps: 192, head: 1.5, reading_db: -18.5, tail: 2.5, room_db: -70.0, peak_db: None },
    Case { name: "11 stereo", why: "Stereo among mono files (mixed channels)", rate: 44100, channels: 2, kbps: 192, head: 1.5, reading_db: -18.5, tail: 2.5, room_db: -70.0, peak_db: None },
];

fn render(c: &Case) -> Vec<f32> {
    let mut segments = vec![
        Segment::Noise { seconds: c.head, rms_db: c.room_db, seed: 31 },
        Segment::Sine { seconds: 5.0, hz: 440.0, rms_db: c.reading_db },
    ];
    // A burst of tone, not a single sample: MP3 smears a lone spike, but keeps a tone's level (less about 0.27 dB).
    if let Some(p) = c.peak_db {
        segments.push(Segment::Sine { seconds: 0.5, hz: 1000.0, rms_db: p - 3.0103 });
    }
    segments.push(Segment::Sine { seconds: 5.0, hz: 330.0, rms_db: c.reading_db });
    segments.push(Segment::Noise { seconds: c.tail, rms_db: c.room_db, seed: 32 });
    Fixture { name: "comparison", purpose: "", format: WavFormat { sample_rate: c.rate, channels: c.channels, bits_per_sample: 32, kind: SampleKind::Float }, segments, large: false }.render()
}

fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n']) { format!("\"{}\"", field.replace('"', "\"\"")) } else { field.to_string() }
}

pub fn run(dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    for c in CASES {
        let p = dir.join(format!("{}.mp3", c.name));
        if p.exists() {
            return Err(format!("{} already exists; use an empty folder", p.display()));
        }
        let bytes = crate::roundtrip::encode(&render(c), c.channels, c.rate, c.kbps)?;
        std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        paths.push(p);
    }
    let r = check::check(&paths, &Profile::acx(), &CheckOptions::default());
    let mut out = String::from(
        "file,what it tests,our RMS dB,Audio Lab RMS,our peak dBFS,Audio Lab peak,our head s,our tail s,Audio Lab spacing,our noise floor dB,our bitrate,Audio Lab bitrate,our sample rate,Audio Lab sample rate,our failed checks,Audio Lab errors,notes\n",
    );
    for (c, f) in CASES.iter().zip(&r.files) {
        let num = |v: Option<f64>| v.map(|x| format!("{x:.3}")).unwrap_or_default();
        let find = |id: &str| f.findings.iter().find(|x| x.rule_id == id).and_then(|x| x.measured.clone()).unwrap_or_default();
        let failed: Vec<&str> = f.findings.iter().filter(|x| x.status == narrate_core::report::Status::Fail).map(|x| x.rule_id.trim_start_matches("acx.file.")).collect();
        let row = [
            f.file.clone(),
            c.why.to_string(),
            num(f.rms_db),
            String::new(),
            num(f.sample_peak_db),
            String::new(),
            num(f.head_seconds),
            num(f.tail_seconds),
            String::new(),
            num(f.noise_floor_db),
            find("acx.file.bitrate"),
            String::new(),
            f.sample_rate.map(|s| s.to_string()).unwrap_or_default(),
            String::new(),
            failed.join(" "),
            String::new(),
            String::new(),
        ];
        out.push_str(&row.iter().map(|x| csv(x)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    let log = dir.join("audio-lab-comparison.csv");
    std::fs::write(&log, &out).map_err(|e| e.to_string())?;
    Ok(format!("Wrote {} MP3s and {} (book check: {})", paths.len(), log.display(), r.summary.verdict.words()))
}
