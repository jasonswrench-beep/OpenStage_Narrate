//! Listening faster or slower without changing the voice's pitch (checklist 6.01), for proof-listening long
//! passages. WSOLA: the audio is cut into overlapping 40 ms pieces taken further apart (faster) or closer together
//! (slower) than they are laid down, each piece shifted by up to 8 ms to where it best continues the last one, then
//! faded together. Only for listening: nothing stretched is ever written into the book.

use std::f32::consts::PI;

/// The speeds offered for proof-listening.
pub const MIN_SPEED: f64 = 0.5;
pub const MAX_SPEED: f64 = 3.0;

/// `input` played `speed` times as fast (1.5: two thirds as long), at the same pitch.
pub fn stretch(input: &[f32], rate: u32, speed: f64) -> Vec<f32> {
    let speed = speed.clamp(MIN_SPEED, MAX_SPEED);
    let n = ((rate as f64 * 0.04) as usize).max(16) & !1;
    if (speed - 1.0).abs() < 1e-9 || input.len() < 2 * n {
        return input.to_vec();
    }
    let hs = n / 2;
    let ha = hs as f64 * speed;
    let tol = (rate as f64 * 0.008) as isize;
    let step = if rate >= 32_000 { 2 } else { 1 };
    // A periodic Hann window: at half overlap, neighbouring windows add up to exactly one.
    let w: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos()).collect();
    let out_len = (input.len() as f64 / speed) as usize;
    let mut out = vec![0f32; out_len + n];
    let last = (input.len() - n) as isize;
    let mut prev = 0usize;
    let mut k = 0usize;
    loop {
        let out_pos = k * hs;
        if out_pos >= out_len {
            break;
        }
        let nominal = ((k as f64 * ha).round() as isize).min(last);
        let pos = if k == 0 {
            0
        } else {
            // The piece that would naturally follow the last one, and the candidate most like it.
            let target = (prev + hs).min(last as usize);
            let mut best = (f32::MIN, nominal.clamp(0, last) as usize);
            for d in -tol..=tol {
                let cand = nominal + d;
                if cand < 0 || cand > last {
                    continue;
                }
                let c = cand as usize;
                let mut score = 0f32;
                for i in (0..hs).step_by(step) {
                    score += input[target + i] * input[c + i];
                }
                if score > best.0 {
                    best = (score, c);
                }
            }
            best.1
        };
        for i in 0..n {
            out[out_pos + i] += input[pos + i] * w[i];
        }
        prev = pos;
        k += 1;
    }
    // The first half-piece had no window before it to add up with; it fades in. Keep the length promised.
    out.truncate(out_len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize).map(|i| 0.5 * (2.0 * PI * hz * i as f32 / rate as f32).sin()).collect()
    }

    /// Frequency from upward zero crossings over the middle of a stretch.
    fn frequency(x: &[f32], rate: u32) -> f32 {
        let mid = &x[x.len() / 4..x.len() * 3 / 4];
        let ups = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f32 / (mid.len() as f32 / rate as f32)
    }

    fn rms(x: &[f32]) -> f32 {
        let mid = &x[x.len() / 4..x.len() * 3 / 4];
        (mid.iter().map(|v| v * v).sum::<f32>() / mid.len() as f32).sqrt()
    }

    #[test]
    fn faster_and_slower_keep_the_pitch_and_the_level() {
        let rate = 48_000;
        let x = tone(220.0, rate, 3.0);
        for speed in [0.75, 1.25, 1.5, 2.0] {
            let y = stretch(&x, rate, speed);
            assert_eq!(y.len(), (x.len() as f64 / speed) as usize, "{speed}: the length promised");
            let f = frequency(&y, rate);
            assert!((f - 220.0).abs() < 3.0, "{speed}: pitch {f} Hz");
            let level = rms(&y) / rms(&x);
            assert!((0.9..1.1).contains(&level), "{speed}: level {level}");
        }
        assert_eq!(stretch(&x, rate, 1.0), x, "normal speed is the audio itself");
    }

    /// Three minutes at 48 kHz, as proof-listening asks for at a time. Run in release:
    /// `cargo test --release -p narrate-core three_minutes -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn three_minutes_quickly() {
        let x = tone(220.0, 48_000, 180.0);
        let t = std::time::Instant::now();
        let y = stretch(&x, 48_000, 1.5);
        println!("three minutes at 1.5 times: {:?} for {} frames", t.elapsed(), y.len());
    }
}
