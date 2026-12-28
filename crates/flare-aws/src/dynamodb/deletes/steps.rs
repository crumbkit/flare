//! The steps of a delete before its last one. Each reads a page of its
//! kind of item, deletes the items that those items name, then the items
//! themselves, and reads again until none is left, so a step that stops
//! finds the rest when it runs again.

use super::batch::{delete_keys, key_of, page, scan_naming};
use super::shapes::names_share;
use crate::dynamodb::Table;
use crate::dynamodb::access::{flare_partition as asks_partition, owner_key, request_of};
use crate::dynamodb::items::{
    Item, ItemKind, Malformed, attr, grant_from, read_number, read_text, share_from,
};
use crate::dynamodb::keys::{
    GRANT_PREFIX, INDEX_MARKER_PREFIX, Key, LINK_PREFIX, PAIR_PREFIX, comment_partition,
    flare_partition, index_entry_sort_key, response_partition, share_partition,
};
use crate::dynamodb::settle::malformed;
use flare_core::{CommentId, Position, ShareDeletesError, ShareId};
use std::collections::HashSet;

/// A malformed item stops the step, which a rerun meets again.
fn unreadable(error: Malformed) -> ShareDeletesError {
    malformed(error);
    ShareDeletesError::Unavailable
}

/// Removes the items of `partition` under `prefix`, a page at a time,
/// with the items that `named` finds from each, which go first.
async fn drain(
    table: &Table,
    (partition, prefix): (&str, &str),
    kind: ItemKind,
    named: impl Fn(&Item) -> Result<Option<Key>, Malformed>,
) -> Result<u64, ShareDeletesError> {
    let mut removed: u64 = 0;
    loop {
        let items = page(table, partition, prefix, kind).await?;
        if items.is_empty() {
            return Ok(removed);
        }
        let mut first = Vec::new();
        let mut keys = Vec::with_capacity(items.len());
        for item in &items {
            first.extend(named(item).map_err(unreadable)?);
            keys.push(key_of(item)?);
        }
        removed = removed.saturating_add(delete_keys(table, &first).await?);
        removed = removed.saturating_add(delete_keys(table, &keys).await?);
    }
}

/// The grants with each grantee's entry, and the grant count.
pub(super) async fn grants(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let partition = share_partition(share);
    let entries = drain(table, (&partition, GRANT_PREFIX), ItemKind::Grant, |item| {
        let held = grant_from(item, share)?;
        let grant = held.grant;
        Ok(Some(Key::grantee_entry(
            &grant.reader(),
            grant.created(),
            share,
        )))
    })
    .await?;
    let count = drain(table, (&partition, "N#"), ItemKind::Grant, |_| Ok(None)).await?;
    Ok(entries.saturating_add(count))
}

/// The versions.
pub(super) async fn versions(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let partition = share_partition(share);
    drain(table, (&partition, "V#"), ItemKind::Version, |_| Ok(None)).await
}

/// The comments with each one's pointer, then the events, key slots and
/// counts.
pub(super) async fn comments(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let partition = comment_partition(share);
    let kind = ItemKind::Comment;
    let mut removed = drain(table, (&partition, "C#"), kind, |item| {
        let id = CommentId::try_from(read_text(item, attr::COMMENT, kind)?)
            .map_err(|_| Malformed(kind))?;
        Ok(Some(Key::comment_pointer(&id)))
    })
    .await?;
    for prefix in ["E#", "K#", "N"] {
        let left = drain(table, (&partition, prefix), kind, |_| Ok(None)).await?;
        removed = removed.saturating_add(left);
    }
    Ok(removed)
}

/// The links to the share with each responding share's pair, and the
/// share's own links to other flares with each flare's link.
pub(super) async fn responses(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let kind = ItemKind::Link;
    let to = flare_partition(share);
    let pairs = drain(table, (&to, LINK_PREFIX), kind, |item| {
        let response = ShareId::try_from(read_text(item, attr::RESPONSE, kind)?)
            .map_err(|_| Malformed(kind))?;
        Ok(Some(Key::pair(&response, share)))
    })
    .await?;
    let from = response_partition(share);
    let links = drain(table, (&from, PAIR_PREFIX), kind, |item| {
        let flare =
            ShareId::try_from(read_text(item, attr::FLARE, kind)?).map_err(|_| Malformed(kind))?;
        let position = Position::new(read_number(item, attr::POSITION, kind)?);
        Ok(Some(Key::link(&flare, position)))
    })
    .await?;
    Ok(pairs.saturating_add(links))
}

/// The access requests, with each one's entry in the owner's list.
pub(super) async fn requests(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let partition = asks_partition(share);
    drain(table, (&partition, "R#"), ItemKind::AccessRequest, |item| {
        Ok(Some(owner_key(&request_of(item)?)))
    })
    .await
}

/// The share's entry in its owner's list, which the mark deletes already,
/// so this finds it only after a mark written by another program.
pub(super) async fn owner_entry(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let item = table
        .get(&Key::share(share), ItemKind::Share)
        .await
        .map_err(|_| ShareDeletesError::Unavailable)?;
    let Some(item) = item else { return Ok(0) };
    let held = share_from(&item, share).map_err(unreadable)?;
    let entry = Key::owner_entry(held.owner(), held.created(), share);
    let found = table
        .get(&entry, ItemKind::OwnerEntry)
        .await
        .map_err(|_| ShareDeletesError::Unavailable)?;
    if found.is_none() {
        return Ok(0);
    }
    delete_keys(table, &[entry]).await
}

/// Every other item whose key names the share where a share id goes, such
/// as readers' activity entries and markers and their seen markers, except
/// the share's item and its mark, which the last step removes. An
/// activity marker names the entry it belongs to by the entry's flare and
/// position, and that entry goes first.
pub(super) async fn remains(table: &Table, share: &ShareId) -> Result<u64, ShareDeletesError> {
    let kept = [Key::share(share), Key::delete_mark(share)];
    let mut first = Vec::new();
    let mut keys = Vec::new();
    for item in scan_naming(table, share).await? {
        let key = key_of(&item)?;
        if kept.contains(&key) || !names_share(&key, share) {
            continue;
        }
        if key.pk.starts_with("ACT#") && key.sk.starts_with(INDEX_MARKER_PREFIX) {
            // A marker that names no entry fails the step, which leaves
            // the marker and the share's mark for a rerun to find.
            let kind = ItemKind::IndexMarker;
            let flare = read_text(&item, attr::FLARE, kind).map_err(unreadable)?;
            let flare = ShareId::try_from(flare).map_err(|_| unreadable(Malformed(kind)))?;
            let position = read_number(&item, attr::POSITION, kind).map_err(unreadable)?;
            let sk = index_entry_sort_key(&flare, Position::new(position));
            first.push(Key {
                pk: key.pk.clone(),
                sk,
            });
        }
        keys.push(key);
    }
    let firsts: HashSet<(&str, &str)> = first
        .iter()
        .map(|key| (key.pk.as_str(), key.sk.as_str()))
        .collect();
    keys.retain(|key| !firsts.contains(&(key.pk.as_str(), key.sk.as_str())));
    let entries = delete_keys(table, &first).await?;
    let named = delete_keys(table, &keys).await?;
    Ok(entries.saturating_add(named))
}
