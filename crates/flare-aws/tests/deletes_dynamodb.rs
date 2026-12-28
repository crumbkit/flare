//! Runs every function of flare-core's delete suite against
//! `DynamoShareDeletes` over the stores of a new table and bucket on the
//! DynamoDB and S3 stand-ins, and checks what only the table and the bucket
//! show: after a delete no item and no file names the share, a share whose
//! id shares a long prefix with it keeps every item and file, a share with
//! more items than a query page and a write batch hold goes whole, and a
//! write that meets a delete leaves nothing behind.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

#[path = "support/deletes.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the support is test support: it panics on a broken fixture"
)]
pub mod deletes;

use deletes::{
    Seeded, all_keys, create, files_naming, items_naming, keys_naming, principal, seed, service,
};
use flare_aws::{HostedConfig, Stores};
use flare_core::contract::People;
use flare_core::contract::share_delete::{self, DeleteFixture, DeleteStores};
use flare_core::{
    CommentBody, CommentId, CommentKey, CommentStore, NewComment, Person, PersonId, Position, Role,
    SeenMark, SeenStore, ShareDeletes, ShareId, ShareVersion, Timestamp, finish_delete,
};
use stand_in::{endpoints, fresh, fresh_config};

/// Runs `$body` with `$stores` as the delete suite's stores over `$from`.
macro_rules! with_delete_stores {
    ($from:expr, |$stores:ident| $body:expr) => {{
        let from = &$from;
        let $stores = DeleteStores::new(
            &from.shares,
            &from.grants,
            &from.comments,
            &from.access,
            &from.responses,
            &from.seen,
            &from.files,
            &from.deletes,
        );
        $body
    }};
}

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            for people in People::ALL {
                let fixture = DeleteFixture::of(people).unwrap();
                let stores = fresh().await;
                with_delete_stores!(stores, |subject| {
                    share_delete::$name(&subject, &fixture).await.unwrap();
                });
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

/// Stores on a new table and bucket, with the config that names them.
async fn stores() -> (HostedConfig, Stores) {
    let config = fresh_config().await;
    let stores = Stores::connect_at(&config, &endpoints());
    (config, stores)
}

/// Marks `share` and runs every step of its delete.
async fn delete(stores: &Stores, share: &ShareId) {
    let mark = stores
        .deletes
        .mark(share, Timestamp::from_secs(500))
        .await
        .unwrap();
    finish_delete(&stores.deletes, &stores.files, &mark)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_delete_leaves_no_item_in_the_table_and_no_file_in_the_bucket_that_names_the_share()
 {
    let (config, stores) = stores().await;
    let fixture = DeleteFixture::of(People::Emails).unwrap();
    with_delete_stores!(stores, |subject| {
        share_delete::a_deleted_share_leaves_no_item_that_names_it(&subject, &fixture)
            .await
            .unwrap();
    });
    // The suite's share numbered 1.
    let mut id = [1; 16];
    id[0] = 1;
    let share = ShareId::from_random(id);
    assert_eq!(keys_naming(&config, &share).await, Vec::<String>::new());
    assert_eq!(files_naming(&config, &share).await, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_that_meet_a_running_or_finished_delete_leave_nothing_in_the_table() {
    let fixture = DeleteFixture::of(People::Emails).unwrap();
    // The suite marks share 0x81 and writes to it. Both clauses write
    // comments with the same ids, so each runs on its own table.
    let (config, marking) = stores().await;
    with_delete_stores!(marking, |subject| {
        share_delete::a_write_after_the_mark_is_refused(&subject, &fixture)
            .await
            .unwrap();
    });
    let marked = ShareId::from_random([0x81; 16]);
    let mark = marking.deletes.marked(&marked).await.unwrap().unwrap();
    finish_delete(&marking.deletes, &marking.files, &mark)
        .await
        .unwrap();
    assert_eq!(keys_naming(&config, &marked).await, Vec::<String>::new());
    // The suite deletes share 0xa1 and then writes to it.
    let (config, deleting) = stores().await;
    with_delete_stores!(deleting, |subject| {
        share_delete::a_write_after_the_delete_is_refused(&subject, &fixture)
            .await
            .unwrap();
    });
    let deleted = ShareId::from_random([0xa1; 16]);
    assert_eq!(keys_naming(&config, &deleted).await, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_leaves_a_share_whose_id_begins_with_the_same_30_characters_as_it_was() {
    let (config, stores) = stores().await;
    let deleted = Seeded::new([7; 16], 3);
    let mut kept_id = [7; 16];
    kept_id[15] = 8;
    let kept = Seeded::new(kept_id, 3);
    let target = ShareId::from_random([9; 16]);
    seed(&stores, &deleted, &target).await;
    seed(&stores, &kept, &target).await;
    assert!(deleted.share.as_str()[..30] == kept.share.as_str()[..30]);
    let items = items_naming(&config, &kept.share).await;
    let files = files_naming(&config, &kept.share).await;
    assert!(items.len() > 15, "{items:?}");
    assert_eq!(files.len(), 3);
    assert!(!keys_naming(&config, &deleted.share).await.is_empty());

    delete(&stores, &deleted.share).await;

    assert_eq!(
        keys_naming(&config, &deleted.share).await,
        Vec::<String>::new()
    );
    assert_eq!(
        files_naming(&config, &deleted.share).await,
        Vec::<String>::new()
    );
    assert_eq!(items_naming(&config, &kept.share).await, items);
    assert_eq!(files_naming(&config, &kept.share).await, files);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_with_more_items_than_a_query_page_and_a_write_batch_is_deleted_whole() {
    let (config, stores) = stores().await;
    let big = Seeded::new([0x2b; 16], 2);
    let target = ShareId::from_random([0x2c; 16]);
    seed(&stores, &big, &target).await;
    let owner = principal(&big.owner);
    let service = service(&stores);
    // 40 grants hold 80 items, and 120 comments by 120 authors hold 120
    // comment items, so the delete reads them in two pages of at most 100.
    // The first page and its 100 pointers are 200 deletes, two
    // transactions of 100. The scan for remaining items finds 101 readers'
    // seen markers, so one call deletes them in two transactions.
    for number in 0..120_u8 {
        let address = format!("person{number}@example.com");
        let person = PersonId::try_from(address.as_str()).unwrap();
        if number < 40 {
            let grantee = Person::try_from(address.as_str()).unwrap();
            service
                .grant(
                    &owner,
                    &big.share,
                    &grantee,
                    Role::Reader,
                    Timestamp::from_secs(40),
                )
                .await
                .unwrap();
        }
        let comment = NewComment::new(
            CommentId::from_random([number.wrapping_add(100); 16]),
            big.share.clone(),
            None,
            person.clone(),
            CommentBody::try_from("A comment").unwrap(),
            CommentKey::try_from("many").unwrap(),
            Timestamp::from_secs(50),
        );
        stores.comments.add(comment).await.unwrap();
        if number < 101 {
            let mark = SeenMark::new(
                Position::new(1),
                ShareVersion::first(),
                Timestamp::from_secs(60),
            );
            stores.seen.mark(&person, &big.share, mark).await.unwrap();
        }
    }
    let named = keys_naming(&config, &big.share).await;
    let seen = named.iter().filter(|key| key.starts_with("SEEN#")).count();
    assert!(seen > 100, "{named:?}");
    assert!(named.len() > 400);

    delete(&stores, &big.share).await;

    assert_eq!(keys_naming(&config, &big.share).await, Vec::<String>::new());
    assert_eq!(
        files_naming(&config, &big.share).await,
        Vec::<String>::new()
    );
    assert!(!items_naming(&config, &target).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_keeps_every_item_whose_key_holds_the_share_id_inside_a_persons_text() {
    let (config, stores) = stores().await;
    let deleted = Seeded::new([0x3d; 16], 1);
    let target = ShareId::from_random([0x3e; 16]);
    seed(&stores, &deleted, &target).await;
    // A person whose address holds the deleted share's id owns a share,
    // holds a grant on the target, and comments there with the id as the
    // comment's key.
    let id = deleted.share.as_str();
    let address = format!("x{id}@example.com");
    let person = PersonId::try_from(address.as_str()).unwrap();
    create(&stores, &ShareId::from_random([0x3f; 16]), &person).await;
    let target_owner = PersonId::try_from("target@example.com").unwrap();
    service(&stores)
        .grant(
            &principal(&target_owner),
            &target,
            &Person::try_from(address.as_str()).unwrap(),
            Role::Reader,
            Timestamp::from_secs(40),
        )
        .await
        .unwrap();
    let comment = NewComment::new(
        CommentId::from_random([0x3c; 16]),
        target.clone(),
        None,
        person,
        CommentBody::try_from("A comment").unwrap(),
        CommentKey::try_from(id).unwrap(),
        Timestamp::from_secs(50),
    );
    stores.comments.add(comment).await.unwrap();
    let theirs = |keys: Vec<String>| -> Vec<String> {
        let mut theirs: Vec<String> = keys
            .into_iter()
            .filter(|key| {
                key.contains(&address)
                    || (key.starts_with("CMTF#") && key.ends_with(&format!("#{id}")))
            })
            .collect();
        theirs.sort();
        theirs
    };
    let before = theirs(all_keys(&config).await);
    assert!(before.len() >= 5, "{before:?}");

    delete(&stores, &deleted.share).await;

    assert_eq!(theirs(all_keys(&config).await), before);
}
