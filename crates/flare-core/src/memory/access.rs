//! The in-memory [`AccessRequests`].

use super::locked;
use crate::access::{AccessRequest, Asked, MAX_LISTED_REQUESTS, RequestList, newest_first};
use crate::name::PrincipalId;
use crate::share::ShareId;
use crate::store::{AccessRequests, AccessRequestsError};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::sync::Mutex;

/// An [`AccessRequests`] that keeps one request per flare and requester in
/// memory. An ask is one step under one lock. A request that no longer
/// lives stays in the map until an ask replaces it, and every read skips
/// it, as the table's time-to-live leaves an expired item until it removes
/// it.
#[derive(Default)]
pub struct MemoryAccessRequests {
    requests: Mutex<HashMap<(ShareId, String), AccessRequest>>,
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

    /// The live requests that `keep` admits at `now`, newest first, at
    /// most [`MAX_LISTED_REQUESTS`].
    fn list(
        &self,
        now: Timestamp,
        keep: impl Fn(&AccessRequest) -> bool,
    ) -> Result<RequestList, AccessRequestsError> {
        let requests = locked(&self.requests).ok_or(AccessRequestsError::Unavailable)?;
        let mut items: Vec<AccessRequest> = requests
            .values()
            .filter(|request| request.lives_at(now) && keep(request))
            .cloned()
            .collect();
        drop(requests);
        items.sort_by(newest_first);
        let more = items.len() > MAX_LISTED_REQUESTS;
        items.truncate(MAX_LISTED_REQUESTS);
        Ok(RequestList::new(items, more))
    }
}

fn key(flare: &ShareId, requester: &PrincipalId) -> (ShareId, String) {
    (flare.clone(), requester.as_str().to_owned())
}

impl AccessRequests for MemoryAccessRequests {
    async fn ask(&self, request: AccessRequest) -> Result<Asked, AccessRequestsError> {
        let mut requests = locked(&self.requests).ok_or(AccessRequestsError::Unavailable)?;
        let slot = key(&request.flare, &request.requester);
        if let Some(held) = requests.get(&slot)
            && held.lives_at(request.asked)
        {
            return Ok(Asked::AlreadySent(held.clone()));
        }
        requests.insert(slot, request.clone());
        Ok(Asked::Sent(request))
    }

    async fn get(
        &self,
        flare: &ShareId,
        requester: &PrincipalId,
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
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.list(now, |request| &request.flare == flare)
    }

    async fn of_owner(
        &self,
        owner: &PrincipalId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.list(now, |request| &request.owner == owner)
    }
}
