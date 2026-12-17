//! The body of `GET /api/access-requests`: the live requests for access on
//! the flares the caller owns.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One person's live request for access to a flare the caller owns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccessRequestRow {
    /// The identifier of the person who asked.
    pub requester: String,
    /// The id of the flare the person asked to read.
    pub flare: String,
    /// The flare's title.
    pub title: String,
    /// When the person asked, in RFC 3339 UTC.
    pub asked: String,
}

/// `GET /api/access-requests`: the live requests on every flare the
/// caller owns, newest first, at most 100.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccessRequestList {
    /// The requests, newest first.
    pub items: Vec<AccessRequestRow>,
    /// Whether more live requests exist than the 100 newest that the list
    /// holds.
    pub more: bool,
}
