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

/// The same conversion for one channel, a stretch at a time, for audio too long to hold at once. The total length
/// is known in advance, so the output has exactly round(total × to / from) frames, aligned with the input.
pub struct Stream {
    r: Option<FftFixedIn<f64>>,
    input: Vec<f64>,
    skip: usize,
    wanted: u64,
    given: u64,
}

impl Stream {
    pub fn new(from: u32, to: u32, total_frames: u64) -> Result<Self, String> {
        let wanted = (total_frames as f64 * to as f64 / from as f64).round() as u64;
        if from == to {
            return Ok(Self { r: None, input: Vec::new(), skip: 0, wanted, given: 0 });
        }
        let r = FftFixedIn::<f64>::new(from as usize, to as usize, 1024, 2, 1).map_err(|e| e.to_string())?;
        let skip = r.output_delay();
        Ok(Self { r: Some(r), input: Vec::new(), skip, wanted, given: 0 })
    }

    fn give(&mut self, block: &[f64], out: &mut Vec<f32>) {
        let mut b = block;
        let s = self.skip.min(b.len());
        self.skip -= s;
        b = &b[s..];
        let room = (self.wanted - self.given) as usize;
        let b = &b[..b.len().min(room)];
        out.extend(b.iter().map(|&x| x as f32));
        self.given += b.len() as u64;
    }

    /// Converts the next stretch, appending what is ready to `out`.
    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) -> Result<(), String> {
        let Some(r) = self.r.as_mut() else {
            let room = (self.wanted - self.given) as usize;
            let s = &samples[..samples.len().min(room)];
            out.extend_from_slice(s);
            self.given += s.len() as u64;
            return Ok(());
        };
        self.input.extend(samples.iter().map(|&x| x as f64));
        let mut pos = 0;
        let mut blocks = Vec::new();
        loop {
            let need = r.input_frames_next();
            if self.input.len() - pos < need {
                break;
            }
            let b = r.process(&[&self.input[pos..pos + need]], None).map_err(|e| e.to_string())?;
            blocks.push(b.into_iter().next().unwrap_or_default());
            pos += need;
        }
        self.input.drain(..pos);
        for b in blocks {
            self.give(&b, out);
        }
        Ok(())
    }

    /// The rest, up to the exact length.
    pub fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), String> {
        let Some(r) = self.r.as_mut() else { return Ok(()) };
        let mut blocks = Vec::new();
        if !self.input.is_empty() {
            let b = r.process_partial(Some(&[&self.input[..]]), None).map_err(|e| e.to_string())?;
            blocks.push(b.into_iter().next().unwrap_or_default());
            self.input.clear();
        }
        for b in blocks {
            self.give(&b, out);
        }
        while self.given < self.wanted {
            let r = self.r.as_mut().unwrap();
            let b = r.process_partial::<&[f64]>(None, None).map_err(|e| e.to_string())?;
            let b = b.into_iter().next().unwrap_or_default();
            if b.is_empty() {
                break;
            }
            self.give(&b, out);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure;

    #[test]
    fn streaming_gives_the_same_as_all_at_once() {
        let s: Vec<f32> = (0..48000 * 2 + 777).map(|i| (0.3 * (i as f64 * 0.013).sin() + 0.1 * (i as f64 * 0.31).sin()) as f32).collect();
        let whole = resample(&s, 1, 48000, 44100).unwrap();
        let mut st = Stream::new(48000, 44100, s.len() as u64).unwrap();
        let mut out = Vec::new();
        for chunk in s.chunks(5000) {
            st.push(chunk, &mut out).unwrap();
        }
        st.finish(&mut out).unwrap();
        assert_eq!(out.len(), whole.len());
        let worst = out.iter().zip(&whole).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(worst < 1e-5, "differs by {worst}");
    }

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
