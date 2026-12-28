use super::{Cause, Policy, Waits};
use crate::dynamodb::retry::{Attempt, Busy, Final, Sent, Settled, Token, run};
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
        .after_contention(first + Duration::from_millis(4_970))
        .unwrap();
    // The third wait is at least 50 milliseconds, so only the end of the
    // window cuts it to 30.
    assert!(late <= Duration::from_millis(30), "{late:?}");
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
    // The first wait is at least 12.5 milliseconds, so only the deadline
    // cuts it to 10.
    let late = waits
        .after_contention(deadline - Duration::from_millis(10))
        .unwrap();
    assert!(late <= Duration::from_millis(10), "{late:?}");
    assert_eq!(waits.after_contention(deadline), None);
}

#[tokio::test]
async fn a_requests_deadline_ends_contention_retries_when_it_comes_first() {
    let deadline = crumbkit_clock::now() + Duration::from_millis(300);
    let request_end = Instant::from_std(deadline);
    let policy = Policy::STORE;
    let (first, at_request_end) = flare_core::deadline::serving(deadline, async {
        let mut waits = Waits::new(&policy);
        let first = waits.after_contention(now());
        (first, waits.after_contention(request_end))
    })
    .await;
    assert!(first.is_some_and(|wait| wait <= Duration::from_millis(300)));
    // The policy allows 20 seconds; the request's end comes first.
    assert_eq!(at_request_end, None);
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

/// Answers a conflict to every send for its first 200 milliseconds, and a
/// failed condition after that.
struct ConflictsThenChanged {
    started: std::time::Instant,
}

impl Attempt for ConflictsThenChanged {
    type Built = ();
    type Done = ();
    type Refused = ();

    async fn build(&self) -> Result<(), Sent<(), ()>> {
        Ok(())
    }

    async fn send(&self, (): &(), _token: &Token) -> Sent<(), ()> {
        if crumbkit_clock::since(self.started) < Duration::from_millis(200) {
            Sent::Busy(Busy::Conflict)
        } else {
            Sent::Again
        }
    }

    async fn settle(&self, (): &()) -> Settled<()> {
        Settled::Differs
    }
}

#[tokio::test]
async fn failed_conditions_after_conflicts_end_in_the_conflicts_window() {
    let policy = Policy {
        backoff: Duration::from_millis(1),
        contention: Duration::from_millis(300),
        contention_wait: Duration::from_millis(8),
        ..Policy::STORE
    };
    let started = crumbkit_clock::now();
    let attempt = ConflictsThenChanged { started };
    assert_eq!(run(&policy, &attempt).await, Final::Unavailable);
    let took = crumbkit_clock::since(started);
    // One shared window ends at 300 milliseconds. A window of their own for
    // the failed conditions would run to 500.
    assert!(
        took >= Duration::from_millis(300) && took < Duration::from_millis(450),
        "{took:?}"
    );
}
