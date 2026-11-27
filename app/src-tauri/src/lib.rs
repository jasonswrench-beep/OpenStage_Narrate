// The program's Rust side. The audio work is in the engine (narrate-core, ../../core), so the same code runs here,
// in the command-line prototypes and in the tests. build.rs lists each command, so a window may call one only if a
// capability says so.

use narrate_core::{fixtures, measure, wav};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Library {
    name: &'static str,
    version: &'static str,
    licence: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelfTest {
    expected_rms_db: f64,
    measured_rms_db: f64,
    expected_peak_db: f64,
    measured_peak_db: f64,
    passed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineCheck {
    engine_version: &'static str,
    libraries: Vec<Library>,
    self_test: SelfTest,
}

/// Proves the engine is linked and measures correctly: renders the -20 dB RMS reference tone, writes it as a 24-bit
/// WAV in the system's temporary folder, reads it back, measures it and removes the file.
fn self_test() -> Result<SelfTest, String> {
    let fixture = fixtures::catalogue().into_iter().next().ok_or("no reference fixture")?;
    let expected = fixture.expected();
    let path = std::env::temp_dir().join(format!("openstage-narrate-selftest-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    fixture.write(&path).map_err(|e| format!("could not write a test file: {e}"))?;
    let read = wav::read(&path).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&path);
    let w = read?;
    let rms = measure::rms_db(&w.samples);
    let peak = measure::sample_peak_db(&w.samples);
    Ok(SelfTest {
        expected_rms_db: expected.rms_db,
        measured_rms_db: rms,
        expected_peak_db: expected.sample_peak_db,
        measured_peak_db: peak,
        passed: (rms - expected.rms_db).abs() < 0.01 && (peak - expected.sample_peak_db).abs() < 0.01 && w.frames() == expected.frames,
    })
}

#[tauri::command]
fn engine_check() -> Result<EngineCheck, String> {
    Ok(EngineCheck {
        engine_version: narrate_core::version(),
        libraries: vec![
            Library { name: "Symphonia", version: "0.5.5", licence: "MPL-2.0" },
            Library { name: "Tauri", version: "2.12.6", licence: "Apache-2.0 or MIT" },
        ],
        self_test: self_test()?,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![engine_check])
        .run(tauri::generate_context!())
        .expect("OpenStage Narrate could not start");
}

#[cfg(test)]
mod tests {
    #[test]
    fn self_test_passes() {
        let t = super::self_test().unwrap();
        assert!(t.passed, "measured {} / {}", t.measured_rms_db, t.measured_peak_db);
    }
}
