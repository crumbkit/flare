//! `GET /api/shares/{id}/document`: one version of a share, for a caller
//! who may open it, rendered as the reading page shows it. A Markdown
//! version answers the HTML that the page holds, from the same render on
//! a blocking thread. An uploaded HTML version answers only its format,
//! because only the content host serves the file, to the reading page's
//! frame. Every reader whom the page refuses gets the 404 of a missing
//! share, on a site that shows the no-access page too.

use super::super::Ctx;
use super::super::read::{Unrendered, render};
use super::query::version;
use crate::reply::Reply;
use crate::sharing::{Api, ReadRefusal, Refusal, Source, share_id};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::{ApiCode, DocumentBody, RenderedDocument};
use flare_core::Principal;
use http::StatusCode;

/// The rendered document of share `name` for `who`, at the version that
/// the query names or at the latest.
pub(super) async fn serve<K, H>(
    ctx: &Ctx<'_, K, H>,
    api: &dyn Api,
    who: &Principal,
    name: &str,
) -> Result<Reply, Refusal>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let id = share_id(name)?;
    let number = version(ctx)?;
    let document = api
        .document(who, &id, number)
        .await
        .map_err(|refusal| match refusal {
            ReadRefusal::Unavailable => ApiCode::SharesUnavailable,
            ReadRefusal::NotFound | ReadRefusal::NoAccess(_) => ApiCode::ShareNotFound,
        })?;
    let body = match document.source().ok_or(ApiCode::ShareNotFound)? {
        Source::Markdown { text, images } => {
            let article = render(text, images)
                .await
                .map_err(|unrendered| match unrendered {
                    Unrendered::Panicked => ApiCode::ServerFault,
                    Unrendered::TooLarge => ApiCode::DocumentTooLarge,
                })?;
            DocumentBody::Markdown {
                html: article.html().as_str().to_owned(),
            }
        }
        Source::Html => DocumentBody::Html {},
    };
    let answer = RenderedDocument {
        share: document.id.as_str().to_owned(),
        title: document.title().to_owned(),
        version: document.version().get(),
        latest: document.latest().get(),
        cursor: document.head,
        document: body,
    };
    let text = serde_json::to_string(&answer).map_err(|_| ApiCode::ServerFault)?;
    Ok(Reply::with_body(StatusCode::OK, "application/json", text))
}
