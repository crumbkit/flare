//! The link from a memory store to the share store whose shares it holds
//! items under. A linked store reads whether a share exists and whether a
//! delete marked it before a write that adds an item under that share.

use super::MemoryShareStore;
use crate::share::ShareId;
use crate::store::Marked;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The marks by share. The [`MemoryShareStore`] owns them, and a lock on
/// them is always the last lock a step takes.
pub(super) type MarkSet = Arc<Mutex<BTreeMap<ShareId, Marked>>>;

/// The share store one memory store reads: none until a
/// [`MemoryShareDeletes`](super::MemoryShareDeletes) links the store to
/// it. A store that nothing linked cannot see shares, so it writes under
/// any share id, as it always did. A clone reads the same link, and a
/// store keeps the first link it gets.
#[derive(Debug, Default, Clone)]
pub(super) struct ShareLink(Arc<OnceLock<MemoryShareStore>>);

impl ShareLink {
    /// Links the store to `shares`, unless it is linked already.
    pub(super) fn link(&self, shares: &MemoryShareStore) {
        // A store linked once keeps its first link, so a second link
        // changes nothing.
        let _first = self.0.set(shares.clone());
    }

    /// Whether a delete marked `share`. An unlinked store answers no, and
    /// a poisoned lock answers `None`.
    pub(super) fn marked(&self, share: &ShareId) -> Option<bool> {
        self.0
            .get()
            .map_or(Some(false), |shares| shares.marked(share))
    }

    /// Whether a write under `share` is refused, because the linked share
    /// store does not hold `share` or a delete marked it. An unlinked
    /// store refuses nothing, and a poisoned lock answers `None`.
    pub(super) fn refuses(&self, share: &ShareId) -> Option<bool> {
        self.0
            .get()
            .map_or(Some(false), |shares| shares.open(share).map(|open| !open))
    }
}
