//! The [`Shares`] methods that list the caller's shares and the shares
//! granted to the caller, whole or one page after a key.

use super::groups::{CallerTeams, rank, team_opens};
use super::{Actor, OwnedPage, SharedWithMe, Shares, allowed};
use crate::auth::Principal;
use crate::grant::{Grant, Grantee};
use crate::response::Reader;
use crate::share::{Listing, MAX_LISTED, Share, ShareId};
use crate::sharing::error::ShareError;
use crate::sharing::{ShareAction, Standing, decide_actor};
use crate::store::{GrantStore, ListKey, ListPage, ShareStore, ShareStoreError};
use crate::teams::{Group, Teams};
use crate::time::Timestamp;
use std::collections::HashMap;

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// What the caller is to `listed`, a share that
    /// [`Shares::shared_with_me`] just answered, worked out again with the
    /// caller's `teams` read after the list, so a grant revoked since the
    /// list was read refuses the share. The share itself is not read a
    /// second time.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`] when the caller can no longer read
    /// `listed`, [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub(crate) async fn still_readable(
        &self,
        who: &Principal,
        listed: &Share,
        teams: &CallerTeams,
    ) -> Result<Standing, ShareError> {
        let actor = self.actor(who)?;
        let standing = self.standing_in(&actor, listed, Some(teams)).await?;
        allowed(decide_actor(standing, ShareAction::Read))?;
        Ok(standing)
    }

    /// [`Shares::readable`] with the caller's `teams` already read.
    ///
    /// # Errors
    ///
    /// Returns the refusals of [`Shares::readable`].
    pub(crate) async fn readable_with(
        &self,
        who: &Principal,
        id: &ShareId,
        teams: &CallerTeams,
    ) -> Result<(Share, Standing), ShareError> {
        let actor = self.actor(who)?;
        let share = self.shares.get(id).await?;
        let standing = self.standing_in(&actor, &share, Some(teams)).await?;
        allowed(decide_actor(standing, ShareAction::Read))?;
        Ok((share, standing))
    }

    /// The shares that the caller owns, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn mine(&self, who: &Principal) -> Result<Listing<Share>, ShareError> {
        let page = self.mine_page(who, None, MAX_LISTED).await?;
        let truncated = page.next.is_some();
        Ok(Listing::with_truncated(page.items, truncated))
    }

    /// At most `limit` of the shares that the caller owns that sort after
    /// `after`, newest first and then by id, the key of the last one when
    /// more follow, and the count of every share the caller owns. A `limit`
    /// above [`MAX_LISTED`] reads [`MAX_LISTED`], and a `limit` of 0 reads
    /// one. The count comes from the same read as the page.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`].
    pub async fn mine_page(
        &self,
        who: &Principal,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<OwnedPage, ShareError> {
        let actor = self.actor(who)?.id;
        // This reads the owner's whole list and applies the key and the
        // limit here, where a store-side key would read only the page. An
        // owner holds at most MAX_SHARES_PER_OWNER (500) shares, which
        // equals MAX_LISTED, so `owned_by` always returns the whole list
        // and one read of at most 500 shares serves every page. When
        // MAX_SHARES_PER_OWNER rises above MAX_LISTED, `ShareStore` needs
        // an `owned_page` with a key, as `GrantStore::granted_page` has.
        let owned = self
            .shares
            .owned_by(&actor)
            .await
            .map_err(|_| ShareError::Unavailable)?;
        let truncated = owned.truncated();
        let total = owned.items().len();
        let following: Vec<Share> = owned
            .into_items()
            .into_iter()
            .filter(|share| after.is_none_or(|key| key.precedes(&ListKey::of_share(share))))
            .collect();
        let page = Listing::bounded(following, limit.max(1));
        let more = page.truncated() || truncated;
        let items = page.into_items();
        let next = more.then(|| items.last().map(ListKey::of_share)).flatten();
        Ok(OwnedPage { items, next, total })
    }

    /// The shares granted to the caller, directly or through an active
    /// team, newest grant first, each with the caller's highest role. With
    /// `everyone`, the shares open to everyone whose audience covers the
    /// caller are listed too. A grant whose share no longer exists, and a
    /// share the caller owns, are left out.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`] when a store fails.
    pub async fn shared_with_me(
        &self,
        who: &Principal,
        everyone: bool,
    ) -> Result<Listing<SharedWithMe>, ShareError> {
        let page = self
            .shared_with_me_page(who, everyone, None, MAX_LISTED)
            .await?;
        let truncated = page.next.is_some();
        Ok(Listing::with_truncated(page.items, truncated))
    }

    /// The shares granted to the caller whose grants sort after `after`,
    /// newest grant first and then by share, read from at most `limit`
    /// grants, and the key of the last grant read when more follow.
    ///
    /// The page merges the caller's own grants, the grants of each active
    /// team the caller belongs to and, with `everyone`, the everyone grants.
    /// A team grant whose recorded directory id differs from the team's id
    /// now is dropped after the merge, as an everyone grant that does not
    /// cover the caller is.
    /// Each list is read after `after` and at most `limit` deep, so the
    /// first `limit` grants of the merge are exact, and the next key is the
    /// last of those. Everyone grants whose audience does not cover the
    /// caller are dropped after the merge is cut to `limit`, so the key
    /// never passes an everyone grant that was not read. A share that two
    /// of the remaining grants name is listed once on a page, with the
    /// higher role. When its grants fall on two pages, it is listed on
    /// each.
    ///
    /// A grant whose share no longer exists, a share the caller owns, and
    /// an everyone grant that does not open to the caller are left out, and
    /// the key still passes them, so a page can hold fewer than `limit`
    /// entries and have a next key. A `limit` above
    /// [`MAX_LISTED`] reads [`MAX_LISTED`] grants, and a `limit` of 0 reads
    /// one.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and
    /// [`ShareError::Unavailable`] when a store fails.
    pub async fn shared_with_me_page(
        &self,
        who: &Principal,
        everyone: bool,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<ListPage<SharedWithMe>, ShareError> {
        let Actor {
            id: actor, person, ..
        } = self.actor(who)?;
        let limit = limit.clamp(1, MAX_LISTED);
        let teams = self.active_teams(person).await?;
        let mut lists = vec![Reader::Person(actor.clone())];
        lists.extend(
            teams
                .iter()
                .map(|team| Reader::Group(Group::Team(team.name().clone()))),
        );
        if everyone {
            lists.push(Reader::Group(Group::Everyone));
        }
        let mut grants: Vec<Grant> = Vec::new();
        let mut more = false;
        for list in &lists {
            let read = self
                .grants
                .granted_page(list, after, limit)
                .await
                .map_err(|_| ShareError::Unavailable)?;
            more |= read.truncated();
            grants.extend(read.into_items());
        }
        grants.sort_by_key(ListKey::of_grant);
        if grants.len() > limit {
            more = true;
            grants.truncate(limit);
        }
        let next = more.then(|| grants.last().map(ListKey::of_grant)).flatten();
        let mut order: Vec<ShareId> = Vec::with_capacity(grants.len());
        let mut best: HashMap<ShareId, Reached> = HashMap::new();
        let opens = |grant: &Grant| match grant.grantee() {
            Grantee::Everyone { .. } => self.everyone_opens(grant, who),
            Grantee::Team { name, .. } => team_opens(&teams, name, grant),
            Grantee::Person { .. } => true,
        };
        for grant in grants.into_iter().filter(opens) {
            let group = match grant.reader() {
                Reader::Group(group) => Some(group),
                Reader::Person(_) => None,
            };
            match best.get_mut(grant.share()) {
                None => {
                    order.push(grant.share().clone());
                    best.insert(grant.share().clone(), Reached::from(grant, group));
                }
                Some(held) => held.add(grant, group),
            }
        }
        let mut entries = Vec::with_capacity(order.len());
        for id in order {
            let Some(reached) = best.remove(&id) else {
                continue;
            };
            match self.shares.get(&id).await {
                Ok(share) if share.owner() == &actor => {}
                Ok(share) => entries.push(SharedWithMe {
                    share,
                    role: reached.grant.role(),
                    direct: reached.direct,
                    groups: reached.groups,
                    granted: reached.granted,
                }),
                Err(ShareStoreError::NotFound) => {}
                Err(_) => return Err(ShareError::Unavailable),
            }
        }
        Ok(ListPage::new(entries, next))
    }
}

/// How the grants of one listed share reached the caller: the grant with
/// the highest role, whether one names the caller, the groups whose grants
/// were read and the newest grant's time.
struct Reached {
    grant: Grant,
    direct: bool,
    groups: Vec<Group>,
    granted: Timestamp,
}

impl Reached {
    fn from(grant: Grant, group: Option<Group>) -> Self {
        let granted = grant.created();
        Self {
            direct: group.is_none(),
            groups: group.into_iter().collect(),
            granted,
            grant,
        }
    }

    fn add(&mut self, grant: Grant, group: Option<Group>) {
        self.granted = self.granted.max(grant.created());
        match group {
            None => self.direct = true,
            Some(group) if !self.groups.contains(&group) => self.groups.push(group),
            Some(_) => {}
        }
        if rank(grant.role()) > rank(self.grant.role()) {
            self.grant = grant;
        }
    }
}
