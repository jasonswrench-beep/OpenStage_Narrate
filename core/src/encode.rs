//! MP3 encoding through LAME loaded at run time (checklist 7.06, decision D3). No encoder is linked into the engine:
//! `Lame::load` opens `libmp3lame.dll` (LGPL, replaceable by the user) and finds LAME's standard functions in it.
//! Without the DLL everything else works, and encoding says why it cannot run.
//!
//! A part of a master is read a stretch at a time, converted to 44.1 kHz when the master is at another rate (the
//! master itself is never changed), and encoded as constant-bitrate mono MP3 with LAME's Info tag in the first frame
//! (encoder delay and padding, so players can play it gaplessly). The written file is then scanned frame by frame:
//! the result is what the file holds, not what was asked for.

use crate::mp3::{self, BitrateMode, ChannelMode, MpegVersion, StreamTag};
use crate::resample;
use crate::wav::WavReader;
use std::ffi::{c_char, c_int, c_uchar, c_void, CStr};
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

type Gfp = *mut c_void;

/// The functions of LAME's interface (`lame.h`) the encoder uses.
pub struct Lame {
    _lib: libloading::Library,
    path: PathBuf,
    init: unsafe extern "C" fn() -> Gfp,
    set_num_channels: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_in_samplerate: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_out_samplerate: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_brate: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_mode: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_quality: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_vbr: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    set_write_vbr_tag: unsafe extern "C" fn(Gfp, c_int) -> c_int,
    init_params: unsafe extern "C" fn(Gfp) -> c_int,
    encode_float: unsafe extern "C" fn(Gfp, *const f32, *const f32, c_int, *mut c_uchar, c_int) -> c_int,
    flush: unsafe extern "C" fn(Gfp, *mut c_uchar, c_int) -> c_int,
    lametag: unsafe extern "C" fn(Gfp, *mut c_uchar, usize) -> usize,
    close: unsafe extern "C" fn(Gfp) -> c_int,
    version: unsafe extern "C" fn() -> *const c_char,
}

/// LAME's `MONO` mode and `vbr_off`.
const MODE_MONO: c_int = 3;
const VBR_OFF: c_int = 0;

impl Lame {
    /// The library's usual name on this system: a DLL on Windows, a dylib on macOS (built by
    /// tools/build-lame-dll.ps1 and tools/build-lame-dylib.sh), a shared object elsewhere.
    #[cfg(windows)]
    pub const FILE: &'static str = "libmp3lame.dll";
    #[cfg(target_os = "macos")]
    pub const FILE: &'static str = "libmp3lame.dylib";
    #[cfg(not(any(windows, target_os = "macos")))]
    pub const FILE: &'static str = "libmp3lame.so";

    /// Loads LAME from a DLL. The error says, in words, what is missing.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("the MP3 encoder ({}) is not installed at {}: MP3 files cannot be made until it is", Self::FILE, path.display()));
        }
        // SAFETY: loading a library runs its initialisation; this is LAME, chosen by the person who installed it.
        let lib = unsafe { libloading::Library::new(path) }.map_err(|e| format!("the MP3 encoder at {} could not be loaded: {e}", path.display()))?;
        macro_rules! f {
            ($name:literal) => {
                // SAFETY: the signature is LAME's own (lame.h), the same in every libmp3lame since 3.100.
                *unsafe { lib.get(concat!($name, "\0").as_bytes()) }.map_err(|_| format!("{} is not LAME 3.100 or later: it has no {}", path.display(), $name))?
            };
        }
        Ok(Self {
            init: f!("lame_init"),
            set_num_channels: f!("lame_set_num_channels"),
            set_in_samplerate: f!("lame_set_in_samplerate"),
            set_out_samplerate: f!("lame_set_out_samplerate"),
            set_brate: f!("lame_set_brate"),
            set_mode: f!("lame_set_mode"),
            set_quality: f!("lame_set_quality"),
            set_vbr: f!("lame_set_VBR"),
            set_write_vbr_tag: f!("lame_set_bWriteVbrTag"),
            init_params: f!("lame_init_params"),
            encode_float: f!("lame_encode_buffer_ieee_float"),
            flush: f!("lame_encode_flush"),
            lametag: f!("lame_get_lametag_frame"),
            close: f!("lame_close"),
            version: f!("get_lame_version"),
            path: path.to_path_buf(),
            _lib: lib,
        })
    }

    pub fn version(&self) -> String {
        // SAFETY: get_lame_version returns a static, NUL-terminated string.
        unsafe { CStr::from_ptr((self.version)()) }.to_string_lossy().into_owned()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// What every MP3 is made with: the same for every file, so output is repeatable.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mp3Settings {
    pub sample_rate: u32,
    pub kbps: u32,
    /// LAME's quality (0 best, 9 fastest); 2 is LAME's "near best".
    pub quality: u8,
}

impl Default for Mp3Settings {
    fn default() -> Self {
        // ACX: 44.1 kHz, constant bitrate, at least 192 kbps (the profile's acx.file.sample_rate and acx.file.bitrate).
        Self { sample_rate: 44100, kbps: 192, quality: 2 }
    }
}

/// One encoder session (LAME's global flags), closed when dropped.
struct Session<'a> {
    lame: &'a Lame,
    gfp: Gfp,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // SAFETY: gfp came from lame_init and is closed once.
        unsafe { (self.lame.close)(self.gfp) };
    }
}

impl<'a> Session<'a> {
    fn new(lame: &'a Lame, s: &Mp3Settings) -> Result<Self, String> {
        // Sessions start one at a time: LAME fills shared tables the first time it starts, and several files are
        // encoded at once (crate::par). Once started, each session has state of its own.
        static STARTING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: LAME's documented call sequence: init, set parameters, init_params.
        unsafe {
            let gfp = (lame.init)();
            if gfp.is_null() {
                return Err("LAME could not start".into());
            }
            let me = Self { lame, gfp };
            let rate = s.sample_rate as c_int;
            let ok = (lame.set_num_channels)(gfp, 1) == 0
                && (lame.set_in_samplerate)(gfp, rate) == 0
                && (lame.set_out_samplerate)(gfp, rate) == 0
                && (lame.set_brate)(gfp, s.kbps as c_int) == 0
                && (lame.set_mode)(gfp, MODE_MONO) == 0
                && (lame.set_quality)(gfp, s.quality as c_int) == 0
                && (lame.set_vbr)(gfp, VBR_OFF) == 0
                && (lame.set_write_vbr_tag)(gfp, 1) == 0;
            if !ok || (lame.init_params)(gfp) < 0 {
                return Err(format!("LAME refused the settings ({} Hz, {} kbps CBR, mono)", s.sample_rate, s.kbps));
            }
            Ok(me)
        }
    }

    fn encode(&mut self, samples: &[f32], out: &mut Vec<u8>) -> Result<(), String> {
        for chunk in samples.chunks(1 << 16) {
            let room = chunk.len() * 5 / 4 + 7200;
            let start = out.len();
            out.resize(start + room, 0);
            // SAFETY: the buffer has the room LAME documents (1.25 × samples + 7200 bytes); pcm_r is ignored in mono.
            let n = unsafe { (self.lame.encode_float)(self.gfp, chunk.as_ptr(), chunk.as_ptr(), chunk.len() as c_int, out[start..].as_mut_ptr(), room as c_int) };
            if n < 0 {
                out.truncate(start);
                return Err(format!("LAME stopped with error {n}"));
            }
            out.truncate(start + n as usize);
        }
        Ok(())
    }

    fn flush(&mut self, out: &mut Vec<u8>) -> Result<(), String> {
        let start = out.len();
        out.resize(start + 7200, 0);
        // SAFETY: 7200 bytes is the flush size LAME documents.
        let n = unsafe { (self.lame.flush)(self.gfp, out[start..].as_mut_ptr(), 7200) };
        if n < 0 {
            return Err(format!("LAME could not finish (error {n})"));
        }
        out.truncate(start + n as usize);
        Ok(())
    }

    fn lametag(&mut self) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        // SAFETY: LAME writes at most `size` bytes and returns the frame's size.
        let n = unsafe { (self.lame.lametag)(self.gfp, buf.as_mut_ptr(), buf.len()) };
        buf.truncate(if n <= buf.len() { n } else { 0 });
        buf
    }
}

/// What an encoded file holds, read back from its frames.
#[derive(Debug, Clone, PartialEq)]
pub struct Encoded {
    pub file: PathBuf,
    pub bytes: u64,
    pub frames: u64,
    pub seconds: f64,
    /// The source stretch's length.
    pub source_seconds: f64,
    pub lame_version: String,
    pub settings: Mp3Settings,
    /// What the scan found against the settings, in words (empty when the file is as asked).
    pub problems: Vec<String>,
}

/// Encodes frames `from..to` of a mono WAV master into a new MP3 (never over an existing file). `progress` is told
/// the frames done and the total after each stretch and returns false to cancel, which removes the partial file.
pub fn encode_wav(lame: &Lame, settings: &Mp3Settings, master: &Path, from: u64, to: u64, out: &Path, mut progress: impl FnMut(u64, u64) -> bool) -> Result<Encoded, String> {
    let mut rd = WavReader::open(master).map_err(|e| format!("{} cannot be read: {e}", master.display()))?;
    if rd.format.channels != 1 {
        return Err(format!("{} is not mono", master.display()));
    }
    let to = to.min(rd.frames());
    if from >= to {
        return Err("there is nothing to encode in that stretch".into());
    }
    let rate = rd.format.sample_rate;
    rd.seek_frame(from).map_err(|e| e.to_string())?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| format!("could not create {}: {e}", out.display()))?;
    let result = (|| -> Result<(), String> {
        let mut session = Session::new(lame, settings)?;
        let mut conv = resample::Stream::new(rate, settings.sample_rate, to - from)?;
        let (mut buf, mut conv_out, mut mp3) = (Vec::new(), Vec::new(), Vec::new());
        let mut at = from;
        while at < to {
            let n = (to - at).min(rate as u64) as usize;
            buf.clear();
            let got = rd.read_frames(n, &mut buf).map_err(|e| e.to_string())?;
            if got == 0 {
                return Err(format!("{} ended early", master.display()));
            }
            at += got as u64;
            conv_out.clear();
            conv.push(&buf, &mut conv_out)?;
            mp3.clear();
            session.encode(&conv_out, &mut mp3)?;
            file.write_all(&mp3).map_err(|e| e.to_string())?;
            if !progress(at - from, to - from) {
                return Err("cancelled".into());
            }
        }
        conv_out.clear();
        conv.finish(&mut conv_out)?;
        mp3.clear();
        session.encode(&conv_out, &mut mp3)?;
        session.flush(&mut mp3)?;
        file.write_all(&mp3).map_err(|e| e.to_string())?;
        // LAME kept the first frame for its Info tag; fill it in now the stream is complete.
        let tag = session.lametag();
        if !tag.is_empty() {
            file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            file.write_all(&tag).map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())
    })();
    drop(file);
    if let Err(e) = result {
        let _ = std::fs::remove_file(out);
        return Err(e);
    }
    let source_seconds = (to - from) as f64 / rate as f64;
    verify(out, settings, source_seconds, lame.version())
}

/// Scans an MP3 frame by frame against the settings.
pub fn verify(path: &Path, settings: &Mp3Settings, source_seconds: f64, lame_version: String) -> Result<Encoded, String> {
    let data = std::fs::read(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    let s = mp3::scan(&data);
    let mut problems = Vec::new();
    if s.version != Some(MpegVersion::Mpeg1) {
        problems.push(format!("not MPEG-1 Layer III ({:?})", s.version));
    }
    if s.sample_rates != [settings.sample_rate] {
        problems.push(format!("sample rates {:?}, not {} Hz", s.sample_rates, settings.sample_rate));
    }
    if s.channel_modes != [ChannelMode::Mono] {
        problems.push(format!("channel modes {:?}, not mono", s.channel_modes));
    }
    if s.bitrate_mode != (BitrateMode::Cbr { kbps: settings.kbps }) {
        problems.push(format!("bitrate {:?}, not {} kbps constant", s.bitrate_mode, settings.kbps));
    }
    if s.tag != Some(StreamTag::Info) {
        problems.push(format!("no LAME Info tag in the first frame ({:?}), so players cannot skip the encoder's delay", s.tag));
    }
    if s.unsynced_bytes > 0 || s.truncated_last_frame {
        problems.push(format!("damaged: {} bytes outside frames{}", s.unsynced_bytes, if s.truncated_last_frame { ", last frame cut short" } else { "" }));
    }
    // LAME adds its delay and padding (well under a tenth of a second); the Info tag tells players to skip them.
    if (s.duration_seconds - source_seconds).abs() > 0.1 {
        problems.push(format!("{:.3} s long, the source {:.3} s", s.duration_seconds, source_seconds));
    }
    Ok(Encoded { file: path.to_path_buf(), bytes: data.len() as u64, frames: s.frames, seconds: s.duration_seconds, source_seconds, lame_version, settings: settings.clone(), problems })
}
