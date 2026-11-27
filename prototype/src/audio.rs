//! The Windows audio path (checklist 0.04) and a crash-safe capture (0.05).
//!
//! The shape is the one the recorder will use (proposal, "Capture and playback"): the device's callback only copies
//! one channel into a preallocated lock-free ring buffer; a separate writer drains it to a SafeWavWriter. No file
//! I/O, allocation or locking happens in the callback. Overruns (the ring buffer full) and device errors are counted
//! and reported, not hidden.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use narrate_core::{measure, wav};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the header is brought up to date, and how often the disk is asked to store everything.
const CHECKPOINT: Duration = Duration::from_secs(1);
const SYNC: Duration = Duration::from_secs(5);
/// How long the writer waits when the ring buffer is empty.
const WRITER_POLL: Duration = Duration::from_millis(20);
/// Ring buffer length, in seconds of audio: room for the writer to stall (a slow disk) without losing audio.
const RING_SECONDS: usize = 10;

pub struct RecordRequest {
    pub out: PathBuf,
    pub seconds: f64,
    pub device: String,
    pub channel: usize,
    pub bits: u16,
    pub synth: bool,
    pub progress: bool,
}

#[derive(serde::Serialize)]
pub struct RecordSummary {
    file: String,
    source: String,
    /// What the device gave: its rate, channel count and sample format.
    device_format: String,
    /// What was written: one channel at the device's own rate.
    written_format: wav::WavFormat,
    channel_kept: usize,
    frames: u64,
    seconds: f64,
    overrun_samples: u64,
    /// The device reported an error (for example it was unplugged); the take ends where the audio stopped.
    interrupted: Option<String>,
    rms_db: f64,
    sample_peak_db: f64,
    /// Samples at or above full scale (clipping at the input).
    clipped_samples: u64,
}

/// The generated signal used by --synth: a 440 Hz sine at half scale, a pure function of the sample index, so a
/// recovered file can be compared with what should be there sample by sample.
pub fn synth_sample(n: u64, rate: u32) -> f32 {
    (0.5 * (std::f64::consts::TAU * 440.0 * n as f64 / rate as f64).sin()) as f32
}
pub const SYNTH_RATE: u32 = 44100;

fn find_device(host: &cpal::Host, name: &str, input: bool) -> Result<cpal::Device, String> {
    if name.eq_ignore_ascii_case("default") {
        let d = if input { host.default_input_device() } else { host.default_output_device() };
        return d.ok_or_else(|| format!("this computer has no default {}", if input { "input" } else { "output" }));
    }
    let wanted = name.to_lowercase();
    let mut devices = if input { host.input_devices() } else { host.output_devices() }.map_err(|e| e.to_string())?;
    devices
        .find(|d| d.name().map(|n| n.to_lowercase().contains(&wanted)).unwrap_or(false))
        .ok_or_else(|| format!("no {} device has '{name}' in its name (run 'devices' to list them)", if input { "input" } else { "output" }))
}

pub fn list_devices() -> Result<(), String> {
    for id in cpal::available_hosts() {
        let host = cpal::host_from_id(id).map_err(|e| e.to_string())?;
        println!("Host: {}", id.name());
        let di = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
        let dout = host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default();
        for (label, input) in [("Inputs", true), ("Outputs", false)] {
            println!("  {label}:");
            let devices = if input { host.input_devices() } else { host.output_devices() }.map_err(|e| e.to_string())?;
            for d in devices {
                let name = d.name().unwrap_or_else(|_| "(no name)".into());
                let is_default = if input { name == di } else { name == dout };
                let default_cfg = if input { d.default_input_config() } else { d.default_output_config() };
                let cfg = match default_cfg {
                    Ok(c) => format!("{} Hz, {} ch, {:?}", c.sample_rate().0, c.channels(), c.sample_format()),
                    Err(e) => format!("no default format ({e})"),
                };
                println!("    {}{name}\n        default: {cfg}", if is_default { "* " } else { "  " });
                let ranges: Vec<String> = match if input { d.supported_input_configs().map(|i| i.collect::<Vec<_>>()) } else { d.supported_output_configs().map(|i| i.collect::<Vec<_>>()) } {
                    Ok(v) => v
                        .iter()
                        .map(|r| {
                            let (lo, hi) = (r.min_sample_rate().0, r.max_sample_rate().0);
                            let rate = if lo == hi { format!("{lo}") } else { format!("{lo}-{hi}") };
                            format!("{rate} Hz {} ch {:?}", r.channels(), r.sample_format())
                        })
                        .collect(),
                    Err(e) => vec![format!("({e})")],
                };
                println!("        supports: {}", ranges.join("; "));
            }
        }
    }
    println!("\n* = the Windows default device");
    Ok(())
}

struct Capture {
    rate: u32,
    source: String,
    device_format: String,
    _stream: Option<cpal::Stream>,
    synth_stop: Option<Arc<AtomicBool>>,
}

fn build_input<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channel: usize,
    mut producer: rtrb::Producer<f32>,
    overruns: Arc<AtomicU64>,
    error: Arc<std::sync::Mutex<Option<String>>>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                // Real-time: copy one channel, count what does not fit. Nothing else.
                for frame in data.chunks_exact(channels) {
                    if producer.push(frame[channel].to_sample::<f32>()).is_err() {
                        overruns.fetch_add(1, Ordering::Relaxed);
                    }
                }
            },
            move |e| {
                if let Ok(mut slot) = error.lock() {
                    slot.get_or_insert_with(|| e.to_string());
                }
                failed.store(true, Ordering::SeqCst);
            },
            None,
        )
        .map_err(|e| format!("could not open the input: {e}"))
}

pub fn record(req: &RecordRequest) -> Result<RecordSummary, String> {
    let overruns = Arc::new(AtomicU64::new(0));
    let error = Arc::new(std::sync::Mutex::new(None::<String>));
    let failed = Arc::new(AtomicBool::new(false));

    let (capture, mut consumer) = if req.synth {
        let (mut producer, consumer) = rtrb::RingBuffer::<f32>::new(SYNTH_RATE as usize * RING_SECONDS);
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let overruns2 = overruns.clone();
        // Paced like a device: every 10 ms, push the samples due by now.
        std::thread::spawn(move || {
            let start = Instant::now();
            let mut n = 0u64;
            while !stop2.load(Ordering::Relaxed) {
                let due = (start.elapsed().as_secs_f64() * SYNTH_RATE as f64) as u64;
                while n < due {
                    if producer.push(synth_sample(n, SYNTH_RATE)).is_err() {
                        overruns2.fetch_add(1, Ordering::Relaxed);
                    }
                    n += 1;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let cap = Capture {
            rate: SYNTH_RATE,
            source: "generated 440 Hz tone (--synth)".into(),
            device_format: format!("{SYNTH_RATE} Hz, 1 ch, F32 (generated)"),
            _stream: None,
            synth_stop: Some(stop),
        };
        (cap, consumer)
    } else {
        let host = cpal::default_host();
        let device = find_device(&host, &req.device, true)?;
        let name = device.name().unwrap_or_default();
        let supported = device.default_input_config().map_err(|e| format!("{name}: no usable input format: {e}"))?;
        let rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;
        if req.channel >= channels {
            return Err(format!("{name} has {channels} channel(s); --channel {} does not exist", req.channel + 1));
        }
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(rate as usize * RING_SECONDS);
        let config: cpal::StreamConfig = supported.config();
        let (o, e, f) = (overruns.clone(), error.clone(), failed.clone());
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_input::<f32>(&device, &config, req.channel, producer, o, e, f),
            SampleFormat::I16 => build_input::<i16>(&device, &config, req.channel, producer, o, e, f),
            SampleFormat::I32 => build_input::<i32>(&device, &config, req.channel, producer, o, e, f),
            SampleFormat::U16 => build_input::<u16>(&device, &config, req.channel, producer, o, e, f),
            other => Err(format!("{name} delivers {other:?} samples, which this prototype does not read")),
        }?;
        stream.play().map_err(|e| format!("could not start {name}: {e}"))?;
        let cap = Capture {
            rate,
            source: format!("{} / {name}", host.id().name()),
            device_format: format!("{rate} Hz, {channels} ch, {:?}", supported.sample_format()),
            _stream: Some(stream),
            synth_stop: None,
        };
        (cap, consumer)
    };

    let format = wav::WavFormat::pcm(capture.rate, 1, req.bits);
    let mut writer = wav::SafeWavWriter::create(&req.out, format).map_err(|e| format!("could not create {}: {e}", req.out.display()))?;
    let target = (req.seconds * capture.rate as f64).round() as u64;
    let mut buf: Vec<f32> = Vec::with_capacity(capture.rate as usize);
    let (mut sum_sq, mut peak, mut clipped) = (0.0f64, 0.0f64, 0u64);
    let mut last_checkpoint = Instant::now();
    let mut last_sync = Instant::now();
    let stdout = std::io::stdout();

    while writer.frames() < target {
        if failed.load(Ordering::SeqCst) {
            break;
        }
        let available = consumer.slots().min((target - writer.frames()) as usize);
        if available == 0 {
            std::thread::sleep(WRITER_POLL);
            continue;
        }
        let chunk = consumer.read_chunk(available).expect("slots were counted");
        let (a, b) = chunk.as_slices();
        buf.clear();
        buf.extend_from_slice(a);
        buf.extend_from_slice(b);
        chunk.commit_all();
        for &x in &buf {
            let x = x as f64;
            sum_sq += x * x;
            peak = peak.max(x.abs());
            if x.abs() >= 1.0 {
                clipped += 1;
            }
        }
        writer.write(&buf).map_err(|e| format!("writing the take failed (disk full?): {e}"))?;
        if req.progress {
            let mut l = stdout.lock();
            let _ = writeln!(l, "written {}", writer.frames());
            let _ = l.flush();
        }
        if last_checkpoint.elapsed() >= CHECKPOINT {
            writer.checkpoint().map_err(|e| e.to_string())?;
            last_checkpoint = Instant::now();
        }
        if last_sync.elapsed() >= SYNC {
            writer.sync().map_err(|e| e.to_string())?;
            last_sync = Instant::now();
        }
    }
    if let Some(stop) = &capture.synth_stop {
        stop.store(true, Ordering::Relaxed);
    }
    drop(capture._stream);
    let frames = writer.finish().map_err(|e| e.to_string())?;
    let interrupted = error.lock().ok().and_then(|e| e.clone());
    Ok(RecordSummary {
        file: req.out.display().to_string(),
        source: capture.source,
        device_format: capture.device_format,
        written_format: format,
        channel_kept: req.channel + 1,
        frames,
        seconds: frames as f64 / capture.rate as f64,
        overrun_samples: overruns.load(Ordering::Relaxed),
        interrupted,
        rms_db: if frames == 0 { measure::FLOOR_DB } else { measure::to_db((sum_sq / frames as f64).sqrt()) },
        sample_peak_db: measure::to_db(peak),
        clipped_samples: clipped,
    })
}

fn build_output<T>(device: &cpal::Device, config: &cpal::StreamConfig, audio: Arc<Vec<f32>>, src_ch: usize, pos: Arc<AtomicU64>) -> Result<cpal::Stream, String>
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
                        let x = if p < frames { audio[p * src_ch + if src_ch == 1 { 0 } else { c.min(src_ch - 1) }] } else { 0.0 };
                        *s = T::from_sample(x);
                    }
                    p += 1;
                }
                pos.store(p as u64, Ordering::Relaxed);
            },
            |e| eprintln!("playback error: {e}"),
            None,
        )
        .map_err(|e| format!("could not open the output: {e}"))
}

pub fn play(path: &std::path::Path, device_name: &str) -> Result<(), String> {
    let w = wav::read(path).map_err(|e| e.to_string())?;
    let host = cpal::default_host();
    let device = find_device(&host, device_name, false)?;
    let name = device.name().unwrap_or_default();
    let supported = device.default_output_config().map_err(|e| format!("{name}: no usable output format: {e}"))?;
    let out_rate = supported.sample_rate().0;
    let src_ch = w.format.channels as usize;
    let samples = if w.format.sample_rate != out_rate {
        println!("Converting {} Hz to the output's {} Hz for playback (the file is not changed).", w.format.sample_rate, out_rate);
        narrate_core::resample::resample(&w.samples, src_ch, w.format.sample_rate, out_rate)?
    } else {
        w.samples
    };
    let frames = samples.len() / src_ch;
    println!("Playing {} ({:.1} s) on {name}, {} Hz {} ch {:?}", path.display(), frames as f64 / out_rate as f64, out_rate, supported.channels(), supported.sample_format());
    let audio = Arc::new(samples);
    let pos = Arc::new(AtomicU64::new(0));
    let config: cpal::StreamConfig = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build_output::<f32>(&device, &config, audio, src_ch, pos.clone()),
        SampleFormat::I16 => build_output::<i16>(&device, &config, audio, src_ch, pos.clone()),
        SampleFormat::I32 => build_output::<i32>(&device, &config, audio, src_ch, pos.clone()),
        SampleFormat::U16 => build_output::<u16>(&device, &config, audio, src_ch, pos.clone()),
        other => Err(format!("{name} wants {other:?} samples, which this prototype does not write")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    while (pos.load(Ordering::Relaxed) as usize) < frames {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}
