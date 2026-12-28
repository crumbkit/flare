//! The in-memory [`GrantStore`].

use super::MemoryShareStore;
use super::locked;
use super::share_link::ShareLink;
use crate::grant::{MAX_GRANTS, Role};
use crate::store::{GrantStore, GrantStoreError};
use crate::teams::Group;
use crate::usage::{Tally, UsageError};
use crate::{
    Grant, GrantRevoke, GrantWrite, ListKey, Listing, PersonId, PrincipalId, Reader, ShareId,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The grants of each share, by grantee.
type Grants = BTreeMap<ShareId, BTreeMap<PrincipalId, Grant>>;

/// A [`GrantStore`] that keeps its grants in memory. Every operation is one
/// step under one lock, so the item a write checks is the item it changes.
/// A clone reads and writes the same state, so a test can hand one clone
/// to the API and count usage from another.
///
/// Until a [`MemoryShareDeletes`](super::MemoryShareDeletes) links it to a
/// share store, the store cannot see shares and writes under any share id.
#[derive(Default, Clone)]
pub struct MemoryGrantStore {
    state: Arc<Mutex<Grants>>,
    shares: ShareLink,
}

impl std::fmt::Debug for MemoryGrantStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryGrantStore")
            .finish_non_exhaustive()
    }
}

impl MemoryGrantStore {
    /// Builds an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Answers `StaleAuthority` unless `admin`, when there is one, holds an
/// Admin grant among `grants`.
fn check_admin(
    grants: Option<&BTreeMap<PrincipalId, Grant>>,
    admin: Option<&PersonId>,
) -> Result<(), GrantStoreError> {
    let Some(admin) = admin else {
        return Ok(());
    };
    let role = grants
        .and_then(|grants| grants.get(admin.as_principal()))
        .map(Grant::role);
    if role == Some(Role::Admin) {
        Ok(())
    } else {
        Err(GrantStoreError::StaleAuthority)
    }
}

impl MemoryGrantStore {
    /// Refuses grants on a share that `shares` does not hold or that a
    /// delete marked, from now on.
    pub(super) fn link_shares(&self, shares: &MemoryShareStore) {
        self.shares.link(shares);
    }

    /// Removes every grant of `share` and answers how many there were.
    pub(super) fn forget(&self, share: &ShareId) -> Option<u64> {
        let removed = locked(&self.state)?
            .remove(share)
            .map_or(0, |grants| grants.len());
        Some(u64::try_from(removed).unwrap_or(u64::MAX))
    }

    /// Adds each share with a grant to everyone to `tally`, reading one
    /// item per grant, and leaves out a share that a delete marked.
    pub(super) fn tally(&self, tally: &mut Tally<'_>) -> Result<(), UsageError> {
        let everyone = Group::Everyone.principal_id();
        let state = locked(&self.state).ok_or(UsageError::Unavailable)?;
        for (share, grants) in state.iter() {
            if self.shares.marked(share).ok_or(UsageError::Unavailable)? {
                continue;
            }
            tally.read(u64::try_from(grants.len()).unwrap_or(u64::MAX))?;
            if grants.contains_key(&everyone) {
                tally.everyone();
            }
        }
        Ok(())
    }
}

impl GrantStore for MemoryGrantStore {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        let mut state = locked(&self.state).ok_or(GrantStoreError::Unavailable)?;
        if self
            .shares
            .refuses(write.share())
            .ok_or(GrantStoreError::Unavailable)?
        {
            return Err(GrantStoreError::ShareMissingOrDeleting);
        }
        let share = state.get(write.share());
        check_admin(share, write.by().admin())?;
        let current = share.and_then(|grants| grants.get(&write.grantee().principal_id()));
        let current_role = current.map(Grant::role);
        if current_role != write.expected() {
            return Err(GrantStoreError::Changed {
                current: current_role,
            });
        }
        let count = share.map_or(0, BTreeMap::len);
        if current.is_none() && count >= MAX_GRANTS {
            return Err(GrantStoreError::TooMany);
        }
        let grant = write.applied(current);
        state
            .entry(write.share().clone())
            .or_default()
            .insert(write.grantee().principal_id(), grant.clone());
        Ok(grant)
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        let mut state = locked(&self.state).ok_or(GrantStoreError::Unavailable)?;
        let share = state.get(revoke.share());
        check_admin(share, revoke.by().admin())?;
        let held = share.and_then(|grants| grants.get(&revoke.grantee().grantee()));
        let current = held.map(Grant::role);
        let other_id = revoke
            .team_id()
            .is_some_and(|team_id| held.and_then(Grant::team_id) != Some(team_id));
        if current != Some(revoke.expected()) || other_id {
            return Err(GrantStoreError::Changed { current });
        }
        if let Some(grants) = state.get_mut(revoke.share()) {
            grants.remove(&revoke.grantee().grantee());
            if grants.is_empty() {
                state.remove(revoke.share());
            }
        }
        Ok(())
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &Reader,
    ) -> Result<Option<Grant>, GrantStoreError> {
        let state = locked(&self.state).ok_or(GrantStoreError::Unavailable)?;
        Ok(state
            .get(share)
            .and_then(|grants| grants.get(&grantee.grantee()))
            .cloned())
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        let state = locked(&self.state).ok_or(GrantStoreError::Unavailable)?;
        let mut grants: Vec<Grant> = state
            .get(share)
            .map(|grants| grants.values().cloned().collect())
            .unwrap_or_default();
        grants.sort_by_key(|grant| (grant.created(), grant.grantee().principal_id()));
        Ok(grants)
    }

    async fn granted_page(
        &self,
        grantee: &Reader,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<Listing<Grant>, GrantStoreError> {
        let state = locked(&self.state).ok_or(GrantStoreError::Unavailable)?;
        let grantee = grantee.grantee();
        let mut grants: Vec<Grant> = state
            .values()
            .filter_map(|grants| grants.get(&grantee).cloned())
            .filter(|grant| after.is_none_or(|key| key.precedes(&ListKey::of_grant(grant))))
            .collect();
        grants.sort_by_key(ListKey::of_grant);
        Ok(Listing::bounded(grants, limit.max(1)))
    }
}
