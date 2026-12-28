//! The [`AccessRequests`] trait and its error.

use crate::access::{AccessRequest, Asked, RequestList};
use crate::person::PersonId;
use crate::share::ShareId;
use crate::time::Timestamp;
use std::future::Future;

/// Why an access request store could not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AccessRequestsError {
    /// The share does not exist or is being deleted, so the write was
    /// refused and wrote nothing.
    #[error("the share does not exist or is being deleted")]
    ShareMissingOrDeleting,
    /// The store could not answer. After an ask the outcome is unknown,
    /// and a repeat of the ask writes nothing more when the first landed.
    #[error("the access request store is unavailable")]
    Unavailable,
}

/// Keeps the live access request of each person on each flare.
///
/// A request lives until [`AccessRequest::expires`]. Every read takes the
/// moment it reads at and treats a request that no longer lives as gone,
/// whether or not the store has removed it. The caller checks that the
/// flare exists, that its owner is the one named, and that the person has
/// no standing in it, and the store checks again only that the flare
/// exists and is not being deleted.
///
/// A write that adds an item under a share is refused, and writes nothing,
/// when the share does not exist or a delete marked it, so nothing is left
/// under a share that a delete removed.
pub trait AccessRequests: Send + Sync {
    /// Stores `request` unless the same person has a live request on the
    /// same flare at `request.asked`, in which case it writes nothing and
    /// answers that first request. Otherwise, when the person already made
    /// [`MAX_NEW_REQUESTS_PER_DAY`](crate::MAX_NEW_REQUESTS_PER_DAY) new
    /// requests on the UTC day of `request.asked`, it writes nothing and
    /// answers [`Asked::LimitReached`]. Two asks of one person on one
    /// flare that run together store one request, and asks that run
    /// together never store more than the day's limit.
    ///
    /// # Errors
    ///
    /// Returns [`AccessRequestsError::ShareMissingOrDeleting`] for a flare
    /// that does not exist or that a delete marked, and
    /// [`AccessRequestsError::Unavailable`].
    fn ask(
        &self,
        request: AccessRequest,
    ) -> impl Future<Output = Result<Asked, AccessRequestsError>> + Send;

    /// The live request of `requester` on `flare` at `now`, if any.
    ///
    /// # Errors
    ///
    /// Returns [`AccessRequestsError::Unavailable`].
    fn get(
        &self,
        flare: &ShareId,
        requester: &PersonId,
        now: Timestamp,
    ) -> impl Future<Output = Result<Option<AccessRequest>, AccessRequestsError>> + Send;

    /// The live requests at `now` on `flare`, whose owner is `owner`,
    /// newest first, at most
    /// [`MAX_LISTED_REQUESTS`](crate::MAX_LISTED_REQUESTS). A request that
    /// names another owner is left out.
    ///
    /// # Errors
    ///
    /// Returns [`AccessRequestsError::Unavailable`].
    fn on_flare(
        &self,
        flare: &ShareId,
        owner: &PersonId,
        now: Timestamp,
    ) -> impl Future<Output = Result<RequestList, AccessRequestsError>> + Send;

    /// The live requests at `now` on every flare that `owner` owns, newest
    /// first, at most [`MAX_LISTED_REQUESTS`](crate::MAX_LISTED_REQUESTS).
    ///
    /// # Errors
    ///
    /// Returns [`AccessRequestsError::Unavailable`].
    fn of_owner(
        &self,
        owner: &PersonId,
        now: Timestamp,
    ) -> impl Future<Output = Result<RequestList, AccessRequestsError>> + Send;
}
