//! The bodies of the routes that list and end grants, and of the team
//! routes.

use crate::recipients::EveryoneChoice;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;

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
    /// The share.
    pub share: String,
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

/// Who an everyone grant opens a share to, which is one of three values.
/// It is written in JSON as one text: the mail domain itself, `admitted`
/// or `signed-in`. Reading refuses any other text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Audience {
    /// Every signed-in person whose address is at this mail domain, such as
    /// `example.com`.
    Domain(String),
    /// Every person on the deployment's email list.
    Admitted,
    /// Every person with an account on the deployment.
    SignedIn,
}

/// The text of [`Audience::Admitted`], which no domain spells, because a
/// domain holds a dot.
const ADMITTED: &str = "admitted";

/// The text of [`Audience::SignedIn`], which no domain spells, because a
/// domain holds a dot.
const SIGNED_IN: &str = "signed-in";

/// The longest mail domain, in bytes.
const MAX_DOMAIN: usize = 253;

impl Audience {
    /// The audience as JSON writes it: the domain, `admitted` or
    /// `signed-in`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Domain(domain) => domain,
            Self::Admitted => ADMITTED,
            Self::SignedIn => SIGNED_IN,
        }
    }
}

impl fmt::Display for Audience {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The refusal of a text that is no audience.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotAnAudience(String);

impl fmt::Display for NotAnAudience {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not an audience: give a mail domain, admitted or signed-in",
            self.0
        )
    }
}

impl std::error::Error for NotAnAudience {}

impl TryFrom<String> for Audience {
    type Error = NotAnAudience;

    /// Reads `admitted`, `signed-in`, or a mail domain of 1 to 253 ASCII
    /// letters, digits, dots and dashes with at least one dot.
    fn try_from(text: String) -> Result<Self, NotAnAudience> {
        match text.as_str() {
            ADMITTED => return Ok(Self::Admitted),
            SIGNED_IN => return Ok(Self::SignedIn),
            _ => {}
        }
        let clean = text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
        if clean && text.len() <= MAX_DOMAIN && text.contains('.') {
            Ok(Self::Domain(text))
        } else {
            Err(NotAnAudience(text))
        }
    }
}

impl From<Audience> for String {
    fn from(audience: Audience) -> Self {
        match audience {
            Audience::Domain(domain) => domain,
            other => other.as_str().to_owned(),
        }
    }
}

/// The schema names the three values, so a client reads from the
/// published schema which audiences an everyone grant may have.
impl JsonSchema for Audience {
    fn schema_name() -> Cow<'static, str> {
        "Audience".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Who an everyone grant opens a share to: a mail domain, `admitted` or `signed-in`.",
            "oneOf": [
                {
                    "type": "string",
                    "const": ADMITTED,
                    "description": "Every person on the deployment's email list.",
                },
                {
                    "type": "string",
                    "const": SIGNED_IN,
                    "description": "Every person with an account on the deployment.",
                },
                {
                    "type": "string",
                    "pattern": "^[A-Za-z0-9-]*\\.[A-Za-z0-9.-]*$",
                    "maxLength": MAX_DOMAIN,
                    "description": "Every signed-in person whose address is at this mail domain, such as `example.com`.",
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
    /// The grant is to a team that is being deleted, or to a name no team
    /// has, and opens nothing. The team's delete removes it, and the
    /// share's owner may remove it with `flare revoke`.
    Dormant,
}

/// The role that a grant gives. The owner holds no grant, so a grant is
/// never `owner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GrantRole {
    /// Reads the share, lists its grants, and grants and revokes readers.
    Admin,
    /// Reads the share.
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
    /// For an everyone grant, its audience: the mail domain it opens to,
    /// `admitted` for the deployment's email list, or `signed-in` for
    /// every person with an account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<Audience>,
}

/// `GET /api/grants/{id}`: a share's grants, for its owner and its admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GrantList {
    /// The share.
    pub share: String,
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
        /// The owner's identifier.
        owner: String,
        /// When flare created the team, in RFC 3339 UTC.
        created: String,
    },
    /// The deployment's directory keeps the team. It has no owner and no
    /// creation time, and flare cannot change it.
    Directory,
}

/// One team as a list or a reply shows it. Its `managed_by` says who keeps
/// it, and a team that flare keeps has `owner` and `created` beside it.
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
