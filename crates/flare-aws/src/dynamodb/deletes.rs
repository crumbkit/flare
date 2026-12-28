//! [`DynamoShareDeletes`], flare-core's `ShareDeletes` on the table.
//!
//! A delete first marks the share: one transaction sets `deleting` on the
//! share's item, puts the delete mark `DELETING` / `F#<share>` with the
//! share's owner and the start time, and deletes the share's entry in its
//! owner's list. From then on the share store answers not found, and every
//! write that adds an item under the share fails its check of the share's
//! item. Each step then removes one kind of item, a page at a time, and
//! removes an item that names another item before the item it names, so a
//! step that stops can find the rest when it runs again. The last step
//! deletes the share's item and its mark in one transaction and takes one
//! off the owner's share count.

mod batch;
mod mark;
mod shapes;
mod steps;

use crate::dynamodb::Table;
use crate::dynamodb::items::{Item, ItemKind, Malformed, attr, read_number, read_text};
use crate::dynamodb::keys::{DELETING_PARTITION, Key};
use crate::dynamodb::retry::run;
use crate::dynamodb::settle::malformed;
use batch::key_of;
use flare_core::{
    DeleteStep, MAX_STOPPED, Marked, PersonId, ShareDeletes, ShareDeletesError, ShareId, Stopped,
    Timestamp,
};

/// The most delete marks that one query page of `stopped` reads. The call
/// reads page after page until it has read every mark, because the marks
/// sort by share id and the oldest may be on any page.
const MARKS_PAGE: usize = 1_000;

/// Deletes shares from the table, a step at a time.
#[derive(Debug, Clone)]
pub struct DynamoShareDeletes {
    table: Table,
}

impl DynamoShareDeletes {
    pub(crate) fn from_table(table: Table) -> Self {
        Self { table }
    }
}

/// The mark that a delete mark item of `share` holds.
fn mark_from(item: &Item, share: &ShareId) -> Result<Marked, Malformed> {
    let kind = ItemKind::DeleteMark;
    let owner =
        PersonId::try_from(read_text(item, attr::OWNER, kind)?).map_err(|_| Malformed(kind))?;
    let started = Timestamp::from_secs(read_number(item, attr::DELETING, kind)?);
    Ok(Marked::new(share.clone(), owner, started))
}

/// The mark that one item of the `DELETING` partition holds.
fn stopped_mark(item: &Item) -> Result<Marked, Malformed> {
    let kind = ItemKind::DeleteMark;
    let share = read_text(item, attr::FLARE, kind)?;
    let share = ShareId::try_from(share).map_err(|_| Malformed(kind))?;
    mark_from(item, &share)
}

/// The mark of `share` that the table holds, or `None`.
pub(crate) async fn read_mark(
    table: &Table,
    share: &ShareId,
) -> Result<Option<Marked>, ShareDeletesError> {
    let item = table
        .get(&Key::delete_mark(share), ItemKind::DeleteMark)
        .await
        .map_err(|_| ShareDeletesError::Unavailable)?;
    item.map(|item| mark_from(&item, share))
        .transpose()
        .map_err(|error| {
            malformed(error);
            ShareDeletesError::Unavailable
        })
}

impl ShareDeletes for DynamoShareDeletes {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        let op = mark::MarkOp {
            table: &self.table,
            share,
            now,
        };
        run(self.table.policy(), &op)
            .await
            .result(ShareDeletesError::Unavailable)
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        read_mark(&self.table, share).await
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        let mut marks = Vec::new();
        let mut unreadable: u64 = 0;
        let mut start: Option<Key> = None;
        loop {
            let items = self
                .table
                .query(
                    DELETING_PARTITION,
                    "F#",
                    MARKS_PAGE,
                    start.as_ref(),
                    ItemKind::DeleteMark,
                )
                .await
                .map_err(|_| ShareDeletesError::Unavailable)?;
            for item in &items {
                match stopped_mark(item) {
                    Ok(mark) if mark.started() < before => marks.push(mark),
                    Ok(_) => {}
                    Err(error) => {
                        malformed(error);
                        unreadable = unreadable.saturating_add(1);
                    }
                }
            }
            if items.len() < MARKS_PAGE {
                break;
            }
            start = items.last().map(key_of).transpose()?;
        }
        marks.sort_by_key(|mark| (mark.started(), mark.share().clone()));
        marks.truncate(MAX_STOPPED);
        let mut stopped = Stopped::new(marks);
        stopped.unreadable = unreadable;
        Ok(stopped)
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        let share = mark.share();
        if read_mark(&self.table, share).await?.as_ref() != Some(mark) {
            return Err(ShareDeletesError::NotFound);
        }
        let table = &self.table;
        match step {
            DeleteStep::Grants => steps::grants(table, share).await,
            DeleteStep::Versions => steps::versions(table, share).await,
            DeleteStep::Comments => steps::comments(table, share).await,
            DeleteStep::Responses => steps::responses(table, share).await,
            DeleteStep::Requests => steps::requests(table, share).await,
            DeleteStep::OwnerEntry => steps::owner_entry(table, share).await,
            DeleteStep::Remains => steps::remains(table, share).await,
            DeleteStep::Share => {
                let op = mark::FinishOp { table, mark };
                run(table.policy(), &op)
                    .await
                    .result(ShareDeletesError::Unavailable)
            }
            _ => Err(ShareDeletesError::Unavailable),
        }
    }
}

#[cfg(test)]
mod tests;
