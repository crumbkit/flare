//! The in-memory [`SeenStore`].

use super::MemoryShareStore;
use super::locked;
use super::share_link::ShareLink;
use crate::person::PersonId;
use crate::seen::{MAX_SEEN_BATCH, SeenMark};
use crate::share::ShareId;
use crate::store::{SeenStore, SeenStoreError};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A [`SeenStore`] that keeps its markers in memory. A mark is one step
/// under one lock. It counts the batches its reads ask for, so a test can
/// see that a long list is read in batches of [`MAX_SEEN_BATCH`]. A clone
/// reads and writes the same markers and counts.
///
/// Until a [`MemoryShareDeletes`](super::MemoryShareDeletes) links it to a
/// share store, the store cannot see shares and writes under any share id.
#[derive(Default, Clone)]
pub struct MemorySeenStore {
    markers: Arc<Mutex<HashMap<(PersonId, ShareId), SeenMark>>>,
    shares: ShareLink,
    batches: Arc<AtomicUsize>,
}

impl std::fmt::Debug for MemorySeenStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemorySeenStore")
            .finish_non_exhaustive()
    }
}

impl MemorySeenStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Refuses marks on a share that `shares` does not hold or that a
    /// delete marked, from now on.
    pub(super) fn link_shares(&self, shares: &MemoryShareStore) {
        self.shares.link(shares);
    }

    /// Removes every reader's marker of `flare` and answers how many there
    /// were.
    pub(super) fn forget(&self, flare: &ShareId) -> Option<u64> {
        let mut markers = locked(&self.markers)?;
        let before = markers.len();
        markers.retain(|(_, held), _| held != flare);
        Some(u64::try_from(before.saturating_sub(markers.len())).unwrap_or(u64::MAX))
    }

    /// How many batches the store's reads have asked for.
    #[must_use]
    pub fn batches(&self) -> usize {
        self.batches.load(Ordering::Relaxed)
    }
}

impl SeenStore for MemorySeenStore {
    async fn mark(
        &self,
        reader: &PersonId,
        flare: &ShareId,
        mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        let mut markers = locked(&self.markers).ok_or(SeenStoreError::Unavailable)?;
        if self
            .shares
            .refuses(flare)
            .ok_or(SeenStoreError::Unavailable)?
        {
            return Err(SeenStoreError::ShareMissingOrDeleting);
        }
        let key = (reader.clone(), flare.clone());
        let held = markers.get(&key).map_or(mark, |held| held.merged(mark));
        markers.insert(key, held);
        Ok(held)
    }

    async fn get_many(
        &self,
        reader: &PersonId,
        flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        let markers = locked(&self.markers).ok_or(SeenStoreError::Unavailable)?;
        let mut found = Vec::with_capacity(flares.len());
        for batch in flares.chunks(MAX_SEEN_BATCH) {
            self.batches.fetch_add(1, Ordering::Relaxed);
            found.extend(
                batch
                    .iter()
                    .map(|flare| markers.get(&(reader.clone(), flare.clone())).copied()),
            );
        }
        Ok(found)
    }
}
