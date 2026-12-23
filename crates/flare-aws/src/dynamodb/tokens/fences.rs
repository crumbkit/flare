//! The items that tie a login code to the session it was issued from and a
//! token to the code that bought it, and the delete of one code.
//!
//! An issue from a browser session checks, in its own transaction, that
//! the session's item exists. A token create checks, in its own
//! transaction, that the code's item still holds the `used_by` mark of the
//! use that spent it. An operator's sign-out deletes the person's sessions
//! and then their codes, so after those deletes no issue and no create of
//! the person can commit. DynamoDB runs each transaction as one serialisable
//! step, so a write either commits before the delete or fails its check.

use crate::dynamodb::items::{attr, text};
use crate::dynamodb::keys::Key;
use crate::dynamodb::transact::{ItemRole, PRESENT, Transaction, key_map, names, values};
use aws_sdk_dynamodb::types::{ConditionCheck, Delete, TransactWriteItem};
use flare_core::{Digest, SpentCode};

/// Adds the check that the session `session` exists.
pub(crate) fn push_session_fence(
    transaction: &mut Transaction,
    table: &str,
    session: &Digest,
) -> Option<()> {
    let check = ConditionCheck::builder()
        .table_name(table)
        .set_key(Some(key_map(&Key::session(session))))
        .condition_expression(PRESENT)
        .build()
        .ok()?;
    transaction.push(
        ItemRole::SessionFence,
        TransactWriteItem::builder().condition_check(check).build(),
    );
    Some(())
}

/// Adds the check that the code of `spent` exists and holds its mark.
pub(crate) fn push_code_fence(
    transaction: &mut Transaction,
    table: &str,
    spent: &SpentCode,
) -> Option<()> {
    let check = ConditionCheck::builder()
        .table_name(table)
        .set_key(Some(key_map(&Key::code(spent.digest()))))
        .condition_expression("#u = :mark")
        .set_expression_attribute_names(Some(names(&[("#u", attr::USED_BY)])))
        .set_expression_attribute_values(Some(values(vec![(":mark", text(spent.mark().as_str()))])))
        .build()
        .ok()?;
    transaction.push(
        ItemRole::CodeFence,
        TransactWriteItem::builder().condition_check(check).build(),
    );
    Some(())
}

/// The transaction that deletes the code with `digest`, whatever it holds.
pub(crate) fn remove_code(table: &str, digest: &Digest) -> Option<Transaction> {
    let delete = Delete::builder()
        .table_name(table)
        .set_key(Some(key_map(&Key::code(digest))))
        .build()
        .ok()?;
    let mut transaction = Transaction::default();
    transaction.push(
        ItemRole::CodeItem,
        TransactWriteItem::builder().delete(delete).build(),
    );
    Some(transaction)
}
