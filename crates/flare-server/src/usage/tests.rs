use super::{Counted, FRESH, UsagePage, UsageReaders};
use crate::clock::Clock;
use flare_core::{
    Budget, Email, Person, Principal, PrincipalId, Usage, UsageCounts, UsageError, Weeks,
};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Notify;

/// A clock that moves only when a test moves it.
#[derive(Debug, Clone)]
struct Hand {
    start: Instant,
    offset: Arc<AtomicU64>,
}

impl Hand {
    fn new() -> Self {
        Self {
            start: Instant::now(),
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
        *self.fail.lock().unwrap() = error;
    }

    fn hold(&self) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        *self.hold.lock().unwrap() = Some(gate.clone());
        gate
    }
}

impl UsageCounts for Scripted {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let gate = self.hold.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        let failed = *self.fail.lock().unwrap();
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

#[tokio::test]
async fn an_empty_cache_counts_and_shows_the_counts_with_their_time() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    let counted = usage.counts(&clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 1));
    assert_eq!(counted.at.as_secs(), 1_797_195_900);
    assert_eq!(counted.usage.weeks.len(), 12);
}

#[tokio::test]
async fn a_fresh_result_is_shown_without_a_count_for_15_minutes() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    usage.counts(&clock).await.unwrap();
    clock.advance(FRESH - Duration::from_secs(1));
    let counted = usage.counts(&clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 1));
}

#[tokio::test]
async fn after_15_minutes_a_request_counts_again() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    usage.counts(&clock).await.unwrap();
    clock.advance(FRESH);
    let counted = usage.counts(&clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (2, 2));
    assert_eq!(counted.at.as_secs(), 1_797_195_900 + FRESH.as_secs());
}

#[tokio::test]
async fn a_failed_count_with_no_earlier_result_answers_its_error() {
    let counter = Scripted::default();
    counter.fail_with(Some(UsageError::TooManyItems));
    let usage = page(&counter);
    let answer = usage.counts(&Hand::new()).await;
    assert_eq!(answer, Err(UsageError::TooManyItems));
}

#[tokio::test]
async fn a_failed_count_after_an_earlier_result_shows_the_earlier_result_and_its_time() {
    let counter = Scripted::default();
    let usage = page(&counter);
    let clock = Hand::new();
    usage.counts(&clock).await.unwrap();
    clock.advance(FRESH + Duration::from_secs(60));
    counter.fail_with(Some(UsageError::Unavailable));
    let counted = usage.counts(&clock).await.unwrap();
    assert_eq!((versions(&counted), counter.calls()), (1, 2));
    assert_eq!(counted.at.as_secs(), 1_797_195_900);
}

#[tokio::test]
async fn a_request_during_a_count_with_no_result_waits_and_starts_no_second_count() {
    let counter = Scripted::default();
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    let first = tokio::spawn({
        let (usage, clock) = (usage.clone(), clock.clone());
        async move { usage.counts(&clock).await }
    });
    while counter.calls() == 0 {
        tokio::task::yield_now().await;
    }
    let second = tokio::spawn({
        let (usage, clock) = (usage.clone(), clock.clone());
        async move { usage.counts(&clock).await }
    });
    tokio::task::yield_now().await;
    gate.notify_one();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(versions(&first.unwrap()), 1);
    assert_eq!(versions(&second.unwrap()), 1);
    assert_eq!(counter.calls(), 1);
}

#[tokio::test]
async fn a_request_during_a_count_of_a_stale_result_gets_the_stale_result() {
    let counter = Scripted::default();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    usage.counts(&clock).await.unwrap();
    clock.advance(FRESH);
    let gate = counter.hold();
    let first = tokio::spawn({
        let (usage, clock) = (usage.clone(), clock.clone());
        async move { usage.counts(&clock).await }
    });
    while counter.calls() < 2 {
        tokio::task::yield_now().await;
    }
    let during = usage.counts(&clock).await.unwrap();
    assert_eq!(versions(&during), 1);
    gate.notify_one();
    assert_eq!(versions(&first.await.unwrap().unwrap()), 2);
}

#[tokio::test]
async fn a_request_that_waited_for_a_failed_count_answers_its_error_without_counting() {
    let counter = Scripted::default();
    counter.fail_with(Some(UsageError::Deadline));
    let gate = counter.hold();
    let usage = Arc::new(page(&counter));
    let clock = Hand::new();
    let first = tokio::spawn({
        let (usage, clock) = (usage.clone(), clock.clone());
        async move { usage.counts(&clock).await }
    });
    while counter.calls() == 0 {
        tokio::task::yield_now().await;
    }
    let second = tokio::spawn({
        let (usage, clock) = (usage.clone(), clock.clone());
        async move { usage.counts(&clock).await }
    });
    tokio::task::yield_now().await;
    gate.notify_one();
    assert_eq!(first.await.unwrap(), Err(UsageError::Deadline));
    assert_eq!(second.await.unwrap(), Err(UsageError::Deadline));
    assert_eq!(counter.calls(), 1);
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
