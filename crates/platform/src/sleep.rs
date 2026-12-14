//! Lock on sleep. Two signals:
//!
//! - **Native:** on Windows the OS calls us as it suspends (`on_suspend`), so
//!   the vault locks before the machine sleeps.
//! - **Clocks:** a ticker compares wall-clock and monotonic time between ticks.
//!   On Linux and macOS the monotonic clock stops while suspended, so even a
//!   short suspend shows as the wall clock running ahead of it; on any system a
//!   long gap in either clock means the ticker couldn't run.

use std::time::{Duration, Instant, SystemTime};

/// Ticks come every few seconds; a gap this long means the ticker couldn't run.
const GAP: Duration = Duration::from_secs(30);
/// The wall clock running this far ahead of the monotonic clock between two
/// ticks means time passed while the machine was suspended.
const DRIFT: Duration = Duration::from_secs(5);

pub struct SleepDetector {
    last: Option<(SystemTime, Instant)>,
    ahead: Duration,
}

impl SleepDetector {
    /// Starts from now, so a suspend before the first tick still counts.
    pub fn new() -> Self {
        Self::starting_at(SystemTime::now(), Instant::now())
    }

    /// Starts from the given clocks (tests).
    pub fn starting_at(wall: SystemTime, mono: Instant) -> Self {
        SleepDetector {
            last: Some((wall, mono)),
            ahead: Duration::ZERO,
        }
    }

    /// How far the wall clock has run ahead of the monotonic clock since the
    /// last tick, without ticking: time asleep the next tick will report.
    pub fn pending_ahead(&self, wall: SystemTime, mono: Instant) -> Duration {
        self.last.map_or(Duration::ZERO, |(lw, lm)| {
            wall.duration_since(lw)
                .unwrap_or(Duration::ZERO)
                .saturating_sub(mono.saturating_duration_since(lm))
        })
    }

    /// `true` when the machine slept since the last tick: either clock jumped
    /// over 30 s, or the wall clock ran over 5 s ahead of the monotonic one. A
    /// wall clock set backwards never counts.
    pub fn tick(&mut self, wall: SystemTime, mono: Instant) -> bool {
        let (slept, ahead) = match self.last {
            Some((lw, lm)) => {
                let wall_gap = wall.duration_since(lw).unwrap_or(Duration::ZERO);
                let mono_gap = mono.saturating_duration_since(lm);
                let ahead = wall_gap.saturating_sub(mono_gap);
                (wall_gap > GAP || mono_gap > GAP || ahead > DRIFT, ahead)
            }
            None => (false, Duration::ZERO),
        };
        self.last = Some((wall, mono));
        self.ahead = ahead;
        slept
    }

    /// How far the wall clock ran ahead of the monotonic clock between the
    /// last two ticks: time spent suspended where the monotonic clock stops
    /// (Linux, macOS). A wall clock set forward counts too, which only makes
    /// an idle timer end sooner.
    pub fn ahead(&self) -> Duration {
        self.ahead
    }
}

impl Default for SleepDetector {
    fn default() -> Self {
        Self::new()
    }
}

/// Call `f` as the system suspends. Returns `false` where there's no native
/// signal (the clock check still applies). `f` runs on a system thread: keep
/// it short.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn on_suspend(f: impl Fn() + Send + Sync + 'static) -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Power::{
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMSUSPEND};

    type Callback = Box<dyn Fn() + Send + Sync>;

    unsafe extern "system" fn notify(context: *const c_void, kind: u32, _: *const c_void) -> u32 {
        if kind == PBT_APMSUSPEND {
            // SAFETY: `context` is the leaked `Callback` below; it lives for the process.
            let f = unsafe { &*(context as *const Callback) };
            f();
        }
        0
    }

    // Registered once for the life of the process, so the callback and the
    // parameters are leaked on purpose.
    let callback: &'static Callback = Box::leak(Box::new(Box::new(f) as Callback));
    let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
        Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(notify),
            Context: callback as *const Callback as *mut c_void,
        }));
    let mut handle: *mut c_void = std::ptr::null_mut();
    // SAFETY: `params` and the callback it points to live for the process, and
    // `handle` is a valid out pointer.
    let status = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            params as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS as *mut c_void,
            &mut handle,
        )
    };
    status == 0
}

#[cfg(not(windows))]
pub fn on_suspend(_f: impl Fn() + Send + Sync + 'static) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::SleepDetector;
    use std::time::{Duration, Instant, SystemTime};

    fn start() -> (SleepDetector, SystemTime, Instant) {
        let (w, m) = (SystemTime::now(), Instant::now());
        let mut d = SleepDetector::starting_at(w, m);
        assert!(!d.tick(w, m), "no time passed");
        (d, w, m)
    }

    #[test]
    fn a_suspend_before_the_first_tick_counts() {
        let (w, m) = (SystemTime::now(), Instant::now());
        let mut d = SleepDetector::starting_at(w, m);
        let s = |n| Duration::from_secs(n);
        assert_eq!(d.pending_ahead(w + s(65), m + s(5)), s(60));
        assert!(d.tick(w + s(65), m + s(5)));
        assert_eq!(d.ahead(), s(60));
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
    fn a_short_suspend_is_sleep() {
        let (mut d, w, m) = start();
        let s = |n| Duration::from_secs(n);
        // Ten seconds suspended between two 5 s ticks: wall 15 s, monotonic 5 s.
        assert!(d.tick(w + s(15), m + s(5)));
        // A second or two of wall-clock correction is not.
        assert!(!d.tick(w + s(22), m + s(10)));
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
    fn reports_how_far_the_wall_clock_ran_ahead() {
        let (mut d, w, m) = start();
        let s = |n| Duration::from_secs(n);
        d.tick(w + s(65), m + s(5));
        assert_eq!(d.ahead(), s(60));
        d.tick(w + s(70), m + s(10));
        assert_eq!(d.ahead(), Duration::ZERO);
        // Set backwards: nothing ran ahead.
        d.tick(w - s(3600), m + s(15));
        assert_eq!(d.ahead(), Duration::ZERO);
    }

    #[test]
    fn clock_set_backwards_is_not_sleep() {
        let (mut d, w, m) = start();
        assert!(!d.tick(w - Duration::from_secs(3600), m + Duration::from_secs(5)));
        assert!(!d.tick(w - Duration::from_secs(3595), m + Duration::from_secs(10)));
    }

    #[test]
    fn the_native_signal_registers() {
        assert_eq!(super::on_suspend(|| {}), cfg!(windows));
    }
}
