//! The body of `GET /api/access-requests`: the live requests for access on
//! the flares the caller owns, each with the command that answers it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One person's live request for access to a flare the caller owns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccessRequestRow {
    /// The identifier of the person who asked.
    pub requester: String,
    /// The flare's id.
    pub share: String,
    /// The flare's title.
    pub title: String,
    /// When the person asked, in RFC 3339 UTC.
    pub asked: String,
    /// The `flare grant` command that gives the person access, with the
    /// flare's id and the person's identifier each quoted so that a POSIX
    /// shell reads it as one word. It is empty when the identifier holds a
    /// comma, which `--with` would split.
    pub grant: String,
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
