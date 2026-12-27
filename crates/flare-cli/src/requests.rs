//! `flare requests`: the live requests for access to the flares the caller
//! owns, read from `GET /api/access-requests`, each with the `flare grant`
//! command that answers it.

use crate::cli::{Cli, RequestsArgs};
use crate::codes::{Failed, NextRun, SharingFailed};
use crate::env::Snapshot;
use crate::sharing::{body, session};
use clap::CommandFactory as _;
use crumbkit::{Age, Call, Document, Listing, RenderCall as _, Row};
use flare_contract::{AccessRequestList, AccessRequestRow};
use flare_core::{Person, ShareId};
use reqwest::Method;
use schemars::JsonSchema;
use serde::Serialize;
use std::fmt;
use std::time::SystemTime;

#[cfg(test)]
mod tests;

/// One live request in `flare requests`.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct RequestRow {
    /// Who asked for access.
    #[row(column)]
    pub(crate) requester: String,
    /// This field shows when the person asked, as elapsed text such as
    /// `3d`; JSON also gives the time in RFC 3339 UTC.
    #[row(column)]
    pub(crate) asked: Age,
    /// The flare's title.
    #[row(column)]
    pub(crate) title: String,
    /// The id of the flare the person asked to read.
    #[row(long)]
    pub(crate) flare: String,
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
    args: &RequestsArgs,
    env: &Snapshot,
) -> Result<Listing<RequestRow, RequestsSummary>, Failed> {
    let api = session(env)?;
    let answer: Option<AccessRequestList> = api
        .send(Method::GET, "/api/access-requests", None::<&()>)
        .await?;
    let list = body(&api, answer)?;
    let mut flare = Cli::command();
    let now = crumbkit_clock::wall();
    let rows = list
        .items
        .into_iter()
        .map(|item| row(item, api.origin().as_str(), now, &mut flare))
        .collect::<Result<Vec<RequestRow>, Failed>>()?;
    let summary = RequestsSummary {
        count: rows.len(),
        more: list.more,
    };
    // The server lists the 100 newest and says whether older ones exist,
    // so with more the listing counts only what it read.
    Ok(Listing::from_all(rows, args.page.limit())
        .capped(list.more)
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
/// Returns [`SharingFailed::BadAnswer`] when the share is not a share id,
/// the requester is neither an email address nor a username, or the time
/// is not an RFC 3339 time.
fn row(
    item: AccessRequestRow,
    origin: &str,
    now: SystemTime,
    flare: &mut clap::Command,
) -> Result<RequestRow, Failed> {
    let bad = |problem: String| SharingFailed::BadAnswer {
        server: origin.to_owned(),
        problem,
        next: NextRun::MaybeDone,
    };
    let share = ShareId::try_from(item.flare.as_str()).map_err(|_| {
        bad(format!(
            "an access request names the flare {:?}, which is not a flare id",
            item.flare
        ))
    })?;
    let requester = Person::try_from(item.requester.as_str()).map_err(|_| {
        bad(format!(
            "an access request comes from {:?}, which is neither an email address nor a username",
            item.requester
        ))
    })?;
    let asked = item
        .asked
        .parse::<jiff::Timestamp>()
        .ok()
        .and_then(|time| SystemTime::try_from(time).ok())
        .ok_or_else(|| {
            bad(format!(
                "an access request was made at {:?}, which is not an RFC 3339 time",
                item.asked
            ))
        })?;
    Ok(RequestRow {
        grant: grant_call(&share, &requester, flare),
        requester: requester.as_str().to_owned(),
        title: item.title,
        flare: share.to_string(),
        asked: Age::since(asked, now),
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
