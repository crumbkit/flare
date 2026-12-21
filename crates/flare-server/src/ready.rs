//! `GET /ready`, the hosted site's readiness check (SVC-6): 200 when the
//! stores that [`App::with_readiness`](crate::App::with_readiness) names
//! answer, and 503 `server::not_ready` when one does not. It needs no
//! sign-in, and it is separate from `GET /up`, which answers 200 whenever
//! the process serves. A load balancer's health check calls `/up`; a
//! deploy step or an operator calls `/ready`.
//!
//! Each instance keeps the outcome of its last check for [`KEEP`], and one
//! check runs at a time, so requests from strangers cause at most one
//! check of the stores per instance in that time. A site with no
//! readiness check, such as one on memory stores, always answers 200.

use crate::clock::Clock;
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

/// The site's readiness check and the outcome of its last run.
pub(crate) struct Ready {
    checker: Box<dyn Checker>,
    last: Mutex<Option<(Instant, bool)>>,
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

    /// Whether the stores answer: the last outcome while it is younger than
    /// [`KEEP`] at `clock`'s time, and otherwise a new check's. A request
    /// that arrives while a check runs waits for it.
    pub(crate) async fn answer(&self, clock: &dyn Clock) -> bool {
        let mut last = self.last.lock().await;
        if let Some((at, ready)) = *last
            && clock.now().saturating_duration_since(at) < KEEP
        {
            return ready;
        }
        let ready = self.checker.run().await;
        *last = Some((clock.now(), ready));
        ready
    }
}

#[cfg(test)]
mod tests;
