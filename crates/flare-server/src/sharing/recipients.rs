//! The past recipient routes of [`Sharing`]: `GET /api/recipients`, which
//! the sharing dialog's suggestions read, and
//! `DELETE /api/recipients/{person}`, which forgets one suggestion. Both
//! act on the caller's own list alone.
//!
//! A share or a grant records the people it reached in the granter's
//! list. A record that fails leaves the grant, and the server logs how
//! many were not recorded without naming anyone.

use super::convert::{flare_error, recipient_error};
use super::run::{json, shared};
use super::{Answer, Refusal, Sharing};
use flare_contract::{RecipientEntry, RecipientForgotten, RecipientList, Role, utc};
use flare_core::{
    CommentStore, Creators, CursorStore, Flared, GrantStore, IdentityKind, Principal,
    RecipientError, RecipientStore, ResponseStore, ShareStore, Teams,
};
use percent_encoding::percent_decode_str;

/// Logs, without naming anyone, how many people a share or a grant reached
/// whom the granter's list could not record.
pub(super) fn log_unrecorded(flared: &Flared) {
    if flared.unrecorded > 0 {
        tracing::warn!(
            unrecorded = flared.unrecorded,
            "the granter's list of past recipients was not written for some people granted"
        );
    }
}

/// The answer to a new share: its owner's view, once the people it
/// reached that the owner's list could not record are logged.
pub(super) fn created(flared: &Flared) -> Answer {
    log_unrecorded(flared);
    json(201, &shared(flared, Role::Owner))
}

/// The refusal of a path that names no person of `kind`.
fn not_of(kind: IdentityKind, text: &str) -> Refusal {
    let error = match kind {
        IdentityKind::Username => RecipientError::NotAUsername,
        _ => RecipientError::NotAnAddress,
    };
    recipient_error(error, text)
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    M: Teams,
    K: Creators,
    P: RecipientStore,
{
    pub(super) async fn past_recipients(
        &self,
        who: &Principal,
        like: &str,
        limit: usize,
    ) -> Answer {
        let listed = self
            .flares
            .past_recipients(who, like, limit)
            .await
            .map_err(flare_error)?;
        json(
            200,
            &RecipientList {
                items: listed
                    .iter()
                    .map(|entry| RecipientEntry {
                        person: entry.person.as_str().to_owned(),
                        last_shared: utc(entry.last_shared.as_secs()),
                        shares: entry.shares,
                    })
                    .collect(),
            },
        )
    }

    /// Forgets the person that `path`, percent-encoded as a browser sends
    /// it, names under the deployment's identifier kind.
    pub(super) async fn forget_recipient(&self, who: &Principal, path: &str) -> Answer {
        let kind = self.flares.shares().identity();
        let text = percent_decode_str(path)
            .decode_utf8()
            .map_err(|_| not_of(kind, path))?;
        let person = kind.person(&text).map_err(|_| not_of(kind, &text))?;
        let forgotten = self
            .flares
            .forget_recipient(who, &person)
            .await
            .map_err(flare_error)?;
        json(
            200,
            &RecipientForgotten {
                person: person.as_str().to_owned(),
                forgotten,
            },
        )
    }
}
