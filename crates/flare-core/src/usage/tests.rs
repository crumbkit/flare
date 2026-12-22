use super::{Budget, Tally, UsageError, Weeks};
use crate::{PrincipalId, ShareId, Timestamp};
use std::time::{Duration, Instant};

const DAY: u64 = 24 * 60 * 60;

/// Monday 7 December 2026, 00:00 UTC.
const MONDAY: u64 = 1_796_601_600;

fn owner(text: &str) -> PrincipalId {
    PrincipalId::try_from(text).unwrap()
}

fn later() -> Budget {
    Budget::new(crate::clock::instant() + Duration::from_secs(60), 1_000)
}

#[test]
fn the_constant_monday_is_a_monday() {
    // 1 January 1970 was a Thursday, so a Monday is 4 days past a multiple
    // of 7 days.
    assert_eq!((MONDAY / DAY) % 7, 4);
}

#[test]
fn twelve_weeks_end_at_the_monday_of_the_current_week() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY + 3 * DAY + 5), 12);
    let starts: Vec<u64> = weeks.starts().map(Timestamp::as_secs).collect();
    assert_eq!(starts.len(), 12);
    assert_eq!(starts.first(), Some(&(MONDAY - 12 * 7 * DAY)));
    assert_eq!(starts.last(), Some(&(MONDAY - 7 * DAY)));
}

#[test]
fn a_moment_on_monday_at_midnight_starts_a_new_current_week() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY), 12);
    assert_eq!(
        weeks.starts().last().map(Timestamp::as_secs),
        Some(MONDAY - 7 * DAY)
    );
}

#[test]
fn sunday_at_23_59_59_falls_in_the_week_before_and_monday_in_none() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY + 60), 12);
    assert_eq!(weeks.index(Timestamp::from_secs(MONDAY - 1)), Some(11));
    assert_eq!(weeks.index(Timestamp::from_secs(MONDAY)), None);
    assert_eq!(
        weeks.index(Timestamp::from_secs(MONDAY - 12 * 7 * DAY)),
        Some(0)
    );
    assert_eq!(
        weeks.index(Timestamp::from_secs(MONDAY - 12 * 7 * DAY - 1)),
        None
    );
}

#[test]
fn an_owner_with_two_shares_in_one_week_is_counted_once() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY + 60), 12);
    let budget = later();
    let mut tally = Tally::new(&weeks, &budget);
    let ana = owner("ana@example.org");
    tally.share(&ana, Timestamp::from_secs(MONDAY - 2 * DAY));
    tally.share(&ana, Timestamp::from_secs(MONDAY - DAY));
    tally.share(
        &owner("jo@example.org"),
        Timestamp::from_secs(MONDAY - 20 * DAY),
    );
    let usage = tally.finish();
    assert_eq!(usage.documents, 3);
    assert_eq!(usage.sharers, 2);
    let last = usage.weeks.last().unwrap();
    assert_eq!((last.documents, last.sharers), (2, 1));
    let earlier = &usage.weeks[9];
    assert_eq!((earlier.documents, earlier.sharers), (1, 1));
}

#[test]
fn a_response_linked_to_two_flares_counts_once() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY), 12);
    let budget = later();
    let mut tally = Tally::new(&weeks, &budget);
    let response = ShareId::from_random([3; 16]);
    tally.response(&response);
    tally.response(&response);
    tally.response(&ShareId::from_random([4; 16]));
    assert_eq!(tally.finish().responses, 2);
}

#[test]
fn reading_more_items_than_the_cap_fails_the_count() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY), 12);
    let budget = Budget::new(crate::clock::instant() + Duration::from_secs(60), 10);
    let mut tally = Tally::new(&weeks, &budget);
    assert_eq!(tally.read(10), Ok(()));
    assert_eq!(tally.read(1), Err(UsageError::TooManyItems));
}

#[test]
fn a_passed_deadline_fails_the_next_read() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY), 12);
    let budget = Budget::new(crate::clock::instant(), 1_000);
    let mut tally = Tally::new(&weeks, &budget);
    assert_eq!(tally.read(1), Err(UsageError::Deadline));
}

#[test]
fn an_empty_tally_gives_every_count_zero_and_twelve_empty_weeks() {
    let weeks = Weeks::before(Timestamp::from_secs(MONDAY), 12);
    let budget = later();
    let usage = Tally::new(&weeks, &budget).finish();
    assert_eq!(usage.documents + usage.versions + usage.sharers, 0);
    assert_eq!(usage.everyone + usage.comments + usage.responses, 0);
    assert_eq!(usage.teams, 0);
    assert_eq!(usage.weeks.len(), 12);
    assert!(
        usage
            .weeks
            .iter()
            .all(|week| week.documents == 0 && week.sharers == 0)
    );
}
