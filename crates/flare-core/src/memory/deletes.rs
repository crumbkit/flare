//! The in-memory [`ShareDeletes`], which deletes shares from clones of the
//! memory share, grant, comment, access request, response and seen stores.

use super::{
    MemoryAccessRequests, MemoryCommentStore, MemoryGrantStore, MemoryResponseStore,
    MemorySeenStore, MemoryShareStore, locked,
};
use crate::share::ShareId;
use crate::store::{DeleteStep, MAX_STOPPED, Marked, ShareDeletes, ShareDeletesError, Stopped};
use crate::time::Timestamp;

/// A [`ShareDeletes`] over memory stores. It holds clones, which read the
/// same state as the stores a test hands to the API, and it links each
/// store to the share store, so a linked store refuses a write under a
/// share that the share store does not hold or that a delete marked. A
/// memory store that nothing linked cannot see shares, and writes under
/// any share id.
#[derive(Debug, Clone)]
pub struct MemoryShareDeletes {
    shares: MemoryShareStore,
    grants: MemoryGrantStore,
    comments: MemoryCommentStore,
    requests: MemoryAccessRequests,
    responses: MemoryResponseStore,
    seen: MemorySeenStore,
}

impl MemoryShareDeletes {
    /// Deletes from these stores, and links each of them to `shares`. A
    /// store keeps the first share store it is linked to, so a store handed
    /// to two of these reads only the first one's shares.
    #[must_use]
    pub fn new(
        shares: &MemoryShareStore,
        grants: &MemoryGrantStore,
        comments: &MemoryCommentStore,
        requests: &MemoryAccessRequests,
        responses: &MemoryResponseStore,
        seen: &MemorySeenStore,
    ) -> Self {
        grants.link_shares(shares);
        comments.link_shares(shares);
        requests.link_shares(shares);
        responses.link_shares(shares);
        seen.link_shares(shares);
        Self {
            shares: shares.clone(),
            grants: grants.clone(),
            comments: comments.clone(),
            requests: requests.clone(),
            responses: responses.clone(),
            seen: seen.clone(),
        }
    }

    /// Removes the activity entries and the seen markers that name `share`.
    fn remains(&self, share: &ShareId) -> Option<u64> {
        let entries = self.responses.forget_entries(share)?;
        let markers = self.seen.forget(share)?;
        Some(entries.saturating_add(markers))
    }
}

impl ShareDeletes for MemoryShareDeletes {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.shares.mark(share, now)
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        let marks = locked(self.shares.marks()).ok_or(ShareDeletesError::Unavailable)?;
        Ok(marks.get(share).cloned())
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        let marks = locked(self.shares.marks()).ok_or(ShareDeletesError::Unavailable)?;
        let mut stopped: Vec<Marked> = marks
            .values()
            .filter(|mark| mark.started() < before)
            .cloned()
            .collect();
        drop(marks);
        stopped.sort_by_key(|mark| (mark.started(), mark.share().clone()));
        stopped.truncate(MAX_STOPPED);
        Ok(Stopped::new(stopped))
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        let share = mark.share();
        let marks = locked(self.shares.marks()).ok_or(ShareDeletesError::Unavailable)?;
        if marks.get(share) != Some(mark) {
            return Err(ShareDeletesError::NotFound);
        }
        drop(marks);
        let removed = match step {
            DeleteStep::Grants => self.grants.forget(share),
            DeleteStep::Versions => self.shares.drop_versions(share),
            DeleteStep::Comments => self.comments.forget(share),
            DeleteStep::Responses => self.responses.forget_links(share),
            DeleteStep::Requests => self.requests.forget(share),
            // The memory share store lists an owner's shares from the
            // shares themselves, so it keeps no entry of its own.
            DeleteStep::OwnerEntry => Some(0),
            DeleteStep::Remains => self.remains(share),
            DeleteStep::Share => self.shares.forget(share),
        };
        removed.ok_or(ShareDeletesError::Unavailable)
    }
}
