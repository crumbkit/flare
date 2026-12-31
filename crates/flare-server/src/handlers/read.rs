//! `GET /s/<id>` on the hosted site: the reading page of a Markdown share
//! for a signed-in reader that `Shares::open` admits. `?version=<n>` shows
//! an older version. A missing share, a refused share and a missing version
//! give the same not-found page, except that a deployment that turns access
//! requests on shows a person with no standing in a share that exists the
//! no-access page of `access.rs`.
//!
//! The Markdown and its diagrams are rendered on a blocking thread, as the
//! comparison page renders its comparison, so the request's deadline,
//! [`Limits::request_time`](crate::Limits), bounds a slow render: the page
//! answers 503 `server::deadline`, and the render goes on to its end on its
//! thread within the limits of `flare_render::article`. A panic in the
//! render is logged as an error and answers 500 `server::fault`, as a
//! panic in a handler does. [`render`] is the render that the document
//! route also calls.

use super::Ctx;
use super::access;
use crate::assets;
use crate::auth::Admitted;
use crate::content::Claims;
use crate::frame;
use crate::problem::{Code, Help, Problem};
use crate::reading;
use crate::reply::Reply;
use crate::sharing::{ReadRefusal, Reading};
use crate::sign_in::HostedSignIn;
use crate::tasks;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{ShareId, ShareVersion};
use flare_render::{Article, ImageSources};
use http::StatusCode;
use std::time::UNIX_EPOCH;

/// The reading page of share `id`.
pub(crate) async fn page<K, H>(
    ctx: &Ctx<'_, K, H>,
    admitted: &Admitted,
    id: &str,
) -> Result<Reply, Problem>
where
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
    if reading.html {
        return framed(ctx, admitted, &reading).await;
    }
    let rendered = render(reading.markdown.clone(), reading.images.clone()).await;
    let article = rendered.map_err(|unrendered| match unrendered {
        Unrendered::Panicked => Code::Fault,
        Unrendered::TooLarge => Code::CannotRender,
    })?;
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let entries = reading::Entries {
        reading: assets::entry(),
        comments: assets::comments_entry(),
        seen: assets::seen_entry(),
        sharing: assets::sharing_entry(),
        menus: assets::menus_entry(),
    };
    let document = reading::document((&ctx.look(), &reading), &reader, &article, entries);
    let reply = Reply::html(StatusCode::OK, document);
    Ok(if reading::loads_script(&reading, &article, entries) {
        reply.with_scripts()
    } else {
        reply
    })
}

/// Why a Markdown version has no rendered HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unrendered {
    /// The render panicked; the panic is logged as an error.
    Panicked,
    /// The HTML would be larger than 4 MiB.
    TooLarge,
}

/// Renders `markdown`, whose images load from `images`, on a blocking
/// thread. The reading page and `GET /api/shares/{id}/document` both take
/// their HTML from this function, so the two hold the same document.
pub(super) async fn render(markdown: String, images: ImageSources) -> Result<Article, Unrendered> {
    let Some(rendered) = tasks::blocking(move || flare_render::article(&markdown, &images)).await
    else {
        tracing::error!("a document's render panicked; answered 500");
        return Err(Unrendered::Panicked);
    };
    rendered.map_err(|_| Unrendered::TooLarge)
}

/// The reading page of an uploaded HTML share: a view link for the reader,
/// minted for ten minutes, in a frame from the content host. Only this page
/// may frame the content host's origin. A site with no content host answers
/// a share that it should not hold with the not-found page.
async fn framed<K, H>(
    ctx: &Ctx<'_, K, H>,
    admitted: &Admitted,
    reading: &Reading,
) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let host = ctx.shared.content.as_ref().ok_or(Code::ShareNotFound)?;
    // The reading holds the id and the number that the share store gave,
    // so both parse; a value that did not would name no share.
    let claims = Claims {
        share: ShareId::try_from(reading.id.as_str()).map_err(|_| Code::ShareNotFound)?,
        version: ShareVersion::try_from(reading.version).map_err(|_| Code::ShareNotFound)?,
        viewer: admitted.principal.clone(),
    };
    let now = ctx
        .shared
        .clock
        .wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let token = host
        .mint(&claims, now)
        .await
        .map_err(|_| Code::SharesUnavailable)?;
    let src = format!("{}/v/{token}", host.origin().as_str());
    let frame = frame::uploaded(&src, reading.version, reading.published);
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let entries = reading::Entries {
        reading: None,
        comments: assets::comments_entry(),
        seen: assets::seen_entry(),
        sharing: assets::sharing_entry(),
        menus: assets::menus_entry(),
    };
    let document = reading::framed_document((&ctx.look(), reading), &reader, &frame, entries);
    let reply =
        Reply::html(StatusCode::OK, document).with_frame_src(host.origin().as_str().to_owned());
    Ok(if entries.comments.is_some() {
        reply.with_scripts()
    } else {
        reply
    })
}
