//! `record-take`: record a take into a book project from the command line, with the program's own recorder
//! (`narrate_core::record`) and a real input device, or the generated test signal (--synth). It is how the recorder
//! is tried on real hardware before the booth window exists (phase 04).
//!
//! The take is entered in the project before recording starts, so killing this process leaves a take the project
//! recovers when it is next opened. With --anchor-every N it places the next passage of the section every N seconds,
//! as a narrator pressing "next passage" would.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use narrate_core::project::model::{DeviceInfo, TakeKind};
use narrate_core::project::ops::Op;
use narrate_core::project::store::Project;
use narrate_core::project::takes::{self, NewTake};
use narrate_core::record::{CaptureInput, Recorder, TestSignal};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Request {
    pub project: PathBuf,
    pub section: Option<String>,
    pub room_tone: bool,
    pub seconds: f64,
    pub device: String,
    pub channel: u16,
    pub bits: u16,
    pub synth: bool,
    pub anchor_every: Option<f64>,
    pub progress: bool,
}

/// Held, not read: dropping it stops the input.
#[allow(dead_code)]
enum Source {
    Device(cpal::Stream),
    Synth(TestSignal),
}

fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, mut input: CaptureInput) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let fail = input.failure_handle();
    device
        .build_input_stream(config, move |data: &[T], _: &cpal::InputCallbackInfo| input.process(data, |x| x.to_sample::<f32>()), move |e| fail.fail(e.to_string()), None)
        .map_err(|e| format!("could not open the input: {e}"))
}

/// Starts the chosen source feeding the recorder's input.
type OpenSource = Box<dyn FnOnce(CaptureInput) -> Result<Source, String>>;

pub fn run(r: &Request) -> Result<serde_json::Value, String> {
    let (mut project, report) = Project::open(&r.project)?;
    for t in &report.recovered_takes {
        eprintln!("recovered take {} left open by a crash: {:.2} s", t.take, t.seconds);
    }
    let section = match (&r.section, r.room_tone) {
        (Some(s), _) => Some(s.clone()),
        (None, true) => None,
        (None, false) => Some(project.manifest.sections.first().ok_or("the project has no sections; give --section or --room-tone")?.id.clone()),
    };
    let blocks: Vec<String> = section.as_ref().and_then(|s| project.manifest.section(s)).map(|s| s.blocks.clone()).unwrap_or_default();

    // Open the source first: its rate decides the take's.
    let (rate, channels, info, make): (u32, u16, DeviceInfo, OpenSource) = if r.synth {
        let rate = 48000;
        let info = DeviceInfo { host: "generated".into(), name: "Test signal (440 Hz)".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 };
        (rate, 1, info, Box::new(move |input| Ok(Source::Synth(TestSignal::start(input, rate)))))
    } else {
        let host = cpal::default_host();
        let device = if r.device.eq_ignore_ascii_case("default") {
            host.default_input_device().ok_or("this computer has no default input")?
        } else {
            let wanted = r.device.to_lowercase();
            host.input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().map(|n| n.to_lowercase().contains(&wanted)).unwrap_or(false))
                .ok_or_else(|| format!("no input has '{}' in its name (run 'devices')", r.device))?
        };
        let name = device.name().unwrap_or_default();
        let supported = device.default_input_config().map_err(|e| format!("{name}: no usable input format: {e}"))?;
        let (rate, ch, fmt) = (supported.sample_rate().0, supported.channels(), supported.sample_format());
        if r.channel >= ch {
            return Err(format!("{name} has {ch} channel(s); --channel {} does not exist", r.channel + 1));
        }
        let info = DeviceInfo { host: host.id().name().into(), name, device_rate: rate, device_channels: ch, sample_format: format!("{fmt:?}"), channel: r.channel };
        let config: cpal::StreamConfig = supported.config();
        (
            rate,
            ch,
            info,
            Box::new(move |input| {
                let s = match fmt {
                    SampleFormat::F32 => build::<f32>(&device, &config, input),
                    SampleFormat::I16 => build::<i16>(&device, &config, input),
                    SampleFormat::I32 => build::<i32>(&device, &config, input),
                    SampleFormat::U16 => build::<u16>(&device, &config, input),
                    other => Err(format!("the input's sample format {other:?} is not supported yet")),
                }?;
                s.play().map_err(|e| format!("could not start the input: {e}"))?;
                Ok(Source::Device(s))
            }),
        )
    };
    let (rec, input) = Recorder::new(rate, channels, if r.synth { 0 } else { r.channel });
    let source = make(input)?;
    let kind = if r.room_tone { TakeKind::RoomTone } else { TakeKind::Reading };
    let (id, path) = takes::begin(&mut project, NewTake { kind, section: section.as_deref(), device: info, sample_rate: rate, bits: r.bits })?;
    println!("take {id}");
    rec.start(path.clone(), r.bits)?;
    let started = Instant::now();
    let mut next_block = 0usize;
    let mut next_anchor = 0.0f64;
    let mut last_print = Instant::now();
    let ended = loop {
        let t = started.elapsed().as_secs_f64();
        if let Some(every) = r.anchor_every {
            if t >= next_anchor && next_block < blocks.len() {
                project.apply(Op::AddAnchor { take: id.clone(), block: blocks[next_block].clone(), frame: rec.position() })?;
                println!("anchor {} {}", blocks[next_block], rec.position());
                next_block += 1;
                next_anchor += every;
            }
        }
        if let Some(f) = rec.take_ended() {
            break f; // the device was lost or the disk filled
        }
        if t >= r.seconds {
            break rec.stop().ok_or("the take had already ended")?;
        }
        if r.progress && last_print.elapsed() >= Duration::from_millis(250) {
            let l = rec.levels();
            println!("recorded {} written {} peak {:.1} rms {:.1}", l.recorded_frames, l.written_frames, l.peak_db, l.rms_db);
            last_print = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    drop(source);
    takes::finish(&mut project, &id, &ended)?;
    let t = project.manifest.take(&id).unwrap();
    let w = narrate_core::wav::read(&path).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "take": t,
        "file_frames": w.frames(),
        "file_seconds": w.duration_seconds(),
        "rms_db": narrate_core::measure::rms_db(&w.samples),
        "sample_peak_db": narrate_core::measure::sample_peak_db(&w.samples),
    }))
}
