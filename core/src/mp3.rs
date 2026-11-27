//! MP3: reading the frames actually in a file (not what its name or tags claim), and decoding it.
//!
//! Phase 00 scope: enough to check an encoded file in the round-trip prototype (0.06). Checklist items 1.01 and 1.02
//! harden this into the checker's intake (more tag kinds, the padded-CBR and VBR test files, the "inconclusive" rules).

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum MpegVersion {
    Mpeg1,
    Mpeg2,
    Mpeg25,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum ChannelMode {
    Stereo,
    JointStereo,
    DualChannel,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameHeader {
    version: MpegVersion,
    bitrate_kbps: u32,
    sample_rate: u32,
    padding: bool,
    mode: ChannelMode,
}

impl FrameHeader {
    fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            return None;
        }
        let version = match (b[1] >> 3) & 3 {
            0 => MpegVersion::Mpeg25,
            2 => MpegVersion::Mpeg2,
            3 => MpegVersion::Mpeg1,
            _ => return None,
        };
        // Layer III only: an audiobook MP3 is Layer III, and Layers I and II size their frames differently.
        if (b[1] >> 1) & 3 != 1 {
            return None;
        }
        let bi = (b[2] >> 4) as usize;
        let si = ((b[2] >> 2) & 3) as usize;
        if bi == 0 || bi == 15 || si == 3 {
            return None; // free-format and reserved values
        }
        const V1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
        const V2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
        let (bitrate_kbps, sample_rate) = match version {
            MpegVersion::Mpeg1 => (V1[bi], [44100, 48000, 32000][si]),
            MpegVersion::Mpeg2 => (V2[bi], [22050, 24000, 16000][si]),
            MpegVersion::Mpeg25 => (V2[bi], [11025, 12000, 8000][si]),
        };
        let mode = match b[3] >> 6 {
            0 => ChannelMode::Stereo,
            1 => ChannelMode::JointStereo,
            2 => ChannelMode::DualChannel,
            _ => ChannelMode::Mono,
        };
        Some(Self { version, bitrate_kbps, sample_rate, padding: (b[2] >> 1) & 1 == 1, mode })
    }

    fn len(&self) -> usize {
        let k = if self.version == MpegVersion::Mpeg1 { 144_000 } else { 72_000 };
        (k * self.bitrate_kbps / self.sample_rate) as usize + self.padding as usize
    }

    fn samples(&self) -> u32 {
        if self.version == MpegVersion::Mpeg1 { 1152 } else { 576 }
    }

    /// Where a Xing or Info tag would sit in this frame: after the header and the side information.
    fn xing_offset(&self) -> usize {
        let mono = self.mode == ChannelMode::Mono;
        4 + match (self.version == MpegVersion::Mpeg1, mono) {
            (true, true) => 17,
            (true, false) => 32,
            (false, true) => 9,
            (false, false) => 17,
        }
    }

    fn same_stream(&self, o: &Self) -> bool {
        self.version == o.version && self.sample_rate == o.sample_rate
    }
}

/// A tag in the first frame describing the stream (it is not audio).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum StreamTag {
    /// "Xing": written by encoders for VBR streams.
    Xing,
    /// "Info": the same structure, written by LAME for CBR streams.
    Info,
    /// "VBRI": Fraunhofer's VBR tag.
    Vbri,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum BitrateMode {
    /// Every audio frame has this bitrate.
    Cbr { kbps: u32 },
    /// Audio frames have different bitrates; the lowest and highest are given.
    Vbr { min_kbps: u32, max_kbps: u32 },
    /// Too little evidence to say.
    Inconclusive { reason: String },
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Mp3Scan {
    pub id3v2_bytes: usize,
    pub id3v1: bool,
    pub tag: Option<StreamTag>,
    /// Audio frames (the tag frame is not counted).
    pub frames: u64,
    pub version: Option<MpegVersion>,
    pub sample_rates: Vec<u32>,
    pub channel_modes: Vec<ChannelMode>,
    pub bitrate_mode: BitrateMode,
    /// Duration from the frames, including the encoder's own delay and padding.
    pub duration_seconds: f64,
    /// Bytes between frames that were not part of any frame (damage, or tags this scanner does not know).
    pub unsynced_bytes: u64,
    /// The last frame runs past the end of the file.
    pub truncated_last_frame: bool,
}

/// Reads every frame of an MP3 held in memory.
pub fn scan(data: &[u8]) -> Mp3Scan {
    let mut start = 0usize;
    let mut id3v2_bytes = 0usize;
    if data.len() >= 10 && &data[0..3] == b"ID3" {
        let size = data[6..10].iter().fold(0usize, |a, &b| (a << 7) | (b & 0x7F) as usize);
        let footer = if data[5] & 0x10 != 0 { 10 } else { 0 };
        id3v2_bytes = (10 + size + footer).min(data.len());
        start = id3v2_bytes;
    }
    let id3v1 = data.len() >= start + 128 && &data[data.len() - 128..data.len() - 125] == b"TAG";
    let end = if id3v1 { data.len() - 128 } else { data.len() };

    let mut pos = start;
    let mut first: Option<FrameHeader> = None;
    let mut tag = None;
    let mut frames = 0u64;
    let mut samples = 0u64;
    let mut unsynced = 0u64;
    let mut truncated = false;
    let mut rates = Vec::new();
    let mut modes = Vec::new();
    let mut min_kbps = u32::MAX;
    let mut max_kbps = 0;

    while pos + 4 <= end {
        let Some(h) = FrameHeader::parse(&data[pos..end]) else {
            pos += 1;
            unsynced += 1;
            continue;
        };
        let len = h.len();
        if pos + len > end {
            truncated = true;
            break;
        }
        // Before the first frame is trusted, demand that the next frame follows it, so a stray 0xFF byte in damage
        // or an unknown tag is not taken for audio.
        if first.is_none() {
            let next = pos + len;
            let follows = next + 4 > end || FrameHeader::parse(&data[next..end]).is_some_and(|n| n.same_stream(&h));
            if !follows {
                pos += 1;
                unsynced += 1;
                continue;
            }
        } else if first.is_some_and(|f0| !f0.same_stream(&h)) {
            pos += 1;
            unsynced += 1;
            continue;
        }

        let frame = &data[pos..pos + len];
        let is_tag_frame = first.is_none() && {
            let x = h.xing_offset();
            let id = frame.get(x..x + 4);
            let vbri = frame.get(36..40);
            if id == Some(b"Xing") {
                tag = Some(StreamTag::Xing);
            } else if id == Some(b"Info") {
                tag = Some(StreamTag::Info);
            } else if vbri == Some(b"VBRI") {
                tag = Some(StreamTag::Vbri);
            }
            tag.is_some()
        };
        if first.is_none() {
            first = Some(h);
        }
        if !is_tag_frame {
            frames += 1;
            samples += h.samples() as u64;
            min_kbps = min_kbps.min(h.bitrate_kbps);
            max_kbps = max_kbps.max(h.bitrate_kbps);
            if !rates.contains(&h.sample_rate) {
                rates.push(h.sample_rate);
            }
            if !modes.contains(&h.mode) {
                modes.push(h.mode);
            }
        }
        pos += len;
    }

    let bitrate_mode = if frames == 0 {
        BitrateMode::Inconclusive { reason: "no MP3 audio frames were found".into() }
    } else if min_kbps != max_kbps {
        BitrateMode::Vbr { min_kbps, max_kbps }
    } else if frames < 3 {
        BitrateMode::Inconclusive { reason: format!("only {frames} audio frame(s)") }
    } else {
        BitrateMode::Cbr { kbps: min_kbps }
    };
    let duration_seconds = first.map_or(0.0, |h| samples as f64 / h.sample_rate as f64);
    Mp3Scan {
        id3v2_bytes,
        id3v1,
        tag,
        frames,
        version: first.map(|h| h.version),
        sample_rates: rates,
        channel_modes: modes,
        bitrate_mode,
        duration_seconds,
        unsynced_bytes: unsynced,
        truncated_last_frame: truncated,
    }
}

#[derive(Debug, Clone)]
pub struct Decoded {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved, -1.0..1.0. With gapless trimming, the encoder's delay and padding are removed when the file's
    /// LAME tag records them.
    pub samples: Vec<f32>,
    /// Packets the decoder could not decode and skipped.
    pub decode_errors: u64,
}

impl Decoded {
    pub fn frames(&self) -> u64 {
        self.samples.len() as u64 / self.channels.max(1) as u64
    }
}

/// What a streaming decode found, apart from the samples it handed over.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct DecodeStats {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    /// Packets the decoder could not decode and skipped.
    pub decode_errors: u64,
}

/// Decodes an MP3 file with Symphonia, handing each block of interleaved samples to `sink` as it is decoded, so a
/// long file is never held in memory. With `gapless`, the encoder's delay and padding recorded in a LAME tag are
/// removed, so the samples are the audio the listener hears.
pub fn decode_with(path: &Path, gapless: bool, mut sink: impl FnMut(u32, u16, &[f32])) -> Result<DecodeStats, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let file = std::fs::File::open(path).map_err(|e| format!("could not open the file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let opts = FormatOptions { enable_gapless: gapless, ..Default::default() };
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &opts, &MetadataOptions::default())
        .map_err(|e| format!("not a readable MP3: {e}"))?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("the file has no audio track")?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("no decoder for this audio: {e}"))?;

    let mut stats = DecodeStats::default();
    let mut sb: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("reading the file failed: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                stats.sample_rate = spec.rate;
                stats.channels = spec.channels.count() as u16;
                if sb.as_ref().is_none_or(|b| b.capacity() < buf.capacity() * spec.channels.count()) {
                    sb = Some(SampleBuffer::<f32>::new(buf.capacity() as u64, spec));
                }
                let b = sb.as_mut().unwrap();
                b.copy_interleaved_ref(buf);
                let samples = b.samples();
                stats.frames += (samples.len() / spec.channels.count().max(1)) as u64;
                sink(spec.rate, stats.channels, samples);
            }
            Err(Error::DecodeError(_)) => stats.decode_errors += 1,
            Err(e) => return Err(format!("decoding failed: {e}")),
        }
    }
    Ok(stats)
}

/// Decodes `seconds` of audio starting at `start` seconds, seeking rather than decoding everything before it.
/// Returns the sample rate, channel count and interleaved samples.
pub fn decode_range(path: &Path, start: f64, seconds: f64) -> Result<(u32, u16, Vec<f32>), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    use symphonia::core::units::Time;

    let file = std::fs::File::open(path).map_err(|e| format!("could not open the file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe().format(&hint, mss, &opts, &MetadataOptions::default()).map_err(|e| format!("not a readable MP3: {e}"))?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("the file has no audio track")?;
    let track_id = track.id;
    let rate = track.codec_params.sample_rate.ok_or("the MP3 does not say its sample rate")?;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
    // Frames to drop after the seek: from where it landed to where playback should start.
    let mut skip: u64 = 0;
    if start > 0.0 {
        let seeked = format
            .seek(SeekMode::Accurate, SeekTo::Time { time: Time::from(start), track_id: Some(track_id) })
            .map_err(|e| format!("could not move to {start:.2} s: {e}"))?;
        skip = seeked.required_ts.saturating_sub(seeked.actual_ts);
        decoder.reset();
    }
    let want = (seconds * rate as f64).round() as usize;
    let mut out: Vec<f32> = Vec::new();
    let mut channels = 0u16;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("reading the file failed: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                channels = spec.channels.count() as u16;
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                let ch = channels as usize;
                let mut frames = sb.samples();
                let drop = (skip as usize).min(frames.len() / ch);
                skip -= drop as u64;
                frames = &frames[drop * ch..];
                out.extend_from_slice(frames);
                if out.len() / ch >= want {
                    out.truncate(want * ch);
                    break;
                }
            }
            Err(Error::DecodeError(_)) => {}
            Err(e) => return Err(format!("decoding failed: {e}")),
        }
    }
    Ok((rate, channels.max(1), out))
}

/// Decodes a whole MP3 file into memory. For long files use `decode_with`.
pub fn decode(path: &Path, gapless: bool) -> Result<Decoded, String> {
    let mut samples = Vec::new();
    let stats = decode_with(path, gapless, |_, _, s| samples.extend_from_slice(s))?;
    Ok(Decoded { sample_rate: stats.sample_rate, channels: stats.channels, samples, decode_errors: stats.decode_errors })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Layer III frame header with a given bitrate index (MPEG-1, 44.1 kHz, mono when `mono`).
    fn frame(bitrate_index: u8, mono: bool, padding: bool) -> Vec<u8> {
        let h = FrameHeader::parse(&[0xFF, 0xFB, (bitrate_index << 4) | ((padding as u8) << 1), if mono { 0xC0 } else { 0x40 }]).unwrap();
        let mut f = vec![0u8; h.len()];
        f[0..4].copy_from_slice(&[0xFF, 0xFB, (bitrate_index << 4) | ((padding as u8) << 1), if mono { 0xC0 } else { 0x40 }]);
        f
    }

    #[test]
    fn cbr_with_padding_is_still_cbr() {
        // 192 kbps at 44.1 kHz alternates 626- and 627-byte frames: padding must not read as VBR.
        let mut d = Vec::new();
        for i in 0..100 {
            d.extend(frame(11, true, i % 3 == 0));
        }
        let s = scan(&d);
        assert_eq!(s.frames, 100);
        assert_eq!(s.bitrate_mode, BitrateMode::Cbr { kbps: 192 });
        assert_eq!(s.sample_rates, vec![44100]);
        assert_eq!(s.channel_modes, vec![ChannelMode::Mono]);
        assert_eq!(s.unsynced_bytes, 0);
        assert!((s.duration_seconds - 100.0 * 1152.0 / 44100.0).abs() < 1e-9);
    }

    #[test]
    fn mixed_bitrates_are_vbr_and_tag_frame_is_not_audio() {
        let mut tagf = frame(11, true, false);
        tagf[4 + 17..4 + 21].copy_from_slice(b"Xing");
        let mut d = tagf;
        for i in 0..20 {
            d.extend(frame(if i % 2 == 0 { 9 } else { 13 }, true, false));
        }
        let s = scan(&d);
        assert_eq!(s.tag, Some(StreamTag::Xing));
        assert_eq!(s.frames, 20);
        assert_eq!(s.bitrate_mode, BitrateMode::Vbr { min_kbps: 128, max_kbps: 256 });
    }

    #[test]
    fn id3_junk_and_truncation() {
        let mut d = b"ID3\x04\x00\x00\x00\x00\x00\x05hello".to_vec();
        d.extend_from_slice(&[0xFF, 0x00, 0x12]); // junk, including a false sync byte
        for _ in 0..5 {
            d.extend(frame(11, false, false));
        }
        let cut = frame(11, false, false);
        d.extend_from_slice(&cut[..100]);
        let s = scan(&d);
        assert_eq!(s.id3v2_bytes, 15);
        assert_eq!(s.unsynced_bytes, 3);
        assert_eq!(s.frames, 5);
        assert!(s.truncated_last_frame);
        assert_eq!(s.channel_modes, vec![ChannelMode::JointStereo]);
    }

    #[test]
    fn not_an_mp3() {
        let s = scan(b"RIFF....WAVEfmt this is a wav, not an mp3");
        assert_eq!(s.frames, 0);
        assert!(matches!(s.bitrate_mode, BitrateMode::Inconclusive { .. }));
    }
}
