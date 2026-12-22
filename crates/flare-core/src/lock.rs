//! The one module of flare that takes a `std::sync` lock (BASE-50).
//!
//! clippy.toml refuses every `std::sync` lock, wait and poison-recovery
//! method everywhere else, so the decision about a poisoned lock has one
//! home. A caller picks one of two functions and says at the call why:
//!
//! - [`recovered`] takes the lock and recovers it when it is poisoned. A
//!   caller uses it only when the guarded data cannot be left half-changed:
//!   the lock guards `()`, or every write under it is one step, such as one
//!   insert, removal, replacement or flag.
//! - [`held`] takes the lock and returns [`Poisoned`] when it is poisoned.
//!   A caller whose data holds an invariant across several steps uses it,
//!   and turns the error into its own typed error (BASE-7).

use std::sync::{Mutex, MutexGuard, PoisonError};

/// A lock that a thread poisoned by panicking while it held the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a lock was poisoned by a panic while it was held")]
#[non_exhaustive]
pub struct Poisoned;

/// Takes `mutex`, and recovers it when a panic poisoned it. Only a caller
/// whose every write under the lock is one step calls this, and says so.
#[expect(
    clippy::disallowed_methods,
    reason = "BASE-50: this module owns every lock; the caller's data has only one-step writes"
)]
pub fn recovered<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes `mutex`, or returns [`Poisoned`] when a panic poisoned it.
///
/// # Errors
///
/// [`Poisoned`] when a thread panicked while it held the lock.
#[expect(
    clippy::disallowed_methods,
    reason = "BASE-50: this module owns every lock and reports poisoning as a typed error"
)]
pub fn held<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, Poisoned> {
    mutex.lock().map_err(|_| Poisoned)
}

/// Takes the value out of `mutex`, and recovers it when a panic poisoned
/// the lock. Only a caller whose every write under the lock is one step
/// calls this, and says so.
#[expect(
    clippy::disallowed_methods,
    reason = "BASE-50: this module owns every lock; the caller's data has only one-step writes"
)]
pub fn into_value<T>(mutex: Mutex<T>) -> T {
    mutex.into_inner().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
