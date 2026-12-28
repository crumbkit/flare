//! Runs every function of flare-core's usage suite against
//! `DynamoUsageCounts` over the stores of a new table on the DynamoDB
//! stand-in, as flare's AGENTS.md asks of each new store. On DynamoDB the
//! large store's shares take more than one 1 MB scan page.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

use flare_core::contract::usage_counts::{self, UsageFixture, UsageStores};
use stand_in::fresh;

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            let fixture = UsageFixture::standard().unwrap();
            let stores = fresh().await;
            let subject = UsageStores::new(
                &stores.shares,
                &stores.grants,
                &stores.comments,
                &stores.responses,
                &stores.teams,
                &stores.usage,
            );
            usage_counts::$name(&subject, &fixture).await.unwrap();
        }
    )*};
}

suite!(
    each_count_matches_the_seeded_stores,
    empty_stores_count_zero,
    a_count_past_its_budget_fails,
    a_count_reads_every_share_of_a_large_store,
);
