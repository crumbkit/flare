use super::{Attempt, Busy, Final, Policy, Resend, Sent, Settled, Token, bounded, run};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A policy with short durations, so a test that runs to the deadline ends
/// quickly.
fn quick(deadline_ms: u64) -> Policy {
    Policy {
        deadline: Duration::from_millis(deadline_ms),
        resend_gap: Duration::from_millis(40),
        throttles: 5,
        contention: Duration::from_millis(150),
        contention_wait: Duration::from_millis(8),
        backoff: Duration::from_millis(1),
        throttle: Duration::from_millis(2),
    }
}

/// An attempt that answers each send from a script, and records each build,
/// each token and each moment it was sent.
#[derive(Default)]
struct Scripted {
    sends: Mutex<VecDeque<Sent<u32, &'static str>>>,
    builds: Mutex<u32>,
    tokens: Mutex<Vec<(u32, String, Instant)>>,
    settle: Option<Settled<u32>>,
    settled: Mutex<u32>,
    /// Whether a send past the script commits and loses its answer.
    then: Option<Sent<u32, &'static str>>,
}

impl Scripted {
    fn new(sends: Vec<Sent<u32, &'static str>>) -> Self {
        Self {
            sends: Mutex::new(sends.into()),
            ..Self::default()
        }
    }

    fn tokens(&self) -> Vec<(u32, String, Instant)> {
        flare_core::lock::recovered(&self.tokens).clone()
    }
}

impl Attempt for Scripted {
    type Built = u32;
    type Done = u32;
    type Refused = &'static str;

    async fn build(&self) -> Result<u32, Sent<u32, &'static str>> {
        let mut builds = flare_core::lock::recovered(&self.builds);
        *builds += 1;
        Ok(*builds)
    }

    async fn send(&self, built: &u32, token: &Token) -> Sent<u32, &'static str> {
        flare_core::lock::recovered(&self.tokens).push((
            *built,
            token.as_str().to_owned(),
            crumbkit_clock::now(),
        ));
        let next = flare_core::lock::recovered(&self.sends).pop_front();
        next.or_else(|| self.then.clone())
            .unwrap_or(Sent::Unavailable)
    }

    async fn settle(&self, _built: &u32) -> Settled<u32> {
        *flare_core::lock::recovered(&self.settled) += 1;
        self.settle.clone().unwrap_or(Settled::Unavailable)
    }
}

#[tokio::test]
async fn an_answered_send_is_returned_without_a_resend() {
    let attempt = Scripted::new(vec![Sent::Done(7)]);
    assert_eq!(run(&quick(500), &attempt).await, Final::Done(7));
    assert_eq!(attempt.tokens().len(), 1);
}

#[tokio::test]
async fn a_resend_after_an_unknown_outcome_reuses_its_token() {
    let attempt = Scripted::new(vec![
        Sent::Unknown(Resend::AfterGap),
        Sent::Unknown(Resend::AfterGap),
        Sent::Done(3),
    ]);
    assert_eq!(run(&quick(2_000), &attempt).await, Final::Done(3));
    let tokens = attempt.tokens();
    assert_eq!(tokens.len(), 3);
    assert!(
        tokens
            .iter()
            .all(|(built, token, _)| *built == 1 && *token == tokens[0].1)
    );
}

#[tokio::test]
async fn a_resend_waits_the_gap_after_the_first_send_of_its_token() {
    let attempt = Scripted::new(vec![Sent::Unknown(Resend::AfterGap), Sent::Done(3)]);
    let policy = quick(2_000);
    run(&policy, &attempt).await;
    let tokens = attempt.tokens();
    assert!(tokens[1].2.duration_since(tokens[0].2) >= policy.resend_gap);
}

#[tokio::test]
async fn a_fresh_attempt_after_a_cancellation_rebuilds_and_takes_a_new_token() {
    let attempt = Scripted::new(vec![Sent::Again, Sent::Done(4)]);
    assert_eq!(run(&quick(2_000), &attempt).await, Final::Done(4));
    let tokens = attempt.tokens();
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 2);
    assert_eq!((tokens[0].0, tokens[1].0), (1, 2));
    assert_ne!(tokens[0].1, tokens[1].1);
}

#[tokio::test]
async fn throttles_stop_after_five_attempts_with_unavailable() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Busy(Busy::Throttled));
    assert_eq!(run(&quick(5_000), &attempt).await, Final::Unavailable);
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 5);
}

#[tokio::test]
async fn a_put_that_meets_another_put_of_its_object_ends_after_five_sends() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Busy(Busy::Taken));
    assert_eq!(run(&quick(5_000), &attempt).await, Final::Unavailable);
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 5);
    assert_eq!(attempt.tokens().len(), 5);
}

#[tokio::test]
async fn conflicts_and_throttles_do_not_count_toward_the_five_sends_of_a_taken_object() {
    let mut sends = vec![Sent::Busy(Busy::Conflict); 6];
    sends.extend(vec![Sent::Busy(Busy::Throttled); 4]);
    sends.extend(vec![Sent::Busy(Busy::Taken); 4]);
    sends.push(Sent::Done(9));
    let attempt = Scripted::new(sends);
    assert_eq!(run(&quick(5_000), &attempt).await, Final::Done(9));
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 15);
}

#[tokio::test]
async fn conflicts_alone_are_retried_past_five_attempts_until_their_time_limit() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Busy(Busy::Conflict));
    let started = crumbkit_clock::now();
    assert_eq!(run(&quick(5_000), &attempt).await, Final::Unavailable);
    let took = crumbkit_clock::since(started);
    assert!(*flare_core::lock::recovered(&attempt.builds) > 5);
    assert!(took >= Duration::from_millis(150) && took < Duration::from_secs(2));
}

#[tokio::test]
async fn failed_conditions_and_conflicts_mixed_are_retried_past_five_of_each() {
    // Six failed conditions and six conflicts, alternating, come before the
    // write is stored.
    let mut sends = Vec::new();
    for _ in 0..6 {
        sends.extend([Sent::Again, Sent::Busy(Busy::Conflict)]);
    }
    sends.push(Sent::Done(2));
    let attempt = Scripted::new(sends);
    assert_eq!(run(&quick(5_000), &attempt).await, Final::Done(2));
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 13);
}

#[tokio::test]
async fn a_refusal_is_returned_and_nothing_is_settled() {
    let attempt = Scripted::new(vec![Sent::Refused("taken")]);
    assert_eq!(run(&quick(500), &attempt).await, Final::Refused("taken"));
    assert_eq!(*flare_core::lock::recovered(&attempt.settled), 0);
}

#[tokio::test]
async fn a_send_that_commits_and_loses_every_answer_is_settled_as_done_at_the_deadline() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Unknown(Resend::AfterGap));
    attempt.settle = Some(Settled::Matches(9));
    assert_eq!(run(&quick(300), &attempt).await, Final::Done(9));
    assert_eq!(*flare_core::lock::recovered(&attempt.settled), 1);
    let tokens = attempt.tokens();
    assert!(tokens.len() >= 2);
    assert!(tokens.iter().all(|(_, token, _)| *token == tokens[0].1));
}

#[tokio::test]
async fn an_unknown_outcome_whose_read_finds_no_match_is_unavailable() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Unknown(Resend::AfterGap));
    attempt.settle = Some(Settled::Differs);
    assert_eq!(run(&quick(300), &attempt).await, Final::Unavailable);
}

#[tokio::test]
async fn a_refusal_of_a_resend_after_an_unknown_outcome_is_returned_and_nothing_is_settled() {
    let mut attempt = Scripted::new(vec![
        Sent::Unknown(Resend::AfterGap),
        Sent::Refused("stale"),
    ]);
    attempt.settle = Some(Settled::Matches(5));
    assert_eq!(run(&quick(2_000), &attempt).await, Final::Refused("stale"));
    assert_eq!(*flare_core::lock::recovered(&attempt.settled), 0);
}

#[tokio::test]
async fn a_send_that_never_answers_is_resent_a_few_times_with_growing_waits_until_the_deadline() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Unknown(Resend::AfterGap));
    attempt.settle = Some(Settled::Differs);
    let policy = quick(600);
    assert_eq!(run(&policy, &attempt).await, Final::Unavailable);
    let tokens = attempt.tokens();
    assert!(
        (2..=6).contains(&tokens.len()),
        "{} sends before the deadline",
        tokens.len()
    );
    let waits: Vec<Duration> = tokens
        .windows(2)
        .map(|pair| pair[1].2.duration_since(pair[0].2))
        .collect();
    assert!(
        waits.iter().all(|wait| *wait >= policy.resend_gap),
        "{waits:?}"
    );
    let slack = Duration::from_millis(15);
    assert!(
        waits.windows(2).all(|pair| pair[1] + slack >= pair[0]),
        "{waits:?}"
    );
}

#[tokio::test]
async fn a_server_error_is_resent_with_its_token_and_does_not_wait_the_gap() {
    let mut sends = vec![Sent::Unknown(Resend::Soon); 4];
    sends.push(Sent::Done(3));
    let attempt = Scripted::new(sends);
    // The gap is longer than the deadline, so a resend that waited the gap
    // would end in Unavailable, not Done.
    let policy = Policy {
        resend_gap: Duration::from_secs(10),
        ..quick(2_000)
    };
    assert_eq!(run(&policy, &attempt).await, Final::Done(3));
    let tokens = attempt.tokens();
    assert_eq!(tokens.len(), 5);
    assert!(tokens.iter().all(|(_, token, _)| *token == tokens[0].1));
}

#[tokio::test]
async fn a_throttle_after_an_unknown_outcome_keeps_the_token_until_an_answer_settles_it() {
    for busy in [Busy::Throttled, Busy::Conflict] {
        let mut attempt = Scripted::new(vec![
            Sent::Unknown(Resend::Soon),
            Sent::Busy(busy),
            Sent::Busy(busy),
            Sent::Done(6),
        ]);
        attempt.settle = Some(Settled::Differs);
        assert_eq!(run(&quick(2_000), &attempt).await, Final::Done(6));
        let tokens = attempt.tokens();
        assert_eq!(tokens.len(), 4);
        assert!(
            tokens
                .iter()
                .all(|(built, token, _)| *built == 1 && *token == tokens[0].1)
        );
    }
}

#[tokio::test]
async fn throttles_after_an_unknown_outcome_never_read_as_nothing_written() {
    for settled in [Settled::Differs, Settled::Unavailable] {
        let mut attempt = Scripted::new(vec![Sent::Unknown(Resend::Soon)]);
        attempt.then = Some(Sent::Busy(Busy::Throttled));
        attempt.settle = Some(settled);
        assert_eq!(run(&quick(2_000), &attempt).await, Final::Unavailable);
        assert_eq!(*flare_core::lock::recovered(&attempt.builds), 1);
        assert_eq!(attempt.tokens().len(), 6);
    }
}

#[tokio::test]
async fn a_throttle_after_an_applied_write_is_done_as_soon_as_the_read_finds_the_write() {
    let mut attempt = Scripted::new(vec![Sent::Unknown(Resend::Soon)]);
    attempt.then = Some(Sent::Busy(Busy::Throttled));
    attempt.settle = Some(Settled::Matches(8));
    assert_eq!(run(&quick(2_000), &attempt).await, Final::Done(8));
    assert_eq!(attempt.tokens().len(), 2);
}

#[tokio::test]
async fn throttles_alone_rebuild_with_new_tokens_and_wait_longer_each_time_for_five_attempts() {
    let mut attempt = Scripted::new(Vec::new());
    attempt.then = Some(Sent::Busy(Busy::Throttled));
    let policy = Policy {
        throttle: Duration::from_millis(40),
        ..quick(5_000)
    };
    assert_eq!(run(&policy, &attempt).await, Final::Unavailable);
    assert_eq!(*flare_core::lock::recovered(&attempt.builds), 5);
    let tokens = attempt.tokens();
    for (number, pair) in tokens.windows(2).enumerate() {
        assert_ne!(pair[0].1, pair[1].1);
        let least = policy.throttle / 2 * (1 << number);
        assert!(pair[1].2.duration_since(pair[0].2) >= least);
    }
}

#[test]
fn a_call_ends_long_before_the_10_minutes_that_dynamodb_keeps_a_token() {
    assert!(Policy::STORE.deadline <= Duration::from_secs(60));
}

#[tokio::test]
async fn the_deadline_bounds_a_send_that_never_answers() {
    struct Hangs;
    impl Attempt for Hangs {
        type Built = ();
        type Done = ();
        type Refused = ();
        async fn build(&self) -> Result<(), Sent<(), ()>> {
            Ok(())
        }
        async fn send(&self, (): &(), _token: &Token) -> Sent<(), ()> {
            std::future::pending().await
        }
        async fn settle(&self, (): &()) -> Settled<()> {
            Settled::Differs
        }
    }
    assert_eq!(run(&quick(200), &Hangs).await, Final::Unavailable);
}

#[test]
fn a_token_is_32_hexadecimal_characters_and_never_repeats() {
    let first = Token::fresh().unwrap();
    let second = Token::fresh().unwrap();
    assert_eq!(first.as_str().len(), 32);
    assert!(first.as_str().bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(first.as_str(), second.as_str());
}

#[test]
fn a_final_answer_is_the_stores_result_with_its_own_unavailable_error() {
    assert_eq!(Final::<u8, &str>::Done(3).result("unavailable"), Ok(3));
    assert_eq!(
        Final::<u8, &str>::Refused("taken").result("unavailable"),
        Err("taken")
    );
    assert_eq!(
        Final::<u8, &str>::Unavailable.result("unavailable"),
        Err("unavailable")
    );
}

#[tokio::test]
async fn a_call_inside_a_request_stops_at_the_requests_deadline_and_one_outside_takes_the_policys()
{
    let never = || {
        let mut attempt = Scripted::new(Vec::new());
        attempt.then = Some(Sent::Unknown(Resend::AfterGap));
        attempt.settle = Some(Settled::Differs);
        attempt
    };
    let attempt = never();
    let started = crumbkit_clock::now();
    let deadline = started + Duration::from_millis(150);
    // The policy's own deadline is an hour, so a call that ignored the
    // request's deadline would run until the test runner stops it.
    let answer = flare_core::deadline::serving(deadline, run(&quick(3_600_000), &attempt)).await;
    assert_eq!(answer, Final::Unavailable);
    // The twin: outside any request the call runs to the policy's own
    // deadline.
    let attempt = never();
    let started = crumbkit_clock::now();
    assert_eq!(run(&quick(600), &attempt).await, Final::Unavailable);
    assert!(crumbkit_clock::since(started) >= Duration::from_millis(600));
}

#[tokio::test]
async fn a_read_inside_a_request_whose_deadline_passed_answers_a_timeout_and_one_with_time_answers()
{
    type Answer = Result<u32, aws_sdk_dynamodb::error::SdkError<(), ()>>;
    let slow = async {
        tokio::time::timeout(Duration::from_secs(60), std::future::pending::<()>())
            .await
            .ok();
        Ok(1)
    };
    let passed = crumbkit_clock::now();
    let answer: Answer = flare_core::deadline::serving(passed, bounded(slow)).await;
    assert!(matches!(
        answer,
        Err(aws_sdk_dynamodb::error::SdkError::TimeoutError(_))
    ));
    let later = crumbkit_clock::now() + Duration::from_secs(5);
    let quick_read = async { Ok(2) };
    let answer: Answer = flare_core::deadline::serving(later, bounded(quick_read)).await;
    assert_eq!(answer.ok(), Some(2));
}
