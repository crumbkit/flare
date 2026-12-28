//! The deletes of many items and the scan of the table for every item whose
//! key names a share, which a delete's steps use.

use crate::dynamodb::cancel::Classified;
use crate::dynamodb::items::{Item, ItemKind, attr, text};
use crate::dynamodb::keys::Key;
use crate::dynamodb::retry::{Token, back_off, bounded};
use crate::dynamodb::transact::{self, ItemRole, Transaction};
use crate::dynamodb::{Table, error_code};
use aws_sdk_dynamodb::types::TransactWriteItem;
use flare_core::{ShareDeletesError, ShareId};
use std::collections::HashSet;

/// The most items one `TransactWriteItems` deletes, which is DynamoDB's
/// own limit. The deletes carry no condition, so a transaction fails only
/// when the table is busy or does not answer.
const KEYS_PER_WRITE: usize = 100;

/// How many times one transaction of deletes is sent, with the same token,
/// before the step fails as unavailable.
const SENDS: u32 = 5;

/// The most items a step reads from one partition before it deletes them
/// and reads again.
pub(super) const PAGE: usize = 100;

/// The key of a stored item.
pub(super) fn key_of(item: &Item) -> Result<Key, ShareDeletesError> {
    let part = |name| match item.get(name) {
        Some(aws_sdk_dynamodb::types::AttributeValue::S(value)) => Ok(value.clone()),
        _ => Err(ShareDeletesError::Unavailable),
    };
    Ok(Key {
        pk: part(attr::PK)?,
        sk: part(attr::SK)?,
    })
}

/// The first [`PAGE`] items of `partition` whose sort keys start with
/// `prefix`.
pub(super) async fn page(
    table: &Table,
    partition: &str,
    prefix: &str,
    kind: ItemKind,
) -> Result<Vec<Item>, ShareDeletesError> {
    table
        .query(partition, prefix, PAGE, None, kind)
        .await
        .map_err(|_| ShareDeletesError::Unavailable)
}

/// Deletes the items at `keys`, each once, and answers how many keys it
/// deleted. A key that holds no item counts too, because DynamoDB does
/// not say which deletes found an item.
pub(super) async fn delete_keys(table: &Table, keys: &[Key]) -> Result<u64, ShareDeletesError> {
    let mut seen = HashSet::with_capacity(keys.len());
    let distinct: Vec<&Key> = keys
        .iter()
        .filter(|key| seen.insert((key.pk.as_str(), key.sk.as_str())))
        .collect();
    for chunk in distinct.chunks(KEYS_PER_WRITE) {
        let mut transaction = Transaction::default();
        for key in chunk {
            let delete =
                transact::delete(table.name(), key).ok_or(ShareDeletesError::Unavailable)?;
            let item = TransactWriteItem::builder().delete(delete).build();
            transaction.push(ItemRole::RemovedItem, item);
        }
        let token = Token::fresh().ok_or(ShareDeletesError::Unavailable)?;
        let mut sent: u32 = 0;
        loop {
            sent = sent.saturating_add(1);
            match table.transact(&transaction, &token, "delete").await {
                Ok(()) => break,
                Err(Classified::Busy(_) | Classified::Unknown(_)) if sent < SENDS => {
                    back_off(table.policy(), sent).await;
                }
                Err(_) => return Err(ShareDeletesError::Unavailable),
            }
        }
    }
    Ok(u64::try_from(distinct.len()).unwrap_or(u64::MAX))
}

/// Every item whose partition key or sort key holds `share`'s id, with
/// its key and its `flare` and `position` attributes. The scan reads the
/// whole table, page by page, with consistent reads.
pub(super) async fn scan_naming(
    table: &Table,
    share: &ShareId,
) -> Result<Vec<Item>, ShareDeletesError> {
    let mut found = Vec::new();
    let mut start = None;
    loop {
        let request = table
            .client()
            .scan()
            .table_name(table.name())
            .consistent_read(true)
            .filter_expression("contains(#pk, :id) OR contains(#sk, :id)")
            .projection_expression("#pk, #sk, #flare, #position")
            .expression_attribute_names("#pk", attr::PK)
            .expression_attribute_names("#sk", attr::SK)
            .expression_attribute_names("#flare", attr::FLARE)
            .expression_attribute_names("#position", attr::POSITION)
            .expression_attribute_values(":id", text(share.as_str()))
            .set_exclusive_start_key(start);
        let page = match bounded(request.send()).await {
            Ok(page) => page,
            Err(error) => {
                tracing::warn!(
                    call = "Scan",
                    code = error_code(&error).as_str(),
                    "the table could not be scanned for a delete"
                );
                return Err(ShareDeletesError::Unavailable);
            }
        };
        found.extend(page.items.unwrap_or_default());
        match page.last_evaluated_key {
            Some(next) if !next.is_empty() => start = Some(next),
            _ => return Ok(found),
        }
    }
}
