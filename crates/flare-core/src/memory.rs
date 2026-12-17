//! In-memory stores. Their one use outside tests is the hosted site of
//! `flare serve`, which serves an empty `MemoryPageStore` and
//! `MemoryRecordStore` until the board removal takes both away. The share,
//! grant, file, token, response, seen, recipient, access request and team
//! stores, and `MemoryUsage`, exist only under the `testing` feature and in
//! this crate's own tests.
//!
//! Each store is a [`std::sync::Mutex`] over maps. Every operation is one
//! step under the lock, so no state sits between two steps. A binding's
//! operation reads the type of each bound record first, without the lock,
//! because the read waits on another store. A save then takes the lock once
//! and, in that one step, checks the name, the version, the origin and the
//! fit and changes the binding. A move and a fit check first read the
//! binding's fills under the lock, release it, read the records, and take the
//! lock again. The check and the change happen in that later step. The fit
//! holds for the records as that read saw them, as
//! [`PageStore`](crate::PageStore) says.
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
mod files;
#[cfg(any(test, feature = "testing"))]
mod grants;
mod pages;
#[cfg(any(test, feature = "testing"))]
mod recipients;
mod records;
#[cfg(any(test, feature = "testing"))]
mod responses;
mod sealing;
#[cfg(any(test, feature = "testing"))]
mod seen;
#[cfg(any(test, feature = "testing"))]
mod sequence;
mod sessions;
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
pub use files::MemoryFileStore;
#[cfg(any(test, feature = "testing"))]
pub use grants::MemoryGrantStore;
pub use pages::MemoryPageStore;
#[cfg(any(test, feature = "testing"))]
pub use recipients::MemoryRecipientStore;
pub use records::MemoryRecordStore;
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
pub use teams::MemoryTeamStore;
#[cfg(any(test, feature = "testing"))]
pub use tokens::MemoryTokenStore;
#[cfg(any(test, feature = "testing"))]
pub use usage::MemoryUsage;

use std::sync::{Mutex, MutexGuard};

/// The one place that takes a lock. A poisoned lock yields `None`, and the
/// caller turns that into its own `Unavailable` error.
fn locked<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    mutex.lock().ok()
}

#[cfg(test)]
mod tests;
