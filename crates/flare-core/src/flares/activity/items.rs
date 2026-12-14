//! The items and the page that [`Flares::activity`](super::Flares::activity)
//! answers.

use crate::comment::{CommentAction, CommentBody, CommentId};
use crate::name::PrincipalId;
use crate::response::Position;
use crate::share::{Share, ShareId, ShareVersion};
use crate::time::Timestamp;

/// One item of activity on a flare that the caller can open.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ActivityItem {
    /// A share that responds to the flare.
    Response(ResponseActivity),
    /// A comment, a reply, an edit or a delete.
    Comment(CommentActivity),
}

impl ActivityItem {
    /// The item's position, which a cursor counts.
    #[must_use]
    pub fn position(&self) -> Position {
        match self {
            Self::Response(item) => item.position,
            Self::Comment(item) => item.position,
        }
    }

    /// The response, when the item is one.
    #[must_use]
    pub fn as_response(&self) -> Option<&ResponseActivity> {
        match self {
            Self::Response(item) => Some(item),
            Self::Comment(_) => None,
        }
    }
}

/// A comment event on a flare that the caller can open.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommentActivity {
    /// What happened.
    pub action: CommentAction,
    /// The flare it is on.
    pub flare: ShareId,
    /// The comment.
    pub comment: CommentId,
    /// The comment it replies to, or `None` for a comment on the flare.
    pub parent: Option<CommentId>,
    /// The comment's author.
    pub by: PrincipalId,
    /// The comment's text now, or `None` once the author deleted it.
    pub body: Option<CommentBody>,
    /// When it happened.
    pub at: Timestamp,
    /// The item's position, which a cursor counts.
    pub position: Position,
}

/// One response to a flare that the caller can open.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResponseActivity {
    /// The flare it responds to.
    pub flare: ShareId,
    /// The responding share.
    pub response: Share,
    /// The flare's version when the response named it.
    pub version: ShareVersion,
    /// When the response named the flare.
    pub at: Timestamp,
    /// The other flares the response responds to that the caller can open.
    pub also: Vec<Share>,
    /// The item's position, which a cursor counts.
    pub position: Position,
}

/// One page of activity.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ActivityPage {
    /// The items, oldest first.
    pub items: Vec<ActivityItem>,
    /// The position to pass as `after` next time.
    pub last: Position,
    /// Whether more items may follow `last` now.
    pub more: bool,
}
