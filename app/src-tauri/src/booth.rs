// The recording booth (checklist phase 04, stage 2): choosing the input, listening to it, recording takes into the
// open project, input monitoring, and the development builds' test signal.
//
// The recorder is the engine's (narrate_core::record). A cpal stream cannot move between threads, so each armed input
// lives on a thread of its own that builds the stream, plays it and holds it until told to stop. The device callback
// only calls `CaptureInput::process`. The page polls `booth_levels` for the meter; every action that changes the
// project goes through the open project in `book.rs`, so a take is in the manifest before its first sample is written.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use narrate_core::project::takes::{self, NewTake};
use narrate_core::project::{DeviceInfo, MarkKind, Op, Project, TakeKind};
use narrate_core::record::{CaptureInput, Finished, Levels, Recorder, TestSignal, Unplug};
use narrate_core::space::{self, Room};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Mutex;

/// The monitor ring: a fifth of a second. Monitoring that falls behind drops audio from the headphones, never the take.
const MONITOR_SECONDS: f64 = 0.2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The input's name, or none for the Windows default.
    pub input: Option<String>,
    /// From 0.
    pub channel: u16,
    pub bits: u16,
    /// The output for playback and monitoring, or none for the Windows default.
    pub output: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { input: None, channel: 0, bits: 24, output: None }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    name: String,
    is_default: bool,
    rate: u32,
    channels: u16,
    format: String,
    /// When the default format could not be read.
    problem: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Devices {
    inputs: Vec<DeviceView>,
    outputs: Vec<DeviceView>,
    settings: Settings,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CurrentTake {
    id: String,
    kind: TakeKind,
    section: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoothView {
    /// The input being listened to, when armed.
    armed: Option<DeviceInfo>,
    /// Why monitoring is not available on this output, if it is not.
    monitor_problem: Option<String>,
    take: Option<CurrentTake>,
    levels: Option<Levels>,
    /// A take that ended by itself since the page last asked (the device lost, the disk full).
    ended: Option<String>,
    /// The input was lost while nothing was being recorded, and has been closed: why, once.
    input_lost: Option<String>,
    settings: Settings,
    /// The recording time left on the project's disk at the input's rate and the takes' bits, while armed; or left in
    /// the take being recorded, when that is nearly as long as one file can be.
    room: Option<Room>,
}

/// Held, never read: dropping it stops the input.
#[allow(dead_code)]
enum Source {
    /// The thread holding the device's stream; dropping the sender stops it.
    Device(mpsc::Sender<()>),
    Synth(TestSignal),
}

struct Live {
    recorder: Recorder,
    info: DeviceInfo,
    source: Source,
    monitor_problem: Option<String>,
}

#[derive(Default)]
pub struct Booth {
    settings: Settings,
    settings_file: Option<PathBuf>,
    live: Option<Live>,
    take: Option<CurrentTake>,
    ended: Option<String>,
    input_lost: Option<String>,
    /// The open project's folder, for the room left on its disk (checklist 8.02).
    folder: Option<PathBuf>,
    /// The room last read, and when: read at most once a second, not at every meter reading.
    room: Option<(std::time::Instant, Room)>,
}

pub type BoothState = Mutex<Booth>;

fn find(host: &cpal::Host, name: Option<&str>, input: bool) -> Result<cpal::Device, String> {
    let Some(name) = name else {
        let d = if input { host.default_input_device() } else { host.default_output_device() };
        return d.ok_or_else(|| if input { "This computer has no microphone or other input.".to_string() } else { "This computer has no sound output.".to_string() });
    };
    let mut list = if input { host.input_devices() } else { host.output_devices() }.map_err(|e| e.to_string())?;
    list.find(|d| d.name().map(|n| n == name).unwrap_or(false)).ok_or_else(|| format!("“{name}” is not connected. Choose another, or connect it and look again."))
}

pub fn output_device(name: Option<&str>) -> Result<cpal::Device, String> {
    find(&cpal::default_host(), name, false)
}

fn describe(d: &cpal::Device, input: bool, default_name: &str) -> DeviceView {
    let name = d.name().unwrap_or_else(|_| "(no name)".into());
    let cfg = if input { d.default_input_config() } else { d.default_output_config() };
    match cfg {
        Ok(c) => DeviceView { is_default: name == default_name, name, rate: c.sample_rate().0, channels: c.channels(), format: format!("{:?}", c.sample_format()), problem: None },
        Err(e) => DeviceView { is_default: name == default_name, name, rate: 0, channels: 0, format: String::new(), problem: Some(e.to_string()) },
    }
}

fn build_input<T>(device: &cpal::Device, config: &cpal::StreamConfig, mut input: CaptureInput) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let fail = input.failure_handle();
    device
        .build_input_stream(config, move |data: &[T], _: &cpal::InputCallbackInfo| input.process(data, |x| x.to_sample::<f32>()), move |e| fail.fail(format!("The input stopped: {e}")), None)
        .map_err(|e| format!("The input could not be opened: {e}"))
}

fn build_monitor<T>(device: &cpal::Device, config: &cpal::StreamConfig, mut ring: rtrb::Consumer<f32>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let ch = config.channels as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for frame in data.chunks_exact_mut(ch) {
                    let x = ring.pop().unwrap_or(0.0);
                    for s in frame.iter_mut() {
                        *s = T::from_sample(x);
                    }
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())
}

/// Opens the monitor output at the input's own rate, if the output can run at it.
fn open_monitor(output: Option<&str>, rate: u32, ring: rtrb::Consumer<f32>) -> Result<cpal::Stream, String> {
    let device = output_device(output)?;
    let supported = device
        .supported_output_configs()
        .map_err(|e| e.to_string())?
        .find(|c| c.min_sample_rate().0 <= rate && rate <= c.max_sample_rate().0)
        .ok_or_else(|| format!("The output cannot play at the input's rate ({rate} Hz), so the program cannot monitor. Monitor through your audio interface's own headphone output instead."))?
        .with_sample_rate(cpal::SampleRate(rate));
    let config: cpal::StreamConfig = supported.config();
    let s = match supported.sample_format() {
        SampleFormat::F32 => build_monitor::<f32>(&device, &config, ring),
        SampleFormat::I16 => build_monitor::<i16>(&device, &config, ring),
        SampleFormat::I32 => build_monitor::<i32>(&device, &config, ring),
        SampleFormat::U16 => build_monitor::<u16>(&device, &config, ring),
        other => Err(format!("The output wants {other:?} samples.")),
    }?;
    s.play().map_err(|e| e.to_string())?;
    Ok(s)
}

impl Booth {
    pub fn load_settings(&mut self, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(s) = serde_json::from_str(&text) {
                self.settings = s;
            }
        }
        self.settings_file = Some(file);
    }

    fn save_settings(&self) {
        if let Some(f) = &self.settings_file {
            if let Some(parent) = f.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(f, serde_json::to_vec_pretty(&self.settings).unwrap_or_default());
        }
    }

    pub fn output(&self) -> Option<String> {
        self.settings.output.clone()
    }

    pub fn devices(&self) -> Result<Devices, String> {
        let host = cpal::default_host();
        let di = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
        let dout = host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default();
        let inputs = host.input_devices().map_err(|e| e.to_string())?.map(|d| describe(&d, true, &di)).collect();
        let outputs = host.output_devices().map_err(|e| e.to_string())?.map(|d| describe(&d, false, &dout)).collect();
        Ok(Devices { inputs, outputs, settings: self.settings.clone() })
    }

    pub fn recording(&self) -> bool {
        self.take.is_some()
    }

    /// The take being recorded and how many frames of it the recorder has handed over so far.
    pub fn take_position(&self) -> Option<(String, u64)> {
        Some((self.take.as_ref()?.id.clone(), self.live.as_ref()?.recorder.position()))
    }

    /// The rate the open input records at.
    pub fn input_rate(&self) -> Option<u32> {
        self.live.as_ref().map(|l| l.recorder.sample_rate())
    }

    pub fn choose(&mut self, s: Settings) -> Result<(), String> {
        if self.recording() {
            return Err("Stop the take before changing the input.".into());
        }
        if s.bits != 16 && s.bits != 24 {
            return Err("Takes are 16 or 24 bits.".into());
        }
        let was_armed = self.live.is_some();
        self.settings = s;
        self.save_settings();
        if was_armed {
            self.disarm();
            self.arm()?;
        }
        Ok(())
    }

    /// Opens the chosen input and starts the meter. Nothing is written until a take starts.
    pub fn arm(&mut self) -> Result<(), String> {
        if self.live.is_some() {
            return Ok(());
        }
        // On a Mac a refused microphone still opens and gives silence: say so before anything is opened.
        #[cfg(target_os = "macos")]
        crate::macos::microphone_allowed()?;
        let host = cpal::default_host();
        let device = find(&host, self.settings.input.as_deref(), true)?;
        let name = device.name().unwrap_or_default();
        let supported = device.default_input_config().map_err(|e| format!("{name} cannot be used: {e}"))?;
        let (rate, channels, format) = (supported.sample_rate().0, supported.channels(), supported.sample_format());
        if self.settings.channel >= channels {
            self.settings.channel = 0;
        }
        let channel = self.settings.channel;
        let (recorder, mut input) = Recorder::new(rate, channels, channel);
        let (ring, heard) = rtrb::RingBuffer::<f32>::new((rate as f64 * MONITOR_SECONDS) as usize);
        input.attach_monitor(ring);
        let config: cpal::StreamConfig = supported.config();
        let output = self.settings.output.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<Option<String>, String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("narrate-input".into())
            .spawn(move || {
                let stream = match format {
                    SampleFormat::F32 => build_input::<f32>(&device, &config, input),
                    SampleFormat::I16 => build_input::<i16>(&device, &config, input),
                    SampleFormat::I32 => build_input::<i32>(&device, &config, input),
                    SampleFormat::U16 => build_input::<u16>(&device, &config, input),
                    other => Err(format!("The input gives {other:?} samples, which this program cannot read yet.")),
                };
                let stream = match stream.and_then(|s| s.play().map(|_| s).map_err(|e| format!("The input could not start: {e}"))) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let (monitor, problem) = match open_monitor(output.as_deref(), rate, heard) {
                    Ok(m) => (Some(m), None),
                    Err(e) => (None, Some(e)),
                };
                let _ = ready_tx.send(Ok(problem));
                let _ = stop_rx.recv(); // until the booth closes the input (the sender is dropped)
                drop(monitor);
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        let monitor_problem = ready_rx.recv().map_err(|_| "The input could not start.".to_string())??;
        let info = DeviceInfo { host: host.id().name().into(), name, device_rate: rate, device_channels: channels, sample_format: format!("{format:?}"), channel };
        self.live = Some(Live { recorder, info, source: Source::Device(stop_tx), monitor_problem });
        Ok(())
    }

    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    /// Listens to the generated test signal instead of a device (development builds and tests: no microphone used).
    pub fn arm_test_signal(&mut self) -> Result<(), String> {
        if self.recording() {
            return Err("Stop the take first.".into());
        }
        self.disarm();
        let rate = 48000;
        let (recorder, input) = Recorder::new(rate, 1, 0);
        let signal = TestSignal::start(input, rate);
        let info = DeviceInfo { host: "generated".into(), name: "Test signal (440 Hz)".into(), device_rate: rate, device_channels: 1, sample_format: "F32".into(), channel: 0 };
        self.live = Some(Live { recorder, info, source: Source::Synth(signal), monitor_problem: Some("The test signal is not sent to the headphones.".into()) });
        Ok(())
    }

    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    /// Development builds and tests: unplugs the test signal, as a microphone is unplugged (checklist 8.03).
    pub fn unplug_test_signal(&mut self, how: Unplug) -> Result<(), String> {
        match self.live.as_ref().map(|l| &l.source) {
            Some(Source::Synth(s)) => {
                s.unplug(how);
                Ok(())
            }
            _ => Err("Only the test signal can be unplugged from here.".into()),
        }
    }

    pub fn disarm(&mut self) {
        self.live = None;
    }

    fn live(&self) -> Result<&Live, String> {
        self.live.as_ref().ok_or_else(|| "Choose and open an input first.".into())
    }

    /// Starts a take of a section (or room tone) in the open project, anchoring the passage it starts at.
    pub fn record(&mut self, project: &mut Project, kind: TakeKind, section: Option<&str>, block: Option<&str>) -> Result<(), String> {
        if self.recording() {
            return Err("A take is already being recorded.".into());
        }
        let bits = self.settings.bits;
        let live = self.live()?;
        let rate = live.recorder.sample_rate();
        let (id, path) = takes::begin(project, NewTake { kind, section, device: live.info.clone(), sample_rate: rate, bits })?;
        if let Err(e) = live.recorder.start(path, bits) {
            // The take never started: say so in the project rather than leave it open.
            let _ = takes::finish(project, &id, &Finished { frames: 0, interrupted: Some(e.clone()), overruns_at: vec![], overrun_frames: 0 });
            return Err(e);
        }
        if let Some(b) = block {
            project.apply(Op::AddAnchor { take: id.clone(), block: b.into(), frame: 0 })?;
        }
        self.ended = None;
        self.take = Some(CurrentTake { id, kind, section: section.map(String::from) });
        Ok(())
    }

    fn current(&self) -> Result<(&Live, &CurrentTake), String> {
        let t = self.take.as_ref().ok_or("No take is being recorded.")?;
        Ok((self.live()?, t))
    }

    pub fn pause(&mut self, project: &mut Project) -> Result<(), String> {
        let (live, t) = self.current()?;
        let at = live.recorder.pause().ok_or("The take is not recording.")?;
        project.apply(Op::AddMark { take: t.id.clone(), frame: at, kind: MarkKind::Pause, note: String::new() })
    }

    pub fn resume(&mut self) -> Result<(), String> {
        let (live, _) = self.current()?;
        if live.recorder.resume() {
            Ok(())
        } else {
            Err("The take is not paused.".into())
        }
    }

    pub fn stop(&mut self, project: &mut Project) -> Result<String, String> {
        let (live, t) = self.current()?;
        let id = t.id.clone();
        let f = live.recorder.stop().ok_or("The take had already ended.")?;
        self.take = None;
        takes::finish(project, &id, &f)?;
        Ok(id)
    }

    /// The passage in focus starts here in the take (checklist 4.06).
    pub fn anchor(&mut self, project: &mut Project, block: &str) -> Result<u64, String> {
        let (live, t) = self.current()?;
        let at = live.recorder.position();
        project.apply(Op::AddAnchor { take: t.id.clone(), block: block.into(), frame: at })?;
        Ok(at)
    }

    pub fn mark_issue(&mut self, project: &mut Project) -> Result<u64, String> {
        let (live, t) = self.current()?;
        let at = live.recorder.position();
        project.apply(Op::AddMark { take: t.id.clone(), frame: at, kind: MarkKind::Issue, note: String::new() })?;
        Ok(at)
    }

    pub fn set_monitor(&mut self, on: bool) -> Result<(), String> {
        let live = self.live()?;
        if on {
            if let Some(p) = &live.monitor_problem {
                return Err(p.clone());
            }
        }
        live.recorder.set_monitor(on);
        Ok(())
    }

    /// Collects a take that ended by itself and records how, and closes an input that was lost while nothing was
    /// being recorded. Returns the reason, once.
    pub fn collect_ended(&mut self, project: Option<&mut Project>) -> Option<String> {
        let live = self.live.as_ref()?;
        let Some(t) = self.take.as_ref() else {
            // Lost while listening: closed, so the page offers to open it again instead of a meter that stopped.
            let lost = live.recorder.device_error()?;
            self.live = None;
            self.input_lost = Some(lost.clone());
            return Some(lost);
        };
        let f = live.recorder.take_ended()?;
        let id = t.id.clone();
        self.take = None;
        let reason = f.interrupted.clone().unwrap_or_else(|| "The take ended.".into());
        if let Some(p) = project {
            let _ = takes::finish(p, &id, &f);
        }
        // A lost device cannot record again until it is opened again.
        if live.recorder.device_error().is_some() {
            self.live = None;
        }
        self.ended = Some(reason.clone());
        Some(reason)
    }

    /// Where the open project is, so the booth can say how much recording its disk has room for.
    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        if self.folder != folder {
            self.room = None;
        }
        self.folder = folder;
    }

    fn room(&mut self) -> Option<Room> {
        let (rate, folder) = (self.input_rate()?, self.folder.clone()?);
        if let Some((at, r)) = &self.room {
            if at.elapsed() < std::time::Duration::from_secs(1) {
                return Some(r.clone());
            }
        }
        let r = space::room(space::free_bytes(&folder).ok()?, rate, self.settings.bits);
        self.room = Some((std::time::Instant::now(), r.clone()));
        Some(r)
    }

    pub fn view(&mut self) -> BoothView {
        let mut room = self.room();
        if let (Some((_, recorded)), Some(rate)) = (self.take_position(), self.input_rate()) {
            room = room.map(|r| space::room_in_take(r, recorded, rate, self.settings.bits));
        }
        BoothView {
            room,
            armed: self.live.as_ref().map(|l| l.info.clone()),
            monitor_problem: self.live.as_ref().and_then(|l| l.monitor_problem.clone()),
            take: self.take.clone(),
            levels: self.live.as_ref().map(|l| l.recorder.levels()),
            ended: self.ended.take(),
            input_lost: self.input_lost.take(),
            settings: self.settings.clone(),
        }
    }

    /// Stops any take (finishing it in the project) and closes the input: when the project closes or the window does.
    pub fn shut(&mut self, project: Option<&mut Project>) {
        if let (Some(live), Some(t)) = (&self.live, &self.take) {
            if let Some(f) = live.recorder.stop() {
                if let Some(p) = project {
                    let _ = takes::finish(p, &t.id, &f);
                }
            }
        }
        self.take = None;
        self.live = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use narrate_core::record::State;
    use narrate_core::project::{Section, SectionRole, TakeStatus};

    #[test]
    fn a_take_from_the_test_signal_with_anchors_a_pause_and_an_issue() {
        let d = std::env::temp_dir().join(format!("narrate-booth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut p = Project::create(&d, "Booth").unwrap();
        p.commit_direct(|m| {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: vec!["b-1".into(), "b-2".into()] });
            Ok(())
        })
        .unwrap();
        let mut b = Booth::default();
        assert!(b.record(&mut p, TakeKind::Reading, Some("s-1"), Some("b-1")).is_err(), "no input yet");
        b.arm_test_signal().unwrap();
        b.record(&mut p, TakeKind::Reading, Some("s-1"), Some("b-1")).unwrap();
        assert!(b.choose(Settings::default()).is_err(), "the input cannot change mid-take");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let at = b.anchor(&mut p, "b-2").unwrap();
        assert!(at > 0);
        b.mark_issue(&mut p).unwrap();
        b.pause(&mut p).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        b.resume().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let v = b.view();
        assert_eq!(v.levels.as_ref().unwrap().state, State::Recording);
        assert!(v.levels.unwrap().take_peak_db > -7.0, "the test signal peaks at -6 dBFS");
        let id = b.stop(&mut p).unwrap();
        let t = p.manifest.take(&id).unwrap();
        assert_eq!(t.status, TakeStatus::Complete);
        assert_eq!(t.anchors.len(), 2);
        assert_eq!(t.marks.iter().map(|m| m.kind).collect::<Vec<_>>(), vec![MarkKind::Issue, MarkKind::Pause]);
        assert!(t.frames > 48000 * 4 / 10, "{} frames", t.frames);
        assert!(b.set_monitor(true).is_err(), "the test signal is not monitored, and it says so");
        b.shut(Some(&mut p));
        assert!(b.view().armed.is_none());
    }

    /// Checklist 8.03: an unplugged input, during a take (reported or not) and while only listening.
    #[test]
    fn an_unplugged_input_ends_the_take_keeps_it_and_closes_the_input() {
        let d = std::env::temp_dir().join(format!("narrate-booth-unplug-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut p = Project::create(&d, "Unplug").unwrap();
        p.commit_direct(|m| {
            let id = m.new_id("s");
            m.sections.push(Section { id, role: SectionRole::Chapter, spoken_heading: "One".into(), retail_title: "One".into(), file_name: String::new(), file_name_set: false, blocks: vec!["b-1".into()] });
            Ok(())
        })
        .unwrap();
        let mut b = Booth::default();
        let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        for how in [Unplug::WithError, Unplug::Silently] {
            b.arm_test_signal().unwrap();
            b.record(&mut p, TakeKind::Reading, Some("s-1"), Some("b-1")).unwrap();
            let id = b.view().take.unwrap().id;
            wait(400);
            b.unplug_test_signal(how).unwrap();
            let mut reason = None;
            for _ in 0..40 {
                reason = b.collect_ended(Some(&mut p));
                if reason.is_some() {
                    break;
                }
                wait(100);
            }
            let reason = reason.unwrap_or_else(|| panic!("{how:?}: the take did not end"));
            let v = b.view();
            assert_eq!((v.ended.as_deref(), v.input_lost, v.take.is_none(), v.armed.is_none()), (Some(reason.as_str()), None, true, true), "{how:?}");
            let t = p.manifest.take(&id).unwrap();
            assert_eq!(t.status, TakeStatus::Interrupted { reason: reason.clone() }, "{how:?}");
            assert!(t.frames > 48000 / 4, "{how:?}: the audio before it is kept ({} frames)", t.frames);
            let w = narrate_core::wav::read(&p.root().join(&t.file)).unwrap();
            assert_eq!((w.frames(), w.issues.is_empty()), (t.frames, true), "{how:?}: a complete file");
            assert!(b.record(&mut p, TakeKind::Reading, Some("s-1"), Some("b-1")).is_err(), "{how:?}: nothing records until the input is opened again");
        }
        // While only listening: the input is closed and the page told once; nothing is added to the book.
        b.arm_test_signal().unwrap();
        wait(200);
        let takes = p.manifest.takes.len();
        b.unplug_test_signal(Unplug::WithError).unwrap();
        wait(100);
        assert!(b.collect_ended(Some(&mut p)).unwrap().contains("unplugged"));
        let v = b.view();
        assert!(v.armed.is_none() && v.ended.is_none() && v.input_lost.unwrap().contains("unplugged"));
        assert!(b.view().input_lost.is_none(), "said once");
        assert_eq!(p.manifest.takes.len(), takes);
        // Opened again, it records.
        b.arm_test_signal().unwrap();
        b.record(&mut p, TakeKind::Reading, Some("s-1"), Some("b-1")).unwrap();
        wait(200);
        let id = b.stop(&mut p).unwrap();
        assert_eq!(p.manifest.take(&id).unwrap().status, TakeStatus::Complete);
        b.shut(Some(&mut p));
        drop(p);
        let _ = std::fs::remove_dir_all(&d);
    }
}
