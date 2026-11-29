//! The [`SeenStore`] trait and its error.

use crate::name::PrincipalId;
use crate::seen::SeenMark;
use crate::share::ShareId;
use std::future::Future;

/// Why a seen store could not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SeenStoreError {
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
/// together leave the largest of both. The store keeps whatever it is
/// given: the caller checks that the reader can open the flare and clamps
/// the position to the head.
pub trait SeenStore: Send + Sync {
    /// Writes `mark` into the marker of `reader` on `flare` and answers the
    /// marker it holds after.
    ///
    /// # Errors
    ///
    /// Returns [`SeenStoreError::Unavailable`].
    fn mark(
        &self,
        reader: &PrincipalId,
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
        reader: &PrincipalId,
        flares: &[ShareId],
    ) -> impl Future<Output = Result<Vec<Option<SeenMark>>, SeenStoreError>> + Send;
}
