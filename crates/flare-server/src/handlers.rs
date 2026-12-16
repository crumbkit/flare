//! Every request's path through the server: the listener's checks, the
//! route table of the request's site, the credential and the handler. Each
//! handler answers a [`Reply`] or a [`Problem`], and `handle` turns both
//! into one reply.

mod access;
mod api;
mod compare;
mod ctx;
mod edit;
mod inbox;
mod index;
mod mine;
mod oidc;
mod read;
mod usage;

pub(crate) use access::ACCESS_CSS;
pub(crate) use api::ApiRoute;
pub(crate) use ctx::Ctx;
pub(crate) use edit::read_limited;
pub(crate) use mine::CSS as MINE_CSS;
mod view;

use crate::app::slot::Slot;
use crate::app::{Kind, Shared};
use crate::appearance;
use crate::auth::Admitted;
use crate::checks;
use crate::hosted;
use crate::launch;
use crate::metrics::Event;
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::routes::{self, Found, Handler, Need, Route};
use crate::schemas::Schemas;
use crate::sign_in::{HostedRefusal, HostedSignIn};
use crate::site::{Site, SiteKind};
use flare_auth_loopback::Nonce;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{Access, Credential, PageStore, PageStoreError, RecordStore};
use http::{HeaderMap, Method, StatusCode};
use hyper::Request;
use hyper::body::Incoming;
use std::net::IpAddr;

/// The page store's refusal as a problem.
pub(crate) fn store_problem(error: &PageStoreError, not_found: Code) -> Problem {
    match error {
        PageStoreError::NotFound => not_found.into(),
        _ => Code::BoardUnavailable.into(),
    }
}

/// Answers one request, and names the route pattern for the log.
pub(crate) async fn handle<P, R, S, K, H>(
    shared: &Shared<P, R, S, K, H>,
    slot: &Slot<'_>,
    kind: Kind,
    peer: IpAddr,
    request: Request<Incoming>,
) -> (Reply, &'static str)
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let (parts, body) = request.into_parts();
    let ctx = Ctx {
        shared,
        slot,
        headers: &parts.headers,
        uri: &parts.uri,
        now: shared.clock.now(),
    };
    if checks::header_bytes(&parts.headers) > shared.limits.header_bytes {
        return (
            Problem::from(Code::HeadersTooLarge).reply(&parts.headers, &shared.brand),
            "-",
        );
    }
    let (answer, pattern) = match (kind, &shared.site) {
        (Kind::Oidc { port }, Site::Local { .. }) => {
            (oidc::handle(&ctx, port, peer, &parts.method).await, "oidc")
        }
        (Kind::Launch, Site::Local { .. }) => launch_host(&ctx, peer, &parts.method, body).await,
        (Kind::Hosted, Site::Hosted { origin, sign_in }) => {
            let session = sign_in.cookie();
            match &shared.content {
                Some(host) if is_host(&parts.headers, host.origin()) => {
                    crate::content::serve(&ctx, host, &parts.method).await
                }
                _ => hosted_site(&ctx, (origin, session), &parts.method, body).await,
            }
        }
        _ => (Err(Code::NotFound.into()), "-"),
    };
    let reply = answer.unwrap_or_else(|problem| problem.reply(&parts.headers, &shared.brand));
    (reply, pattern)
}

/// Whether the request's one Host header names `origin`.
fn is_host(headers: &HeaderMap, origin: &crate::site::PublicOrigin) -> bool {
    let mut hosts = headers.get_all(http::header::HOST).iter();
    matches!(
        (hosts.next(), hosts.next()),
        (Some(host), None) if host.as_bytes() == origin.authority().as_bytes()
    )
}

async fn launch_host<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    peer: IpAddr,
    method: &Method,
    body: Incoming,
) -> (Result<Reply, Problem>, &'static str)
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let Some(gate) = ctx.shared.site.gate() else {
        return (Err(Code::NotFound.into()), "-");
    };
    let checked = match gate.loopback().check(peer, method, ctx.headers) {
        Ok(checked) => checked,
        Err(refusal) => return (Err(checks::refusal(refusal).into()), "-"),
    };
    routed(
        ctx,
        method,
        checked.into_credential(),
        body,
        SiteKind::Local,
    )
    .await
}

/// The hosted site: `hosted::check`, then the same cross-site rule, route
/// table and dispatch as the launch host, among the hosted site's routes.
async fn hosted_site<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    (origin, session): (&crate::site::PublicOrigin, &str),
    method: &Method,
    body: Incoming,
) -> (Result<Reply, Problem>, &'static str)
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let usage = ctx.shared.usage.is_some();
    match hosted::check(origin, session, method, ctx.uri.path(), ctx.headers, usage) {
        Ok(credential) => routed(ctx, method, credential, body, SiteKind::Hosted).await,
        Err(code) => (Err(code.into()), "-"),
    }
}

/// The cross-site rule, the route among those `site` serves, the
/// credential the route needs and the handler.
async fn routed<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    method: &Method,
    credential: Option<Credential>,
    body: Incoming,
    site: SiteKind,
) -> (Result<Reply, Problem>, &'static str)
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    if let Err(code) = checks::cross_site(ctx.headers, credential.is_some()) {
        return (Err(code.into()), "-");
    }
    let usage = ctx.shared.usage.is_some();
    let (route, name) = match routes::find_served(method, ctx.uri.path(), site, usage) {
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

/// Checks the credential a route needs, and returns the side that accepted
/// it. On a site with the share API, the credential's person must still
/// pass the site's admit rule, as the owner of a bearer token must. Nothing keeps the answer past the request.
async fn admit<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    need: Need,
    credential: Option<&Credential>,
) -> Result<Option<Admitted>, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    if need.left_to_handler(credential) {
        return Ok(None);
    }
    let credential = credential.ok_or_else(|| ctx.sign_in_needed())?;
    let admitted = ctx
        .shared
        .site
        .sign_in(credential)
        .await
        .map_err(|refusal| ctx.refused(refusal))?;
    // The site's admit rule may have dropped the person since they signed in.
    let who = &admitted.principal;
    let sharing = ctx.shared.sharing.as_deref();
    if who.person().is_some() && sharing.is_some_and(|api| !api.admits(who)) {
        return Err(ctx.refused(HostedRefusal::NotAdmitted));
    }
    match (need, credential) {
        (Need::Session, Credential::Bearer(_)) => Err(Code::NeedsSession.into()),
        (Need::Bearer, Credential::Session(_)) => Err(Code::NeedsBearer.into()),
        _ => Ok(Some(admitted)),
    }
}

async fn dispatch<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    route: &Route,
    name: &str,
    admitted: Option<Admitted>,
    credential: Option<Credential>,
    body: Incoming,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let access = route.access.unwrap_or(Access::Read);
    match route.handler {
        Handler::OidcStart => return oidc::hosted_start(ctx).await,
        Handler::OidcCallback => return oidc::hosted_callback(ctx, credential.as_ref()).await,
        Handler::Api(api_route) => {
            return api::handle(ctx, api_route, name, credential, body).await;
        }
        Handler::Usage => return usage::page(ctx, admitted, credential.as_ref()).await,
        _ => {}
    }
    let signed_in = admitted.map(|admitted| (admitted, credential));
    match (route.handler, signed_in) {
        (Handler::Up, _) => Ok(Reply::empty(StatusCode::OK)),
        (Handler::Ready, _) => index::ready(ctx).await,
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
        (Handler::Probe, _) => probe(ctx),
        (Handler::Launch, _) => launch::launch(ctx),
        (Handler::Finish, _) => launch::finish(ctx).await,
        (Handler::Root, Some(_)) => Ok(Reply::see_other(root(ctx).to_owned())),
        (Handler::Inbox, Some((admitted, _))) => inbox::page(ctx, &admitted),
        (Handler::Mine, Some((admitted, _))) => mine::page(ctx, &admitted).await,
        (Handler::Index, Some((admitted, _))) => index::index(ctx, &admitted, access).await,
        (Handler::Page, Some((admitted, _))) => {
            let answer = view::page(ctx, &admitted, access, name).await;
            if answer.is_ok() {
                ctx.shared.count(Event::PageViewed);
            }
            answer
        }
        (Handler::Binding, Some((admitted, credential))) => {
            view::binding(ctx, (&admitted, access), credential.as_ref(), name).await
        }
        (Handler::Edit, Some((admitted, Some(credential)))) => {
            edit::post(ctx, (&admitted, access), &credential, name, body).await
        }
        (Handler::Codes, Some(_)) => launch::codes(ctx),
        _ => Err(ctx.sign_in_needed()),
    }
}

/// Where `/` leads: the Inbox on a hosted site with the share API, and
/// the index of pages otherwise.
fn root<P, R, S, K: OidcClock, H: HostedSignIn<K>>(ctx: &Ctx<'_, P, R, S, K, H>) -> &'static str {
    match (ctx.shared.site.kind(), &ctx.shared.sharing) {
        (SiteKind::Hosted, Some(_)) => "/inbox",
        _ => "/flare/",
    }
}

fn probe<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let text = ctx.query("nonce").ok_or(Code::BadQuery)?;
    let nonce = Nonce::try_from(text.as_str()).map_err(|_| Code::BadQuery)?;
    let gate = ctx.shared.site.gate().ok_or(Code::NotFound)?;
    let proof = gate.loopback().prove(&nonce);
    Ok(Reply::with_body(
        StatusCode::OK,
        "text/plain; charset=utf-8",
        proof,
    ))
}
