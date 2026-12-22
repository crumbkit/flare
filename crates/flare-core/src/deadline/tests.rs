use super::{remaining, serving};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(20);

#[test]
fn a_call_outside_any_request_takes_the_whole_limit() {
    assert_eq!(remaining(LIMIT), LIMIT);
}

#[test]
fn a_call_inside_a_request_takes_what_remains_of_its_deadline() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let deadline = crate::clock::instant() + Duration::from_secs(5);
    let left = runtime.block_on(serving(deadline, async { remaining(LIMIT) }));
    assert!(left <= Duration::from_secs(5), "{left:?}");
    assert!(left > Duration::from_secs(4), "{left:?}");
    // The twin: a request with more time than the limit gives the limit.
    let late = crate::clock::instant() + Duration::from_secs(60);
    assert_eq!(
        runtime.block_on(serving(late, async { remaining(LIMIT) })),
        LIMIT
    );
}

#[test]
fn a_call_after_the_deadline_has_no_time() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let passed = crate::clock::instant();
    let left = runtime.block_on(serving(passed, async { remaining(LIMIT) }));
    assert_eq!(left, Duration::ZERO);
}
