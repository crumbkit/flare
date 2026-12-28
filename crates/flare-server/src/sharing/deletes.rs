//! The delete store a [`Sharing`] deletes shares through, which
//! [`Sharing::with_deletes`] sets, and the share API's delete: the check
//! and mark that answer the request, and the steps that finish it.
//!
//! A site with no delete store refuses a delete as unavailable, and its
//! owners read a share that no delete marked as they always did.

use super::convert::share_error;
use super::{Boxed, Refusal, Sharing};
use flare_contract::ApiCode;
use flare_core::{
    DeleteStep, Deleted, FileStore, GrantStore, Marked, Principal, ShareDeletes, ShareDeletesError,
    ShareError, ShareId, ShareStore, Stopped, Teams, Timestamp, finish_delete,
};
use std::future::Future;

/// A [`ShareDeletes`] with its type erased, so [`Sharing`] keeps no type
/// parameter for it.
trait AnyDeletes: Send + Sync {
    fn mark<'a>(
        &'a self,
        share: &'a ShareId,
        now: Timestamp,
    ) -> Boxed<'a, Result<Marked, ShareDeletesError>>;

    fn marked<'a>(
        &'a self,
        share: &'a ShareId,
    ) -> Boxed<'a, Result<Option<Marked>, ShareDeletesError>>;

    fn stopped(&self, before: Timestamp) -> Boxed<'_, Result<Stopped, ShareDeletesError>>;

    fn remove<'a>(
        &'a self,
        mark: &'a Marked,
        step: DeleteStep,
    ) -> Boxed<'a, Result<u64, ShareDeletesError>>;
}

impl<D: ShareDeletes> AnyDeletes for D {
    fn mark<'a>(
        &'a self,
        share: &'a ShareId,
        now: Timestamp,
    ) -> Boxed<'a, Result<Marked, ShareDeletesError>> {
        Box::pin(ShareDeletes::mark(self, share, now))
    }

    fn marked<'a>(
        &'a self,
        share: &'a ShareId,
    ) -> Boxed<'a, Result<Option<Marked>, ShareDeletesError>> {
        Box::pin(ShareDeletes::marked(self, share))
    }

    fn stopped(&self, before: Timestamp) -> Boxed<'_, Result<Stopped, ShareDeletesError>> {
        Box::pin(ShareDeletes::stopped(self, before))
    }

    fn remove<'a>(
        &'a self,
        mark: &'a Marked,
        step: DeleteStep,
    ) -> Boxed<'a, Result<u64, ShareDeletesError>> {
        Box::pin(ShareDeletes::remove(self, mark, step))
    }
}

/// The delete store of a [`Sharing`].
pub(super) struct Deletes(Box<dyn AnyDeletes>);

impl ShareDeletes for Deletes {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.0.mark(share, now).await
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        self.0.marked(share).await
    }

    fn stopped(
        &self,
        before: Timestamp,
    ) -> impl Future<Output = Result<Stopped, ShareDeletesError>> + Send {
        self.0.stopped(before)
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        self.0.remove(mark, step).await
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// The same share API deleting shares through `deletes`.
    #[must_use]
    pub fn with_deletes(mut self, deletes: impl ShareDeletes + 'static) -> Self {
        self.deletes = Some(Deletes(Box::new(deletes)));
        self
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    M: Teams,
{
    /// Checks that `who` owns share `id` and marks it as being deleted at
    /// `now`. Every caller but the owner gets the not found a missing share
    /// gets.
    pub(super) async fn begin_delete(
        &self,
        who: &Principal,
        id: &ShareId,
        now: Timestamp,
    ) -> Result<Marked, Refusal> {
        let deletes = self
            .deletes
            .as_ref()
            .ok_or(Refusal::from(ApiCode::SharesUnavailable))?;
        self.flares
            .shares()
            .begin_delete(deletes, who, id, now)
            .await
            .map_err(|error| share_error(error).into())
    }

    /// Whether `who` owns share `id` and a delete of it stopped, which a
    /// read that found no share asks, so the owner learns to finish it. A
    /// store that does not answer reads as no.
    pub(super) async fn deleting(&self, who: &Principal, id: &ShareId) -> bool {
        match &self.deletes {
            Some(deletes) => self
                .flares
                .shares()
                .deleting(deletes, who, id)
                .await
                .unwrap_or(false),
            None => false,
        }
    }
}

impl<S, G, R, C, U, T, X, M, K, F: FileStore, E, P, A>
    Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
{
    /// Runs every step of the delete that `mark` began.
    pub(super) async fn finish(&self, mark: &Marked) -> Result<Deleted, ShareError> {
        let deletes = self.deletes.as_ref().ok_or(ShareError::Unavailable)?;
        finish_delete(deletes, &self.files, mark).await
    }
}
