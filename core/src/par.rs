//! Independent jobs on several cores (phase 08, checklist 8.02): mastering sections, encoding files and measuring them
//! for the check. Results come back in the order of the jobs, whatever order they finish in, so what is made and
//! reported is the same with one thread or many.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The most threads used: enough for a typical narrator's computer, and few enough that the disk is not swamped and
/// the window stays responsive.
pub const MAX_THREADS: usize = 8;

/// How many threads to use: one fewer than the computer's cores (one stays free for the window), at least one and at
/// most `MAX_THREADS`. `NARRATE_THREADS` sets it instead (for timing a smaller computer, or 1 for one at a time).
pub fn threads() -> usize {
    if let Some(n) = std::env::var("NARRATE_THREADS").ok().and_then(|v| v.trim().parse::<usize>().ok()) {
        return n.clamp(1, 64);
    }
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    cores.saturating_sub(1).clamp(1, MAX_THREADS)
}

/// Runs `f` on every item with up to `threads` threads; the results are in the items' order. Each thread takes the
/// next item not yet started, so long and short jobs share the threads evenly.
pub fn map<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    let threads = threads.clamp(1, items.len().max(1));
    if threads == 1 {
        return items.iter().enumerate().map(|(i, x)| f(i, x)).collect();
    }
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(x) = items.get(i) else { break };
                let r = f(i, x);
                results.lock().unwrap()[i] = Some(r);
            });
        }
    });
    results.into_inner().unwrap().into_iter().map(|r| r.expect("every job ran")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_the_order_of_the_jobs() {
        let items: Vec<u64> = (0..50).collect();
        // Later jobs finish first: the order must still be the jobs' own.
        let out = map(&items, 6, |i, x| {
            std::thread::sleep(std::time::Duration::from_millis(50 - *x));
            (i, x * 2)
        });
        assert_eq!(out, items.iter().enumerate().map(|(i, x)| (i, x * 2)).collect::<Vec<_>>());
    }

    #[test]
    fn one_thread_and_no_jobs_work() {
        assert_eq!(map(&[1, 2, 3], 1, |_, x| x + 1), vec![2, 3, 4]);
        assert!(map(&Vec::<u8>::new(), 4, |_, x| *x).is_empty());
    }

    #[test]
    fn the_thread_count_is_at_least_one_and_capped() {
        let n = threads();
        assert!(n >= 1 && (n <= MAX_THREADS || std::env::var("NARRATE_THREADS").is_ok()));
    }
}
