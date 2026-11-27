//! Offline sample-rate conversion with rubato's FFT resampler (synchronous, fixed ratio). This is how a capture made
//! at the device's rate (often 48 kHz in Windows shared mode) would be brought into a 44.1 kHz project, while the
//! original take stays as recorded.

use rubato::{FftFixedIn, Resampler};

/// Converts interleaved samples from one rate to another. The output has round(n × to / from) frames and is aligned
/// with the input (the resampler's own delay is removed).
pub fn resample(samples: &[f32], channels: usize, from: u32, to: u32) -> Result<Vec<f32>, String> {
    if from == to {
        return Ok(samples.to_vec());
    }
    let frames = samples.len() / channels;
    let mut planar: Vec<Vec<f64>> = vec![Vec::with_capacity(frames); channels];
    for f in samples.chunks_exact(channels) {
        for (c, &x) in f.iter().enumerate() {
            planar[c].push(x as f64);
        }
    }
    let mut r = FftFixedIn::<f64>::new(from as usize, to as usize, 1024, 2, channels).map_err(|e| e.to_string())?;
    let wanted = (frames as f64 * to as f64 / from as f64).round() as usize;
    let delay = r.output_delay();
    let mut out: Vec<Vec<f64>> = vec![Vec::with_capacity(wanted + delay + 4096); channels];
    let mut pos = 0;
    while pos < frames {
        let need = r.input_frames_next();
        let block = if pos + need <= frames {
            let chunk: Vec<&[f64]> = planar.iter().map(|p| &p[pos..pos + need]).collect();
            r.process(&chunk, None)
        } else {
            let chunk: Vec<&[f64]> = planar.iter().map(|p| &p[pos..]).collect();
            r.process_partial(Some(&chunk), None)
        }
        .map_err(|e| e.to_string())?;
        pos += need;
        for (c, b) in block.into_iter().enumerate() {
            out[c].extend(b);
        }
    }
    // Flush the filter's tail until there is enough output.
    while out[0].len() < wanted + delay {
        let block = r.process_partial::<&[f64]>(None, None).map_err(|e| e.to_string())?;
        for (c, b) in block.into_iter().enumerate() {
            out[c].extend(b);
        }
    }
    let mut inter = Vec::with_capacity(wanted * channels);
    for i in delay..delay + wanted {
        for ch in &out {
            inter.push(ch[i] as f32);
        }
    }
    Ok(inter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use narrate_core::measure;

    #[test]
    fn tone_keeps_its_level_and_length() {
        let s: Vec<f32> = (0..48000 * 3)
            .map(|i| (0.1 * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * 1000.0 * i as f64 / 48000.0).sin()) as f32)
            .collect();
        let out = resample(&s, 1, 48000, 44100).unwrap();
        assert_eq!(out.len(), 44100 * 3);
        // Ignore the edges, where the filter starts and stops.
        let mid = &out[4410..out.len() - 4410];
        assert!((measure::rms_db(mid) + 20.0).abs() < 0.05, "{}", measure::rms_db(mid));
        // Aligned: the converted tone is in phase with an ideal 1 kHz tone at 44.1 kHz.
        let i = 22050;
        let ideal = 0.1 * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * 1000.0 * i as f64 / 44100.0).sin();
        assert!((out[i] as f64 - ideal).abs() < 0.01, "{} vs {ideal}", out[i]);
    }
}
