//! Waveform peaks (checklist 5.02). Each take's lowest and highest sample in every 256 frames is worked out once,
//! a stretch at a time, and kept in `edits/peaks/` (takes never change, so neither do their peaks). A chapter's
//! waveform at any zoom is then drawn from those, without reading the audio again; zoomed in closer than the peaks
//! go, it is drawn from the rendered audio itself.
//!
//! Zoomed out, a column's peaks include each segment's gain, and where two segments crossfade each side is drawn at
//! its own gain; fades are not drawn (they last milliseconds, far less than a column). Zoomed in, every sample is
//! exactly what is heard.

use crate::project::model::*;
use crate::render::Renderer;
use crate::wav::WavReader;
use std::collections::HashMap;
use std::path::Path;

/// Frames per peak.
pub const BUCKET: u64 = 256;
const MAGIC: &[u8; 8] = b"OSNPEAK1";

/// A take's peaks: for every `BUCKET` frames, the lowest and highest sample (as 16-bit, rounded outwards).
#[derive(Debug, Clone, PartialEq)]
pub struct Peaks {
    pub frames: u64,
    pub min: Vec<i16>,
    pub max: Vec<i16>,
}

fn lo(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).floor() as i16
}
fn hi(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).ceil() as i16
}

impl Peaks {
    /// The lowest and highest sample in frames `[from, to)` of the take (whole buckets, so never narrower).
    pub fn range(&self, from: u64, to: u64) -> (f32, f32) {
        let a = (from / BUCKET) as usize;
        let b = (to.div_ceil(BUCKET) as usize).min(self.min.len());
        if a >= b {
            return (0.0, 0.0);
        }
        let mn = self.min[a..b].iter().copied().min().unwrap_or(0);
        let mx = self.max[a..b].iter().copied().max().unwrap_or(0);
        (mn as f32 / 32767.0, mx as f32 / 32767.0)
    }

    fn compute(path: &Path) -> Result<Peaks, String> {
        let mut r = WavReader::open(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        let channels = r.format.channels as usize;
        let frames = r.frames();
        let mut p = Peaks { frames, min: Vec::with_capacity(frames.div_ceil(BUCKET) as usize), max: Vec::with_capacity(frames.div_ceil(BUCKET) as usize) };
        let mut buf = Vec::new();
        loop {
            buf.clear();
            // A stretch of whole buckets at a time.
            if r.read_frames((BUCKET * 256) as usize, &mut buf).map_err(|e| e.to_string())? == 0 {
                break;
            }
            for chunk in buf.chunks(BUCKET as usize * channels) {
                let (mut mn, mut mx) = (f32::MAX, f32::MIN);
                for &x in chunk {
                    mn = mn.min(x);
                    mx = mx.max(x);
                }
                p.min.push(lo(mn));
                p.max.push(hi(mx));
            }
        }
        Ok(p)
    }

    fn to_bytes(&self, source_bytes: u64) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.min.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&BUCKET.to_le_bytes());
        out.extend_from_slice(&self.frames.to_le_bytes());
        out.extend_from_slice(&source_bytes.to_le_bytes());
        for (a, b) in self.min.iter().zip(&self.max) {
            out.extend_from_slice(&a.to_le_bytes());
            out.extend_from_slice(&b.to_le_bytes());
        }
        out
    }

    /// Reads a cache file made from a source of `source_bytes`; None if it is not one (another size, damaged).
    fn from_bytes(b: &[u8], source_bytes: u64) -> Option<Peaks> {
        let u = |i: usize| -> Option<u64> { Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?)) };
        if b.get(..8)? != MAGIC || u(8)? != BUCKET || u(24)? != source_bytes {
            return None;
        }
        let frames: u64 = u(16)?;
        let body = &b[32..];
        if body.len() as u64 != frames.div_ceil(BUCKET) * 4 {
            return None;
        }
        let (mut min, mut max) = (Vec::new(), Vec::new());
        for c in body.chunks_exact(4) {
            min.push(i16::from_le_bytes([c[0], c[1]]));
            max.push(i16::from_le_bytes([c[2], c[3]]));
        }
        Some(Peaks { frames, min, max })
    }
}

/// A take's peaks, from the cache or worked out now and cached.
pub fn for_take(root: &Path, t: &Take) -> Result<Peaks, String> {
    let file = t.playable_file();
    let path = root.join(file);
    let bytes = std::fs::metadata(&path).map_err(|e| format!("take {}'s file {file} cannot be read: {e}", t.id))?.len();
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(&t.id).to_string();
    let cache = root.join("edits").join("peaks").join(format!("{stem}.peaks"));
    if let Ok(b) = std::fs::read(&cache) {
        if let Some(p) = Peaks::from_bytes(&b, bytes) {
            return Ok(p);
        }
    }
    let p = Peaks::compute(&path)?;
    if let Some(dir) = cache.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The cache only saves time; failing to write it is not an error.
    let _ = crate::project::store::write_atomic(&cache, &p.to_bytes(bytes));
    Ok(p)
}

/// A chapter's waveform over `[from, to)` in `columns` columns: each column's lowest and highest sample.
pub fn timeline(root: &Path, m: &Manifest, tl: &Timeline, from: u64, to: u64, columns: usize) -> Result<Vec<(f32, f32)>, String> {
    if columns == 0 || to <= from {
        return Ok(Vec::new());
    }
    let per = (to - from) as f64 / columns as f64;
    let edge = |c: usize| from + (c as f64 * per).round() as u64;
    if per < (2 * BUCKET) as f64 {
        // Closer than the peaks go: draw what is heard.
        let mut r = Renderer::new(root, m, tl);
        let mut buf = vec![0f32; (to - from) as usize];
        r.render(from, &mut buf)?;
        return Ok((0..columns)
            .map(|c| {
                let s = &buf[(edge(c) - from) as usize..(edge(c + 1) - from).max(edge(c) - from + 1) as usize];
                s.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)))
            })
            .map(|(a, b)| if a > b { (0.0, 0.0) } else { (a, b) })
            .collect());
    }
    let starts = crate::project::timeline::starts(&tl.segments);
    let mut cache: HashMap<String, Peaks> = HashMap::new();
    let mut out = Vec::with_capacity(columns);
    let mut first = 0usize;
    for c in 0..columns {
        let (a, b) = (edge(c), edge(c + 1));
        let (mut mn, mut mx) = (f32::MAX, f32::MIN);
        let n = tl.segments.len();
        let h_out = |i: usize| if i + 1 < n { tl.segments[i + 1].crossfade / 2 } else { 0 };
        while first + 1 < n && starts[first] + tl.segments[first].len + h_out(first) <= a {
            first += 1;
        }
        for (i, (seg, &s)) in tl.segments.iter().zip(&starts).enumerate().skip(first) {
            // A segment is heard from half its crossfade before its start to half the next one's after its end.
            let (lead, tail) = (s - seg.crossfade / 2, s + seg.len + h_out(i));
            if lead >= b {
                break;
            }
            let (x0, x1) = (a.max(lead), b.min(tail));
            if x0 >= x1 {
                continue;
            }
            let (lo, hi) = match &seg.source {
                Source::Silence => (0.0, 0.0),
                Source::Take { take, start } => {
                    if !cache.contains_key(take) {
                        let t = m.take(take).ok_or_else(|| format!("there is no take {take}"))?;
                        cache.insert(take.clone(), for_take(root, t)?);
                    }
                    let g = 10f64.powf(seg.gain_db / 20.0) as f32;
                    let (p, q) = cache[take].range(start + x0 - s, start + x1 - s);
                    (p * g, q * g)
                }
            };
            mn = mn.min(lo);
            mx = mx.max(hi);
        }
        out.push(if mn > mx { (0.0, 0.0) } else { (mn, mx) });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::timeline::{apply_edit, create, Edit};
    use crate::testdir::TestDir;
    use crate::wav::{self, WavFormat};

    fn take(id: &str, file: &str, frames: u64, rate: u32) -> Take {
        Take {
            id: id.into(),
            kind: TakeKind::Reading,
            section: Some("s-1".into()),
            revision: None,
            file: file.into(),
            started: String::new(),
            device: DeviceInfo { host: "t".into(), name: "t".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 },
            sample_rate: rate,
            bits: 24,
            frames,
            status: TakeStatus::Complete,
            anchors: vec![],
            marks: vec![],
            room_tone: None,
            checkpoint: None,
            discarded: false,
        }
    }

    fn book(t: Take) -> Manifest {
        let mut m = Manifest::new("p".into(), "Book", "now");
        m.sections.push(Section { id: "s-1".into(), role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: "01".into(), file_name_set: false, blocks: vec![] });
        m.takes.push(t);
        m
    }

    #[test]
    fn peaks_are_cached_and_never_narrower_than_the_audio() {
        let dir = TestDir::new("peaks");
        let rate = 8000;
        let samples: Vec<f32> = (0..rate * 10).map(|k| 0.8 * ((k as f32) * 0.01).sin() * ((k as f32) / (rate * 10) as f32)).collect();
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(rate, 1, 24), &samples).unwrap();
        let t = take("t-1", "t-1.wav", samples.len() as u64, rate);
        let p = for_take(&dir.path(""), &t).unwrap();
        assert!(dir.path("edits/peaks/t-1.peaks").exists(), "cached");
        assert_eq!(for_take(&dir.path(""), &t).unwrap(), p, "and read back the same");
        let mut m = book(t);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 40_000, to: 80_000, gain_db: -6.0 }).unwrap();
        let tl = m.timeline("s-1").unwrap();
        let total = samples.len() as u64;
        let mut heard = vec![0f32; total as usize];
        Renderer::new(&dir.path(""), &m, tl).render(0, &mut heard).unwrap();
        for columns in [40usize, 400, 4000] {
            let cols = timeline(&dir.path(""), &m, tl, 0, total, columns).unwrap();
            assert_eq!(cols.len(), columns);
            let per = total as f64 / columns as f64;
            for (c, &(lo, hi)) in cols.iter().enumerate() {
                let (a, b) = ((c as f64 * per).round() as usize, (((c + 1) as f64) * per).round() as usize);
                let (mn, mx) = heard[a..b].iter().fold((f32::MAX, f32::MIN), |(x, y), &v| (x.min(v), y.max(v)));
                assert!(lo <= mn + 1e-4 && hi >= mx - 1e-4, "column {c} of {columns}: {lo}..{hi} vs {mn}..{mx}");
            }
        }
        // Zoomed out, the part 6 dB down is drawn half as tall: 0.8 × 0.6 (the ramp) × 0.501.
        let cols = timeline(&dir.path(""), &m, tl, 0, total, 10).unwrap();
        assert!((cols[5].1 - 0.2405).abs() < 0.01, "{:?}", cols[5]);
        // A damaged cache is worked out again.
        std::fs::write(dir.path("edits/peaks/t-1.peaks"), b"OSNPEAK1junk").unwrap();
        assert_eq!(for_take(&dir.path(""), m.take("t-1").unwrap()).unwrap(), p);
    }

    /// An hour-long chapter: how long the first pass, a whole-chapter view and a close view take. Run on its own in
    /// release: `cargo test --release -p narrate-core long_chapter -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn long_chapter_stays_responsive() {
        let dir = TestDir::new("peaks-long");
        let rate = 44_100u32;
        let frames = rate as u64 * 3600;
        {
            let mut w = wav::SafeWavWriter::create(&dir.path("t-1.wav"), WavFormat::pcm(rate, 1, 24)).unwrap();
            let block: Vec<f32> = (0..rate).map(|k| 0.5 * ((k as f32) * 0.05).sin()).collect();
            for _ in 0..3600 {
                w.write(&block).unwrap();
            }
            w.finish().unwrap();
        }
        let mut m = book(take("t-1", "t-1.wav", frames, rate));
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        for k in 1..200u64 {
            apply_edit(&mut m, "s-1", &Edit::Delete { from: k * rate as u64 * 15, to: k * rate as u64 * 15 + 2000 }).unwrap();
        }
        let tl = m.timeline("s-1").unwrap().clone();
        let total = crate::project::timeline::length(&tl.segments);
        let t0 = std::time::Instant::now();
        for_take(&dir.path(""), m.take("t-1").unwrap()).unwrap();
        let first = t0.elapsed();
        let t1 = std::time::Instant::now();
        timeline(&dir.path(""), &m, &tl, 0, total, 1600).unwrap();
        let whole = t1.elapsed();
        let t2 = std::time::Instant::now();
        timeline(&dir.path(""), &m, &tl, total / 2, total / 2 + 10 * rate as u64, 1600).unwrap();
        let close = t2.elapsed();
        println!("one hour, 199 edits: first pass {first:?}; whole chapter in 1600 columns {whole:?}; ten seconds in 1600 columns {close:?}");
        let _ = std::fs::remove_file(dir.path("t-1.wav"));
    }
}
