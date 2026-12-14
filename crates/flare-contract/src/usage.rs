//! `GET /flare/usage` with `Accept: application/json`: the usage page's
//! counts. No field names a person, team, share or title.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The counts of a deployment's usage page, as the stores held them when
/// they were counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageReport {
    /// When the stores were counted, in UTC, such as
    /// `2026-12-13T21:05:00Z`. A count is kept for 15 minutes per server.
    pub counted_at: String,
    /// Shares that exist, whatever their version.
    pub documents: u64,
    /// Every version of every share, the first included.
    pub versions_published: u64,
    /// Distinct owners of the shares that exist.
    pub people_who_shared: u64,
    /// Shares with a grant to everyone signed in.
    pub shared_with_everyone: u64,
    /// Comments and replies that exist and are not deleted.
    pub comments: u64,
    /// Shares linked as a response to another share.
    pub responses: u64,
    /// Active teams that flare keeps, or null when the deployment's
    /// teams come from a teams document that flare does not count.
    pub teams: Option<u64>,
    /// The last 12 complete weeks, Monday to Sunday in UTC, oldest first.
    pub weeks: Vec<UsageWeek>,
}

/// The counts of one week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageWeek {
    /// The week's Monday, such as `2026-11-30`.
    pub week_of: String,
    /// Shares created in the week.
    pub documents_shared: u64,
    /// Distinct owners of the shares created in the week.
    pub people_who_shared: u64,
}
