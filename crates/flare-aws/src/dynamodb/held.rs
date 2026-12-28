//! The items that the table's transactions are writing, for the fault
//! [`Faults::ConflictWhileHeld`](super::Faults::ConflictWhileHeld).
//!
//! DynamoDB cancels a transaction that names an item another transaction
//! is writing, with the reason `TransactionConflict`. DynamoDB Local runs
//! one transaction at a time and never answers so, so a table with this
//! fault answers a conflict itself while another of its sends names one of
//! the same items. Each send holds its items for at least
//! [`HELD_AT_LEAST`], as a transaction on a slower machine would.

use crate::dynamodb::items::attr;
use aws_sdk_dynamodb::types::TransactWriteItem;
use flare_core::lock;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// The shortest time a send holds its items.
pub(crate) const HELD_AT_LEAST: Duration = Duration::from_millis(50);

/// The keys of the items that sends in flight name.
#[derive(Debug, Default, Clone)]
pub(crate) struct Held(Arc<Mutex<HashSet<String>>>);

/// The items of one send, released when the send ends.
#[derive(Debug)]
pub(crate) struct Hold {
    held: Held,
    keys: Vec<String>,
    since: Instant,
}

impl Held {
    /// Holds every item of `items` until the answer is dropped, or answers
    /// `None` when a send in flight holds one of them.
    pub(crate) fn hold(&self, items: &[TransactWriteItem]) -> Option<Hold> {
        let keys: Vec<String> = items.iter().filter_map(key_of).collect();
        let mut held = lock::held(&self.0).ok()?;
        if keys.iter().any(|key| held.contains(key)) {
            return None;
        }
        held.extend(keys.iter().cloned());
        Some(Hold {
            held: self.clone(),
            keys,
            since: Instant::from_std(crumbkit_clock::now()),
        })
    }
}

impl Hold {
    /// Releases the items once the send has held them for
    /// [`HELD_AT_LEAST`].
    pub(crate) async fn release(self) {
        crate::dynamodb::retry::pause_until(self.since + HELD_AT_LEAST).await;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Ok(mut held) = lock::held(&self.held.0) {
            for key in &self.keys {
                held.remove(key);
            }
        }
    }
}

/// The partition and sort key of the item that `item` names.
fn key_of(item: &TransactWriteItem) -> Option<String> {
    let key = item
        .put()
        .map(|put| put.item())
        .or_else(|| item.update().map(|update| update.key()))
        .or_else(|| item.delete().map(|delete| delete.key()))
        .or_else(|| item.condition_check().map(|check| check.key()))?;
    let part = |name: &str| key.get(name).and_then(|value| value.as_s().ok()).cloned();
    Some(format!("{}\n{}", part(attr::PK)?, part(attr::SK)?))
}
