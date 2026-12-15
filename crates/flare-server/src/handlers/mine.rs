//! `GET /mine` on the hosted site: the Shared by me page of artboards 01
//! to 07 of the signed Flare page mockups, for a signed-in owner. It lists
//! the flares the owner shared, newest first by the time each was first
//! shared, 50 to a page. `?after=<cursor>` shows the page after a share
//! cursor of the owner's own list, the cursor `GET /api/shares?scope=mine`
//! also issues. The server draws the whole page, and its one script is the
//! menus entry, which closes the header's menus with Escape and when focus
//! leaves them.
//!
//! A query other than one `after` value, or a cursor that is malformed or
//! was issued for the shared-with-me list, gets the out-of-date page with a
//! link to the first page, before any store call. A share store that does
//! not answer gets the retry page naming the same URL. A signed-in person
//! with no person of the deployment's kind owns no flare and gets the
//! not-found page. A site without the share API has no Shared by me page.

use super::Ctx;
use crate::appearance::Look;
use crate::assets;
use crate::auth::Admitted;
use crate::docs::escape;
use crate::header::header;
use crate::problem::{Code, Help, Problem};
use crate::reading::{date, script_tags};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{Owned, OwnedRefusal, OwnedRow};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::StatusCode;

/// The rules for Shared by me, which docs.rs appends to the stylesheet.
pub(crate) const CSS: &str = r#"
/* Shared by me (Flare page mockups, artboards 01 to 07) */
body.mine { background: var(--app); color: var(--fg); font-family: var(--font-body); font-size: 14px; line-height: 1.45; }
.mine *, .mine *::before, .mine *::after { box-sizing: border-box; }
.mine :is(h1, p, pre) { margin: 0; }
.mine .narrow { max-width: 900px; width: 100%; margin-inline: auto; display: flex; flex-direction: column; gap: 16px; min-width: 0; }
.mine .page-head { display: flex; flex-direction: column; gap: 4px; }
.mine .page-head h1 { font-size: 22px; line-height: 1.25; font-weight: 600; text-wrap: balance; }
.mine .muted { color: var(--muted); }
.mine .list { background: var(--card); border: 1px solid var(--line); border-radius: var(--radius); display: flex; flex-direction: column; min-width: 0; margin: 0; padding: 0; list-style: none; }
.mine .item { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 4px 12px; align-items: start; padding: 12px 16px; border-bottom: 1px solid var(--line-soft); }
.mine .item:last-child { border-bottom: 0; }
.mine .item-main { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
body.mine .item-title { font-size: 15px; font-weight: 500; color: var(--fg); overflow-wrap: anywhere; text-decoration: none; }
body.mine .item-title:hover { text-decoration: underline; }
.mine .item-meta { font-size: 13px; color: var(--muted); display: flex; gap: 4px 10px; flex-wrap: wrap; align-items: center; }
.mine .item-side { font-size: 12px; color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums; padding-top: 2px; }
.mine .chip { display: inline-flex; align-items: center; gap: 6px; border: 1px solid var(--line); border-radius: var(--radius); padding: 2px 8px; font-size: 12px; background: var(--card); white-space: nowrap; color: var(--fg); }
body.mine .ghost { background: var(--card); border: 1px solid var(--line-strong); border-radius: var(--radius); padding: 0 12px; min-height: 32px; font: 13px var(--font-body); color: var(--fg); white-space: nowrap; display: inline-flex; align-items: center; text-decoration: none; }
body.mine .ghost:hover { border-color: var(--accent); }
.mine .more { align-self: flex-start; }
.mine pre.cmd { background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--radius); padding: 10px 12px; font: 13px/1.5 var(--font-mono); overflow-x: auto; white-space: pre; }
.mine a:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
@media (max-width: 640px) {
  .mine .item { grid-template-columns: minmax(0, 1fr); }
  .mine .item-side { padding-top: 0; }
}
"#;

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

/// The Shared by me page for `reader`, drawn with `look`, whose appearance
/// menu returns to `back`, loading the menus entry script `menus` when the
/// build embedded one.
fn document(
    look: &Look<'_>,
    reader: &str,
    owned: &Owned,
    (back, menus): (&str, Option<&str>),
) -> String {
    let files: Vec<&str> = menus.into_iter().collect();
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare mine\">\n{header}<main class=\"screen\">\n<div class=\"narrow\">{body}</div>\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head("Shared by me"),
        script = script_tags(&files),
        header = header(look, reader, NAV, back),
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
            return Err(Problem::with_help(
                Code::SharesUnavailable,
                Help::Retry(ctx.back()),
            ));
        }
    };
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let back = ctx.back();
    let menus = assets::menus_entry();
    let reply = Reply::html(
        StatusCode::OK,
        document(&ctx.look(), &reader, &owned, (&back, menus)),
    );
    Ok(if menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    })
}

#[cfg(test)]
mod tests;
