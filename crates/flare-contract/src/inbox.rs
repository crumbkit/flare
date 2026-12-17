//! The bodies of the Inbox routes: `GET /api/inbox`, which lists every
//! flare shared with the caller and what is new on each, and
//! `PUT /api/seen/{flare}`, which stores what the caller's reading page
//! showed.

use crate::wire::{FlareRef, Format};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// This object says what is new on a row since the caller last opened
/// its flare, and `kind` names each case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InboxNew {
    /// The caller has never opened the flare.
    Share,
    /// A response the caller can open, by someone else, arrived.
    Response,
    /// Comments or replies by others arrived.
    Comments {
        /// This field counts the comments and replies by other people since
        /// the caller last opened the flare, up to 51.
        count: u32,
    },
    /// A version newer than the one the caller opened exists.
    Version,
}

/// One flare shared with the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxRow {
    /// The flare's id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its markup.
    pub format: Format,
    /// Its owner's identifier.
    pub owner: String,
    /// Its latest version.
    pub version: u32,
    /// The team it was shared with the caller through, absent when a grant
    /// names the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// What is new since the caller last opened it, absent when nothing is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<InboxNew>,
    /// The comments and replies that are not deleted, counted to 51.
    pub comments: u32,
    /// The flares the caller owns that this flare responds to.
    pub responds_to: Vec<FlareRef>,
    /// The time of its newest activity, in RFC 3339 UTC.
    pub at: String,
}

/// `GET /api/inbox`: every flare granted to the caller directly or through
/// a team, newest activity first. Flares open to everyone signed in are
/// left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InboxList {
    /// The rows, newest activity first.
    pub items: Vec<InboxRow>,
    /// Whether more flares are shared with the caller than the 500 most
    /// recently shared that the list holds.
    pub more: bool,
}

/// `PUT /api/seen/{flare}`: what the caller's reading page showed of a
/// flare. The answer is the marker held after, in the same shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeenMarker {
    /// The activity cursor the page showed. A cursor above the head is
    /// taken as the head.
    pub cursor: String,
    /// The version the page showed.
    pub version: u32,
}
