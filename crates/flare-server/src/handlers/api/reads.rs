//! The calls of four share API routes whose query holds several values
//! to check: the share list, the activity feed, a flare's responses and
//! the past recipients that the sharing dialog suggests.

use super::super::Ctx;
use super::query::{every, flag, number};
use super::{DEFAULT_LIST, MAX_LIST};
use crate::sharing::{
    Call, FIRST_PAGE, Refusal, Scope, activity_cursor, cursor_name, list_after, response_cursor,
    share_id,
};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::ApiCode;
use flare_core::{DEFAULT_SUGGESTED, MAX_RECIPIENT_QUERY, MAX_SUGGESTED};

/// The call of `GET /api/shares`: a `scope` of `mine` or `with-me`, the
/// `everyone` flag, a `cursor` and a `limit`.
pub(super) fn list<K, H>(ctx: &Ctx<'_, K, H>) -> Result<Call, Refusal>
where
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
/// one `since` and one `since_last`, and a `limit`. A malformed `since` is
/// a bad cursor, a malformed `since_last` a bad query, more than
/// [`flare_core::MAX_FLARES`] flares too many, and a malformed flare a
/// missing one, checked in that order.
pub(super) fn activity<K, H>(ctx: &Ctx<'_, K, H>) -> Result<Call, Refusal>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let flares = every(ctx.uri, "flare");
    let since = every(ctx.uri, "since");
    let since_last = every(ctx.uri, "since_last");
    if flares.is_empty() || since.len() > 1 || since_last.len() > 1 {
        return Err(ApiCode::BadQuery.into());
    }
    let limit = number(ctx, flare_core::MAX_PAGE, DEFAULT_LIST)?;
    let since = since
        .first()
        .map(|text| activity_cursor(text))
        .transpose()?;
    let since_last = since_last
        .first()
        .map(|text| cursor_name(text))
        .transpose()?;
    if flares.len() > flare_core::MAX_FLARES {
        return Err(ApiCode::TooManyFlares.into());
    }
    let flares = flares
        .iter()
        .map(|text| share_id(text))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Call::Activity {
        flares,
        since,
        since_last,
        limit,
    })
}

/// The call of `GET /api/shares/{id}/responses` for the flare `name`: at
/// most one `before` and a `limit`, then the flare's id, then the cursor.
pub(super) fn responses<K, H>(ctx: &Ctx<'_, K, H>, name: &str) -> Result<Call, Refusal>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let before = every(ctx.uri, "before");
    if before.len() > 1 {
        return Err(ApiCode::BadQuery.into());
    }
    let limit = number(ctx, flare_core::MAX_PAGE, FIRST_PAGE)?;
    let flare = share_id(name)?;
    let before = before
        .first()
        .map(|text| response_cursor(text))
        .transpose()?;
    Ok(Call::Responses {
        flare,
        before,
        limit,
    })
}

/// The call of `GET /api/recipients`: at most one `q` of at most
/// [`MAX_RECIPIENT_QUERY`] bytes, empty when absent, and a `limit`.
pub(super) fn recipients<K, H>(ctx: &Ctx<'_, K, H>) -> Result<Call, Refusal>
where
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
