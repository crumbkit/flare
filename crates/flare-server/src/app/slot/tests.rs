use super::Slot;
use tokio::sync::Semaphore;

#[test]
fn a_taken_slot_leaves_one_fewer_free_and_comes_back_when_dropped() {
    let slots = Semaphore::new(2);
    let slot = Slot::take(&slots).unwrap();
    assert_eq!(slots.available_permits(), 1);
    drop(slot);
    assert_eq!(slots.available_permits(), 2);
}

#[test]
fn a_released_slot_comes_back_once_however_often_it_is_released_and_dropped() {
    let slots = Semaphore::new(2);
    let slot = Slot::take(&slots).unwrap();
    slot.release();
    assert_eq!(slots.available_permits(), 2);
    slot.release();
    drop(slot);
    assert_eq!(slots.available_permits(), 2);
}

#[test]
fn no_slot_is_taken_when_every_slot_is_in_work_and_one_is_after_a_release() {
    let slots = Semaphore::new(1);
    let first = Slot::take(&slots).unwrap();
    assert!(Slot::take(&slots).is_none());
    first.release();
    assert!(Slot::take(&slots).is_some());
}

#[test]
fn a_released_slot_is_taken_again_when_one_is_free_and_not_when_every_slot_is_in_work() {
    let slots = Semaphore::new(1);
    let slot = Slot::take(&slots).unwrap();
    assert!(slot.retake(), "a held slot is kept");
    assert_eq!(slots.available_permits(), 0);
    slot.release();
    let other = Slot::take(&slots).unwrap();
    assert!(!slot.retake(), "every slot is in work");
    drop(other);
    assert!(slot.retake());
    assert_eq!(slots.available_permits(), 0);
    drop(slot);
    assert_eq!(slots.available_permits(), 1);
}
