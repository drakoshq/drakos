//! Lock on sleep: a ticker compares wall-clock and monotonic time between ticks.

use std::time::{Duration, Instant, SystemTime};

/// Ticks come every few seconds; a gap this long means the ticker couldn't run.
const GAP: Duration = Duration::from_secs(30);

pub struct SleepDetector {
    last: Option<(SystemTime, Instant)>,
}

impl SleepDetector {
    pub fn new() -> Self {
        SleepDetector { last: None }
    }

    /// `true` when the machine slept since the last tick. On Linux and macOS the
    /// monotonic clock stops during sleep, so the wall clock jumps ahead of it; on
    /// Windows both may jump. Either clock jumping over 30 s counts. A wall clock
    /// set backwards never does.
    pub fn tick(&mut self, wall: SystemTime, mono: Instant) -> bool {
        let slept = self.last.is_some_and(|(lw, lm)| {
            let wall_gap = wall.duration_since(lw).unwrap_or(Duration::ZERO);
            wall_gap > GAP || mono.saturating_duration_since(lm) > GAP
        });
        self.last = Some((wall, mono));
        slept
    }
}

impl Default for SleepDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::SleepDetector;
    use std::time::{Duration, Instant, SystemTime};

    fn start() -> (SleepDetector, SystemTime, Instant) {
        let mut d = SleepDetector::new();
        let (w, m) = (SystemTime::now(), Instant::now());
        assert!(!d.tick(w, m), "the first tick is never sleep");
        (d, w, m)
    }

    #[test]
    fn sleep_gap_over_30s_is_sleep() {
        let (mut d, w, m) = start();
        let s = |n| Duration::from_secs(n);
        // Linux and macOS: the monotonic clock stops while asleep.
        assert!(d.tick(w + s(65), m + s(5)));
        // Windows: it may keep counting. Either clock jumping over 30 s is sleep.
        assert!(d.tick(w + s(130), m + s(70)));
        // And it settles again.
        assert!(!d.tick(w + s(135), m + s(75)));
    }

    #[test]
    fn normal_ticks_are_not() {
        let (mut d, w, m) = start();
        for i in 1..=20u64 {
            let t = Duration::from_secs(5 * i);
            assert!(!d.tick(w + t, m + t));
        }
        // A slow tick under 30 s is still not sleep.
        assert!(!d.tick(w + Duration::from_secs(125), m + Duration::from_secs(125)));
    }

    #[test]
    fn clock_set_backwards_is_not_sleep() {
        let (mut d, w, m) = start();
        assert!(!d.tick(w - Duration::from_secs(3600), m + Duration::from_secs(5)));
        assert!(!d.tick(w - Duration::from_secs(3595), m + Duration::from_secs(10)));
    }
}
