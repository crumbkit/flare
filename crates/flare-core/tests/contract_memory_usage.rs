//! Runs the usage suite against `MemoryUsage` over the memory stores, so
//! the suite is known to pass on a correct implementation.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::contract::usage_counts::{self, UsageFixture, UsageStores};
use flare_core::memory::{
    MemoryCommentStore, MemoryGrantStore, MemoryResponseStore, MemoryShareStore, MemoryTeamStore,
    MemoryUsage,
};

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let fixture = UsageFixture::standard().unwrap();
            let shares = MemoryShareStore::new();
            let grants = MemoryGrantStore::new();
            let comments = MemoryCommentStore::new();
            let responses = MemoryResponseStore::new();
            let teams = MemoryTeamStore::new();
            let usage = MemoryUsage::new(&shares, &grants, &comments, &responses, &teams);
            let stores = UsageStores::new(&shares, &grants, &comments, &responses, &teams, &usage);
            block_on(usage_counts::$name(&stores, &fixture)).unwrap();
        }
    )*};
}

suite!(
    each_count_matches_the_seeded_stores,
    empty_stores_count_zero,
    a_count_past_its_budget_fails,
    a_count_reads_every_share_of_a_large_store,
);
