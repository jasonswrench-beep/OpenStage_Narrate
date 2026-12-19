//! The one renderer (checklist 5.01): what a section's edited audio sounds like, frame by frame, read from the
//! untouched takes. Listening in the window and the master file use this same code, so every boundary, fade and
//! crossfade falls on the same sample in both.
//!
//! It reads a stretch at a time (`WavReader::seek_frame`), so a long chapter is never held in memory.
//!
//! Also here, because they listen to the rendered audio: pauses near a place (for choosing a phrase boundary, 5.04),
//! the level room tone needs to match a chapter's own floor (5.06), and whether the headphone cue reached the
//! microphone during a punch-in's pre-roll (5.04).

use crate::eq::Eq;
use crate::project::model::*;
use crate::project::timeline::starts;
use crate::wav::{self, WavFormat, WavReader};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How a crossfade's two sides are weighted.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Law {
    /// sin/cos: keeps the loudness of two unrelated sounds (speech or room noise either side of a cut).
    EqualPower,
    /// Straight lines: for the same audio either side (a change of gain), which equal power would make louder.
    EqualGain,
}

fn weight(law: Law, p: f64) -> f64 {
    match law {
        Law::EqualPower => (p * std::f64::consts::FRAC_PI_2).sin(),
        Law::EqualGain => p,
    }
}


/// How far before a matched piece's audio its equalisation starts running, so its filters have settled by the first
/// frame heard (checklist 7b.08). Every render of the piece starts them from the same frame, so a frame sounds the
/// same whether it is rendered on its own or as part of a longer stretch.
pub const EQ_SETTLE_SECONDS: f64 = 0.1;

pub struct Renderer<'a> {
    root: PathBuf,
    files: HashMap<String, String>,
    tl: &'a Timeline,
    starts: Vec<u64>,
    laws: Vec<Law>,
    sources: HashMap<String, WavReader>,
    scratch: Vec<f32>,
    /// A matched piece's equalisation, by segment, with the take frame it will run on next.
    eqs: HashMap<usize, (u64, Eq)>,
}

impl<'a> Renderer<'a> {
    pub fn new(root: &Path, m: &Manifest, tl: &'a Timeline) -> Self {
        let files = m.takes.iter().map(|t| (t.id.clone(), t.playable_file().to_string())).collect();
        let laws = (0..tl.segments.len())
            .map(|i| {
                if i == 0 {
                    return Law::EqualPower;
                }
                match (&tl.segments[i - 1].source, &tl.segments[i].source) {
                    (Source::Take { take: a, start: sa }, Source::Take { take: b, start: sb }) if a == b && sa + tl.segments[i - 1].len == *sb => Law::EqualGain,
                    _ => Law::EqualPower,
                }
            })
            .collect();
        Self { root: root.to_path_buf(), files, tl, starts: starts(&tl.segments), laws, sources: HashMap::new(), scratch: Vec::new(), eqs: HashMap::new() }
    }

    pub fn length(&self) -> u64 {
        self.tl.segments.iter().map(|s| s.len).sum()
    }

    pub fn sample_rate(&self) -> u32 {
        self.tl.sample_rate
    }

    /// Reads `n` frames of a take from `from` into `scratch` (silence past its end).
    fn read(&mut self, take: &str, from: u64, n: usize) -> Result<(), String> {
        if !self.sources.contains_key(take) {
            let file = self.files.get(take).ok_or_else(|| format!("there is no take {take}"))?;
            let reader = WavReader::open(&self.root.join(file)).map_err(|e| format!("take {take}'s file {file} cannot be read: {e}"))?;
            if reader.format.channels != 1 {
                return Err(format!("take {take} is not mono"));
            }
            self.sources.insert(take.to_string(), reader);
        }
        let src = self.sources.get_mut(take).unwrap();
        self.scratch.clear();
        src.seek_frame(from).map_err(|e| e.to_string())?;
        while self.scratch.len() < n {
            let got = src.read_frames(n - self.scratch.len(), &mut self.scratch).map_err(|e| e.to_string())?;
            if got == 0 {
                break;
            }
        }
        self.scratch.resize(n, 0.0);
        Ok(())
    }

    /// Runs segment `i`'s matched equalisation over `scratch` (the take's frames from `src_from`). Its filters run on
    /// the take from `EQ_SETTLE_SECONDS` before the piece's audio (`span_src`, with its handle), carried on from the
    /// last render when it continues it, and caught up through the take otherwise.
    fn equalise(&mut self, i: usize, take: &str, span_src: u64, src_from: u64, bands: &[EqBand]) -> Result<(), String> {
        let rate = self.tl.sample_rate;
        if !matches!(self.eqs.get(&i), Some((next, _)) if *next <= src_from) {
            let Some(e) = Eq::new(bands, rate) else { return Ok(()) };
            let anchor = span_src.saturating_sub((EQ_SETTLE_SECONDS * rate as f64) as u64);
            self.eqs.insert(i, (anchor, e));
        }
        let next = self.eqs[&i].0;
        if next < src_from {
            let wanted = std::mem::take(&mut self.scratch);
            let mut at = next;
            while at < src_from {
                let n = ((src_from - at) as usize).min(1 << 16);
                self.read(take, at, n)?;
                let e = &mut self.eqs.get_mut(&i).expect("set above").1;
                self.scratch.iter().for_each(|x| {
                    e.run(*x as f64);
                });
                at += n as u64;
            }
            self.scratch = wanted;
        }
        let (next, e) = self.eqs.get_mut(&i).expect("set above");
        self.scratch.iter_mut().for_each(|x| *x = e.run(*x as f64) as f32);
        *next = src_from + self.scratch.len() as u64;
        Ok(())
    }

    /// Fills `out` with the frames from `from` on (silence past the end).
    pub fn render(&mut self, from: u64, out: &mut [f32]) -> Result<(), String> {
        out.fill(0.0);
        let to = from + out.len() as u64;
        let tl: &'a Timeline = self.tl;
        let segs = &tl.segments;
        let count = segs.len();
        // The first segment whose audio (with its outgoing crossfade) reaches `from`.
        let first = self.starts.partition_point(|&s| s <= from).saturating_sub(1);
        for i in first..count {
            let seg = &segs[i];
            let s = self.starts[i];
            let h_in = seg.crossfade / 2;
            let h_out = if i + 1 < count { segs[i + 1].crossfade / 2 } else { 0 };
            let span = (s - h_in, s + seg.len + h_out);
            if span.0 >= to {
                break;
            }
            let (a, b) = (span.0.max(from), span.1.min(to));
            if a >= b {
                continue;
            }
            let Source::Take { take, start } = &seg.source else { continue };
            let src_from = start + a - s; // `start >= h_in` is kept by the timeline, so this never goes below 0
            let take = take.clone();
            let tone = seg.tone_match.as_ref();
            let gain_db = seg.gain_db + tone.map_or(0.0, |t| t.gain_db);
            let (gain, len, fade_in, fade_out, law_in) = (10f64.powf(gain_db / 20.0), seg.len, seg.fade_in, seg.fade_out, self.laws[i]);
            let law_out = if i + 1 < count { self.laws[i + 1] } else { Law::EqualPower };
            self.read(&take, src_from, (b - a) as usize)?;
            if let Some(t) = tone.filter(|t| !t.eq.is_empty()) {
                self.equalise(i, &take, start - h_in, src_from, &t.eq)?;
            }
            for (k, x) in self.scratch.iter().enumerate() {
                let t = a + k as u64;
                let mut g = gain;
                // Fades, inside the segment's own stretch; in its handles a fade's edge value carries on.
                if fade_in > 0 {
                    g *= if t < s { 0.0 } else if t < s + fade_in { ((t - s) as f64 + 0.5) / fade_in as f64 } else { 1.0 };
                }
                if fade_out > 0 {
                    let end = s + len;
                    g *= if t >= end { 0.0 } else if t + fade_out >= end { ((end - t) as f64 - 0.5) / fade_out as f64 } else { 1.0 };
                }
                if h_in > 0 && t < s + h_in {
                    g *= weight(law_in, ((t + h_in - s) as f64 + 0.5) / (2 * h_in) as f64);
                }
                if h_out > 0 && t + h_out >= s + len {
                    g *= weight(law_out, 1.0 - ((t + h_out - (s + len)) as f64 + 0.5) / (2 * h_out) as f64);
                }
                out[(t - from) as usize] += (*x as f64 * g) as f32;
            }
        }
        Ok(())
    }

    /// The whole chapter, a second at a time, into a new 24-bit mono WAV (never over an existing file).
    pub fn write_wav(&mut self, path: &Path) -> Result<u64, String> {
        let rate = self.tl.sample_rate;
        let total = self.length();
        let mut w = wav::SafeWavWriter::create(path, WavFormat::pcm(rate, 1, 24)).map_err(|e| format!("could not create {}: {e}", path.display()))?;
        let mut buf = vec![0f32; rate as usize];
        let mut at = 0;
        while at < total {
            let n = (total - at).min(rate as u64) as usize;
            self.render(at, &mut buf[..n])?;
            w.write(&buf[..n]).map_err(|e| e.to_string())?;
            at += n as u64;
        }
        w.finish().map_err(|e| e.to_string())
    }
}

// ---- Listening to the rendered audio ---------------------------------------------------------------------------

const WINDOW_SECONDS: f64 = 0.01;

/// The level of each 10 ms window of a stretch, in dBFS (RMS).
fn window_levels(samples: &[f32], rate: u32) -> Vec<f64> {
    let w = ((rate as f64 * WINDOW_SECONDS) as usize).max(1);
    samples
        .chunks(w)
        .map(|c| {
            let ms = c.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / c.len() as f64;
            10.0 * ms.max(1e-20).log10()
        })
        .collect()
}

/// The level the quietest twentieth of a stretch's windows stay under: its floor.
fn floor_db(levels: &[f64]) -> f64 {
    let mut v = levels.to_vec();
    v.sort_by(f64::total_cmp);
    v[v.len() / 20]
}

/// A pause: a stretch at least `MIN_PAUSE_SECONDS` long where the audio stays near the floor.
pub const MIN_PAUSE_SECONDS: f64 = 0.15;
/// How far above the floor still counts as a pause.
pub const PAUSE_ABOVE_FLOOR_DB: f64 = 8.0;

/// The pauses in `[from, to)` of the edited audio, as frame ranges: the places a punch-in or a pickup's join is
/// best put (phrase boundaries, checklist 5.04). Up to a minute is looked at.
pub fn pauses(r: &mut Renderer, from: u64, to: u64) -> Result<Vec<(u64, u64)>, String> {
    let rate = r.sample_rate();
    let to = to.min(from + 60 * rate as u64).min(r.length());
    if to <= from {
        return Ok(Vec::new());
    }
    let mut buf = vec![0f32; (to - from) as usize];
    r.render(from, &mut buf)?;
    let levels = window_levels(&buf, rate);
    let threshold = floor_db(&levels) + PAUSE_ABOVE_FLOOR_DB;
    let w = (rate as f64 * WINDOW_SECONDS) as u64;
    let min = (MIN_PAUSE_SECONDS / WINDOW_SECONDS).ceil() as usize;
    let mut out = Vec::new();
    let mut run_start = None;
    for (i, &l) in levels.iter().chain(std::iter::once(&f64::INFINITY)).enumerate() {
        match (l <= threshold, run_start) {
            (true, None) => run_start = Some(i),
            (false, Some(s)) => {
                if i - s >= min {
                    out.push((from + s as u64 * w, (from + i as u64 * w).min(to)));
                }
                run_start = None;
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The gain that brings a room-tone clip to the level of the chapter's own pauses around `at` (within five seconds
/// either side), clamped to ±12 dB. None if there is no pause there to match.
pub fn room_tone_gain(root: &Path, m: &Manifest, tl: &Timeline, at: u64, take: &str) -> Result<Option<f64>, String> {
    let rate = tl.sample_rate;
    let mut r = Renderer::new(root, m, tl);
    let span = 5 * rate as u64;
    let from = at.saturating_sub(span);
    let found = pauses(&mut r, from, at + span)?;
    if found.is_empty() {
        return Ok(None);
    }
    let mut ms = 0.0;
    let mut n = 0usize;
    for (a, b) in found {
        let mut buf = vec![0f32; (b - a) as usize];
        r.render(a, &mut buf)?;
        ms += buf.iter().map(|&x| (x as f64).powi(2)).sum::<f64>();
        n += buf.len();
    }
    let chapter_db = 10.0 * (ms / n as f64).max(1e-20).log10();
    let t = m.take(take).ok_or_else(|| format!("there is no take {take}"))?;
    let w = wav::read(&root.join(t.playable_file())).map_err(|e| format!("the room tone cannot be read: {e}"))?;
    let margin = (crate::project::timeline::ROOM_TONE_MARGIN_SECONDS * rate as f64) as usize;
    let inner = &w.samples[margin.min(w.samples.len())..w.samples.len().saturating_sub(margin)];
    if inner.is_empty() {
        return Ok(None);
    }
    let tone_db = 10.0 * (inner.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / inner.len() as f64).max(1e-20).log10();
    Ok(Some((chapter_db - tone_db).clamp(-12.0, 12.0)))
}

/// How much of the headphone cue reached the microphone during a punch-in's pre-roll (checklist 5.04).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Bleed {
    /// How alike the recording is to the cue, from 0 (nothing in common) to 1, at the best delay.
    pub correlation: f64,
    /// The cue's level in the recording relative to the cue itself, in dB, at that delay.
    pub level_db: f64,
    /// The delay at which it matched best, in frames of the recording.
    pub delay_frames: u64,
    /// Whether the cue can be heard in the take: then the join may carry an echo of the old reading.
    pub audible: bool,
}

/// Correlation at or above which the cue is taken to be in the recording.
pub const BLEED_CORRELATION: f64 = 0.3;
/// The longest delay looked for between the cue and the recording (output plus input latency).
pub const BLEED_MAX_DELAY_SECONDS: f64 = 0.3;

/// Compares the cue that was played with what was recorded at the same time, both at `rate`. Looked at around
/// 6 kHz (enough for speech), at every delay up to `BLEED_MAX_DELAY_SECONDS`.
pub fn cue_bleed(cue: &[f32], recorded: &[f32], rate: u32) -> Bleed {
    let d = (rate / 6000).max(1) as usize;
    let down = |x: &[f32]| x.chunks(d).map(|c| c.iter().map(|&v| v as f64).sum::<f64>() / c.len() as f64).collect::<Vec<f64>>();
    let (c, r) = (down(cue), down(recorded));
    let max_lag = ((BLEED_MAX_DELAY_SECONDS * rate as f64) as usize / d).min(r.len().saturating_sub(1));
    let mut best = (0.0f64, 0.0f64, 0usize);
    for lag in 0..=max_lag {
        let n = c.len().min(r.len().saturating_sub(lag));
        if n < 16 {
            break;
        }
        let (mut cr, mut cc, mut rr) = (0.0, 0.0, 0.0);
        for i in 0..n {
            cr += c[i] * r[i + lag];
            cc += c[i] * c[i];
            rr += r[i + lag] * r[i + lag];
        }
        if cc <= 0.0 || rr <= 0.0 {
            continue;
        }
        let corr = cr / (cc * rr).sqrt();
        if corr.abs() > best.0.abs() {
            best = (corr, cr / cc, lag);
        }
    }
    let correlation = best.0.abs();
    Bleed { correlation, level_db: 20.0 * best.1.abs().max(1e-10).log10(), delay_frames: (best.2 * d) as u64, audible: correlation >= BLEED_CORRELATION }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::timeline::{apply_edit, create, undo, Edit};
    use crate::testdir::TestDir;

    /// A take whose every sample says where it came from: sample k of take n is (n·100000 + k) / 2^23, one 24-bit
    /// step per count (exact in f32 and in the file), so a rendered sample can be traced to its source.
    fn tagged(n: u64, k: u64) -> f32 {
        ((n * 100_000 + k) as f64 / (1u64 << 23) as f64) as f32
    }

    fn project(dir: &TestDir, takes: &[(u64, TakeKind, u64)]) -> Manifest {
        let mut m = Manifest::new("p".into(), "Book", "now");
        m.sections.push(Section { id: "s-1".into(), role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: "01".into(), file_name_set: false, blocks: vec![] });
        for &(n, kind, frames) in takes {
            let file = format!("t-{n}.wav");
            let samples: Vec<f32> = (0..frames).map(|k| tagged(n, k)).collect();
            wav::write_all(&dir.path(&file), WavFormat::pcm(1000, 1, 24), &samples).unwrap();
            m.takes.push(Take {
                id: format!("t-{n}"),
                kind,
                section: Some("s-1".into()),
                revision: None,
                file,
                started: String::new(),
                device: DeviceInfo { host: "t".into(), name: "t".into(), device_rate: 1000, device_channels: 1, sample_format: "F32".into(), channel: 0 },
                sample_rate: 1000,
                bits: 24,
                frames,
                status: TakeStatus::Complete,
                anchors: vec![],
                marks: vec![],
                room_tone: None,
                checkpoint: None,
                discarded: false,
            });
        }
        m.next_id = 50;
        m
    }

    fn render_all(dir: &TestDir, m: &Manifest) -> Vec<f32> {
        let tl = m.timeline("s-1").unwrap();
        let mut r = Renderer::new(&dir.path(""), m, tl);
        let mut out = vec![0f32; r.length() as usize];
        r.render(0, &mut out).unwrap();
        out
    }

    #[test]
    fn every_sample_comes_from_where_the_timeline_says() {
        let dir = TestDir::new("render-exact");
        let mut m = project(&dir, &[(1, TakeKind::Reading, 5000), (2, TakeKind::Reading, 3000)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let whole = render_all(&dir, &m);
        assert!(whole.iter().enumerate().all(|(k, &x)| x == tagged(1, k as u64)), "an unedited take renders exactly");
        apply_edit(&mut m, "s-1", &Edit::Split { at: 2500 }).unwrap();
        assert_eq!(render_all(&dir, &m), whole, "a split is not heard");
        undo(&mut m, "s-1").unwrap();
        // The whole of t-2 for a second of t-1: t-2 has no audio past either end, so both joins are hard cuts and
        // every sample can be traced.
        apply_edit(&mut m, "s-1", &Edit::Replace { from: 1000, to: 2000, take: "t-2".into(), start: 0, len: 3000, crossfade: 0 }).unwrap();
        assert!(m.timelines[0].segments.iter().all(|s| s.crossfade == 0));
        let out = render_all(&dir, &m);
        assert_eq!(out.len(), 7000);
        assert!((0..1000).all(|k| out[k] == tagged(1, k as u64)));
        assert!((1000..4000).all(|k| out[k] == tagged(2, k as u64 - 1000)), "the pickup, sample for sample");
        assert!((4000..7000).all(|k| out[k] == tagged(1, k as u64 - 2000)), "the rest of the chapter, moved 2000 later");
        // Rendering in pieces gives the same samples as rendering at once.
        let tl = m.timeline("s-1").unwrap();
        let mut r = Renderer::new(&dir.path(""), &m, tl);
        let mut pieces = Vec::new();
        for at in (0..7000).step_by(333) {
            let mut b = vec![0f32; 333.min(7000 - at)];
            r.render(at as u64, &mut b).unwrap();
            pieces.extend(b);
        }
        assert_eq!(pieces, out);
    }

    #[test]
    fn crossfades_and_fades_are_smooth_and_undo_is_exact() {
        let dir = TestDir::new("render-xfade");
        let mut m = project(&dir, &[(1, TakeKind::Reading, 5000)]);
        // Replace the tagged audio with a steady level so a crossfade's loudness can be checked.
        let steady = vec![0.25f32; 5000];
        std::fs::remove_file(dir.path("t-1.wav")).unwrap();
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(1000, 1, 24), &steady).unwrap();
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let before = render_all(&dir, &m);
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 2000, to: 3000 }).unwrap();
        let g = m.timelines[0].segments[1].id.clone();
        apply_edit(&mut m, "s-1", &Edit::Crossfade { segment: g.clone(), frames: 200 }).unwrap();
        let out = render_all(&dir, &m);
        assert_eq!(out.len(), 4000);
        // Equal power keeps the loudness of unrelated sounds; for this identical steady audio the sum is
        // sin + cos, from 1 at the ends to √2 in the middle, never a dip.
        let mid = &out[1900..2100];
        assert!(mid.iter().all(|&x| x > 0.25 * 0.99 && x < 0.25 * 1.42), "{:?}", &mid[95..105]);
        apply_edit(&mut m, "s-1", &Edit::Fades { segment: g, fade_in: 0, fade_out: 500 }).unwrap();
        let out = render_all(&dir, &m);
        assert!(out[3999].abs() < 0.001 && out[3500] > 0.24, "the fade ends at silence");
        assert!(out[3500..].windows(2).all(|w| w[1] <= w[0]), "and falls steadily");
        // Gain on part of a take: the same audio either side, crossfaded with straight lines (no bump).
        apply_edit(&mut m, "s-1", &Edit::Gain { from: 500, to: 1000, gain_db: -6.0 }).unwrap();
        let out = render_all(&dir, &m);
        assert!(out[400..1100].iter().all(|&x| x <= 0.2501), "no bump where the gain changes");
        assert!((out[700] - 0.25 * 0.501).abs() < 0.001);
        for _ in 0..4 {
            undo(&mut m, "s-1").unwrap();
        }
        assert_eq!(render_all(&dir, &m), before, "undo gives back the same samples");
    }

    #[test]
    fn a_chapter_is_written_from_the_renderer() {
        let dir = TestDir::new("render-wav");
        let mut m = project(&dir, &[(1, TakeKind::Reading, 2500)]);
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        apply_edit(&mut m, "s-1", &Edit::Delete { from: 100, to: 600 }).unwrap();
        let expected = render_all(&dir, &m);
        let tl = m.timeline("s-1").unwrap();
        let frames = Renderer::new(&dir.path(""), &m, tl).write_wav(&dir.path("master.wav")).unwrap();
        assert_eq!(frames, 2000);
        let w = wav::read(&dir.path("master.wav")).unwrap();
        let step = wav::quantisation_step(w.format);
        assert!(w.samples.iter().zip(&expected).all(|(a, b)| (a - b).abs() <= step), "the file holds what was heard");
        assert!(Renderer::new(&dir.path(""), &m, tl).write_wav(&dir.path("master.wav")).is_err(), "never over a file");
    }

    #[test]
    fn pauses_and_matching_room_tone() {
        let dir = TestDir::new("render-pauses");
        let mut m = project(&dir, &[(1, TakeKind::Reading, 10_000), (2, TakeKind::RoomTone, 3000)]);
        // Speech-like bursts with a pause from 4.0 to 4.6 s, and room noise at about −60 dBFS throughout.
        let mut noise = 12345u32;
        let mut rnd = move || {
            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((noise >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.0035
        };
        let reading: Vec<f32> = (0..10_000).map(|k| rnd() + if (4000..4600).contains(&k) { 0.0 } else { 0.3 * ((k as f32) * 0.9).sin() }).collect();
        std::fs::remove_file(dir.path("t-1.wav")).unwrap();
        std::fs::remove_file(dir.path("t-2.wav")).unwrap();
        wav::write_all(&dir.path("t-1.wav"), WavFormat::pcm(1000, 1, 24), &reading).unwrap();
        let tone: Vec<f32> = (0..3000).map(|_| rnd() * 0.5).collect(); // 6 dB quieter than the chapter's floor
        wav::write_all(&dir.path("t-2.wav"), WavFormat::pcm(1000, 1, 24), &tone).unwrap();
        create(&mut m, "s-1", &["t-1".into()]).unwrap();
        let tl = m.timeline("s-1").unwrap();
        let mut r = Renderer::new(&dir.path(""), &m, tl);
        let p = pauses(&mut r, 2000, 8000).unwrap();
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].0.abs_diff(4000) <= 10 && p[0].1.abs_diff(4600) <= 10, "{p:?}");
        let g = room_tone_gain(&dir.path(""), &m, tl, 4300, "t-2").unwrap().unwrap();
        assert!((g - 6.0).abs() < 1.0, "room tone 6 dB quieter needs about +6 dB: {g}");
    }

    #[test]
    fn cue_bleed_is_found_and_its_delay_measured() {
        let rate = 48_000;
        // The cue: broadband (like speech, and with one clear best delay).
        let mut c = 7u32;
        let cue: Vec<f32> = (0..rate * 2)
            .map(|_| {
                c = c.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((c >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.3
            })
            .collect();
        let mut noise = 99u32;
        let mut rnd = move || {
            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((noise >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.002
        };
        let delay = 4800; // 100 ms
        let bled: Vec<f32> = (0..rate * 2).map(|k| rnd() + if k >= delay { 0.01 * cue[k - delay] } else { 0.0 }).collect();
        let b = cue_bleed(&cue, &bled, rate as u32);
        assert!(b.audible, "{b:?}");
        assert!(b.delay_frames.abs_diff(delay as u64) <= 8, "{b:?}");
        assert!((b.level_db + 40.0).abs() < 1.5, "{b:?}");
        let clean: Vec<f32> = (0..rate * 2).map(|_| rnd()).collect();
        let b = cue_bleed(&cue, &clean, rate as u32);
        assert!(!b.audible, "room noise alone is not the cue: {b:?}");
    }
}
