//! The [`Shares`] methods that write and end group grants.
//!
//! | Action | Owner | Admin | Reader | Stranger |
//! | --- | --- | --- | --- | --- |
//! | Grant a team they belong to | yes | yes | forbidden | not found |
//! | Grant a team they do not belong to | team not found | team not found | forbidden | not found |
//! | Revoke a team grant | yes, any team | only a team they belong to | forbidden | not found |
//! | Grant or revoke everyone | yes | forbidden | forbidden | not found |
//!
//! A group grant is always Reader. An everyone grant records the audience
//! of the deployment's admit rule. Under a rule that admits anyone it
//! records `signed-in` while the deployment's `everyone_signed_in` setting
//! is on, and is refused with [`ShareError::EveryoneUnbounded`] while it is
//! off.
//!
//! A team grant reads the granter's teams with their directory ids in one
//! read, then when the team was created and its directory id in another,
//! before its write and again after it; the first two must agree on the
//! id. The grant records the directory
//! id, and opens only while the team keeps it. When the team was deleted,
//! or deleted and created again, or its directory id changed, in between,
//! the grant removes itself and answers [`ShareError::TeamNotFound`], so a
//! grant never outlives a delete that swept the team's grants before the
//! grant was written, and never records an id the team had only briefly.

use super::{Actor, Shares};
use crate::auth::Principal;
use crate::grant::{Grant, GrantRevoke, GrantWrite, Grantee, Granter, Revoker, Role};
use crate::response::Reader;
use crate::share::ShareId;
use crate::sharing::error::ShareError;
use crate::sharing::{Authority, ShareAction, Step, decide_actor};
use crate::store::{GrantStore, GrantStoreError, ListKey, ShareStore};
use crate::teams::{Audience, Group, JoinedTeam, TeamListing, Teams};
use crate::time::Timestamp;

/// The refusal of the team that `group` names, holding the name the caller
/// sent. Everyone names no team; a grant to everyone never reaches a team
/// check, so it answers `Unavailable` if it ever did.
fn team_not_found(group: &Group) -> ShareError {
    match group {
        Group::Team(name) => ShareError::TeamNotFound(name.clone()),
        Group::Everyone => ShareError::Unavailable,
    }
}

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// The authority under which `actor` grants or revokes on the share.
    async fn authority(
        &self,
        actor: &Actor<'_>,
        id: &ShareId,
        action: ShareAction,
    ) -> Result<Authority, ShareError> {
        let (_, standing) = self.standing(actor, id).await?;
        match decide_actor(standing, action) {
            Step::ReadTarget(authority) => Ok(authority),
            Step::Refuse(refusal) => Err(refusal.into()),
            Step::Allow => Err(ShareError::Forbidden),
        }
    }

    /// The active team of `group` that `actor` belongs to, with its
    /// directory id from the same read, or `None` when `group` is
    /// everyone.
    async fn member_of(
        &self,
        actor: &Actor<'_>,
        group: &Group,
    ) -> Result<Option<JoinedTeam>, ShareError> {
        let Group::Team(name) = group else {
            return Ok(None);
        };
        let mine = self
            .teams
            .joined(actor.person)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        mine.into_iter()
            .find(|team| team.name() == name)
            .map(Some)
            .ok_or_else(|| ShareError::TeamNotFound(name.clone()))
    }

    /// The audience a new grant to `group` records.
    fn audience_for(&self, group: &Group) -> Result<Option<Audience>, ShareError> {
        match group {
            Group::Team(_) => Ok(None),
            Group::Everyone => self
                .admission
                .audience(self.everyone_signed_in)
                .map(Some)
                .ok_or(ShareError::EveryoneUnbounded),
        }
    }

    /// Checks, before a share exists or before a grant's first write, that
    /// the caller as the share's owner could grant it to `group`.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`],
    /// [`ShareError::TeamNotFound`], [`ShareError::EveryoneUnbounded`] and
    /// [`ShareError::Unavailable`].
    pub async fn check_group(&self, who: &Principal, group: &Group) -> Result<(), ShareError> {
        let actor = self.actor(who)?;
        self.audience_for(group)?;
        self.member_of(&actor, group).await.map(|_| ())
    }

    /// Grants Reader on a share to a team or to everyone. A group that
    /// already holds the grant keeps it, and an everyone grant then records
    /// the current audience.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`] for a
    /// reader and for an admin who names everyone,
    /// [`ShareError::TeamNotFound`], [`ShareError::EveryoneUnbounded`],
    /// [`ShareError::GrantChanged`], [`ShareError::TooManyGrants`],
    /// [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub async fn grant_group(
        &self,
        who: &Principal,
        id: &ShareId,
        group: &Group,
        at: Timestamp,
    ) -> Result<Grant, ShareError> {
        let actor = self.actor(who)?;
        let authority = self.authority(&actor, id, ShareAction::Grant).await?;
        if *group == Group::Everyone && authority != Authority::Owner {
            return Err(ShareError::Forbidden);
        }
        let audience = self.audience_for(group)?;
        let joined = self.member_of(&actor, group).await?;
        let mark = self.team_mark(group).await?;
        // The id recorded is the one the granter's team had when their
        // membership was read; a read in between that answers another id,
        // or no team, means the teams changed, and the grant is refused.
        if let Some(team) = &joined
            && mark.as_ref().map(TeamListing::id) != Some(team.id())
        {
            return Err(team_not_found(group));
        }
        let reader = Reader::Group(group.clone());
        let current = self
            .grants
            .get(id, &reader)
            .await
            .map_err(|_| ShareError::Unavailable)?
            .map(|grant| grant.role());
        let by = match authority {
            Authority::Owner => Granter::Owner(actor.id.clone()),
            Authority::Admin => Granter::Admin(actor.id.clone()),
        };
        let team_id = mark.as_ref().and_then(|mark| mark.id().cloned());
        let grantee = match (group, audience) {
            (Group::Team(name), _) => Grantee::Team {
                name: name.clone(),
                id: team_id.clone(),
            },
            (Group::Everyone, Some(audience)) => Grantee::Everyone { audience },
            (Group::Everyone, None) => return Err(ShareError::EveryoneUnbounded),
        };
        let write = GrantWrite::new(id.clone(), grantee, current, by, at);
        let granted = self.grants.grant(write).await?;
        if self.team_mark(group).await? == mark {
            return Ok(granted);
        }
        // The undo ends only a grant that still records the id this call
        // wrote, so a grant another request wrote since stays.
        let revoke = GrantRevoke::new(id.clone(), reader, Role::Reader, Revoker::Grantee)
            .with_team_id(team_id);
        match self.grants.revoke(revoke).await {
            Ok(()) | Err(GrantStoreError::Changed { .. }) => Err(team_not_found(group)),
            Err(_) => Err(ShareError::Unavailable),
        }
    }

    /// When the team of `group` was created and its directory id, from one
    /// read, or `None` for everyone and for a team that is not active.
    async fn team_mark(&self, group: &Group) -> Result<Option<TeamListing>, ShareError> {
        let Group::Team(name) = group else {
            return Ok(None);
        };
        self.teams
            .listing(name)
            .await
            .map_err(|_| ShareError::Unavailable)
    }

    /// Ends the grant of `grantee` on `share`, read with `role`, as the
    /// grantee ending its own grant. The caller has decided that the grant
    /// ends, as when its team is deleted; no share's owner is asked. A grant whose role changed in between
    /// is ended under its new role. Answers `false` when no grant is left
    /// to end.
    pub(crate) async fn end_grant(
        &self,
        share: &ShareId,
        grantee: &Reader,
        role: Role,
    ) -> Result<bool, ShareError> {
        let mut expected = role;
        // A grant changes role at most once between two reads here, so a
        // second refusal is a store that cannot settle.
        for _ in 0..2 {
            let revoke =
                GrantRevoke::new(share.clone(), grantee.clone(), expected, Revoker::Grantee);
            match self.grants.revoke(revoke).await {
                Ok(()) => return Ok(true),
                Err(GrantStoreError::Changed { current: None }) => return Ok(false),
                Err(GrantStoreError::Changed {
                    current: Some(current),
                }) => expected = current,
                Err(_) => return Err(ShareError::Unavailable),
            }
        }
        Err(ShareError::Unavailable)
    }

    /// At most `limit` grants of `group` across shares that sort after
    /// `after`, newest first, and whether more follow.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::Unavailable`].
    pub(crate) async fn group_grants(
        &self,
        group: &Group,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<(Vec<Grant>, bool), ShareError> {
        let page = self
            .grants
            .granted_page(&Reader::Group(group.clone()), after, limit)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let more = page.truncated();
        Ok((page.into_items(), more))
    }

    /// Ends the grant of a team or of everyone. The owner ends any group
    /// grant, one to a team being deleted included; an admin ends a grant
    /// to a team they belong to.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`],
    /// [`ShareError::TeamNotFound`], [`ShareError::GrantNotFound`],
    /// [`ShareError::GrantChanged`], [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn revoke_group(
        &self,
        who: &Principal,
        id: &ShareId,
        group: &Group,
    ) -> Result<(), ShareError> {
        let actor = self.actor(who)?;
        let authority = self.authority(&actor, id, ShareAction::Revoke).await?;
        let by = match authority {
            Authority::Owner => Revoker::Owner(actor.id),
            Authority::Admin if *group == Group::Everyone => return Err(ShareError::Forbidden),
            Authority::Admin => {
                self.member_of(&actor, group).await?;
                Revoker::Admin(actor.id)
            }
        };
        let grantee = Reader::Group(group.clone());
        let current = self
            .grants
            .get(id, &grantee)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let expected = current
            .map(|grant| grant.role())
            .ok_or(ShareError::GrantNotFound)?;
        let revoke = GrantRevoke::new(id.clone(), grantee, expected, by);
        Ok(self.grants.revoke(revoke).await?)
    }
}
