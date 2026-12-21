//! Room on the disk (checklist 8.02): how much is free where a project lives, how long a recording that leaves, and
//! whether mastering or the package will fit. Only warnings: a disk that fills loses nothing finished (8.03), so
//! nothing is refused here; the narrator is told early enough to make room before a session or a delivery.

use serde::Serialize;
use std::path::Path;

/// Kept aside before anything is counted as room for audio: saving the project, its journal, peaks and the
/// package's checks write a little too.
pub const RESERVE_BYTES: u64 = 64 << 20;
/// Less recording time than this left is a warning.
pub const LOW_MINUTES: f64 = 60.0;
/// Less than this, a strong one: a take may stop before the passage ends.
pub const VERY_LOW_MINUTES: f64 = 10.0;

/// The bytes free on the drive that holds `folder`, as the system reports them to this user (quotas included).
#[cfg(windows)]
pub fn free_bytes(folder: &Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: a nul-terminated wide string and three valid out-pointers, as the function requires.
    if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free) } == 0 {
        return Err(format!("could not read the free space of {}: {}", folder.display(), std::io::Error::last_os_error()));
    }
    Ok(available)
}

/// The bytes free on the drive that holds `folder` for this user: blocks available to someone who is not the
/// administrator (`f_bavail`), times the block size.
#[cfg(unix)]
pub fn free_bytes(folder: &Path) -> Result<u64, String> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(folder.as_os_str().as_bytes()).map_err(|_| format!("{} has a nul in its name", folder.display()))?;
    // SAFETY: a zeroed statvfs is a valid value of the struct, and statvfs is given a nul-terminated path and a
    // pointer to it.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(format!("could not read the free space of {}: {}", folder.display(), std::io::Error::last_os_error()));
    }
    #[allow(clippy::unnecessary_cast)] // the field types differ between macOS and Linux
    Ok(s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(not(any(windows, unix)))]
pub fn free_bytes(folder: &Path) -> Result<u64, String> {
    Err(format!("free space cannot be read on this system ({})", folder.display()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Enough,
    Low,
    VeryLow,
}

/// Room for recording, in words for the page.
#[derive(Debug, Clone, Serialize)]
pub struct Room {
    pub free_bytes: u64,
    /// Minutes of recording that fit in what is free beyond the reserve, at the given format.
    pub minutes: f64,
    pub level: Level,
    /// Said when the level is not Enough.
    pub words: Option<String>,
}

/// Bytes a second of one channel of recording at `rate` and `bits`.
pub fn bytes_per_second(rate: u32, bits: u16) -> u64 {
    rate as u64 * (bits as u64 / 8)
}

/// How long a recording fits in `free` bytes, and the warning that goes with it.
pub fn room(free: u64, rate: u32, bits: u16) -> Room {
    let usable = free.saturating_sub(RESERVE_BYTES);
    let minutes = usable as f64 / bytes_per_second(rate, bits).max(1) as f64 / 60.0;
    let level = if minutes < VERY_LOW_MINUTES {
        Level::VeryLow
    } else if minutes < LOW_MINUTES {
        Level::Low
    } else {
        Level::Enough
    };
    let words = match level {
        Level::Enough => None,
        Level::Low => Some(format!("The disk is getting full: {} free, about {} of recording. Make room before a long session.", size_words(free), minutes_words(minutes))),
        Level::VeryLow => Some(format!(
            "The disk is nearly full: {} free, about {} of recording. A take stops by itself when the disk is full (what was recorded is kept); make room before you record.",
            size_words(free),
            minutes_words(minutes)
        )),
    };
    Room { free_bytes: free, minutes, level, words }
}

/// The same, for a take being recorded that has `recorded` frames already: one WAV file holds 4 GB at most (about 8
/// hours at 48 kHz and 24 bits, 2 hours at 192 kHz), so a take near that limit ends sooner than the disk fills. Said
/// in the last ten minutes, when it is the nearer end.
pub fn room_in_take(disk: Room, recorded: u64, rate: u32, bits: u16) -> Room {
    let most = crate::wav::max_data_bytes(crate::wav::WavFormat::pcm(rate, 1, bits));
    let left = most.saturating_sub(recorded * (bits as u64 / 8));
    let minutes = left as f64 / bytes_per_second(rate, bits).max(1) as f64 / 60.0;
    if minutes >= VERY_LOW_MINUTES || minutes >= disk.minutes {
        return disk;
    }
    let words = format!("This take is nearly as long as one file can be (4 GB): about {} left in it. Stop at a good place and start another take; a take that reaches the limit stops by itself, and what was recorded is kept.", minutes_words(minutes));
    Room { free_bytes: disk.free_bytes, minutes, level: Level::VeryLow, words: Some(words) }
}

/// A warning when a job needing `need` bytes will not fit in `free` (beyond the reserve), or None.
pub fn will_not_fit(job: &str, need: u64, free: u64) -> Option<String> {
    (need.saturating_add(RESERVE_BYTES) > free).then(|| {
        format!("{job} needs about {}, and {} is free. It stops when the disk is full (what was finished is kept); make room first.", size_words(need), size_words(free))
    })
}

/// Bytes the masters of these lengths take (mono, 24-bit, as `masters` writes them).
pub fn master_bytes(frames: impl IntoIterator<Item = u64>) -> u64 {
    frames.into_iter().map(|f| 44 + f * 3).sum()
}

/// Bytes the package's MP3 files take, for these lengths in seconds at `kbps` (constant bit rate), with the room
/// its checks and copies need beside them (one more of the largest file).
pub fn package_bytes(seconds: impl IntoIterator<Item = f64>, kbps: u32) -> u64 {
    let sizes: Vec<u64> = seconds.into_iter().map(|s| (s * kbps as f64 * 125.0).ceil() as u64 + 4096).collect();
    sizes.iter().sum::<u64>() + sizes.iter().copied().max().unwrap_or(0)
}

pub fn size_words(bytes: u64) -> String {
    let mb = bytes as f64 / (1u64 << 20) as f64;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

fn minutes_words(m: f64) -> String {
    if m >= 120.0 {
        format!("{:.1} hours", m / 60.0)
    } else if m < 1.0 {
        "less than a minute".into()
    } else {
        format!("{} minute{}", m.floor(), if m.floor() == 1.0 { "" } else { "s" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn recording_time_left_and_its_warnings() {
        // 48 kHz, 24-bit, one channel: 144 000 bytes a second, about 494 MB an hour.
        assert_eq!(bytes_per_second(48000, 24), 144_000);
        let hour = 144_000 * 3600;
        let r = room(RESERVE_BYTES + 2 * hour, 48000, 24);
        assert_eq!((r.level, r.words.is_none()), (Level::Enough, true));
        assert!((r.minutes - 120.0).abs() < 1e-9);
        let r = room(RESERVE_BYTES + hour / 2, 48000, 24);
        assert_eq!(r.level, Level::Low);
        assert!(r.words.as_deref().unwrap().contains("about 30 minutes of recording"), "{:?}", r.words);
        let r = room(RESERVE_BYTES + 144_000 * 60 * 5, 48000, 24);
        assert_eq!(r.level, Level::VeryLow);
        assert!(r.words.as_deref().unwrap().contains("about 5 minutes"), "{:?}", r.words);
        // Within the reserve: nothing left for audio.
        let r = room(RESERVE_BYTES / 2, 48000, 24);
        assert_eq!((r.level, r.minutes), (Level::VeryLow, 0.0));
        assert!(r.words.as_deref().unwrap().contains("less than a minute"));
        // 16-bit takes half as much.
        assert!((room(RESERVE_BYTES + hour, 48000, 16).minutes - 90.0).abs() < 1e-9);
        // The edges are where they say: exactly an hour is enough, a byte less is not.
        assert_eq!(room(RESERVE_BYTES + hour, 48000, 24).level, Level::Enough);
        assert_eq!(room(RESERVE_BYTES + hour - 1, 48000, 24).level, Level::Low);
    }

    #[test]
    fn a_take_near_the_most_a_file_can_hold() {
        let disk = || room(1 << 40, 48000, 24);
        // 8 hours 17 minutes at 48 kHz, 24-bit; just over 2 hours at 192 kHz.
        let most = |rate| (crate::wav::max_data_bytes(crate::wav::WavFormat::pcm(rate, 1, 24)) / 3) as f64 / rate as f64;
        assert!((most(48000) / 3600.0 - 8.285).abs() < 0.001 && (most(192_000) / 3600.0 - 2.071).abs() < 0.001);
        let at = |minutes_left: f64, rate: u32| ((most(rate) - minutes_left * 60.0) * rate as f64) as u64;
        assert!(room_in_take(disk(), 0, 48000, 24).words.is_none());
        assert_eq!(room_in_take(disk(), at(11.0, 48000), 48000, 24).level, Level::Enough);
        for rate in [48000, 192_000] {
            let r = room_in_take(disk(), at(5.5, rate), rate, 24);
            assert_eq!(r.level, Level::VeryLow);
            assert!(r.words.as_deref().unwrap().contains("about 5 minutes left in it"), "{:?}", r.words);
        }
        assert!(room_in_take(disk(), u64::MAX / 8, 48000, 24).words.unwrap().contains("less than a minute"));
        // A disk that fills sooner is the warning that matters.
        let nearly_full = room(RESERVE_BYTES + 144_000 * 60 * 2, 48000, 24);
        assert!(room_in_take(nearly_full, at(5.0, 48000), 48000, 24).words.unwrap().starts_with("The disk is nearly full"));
    }

    #[test]
    fn what_mastering_and_the_package_need() {
        // A master: a header and three bytes a frame (the demo book's credits: 412 800 frames, 1 238 444 bytes).
        assert_eq!(master_bytes([412_800]), 1_238_444);
        // One hour at 192 kbps is 86.4 MB, and the room for one more of the largest file beside it.
        assert_eq!(package_bytes([3600.0], 192), 2 * (86_400_000 + 4096));
        assert!(will_not_fit("Mastering", 100 * MB, 500 * MB).is_none());
        let w = will_not_fit("Making the package", 100 * MB, 120 * MB).unwrap();
        assert!(w.starts_with("Making the package needs about 100 MB, and 120 MB is free."), "{w}");
    }

    #[test]
    fn sizes_in_words() {
        assert_eq!(size_words(5 * MB / 2), "2.5 MB");
        assert_eq!(size_words(568 * 1024), "0.6 MB");
        assert_eq!(size_words(300 * MB), "300 MB");
        assert_eq!(size_words(3 * 1024 * MB / 2), "1.5 GB");
    }

    #[test]
    fn free_space_is_read() {
        let free = free_bytes(&std::env::temp_dir()).unwrap();
        assert!(free > 0);
        #[cfg(windows)]
        assert!(free_bytes(Path::new("Q:\\no such drive\\at all")).is_err() || Path::new("Q:\\").exists());
        #[cfg(unix)]
        assert!(free_bytes(Path::new("/no such folder/at all")).is_err());
    }
}
