//! The documents that `flare teams` prints.

use super::Changed;
use crate::codes::Failed;
use crumbkit::{Batch, Document, Listing, Row};
use flare_contract::TeamRole;
use schemars::JsonSchema;
use serde::Serialize;

/// Who keeps a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ManagedBy {
    /// flare keeps the team, and its owner changes it.
    Flare,
    /// Your organisation's directory keeps the team, and flare cannot change it.
    Directory,
}

/// One team.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct TeamRow {
    /// The team's name.
    #[row(column)]
    pub(crate) name: String,
    /// The owner's identifier; none for a team that your organisation's directory keeps.
    #[row(column)]
    pub(crate) owner: Option<String>,
    /// Who keeps the team: `flare`, or `directory` for a team that your organisation's directory keeps and flare cannot change.
    #[row(column)]
    pub(crate) managed_by: ManagedBy,
    /// What you are to the team: `owner` or `member`.
    #[row(column)]
    pub(crate) role: TeamRole,
    /// How many members the team has, its owner included.
    #[row(column)]
    pub(crate) members: u32,
    /// When flare created the team, in RFC 3339 UTC; none for a directory team.
    #[row(long)]
    pub(crate) created: Option<String>,
}

/// The document of `flare teams create`.
pub(crate) const TEAMS_CREATE: Document<TeamRow> = Document::new(
    "flare",
    "teams-create",
    1,
    "The team that was created, with you as its owner and first member.",
);

/// The document of `flare teams list`.
pub(crate) const TEAMS_LIST: Document<Listing<TeamRow>> = Document::new(
    "flare",
    "teams-list",
    1,
    "The teams you belong to, by name.",
)
.when_empty("No teams.");

/// The people `flare teams add` or `flare teams remove` changed.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct MembersOut {
    /// The team's name.
    #[row(column)]
    pub(crate) team: String,
    /// How many members the team has now.
    #[row(column)]
    pub(crate) members: u32,
    /// The addresses added or removed; one already present, or already absent, is left out.
    #[row(column)]
    pub(crate) changed: Changed,
}

/// The document of `flare teams add`.
pub(crate) const TEAMS_ADD: Document<MembersOut> = Document::new(
    "flare",
    "teams-add",
    1,
    "The team, its member count and the people this command added.",
);

/// The document of `flare teams remove`.
pub(crate) const TEAMS_REMOVE: Document<MembersOut> = Document::new(
    "flare",
    "teams-remove",
    1,
    "The team, its member count and the people this command removed.",
);

/// One member of a team in `flare teams show`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct TeamMember {
    /// The member's address.
    pub(crate) member: String,
    /// `owner` for the team's owner, else `member`; every member of a directory team is `member`.
    pub(crate) role: String,
}

/// One team in `flare teams show`, with its members.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct ShownTeam {
    /// The team's name.
    #[row(column)]
    pub(crate) team: String,
    /// The team's members, in address order.
    #[row(children(
        lines = member_lines,
        help = "The output follows each team with its members in address order, one per line, and labels each member as owner or member."
    ))]
    pub(crate) members: Vec<TeamMember>,
}

/// The lines under a team: one for each member, with its role.
fn member_lines(team: &ShownTeam) -> Vec<String> {
    team.members
        .iter()
        .map(|member| format!("{}  {}", member.member, member.role))
        .collect()
}

/// The document of `flare teams show`.
pub(crate) const TEAMS_SHOW: Document<Batch<ShownTeam, Failed>> = Document::new(
    "flare",
    "teams-show",
    1,
    "This output lists each named team you belong to in the order of the names, with its members in address order. It lists each name that failed under failures, with the failure code, and still lists the other teams.",
);

/// What `flare teams delete` did to one team.
#[derive(Debug, Serialize, JsonSchema, Row)]
pub(crate) struct TeamDeletedRow {
    /// The team's name.
    #[row(column)]
    pub(crate) team: String,
    /// Whether the team is gone: its grant removed from every flare, its members removed and its name free. False only when the command stopped before the server finished; running it again goes on.
    #[row(column)]
    pub(crate) finished: bool,
    /// How many flares' grants to the team this command removed.
    #[row(column)]
    pub(crate) grants_removed: u32,
}

/// The document of `flare teams delete`.
pub(crate) const TEAMS_DELETE: Document<Listing<TeamDeletedRow>> = Document::new(
    "flare",
    "teams-delete",
    1,
    "The deleted team and how many flares' grants to it were removed. Once finished, its name is free for a new team, which gets none of the old team's access.",
);

/// The document of `flare teams transfer`.
pub(crate) const TEAMS_TRANSFER: Document<TeamRow> = Document::new(
    "flare",
    "teams-transfer",
    1,
    "The team after the transfer, with its new owner; your role is now member.",
);
