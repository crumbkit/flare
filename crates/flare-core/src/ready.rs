//! [`Readiness`]: whether the stores that a server needs answer now, which
//! a server's `GET /ready` reports (SVC-6).

use std::future::Future;

/// Checks whether every store a server needs answers now.
pub trait Readiness: Send + Sync {
    /// Whether every store answers now. An implementation bounds its calls
    /// by [`deadline::remaining`](crate::deadline::remaining), writes
    /// nothing, and logs which store did not answer.
    fn ready(&self) -> impl Future<Output = bool> + Send;
}
