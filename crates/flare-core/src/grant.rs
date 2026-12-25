//! Grants: the people a share's owner, or an admin of it, opens it to.
//!
//! The owner of a share is a field of the share and has no grant. Every
//! other person who may open it holds one grant with a [`Role`].

use crate::name::PrincipalId;
use crate::person::PersonId;
use crate::share::{HiddenPrincipal, ShareId};
use crate::teams::{Audience, DirectoryTeamId};
use crate::time::Timestamp;
use std::fmt;

mod authority;

pub use authority::{Granter, Revoker};

/// The most grants one share has. A grant to a new person on a share that
/// has this many answers [`GrantStoreError::TooMany`](crate::GrantStoreError)
/// and writes nothing; a role change of a person who holds a grant still
/// applies, and a revoke frees a place.
pub const MAX_GRANTS: usize = 256;

/// What a grant lets its holder do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Reads every version of the share and its files, and may leave.
    Reader,
    /// Also lists the share's grants, grants and revokes readers, and may
    /// leave.
    Admin,
}

/// One grant on one share, to a person or to a group. A group's grantee
/// is its [`Group::principal_id`](crate::Group::principal_id).
#[derive(Clone, PartialEq, Eq)]
pub struct Grant {
    share: ShareId,
    grantee: PrincipalId,
    role: Role,
    granted_by: PersonId,
    created: Timestamp,
    audience: Option<Audience>,
    team_id: Option<DirectoryTeamId>,
}

impl Grant {
    /// Builds a grant as a store read it back.
    #[must_use]
    pub fn new(
        share: ShareId,
        grantee: PrincipalId,
        role: Role,
        granted_by: PersonId,
        created: Timestamp,
    ) -> Self {
        Self {
            share,
            grantee,
            role,
            granted_by,
            created,
            audience: None,
            team_id: None,
        }
    }

    /// The same grant with the audience that an everyone grant recorded.
    #[must_use]
    pub fn with_audience(mut self, audience: Option<Audience>) -> Self {
        self.audience = audience;
        self
    }

    /// The audience of an everyone grant, or `None` for any other grant.
    #[must_use]
    pub fn audience(&self) -> Option<&Audience> {
        self.audience.as_ref()
    }

    /// The same grant with the directory id that a team grant recorded.
    #[must_use]
    pub fn with_team_id(mut self, team_id: Option<DirectoryTeamId>) -> Self {
        self.team_id = team_id;
        self
    }

    /// The directory id of the team when a grant to a directory team was
    /// written, or `None` for any other grant. The grant opens only while
    /// the team still has this id.
    #[must_use]
    pub fn team_id(&self) -> Option<&DirectoryTeamId> {
        self.team_id.as_ref()
    }

    /// The share.
    #[must_use]
    pub fn share(&self) -> &ShareId {
        &self.share
    }

    /// The person who holds the grant.
    #[must_use]
    pub fn grantee(&self) -> &PrincipalId {
        &self.grantee
    }

    /// The role.
    #[must_use]
    pub fn role(&self) -> Role {
        self.role
    }

    /// The person who wrote the grant's current role.
    #[must_use]
    pub fn granted_by(&self) -> &PersonId {
        &self.granted_by
    }

    /// When the person was first granted the share. A role change keeps it.
    #[must_use]
    pub fn created(&self) -> Timestamp {
        self.created
    }
}

impl fmt::Debug for Grant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Grant")
            .field("share", &self.share)
            .field("grantee", &HiddenPrincipal)
            .field("role", &self.role)
            .field("granted_by", &HiddenPrincipal)
            .field("created", &self.created)
            .field("audience", &self.audience)
            .field("team_id", &self.team_id)
            .finish()
    }
}

/// A grant to write: give `grantee` the role `role` on `share`, if the
/// grantee's role is still `expected`. Only this crate builds one.
#[derive(Clone, PartialEq, Eq)]
pub struct GrantWrite {
    share: ShareId,
    grantee: PrincipalId,
    role: Role,
    expected: Option<Role>,
    by: Granter,
    created: Timestamp,
    audience: Option<Audience>,
    team_id: Option<DirectoryTeamId>,
}

impl GrantWrite {
    pub(crate) fn new(
        share: ShareId,
        grantee: PrincipalId,
        role: Role,
        expected: Option<Role>,
        by: Granter,
        created: Timestamp,
    ) -> Self {
        Self {
            share,
            grantee,
            role,
            expected,
            by,
            created,
            audience: None,
            team_id: None,
        }
    }

    /// The same write, recording `audience` on an everyone grant.
    #[must_use]
    pub(crate) fn with_audience(mut self, audience: Option<Audience>) -> Self {
        self.audience = audience;
        self
    }

    /// The audience the write records, for an everyone grant.
    #[must_use]
    pub fn audience(&self) -> Option<&Audience> {
        self.audience.as_ref()
    }

    /// The same write, recording the directory id of a team grant's team.
    #[must_use]
    pub(crate) fn with_team_id(mut self, team_id: Option<DirectoryTeamId>) -> Self {
        self.team_id = team_id;
        self
    }

    /// The directory id the write records, for a grant to a directory team.
    #[must_use]
    pub fn team_id(&self) -> Option<&DirectoryTeamId> {
        self.team_id.as_ref()
    }

    /// The share.
    #[must_use]
    pub fn share(&self) -> &ShareId {
        &self.share
    }

    /// The person the grant is for.
    #[must_use]
    pub fn grantee(&self) -> &PrincipalId {
        &self.grantee
    }

    /// The role to give.
    #[must_use]
    pub fn role(&self) -> Role {
        self.role
    }

    /// The role the writer saw, or `None` when the grantee held no grant.
    #[must_use]
    pub fn expected(&self) -> Option<Role> {
        self.expected
    }

    /// The authority the write acts under.
    #[must_use]
    pub fn by(&self) -> &Granter {
        &self.by
    }

    /// When the grant is written. A store keeps it only for a new grant.
    #[must_use]
    pub fn created(&self) -> Timestamp {
        self.created
    }

    /// The grant a store holds after it applies this write over `kept`,
    /// the grant it replaces, whose time of first grant it keeps.
    #[must_use]
    pub fn applied(&self, kept: Option<&Grant>) -> Grant {
        Grant::new(
            self.share.clone(),
            self.grantee.clone(),
            self.role,
            self.by.principal().clone(),
            kept.map_or(self.created, Grant::created),
        )
        .with_audience(self.audience.clone())
        .with_team_id(self.team_id.clone())
    }
}

impl fmt::Debug for GrantWrite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GrantWrite")
            .field("share", &self.share)
            .field("grantee", &HiddenPrincipal)
            .field("role", &self.role)
            .field("expected", &self.expected)
            .field("by", &self.by)
            .field("created", &self.created)
            .field("audience", &self.audience)
            .field("team_id", &self.team_id)
            .finish()
    }
}

/// A grant to end: remove `grantee`'s grant on `share`, if its role is still
/// `expected` and, when the revoke names a directory id, the grant still
/// records that id. Only this crate builds one.
#[derive(Clone, PartialEq, Eq)]
pub struct GrantRevoke {
    share: ShareId,
    grantee: PrincipalId,
    expected: Role,
    by: Revoker,
    team_id: Option<DirectoryTeamId>,
}

impl GrantRevoke {
    pub(crate) fn new(share: ShareId, grantee: PrincipalId, expected: Role, by: Revoker) -> Self {
        Self {
            share,
            grantee,
            expected,
            by,
            team_id: None,
        }
    }

    /// The same revoke, ending the grant only while it records `team_id`.
    #[must_use]
    pub(crate) fn with_team_id(mut self, team_id: Option<DirectoryTeamId>) -> Self {
        self.team_id = team_id;
        self
    }

    /// The directory id the grant must still record, or `None` when the
    /// revoke checks the role alone.
    #[must_use]
    pub fn team_id(&self) -> Option<&DirectoryTeamId> {
        self.team_id.as_ref()
    }

    /// The share.
    #[must_use]
    pub fn share(&self) -> &ShareId {
        &self.share
    }

    /// The person whose grant ends.
    #[must_use]
    pub fn grantee(&self) -> &PrincipalId {
        &self.grantee
    }

    /// The role the writer saw.
    #[must_use]
    pub fn expected(&self) -> Role {
        self.expected
    }

    /// The authority the revoke acts under.
    #[must_use]
    pub fn by(&self) -> &Revoker {
        &self.by
    }
}

impl fmt::Debug for GrantRevoke {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GrantRevoke")
            .field("share", &self.share)
            .field("grantee", &HiddenPrincipal)
            .field("expected", &self.expected)
            .field("by", &self.by)
            .field("team_id", &self.team_id)
            .finish()
    }
}

#[cfg(test)]
mod tests;
