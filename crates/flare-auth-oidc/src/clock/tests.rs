//! Unit tests of the test clock's step back and suspend. flare-core's
//! clock tests measure an age on both clocks.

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
