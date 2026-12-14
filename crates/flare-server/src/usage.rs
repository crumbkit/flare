//! [`UsagePage`], the hosted site's optional usage page of counts from the
//! stores, and the result each server instance keeps of its last count.
//!
//! A deployment turns the page on with [`App::with_usage`](crate::App)
//! and opens it to everyone signed in or only to its admins. Without it
//! `GET /flare/usage` answers the not-found page of any unknown path.
//!
//! Each instance keeps its last result for [`FRESH`]. A request for the
//! page while no result is fresh starts a count, and one count runs at a
//! time: a request that arrives during the count waits for it when there
//! is no earlier result, and gets the earlier result when there is one. A
//! count that fails, or passes [`DEADLINE`] or [`MAX_USAGE_ITEMS`] items,
//! keeps the earlier result, which the page then shows with its own time;
//! with no earlier result the page answers 503 `usage::unavailable`.

use crate::clock::Clock;
use flare_core::{
    Budget, MAX_USAGE_ITEMS, Person, Principal, Timestamp, USAGE_WEEKS, Usage, UsageCounts,
    UsageError, Weeks,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

mod chart;
pub(crate) mod page;

/// How long a count's result is shown before a request starts a new count.
pub const FRESH: Duration = Duration::from_secs(15 * 60);

/// How long one count may run. A count still running then fails.
pub const DEADLINE: Duration = Duration::from_secs(20);

/// The most people `hosted.admins` names.
pub const MAX_ADMINS: usize = 100;

/// Who may see the usage page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageReaders {
    /// Everyone who can sign in.
    SignedIn,
    /// Only these people, the site's admins. A signed-in person who is not
    /// one gets 403 `usage::admins_only`.
    Admins(Vec<Person>),
}

/// A count's future, with the counter's type erased.
type Counting<'a> = Pin<Box<dyn Future<Output = Result<Usage, UsageError>> + Send + 'a>>;

/// [`UsageCounts`] with its type erased, so the app holds any counter.
trait Counter: Send + Sync {
    fn run<'a>(&'a self, weeks: &'a Weeks, budget: &'a Budget) -> Counting<'a>;
}

impl<T: UsageCounts> Counter for T {
    fn run<'a>(&'a self, weeks: &'a Weeks, budget: &'a Budget) -> Counting<'a> {
        Box::pin(self.count(weeks, budget))
    }
}

/// One count's result and when it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Counted {
    /// The counts.
    pub(crate) usage: Usage,
    /// When the count started, in seconds since 1970.
    pub(crate) at: Timestamp,
    /// When the count started, on the monotonic clock.
    started: Instant,
}

/// The usage page's settings and its last result.
pub struct UsagePage {
    counter: Box<dyn Counter>,
    readers: UsageReaders,
    teams: bool,
    last: Mutex<Option<Counted>>,
    /// How many counts have finished, and the error of the last one that
    /// failed, so a request that waited for a failed count answers its
    /// error and starts no count of its own.
    finished: AtomicU64,
    failed: Mutex<Option<UsageError>>,
    running: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for UsagePage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UsagePage")
            .field("readers", &self.readers)
            .field("teams", &self.teams)
            .finish_non_exhaustive()
    }
}

impl UsagePage {
    /// A usage page that `readers` may see, with counts from `counter`.
    #[must_use]
    pub fn new(counter: impl UsageCounts + 'static, readers: UsageReaders) -> Self {
        Self {
            counter: Box::new(counter),
            readers,
            teams: true,
            last: Mutex::new(None),
            finished: AtomicU64::new(0),
            failed: Mutex::new(None),
            running: tokio::sync::Mutex::new(()),
        }
    }

    /// The same page without the teams count, for a deployment whose teams
    /// come from a teams document that the stores do not hold.
    #[must_use]
    pub fn without_teams(mut self) -> Self {
        self.teams = false;
        self
    }

    /// Whether the page shows the teams count.
    pub(crate) fn counts_teams(&self) -> bool {
        self.teams
    }

    /// Whether `who` may see the page.
    pub(crate) fn admits(&self, who: &Principal) -> bool {
        match &self.readers {
            UsageReaders::SignedIn => true,
            UsageReaders::Admins(admins) => {
                who.person().is_some_and(|person| admins.contains(person))
            }
        }
    }

    /// The fresh result, or a new count's, or the last result when a count
    /// is running or the new count failed.
    ///
    /// # Errors
    ///
    /// Returns the count's error when it failed and there is no earlier
    /// result.
    pub(crate) async fn counts(&self, clock: &dyn Clock) -> Result<Counted, UsageError> {
        if let Some(fresh) = self.fresh(clock.now()) {
            return Ok(fresh);
        }
        let _running = match self.running.try_lock() {
            Ok(guard) => guard,
            Err(_) => {
                if let Some(last) = self.last() {
                    return Ok(last);
                }
                let before = self.finished.load(Ordering::Acquire);
                let guard = self.running.lock().await;
                if let Some(last) = self.last() {
                    return Ok(last);
                }
                if self.finished.load(Ordering::Acquire) != before {
                    let failed = self.failed.lock().ok().and_then(|failed| *failed);
                    return Err(failed.unwrap_or(UsageError::Unavailable));
                }
                guard
            }
        };
        if let Some(fresh) = self.fresh(clock.now()) {
            return Ok(fresh);
        }
        let counted = self.count(clock).await;
        match &counted {
            Ok(counted) => {
                if let Ok(mut last) = self.last.lock() {
                    *last = Some(counted.clone());
                }
            }
            Err(error) => {
                if let Ok(mut failed) = self.failed.lock() {
                    *failed = Some(*error);
                }
            }
        }
        self.finished.fetch_add(1, Ordering::AcqRel);
        counted.or_else(|error| self.last().ok_or(error))
    }

    /// The last result, fresh or not.
    fn last(&self) -> Option<Counted> {
        self.last.lock().ok().and_then(|last| last.clone())
    }

    /// The last result while it is younger than [`FRESH`] at `now`.
    fn fresh(&self, now: Instant) -> Option<Counted> {
        self.last()
            .filter(|last| now.saturating_duration_since(last.started) < FRESH)
    }

    /// One count, which fails once it passes [`DEADLINE`].
    async fn count(&self, clock: &dyn Clock) -> Result<Counted, UsageError> {
        let started = clock.now();
        let seconds = clock
            .wall()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let at = Timestamp::from_secs(seconds);
        let weeks = Weeks::before(at, USAGE_WEEKS);
        let budget = Budget::new(Instant::now() + DEADLINE, MAX_USAGE_ITEMS);
        let usage = tokio::time::timeout(DEADLINE, self.counter.run(&weeks, &budget))
            .await
            .map_err(|_| UsageError::Deadline)??;
        Ok(Counted { usage, at, started })
    }
}

#[cfg(test)]
mod tests;
