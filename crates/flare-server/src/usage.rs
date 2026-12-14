//! [`UsagePage`], the hosted site's optional usage page of counts from the
//! stores, and the result each server instance keeps of its last count.
//!
//! A deployment turns the page on with [`App::with_usage`](crate::App)
//! and opens it to everyone signed in or only to its admins. Without it
//! `GET /flare/usage` answers the not-found page of any unknown path.
//!
//! Each instance keeps the outcome of its last count, a result or a
//! failure, for [`RECOUNT`], and starts no other count in that time. A
//! request for the page once that time has passed starts a count, and one
//! count runs at a time: a request that arrives during the count waits for
//! it when there is no earlier result, and gets the earlier result when
//! there is one. A count that fails, or passes [`DEADLINE`] or
//! [`MAX_USAGE_ITEMS`] items, logs one warning that names the limit it hit
//! and keeps the earlier result, which the page then shows with its own
//! time; with no earlier result the page answers 503 `usage::unavailable`
//! in words that name the limit, and so does every request until
//! [`RECOUNT`] has passed.

use crate::clock::Clock;
use flare_core::{
    Budget, MAX_USAGE_ITEMS, Person, Principal, Timestamp, USAGE_WEEKS, Usage, UsageCounts,
    UsageError, Weeks,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

mod chart;
pub(crate) mod page;

/// How long the outcome of a count, its result or its failure, stands
/// before a request starts a new count.
pub const RECOUNT: Duration = Duration::from_secs(15 * 60);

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
}

/// The last count that finished: when it started, and its error when it
/// failed.
#[derive(Debug, Clone, Copy)]
struct Attempt {
    started: Instant,
    failed: Option<UsageError>,
}

/// The usage page's settings, its last result and its last count.
pub struct UsagePage {
    counter: Box<dyn Counter>,
    readers: UsageReaders,
    teams: bool,
    last: Mutex<Option<Counted>>,
    attempt: Mutex<Option<Attempt>>,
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
            attempt: Mutex::new(None),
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

    /// The outcome of the last count while it is younger than [`RECOUNT`],
    /// or a new count's, or the last result when a count is running or the
    /// new count failed.
    ///
    /// # Errors
    ///
    /// Returns the count's error when it failed and there is no earlier
    /// result.
    pub(crate) async fn counts(&self, clock: &dyn Clock) -> Result<Counted, UsageError> {
        if let Some(standing) = self.standing(clock.now()) {
            return standing;
        }
        let _running = match self.running.try_lock() {
            Ok(guard) => guard,
            Err(_) => {
                if let Some(last) = self.last() {
                    return Ok(last);
                }
                self.running.lock().await
            }
        };
        if let Some(standing) = self.standing(clock.now()) {
            return standing;
        }
        let started = clock.now();
        let counted = self.count(clock).await;
        if let Ok(counted) = &counted
            && let Ok(mut last) = self.last.lock()
        {
            *last = Some(counted.clone());
        }
        let failed = counted.as_ref().err().copied();
        if let Some(error) = failed {
            tracing::warn!(
                limit = limit(error),
                error = %error,
                "a usage count failed"
            );
        }
        if let Ok(mut attempt) = self.attempt.lock() {
            *attempt = Some(Attempt { started, failed });
        }
        counted.or_else(|error| self.last().ok_or(error))
    }

    /// The last result, fresh or not.
    fn last(&self) -> Option<Counted> {
        self.last.lock().ok().and_then(|last| last.clone())
    }

    /// The outcome of the last count while it is younger than [`RECOUNT`] at
    /// `now`: its result, or after a failure the earlier result or the
    /// failure's error.
    fn standing(&self, now: Instant) -> Option<Result<Counted, UsageError>> {
        let attempt = self.attempt.lock().ok().and_then(|attempt| *attempt)?;
        if now.saturating_duration_since(attempt.started) >= RECOUNT {
            return None;
        }
        Some(
            self.last()
                .ok_or(attempt.failed.unwrap_or(UsageError::Unavailable)),
        )
    }

    /// One count, which fails once it passes [`DEADLINE`].
    async fn count(&self, clock: &dyn Clock) -> Result<Counted, UsageError> {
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
        Ok(Counted { usage, at })
    }
}

/// The limit that `error` names in the log: the deadline, the items, or
/// the store for a store that did not answer and any later error. A
/// store's own error code is in the warning its adapter logged just before.
fn limit(error: UsageError) -> &'static str {
    match error {
        UsageError::Deadline => "deadline",
        UsageError::TooManyItems => "items",
        _ => "store",
    }
}

#[cfg(test)]
mod tests;
