//! The [`Shares`] methods that read and change grants.

use super::{Actor, Shares, decided};
use crate::auth::Principal;
use crate::grant::{Grant, GrantRevoke, GrantWrite, Grantee, Granter, Revoker, Role};
use crate::person::Person;
use crate::person::PersonId;
use crate::response::Reader;
use crate::share::{Share, ShareId};
use crate::sharing::error::ShareError;
use crate::sharing::{
    Authority, ShareAction, Standing, Step, Target, TargetAction, decide_actor, decide_target,
};
use crate::store::{GrantStore, ShareStore};
use crate::teams::Teams;
use crate::time::Timestamp;

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// Reads what `person` is to `share`, as the target of a grant or a
    /// revoke.
    async fn target(&self, share: &Share, person: &PersonId) -> Result<Target, ShareError> {
        if share.owner() == person {
            return Ok(Target::Owner);
        }
        let grant = self
            .grants
            .get(share.id(), &Reader::Person(person.clone()))
            .await
            .map_err(|_| ShareError::Unavailable)?;
        Ok(Target::Person(grant.map(|grant| grant.role())))
    }

    /// Decides a grant or a revoke of `person` by `actor`, after the actor
    /// step, and answers the authority the actor acts under and the
    /// target's role as it was read.
    async fn decide_on_target(
        &self,
        actor: &Actor<'_>,
        id: &ShareId,
        action: ShareAction,
        on: TargetAction,
        person: &PersonId,
    ) -> Result<(Authority, Option<Role>), ShareError> {
        let (share, standing) = self.standing(actor, id).await?;
        let authority = match decide_actor(standing, action) {
            Step::ReadTarget(authority) => authority,
            Step::Refuse(refusal) => return Err(refusal.into()),
            // A grant or a revoke always depends on its target.
            Step::Allow => return Err(ShareError::Forbidden),
        };
        let target = self.target(&share, person).await?;
        decided(decide_target(authority, on, target))?;
        match target {
            Target::Person(role) => Ok((authority, role)),
            Target::Owner => Err(ShareError::OwnerCannotBeChanged),
        }
    }

    /// Gives the person `grantee` the role `role` on a
    /// share, or changes their role. The write applies only if their grant
    /// is still the one the service read, and, for an admin, only while
    /// the admin still holds the Admin grant.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`] for a
    /// caller who lacks the right or an admin whose grant ended,
    /// [`ShareError::OwnerCannotBeChanged`] when `grantee` is the owner,
    /// [`ShareError::GrantChanged`], [`ShareError::TooManyGrants`],
    /// [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub async fn grant(
        &self,
        who: &Principal,
        id: &ShareId,
        grantee: &Person,
        role: Role,
        at: Timestamp,
    ) -> Result<Grant, ShareError> {
        let actor = self.actor(who)?;
        let person = grantee.principal_id();
        let on = TargetAction::Grant(role);
        let (authority, expected) = self
            .decide_on_target(&actor, id, ShareAction::Grant, on, &person)
            .await?;
        let by = match authority {
            Authority::Owner => Granter::Owner(actor.id),
            Authority::Admin => Granter::Admin(actor.id),
        };
        let grantee = Grantee::Person { id: person, role };
        let write = GrantWrite::new(id.clone(), grantee, expected, by, at);
        Ok(self.grants.grant(write).await?)
    }

    /// Ends the grant of the person `grantee`. When `grantee` is the
    /// caller's own person, the caller leaves the share.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`],
    /// [`ShareError::OwnerCannotBeChanged`] when `grantee` is the owner,
    /// [`ShareError::GrantNotFound`] when `grantee` holds no grant,
    /// [`ShareError::HeldThroughGroup`] when the caller leaves a share that
    /// reaches them only through a team or an everyone grant,
    /// [`ShareError::GrantChanged`], [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn revoke(
        &self,
        who: &Principal,
        id: &ShareId,
        grantee: &Person,
    ) -> Result<(), ShareError> {
        let actor = self.actor(who)?;
        let person = grantee.principal_id();
        if person == actor.id {
            return self.leave(&actor, id).await;
        }
        let (authority, current) = self
            .decide_on_target(
                &actor,
                id,
                ShareAction::Revoke,
                TargetAction::Revoke,
                &person,
            )
            .await?;
        let expected = current.ok_or(ShareError::GrantNotFound)?;
        let by = match authority {
            Authority::Owner => Revoker::Owner(actor.id),
            Authority::Admin => Revoker::Admin(actor.id),
        };
        let revoke = GrantRevoke::new(id.clone(), Reader::Person(person), expected, by);
        Ok(self.grants.revoke(revoke).await?)
    }

    /// Ends the actor's own grant. An actor whose standing comes only from
    /// a team or an everyone grant holds no grant of their own, and is
    /// refused with [`ShareError::HeldThroughGroup`] before any write, so
    /// no retry is asked of them.
    async fn leave(&self, actor: &Actor<'_>, id: &ShareId) -> Result<(), ShareError> {
        let (_, standing) = self.admit(actor, id, ShareAction::Leave).await?;
        match standing {
            Standing::Admin | Standing::Reader => {}
            Standing::Owner => return Err(ShareError::OwnerCannotBeChanged),
            Standing::Stranger => return Err(ShareError::NotFound),
        }
        let own = self
            .grants
            .get(id, &Reader::Person(actor.id.clone()))
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let expected = own
            .map(|grant| grant.role())
            .ok_or(ShareError::HeldThroughGroup)?;
        let revoke = GrantRevoke::new(
            id.clone(),
            Reader::Person(actor.id.clone()),
            expected,
            Revoker::Grantee,
        );
        Ok(self.grants.revoke(revoke).await?)
    }

    /// The grants of a share, for its owner and its admins.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`], [`ShareError::Forbidden`] for a
    /// reader, [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn grants(&self, who: &Principal, id: &ShareId) -> Result<Vec<Grant>, ShareError> {
        let actor = self.actor(who)?;
        self.admit(&actor, id, ShareAction::ListGrants).await?;
        self.grants
            .of_share(id)
            .await
            .map_err(|_| ShareError::Unavailable)
    }
}
