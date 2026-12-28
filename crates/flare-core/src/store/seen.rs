//! The [`SeenStore`] trait and its error.

use crate::person::PersonId;
use crate::seen::SeenMark;
use crate::share::ShareId;
use std::future::Future;

/// Why a seen store could not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SeenStoreError {
    /// The share does not exist or is being deleted, so the write was
    /// refused and wrote nothing.
    #[error("the share does not exist or is being deleted")]
    ShareMissingOrDeleting,
    /// The store could not answer. After a mark the outcome is unknown,
    /// and a repeat of the same mark gives the same marker.
    #[error("the seen store is unavailable")]
    Unavailable,
}

/// Keeps one seen marker per reader and flare.
///
/// A marker never moves back. A mark keeps the larger position and the
/// larger version of the marker and the mark, each on its own, as
/// [`SeenMark::merged`] says, and two marks of one marker that run
/// together leave the largest of both. The caller checks that the reader
/// can open the flare and clamps the position to the head, and the store
/// checks only that the flare exists and is not being deleted.
///
/// A write that adds an item under a share is refused, and writes nothing,
/// when the share does not exist or a delete marked it, so nothing is left
/// under a share that a delete removed.
pub trait SeenStore: Send + Sync {
    /// Writes `mark` into the marker of `reader` on `flare` and answers the
    /// marker it holds after.
    ///
    /// # Errors
    ///
    /// Returns [`SeenStoreError::ShareMissingOrDeleting`] for a flare that
    /// does not exist or that a delete marked, and
    /// [`SeenStoreError::Unavailable`].
    fn mark(
        &self,
        reader: &PersonId,
        flare: &ShareId,
        mark: SeenMark,
    ) -> impl Future<Output = Result<SeenMark, SeenStoreError>> + Send;

    /// The marker of `reader` on each of `flares`, in the order of
    /// `flares`, with `None` for a flare the reader has no marker on. A
    /// store reads the flares in batches of
    /// [`MAX_SEEN_BATCH`](crate::MAX_SEEN_BATCH).
    ///
    /// # Errors
    ///
    /// Returns [`SeenStoreError::Unavailable`] when any batch fails, and
    /// never answers part of the list.
    fn get_many(
        &self,
        reader: &PersonId,
        flares: &[ShareId],
    ) -> impl Future<Output = Result<Vec<Option<SeenMark>>, SeenStoreError>> + Send;
}
