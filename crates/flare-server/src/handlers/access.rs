//! The no-access page of artboards 16 to 19 of the signed Flare page
//! mockups, and `POST /s/<id>/access`, which its button posts.
//!
//! On a deployment that turns access requests on, a signed-in person who
//! opens `/s/<id>` of a flare that exists, and who has no standing in it,
//! gets this page in place of the not-found page. It shows no title and no
//! owner. Before a request it holds the "Ask the owner for access" button;
//! while the person's request lives it says on which date the request was
//! sent, and holds no button. The server draws the whole page. It loads
//! only the header menus' script, when the build embedded it, so its menus
//! close on Escape and when focus leaves them; without the script they
//! still open and close as `<details>` elements.
//!
//! The button posts a same-origin form, which `hosted::check` admits only
//! with the site's exact Origin and `Sec-Fetch-Site: same-origin`, so a page
//! on another site cannot post it. The route answers 303 back to `/s/<id>`
//! once the request is stored or was already held, the not-found page when
//! the deployment does not turn requests on, the flare is missing or the
//! caller can open it, the no-access page with a try-again message when a
//! store did not answer, and the no-access page with an ask-tomorrow
//! message and no button, status 429, when the person already made
//! [`MAX_NEW_REQUESTS_PER_DAY`] new requests that UTC day.

use super::Ctx;
use crate::appearance::Look;
use crate::assets;
use crate::auth::Admitted;
use crate::docs::escape;
use crate::header::header;
use crate::metrics::{Event, Limit};
use crate::problem::{Code, Problem};
use crate::reading::script_tags;
use crate::reply::Reply;
use crate::sharing::{AskRefusal, Asking};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{MAX_NEW_REQUESTS_PER_DAY, Timestamp};
use http::StatusCode;
use std::time::UNIX_EPOCH;

/// The rules of the no-access page and of the owner's "Asked for access"
/// line, which the server's stylesheet ends with.
pub(crate) const ACCESS_CSS: &str = r#"
/* Ask for access (Flare page mockups, artboards 16 to 21) */
body.access { background: var(--app); color: var(--fg); font-family: var(--font-body); font-size: 14px; line-height: 1.45; }
.access *, .access *::before, .access *::after { box-sizing: border-box; }
.access :is(h1, p) { margin: 0; }
.gate { max-width: 520px; width: 100%; margin: 24px auto; background: var(--card); border: 1px solid var(--line); border-radius: var(--radius); padding: 24px; display: flex; flex-direction: column; gap: 12px; }
.gate h1 { font-size: 20px; line-height: 1.25; font-weight: 600; text-wrap: balance; }
.gate p { font-size: 14px; }
.gate form { margin: 0; }
.gate .btn { background: var(--accent); color: var(--on-accent); border: 0; border-radius: var(--radius); padding: 0 16px; min-height: 36px; font: 500 14px var(--font-body); white-space: nowrap; cursor: pointer; }
.gate .btn:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.gate .msg { display: block; border-radius: var(--radius); padding: 8px 12px; font-size: 13px; }
.gate .msg.good { background: var(--green-tint); color: var(--green-ink); }
.gate .msg.bad { background: var(--red-tint); color: var(--red-ink); }
.share-meta .asked { background: var(--accent-tint); color: var(--accent-ink); border-radius: var(--radius); padding: 8px 12px; font-size: 13px; display: flex; flex-wrap: wrap; gap: 4px 8px; }
.share-meta .asked b { color: inherit; }
"#;

/// The header's links to the Inbox and Shared by me.
pub(crate) const NAV: &str = "<a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a>";

/// The months, as the page names them in full.
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// What the no-access page says under its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    /// No live request: the button.
    Ask,
    /// A live request made at this many seconds since 1970: its date.
    Asked(u64),
    /// The ask did not reach a store: the try-again message and the button.
    Failed,
    /// The person made the most new requests one person makes in one UTC
    /// day: the ask-tomorrow message and no button.
    Limit,
}

/// The date of `seconds` since 1970, such as "13 December 2026", and as an
/// RFC 3339 time.
pub(crate) fn long_date(seconds: u64) -> (String, String) {
    let stamp = flare_contract::utc(seconds);
    let mut parts = stamp.get(..10).unwrap_or_default().split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return (stamp.clone(), stamp);
    };
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month.wrapping_sub(1)))
        .copied()
        .unwrap_or(month);
    let day = day.trim_start_matches('0');
    (format!("{day} {month} {year}"), stamp)
}

/// The no-access page of share `id` for `reader`, drawn with `look`,
/// loading the menus entry script `menus` when the build embedded one. Its
/// appearance menu returns to the share's link.
pub(crate) fn document(
    look: &Look<'_>,
    reader: &str,
    id: &str,
    gate: Gate,
    menus: Option<&str>,
) -> String {
    let button = format!(
        "<form action=\"/s/{id}/access\" method=\"post\"><button class=\"btn\" type=\"submit\">Ask the owner for access</button></form>",
        id = escape(id),
    );
    let under = match gate {
        Gate::Ask => button,
        Gate::Asked(seconds) => {
            let (shown, stamp) = long_date(seconds);
            format!(
                "<p class=\"msg good\" role=\"status\">Your request for access was sent on <time datetime=\"{stamp}\">{shown}</time>.</p>",
                stamp = escape(&stamp),
                shown = escape(&shown),
            )
        }
        Gate::Failed => format!(
            "<p class=\"msg bad\" role=\"alert\">Your request may not have been sent. Try again.</p>{button}"
        ),
        Gate::Limit => format!(
            "<p class=\"msg bad\" role=\"alert\">You have asked for access to {MAX_NEW_REQUESTS_PER_DAY} flares today, the most in one day. You can ask again tomorrow.</p>"
        ),
    };
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare access\">\n{header}<main class=\"screen\">\n<div class=\"gate\"><h1>You cannot open this flare</h1><p>A flare is at this link, but it is not shared with you.</p>{under}</div>\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head("You cannot open this flare"),
        script = script_tags(&menus.into_iter().collect::<Vec<_>>()),
        header = header(look, reader, NAV, &format!("/s/{id}")),
    )
}

/// The no-access page as a reply: 403, since the reader may not open the
/// flare, 503 when the ask did not reach a store, or 429 when the person
/// reached the day's limit of new requests. Its policy lets it run flare's
/// own scripts when it loads the menus entry.
pub(crate) fn reply(look: &Look<'_>, reader: &str, id: &str, gate: Gate) -> Reply {
    let status = match gate {
        Gate::Failed => StatusCode::SERVICE_UNAVAILABLE,
        Gate::Limit => StatusCode::TOO_MANY_REQUESTS,
        Gate::Ask | Gate::Asked(_) => StatusCode::FORBIDDEN,
    };
    let menus = assets::menus_entry();
    let reply = Reply::html(status, document(look, reader, id, gate, menus));
    if menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    }
}

/// The server's wall-clock time as a [`Timestamp`].
pub(crate) fn now<K: OidcClock, H: HostedSignIn<K>>(ctx: &Ctx<'_, K, H>) -> Timestamp {
    let seconds = ctx
        .shared
        .clock
        .wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    Timestamp::from_secs(seconds)
}

/// The signed-in reader as the page names them.
pub(crate) fn reader(admitted: &Admitted) -> String {
    admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    )
}

/// `POST /s/<id>/access`: asks the owner of share `id` for access.
pub(super) async fn post<K, H>(
    ctx: &Ctx<'_, K, H>,
    admitted: &Admitted,
    id: &str,
) -> Result<Reply, Problem>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let api = ctx.shared.sharing.as_deref().ok_or(Code::NotFound)?;
    match api.ask(&admitted.principal, id, now(ctx)).await {
        Ok(Asking::LimitReached) => {
            ctx.shared.count(Event::LimitReached {
                limit: Limit::AccessRequests,
            });
            Ok(reply(&ctx.look(), &reader(admitted), id, Gate::Limit))
        }
        Ok(asking) => {
            if asking == Asking::Sent {
                ctx.shared.count(Event::AccessRequested);
            }
            Ok(Reply::see_other(format!("/s/{id}")))
        }
        Err(AskRefusal::NotFound) => Err(Code::ShareNotFound.into()),
        Err(AskRefusal::Unavailable) => Ok(reply(&ctx.look(), &reader(admitted), id, Gate::Failed)),
    }
}

#[cfg(test)]
mod tests;
