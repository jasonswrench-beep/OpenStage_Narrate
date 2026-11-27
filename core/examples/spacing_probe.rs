//! Development aid: shows what the spacing estimate sees at each end of a file: the room tone, the threshold, where it
//! puts the reading's edges, and every run of windows above the room tone outside the reading, with its time and level.
//!   cargo run --release -p narrate-core --example spacing_probe -- FILE...
use narrate_core::{intake, roomtone, spacing};

fn main() {
    for path in std::env::args().skip(1) {
        let i = intake::inspect(std::path::Path::new(&path));
        let Some(a) = i.analysis else { continue };
        let room = roomtone::find(&a);
        let rt = room.noise_floor.rms_db();
        let sp = spacing::estimate(&a, rt);
        let c = sp.content.unwrap();
        println!("\n{} ({:.2} s)", i.file_name, a.duration_seconds);
        println!("  room tone {:?}  threshold {:.1}  reading {:.2} to {:.2}", rt.map(|x| (x * 10.0).round() / 10.0), sp.threshold_db, c.start_seconds, c.end_seconds);
        println!("  head {:?} {:?}", sp.head_confidence, sp.head_note);
        println!("  tail {:?} {:?}", sp.tail_confidence, sp.tail_note);
        let room_db = rt.unwrap_or(-90.0).max(-90.0);
        let first = (c.start_seconds / a.window_seconds).round() as usize;
        let last = ((c.end_seconds / a.window_seconds).round() as usize).min(a.window_count());
        for (label, range) in [("before", 0..first), ("after", last..a.window_count())] {
            let mut run: Option<(usize, f64)> = None;
            for w in range.clone().chain(std::iter::once(usize::MAX)) {
                let loud = w != usize::MAX && a.window_db(w) > room_db + 12.0;
                match (loud, run) {
                    (true, None) => run = Some((w, a.window_db(w))),
                    (true, Some((s, m))) => run = Some((s, m.max(a.window_db(w)))),
                    (false, Some((s, m))) => {
                        println!("    {label}: {:.2} to {:.2} s, up to {:.1} dB ({:.0} dB above room tone)", s as f64 * a.window_seconds, w.min(a.window_count()) as f64 * a.window_seconds, m, m - room_db);
                        run = None;
                    }
                    _ => {}
                }
            }
        }
    }
}
