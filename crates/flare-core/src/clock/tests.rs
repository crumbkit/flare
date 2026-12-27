use super::{Moment, elapsed, instant, wall};
use std::time::{Duration, UNIX_EPOCH};

const HOUR: Duration = Duration::from_secs(60 * 60);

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

fn start() -> Moment {
    Moment::new(instant(), UNIX_EPOCH + Duration::from_secs(1_800_000_000))
}

#[test]
fn an_age_is_the_time_elapsed_when_both_clocks_moved_together() {
    let earlier = start();
    assert_eq!((earlier + HOUR).since(earlier), HOUR);
}

#[test]
fn a_wall_clock_set_back_leaves_an_age_at_the_monotonic_time_elapsed() {
    let earlier = start();
    let later = Moment::new(earlier.instant + HOUR, earlier.wall - 7 * 24 * HOUR);
    assert_eq!(later.since(earlier), HOUR);
}

#[test]
fn a_suspend_or_a_clock_set_forward_makes_an_age_the_wall_time_elapsed() {
    let earlier = start();
    let later = Moment::new(earlier.instant + HOUR, earlier.wall + 25 * HOUR);
    assert_eq!(later.since(earlier), 25 * HOUR);
}
