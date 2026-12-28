//! Reads a failed transaction: which condition failed, whether a retry may
//! clear it, and whether the write may have been applied.

use crate::dynamodb::items::Item;
use crate::dynamodb::retry::{Busy, Resend, Sent};
use crate::dynamodb::transact::ItemRole;

/// The reason DynamoDB gives for one item of a cancelled transaction, in
/// the order of the transaction's items.
#[derive(Debug, Clone)]
pub(crate) struct Reason {
    /// The reason's code, such as `ConditionalCheckFailed`, or `None` when
    /// the item did not cause the cancellation.
    pub(crate) code: Option<String>,
    /// The item as it was, when the transaction asked for it.
    pub(crate) old: Option<Item>,
}

/// How a call to DynamoDB failed, before the store decides what it means.
#[derive(Debug, Clone)]
pub(crate) enum Failure {
    /// The transaction was cancelled, with one reason per item.
    Cancelled(Vec<Reason>),
    /// Another call with the same token is still in progress.
    InProgress,
    /// DynamoDB refused the call for capacity, so nothing was written.
    Throttled,
    /// No answer came before a timeout, or the call failed in a way that the
    /// SDK does not name. The request may have been sent.
    Lost,
    /// The connection was refused, could not be made, or closed before the
    /// whole answer came. The request may have been sent.
    Disconnected,
    /// DynamoDB answered with a 5xx status, which it may do for a write that
    /// it applied.
    ServerError,
    /// DynamoDB refused the call for another reason, named by its code.
    Refused(String),
}

/// What a failure means to the store.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Classified {
    /// A condition failed on the item with this role. The store reads it
    /// as a refusal, or as a reason to read again.
    Conflict {
        /// The role of the item whose condition failed.
        role: ItemRole,
        /// The item as it was, when the transaction asked for it.
        old: Option<Item>,
    },
    /// This send wrote nothing, because the table was throttled or another
    /// transaction held an item. It says nothing about an earlier send of
    /// the same token.
    Busy(Busy),
    /// The write may have been applied.
    Unknown(Resend),
    /// Nothing was written and a retry would fail the same way. The code
    /// names the reason for the log.
    Unavailable(String),
}

impl Classified {
    /// The answer of a send that failed this way. `conflict` reads a failed
    /// condition from the failed item's role and the item as it was. A busy
    /// table, an unknown outcome and an unavailable store answer the retry
    /// loop the same way in every store.
    pub(crate) fn sent<T, R>(
        self,
        conflict: impl FnOnce(ItemRole, Option<Item>) -> Sent<T, R>,
    ) -> Sent<T, R> {
        match self {
            Self::Conflict { role, old } => conflict(role, old),
            Self::Busy(busy) => Sent::Busy(busy),
            Self::Unknown(resend) => Sent::Unknown(resend),
            Self::Unavailable(_) => Sent::Unavailable,
        }
    }
}

const CONDITION_FAILED: &str = "ConditionalCheckFailed";

const TRANSACTION_CONFLICT: &str = "TransactionConflict";

/// The reason codes of a throttled item.
const THROTTLED: [&str; 2] = ["ThrottlingError", "ProvisionedThroughputExceeded"];

/// The rank of a failed condition: a lower rank is reported first. A failed
/// admin check, a session that has ended and a code that is gone are stale
/// authority, which comes before a changed grant, and a changed grant or a
/// taken share id comes before a limit. A share that is missing or being
/// deleted ranks with stale authority, and its check comes first in its
/// transaction, so it is reported first.
fn rank(role: ItemRole) -> u8 {
    match role {
        ItemRole::AdminCheck
        | ItemRole::SessionFence
        | ItemRole::CodeFence
        | ItemRole::LiveShare => 0,
        ItemRole::GrantItem
        | ItemRole::ShareItem
        | ItemRole::CodeItem
        | ItemRole::TokenItem
        | ItemRole::PairItem
        | ItemRole::TeamItem
        | ItemRole::MemberItem
        | ItemRole::SessionGuard
        | ItemRole::SealingKeyItem
        | ItemRole::CommentItem
        | ItemRole::CommentPointer
        | ItemRole::CommentKeySlot
        | ItemRole::CursorItem
        | ItemRole::IndexMarker
        | ItemRole::IdentityMarker
        | ItemRole::TeamsMarker
        | ItemRole::SeenMarker
        | ItemRole::RecipientItem
        | ItemRole::AccessRequestItem
        | ItemRole::DeleteMark
        | ItemRole::RemovedItem => 1,
        ItemRole::GrantCount
        | ItemRole::ShareCount
        | ItemRole::LabelSlot
        | ItemRole::OldToken
        | ItemRole::Sequence
        | ItemRole::OldSealingKey
        | ItemRole::OldSession
        | ItemRole::CommentCount
        | ItemRole::CommentAuthorCount
        | ItemRole::AccessRequestDay
        | ItemRole::CursorCount
        | ItemRole::EvictedRecipient => 2,
        ItemRole::Version
        | ItemRole::OwnerEntry
        | ItemRole::GranteeEntry
        | ItemRole::LinkItem
        | ItemRole::SessionItem
        | ItemRole::SessionLink
        | ItemRole::CommentEvent
        | ItemRole::IndexEntry
        | ItemRole::AccessRequestEntry => 3,
    }
}

/// Classifies a failure of a transaction whose items have `roles`.
///
/// A failed condition is a conflict on the item of the lowest rank. A
/// transaction conflict or a throttle, with no failed condition, is busy,
/// and a throttle is reported before a conflict. Any other reason, and a
/// list of reasons that does not match the items, is unavailable.
pub(crate) fn classify(roles: &[ItemRole], failure: Failure) -> Classified {
    let reasons = match failure {
        Failure::Cancelled(reasons) => reasons,
        // DynamoDB finishes a transaction that stalled when a resend comes
        // more than 5 seconds after its first send. The short waits double,
        // so the resends of a send in progress reach that time.
        Failure::InProgress | Failure::Disconnected | Failure::ServerError => {
            return Classified::Unknown(Resend::Soon);
        }
        Failure::Lost => return Classified::Unknown(Resend::AfterGap),
        Failure::Throttled => return Classified::Busy(Busy::Throttled),
        Failure::Refused(code) => return Classified::Unavailable(code),
    };
    if reasons.len() != roles.len() {
        return Classified::Unavailable("CancellationReasonsDoNotMatchItems".to_owned());
    }
    let mut conflict: Option<(ItemRole, Option<Item>)> = None;
    let mut busy: Option<Busy> = None;
    let mut other: Option<String> = None;
    for (role, reason) in roles.iter().copied().zip(reasons) {
        match reason.code.as_deref() {
            None | Some("None") => {}
            Some(CONDITION_FAILED) => {
                if conflict
                    .as_ref()
                    .is_none_or(|(held, _)| rank(role) < rank(*held))
                {
                    conflict = Some((role, reason.old));
                }
            }
            Some(TRANSACTION_CONFLICT) => busy = busy.or(Some(Busy::Conflict)),
            Some(code) if THROTTLED.contains(&code) => busy = Some(Busy::Throttled),
            Some(code) => other = Some(code.to_owned()),
        }
    }
    match (conflict, other, busy) {
        (Some((role, old)), _, _) => Classified::Conflict { role, old },
        (None, Some(code), _) => Classified::Unavailable(code),
        (None, None, Some(busy)) => Classified::Busy(busy),
        (None, None, None) => Classified::Unavailable("CancelledWithoutReason".to_owned()),
    }
}

#[cfg(test)]
mod tests;
