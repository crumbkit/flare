//! Why [`Flares`](super::Flares) refused a request.

use super::MAX_FLARES;
use crate::ShareId;
use crate::sharing::ShareError;

/// Why [`Flares`](super::Flares) refused a request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FlareError {
    /// The deployment's creators rule does not let the caller create.
    #[error("only the deployment's creators may share")]
    NotACreator,
    /// The deployment's creators rule could not answer.
    #[error("the creators directory is unavailable")]
    CreatorsUnavailable,
    /// A named flare does not exist, or the caller cannot open it. The two
    /// give the same answer.
    #[error("no such flare")]
    NotFound,
    /// The request names more than [`MAX_FLARES`] flares.
    #[error("a request names at most {MAX_FLARES} flares")]
    TooManyFlares,
    /// The share exists, and a grant or a response link after it failed.
    /// `granted` grants were written; the owner finishes with a grant.
    #[error("the share {share} was created, and only {granted} of its grants were written")]
    PartlyShared {
        /// The share that exists.
        share: ShareId,
        /// How many grants were written.
        granted: usize,
        /// Why the next write failed.
        cause: ShareError,
    },
    /// The share service refused.
    #[error(transparent)]
    Share(ShareError),
    /// The response store could not answer.
    #[error("the response store is unavailable")]
    ResponsesUnavailable,
    /// No such comment, or the caller cannot open its flare, or the
    /// author deleted it.
    #[error("no such comment")]
    CommentNotFound,
    /// Only a comment's author edits or deletes it.
    #[error("only the author edits or deletes a comment")]
    NotCommentAuthor,
    /// A reply names a reply as its parent, and a reply has no replies.
    #[error("a reply has no replies")]
    ReplyToReply,
    /// A reply carries an anchor, and only a comment is about the text
    /// of the page.
    #[error("a reply quotes no text of the page")]
    AnchorOnReply,
    /// A comment on a flare that is not Markdown carries an anchor, and
    /// only a Markdown flare has page text to quote.
    #[error("only a Markdown flare's text can be quoted")]
    AnchorKind,
    /// An anchor names a version that the flare does not have.
    #[error("the quoted version is not a version of the flare")]
    AnchorInvalid,
    /// The flare holds the most comments and replies it may.
    #[error("the flare holds the most comments it may")]
    TooManyComments,
    /// The caller, who does not own the flare, already wrote the most
    /// comments and replies one person may write on it.
    #[error("the caller wrote the most comments one person may write on the flare")]
    TooManyYourComments,
    /// The caller has no cursor of that name.
    #[error("no such cursor")]
    CursorNotFound,
    /// The caller holds the most cursors they may.
    #[error("the caller holds the most cursors they may")]
    TooManyCursors,
    /// The comment or cursor store could not answer.
    #[error("the comment store is unavailable")]
    CommentsUnavailable,
    /// The seen store could not answer. After a mark the outcome is
    /// unknown.
    #[error("the seen store is unavailable")]
    SeenUnavailable,
    /// The store of past recipients could not answer. After a forget the
    /// outcome is unknown, and a repeat is safe.
    #[error("the list of past recipients is unavailable")]
    PastRecipientsUnavailable,
}
