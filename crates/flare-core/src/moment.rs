//! A reading of both clocks, for ages kept in memory.
//!
//! crumbkit_clock reads the time for every crate of flare (BASE-5). A type
//! that a test must move through time, such as flare-server's app and
//! flare-auth-oidc's authenticators, takes a `crumbkit_clock::Clock` and
//! takes its readings from it.

use std::time::{Duration, Instant, SystemTime};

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
        Self::new(crumbkit_clock::now(), crumbkit_clock::wall())
    }

    /// Both readings of `clock` now.
    #[must_use]
    pub fn of(clock: &(impl crumbkit_clock::Clock + ?Sized)) -> Self {
        Self::new(clock.now(), clock.wall())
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
