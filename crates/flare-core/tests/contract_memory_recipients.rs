//! Runs the recipient store suite against the in-memory store, with people
//! named by address and by username, so the suite is known to pass on a
//! correct implementation.
#![cfg(test)]

use flare_core::contract::People;
use flare_core::contract::block_on;
use flare_core::contract::recipient_store::{self, RecipientFixture};
use flare_core::memory::MemoryRecipientStore;

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            for people in People::ALL {
                let fixture = RecipientFixture::of(people).unwrap();
                block_on(recipient_store::$name(&MemoryRecipientStore::new(), &fixture)).unwrap();
            }
        }
    )*};
}

suite!(
    a_record_reads_back,
    a_repeat_adds_a_share,
    a_list_is_most_recent_first,
    a_full_list_drops_the_least_recent,
    a_forget_removes_one_person,
    recipient_lists_are_kept_apart,
);
