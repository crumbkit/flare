//! Every write that adds an item under a share checks the share's item in
//! its own transaction, so writes that named no item in common before now
//! name that one. These tests send 20 such writes to one share at once on
//! the DynamoDB stand-in and expect each to succeed, both as the stand-in
//! answers and with a fault that answers a conflict as DynamoDB does, and
//! write one index of more entries than one transaction holds. They also
//! show that the usage counts leave out a share that a delete marked.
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

use deletes::{create, principal, service};
use flare_aws::{Fault, Stores};
use flare_core::contract::usage_counts::weeks;
use flare_core::{
    AccessRequest, AccessRequests, Asked, Budget, CommentBody, CommentId, CommentKey, CommentStore,
    GrantStore, Group, NewComment, NewEntry, NewLink, Person, PersonId, Position, Reader,
    ResponseStore, Role, SeenMark, SeenStore, ShareDeletes, ShareId, ShareVersion, Timestamp,
    UsageCounts,
};
use stand_in::{endpoints, fresh, fresh_config};
use tokio::task::JoinSet;

/// How many writers write at once.
const WRITERS: u8 = 20;

fn person(kind: &str, number: u8) -> PersonId {
    PersonId::try_from(format!("{kind}{number}@example.com").as_str()).unwrap()
}

fn owner() -> PersonId {
    PersonId::try_from("owner@example.com").unwrap()
}

/// Stores with the share `[tag; 16]` of [`owner`].
async fn with_share(tag: u8) -> (Stores, ShareId) {
    let stores = fresh().await;
    let id = ShareId::from_random([tag; 16]);
    create(&stores, &id, &owner()).await;
    (stores, id)
}

/// Two stores, each with the share `[tag; 16]`: one on the stand-in as it
/// is, and one whose table answers a transaction conflict to a write that
/// names an item another write in flight names, as DynamoDB does and
/// DynamoDB Local does not.
async fn each_with_share(tag: u8) -> [(Stores, ShareId); 2] {
    let id = ShareId::from_random([tag; 16]);
    let plain = fresh().await;
    let config = fresh_config().await;
    let conflicting =
        Stores::connect_at_with_fault(&config, &endpoints(), Fault::ConflictWhileHeld);
    for stores in [&plain, &conflicting] {
        create(stores, &id, &owner()).await;
    }
    [(plain, id.clone()), (conflicting, id)]
}

/// Runs `write` once for each writer number, all at once, and answers
/// each writer's result.
async fn at_once<T, F>(write: impl Fn(u8) -> F) -> Vec<T>
where
    T: Send + 'static,
    F: std::future::Future<Output = T> + Send + 'static,
{
    let mut writers = JoinSet::new();
    for number in 0..WRITERS {
        writers.spawn(write(number));
    }
    writers.join_all().await
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_readers_mark_one_share_at_once_and_every_marker_is_stored() {
    for (stores, id) in each_with_share(0x31).await {
        let answers = at_once(|number| {
            let (seen, id) = (stores.seen.clone(), id.clone());
            async move {
                let mark = SeenMark::new(
                    Position::new(1),
                    ShareVersion::first(),
                    Timestamp::from_secs(20),
                );
                seen.mark(&person("reader", number), &id, mark).await
            }
        })
        .await;
        assert!(answers.iter().all(Result::is_ok), "{answers:?}");
        for number in 0..WRITERS {
            let held = stores
                .seen
                .get_many(&person("reader", number), std::slice::from_ref(&id))
                .await
                .unwrap();
            assert!(held[0].is_some(), "reader {number}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_access_requests_on_one_share_at_once_are_each_stored() {
    for (stores, id) in each_with_share(0x32).await {
        let answers = at_once(|number| {
            let (access, id) = (stores.access.clone(), id.clone());
            async move {
                let ask = AccessRequest::new(
                    id,
                    owner(),
                    person("asker", number),
                    Timestamp::from_secs(1_000),
                );
                access.ask(ask).await
            }
        })
        .await;
        assert!(
            answers
                .iter()
                .all(|answer| matches!(answer, Ok(Asked::Sent(_)))),
            "{answers:?}"
        );
        let listed = stores
            .access
            .on_flare(&id, &owner(), Timestamp::from_secs(1_000))
            .await
            .unwrap();
        assert_eq!(listed.items.len(), usize::from(WRITERS));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_grants_on_one_share_at_once_are_each_stored() {
    for (stores, id) in each_with_share(0x33).await {
        let answers = at_once(|number| {
            let (service, id) = (service(&stores), id.clone());
            async move {
                let address = format!("reader{number}@example.com");
                let grantee = Person::try_from(address.as_str()).unwrap();
                let at = Timestamp::from_secs(20);
                service
                    .grant(&principal(&owner()), &id, &grantee, Role::Reader, at)
                    .await
            }
        })
        .await;
        assert!(answers.iter().all(Result::is_ok), "{answers:?}");
        assert_eq!(
            stores.grants.of_share(&id).await.unwrap().len(),
            usize::from(WRITERS)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_comments_on_one_share_at_once_are_each_stored() {
    for (stores, id) in each_with_share(0x34).await {
        let answers = at_once(|number| {
            let (comments, id) = (stores.comments.clone(), id.clone());
            async move {
                let new = NewComment::new(
                    CommentId::from_random([number; 16]),
                    id,
                    None,
                    person("reader", number),
                    CommentBody::try_from("A comment").unwrap(),
                    CommentKey::try_from("once").unwrap(),
                    Timestamp::from_secs(20),
                );
                comments.add(new).await
            }
        })
        .await;
        assert!(answers.iter().all(Result::is_ok), "{answers:?}");
        assert_eq!(
            stores.comments.of_flare(&id).await.unwrap().len(),
            usize::from(WRITERS)
        );
    }
}

/// The responding share numbered `number`.
fn responder(number: u8) -> ShareId {
    let mut id = [0x60; 16];
    id[15] = number;
    ShareId::from_random(id)
}

/// Every link also moves the one position counter of the table, so links
/// written at once already contend there, whatever share they name. This
/// test writes 20 links to one share one after another, and then indexes
/// their 20 entries at once: an entry checks the share's item, so the
/// index writes now name one item in common.
#[tokio::test(flavor = "multi_thread")]
async fn twenty_index_writes_of_links_to_one_share_at_once_are_each_stored() {
    for (stores, id) in each_with_share(0x35).await {
        let mut links = Vec::new();
        for number in 0..WRITERS {
            create(&stores, &responder(number), &person("author", number)).await;
            let new = NewLink::new(
                responder(number),
                id.clone(),
                ShareVersion::first(),
                Timestamp::from_secs(20),
            );
            links.push(stores.responses.link(new).await.unwrap());
        }
        let answers = at_once(|number| {
            let responses = stores.responses.clone();
            let link = links[usize::from(number)].clone();
            async move {
                let entry = NewEntry::new(Reader::Person(person("reader", number)), link);
                responses.index(vec![entry]).await
            }
        })
        .await;
        assert!(answers.iter().all(Result::is_ok), "{answers:?}");
        for number in 0..WRITERS {
            let reader = Reader::Person(person("reader", number));
            let listed = stores
                .responses
                .latest_visible(&reader, &id, 10)
                .await
                .unwrap();
            assert_eq!(listed.len(), 1, "reader {number}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_index_of_sixty_entries_writes_each_in_transactions_one_after_another() {
    let (stores, id) = with_share(0x36).await;
    let reader = Reader::Person(person("reader", 1));
    let mut entries = Vec::new();
    for number in 0..60 {
        create(&stores, &responder(number), &person("author", number)).await;
        let new = NewLink::new(
            responder(number),
            id.clone(),
            ShareVersion::first(),
            Timestamp::from_secs(20),
        );
        let link = stores.responses.link(new).await.unwrap();
        entries.push(NewEntry::new(reader.clone(), link));
    }
    stores.responses.index(entries).await.unwrap();
    let listed = stores
        .responses
        .latest_visible(&reader, &id, 100)
        .await
        .unwrap();
    assert_eq!(listed.len(), 60);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_usage_counts_leave_out_a_marked_share_with_its_versions_and_grants() {
    let stores = fresh().await;
    let shares = [
        ShareId::from_random([0x41; 16]),
        ShareId::from_random([0x42; 16]),
    ];
    for id in &shares {
        create(&stores, id, &owner()).await;
        service(&stores)
            .grant_group(
                &principal(&owner()),
                id,
                &Group::Everyone,
                Timestamp::from_secs(20),
            )
            .await
            .unwrap();
    }
    let budget = || {
        Budget::new(
            crumbkit_clock::now() + std::time::Duration::from_secs(60),
            1_000,
        )
    };
    let before = stores.usage.count(&weeks(), &budget()).await.unwrap();
    stores
        .deletes
        .mark(&shares[0], Timestamp::from_secs(30))
        .await
        .unwrap();
    let after = stores.usage.count(&weeks(), &budget()).await.unwrap();
    assert_eq!((before.documents, after.documents), (2, 1));
    assert_eq!((before.versions, after.versions), (2, 1));
    assert_eq!((before.everyone, after.everyone), (2, 1));
}
