//! The MP3 round trip (checklist 0.06): encode a WAV as 44.1 kHz CBR MP3 with LAME, then check the file actually
//! written with two independent readers: our own frame scanner (narrate-core) and Symphonia's decoder.

use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushGap, Mode, MonoPcm, Quality, VbrMode};
use narrate_core::{measure, mp3, wav};
use std::path::Path;

fn bitrate(kbps: u32) -> Result<Bitrate, String> {
    Ok(match kbps {
        128 => Bitrate::Kbps128,
        160 => Bitrate::Kbps160,
        192 => Bitrate::Kbps192,
        224 => Bitrate::Kbps224,
        256 => Bitrate::Kbps256,
        320 => Bitrate::Kbps320,
        _ => return Err(format!("{kbps} kbps is not offered here (use 128, 160, 192, 224, 256 or 320)")),
    })
}

/// Encodes interleaved 44.1 kHz samples as CBR MP3 bytes, with LAME's Info tag in the first frame.
pub fn encode(samples: &[f32], channels: u16, rate: u32, kbps: u32) -> Result<Vec<u8>, String> {
    let e = |x: &dyn std::fmt::Debug| format!("LAME: {x:?}");
    let mut b = Builder::new().ok_or("LAME could not start")?;
    b.set_num_channels(channels as u8).map_err(|x| e(&x))?;
    b.set_sample_rate(rate).map_err(|x| e(&x))?;
    b.set_output_sample_rate(std::num::NonZeroU32::new(rate)).map_err(|x| e(&x))?;
    b.set_brate(bitrate(kbps)?).map_err(|x| e(&x))?;
    b.set_mode(if channels == 1 { Mode::Mono } else { Mode::JointStereo }).map_err(|x| e(&x))?;
    b.set_quality(Quality::NearBest).map_err(|x| e(&x))?;
    b.set_vbr_mode(VbrMode::Off).map_err(|x| e(&x))?;
    b.set_to_write_vbr_tag(true).map_err(|x| e(&x))?;
    let mut enc = b.build().map_err(|x| e(&x))?;

    let frames = samples.len() / channels as usize;
    let mut out = Vec::new();
    out.reserve(mp3lame_encoder::max_required_buffer_size(frames));
    if channels == 1 {
        enc.encode_to_vec(MonoPcm(samples), &mut out).map_err(|x| e(&x))?;
    } else {
        let left: Vec<f32> = samples.chunks_exact(2).map(|f| f[0]).collect();
        let right: Vec<f32> = samples.chunks_exact(2).map(|f| f[1]).collect();
        enc.encode_to_vec(DualPcm { left: &left, right: &right }, &mut out).map_err(|x| e(&x))?;
    }
    out.reserve(7200);
    enc.flush_to_vec::<FlushGap>(&mut out).map_err(|x| e(&x))?;
    // LAME reserved the first frame for its Info tag (encoder delay and padding, for gapless decoding). Fill it in.
    let mut tag = Vec::with_capacity(enc.lame_tag_size().max(1));
    if enc.lame_tag_encode_to_vec(&mut tag).is_some() && tag.len() <= out.len() {
        out[..tag.len()].copy_from_slice(&tag);
    }
    Ok(out)
}

#[derive(serde::Serialize)]
pub struct RoundTrip {
    versions: serde_json::Value,
    source: String,
    source_format: wav::WavFormat,
    source_seconds: f64,
    source_rms_db: f64,
    source_peak_db: f64,
    mp3: String,
    mp3_bytes: usize,
    requested: String,
    encode_seconds: f64,
    /// What our own frame scanner found in the bytes written.
    frames: mp3::Mp3Scan,
    /// What Symphonia decoded, trimming the encoder delay and padding the LAME tag records.
    decoded_sample_rate: u32,
    decoded_channels: u16,
    decoded_seconds: f64,
    decoded_frames_minus_source_frames: i64,
    decode_errors: u64,
    decoded_rms_db: f64,
    decoded_peak_db: f64,
    rms_change_db: f64,
    peak_change_db: f64,
    /// Without gapless trimming: how many extra frames the encoder added (its delay plus padding).
    untrimmed_extra_frames: i64,
    /// Plain-language verdicts on what ACX asks of the encoding.
    checks: Vec<(String, bool)>,
}

pub fn run(input: &Path, output: &Path, kbps: u32) -> Result<RoundTrip, String> {
    let w = wav::read(input).map_err(|e| e.to_string())?;
    if w.format.sample_rate != 44100 {
        return Err(format!("{} is {} Hz; resample it to 44100 Hz first (the 'resample' command)", input.display(), w.format.sample_rate));
    }
    if !(1..=2).contains(&w.format.channels) {
        return Err("only mono or stereo can be encoded".into());
    }
    let started = std::time::Instant::now();
    let bytes = encode(&w.samples, w.format.channels, 44100, kbps)?;
    let encode_seconds = started.elapsed().as_secs_f64();
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(output).map_err(|e| format!("could not create {}: {e}", output.display()))?;
        f.write_all(&bytes).map_err(|e| e.to_string())?;
    }

    // Read back from disk, not from memory: the point is to check the file that exists.
    let on_disk = std::fs::read(output).map_err(|e| e.to_string())?;
    let frames = mp3::scan(&on_disk);
    let d = mp3::decode(output, true)?;
    let raw = mp3::decode(output, false)?;
    let src_frames = w.frames() as i64;
    let rms = measure::rms_db(&d.samples);
    let peak = measure::sample_peak_db(&d.samples);
    let src_rms = measure::rms_db(&w.samples);
    let src_peak = measure::sample_peak_db(&w.samples);
    let checks = vec![
        ("sample rate is 44.1 kHz in every frame".to_string(), frames.sample_rates == vec![44100]),
        (format!("every audio frame is {kbps} kbps (CBR)"), frames.bitrate_mode == mp3::BitrateMode::Cbr { kbps }),
        ("bitrate is at least 192 kbps".into(), matches!(frames.bitrate_mode, mp3::BitrateMode::Cbr { kbps } if kbps >= 192)),
        ("channel mode matches the source".into(), frames.channel_modes == if w.format.channels == 1 { vec![mp3::ChannelMode::Mono] } else { vec![mp3::ChannelMode::JointStereo] }),
        ("no damaged or unsynced bytes".into(), frames.unsynced_bytes == 0 && !frames.truncated_last_frame),
        ("decoder found no errors".into(), d.decode_errors == 0),
        ("decoded length equals the source (gapless)".into(), d.frames() as i64 == src_frames),
    ];
    Ok(RoundTrip {
        versions: crate::versions(),
        source: input.display().to_string(),
        source_format: w.format,
        source_seconds: w.duration_seconds(),
        source_rms_db: src_rms,
        source_peak_db: src_peak,
        mp3: output.display().to_string(),
        mp3_bytes: on_disk.len(),
        requested: format!("{kbps} kbps CBR, 44.1 kHz, {}, LAME quality 2", if w.format.channels == 1 { "mono" } else { "joint stereo" }),
        encode_seconds,
        frames,
        decoded_sample_rate: d.sample_rate,
        decoded_channels: d.channels,
        decoded_seconds: d.frames() as f64 / d.sample_rate.max(1) as f64,
        decoded_frames_minus_source_frames: d.frames() as i64 - src_frames,
        decode_errors: d.decode_errors,
        decoded_rms_db: rms,
        decoded_peak_db: peak,
        rms_change_db: rms - src_rms,
        peak_change_db: peak - src_peak,
        untrimmed_extra_frames: raw.frames() as i64 - src_frames,
        checks,
    })
}
