//! [`DynamoSeenStore`], flare-core's `SeenStore` on the table.
//!
//! A marker is one item, `SEEN#<reader>` / `F#<flare>`, holding the
//! position, the version and the time of the write that last moved it. A
//! mark reads the item and writes the merged marker in one transaction
//! that applies only while the item still holds what was read, or is still
//! absent, so two marks that race both end in the largest of each value.
//! A read of many flares is a consistent batch read of 100 keys at a time.

use crate::dynamodb::Table;
use crate::dynamodb::cancel::Classified;
use crate::dynamodb::items::{Item, ItemKind, Malformed, attr, keyed, number, read_number};
use crate::dynamodb::keys::Key;
use crate::dynamodb::retry::{Attempt, Final, Sent, Settled, Token, run};
use crate::dynamodb::settle::malformed;
use crate::dynamodb::transact::{ABSENT, ItemRole, Transaction, names, put, values};
use aws_sdk_dynamodb::types::{AttributeValue, Put, TransactWriteItem};
use flare_core::{
    MAX_SEEN_BATCH, Position, PrincipalId, SeenMark, SeenStore, SeenStoreError, ShareId,
    ShareVersion, Timestamp,
};

/// Keeps each reader's seen markers in the table.
#[derive(Debug, Clone)]
pub struct DynamoSeenStore {
    table: Table,
}

impl DynamoSeenStore {
    pub(crate) fn from_table(table: Table) -> Self {
        Self { table }
    }
}

fn mark_of(item: &Item) -> Result<SeenMark, Malformed> {
    let kind = ItemKind::Seen;
    let version = u32::try_from(read_number(item, attr::VERSION, kind)?)
        .ok()
        .and_then(|number| ShareVersion::try_from(number).ok())
        .ok_or(Malformed(kind))?;
    Ok(SeenMark::new(
        Position::new(read_number(item, attr::POSITION, kind)?),
        version,
        Timestamp::from_secs(read_number(item, attr::MARKED, kind)?),
    ))
}

fn flare_of(item: &Item) -> Option<ShareId> {
    match item.get(attr::SK) {
        Some(AttributeValue::S(sort)) => ShareId::try_from(sort.strip_prefix("F#")?).ok(),
        _ => None,
    }
}

async fn read_mark(
    table: &Table,
    reader: &PrincipalId,
    flare: &ShareId,
) -> Result<Option<SeenMark>, ()> {
    let item = table
        .get(&Key::seen(reader, flare), ItemKind::Seen)
        .await
        .map_err(|_| ())?;
    item.as_ref().map(mark_of).transpose().map_err(malformed)
}

/// Puts `item` only while the marker still holds `held`.
fn put_if_held(table: &str, item: Item, held: SeenMark) -> Option<TransactWriteItem> {
    let put = Put::builder()
        .table_name(table)
        .set_item(Some(item))
        .condition_expression("#p = :p AND #v = :v")
        .set_expression_attribute_names(Some(names(&[
            ("#p", attr::POSITION),
            ("#v", attr::VERSION),
        ])))
        .set_expression_attribute_values(Some(values(vec![
            (":p", number(held.position.get())),
            (":v", number(u64::from(held.version.get()))),
        ])))
        .build()
        .ok()?;
    Some(TransactWriteItem::builder().put(put).build())
}

struct MarkOp<'a> {
    table: &'a Table,
    reader: &'a PrincipalId,
    flare: &'a ShareId,
    mark: SeenMark,
}

struct BuiltMark {
    transaction: Transaction,
    after: SeenMark,
}

impl Attempt for MarkOp<'_> {
    type Built = BuiltMark;
    type Done = SeenMark;
    type Refused = SeenStoreError;

    async fn build(&self) -> Result<BuiltMark, Sent<SeenMark, SeenStoreError>> {
        let held = read_mark(self.table, self.reader, self.flare)
            .await
            .map_err(|()| Sent::Unavailable)?;
        let after = match held {
            Some(held) if held.covers(&self.mark) => return Err(Sent::Done(held)),
            Some(held) => held.merged(self.mark),
            None => self.mark,
        };
        let key = Key::seen(self.reader, self.flare);
        let item = keyed(
            &key,
            [
                (attr::POSITION, number(after.position.get())),
                (attr::VERSION, number(u64::from(after.version.get()))),
                (attr::MARKED, number(after.at.as_secs())),
            ],
        );
        let written = match held {
            None => put(self.table.name(), item, Some(ABSENT)),
            Some(held) => put_if_held(self.table.name(), item, held),
        }
        .ok_or(Sent::Unavailable)?;
        let mut transaction = Transaction::default();
        transaction.push(ItemRole::SeenMarker, written);
        Ok(BuiltMark { transaction, after })
    }

    async fn send(&self, built: &BuiltMark, token: &Token) -> Sent<SeenMark, SeenStoreError> {
        match self.table.transact(&built.transaction, token, "seen").await {
            Ok(()) => Sent::Done(built.after),
            Err(classified) => failed(classified),
        }
    }

    /// A marker that holds at least the mark is this write's result or a
    /// later one's, and in both cases the mark is kept.
    async fn settle(&self, _built: &BuiltMark) -> Settled<SeenMark> {
        match read_mark(self.table, self.reader, self.flare).await {
            Ok(Some(held)) if held.covers(&self.mark) => Settled::Matches(held),
            Ok(_) => Settled::Differs,
            Err(()) => Settled::Unavailable,
        }
    }
}

/// What a failed mark means. Another mark moved the marker since the
/// read, so a fresh read merges with what it wrote.
pub(super) fn failed<T>(classified: Classified) -> Sent<T, SeenStoreError> {
    match classified {
        Classified::Conflict { .. } => Sent::Again,
        Classified::Busy(busy) => Sent::Busy(busy),
        Classified::Unknown(resend) => Sent::Unknown(resend),
        Classified::Unavailable(_) => Sent::Unavailable,
    }
}

impl SeenStore for DynamoSeenStore {
    async fn mark(
        &self,
        reader: &PrincipalId,
        flare: &ShareId,
        mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        let op = MarkOp {
            table: &self.table,
            reader,
            flare,
            mark,
        };
        match run(self.table.policy(), &op).await {
            Final::Done(done) => Ok(done),
            Final::Refused(refused) => Err(refused),
            Final::Unavailable => Err(SeenStoreError::Unavailable),
        }
    }

    async fn get_many(
        &self,
        reader: &PrincipalId,
        flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        let mut found = std::collections::HashMap::with_capacity(flares.len());
        for batch in flares.chunks(MAX_SEEN_BATCH) {
            let keys: Vec<Key> = batch.iter().map(|flare| Key::seen(reader, flare)).collect();
            let items = self
                .table
                .get_many(&keys, ItemKind::Seen)
                .await
                .map_err(|_| SeenStoreError::Unavailable)?;
            for item in &items {
                let flare = flare_of(item).ok_or_else(|| {
                    malformed(Malformed(ItemKind::Seen));
                    SeenStoreError::Unavailable
                })?;
                let mark = mark_of(item).map_err(|error| {
                    malformed(error);
                    SeenStoreError::Unavailable
                })?;
                found.insert(flare, mark);
            }
        }
        Ok(flares
            .iter()
            .map(|flare| found.get(flare).copied())
            .collect())
    }
}
