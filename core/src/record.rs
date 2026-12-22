//! Recording (checklists 4.02, 4.04 and 4.08), independent of any audio device so it can be tested without one.
//!
//! Three parts, sharing only atomics:
//! - `CaptureInput` runs inside the device's callback. It keeps the level meter for every buffer and, only while
//!   recording, copies the chosen channel into a preallocated lock-free ring buffer. It never allocates, locks or
//!   touches a file. It counts exactly the frames it hands over, so the frame number when a key is pressed is the
//!   frame in the take's file (`Recorder::position`). Frames it cannot hand over (the ring full: the computer fell
//!   behind) are counted, and the place is marked.
//! - A writer thread owns the take's WAV (`wav::SafeWavWriter`): writes what arrives, brings the header up to date
//!   every second and stores to disk every five, and on a write error (a full disk) or a lost device finishes the file
//!   with the audio that is there and reports why.
//! - `Recorder` is what the program holds: start, pause, resume and stop a take, and read the levels.

use crate::measure;
use crate::wav::{SafeWavWriter, WavFormat};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const IDLE: u8 = 0;
const RECORDING: u8 = 1;
const PAUSED: u8 = 2;
const NONE: u64 = u64::MAX;

/// How long the ring buffer can hold, in seconds: room for the disk to stall without losing audio.
pub const RING_SECONDS: usize = 10;
const CHECKPOINT: Duration = Duration::from_secs(1);
const SYNC: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(15);
/// An input that has delivered sound and then delivers none for this long is lost (checklist 8.03): some drivers stop
/// calling back when a microphone is unplugged without ever reporting an error. Devices call back every few
/// milliseconds, so two seconds of nothing is never an ordinary pause.
pub const STALL: Duration = Duration::from_secs(2);
/// Said when an input stops calling back.
pub const STALLED: &str = "The input stopped sending sound: it may have been unplugged, switched off or taken by another program.";
/// Samples at or beyond this are counted as clipped.
pub const CLIP: f32 = 0.999;

/// Why a take ended when its file reached the most a WAV can hold.
pub const FILE_FULL: &str = "This take reached 4 GB, the most one WAV file can hold. Everything up to there is kept; start another take to go on.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Listening: the meter runs, nothing is written.
    Idle,
    Recording,
    Paused,
}

#[derive(Default)]
struct Shared {
    state: AtomicU8,
    /// Largest |sample| since the levels were last read, as f32 bits (non-negative floats order like their bits).
    peak: AtomicU32,
    /// Sum of squares since the levels were last read, in units of 2^-40, and how many samples.
    sum_sq: AtomicU64,
    count: AtomicU64,
    clipped: AtomicU64,
    /// Frames handed to the writer since the take started.
    recorded: AtomicU64,
    /// Frames the writer has passed to the operating system (these survive the program being killed; frames handed
    /// over but not yet written, a few milliseconds' worth, do not).
    written: AtomicU64,
    /// Frames lost because the ring was full, and where the first loss since last asked happened.
    overrun_frames: AtomicU64,
    overrun_at: AtomicU64,
    device_failed: AtomicBool,
    device_error: Mutex<Option<String>>,
    /// Buffers the device has delivered, to tell an input that has gone quiet from one that is listening.
    callbacks: AtomicU64,
    /// Largest |sample| recorded in this take (f32 bits): its headroom.
    take_peak: AtomicU32,
    /// Send the input to the monitor ring (headphones), when one is attached.
    monitor: AtomicBool,
}

/// The part that runs in the device callback.
pub struct CaptureInput {
    shared: Arc<Shared>,
    producer: rtrb::Producer<f32>,
    channel: usize,
    channels: usize,
    monitor: Option<rtrb::Producer<f32>>,
}

impl CaptureInput {
    /// Takes one buffer of interleaved samples. Real-time safe: no allocation, no locks, no I/O.
    pub fn process<T: Copy>(&mut self, data: &[T], to_f32: impl Fn(T) -> f32) {
        let s = &self.shared;
        s.callbacks.fetch_add(1, Ordering::Relaxed);
        let recording = s.state.load(Ordering::Acquire) == RECORDING;
        let monitoring = s.monitor.load(Ordering::Relaxed);
        let (mut peak, mut sum, mut clipped, mut pushed, mut lost) = (0f32, 0f64, 0u64, 0u64, 0u64);
        let frames = data.len() / self.channels.max(1);
        for f in 0..frames {
            let x = to_f32(data[f * self.channels + self.channel]);
            let a = x.abs();
            if a > peak {
                peak = a;
            }
            if a >= CLIP {
                clipped += 1;
            }
            sum += (x as f64) * (x as f64);
            if monitoring {
                if let Some(m) = self.monitor.as_mut() {
                    let _ = m.push(x); // a full monitor ring drops audio from the headphones only, never the take
                }
            }
            if recording {
                if self.producer.push(x).is_ok() {
                    pushed += 1;
                } else {
                    if lost == 0 {
                        let _ = s.overrun_at.compare_exchange(NONE, s.recorded.load(Ordering::Relaxed) + pushed, Ordering::Relaxed, Ordering::Relaxed);
                    }
                    lost += 1;
                }
            }
        }
        s.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
        if recording {
            s.take_peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
        }
        s.sum_sq.fetch_add((sum * (1u64 << 40) as f64) as u64, Ordering::Relaxed);
        s.count.fetch_add(frames as u64, Ordering::Relaxed);
        s.clipped.fetch_add(clipped, Ordering::Relaxed);
        if pushed > 0 {
            s.recorded.fetch_add(pushed, Ordering::Release);
        }
        if lost > 0 {
            s.overrun_frames.fetch_add(lost, Ordering::Relaxed);
        }
    }

    /// Gives the input a ring to copy the chosen channel into for the headphones (input monitoring), used only while
    /// `Recorder::set_monitor(true)`. Call before handing the input to the device. The monitor never affects the take.
    pub fn attach_monitor(&mut self, ring: rtrb::Producer<f32>) {
        self.monitor = Some(ring);
    }

    /// The device reported an error (unplugged, taken by another program). Not called from the audio callback.
    pub fn fail(&self, reason: String) {
        if let Ok(mut e) = self.shared.device_error.lock() {
            e.get_or_insert(reason);
        }
        self.shared.device_failed.store(true, Ordering::SeqCst);
    }

    /// A handle for reporting device errors from another callback.
    pub fn failure_handle(&self) -> FailureHandle {
        FailureHandle(self.shared.clone())
    }
}

/// Lets the device's error callback report a failure without holding the `CaptureInput`.
#[derive(Clone)]
pub struct FailureHandle(Arc<Shared>);

impl FailureHandle {
    pub fn fail(&self, reason: String) {
        if let Ok(mut e) = self.0.device_error.lock() {
            e.get_or_insert(reason);
        }
        self.0.device_failed.store(true, Ordering::SeqCst);
    }
}

/// The levels since they were last read (the meter), and where recording stands.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Levels {
    pub state: State,
    pub peak_db: f64,
    /// RMS over the time since the levels were last read (about the last tenth of a second, as the window reads it).
    pub rms_db: f64,
    /// Clipped samples since the take started (or since listening started, when idle).
    pub clipped: u64,
    /// The highest peak in this take so far (its headroom is the distance below 0 dBFS).
    pub take_peak_db: f64,
    /// Whether the input is being sent to the headphones.
    pub monitoring: bool,
    pub recorded_frames: u64,
    /// Frames written to the file so far: what a crash cannot take away.
    pub written_frames: u64,
    pub recorded_seconds: f64,
    pub overrun_frames: u64,
    /// A fault that stopped the recording (the device lost, the disk full).
    pub interrupted: Option<String>,
}

/// How a take ended.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Finished {
    pub frames: u64,
    /// None when it ended normally.
    pub interrupted: Option<String>,
    /// Where audio was lost because the computer fell behind (frames in the file).
    pub overruns_at: Vec<u64>,
    pub overrun_frames: u64,
}

enum Command {
    Start { path: PathBuf, format: WavFormat, reply: mpsc::Sender<Result<(), String>> },
    Stop { reply: mpsc::Sender<Finished> },
    Shutdown,
}

pub struct Recorder {
    shared: Arc<Shared>,
    commands: mpsc::Sender<Command>,
    writer: Option<std::thread::JoinHandle<()>>,
    sample_rate: u32,
    /// A take that ended by itself (a fault) and has not been collected.
    ended: Arc<Mutex<Option<Finished>>>,
    /// For tests: make the writer fail after this many frames, as a full disk would.
    fail_after: Arc<AtomicU64>,
}

impl Recorder {
    /// Makes a recorder for a device delivering `channels` channels at `sample_rate`, keeping `channel`.
    /// Returns the part the device callback uses.
    pub fn new(sample_rate: u32, channels: u16, channel: u16) -> (Recorder, CaptureInput) {
        let shared = Arc::new(Shared { overrun_at: AtomicU64::new(NONE), ..Default::default() });
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(sample_rate as usize * RING_SECONDS);
        let (tx, rx) = mpsc::channel();
        let ended = Arc::new(Mutex::new(None));
        let fail_after = Arc::new(AtomicU64::new(NONE));
        let writer = {
            let (shared, ended, fail_after) = (shared.clone(), ended.clone(), fail_after.clone());
            std::thread::Builder::new().name("narrate-writer".into()).spawn(move || writer_loop(consumer, rx, shared, ended, fail_after)).expect("start the writer")
        };
        let input = CaptureInput { shared: shared.clone(), producer, channel: channel as usize, channels: channels.max(1) as usize, monitor: None };
        (Recorder { shared, commands: tx, writer: Some(writer), sample_rate, ended, fail_after }, input)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn state(&self) -> State {
        match self.shared.state.load(Ordering::Acquire) {
            RECORDING => State::Recording,
            PAUSED => State::Paused,
            _ => State::Idle,
        }
    }

    /// Starts a take in a new file (never overwriting one). The meter keeps running throughout.
    pub fn start(&self, path: PathBuf, bits: u16) -> Result<(), String> {
        if self.state() != State::Idle {
            return Err("A take is already being recorded.".into());
        }
        if self.shared.device_failed.load(Ordering::SeqCst) {
            return Err(self.device_error().unwrap_or_else(|| "The input stopped working.".into()));
        }
        let (reply, rx) = mpsc::channel();
        self.commands.send(Command::Start { path, format: WavFormat::pcm(self.sample_rate, 1, bits), reply }).map_err(|_| "the writer has stopped")?;
        rx.recv().map_err(|_| "the writer has stopped".to_string())??;
        self.shared.recorded.store(0, Ordering::SeqCst);
        self.shared.overrun_frames.store(0, Ordering::SeqCst);
        self.shared.overrun_at.store(NONE, Ordering::SeqCst);
        self.shared.clipped.store(0, Ordering::SeqCst);
        self.shared.take_peak.store(0, Ordering::SeqCst);
        *self.ended.lock().unwrap() = None;
        self.shared.state.store(RECORDING, Ordering::Release);
        Ok(())
    }

    /// Pauses: nothing is written until `resume`. Returns the frame the pause is at.
    pub fn pause(&self) -> Option<u64> {
        self.shared.state.compare_exchange(RECORDING, PAUSED, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| self.position())
    }

    pub fn resume(&self) -> bool {
        self.shared.state.compare_exchange(PAUSED, RECORDING, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    /// The frame being recorded now: where an anchor or a mark placed now belongs in the take's file.
    pub fn position(&self) -> u64 {
        self.shared.recorded.load(Ordering::Acquire)
    }

    /// Stops the take and finishes its file. Also collects a take that ended by itself.
    pub fn stop(&self) -> Option<Finished> {
        if let Some(f) = self.ended.lock().unwrap().take() {
            return Some(f);
        }
        if self.state() == State::Idle {
            return None;
        }
        self.shared.state.store(IDLE, Ordering::Release);
        let (reply, rx) = mpsc::channel();
        self.commands.send(Command::Stop { reply }).ok()?;
        rx.recv().ok()
    }

    /// A take that ended by itself (device lost, disk full), once.
    pub fn take_ended(&self) -> Option<Finished> {
        self.ended.lock().unwrap().take()
    }

    pub fn device_error(&self) -> Option<String> {
        self.shared.device_error.lock().ok().and_then(|e| e.clone())
    }

    /// Reads and resets the meter.
    pub fn levels(&self) -> Levels {
        let s = &self.shared;
        let peak = f32::from_bits(s.peak.swap(0, Ordering::Relaxed)) as f64;
        let sum = s.sum_sq.swap(0, Ordering::Relaxed) as f64 / (1u64 << 40) as f64;
        let count = s.count.swap(0, Ordering::Relaxed);
        let recorded = s.recorded.load(Ordering::Relaxed);
        Levels {
            state: self.state(),
            peak_db: measure::to_db(peak),
            rms_db: if count == 0 { measure::FLOOR_DB } else { measure::to_db((sum / count as f64).sqrt()) },
            clipped: s.clipped.load(Ordering::Relaxed),
            take_peak_db: measure::to_db(f32::from_bits(s.take_peak.load(Ordering::Relaxed)) as f64),
            monitoring: s.monitor.load(Ordering::Relaxed),
            recorded_frames: recorded,
            written_frames: s.written.load(Ordering::Relaxed),
            recorded_seconds: recorded as f64 / self.sample_rate.max(1) as f64,
            overrun_frames: s.overrun_frames.load(Ordering::Relaxed),
            interrupted: self.ended.lock().unwrap().as_ref().and_then(|f| f.interrupted.clone()),
        }
    }

    /// Turns input monitoring (the input in the headphones) on or off. Only has an effect if a monitor ring is attached.
    pub fn set_monitor(&self, on: bool) {
        self.shared.monitor.store(on, Ordering::Relaxed);
    }

    /// For tests: the writer fails after writing this many frames, as a full disk would.
    pub fn simulate_full_disk_after(&self, frames: u64) {
        self.fail_after.store(frames, Ordering::SeqCst);
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.stop();
        let _ = self.commands.send(Command::Shutdown);
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

fn writer_loop(mut consumer: rtrb::Consumer<f32>, commands: mpsc::Receiver<Command>, shared: Arc<Shared>, ended: Arc<Mutex<Option<Finished>>>, fail_after: Arc<AtomicU64>) {
    let mut file: Option<SafeWavWriter> = None;
    let mut overruns_at: Vec<u64> = Vec::new();
    let mut last_checkpoint = Instant::now();
    let mut last_sync = Instant::now();
    let mut buf: Vec<f32> = Vec::with_capacity(1 << 16);
    // The last count of buffers delivered, and when it last changed.
    let (mut callbacks, mut heard_at) = (0u64, Instant::now());

    // Writes what has arrived. Returns an error to stop the take with.
    let drain = |file: &mut Option<SafeWavWriter>, consumer: &mut rtrb::Consumer<f32>, buf: &mut Vec<f32>| -> Result<(), String> {
        let n = consumer.slots();
        if n == 0 {
            return Ok(());
        }
        let chunk = consumer.read_chunk(n).expect("slots were counted");
        let (a, b) = chunk.as_slices();
        buf.clear();
        buf.extend_from_slice(a);
        buf.extend_from_slice(b);
        chunk.commit_all();
        let Some(w) = file.as_mut() else { return Ok(()) };
        let limit = fail_after.load(Ordering::Relaxed);
        if limit != NONE && w.frames() + buf.len() as u64 > limit {
            let room = limit.saturating_sub(w.frames()) as usize;
            let _ = w.write(&buf[..room]);
            return Err("the disk is full (simulated)".into());
        }
        let r = w.write(buf).map_err(|e| {
            if e.raw_os_error() == Some(112) || e.kind() == std::io::ErrorKind::StorageFull {
                format!("the disk is full: {e}")
            } else if e.kind() == std::io::ErrorKind::FileTooLarge {
                FILE_FULL.to_string()
            } else {
                format!("writing the take failed: {e}")
            }
        });
        shared.written.store(w.frames(), Ordering::Relaxed);
        r
    };
    let finish = |file: &mut Option<SafeWavWriter>, overruns_at: &mut Vec<u64>, interrupted: Option<String>| -> Finished {
        let frames = match file.take() {
            // If the file cannot be finished cleanly, the audio written is still there: report it, never nothing.
            Some(w) => {
                let written = w.frames();
                w.finish().unwrap_or(written)
            }
            None => 0,
        };
        Finished { frames, interrupted, overruns_at: std::mem::take(overruns_at), overrun_frames: shared.overrun_frames.load(Ordering::Relaxed) }
    };

    loop {
        match commands.try_recv() {
            Ok(Command::Start { path, format, reply }) => {
                // Anything left from listening is not part of the take.
                while consumer.pop().is_ok() {}
                overruns_at.clear();
                shared.written.store(0, Ordering::Relaxed);
                last_checkpoint = Instant::now();
                last_sync = Instant::now();
                let _ = reply.send(match SafeWavWriter::create(&path, format) {
                    Ok(w) => {
                        file = Some(w);
                        Ok(())
                    }
                    Err(e) => Err(format!("could not create the take's file at {}: {e}", path.display())),
                });
            }
            Ok(Command::Stop { reply }) => {
                // A take that ended by itself just before the Stop arrived: that take, not an empty one.
                if file.is_none() {
                    if let Some(f) = ended.lock().unwrap().take() {
                        let _ = reply.send(f);
                        continue;
                    }
                }
                let at = shared.overrun_at.swap(NONE, Ordering::Relaxed);
                if at != NONE {
                    overruns_at.push(at);
                }
                let error = drain(&mut file, &mut consumer, &mut buf).err();
                let _ = reply.send(finish(&mut file, &mut overruns_at, error));
            }
            Ok(Command::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => {
                let _ = drain(&mut file, &mut consumer, &mut buf);
                if file.is_some() {
                    let f = finish(&mut file, &mut overruns_at, Some("the program stopped recording".into()));
                    *ended.lock().unwrap() = Some(f);
                }
                return;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }

        // An input that has started and then goes quiet is lost, whether or not its driver says so.
        let now = shared.callbacks.load(Ordering::Relaxed);
        if now != callbacks {
            (callbacks, heard_at) = (now, Instant::now());
        } else if now > 0 && heard_at.elapsed() >= STALL && !shared.device_failed.load(Ordering::SeqCst) {
            if let Ok(mut e) = shared.device_error.lock() {
                e.get_or_insert_with(|| STALLED.to_string());
            }
            shared.device_failed.store(true, Ordering::SeqCst);
        }

        if file.is_some() {
            let at = shared.overrun_at.swap(NONE, Ordering::Relaxed);
            if at != NONE {
                overruns_at.push(at);
            }
            let mut fault = drain(&mut file, &mut consumer, &mut buf).err();
            if fault.is_none() && shared.device_failed.load(Ordering::SeqCst) {
                fault = Some(shared.device_error.lock().ok().and_then(|e| e.clone()).unwrap_or_else(|| "the input stopped working".into()));
            }
            if let Some(reason) = fault {
                // Stop taking audio, keep what is written, and leave the take for the program to collect. The ended
                // take is held locked from before the state says Idle until it is in place, so whoever sees Idle and
                // asks (`stop`, `levels`) waits the moment it takes and then finds the take and its reason.
                let mut slot = ended.lock().unwrap();
                shared.state.store(IDLE, Ordering::Release);
                let _ = drain(&mut file, &mut consumer, &mut buf);
                *slot = Some(finish(&mut file, &mut overruns_at, Some(reason)));
                continue;
            }
            if let Some(w) = file.as_mut() {
                if last_checkpoint.elapsed() >= CHECKPOINT {
                    let _ = w.checkpoint();
                    last_checkpoint = Instant::now();
                }
                if last_sync.elapsed() >= SYNC {
                    let _ = w.sync();
                    last_sync = Instant::now();
                }
            }
        } else {
            // Not recording: keep the ring empty.
            while consumer.pop().is_ok() {}
        }
        std::thread::sleep(POLL);
    }
}

/// A generated input for tests and for trying the program without a microphone: a 440 Hz tone at half scale, a pure
/// function of the frame number, delivered in 10 ms buffers paced by the clock.
pub struct TestSignal {
    stop: Arc<AtomicBool>,
    /// 0 while connected; then 1 when it stops delivering without a word, 2 when it stops and reports an error.
    unplugged: Arc<AtomicU8>,
    handle: Option<std::thread::JoinHandle<()>>,
}

/// How the test signal is unplugged: as some drivers do it (no more sound and no error) or as others do (an error).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unplug {
    Silently,
    WithError,
}

pub fn test_signal_sample(n: u64, rate: u32) -> f32 {
    (0.5 * (std::f64::consts::TAU * 440.0 * n as f64 / rate as f64).sin()) as f32
}

impl TestSignal {
    /// Starts feeding `input` (one channel, `rate`) until stopped.
    pub fn start(mut input: CaptureInput, rate: u32) -> TestSignal {
        let stop = Arc::new(AtomicBool::new(false));
        let unplugged = Arc::new(AtomicU8::new(0));
        let (s2, u2) = (stop.clone(), unplugged.clone());
        let fail = input.failure_handle();
        let handle = std::thread::spawn(move || {
            let start = Instant::now();
            let mut n = 0u64;
            let mut block = vec![0f32; rate as usize / 100 + 1];
            let mut reported = false;
            while !s2.load(Ordering::Relaxed) {
                match u2.load(Ordering::Relaxed) {
                    0 => {}
                    how => {
                        if how == 2 && !reported {
                            fail.fail("The input stopped: the device was unplugged (the test signal's simulated unplugging).".into());
                            reported = true;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                }
                let due = (start.elapsed().as_secs_f64() * rate as f64) as u64;
                while n < due {
                    let k = ((due - n) as usize).min(block.len());
                    for (i, x) in block[..k].iter_mut().enumerate() {
                        *x = test_signal_sample(n + i as u64, rate);
                    }
                    input.process(&block[..k], |x| x);
                    n += k as u64;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        TestSignal { stop, unplugged, handle: Some(handle) }
    }

    /// Stops delivering sound, as an unplugged device does, with or without reporting an error. It stays unplugged.
    pub fn unplug(&self, how: Unplug) {
        self.unplugged.store(if how == Unplug::WithError { 2 } else { 1 }, Ordering::Relaxed);
    }
}

impl Drop for TestSignal {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use crate::wav;

    /// Feeds frames directly, so tests decide exactly what arrives and when.
    fn feed(input: &mut CaptureInput, from: u64, n: u64, rate: u32) {
        let block: Vec<f32> = (from..from + n).map(|i| test_signal_sample(i, rate)).collect();
        for chunk in block.chunks(441) {
            input.process(chunk, |x| x);
        }
    }

    fn settle() {
        std::thread::sleep(Duration::from_millis(80));
    }

    /// Waits for a take to end by itself (the writer notices a fault on its next turn), up to two seconds.
    fn until_idle(rec: &Recorder) {
        let start = Instant::now();
        while rec.state() != State::Idle && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn record_pause_resume_stop_is_sample_exact() {
        let dir = TestDir::new("record-basic");
        let rate = 44100;
        let (rec, mut input) = Recorder::new(rate, 1, 0);
        // Listening before the take: metered, not written.
        feed(&mut input, 0, 4410, rate);
        let l = rec.levels();
        assert_eq!(l.state, State::Idle);
        assert!((l.peak_db - (-6.02)).abs() < 0.05, "{}", l.peak_db);
        assert!((l.rms_db - (-9.03)).abs() < 0.1, "{}", l.rms_db);
        let path = dir.path("take.wav");
        rec.start(path.clone(), 24).unwrap();
        feed(&mut input, 0, 22050, rate);
        settle();
        assert_eq!(rec.position(), 22050);
        assert_eq!(rec.pause(), Some(22050));
        feed(&mut input, 22050, 10000, rate); // paused: not written
        assert!(rec.resume());
        feed(&mut input, 32050, 22050, rate);
        let f = rec.stop().unwrap();
        assert_eq!(f, Finished { frames: 44100, interrupted: None, overruns_at: vec![], overrun_frames: 0 });
        let w = wav::read(&path).unwrap();
        assert!(w.issues.is_empty());
        assert_eq!(w.format, WavFormat::pcm(rate, 1, 24));
        let step = wav::quantisation_step(w.format);
        // The first half is frames 0..22050, the second 32050..54100: the paused 10,000 frames are not in the file.
        for (i, &x) in w.samples.iter().enumerate() {
            let src = if i < 22050 { i as u64 } else { i as u64 + 10000 };
            assert!((x - test_signal_sample(src, rate)).abs() <= step, "frame {i}");
        }
        assert!(rec.start(path, 24).is_err(), "a take never overwrites another");
    }

    #[test]
    fn monitoring_copies_the_input_only_when_on_and_never_changes_the_take() {
        let dir = TestDir::new("record-monitor");
        let (rec, mut input) = Recorder::new(48000, 1, 0);
        let (ring, mut heard) = rtrb::RingBuffer::<f32>::new(1000);
        input.attach_monitor(ring);
        input.process(&[0.25f32; 100], |x| x);
        assert_eq!(heard.slots(), 0, "monitoring is off until asked for");
        rec.set_monitor(true);
        rec.start(dir.path("m.wav"), 24).unwrap();
        input.process(&[0.5f32; 300], |x| x);
        input.process(&[0.1f32; 2000], |x| x); // more than the monitor ring holds: the headphones drop, the take does not
        assert!(rec.levels().monitoring);
        assert_eq!(heard.slots(), 1000);
        assert_eq!(heard.pop(), Ok(0.5));
        let l = rec.levels();
        assert!((l.take_peak_db - (-6.02)).abs() < 0.05, "the take's highest peak: {}", l.take_peak_db);
        let f = rec.stop().unwrap();
        assert_eq!((f.frames, f.overrun_frames), (2300, 0));
    }

    #[test]
    fn one_channel_of_a_stereo_device() {
        let dir = TestDir::new("record-channel");
        let (rec, mut input) = Recorder::new(48000, 2, 1);
        rec.start(dir.path("ch2.wav"), 24).unwrap();
        let stereo: Vec<f32> = (0..4800).flat_map(|i| [0.9, (i % 100) as f32 / 1000.0]).collect();
        input.process(&stereo, |x| x);
        let f = rec.stop().unwrap();
        assert_eq!(f.frames, 4800);
        let w = wav::read(&dir.path("ch2.wav")).unwrap();
        assert!(w.samples.iter().all(|&x| x < 0.1), "the right channel was kept");
    }

    #[test]
    fn overruns_are_counted_and_placed() {
        let dir = TestDir::new("record-overrun");
        // A tiny device rate makes the ring tiny (10 s of 100 Hz = 1,000 samples).
        let (rec, mut input) = Recorder::new(100, 1, 0);
        rec.start(dir.path("over.wav"), 16).unwrap();
        feed(&mut input, 0, 300, 100);
        settle();
        // More than the ring holds, faster than the writer drains it. No two of its samples are alike, so the file shows
        // which were kept: how many depends on how much the writer drains meanwhile, which differs between computers.
        let burst: Vec<f32> = (0..5000).map(|i| 0.1 + i as f32 / 10000.0).collect();
        input.process(&burst, |x| x);
        settle();
        feed(&mut input, 0, 100, 100);
        let f = rec.stop().unwrap();
        assert!(f.overrun_frames > 0, "{f:?}");
        let w = wav::read(&dir.path("over.wav")).unwrap();
        let step = wav::quantisation_step(w.format);
        let kept = w.samples[300..].iter().zip(&burst).take_while(|(x, b)| (*x - *b).abs() <= step).count() as u64;
        assert!(300 + kept >= 1000, "nothing is lost before the ring is full: {f:?}");
        assert_eq!(f.overruns_at.first(), Some(&(300 + kept)), "the loss is placed where it happened: {f:?}");
        assert_eq!(f.frames + f.overrun_frames, 300 + 5000 + 100, "every frame is either in the file or counted as lost");
    }

    #[test]
    fn a_lost_device_ends_the_take_and_keeps_its_audio() {
        let dir = TestDir::new("record-unplug");
        let (rec, mut input) = Recorder::new(44100, 1, 0);
        let handle = input.failure_handle();
        rec.start(dir.path("unplug.wav"), 24).unwrap();
        feed(&mut input, 0, 44100, 44100);
        settle();
        handle.fail("The microphone was unplugged.".into());
        until_idle(&rec);
        assert_eq!(rec.state(), State::Idle);
        let l = rec.levels();
        assert_eq!(l.interrupted.as_deref(), Some("The microphone was unplugged."));
        let f = rec.stop().unwrap();
        assert_eq!(f.frames, 44100);
        assert_eq!(f.interrupted.as_deref(), Some("The microphone was unplugged."));
        assert_eq!(wav::read(&dir.path("unplug.wav")).unwrap().frames(), 44100, "the audio before it is kept, as a complete file");
        assert!(rec.start(dir.path("again.wav"), 24).is_err(), "no new take on a lost device");
    }

    #[test]
    fn an_input_that_goes_quiet_ends_the_take_and_keeps_its_audio() {
        // Some drivers report nothing when a microphone is unplugged: the buffers simply stop coming.
        let dir = TestDir::new("record-quiet");
        let (rec, input) = Recorder::new(48000, 1, 0);
        let signal = TestSignal::start(input, 48000);
        rec.start(dir.path("quiet.wav"), 24).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        signal.unplug(Unplug::Silently);
        let at = rec.position();
        std::thread::sleep(STALL / 2);
        assert_eq!(rec.state(), State::Recording, "a moment's quiet is not a lost input");
        std::thread::sleep(STALL);
        assert_eq!(rec.state(), State::Idle, "the take ended by itself");
        let f = rec.stop().unwrap();
        assert_eq!(f.interrupted.as_deref(), Some(STALLED));
        assert!(f.frames >= at && f.frames > 48000 / 4, "everything delivered is kept: {} of {at}", f.frames);
        let w = wav::read(&dir.path("quiet.wav")).unwrap();
        assert_eq!((w.frames(), w.issues.is_empty()), (f.frames, true), "a complete file: {:?}", w.issues);
        assert!(rec.start(dir.path("again.wav"), 24).is_err(), "no new take on a lost input");
    }

    #[test]
    fn an_input_lost_while_listening_refuses_the_next_take() {
        let dir = TestDir::new("record-lost-idle");
        let (rec, input) = Recorder::new(48000, 1, 0);
        let signal = TestSignal::start(input, 48000);
        std::thread::sleep(Duration::from_millis(200));
        signal.unplug(Unplug::WithError);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rec.device_error().unwrap().contains("unplugged"));
        assert_eq!(rec.start(dir.path("never.wav"), 24).unwrap_err(), rec.device_error().unwrap());
        assert!(!dir.path("never.wav").exists(), "no empty take is made");
        // A recorder whose input has not started is not counted as lost (the device may be slow to begin).
        let (idle, _input) = Recorder::new(48000, 1, 0);
        std::thread::sleep(STALL + Duration::from_millis(200));
        assert!(idle.device_error().is_none());
    }

    #[test]
    fn a_full_disk_ends_the_take_and_keeps_what_was_written() {
        let dir = TestDir::new("record-full");
        let (rec, mut input) = Recorder::new(44100, 1, 0);
        rec.simulate_full_disk_after(30000);
        rec.start(dir.path("full.wav"), 24).unwrap();
        feed(&mut input, 0, 44100, 44100);
        until_idle(&rec);
        let f = rec.stop().unwrap();
        assert_eq!(f.frames, 30000);
        assert!(f.interrupted.unwrap().contains("disk is full"));
        let w = wav::read(&dir.path("full.wav")).unwrap();
        assert_eq!(w.frames(), 30000);
        assert!(w.issues.is_empty(), "the file is complete up to where the disk filled");
    }

    #[test]
    fn the_test_signal_records_in_real_time() {
        let dir = TestDir::new("record-signal");
        let (rec, input) = Recorder::new(44100, 1, 0);
        let signal = TestSignal::start(input, 44100);
        rec.start(dir.path("signal.wav"), 24).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        let f = rec.stop().unwrap();
        drop(signal);
        assert!(f.frames > 44100 / 2 && f.frames < 44100, "{}", f.frames);
        assert_eq!(f.overrun_frames, 0);
    }
}
