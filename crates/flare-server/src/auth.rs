//! [`Admitted`]: the principal that the site's sign-in accepted for one
//! request.

use flare_core::Principal;

/// A credential that the site's sign-in accepted, for one request. Nothing
/// keeps it past the request.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Admitted {
    /// The principal the sign-in named.
    pub principal: Principal,
}
