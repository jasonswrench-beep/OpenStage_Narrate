//! The MP3 golden fixtures (checklist 1.02 and 1.10): real MP3s made with LAME, checked by the engine exactly as a
//! person's files would be. They live here because the engine does not carry an encoder.
//!
//! - a compliant 192 kbps CBR file (its frames alternate padding: that must not read as VBR)
//! - a 128 kbps CBR file (under the minimum)
//! - a VBR file (with its Xing tag)
//! - a 48 kHz MP3 (wrong rate)
//! - a stereo file beside mono ones (mixed channels)
//! - a file whose last frame is cut off

use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushGap, Mode, MonoPcm, Quality, VbrMode};
use narrate_core::check::{self, CheckOptions};
use narrate_core::fixtures::{Fixture, Segment};
use narrate_core::mp3::{self, BitrateMode, StreamTag};
use narrate_core::profile::Profile;
use narrate_core::report::{Report, Status, Verdict};
use narrate_core::wav::{SampleKind, WavFormat};
use std::path::{Path, PathBuf};

enum Rate {
    Cbr(Bitrate),
    Vbr,
}

fn chapter(rate: u32, channels: u16) -> Vec<f32> {
    let f = Fixture {
        name: "mp3",
        purpose: "",
        format: WavFormat { sample_rate: rate, channels, bits_per_sample: 32, kind: SampleKind::Float },
        segments: vec![
            Segment::Noise { seconds: 1.5, rms_db: -70.0, seed: 9 },
            Segment::Sine { seconds: 6.0, hz: 440.0, rms_db: -19.0 },
            Segment::Noise { seconds: 2.0, rms_db: -70.0, seed: 10 },
        ],
        large: false,
    };
    f.render()
}

fn encode(path: &Path, samples: &[f32], rate: u32, channels: u16, how: Rate) {
    let mut b = Builder::new().unwrap();
    b.set_num_channels(channels as u8).unwrap();
    b.set_sample_rate(rate).unwrap();
    b.set_output_sample_rate(std::num::NonZeroU32::new(rate)).unwrap();
    b.set_mode(if channels == 1 { Mode::Mono } else { Mode::JointStereo }).unwrap();
    b.set_quality(Quality::NearBest).unwrap();
    b.set_to_write_vbr_tag(true).unwrap();
    match how {
        Rate::Cbr(k) => {
            b.set_vbr_mode(VbrMode::Off).unwrap();
            b.set_brate(k).unwrap();
        }
        Rate::Vbr => {
            b.set_vbr_mode(VbrMode::Mtrh).unwrap();
            b.set_vbr_quality(Quality::NearBest).unwrap();
        }
    }
    let mut enc = b.build().unwrap();
    let frames = samples.len() / channels as usize;
    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(frames));
    if channels == 1 {
        enc.encode_to_vec(MonoPcm(samples), &mut out).unwrap();
    } else {
        let l: Vec<f32> = samples.chunks_exact(2).map(|f| f[0]).collect();
        let r: Vec<f32> = samples.chunks_exact(2).map(|f| f[1]).collect();
        enc.encode_to_vec(DualPcm { left: &l, right: &r }, &mut out).unwrap();
    }
    out.reserve(7200);
    enc.flush_to_vec::<FlushGap>(&mut out).unwrap();
    let mut tag = Vec::with_capacity(enc.lame_tag_size().max(1));
    if enc.lame_tag_encode_to_vec(&mut tag).is_some() && tag.len() <= out.len() {
        out[..tag.len()].copy_from_slice(&tag);
    }
    std::fs::write(path, out).unwrap();
}

fn dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-scratch/golden-mp3");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn status(r: &Report, file: &str, rule: &str) -> Status {
    r.files.iter().find(|f| f.file == file).unwrap().findings.iter().find(|x| x.rule_id == rule).unwrap().status
}

#[test]
fn mp3_golden_fixtures() {
    let d = dir();
    let mono = chapter(44100, 1);
    let files = [
        ("Chapter 01 cbr192.mp3", 44100, 1, Rate::Cbr(Bitrate::Kbps192)),
        ("Chapter 02 cbr128.mp3", 44100, 1, Rate::Cbr(Bitrate::Kbps128)),
        ("Chapter 03 vbr.mp3", 44100, 1, Rate::Vbr),
        ("Chapter 04 48k.mp3", 48000, 1, Rate::Cbr(Bitrate::Kbps192)),
        ("Chapter 05 stereo.mp3", 44100, 2, Rate::Cbr(Bitrate::Kbps192)),
    ];
    let mut paths = Vec::new();
    for (name, rate, ch, how) in files {
        let p = d.join(name);
        let s = if rate == 44100 && ch == 1 { mono.clone() } else { chapter(rate, ch) };
        encode(&p, &s, rate, ch, how);
        paths.push(p);
    }
    // A copy of the compliant file with its last frame cut off.
    let cut = d.join("Chapter 06 cut.mp3");
    let bytes = std::fs::read(&paths[0]).unwrap();
    std::fs::write(&cut, &bytes[..bytes.len() - 300]).unwrap();
    paths.push(cut);

    // What the frame scanner sees, independently of the rules.
    let scan = |n: usize| mp3::scan(&std::fs::read(&paths[n]).unwrap());
    let s192 = scan(0);
    assert_eq!(s192.bitrate_mode, BitrateMode::Cbr { kbps: 192 });
    assert_eq!(s192.tag, Some(StreamTag::Info), "LAME marks CBR with an Info tag");
    assert!(matches!(scan(2).bitrate_mode, BitrateMode::Vbr { .. }), "{:?}", scan(2).bitrate_mode);
    assert_eq!(scan(2).tag, Some(StreamTag::Xing));
    // 192 kbps at 44.1 kHz needs padding on some frames (626 or 627 bytes): count both sizes to prove the case is real.
    let raw = std::fs::read(&paths[0]).unwrap();
    let (mut pos, mut sizes) = (0usize, std::collections::BTreeSet::new());
    while pos + 4 <= raw.len() && raw[pos] == 0xFF {
        let len = 144_000 * 192 / 44100 + ((raw[pos + 2] >> 1) & 1) as usize;
        sizes.insert(len);
        pos += len;
    }
    assert_eq!(sizes.into_iter().collect::<Vec<_>>(), vec![626, 627], "the compliant file mixes padded and unpadded frames");

    let r = check::check(&paths, &Profile::acx(), &CheckOptions::default());
    let ok = "Chapter 01 cbr192.mp3";
    for rule in ["acx.file.format", "acx.file.integrity", "acx.file.name", "acx.file.sample_rate", "acx.file.bitrate", "acx.file.rms", "acx.file.peak", "acx.file.noise_floor", "acx.file.head_room_tone", "acx.file.tail_room_tone", "acx.file.duration", "acx.file.size", "acx.file.digital_silence"] {
        assert_eq!(status(&r, ok, rule), Status::Pass, "{rule} on the compliant MP3: {:?}", r.files[0].findings.iter().find(|f| f.rule_id == rule));
    }
    assert_eq!(status(&r, "Chapter 02 cbr128.mp3", "acx.file.bitrate"), Status::Fail);
    assert_eq!(status(&r, "Chapter 03 vbr.mp3", "acx.file.bitrate"), Status::Fail);
    assert_eq!(status(&r, "Chapter 04 48k.mp3", "acx.file.sample_rate"), Status::Fail);
    assert_eq!(status(&r, "Chapter 04 48k.mp3", "acx.file.bitrate"), Status::Pass);
    assert_eq!(status(&r, "Chapter 06 cut.mp3", "acx.file.integrity"), Status::Fail);
    let book = |rule: &str| r.book.iter().find(|f| f.rule_id == rule).unwrap();
    assert_eq!(book("acx.book.channels").status, Status::Fail);
    assert!(book("acx.book.channels").measured.as_ref().unwrap().contains("stereo: Chapter 05 stereo.mp3"));
    assert_eq!(r.summary.verdict, Verdict::Fail);

    // Playing a finding's region seeks into the MP3: the stretch must be the same audio a full decode gives there.
    let full = mp3::decode(&paths[0], true).unwrap();
    let (rate, ch, part) = mp3::decode_range(&paths[0], 3.0, 1.0).unwrap();
    assert_eq!((rate, ch, part.len()), (44100, 1, 44100));
    let same = &full.samples[3 * 44100..4 * 44100];
    let worst = part.iter().zip(same).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-3, "the seeked stretch differs from the full decode by up to {worst}");

    // The compliant file on its own: nothing fails, but listening is still required.
    let alone = check::check(&paths[..1], &Profile::acx(), &CheckOptions::default());
    assert_eq!(alone.summary.verdict, Verdict::ReviewRequired);
    assert_eq!(alone.summary.fail, 0);
}
