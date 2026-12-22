use super::{elapsed, instant, wall};
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn the_monotonic_clock_never_goes_back_between_two_readings() {
    let first = instant();
    let second = instant();
    assert!(second >= first);
}

#[test]
fn the_time_elapsed_since_a_later_instant_is_zero() {
    let later = instant() + Duration::from_secs(60);
    assert_eq!(elapsed(later), Duration::ZERO);
}

#[test]
fn the_wall_clock_reads_a_time_after_the_unix_epoch() {
    assert!(wall() > UNIX_EPOCH);
}
