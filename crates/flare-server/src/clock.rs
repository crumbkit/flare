//! The clock that the server reads.

use std::time::{Instant, SystemTime};

/// Tells the server the time. [`SystemClock`] reads the system clock, and
/// tests implement the trait to move time by hand.
pub trait Clock: Send + Sync + 'static {
    /// The monotonic time now, for the usage page's cache and an upload's
    /// commit window.
    fn now(&self) -> Instant;

    /// The wall-clock time now, for the times that the stores record and
    /// the metrics lines.
    fn wall(&self) -> SystemTime;
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        flare_core::clock::instant()
    }

    fn wall(&self) -> SystemTime {
        flare_core::clock::wall()
    }
}
