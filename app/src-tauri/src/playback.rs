// Listening to a finding's region, or a file from a point (checklist 2.03). The audio is read and converted to the
// output's rate on a thread of its own, which owns the output stream; stopping or playing something else ends it.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct Player {
    stop: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackEvent {
    playing: bool,
    error: Option<String>,
}

impl Player {
    pub fn stop(&self) {
        if let Some(s) = self.stop.lock().unwrap().take() {
            s.store(true, Ordering::Relaxed);
        }
    }

    pub fn play(&self, app: AppHandle, path: PathBuf, start: f64, end: f64) {
        self.stop();
        let stop = Arc::new(AtomicBool::new(false));
        *self.stop.lock().unwrap() = Some(stop.clone());
        std::thread::spawn(move || {
            let _ = app.emit("playback", PlaybackEvent { playing: true, error: None });
            let error = run(&path, start, end, &stop).err();
            let _ = app.emit("playback", PlaybackEvent { playing: false, error });
        });
    }
}

fn run(path: &std::path::Path, start: f64, end: f64, stop: &AtomicBool) -> Result<(), String> {
    let clip = narrate_core::clip::read(path, start, end)?;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("This computer has no sound output.")?;
    let supported = device.default_output_config().map_err(|e| format!("The sound output cannot be used: {e}"))?;
    let out_rate = supported.sample_rate().0;
    let ch = clip.channels.max(1) as usize;
    let samples = narrate_core::resample::resample(&clip.samples, ch, clip.sample_rate, out_rate)?;
    let frames = samples.len() / ch;
    let audio = Arc::new(samples);
    let pos = Arc::new(AtomicU64::new(0));
    let config: cpal::StreamConfig = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, audio, ch, pos.clone()),
        SampleFormat::I16 => build::<i16>(&device, &config, audio, ch, pos.clone()),
        SampleFormat::I32 => build::<i32>(&device, &config, audio, ch, pos.clone()),
        SampleFormat::U16 => build::<u16>(&device, &config, audio, ch, pos.clone()),
        other => Err(format!("The sound output wants {other:?} samples, which this program cannot give it.")),
    }?;
    stream.play().map_err(|e| format!("Playback could not start: {e}"))?;
    while (pos.load(Ordering::Relaxed) as usize) < frames && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    Ok(())
}

fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, audio: Arc<Vec<f32>>, src_ch: usize, pos: Arc<AtomicU64>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let out_ch = config.channels as usize;
    let frames = audio.len() / src_ch;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut p = pos.load(Ordering::Relaxed) as usize;
                for frame in data.chunks_exact_mut(out_ch) {
                    for (c, s) in frame.iter_mut().enumerate() {
                        let x = if p < frames { audio[p * src_ch + c.min(src_ch - 1)] } else { 0.0 };
                        *s = T::from_sample(x);
                    }
                    p += 1;
                }
                pos.store(p as u64, Ordering::Relaxed);
            },
            |_| {},
            None,
        )
        .map_err(|e| format!("The sound output could not be opened: {e}"))
}
