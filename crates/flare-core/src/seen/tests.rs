use super::SeenMark;
use crate::{Position, ShareVersion, Timestamp};

fn mark(position: u64, version: u32, at: u64) -> SeenMark {
    SeenMark::new(
        Position::new(position),
        ShareVersion::try_from(version).unwrap(),
        Timestamp::from_secs(at),
    )
}

#[test]
fn a_mark_at_or_below_the_marker_changes_nothing() {
    let held = mark(9, 3, 100);
    assert_eq!(held.merged(mark(9, 3, 200)), held);
    assert_eq!(held.merged(mark(4, 1, 200)), held);
}

#[test]
fn a_mark_keeps_the_larger_position_and_the_larger_version_each_on_its_own() {
    let held = mark(9, 3, 100);
    assert_eq!(held.merged(mark(12, 2, 200)), mark(12, 3, 200));
    assert_eq!(held.merged(mark(4, 5, 200)), mark(9, 5, 200));
}

#[test]
fn a_marker_covers_a_mark_only_when_it_holds_both_values() {
    let held = mark(9, 3, 100);
    assert!(held.covers(&mark(9, 3, 0)));
    assert!(!held.covers(&mark(10, 3, 0)));
    assert!(!held.covers(&mark(9, 4, 0)));
}
