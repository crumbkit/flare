//! Whom a grant opens a share to: one person with a role, one team, or
//! everyone an audience covers.

use super::Role;
use crate::name::PrincipalId;
use crate::person::PersonId;
use crate::response::Reader;
use crate::teams::{Audience, DirectoryTeamId, Group, TeamName};
use std::fmt;

/// The holder of a grant. A team and everyone read and never administer,
/// so only a person's grant has a role.
#[derive(Clone, PartialEq, Eq)]
pub enum Grantee {
    /// One person, with the role the grant gives.
    Person {
        /// The person's id.
        id: PersonId,
        /// What the grant lets the person do.
        role: Role,
    },
    /// The members of one team.
    Team {
        /// The team's name.
        name: TeamName,
        /// The directory id of the team when a grant to a directory team was
        /// written. The grant opens only while the team still has this id.
        id: Option<DirectoryTeamId>,
    },
    /// Everyone signed in whom the audience covers.
    Everyone {
        /// The audience the grant recorded.
        audience: Audience,
    },
}

impl Grantee {
    /// The grantee that a stored grant holds: the grantee's id, its role,
    /// and the audience and directory team id it recorded. Answers `None`
    /// for a shape flare never writes: a person with an audience or a team
    /// id, a team with an audience or the Admin role, and everyone with a
    /// team id, the Admin role or no audience.
    #[must_use]
    pub fn from_stored(
        id: &PrincipalId,
        role: Role,
        audience: Option<Audience>,
        team_id: Option<DirectoryTeamId>,
    ) -> Option<Self> {
        match (Group::parse(id.as_str()), role, audience, team_id) {
            (None, role, None, None) => Some(Self::Person {
                id: PersonId::try_from(id.as_str()).ok()?,
                role,
            }),
            (Some(Ok(Group::Team(name))), Role::Reader, None, id) => Some(Self::Team { name, id }),
            (Some(Ok(Group::Everyone)), Role::Reader, Some(audience), None) => {
                Some(Self::Everyone { audience })
            }
            _ => None,
        }
    }

    /// The role the grant gives: a person's role, and Reader for a group.
    #[must_use]
    pub fn role(&self) -> Role {
        match self {
            Self::Person { role, .. } => *role,
            Self::Team { .. } | Self::Everyone { .. } => Role::Reader,
        }
    }

    /// The reader the grant opens the share to, which keys the grant.
    #[must_use]
    pub fn reader(&self) -> Reader {
        match self {
            Self::Person { id, .. } => Reader::Person(id.clone()),
            Self::Team { name, .. } => Reader::Group(Group::Team(name.clone())),
            Self::Everyone { .. } => Reader::Group(Group::Everyone),
        }
    }

    /// The id that keys the grant: a person's id, `team:<name>` or
    /// `everyone`.
    #[must_use]
    pub fn principal_id(&self) -> PrincipalId {
        self.reader().grantee()
    }

    /// The audience of an everyone grant, or `None` for any other grant.
    #[must_use]
    pub fn audience(&self) -> Option<&Audience> {
        match self {
            Self::Everyone { audience } => Some(audience),
            Self::Person { .. } | Self::Team { .. } => None,
        }
    }

    /// The directory id of a directory team's grant, or `None` for any
    /// other grant.
    #[must_use]
    pub fn team_id(&self) -> Option<&DirectoryTeamId> {
        match self {
            Self::Team { id, .. } => id.as_ref(),
            Self::Person { .. } | Self::Everyone { .. } => None,
        }
    }
}

impl fmt::Debug for Grantee {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Person { role, .. } => formatter
                .debug_struct("Person")
                .field("id", &crate::share::HiddenPrincipal)
                .field("role", role)
                .finish(),
            Self::Team { name, id } => formatter
                .debug_struct("Team")
                .field("name", name)
                .field("id", id)
                .finish(),
            Self::Everyone { audience } => formatter
                .debug_struct("Everyone")
                .field("audience", audience)
                .finish(),
        }
    }
}
