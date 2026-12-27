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
//! A flare token whose owner the admit rule does not list is refused on
//! every route but one: `DELETE /api/tokens/<id>` with that same token's
//! id revokes it, so a person who leaves the rule can still end the
//! credential they hold. It reaches nothing else.
//! Every refusal of an `/api/` path is an RFC 9457 problem document whose
//! code is an [`ApiCode`], the refusals that `app.rs` and `handlers.rs`
//! answer before or around a route included.

use super::Ctx;
use super::body::{Senders, read_body};
use crate::metrics::{Event, Limit};
use crate::problem::{Code, Problem, document_reply};
use crate::reply::Reply;
use crate::sharing::{
    Answer, Api, Call, Refusal, comment_id, cursor_name, search_call, share_id, team_name, token_id,
};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::{ApiCode, ExchangeRequest, ProblemDocument};
use flare_core::{Credential, Timestamp};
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

pub(super) use caller::token_holder;
use caller::{caller, own_revoke};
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
    if let Some(recipient) = refusal.recipient {
        document = document.with_recipient(recipient);
    }
    let document = document
        .with_errors(refusal.errors)
        .with_changed(refusal.changed);
    document_reply(&document)
}

/// The server's wall-clock time as a [`Timestamp`].
fn timestamp<K: OidcClock, H: HostedSignIn<K>>(ctx: &Ctx<'_, K, H>) -> Timestamp {
    let seconds = ctx
        .shared
        .clock
        .wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    Timestamp::from_secs(seconds)
}

/// Reads and parses a JSON body.
pub(super) async fn body_of<T, K, H>(
    ctx: &Ctx<'_, K, H>,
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
        changed: Vec::new(),
        recipient: None,
    }))
}

/// Answers one route of the share API, and counts its token event from
/// the final answer's status.
pub(crate) async fn handle<K, H>(
    ctx: &Ctx<'_, K, H>,
    route: ApiRoute,
    name: &str,
    credential: Option<Credential>,
    body: Incoming,
) -> Result<Reply, Problem>
where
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
async fn answer<K, H>(
    ctx: &Ctx<'_, K, H>,
    api: &dyn Api,
    route: ApiRoute,
    name: &str,
    credential: Option<Credential>,
    body: Incoming,
) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let origin = ctx.shared.site.origin().as_str();
    let now = timestamp(ctx);
    if route == ApiRoute::RevokeToken
        && let Some(own) = own_revoke(api, credential.as_ref(), name, now).await
    {
        return Ok(reply_of(own, origin));
    }
    let answer = match route {
        ApiRoute::CliLogin => {
            return Ok(cli_login(ctx, credential.as_ref(), now)
                .await
                .unwrap_or_else(|refusal| refused(refusal, origin)));
        }
        ApiRoute::CliAnswer => {
            return cli_answer(ctx, api, credential.as_ref(), body).await;
        }
        ApiRoute::Exchange => {
            match body_of::<ExchangeRequest, _, _>(ctx, body, Senders::Anyone).await? {
                // The time is read once the body has arrived, so a code is
                // judged by when its exchange can act, however slowly the
                // body came.
                Ok(request) => api.exchange(request, timestamp(ctx)).await,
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
                if let Err(refusal) = &answer
                    && refusal.code == ApiCode::TooManyYourComments
                {
                    ctx.shared.count(Event::LimitReached {
                        limit: Limit::Comments,
                    });
                }
                answer
            }
        },
    };
    Ok(reply_of(answer, origin))
}

/// The reply that carries `answer`.
fn reply_of(answer: Answer, origin: &str) -> Reply {
    match answer {
        Ok((status, body)) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            match body {
                Some(body) => Reply::with_body(status, "application/json", body),
                None => Reply::empty(status),
            }
        }
        Err(refusal) => refused(refusal, origin),
    }
}

/// Parses an authenticated route's request. The ids in the path and the
/// query are parsed here, once, each refused with the code its route has
/// always answered. A route that takes a body reads it first, so a
/// malformed body is refused as it was before ids were parsed here.
async fn call<K, H>(
    ctx: &Ctx<'_, K, H>,
    route: ApiRoute,
    name: &str,
    body: Incoming,
) -> Result<Result<Call, Refusal>, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let share = || share_id(name);
    let team = || team_name(name);
    Ok(match route {
        ApiRoute::CreateShare => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(Call::Create),
        ApiRoute::PublishVersion => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::Publish(share()?, request))),
        ApiRoute::Grant => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::Grant(share()?, request))),
        ApiRoute::RevokeGrants => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::RevokeGrants(share()?, request))),
        ApiRoute::CreateTeam => body_of(ctx, body, Senders::SignedIn)
            .await?
            .map(Call::CreateTeam),
        ApiRoute::AddMembers => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::AddMembers(team()?, request))),
        ApiRoute::RemoveMembers => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::RemoveMembers(team()?, request))),
        ApiRoute::ListGrants => share().map(Call::ListGrants),
        ApiRoute::ListTeams => Ok(Call::ListTeams),
        ApiRoute::ShowTeam => team().map(Call::ShowTeam),
        ApiRoute::DeleteTeam => team().map(Call::DeleteTeam),
        ApiRoute::TransferTeam => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::TransferTeam(team()?, request))),
        ApiRoute::OpenShare => version(ctx).and_then(|number| Ok(Call::Open(share()?, number))),
        ApiRoute::RevokeToken => token_id(name).map(Call::Revoke),
        ApiRoute::ListShares => reads::list(ctx),
        ApiRoute::Activity => reads::activity(ctx),
        ApiRoute::Responses => reads::responses(ctx, name),
        ApiRoute::Comments => ctx
            .query("flare")
            .ok_or_else(|| ApiCode::BadQuery.into())
            .and_then(|flare| share_id(&flare))
            .map(Call::Comments),
        ApiRoute::PostComment => body_of(ctx, body, Senders::SignedIn).await?.map(Call::Post),
        ApiRoute::EditComment => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::Edit(comment_id(name)?, request))),
        ApiRoute::DeleteComment => comment_id(name).map(Call::Delete),
        ApiRoute::Cursor => cursor_name(name).map(Call::Cursor),
        ApiRoute::SaveCursor => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|request| Ok(Call::SaveCursor(cursor_name(name)?, request))),
        ApiRoute::Search => flag(ctx, "everyone").and_then(|everyone| {
            number(ctx, MAX_LIST, DEFAULT_LIST)
                .and_then(|limit| search_call(every(ctx.uri, "q"), limit, everyone))
        }),
        ApiRoute::SearchFields => Ok(Call::SearchFields),
        ApiRoute::Inbox => Ok(Call::Inbox),
        ApiRoute::AccessRequests => Ok(Call::AccessRequests),
        ApiRoute::Seen => body_of(ctx, body, Senders::SignedIn)
            .await?
            .and_then(|marker| Ok(Call::Seen(share()?, marker))),
        ApiRoute::Recipients => reads::recipients(ctx),
        ApiRoute::ForgetRecipient => Ok(Call::Forget(name.to_owned())),
        ApiRoute::Exchange | ApiRoute::CliLogin | ApiRoute::CliAnswer | ApiRoute::ShareFile => {
            Err(ApiCode::BadQuery.into())
        }
    })
}
