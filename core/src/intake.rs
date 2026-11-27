//! Opening a file for checking (checklist 1.01): what it is judged by its contents, its real format, and anything
//! wrong with it, without ever stopping on a bad file. The audio is analysed in the same pass.

use crate::analysis::{Analysis, Analyzer};
use crate::mp3::{self, Mp3Scan};
use crate::wav::{WavIssue, WavReader};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    Wav,
    Mp3,
    Unknown,
}

impl Container {
    pub fn word(self) -> &'static str {
        match self {
            Container::Wav => "WAV",
            Container::Mp3 => "MP3",
            Container::Unknown => "not audio this program reads",
        }
    }
}

/// Something wrong with a file as a file. Each says what was found.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IntakeIssue {
    /// The file is empty.
    Empty,
    /// Neither WAV nor MP3 by its contents.
    NotAudio { extension: String },
    /// The name says one thing and the contents another.
    MisleadingExtension { extension: String, contents: Container },
    /// An extension this program does not expect for audio, though the contents are readable.
    UnexpectedExtension { extension: String },
    /// Could not be read at all, with the reason.
    Unreadable { reason: String },
    /// A WAV whose header promises more audio than the file holds, or whose header was never finished.
    WavDamaged { issue: WavIssue },
    /// An MP3 whose last frame is cut off.
    Mp3Truncated,
    /// Bytes between MP3 frames that belong to no frame (damage, or a tag this program does not know).
    Mp3UnsyncedBytes { bytes: u64 },
    /// Packets the decoder could not decode.
    DecodeErrors { count: u64 },
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Intake {
    pub path: String,
    pub file_name: String,
    pub file_bytes: u64,
    /// SHA-256 of the file's bytes, to tell whether it changed and to find copies.
    pub file_sha256: String,
    pub extension: String,
    pub container: Container,
    /// For a WAV: bits per sample and whether float.
    pub wav_bits: Option<u16>,
    pub wav_float: Option<bool>,
    pub mp3: Option<Mp3Scan>,
    pub issues: Vec<IntakeIssue>,
    /// The decoded audio's measurements; absent when nothing could be decoded.
    pub analysis: Option<Analysis>,
}

impl Intake {
    pub fn readable(&self) -> bool {
        self.analysis.is_some()
    }
}

fn sniff(bytes: &[u8]) -> Container {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Container::Wav;
    }
    if bytes.starts_with(b"ID3") || mp3::scan(&bytes[..bytes.len().min(64 * 1024)]).frames > 0 {
        return Container::Mp3;
    }
    Container::Unknown
}

/// Opens, identifies and analyses one file. Never panics on a bad file: everything wrong is an issue.
pub fn inspect(path: &Path) -> Intake {
    inspect_with(path, &|| false).expect("never cancelled")
}

/// As `inspect`, but returns None if `cancelled` says so while the audio is being read.
pub fn inspect_with(path: &Path, cancelled: &dyn Fn() -> bool) -> Option<Intake> {
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mut intake = Intake {
        path: path.display().to_string(),
        file_name,
        file_bytes: 0,
        file_sha256: String::new(),
        extension: extension.clone(),
        container: Container::Unknown,
        wav_bits: None,
        wav_float: None,
        mp3: None,
        issues: Vec::new(),
        analysis: None,
    };

    // MP3s are scanned whole (their frames must all be seen); WAVs are only hashed here, in pieces.
    let head = match read_head(path) {
        Ok(h) => h,
        Err(e) => {
            intake.issues.push(IntakeIssue::Unreadable { reason: e.to_string() });
            return Some(intake);
        }
    };
    intake.file_bytes = head.1;
    if head.1 == 0 {
        intake.issues.push(IntakeIssue::Empty);
        return Some(intake);
    }
    intake.container = sniff(&head.0);

    match intake.container {
        Container::Unknown => {
            intake.issues.push(IntakeIssue::NotAudio { extension: extension.clone() });
            intake.file_sha256 = hash_file(path).unwrap_or_default();
        }
        Container::Wav => {
            intake.file_sha256 = hash_file(path).unwrap_or_default();
            if !inspect_wav(path, &mut intake, cancelled) {
                return None;
            }
        }
        Container::Mp3 => match std::fs::read(path) {
            Ok(bytes) => {
                intake.file_sha256 = format!("{:x}", Sha256::digest(&bytes));
                if !inspect_mp3(path, &bytes, &mut intake, cancelled) {
                    return None;
                }
            }
            Err(e) => intake.issues.push(IntakeIssue::Unreadable { reason: e.to_string() }),
        },
    }

    let expected = match intake.container {
        Container::Wav => Some(["wav", "wave"].as_slice()),
        Container::Mp3 => Some(["mp3"].as_slice()),
        Container::Unknown => None,
    };
    if let Some(ok) = expected {
        if !ok.contains(&extension.as_str()) {
            let known_audio = ["wav", "wave", "mp3", "flac", "m4a", "m4b", "aac", "ogg", "aif", "aiff"];
            if known_audio.contains(&extension.as_str()) {
                intake.issues.push(IntakeIssue::MisleadingExtension { extension: extension.clone(), contents: intake.container });
            } else {
                intake.issues.push(IntakeIssue::UnexpectedExtension { extension: extension.clone() });
            }
        }
    }
    Some(intake)
}

/// The first 64 KB (enough to identify the file) and the file's length.
fn read_head(path: &Path) -> std::io::Result<(Vec<u8>, u64)> {
    use std::io::Read;
    let f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let mut head = Vec::new();
    f.take(64 * 1024).read_to_end(&mut head)?;
    Ok((head, len))
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}

/// Returns false if cancelled.
fn inspect_wav(path: &Path, intake: &mut Intake, cancelled: &dyn Fn() -> bool) -> bool {
    let mut r = match WavReader::open(path) {
        Ok(r) => r,
        Err(e) => {
            intake.issues.push(IntakeIssue::Unreadable { reason: e.to_string() });
            return true;
        }
    };
    intake.wav_bits = Some(r.format.bits_per_sample);
    intake.wav_float = Some(r.format.kind == crate::wav::SampleKind::Float);
    for i in &r.issues {
        intake.issues.push(IntakeIssue::WavDamaged { issue: i.clone() });
    }
    let mut z = Analyzer::new(r.format.sample_rate, r.format.channels);
    let mut buf = Vec::new();
    loop {
        if cancelled() {
            return false;
        }
        buf.clear();
        match r.read_frames(r.format.sample_rate as usize, &mut buf) {
            Ok(0) => break,
            Ok(_) => z.push(&buf),
            Err(e) => {
                intake.issues.push(IntakeIssue::Unreadable { reason: format!("reading the audio failed partway: {e}") });
                break;
            }
        }
    }
    intake.analysis = Some(z.finish());
    true
}

/// Returns false if cancelled.
fn inspect_mp3(path: &Path, bytes: &[u8], intake: &mut Intake, cancelled: &dyn Fn() -> bool) -> bool {
    let scan = mp3::scan(bytes);
    if scan.truncated_last_frame {
        intake.issues.push(IntakeIssue::Mp3Truncated);
    }
    if scan.unsynced_bytes > 0 {
        intake.issues.push(IntakeIssue::Mp3UnsyncedBytes { bytes: scan.unsynced_bytes });
    }
    let mut z: Option<Analyzer> = None;
    let mut stopped = false;
    let result = mp3::decode_with(path, true, |rate, ch, s| {
        if stopped || cancelled() {
            stopped = true;
            return;
        }
        z.get_or_insert_with(|| Analyzer::new(rate, ch)).push(s)
    });
    if stopped {
        return false;
    }
    match result {
        Ok(stats) => {
            if stats.decode_errors > 0 {
                intake.issues.push(IntakeIssue::DecodeErrors { count: stats.decode_errors });
            }
            intake.analysis = z.map(Analyzer::finish);
            if intake.analysis.is_none() {
                intake.issues.push(IntakeIssue::Unreadable { reason: "the MP3 holds no decodable audio".into() });
            }
        }
        Err(e) => intake.issues.push(IntakeIssue::Unreadable { reason: e }),
    }
    intake.mp3 = Some(scan);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use crate::wav::{self, WavFormat};

    #[test]
    fn wav_by_contents_with_misleading_name() {
        let dir = TestDir::new("intake-misleading");
        let p = dir.path("chapter.mp3");
        wav::write_all(&p, WavFormat::pcm(44100, 1, 16), &[0.25; 44100]).unwrap();
        let i = inspect(&p);
        assert_eq!(i.container, Container::Wav);
        assert!(i.readable());
        assert_eq!(i.issues, vec![IntakeIssue::MisleadingExtension { extension: "mp3".into(), contents: Container::Wav }]);
        assert_eq!(i.analysis.unwrap().frames, 44100);
        assert_eq!(i.file_sha256.len(), 64);
    }

    #[test]
    fn bad_files_are_issues_not_crashes() {
        let dir = TestDir::new("intake-bad");
        let empty = dir.path("empty.mp3");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(inspect(&empty).issues, vec![IntakeIssue::Empty]);

        let text = dir.path("notes.mp3");
        std::fs::write(&text, "These are my notes, not audio.").unwrap();
        let i = inspect(&text);
        assert_eq!(i.container, Container::Unknown);
        assert!(!i.readable());
        assert_eq!(i.issues, vec![IntakeIssue::NotAudio { extension: "mp3".into() }]);

        let missing = inspect(&dir.path("missing.wav"));
        assert!(matches!(missing.issues[0], IntakeIssue::Unreadable { .. }));

        // A WAV cut short: still measured, with the damage reported.
        let cut = dir.path("cut.wav");
        wav::write_all(&cut, WavFormat::pcm(44100, 1, 16), &[0.1; 4410]).unwrap();
        let bytes = std::fs::read(&cut).unwrap();
        std::fs::write(&cut, &bytes[..bytes.len() - 1000]).unwrap();
        let i = inspect(&cut);
        assert!(i.readable());
        assert!(matches!(i.issues[0], IntakeIssue::WavDamaged { issue: WavIssue::DataShorterThanHeader { .. } }));
        assert_eq!(i.analysis.unwrap().frames, 4410 - 500);

        // RIFF header with garbage after it.
        let junk = dir.path("junk.wav");
        std::fs::write(&junk, b"RIFF\x10\0\0\0WAVEjunkjunkjunk").unwrap();
        let i = inspect(&junk);
        assert_eq!(i.container, Container::Wav);
        assert!(!i.readable());
        assert!(matches!(i.issues[0], IntakeIssue::Unreadable { .. }));
    }
}
