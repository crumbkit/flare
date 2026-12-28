//! An item that flare 0.1.0 wrote, before any delete existed, reads as a
//! share that no delete marked, on the DynamoDB stand-in.

use super::DynamoShareDeletes;
use crate::dynamodb::Table;
use crate::dynamodb::grants::DynamoGrantStore;
use crate::dynamodb::items::{Item, number, text};
use crate::dynamodb::seen::DynamoSeenStore;
use crate::dynamodb::shares::DynamoShareStore;
use flare_core::{
    PersonId, Position, Role, SeenMark, SeenStore, ShareDeletes, ShareId, ShareStore, ShareVersion,
    Timestamp,
};

/// Puts `item` as it is, as an older flare wrote it.
async fn put_raw(table: &Table, item: Item) {
    table
        .client()
        .put_item()
        .table_name(table.name())
        .set_item(Some(item))
        .send()
        .await
        .unwrap();
}

fn raw(pairs: &[(&str, aws_sdk_dynamodb::types::AttributeValue)]) -> Item {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_item_that_flare_0_1_0_wrote_reads_as_not_deleting_and_takes_writes() {
    let table = Table::fresh_on_stand_in().await;
    let id = ShareId::from_random([4; 16]);
    let owner = "owner@example.com";
    // The items of a share as flare 0.1.0 creates them: the share, its
    // first version, the owner's entry and the owner's count.
    let share_pk = format!("SHARE#{}", id.as_str());
    let entry_sk = format!("E#{:020}#{}", u64::MAX - 7, id.as_str());
    let items = [
        raw(&[
            ("pk", text(&share_pk)),
            ("sk", text("META")),
            ("owner", text(owner)),
            ("kind", text("document")),
            ("title", text("Plans")),
            ("created", number(7)),
            ("latest", number(1)),
        ]),
        raw(&[
            ("pk", text(&share_pk)),
            ("sk", text("V#0000000001")),
            ("kind", text("document")),
            ("published_by", text(owner)),
            ("created", number(7)),
            ("text", text("# One\n")),
        ]),
        raw(&[
            ("pk", text(&format!("OWN#{owner}"))),
            ("sk", text(&entry_sk)),
            ("kind", text("document")),
            ("title", text("Plans")),
            ("created", number(7)),
            ("latest", number(1)),
        ]),
        raw(&[
            ("pk", text(&format!("OWN#{owner}"))),
            ("sk", text("N#shares")),
            ("n", number(1)),
        ]),
    ];
    for item in items {
        put_raw(&table, item).await;
    }

    let shares = DynamoShareStore::from_table(table.clone());
    let deletes = DynamoShareDeletes::from_table(table.clone());
    let owner = PersonId::try_from(owner).unwrap();
    assert_eq!(deletes.marked(&id).await, Ok(None));
    assert_eq!(shares.get(&id).await.unwrap().owner(), &owner);
    assert!(shares.version(&id, ShareVersion::first()).await.is_ok());
    assert_eq!(shares.owned_by(&owner).await.unwrap().items().len(), 1);

    let reader = PersonId::try_from("reader@example.com").unwrap();
    let email = flare_core::Email::try_from("owner@example.com").unwrap();
    let principal = flare_core::Principal::with_email(email.principal_id(), email);
    let service =
        flare_core::Shares::new(shares.clone(), DynamoGrantStore::from_table(table.clone()));
    let grantee = flare_core::Person::try_from("reader@example.com").unwrap();
    service
        .grant(
            &principal,
            &id,
            &grantee,
            Role::Reader,
            Timestamp::from_secs(8),
        )
        .await
        .unwrap();
    let mark = SeenMark::new(
        Position::new(1),
        ShareVersion::first(),
        Timestamp::from_secs(9),
    );
    DynamoSeenStore::from_table(table.clone())
        .mark(&reader, &id, mark)
        .await
        .unwrap();

    let marked = deletes.mark(&id, Timestamp::from_secs(10)).await.unwrap();
    assert_eq!(marked.owner(), &owner);
    assert_eq!(deletes.marked(&id).await, Ok(Some(marked)));
    assert!(shares.owned_by(&owner).await.unwrap().items().is_empty());
}
