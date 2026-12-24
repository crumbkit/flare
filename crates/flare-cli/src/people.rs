//! `flare people sign-out`: ends every browser session, deletes every
//! login code and revokes every CLI token of one person on a hosted site,
//! with flare-core's [`sign_out`](flare_core::sign_out).
//!
//! It reads the table from `hosted.stores` in the same config file as
//! `flare serve`, and parses the person with the site's identity kind
//! before any store is read. The confirmation names the person and the
//! site's origin. It then checks the stores as `flare serve` does before
//! it writes. Between ending the sessions and ending them again it waits
//! flare-core's `SIGN_OUT_WAIT` of 61 seconds, which it says on standard
//! error first, and it warns there when it finds a session after the wait.

use crate::cli::SignOutArgs;
use crate::codes::Failed;
use crate::config::{self, Hosted};
use crate::env::Snapshot;
use crumbkit::{Document, Row};
use flare_aws::{CheckError, Stores};
use flare_core::{
    IdentityKind, Person, SignOutClock, SignOutError, Timestamp, sign_out as end_access,
};
use schemars::JsonSchema;
use serde::Serialize;
use std::io::Write as _;
use std::time::{Duration, UNIX_EPOCH};

/// What `flare people sign-out` changed. It holds no address, token id or
/// label.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct SignedOut {
    /// The sessions of the person that it deleted, live or expired.
    #[row(column)]
    pub(crate) sessions_ended: usize,
    /// The unrevoked tokens of the person that it revoked.
    #[row(column)]
    pub(crate) tokens_revoked: usize,
}

/// The document of `flare people sign-out`.
pub(crate) const PEOPLE_SIGN_OUT: Document<SignedOut> = Document::new(
    "flare",
    "people-sign-out",
    1,
    "How many sessions of one person a sign-out ended and how many of their tokens it revoked.",
);

/// The site and the person that a sign-out acts on, read before anything
/// is asked or changed.
pub(crate) struct Target {
    hosted: Hosted,
    person: Person,
}

impl Target {
    /// The confirmation that names the person and the site.
    pub(crate) fn question(&self) -> String {
        question(&self.person, self.hosted.origin.as_str())
    }
}

/// The confirmation of a sign-out of `person` on the site at `origin`.
pub(crate) fn question(person: &Person, origin: &str) -> String {
    format!(
        "End every session and revoke every token of {} on {origin}?",
        person.as_str()
    )
}

/// The wall clock, and a wait that says why it waits on standard error.
struct Wall;

/// Writes `line` to standard error. A closed standard error loses the line
/// and the command goes on.
fn tell(line: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "the operator must read why the command waits and what it found, whatever format the result takes, and standard output carries only the result (CLI-1)"
    )]
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "{line}");
}

impl SignOutClock for Wall {
    fn now(&self) -> Timestamp {
        let now = flare_core::clock::wall()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        Timestamp::from_secs(now)
    }

    async fn wait(&self, seconds: u64) {
        tell(&format!(
            "Waiting {seconds} seconds, so that a sign-in or a request that the site admitted before the account was suspended lands before the sessions are ended again."
        ));
        #[expect(
            clippy::disallowed_methods,
            reason = "this clock owns the sign-out's one wait, which is a login code's life and has no signal to wait for"
        )]
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }
}

/// Reads the site and the person of `flare people sign-out` from the
/// config. It reads no store.
///
/// # Errors
///
/// Returns [`Failed::ConfigInvalid`] when the config names no
/// `hosted.stores`, and [`Failed::InvalidPerson`] when the person is not of
/// the site's identity kind.
pub(crate) fn target(args: &SignOutArgs, env: &Snapshot) -> Result<Target, Failed> {
    let loaded = config::load(args.config.as_deref(), env)?;
    let Some(hosted) = loaded.site else {
        return Err(Failed::ConfigInvalid {
            path: config::path(args.config.as_deref(), env).map_or_else(
                || "the config".to_owned(),
                |path| path.display().to_string(),
            ),
            problem:
                "it names no hosted.stores, so flare people sign-out has no table to sign out of"
                    .to_owned(),
        });
    };
    let kind = hosted.sign_in.identity().kind();
    let person = kind
        .person(&args.person)
        .map_err(|error| Failed::InvalidPerson {
            wanted: match kind {
                IdentityKind::Email => "an address",
                IdentityKind::Username => "a username",
            },
            problem: error.to_string(),
        })?;
    Ok(Target { hosted, person })
}

/// Runs `flare people sign-out` on the stores of `target`.
///
/// # Errors
///
/// Returns [`Failed::StoresUnavailable`] when the table or the bucket is
/// missing, and [`Failed::StoresStopped`] when a store does not answer.
pub(crate) async fn sign_out(target: Target) -> Result<SignedOut, Failed> {
    let stores = Stores::connect(&target.hosted.sharing.stores).await;
    stores.check().await.map_err(|error| match error {
        CheckError::TableUnavailable(_) | CheckError::BucketUnavailable(_) => {
            Failed::StoresStopped {
                problem: error.to_string(),
            }
        }
        _ => Failed::StoresUnavailable {
            problem: error.to_string(),
        },
    })?;
    let done = end_access(&stores.sessions, &stores.tokens, &target.person, &Wall)
        .await
        .map_err(|error| Failed::StoresStopped {
            problem: match error {
                SignOutError::Sessions => {
                    "the table did not answer while the sessions ended; no token was revoked"
                        .to_owned()
                }
                _ => "the table did not answer while the codes were deleted and the tokens revoked; the sessions are ended"
                    .to_owned(),
            },
        })?;
    if done.signed_in_during() {
        tell(
            "The person signed in again during the wait, and that session is ended too. Their account still passes sign-in, so check that it is suspended and run the command again.",
        );
    }
    Ok(SignedOut {
        sessions_ended: done.sessions_ended(),
        tokens_revoked: done.tokens_revoked(),
    })
}

#[cfg(test)]
mod tests;
