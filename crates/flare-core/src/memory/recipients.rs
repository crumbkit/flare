//! The in-memory [`RecipientStore`].

use super::locked;
use crate::name::PrincipalId;
use crate::person::Person;
use crate::recipients::{MAX_RECIPIENTS, PastRecipient, most_recent_first};
use crate::store::{RecipientStore, RecipientStoreError};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::sync::Mutex;

/// A [`RecipientStore`] that keeps each granter's list in memory. A record
/// is one step under one lock, so the eviction at
/// [`MAX_RECIPIENTS`] happens in the same step as the write.
#[derive(Default)]
pub struct MemoryRecipientStore {
    lists: Mutex<HashMap<PrincipalId, Vec<PastRecipient>>>,
}

impl std::fmt::Debug for MemoryRecipientStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryRecipientStore")
            .finish_non_exhaustive()
    }
}

impl MemoryRecipientStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl RecipientStore for MemoryRecipientStore {
    async fn record(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
        at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        let mut lists = locked(&self.lists).ok_or(RecipientStoreError::Unavailable)?;
        let list = lists.entry(granter.clone()).or_default();
        if let Some(held) = list.iter_mut().find(|held| &held.person == recipient) {
            held.shares = held.shares.saturating_add(1);
            held.last_shared = held.last_shared.max(at);
            return Ok(());
        }
        if list.len() >= MAX_RECIPIENTS {
            most_recent_first(list);
            list.truncate(MAX_RECIPIENTS - 1);
        }
        list.push(PastRecipient::new(recipient.clone(), at, 1));
        Ok(())
    }

    async fn list(&self, granter: &PrincipalId) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        let lists = locked(&self.lists).ok_or(RecipientStoreError::Unavailable)?;
        let mut list = lists.get(granter).cloned().unwrap_or_default();
        most_recent_first(&mut list);
        Ok(list)
    }

    async fn forget(
        &self,
        granter: &PrincipalId,
        recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        let mut lists = locked(&self.lists).ok_or(RecipientStoreError::Unavailable)?;
        let Some(list) = lists.get_mut(granter) else {
            return Ok(false);
        };
        let before = list.len();
        list.retain(|held| &held.person != recipient);
        Ok(list.len() < before)
    }
}
