//! Recording sessions and their room tone in a chapter (checklist 7b.08). A session is a run of recordings made with
//! the same input, each started within `SESSION_GAP_SECONDS` of the one before ending; a pickup recorded another day
//! is a session of its own. When a chapter has audio from more than one session, the room tone heard in the pauses of
//! each is compared with that of the session most of the chapter comes from, in level and in character (its spectrum
//! in octave bands, the level difference set aside), and a session that differs is warned about: the joins between
//! them may be heard. Nothing is changed; the warning is for listening.

use crate::project::model::*;
use crate::project::timeline::{self, source_at};
use crate::render::Renderer;
use realfft::RealFftPlanner;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Recordings started within this long of the last one's end are the same session. A working value.
pub const SESSION_GAP_SECONDS: f64 = 2.0 * 3600.0;
/// A session's room tone louder or quieter than the main session's by this much is warned about. A working value.
pub const LEVEL_DB: f64 = 3.0;
/// And one whose spectrum differs by this much in an octave band, the level difference set aside. A working value.
pub const CHARACTER_DB: f64 = 5.0;
/// The least room tone (pauses) in a session's audio for it to be compared. A working value.
pub const MIN_ROOM_SECONDS: f64 = 0.5;
/// A frame is room tone when it is within this of the session's quietest frames (its 5th percentile).
pub const ROOM_RANGE_DB: f64 = 4.0;
/// And the session's speech stands at least this far over them, so its quietest frames are pauses, not words.
pub const MIN_CONTRAST_DB: f64 = 15.0;
/// The octave bands compared, by their centres (Hz).
pub const OCTAVES: [f64; 8] = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// Seconds since 1970 from a time as the program writes it ("2026-12-19T14:03:22.5Z", UTC); None if unreadable.
pub fn parse_utc(s: &str) -> Option<f64> {
    let s = s.trim().strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|v| v.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':');
    let (h, min, sec) = (t.next()?.parse::<f64>().ok()?, t.next()?.parse::<f64>().ok()?, t.next()?.parse::<f64>().ok()?);
    // Days since 1970-01-01 from a civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + h * 3600.0 + min * 60.0 + sec)
}

/// A recording session: numbered from 1 in the order they began.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Session {
    pub number: usize,
    pub device: String,
    pub started: String,
    pub takes: Vec<String>,
}

/// The book's sessions, from its readings and room tone (repairs are made by the program, not recorded).
pub fn sessions(m: &Manifest) -> Vec<Session> {
    let mut takes: Vec<(&Take, f64)> = m.takes.iter().filter(|t| t.kind != TakeKind::Repair).filter_map(|t| parse_utc(&t.started).map(|s| (t, s))).collect();
    takes.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<Session> = Vec::new();
    let mut last_end = f64::NEG_INFINITY;
    for (t, start) in takes {
        let same = out.last().is_some_and(|s| s.device == t.device.name) && start - last_end <= SESSION_GAP_SECONDS;
        if !same {
            out.push(Session { number: out.len() + 1, device: t.device.name.clone(), started: t.started.clone(), takes: Vec::new() });
        }
        out.last_mut().expect("pushed above").takes.push(t.id.clone());
        last_end = last_end.max(start + t.frames as f64 / t.sample_rate.max(1) as f64);
    }
    out
}

/// One session's room tone in a chapter, and how it compares with the main session's.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionRoom {
    pub session: usize,
    pub started: String,
    pub device: String,
    /// How much of the chapter comes from it.
    pub seconds: f64,
    /// Whether most of the chapter comes from it: the others are compared with it.
    pub main: bool,
    /// Its room tone's level (dB RMS) and how much of it was measured; None when there was too little, or it was unsure.
    pub room_db: Option<f64>,
    pub room_seconds: f64,
    /// Its room tone in `OCTAVES` (dB).
    pub bands_db: Vec<f64>,
    /// Against the main session: how much louder its room tone is, and the octave band that differs most once that is
    /// set aside (its centre and by how much: positive, more of it here).
    pub level_diff_db: Option<f64>,
    pub character_hz: Option<f64>,
    pub character_diff_db: Option<f64>,
    /// What needs listening, in words; or why it could not be compared.
    pub warning: Option<String>,
    pub unsure: Option<String>,
}

fn frame_len(rate: u32) -> usize {
    ((rate as f64 * 0.043) as usize).next_power_of_two()
}

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * p).round() as usize]
}

/// The session heard over a whole frame `[at, at + n)`, if one is.
fn session_at(tl: &Timeline, of: &HashMap<String, usize>, at: u64, n: u64) -> Option<usize> {
    let a = of.get(source_at(tl, at)?.0).copied()?;
    let b = of.get(source_at(tl, at + n - 1)?.0).copied()?;
    (a == b).then_some(a)
}

/// Each session's room tone in a chapter's edited audio, compared with the main session's. A chapter from one session
/// has one entry and nothing to compare.
pub fn compare(root: &Path, m: &Manifest, section: &str) -> Result<Vec<SessionRoom>, String> {
    let tl = m.timeline(section).ok_or("this section has no edit yet")?;
    let all = sessions(m);
    let of: HashMap<String, usize> = all.iter().flat_map(|s| s.takes.iter().map(move |t| (t.clone(), s.number))).collect();
    let rate = tl.sample_rate;
    let n = frame_len(rate);
    let length = timeline::length(&tl.segments);
    let frames = (length / n as u64) as usize;
    // First pass: each frame's level and session.
    let mut r = Renderer::new(root, m, tl);
    let mut buf = vec![0f32; n];
    // Each session's frames, with their levels.
    let mut by: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for f in 0..frames {
        let at = (f * n) as u64;
        let Some(s) = session_at(tl, &of, at, n as u64) else { continue };
        r.render(at, &mut buf)?;
        let ms = buf.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / n as f64;
        by.entry(s).or_default().push((f, 10.0 * ms.max(1e-20).log10()));
    }
    let frame_seconds = n as f64 / rate as f64;
    // Room frames per session, then their spectra in a second pass.
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let w: Vec<f64> = (0..n).map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / n as f64).cos()).collect();
    let mut input = vec![0f64; n];
    let mut spec = fft.make_output_vec();
    let mut out: Vec<SessionRoom> = Vec::new();
    let mut numbers: Vec<usize> = by.keys().copied().collect();
    numbers.sort();
    for s in numbers {
        let frames = &by[&s];
        let info = &all[s - 1];
        let ls: Vec<f64> = frames.iter().map(|x| x.1).collect();
        let (low, loud) = (percentile(&ls, 0.05), percentile(&ls, 0.9));
        let room: Vec<usize> = frames.iter().filter(|x| x.1 <= low + ROOM_RANGE_DB).map(|x| x.0).collect();
        let room_seconds = room.len() as f64 * frame_seconds;
        let mut entry = SessionRoom {
            session: s,
            started: info.started.clone(),
            device: info.device.clone(),
            seconds: frames.len() as f64 * frame_seconds,
            main: false,
            room_db: None,
            room_seconds,
            bands_db: Vec::new(),
            level_diff_db: None,
            character_hz: None,
            character_diff_db: None,
            warning: None,
            unsure: None,
        };
        if loud - low < MIN_CONTRAST_DB {
            entry.unsure = Some("its audio in this chapter has no clear pauses to measure the room tone in".into());
        } else if room_seconds < MIN_ROOM_SECONDS {
            entry.unsure = Some(format!("its audio in this chapter has under {MIN_ROOM_SECONDS} s of pauses to measure the room tone in"));
        } else {
            let mut bands = [0f64; 8];
            let mut power = 0.0;
            for &f in &room {
                r.render((f * n) as u64, &mut buf)?;
                power += buf.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / n as f64;
                for k in 0..n {
                    input[k] = buf[k] as f64 * w[k];
                }
                if fft.process(&mut input, &mut spec).is_err() {
                    continue;
                }
                for (k, c) in spec.iter().enumerate() {
                    let hz = k as f64 * rate as f64 / n as f64;
                    if let Some(b) = OCTAVES.iter().position(|&c| hz >= c / std::f64::consts::SQRT_2 && hz < c * std::f64::consts::SQRT_2) {
                        bands[b] += c.norm_sqr();
                    }
                }
            }
            entry.room_db = Some(10.0 * (power / room.len() as f64).max(1e-20).log10());
            entry.bands_db = bands.iter().map(|b| 10.0 * (b / room.len() as f64).max(1e-30).log10()).collect();
        }
        out.push(entry);
    }
    // The main session: the one most of the chapter comes from, among those measured.
    let main = out.iter().filter(|e| e.room_db.is_some()).max_by(|a, b| a.seconds.total_cmp(&b.seconds)).map(|e| e.session);
    let Some(main) = main else { return Ok(out) };
    let (main_db, main_bands) = out.iter().find(|e| e.session == main).map(|e| (e.room_db.expect("measured"), e.bands_db.clone())).expect("found above");
    for e in &mut out {
        e.main = e.session == main;
        let (Some(db), false) = (e.room_db, e.main) else { continue };
        let level = db - main_db;
        // The octave band that differs most once the overall difference is set aside.
        let diffs: Vec<f64> = e.bands_db.iter().zip(&main_bands).map(|(a, b)| a - b).collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let (k, worst) = diffs.iter().map(|d| d - mean).enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).expect("eight bands");
        e.level_diff_db = Some(level);
        e.character_hz = Some(OCTAVES[k]);
        e.character_diff_db = Some(worst);
        let mut what = Vec::new();
        if level.abs() >= LEVEL_DB {
            what.push(format!("its room tone is {:.1} dB {} than session {main}'s", level.abs(), if level > 0.0 { "louder" } else { "quieter" }));
        }
        if worst.abs() >= CHARACTER_DB {
            what.push(format!("it sounds different: {:.1} dB {} around {} Hz", worst.abs(), if worst > 0.0 { "more" } else { "less" }, OCTAVES[k]));
        }
        if !what.is_empty() {
            e.warning = Some(format!("{}; listen at the joins between them", what.join(", and ")));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_and_sessions_split_by_input_and_by_time_apart() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_utc("2026-12-19T14:03:22.5Z"), Some(1_797_689_002.5));
        assert_eq!(parse_utc("2024-02-29T00:00:00Z").unwrap() - parse_utc("2024-02-28T00:00:00Z").unwrap(), 86_400.0);
        assert_eq!(parse_utc("yesterday"), None);
        let mut m = crate::project::timeline::tests::manifest_with(&[("t-1", TakeKind::Reading, 48000 * 600), ("t-2", TakeKind::Reading, 48000 * 600), ("t-3", TakeKind::Reading, 48000 * 60), ("t-4", TakeKind::RoomTone, 48000 * 5), ("t-5", TakeKind::Repair, 100)]);
        let at = ["2026-12-18T18:00:00Z", "2026-12-18T18:15:00Z", "2026-12-19T23:30:00Z", "2026-12-19T23:00:00Z", "2026-12-19T23:40:00Z"];
        for (t, s) in m.takes.iter_mut().zip(at) {
            t.started = s.into();
        }
        let s = sessions(&m);
        assert_eq!(s.iter().map(|s| s.takes.clone()).collect::<Vec<_>>(), vec![vec!["t-1".to_string(), "t-2".into()], vec!["t-4".into(), "t-3".into()]], "{s:?}");
        assert_eq!(s[1].number, 2);
        // Another input, minutes later, is another session.
        m.takes[1].device.name = "USB microphone".into();
        assert_eq!(sessions(&m).len(), 3);
    }
}
