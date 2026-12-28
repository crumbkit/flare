//! The in-memory [`AccessRequests`].

use super::MemoryShareStore;
use super::locked;
use super::share_link::ShareLink;
use crate::access::{AccessRequest, Asked, MAX_NEW_REQUESTS_PER_DAY, RequestList};
use crate::person::PersonId;
use crate::share::ShareId;
use crate::store::{AccessRequests, AccessRequestsError};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// An [`AccessRequests`] that keeps one request per flare and requester in
/// memory. An ask is one step under one lock. It counts a person's new
/// requests of a day from the requests it holds, so it stores nothing
/// more for the day's limit. A request that no longer
/// lives stays in the map until an ask replaces it, and every read skips
/// it, as the table's time-to-live leaves an expired item until it removes
/// it. A clone reads and writes the same requests.
///
/// Until a [`MemoryShareDeletes`](super::MemoryShareDeletes) links it to a
/// share store, the store cannot see shares and writes under any share id.
#[derive(Clone)]
pub struct MemoryAccessRequests {
    requests: Arc<Mutex<HashMap<(ShareId, String), AccessRequest>>>,
    shares: ShareLink,
    day_limit: usize,
}

impl Default for MemoryAccessRequests {
    fn default() -> Self {
        Self {
            requests: Arc::default(),
            shares: ShareLink::default(),
            day_limit: MAX_NEW_REQUESTS_PER_DAY,
        }
    }
}

impl std::fmt::Debug for MemoryAccessRequests {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryAccessRequests")
            .finish_non_exhaustive()
    }
}

impl MemoryAccessRequests {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same store with `limit` new requests per person and day, so a
    /// test reaches the limit with a few requests.
    #[must_use]
    pub fn with_day_limit(mut self, limit: usize) -> Self {
        self.day_limit = limit;
        self
    }

    /// Refuses asks on a share that `shares` does not hold or that a
    /// delete marked, from now on.
    pub(super) fn link_shares(&self, shares: &MemoryShareStore) {
        self.shares.link(shares);
    }

    /// Removes every request on `flare`, live or expired, and answers how
    /// many there were.
    pub(super) fn forget(&self, flare: &ShareId) -> Option<u64> {
        let mut requests = locked(&self.requests)?;
        let before = requests.len();
        requests.retain(|(held, _), _| held != flare);
        Some(u64::try_from(before.saturating_sub(requests.len())).unwrap_or(u64::MAX))
    }

    /// The live requests that `keep` admits at `now`, newest first, at
    /// most [`MAX_LISTED_REQUESTS`](crate::MAX_LISTED_REQUESTS).
    fn list(
        &self,
        now: Timestamp,
        keep: impl Fn(&AccessRequest) -> bool,
    ) -> Result<RequestList, AccessRequestsError> {
        let requests = locked(&self.requests).ok_or(AccessRequestsError::Unavailable)?;
        let items: Vec<AccessRequest> = requests
            .values()
            .filter(|request| request.lives_at(now) && keep(request))
            .cloned()
            .collect();
        drop(requests);
        Ok(RequestList::newest(items))
    }
}

fn key(flare: &ShareId, requester: &PersonId) -> (ShareId, String) {
    (flare.clone(), requester.as_str().to_owned())
}

impl AccessRequests for MemoryAccessRequests {
    async fn ask(&self, request: AccessRequest) -> Result<Asked, AccessRequestsError> {
        let mut requests = locked(&self.requests).ok_or(AccessRequestsError::Unavailable)?;
        if self
            .shares
            .refuses(&request.flare)
            .ok_or(AccessRequestsError::Unavailable)?
        {
            return Err(AccessRequestsError::ShareMissingOrDeleting);
        }
        let slot = key(&request.flare, &request.requester);
        if let Some(held) = requests.get(&slot)
            && held.lives_at(request.asked)
        {
            return Ok(Asked::AlreadySent(held.clone()));
        }
        let today = requests
            .values()
            .filter(|held| held.requester == request.requester && held.day() == request.day())
            .count();
        if today >= self.day_limit {
            return Ok(Asked::LimitReached);
        }
        requests.insert(slot, request.clone());
        Ok(Asked::Sent(request))
    }

    async fn get(
        &self,
        flare: &ShareId,
        requester: &PersonId,
        now: Timestamp,
    ) -> Result<Option<AccessRequest>, AccessRequestsError> {
        let requests = locked(&self.requests).ok_or(AccessRequestsError::Unavailable)?;
        Ok(requests
            .get(&key(flare, requester))
            .filter(|held| held.lives_at(now))
            .cloned())
    }

    async fn on_flare(
        &self,
        flare: &ShareId,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.list(now, |request| {
            &request.flare == flare && &request.owner == owner
        })
    }

    async fn of_owner(
        &self,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.list(now, |request| &request.owner == owner)
    }
}
