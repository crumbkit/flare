//! The [`Shares`] methods that read group grants: whether a person opens a
//! share through a team or an everyone grant, and the grants of a share
//! with their state.
//!
//! A team grant opens while its team is active and has the directory id
//! that the grant recorded. A team flare keeps has no directory id, and
//! neither do its grants, so the two always agree. A directory team that
//! returns under another id, and a grant written before grants recorded
//! one, open nothing and show as dormant.

use super::{Actor, ListedGrant, Shares};
use crate::auth::Principal;
use crate::grant::{Grant, Grantee, Role};
use crate::person::Person;
use crate::response::Reader;
use crate::share::{Share, ShareId};
use crate::sharing::error::ShareError;
use crate::sharing::{ShareAction, Standing};
use crate::store::{GrantStore, ShareStore};
use crate::teams::{Group, JoinedTeam, TeamName, Teams};

/// The rank of a role, so the higher of two grants of one share wins.
pub(super) fn rank(role: Role) -> u8 {
    match role {
        Role::Admin => 2,
        Role::Reader => 1,
    }
}

/// Whether `grant`, a grant to the team `name`, opens through one of
/// `teams`: the team is among them and has the id the grant recorded.
pub(super) fn team_opens(teams: &[JoinedTeam], name: &TeamName, grant: &Grant) -> bool {
    teams
        .iter()
        .any(|team| team.name() == name && team.id() == grant.team_id())
}

/// The active teams of one caller, read once by [`Shares::caller_teams`]
/// so that the many access checks of one call, such as an Inbox call's,
/// read the caller's teams once in place of once per check. A check that
/// takes them sees a team the caller left after they were read as still
/// joined, so a call reads them after the list it checks again.
#[derive(Debug, Clone)]
pub(crate) struct CallerTeams(Vec<JoinedTeam>);

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// The caller's active teams, for the checks of one call.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub(crate) async fn caller_teams(&self, who: &Principal) -> Result<CallerTeams, ShareError> {
        let actor = self.actor(who)?;
        Ok(CallerTeams(self.active_teams(actor.person).await?))
    }

    /// What `actor` is to `share`, a share already read: its owner, or the
    /// role of the actor's own grant, or a reader through a group grant,
    /// or a stranger. The actor's teams are `known`, or read when a team
    /// grant needs them.
    pub(super) async fn standing_in(
        &self,
        actor: &Actor<'_>,
        share: &Share,
        known: Option<&CallerTeams>,
    ) -> Result<Standing, ShareError> {
        if share.owner() == &actor.id {
            return Ok(Standing::Owner);
        }
        let grant = self
            .grants
            .get(share.id(), &Reader::Person(actor.id.clone()))
            .await
            .map_err(|_| ShareError::Unavailable)?;
        Ok(match grant.map(|grant| grant.role()) {
            Some(Role::Admin) => Standing::Admin,
            Some(Role::Reader) => Standing::Reader,
            // A group grant gives Reader at most, so it is read only when
            // the actor holds no grant of their own.
            None if self.opens_through_group(actor, share.id(), known).await? => Standing::Reader,
            None => Standing::Stranger,
        })
    }

    /// The active teams that `person` belongs to, each with its directory
    /// id, from one read of the teams, so that no team's members and id
    /// come from two copies of a teams document.
    pub(super) async fn active_teams(
        &self,
        person: &Person,
    ) -> Result<Vec<JoinedTeam>, ShareError> {
        self.teams
            .joined(person)
            .await
            .map_err(|_| ShareError::Unavailable)
    }

    /// Whether `grant` records the directory id its team has now. A grant
    /// to a person or to everyone records none and always agrees.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::Unavailable`].
    pub(crate) async fn records_current_id(&self, grant: &Grant) -> Result<bool, ShareError> {
        let Grantee::Team { name, .. } = grant.grantee() else {
            return Ok(true);
        };
        let id = self
            .teams
            .directory_id(name)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        Ok(id.as_ref() == grant.team_id())
    }

    /// Whether `grant`, an everyone grant, opens its share to `who`.
    pub(super) fn everyone_opens(&self, grant: &Grant, who: &Principal) -> bool {
        grant
            .audience()
            .is_some_and(|audience| self.admission.opens(audience, who, self.everyone_signed_in))
    }

    /// Whether the actor opens the share through one of its group grants.
    /// The share's group grants are read first, so a share with none never
    /// reads the teams, and teams that are `known` are not read at all. A
    /// failed read is `Unavailable` and never a partial answer.
    pub(super) async fn opens_through_group(
        &self,
        actor: &Actor<'_>,
        id: &ShareId,
        known: Option<&CallerTeams>,
    ) -> Result<bool, ShareError> {
        let grants = self
            .grants
            .of_share(id)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let mut read: Option<Vec<JoinedTeam>> = None;
        for grant in &grants {
            match grant.grantee() {
                Grantee::Everyone { .. } if self.everyone_opens(grant, actor.who) => {
                    return Ok(true);
                }
                Grantee::Team { name, .. } => {
                    if known.is_none() && read.is_none() {
                        read = Some(self.active_teams(actor.person).await?);
                    }
                    let teams = known.map_or(read.as_deref(), |known| Some(known.0.as_slice()));
                    if teams.is_some_and(|teams| team_opens(teams, name, grant)) {
                        return Ok(true);
                    }
                }
                Grantee::Person { .. } | Grantee::Everyone { .. } => {}
            }
        }
        Ok(false)
    }

    /// The groups through which `who` reads `id`: each team grant on it
    /// that opens through an active team the caller's person belongs to,
    /// and its everyone
    /// grant when the grant's audience covers them. The teams are read only
    /// when the share has a team grant.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub(crate) async fn groups_reading(
        &self,
        who: &Principal,
        id: &ShareId,
    ) -> Result<Vec<Group>, ShareError> {
        let person = self.person(who)?;
        let grants = self
            .grants
            .of_share(id)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let mut teams: Option<Vec<JoinedTeam>> = None;
        let mut groups = Vec::new();
        for grant in &grants {
            match grant.grantee() {
                Grantee::Everyone { .. } if self.everyone_opens(grant, who) => {
                    groups.push(Group::Everyone);
                }
                Grantee::Team { name, .. } => {
                    if teams.is_none() {
                        teams = Some(self.active_teams(person).await?);
                    }
                    if teams
                        .as_ref()
                        .is_some_and(|teams| team_opens(teams, name, grant))
                    {
                        groups.push(Group::Team(name.clone()));
                    }
                }
                Grantee::Person { .. } | Grantee::Everyone { .. } => {}
            }
        }
        Ok(groups)
    }

    /// The grants of a share, for its owner and its admins, each marked
    /// dormant when it is a grant to a team that is not active or no longer
    /// has the directory id the grant recorded. For an admin, a grant
    /// to a team the admin does not belong to is marked hidden, so no one
    /// outside a team learns its name.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`] for a
    /// reader, [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn listed_grants(
        &self,
        who: &Principal,
        id: &ShareId,
    ) -> Result<Vec<ListedGrant>, ShareError> {
        self.grants_and_standing(who, id)
            .await
            .map(|(listed, _)| listed)
    }

    /// The grants that [`Shares::listed_grants`] lists, with the caller's
    /// standing on the share, which says whether they own it.
    ///
    /// # Errors
    ///
    /// Returns the refusals of [`Shares::listed_grants`].
    pub async fn grants_and_standing(
        &self,
        who: &Principal,
        id: &ShareId,
    ) -> Result<(Vec<ListedGrant>, Standing), ShareError> {
        let actor = self.actor(who)?;
        let (_, standing) = self.admit(&actor, id, ShareAction::ListGrants).await?;
        let mine = if standing == Standing::Owner {
            None
        } else {
            Some(self.active_teams(actor.person).await?)
        };
        let grants = self
            .grants
            .of_share(id)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let mut listed = Vec::with_capacity(grants.len());
        for grant in grants {
            let (dormant, hidden) = match grant.grantee() {
                Grantee::Team { name, .. } => {
                    // Whether the team is active and its id come from one
                    // read, so the mark never joins two copies.
                    let listing = self
                        .teams
                        .listing(name)
                        .await
                        .map_err(|_| ShareError::Unavailable)?;
                    let dormant = listing.is_none_or(|listing| listing.id() != grant.team_id());
                    let hidden = mine
                        .as_ref()
                        .is_some_and(|mine| !mine.iter().any(|team| team.name() == name));
                    (dormant, hidden)
                }
                Grantee::Person { .. } | Grantee::Everyone { .. } => (false, false),
            };
            listed.push(ListedGrant {
                grant,
                dormant,
                hidden,
            });
        }
        Ok((listed, standing))
    }
}
