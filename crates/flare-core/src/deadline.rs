//! The deadline of the request that a store call serves (SVC-7).
//!
//! A server runs each request's work inside [`serving`], and a store
//! adapter bounds each outbound call with [`remaining`], so a call never
//! runs past the request that made it. Work outside any request, such as
//! the usage count or a check before the server listens, has no request
//! deadline, and its calls take the adapter's own limit alone.
//!
//! The deadline is a Tokio task-local value: work that the request starts
//! on another task does not inherit it, and takes the adapter's limit.

use std::future::Future;
use std::time::{Duration, Instant};

tokio::task_local! {
    static DEADLINE: Instant;
}

/// Runs `work` as the work of a request that must answer by `deadline`.
pub async fn serving<F: Future>(deadline: Instant, work: F) -> F::Output {
    DEADLINE.scope(deadline, work).await
}

/// How long a call may take: what remains of the current request's
/// deadline, at most `limit`, or `limit` outside any request. It is zero
/// once the deadline has passed.
#[must_use]
pub fn remaining(limit: Duration) -> Duration {
    DEADLINE
        .try_with(|deadline| deadline.saturating_duration_since(crate::clock::instant()))
        .map_or(limit, |left| left.min(limit))
}

#[cfg(test)]
mod tests;
