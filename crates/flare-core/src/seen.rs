//! Seen markers: what one reader's page showed when they last opened a
//! flare, which the Inbox compares with the flare's activity to say what
//! is new to them.
//!
//! A marker holds the activity position and the version the page showed,
//! and the time of the write that last moved it. It never moves back: a
//! mark keeps the larger position and the larger version of the marker and
//! the mark, each on its own, so two marks that race end at the largest of
//! both.

use crate::response::Position;
use crate::share::ShareVersion;
use crate::time::Timestamp;

/// The most flares one [`SeenStore::get_many`](crate::SeenStore::get_many)
/// read asks a store for at once. A store reads a longer list in batches of
/// this many.
pub const MAX_SEEN_BATCH: usize = 100;

/// What a reader's page showed of one flare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SeenMark {
    /// The activity position the page showed: every response and comment
    /// event at or below it was there to see.
    pub position: Position,
    /// The version the page showed.
    pub version: ShareVersion,
    /// When the mark was written.
    pub at: Timestamp,
}

impl SeenMark {
    /// A mark of `position` and `version` written at `at`.
    #[must_use]
    pub fn new(position: Position, version: ShareVersion, at: Timestamp) -> Self {
        Self {
            position,
            version,
            at,
        }
    }

    /// The marker after `self` is held and `mark` is written: the larger
    /// position and the larger version, at the time of `mark` when either
    /// grew, or `self` unchanged when neither did.
    #[must_use]
    pub fn merged(self, mark: Self) -> Self {
        if mark.position <= self.position && mark.version <= self.version {
            return self;
        }
        Self {
            position: self.position.max(mark.position),
            version: self.version.max(mark.version),
            at: mark.at,
        }
    }

    /// Whether `self` holds at least the position and the version of
    /// `mark`.
    #[must_use]
    pub fn covers(&self, mark: &Self) -> bool {
        self.position >= mark.position && self.version >= mark.version
    }
}

#[cfg(test)]
mod tests;
