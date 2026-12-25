//! Every read is consistent, so it sees every write that finished before
//! it started, and a failed read is unavailable and never empty.

use super::{Batch, Unavailable, batch_keys, get_many_with};
use crate::dynamodb::Table;
use crate::dynamodb::items::ItemKind;
use crate::dynamodb::keys::{ENTRY_PREFIX, Key};
use flare_core::{PersonId, ShareId};

fn owner() -> PersonId {
    PersonId::try_from("owner@x.com").unwrap()
}

#[test]
fn a_get_asks_for_a_consistent_read_of_its_key() {
    let table = Table::unreachable();
    let key = Key::share(&ShareId::from_random([1; 16]));
    let request = table.get_request(&key);
    assert_eq!(request.get_consistent_read(), &Some(true));
    assert_eq!(request.get_table_name().as_deref(), Some(table.name()));
    assert_eq!(request.get_key().as_ref().map(|key| key.len()), Some(2));
}

#[test]
fn a_query_asks_for_a_consistent_read_of_one_prefix_with_a_bound() {
    let table = Table::unreachable();
    let partition = crate::dynamodb::keys::owner_partition(&owner());
    let request = table.query_request(&partition, ENTRY_PREFIX, 501, None);
    assert_eq!(request.get_consistent_read(), &Some(true));
    assert_eq!(
        request.get_key_condition_expression().as_deref(),
        Some("pk = :pk AND begins_with(sk, :prefix)")
    );
    assert_eq!(request.get_limit(), &Some(501));
    assert_eq!(request.get_scan_index_forward(), &Some(true));
}

#[tokio::test]
async fn a_read_that_cannot_reach_the_table_is_unavailable_and_never_empty() {
    let table = Table::unreachable();
    let key = Key::share(&ShareId::from_random([1; 16]));
    assert!(table.get(&key, ItemKind::Share).await.is_err());
    let partition = crate::dynamodb::keys::owner_partition(&owner());
    let listed = table
        .query(&partition, ENTRY_PREFIX, 501, None, ItemKind::OwnerEntry)
        .await;
    assert!(listed.is_err());
}

/// `count` pair keys of different responses to one flare.
fn pair_keys(count: u8) -> Vec<Key> {
    (0..count)
        .map(|tag| {
            Key::pair(
                &ShareId::from_random([tag; 16]),
                &ShareId::from_random([255; 16]),
            )
        })
        .collect()
}

/// A policy whose waits are a millisecond, so a test does not sleep long.
fn quick() -> crate::dynamodb::retry::Policy {
    crate::dynamodb::retry::Policy {
        backoff: std::time::Duration::from_millis(1),
        ..crate::dynamodb::retry::Policy::STORE
    }
}

#[test]
fn a_batch_asks_for_a_consistent_read_of_its_keys() {
    let keys = pair_keys(3);
    let wanted = batch_keys(&keys).unwrap();
    assert_eq!(wanted.consistent_read(), Some(true));
    assert_eq!(wanted.keys().len(), 3);
    let table = Table::unreachable();
    let request = table.batch_request(wanted);
    let items = request.get_request_items().as_ref().unwrap();
    assert_eq!(items.len(), 1);
    assert!(items.contains_key(table.name()));
}

#[tokio::test]
async fn a_read_of_many_keys_asks_in_batches_of_at_most_100() {
    let keys = pair_keys(250);
    let sizes = std::sync::Mutex::new(Vec::new());
    let read = get_many_with(&quick(), &keys, ItemKind::Link, |wanted| {
        flare_core::lock::recovered(&sizes).push(wanted.keys().len());
        let consistent = wanted.consistent_read() == Some(true);
        async move {
            assert!(consistent);
            Ok(Batch {
                items: Vec::new(),
                left: None,
            })
        }
    })
    .await;
    assert_eq!(read, Ok(Vec::new()));
    assert_eq!(*flare_core::lock::recovered(&sizes), vec![100, 100, 50]);
}

#[tokio::test]
async fn a_batch_asks_again_for_its_unprocessed_keys_and_fails_after_five_rounds() {
    let keys = pair_keys(4);
    // The first two answers leave the last key unprocessed; the third reads it.
    let asked = std::sync::Mutex::new(Vec::new());
    let read = get_many_with(&quick(), &keys, ItemKind::Link, |wanted| {
        let mut asked = flare_core::lock::recovered(&asked);
        asked.push(wanted.keys().len());
        let round = asked.len();
        let left = (round < 3).then(|| batch_keys(&keys[3..]).unwrap());
        async move {
            Ok(Batch {
                items: Vec::new(),
                left,
            })
        }
    })
    .await;
    assert_eq!(read, Ok(Vec::new()));
    assert_eq!(*flare_core::lock::recovered(&asked), vec![4, 1, 1]);
    // A batch that always leaves keys unprocessed fails after five asks.
    let rounds = std::sync::atomic::AtomicUsize::new(0);
    let read = get_many_with(&quick(), &keys, ItemKind::Link, |_| {
        rounds.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let left = Some(batch_keys(&keys[3..]).unwrap());
        async move {
            Ok(Batch {
                items: Vec::new(),
                left,
            })
        }
    })
    .await;
    assert_eq!(read, Err(Unavailable));
    assert_eq!(rounds.load(std::sync::atomic::Ordering::SeqCst), 5);
}

#[test]
fn a_query_from_a_key_starts_after_that_keys_partition_and_sort_key() {
    let table = Table::unreachable();
    let grantee = owner();
    let key = Key::grantee_entry(
        grantee.as_principal(),
        flare_core::Timestamp::from_secs(47),
        &ShareId::from_random([1; 16]),
    );
    let partition = crate::dynamodb::keys::grantee_partition(grantee.as_principal());
    let request = table.query_request(&partition, ENTRY_PREFIX, 501, Some(&key));
    let start = request.get_exclusive_start_key().clone().unwrap();
    assert_eq!(start.len(), 2);
    assert_eq!(start["pk"].as_s().unwrap(), &key.pk);
    assert_eq!(start["sk"].as_s().unwrap(), &key.sk);
    let from_the_first = table.query_request(&partition, ENTRY_PREFIX, 501, None);
    assert_eq!(from_the_first.get_exclusive_start_key(), &None);
}
