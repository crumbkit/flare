//! An operator's sign-out of one person: [`sign_out`] ends every browser
//! session of the person, deletes their login codes and revokes every
//! token they hold.
//!
//! The steps run in this order:
//!
//! 1. It ends every session whose address or person is the person,
//!    whatever principal id the session is kept under.
//! 2. It waits [`SIGN_OUT_WAIT`] seconds, so that a sign-in or a request
//!    that the site admitted before the account was suspended lands first.
//! 3. It ends the person's sessions again, and reports a session it finds
//!    then, because the account still passes sign-in.
//! 4. It deletes every login code of the person, spent or not.
//! 5. It revokes every unrevoked token of the person, whatever its expiry.
//!
//! A store issues a code only while the browser's session still exists,
//! and writes a token only while the code that bought it still exists, in
//! the same step. So once step 1 has ended a session it issues no code,
//! and once step 4 has deleted a code it buys no token. Step 5 then sees
//! every token that was written before.

use crate::person::Person;
use crate::session::SessionStore;
use crate::store::{TokenStore, TokenStoreError};
use crate::time::Timestamp;
use crate::token::CODE_LIFE;
use std::future::Future;

/// How long a sign-out waits between ending the sessions and ending them
/// again: one second past a login code's life of [`CODE_LIFE`] seconds.
pub const SIGN_OUT_WAIT: u64 = CODE_LIFE + 1;

/// The time and the wait of a sign-out, which a test replaces.
pub trait SignOutClock: Send + Sync {
    /// The wall-clock time now, which a revoke records.
    fn now(&self) -> Timestamp;

    /// Waits `seconds` seconds.
    fn wait(&self, seconds: u64) -> impl Future<Output = ()> + Send;
}

/// What a sign-out changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedOut {
    sessions_ended: usize,
    signed_in_during: bool,
    tokens_revoked: usize,
}

impl SignedOut {
    /// How many sessions it deleted, live or expired, before and after the
    /// wait.
    #[must_use]
    pub fn sessions_ended(&self) -> usize {
        self.sessions_ended
    }

    /// Whether it found a session of the person after the wait, which
    /// means that the person's account still passes sign-in.
    #[must_use]
    pub fn signed_in_during(&self) -> bool {
        self.signed_in_during
    }

    /// How many unrevoked tokens it revoked.
    #[must_use]
    pub fn tokens_revoked(&self) -> usize {
        self.tokens_revoked
    }
}

/// Which store stopped a sign-out. Everything that it changed before the
/// stop stays changed, and a second sign-out finishes the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SignOutError {
    /// The session store did not answer, so no token was revoked.
    #[error("the session store did not answer, so no token was revoked")]
    Sessions,
    /// The token store did not answer after the sessions ended.
    #[error("the token store did not answer after the sessions ended")]
    Tokens,
}

/// Ends every session of `person` and, after [`SIGN_OUT_WAIT`] seconds,
/// ends any session found again, deletes every login code of `person` and
/// revokes every unrevoked token of `person`, at the time `clock` reads
/// then.
///
/// # Errors
///
/// Returns [`SignOutError::Sessions`] when the session store does not
/// answer, and [`SignOutError::Tokens`] when the token store does not.
pub async fn sign_out<S, T, C>(
    sessions: &S,
    tokens: &T,
    person: &Person,
    clock: &C,
) -> Result<SignedOut, SignOutError>
where
    S: SessionStore,
    T: TokenStore,
    C: SignOutClock,
{
    let before = end_sessions(sessions, person).await?;
    clock.wait(SIGN_OUT_WAIT).await;
    let after = end_sessions(sessions, person).await?;
    let codes = tokens
        .codes_of(person)
        .await
        .map_err(|_| SignOutError::Tokens)?;
    for digest in &codes {
        tokens
            .remove_code(digest)
            .await
            .map_err(|_| SignOutError::Tokens)?;
    }
    let unrevoked = tokens
        .active_of(person)
        .await
        .map_err(|_| SignOutError::Tokens)?;
    let now = clock.now();
    let mut tokens_revoked = 0;
    for id in &unrevoked {
        match tokens.revoke(id, person, now).await {
            Ok(()) => tokens_revoked += 1,
            // The token was deleted after the read, so nothing is left to
            // revoke.
            Err(TokenStoreError::NotFound) => {}
            Err(_) => return Err(SignOutError::Tokens),
        }
    }
    Ok(SignedOut {
        sessions_ended: before + after,
        signed_in_during: after > 0,
        tokens_revoked,
    })
}

/// Ends every session of `person` and answers how many it found.
async fn end_sessions<S: SessionStore>(
    sessions: &S,
    person: &Person,
) -> Result<usize, SignOutError> {
    let found = sessions
        .sessions_of(person)
        .await
        .map_err(|_| SignOutError::Sessions)?;
    for digest in &found {
        sessions
            .remove(digest)
            .await
            .map_err(|_| SignOutError::Sessions)?;
    }
    Ok(found.len())
}

#[cfg(test)]
mod tests;
