//! The check that a share exists and that no delete marked it. Every write
//! that adds an item under a share makes it in the write's own
//! transaction, so a write that read the share before a delete marked it
//! and commits after the mark writes nothing.

use crate::dynamodb::items::attr;
use crate::dynamodb::keys::Key;
use crate::dynamodb::transact::{ItemRole, Transaction, key_map, names};
use aws_sdk_dynamodb::types::{ConditionCheck, TransactWriteItem};
use flare_core::ShareId;

/// The share's item exists and carries no delete mark.
pub(crate) const LIVE: &str = "attribute_exists(pk) AND attribute_not_exists(#d)";

/// The check on the item of `share`.
fn check(table: &str, share: &ShareId) -> Option<TransactWriteItem> {
    let check = ConditionCheck::builder()
        .table_name(table)
        .set_key(Some(key_map(&Key::share(share))))
        .condition_expression(LIVE)
        .set_expression_attribute_names(Some(names(&[("#d", attr::DELETING)])))
        .build()
        .ok()?;
    Some(TransactWriteItem::builder().condition_check(check).build())
}

/// `transaction` with a check of each share of `shares`, once each, before
/// its own items, so a failed check is the failure that the store reads.
/// A transaction names each item once, so the share's item must not be
/// among the transaction's own items.
pub(crate) fn guarded(
    table: &str,
    shares: &[&ShareId],
    transaction: Transaction,
) -> Option<Transaction> {
    let mut guarded = Transaction::default();
    let mut checked: Vec<&ShareId> = Vec::with_capacity(shares.len());
    for share in shares {
        if !checked.contains(share) {
            checked.push(share);
            guarded.push(ItemRole::LiveShare, check(table, share)?);
        }
    }
    for (role, item) in transaction.roles.into_iter().zip(transaction.items) {
        guarded.push(role, item);
    }
    Some(guarded)
}

#[cfg(test)]
mod tests;
