//! Reading a stretch of a file to listen to (checklist 2.03): a finding's region, or a file from a point. Seeks
//! rather than reading everything before the start, so a finding near the end of a two-hour chapter plays at once.

use crate::{mp3, wav};
use std::path::Path;

/// The longest stretch played at once.
pub const MAX_SECONDS: f64 = 120.0;

#[derive(Debug, Clone)]
pub struct Clip {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved, -1.0..1.0.
    pub samples: Vec<f32>,
}

/// Reads `start..end` seconds (at most `MAX_SECONDS`), WAV or MP3 by contents.
pub fn read(path: &Path, start: f64, end: f64) -> Result<Clip, String> {
    let start = start.max(0.0);
    let seconds = (end - start).clamp(0.0, MAX_SECONDS);
    let mut head = [0u8; 12];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
        let _ = f.read(&mut head).map_err(|e| e.to_string())?;
    }
    if head.starts_with(b"RIFF") && &head[8..12] == b"WAVE" {
        let mut r = wav::WavReader::open(path).map_err(|e| e.to_string())?;
        let rate = r.format.sample_rate;
        r.skip_frames((start * rate as f64).round() as u64).map_err(|e| e.to_string())?;
        let mut samples = Vec::new();
        r.read_frames((seconds * rate as f64).round() as usize, &mut samples).map_err(|e| e.to_string())?;
        Ok(Clip { sample_rate: rate, channels: r.format.channels, samples })
    } else {
        let (sample_rate, channels, samples) = mp3::decode_range(path, start, seconds)?;
        Ok(Clip { sample_rate, channels, samples })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use crate::wav::WavFormat;

    #[test]
    fn a_wav_range_is_exact() {
        let dir = TestDir::new("clip-wav");
        let p = dir.path("c.wav");
        let s: Vec<f32> = (0..44100 * 3).map(|i| (i % 1000) as f32 / 1000.0).collect();
        crate::wav::write_all(&p, WavFormat { sample_rate: 44100, channels: 1, bits_per_sample: 32, kind: crate::wav::SampleKind::Float }, &s).unwrap();
        let c = read(&p, 1.0, 1.5).unwrap();
        assert_eq!(c.samples.len(), 22050);
        assert_eq!(c.samples[0], s[44100]);
        assert_eq!(read(&p, 2.9, 10.0).unwrap().samples.len(), 4410, "a range past the end stops at the end");
    }
}
