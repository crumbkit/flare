//! The documents that `flare revoke` and `flare grants` print.

use super::Changed;
use crumbkit::{Document, Listing, Row};
use flare_contract::{GrantRole, GrantState, GranteeKind};
use schemars::JsonSchema;
use serde::Serialize;

/// The grants that `flare revoke` ended.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct RevokedOut {
    /// The id of the flare whose grants ended.
    #[row(column)]
    pub(crate) flare: String,
    /// The addresses, `team:<name>` and `everyone` whose grant ended; one that held no grant is left out.
    #[row(column)]
    pub(crate) revoked: Changed,
}

/// The document of `flare revoke`.
pub(crate) const REVOKE: Document<RevokedOut> = Document::new(
    "flare",
    "revoke",
    1,
    "The share and the grants this command ended.",
);

/// One grant in `flare grants`.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct GrantRow {
    /// The person's address, `team:<name>`, `everyone`, or `team:*` for a team that you, as an Admin of the share, do not belong to.
    #[row(column)]
    pub(crate) grantee: String,
    /// Who the grant is to: `person`, `team` or `everyone`.
    #[row(column)]
    pub(crate) kind: GranteeKind,
    /// The grant's role: `admin` or `reader`.
    #[row(column)]
    pub(crate) role: GrantRole,
    /// `active`, or `dormant` for a team grant that opens nothing: its team is being deleted, and the delete removes the grant; or its directory team is missing from the teams document, is listed there under another id, or was granted before grants recorded ids, and nothing removes the grant, so the owner grants the team again or revokes it.
    #[row(column, warning_by = |row: &Self| row.state == GrantState::Dormant)]
    pub(crate) state: GrantState,
    /// Who wrote the grant's current role.
    #[row(long)]
    pub(crate) granted_by: String,
    /// When the grant was first written, in RFC 3339 UTC.
    #[row(long)]
    pub(crate) created: String,
    /// This field gives the audience of an everyone grant: a mail domain, `admitted` for the server's email list, or `signed-in` for every account holder.
    #[row(long)]
    pub(crate) audience: Option<String>,
}

/// The document of `flare grants`.
pub(crate) const GRANTS: Document<Listing<GrantRow>> = Document::new(
    "flare",
    "grants",
    1,
    "The grants of a share to people, teams and everyone, dormant team grants first.",
)
.when_empty("No grants.");
