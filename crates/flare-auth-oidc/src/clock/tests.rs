//! Unit tests of the clock: how an age is measured on both clocks, and the
//! test clock's step back and suspend.

use super::Moment;
use std::time::{Duration, UNIX_EPOCH};

const HOUR: Duration = Duration::from_secs(60 * 60);

fn start() -> Moment {
    Moment {
        instant: flare_core::clock::instant(),
        wall: UNIX_EPOCH + Duration::from_secs(1_800_000_000),
    }
}

#[test]
fn an_age_is_the_time_elapsed_when_both_clocks_moved_together() {
    let earlier = start();
    assert_eq!((earlier + HOUR).since(earlier), HOUR);
}

#[test]
fn a_wall_clock_set_back_leaves_an_age_at_the_monotonic_time_elapsed() {
    let earlier = start();
    let later = Moment {
        instant: earlier.instant + HOUR,
        wall: earlier.wall - 7 * 24 * HOUR,
    };
    assert_eq!(later.since(earlier), HOUR);
}

#[test]
fn a_suspend_or_a_clock_set_forward_makes_an_age_the_wall_time_elapsed() {
    let earlier = start();
    let later = Moment {
        instant: earlier.instant + HOUR,
        wall: earlier.wall + 25 * HOUR,
    };
    assert_eq!(later.since(earlier), 25 * HOUR);
}

#[cfg(feature = "testing")]
mod test_clock {
    use super::super::{Clock as _, TestClock};
    use std::time::Duration;

    #[test]
    fn a_step_back_or_a_suspend_moves_the_wall_time_and_leaves_the_monotonic_time() {
        let clock = TestClock::new();
        let (wall, instant) = (clock.now(), clock.instant());
        clock.step_back(Duration::from_secs(60));
        assert_eq!(clock.now(), wall - Duration::from_secs(60));
        assert_eq!(clock.instant(), instant);
        clock.suspend(Duration::from_secs(120));
        assert_eq!(clock.now(), wall + Duration::from_secs(60));
        assert_eq!(clock.instant(), instant);
        // The twin: advancing moves both times.
        clock.advance(Duration::from_secs(90));
        assert_eq!(clock.now(), wall + Duration::from_secs(150));
        assert_eq!(clock.instant(), instant + Duration::from_secs(90));
    }
}
