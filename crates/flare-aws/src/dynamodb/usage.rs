//! [`DynamoUsageCounts`], flare-core's `UsageCounts` on the table.
//!
//! A count is one paginated `Scan` of the whole table. Each page returns at
//! most 1 MB, and DynamoDB charges the read on whole items, version text
//! included, though the scan projects only the key, the owner, the
//! creation time, the state and the comment body. [`kind_of`] sorts each
//! item by its key: a share's item, a version, an everyone grant, a
//! comment, a response's link and a team's item count; every other item is
//! read and skipped. A share whose item a delete marked is left out, with
//! its versions, everyone grant and comments and every response link to
//! or from it. Each page reports its items to the tally, which fails the
//! count once the items pass the budget or its deadline passes.

use crate::dynamodb::items::{Item, ItemKind, attr, read_number, read_text};
use crate::dynamodb::keys::{COMMENT_PREFIX, GRANT_PREFIX, PAIR_PREFIX, share_from_partition};
use crate::dynamodb::{Table, error_code};
use aws_sdk_dynamodb::operation::RequestId;
use aws_sdk_dynamodb::types::AttributeValue;
use flare_core::{
    Budget, Group, PersonId, ShareId, Tally, Timestamp, Usage, UsageCounts, UsageError, Weeks,
};
use std::collections::{HashMap, HashSet};

/// The sort key prefix of a version under its share's partition.
const VERSION_PREFIX: &str = "V#";

/// The partition prefix of a flare's comments.
const COMMENT_PARTITION: &str = "CMTF#";

/// The partition prefix of a response's links.
const RESPONSE_PARTITION: &str = "RESP#";

/// The partition prefix of a team's items.
const TEAM_PARTITION: &str = "TEAM#";

/// The sort key of a share's or a team's own item.
const META: &str = "META";

/// A team's state while it is active.
const ACTIVE: &str = "active";

/// Counts the table's contents for the usage page.
#[derive(Debug, Clone)]
pub struct DynamoUsageCounts {
    table: Table,
}

impl DynamoUsageCounts {
    pub(crate) fn from_table(table: Table) -> Self {
        Self { table }
    }
}

/// What one item of the table is, for a count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Counted {
    /// A share's item.
    Share,
    /// One version of a share.
    Version,
    /// A share's grant to everyone.
    Everyone,
    /// A comment or reply.
    Comment,
    /// A link from this response to the flare it names.
    Response(ShareId, ShareId),
    /// A team's item.
    Team,
    /// Any other item.
    Other,
}

/// What the item with partition key `pk` and sort key `sk` is.
pub(crate) fn kind_of(pk: &str, sk: &str) -> Counted {
    if share_from_partition(pk).is_some() {
        let everyone = sk
            .strip_prefix(GRANT_PREFIX)
            .is_some_and(|grantee| grantee == Group::Everyone.principal_id().as_str());
        return if sk == META {
            Counted::Share
        } else if sk.starts_with(VERSION_PREFIX) {
            Counted::Version
        } else if everyone {
            Counted::Everyone
        } else {
            Counted::Other
        };
    }
    if pk.starts_with(COMMENT_PARTITION) && sk.starts_with(COMMENT_PREFIX) {
        return Counted::Comment;
    }
    if let Some(response) = pk.strip_prefix(RESPONSE_PARTITION)
        && let Some(flare) = sk.strip_prefix(PAIR_PREFIX)
        && let (Ok(response), Ok(flare)) = (ShareId::try_from(response), ShareId::try_from(flare))
    {
        return Counted::Response(response, flare);
    }
    if pk.starts_with(TEAM_PARTITION) && sk == META {
        return Counted::Team;
    }
    Counted::Other
}

fn key_text<'a>(item: &'a Item, name: &str) -> &'a str {
    match item.get(name) {
        Some(AttributeValue::S(value)) => value,
        _ => "",
    }
}

/// The counts of a share's versions, everyone grant, comments and
/// responses, which wait for the end of the scan, so that a share whose
/// item a delete marked is left out with all of them. A link counts only
/// when neither its response nor its flare is marked.
#[derive(Debug, Default)]
pub(crate) struct Waiting {
    marked: HashSet<ShareId>,
    items: Vec<(ShareId, Counted)>,
}

impl Waiting {
    /// Adds each waiting count whose shares no delete marked to `tally`.
    pub(crate) fn apply(self, tally: &mut Tally<'_>) {
        for (share, counted) in self.items {
            if self.marked.contains(&share) {
                continue;
            }
            match counted {
                Counted::Version => tally.versions(1),
                Counted::Everyone => tally.everyone(),
                Counted::Comment => tally.comment(),
                Counted::Response(_, flare) if self.marked.contains(&flare) => {}
                Counted::Response(id, _) => tally.response(&id),
                Counted::Share | Counted::Team | Counted::Other => {}
            }
        }
    }
}

/// Adds one item to `tally`, or to `waiting` when its count depends on
/// whether its share is being deleted. A share item without a readable
/// owner or creation time fails the count, because a number without it
/// would be wrong.
pub(crate) fn add(
    tally: &mut Tally<'_>,
    waiting: &mut Waiting,
    item: &Item,
) -> Result<(), UsageError> {
    let pk = key_text(item, attr::PK);
    let share = share_from_partition(pk)
        .or_else(|| ShareId::try_from(pk.strip_prefix(COMMENT_PARTITION)?).ok());
    match (kind_of(pk, key_text(item, attr::SK)), share) {
        (Counted::Share, Some(share)) if item.contains_key(attr::DELETING) => {
            waiting.marked.insert(share);
        }
        (Counted::Share, _) => {
            let malformed = |_| UsageError::Unavailable;
            let owner = read_text(item, attr::OWNER, ItemKind::Share).map_err(malformed)?;
            let owner = PersonId::try_from(owner).map_err(|_| UsageError::Unavailable)?;
            let created = read_number(item, attr::CREATED, ItemKind::Share).map_err(malformed)?;
            tally.share(&owner, Timestamp::from_secs(created));
        }
        (Counted::Comment, _) if !item.contains_key(attr::BODY) => {}
        (Counted::Response(id, flare), _) => {
            waiting
                .items
                .push((id.clone(), Counted::Response(id, flare)));
        }
        (counted @ (Counted::Version | Counted::Everyone | Counted::Comment), Some(share)) => {
            waiting.items.push((share, counted));
        }
        (Counted::Team, _) if key_text(item, attr::STATE) == ACTIVE => tally.team(),
        _ => {}
    }
    Ok(())
}

impl UsageCounts for DynamoUsageCounts {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        let mut tally = Tally::new(weeks, budget);
        let mut waiting = Waiting::default();
        tally.read(0)?;
        let mut start: Option<HashMap<String, AttributeValue>> = None;
        loop {
            let page = self
                .table
                .client()
                .scan()
                .table_name(self.table.name())
                .projection_expression("#pk, #sk, #owner, #created, #state, #body, #deleting")
                .expression_attribute_names("#pk", attr::PK)
                .expression_attribute_names("#sk", attr::SK)
                .expression_attribute_names("#owner", attr::OWNER)
                .expression_attribute_names("#created", attr::CREATED)
                .expression_attribute_names("#state", attr::STATE)
                .expression_attribute_names("#body", attr::BODY)
                .expression_attribute_names("#deleting", attr::DELETING)
                .set_exclusive_start_key(start.take())
                .send()
                .await;
            let page = match page {
                Ok(page) => page,
                Err(error) => {
                    tracing::warn!(
                        call = "Scan",
                        code = error_code(&error),
                        request_id = error.request_id().unwrap_or("none"),
                        "a DynamoDB usage count failed"
                    );
                    return Err(UsageError::Unavailable);
                }
            };
            let items = page.items.unwrap_or_default();
            tally.read(u64::try_from(items.len()).unwrap_or(u64::MAX))?;
            for item in &items {
                add(&mut tally, &mut waiting, item)?;
            }
            match page.last_evaluated_key {
                Some(next) if !next.is_empty() => start = Some(next),
                _ => {
                    waiting.apply(&mut tally);
                    return Ok(tally.finish());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
