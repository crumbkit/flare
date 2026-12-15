//! The documents that `flare recipients` prints.

use crumbkit::{Document, Listing, Row};
use schemars::JsonSchema;
use serde::Serialize;

/// One person you shared with before.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct RecipientRow {
    /// The person's identifier on the server: an email address or a username.
    #[row(column)]
    pub(crate) person: String,
    /// When you last shared a flare with them, in RFC 3339 UTC.
    #[row(column)]
    pub(crate) last_shared: String,
    /// How many times you have shared a flare with them.
    #[row(column)]
    pub(crate) shares: u32,
}

/// The document of `flare recipients list`.
pub(crate) const RECIPIENTS_LIST: Document<Listing<RecipientRow>> = Document::new(
    "flare",
    "recipients-list",
    1,
    "The people you shared with before, most recently shared first. The sharing dialog suggests them.",
)
.when_empty("No past recipients.");

/// What `flare recipients forget` did.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct ForgottenRow {
    /// The person's identifier.
    #[row(column)]
    pub(crate) person: String,
    /// Whether your list held them; false when it did not, so a repeat changes nothing.
    #[row(column)]
    pub(crate) forgotten: bool,
}

/// The document of `flare recipients forget`.
pub(crate) const RECIPIENTS_FORGET: Document<ForgottenRow> = Document::new(
    "flare",
    "recipients-forget",
    1,
    "The person removed from your past recipients. Their grants stay as they were.",
);
