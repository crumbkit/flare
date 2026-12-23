//! An operator's sign-out of one person: [`sign_out`] ends every browser
//! session of the person and revokes every active CLI token they hold.
//!
//! A live session can ask for a login code, and a login code buys a token
//! for [`CODE_LIFE`] seconds. So the sign-out ends the sessions first,
//! waits [`SIGN_OUT_WAIT`] seconds, by which time every code that a
//! session issued before it ended has expired, and only then reads and
//! revokes the tokens. No token can be bought after that read.
//!
//! The person can sign in again while the site's admit rule admits their
//! account, so the operator suspends the account first.

use crate::name::PrincipalId;
use crate::person::Person;
use crate::session::SessionStore;
use crate::store::{TokenStore, TokenStoreError};
use crate::time::Timestamp;
use crate::token::CODE_LIFE;
use std::future::Future;

/// How long a sign-out waits between ending the sessions and revoking the
/// tokens: one second past a login code's life of [`CODE_LIFE`] seconds.
pub const SIGN_OUT_WAIT: u64 = CODE_LIFE + 1;

/// The time and the wait of a sign-out, which a test replaces.
pub trait SignOutClock: Send + Sync {
    /// The wall-clock time now.
    fn now(&self) -> Timestamp;

    /// Waits `seconds` seconds.
    fn wait(&self, seconds: u64) -> impl Future<Output = ()> + Send;
}

/// What a sign-out changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedOut {
    sessions_ended: usize,
    tokens_revoked: usize,
}

impl SignedOut {
    /// How many sessions it deleted, live or expired.
    #[must_use]
    pub fn sessions_ended(&self) -> usize {
        self.sessions_ended
    }

    /// How many active tokens it revoked.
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

/// Ends every session kept under `session_id` and then, after
/// [`SIGN_OUT_WAIT`] seconds, revokes every active token of `person` at the
/// time `clock` reads then.
///
/// `session_id` is the id the person's sessions are kept under, which the
/// site's admit rule gives; `None` ends no session, for a person whose id
/// the rule cannot give.
///
/// # Errors
///
/// Returns [`SignOutError::Sessions`] when the session store does not
/// answer, and [`SignOutError::Tokens`] when the token store does not.
pub async fn sign_out<S, T, C>(
    sessions: &S,
    tokens: &T,
    person: &Person,
    session_id: Option<&PrincipalId>,
    clock: &C,
) -> Result<SignedOut, SignOutError>
where
    S: SessionStore,
    T: TokenStore,
    C: SignOutClock,
{
    let sessions_ended = match session_id {
        Some(id) => sessions
            .remove_all_of(id)
            .await
            .map_err(|_| SignOutError::Sessions)?,
        None => 0,
    };
    clock.wait(SIGN_OUT_WAIT).await;
    let now = clock.now();
    let active = tokens
        .active_of(person, now)
        .await
        .map_err(|_| SignOutError::Tokens)?;
    let mut tokens_revoked = 0;
    for id in &active {
        match tokens.revoke(id, person, now).await {
            Ok(()) => tokens_revoked += 1,
            // The token was deleted after the read, so nothing is left to
            // revoke.
            Err(TokenStoreError::NotFound) => {}
            Err(_) => return Err(SignOutError::Tokens),
        }
    }
    Ok(SignedOut {
        sessions_ended,
        tokens_revoked,
    })
}

#[cfg(test)]
mod tests;
