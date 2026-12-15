//! `flare recipients`: list the people you shared with before, which the
//! sharing dialog suggests, and forget one of them.

use crate::cli::ListRecipientsArgs;
use crate::codes::Failed;
use crate::documents::recipients::{ForgottenRow, RecipientRow};
use crate::env::Snapshot;
use crate::sharing::{body, session};
use crumbkit::Listing;
use flare_contract::{RecipientForgotten, RecipientList};
use flare_core::MAX_SUGGESTED;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;

/// The bytes a person's identifier keeps in a path segment: letters,
/// digits and RFC 3986's unreserved `-`, `.`, `_` and `~`. Every other
/// byte, `@` included, is percent-encoded.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Runs `flare recipients list`. The server answers at most 20 people,
/// the most one call returns, most recently shared first.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn list(
    args: &ListRecipientsArgs,
    env: &Snapshot,
) -> Result<Listing<RecipientRow>, Failed> {
    let api = session(env)?;
    let mut pairs = form_urlencoded::Serializer::new(String::new());
    if let Some(like) = &args.like {
        pairs.append_pair("q", like);
    }
    let limit = args
        .page
        .limit()
        .unwrap_or(MAX_SUGGESTED)
        .min(MAX_SUGGESTED);
    pairs.append_pair("limit", &limit.to_string());
    let target = format!("/api/recipients?{}", pairs.finish());
    let answer: Option<RecipientList> = api.send(Method::GET, &target, None::<&()>).await?;
    let rows = body(&api, answer)?
        .items
        .into_iter()
        .map(|entry| RecipientRow {
            person: entry.person,
            last_shared: entry.last_shared,
            shares: entry.shares,
        })
        .collect();
    Ok(Listing::from_all(rows, args.page.limit()).described("past recipients"))
}

/// Runs `flare recipients forget`.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn forget(person: &str, env: &Snapshot) -> Result<ForgottenRow, Failed> {
    let api = session(env)?;
    let target = format!("/api/recipients/{}", utf8_percent_encode(person, SEGMENT));
    let answer: Option<RecipientForgotten> = api.send(Method::DELETE, &target, None::<&()>).await?;
    let forgotten = body(&api, answer)?;
    Ok(ForgottenRow {
        person: forgotten.person,
        forgotten: forgotten.forgotten,
    })
}
