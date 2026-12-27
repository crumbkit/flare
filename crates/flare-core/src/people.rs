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

/// What a sign-out changed, or changed before it stopped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SignedOut {
    sessions_ended: usize,
    signed_in_during: bool,
    tokens_revoked: usize,
}

impl SignedOut {
    /// A sign-out that ended `sessions_ended` sessions, found one after the
    /// wait when `signed_in_during` holds, and revoked `tokens_revoked`
    /// tokens.
    #[must_use]
    pub const fn new(sessions_ended: usize, signed_in_during: bool, tokens_revoked: usize) -> Self {
        Self {
            sessions_ended,
            signed_in_during,
            tokens_revoked,
        }
    }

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

/// Which store stopped a sign-out, and what the sign-out changed before
/// the stop. Everything that it changed stays changed, and a second
/// sign-out finishes the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SignOutError {
    /// The session store did not answer, so no token was revoked.
    #[error("the session store did not answer, so no token was revoked")]
    Sessions {
        /// What the sign-out changed before the stop.
        done: SignedOut,
    },
    /// The token store did not answer after the sessions ended.
    #[error("the token store did not answer after the sessions ended")]
    Tokens {
        /// What the sign-out changed before the stop.
        done: SignedOut,
    },
}

impl SignOutError {
    /// What the sign-out changed before it stopped.
    #[must_use]
    pub fn done(&self) -> SignedOut {
        match self {
            Self::Sessions { done } | Self::Tokens { done } => *done,
        }
    }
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
/// Either one holds what the sign-out changed before the stop.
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
    let mut done = SignedOut::default();
    end_sessions(sessions, person, &mut done, false).await?;
    clock.wait(SIGN_OUT_WAIT).await;
    end_sessions(sessions, person, &mut done, true).await?;
    let stopped = |done: SignedOut| move |_| SignOutError::Tokens { done };
    let codes = tokens.codes_of(person).await.map_err(stopped(done))?;
    for digest in &codes {
        tokens.remove_code(digest).await.map_err(stopped(done))?;
    }
    let unrevoked = tokens.active_of(person).await.map_err(stopped(done))?;
    let now = clock.now();
    for id in &unrevoked {
        match tokens.revoke(id, person, now).await {
            Ok(()) => done.tokens_revoked += 1,
            // The token was deleted after the read, so nothing is left to
            // revoke.
            Err(TokenStoreError::NotFound) => {}
            Err(_) => return Err(SignOutError::Tokens { done }),
        }
    }
    Ok(done)
}

/// Ends every session of `person` and adds them to `done`. A session found
/// `after` the wait means the person signed in again.
async fn end_sessions<S: SessionStore>(
    sessions: &S,
    person: &Person,
    done: &mut SignedOut,
    after: bool,
) -> Result<(), SignOutError> {
    let found = sessions
        .sessions_of(person)
        .await
        .map_err(|_| SignOutError::Sessions { done: *done })?;
    if after && !found.is_empty() {
        done.signed_in_during = true;
    }
    for digest in &found {
        sessions
            .remove(digest)
            .await
            .map_err(|_| SignOutError::Sessions { done: *done })?;
        done.sessions_ended += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
