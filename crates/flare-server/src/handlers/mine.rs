//! `GET /mine` on the hosted site: the Shared by me page of artboards 01
//! to 07 of the signed Flare page mockups, for a signed-in owner. It lists
//! the flares the owner shared, newest first by the time each was first
//! shared, 50 to a page. `?after=<cursor>` shows the page after a share
//! cursor of the owner's own list, the cursor `GET /api/shares?scope=mine`
//! also issues. The server draws the whole page, and it loads no script.
//!
//! A query other than one `after` value, or a cursor that is malformed or
//! was issued for the shared-with-me list, gets the out-of-date page with a
//! link to the first page, before any store call. A share store that does
//! not answer gets the retry page naming the same URL. A signed-in person
//! with no person of the deployment's kind owns no flare and gets the
//! not-found page. A site without the share API has no Shared by me page.

use super::Ctx;
use crate::auth::Admitted;
use crate::docs::escape;
use crate::problem::{Code, Help, Problem};
use crate::reading::{date, header};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{Owned, OwnedRefusal, OwnedRow};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::StatusCode;

/// The header's links on this page, with Shared by me marked as the
/// current page.
const NAV: &str = "<a href=\"/inbox\">Inbox</a><a class=\"on\" href=\"/mine\" aria-current=\"page\">Shared by me</a>";

/// One row of the list.
fn row(row: &OwnedRow) -> String {
    let (shown, stamp) = date(row.shared);
    format!(
        "<li class=\"item\"><div class=\"item-main\"><a class=\"item-title\" href=\"/s/{id}\">{title}</a><div class=\"item-meta\"><span class=\"chip\">{format}</span><span>version {version}</span></div></div><div class=\"item-side\">first shared <time datetime=\"{stamp}\">{shown}</time></div></li>",
        id = escape(&row.id),
        title = escape(&row.title),
        format = if row.html { "HTML" } else { "Markdown" },
        version = row.version,
        stamp = escape(&stamp),
        shown = escape(&shown),
    )
}

/// What the page shows under its header: the heading with the count, the
/// list and the link to the next page, or, for an owner of no flare, the
/// heading, the empty message and the command that shares one.
fn body(owned: &Owned) -> String {
    if owned.total == 0 {
        return String::from(
            "<div class=\"page-head\"><h1>Shared by me</h1></div><p>You have not shared a flare yet.</p><pre class=\"cmd\">flare share &lt;file&gt; --with &lt;address&gt;</pre>",
        );
    }
    let noun = if owned.total == 1 { "flare" } else { "flares" };
    let list = if owned.rows.is_empty() {
        String::new()
    } else {
        let rows: String = owned.rows.iter().map(row).collect();
        format!("<ul class=\"list\" aria-label=\"Flares you shared\">{rows}</ul>")
    };
    let more = owned.next.as_deref().map_or_else(String::new, |cursor| {
        let encoded: String = form_urlencoded::byte_serialize(cursor.as_bytes()).collect();
        format!(
            "<a class=\"ghost more\" href=\"/mine?after={}\">Show the next 50</a>",
            escape(&encoded)
        )
    });
    format!(
        "<div class=\"page-head\"><h1>Shared by me</h1><span class=\"muted\">You have shared {total} {noun}.</span></div>{list}{more}",
        total = owned.total,
    )
}

/// The Shared by me page for `reader`.
fn document(reader: &str, owned: &Owned) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Shared by me - flare</title>\n<link rel=\"stylesheet\" href=\"/flare/style.css\">\n</head>\n<body class=\"flare mine\">\n{header}<main class=\"screen\">\n<div class=\"narrow\">{body}</div>\n</main>\n</body>\n</html>\n",
        header = header(reader, NAV),
        body = body(owned),
    )
}

/// The cursor the request's query names: `None` with no query, the one
/// `after` value, or the out-of-date page for any other query.
fn after<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Result<Option<String>, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let Some(query) = ctx.uri.query().filter(|query| !query.is_empty()) else {
        return Ok(None);
    };
    let only_after = form_urlencoded::parse(query.as_bytes()).all(|(key, _)| key == "after");
    match ctx.query("after") {
        Some(cursor) if only_after => Ok(Some(cursor)),
        _ => Err(stale()),
    }
}

/// The out-of-date page, with its link to the first page.
fn stale() -> Problem {
    Problem::with_help(Code::ListLinkStale, Help::SharedByMe)
}

/// The Shared by me page of the signed-in owner.
pub(super) async fn page<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    admitted: &Admitted,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let api = ctx.shared.sharing.as_deref().ok_or(Code::NotFound)?;
    let after = after(ctx)?;
    let owned = match api.owned(&admitted.principal, after.as_deref()).await {
        Ok(owned) => owned,
        Err(OwnedRefusal::BadCursor) => return Err(stale()),
        Err(OwnedRefusal::NotFound) => return Err(Code::NotFound.into()),
        Err(OwnedRefusal::Unavailable) => {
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
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    Ok(Reply::html(StatusCode::OK, document(&reader, &owned)))
}

#[cfg(test)]
mod tests;
