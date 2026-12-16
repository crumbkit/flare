//! `GET /s/<id>` on the hosted site: the reading page of a share for a
//! signed-in reader that `Sharing::opened` admits. A Markdown version shows
//! as its rendered document, and an uploaded HTML file in a frame whose
//! address holds a view token that lasts ten minutes. `?version=<n>` shows
//! an older version. A missing share, a refused share and a missing version
//! give the same not-found page, except that a deployment that turns access
//! requests on shows a person with no standing in a share that exists the
//! no-access page of `access.rs`.

use super::Ctx;
use super::access;
use crate::assets;
use crate::auth::Admitted;
use crate::content::Claims;
use crate::frame;
use crate::problem::{Code, Help, Problem};
use crate::reading;
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{ReadRefusal, Rendered, rendered};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::StatusCode;

/// The reading page of share `id`.
pub(crate) async fn page<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    admitted: &Admitted,
    id: &str,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let api = ctx.shared.sharing.as_deref().ok_or(Code::NotFound)?;
    let version = ctx.query("version");
    if ctx.uri.query().is_some_and(|query| !query.is_empty()) && version.is_none() {
        return Err(Code::ShareNotFound.into());
    }
    let now = access::now(ctx);
    let reading = match api
        .read(&admitted.principal, id, version.as_deref(), now)
        .await
    {
        Ok(reading) => reading,
        Err(ReadRefusal::NotFound) => return Err(Code::ShareNotFound.into()),
        Err(ReadRefusal::NoAccess(asked)) => {
            let gate = asked.map_or(access::Gate::Ask, access::Gate::Asked);
            return Ok(access::reply(
                &ctx.look(),
                &access::reader(admitted),
                id,
                gate,
            ));
        }
        Err(ReadRefusal::Unavailable) => {
            let again = ctx
                .uri
                .path_and_query()
                .map_or_else(|| ctx.uri.path().to_owned(), ToString::to_string);
            return Err(Problem::with_help(
                Code::SharesUnavailable,
                Help::Retry(again),
            ));
        }
    };
    let claims = Claims {
        share: reading.id.clone(),
        version: reading.version,
        viewer: admitted.principal.clone(),
    };
    let host = ctx.shared.content.as_ref();
    let shown = rendered(&reading.source, &claims, host, now)
        .await
        .map_err(Code::from)?;
    let reader = access::reader(admitted);
    let entries = reading::Entries {
        reading: assets::entry(),
        comments: assets::comments_entry(),
        seen: assets::seen_entry(),
        sharing: assets::sharing_entry(),
        menus: assets::menus_entry(),
    };
    let look = ctx.look();
    let (reply, scripts) = match &shown {
        Rendered::Markdown(article) => (
            Reply::html(
                StatusCode::OK,
                reading::document((&look, &reading), &reader, article, entries),
            ),
            reading::loads_script(&reading, article, entries),
        ),
        Rendered::Html { frame } => {
            let (date, _) = reading::date(reading.published);
            let caption = format!("Version {}, {date}", reading.version);
            let frame = frame::uploaded(frame, &caption);
            let page = reading::framed_document((&look, &reading), &reader, &frame, entries);
            let reply = Reply::html(StatusCode::OK, page);
            // Only this page may frame the content host's origin.
            let reply = match host {
                Some(host) => reply.with_frame_src(host.origin().as_str().to_owned()),
                None => reply,
            };
            (reply, entries.comments.is_some())
        }
    };
    Ok(if scripts { reply.with_scripts() } else { reply })
}
