use super::Moment;
use crumbkit_clock::Clock as _;
use std::time::{Duration, UNIX_EPOCH};

const HOUR: Duration = Duration::from_secs(60 * 60);

fn start() -> Moment {
    Moment::new(
        crumbkit_clock::now(),
        UNIX_EPOCH + Duration::from_secs(1_800_000_000),
    )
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

#[test]
fn a_moment_of_a_clock_reads_both_of_its_clocks() {
    let clock = crumbkit_clock::ManualClock::new();
    let earlier = Moment::of(&clock);
    assert_eq!((earlier.instant, earlier.wall), (clock.now(), clock.wall()));
    clock.advance(HOUR);
    assert_eq!(Moment::of(&clock).since(earlier), HOUR);
}
