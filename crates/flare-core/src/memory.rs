//! In-memory stores. The sealing keys and the session store also serve an
//! embedder's hosted site that passes no stores. The share, grant, file,
//! token, response, seen, recipient, access request and team stores,
//! `MemoryUsage` and `MemoryShareDeletes` exist only under the `testing`
//! feature and in this crate's own tests.
//!
//! Each store is a [`std::sync::Mutex`] over maps. Every operation is one
//! step under the lock, so no state sits between two steps.
//!
//! A poisoned lock means a thread panicked in the middle of a step, and the
//! maps may be half-changed, so every operation returns `Unavailable`
//! (BASE-50). The stores hold no code that panics under the lock, so a
//! poisoned lock comes from a caller's own panic in a test, and it stays
//! poisoned.

#[cfg(any(test, feature = "testing"))]
mod access;
#[cfg(any(test, feature = "testing"))]
mod comments;
#[cfg(any(test, feature = "testing"))]
mod deletes;
#[cfg(any(test, feature = "testing"))]
mod files;
#[cfg(any(test, feature = "testing"))]
mod grants;
#[cfg(any(test, feature = "testing"))]
mod recipients;
#[cfg(any(test, feature = "testing"))]
mod responses;
mod sealing;
#[cfg(any(test, feature = "testing"))]
mod seen;
#[cfg(any(test, feature = "testing"))]
mod sequence;
mod sessions;
#[cfg(any(test, feature = "testing"))]
mod share_link;
#[cfg(any(test, feature = "testing"))]
mod shares;
#[cfg(any(test, feature = "testing"))]
mod teams;
#[cfg(any(test, feature = "testing"))]
mod tokens;
#[cfg(any(test, feature = "testing"))]
mod usage;

#[cfg(any(test, feature = "testing"))]
pub use access::MemoryAccessRequests;
#[cfg(any(test, feature = "testing"))]
pub use comments::{MemoryCommentStore, MemoryCursorStore};
#[cfg(any(test, feature = "testing"))]
pub use deletes::MemoryShareDeletes;
#[cfg(any(test, feature = "testing"))]
pub use files::MemoryFileStore;
#[cfg(any(test, feature = "testing"))]
pub use grants::MemoryGrantStore;
#[cfg(any(test, feature = "testing"))]
pub use recipients::MemoryRecipientStore;
#[cfg(any(test, feature = "testing"))]
pub use responses::MemoryResponseStore;
pub use sealing::MemorySealingKeys;
#[cfg(any(test, feature = "testing"))]
pub use seen::MemorySeenStore;
#[cfg(any(test, feature = "testing"))]
pub use sequence::MemorySequence;
pub use sessions::{MAX_MEMORY_SESSIONS, MemorySessionStore};
#[cfg(any(test, feature = "testing"))]
pub use shares::MemoryShareStore;
#[cfg(any(test, feature = "testing"))]
pub use teams::{MemoryTeamStore, sequential_team_bits};
#[cfg(any(test, feature = "testing"))]
pub use tokens::MemoryTokenStore;
#[cfg(any(test, feature = "testing"))]
pub use usage::MemoryUsage;

use std::sync::{Mutex, MutexGuard};

/// Takes a store's lock through [`crate::lock::held`]. A poisoned lock
/// yields `None`, and the caller turns that into its own `Unavailable`
/// error, because a store's maps hold invariants across several writes.
fn locked<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    crate::lock::held(mutex).ok()
}
