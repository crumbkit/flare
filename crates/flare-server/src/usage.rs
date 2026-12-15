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
//! count runs at a time. While it runs, every request, the one that started
//! it included, gets the earlier result at once, and the first request
//! after it finishes gets the new one. Only when there is no earlier result
//! does a request wait for the count. It lets go of its in-work slot for
//! the wait, so readers waiting for a count never leave other pages
//! answering 503 `server::busy`, and at most
//! [`Limits::usage_waiters`](crate::Limits) wait at once, so they never
//! hold every connection; the next answers 503 `server::busy` at once. A count runs on its own task, so it
//! finishes, and its outcome stands, even when every request that waited
//! for it is cancelled, such as by a reader who reloads or closes the
//! page. The
//! page owns that task, and [`UsagePage::stop`] aborts it when the server
//! stops. A count that fails, or passes [`DEADLINE`] or
//! [`MAX_USAGE_ITEMS`] items, logs one warning that names the limit it hit
//! and keeps the earlier result, which the page then shows with its own
//! time; with no earlier result the page answers 503 `usage::unavailable`
//! in words that name the limit, and so does every request until
//! [`RECOUNT`] has passed.

use crate::clock::Clock;
use crate::tasks::Background;
use flare_core::{
    Budget, MAX_USAGE_ITEMS, Person, Principal, Timestamp, USAGE_WEEKS, Usage, UsageCounts,
    UsageError, Weeks,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::watch;

mod chart;
pub(crate) mod page;

/// How long the outcome of a count, its result or its failure, stands
/// before a request starts a new count.
pub const RECOUNT: Duration = Duration::from_secs(60 * 60);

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

/// The last result, the last count that finished, and the count that is
/// running, whose channel turns `true` once its outcome is recorded.
#[derive(Debug, Default)]
struct State {
    last: Option<Counted>,
    attempt: Option<Attempt>,
    running: Option<watch::Receiver<bool>>,
}

impl State {
    /// The outcome of the last count while it is younger than [`RECOUNT`]
    /// at `now`.
    fn standing(&self, now: Instant) -> Option<Result<Counted, UsageError>> {
        let attempt = self.attempt?;
        if now.saturating_duration_since(attempt.started) >= RECOUNT {
            return None;
        }
        Some(self.outcome())
    }

    /// The last result, or after a failure with no earlier result the
    /// failure's error.
    fn outcome(&self) -> Result<Counted, UsageError> {
        self.last.clone().ok_or_else(|| {
            self.attempt
                .and_then(|attempt| attempt.failed)
                .unwrap_or(UsageError::Unavailable)
        })
    }
}

/// The usage page's settings, its last result and its last count.
pub struct UsagePage {
    counter: Arc<dyn Counter>,
    readers: UsageReaders,
    teams: bool,
    state: Arc<Mutex<State>>,
    counting: Background,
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
            counter: Arc::new(counter),
            readers,
            teams: true,
            state: Arc::default(),
            counting: Background::default(),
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

    /// The outcome of the last count while it is younger than [`RECOUNT`].
    /// Once that has passed, the last result at once while a count runs,
    /// including to the request that starts it; with no earlier result, the
    /// new count's outcome. In that case `waiting` is called once just
    /// before the wait, so the request can take a place among the waiting
    /// requests and let go of its in-work slot. The place it gives back is
    /// held until the wait ends; when it gives none, `counts` answers
    /// `None` at once and the count runs on.
    ///
    /// # Errors
    ///
    /// Returns the count's error when it failed and there is no earlier
    /// result.
    pub(crate) async fn counts<W>(
        &self,
        clock: &dyn Clock,
        waiting: impl FnOnce() -> Option<W>,
    ) -> Option<Result<Counted, UsageError>> {
        let mut finished = {
            let mut state = lock(&self.state);
            if let Some(standing) = state.standing(clock.now()) {
                return Some(standing);
            }
            let running = match &state.running {
                Some(running) => running.clone(),
                None => self.start(&mut state, clock),
            };
            // With an earlier result, no request waits for the count: the
            // next request after it finishes gets the new result.
            if let Some(last) = &state.last {
                return Some(Ok(last.clone()));
            }
            running
        };
        let _place = waiting()?;
        // The sender goes only with its recorded outcome, or with the
        // runtime, so either way the state below is the count's last word.
        let _ = finished.wait_for(|done| *done).await;
        Some(lock(&self.state).outcome())
    }

    /// Starts a count on its own task, which records its outcome in the
    /// state whether or not any request still waits for it, and answers the
    /// channel that says when it has.
    fn start(&self, state: &mut State, clock: &dyn Clock) -> watch::Receiver<bool> {
        let (done, finished) = watch::channel(false);
        state.running = Some(finished.clone());
        let started = clock.now();
        let seconds = clock
            .wall()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let at = Timestamp::from_secs(seconds);
        let counter = Arc::clone(&self.counter);
        let shared = Arc::clone(&self.state);
        self.counting.spawn(async move {
            // A count that panics fails like a store that did not answer.
            let counted = crate::tasks::caught(count(counter, at))
                .await
                .unwrap_or(Err(UsageError::Unavailable));
            let failed = counted.as_ref().err().copied();
            if let Some(error) = failed {
                tracing::warn!(
                    limit = limit(error),
                    error = %error,
                    "a usage count failed"
                );
            }
            let mut state = lock(&shared);
            if let Ok(counted) = counted {
                state.last = Some(counted);
            }
            state.attempt = Some(Attempt { started, failed });
            state.running = None;
            drop(state);
            done.send_replace(true);
        });
        finished
    }

    /// Aborts the running count and waits for its task to end, so the
    /// count outlives no server. A request that waited for it answers the
    /// last outcome, and the next request starts a new count.
    pub(crate) async fn stop(&self) {
        self.counting.abort().await;
        lock(&self.state).running = None;
    }
}

/// The state, whether or not a task panicked while it held it: each write
/// to it is whole, so a panic leaves no half-written state.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One count of the weeks before `at`, which fails once it passes
/// [`DEADLINE`].
async fn count(counter: Arc<dyn Counter>, at: Timestamp) -> Result<Counted, UsageError> {
    let weeks = Weeks::before(at, USAGE_WEEKS);
    let budget = Budget::new(Instant::now() + DEADLINE, MAX_USAGE_ITEMS);
    let usage = crate::tasks::within(DEADLINE, counter.run(&weeks, &budget))
        .await
        .ok_or(UsageError::Deadline)??;
    Ok(Counted { usage, at })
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
