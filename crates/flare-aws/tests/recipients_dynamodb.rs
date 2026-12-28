//! Runs flare-core's recipient store suite against `DynamoRecipientStore`
//! on the DynamoDB stand-in, with people named by address and by username,
//! as flare's AGENTS.md asks of each new store, and checks that a second
//! store on the same table reads what the first wrote.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

use flare_aws::Stores;
use flare_core::contract::People;
use flare_core::contract::recipient_store::{self, RecipientFixture};
use flare_core::{Person, PersonId, RecipientStore, Timestamp};
use stand_in::{endpoints, fresh, fresh_config};

macro_rules! people_suite {
    ($($name:ident),* $(,)?) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            for people in People::ALL {
                let fixture = RecipientFixture::of(people).unwrap();
                let stores = fresh().await;
                recipient_store::$name(&stores.recipients, &fixture).await.unwrap();
            }
        }
    )*};
}

people_suite!(
    a_record_reads_back,
    a_repeat_adds_a_share,
    a_list_is_most_recent_first,
    a_full_list_drops_the_least_recent,
    a_forget_removes_one_person,
    recipient_lists_are_kept_apart,
);

#[tokio::test(flavor = "multi_thread")]
async fn a_second_store_on_the_same_table_reads_the_list_the_first_wrote() {
    let config = fresh_config().await;
    let first = Stores::connect_at(&config, &endpoints());
    let second = Stores::connect_at(&config, &endpoints());
    let granter = PersonId::try_from("ana@example.org").unwrap();
    let ben = Person::try_from("ben@example.org").unwrap();
    first
        .recipients
        .record(&granter, &ben, Timestamp::from_secs(100))
        .await
        .unwrap();
    let list = second.recipients.list(&granter).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].person, ben);
    assert_eq!(list[0].shares, 1);
}
