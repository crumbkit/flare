//! OpenID Connect sign-in.
//!
//! `/auth/oidc/start` and `/auth/oidc/callback` are routes of the table,
//! and run after `hosted::check` and `checks::cross_site` like every route.
//! The callback passes the session that `hosted::check` parsed to
//! `complete` as the old one, sets `__Host-flare_session` and answers 303
//! to the return path.
//!
//! The kept-state cookie is read with `cookies.rs`'s byte-level parser, so
//! a foreign non-ASCII cookie cannot fail a sign-in.

use super::Ctx;
use crate::cookies;
use crate::metrics::{Event, Reason};
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::return_path::ReturnPath;
use crate::secret::{self, HOSTED_CLEAR_KEPT, HOSTED_KEPT_COOKIE};
use crate::sign_in::HostedSignIn;
use crate::site::HOME;
use flare_auth_oidc::{Clock as OidcClock, ReturnTo, SignInRefusal, SignedIn};
use flare_core::Credential;

/// The checked `return_to` of a start: a path on this server.
fn return_to<K, H>(ctx: &Ctx<'_, K, H>) -> Result<ReturnTo, Code>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let back = ctx.query("return_to").ok_or(Code::BadReturn)?;
    let path = ReturnPath::try_from(back.as_str()).map_err(|_| Code::BadReturn)?;
    ReturnTo::try_from(path.as_str()).map_err(|_| Code::BadReturn)
}

/// `GET /auth/oidc/start`: seals the sign-in into
/// `__Host-flare_oidc_state` and redirects to the provider.
pub(crate) async fn hosted_start<K, H>(ctx: &Ctx<'_, K, H>) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let oidc = ctx.shared.site.oidc().ok_or(Code::NotFound)?;
    let start = oidc.start(return_to(ctx)?).await.map_err(refused)?;
    Ok(Reply::see_other(start.redirect().as_str().to_owned())
        .cookie(secret::hosted_kept_cookie(start.kept())))
}

/// `GET /auth/oidc/callback`. `old` is the session
/// credential `hosted::check` parsed, which a successful sign-in ends. The
/// kept-state cookie is cleared on every answer, and a refusal is logged
/// with its code and refusal, never the state or a cookie.
pub(crate) async fn hosted_callback<K, H>(
    ctx: &Ctx<'_, K, H>,
    old: Option<&Credential>,
) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let oidc = ctx.shared.site.oidc().ok_or(Code::NotFound)?;
    let kept = cookies::kept_state(ctx.headers, HOSTED_KEPT_COOKIE);
    let query = ctx.uri.query().unwrap_or_default();
    let answer = match oidc.complete(query, kept.as_ref(), old).await {
        Ok(signed_in) => {
            ctx.shared.count(Event::SignedIn);
            Ok(signed_in_reply(&signed_in))
        }
        Err(refusal) => {
            ctx.shared.count(Event::SignInRefused {
                reason: Reason::of(refusal),
            });
            let code = refused(refusal);
            tracing::info!(code = code.text(), refusal = ?refusal, "a sign-in was refused");
            Err(code)
        }
    };
    let reply =
        answer.unwrap_or_else(|code| Problem::from(code).reply(ctx.headers, &ctx.shared.brand));
    Ok(reply.cookie(HOSTED_CLEAR_KEPT.to_owned()))
}

/// The callback's 303 to the sealed return path, with the session
/// cookie.
fn signed_in_reply(signed_in: &SignedIn) -> Reply {
    let cookie = secret::hosted_session_cookie(signed_in.session_secret(), signed_in.cookie_life());
    let back = signed_in.return_to().as_str();
    let target = ReturnPath::try_from(back).map_or(HOME, |_| back);
    Reply::see_other(target.to_owned()).cookie(cookie)
}

fn refused(refusal: SignInRefusal) -> Code {
    if refusal.is_temporary() {
        Code::OidcUnavailable
    } else {
        Code::OidcRefused
    }
}
