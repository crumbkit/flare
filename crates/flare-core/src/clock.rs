//! The one module of flare that reads the clock (BASE-5).
//!
//! clippy.toml refuses `Instant::now`, `Instant::elapsed`,
//! `SystemTime::now` and `SystemTime::elapsed` everywhere else, so every
//! crate of flare reads the time through these functions. A type that a
//! test must move through time, such as flare-server's `Clock`, takes its
//! readings from here in its system implementation and from the test's own
//! value in the test's.

use std::time::{Duration, Instant, SystemTime};

/// The monotonic time now, for deadlines, waits and ages.
#[expect(
    clippy::disallowed_methods,
    reason = "BASE-5: this module owns every read of the monotonic clock"
)]
#[must_use]
pub fn instant() -> Instant {
    Instant::now()
}

/// The wall-clock time now, for the times that flare records and shows.
#[expect(
    clippy::disallowed_methods,
    reason = "BASE-5: this module owns every read of the wall clock"
)]
#[must_use]
pub fn wall() -> SystemTime {
    SystemTime::now()
}

/// The monotonic time since `since`, or zero when `since` is later than now.
#[must_use]
pub fn elapsed(since: Instant) -> Duration {
    instant().saturating_duration_since(since)
}

/// A reading of the monotonic clock and the wall clock, taken together, for
/// ages kept in memory, such as how old a held key set or a teams copy is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    instant: Instant,
    wall: SystemTime,
}

impl Moment {
    /// Both clocks now.
    #[must_use]
    pub fn now() -> Self {
        Self::new(instant(), wall())
    }

    /// A reading of `instant` on the monotonic clock and `wall` on the wall
    /// clock, such as a test clock's.
    #[must_use]
    pub const fn new(instant: Instant, wall: SystemTime) -> Self {
        Self { instant, wall }
    }

    /// The time from `earlier` to `self`: the larger of the monotonic time
    /// and the wall-clock time elapsed, where a wall clock that moved back
    /// counts as no time. A clock set back therefore never makes an age
    /// smaller than the time flare ran. A suspend, which the monotonic
    /// clock does not count on Linux and macOS, and a clock set forward
    /// both make an age larger, so flare reads again or refuses sooner.
    #[must_use]
    pub fn since(self, earlier: Self) -> Duration {
        let monotonic = self.instant.saturating_duration_since(earlier.instant);
        let wall = self.wall.duration_since(earlier.wall).unwrap_or_default();
        monotonic.max(wall)
    }
}

impl std::ops::Add<Duration> for Moment {
    type Output = Self;

    /// Both readings moved forward by `by`.
    fn add(self, by: Duration) -> Self {
        Self {
            instant: self.instant + by,
            wall: self.wall + by,
        }
    }
}

#[cfg(test)]
mod tests;
