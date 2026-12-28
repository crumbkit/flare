//! The two transactions of a delete: the mark, which comes first, and the
//! removal of the share's item and its mark, which comes last.

use super::read_mark;
use crate::dynamodb::Table;
use crate::dynamodb::items::{ItemKind, attr, keyed, number, share_from, text};
use crate::dynamodb::keys::Key;
use crate::dynamodb::live::LIVE;
use crate::dynamodb::retry::{Attempt, Sent, Settled, Token};
use crate::dynamodb::settle::malformed;
use crate::dynamodb::transact::{
    ABSENT, ItemRole, Transaction, count, key_map, names, put, values,
};
use aws_sdk_dynamodb::types::{Delete, TransactWriteItem, Update};
use flare_core::{Marked, ShareDeletesError, ShareId, Timestamp};

/// The item still carries the mark that began at `:started`.
const SAME_MARK: &str = "#d = :started";

/// A delete of the item at `key`, on `condition` when one is given.
fn delete(
    table: &str,
    key: &Key,
    condition: Option<&str>,
    started: u64,
) -> Option<TransactWriteItem> {
    let mut delete = Delete::builder()
        .table_name(table)
        .set_key(Some(key_map(key)));
    if let Some(condition) = condition {
        delete = delete
            .condition_expression(condition)
            .set_expression_attribute_names(Some(names(&[("#d", attr::DELETING)])))
            .set_expression_attribute_values(Some(values(vec![(":started", number(started))])));
    }
    Some(
        TransactWriteItem::builder()
            .delete(delete.build().ok()?)
            .build(),
    )
}

/// The mark of one share at `now`, or the mark an earlier delete put on.
pub(super) struct MarkOp<'a> {
    pub(super) table: &'a Table,
    pub(super) share: &'a ShareId,
    pub(super) now: Timestamp,
}

/// A built mark: the transaction and the mark it puts on.
pub(super) struct BuiltMark {
    transaction: Transaction,
    mark: Marked,
}

impl Attempt for MarkOp<'_> {
    type Built = BuiltMark;
    type Done = Marked;
    type Refused = ShareDeletesError;

    async fn build(&self) -> Result<BuiltMark, Sent<Marked, ShareDeletesError>> {
        let item = self
            .table
            .get(&Key::share(self.share), ItemKind::Share)
            .await
            .map_err(|_| Sent::Unavailable)?;
        let Some(item) = item.filter(|item| !item.contains_key(attr::DELETING)) else {
            // A share that a delete marked, or that a finished delete
            // removed, answers the mark it still carries, or not found.
            return Err(match read_mark(self.table, self.share).await {
                Ok(Some(mark)) => Sent::Done(mark),
                Ok(None) => Sent::Refused(ShareDeletesError::NotFound),
                Err(_) => Sent::Unavailable,
            });
        };
        let share = share_from(&item, self.share).map_err(|error| {
            malformed(error);
            Sent::Unavailable
        })?;
        let started = self.now.as_secs();
        let name = self.table.name();
        let mut transaction = Transaction::default();
        let marked = Update::builder()
            .table_name(name)
            .set_key(Some(key_map(&Key::share(self.share))))
            .update_expression("SET #d = :started")
            .condition_expression(LIVE)
            .set_expression_attribute_names(Some(names(&[("#d", attr::DELETING)])))
            .set_expression_attribute_values(Some(values(vec![(":started", number(started))])))
            .build()
            .map_err(|_| Sent::Unavailable)?;
        transaction.push(
            ItemRole::ShareItem,
            TransactWriteItem::builder().update(marked).build(),
        );
        let mark_item = keyed(
            &Key::delete_mark(self.share),
            [
                (attr::FLARE, text(self.share.as_str())),
                (attr::OWNER, text(share.owner().as_str())),
                (attr::DELETING, number(started)),
            ],
        );
        transaction.push(
            ItemRole::DeleteMark,
            put(name, mark_item, Some(ABSENT)).ok_or(Sent::Unavailable)?,
        );
        let entry = Key::owner_entry(share.owner(), share.created(), self.share);
        transaction.push(
            ItemRole::OwnerEntry,
            delete(name, &entry, None, started).ok_or(Sent::Unavailable)?,
        );
        let mark = Marked::new(self.share.clone(), share.owner().clone(), self.now);
        Ok(BuiltMark { transaction, mark })
    }

    /// A failed condition means another delete marked the share since the
    /// read, so a fresh read answers its mark.
    async fn send(&self, built: &BuiltMark, token: &Token) -> Sent<Marked, ShareDeletesError> {
        match self.table.transact(&built.transaction, token, "mark").await {
            Ok(()) => Sent::Done(built.mark.clone()),
            Err(classified) => classified.sent(|_, _| Sent::Again),
        }
    }

    async fn settle(&self, built: &BuiltMark) -> Settled<Marked> {
        match read_mark(self.table, self.share).await {
            Ok(Some(held)) if held == built.mark => Settled::Matches(held),
            Ok(_) => Settled::Differs,
            Err(_) => Settled::Unavailable,
        }
    }
}

/// The last step: the share's item and its mark go, and the owner's share
/// count goes down by one, only while both still carry `mark`.
pub(super) struct FinishOp<'a> {
    pub(super) table: &'a Table,
    pub(super) mark: &'a Marked,
}

/// The items the last step removes: the share's item and its mark.
const FINISHED_ITEMS: u64 = 2;

impl Attempt for FinishOp<'_> {
    type Built = Transaction;
    type Done = u64;
    type Refused = ShareDeletesError;

    async fn build(&self) -> Result<Transaction, Sent<u64, ShareDeletesError>> {
        let name = self.table.name();
        let share = self.mark.share();
        let started = self.mark.started().as_secs();
        let mut transaction = Transaction::default();
        let items = [
            (ItemRole::ShareItem, Key::share(share)),
            (ItemRole::DeleteMark, Key::delete_mark(share)),
        ];
        for (role, key) in items {
            let item = delete(name, &key, Some(SAME_MARK), started).ok_or(Sent::Unavailable)?;
            transaction.push(role, item);
        }
        let owned = Key::share_count(self.mark.owner());
        transaction.push(
            ItemRole::ShareCount,
            count(name, &owned, -1, 0).ok_or(Sent::Unavailable)?,
        );
        Ok(transaction)
    }

    /// A failed condition means another run finished the delete, which
    /// answers not found, as a step after a finished delete does.
    async fn send(&self, built: &Transaction, token: &Token) -> Sent<u64, ShareDeletesError> {
        match self.table.transact(built, token, "finish delete").await {
            Ok(()) => Sent::Done(FINISHED_ITEMS),
            Err(classified) => classified.sent(|_, _| Sent::Refused(ShareDeletesError::NotFound)),
        }
    }

    async fn settle(&self, _built: &Transaction) -> Settled<u64> {
        match read_mark(self.table, self.mark.share()).await {
            Ok(None) => Settled::Matches(FINISHED_ITEMS),
            Ok(Some(_)) => Settled::Differs,
            Err(_) => Settled::Unavailable,
        }
    }
}
