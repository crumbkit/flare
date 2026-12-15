//! The calls of four share API routes whose query holds several values
//! to check: the share list, the activity feed, a flare's responses and
//! the past recipients that the sharing dialog suggests.

use super::super::Ctx;
use super::query::{every, flag, number};
use super::{DEFAULT_LIST, MAX_LIST};
use crate::schemas::Schemas;
use crate::sharing::{Call, FIRST_PAGE, Refusal, Scope, list_after};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::ApiCode;
use flare_core::{DEFAULT_SUGGESTED, MAX_RECIPIENT_QUERY, MAX_SUGGESTED, PageStore, RecordStore};

/// The call of `GET /api/shares`: a `scope` of `mine` or `with-me`, the
/// `everyone` flag, a `cursor` and a `limit`.
pub(super) fn list<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Result<Call, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let scope = match ctx.query("scope").as_deref() {
        Some("mine") => Ok(Scope::Mine),
        Some("with-me") => Ok(Scope::WithMe),
        _ => Err(ApiCode::BadQuery.into()),
    };
    let everyone = flag(ctx, "everyone");
    scope.and_then(|scope| {
        let everyone = everyone?;
        let after = list_after(every(ctx.uri, "cursor"), scope)?;
        number(ctx, MAX_LIST, DEFAULT_LIST).map(|limit| Call::List {
            scope,
            after,
            limit,
            everyone,
        })
    })
}

/// The call of `GET /api/activity`: one or more `flare` values, at most
/// one `since` and one `since_last`, and a `limit`.
pub(super) fn activity<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Result<Call, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let flares = every(ctx.uri, "flare");
    let since = every(ctx.uri, "since");
    let since_last = every(ctx.uri, "since_last");
    if flares.is_empty() || since.len() > 1 || since_last.len() > 1 {
        Err(ApiCode::BadQuery.into())
    } else {
        number(ctx, flare_core::MAX_PAGE, DEFAULT_LIST).map(|limit| Call::Activity {
            flares,
            since: since.into_iter().next(),
            since_last: since_last.into_iter().next(),
            limit,
        })
    }
}

/// The call of `GET /api/shares/{id}/responses` for the flare `name`: at
/// most one `before` and a `limit`.
pub(super) fn responses<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    name: &str,
) -> Result<Call, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let before = every(ctx.uri, "before");
    if before.len() > 1 {
        Err(ApiCode::BadQuery.into())
    } else {
        number(ctx, flare_core::MAX_PAGE, FIRST_PAGE).map(|limit| Call::Responses {
            flare: name.to_owned(),
            before: before.into_iter().next(),
            limit,
        })
    }
}

/// The call of `GET /api/recipients`: at most one `q` of at most
/// [`MAX_RECIPIENT_QUERY`] bytes, empty when absent, and a `limit`.
pub(super) fn recipients<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Result<Call, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let like = match every(ctx.uri, "q").as_slice() {
        [] => String::new(),
        [text] if text.len() <= MAX_RECIPIENT_QUERY => text.clone(),
        _ => return Err(ApiCode::BadQuery.into()),
    };
    let limit = number(ctx, MAX_SUGGESTED, DEFAULT_SUGGESTED)?;
    Ok(Call::Recipients { like, limit })
}
