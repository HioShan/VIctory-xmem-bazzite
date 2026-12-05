//! The frames presented so far and when the last one was, for the sampling
//! profiler (`VICTORY_PROFILE`): each round of its samples is written with
//! them, so the samples can be sorted by how long the frame they fell in
//! turned out to be. In every build. (CGBJ-116)

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static FRAMES: AtomicU64 = AtomicU64::new(0);
static AT_US: AtomicU64 = AtomicU64::new(0);

fn now_us() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// A frame was presented.
pub(crate) fn presented() {
    // The time first: a reader that sees the new count sees a time at least
    // as new.
    AT_US.store(now_us(), Relaxed);
    FRAMES.fetch_add(1, Relaxed);
}

/// Frames presented so far, the microseconds (of a clock of its own) at
/// the last one, and that clock now.
pub fn mark() -> (u64, u64, u64) {
    let frames = FRAMES.load(Relaxed);
    (frames, AT_US.load(Relaxed), now_us())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_present_moves_the_mark() {
        let (frames, at, _) = mark();
        presented();
        let (after, later, now) = mark();
        assert!(after > frames);
        assert!(later >= at && now >= later);
    }
}
