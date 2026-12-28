use super::{Cause, Policy, Waits};
use crate::dynamodb::retry::Busy;
use std::time::Duration;
use tokio::time::Instant;

fn now() -> Instant {
    Instant::from_std(crumbkit_clock::now())
}

#[test]
fn contention_waits_start_at_25_milliseconds_double_and_never_exceed_400() {
    let policy = Policy::STORE;
    let mut waits = Waits::new(&policy);
    let at = now();
    for number in 1..=12_u32 {
        let full = Duration::from_millis(25)
            .saturating_mul(1 << (number - 1).min(10))
            .min(Duration::from_millis(400));
        let wait = waits.after_contention(at).unwrap();
        assert!(wait >= full / 2 && wait <= full, "{number}: {wait:?}");
    }
}

#[test]
fn contention_is_retried_until_five_seconds_after_the_first_and_never_past_that() {
    let policy = Policy::STORE;
    let mut waits = Waits::new(&policy);
    let first = now();
    assert!(waits.after_contention(first).is_some());
    // A later conflict or failed condition does not move the start of the
    // five seconds.
    let later = waits.after_contention(first + Duration::from_secs(3));
    assert!(later.is_some());
    let late = waits
        .after_contention(first + Duration::from_millis(4_950))
        .unwrap();
    assert!(late <= Duration::from_millis(50), "{late:?}");
    assert_eq!(waits.after_contention(first + Duration::from_secs(5)), None);
}

#[test]
fn the_calls_deadline_ends_contention_retries_before_the_five_seconds() {
    let policy = Policy {
        deadline: Duration::from_secs(1),
        ..Policy::STORE
    };
    let mut waits = Waits::new(&policy);
    let deadline = waits.deadline;
    let late = waits
        .after_contention(deadline - Duration::from_millis(30))
        .unwrap();
    assert!(late <= Duration::from_millis(30), "{late:?}");
    assert_eq!(waits.after_contention(deadline), None);
}

#[tokio::test]
async fn a_requests_deadline_ends_contention_retries_when_it_comes_first() {
    let deadline = crumbkit_clock::now() + Duration::from_millis(300);
    let policy = Policy::STORE;
    let (first, at_deadline) = flare_core::deadline::serving(deadline, async {
        let mut waits = Waits::new(&policy);
        let first = waits.after_contention(now());
        let end = waits.deadline;
        (first, waits.after_contention(end))
    })
    .await;
    assert!(first.is_some_and(|wait| wait <= Duration::from_millis(300)));
    assert_eq!(at_deadline, None);
}

#[test]
fn throttles_keep_five_tries_and_a_first_wait_of_up_to_a_second() {
    let policy = Policy::STORE;
    let mut waits = Waits::new(&policy);
    let at = now();
    let first = waits.after_throttle().unwrap();
    assert!(first >= Duration::from_millis(500) && first <= Duration::from_secs(1));
    for _ in 0..3 {
        // Contention between throttles does not count toward the five.
        assert!(waits.after_contention(at).is_some());
        assert!(waits.after_throttle().is_some());
    }
    assert!(waits.after_contention(at).is_some());
    assert_eq!(waits.after_throttle(), None);
}

#[test]
fn a_conflict_and_a_throttle_keep_their_causes_and_a_failed_condition_has_its_own() {
    assert_eq!(Cause::from(Busy::Conflict), Cause::Conflict);
    assert_eq!(Cause::from(Busy::Throttled), Cause::Throttled);
    assert_ne!(Cause::Changed, Cause::Conflict);
}
