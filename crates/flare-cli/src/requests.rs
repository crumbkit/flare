//! `flare requests`: the live requests for access to the flares the caller
//! owns, read from `GET /api/access-requests`, each with the `flare grant`
//! command that answers it.

use crate::cli::Cli;
use crate::codes::{Failed, NextRun, SharingFailed};
use crate::env::Snapshot;
use crate::sharing::{body, session};
use clap::CommandFactory as _;
use crumbkit::{Call, Document, Listing, RenderCall as _, Row};
use flare_contract::{AccessRequestList, AccessRequestRow};
use flare_core::{Person, ShareId};
use reqwest::Method;
use schemars::JsonSchema;
use serde::Serialize;
use std::fmt;

#[cfg(test)]
mod tests;

/// One live request in `flare requests`.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct RequestRow {
    /// Who asked for access.
    #[row(column)]
    pub(crate) requester: String,
    /// The day they asked, in UTC, after the word `asked`, such as
    /// `asked 13 Dec 2026`.
    #[row(column)]
    pub(crate) day: String,
    /// The flare's title.
    #[row(column)]
    pub(crate) title: String,
    /// The flare's id.
    #[row(long)]
    pub(crate) share: String,
    /// When they asked, in RFC 3339 UTC.
    #[row(long)]
    pub(crate) asked: String,
    /// The `flare grant` command that grants them the flare, which flare
    /// builds from the share and the requester with each value quoted for a
    /// POSIX shell.
    #[row(children(
        lines = grant_line,
        help = "Each request is followed by the flare grant command that answers it."
    ))]
    pub(crate) grant: String,
}

/// The line above the requests.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RequestsSummary {
    /// How many requests are listed.
    pub(crate) count: usize,
    /// Whether older live requests exist past the 100 listed.
    pub(crate) more: bool,
}

/// The text output prints no line when nothing is listed, because the
/// document's empty message says so. Otherwise a blank line follows the
/// count line, to set it apart from the table: crumbkit reads the first
/// line feed as the end of the count line and the second as an empty line.
impl fmt::Display for RequestsSummary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.count, self.more) {
            (0, _) => Ok(()),
            (count, true) => write!(
                formatter,
                "The {count} newest live requests on flares you own. Older ones are not shown.\n\n"
            ),
            (1, false) => formatter.write_str("1 live request on flares you own.\n\n"),
            (count, false) => write!(
                formatter,
                "{count} live requests on flares you own, newest first.\n\n"
            ),
        }
    }
}

/// The document of `flare requests`.
pub(crate) const REQUESTS: Document<Listing<RequestRow, RequestsSummary>> = Document::new(
    "flare",
    "requests",
    1,
    "The live requests for access to the flares the caller owns, newest first, at most 100, each with the flare grant command that answers it.",
)
.when_empty("No live requests on flares you own.");

/// Runs `flare requests`.
///
/// # Errors
///
/// Returns the failure that stopped it.
pub(crate) async fn requests(
    env: &Snapshot,
) -> Result<Listing<RequestRow, RequestsSummary>, Failed> {
    let api = session(env)?;
    let answer: Option<AccessRequestList> = api
        .send(Method::GET, "/api/access-requests", None::<&()>)
        .await?;
    let list = body(&api, answer)?;
    let mut flare = Cli::command();
    let rows = list
        .items
        .into_iter()
        .map(|item| row(item, api.origin(), &mut flare))
        .collect::<Result<Vec<RequestRow>, Failed>>()?;
    let summary = RequestsSummary {
        count: rows.len(),
        more: list.more,
    };
    Ok(Listing::from_all(rows, None)
        .described("requests")
        .summary(summary))
}

/// The line under a request: its grant command.
fn grant_line(row: &RequestRow) -> Vec<String> {
    vec![row.grant.clone()]
}

/// The row of `item`, which the server at `origin` sent. The owner is asked
/// to run its grant command, so the command is built only from a share id
/// and one person's identifier. Any other value could name more grantees
/// than that person or add an option: `--with` splits its value on commas
/// and reads `everyone` and `team:<name>` as groups.
///
/// # Errors
///
/// Returns [`SharingFailed::BadAnswer`] when the share is not a share id or
/// the requester is neither an email address nor a username.
fn row(
    item: AccessRequestRow,
    origin: &str,
    flare: &mut clap::Command,
) -> Result<RequestRow, Failed> {
    let bad = |problem: String| SharingFailed::BadAnswer {
        server: origin.to_owned(),
        problem,
        next: NextRun::MaybeDone,
    };
    let share = ShareId::try_from(item.share.as_str()).map_err(|_| {
        bad(format!(
            "an access request names the flare {:?}, which is not a flare's id",
            item.share
        ))
    })?;
    let requester = Person::try_from(item.requester.as_str()).map_err(|_| {
        bad(format!(
            "an access request comes from {:?}, which is neither an email address nor a username",
            item.requester
        ))
    })?;
    Ok(RequestRow {
        day: format!("asked {}", day(&item.asked)),
        grant: grant_call(&share, &requester, flare),
        requester: requester.as_str().to_owned(),
        title: item.title,
        share: share.to_string(),
        asked: item.asked,
    })
}

/// `flare grant <share> --with <requester>`, rendered by crumbkit against
/// flare's own commands, which quotes each value as a POSIX shell reads it
/// back as one word.
fn grant_call(share: &ShareId, requester: &Person, flare: &mut clap::Command) -> String {
    let call = Call::new(&["grant"])
        .value("id", share.as_str())
        .value("with", requester.as_str());
    // The render fails only when flare renames `grant`, its id or `--with`,
    // which the unit tests catch; the words are then quoted one by one.
    call.render(flare).unwrap_or_else(|_| {
        format!(
            "flare grant {} --with={}",
            crumbkit::help::quote(share.as_str()),
            crumbkit::help::quote(requester.as_str())
        )
    })
}

/// The day of an RFC 3339 time, such as `13 Dec 2026` for
/// `2026-12-13T10:00:00Z`; a time it cannot read is shown as it came.
fn day(time: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts = time.get(..10).and_then(|date| {
        let mut fields = date.split('-');
        let year = fields.next()?;
        let month: usize = fields.next()?.parse().ok()?;
        let day: u8 = fields.next()?.parse().ok()?;
        let name = MONTHS.get(month.checked_sub(1)?)?;
        (year.len() == 4 && year.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| format!("{day} {name} {year}"))
    });
    parts.unwrap_or_else(|| time.to_owned())
}
