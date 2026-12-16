//! `GET /api/shares/{id}/document`: one version of a share rendered for a
//! browser, for a caller who may open it. It answers the HTML that the
//! reading page holds, or the address of an uploaded HTML file on the
//! content host, which is all that a client needs to show a share.

use super::super::Ctx;
use super::query::version;
use super::timestamp;
use crate::content::Claims;
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{Api, Refusal, Rendered, rendered};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::{ApiCode, DocumentBody, RenderedDocument};
use flare_core::{PageStore, Principal, RecordStore};
use http::StatusCode;

/// The rendered document of share `id` for `who`, at the version that the
/// query names or at the latest.
pub(super) async fn serve<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    api: &dyn Api,
    who: &Principal,
    id: &str,
) -> Result<Reply, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let opening = api.document(who, id, version(ctx)?).await?;
    let claims = Claims {
        share: id.to_owned(),
        version: opening.version,
        viewer: who.clone(),
    };
    let host = ctx.shared.content.as_ref();
    let shown = rendered(&opening.source, &claims, host, timestamp(ctx))
        .await
        .map_err(ApiCode::from)?;
    let answer = RenderedDocument {
        share: claims.share,
        title: opening.title,
        version: opening.version,
        latest: opening.latest,
        cursor: opening.head,
        document: match shown {
            Rendered::Markdown(article) => DocumentBody::Markdown {
                html: article.html().as_str().to_owned(),
            },
            Rendered::Html { frame } => DocumentBody::Html { frame },
        },
    };
    let body = serde_json::to_string(&answer).map_err(|_| ApiCode::SharesUnavailable)?;
    Ok(Reply::with_body(StatusCode::OK, "application/json", body))
}
