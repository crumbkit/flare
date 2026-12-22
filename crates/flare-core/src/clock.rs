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

#[cfg(test)]
mod tests;
