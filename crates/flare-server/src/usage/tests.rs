use super::{Counted, RECOUNT, UsagePage, UsageReaders};
use crate::clock::Clock;
use flare_core::{
    Budget, Email, Person, Principal, PrincipalId, Usage, UsageCounts, UsageError, Weeks,
};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// A clock that moves only when a test moves it.
#[derive(Debug, Clone)]
struct Hand {
    start: Instant,
    offset: Arc<AtomicU64>,
}

impl Hand {
    fn new() -> Self {
        Self {
            start: flare_core::clock::instant(),
            offset: Arc::default(),
        }
    }

    fn advance(&self, by: Duration) {
        let seconds = by.as_secs();
        self.offset.fetch_add(seconds, Ordering::SeqCst);
    }
}

impl Clock for Hand {
    fn now(&self) -> Instant {
        self.start + Duration::from_secs(self.offset.load(Ordering::SeqCst))
    }

    fn wall(&self) -> SystemTime {
        // Sunday 13 December 2026, 21:05 UTC, plus the moved time.
        SystemTime::UNIX_EPOCH
            + Duration::from_secs(1_797_195_900 + self.offset.load(Ordering::SeqCst))
    }
}

/// A counter that answers each count with the number of counts so far as
/// its documents, or fails while `fail` is set, and can hold a count until
/// a test releases it.
#[derive(Debug, Clone, Default)]
struct Scripted {
    calls: Arc<AtomicU32>,
    fail: Arc<Mutex<Option<UsageError>>>,
    hold: Arc<Mutex<Option<Arc<Notify>>>>,
}

impl Scripted {
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    fn fail_with(&self, error: Option<UsageError>) {
        *flare_core::lock::recovered(&self.fail) = error;
    }

    fn hold(&self) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        *flare_core::lock::recovered(&self.hold) = Some(gate.clone());
        gate
    }
}

impl UsageCounts for Scripted {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let gate = flare_core::lock::recovered(&self.hold).clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        let failed = *flare_core::lock::recovered(&self.fail);
        if let Some(error) = failed {
            return Err(error);
        }
        let mut tally = flare_core::Tally::new(weeks, budget);
        for _ in 0..call {
            tally.versions(1);
        }
        Ok(tally.finish())
    }
}

fn versions(counted: &Counted) -> u64 {
    counted.usage.versions
}

fn page(counter: &Scripted) -> UsagePage {
    UsagePage::new(counter.clone(), UsageReaders::SignedIn)
}

/// The counts for a request that always finds a place to wait.
async fn counts(usage: &UsagePage, clock: &dyn Clock) -> Result<Counted, UsageError> {
    usage
        .counts(clock, || Some(()))
        .await
        .expect("a request with a place to wait gets the counts")
}

/// How long a request that has an earlier result may take to answer.
const QUICK: Duration = Duration::from_secs(1);

/// Waits until the running count, if any, has recorded its outcome.
async fn finish(usage: &UsagePage) {
    while super::lock(&usage.state).running().is_some() {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn an_empty_cache_counts_and_shows_the_counts_with_their_time() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 1));
    assert_eq!(counted.at.as_secs(), 1_797_195_900);
    assert_eq!(counted.usage.weeks.len(), 12);
}

#[tokio::test]
async fn a_result_is_shown_without_a_count_for_the_recount_window() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    counts(&usage, &clock).await.unwrap();
    clock.advance(RECOUNT - Duration::from_secs(1));
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 1));
}

#[tokio::test]
async fn after_the_recount_window_a_request_counts_again() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    counts(&usage, &clock).await.unwrap();
    clock.advance(RECOUNT);
    counts(&usage, &clock).await.unwrap();
    finish(&usage).await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (2, 2));
    assert_eq!(counted.at.as_secs(), 1_797_195_900 + RECOUNT.as_secs());
}

#[tokio::test]
async fn a_failed_count_with_no_earlier_result_answers_its_error() {
    let counter = Scripted::default();
    counter.fail_with(Some(UsageError::TooManyItems));
    let usage = page(&counter);
    let answer = counts(&usage, &Hand::new()).await;
    assert_eq!(answer, Err(UsageError::TooManyItems));
}

#[tokio::test]
async fn a_failed_count_after_an_earlier_result_shows_the_earlier_result_and_its_time() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    counts(&usage, &clock).await.unwrap();
    clock.advance(RECOUNT + Duration::from_secs(60));
    counter.fail_with(Some(UsageError::Unavailable));
    counts(&usage, &clock).await.unwrap();
    finish(&usage).await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 2));
    assert_eq!(counted.at.as_secs(), 1_797_195_900);
}

#[tokio::test]
async fn a_failed_count_with_no_earlier_result_is_remembered_for_the_recount_window() {
    for error in [
        UsageError::Unavailable,
        UsageError::Deadline,
        UsageError::TooManyItems,
    ] {
        let counter = Scripted::default();
        counter.fail_with(Some(error));
        let usage = page(&counter);
        let clock = Hand::new();
        // Views and Retry clicks spread over the window start one count.
        for _ in 0..5 {
            assert_eq!(counts(&usage, &clock).await, Err(error));
            clock.advance(RECOUNT / 5 - Duration::from_secs(1));
        }
        assert_eq!(counter.calls(), 1, "{error:?}");
        // The twin: once the window has passed, the next view counts again.
        clock.advance(RECOUNT);
        counter.fail_with(None);
        let counted = counts(&usage, &clock).await.unwrap();
        assert_eq!((versions(&counted), counter.calls()), (2, 2), "{error:?}");
    }
}

#[tokio::test]
async fn a_failed_recount_keeps_the_earlier_result_and_starts_no_count_for_the_recount_window() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    counts(&usage, &clock).await.unwrap();
    clock.advance(RECOUNT);
    counter.fail_with(Some(UsageError::Deadline));
    for _ in 0..5 {
        let counted = counts(&usage, &clock).await.unwrap();
        finish(&usage).await;
        assert_eq!(versions(&counted), 1);
        assert_eq!(counted.at.as_secs(), 1_797_195_900);
        clock.advance(RECOUNT / 5 - Duration::from_secs(1));
    }
    assert_eq!(counter.calls(), 2);
    clock.advance(RECOUNT);
    counter.fail_with(None);
    counts(&usage, &clock).await.unwrap();
    finish(&usage).await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (3, 3));
}

/// A log writer that keeps what it is given.
#[derive(Debug, Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        flare_core::lock::recovered(&self.0).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn warnings(&self) -> Vec<String> {
        String::from_utf8(flare_core::lock::recovered(&self.0).clone())
            .unwrap()
            .lines()
            .filter(|line| line.contains("WARN"))
            .map(str::to_owned)
            .collect()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_count_logs_one_warning_that_names_the_limit_it_hit() {
    for (error, limit) in [
        (UsageError::Unavailable, "limit=\"store\""),
        (UsageError::Deadline, "limit=\"deadline\""),
        (UsageError::TooManyItems, "limit=\"items\""),
    ] {
        let log = Captured::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let counter = Scripted::default();
        counter.fail_with(Some(error));
        let usage = page(&counter);
        let clock = Hand::new();
        let _ = counts(&usage, &clock).await;
        let _ = counts(&usage, &clock).await;
        let warnings = log.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains(limit), "{warnings:?}");
        // The twin: a count that works logs no warning.
        clock.advance(RECOUNT);
        counter.fail_with(None);
        counts(&usage, &clock).await.unwrap();
        assert_eq!(log.warnings().len(), 1);
    }
}

/// Waits until the counter has started `calls` counts, then yields a few
/// times so every other request reaches its wait, then releases the count.
async fn release_after(counter: &Scripted, calls: u32, gate: &Notify) {
    while counter.calls() < calls {
        tokio::task::yield_now().await;
    }
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
    gate.notify_one();
}

/// Waits until the counter has started `calls` counts, then asks for the
/// counts.
async fn counts_after(
    usage: &UsagePage,
    counter: &Scripted,
    calls: u32,
    clock: &Hand,
) -> Result<Counted, UsageError> {
    while counter.calls() < calls {
        tokio::task::yield_now().await;
    }
    counts(usage, clock).await
}

#[tokio::test]
async fn a_request_during_a_count_with_no_result_waits_and_starts_no_second_count() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = page(&counter);
    let clock = Hand::new();
    let (first, second, ()) = tokio::join!(
        counts(&usage, &clock),
        counts_after(&usage, &counter, 1, &clock),
        release_after(&counter, 1, &gate),
    );
    assert_eq!(versions(&first.unwrap()), 1);
    assert_eq!(versions(&second.unwrap()), 1);
    assert_eq!(counter.calls(), 1);
}

#[tokio::test]
async fn a_request_that_starts_a_recount_and_one_during_it_get_the_earlier_result_at_once() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    counts(&usage, &clock).await.unwrap();
    clock.advance(RECOUNT);
    let gate = counter.hold();
    // The count stays held, so a request that waited for it would time out.
    let starting = tokio::time::timeout(QUICK, counts(&usage, &clock)).await;
    let during = tokio::time::timeout(QUICK, counts_after(&usage, &counter, 2, &clock)).await;
    assert_eq!(versions(&starting.unwrap().unwrap()), 1);
    assert_eq!(versions(&during.unwrap().unwrap()), 1);
    // The twin: once the recount finishes, the next request gets its result.
    gate.notify_one();
    finish(&usage).await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (2, 2));
    assert_eq!(counted.at.as_secs(), 1_797_195_900 + RECOUNT.as_secs());
}

#[tokio::test]
async fn a_request_that_waited_for_a_failed_count_answers_its_error_without_counting() {
    let counter = Scripted::default();
    counter.fail_with(Some(UsageError::Deadline));
    let gate = counter.hold();
    let usage = page(&counter);
    let clock = Hand::new();
    let (first, second, ()) = tokio::join!(
        counts(&usage, &clock),
        counts_after(&usage, &counter, 1, &clock),
        release_after(&counter, 1, &gate),
    );
    assert_eq!(first, Err(UsageError::Deadline));
    assert_eq!(second, Err(UsageError::Deadline));
    assert_eq!(counter.calls(), 1);
}

/// Starts a request for the counts on its own task, as the server runs
/// each request, so a test can cancel it as a closed connection does.
fn request(usage: &Arc<UsagePage>, clock: &Hand) -> JoinHandle<Result<Counted, UsageError>> {
    let (usage, clock) = (usage.clone(), clock.clone());
    #[expect(
        clippy::disallowed_methods,
        reason = "the test aborts this task as a closed connection drops its request"
    )]
    tokio::spawn(async move { counts(&usage, &clock).await })
}

/// Yields often enough for every spawned request to reach its wait.
async fn settle() {
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn cancelled_requests_during_one_slow_count_start_no_second_count() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    // The request that starts the count and two reloads are cancelled
    // while the count runs; two other readers stay.
    let cancelled: Vec<_> = (0..3).map(|_| request(&usage, &clock)).collect();
    let mut open: Vec<_> = (0..2).map(|_| request(&usage, &clock)).collect();
    settle().await;
    assert_eq!(counter.calls(), 1);
    for each in &cancelled {
        each.abort();
    }
    settle().await;
    // A reload and a Retry after the cancellations join the running count.
    open.extend((0..2).map(|_| request(&usage, &clock)));
    settle().await;
    gate.notify_one();
    for each in open {
        assert_eq!(versions(&each.await.unwrap().unwrap()), 1);
    }
    assert_eq!(counter.calls(), 1);
    // The count's result stands for the recount window.
    clock.advance(RECOUNT - Duration::from_secs(1));
    assert_eq!(versions(&counts(&usage, &clock).await.unwrap()), 1);
    assert_eq!(counter.calls(), 1);
}

#[tokio::test]
async fn a_count_whose_every_request_is_cancelled_records_its_result_for_the_recount_window() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    let only = request(&usage, &clock);
    settle().await;
    only.abort();
    settle().await;
    gate.notify_one();
    settle().await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 1));
    // The twin: once the window has passed, a request starts a count and
    // the next request after it gets its result.
    clock.advance(RECOUNT);
    gate.notify_one();
    counts(&usage, &clock).await.unwrap();
    finish(&usage).await;
    let counted = counts(&usage, &clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (2, 2));
}

#[tokio::test]
async fn a_cancelled_failed_count_stands_for_the_recount_window() {
    let counter = Scripted::default();
    counter.fail_with(Some(UsageError::Deadline));
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    let only = request(&usage, &clock);
    settle().await;
    only.abort();
    settle().await;
    gate.notify_one();
    settle().await;
    assert_eq!(counts(&usage, &clock).await, Err(UsageError::Deadline));
    assert_eq!(counter.calls(), 1);
}

#[tokio::test]
async fn stopping_the_page_ends_its_count_and_a_later_request_counts_again() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    let waiting = request(&usage, &clock);
    settle().await;
    assert_eq!(counter.calls(), 1);
    usage.stop().await;
    // The stopped count recorded nothing, so its request has no outcome.
    assert_eq!(waiting.await.unwrap(), Err(UsageError::Unavailable));
    // The twin: a request after the stop starts a new count.
    let later = request(&usage, &clock);
    settle().await;
    gate.notify_one();
    assert_eq!(versions(&later.await.unwrap().unwrap()), 2);
    assert_eq!(counter.calls(), 2);
}

fn signed_in(address: &str) -> Principal {
    let email = Email::try_from(address).unwrap();
    Principal::with_person(
        PrincipalId::try_from(address).unwrap(),
        Person::from(email.clone()),
        Some(email),
    )
}

#[test]
fn under_admins_only_an_admin_is_admitted_and_anyone_else_is_not() {
    let admin = Person::try_from("ana@example.org").unwrap();
    let usage = UsagePage::new(Scripted::default(), UsageReaders::Admins(vec![admin]));
    assert!(usage.admits(&signed_in("ana@example.org")));
    assert!(!usage.admits(&signed_in("jo@example.org")));
    assert!(!usage.admits(&Principal::new(
        PrincipalId::try_from("ana@example.org").unwrap()
    )));
}

#[test]
fn under_signed_in_everyone_signed_in_is_admitted() {
    let usage = page(&Scripted::default());
    assert!(usage.admits(&signed_in("jo@example.org")));
}

#[test]
fn a_count_stands_for_one_hour() {
    assert_eq!(RECOUNT, Duration::from_secs(60 * 60));
}

#[tokio::test]
async fn only_a_request_that_waits_for_a_first_count_calls_its_waiting_hook_and_once() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = page(&counter);
    let clock = Hand::new();
    let waited = AtomicU32::new(0);
    let wait = || {
        waited.fetch_add(1, Ordering::SeqCst);
        Some(())
    };
    let (counted, ()) = tokio::join!(
        usage.counts(&clock, wait),
        release_after(&counter, 1, &gate)
    );
    counted.unwrap().unwrap();
    assert_eq!(waited.load(Ordering::SeqCst), 1);
    // The twins: a standing result, and an earlier result while a recount
    // runs, answer at once without the hook.
    usage
        .counts(&clock, || -> Option<()> {
            panic!("waited for a standing result")
        })
        .await
        .unwrap()
        .unwrap();
    clock.advance(RECOUNT);
    let _gate = counter.hold();
    let earlier = usage
        .counts(&clock, || -> Option<()> {
            panic!("waited with an earlier result")
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(versions(&earlier), 1);
}

#[tokio::test]
async fn a_request_with_no_place_to_wait_answers_at_once_and_the_count_runs_on() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = page(&counter);
    let clock = Hand::new();
    let refused = tokio::time::timeout(QUICK, usage.counts(&clock, || None::<()>)).await;
    assert_eq!(refused.expect("the request answers at once"), None);
    // The twin: a request with a place waits for the same count, and gets
    // its result, with no second count started.
    let (counted, ()) = tokio::join!(counts(&usage, &clock), release_after(&counter, 1, &gate));
    assert_eq!(versions(&counted.unwrap()), 1);
    assert_eq!(counter.calls(), 1);
}

#[tokio::test]
async fn a_waiting_request_holds_its_place_until_the_count_ends() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = page(&counter);
    let clock = Hand::new();
    let places = tokio::sync::Semaphore::new(1);
    let take = || places.try_acquire().ok();
    let (first, second, ()) = tokio::join!(
        usage.counts(&clock, take),
        async {
            while counter.calls() < 1 || places.available_permits() > 0 {
                tokio::task::yield_now().await;
            }
            usage.counts(&clock, || places.try_acquire().ok()).await
        },
        release_after(&counter, 1, &gate),
    );
    assert_eq!(versions(&first.unwrap().unwrap()), 1);
    assert_eq!(second, None, "a second request found the one place free");
    assert_eq!(places.available_permits(), 1);
}
