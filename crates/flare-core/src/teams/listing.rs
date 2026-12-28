//! [`JoinedTeam`] and [`TeamListing`]: what one read of the teams answers
//! about an active team, so that a caller never puts together a team's
//! members from one copy of a teams document and its id from another.

use super::names::{TeamId, TeamName};
use crate::time::Timestamp;

/// An active team that a person belongs to, with the id it has
/// in the same read, as [`Teams::joined`](super::Teams::joined) answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedTeam {
    name: TeamName,
    id: Option<TeamId>,
}

impl JoinedTeam {
    /// The team `name`, whose id is `id`, or `None` for a team
    /// without one.
    #[must_use]
    pub fn new(name: TeamName, id: Option<TeamId>) -> Self {
        Self { name, id }
    }

    /// The team's name.
    #[must_use]
    pub fn name(&self) -> &TeamName {
        &self.name
    }

    /// The team's id, or `None` for a team without one.
    #[must_use]
    pub fn id(&self) -> Option<&TeamId> {
        self.id.as_ref()
    }
}

/// When an active team was created and its id, read together,
/// as [`Teams::listing`](super::Teams::listing) answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamListing {
    since: Timestamp,
    id: Option<TeamId>,
}

impl TeamListing {
    /// A team created at `since`, whose id is `id`, or `None`
    /// for a team without one.
    #[must_use]
    pub fn new(since: Timestamp, id: Option<TeamId>) -> Self {
        Self { since, id }
    }

    /// When the team was created.
    #[must_use]
    pub fn since(&self) -> Timestamp {
        self.since
    }

    /// The team's id, or `None` for a team without one.
    #[must_use]
    pub fn id(&self) -> Option<&TeamId> {
        self.id.as_ref()
    }
}
