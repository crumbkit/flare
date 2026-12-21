//! [`DynamoRecipientStore`], flare-core's `RecipientStore` on the table.
//!
//! A granter's list is one partition, `RCPT#<granter>`, with one item per
//! past recipient, `R#<recipient>`, holding the person, when the granter
//! last shared with them and how many times. A record reads the partition
//! and writes in one transaction: a new person's item only while it is
//! still absent, or a listed person's item only while its count is still
//! the one read. A new person in a full list also deletes the least
//! recently shared item, only while it is still there, so the list never
//! grows past the limit from one writer. A list is a consistent query of
//! the partition, and a forget is a delete only while the item exists.
//!
//! Shortcut: two records of two new people into one list of 199 that run
//! together each see room, and the list then holds 201. The next record
//! of a new person removes one item, not two, so the overflow stays until
//! a forget. Holding the count in an item of its own would close the gap.

use crate::dynamodb::Table;
use crate::dynamodb::cancel::Classified;
use crate::dynamodb::items::{
    Item, ItemKind, Malformed, attr, keyed, number, read_number, read_text, text,
};
use crate::dynamodb::keys::Key;
use crate::dynamodb::retry::{Attempt, Final, Sent, Settled, Token, run};
use crate::dynamodb::settle::malformed;
use crate::dynamodb::transact::{ABSENT, ItemRole, PRESENT, Transaction, key_map, names, values};
use aws_sdk_dynamodb::types::{Delete, Put, TransactWriteItem};
use flare_core::{
    MAX_RECIPIENTS, PastRecipient, Person, PrincipalId, RecipientStore, RecipientStoreError,
    Timestamp, most_recent_first,
};

/// The partition of a granter's past recipients: `RCPT#<granter>`.
pub(crate) fn recipients_partition(granter: &PrincipalId) -> String {
    format!("RCPT#{}", granter.as_str())
}

/// Keeps each granter's past recipients in the table.
#[derive(Debug, Clone)]
pub struct DynamoRecipientStore {
    table: Table,
}

impl DynamoRecipientStore {
    pub(crate) fn from_table(table: Table) -> Self {
        Self { table }
    }
}

fn entry_of(item: &Item) -> Result<PastRecipient, Malformed> {
    let kind = ItemKind::Recipient;
    let person =
        Person::try_from(read_text(item, attr::PERSON, kind)?).map_err(|_| Malformed(kind))?;
    let shares =
        u32::try_from(read_number(item, attr::SHARES, kind)?).map_err(|_| Malformed(kind))?;
    Ok(PastRecipient::new(
        person,
        Timestamp::from_secs(read_number(item, attr::LAST_SHARED, kind)?),
        shares,
    ))
}

/// Every entry of the list of `granter`, in the store's order.
async fn read_list(table: &Table, granter: &PrincipalId) -> Result<Vec<PastRecipient>, ()> {
    // One more than the limit, so a list that a race overfilled still
    // reads whole.
    let items = table
        .query(
            &recipients_partition(granter),
            "R#",
            MAX_RECIPIENTS + 8,
            None,
            ItemKind::Recipient,
        )
        .await
        .map_err(|_| ())?;
    let mut list = items
        .iter()
        .map(entry_of)
        .collect::<Result<Vec<_>, _>>()
        .map_err(malformed)?;
    most_recent_first(&mut list);
    Ok(list)
}

fn item_of(granter: &PrincipalId, entry: &PastRecipient) -> Item {
    keyed(
        &Key::recipient(granter, &entry.person.principal_id()),
        [
            (attr::PERSON, text(entry.person.as_str())),
            (attr::LAST_SHARED, number(entry.last_shared.as_secs())),
            (attr::SHARES, number(u64::from(entry.shares))),
        ],
    )
}

/// Puts `item` only while it is absent, or while its count is `held`.
fn put_entry(table: &str, item: Item, held: Option<u32>) -> Option<TransactWriteItem> {
    let builder = Put::builder().table_name(table).set_item(Some(item));
    let put = match held {
        None => builder.condition_expression(ABSENT),
        Some(held) => builder
            .condition_expression("#s = :s")
            .set_expression_attribute_names(Some(names(&[("#s", attr::SHARES)])))
            .set_expression_attribute_values(Some(values(vec![(":s", number(u64::from(held)))]))),
    }
    .build()
    .ok()?;
    Some(TransactWriteItem::builder().put(put).build())
}

/// Deletes the item at `key` only while it exists.
fn delete_present(table: &str, key: &Key) -> Option<TransactWriteItem> {
    let present = Delete::builder()
        .table_name(table)
        .set_key(Some(key_map(key)))
        .condition_expression(PRESENT)
        .build()
        .ok()?;
    Some(TransactWriteItem::builder().delete(present).build())
}

struct RecordOp<'a> {
    table: &'a Table,
    granter: &'a PrincipalId,
    recipient: &'a Person,
    at: Timestamp,
}

struct BuiltRecord {
    transaction: Transaction,
    shares: u32,
}

impl Attempt for RecordOp<'_> {
    type Built = BuiltRecord;
    type Done = ();
    type Refused = RecipientStoreError;

    async fn build(&self) -> Result<BuiltRecord, Sent<(), RecipientStoreError>> {
        let list = read_list(self.table, self.granter)
            .await
            .map_err(|()| Sent::Unavailable)?;
        let held = list.iter().find(|entry| &entry.person == self.recipient);
        let after = match held {
            Some(held) => PastRecipient::new(
                self.recipient.clone(),
                held.last_shared.max(self.at),
                held.shares.saturating_add(1),
            ),
            None => PastRecipient::new(self.recipient.clone(), self.at, 1),
        };
        let name = self.table.name();
        let written = put_entry(
            name,
            item_of(self.granter, &after),
            held.map(|held| held.shares),
        )
        .ok_or(Sent::Unavailable)?;
        let mut transaction = Transaction::default();
        transaction.push(ItemRole::RecipientItem, written);
        if held.is_none()
            && list.len() >= MAX_RECIPIENTS
            && let Some(oldest) = list.last()
        {
            let key = Key::recipient(self.granter, &oldest.person.principal_id());
            let evicted = delete_present(name, &key).ok_or(Sent::Unavailable)?;
            transaction.push(ItemRole::EvictedRecipient, evicted);
        }
        Ok(BuiltRecord {
            transaction,
            shares: after.shares,
        })
    }

    async fn send(&self, built: &BuiltRecord, token: &Token) -> Sent<(), RecipientStoreError> {
        match self
            .table
            .transact(&built.transaction, token, "recipients")
            .await
        {
            Ok(()) => Sent::Done(()),
            Err(classified) => record_failed(classified),
        }
    }

    /// An entry that holds at least the count this write would give is this
    /// write's result or a later one's.
    async fn settle(&self, built: &BuiltRecord) -> Settled<()> {
        match read_list(self.table, self.granter).await {
            Ok(list)
                if list.iter().any(|entry| {
                    &entry.person == self.recipient && entry.shares >= built.shares
                }) =>
            {
                Settled::Matches(())
            }
            Ok(_) => Settled::Differs,
            Err(()) => Settled::Unavailable,
        }
    }
}

/// What a failed record means. Another record or a forget changed the
/// list since the read, so a fresh read sees it.
pub(super) fn record_failed<T>(classified: Classified) -> Sent<T, RecipientStoreError> {
    match classified {
        Classified::Conflict { .. } => Sent::Again,
        Classified::Busy(busy) => Sent::Busy(busy),
        Classified::Unknown(resend) => Sent::Unknown(resend),
        Classified::Unavailable(_) => Sent::Unavailable,
    }
}

/// What a failed forget means. A failed condition says the item was not
/// there, so the list did not hold the person.
pub(super) fn forget_failed(classified: Classified) -> Sent<bool, RecipientStoreError> {
    match classified {
        Classified::Conflict { .. } => Sent::Done(false),
        Classified::Busy(busy) => Sent::Busy(busy),
        Classified::Unknown(resend) => Sent::Unknown(resend),
        Classified::Unavailable(_) => Sent::Unavailable,
    }
}

struct ForgetOp<'a> {
    table: &'a Table,
    key: Key,
}

impl Attempt for ForgetOp<'_> {
    type Built = Transaction;
    type Done = bool;
    type Refused = RecipientStoreError;

    async fn build(&self) -> Result<Transaction, Sent<bool, RecipientStoreError>> {
        let gone = delete_present(self.table.name(), &self.key).ok_or(Sent::Unavailable)?;
        let mut transaction = Transaction::default();
        transaction.push(ItemRole::RecipientItem, gone);
        Ok(transaction)
    }

    async fn send(&self, built: &Transaction, token: &Token) -> Sent<bool, RecipientStoreError> {
        match self.table.transact(built, token, "recipients").await {
            Ok(()) => Sent::Done(true),
            Err(classified) => forget_failed(classified),
        }
    }

    /// An absent item is this forget's result, or the list never held the
    /// person; either way the person is forgotten.
    async fn settle(&self, _built: &Transaction) -> Settled<bool> {
        match self.table.get(&self.key, ItemKind::Recipient).await {
            Ok(None) => Settled::Matches(true),
            Ok(Some(_)) => Settled::Differs,
            Err(_) => Settled::Unavailable,
        }
    }
}

impl RecipientStore for DynamoRecipientStore {
    async fn record(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
        at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        let op = RecordOp {
            table: &self.table,
            granter,
            recipient,
            at,
        };
        match run(self.table.policy(), &op).await {
            Final::Done(()) => Ok(()),
            Final::Refused(refused) => Err(refused),
            Final::Unavailable => Err(RecipientStoreError::Unavailable),
        }
    }

    async fn list(&self, granter: &PrincipalId) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        read_list(&self.table, granter)
            .await
            .map_err(|()| RecipientStoreError::Unavailable)
    }

    async fn forget(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        let op = ForgetOp {
            table: &self.table,
            key: Key::recipient(granter, &recipient.principal_id()),
        };
        match run(self.table.policy(), &op).await {
            Final::Done(forgotten) => Ok(forgotten),
            Final::Refused(refused) => Err(refused),
            Final::Unavailable => Err(RecipientStoreError::Unavailable),
        }
    }
}
