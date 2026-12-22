use super::{KEEP, Ready};
use crate::clock::Clock;
use flare_core::Readiness;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// A check that answers its switch, or never finishes while `hangs` is
/// set, and counts its runs.
#[derive(Debug, Clone, Default)]
struct Switched {
    down: Arc<AtomicBool>,
    hangs: Arc<AtomicBool>,
    runs: Arc<AtomicUsize>,
}

impl Readiness for Switched {
    async fn ready(&self) -> bool {
        self.runs.fetch_add(1, Ordering::SeqCst);
        if self.hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        !self.down.load(Ordering::SeqCst)
    }
}

/// A clock that moves only when the test moves it.
#[derive(Debug)]
struct Manual(Mutex<Instant>);

impl Manual {
    fn pass(&self, by: Duration) {
        *flare_core::lock::recovered(&self.0) += by;
    }
}

impl Clock for Manual {
    fn now(&self) -> Instant {
        *flare_core::lock::recovered(&self.0)
    }

    fn wall(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH
    }
}

#[tokio::test]
async fn a_store_that_does_not_answer_makes_the_check_fail_and_one_that_answers_makes_it_pass() {
    let checker = Switched::default();
    let clock = Manual(Mutex::new(flare_core::clock::instant()));
    let ready = Ready::new(checker.clone());
    assert!(ready.answer(&clock).await);
    checker.down.store(true, Ordering::SeqCst);
    clock.pass(KEEP);
    assert!(!ready.answer(&clock).await);
    assert_eq!(checker.runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_outcome_stands_for_5_seconds_and_the_next_request_after_runs_a_new_check() {
    let checker = Switched::default();
    let clock = Manual(Mutex::new(flare_core::clock::instant()));
    let ready = Ready::new(checker.clone());
    assert!(ready.answer(&clock).await);
    checker.down.store(true, Ordering::SeqCst);
    clock.pass(KEEP - Duration::from_millis(1));
    for _ in 0..10 {
        assert!(ready.answer(&clock).await);
    }
    assert_eq!(checker.runs.load(Ordering::SeqCst), 1);
    clock.pass(Duration::from_millis(1));
    assert!(!ready.answer(&clock).await);
    assert_eq!(checker.runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_check_dropped_part_way_counts_as_started_so_a_request_within_5_seconds_starts_no_new_check()
 {
    let checker = Switched::default();
    checker.hangs.store(true, Ordering::SeqCst);
    let clock = Manual(Mutex::new(flare_core::clock::instant()));
    let ready = Ready::new(checker.clone());
    let dropped = tokio::time::timeout(Duration::from_millis(10), ready.answer(&clock)).await;
    assert!(dropped.is_err(), "the hanging check finished");
    assert_eq!(checker.runs.load(Ordering::SeqCst), 1);
    clock.pass(KEEP - Duration::from_millis(1));
    for _ in 0..10 {
        let again = tokio::time::timeout(Duration::from_millis(10), ready.answer(&clock)).await;
        assert_eq!(
            again,
            Ok(false),
            "a request within 5 seconds of an unfinished check"
        );
    }
    assert_eq!(checker.runs.load(Ordering::SeqCst), 1);
    checker.hangs.store(false, Ordering::SeqCst);
    clock.pass(Duration::from_millis(1));
    assert!(ready.answer(&clock).await);
    assert_eq!(checker.runs.load(Ordering::SeqCst), 2);
}
