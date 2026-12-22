use super::State;
use crate::usage::{Counted, RECOUNT};
use flare_core::{Budget, Tally, Timestamp, USAGE_WEEKS, UsageError, Weeks};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// A result whose `at` is `seconds`.
fn counted(seconds: u64) -> Counted {
    let at = Timestamp::from_secs(1_800_000_000 + seconds);
    let weeks = Weeks::before(at, USAGE_WEEKS);
    let budget = Budget::new(flare_core::clock::instant() + Duration::from_secs(20), 10);
    Counted {
        usage: Tally::new(&weeks, &budget).finish(),
        at,
    }
}

fn channel() -> watch::Receiver<bool> {
    watch::channel(false).1
}

/// The state after one count that started at `started` with `counted`.
fn done(started: Instant, counted: Result<Counted, UsageError>) -> State {
    let mut state = State::Empty;
    state.start(channel());
    state.finish(started, counted);
    state
}

#[test]
fn empty_has_no_result_no_running_count_and_starts_the_first_count() {
    let mut state = State::Empty;
    assert!(state.standing(flare_core::clock::instant()).is_none());
    assert!(state.running().is_none());
    assert!(state.last().is_none());
    assert_eq!(state.outcome(), Err(UsageError::Unavailable));
    state.start(channel());
    assert!(matches!(state, State::First(_)));
}

#[test]
fn first_has_a_running_count_and_no_result_and_a_stop_returns_to_empty() {
    let mut state = State::Empty;
    state.start(channel());
    assert!(state.running().is_some());
    assert!(state.last().is_none());
    assert!(state.standing(flare_core::clock::instant()).is_none());
    // A second start keeps the count that runs.
    state.start(channel());
    assert!(matches!(state, State::First(_)));
    state.stop();
    assert!(matches!(state, State::Empty));
}

#[test]
fn a_young_done_answers_its_result_at_once_and_its_failure_too() {
    let now = flare_core::clock::instant();
    let state = done(now, Ok(counted(1)));
    assert!(matches!(state, State::Done(_)));
    assert_eq!(
        state.standing(now + RECOUNT - Duration::from_secs(1)),
        Some(Ok(counted(1)))
    );
    assert!(state.running().is_none());
    let failed = done(now, Err(UsageError::Deadline));
    assert_eq!(failed.standing(now), Some(Err(UsageError::Deadline)));
}

#[test]
fn an_old_done_stands_no_longer_and_a_start_moves_it_to_again_with_its_result() {
    let now = flare_core::clock::instant();
    let mut state = done(now, Ok(counted(1)));
    assert!(state.standing(now + RECOUNT).is_none());
    state.start(channel());
    assert!(matches!(state, State::Again(..)));
    assert_eq!(state.last(), Some(&counted(1)));
    assert!(state.running().is_some());
}

#[test]
fn again_answers_the_earlier_result_and_a_stop_returns_to_the_same_done() {
    let now = flare_core::clock::instant();
    let mut state = done(now, Ok(counted(1)));
    state.start(channel());
    assert!(state.standing(now).is_none());
    assert_eq!(state.outcome(), Ok(counted(1)));
    state.stop();
    assert!(matches!(state, State::Done(_)));
    assert_eq!(state.standing(now), Some(Ok(counted(1))));
}

#[test]
fn a_finished_recount_replaces_the_result_and_a_failed_one_keeps_it_with_its_own_time() {
    let first = flare_core::clock::instant();
    let later = first + RECOUNT;
    let mut state = done(first, Ok(counted(1)));
    state.start(channel());
    state.finish(later, Ok(counted(2)));
    assert_eq!(state.standing(later), Some(Ok(counted(2))));
    state.start(channel());
    let latest = later + RECOUNT;
    state.finish(latest, Err(UsageError::Unavailable));
    assert_eq!(state.standing(latest), Some(Ok(counted(2))));
    assert!(state.standing(latest + RECOUNT).is_none());
}
