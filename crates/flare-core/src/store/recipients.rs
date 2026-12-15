//! The [`RecipientStore`] trait, its error and [`NoRecipients`].

use crate::name::PrincipalId;
use crate::person::Person;
use crate::recipients::PastRecipient;
use crate::time::Timestamp;
use std::future::Future;

/// Why a recipient store could not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RecipientStoreError {
    /// The store could not answer. After a record or a forget the outcome
    /// is unknown, and a repeat is safe.
    #[error("the recipient store is unavailable")]
    Unavailable,
}

/// Keeps each granter's list of past recipients: one entry per person they
/// shared with, holding when they last did and how many times.
///
/// A list holds at most [`MAX_RECIPIENTS`](crate::MAX_RECIPIENTS) people.
/// A record of a new person into a full list removes the entry with the
/// oldest `last_shared` in the same write. The store keeps whatever it is
/// given: the caller records only people it granted.
pub trait RecipientStore: Send + Sync {
    /// Adds `recipient` to the list of `granter`, shared with once at `at`,
    /// or adds one share to their entry and moves its `last_shared` to
    /// `at` when `at` is later.
    ///
    /// # Errors
    ///
    /// Returns [`RecipientStoreError::Unavailable`].
    fn record(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), RecipientStoreError>> + Send;

    /// Every entry of the list of `granter`, in the order
    /// [`most_recent_first`](crate::most_recent_first) gives.
    ///
    /// # Errors
    ///
    /// Returns [`RecipientStoreError::Unavailable`].
    fn list(
        &self,
        granter: &PrincipalId,
    ) -> impl Future<Output = Result<Vec<PastRecipient>, RecipientStoreError>> + Send;

    /// Removes `recipient` from the list of `granter`, and answers whether
    /// the list held them. It changes no grant.
    ///
    /// # Errors
    ///
    /// Returns [`RecipientStoreError::Unavailable`].
    fn forget(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
    ) -> impl Future<Output = Result<bool, RecipientStoreError>> + Send;
}

/// The recipient store of a deployment that keeps no lists: a record keeps
/// nothing, every list is empty and a forget finds nobody, so the sharing
/// dialog suggests no one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct NoRecipients;

impl RecipientStore for NoRecipients {
    async fn record(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
        _at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        Ok(())
    }

    async fn list(
        &self,
        _granter: &PrincipalId,
    ) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        Ok(Vec::new())
    }

    async fn forget(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        Ok(false)
    }
}
