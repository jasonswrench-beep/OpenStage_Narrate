//! Level measurements, as far as Phase 00 needs them (comparing a WAV with the MP3 made from it).
//!
//! Convention, provisional until checklist item 1.03 fixes it: decibels relative to full scale, where a signal whose
//! samples are all ±1.0 measures 0 dB. So a full-scale sine wave measures −3.01 dB RMS and 0 dBFS peak. RMS is over
//! every sample of every channel together. Sample peak is the largest absolute sample; it is not true peak.
//! Values are unrounded; round only for display.

/// Silence measures this, rather than minus infinity, so results stay comparable and serialisable.
pub const FLOOR_DB: f64 = -200.0;

pub fn to_db(linear: f64) -> f64 {
    if linear <= 0.0 {
        FLOOR_DB
    } else {
        (20.0 * linear.log10()).max(FLOOR_DB)
    }
}

/// Whole-signal RMS in dB (see the module's convention).
pub fn rms_db(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return FLOOR_DB;
    }
    let sum: f64 = samples.iter().map(|&x| (x as f64) * (x as f64)).sum();
    to_db((sum / samples.len() as f64).sqrt())
}

/// Largest absolute sample, in dBFS.
pub fn sample_peak_db(samples: &[f32]) -> f64 {
    to_db(samples.iter().fold(0.0f64, |m, &x| m.max((x as f64).abs())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_sine_is_minus_three() {
        let s: Vec<f32> = (0..44100).map(|i| (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / 44100.0).sin() as f32).collect();
        assert!((rms_db(&s) + 3.0103).abs() < 0.001, "{}", rms_db(&s));
        assert!(sample_peak_db(&s).abs() < 0.001);
    }

    #[test]
    fn silence_is_the_floor() {
        assert_eq!(rms_db(&[0.0; 10]), FLOOR_DB);
        assert_eq!(sample_peak_db(&[]), FLOOR_DB);
    }
}
