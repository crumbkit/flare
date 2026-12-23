//! The [`TokenStore`] trait and its error.

use crate::person::Person;
use crate::time::Timestamp;
use crate::token::{Digest, LoginCode, NewToken, SpentCode, StoredToken, TokenId, UsedCode};
use std::future::Future;

/// Why a token store refused an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TokenStoreError {
    /// No token has that id, or it belongs to someone else.
    #[error("no such token")]
    NotFound,
    /// The login code is unknown, used or expired. The three give the same
    /// answer.
    #[error("the login code is unknown, used or expired")]
    CodeRefused,
    /// A code with that digest, or a token with that id, exists. Nothing
    /// was written; the caller draws a new value.
    #[error("that code or token id is taken")]
    Taken,
    /// The browser session that a code was issued from has ended, so no
    /// code was written.
    #[error("the session the login code was issued from has ended")]
    SessionEnded,
    /// The store could not answer. After a write the outcome is unknown.
    #[error("the token store is unavailable")]
    Unavailable,
}

/// Keeps login codes and CLI tokens, by digest, never their raw values.
///
/// Every read returns every write that completed before it started.
pub trait TokenStore: Send + Sync {
    /// Stores a new login code. When `session` names a browser session,
    /// the code is written only while that session's item exists, in the
    /// same step, so a session that an operator's sign-out ended issues no
    /// code.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::Taken`] when a code with that digest
    /// exists, [`TokenStoreError::SessionEnded`] when `session` names no
    /// session, and [`TokenStoreError::Unavailable`].
    fn issue_code(
        &self,
        code: LoginCode,
        session: Option<Digest>,
    ) -> impl Future<Output = Result<(), TokenStoreError>> + Send;

    /// Marks the code with `digest` used, once, and answers what it gave
    /// and the mark this use wrote. Two uses that run together give one
    /// success.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::CodeRefused`] for an unknown, used or
    /// expired code, and [`TokenStoreError::Unavailable`].
    fn use_code(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> impl Future<Output = Result<(UsedCode, SpentCode), TokenStoreError>> + Send;

    /// Stores a new token bought with the code `spent`, and revokes, at the
    /// new token's creation time, the owner's active token with the same
    /// label. Answers the id of the token it revoked. The token is written
    /// only while the code's item still holds the mark of the use that
    /// spent it, in the same step, so a code that an operator's sign-out
    /// deleted buys no token.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::Taken`] when the id is taken,
    /// [`TokenStoreError::CodeRefused`] when the code is gone or another
    /// use spent it, and [`TokenStoreError::Unavailable`].
    fn create(
        &self,
        token: NewToken,
        spent: &SpentCode,
    ) -> impl Future<Output = Result<Option<TokenId>, TokenStoreError>> + Send;

    /// Reads a token, revoked or not.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::NotFound`] and
    /// [`TokenStoreError::Unavailable`].
    fn get(
        &self,
        id: &TokenId,
    ) -> impl Future<Output = Result<StoredToken, TokenStoreError>> + Send;

    /// Revokes a token of `owner` at `at`. A token revoked before keeps its
    /// first revoked time.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::NotFound`] for an unknown token and for
    /// another owner's token, and [`TokenStoreError::Unavailable`].
    fn revoke(
        &self,
        id: &TokenId,
        owner: &Person,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), TokenStoreError>> + Send;

    /// The ids of every unrevoked token of `owner`, whatever its expiry.
    /// An owner holds at most one unrevoked token per label, so the answer
    /// holds one id per label at most, in no set order.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::Unavailable`].
    fn active_of(
        &self,
        owner: &Person,
    ) -> impl Future<Output = Result<Vec<TokenId>, TokenStoreError>> + Send;

    /// The digests of every login code of `owner`, spent or not, expired
    /// or not, in no set order.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::Unavailable`].
    fn codes_of(
        &self,
        owner: &Person,
    ) -> impl Future<Output = Result<Vec<Digest>, TokenStoreError>> + Send;

    /// Deletes the login code with `digest`, spent or not. A digest that
    /// names no code changes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError::Unavailable`].
    fn remove_code(
        &self,
        digest: &Digest,
    ) -> impl Future<Output = Result<(), TokenStoreError>> + Send;
}
