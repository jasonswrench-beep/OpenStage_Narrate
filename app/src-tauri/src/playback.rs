// Listening to a finding's region, or a file from a point (checklist 2.03), and to takes in the booth (4.03). The
// audio is read and converted to the output's rate on a thread of its own, which owns the output stream; stopping or
// playing something else ends it. While playing it reports where it is (seconds in the file), so the booth can pause
// and carry on from the same place. Playback goes to the output only: it never reaches a recording.
//
// The editor (phase 05) plays rendered audio (`play_samples`): what the chapter sounds like with its edits, or with an
// edit being tried. Its place is also shared as a count of output frames, so a punch-in can line its cue up with the
// recording.

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct Player {
    stop: Mutex<Option<Arc<AtomicBool>>>,
    /// The output chosen in the booth, or none for the Windows default.
    pub output: Mutex<Option<String>>,
    /// Development builds: the drive scripts play silence through the output, so a test never makes a sound.
    pub silent: Arc<AtomicBool>,
}

/// What a running playback shares: output frames played so far, the output's rate, and whether it has started.
#[derive(Default)]
pub struct Progress {
    pub frames: AtomicU64,
    pub rate: AtomicU64,
    pub started: AtomicBool,
    /// Frames to play in all (at the output's rate), once known.
    pub total: AtomicU64,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackEvent {
    playing: bool,
    error: Option<String>,
    /// What is playing, as the caller named it (for the booth: the take's id; for the editor: "edit").
    tag: Option<String>,
    /// Where playback is, in seconds from the start of the file (for the editor: of the chapter).
    position: f64,
}

impl Player {
    pub fn stop(&self) {
        if let Some(s) = self.stop.lock().unwrap().take() {
            s.store(true, Ordering::Relaxed);
        }
    }

    pub fn play(&self, app: AppHandle, path: PathBuf, start: f64, end: f64) {
        self.play_tagged(app, path, start, end, None);
    }

    pub fn play_tagged(&self, app: AppHandle, path: PathBuf, start: f64, end: f64, tag: Option<String>) {
        self.spawn(app, start, 1.0, tag, move || {
            let clip = narrate_core::clip::read(&path, start, end)?;
            Ok((clip.samples, clip.channels.max(1) as usize, clip.sample_rate))
        });
    }

    /// Plays mono audio made in memory (the editor's rendered chapter), reporting its place as `base` plus the
    /// seconds played. Returns its progress, for lining a recording up with it.
    pub fn play_samples(&self, app: AppHandle, samples: Vec<f32>, rate: u32, base: f64, tag: Option<String>) -> Arc<Progress> {
        self.spawn(app, base, 1.0, tag, move || Ok((samples, 1, rate)))
    }

    /// Plays audio already made faster or slower by `speed` (proof-listening), reporting its place in the original:
    /// `base` plus the seconds played times the speed.
    pub fn play_at_speed(&self, app: AppHandle, samples: Vec<f32>, rate: u32, base: f64, speed: f64, tag: Option<String>) -> Arc<Progress> {
        self.spawn(app, base, speed, tag, move || Ok((samples, 1, rate)))
    }

    fn spawn(&self, app: AppHandle, start: f64, speed: f64, tag: Option<String>, load: impl FnOnce() -> Result<(Vec<f32>, usize, u32), String> + Send + 'static) -> Arc<Progress> {
        self.stop();
        let stop = Arc::new(AtomicBool::new(false));
        *self.stop.lock().unwrap() = Some(stop.clone());
        let output = self.output.lock().unwrap().clone();
        let silent = self.silent.clone();
        let progress = Arc::new(Progress::default());
        let shared = progress.clone();
        std::thread::spawn(move || {
            let _ = app.emit("playback", PlaybackEvent { playing: true, error: None, tag: tag.clone(), position: start });
            let report = |at: f64| {
                let _ = app.emit("playback", PlaybackEvent { playing: true, error: None, tag: tag.clone(), position: at });
            };
            let result = load().and_then(|(samples, ch, rate)| run(Audio { samples, ch, rate, start, speed }, &stop, output.as_deref(), &silent, &shared, &report));
            let (at, error) = match result {
                Ok(at) => (at, None),
                Err(e) => (start, Some(e)),
            };
            let _ = app.emit("playback", PlaybackEvent { playing: false, error, tag: tag.clone(), position: at });
        });
        progress
    }
}

struct Audio {
    samples: Vec<f32>,
    ch: usize,
    rate: u32,
    start: f64,
    /// How much faster than recorded it plays (positions are reported in the original's seconds).
    speed: f64,
}

/// Plays and returns where it stopped (seconds from the start of what was given, plus `start`).
fn run(a: Audio, stop: &AtomicBool, output: Option<&str>, silent: &Arc<AtomicBool>, progress: &Arc<Progress>, report: &dyn Fn(f64)) -> Result<f64, String> {
    let device = crate::booth::output_device(output)?;
    let supported = device.default_output_config().map_err(|e| format!("The sound output cannot be used: {e}"))?;
    let out_rate = supported.sample_rate().0;
    let samples = narrate_core::resample::resample(&a.samples, a.ch, a.rate, out_rate)?;
    let frames = samples.len() / a.ch;
    progress.rate.store(out_rate as u64, Ordering::Relaxed);
    progress.total.store(frames as u64, Ordering::Relaxed);
    let audio = Arc::new(samples);
    let config: cpal::StreamConfig = supported.config();
    let (p, s, ch) = (progress.clone(), silent.clone(), a.ch);
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, audio, ch, p, s),
        SampleFormat::I16 => build::<i16>(&device, &config, audio, ch, p, s),
        SampleFormat::I32 => build::<i32>(&device, &config, audio, ch, p, s),
        SampleFormat::U16 => build::<u16>(&device, &config, audio, ch, p, s),
        other => Err(format!("The sound output wants {other:?} samples, which this program cannot give it.")),
    }?;
    stream.play().map_err(|e| format!("Playback could not start: {e}"))?;
    let pos = || progress.frames.load(Ordering::Relaxed) as usize;
    let at = || a.start + pos().min(frames) as f64 / out_rate as f64 * a.speed;
    let mut ticks = 0u32;
    while pos() < frames && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(10));
        ticks += 1;
        if ticks.is_multiple_of(12) {
            report(at());
        }
    }
    Ok(at())
}

fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, audio: Arc<Vec<f32>>, src_ch: usize, progress: Arc<Progress>, silent: Arc<AtomicBool>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let out_ch = config.channels as usize;
    let frames = audio.len() / src_ch;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let quiet = silent.load(Ordering::Relaxed);
                let mut p = progress.frames.load(Ordering::Relaxed) as usize;
                for frame in data.chunks_exact_mut(out_ch) {
                    for (c, s) in frame.iter_mut().enumerate() {
                        let x = if p < frames && !quiet { audio[p * src_ch + c.min(src_ch - 1)] } else { 0.0 };
                        *s = T::from_sample(x);
                    }
                    p += 1;
                }
                progress.frames.store(p as u64, Ordering::Relaxed);
                progress.started.store(true, Ordering::Relaxed);
            },
            |_| {},
            None,
        )
        .map_err(|e| format!("The sound output could not be opened: {e}"))
}
