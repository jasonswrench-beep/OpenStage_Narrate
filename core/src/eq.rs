//! Equalisation (checklist 7b.08): a few bands of shelves and peaks, shared by a mastering preset's EQ stage and a
//! pickup's tone match (`tonematch.rs`). Each band is one second-order filter from the Audio EQ Cookbook (R.
//! Bristow-Johnson), run in transposed direct form II. A band at 0 dB is no filter at all, so bands that change
//! nothing leave the audio exactly as it was.

use crate::project::model::{EqBand, EqShape};

/// The most bands a preset or a match has: "a few".
pub const MAX_BANDS: usize = 5;
/// The most a band raises or lowers, in dB.
pub const MAX_GAIN_DB: f64 = 15.0;
/// A shelf's slope, as a Q.
const SHELF_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Whether bands are in range, with the problem in words if not.
pub fn check(bands: &[EqBand]) -> Result<(), String> {
    if bands.len() > MAX_BANDS {
        return Err(format!("the equalisation has at most {MAX_BANDS} bands"));
    }
    for (i, b) in bands.iter().enumerate() {
        let n = i + 1;
        if !(b.hz.is_finite() && (20.0..=20000.0).contains(&b.hz)) {
            return Err(format!("band {n}'s frequency must be from 20 to 20000 Hz"));
        }
        if !(b.gain_db.is_finite() && b.gain_db.abs() <= MAX_GAIN_DB) {
            return Err(format!("band {n}'s gain must be from −{MAX_GAIN_DB} to +{MAX_GAIN_DB} dB"));
        }
        if b.shape == EqShape::Peak && !(b.q.is_finite() && (0.3..=10.0).contains(&b.q)) {
            return Err(format!("band {n}'s width (Q) must be from 0.3 to 10"));
        }
    }
    Ok(())
}

/// One band's filter: normalised coefficients (b0, b1, b2, a1, a2) and its state.
#[derive(Debug, Clone)]
struct Biquad {
    c: [f64; 5],
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.c;
        let y = b0 * x + self.z1;
        self.z1 = b1 * x - a1 * y + self.z2;
        self.z2 = b2 * x - a2 * y;
        y
    }
}

/// A band's coefficients at a rate (its frequency kept under 0.45 of the rate), or None when it changes nothing.
fn coefficients(b: &EqBand, rate: u32) -> Option<[f64; 5]> {
    if b.gain_db == 0.0 {
        return None;
    }
    let f = b.hz.min(0.45 * rate as f64);
    let a = 10f64.powf(b.gain_db / 40.0);
    let w = 2.0 * std::f64::consts::PI * f / rate as f64;
    let (sin, cos) = w.sin_cos();
    let q = if b.shape == EqShape::Peak { b.q } else { SHELF_Q };
    let alpha = sin / (2.0 * q);
    let sq = 2.0 * a.sqrt() * alpha;
    let (b0, b1, b2, a0, a1, a2) = match b.shape {
        EqShape::Peak => (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a),
        EqShape::LowShelf => (
            a * ((a + 1.0) - (a - 1.0) * cos + sq),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - sq),
            (a + 1.0) + (a - 1.0) * cos + sq,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - sq,
        ),
        EqShape::HighShelf => (
            a * ((a + 1.0) + (a - 1.0) * cos + sq),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - sq),
            (a + 1.0) - (a - 1.0) * cos + sq,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - sq,
        ),
    };
    Some([b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0])
}

/// The bands' combined response at `hz`, in dB.
pub fn response_db(bands: &[EqBand], hz: f64, rate: u32) -> f64 {
    let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
    bands
        .iter()
        .filter_map(|b| coefficients(b, rate))
        .map(|[b0, b1, b2, a1, a2]| {
            // |H(e^jw)|² from the numerator and denominator polynomials.
            let mag = |c0: f64, c1: f64, c2: f64| {
                let re = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
                let im = -c1 * w.sin() - c2 * (2.0 * w).sin();
                re * re + im * im
            };
            10.0 * (mag(b0, b1, b2) / mag(1.0, a1, a2)).log10()
        })
        .sum()
}

/// The bands as filters at a rate, ready to run from silence.
#[derive(Debug, Clone)]
pub struct Eq {
    filters: Vec<Biquad>,
}

impl Eq {
    /// None when no band changes anything, so nothing runs.
    pub fn new(bands: &[EqBand], rate: u32) -> Option<Self> {
        let filters: Vec<Biquad> = bands.iter().filter_map(|b| coefficients(b, rate)).map(|c| Biquad { c, z1: 0.0, z2: 0.0 }).collect();
        (!filters.is_empty()).then_some(Self { filters })
    }

    pub fn run(&mut self, x: f64) -> f64 {
        self.filters.iter_mut().fold(x, |y, f| f.run(y))
    }
}

/// Bands in words, for the window and the records: "low shelf 150 Hz +2.0 dB, peak 2800 Hz −1.5 dB".
pub fn words(bands: &[EqBand]) -> String {
    bands
        .iter()
        .map(|b| {
            let shape = match b.shape {
                EqShape::LowShelf => "low shelf",
                EqShape::Peak => "peak",
                EqShape::HighShelf => "high shelf",
            };
            let sign = if b.gain_db < 0.0 { "−" } else { "+" };
            format!("{shape} {} Hz {sign}{:.1} dB", b.hz.round(), b.gain_db.abs())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(shape: EqShape, hz: f64, gain_db: f64) -> EqBand {
        EqBand { shape, hz, gain_db, q: 1.0 }
    }

    /// The level of a steady sine through the bands, measured after they settle, in dB against the input.
    fn through(bands: &[EqBand], hz: f64, rate: u32) -> f64 {
        let mut e = Eq::new(bands, rate).unwrap();
        let n = rate as usize;
        let y: Vec<f64> = (0..n).map(|i| e.run((2.0 * std::f64::consts::PI * hz * i as f64 / rate as f64).sin())).collect();
        let tail = &y[n / 2..];
        10.0 * (tail.iter().map(|v| v * v).sum::<f64>() / tail.len() as f64 / 0.5).log10()
    }

    #[test]
    fn each_shape_does_what_it_says_and_the_response_agrees_with_the_filter() {
        for rate in [44100, 48000] {
            let peak = [band(EqShape::Peak, 1000.0, 6.0)];
            assert!((through(&peak, 1000.0, rate) - 6.0).abs() < 0.05);
            assert!(through(&peak, 100.0, rate).abs() < 0.2 && through(&peak, 10000.0, rate).abs() < 0.2);
            let low = [band(EqShape::LowShelf, 150.0, -4.0)];
            assert!((through(&low, 40.0, rate) + 4.0).abs() < 0.2, "{}", through(&low, 40.0, rate));
            assert!(through(&low, 2000.0, rate).abs() < 0.1);
            let high = [band(EqShape::HighShelf, 6000.0, 3.0)];
            assert!((through(&high, 15000.0, rate) - 3.0).abs() < 0.3, "{}", through(&high, 15000.0, rate));
            assert!(through(&high, 300.0, rate).abs() < 0.05);
            let all = [low[0].clone(), peak[0].clone(), high[0].clone()];
            for hz in [60.0, 150.0, 400.0, 1000.0, 3000.0, 8000.0] {
                assert!((through(&all, hz, rate) - response_db(&all, hz, rate)).abs() < 0.05, "{hz} Hz");
            }
        }
    }

    #[test]
    fn bands_at_nothing_run_nothing_and_settings_are_checked() {
        assert!(Eq::new(&[], 48000).is_none());
        assert!(Eq::new(&[band(EqShape::Peak, 1000.0, 0.0)], 48000).is_none());
        assert_eq!(response_db(&[band(EqShape::Peak, 1000.0, 0.0)], 1000.0, 48000), 0.0);
        assert!(check(&[band(EqShape::Peak, 1000.0, 3.0)]).is_ok());
        assert!(check(&vec![band(EqShape::Peak, 1000.0, 3.0); 6]).unwrap_err().contains("at most 5"));
        assert!(check(&[band(EqShape::Peak, 10.0, 3.0)]).unwrap_err().contains("frequency"));
        assert!(check(&[band(EqShape::Peak, 1000.0, 16.0)]).unwrap_err().contains("gain"));
        assert!(check(&[EqBand { q: 0.1, ..band(EqShape::Peak, 1000.0, 3.0) }]).unwrap_err().contains("width"));
        assert!(check(&[EqBand { q: 0.1, ..band(EqShape::LowShelf, 100.0, 3.0) }]).is_ok(), "a shelf's Q is not used");
        assert_eq!(words(&[band(EqShape::LowShelf, 150.0, 2.0), band(EqShape::Peak, 2800.0, -1.5)]), "low shelf 150 Hz +2.0 dB, peak 2800 Hz −1.5 dB");
    }
}
