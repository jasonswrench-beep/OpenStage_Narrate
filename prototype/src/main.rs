//! narrate-proto: the Phase 00 risk prototypes (checklist 0.04, 0.05, 0.06, 0.08). A command-line tool, not part
//! of the program. It proves the Windows audio path, crash recovery and the MP3 round trip on real hardware before
//! the recorder is built. docs/prototypes/ says how to run each check and records what was found.

mod audio;
mod comparison;

mod roundtrip;
mod take;

use narrate_core::{fixtures, measure, mp3, wav};
use std::path::{Path, PathBuf};

const HELP: &str = "\
narrate-proto: OpenStage Narrate's Phase 00 prototypes

  devices                              List audio inputs and outputs with their formats
  record --out FILE.wav [options]      Record one channel to a crash-safe WAV
  record-take PROJECT [options]        Record a take into a book project with the program's recorder:
                                         --section ID | --room-tone, --seconds N (10), --device NAME,
                                         --channel N (from 1), --bits 16|24, --synth, --anchor-every SECONDS,
                                         --progress
      --seconds N      how long (default 10)
      --device NAME    part of an input's name, or 'default' (default)
      --channel K      which input channel to keep, from 1 (default 1)
      --bits 16|24     sample size written (default 24)
      --synth          record a generated 440 Hz tone instead of a device (no hardware needed)
      --progress       print 'written <frames>' after each write (used by the crash test)
  play FILE.wav [--device NAME]        Play a WAV, converting its rate to the output's if they differ
  recover FILE.wav OUT.wav             Make a playable copy of an interrupted recording (never changes FILE)
  resample IN.wav OUT.wav --rate R     Convert sample rate (e.g. a 48 kHz capture into a 44.1 kHz project)
  inspect FILE                         Report what a WAV or MP3 actually contains, judged by its contents
  mp3-roundtrip IN.wav OUT.mp3 [--kbps 192]
                                       Encode CBR MP3 with LAME, then scan its frames and decode it independently
  fixtures DIR [--large]               Write the generated test audio and fixtures.json
  comparison-set DIR                   Write the ACX Audio Lab comparison MP3s and a CSV log to fill in (2.05)
  versions                             Print the versions of the audio libraries in this build
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("devices") => audio::list_devices(),
        Some("record") => record(&args[1..]),
        Some("record-take") => record_take(&args[1..]),
        Some("play") => play(&args[1..]),
        Some("recover") => recover(&args[1..]),
        Some("resample") => resample_cmd(&args[1..]),
        Some("inspect") => inspect(&args[1..]),
        Some("mp3-roundtrip") => mp3_roundtrip(&args[1..]),
        Some("fixtures") => fixtures_cmd(&args[1..]),
        Some("comparison-set") => match args.get(1) {
            Some(d) => comparison::run(std::path::Path::new(d)).map(|m| println!("{m}")),
            None => Err("comparison-set needs a folder".into()),
        },
        Some("versions") => {
            println!("{}", serde_json::to_string_pretty(&versions()).unwrap());
            Ok(())
        }
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

pub fn versions() -> serde_json::Value {
    serde_json::json!({
        "narrate-core": narrate_core::version(),
        "cpal": "0.15.3",
        "lame": mp3lame_encoder::mp3lame_version().to_string(),
        "mp3lame-encoder crate": "0.2.5",
        "nanomp3": "0.2.0",
        "rubato": "0.16.2",
    })
}

/// Options after the positional arguments: `--name value` pairs and bare `--flag`s.
struct Opts {
    positional: Vec<String>,
    named: Vec<(String, Option<String>)>,
}

impl Opts {
    fn parse(args: &[String], flags: &[&str]) -> Self {
        let mut positional = Vec::new();
        let mut named = Vec::new();
        let mut i = 0;
        while i < args.len() {
            if let Some(name) = args[i].strip_prefix("--") {
                if flags.contains(&name) {
                    named.push((name.to_string(), None));
                } else {
                    named.push((name.to_string(), args.get(i + 1).cloned()));
                    i += 1;
                }
            } else {
                positional.push(args[i].clone());
            }
            i += 1;
        }
        Self { positional, named }
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.named.iter().find(|(n, _)| n == name).and_then(|(_, v)| v.as_deref())
    }
    fn flag(&self, name: &str) -> bool {
        self.named.iter().any(|(n, _)| n == name)
    }
    fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| format!("--{name} expects a number, not '{v}'")),
        }
    }
    fn pos(&self, i: usize, what: &str) -> Result<PathBuf, String> {
        self.positional.get(i).map(PathBuf::from).ok_or_else(|| format!("missing {what}"))
    }
}

fn record(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["synth", "progress"]);
    let out = PathBuf::from(o.get("out").ok_or("record needs --out FILE.wav")?);
    let bits: u16 = o.num("bits", 24)?;
    if bits != 16 && bits != 24 {
        return Err("--bits must be 16 or 24".into());
    }
    let channel: usize = o.num("channel", 1)?;
    if channel == 0 {
        return Err("--channel counts from 1".into());
    }
    let req = audio::RecordRequest {
        out,
        seconds: o.num("seconds", 10.0)?,
        device: o.get("device").unwrap_or("default").to_string(),
        channel: channel - 1,
        bits,
        synth: o.flag("synth"),
        progress: o.flag("progress"),
    };
    let summary = audio::record(&req)?;
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    Ok(())
}

fn record_take(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["synth", "progress", "room-tone"]);
    let channel: u16 = o.num("channel", 1)?;
    if channel == 0 {
        return Err("--channel counts from 1".into());
    }
    let bits: u16 = o.num("bits", 24)?;
    if bits != 16 && bits != 24 {
        return Err("--bits must be 16 or 24".into());
    }
    let req = take::Request {
        project: o.pos(0, "the project folder")?,
        section: o.get("section").map(String::from),
        room_tone: o.flag("room-tone"),
        seconds: o.num("seconds", 10.0)?,
        device: o.get("device").unwrap_or("default").to_string(),
        channel: channel - 1,
        bits,
        synth: o.flag("synth"),
        anchor_every: o.get("anchor-every").map(|v| v.parse::<f64>().map_err(|_| format!("--anchor-every expects seconds, not '{v}'"))).transpose()?,
        progress: o.flag("progress"),
    };
    println!("{}", serde_json::to_string_pretty(&take::run(&req)?).unwrap());
    Ok(())
}

fn play(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[]);
    audio::play(&o.pos(0, "the WAV file to play")?, o.get("device").unwrap_or("default"))
}

fn recover(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[]);
    let report = wav::recover(&o.pos(0, "the WAV to recover")?, &o.pos(1, "where to write the recovered copy")?).map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}

fn resample_cmd(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[]);
    let input = o.pos(0, "the input WAV")?;
    let output = o.pos(1, "the output WAV")?;
    let rate: u32 = o.get("rate").ok_or("resample needs --rate")?.parse().map_err(|_| "--rate expects a number")?;
    let w = wav::read(&input).map_err(|e| e.to_string())?;
    let started = std::time::Instant::now();
    let out = narrate_core::resample::resample(&w.samples, w.format.channels as usize, w.format.sample_rate, rate)?;
    let f = wav::WavFormat { sample_rate: rate, ..w.format };
    let f = if f.kind == wav::SampleKind::Float { f } else { wav::WavFormat::pcm(rate, f.channels, 24) };
    wav::write_all(&output, f, &out).map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "from_rate": w.format.sample_rate, "to_rate": rate,
            "input_seconds": w.duration_seconds(),
            "output_seconds": out.len() as f64 / f.channels as f64 / rate as f64,
            "input_rms_db": measure::rms_db(&w.samples), "output_rms_db": measure::rms_db(&out),
            "input_peak_db": measure::sample_peak_db(&w.samples), "output_peak_db": measure::sample_peak_db(&out),
            "elapsed_seconds": started.elapsed().as_secs_f64(),
        }))
        .unwrap()
    );
    Ok(())
}

pub fn inspect_value(path: &Path) -> Result<serde_json::Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if bytes.starts_with(b"RIFF") {
        let w = wav::read(path).map_err(|e| e.to_string())?;
        return Ok(serde_json::json!({
            "file": path.display().to_string(), "contents": "WAV", "extension": ext,
            "extension_matches": ext == "wav",
            "format": w.format, "frames": w.frames(), "duration_seconds": w.duration_seconds(),
            "file_bytes": bytes.len(), "issues": w.issues,
            "rms_db": measure::rms_db(&w.samples), "sample_peak_db": measure::sample_peak_db(&w.samples),
        }));
    }
    let scan = mp3::scan(&bytes);
    if scan.frames == 0 {
        return Err(format!("{} is neither a WAV nor an MP3 by its contents", path.display()));
    }
    let decoded = mp3::decode(path)?;
    Ok(serde_json::json!({
        "file": path.display().to_string(), "contents": "MP3", "extension": ext,
        "extension_matches": ext == "mp3", "file_bytes": bytes.len(),
        "frames": scan,
        "decoded": {
            "sample_rate": decoded.sample_rate, "channels": decoded.channels, "frames": decoded.frames(),
            "duration_seconds": decoded.frames() as f64 / decoded.sample_rate.max(1) as f64,
            "rms_db": measure::rms_db(&decoded.samples), "sample_peak_db": measure::sample_peak_db(&decoded.samples),
        },
    }))
}

fn inspect(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[]);
    println!("{}", serde_json::to_string_pretty(&inspect_value(&o.pos(0, "the file to inspect")?)?).unwrap());
    Ok(())
}

fn mp3_roundtrip(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[]);
    let report = roundtrip::run(&o.pos(0, "the WAV to encode")?, &o.pos(1, "the MP3 to write")?, o.num("kbps", 192)?)?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}

fn fixtures_cmd(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["large"]);
    let dir = o.pos(0, "the folder to write the fixtures into")?;
    let names = fixtures::generate(&dir, o.flag("large")).map_err(|e| e.to_string())?;
    println!("Wrote {} fixtures and fixtures.json to {}", names.len(), dir.display());
    Ok(())
}
