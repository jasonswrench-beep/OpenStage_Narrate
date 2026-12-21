//! Removing mains hum (checklist 7b.07): found in the approved room tone, removed only at the frequencies found.
//!
//! **Finding.** The room tone's spectrum is averaged over frames of about 0.7 s (a power of two; Hann windows, half
//! overlapping), fine enough (under 1.5 Hz a band) to tell 50 Hz mains from 60. For each mains frequency and each of
//! its harmonics up to `MAX_HARMONIC`, the strongest band within `drift` of it (mains frequency wanders a little,
//! and a harmonic wanders that much times its number) is a line when it stands at least `LINE_DB` over the median of
//! the bands beside it (from 6 to 25 Hz away either side). The mains is the one of 50 and 60 Hz with more lines of
//! its own (300 Hz and its multiples are harmonics of both, and count for neither); it is found when it has at least
//! `MIN_LINES` lines, or a fundamental standing `ALONE_DB` over the noise. Its exact frequency is measured from the
//! lines (each line's peak, interpolated between bands, over its harmonic number, weighted by how far it stands out).
//! A tone near neither (a fan at 57 Hz) is not hum, and a room with no hum gives no lines.
//!
//! **Removing.** A narrow notch (a second-order band-stop, `WIDTH_HZ` wide at −3 dB) at each line found, at its
//! harmonic number times the measured mains frequency, and nowhere else. With no lines there is no filter at all,
//! so the audio passes through untouched. The notches have no delay to make up.
//!
//! **Only hum loud enough to matter is removed.** Each line's level is measured too, and the notches run only when
//! all the lines together reach `REMOVE_FROM_DB`. The bands are so narrow that a line far too quiet to hear still
//! stands well out of the noise beside it, and a notch then changes the voice (its lowest notes and the ring after
//! each word) more than the hum it takes out (7b.11: measured on real narration, where the hum found was −82 and
//! −87 dBFS and the owner heard no difference between the masters).
//!
//! The values are working values, measured on generated room tone and hum; checklist 7b.11 tunes them by listening.

use realfft::RealFftPlanner;

/// The mains frequencies looked for.
pub const MAINS_HZ: [f64; 2] = [50.0, 60.0];
/// The highest harmonic looked for (1 kHz at 50 Hz, 1.2 kHz at 60).
pub const MAX_HARMONIC: usize = 20;
/// A line stands at least this far (dB) over the bands beside it.
pub const LINE_DB: f64 = 10.0;
/// A mains is found with at least this many lines of its own,
pub const MIN_LINES: usize = 2;
/// or with its fundamental alone standing this far (dB) over the bands beside it.
pub const ALONE_DB: f64 = 20.0;
/// How far a mains frequency is looked for either side of 50 or 60 Hz (a grid runs within about 0.2 Hz; a generator
/// may wander further).
pub const DRIFT_HZ: f64 = 0.5;
/// Each notch's width at −3 dB.
pub const WIDTH_HZ: f64 = 4.0;
/// Hum is removed only when its lines together reach this level (dBFS RMS): 15 dB under ACX's −60 dB noise floor,
/// where it would add a tenth of a dB to a floor at the limit. A working value.
pub const REMOVE_FROM_DB: f64 = -75.0;

/// The bands beside a line that give the noise it stands over: from `NEAR_HZ` to `FAR_HZ` away either side.
const NEAR_HZ: f64 = 6.0;
const FAR_HZ: f64 = 25.0;

/// A hum line found in the room tone.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    /// Its harmonic number (1 for the mains frequency itself).
    pub harmonic: usize,
    /// Where the notch goes: its harmonic number times the measured mains frequency.
    pub hz: f64,
    /// How far it stood over the bands beside it (dB).
    pub above_db: f64,
    /// Its level in the room tone (dBFS RMS).
    #[serde(default)]
    pub level_db: f64,
}

/// What the room tone holds of mains hum: none, or the mains frequency and the lines found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hum {
    /// The measured mains frequency (about 50 or 60 Hz), when hum was found.
    pub mains_hz: Option<f64>,
    pub lines: Vec<Line>,
}

impl Hum {
    /// The frequencies the notches go at, low to high.
    pub fn frequencies(&self) -> Vec<f64> {
        self.lines.iter().map(|l| l.hz).collect()
    }

    /// All the lines together (dBFS RMS); far below anything when there are none.
    pub fn level_db(&self) -> f64 {
        10.0 * self.lines.iter().map(|l| 10f64.powf(l.level_db / 10.0)).sum::<f64>().max(1e-30).log10()
    }

    /// Whether the hum is loud enough to remove (`REMOVE_FROM_DB`).
    pub fn worth_removing(&self) -> bool {
        !self.lines.is_empty() && self.level_db() >= REMOVE_FROM_DB
    }
}

/// The frame for a rate: a power of two near 0.7 s.
fn frame_len(rate: u32) -> usize {
    ((rate as f64 * 0.68) as usize).next_power_of_two() / 2 * 2
}

/// The room tone's averaged power spectrum, and the width of a band (Hz).
fn spectrum(x: &[f32], rate: u32) -> (Vec<f64>, f64) {
    let n = frame_len(rate).min(x.len().next_power_of_two()).max(1024);
    let hop = n / 2;
    let w: Vec<f64> = (0..n).map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos()).collect();
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut input = vec![0f64; n];
    let mut out = fft.make_output_vec();
    let mut power = vec![0f64; n / 2 + 1];
    let mut frames = 0;
    let mut at = 0;
    loop {
        // A room tone shorter than a frame is read as one frame, the rest silence.
        for k in 0..n {
            input[k] = x.get(at + k).map_or(0.0, |&v| v as f64) * w[k];
        }
        if fft.process(&mut input, &mut out).is_err() {
            break;
        }
        for (p, c) in power.iter_mut().zip(&out) {
            *p += c.norm_sqr();
        }
        frames += 1;
        at += hop;
        if at + n > x.len() {
            break;
        }
    }
    power.iter_mut().for_each(|p| *p /= frames.max(1) as f64);
    (power, rate as f64 / n as f64)
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// A line near `hz` in the spectrum, if one stands `LINE_DB` over the bands beside it: its peak (interpolated, Hz),
/// how far it stands out (dB) and the power of its band.
fn line_near(p: &[f64], band: f64, hz: f64, drift: f64) -> Option<(f64, f64, f64)> {
    let bin = |f: f64| (f / band).round() as isize;
    let (lo, hi) = (bin(hz - drift - band).max(1), bin(hz + drift + band).min(p.len() as isize - 2));
    if lo > hi {
        return None;
    }
    let k = (lo..=hi).max_by(|&a, &b| p[a as usize].total_cmp(&p[b as usize]))? as usize;
    // A peak of its own: higher than the bands either side (not the skirt of a tone just outside the window).
    if p[k] < p[k - 1] || p[k] < p[k + 1] {
        return None;
    }
    let around: Vec<f64> = (bin(hz - FAR_HZ).max(1)..=bin(hz + FAR_HZ).min(p.len() as isize - 1))
        .filter(|&j| (j as f64 * band - hz).abs() >= NEAR_HZ + drift)
        .map(|j| p[j as usize])
        .collect();
    let noise = median(around);
    if noise <= 0.0 {
        return (p[k] > 0.0).then_some((k as f64 * band, 120.0, p[k]));
    }
    let above = 10.0 * (p[k] / noise).log10();
    if above < LINE_DB {
        return None;
    }
    // The peak between bands, from the parabola through the three around it (on a log scale).
    let (a, b, c) = (p[k - 1].max(1e-30).ln(), p[k].max(1e-30).ln(), p[k + 1].max(1e-30).ln());
    let d = a - 2.0 * b + c;
    let shift = if d < 0.0 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
    let f = (k as f64 + shift) * band;
    ((f - hz).abs() <= drift + band / 2.0).then_some((f, above, p[k]))
}

/// Lines found for one mains frequency: (harmonic, measured Hz, dB above the bands around it, dBFS RMS).
type Found = Vec<(usize, f64, f64, f64)>;

/// Finds mains hum in room tone at `rate`.
pub fn detect(room_tone: &[f32], rate: u32) -> Hum {
    if room_tone.is_empty() {
        return Hum::default();
    }
    let (p, band) = spectrum(room_tone, rate);
    // A tone of RMS r gives a Hann-windowed band of power (r √2 · N/4)², N the frame: so r² = 8 p / N².
    let frame = rate as f64 / band;
    let level = |power: f64| 10.0 * (8.0 * power / (frame * frame)).max(1e-30).log10();
    let top = rate as f64 / 2.0 - FAR_HZ;
    let mut best: Option<(usize, f64, Found)> = None;
    for mains in MAINS_HZ {
        let found: Found = (1..=MAX_HARMONIC)
            .filter(|h| *h as f64 * mains < top)
            .filter_map(|h| line_near(&p, band, h as f64 * mains, DRIFT_HZ * h as f64).map(|(f, a, w)| (h, f, a, level(w))))
            .collect();
        // Lines of its own: 300 Hz and its multiples are harmonics of both mains.
        let own = found.iter().filter(|(h, ..)| (*h as f64 * mains) % 300.0 != 0.0).count();
        let alone = found.iter().any(|(h, _, a, _)| *h == 1 && *a >= ALONE_DB);
        if (own >= MIN_LINES || alone) && best.as_ref().is_none_or(|(n, ..)| own > *n) {
            best = Some((own, mains, found));
        }
    }
    let Some((_, _, found)) = best else { return Hum::default() };
    // The mains frequency, from every line: its peak over its harmonic number, weighted by how far it stands out
    // and by its number (a higher harmonic pins the frequency down more finely).
    let (mut sum, mut weight) = (0.0, 0.0);
    for (h, f, a, _) in &found {
        let w = a * *h as f64;
        sum += w * f / *h as f64;
        weight += w;
    }
    let mains = sum / weight;
    Hum { mains_hz: Some(mains), lines: found.iter().map(|&(h, _, a, l)| Line { harmonic: h, hz: h as f64 * mains, above_db: a, level_db: l }).collect() }
}

/// One notch: a second-order band-stop (the Audio EQ Cookbook's), transposed direct form.
struct Notch {
    b: [f64; 3],
    a: [f64; 2],
    s: [f64; 2],
}

impl Notch {
    fn new(hz: f64, rate: u32) -> Self {
        let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
        let alpha = w.sin() * (WIDTH_HZ / hz) / 2.0;
        let a0 = 1.0 + alpha;
        let c = -2.0 * w.cos();
        Notch { b: [1.0 / a0, c / a0, 1.0 / a0], a: [c / a0, (1.0 - alpha) / a0], s: [0.0; 2] }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The notches for the hum found, one per line. None when there is no hum, or none loud enough to remove: then
/// nothing runs.
pub struct Notches(Vec<Notch>);

impl Notches {
    pub fn new(hum: &Hum, rate: u32) -> Option<Self> {
        if !hum.worth_removing() {
            return None;
        }
        let n: Vec<Notch> = hum.lines.iter().filter(|l| l.hz < rate as f64 / 2.0 - WIDTH_HZ).map(|l| Notch::new(l.hz, rate)).collect();
        (!n.is_empty()).then_some(Notches(n))
    }

    pub fn run(&mut self, mut x: f64) -> f64 {
        for n in &mut self.0 {
            x = n.run(x);
        }
        x
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::declick::tests::{vowel, Noise};

    /// Room noise: white noise at `rms`, with a little low rumble (a slow random walk) under it.
    pub fn room(n: usize, rms: f64, seed: u64) -> Vec<f64> {
        let mut noise = Noise::new(seed);
        let mut walk = 0.0;
        (0..n)
            .map(|_| {
                walk = 0.999 * walk + noise.next() * 0.02 * rms;
                noise.next() / 0.2887 * rms + walk
            })
            .collect()
    }

    /// Hum: `mains` and the harmonics given, each (number, rms), each with a phase of its own.
    pub fn hum(n: usize, rate: f64, mains: f64, lines: &[(usize, f64)]) -> Vec<f64> {
        (0..n)
            .map(|i| {
                let t = i as f64 / rate;
                lines.iter().map(|&(h, rms)| rms * std::f64::consts::SQRT_2 * (2.0 * std::f64::consts::PI * h as f64 * mains * t + h as f64).sin()).sum::<f64>()
            })
            .collect()
    }

    fn add(a: &[f64], b: &[f64]) -> Vec<f64> {
        a.iter().zip(b).map(|(x, y)| x + y).collect()
    }

    fn f32s(x: &[f64]) -> Vec<f32> {
        x.iter().map(|&v| v as f32).collect()
    }

    fn rms(x: &[f64]) -> f64 {
        (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1e-12).log10()
    }

    /// A ground-loop hum: the fundamental and its odd harmonics strongest, from −50 to −70 dBFS (rms).
    pub const BUZZ: [(usize, f64); 6] = [(1, 0.003), (2, 0.0008), (3, 0.0016), (4, 0.0004), (5, 0.0009), (7, 0.0005)];

    #[test]
    fn hum_is_found_at_its_frequencies_and_a_clean_room_has_none() {
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let n = (5.0 * r) as usize;
            let quiet = room(n, 0.0003, 7);
            // A clean room (−70 dBFS noise with rumble): no hum.
            let clean = detect(&f32s(&quiet), rate);
            assert_eq!(clean, Hum::default(), "{rate} Hz");
            for (mains, actual) in [(50.0, 50.12), (60.0, 59.9)] {
                let h = detect(&f32s(&add(&quiet, &hum(n, r, actual, &BUZZ))), rate);
                let got = h.mains_hz.unwrap_or(0.0);
                assert!((got - actual).abs() < 0.03, "{rate} Hz, {mains} Hz mains at {actual}: measured {got}");
                let numbers: Vec<usize> = h.lines.iter().map(|l| l.harmonic).collect();
                assert_eq!(numbers, BUZZ.iter().map(|b| b.0).collect::<Vec<_>>(), "{rate} Hz, {mains} Hz: {h:?}");
                assert!(h.lines.iter().all(|l| (l.hz - l.harmonic as f64 * actual).abs() < 0.03 * l.harmonic as f64), "{h:?}");
                // Each line's level, within the 1.5 dB a tone between bands can lose.
                for (l, (_, rms)) in h.lines.iter().zip(BUZZ) {
                    assert!((l.level_db - db(rms)).abs() < 1.5, "{rate} Hz, harmonic {}: {:.1} dB, made at {:.1}", l.harmonic, l.level_db, db(rms));
                }
                assert!(h.worth_removing(), "{h:?}");
            }
            // A fan's tone at 57 Hz and its double is neither mains.
            let fan = detect(&f32s(&add(&quiet, &hum(n, r, 57.0, &[(1, 0.003), (2, 0.001)]))), rate);
            assert_eq!(fan, Hum::default(), "{rate} Hz: {fan:?}");
            // A fundamental alone, if it stands well out of the bands beside it (20 dB), is hum; a faint one is not.
            // The bands are narrow, so even a −88 dBFS line stands that far out of −70 dBFS room noise.
            let alone = detect(&f32s(&add(&quiet, &hum(n, r, 60.0, &[(1, 0.00004)]))), rate);
            assert_eq!(alone.lines.len(), 1, "{alone:?}");
            let faint = detect(&f32s(&add(&quiet, &hum(n, r, 60.0, &[(1, 0.000005)]))), rate);
            assert_eq!(faint, Hum::default(), "{faint:?}");
        }
    }

    #[test]
    fn how_faint_a_hum_is_found_and_how_short_a_room_tone() {
        let rate = 48000u32;
        let r = rate as f64;
        // Against −70 dBFS room noise, lines from −90 dBFS rms are found: well under what a person hears in it.
        let n = (5.0 * r) as usize;
        let quiet = room(n, 0.0003, 9);
        let faint: Vec<(usize, f64)> = vec![(2, 0.00003), (3, 0.00003), (5, 0.00003)];
        let h = detect(&f32s(&add(&quiet, &hum(n, r, 60.0, &faint))), rate);
        assert_eq!(h.lines.len(), 3, "{h:?}");
        // Found, but far too quiet to be worth a notch (−85 dBFS for the three together): nothing runs.
        assert!((h.level_db() - db(0.00003 * 3f64.sqrt())).abs() < 1.5, "{:.1}", h.level_db());
        assert!(!h.worth_removing() && Notches::new(&h, rate).is_none(), "{h:?}");
        // From one second of room tone, and from half a second (one frame), the buzz is still found.
        for s in [1.0, 0.5] {
            let m = (s * r) as usize;
            let h = detect(&f32s(&add(&room(m, 0.0003, 11), &hum(m, r, 60.0, &BUZZ))), rate);
            assert!(h.mains_hz.is_some_and(|f| (f - 60.0).abs() < 0.2) && h.lines.len() >= 4, "{s} s: {h:?}");
        }
    }

    #[test]
    fn the_notches_take_out_the_hum_and_leave_the_voice() {
        for rate in [44100u32, 48000] {
            let r = rate as f64;
            let n = (5.0 * r) as usize;
            let buzz = hum(n, r, 59.9, &BUZZ);
            let found = detect(&f32s(&add(&room(n, 0.0003, 13), &buzz)), rate);
            // The hum itself, through the notches, after they settle (the first second): each line down by more
            // than 30 dB.
            let mut notches = Notches::new(&found, rate).unwrap();
            let left: Vec<f64> = buzz.iter().map(|&v| notches.run(v)).collect();
            let settled = rate as usize;
            for &(h, level) in &BUZZ {
                let one = hum(n, r, 59.9, &[(h, level)]);
                let mut alone = Notches::new(&found, rate).unwrap();
                let out: Vec<f64> = one.iter().map(|&v| alone.run(v)).collect();
                let cut = db(rms(&one[settled..])) - db(rms(&out[settled..]));
                assert!(cut > 30.0, "{rate} Hz: harmonic {h} only {cut:.1} dB down");
            }
            assert!(db(rms(&buzz[settled..])) - db(rms(&left[settled..])) > 30.0);
            // A voice (vowels at several pitches, some with harmonics right on a hum line) loses almost nothing.
            let mut voice = Vec::new();
            for f0 in [85.0, 100.0, 120.0, 150.0, 180.0, 220.0] {
                voice.extend(vowel((0.4 * r) as usize, r, f0, 0.3));
            }
            let mut v = Notches::new(&found, rate).unwrap();
            let out: Vec<f64> = voice.iter().map(|&x| v.run(x)).collect();
            let change = db(rms(&out)) - db(rms(&voice));
            assert!(change.abs() < 0.3, "{rate} Hz: the voice changed by {change:.2} dB");
            // A voice gliding in pitch, as speech does (100 to 200 Hz and back over two seconds, 20 harmonics falling
            // away as 1/n): its harmonics sweep through the notches, and it loses about the share of its sound the
            // notches cover (six of 4 Hz in 60 to 420 Hz, where it is strongest): under 0.5 dB.
            let mut phase = 0.0;
            let glide: Vec<f64> = (0..(2.0 * r) as usize)
                .map(|i| {
                    let t = i as f64 / r;
                    phase += 2.0 * std::f64::consts::PI * (150.0 - 50.0 * (std::f64::consts::PI * t).cos()) / r;
                    0.1 * (1..=20).map(|h| (h as f64 * phase).sin() / h as f64).sum::<f64>()
                })
                .collect();
            let mut g = Notches::new(&found, rate).unwrap();
            let out: Vec<f64> = glide.iter().map(|&x| g.run(x)).collect();
            let change = db(rms(&out)) - db(rms(&glide));
            eprintln!("{rate} Hz: steady vowels changed by {:.2} dB, the gliding voice by {change:.2} dB", db(rms(&{ let mut v = Notches::new(&found, rate).unwrap(); voice.iter().map(|&x| v.run(x)).collect::<Vec<f64>>() })) - db(rms(&voice)));
            assert!(change.abs() < 0.5, "{rate} Hz: the gliding voice changed by {change:.3} dB");
        }
    }

    #[test]
    fn with_no_hum_there_is_nothing_to_run() {
        assert!(Notches::new(&Hum::default(), 48000).is_none());
        assert!(detect(&[], 48000).lines.is_empty());
        // Digital silence is no hum either.
        assert_eq!(detect(&vec![0.0; 48000], 48000), Hum::default());
    }
}
