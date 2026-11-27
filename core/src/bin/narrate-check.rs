//! narrate-check: checks audiobook files against a destination profile from the command line. The same engine the
//! program uses; no window. Exit code 0 when nothing failed, 1 when a check failed, 2 when it could not run.

use narrate_core::check::{self, CheckOptions, FileOverride, Manifest};
use narrate_core::profile::Profile;
use narrate_core::report::{self, Purpose, Verdict};
use std::collections::HashMap;
use std::path::PathBuf;

const HELP: &str = "\
narrate-check: check audiobook files against ACX's requirements

  narrate-check [options] FILE-OR-FOLDER...

Options:
  --json               print the report as JSON instead of text
  --out FILE           also write the JSON report to FILE (never overwrites)
  --pdf FILE           also write the report as a PDF to FILE (never overwrites)
  --master             the files are lossless masters (levels are checked, delivery format is not)
  --by-file            each file on its own terms: a WAV as a master, an MP3 as a file to upload
  --manifest FILE      a package list (JSON) giving each file's role and the listening order
  --overrides FILE     regions a person chose (JSON): { \"file name\": { \"room_tone\": {...}, \"content\": {...} } }
  --profile FILE       a profile (JSON) to use instead of the built-in ACX profile
  --show-profile       print the built-in ACX profile and stop

Folders are opened one level down; WAV and MP3 files in them are checked in name order.
";

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("narrate-check: {e}");
            std::process::exit(2);
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &str, what: &str) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read the {what} {path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("the {what} {path} is not valid: {e}"))
}

fn run() -> Result<i32, String> {
    let mut args = std::env::args().skip(1);
    let mut inputs = Vec::new();
    let mut json = false;
    let mut out: Option<String> = None;
    let mut pdf: Option<String> = None;
    let mut opts = CheckOptions::default();
    let mut profile = Profile::acx();
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(0);
            }
            "--json" => json = true,
            "--master" => opts.purpose = Purpose::Master,
            "--by-file" => opts.purpose = Purpose::ByFile,
            "--out" => out = Some(value("--out")?),
            "--pdf" => pdf = Some(value("--pdf")?),
            "--manifest" => opts.manifest = Some(read_json::<Manifest>(&value("--manifest")?, "package list")?),
            "--overrides" => opts.overrides = read_json::<HashMap<String, FileOverride>>(&value("--overrides")?, "overrides file")?,
            "--profile" => {
                let p = value("--profile")?;
                let text = std::fs::read_to_string(&p).map_err(|e| format!("could not read the profile {p}: {e}"))?;
                profile = Profile::from_json(&text)?;
            }
            "--show-profile" => {
                println!("{}", serde_json::to_string_pretty(&profile).unwrap());
                return Ok(0);
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s} (try --help)")),
            s => inputs.push(PathBuf::from(s)),
        }
    }
    if inputs.is_empty() {
        print!("{HELP}");
        return Ok(2);
    }
    let missing: Vec<String> = inputs.iter().filter(|p| !p.exists()).map(|p| p.display().to_string()).collect();
    if !missing.is_empty() {
        return Err(format!("not found: {}", missing.join(", ")));
    }
    let paths = check::collect_paths(&inputs);
    if paths.is_empty() {
        return Err("no WAV or MP3 files were found in what was given".into());
    }
    let mut r = check::check(&paths, &profile, &opts);
    r.checked_at = Some(narrate_core::report::utc_now());
    let text = serde_json::to_string_pretty(&r).unwrap();
    if let Some(o) = out {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&o).map_err(|e| format!("could not create {o}: {e}"))?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    if let Some(o) = pdf {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&o).map_err(|e| format!("could not create {o}: {e}"))?;
        f.write_all(&narrate_core::pdf::report_pdf(&r)).map_err(|e| e.to_string())?;
    }
    if json {
        println!("{text}");
    } else {
        print!("{}", report::to_text(&r));
    }
    Ok(if r.summary.verdict == Verdict::Fail { 1 } else { 0 })
}
