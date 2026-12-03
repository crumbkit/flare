//! Memory stores that count every read call, for the tests that bound how
//! many store reads one service call makes, and that can stand in for a
//! revoke or a team leave that lands just after the shared-with-me list is
//! read. Each store (share, grant, response, comment and team) adds one to
//! a counter it shares with the others for each call that reads. Writes
//! are not counted.

use flare_core::memory::{
    MemoryCommentStore, MemoryGrantStore, MemoryResponseStore, MemoryShareStore, MemoryTeamStore,
};
use flare_core::{
    Added, Comment, CommentBody, CommentEvent, CommentId, CommentStore, CommentStoreError, Grant,
    GrantRevoke, GrantStore, GrantStoreError, GrantWrite, IndexEntry, ListKey, Listing, NewComment,
    NewEntry, NewLink, NewShare, NewVersion, Person, Position, PrincipalId, Reader, ResponseLink,
    ResponseStore, ResponseStoreError, Share, ShareId, ShareStore, ShareStoreError, ShareVersion,
    SharedVersion, Team, TeamName, TeamStore, TeamStoreError, Timestamp,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct ProbeState {
    reads: AtomicUsize,
    /// Grants that a listing read removes once it has answered.
    revoke_after_listing: Mutex<Vec<(ShareId, PrincipalId)>>,
    /// Grants removed, which every later grant read leaves out.
    revoked: Mutex<HashSet<(ShareId, PrincipalId)>>,
    /// Teams whose members a listing read removes once it has answered.
    leave_after_listing: Mutex<Vec<TeamName>>,
    /// Teams left, which every later `teams_of` leaves out.
    left: Mutex<HashSet<TeamName>>,
}

/// The read counter and the switches that every [`Counted`] store of one
/// test shares.
#[derive(Debug, Clone, Default)]
pub(crate) struct Probe(Arc<ProbeState>);

impl Probe {
    /// The reads counted since the last call, which it resets.
    pub(crate) fn take_reads(&self) -> usize {
        self.0.reads.swap(0, Ordering::SeqCst)
    }

    /// Makes the grant of `grantee` on `share` disappear from every grant
    /// read after the next `granted_page`, as a revoke that lands just
    /// after the listing does.
    pub(crate) fn revoke_after_listing(&self, share: ShareId, grantee: PrincipalId) {
        self.0
            .revoke_after_listing
            .lock()
            .unwrap()
            .push((share, grantee));
    }

    /// Makes `team` disappear from every `teams_of` after the next
    /// `granted_page`, as a removal from the team that lands just after
    /// the listing does.
    pub(crate) fn leave_after_listing(&self, team: TeamName) {
        self.0.leave_after_listing.lock().unwrap().push(team);
    }

    fn one(&self) {
        self.0.reads.fetch_add(1, Ordering::SeqCst);
    }

    fn listed(&self) {
        let pending: Vec<_> = self
            .0
            .revoke_after_listing
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        self.0.revoked.lock().unwrap().extend(pending);
        let teams: Vec<_> = self
            .0
            .leave_after_listing
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        self.0.left.lock().unwrap().extend(teams);
    }

    fn is_revoked(&self, share: &ShareId, grantee: &PrincipalId) -> bool {
        self.0
            .revoked
            .lock()
            .unwrap()
            .contains(&(share.clone(), grantee.clone()))
    }

    fn has_left(&self, team: &TeamName) -> bool {
        self.0.left.lock().unwrap().contains(team)
    }
}

/// A store that counts each read call it passes on in `probe`.
#[derive(Debug)]
pub(crate) struct Counted<T> {
    inner: T,
    probe: Probe,
}

impl<T> Counted<T> {
    pub(crate) fn new(inner: T, probe: &Probe) -> Self {
        Self {
            inner,
            probe: probe.clone(),
        }
    }
}

impl ShareStore for Counted<MemoryShareStore> {
    async fn create(&self, new: NewShare) -> Result<Share, ShareStoreError> {
        self.inner.create(new).await
    }

    async fn get(&self, id: &ShareId) -> Result<Share, ShareStoreError> {
        self.probe.one();
        self.inner.get(id).await
    }

    async fn publish(
        &self,
        id: &ShareId,
        version: NewVersion,
    ) -> Result<ShareVersion, ShareStoreError> {
        self.inner.publish(id, version).await
    }

    async fn version(
        &self,
        id: &ShareId,
        number: ShareVersion,
    ) -> Result<SharedVersion, ShareStoreError> {
        self.probe.one();
        self.inner.version(id, number).await
    }

    async fn owned_by(&self, owner: &PrincipalId) -> Result<Listing<Share>, ShareStoreError> {
        self.probe.one();
        self.inner.owned_by(owner).await
    }
}

impl GrantStore for Counted<MemoryGrantStore> {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        self.inner.grant(write).await
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        self.inner.revoke(revoke).await
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &PrincipalId,
    ) -> Result<Option<Grant>, GrantStoreError> {
        self.probe.one();
        if self.probe.is_revoked(share, grantee) {
            return Ok(None);
        }
        self.inner.get(share, grantee).await
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        self.probe.one();
        let mut grants = self.inner.of_share(share).await?;
        grants.retain(|grant| !self.probe.is_revoked(share, grant.grantee()));
        Ok(grants)
    }

    async fn granted_page(
        &self,
        grantee: &PrincipalId,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<Listing<Grant>, GrantStoreError> {
        self.probe.one();
        let read = self.inner.granted_page(grantee, after, limit).await;
        self.probe.listed();
        read
    }
}

impl ResponseStore for Counted<MemoryResponseStore> {
    async fn link(&self, link: NewLink) -> Result<ResponseLink, ResponseStoreError> {
        self.inner.link(link).await
    }

    async fn head(&self) -> Result<Position, ResponseStoreError> {
        self.probe.one();
        self.inner.head().await
    }

    async fn to_flare(
        &self,
        flare: &ShareId,
        after: Position,
        upto: Position,
        limit: usize,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.probe.one();
        self.inner.to_flare(flare, after, upto, limit).await
    }

    async fn to_flare_newest(
        &self,
        flare: &ShareId,
        before: Position,
        limit: usize,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.probe.one();
        self.inner.to_flare_newest(flare, before, limit).await
    }

    async fn of_response(
        &self,
        response: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.probe.one();
        self.inner.of_response(response).await
    }

    async fn pairs(
        &self,
        responses: &[ShareId],
        flare: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.probe.one();
        self.inner.pairs(responses, flare).await
    }

    async fn index(&self, entries: Vec<NewEntry>) -> Result<(), ResponseStoreError> {
        self.inner.index(entries).await
    }

    async fn unindex(&self, reader: &Reader, response: &ShareId) -> Result<(), ResponseStoreError> {
        self.inner.unindex(reader, response).await
    }

    async fn visible(
        &self,
        reader: &Reader,
        flare: &ShareId,
        after: Position,
        upto: Position,
        limit: usize,
    ) -> Result<Vec<IndexEntry>, ResponseStoreError> {
        self.probe.one();
        self.inner.visible(reader, flare, after, upto, limit).await
    }

    async fn latest_visible(
        &self,
        reader: &Reader,
        flare: &ShareId,
        limit: usize,
    ) -> Result<Vec<IndexEntry>, ResponseStoreError> {
        self.probe.one();
        self.inner.latest_visible(reader, flare, limit).await
    }
}

impl CommentStore for Counted<MemoryCommentStore> {
    async fn add(&self, comment: NewComment) -> Result<Added, CommentStoreError> {
        self.inner.add(comment).await
    }

    async fn get(&self, id: &CommentId) -> Result<Comment, CommentStoreError> {
        self.probe.one();
        self.inner.get(id).await
    }

    async fn of_flare(&self, flare: &ShareId) -> Result<Vec<Comment>, CommentStoreError> {
        self.probe.one();
        self.inner.of_flare(flare).await
    }

    async fn edit(
        &self,
        id: &CommentId,
        body: CommentBody,
        at: Timestamp,
    ) -> Result<Comment, CommentStoreError> {
        self.inner.edit(id, body, at).await
    }

    async fn delete(&self, id: &CommentId, at: Timestamp) -> Result<Comment, CommentStoreError> {
        self.inner.delete(id, at).await
    }

    async fn events(
        &self,
        flare: &ShareId,
        after: Position,
        upto: Position,
        limit: usize,
    ) -> Result<Vec<CommentEvent>, CommentStoreError> {
        self.probe.one();
        self.inner.events(flare, after, upto, limit).await
    }

    async fn latest(
        &self,
        flare: &ShareId,
        limit: usize,
    ) -> Result<Vec<Comment>, CommentStoreError> {
        self.probe.one();
        self.inner.latest(flare, limit).await
    }
}

impl TeamStore for Counted<MemoryTeamStore> {
    async fn create(&self, team: &Team) -> Result<(), TeamStoreError> {
        self.inner.create(team).await
    }

    async fn get(&self, name: &TeamName) -> Result<Option<Team>, TeamStoreError> {
        self.probe.one();
        self.inner.get(name).await
    }

    async fn add(&self, name: &TeamName, member: &Person) -> Result<bool, TeamStoreError> {
        self.inner.add(name, member).await
    }

    async fn remove(&self, name: &TeamName, member: &Person) -> Result<bool, TeamStoreError> {
        self.inner.remove(name, member).await
    }

    async fn mark_deleting(&self, name: &TeamName) -> Result<(), TeamStoreError> {
        self.inner.mark_deleting(name).await
    }

    async fn forget(&self, name: &TeamName) -> Result<bool, TeamStoreError> {
        self.inner.forget(name).await
    }

    async fn transfer(
        &self,
        name: &TeamName,
        from: &Person,
        to: &Person,
    ) -> Result<(), TeamStoreError> {
        self.inner.transfer(name, from, to).await
    }

    async fn members(&self, name: &TeamName) -> Result<Vec<Person>, TeamStoreError> {
        self.probe.one();
        self.inner.members(name).await
    }

    async fn teams_of(&self, member: &Person) -> Result<Vec<TeamName>, TeamStoreError> {
        self.probe.one();
        let mut teams = self.inner.teams_of(member).await?;
        teams.retain(|team| !self.probe.has_left(team));
        Ok(teams)
    }
}
