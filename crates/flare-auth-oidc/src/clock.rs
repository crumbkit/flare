//! The clock that pending sign-ins, sessions, the key set cache and the ID
//! token expiry check read.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Tells the authenticator the time. [`SystemClock`] reads the system clock,
/// and tests move a clock of their own.
pub trait Clock: Send + Sync + 'static {
    /// The wall-clock time now, for times that are stored or compared with
    /// a token's claims.
    fn now(&self) -> SystemTime;

    /// The monotonic time now, for ages kept in memory, such as how old the
    /// held key set is. A change of the system clock does not move it, and
    /// on Linux and macOS it does not count time the host is suspended.
    fn instant(&self) -> Instant;
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        flare_core::clock::wall()
    }

    fn instant(&self) -> Instant {
        flare_core::clock::instant()
    }
}

pub(crate) use flare_core::clock::Moment;

/// Both readings of `clock` now, for ages kept in memory such as how old
/// the held key set is.
pub(crate) fn moment_of(clock: &impl Clock) -> Moment {
    Moment::new(clock.instant(), clock.now())
}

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
    use super::Clock;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant, SystemTime};

    /// A clock that starts at the system time and moves only when a test
    /// calls [`TestClock::advance`], [`TestClock::step_back`] or
    /// [`TestClock::suspend`]. Clones share one time.
    #[derive(Debug, Clone)]
    pub struct TestClock(Arc<Mutex<Times>>);

    /// The wall-clock time and the monotonic time of a [`TestClock`].
    #[derive(Debug, Clone, Copy)]
    struct Times {
        wall: SystemTime,
        instant: Instant,
    }

    impl TestClock {
        /// A clock set to the system time now.
        #[must_use]
        pub fn new() -> Self {
            Self(Arc::new(Mutex::new(Times {
                wall: flare_core::clock::wall(),
                instant: flare_core::clock::instant(),
            })))
        }

        /// Moves the wall-clock time and the monotonic time forward by
        /// `by`.
        pub fn advance(&self, by: Duration) {
            // Each write replaces both times in one step, so a poisoned lock
            // holds whole times.
            let mut times = flare_core::lock::recovered(&self.0);
            *times = Times {
                wall: times.wall + by,
                instant: times.instant + by,
            };
        }

        /// Moves the wall-clock time back by `by` and leaves the monotonic
        /// time, as when the system clock is set back.
        pub fn step_back(&self, by: Duration) {
            let mut times = flare_core::lock::recovered(&self.0);
            times.wall -= by;
        }

        /// Moves the wall-clock time forward by `by` and leaves the
        /// monotonic time, as when the host is suspended for `by`: on Linux
        /// and macOS the monotonic clock does not count suspended time.
        pub fn suspend(&self, by: Duration) {
            let mut times = flare_core::lock::recovered(&self.0);
            times.wall += by;
        }
    }

    impl Default for TestClock {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Clock for TestClock {
        fn now(&self) -> SystemTime {
            flare_core::lock::recovered(&self.0).wall
        }

        fn instant(&self) -> Instant {
            flare_core::lock::recovered(&self.0).instant
        }
    }
}

#[cfg(test)]
mod tests;
