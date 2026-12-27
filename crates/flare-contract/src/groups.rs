//! The bodies of the routes that list and end grants, and of the team
//! routes.

use crate::recipients::EveryoneChoice;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// `DELETE /api/grants/{id}`: the grants to end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeRequest {
    /// Whose grant to end: each a person's identifier, which the deployment
    /// resolves, or `team:<name>`, or `everyone`.
    #[serde(default)]
    pub with: Vec<String>,
}

/// The answer to `DELETE /api/grants/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Revoked {
    /// The id of the flare whose grants ended.
    pub flare: String,
    /// The addresses, `team:<name>` and `everyone` whose grant ended. One
    /// that held no grant is left out.
    pub revoked: Vec<String>,
}

/// Who a grant is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GranteeKind {
    /// One person.
    Person,
    /// The members of a team.
    Team,
    /// Everyone signed in whom the grant's audience covers.
    Everyone,
}

/// The schema of an everyone grant's audience. JSON writes an audience as
/// one text: a mail domain, `admitted` or `signed-in`. The fields that
/// hold an audience are text in Rust, so a client still reads an audience
/// that a later server adds, and only the schema names the three.
pub(crate) struct Audience;

impl JsonSchema for Audience {
    fn schema_name() -> Cow<'static, str> {
        "Audience".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "An everyone grant opens a share to the people of its audience: a mail domain, `admitted` or `signed-in`.",
            "anyOf": [
                {
                    "type": "string",
                    "const": "admitted",
                    "description": "The audience is every person on the deployment's email list.",
                },
                {
                    "type": "string",
                    "const": "signed-in",
                    "description": "The audience is every person with an account on the deployment.",
                },
                {
                    "type": "string",
                    "description": "The audience is every signed-in person whose address is at this mail domain, such as `example.com`.",
                },
            ],
        })
    }
}

/// Whether a grant opens the share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GrantState {
    /// The grant opens the share to its grantee.
    Active,
    /// The grant is to a team and opens nothing: its team is being
    /// deleted, and the delete removes the grant; or its directory team is
    /// missing from the teams document, is listed there under another id,
    /// or was granted before grants recorded ids, and the share's owner
    /// grants the team again or removes the grant with `flare revoke`.
    Dormant,
}

/// This field names the role that a grant gives. The owner has no grant,
/// so `owner` is never a grant role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GrantRole {
    /// An admin can read the share, list its grants, and grant or revoke
    /// reader access.
    Admin,
    /// A reader can read the share.
    Reader,
}

/// One grant of a share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GrantEntry {
    /// The person's identifier, `team:<name>` or `everyone`. A grant to a
    /// team that the caller, a share admin, does not belong to shows
    /// `team:*`, so no one outside a team learns its name.
    pub grantee: String,
    /// Who the grant is to.
    pub kind: GranteeKind,
    /// The grant's role; a team or everyone grant is always `reader`.
    pub role: GrantRole,
    /// Whether the grant opens the share.
    pub state: GrantState,
    /// Who wrote the grant's current role.
    pub granted_by: String,
    /// When the grant was first written, in RFC 3339 UTC.
    pub created: String,
    /// This field gives the audience of an everyone grant: a mail domain,
    /// `admitted` for the deployment's email list, or `signed-in` for
    /// every account holder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Audience>")]
    pub audience: Option<String>,
}

/// `GET /api/grants/{id}`: a share's grants, for its owner and its admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GrantList {
    /// The id of the flare the grants are on.
    pub flare: String,
    /// The grants, oldest first.
    pub items: Vec<GrantEntry>,
    /// What the owner may choose about everyone signed in. Only the share's
    /// owner gets it; an admin's list leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub everyone: Option<EveryoneChoice>,
}

/// `POST /api/teams`: a new team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TeamRequest {
    /// The name: 1 to 40 lowercase letters, digits and dashes, which no
    /// team in the deployment has.
    pub name: String,
}

/// `POST` and `DELETE /api/teams/{name}/members`: the people to add or
/// remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MembersRequest {
    /// Each person's identifier, which the deployment resolves to an
    /// address.
    pub with: Vec<String>,
}

/// What the caller is to a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TeamRole {
    /// The caller owns the team and alone manages it.
    Owner,
    /// The caller is a member.
    Member,
}

/// Who keeps a team, tagged by `managed_by`. A team that flare keeps
/// always has an owner and a creation time, and a team that the
/// deployment's directory keeps has neither.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "managed_by", rename_all = "lowercase")]
pub enum TeamManagedBy {
    /// flare keeps the team, and its owner changes it.
    Flare {
        /// This field holds the owner's identifier.
        owner: String,
        /// This field gives the time when flare created the team, in RFC
        /// 3339 UTC.
        created: String,
    },
    /// The deployment's directory keeps the team. It has no owner and no
    /// creation time, and flare cannot change it.
    Directory,
}

/// This object describes one team as a list or a reply shows it. Its
/// `managed_by` says who keeps the team, and a team that flare keeps has
/// `owner` and `created` beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TeamSummary {
    /// The team's name.
    pub name: String,
    /// Who keeps the team, with the owner and the creation time of a team
    /// that flare keeps.
    #[serde(flatten)]
    pub managed_by: TeamManagedBy,
    /// What the caller is to the team. A directory team has only members.
    pub role: TeamRole,
    /// How many members the team has, its owner included.
    pub members: u32,
}

/// `GET /api/teams`: the teams the caller belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TeamList {
    /// The teams, by name.
    pub items: Vec<TeamSummary>,
}

/// `GET /api/teams/{name}`: a team and its members, for a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TeamShown {
    /// The team.
    pub team: TeamSummary,
    /// The members' addresses, in address order.
    pub members: Vec<String>,
}

/// The answer to adding or removing members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MembersChanged {
    /// The team after the change.
    pub team: TeamSummary,
    /// The addresses added or removed. One already present, or already
    /// absent, is left out.
    pub changed: Vec<String>,
}

/// The answer to `DELETE /api/teams/{name}`. One call removes at most 200
/// of the team's grants; a team with more answers `finished` false, and
/// the owner repeats the call to go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TeamDeleted {
    /// The team's name.
    pub team: String,
    /// Whether the team is gone: its grant removed from every share, its
    /// members removed and its name free for a new team. When false the
    /// team opens nothing and keeps its name until a repeat finishes.
    pub finished: bool,
    /// How many share grants this call removed.
    pub grants_removed: u32,
}

/// The body of `PUT /api/teams/{name}/owner`: the member who becomes the
/// team's owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferRequest {
    /// The new owner's identifier, which the deployment resolves to an
    /// address. The person must be a member of the team.
    pub to: String,
}
