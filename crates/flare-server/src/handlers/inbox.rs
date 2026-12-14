//! `GET /inbox` on the hosted site: the Inbox page of artboard 05 of the
//! signed Flare mockup v2, for a signed-in reader. The server writes the
//! header, with the Inbox link marked as the current page beside the
//! Shared by me link, the heading and a loading line. The Inbox entry
//! script reads `GET /api/inbox` and draws the summary, the filters and
//! the rows in their place, and writes the count of new rows beside the
//! Inbox link. When that script never runs, a
//! line saying the Inbox did not load shows after ten seconds (the `.late`
//! rule in docs.rs). A site without the share API has no Inbox page.

use super::Ctx;
use crate::appearance::Look;
use crate::assets;
use crate::auth::Admitted;
use crate::header::header;
use crate::problem::{Code, Problem};
use crate::reading::script_tags;
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::StatusCode;

/// The links of the Inbox page's header: the Inbox link, which the script
/// gives its count of new rows, and the Shared by me link.
const NAV: &str = "<a class=\"on\" href=\"/inbox\" aria-current=\"page\">Inbox <span class=\"count\" hidden></span></a><a href=\"/mine\">Shared by me</a>";

/// The Inbox page for `reader`, drawn with `look`, loading the entry
/// scripts `entry` and `menus` when the build embedded them.
fn document(look: &Look<'_>, reader: &str, entry: Option<&str>, menus: Option<&str>) -> String {
    let files: Vec<&str> = entry.into_iter().chain(menus).collect();
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare inbox\">\n{header}<main class=\"screen\" id=\"inbox\">\n<div class=\"narrow\"><div class=\"page-head\"><h1>Inbox</h1><span class=\"muted status\">Loading the Inbox</span></div><p class=\"late\">The Inbox did not load. Reload the page to try again.</p></div>\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head("Inbox"),
        script = script_tags(&files),
        header = header(look, reader, NAV, "/inbox"),
    )
}

/// The Inbox page of the signed-in reader.
pub(super) fn page<P, R, S, K, H>(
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
    ctx.shared.sharing.as_deref().ok_or(Code::NotFound)?;
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let entry = assets::inbox_entry();
    let menus = assets::menus_entry();
    let reply = Reply::html(StatusCode::OK, document(&ctx.look(), &reader, entry, menus));
    Ok(if entry.is_some() || menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    })
}

#[cfg(test)]
mod tests;
