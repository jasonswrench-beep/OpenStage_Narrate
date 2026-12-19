//! Spectrograms (checklist 7b.02). Like the waveform's peaks (`peaks.rs`), each take's spectrogram is worked out
//! once, a stretch at a time, and kept in `edits/spectro/` (takes never change, so neither do their spectrograms).
//! A chapter's spectrogram at any zoom is then drawn from those without reading the audio again, and only the part
//! of a cache file the view needs is read from disk, so a long chapter stays responsive.
//!
//! A take's spectrogram has a column for every `HOP` frames: a Hann-windowed frame of about 21 ms centred on the
//! column, its power per frequency bin, then averaged into `BANDS` bands spaced on the mel scale from 0 Hz to half
//! the sample rate (so the voice's range gets most of the height). A band's level is in dB, where a full-scale sine
//! in one bin reads about 0 dB, kept to `STEP_DB` (0 means at or below `FLOOR_DB`). A second, coarser level keeps the
//! loudest of every `COARSE` columns, for views of a whole chapter.
//!
//! A chapter's column is the loudest of the take columns it covers, each moved by its segment's gain; where two
//! segments crossfade, both are included (as the waveform does). Silence is at the floor.

use crate::project::model::*;
use crate::wav::WavReader;
use realfft::RealFftPlanner;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Frames per column.
pub const HOP: u64 = 512;
/// Frequency bands per column.
pub const BANDS: usize = 96;
/// Columns per column of the coarse level.
pub const COARSE: u64 = 16;
/// The level a stored 0 stands for (or anything quieter), dB.
pub const FLOOR_DB: f64 = -127.5;
/// The size of a stored step, dB (255 steps reach 0 dB).
pub const STEP_DB: f64 = 0.5;
const MAGIC: &[u8; 8] = b"OSNSPEC1";
const HEADER: u64 = 56;

/// The frame length for a rate: a power of two near 21 ms (1024 at 44.1 and 48 kHz).
pub fn frame_len(rate: u32) -> usize {
    ((rate as f64 * 0.021) as usize).next_power_of_two().max(256)
}

fn mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}
fn hz(mel: f64) -> f64 {
    700.0 * (10f64.powf(mel / 2595.0) - 1.0)
}

/// The edges of the bands in Hz, lowest first (`BANDS + 1` of them, from 0 to half the rate).
pub fn band_edges(rate: u32) -> Vec<f64> {
    let top = mel(rate as f64 / 2.0);
    (0..=BANDS).map(|b| hz(top * b as f64 / BANDS as f64)).collect()
}

/// For each band, the bins averaged into it (at least one: the nearest, where a band is narrower than a bin).
fn band_bins(rate: u32, n: usize) -> Vec<(usize, usize)> {
    let per_bin = rate as f64 / n as f64;
    let last = n / 2;
    let e = band_edges(rate);
    (0..BANDS)
        .map(|b| {
            let a = ((e[b] / per_bin).ceil() as usize).min(last);
            let z = ((e[b + 1] / per_bin).ceil() as usize).min(last + 1);
            if z > a {
                (a, z)
            } else {
                let c = (((e[b] + e[b + 1]) / 2.0 / per_bin).round() as usize).min(last);
                (c, c + 1)
            }
        })
        .collect()
}

/// A level in dB as stored.
pub fn quantise(db: f64) -> u8 {
    if !db.is_finite() || db <= FLOOR_DB {
        return 0;
    }
    ((db - FLOOR_DB) / STEP_DB).round().clamp(0.0, 255.0) as u8
}

/// A stored level in dB (None for the floor).
pub fn level_db(v: u8) -> Option<f64> {
    (v > 0).then(|| FLOOR_DB + v as f64 * STEP_DB)
}

/// Works out a take's columns from its file.
fn compute(path: &Path) -> Result<(u32, u64, Vec<u8>), String> {
    let mut r = WavReader::open(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    let rate = r.format.sample_rate;
    let channels = r.format.channels as usize;
    let frames = r.frames();
    let n = frame_len(rate);
    let columns = frames.div_ceil(HOP);
    let window: Vec<f32> = (0..n).map(|k| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / n as f32).cos()).collect();
    let wsum: f32 = window.iter().sum();
    // Scaled so that a full-scale sine centred on a bin has power 1 there.
    let scale = (2.0 / wsum) * (2.0 / wsum);
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n);
    let mut input = fft.make_input_vec();
    let mut spec = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let bins = band_bins(rate, n);
    let mut out = Vec::with_capacity(columns as usize * BANDS);
    // The take's samples (one channel: the mean of all) from frame `base` on.
    let mut held: Vec<f32> = Vec::new();
    let mut base: i64 = 0;
    let mut ended = false;
    let mut buf = Vec::new();
    let half = n as i64 / 2;
    for k in 0..columns as i64 {
        let start = k * HOP as i64 + HOP as i64 / 2 - half;
        while !ended && base + (held.len() as i64) < start + n as i64 {
            buf.clear();
            if r.read_frames(64 * 1024, &mut buf).map_err(|e| e.to_string())? == 0 {
                ended = true;
                break;
            }
            held.extend(buf.chunks(channels).map(|c| c.iter().sum::<f32>() / channels as f32));
        }
        for (i, x) in input.iter_mut().enumerate() {
            let at = start + i as i64 - base;
            let s = if at >= 0 && (at as usize) < held.len() { held[at as usize] } else { 0.0 };
            *x = s * window[i];
        }
        fft.process_with_scratch(&mut input, &mut spec, &mut scratch).map_err(|e| e.to_string())?;
        for &(a, z) in &bins {
            let p: f32 = spec[a..z].iter().map(|c| c.norm_sqr()).sum::<f32>() / (z - a) as f32 * scale;
            out.push(quantise(10.0 * (p as f64).log10()));
        }
        // Keep only what the next column needs.
        let next = (k + 1) * HOP as i64 + HOP as i64 / 2 - half;
        let drop = (next - base).clamp(0, held.len() as i64) as usize;
        held.drain(..drop);
        base += drop as i64;
    }
    Ok((rate, frames, out))
}

/// The loudest of every `COARSE` columns.
fn coarsen(fine: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fine.len() / COARSE as usize + BANDS);
    for group in fine.chunks(BANDS * COARSE as usize) {
        let mut col = [0u8; BANDS];
        for c in group.chunks(BANDS) {
            for (m, &v) in col.iter_mut().zip(c) {
                *m = (*m).max(v);
            }
        }
        out.extend_from_slice(&col);
    }
    out
}

/// A take's spectrogram in its cache file, read a stretch at a time.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    pub sample_rate: u32,
    pub frames: u64,
    path: PathBuf,
}

impl Spectrogram {
    pub fn columns(&self) -> u64 {
        self.frames.div_ceil(HOP)
    }
    pub fn coarse_columns(&self) -> u64 {
        self.columns().div_ceil(COARSE)
    }

    /// Columns `[c0, c1)` of a level (`coarse` or not), `BANDS` bytes each, lowest band first.
    pub fn read(&self, coarse: bool, c0: u64, c1: u64) -> Result<Vec<u8>, String> {
        let total = if coarse { self.coarse_columns() } else { self.columns() };
        let (c0, c1) = (c0.min(total), c1.min(total));
        if c1 <= c0 {
            return Ok(Vec::new());
        }
        let at = HEADER + if coarse { self.columns() * BANDS as u64 } else { 0 } + c0 * BANDS as u64;
        let mut f = std::fs::File::open(&self.path).map_err(|e| format!("the spectrogram cache cannot be read: {e}"))?;
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        let mut out = vec![0u8; ((c1 - c0) * BANDS as u64) as usize];
        f.read_exact(&mut out).map_err(|e| format!("the spectrogram cache cannot be read: {e}"))?;
        Ok(out)
    }

    /// Checks a cache file's header: made from a source of `source_bytes`, with this module's settings, whole.
    fn open(path: &Path, source_bytes: u64) -> Option<Spectrogram> {
        let mut f = std::fs::File::open(path).ok()?;
        let mut h = [0u8; HEADER as usize];
        f.read_exact(&mut h).ok()?;
        let u = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap());
        if &h[..8] != MAGIC || u(8) != HOP || u(16) != BANDS as u64 || u(24) != COARSE || u(48) != source_bytes {
            return None;
        }
        let s = Spectrogram { sample_rate: u(32) as u32, frames: u(40), path: path.to_path_buf() };
        let len = f.metadata().ok()?.len();
        (len == HEADER + (s.columns() + s.coarse_columns()) * BANDS as u64).then_some(s)
    }
}

/// A take's spectrogram, from the cache or worked out now and cached.
pub fn for_take(root: &Path, t: &Take) -> Result<Spectrogram, String> {
    let file = t.playable_file();
    let path = root.join(file);
    let bytes = std::fs::metadata(&path).map_err(|e| format!("take {}'s file {file} cannot be read: {e}", t.id))?.len();
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(&t.id).to_string();
    let cache = root.join("edits").join("spectro").join(format!("{stem}.spectro"));
    if let Some(s) = Spectrogram::open(&cache, bytes) {
        return Ok(s);
    }
    let (rate, frames, fine) = compute(&path)?;
    let coarse = coarsen(&fine);
    let mut out = Vec::with_capacity(HEADER as usize + fine.len() + coarse.len());
    out.extend_from_slice(MAGIC);
    for v in [HOP, BANDS as u64, COARSE, rate as u64, frames, bytes] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&fine);
    out.extend_from_slice(&coarse);
    if let Some(dir) = cache.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("the spectrogram cache cannot be made: {e}"))?;
    }
    // Unlike the peaks, the view reads the file itself, so it has to be written.
    crate::project::store::write_atomic(&cache, &out).map_err(|e| format!("the spectrogram cache cannot be written: {e}"))?;
    Spectrogram::open(&cache, bytes).ok_or_else(|| "the spectrogram cache was not written whole".to_string())
}

/// The take frame heard at chapter frame `x` of a segment starting at `s` from take frame `start` (before the take's
/// start, inside a crossfade's lead, it is the take's first frame).
fn to_take(start: u64, s: u64, x: u64) -> u64 {
    (start as i64 + x as i64 - s as i64).max(0) as u64
}

/// A chapter's spectrogram over `[from, to)` in `columns` columns, `BANDS` bytes each (lowest band first), as stored
/// (see `level_db`).
pub fn timeline(root: &Path, m: &Manifest, tl: &Timeline, from: u64, to: u64, columns: usize) -> Result<Vec<u8>, String> {
    if columns == 0 || to <= from {
        return Ok(Vec::new());
    }
    let per = (to - from) as f64 / columns as f64;
    let coarse = per >= (HOP * COARSE) as f64;
    let unit = if coarse { HOP * COARSE } else { HOP };
    let edge = |c: usize| from + (c as f64 * per).round() as u64;
    let starts = crate::project::timeline::starts(&tl.segments);
    let n = tl.segments.len();
    let h_out = |i: usize| if i + 1 < n { tl.segments[i + 1].crossfade / 2 } else { 0 };
    // Where each segment is heard: from half its crossfade before its start to half the next one's after its end.
    let heard = |i: usize| (starts[i].saturating_sub(tl.segments[i].crossfade / 2), starts[i] + tl.segments[i].len + h_out(i));
    // The take columns the view needs, read once per take.
    let mut need: HashMap<&str, (u64, u64)> = HashMap::new();
    for (i, seg) in tl.segments.iter().enumerate() {
        let (lead, tail) = heard(i);
        let (x0, x1) = (from.max(lead), to.min(tail));
        if let (Source::Take { take, start }, true) = (&seg.source, x0 < x1) {
            let (t0, t1) = (to_take(*start, starts[i], x0), to_take(*start, starts[i], x1));
            let e = need.entry(take.as_str()).or_insert((u64::MAX, 0));
            e.0 = e.0.min(t0 / unit);
            e.1 = e.1.max(t1.div_ceil(unit) + 1);
        }
    }
    let mut loaded: HashMap<&str, (u64, Vec<u8>)> = HashMap::new();
    for (take, (c0, c1)) in need {
        let t = m.take(take).ok_or_else(|| format!("there is no take {take}"))?;
        let s = for_take(root, t)?;
        loaded.insert(take, (c0, s.read(coarse, c0, c1)?));
    }
    let mut out = vec![0u8; columns * BANDS];
    let mut first = 0usize;
    for c in 0..columns {
        let (a, b) = (edge(c), edge(c + 1).max(edge(c) + 1));
        while first + 1 < n && heard(first).1 <= a {
            first += 1;
        }
        let col = &mut out[c * BANDS..(c + 1) * BANDS];
        for (i, seg) in tl.segments.iter().enumerate().skip(first) {
            let (lead, tail) = heard(i);
            if lead >= b {
                break;
            }
            let (x0, x1) = (a.max(lead), b.min(tail));
            if x0 >= x1 {
                continue;
            }
            let Source::Take { take, start } = &seg.source else { continue };
            let Some((c0, data)) = loaded.get(take.as_str()) else { continue };
            let (t0, t1) = (to_take(*start, starts[i], x0), to_take(*start, starts[i], x1).max(1));
            let (u0, u1) = (t0 / unit, ((t1 - 1) / unit + 1).max(t0 / unit + 1));
            let steps = seg.gain_db / STEP_DB;
            for u in u0..u1 {
                let Some(k) = u.checked_sub(*c0) else { continue };
                let Some(src) = data.get(k as usize * BANDS..(k as usize + 1) * BANDS) else { break };
                for (o, &v) in col.iter_mut().zip(src) {
                    let v = if v == 0 { 0 } else { (v as f64 + steps).round().clamp(0.0, 255.0) as u8 };
                    *o = (*o).max(v);
                }
            }
        }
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

    fn band_of(rate: u32, f: f64) -> usize {
        band_edges(rate).windows(2).position(|w| w[0] <= f && f < w[1]).unwrap()
    }

    fn sine(rate: u32, f: f64, amp: f32, frames: usize) -> Vec<f32> {
        (0..frames).map(|k| amp * (2.0 * std::f64::consts::PI * f * k as f64 / rate as f64).sin() as f32).collect()
    }

    #[test]
    fn bands_cover_the_range_and_every_band_has_a_bin() {
        for rate in [22_050u32, 44_100, 48_000, 96_000] {
            let e = band_edges(rate);
            assert_eq!(e.len(), BANDS + 1);
            assert_eq!(e[0], 0.0);
            assert!((e[BANDS] - rate as f64 / 2.0).abs() < 1e-6);
            assert!(e.windows(2).all(|w| w[1] > w[0]));
            for (a, z) in band_bins(rate, frame_len(rate)) {
                assert!(z > a && z <= frame_len(rate) / 2 + 1);
            }
        }
        assert_eq!(frame_len(44_100), 1024);
        assert_eq!(frame_len(48_000), 1024);
        assert_eq!(quantise(-200.0), 0);
        assert_eq!(quantise(0.0), 255);
        assert_eq!(level_db(quantise(-40.0)), Some(-40.0));
    }

    #[test]
    fn a_tone_is_in_its_band_at_its_level() {
        let dir = TestDir::new("spectro-tone");
        let rate = 44_100;
        let x = sine(rate, 1000.0, 0.5, rate as usize * 2);
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(rate, 1, 24), &x).unwrap();
        let s = for_take(&dir.path(""), &take("t-1", "t-1.wav", x.len() as u64, rate)).unwrap();
        assert_eq!(s.columns(), (x.len() as u64).div_ceil(HOP));
        let col = s.read(false, 50, 51).unwrap();
        let b = band_of(rate, 1000.0);
        let at = level_db(col[b]).unwrap();
        // A 0.5 sine is -6 dB; its band also averages in a neighbouring bin, so a little lower.
        assert!((-12.0..=-5.0).contains(&at), "1 kHz band {at} dB");
        for (k, &v) in col.iter().enumerate() {
            let f = band_edges(rate)[k];
            if !(500.0..2000.0).contains(&f) {
                assert!(level_db(v).is_none_or(|d| d < at - 60.0), "band {k} ({f:.0} Hz) {:?} vs {at}", level_db(v));
            }
        }
        // The coarse level keeps the loudest.
        assert_eq!(s.read(true, 3, 4).unwrap()[b], s.read(false, 48, 64).unwrap().chunks(BANDS).map(|c| c[b]).max().unwrap());
    }

    #[test]
    fn white_noise_is_level_across_the_bands() {
        let dir = TestDir::new("spectro-noise");
        let rate = 48_000;
        let mut seed = 12345u64;
        let x: Vec<f32> = (0..rate as usize)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((seed >> 33) as f32 / (1u64 << 31) as f32 - 0.5) * 0.2
            })
            .collect();
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(rate, 1, 24), &x).unwrap();
        let s = for_take(&dir.path(""), &take("t-1", "t-1.wav", x.len() as u64, rate)).unwrap();
        // Averaged over 40 columns, the bands above 300 Hz (several bins each) agree within a few dB.
        let cols = s.read(false, 20, 60).unwrap();
        let mean: Vec<f64> = (0..BANDS).map(|b| cols.chunks(BANDS).map(|c| level_db(c[b]).unwrap()).sum::<f64>() / 40.0).collect();
        let e = band_edges(rate);
        let wide: Vec<f64> = (0..BANDS).filter(|&b| e[b] > 300.0 && e[b + 1] < 23_000.0).map(|b| mean[b]).collect();
        let (lo, hi) = wide.iter().fold((f64::MAX, f64::MIN), |(a, z), &v| (a.min(v), z.max(v)));
        assert!(hi - lo < 4.0, "{lo:.1}..{hi:.1} dB");
    }

    #[test]
    fn cached_read_in_stretches_and_following_the_edit() {
        let dir = TestDir::new("spectro-edit");
        let rate = 8000;
        // Two seconds of 300 Hz then two of 2 kHz.
        let mut x = sine(rate, 300.0, 0.5, rate as usize * 2);
        x.extend(sine(rate, 2000.0, 0.5, rate as usize * 2));
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(rate, 1, 24), &x).unwrap();
        let t = take("t-1", "t-1.wav", x.len() as u64, rate);
        let s = for_take(&dir.path(""), &t).unwrap();
        assert!(dir.path("edits/spectro/t-1.spectro").exists(), "cached");
        assert_eq!(for_take(&dir.path(""), &t).unwrap(), s, "and opened again");
        // Stretches read on their own are the same as one read of the whole.
        let whole = s.read(false, 0, s.columns()).unwrap();
        assert_eq!(&whole[10 * BANDS..20 * BANDS], &s.read(false, 10, 20).unwrap()[..]);
        let mut m = book(t);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let (lo, hi) = (band_of(rate, 300.0), band_of(rate, 2000.0));
        let tl = m.timeline("s-1").unwrap().clone();
        let v = timeline(&dir.path(""), &m, &tl, 0, x.len() as u64, 8).unwrap();
        assert_eq!(v.len(), 8 * BANDS);
        assert!(v[BANDS + lo] > v[BANDS + hi] + 60, "the first second is 300 Hz");
        assert!(v[6 * BANDS + hi] > v[6 * BANDS + lo] + 60, "the fourth is 2 kHz");
        // Delete the first two seconds: the chapter now starts with 2 kHz.
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 0, to: 2 * rate as u64 }).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 0, to: rate as u64, gain_db: -12.0 }).unwrap();
        let tl = m.timeline("s-1").unwrap().clone();
        let v = timeline(&dir.path(""), &m, &tl, 0, 2 * rate as u64, 4).unwrap();
        assert!(v[hi] > v[lo] + 60, "after the delete, 2 kHz first");
        let (cut, full) = (level_db(v[hi]).unwrap(), level_db(v[3 * BANDS + hi]).unwrap());
        assert!((full - cut - 12.0).abs() < 0.6, "the first second 12 dB down: {cut} vs {full}");
        // Zoomed out far enough, the coarse level is used, and it still shows both.
        let long = 400 * HOP;
        let mut y = sine(rate, 300.0, 0.5, long as usize);
        y.extend(sine(rate, 2000.0, 0.5, long as usize));
        wav::write_all(&dir.path("t-2.wav"), WavFormat::pcm(rate, 1, 24), &y).unwrap();
        let mut m2 = book(take("t-2", "t-2.wav", y.len() as u64, rate));
        create(&mut m2, "s-1", &["t-2".into()]).unwrap();
        let tl2 = m2.timeline("s-1").unwrap().clone();
        let v = timeline(&dir.path(""), &m2, &tl2, 0, y.len() as u64, 2).unwrap();
        assert!(v[lo] > v[hi] + 60 && v[BANDS + hi] > v[BANDS + lo] + 60);
        // A damaged cache is worked out again.
        std::fs::write(dir.path("edits/spectro/t-1.spectro"), b"OSNSPEC1junk").unwrap();
        assert_eq!(for_take(&dir.path(""), m.take("t-1").unwrap()).unwrap().read(false, 0, s.columns()).unwrap(), whole);
    }

    /// An hour-long chapter: how long the first pass, a whole-chapter view and a close view take. Run on its own in
    /// release: `cargo test --release -p narrate-core spectro::tests::long_chapter -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn long_chapter_stays_responsive() {
        let dir = TestDir::new("spectro-long");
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
        let t3 = std::time::Instant::now();
        timeline(&dir.path(""), &m, &tl, total / 2, total / 2 + 600 * rate as u64, 1600).unwrap();
        let ten = t3.elapsed();
        let size = std::fs::metadata(dir.path("edits/spectro/t-1.spectro")).unwrap().len();
        println!("one hour, 199 edits: first pass {first:?}, cache {:.1} MB; whole chapter in 1600 columns {whole:?}; ten seconds {close:?}; ten minutes {ten:?}", size as f64 / 1e6);
        let _ = std::fs::remove_file(dir.path("t-1.wav"));
    }
}
