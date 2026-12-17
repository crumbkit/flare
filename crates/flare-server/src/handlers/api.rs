//! The share API's routes on the hosted site, and `/cli/login`, whose
//! confirmation page hands a signed-in browser's login code to the `flare`
//! command.
//!
//! Every `/api/` route but the code exchange takes a bearer token. The
//! routes whose row in the route table (routes/table.rs) needs
//! `Need::TokenOrCookie` also take the session cookie when the request has
//! no Authorization header, after `hosted::check` has required the headers
//! that a page of this site sends. No other `/api/` path reads a cookie, so a page on another site
//! cannot make a browser act through them. A token that is not a flare
//! token goes to the deployment's authenticator, which may accept bearer
//! tokens of its own.
//! Every refusal of an `/api/` path is an RFC 9457 problem document whose
//! code is an [`ApiCode`], the refusals that `app.rs` and `handlers.rs`
//! answer before or around a route included.

use super::Ctx;
use super::edit::{Senders, read_body};
use crate::metrics::Event;
use crate::problem::{Code, Problem, document_reply};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{Api, Call, Refusal, search_call};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::{ApiCode, ExchangeRequest, ProblemDocument};
use flare_core::{Credential, PageStore, RecordStore, Timestamp};
use http::StatusCode;
use hyper::body::Incoming;
use serde::de::DeserializeOwned;
use std::time::UNIX_EPOCH;

mod caller;
mod file;
mod login;
mod multipart;
mod query;
mod reads;
mod upload;

use caller::caller;
pub(super) use caller::token_holder;
pub(crate) use login::CLI_LOGIN_CSS;
use login::{cli_answer, cli_login};
use query::{every, flag, number, version};

/// The share API's routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApiRoute {
    /// `POST /api/shares`.
    CreateShare,
    /// `GET /api/shares`.
    ListShares,
    /// `GET /api/shares/{id}`, with `?version=n` for a version other than
    /// the latest.
    OpenShare,
    /// `POST /api/shares/{id}/versions`.
    PublishVersion,
    /// `GET /api/shares/{id}/versions/{n}/files/{file}`.
    ShareFile,
    /// `POST /api/grants/{id}`.
    Grant,
    /// `GET /api/grants/{id}`.
    ListGrants,
    /// `DELETE /api/grants/{id}`.
    RevokeGrants,
    /// `POST /api/teams`.
    CreateTeam,
    /// `GET /api/teams`.
    ListTeams,
    /// `GET /api/teams/{name}`.
    ShowTeam,
    /// `DELETE /api/teams/{name}`.
    DeleteTeam,
    /// `PUT /api/teams/{name}/owner`.
    TransferTeam,
    /// `POST /api/teams/{name}/members`.
    AddMembers,
    /// `DELETE /api/teams/{name}/members`.
    RemoveMembers,
    /// `GET /api/shares/{id}/responses`.
    Responses,
    /// `GET /api/activity`.
    Activity,
    /// `GET /api/comments`.
    Comments,
    /// `POST /api/comments`.
    PostComment,
    /// `PATCH /api/comments/{id}`.
    EditComment,
    /// `DELETE /api/comments/{id}`.
    DeleteComment,
    /// `GET /api/cursors/{name}`.
    Cursor,
    /// `PUT /api/cursors/{name}`.
    SaveCursor,
    /// `POST /api/tokens/exchange`.
    Exchange,
    /// `DELETE /api/tokens/{id}`.
    RevokeToken,
    /// `GET /cli/login`.
    CliLogin,
    /// `POST /cli/login`, the confirmation page's form.
    CliAnswer,
    /// `GET /api/search`.
    Search,
    /// `GET /api/search/fields`.
    SearchFields,
    /// `GET /api/inbox`.
    Inbox,
    /// `PUT /api/seen/{id}`.
    Seen,
    /// `GET /api/recipients`, with `q` and `limit`.
    Recipients,
    /// `DELETE /api/recipients/{person}`.
    ForgetRecipient,
    /// `GET /api/access-requests`.
    AccessRequests,
}

/// The most entries a share list holds, and its default.
const MAX_LIST: usize = 500;
const DEFAULT_LIST: usize = 50;

/// The problem document of `refusal` as a reply.
fn refused(refusal: Refusal, origin: &str) -> Reply {
    let mut document = ProblemDocument::new(refusal.code, origin);
    if let Some(detail) = refusal.detail {
        document = document.with_detail(detail);
    }
    if let Some(share) = refusal.share {
        document = document.with_flare(share);
    }
    document_reply(&document.with_errors(refusal.errors))
}

/// The server's wall-clock time as a [`Timestamp`].
fn timestamp<P, R, S, K: OidcClock, H: HostedSignIn<K>>(ctx: &Ctx<'_, P, R, S, K, H>) -> Timestamp {
    let seconds = ctx
        .shared
        .clock
        .wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    Timestamp::from_secs(seconds)
}

/// Reads and parses a JSON body.
pub(super) async fn body_of<T, P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    body: Incoming,
    senders: Senders,
) -> Result<Result<T, Refusal>, Problem>
where
    T: DeserializeOwned,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let bytes = read_body(ctx, body, senders).await?;
    Ok(serde_json::from_slice(&bytes).map_err(|error| Refusal {
        code: ApiCode::BadBody,
        detail: Some(format!("line {}, column {}", error.line(), error.column())),
        share: None,
        errors: Vec::new(),
    }))
}

/// Answers one route of the share API, and counts its token event from
/// the final answer's status.
pub(crate) async fn handle<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    route: ApiRoute,
    name: &str,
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
    let Some(api) = ctx.shared.sharing.as_deref() else {
        return Err(Code::NotFound.into());
    };
    let reply = answer(ctx, api, route, name, credential, body)
        .await
        .unwrap_or_else(|problem| ctx.shared.refuse(ctx.uri.path(), ctx.headers, &problem));
    if let Some(event) = token_event(route, reply.status()) {
        ctx.shared.count(event);
    }
    Ok(reply)
}

/// The token event an answer of `route` with `status` counts: an exchange
/// that answered 2xx traded a code, one that answered 4xx refused it, and
/// any other `/api/` route that answered 401 refused the request's
/// credential. A 5xx, such as a token store that is down, counts nothing.
fn token_event(route: ApiRoute, status: StatusCode) -> Option<Event> {
    match route {
        ApiRoute::Exchange if status.is_success() => Some(Event::TokenExchanged),
        ApiRoute::Exchange if status.is_client_error() => Some(Event::TokenRefused),
        ApiRoute::Exchange | ApiRoute::CliLogin | ApiRoute::CliAnswer => None,
        _ => (status == StatusCode::UNAUTHORIZED).then_some(Event::TokenRefused),
    }
}

/// The answer of one route of the share API from `api`.
async fn answer<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    api: &dyn Api,
    route: ApiRoute,
    name: &str,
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
    let origin = ctx
        .shared
        .site
        .origin()
        .map_or("", |origin| origin.as_str());
    let now = timestamp(ctx);
    let answer = match route {
        ApiRoute::CliLogin => {
            return Ok(cli_login(ctx, credential.as_ref(), now)
                .await
                .unwrap_or_else(|refusal| refused(refusal, origin)));
        }
        ApiRoute::CliAnswer => {
            return cli_answer(ctx, api, credential.as_ref(), body, now).await;
        }
        ApiRoute::Exchange => {
            match body_of::<ExchangeRequest, _, _, _, _, _>(ctx, body, Senders::Anyone).await? {
                Ok(request) => api.exchange(request, now).await,
                Err(refusal) => Err(refusal),
            }
        }
        ApiRoute::ShareFile => {
            let served = match caller(ctx, api, credential.as_ref(), now).await {
                Ok(who) => file::serve(api, &who, name).await,
                Err(refusal) => Err(refusal),
            };
            return Ok(served.unwrap_or_else(|refusal| refused(refusal, origin)));
        }
        _ => match caller(ctx, api, credential.as_ref(), now).await {
            Err(refusal) => Err(refusal),
            Ok(who) => {
                let answer = match upload::boundary_of(ctx, route) {
                    Some(boundary) => {
                        upload::run(ctx, api, &who, (route, name), &boundary, body, now).await?
                    }
                    None => match call(ctx, route, name, body).await? {
                        Ok(call) => api.run(&who, call, now).await,
                        Err(refusal) => Err(refusal),
                    },
                };
                if route == ApiRoute::CreateShare && answer.is_ok() {
                    ctx.shared.count(Event::ShareCreated);
                }
                answer
            }
        },
    };
    Ok(match answer {
        Ok((status, body)) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            match body {
                Some(body) => Reply::with_body(status, "application/json", body),
                None => Reply::empty(status),
            }
        }
        Err(refusal) => refused(refusal, origin),
    })
}

/// Parses an authenticated route's request.
async fn call<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    route: ApiRoute,
    name: &str,
    body: Incoming,
) -> Result<Result<Call, Refusal>, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    Ok(match route {
        ApiRoute::CreateShare => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(Call::Create),
        ApiRoute::PublishVersion => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::Publish(name.to_owned(), request)),
        ApiRoute::Grant => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::Grant(name.to_owned(), request)),
        ApiRoute::RevokeGrants => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::RevokeGrants(name.to_owned(), request)),
        ApiRoute::CreateTeam => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(Call::CreateTeam),
        ApiRoute::AddMembers => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::AddMembers(name.to_owned(), request)),
        ApiRoute::RemoveMembers => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::RemoveMembers(name.to_owned(), request)),
        ApiRoute::ListGrants => Ok(Call::ListGrants(name.to_owned())),
        ApiRoute::ListTeams => Ok(Call::ListTeams),
        ApiRoute::ShowTeam => Ok(Call::ShowTeam(name.to_owned())),
        ApiRoute::DeleteTeam => Ok(Call::DeleteTeam(name.to_owned())),
        ApiRoute::TransferTeam => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::TransferTeam(name.to_owned(), request)),
        ApiRoute::OpenShare => version(ctx).map(|number| Call::Open(name.to_owned(), number)),
        ApiRoute::RevokeToken => Ok(Call::Revoke(name.to_owned())),
        ApiRoute::ListShares => reads::list(ctx),
        ApiRoute::Activity => reads::activity(ctx),
        ApiRoute::Responses => reads::responses(ctx, name),
        ApiRoute::Comments => ctx
            .query("flare")
            .map(Call::Comments)
            .ok_or_else(|| ApiCode::BadQuery.into()),
        ApiRoute::PostComment => body_of(ctx, body, Senders::SignedIn).await?.map(Call::Post),
        ApiRoute::EditComment => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::Edit(name.to_owned(), request)),
        ApiRoute::DeleteComment => Ok(Call::Delete(name.to_owned())),
        ApiRoute::Cursor => Ok(Call::Cursor(name.to_owned())),
        ApiRoute::SaveCursor => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|request| Call::SaveCursor(name.to_owned(), request)),
        ApiRoute::Search => flag(ctx, "everyone").and_then(|everyone| {
            number(ctx, MAX_LIST, DEFAULT_LIST)
                .and_then(|limit| search_call(every(ctx.uri, "q"), limit, everyone))
        }),
        ApiRoute::SearchFields => Ok(Call::SearchFields),
        ApiRoute::Inbox => Ok(Call::Inbox),
        ApiRoute::AccessRequests => Ok(Call::AccessRequests),
        ApiRoute::Seen => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(|marker| Call::Seen(name.to_owned(), marker)),
        ApiRoute::Recipients => reads::recipients(ctx),
        ApiRoute::ForgetRecipient => Ok(Call::Forget(name.to_owned())),
        ApiRoute::Exchange | ApiRoute::CliLogin | ApiRoute::CliAnswer | ApiRoute::ShareFile => {
            Err(ApiCode::BadQuery.into())
        }
    })
}
