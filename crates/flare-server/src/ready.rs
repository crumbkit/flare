//! `GET /ready`, the hosted site's readiness check (SVC-6): 200 when the
//! stores that [`App::with_readiness`](crate::App::with_readiness) names
//! answer, and 503 `server::not_ready` when one does not. It needs no
//! sign-in, and it is separate from `GET /up`, which answers 200 whenever
//! the process serves. A load balancer's health check calls `/up`; a
//! deploy step or an operator calls `/ready`.
//!
//! Each instance records when its last check started, before the check
//! runs, and keeps that check's outcome for [`KEEP`] from its start. One
//! check runs at a time, so requests from strangers cause at most one
//! check of the stores per instance in that time, even when a caller hangs
//! up or the request's time limit drops it part way through a check. A
//! check that was dropped before it finished counts as not ready until
//! [`KEEP`] has passed. A site with no readiness check, such as one on
//! memory stores, always answers 200.

use crumbkit_clock::Clock;
use flare_core::Readiness;
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// How long the outcome of one check stands.
pub(crate) const KEEP: Duration = Duration::from_secs(5);

/// A check's future, with the checker's type erased.
type Checking<'a> = Pin<Box<dyn Future<Output = bool> + Send + 'a>>;

/// [`Readiness`] with its type erased, so the app holds any checker.
trait Checker: Send + Sync {
    fn run(&self) -> Checking<'_>;
}

impl<T: Readiness> Checker for T {
    fn run(&self) -> Checking<'_> {
        Box::pin(self.ready())
    }
}

/// When the last check started, and its outcome once it finished.
#[derive(Debug, Clone, Copy)]
struct Last {
    started: Instant,
    outcome: Option<bool>,
}

/// The site's readiness check and its last run.
pub(crate) struct Ready {
    checker: Box<dyn Checker>,
    last: Mutex<Option<Last>>,
}

impl std::fmt::Debug for Ready {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Ready").finish_non_exhaustive()
    }
}

impl Ready {
    /// A check of the stores that `checker` reaches.
    pub(crate) fn new(checker: impl Readiness + 'static) -> Self {
        Self {
            checker: Box::new(checker),
            last: Mutex::new(None),
        }
    }

    /// Whether the stores answer. While the last check started less than
    /// [`KEEP`] ago at `clock`'s time, this is that check's outcome, or
    /// false if it was dropped before it finished; otherwise a new check
    /// runs. A request that arrives while a check runs waits for it.
    pub(crate) async fn answer(&self, clock: &dyn Clock) -> bool {
        let mut last = self.last.lock().await;
        let now = clock.now();
        if let Some(Last { started, outcome }) = *last
            && now.saturating_duration_since(started) < KEEP
        {
            return outcome.unwrap_or(false);
        }
        *last = Some(Last {
            started: now,
            outcome: None,
        });
        let ready = self.checker.run().await;
        *last = Some(Last {
            started: now,
            outcome: Some(ready),
        });
        ready
    }
}

#[cfg(test)]
mod tests;
