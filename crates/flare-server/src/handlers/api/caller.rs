//! Who calls the share API: the owner of the request's flare token, the
//! person the site's sign-in names for a bearer that is not a flare token,
//! or the person of a page's session cookie. The usage page's JSON checks
//! a bearer token here too, with the same answers.

use super::super::Ctx;
use super::{refused, timestamp};
use crate::metrics::Event;
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{Api, Refusal, TokenCheck, bearer_of};
use crate::sign_in::{HostedRefusal, HostedSignIn};
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::ApiCode;
use flare_core::{Credential, PageStore, Principal, RecordStore, Timestamp};
use http::StatusCode;

/// The caller that the request's bearer token or, on a route that takes
/// one, session cookie proves. The site's admit rule must admit the caller,
/// whichever credential names them.
pub(super) async fn caller<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    api: &dyn Api,
    credential: Option<&Credential>,
    now: Timestamp,
) -> Result<Principal, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let credential = credential.ok_or(ApiCode::SignInNeeded)?;
    if matches!(credential, Credential::Session(_)) {
        // `hosted::check` passes a cookie only to the routes that take one.
        return signed_in(ctx, credential)
            .await
            .and_then(|who| match who.person() {
                Some(_) => Ok(who),
                None => Err(ApiCode::SignInNeeded.into()),
            });
    }
    let token = bearer_of(credential).ok_or(ApiCode::SignInNeeded)?;
    match api.authenticate(token, now).await {
        TokenCheck::Principal(principal) => Ok(principal),
        TokenCheck::Refused(code) => Err(code.into()),
        TokenCheck::NotOurs => signed_in(ctx, credential).await,
    }
}

/// The person that the site's sign-in and its admit rule both accept for
/// `credential`.
async fn signed_in<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    credential: &Credential,
) -> Result<Principal, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    match ctx.signed_in(credential).await {
        Ok(admitted) => Ok(admitted.principal),
        Err(HostedRefusal::Unavailable) => Err(ApiCode::TokensUnavailable.into()),
        Err(_) => Err(ApiCode::SignInNeeded.into()),
    }
}

/// The person of the bearer token `credential`, checked as every `/api/`
/// route checks its caller, or the problem document those routes answer
/// when they refuse it. A refusal that answers 401 counts the refused
/// token, as one on those routes does. A site with no share API has no CLI
/// tokens, so it refuses the bearer as `hosted::check` refuses one on any
/// other page, and counts nothing, as its `/api/` routes count nothing.
pub(in crate::handlers) async fn token_holder<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    credential: Option<&Credential>,
) -> Result<Principal, Box<Reply>>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let Some(api) = ctx.shared.sharing.as_deref() else {
        return Err(Box::new(
            Problem::from(Code::BadCredential).reply(ctx.headers, &ctx.shared.brand),
        ));
    };
    let origin = ctx
        .shared
        .site
        .origin()
        .map_or("", |origin| origin.as_str());
    caller(ctx, api, credential, timestamp(ctx))
        .await
        .map_err(|refusal| {
            let reply = refused(refusal, origin);
            if reply.status() == StatusCode::UNAUTHORIZED {
                ctx.shared.count(Event::TokenRefused);
            }
            Box::new(reply)
        })
}
