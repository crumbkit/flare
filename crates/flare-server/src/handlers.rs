//! Every request's path through the server: the listener's checks, the
//! route table, the credential and the handler. Each
//! handler answers a [`Reply`] or a [`Problem`], and `handle` turns both
//! into one reply, with `Shared::refuse` for a problem.

mod access;
mod api;
mod body;
mod compare;
mod ctx;
mod inbox;
mod mine;
mod oidc;
mod read;
mod usage;

pub(crate) use access::ACCESS_CSS;
pub(crate) use api::{ApiRoute, CLI_LOGIN_CSS};
pub(crate) use body::{Senders, read_limited};
pub(crate) use ctx::Ctx;
pub(crate) use mine::CSS as MINE_CSS;

use crate::app::Shared;
use crate::app::slot::Slot;
use crate::appearance;
use crate::auth::Admitted;
use crate::checks;
use crate::hosted;
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::routes::{self, Found, Handler, Need, Route};
use crate::sign_in::HostedSignIn;
use crate::site::{PublicOrigin, Site};
use flare_auth_oidc::Clock as OidcClock;
use flare_core::Credential;
use http::{HeaderMap, Method, StatusCode};
use hyper::Request;
use hyper::body::Incoming;

/// Answers one request, and names the route pattern for the log.
pub(crate) async fn handle<K, H>(
    shared: &Shared<K, H>,
    slot: &Slot<'_>,
    request: Request<Incoming>,
) -> (Reply, &'static str)
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let (parts, body) = request.into_parts();
    let ctx = Ctx {
        shared,
        slot,
        headers: &parts.headers,
        uri: &parts.uri,
    };
    if checks::header_bytes(&parts.headers) > shared.limits.header_bytes {
        return (
            shared.refuse(
                parts.uri.path(),
                &parts.headers,
                &Code::HeadersTooLarge.into(),
            ),
            "-",
        );
    }
    let Site::Hosted { origin, sign_in } = &shared.site;
    let session = sign_in.cookie();
    let (answer, pattern) = match &shared.content {
        Some(host) if is_host(&parts.headers, host.origin()) => {
            crate::content::serve(&ctx, host, &parts.method).await
        }
        _ => hosted_site(&ctx, (origin, session), &parts.method, body).await,
    };
    let reply =
        answer.unwrap_or_else(|problem| shared.refuse(parts.uri.path(), &parts.headers, &problem));
    (reply, pattern)
}

/// `GET /ready`: 200 while the site's stores answer, and 503
/// `server::not_ready` while one does not.
async fn ready<K, H>(ctx: &Ctx<'_, K, H>) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let shared = ctx.shared;
    match &shared.ready {
        Some(ready) if !ready.answer(shared.clock.as_ref()).await => Err(Code::NotReady.into()),
        _ => Ok(Reply::empty(StatusCode::OK)),
    }
}

/// Whether the request's one Host header names `origin`.
fn is_host(headers: &HeaderMap, origin: &PublicOrigin) -> bool {
    let mut hosts = headers.get_all(http::header::HOST).iter();
    matches!(
        (hosts.next(), hosts.next()),
        (Some(host), None) if host.as_bytes() == origin.authority().as_bytes()
    )
}

/// The hosted site: `hosted::check`, then the cross-site rule, the route
/// table and the dispatch.
async fn hosted_site<K, H>(
    ctx: &Ctx<'_, K, H>,
    (origin, session): (&PublicOrigin, &str),
    method: &Method,
    body: Incoming,
) -> (Result<Reply, Problem>, &'static str)
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let usage = ctx.shared.usage.is_some();
    match hosted::check(origin, session, method, ctx.uri.path(), ctx.headers, usage) {
        Ok(credential) => routed(ctx, method, credential, body).await,
        Err(code) => (Err(code.into()), "-"),
    }
}

/// The cross-site rule, the route, the credential the route needs and the
/// handler.
async fn routed<K, H>(
    ctx: &Ctx<'_, K, H>,
    method: &Method,
    credential: Option<Credential>,
    body: Incoming,
) -> (Result<Reply, Problem>, &'static str)
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    if let Err(code) = checks::cross_site(ctx.headers, credential.is_some()) {
        return (Err(code.into()), "-");
    }
    let usage = ctx.shared.usage.is_some();
    let (route, name) = match routes::find_served(method, ctx.uri.path(), usage) {
        Found::Route(route, name) => (route, name),
        Found::MethodNotAllowed => return (Err(Code::MethodNotAllowed.into()), "-"),
        Found::Nothing => return (Err(Code::NotFound.into()), "-"),
    };
    let answer = match admit(ctx, route.credential, credential.as_ref()).await {
        Ok(admitted) => dispatch(ctx, route, name, admitted, credential, body).await,
        Err(problem) => Err(problem),
    };
    (answer, route.pattern)
}

/// Checks the credential a route needs, and returns whom the sign-in
/// accepted. Nothing keeps the answer past the request.
async fn admit<K, H>(
    ctx: &Ctx<'_, K, H>,
    need: Need,
    credential: Option<&Credential>,
) -> Result<Option<Admitted>, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    if need.left_to_handler(credential) {
        return Ok(None);
    }
    let credential = credential.ok_or_else(|| ctx.sign_in_needed())?;
    let admitted = ctx
        .signed_in(credential)
        .await
        .map_err(|refusal| ctx.refused(refusal))?;
    Ok(Some(admitted))
}

async fn dispatch<K, H>(
    ctx: &Ctx<'_, K, H>,
    route: &Route,
    name: &str,
    admitted: Option<Admitted>,
    credential: Option<Credential>,
    body: Incoming,
) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    match route.handler {
        Handler::OidcStart => return oidc::hosted_start(ctx).await,
        Handler::OidcCallback => return oidc::hosted_callback(ctx, credential.as_ref()).await,
        Handler::Api(api_route) => {
            return api::handle(ctx, api_route, name, credential, body).await;
        }
        Handler::Usage => return usage::page(ctx, admitted, credential.as_ref()).await,
        Handler::Ready => return ready(ctx).await,
        _ => {}
    }
    let signed_in = admitted.map(|admitted| (admitted, credential));
    match (route.handler, signed_in) {
        (Handler::Up, _) => Ok(Reply::empty(StatusCode::OK)),
        (Handler::Style, _) => Ok(Reply::with_body(
            StatusCode::OK,
            "text/css; charset=utf-8",
            ctx.shared.brand.stylesheet().to_owned(),
        )),
        (Handler::Asset, _) => crate::assets::serve(name, &ctx.shared.brand),
        (Handler::Appearance, _) => appearance::post(ctx, body).await,
        (Handler::Read, Some((admitted, _))) => read::page(ctx, &admitted, name).await,
        (Handler::Ask, Some((admitted, _))) => access::post(ctx, &admitted, name).await,
        (Handler::Compare, Some((admitted, _))) => compare::page(ctx, &admitted, name).await,
        (Handler::Root, Some(_)) => Ok(Reply::see_other("/inbox".to_owned())),
        (Handler::Inbox, Some((admitted, _))) => inbox::page(ctx, &admitted),
        (Handler::Mine, Some((admitted, _))) => mine::page(ctx, &admitted).await,
        _ => Err(ctx.sign_in_needed()),
    }
}
