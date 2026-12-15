//! `GET /s/<id>/compare?from=<a>&to=<b>` on the hosted site: the compare
//! page of artboards 10 to 15 of the signed Flare page mockups. It shows
//! what changed in the Markdown source from the older of the two versions
//! to the newer, word by word, whichever order the query names them in,
//! with the words added and removed counted. A GET form of two selects
//! picks another pair with no script. The page loads only the header
//! menus' script, when the build embedded it, so its menus close on Escape
//! and when focus leaves them; without the script they still open and
//! close as `<details>` elements.
//!
//! The query must name one `from` and one `to`, each a version number of 1
//! or more; any other query gets the reading page's not-found page before
//! any store call. A missing or refused share, a version above the latest
//! and an HTML share get the same page. A store that does not answer gets
//! the retry page naming the same URL. When both name one version, the
//! page says so and compares nothing. The comparison runs on a blocking
//! thread through `tasks::blocking`, with a deadline of 500 ms for the word
//! pass and 500 ms for the line pass that replaces it when the first runs
//! out.

use super::Ctx;
use crate::appearance::Look;
use crate::assets;
use crate::auth::Admitted;
use crate::docs::escape;
use crate::header::header;
use crate::problem::{Code, Help, Problem};
use crate::reading::script_tags;
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sharing::{ReadRefusal, Versions};
use crate::sign_in::HostedSignIn;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use flare_render::Comparison;
use http::StatusCode;
use std::time::Duration;

/// The deadline of each pass of the comparison.
const BUDGET: Duration = Duration::from_millis(500);

/// The header's links on this page.
const NAV: &str = "<a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a>";

/// The versions `query` names, older first, or `None` for any query other
/// than one `from` and one `to`, each a number of 1 or more.
fn pair(query: Option<&str>) -> Option<(u32, u32)> {
    let (mut from, mut to) = (None, None);
    for (key, value) in form_urlencoded::parse(query?.as_bytes()) {
        let slot = match key.as_ref() {
            "from" => &mut from,
            "to" => &mut to,
            _ => return None,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(value.parse::<u32>().ok().filter(|number| *number >= 1)?);
    }
    let (from, to) = (from?, to?);
    Some((from.min(to), from.max(to)))
}

/// A count of words, such as "1 word added" or "2,140 words removed".
fn words(count: usize, what: &str) -> String {
    let digits = count.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let noun = if count == 1 { "word" } else { "words" };
    format!("{grouped} {noun} {what}")
}

/// A select of every version, newest first, with `chosen` selected.
fn select(name: &str, label: &str, latest: u32, chosen: u32) -> String {
    let options: String = (1..=latest)
        .rev()
        .map(|number| {
            let selected = if number == chosen { " selected" } else { "" };
            format!("<option value=\"{number}\"{selected}>{number}</option>")
        })
        .collect();
    format!(
        "<label for=\"{name}\">{label}<select id=\"{name}\" name=\"{name}\">{options}</select></label>"
    )
}

/// What the page shows under its header: the title linked to the reading
/// page, the heading, the form, and the comparison or, when `comparison`
/// is `None`, the line that says both name one version.
fn body(versions: &Versions, comparison: Option<&Comparison>) -> String {
    let id = escape(&versions.id);
    let heading = match comparison {
        Some(_) => format!(
            "Changes from version {} to version {}",
            versions.older, versions.newer
        ),
        None => String::from("Compare versions"),
    };
    let form = format!(
        "<form class=\"cmp-form\" action=\"/s/{id}/compare\" method=\"get\">{from}{to}<button class=\"btn\" type=\"submit\">Compare</button></form>",
        from = select("from", "From version", versions.latest, versions.older),
        to = select("to", "To version", versions.latest, versions.newer),
    );
    let rest = comparison.map_or_else(
        || {
            format!(
                "<p>Version {older} and version {older} are the same version. Pick two different versions to compare.</p>{form}",
                older = versions.older,
            )
        },
        |comparison| {
            let (notice, label) = if comparison.by_line {
                (
                    "<p class=\"notice\">These versions differ too much to compare word by word, so changes are shown by line</p>",
                    String::from("Markdown source compared by line"),
                )
            } else {
                (
                    "",
                    format!(
                        "Markdown source of version {}, with changes marked",
                        versions.newer
                    ),
                )
            };
            format!(
                "{form}{notice}<p class=\"counts\"><span class=\"add\">{added}</span><span class=\"rem\">{removed}</span></p><div class=\"src\" role=\"region\" aria-label=\"{label}\">{marked}</div>",
                added = words(comparison.added, "added"),
                removed = words(comparison.removed, "removed"),
                marked = comparison.html,
            )
        },
    );
    format!(
        "<div class=\"page-head\"><a href=\"/s/{id}\">{title}</a><h1>{heading}</h1></div>{rest}",
        title = escape(&versions.title),
    )
}

/// The compare page for `reader`, drawn with `look`, loading the menus
/// entry script `menus` when the build embedded one. Its appearance menu
/// returns to the comparison, older version first, so a reversed pair
/// draws the same page.
fn document(
    look: &Look<'_>,
    reader: &str,
    versions: &Versions,
    comparison: Option<&Comparison>,
    menus: Option<&str>,
) -> String {
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare compare\">\n{header}<main class=\"screen\">\n<div class=\"narrow\">{body}</div>\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head(&format!("Compare versions of {}", versions.title)),
        script = script_tags(&menus.into_iter().collect::<Vec<_>>()),
        header = header(
            look,
            reader,
            NAV,
            &format!(
                "/s/{}/compare?from={}&to={}",
                versions.id, versions.older, versions.newer
            ),
        ),
        body = body(versions, comparison),
    )
}

/// The compare page of share `id`.
pub(super) async fn page<P, R, S, K, H>(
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
    let (older, newer) = pair(ctx.uri.query()).ok_or(Code::ShareNotFound)?;
    let versions = match api.versions(&admitted.principal, id, older, newer).await {
        Ok(versions) => versions,
        Err(ReadRefusal::NotFound | ReadRefusal::NoAccess(_)) => {
            return Err(Code::ShareNotFound.into());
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
    let comparison = match versions.texts.clone() {
        None => None,
        Some((old, new)) => Some(
            crate::tasks::blocking(move || flare_render::compare(&old, &new, BUDGET))
                .await
                .ok_or(Code::CannotRender)?,
        ),
    };
    let reader = admitted.principal.email().map_or_else(
        || admitted.principal.id().as_str().to_owned(),
        |email| email.as_str().to_owned(),
    );
    let menus = assets::menus_entry();
    let reply = Reply::html(
        StatusCode::OK,
        document(&ctx.look(), &reader, &versions, comparison.as_ref(), menus),
    );
    Ok(if menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    })
}

#[cfg(test)]
mod tests;
