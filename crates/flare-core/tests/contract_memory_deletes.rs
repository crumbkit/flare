//! Runs the delete suite against `MemoryShareDeletes` over the memory
//! stores, with people named by address and by username, so the suite is
//! known to pass on a correct implementation.
#![cfg(test)]

use flare_core::contract::share_delete::{self, DeleteFixture, DeleteStores};
use flare_core::contract::{People, block_on};
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryFileStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemoryShareDeletes, MemoryShareStore,
};

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            for people in People::ALL {
                let fixture = DeleteFixture::of(people).unwrap();
                let shares = MemoryShareStore::new();
                let grants = MemoryGrantStore::new();
                let comments = MemoryCommentStore::new();
                let requests = MemoryAccessRequests::new();
                let responses = MemoryResponseStore::new();
                let seen = MemorySeenStore::new();
                let files = MemoryFileStore::new();
                let deletes = MemoryShareDeletes::new(
                    &shares, &grants, &comments, &requests, &responses, &seen,
                );
                let stores = DeleteStores::new(
                    &shares, &grants, &comments, &requests, &responses, &seen, &files, &deletes,
                );
                block_on(share_delete::$name(&stores, &fixture)).unwrap();
            }
        }
    )*};
}

suite!(
    a_share_carries_no_mark_until_a_delete,
    a_marked_share_is_gone_from_every_read,
    a_deleted_share_leaves_no_item_that_names_it,
    a_delete_leaves_every_other_share_unchanged,
    a_delete_stopped_after_each_step_leaves_the_share_unreadable_and_a_rerun_finishes_it,
    a_write_after_the_mark_is_refused,
    a_write_after_the_delete_is_refused,
    the_same_writes_before_the_mark_succeed,
    a_step_without_the_stored_mark_removes_nothing,
    stopped_deletes_are_found_by_age,
);
