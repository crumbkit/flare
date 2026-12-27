//! The Unix times that pending sign-ins, sessions and the ID token expiry
//! check store, and the clock that tests move by hand.

use std::time::{SystemTime, UNIX_EPOCH};

/// The whole seconds from the Unix epoch to `time`, or zero for a time
/// before the epoch.
pub(crate) fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(feature = "testing")]
pub use manual::TestClock;

#[cfg(feature = "testing")]
mod manual {
    use crumbkit_clock::{Clock, ManualClock};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant, SystemTime};

    /// A clock that starts at the system time and moves only when a test
    /// calls [`TestClock::advance`], [`TestClock::step_back`] or
    /// [`TestClock::suspend`]. Clones share one time. crumbkit_clock's
    /// [`ManualClock`] keeps both times and moves them together; this
    /// clock adds the moves of the wall-clock time alone, which
    /// `ManualClock` does not make.
    #[derive(Debug, Clone, Default)]
    pub struct TestClock {
        both: ManualClock,
        wall_alone: Arc<Mutex<Shift>>,
    }

    /// How far the wall-clock time of a [`TestClock`] has moved on its
    /// own: forward by `ahead` and back by `behind`.
    #[derive(Debug, Clone, Copy, Default)]
    struct Shift {
        ahead: Duration,
        behind: Duration,
    }

    impl TestClock {
        /// A clock set to the system time now.
        #[must_use]
        pub fn new() -> Self {
            Self::default()
        }

        /// Moves the wall-clock time and the monotonic time forward by
        /// `by`.
        pub fn advance(&self, by: Duration) {
            self.both.advance(by);
        }

        /// Moves the wall-clock time back by `by` and leaves the monotonic
        /// time, as when the system clock is set back.
        pub fn step_back(&self, by: Duration) {
            // Each write adds to one field, so a poisoned lock holds a
            // whole shift.
            flare_core::lock::recovered(&self.wall_alone).behind += by;
        }

        /// Moves the wall-clock time forward by `by` and leaves the
        /// monotonic time, as when the host is suspended for `by`: on Linux
        /// and macOS the monotonic clock does not count suspended time.
        pub fn suspend(&self, by: Duration) {
            flare_core::lock::recovered(&self.wall_alone).ahead += by;
        }
    }

    impl Clock for TestClock {
        fn now(&self) -> Instant {
            self.both.now()
        }

        fn wall(&self) -> SystemTime {
            let shift = *flare_core::lock::recovered(&self.wall_alone);
            self.both.wall() + shift.ahead - shift.behind
        }
    }
}

#[cfg(test)]
mod tests;
