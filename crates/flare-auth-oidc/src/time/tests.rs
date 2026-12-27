//! Unit tests of the test clock's step back and suspend. flare-core's
//! moment tests measure an age on both clocks.

#[cfg(feature = "testing")]
mod test_clock {
    use super::super::TestClock;
    use crumbkit_clock::Clock as _;
    use std::time::Duration;

    #[test]
    fn a_step_back_or_a_suspend_moves_the_wall_time_and_leaves_the_monotonic_time() {
        let clock = TestClock::new();
        let (wall, instant) = (clock.wall(), clock.now());
        clock.step_back(Duration::from_secs(60));
        assert_eq!(clock.wall(), wall - Duration::from_secs(60));
        assert_eq!(clock.now(), instant);
        clock.suspend(Duration::from_secs(120));
        assert_eq!(clock.wall(), wall + Duration::from_secs(60));
        assert_eq!(clock.now(), instant);
        // The twin: advancing moves both times.
        clock.advance(Duration::from_secs(90));
        assert_eq!(clock.wall(), wall + Duration::from_secs(150));
        assert_eq!(clock.now(), instant + Duration::from_secs(90));
    }
}

#[cfg(feature = "testing")]
mod shared {
    use super::super::TestClock;
    use crumbkit_clock::Clock as _;
    use std::time::Duration;

    #[test]
    fn a_clone_moves_with_every_move_of_the_clock_it_came_from() {
        let clock = TestClock::new();
        let held = clock.clone();
        let (wall, instant) = (held.wall(), held.now());
        clock.advance(Duration::from_secs(90));
        clock.suspend(Duration::from_secs(120));
        clock.step_back(Duration::from_secs(60));
        assert_eq!(held.wall(), wall + Duration::from_secs(150));
        assert_eq!(held.now(), instant + Duration::from_secs(90));
    }
}
