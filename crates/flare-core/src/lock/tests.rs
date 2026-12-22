use super::{Poisoned, held, recovered};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

/// A mutex that a panic poisoned while it held the value 1.
fn poisoned() -> Mutex<u32> {
    let mutex = Mutex::new(0);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = recovered(&mutex);
        *guard = 1;
        panic!("the holder panics");
    }));
    assert!(result.is_err());
    mutex
}

#[test]
fn a_held_lock_of_a_poisoned_mutex_is_refused_as_poisoned() {
    let mutex = poisoned();
    assert_eq!(held(&mutex).err(), Some(Poisoned));
}

#[test]
fn a_recovered_lock_of_a_poisoned_mutex_gives_the_last_value_written() {
    let mutex = poisoned();
    assert_eq!(*recovered(&mutex), 1);
}

#[test]
fn a_held_lock_of_a_sound_mutex_gives_its_value() {
    let mutex = Mutex::new(7);
    assert_eq!(held(&mutex).map(|guard| *guard), Ok(7));
}
