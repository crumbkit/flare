//! [`State`]: what one server instance knows of its usage counts, as one
//! enum whose states the table names.
//!
//! | State | Entered by | A request for the page gets | Left by |
//! | --- | --- | --- | --- |
//! | `Empty` | the page starting; a stop during the first count | a new count, which it waits for | a request starting the first count |
//! | `First` | a request in `Empty` starting a count | the running count's outcome, which it waits for | the count finishing; a stop |
//! | `Done`, younger than [`RECOUNT`] | a count finishing | the last result, or with none the last failure's error, at once | [`RECOUNT`] passing |
//! | `Done`, as old as [`RECOUNT`] or older | time passing | a new count; at once the last result while it runs, or with no result its outcome after a wait | a request starting a count |
//! | `Again` | a request in an old `Done` starting a count | the last result at once, or with no result the running count's outcome after a wait | the count finishing; a stop, which goes back to `Done` |
//!
//! A count that finishes keeps the last result when it fails, and records
//! its own start and error, so its failure stands for [`RECOUNT`] too.

use super::{Counted, RECOUNT};
use flare_core::UsageError;
use std::time::Instant;
use tokio::sync::watch;

/// The last count that finished: when it started, the last result of any
/// count, and this count's error when it failed.
#[derive(Debug, Clone)]
pub(super) struct Outcome {
    started: Instant,
    last: Option<Counted>,
    failed: Option<UsageError>,
}

impl Outcome {
    /// The last result, or after a failure with no earlier result the
    /// failure's error.
    fn result(&self) -> Result<Counted, UsageError> {
        self.last
            .clone()
            .ok_or(self.failed.unwrap_or(UsageError::Unavailable))
    }
}

/// The page's counts on this instance. A running count's channel turns
/// `true` once its outcome is recorded.
#[derive(Debug, Default)]
pub(super) enum State {
    /// No count has finished, and none runs.
    #[default]
    Empty,
    /// The first count runs.
    First(watch::Receiver<bool>),
    /// A count has finished, and none runs.
    Done(Outcome),
    /// A count has finished, and a newer one runs.
    Again(Outcome, watch::Receiver<bool>),
}

impl State {
    /// The outcome of the last count while it is younger than [`RECOUNT`]
    /// at `now`, and no count runs.
    pub(super) fn standing(&self, now: Instant) -> Option<Result<Counted, UsageError>> {
        match self {
            Self::Done(outcome) if now.saturating_duration_since(outcome.started) < RECOUNT => {
                Some(outcome.result())
            }
            _ => None,
        }
    }

    /// The channel of the running count, if one runs.
    pub(super) fn running(&self) -> Option<&watch::Receiver<bool>> {
        match self {
            Self::First(running) | Self::Again(_, running) => Some(running),
            Self::Empty | Self::Done(_) => None,
        }
    }

    /// The last result of any count.
    pub(super) fn last(&self) -> Option<&Counted> {
        match self {
            Self::Done(outcome) | Self::Again(outcome, _) => outcome.last.as_ref(),
            Self::Empty | Self::First(_) => None,
        }
    }

    /// The last result, or the last failure's error, or `Unavailable` when
    /// no count has finished.
    pub(super) fn outcome(&self) -> Result<Counted, UsageError> {
        match self {
            Self::Done(outcome) | Self::Again(outcome, _) => outcome.result(),
            Self::Empty | Self::First(_) => Err(UsageError::Unavailable),
        }
    }

    /// Records that a count, whose channel is `running`, has started. A
    /// state where a count already runs is left as it is.
    pub(super) fn start(&mut self, running: watch::Receiver<bool>) {
        *self = match std::mem::take(self) {
            Self::Empty => Self::First(running),
            Self::Done(outcome) => Self::Again(outcome, running),
            busy @ (Self::First(_) | Self::Again(..)) => busy,
        };
    }

    /// Records the outcome of the count that started at `started`.
    pub(super) fn finish(&mut self, started: Instant, counted: Result<Counted, UsageError>) {
        let earlier = self.last().cloned();
        let (last, failed) = match counted {
            Ok(counted) => (Some(counted), None),
            Err(error) => (earlier, Some(error)),
        };
        *self = Self::Done(Outcome {
            started,
            last,
            failed,
        });
    }

    /// Forgets the running count, which a stop has aborted.
    pub(super) fn stop(&mut self) {
        *self = match std::mem::take(self) {
            Self::First(_) => Self::Empty,
            Self::Again(outcome, _) => Self::Done(outcome),
            idle @ (Self::Empty | Self::Done(_)) => idle,
        };
    }
}

#[cfg(test)]
mod tests;
