//! WAV: a reader that judges a file by its contents and keeps going when a file is damaged, a writer that keeps a
//! recording playable if the program stops mid-take, and recovery that makes a playable copy of an interrupted take.
//!
//! The writer is the Phase 00 answer to checklist item 0.05. It writes the header first with the sizes it knows, hands
//! each block of audio straight to the operating system (no user-space buffering), and rewrites the two size fields
//! at every checkpoint. If the process is killed, everything already handed over is on disk; the header may lag by at
//! most one checkpoint, and `recover` reads past it. See docs/prototypes/recovery.md for what was measured.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// How samples are stored in a WAV file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum SampleKind {
    /// Signed integers (8-bit is unsigned in WAV, which the reader handles).
    Int,
    /// IEEE floating point.
    Float,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct WavFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub kind: SampleKind,
}

impl WavFormat {
    pub fn pcm(sample_rate: u32, channels: u16, bits_per_sample: u16) -> Self {
        Self { sample_rate, channels, bits_per_sample, kind: SampleKind::Int }
    }
    pub fn bytes_per_sample(&self) -> usize {
        (self.bits_per_sample as usize).div_ceil(8)
    }
    pub fn block_align(&self) -> usize {
        self.bytes_per_sample() * self.channels as usize
    }
    fn check_writable(&self) -> io::Result<()> {
        let ok = match self.kind {
            SampleKind::Int => matches!(self.bits_per_sample, 16 | 24 | 32),
            SampleKind::Float => self.bits_per_sample == 32,
        };
        if !ok || self.channels == 0 || self.sample_rate == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("cannot write this WAV format: {self:?}")));
        }
        Ok(())
    }
}

/// Something about a WAV file that is not as it should be, found while reading it. Reading carries on where it can.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum WavIssue {
    /// The header's data size is larger than what the file holds: the file was cut short, or a recording stopped
    /// before its header was finished. The audio that is there was read.
    DataShorterThanHeader { header_bytes: u64, available_bytes: u64 },
    /// The header says the data is empty (or left the placeholder), but the file holds audio after it.
    HeaderSizeUnset { available_bytes: u64 },
    /// The audio ends partway through a sample frame; the partial frame was ignored.
    PartialFrame { extra_bytes: u64 },
    /// The RIFF size disagrees with the file's length. Common and harmless on its own.
    RiffSizeMismatch { header: u64, actual: u64 },
}

#[derive(Debug, Clone)]
pub struct WavFile {
    pub format: WavFormat,
    /// Byte offset of the first audio byte.
    pub data_offset: u64,
    /// Bytes of audio actually read (whole frames only).
    pub data_bytes: u64,
    /// Interleaved samples scaled to -1.0..1.0.
    pub samples: Vec<f32>,
    pub issues: Vec<WavIssue>,
}

impl WavFile {
    pub fn frames(&self) -> u64 {
        self.samples.len() as u64 / self.format.channels as u64
    }
    pub fn duration_seconds(&self) -> f64 {
        self.frames() as f64 / self.format.sample_rate as f64
    }
}

/// Errors that stop a file being read as WAV at all.
#[derive(Debug)]
pub enum WavError {
    Io(io::Error),
    NotRiffWave,
    NoFormatChunk,
    NoDataChunk,
    Unsupported(String),
}

impl std::fmt::Display for WavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WavError::Io(e) => write!(f, "could not read the file: {e}"),
            WavError::NotRiffWave => write!(f, "this is not a WAV file (it does not start with RIFF....WAVE)"),
            WavError::NoFormatChunk => write!(f, "the WAV file has no format description (fmt chunk)"),
            WavError::NoDataChunk => write!(f, "the WAV file has no audio (data chunk)"),
            WavError::Unsupported(s) => write!(f, "this kind of WAV is not supported: {s}"),
        }
    }
}
impl std::error::Error for WavError {}
impl From<io::Error> for WavError {
    fn from(e: io::Error) -> Self {
        WavError::Io(e)
    }
}

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// The header's layout, found by walking the chunks.
struct Layout {
    format: WavFormat,
    riff_size: u64,
    data_offset: u64,
    data_header_bytes: u64,
    /// File offset of the data chunk's size field, so recovery can rewrite it.
    data_size_field: u64,
}

fn u16le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_layout(file: &mut File) -> Result<Layout, WavError> {
    let mut head = [0u8; 12];
    file.seek(SeekFrom::Start(0))?;
    if file.read_exact(&mut head).is_err() || &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return Err(WavError::NotRiffWave);
    }
    let riff_size = u32le(&head[4..8]) as u64;
    let file_len = file.metadata()?.len();
    let mut pos = 12u64;
    let mut format: Option<WavFormat> = None;
    while pos + 8 <= file_len {
        let mut ch = [0u8; 8];
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut ch)?;
        let id = &ch[0..4];
        let size = u32le(&ch[4..8]) as u64;
        if id == b"fmt " {
            let mut body = vec![0u8; size.min(64) as usize];
            file.read_exact(&mut body)?;
            if body.len() < 16 {
                return Err(WavError::Unsupported("format chunk is too short".into()));
            }
            let mut tag = u16le(&body[0..2]);
            let channels = u16le(&body[2..4]);
            let sample_rate = u32le(&body[4..8]);
            let bits = u16le(&body[14..16]);
            if tag == WAVE_FORMAT_EXTENSIBLE {
                if body.len() < 40 {
                    return Err(WavError::Unsupported("extensible format chunk is too short".into()));
                }
                // The first two bytes of the sub-format GUID carry the real format tag.
                tag = u16le(&body[24..26]);
            }
            let kind = match tag {
                WAVE_FORMAT_PCM => SampleKind::Int,
                WAVE_FORMAT_IEEE_FLOAT => SampleKind::Float,
                other => return Err(WavError::Unsupported(format!("format tag {other:#06x}"))),
            };
            let ok = match kind {
                SampleKind::Int => matches!(bits, 8 | 16 | 24 | 32),
                SampleKind::Float => matches!(bits, 32 | 64),
            };
            if !ok || channels == 0 || sample_rate == 0 {
                return Err(WavError::Unsupported(format!("{bits}-bit {kind:?}, {channels} channels, {sample_rate} Hz")));
            }
            format = Some(WavFormat { sample_rate, channels, bits_per_sample: bits, kind });
        } else if id == b"data" {
            let format = format.ok_or(WavError::NoFormatChunk)?;
            return Ok(Layout { format, riff_size, data_offset: pos + 8, data_header_bytes: size, data_size_field: pos + 4 });
        }
        // Chunks are padded to an even length.
        pos += 8 + size + (size & 1);
    }
    if format.is_none() {
        Err(WavError::NoFormatChunk)
    } else {
        Err(WavError::NoDataChunk)
    }
}

/// Reads a WAV's audio a piece at a time, so a two-hour chapter never has to be held in memory. Opening it judges
/// the header against the file's real length and records any issue; reading then returns whole frames only.
pub struct WavReader {
    file: File,
    pub format: WavFormat,
    pub data_offset: u64,
    /// Bytes of audio that will be read (whole frames only).
    pub data_bytes: u64,
    pub issues: Vec<WavIssue>,
    remaining: u64,
    raw: Vec<u8>,
}

impl WavReader {
    pub fn open(path: &Path) -> Result<Self, WavError> {
        let mut file = File::open(path)?;
        let layout = read_layout(&mut file)?;
        let file_len = file.metadata()?.len();
        let available = file_len.saturating_sub(layout.data_offset);
        let mut issues = Vec::new();

        // A header written before recording started holds 0 (or the 0xFFFFFFFF placeholder some recorders use).
        let unset = layout.data_header_bytes == 0 || layout.data_header_bytes == 0xFFFF_FFFF;
        let mut bytes = if unset && available > 0 {
            issues.push(WavIssue::HeaderSizeUnset { available_bytes: available });
            available
        } else if layout.data_header_bytes > available {
            issues.push(WavIssue::DataShorterThanHeader { header_bytes: layout.data_header_bytes, available_bytes: available });
            available
        } else {
            layout.data_header_bytes
        };
        let align = layout.format.block_align() as u64;
        if bytes % align != 0 {
            issues.push(WavIssue::PartialFrame { extra_bytes: bytes % align });
            bytes -= bytes % align;
        }
        if layout.riff_size != file_len - 8 && issues.is_empty() {
            issues.push(WavIssue::RiffSizeMismatch { header: layout.riff_size, actual: file_len - 8 });
        }
        file.seek(SeekFrom::Start(layout.data_offset))?;
        Ok(Self { file, format: layout.format, data_offset: layout.data_offset, data_bytes: bytes, issues, remaining: bytes, raw: Vec::new() })
    }

    pub fn frames(&self) -> u64 {
        self.data_bytes / self.format.block_align() as u64
    }

    /// Skips forward `frames` frames without reading them (for playing from a point in a long file).
    pub fn skip_frames(&mut self, frames: u64) -> io::Result<()> {
        let bytes = (frames * self.format.block_align() as u64).min(self.remaining);
        self.file.seek(SeekFrom::Current(bytes as i64))?;
        self.remaining -= bytes;
        Ok(())
    }

    /// Goes to a frame from the start of the audio (past the end: the end), for reading a stretch of a long file.
    pub fn seek_frame(&mut self, frame: u64) -> io::Result<()> {
        let bytes = frame.saturating_mul(self.format.block_align() as u64).min(self.data_bytes);
        self.file.seek(SeekFrom::Start(self.data_offset + bytes))?;
        self.remaining = self.data_bytes - bytes;
        Ok(())
    }

    /// Appends up to `max_frames` frames of interleaved samples to `out`; returns the frames read (0 at the end).
    pub fn read_frames(&mut self, max_frames: usize, out: &mut Vec<f32>) -> io::Result<usize> {
        let align = self.format.block_align() as u64;
        let want = (max_frames as u64 * align).min(self.remaining);
        if want == 0 {
            return Ok(0);
        }
        self.raw.resize(want as usize, 0);
        self.file.read_exact(&mut self.raw)?;
        self.remaining -= want;
        out.extend(decode_samples(&self.raw, self.format));
        Ok((want / align) as usize)
    }
}

/// Reads a whole WAV file by its contents, whatever its name. A file cut short is read as far as it goes, with an
/// issue. For long files use `WavReader`.
pub fn read(path: &Path) -> Result<WavFile, WavError> {
    let mut r = WavReader::open(path)?;
    let mut samples = Vec::with_capacity((r.data_bytes / r.format.bytes_per_sample() as u64) as usize);
    while r.read_frames(1 << 16, &mut samples)? > 0 {}
    Ok(WavFile { format: r.format, data_offset: r.data_offset, data_bytes: r.data_bytes, samples, issues: r.issues })
}

fn decode_samples(raw: &[u8], f: WavFormat) -> Vec<f32> {
    let n = f.bytes_per_sample();
    raw.chunks_exact(n)
        .map(|b| match (f.kind, f.bits_per_sample) {
            (SampleKind::Int, 8) => (b[0] as f32 - 128.0) / 128.0,
            (SampleKind::Int, 16) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            (SampleKind::Int, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            (SampleKind::Int, 32) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
            (SampleKind::Float, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            (SampleKind::Float, 64) => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
            _ => unreachable!("format checked when the header was read"),
        })
        .collect()
}

/// Converts one sample to the stored form, appending its bytes. Values beyond full scale are clipped.
fn encode_sample(out: &mut Vec<u8>, x: f32, f: WavFormat) {
    let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
    // The same scale as reading (2^(bits-1)), clipped to the largest positive code, so a round trip is within half a
    // step and +1.0 stores as the top code.
    let int = |bits: u32| {
        let full = (1i64 << (bits - 1)) as f64;
        ((x as f64 * full).round() as i64).clamp(-(full as i64), full as i64 - 1)
    };
    match (f.kind, f.bits_per_sample) {
        (SampleKind::Int, 16) => out.extend_from_slice(&(int(16) as i16).to_le_bytes()),
        (SampleKind::Int, 24) => out.extend_from_slice(&(int(24) as i32).to_le_bytes()[0..3]),
        (SampleKind::Int, 32) => out.extend_from_slice(&(int(32) as i32).to_le_bytes()),
        (SampleKind::Float, 32) => out.extend_from_slice(&x.to_le_bytes()),
        _ => unreachable!("format checked when the writer was made"),
    }
}

/// The quantisation step of a stored sample, for tests that compare written and read audio.
pub fn quantisation_step(f: WavFormat) -> f32 {
    match (f.kind, f.bits_per_sample) {
        (SampleKind::Float, _) => 0.0,
        (_, bits) => 1.0 / (1u64 << (bits - 1)) as f32,
    }
}

const HEADER_BYTES: u64 = 44;

fn header(f: WavFormat, data_bytes: u32) -> [u8; HEADER_BYTES as usize] {
    let mut h = [0u8; HEADER_BYTES as usize];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(data_bytes.saturating_add(36)).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    let tag = if f.kind == SampleKind::Float { WAVE_FORMAT_IEEE_FLOAT } else { WAVE_FORMAT_PCM };
    h[20..22].copy_from_slice(&tag.to_le_bytes());
    h[22..24].copy_from_slice(&f.channels.to_le_bytes());
    h[24..28].copy_from_slice(&f.sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&(f.sample_rate * f.block_align() as u32).to_le_bytes());
    h[32..34].copy_from_slice(&(f.block_align() as u16).to_le_bytes());
    h[34..36].copy_from_slice(&f.bits_per_sample.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}

/// The largest data size a plain RIFF header can hold, rounded down to whole frames: the RIFF size counts the rest of
/// the header (36 bytes) and, after odd-length audio, a pad byte.
pub fn max_data_bytes(f: WavFormat) -> u64 {
    let limit = u32::MAX as u64 - 37;
    limit - limit % f.block_align() as u64
}

/// Writes a take so that an interrupted recording stays recoverable. Each `write` goes straight to the operating
/// system; `checkpoint` brings the header up to date; `sync` also asks the disk to store it (for power loss).
pub struct SafeWavWriter {
    file: File,
    format: WavFormat,
    data_bytes: u64,
    scratch: Vec<u8>,
    /// The pad byte after odd-length audio is written, and so counted in the RIFF size.
    padded: bool,
    /// The most audio this file may hold (`max_data_bytes`; less in tests).
    limit: u64,
}

impl SafeWavWriter {
    /// Creates a new file. Never overwrites: a take is immutable once written.
    pub fn create(path: &Path, format: WavFormat) -> io::Result<Self> {
        format.check_writable()?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(&header(format, 0))?;
        Ok(Self { file, format, data_bytes: 0, scratch: Vec::new(), padded: false, limit: max_data_bytes(format) })
    }

    pub fn format(&self) -> WavFormat {
        self.format
    }

    /// Frames written so far.
    pub fn frames(&self) -> u64 {
        self.data_bytes / self.format.block_align() as u64
    }

    /// Writes interleaved samples (-1.0..1.0). Only whole frames may be given. Audio past the most a WAV file can hold
    /// is refused with `FileTooLarge`, after filling the file with what fits.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        debug_assert_eq!(samples.len() % self.format.channels as usize, 0, "only whole frames");
        self.scratch.clear();
        for &x in samples {
            encode_sample(&mut self.scratch, x, self.format);
        }
        let room = self.limit.saturating_sub(self.data_bytes);
        let too_long = self.scratch.len() as u64 > room;
        if too_long {
            self.scratch.truncate(room as usize);
        }
        self.file.write_all(&self.scratch)?;
        self.data_bytes += self.scratch.len() as u64;
        if too_long {
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, "a WAV file cannot hold more than 4 GB of audio"));
        }
        Ok(())
    }

    /// Rewrites the two size fields so the file on disk is a complete WAV up to this point.
    pub fn checkpoint(&mut self) -> io::Result<()> {
        let data = self.data_bytes as u32;
        self.file.seek(SeekFrom::Start(4))?;
        self.file.write_all(&(data.saturating_add(36 + self.padded as u32)).to_le_bytes())?;
        self.file.seek(SeekFrom::Start(40))?;
        self.file.write_all(&data.to_le_bytes())?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }

    /// Checkpoint, then ask the disk to store the audio and header (survives power loss up to this point).
    pub fn sync(&mut self) -> io::Result<()> {
        self.checkpoint()?;
        self.file.sync_data()
    }

    /// Finishes the file: final header, pad byte if needed, stored to disk.
    pub fn finish(mut self) -> io::Result<u64> {
        // A write the disk could not take whole (a full disk) may have left part of it: cut the file back to the audio
        // that was written, so it ends where its header says.
        let end = HEADER_BYTES + self.data_bytes;
        if self.file.metadata().map(|m| m.len() != end).unwrap_or(false) {
            let _ = self.file.set_len(end);
        }
        self.file.seek(SeekFrom::End(0))?;
        if self.data_bytes % 2 == 1 {
            // The pad byte RIFF asks for, counted in the RIFF size. A full disk may have no room for it; readers do
            // without it.
            self.padded = self.file.write_all(&[0]).is_ok();
        }
        self.sync()?;
        Ok(self.frames())
    }
}

/// What recovery found and did.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RecoveryReport {
    pub format: WavFormat,
    pub header_data_bytes: u64,
    pub recovered_data_bytes: u64,
    pub recovered_frames: u64,
    pub recovered_seconds: f64,
    /// Bytes at the end that did not make a whole frame and were left out.
    pub partial_frame_bytes: u64,
    /// True if the header already described all the audio, so the copy is the same as the original.
    pub header_was_complete: bool,
}

/// Makes a playable copy of a WAV whose recording was interrupted. The original is never changed (takes are
/// immutable); the copy has the sizes the audio on disk supports. Refuses to overwrite `dest`.
pub fn recover(source: &Path, dest: &Path) -> Result<RecoveryReport, WavError> {
    let mut file = File::open(source)?;
    let layout = read_layout(&mut file)?;
    let file_len = file.metadata()?.len();
    let available = file_len.saturating_sub(layout.data_offset);
    let align = layout.format.block_align() as u64;
    let usable = (available - available % align).min(max_data_bytes(layout.format));
    let header_was_complete = layout.data_header_bytes == usable;

    let mut out = OpenOptions::new().write(true).create_new(true).open(dest)?;
    let copied = (|| -> io::Result<()> {
        // Copy the header and any chunks before the audio as they are, then the whole frames of audio.
        file.seek(SeekFrom::Start(0))?;
        io::copy(&mut (&mut file).take(layout.data_offset + usable), &mut out)?;
        if usable % 2 == 1 {
            out.write_all(&[0])?;
        }
        let new_len = out.seek(SeekFrom::End(0))?;
        out.seek(SeekFrom::Start(4))?;
        out.write_all(&((new_len - 8) as u32).to_le_bytes())?;
        out.seek(SeekFrom::Start(layout.data_size_field))?;
        out.write_all(&(usable as u32).to_le_bytes())?;
        out.sync_all()
    })();
    if let Err(e) = copied {
        // A full disk: a half copy is no use, and it holds space. The original is untouched.
        drop(out);
        let _ = std::fs::remove_file(dest);
        return Err(e.into());
    }

    let frames = usable / align;
    Ok(RecoveryReport {
        format: layout.format,
        header_data_bytes: layout.data_header_bytes,
        recovered_data_bytes: usable,
        recovered_frames: frames,
        recovered_seconds: frames as f64 / layout.format.sample_rate as f64,
        partial_frame_bytes: available % align,
        header_was_complete,
    })
}

/// Writes a whole WAV in one go (fixtures, resampled copies). Refuses to overwrite.
pub fn write_all(path: &Path, format: WavFormat, samples: &[f32]) -> io::Result<()> {
    let mut w = SafeWavWriter::create(path, format)?;
    for chunk in samples.chunks(format.channels as usize * 65536) {
        w.write(chunk)?;
    }
    w.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    #[test]
    fn odd_length_audio_is_padded_and_the_pad_counted() {
        // 24-bit mono with an odd number of frames is an odd number of bytes: RIFF pads it, and its size counts the pad.
        let dir = TestDir::new("wav-pad");
        let p = dir.path("odd.wav");
        write_all(&p, WavFormat::pcm(48000, 1, 24), &[0.25; 23773]).unwrap();
        let len = std::fs::metadata(&p).unwrap().len();
        assert_eq!(len, 44 + 23773 * 3 + 1);
        let r = read(&p).unwrap();
        assert_eq!((r.frames(), r.issues.clone()), (23773, vec![]));
    }

    #[test]
    fn a_file_at_its_limit_is_filled_and_complete() {
        // The most audio a header can describe, its pad byte counted, for every format written.
        for (rate, channels, bits) in [(48000, 1, 16), (48000, 1, 24), (192_000, 1, 24), (48000, 2, 24), (48000, 1, 32)] {
            let f = WavFormat::pcm(rate, channels, bits);
            let most = max_data_bytes(f);
            assert_eq!(most % f.block_align() as u64, 0);
            assert!(36 + most + most % 2 <= u32::MAX as u64, "{f:?}: {most}");
            assert!(36 + most + f.block_align() as u64 + 1 > u32::MAX as u64 - 1, "{f:?}: no whole frame of room is wasted");
        }
        // Reaching it (made small here): what fits is written, the rest refused, and the file is whole.
        let dir = TestDir::new("wav-limit");
        let p = dir.path("full.wav");
        let mut w = SafeWavWriter::create(&p, WavFormat::pcm(48000, 1, 24)).unwrap();
        w.limit = 1001 * 3;
        w.write(&[0.25; 900]).unwrap();
        assert_eq!(w.write(&[0.5; 900]).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(w.write(&[0.5; 1]).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(w.finish().unwrap(), 1001);
        let r = read(&p).unwrap();
        assert_eq!((r.frames(), r.issues.clone()), (1001, vec![]));
        assert_eq!((r.samples[899], r.samples[900], r.samples[1000]), (0.25, 0.5, 0.5));
    }

    fn ramp(n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i as f32) * 0.001).sin() * 0.8).collect()
    }

    #[test]
    fn round_trip_every_writable_format() {
        let dir = TestDir::new("wav-roundtrip");
        for (bits, kind) in [(16, SampleKind::Int), (24, SampleKind::Int), (32, SampleKind::Int), (32, SampleKind::Float)] {
            for channels in [1u16, 2] {
                let f = WavFormat { sample_rate: 44100, channels, bits_per_sample: bits, kind };
                let path = dir.path(&format!("{bits}-{kind:?}-{channels}.wav"));
                let s = ramp(4410 * channels as usize);
                write_all(&path, f, &s).unwrap();
                let back = read(&path).unwrap();
                assert_eq!(back.format, f);
                assert!(back.issues.is_empty(), "{:?}", back.issues);
                assert_eq!(back.samples.len(), s.len());
                // Half a step, plus f32's own rounding for 32-bit integers.
                let tol = quantisation_step(f) / 2.0 + 1e-7;
                for (a, b) in s.iter().zip(&back.samples) {
                    assert!((a - b).abs() <= tol, "{bits} {kind:?}: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn never_overwrites_a_take() {
        let dir = TestDir::new("wav-nooverwrite");
        let path = dir.path("take.wav");
        write_all(&path, WavFormat::pcm(44100, 1, 24), &[0.1; 100]).unwrap();
        assert!(SafeWavWriter::create(&path, WavFormat::pcm(44100, 1, 24)).is_err());
    }

    #[test]
    fn interrupted_writer_is_readable_and_recoverable() {
        let dir = TestDir::new("wav-interrupted");
        let path = dir.path("take.wav");
        let f = WavFormat::pcm(44100, 1, 24);
        let s = ramp(44100);
        let mut w = SafeWavWriter::create(&path, f).unwrap();
        w.write(&s[..22050]).unwrap();
        w.checkpoint().unwrap();
        w.write(&s[22050..]).unwrap();
        // Simulate a crash: the writer is dropped with the header still saying 22050 frames.
        drop(w);
        // A stray partial frame at the end, as if the last write was cut mid-sample.
        OpenOptions::new().append(true).open(&path).unwrap().write_all(&[1, 2]).unwrap();

        let read_back = read(&path).unwrap();
        assert_eq!(read_back.frames(), 22050, "a reader that trusts the header sees the checkpoint");

        let fixed = dir.path("take-recovered.wav");
        let rep = recover(&path, &fixed).unwrap();
        assert_eq!(rep.recovered_frames, 44100);
        assert_eq!(rep.partial_frame_bytes, 2);
        assert!(!rep.header_was_complete);
        let back = read(&fixed).unwrap();
        assert!(back.issues.is_empty(), "{:?}", back.issues);
        assert_eq!(back.frames(), 44100);
        // The original is untouched.
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 44 + 44100 * 3 + 2);
        assert!(recover(&path, &fixed).is_err(), "recovery never overwrites");
    }

    #[test]
    fn header_left_at_zero_is_read_past() {
        let dir = TestDir::new("wav-zero");
        let path = dir.path("take.wav");
        let mut w = SafeWavWriter::create(&path, WavFormat::pcm(48000, 1, 16)).unwrap();
        w.write(&[0.5; 480]).unwrap();
        drop(w);
        let back = read(&path).unwrap();
        assert_eq!(back.frames(), 480);
        assert_eq!(back.issues, vec![WavIssue::HeaderSizeUnset { available_bytes: 960 }]);
    }

    #[test]
    fn rejects_non_wav_and_reads_extensible() {
        let dir = TestDir::new("wav-kinds");
        let p = dir.path("fake.wav");
        std::fs::write(&p, b"ID3\x03\x00\x00\x00\x00\x00\x00not a wav").unwrap();
        assert!(matches!(read(&p), Err(WavError::NotRiffWave)));

        // WAVE_FORMAT_EXTENSIBLE, 24-bit PCM mono, one frame, with a LIST chunk before the data.
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF\0\0\0\0WAVEfmt ");
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&0xFFFEu16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44100u32.to_le_bytes());
        b.extend_from_slice(&(44100u32 * 3).to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&22u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        b.extend_from_slice(b"LIST");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"abc\0");
        b.extend_from_slice(b"data");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0x40, 0]);
        let len = b.len() as u32 - 8;
        b[4..8].copy_from_slice(&len.to_le_bytes());
        let p = dir.path("ext.wav");
        std::fs::write(&p, &b).unwrap();
        let w = read(&p).unwrap();
        assert_eq!(w.format, WavFormat::pcm(44100, 1, 24));
        assert_eq!(w.samples, vec![0.5]);
    }
}
