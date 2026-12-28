//! The [`ShareDeletes`] trait, which removes a share and everything stored
//! under it in steps, and its types.

use crate::person::PersonId;
use crate::share::ShareId;
use crate::time::Timestamp;
use std::future::Future;

/// The most marks that [`ShareDeletes::stopped`] answers in one call.
pub const MAX_STOPPED: usize = 100;

/// Why a delete store refused an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ShareDeletesError {
    /// The share does not exist and carries no mark.
    #[error("no such share")]
    NotFound,
    /// The store could not answer. After a write the outcome is unknown: the
    /// write may have been applied.
    #[error("the share stores are unavailable")]
    Unavailable,
}

/// The mark that a delete puts on a share before it removes anything. It
/// names the owner, so the owner can finish a delete that stopped. Its
/// `Debug` text leaves the owner out, so a log of a mark names no person.
#[derive(Clone, PartialEq, Eq)]
pub struct Marked {
    share: ShareId,
    owner: PersonId,
    started: Timestamp,
}

impl std::fmt::Debug for Marked {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Marked")
            .field("share", &self.share)
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

impl Marked {
    /// The mark of `share`, owned by `owner`, put on at `started`.
    #[must_use]
    pub fn new(share: ShareId, owner: PersonId, started: Timestamp) -> Self {
        Self {
            share,
            owner,
            started,
        }
    }

    /// The share being deleted.
    #[must_use]
    pub fn share(&self) -> &ShareId {
        &self.share
    }

    /// The share's owner.
    #[must_use]
    pub fn owner(&self) -> &PersonId {
        &self.owner
    }

    /// When the first delete of the share put the mark on.
    #[must_use]
    pub fn started(&self) -> Timestamp {
        self.started
    }
}

/// The marks of deletes that stopped, as [`ShareDeletes::stopped`] answers
/// them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stopped {
    /// The marks put on before the time asked for, oldest first.
    pub marks: Vec<Marked>,
    /// The stored marks that could not be read, which name no share that a
    /// caller could finish.
    pub unreadable: u64,
}

impl Stopped {
    /// The marks `marks`, with no unreadable one.
    #[must_use]
    pub fn new(marks: Vec<Marked>) -> Self {
        Self {
            marks,
            unreadable: 0,
        }
    }
}

/// One step of a delete in the table, in the order a delete runs them. The
/// share's files go between [`DeleteStep::Remains`] and
/// [`DeleteStep::Share`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeleteStep {
    /// The grants, their count and each grantee's entry.
    Grants,
    /// The versions.
    Versions,
    /// The comments, replies, events, key slots, pointers and counts.
    Comments,
    /// The response links to and from the share, and their pairs.
    Responses,
    /// The access requests on the share.
    Requests,
    /// The owner's entry for the share.
    OwnerEntry,
    /// Every other item that names the share, such as readers' activity
    /// entries and seen markers.
    Remains,
    /// The share itself and its mark, which go last, and one off the
    /// owner's share count.
    Share,
}

impl DeleteStep {
    /// The steps that come before the share's files, in order.
    pub const BEFORE_FILES: [Self; 7] = [
        Self::Grants,
        Self::Versions,
        Self::Comments,
        Self::Responses,
        Self::Requests,
        Self::OwnerEntry,
        Self::Remains,
    ];
}

/// Deletes shares, a step at a time.
///
/// [`ShareDeletes::mark`] comes first. From the mark on, the share store
/// answers not found for the share and its versions, lists and usage
/// counts leave it out, and a publish, a grant, a comment or reply, an
/// access request, a response link, an activity entry and a seen mark
/// under it are refused and write nothing. A comment edit or delete
/// changes only an item that a later step removes. A file stored after the
/// files step stays until the file sweep removes it, since no version
/// lists it. Each step of [`ShareDeletes::remove`] can run again and
/// removes what is left, so a delete that stopped is finished by running
/// every step again.
pub trait ShareDeletes: Send + Sync {
    /// Marks the share as being deleted at `now`, or answers the mark that
    /// an earlier delete put on it.
    ///
    /// # Errors
    ///
    /// Returns [`ShareDeletesError::NotFound`] for a share that does not
    /// exist and carries no mark, and [`ShareDeletesError::Unavailable`]
    /// when the store cannot answer.
    fn mark(
        &self,
        share: &ShareId,
        now: Timestamp,
    ) -> impl Future<Output = Result<Marked, ShareDeletesError>> + Send;

    /// The share's mark, or `None` for a share that carries none.
    ///
    /// # Errors
    ///
    /// Returns [`ShareDeletesError::Unavailable`] when the store cannot
    /// answer.
    fn marked(
        &self,
        share: &ShareId,
    ) -> impl Future<Output = Result<Option<Marked>, ShareDeletesError>> + Send;

    /// The marks put on before `before`, oldest first, at most
    /// [`MAX_STOPPED`], read from every mark the store holds, and the
    /// count of stored marks that could not be read, which are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`ShareDeletesError::Unavailable`] when the store cannot
    /// answer.
    fn stopped(
        &self,
        before: Timestamp,
    ) -> impl Future<Output = Result<Stopped, ShareDeletesError>> + Send;

    /// Runs one step of the delete that `mark` began, and answers how many
    /// stored items it removed. The step runs only while the store holds
    /// `mark` itself for the share, so a mark that no delete put on removes
    /// nothing. Callers run the steps through
    /// [`finish_delete`](crate::finish_delete), which runs them in order
    /// with [`DeleteStep::Share`] last: run first, that step would remove
    /// the mark and leave the share's other items with no mark to find
    /// them by.
    ///
    /// # Errors
    ///
    /// Returns [`ShareDeletesError::NotFound`], and removes nothing, when
    /// the store holds no mark for the share or holds another one, as it
    /// does once a delete finished. Returns
    /// [`ShareDeletesError::Unavailable`] when the store cannot answer; the
    /// step may have removed some items.
    fn remove(
        &self,
        mark: &Marked,
        step: DeleteStep,
    ) -> impl Future<Output = Result<u64, ShareDeletesError>> + Send;
}
