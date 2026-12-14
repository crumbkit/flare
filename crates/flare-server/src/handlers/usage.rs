//! `GET /flare/usage` on the hosted site: the usage page of artboards 28
//! to 33 of the signed Flare page mockups, when the deployment turned it
//! on. `routed` answers the not-found page of any unknown path for it
//! while the page is off, before it reads any credential, so the page's
//! existence is not revealed. A person who is not signed in is sent to sign
//! in, as on every other page. Under `"admins"` a signed-in person who is
//! not one of the site's admins gets 403 `usage::admins_only`.
//!
//! A request whose `Accept` header names JSON gets the counts as a
//! [`UsageReport`](flare_contract::UsageReport). A count that fails with no
//! earlier result answers 503 `usage::unavailable` with a Retry link.

use super::Ctx;
use crate::auth::Admitted;
use crate::problem::{Code, Help, Problem, wants_json};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use crate::usage::page;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::StatusCode;

/// The page's path, which its Retry link names.
const PATH: &str = "/flare/usage";

/// The usage page for the signed-in `admitted`.
pub(super) async fn page<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    admitted: &Admitted,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let usage = ctx.shared.usage.as_deref().ok_or(Code::NotFound)?;
    if !usage.admits(&admitted.principal) {
        return Err(Code::UsageAdminsOnly.into());
    }
    let counted = usage
        .counts(ctx.shared.clock.as_ref())
        .await
        .map_err(|_| Problem::with_help(Code::UsageUnavailable, Help::Retry(PATH.to_owned())))?;
    let teams = usage.counts_teams();
    if wants_json(ctx.headers) {
        return Ok(Reply::with_body(
            StatusCode::OK,
            "application/json",
            page::json(&counted, teams),
        ));
    }
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    Ok(Reply::html(
        StatusCode::OK,
        page::html(&reader, &counted, teams),
    ))
}
