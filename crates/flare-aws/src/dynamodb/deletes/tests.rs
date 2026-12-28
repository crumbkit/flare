//! An item that flare 0.1.0 wrote, before any delete existed, reads as a
//! share that no delete marked, on the DynamoDB stand-in.

use super::DynamoShareDeletes;
use crate::dynamodb::Table;
use crate::dynamodb::grants::DynamoGrantStore;
use crate::dynamodb::items::{Item, number, text};
use crate::dynamodb::seen::DynamoSeenStore;
use crate::dynamodb::shares::DynamoShareStore;
use flare_core::{
    DeleteStep, PersonId, Position, Role, SeenMark, SeenStore, ShareDeletes, ShareDeletesError,
    ShareId, ShareStore, ShareVersion, Timestamp,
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

/// The share whose id starts with the four bytes of `number`.
fn numbered(index: u32) -> ShareId {
    let mut bytes = [0x5a; 16];
    bytes[..4].copy_from_slice(&index.to_be_bytes());
    ShareId::from_random(bytes)
}

#[tokio::test(flavor = "multi_thread")]
async fn stopped_reads_every_page_of_marks_oldest_first_and_skips_an_unreadable_one() {
    let table = Table::fresh_on_stand_in().await;
    // The share with the highest id holds the oldest mark, so it sorts on
    // the last page of the query.
    let count: u32 = 1_050;
    for index in 0..count {
        let id = numbered(index);
        put_raw(
            &table,
            raw(&[
                ("pk", text("DELETING")),
                ("sk", text(&format!("F#{}", id.as_str()))),
                ("flare", text(id.as_str())),
                ("owner", text("owner@example.com")),
                ("deleting", number(u64::from(5_000 - index))),
            ]),
        )
        .await;
    }
    put_raw(
        &table,
        raw(&[
            ("pk", text("DELETING")),
            ("sk", text("F#zz")),
            ("flare", text("zz")),
            ("deleting", number(1)),
        ]),
    )
    .await;
    let deletes = DynamoShareDeletes::from_table(table.clone());
    let stopped = deletes.stopped(Timestamp::from_secs(10_000)).await.unwrap();
    assert_eq!(stopped.unreadable, 1);
    assert_eq!(stopped.marks.len(), flare_core::MAX_STOPPED);
    assert_eq!(stopped.marks[0].share(), &numbered(count - 1));
    assert_eq!(stopped.marks[0].started(), Timestamp::from_secs(3_951));
    let younger = deletes.stopped(Timestamp::from_secs(3_960)).await.unwrap();
    let shares: Vec<&ShareId> = younger.marks.iter().map(|mark| mark.share()).collect();
    let expected: Vec<ShareId> = (count - 9..count).rev().map(numbered).collect();
    assert_eq!(shares, expected.iter().collect::<Vec<_>>());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_marker_that_names_no_entry_stops_the_remains_step_and_stays() {
    let table = Table::fresh_on_stand_in().await;
    let id = ShareId::from_random([6; 16]);
    let other = ShareId::from_random([7; 16]);
    put_raw(
        &table,
        raw(&[
            ("pk", text(&format!("SHARE#{}", id.as_str()))),
            ("sk", text("META")),
            ("owner", text("owner@example.com")),
            ("kind", text("document")),
            ("title", text("Plans")),
            ("created", number(7)),
            ("latest", number(1)),
        ]),
    )
    .await;
    // A reader's activity marker with neither the flare nor the position
    // of the entry it belongs to.
    let marker = raw(&[
        ("pk", text("ACT#reader@example.com")),
        ("sk", text(&format!("R#{}#{}", id.as_str(), other.as_str()))),
    ]);
    put_raw(&table, marker.clone()).await;
    let deletes = DynamoShareDeletes::from_table(table.clone());
    let marked = deletes.mark(&id, Timestamp::from_secs(10)).await.unwrap();

    let removed = deletes.remove(&marked, DeleteStep::Remains).await;

    assert_eq!(removed, Err(ShareDeletesError::Unavailable));
    let key: Item = marker
        .into_iter()
        .filter(|(name, _)| name == "pk" || name == "sk")
        .collect();
    let kept = table
        .client()
        .get_item()
        .table_name(table.name())
        .set_key(Some(key))
        .consistent_read(true)
        .send()
        .await
        .unwrap();
    assert!(kept.item().is_some());
    assert_eq!(deletes.marked(&id).await, Ok(Some(marked)));
}
