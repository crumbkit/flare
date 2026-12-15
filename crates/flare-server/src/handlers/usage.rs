//! `GET /flare/usage` on the hosted site: the usage page of artboards 28
//! to 33 of the signed Flare page mockups, when the deployment turned it
//! on. `routed` answers the not-found page of any unknown path for it
//! while the page is off, before it reads any credential, so the page's
//! existence is not revealed. A person who is not signed in is sent to sign
//! in, as on every other page. Under `"admins"` a signed-in person who is
//! not one of the site's admins gets 403 `usage::admins_only`. The page
//! carries the hosted site's header and loads only the header menus'
//! script, when the build embedded it, under the policy that lets flare's
//! own scripts run.
//!
//! A request whose `Accept` header names JSON gets the counts as a
//! [`UsageReport`](flare_contract::UsageReport). Such a request may carry
//! a CLI bearer token in place of the session cookie, so an agent reads the
//! counts with its `flare login` token: the token is checked as the share
//! API checks its caller, and a token it refuses gets the 401 problem
//! document the `/api/` routes answer. The admins rule then holds as for a
//! session, before any count starts. A count that fails with no
//! earlier result answers 503 `usage::unavailable` with a Retry link, in
//! words that name the limit the count hit. A request that waits for a
//! first count takes one of the places of
//! [`Limits::usage_waiters`](crate::Limits) and then lets go of its in-work
//! slot until it answers; with no place free it answers 503 `server::busy`
//! at once.

use super::Ctx;
use super::api::token_holder;
use crate::assets;
use crate::auth::Admitted;
use crate::problem::{Code, Help, Problem, wants_json};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use crate::usage::page::{self, PATH};
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{Credential, PageStore, RecordStore, UsageError};
use http::StatusCode;

/// The usage page for the signed-in `admitted`, or, when the site's
/// sign-in left the request to this handler, for the holder of the bearer
/// token `credential`.
pub(super) async fn page<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    admitted: Option<Admitted>,
    credential: Option<&Credential>,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let usage = ctx.shared.usage.as_deref().ok_or(Code::NotFound)?;
    let principal = match admitted {
        Some(admitted) => admitted.principal,
        None => match token_holder(ctx, credential).await {
            Ok(principal) => principal,
            Err(refused) => return Ok(*refused),
        },
    };
    if !usage.admits(&principal) {
        return Err(Code::UsageAdminsOnly.into());
    }
    let waiting = || {
        let place = ctx.shared.usage_waiters.try_acquire().ok()?;
        ctx.slot.release();
        Some(place)
    };
    let counted = usage
        .counts(ctx.shared.clock.as_ref(), waiting)
        .await
        .ok_or(Code::ServerBusy)?
        .map_err(|error| Problem::with_help(failure(error), Help::Retry(PATH.to_owned())))?;
    let teams = usage.counts_teams();
    if wants_json(ctx.headers) {
        return Ok(Reply::with_body(
            StatusCode::OK,
            "application/json",
            page::json(&counted, teams),
        ));
    }
    let reader = principal.email().map_or_else(
        || principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let menus = assets::menus_entry();
    let reply = Reply::html(
        StatusCode::OK,
        page::html(&ctx.look(), &reader, &counted, teams, menus),
    );
    Ok(if menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    })
}

/// The failure page for a count that failed with `error`, whose words name
/// the limit it hit: the deadline, the items, or the store for a store that
/// did not answer and any later error.
fn failure(error: UsageError) -> Code {
    match error {
        UsageError::Deadline => Code::UsageDeadline,
        UsageError::TooManyItems => Code::UsageTooManyItems,
        _ => Code::UsageUnavailable,
    }
}
