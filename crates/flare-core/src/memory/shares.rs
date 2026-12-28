//! The in-memory [`ShareStore`].

use super::locked;
use super::share_link::MarkSet;
use crate::share::{MAX_SHARES_PER_OWNER, MAX_VERSIONS};
use crate::store::{Marked, ShareDeletesError, ShareStore, ShareStoreError};
use crate::time::Timestamp;
use crate::usage::{Tally, UsageError};
use crate::{Listing, NewShare, NewVersion, PersonId, Share, ShareId, ShareVersion, SharedVersion};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// One share and its versions, oldest first, so version `n` sits at index
/// `n - 1`.
struct Entry {
    share: Share,
    versions: Vec<SharedVersion>,
}

/// A [`ShareStore`] that keeps its shares in memory. Every operation is one
/// step under one lock.
/// A clone reads and writes the same state, so a test can hand one clone
/// to the API and count usage from another.
///
/// A share that carries a delete's mark reads as not found, leaves the
/// owner's list and the usage counts, and refuses a publish.
#[derive(Default, Clone)]
pub struct MemoryShareStore {
    state: Arc<Mutex<BTreeMap<ShareId, Entry>>>,
    marks: MarkSet,
}

impl std::fmt::Debug for MemoryShareStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryShareStore")
            .finish_non_exhaustive()
    }
}

impl MemoryShareStore {
    /// Builds an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl MemoryShareStore {
    /// The marks of the shares being deleted.
    pub(super) fn marks(&self) -> &MarkSet {
        &self.marks
    }

    /// Whether `id` carries a mark. Callers hold the state lock, so no
    /// mark lands between this check and their write.
    fn is_marked(&self, id: &ShareId) -> Result<bool, ShareStoreError> {
        let marks = locked(&self.marks).ok_or(ShareStoreError::Unavailable)?;
        Ok(marks.contains_key(id))
    }

    /// Whether a delete marked `id`. A poisoned lock answers `None`.
    pub(super) fn marked(&self, id: &ShareId) -> Option<bool> {
        Some(locked(&self.marks)?.contains_key(id))
    }

    /// Whether the store holds `id` and no delete marked it, which a
    /// linked store reads before a write under `id`. The callers hold
    /// their own lock, and the state lock and the marks lock come after
    /// it. A poisoned lock answers `None`.
    pub(super) fn open(&self, id: &ShareId) -> Option<bool> {
        let shares = locked(&self.state)?;
        let marks = locked(&self.marks)?;
        Some(shares.contains_key(id) && !marks.contains_key(id))
    }

    /// Marks `id` as being deleted at `now`, or answers its mark.
    pub(super) fn mark(&self, id: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        let shares = locked(&self.state).ok_or(ShareDeletesError::Unavailable)?;
        let mut marks = locked(&self.marks).ok_or(ShareDeletesError::Unavailable)?;
        if let Some(held) = marks.get(id) {
            return Ok(held.clone());
        }
        let entry = shares.get(id).ok_or(ShareDeletesError::NotFound)?;
        let mark = Marked::new(id.clone(), entry.share.owner().clone(), now);
        marks.insert(id.clone(), mark.clone());
        Ok(mark)
    }

    /// Removes the versions of `id` and answers how many there were.
    pub(super) fn drop_versions(&self, id: &ShareId) -> Option<u64> {
        let mut shares = locked(&self.state)?;
        let removed = shares
            .get_mut(id)
            .map_or(0, |entry| std::mem::take(&mut entry.versions).len());
        Some(u64::try_from(removed).unwrap_or(u64::MAX))
    }

    /// Removes `id` and then its mark, and answers how many of the two
    /// were there.
    pub(super) fn forget(&self, id: &ShareId) -> Option<u64> {
        let mut shares = locked(&self.state)?;
        let mut marks = locked(&self.marks)?;
        let share = shares.remove(id).map_or(0, |_| 1);
        let mark = marks.remove(id).map_or(0, |_| 1);
        Some(share + mark)
    }
}

impl MemoryShareStore {
    /// Adds each share, its owner, its creation time and its versions to
    /// `tally`, reading one item per share and one per version.
    pub(super) fn tally(&self, tally: &mut Tally<'_>) -> Result<(), UsageError> {
        let shares = locked(&self.state).ok_or(UsageError::Unavailable)?;
        let marks = locked(&self.marks).ok_or(UsageError::Unavailable)?;
        for entry in shares.values() {
            if marks.contains_key(entry.share.id()) {
                continue;
            }
            let versions = u64::try_from(entry.versions.len()).unwrap_or(u64::MAX);
            tally.read(versions.saturating_add(1))?;
            tally.share(entry.share.owner(), entry.share.created());
            tally.versions(versions);
        }
        Ok(())
    }
}

impl ShareStore for MemoryShareStore {
    async fn create(&self, new: NewShare) -> Result<Share, ShareStoreError> {
        let mut shares = locked(&self.state).ok_or(ShareStoreError::Unavailable)?;
        if shares.contains_key(new.id()) {
            return Err(ShareStoreError::IdTaken);
        }
        let owned = shares
            .values()
            .filter(|entry| entry.share.owner() == new.owner())
            .count();
        if owned >= MAX_SHARES_PER_OWNER {
            return Err(ShareStoreError::TooManyShares);
        }
        let share = new.share();
        let entry = Entry {
            share: share.clone(),
            versions: vec![new.first_version()],
        };
        shares.insert(new.id().clone(), entry);
        Ok(share)
    }

    async fn get(&self, id: &ShareId) -> Result<Share, ShareStoreError> {
        let shares = locked(&self.state).ok_or(ShareStoreError::Unavailable)?;
        if self.is_marked(id)? {
            return Err(ShareStoreError::NotFound);
        }
        shares
            .get(id)
            .map(|entry| entry.share.clone())
            .ok_or(ShareStoreError::NotFound)
    }

    async fn publish(
        &self,
        id: &ShareId,
        version: NewVersion,
    ) -> Result<ShareVersion, ShareStoreError> {
        let mut shares = locked(&self.state).ok_or(ShareStoreError::Unavailable)?;
        if self.is_marked(id)? {
            return Err(ShareStoreError::NotFound);
        }
        let entry = shares.get_mut(id).ok_or(ShareStoreError::NotFound)?;
        let latest = entry.share.latest();
        if latest.get() >= MAX_VERSIONS {
            return Err(ShareStoreError::TooManyVersions);
        }
        let next = latest.next().ok_or(ShareStoreError::TooManyVersions)?;
        entry.versions.push(version.shared(id.clone(), next));
        entry.share = entry.share.clone().with_latest(next);
        Ok(next)
    }

    async fn version(
        &self,
        id: &ShareId,
        number: ShareVersion,
    ) -> Result<SharedVersion, ShareStoreError> {
        let shares = locked(&self.state).ok_or(ShareStoreError::Unavailable)?;
        if self.is_marked(id)? {
            return Err(ShareStoreError::NotFound);
        }
        let entry = shares.get(id).ok_or(ShareStoreError::NotFound)?;
        let index = usize::try_from(number.get().saturating_sub(1))
            .map_err(|_| ShareStoreError::NotFound)?;
        entry
            .versions
            .get(index)
            .cloned()
            .ok_or(ShareStoreError::NotFound)
    }

    async fn owned_by(&self, owner: &PersonId) -> Result<Listing<Share>, ShareStoreError> {
        let shares = locked(&self.state).ok_or(ShareStoreError::Unavailable)?;
        let marks = locked(&self.marks).ok_or(ShareStoreError::Unavailable)?;
        let mut owned: Vec<Share> = shares
            .values()
            .filter(|entry| entry.share.owner() == owner)
            .filter(|entry| !marks.contains_key(entry.share.id()))
            .map(|entry| entry.share.clone())
            .collect();
        owned.sort_by_key(|share| (Reverse(share.created()), share.id().clone()));
        Ok(Listing::new(owned))
    }
}
