//! `flare people sign-out`: ends every browser session and revokes every
//! CLI token of one person on a hosted site, with flare-core's
//! [`sign_out`].
//!
//! It reads the table from `hosted.stores` in the same config file as
//! `flare serve`, and checks the stores as `flare serve` does before it
//! writes. The person is parsed with the site's identity kind before any
//! store is read, and the site's admit rule gives the id their sessions are
//! kept under. Between the sessions and the tokens it waits
//! flare-core's `SIGN_OUT_WAIT` of 61 seconds, which it says on standard
//! error first.

use crate::cli::SignOutArgs;
use crate::codes::Failed;
use crate::config;
use crate::env::Snapshot;
use crumbkit::{Document, Row};
use flare_aws::{CheckError, Stores};
use flare_core::{IdentityKind, SignOutClock, SignOutError, Timestamp, sign_out as end_access};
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
    /// The active tokens of the person that it revoked.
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

/// The wall clock, and a wait that says why it waits on standard error.
struct Wall;

impl SignOutClock for Wall {
    fn now(&self) -> Timestamp {
        let now = flare_core::clock::wall()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        Timestamp::from_secs(now)
    }

    async fn wait(&self, seconds: u64) {
        {
            #[expect(
                clippy::disallowed_methods,
                reason = "the operator must read why the command waits, whatever format the result takes, and standard output carries only the result (CLI-1)"
            )]
            let mut stderr = std::io::stderr();
            // A closed standard error loses the line and leaves the wait.
            let _ = writeln!(
                stderr,
                "Waiting {seconds} seconds, so that a login code issued before the sessions ended expires before the tokens are revoked."
            );
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "this clock owns the sign-out's one wait, which is a login code's life and has no signal to wait for"
        )]
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }
}

/// Runs `flare people sign-out` on the stores that the config names.
///
/// # Errors
///
/// Returns [`Failed::ConfigInvalid`] when the config names no
/// `hosted.stores`, [`Failed::InvalidPerson`] when the person is not of the
/// site's identity kind, [`Failed::StoresUnavailable`] when the table or
/// the bucket is missing, and [`Failed::StoresStopped`] when a store does
/// not answer.
pub(crate) async fn sign_out(args: &SignOutArgs, env: &Snapshot) -> Result<SignedOut, Failed> {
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
    let session_id = hosted.sign_in.admit().session_id(&person);
    let stores = Stores::connect(&hosted.sharing.stores).await;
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
    let done = end_access(
        &stores.sessions,
        &stores.tokens,
        &person,
        session_id.as_ref(),
        &Wall,
    )
    .await
    .map_err(|error| Failed::StoresStopped {
        problem: match error {
            SignOutError::Sessions => {
                "the table did not answer while the sessions ended; no token was revoked".to_owned()
            }
            _ => "the table did not answer while the tokens were revoked; the sessions are ended"
                .to_owned(),
        },
    })?;
    Ok(SignedOut {
        sessions_ended: done.sessions_ended(),
        tokens_revoked: done.tokens_revoked(),
    })
}
