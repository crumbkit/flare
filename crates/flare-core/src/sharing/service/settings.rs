//! The [`Shares`] methods that configure the service, and the settings
//! they read back: its teams, its admit rule for everyone grants and the
//! identifier kind it names people by.

use super::Shares;
use crate::person::IdentityKind;
use crate::teams::Admission;

impl<S, G, T> Shares<S, G, T> {
    /// The same service, reading teams through `teams`.
    #[must_use]
    pub fn with_teams<U>(self, teams: U) -> Shares<S, G, U> {
        Shares {
            shares: self.shares,
            grants: self.grants,
            teams,
            admission: self.admission,
            everyone_signed_in: self.everyone_signed_in,
            kind: self.kind,
        }
    }

    /// The same service under the deployment's admit rule and its
    /// `everyone_signed_in` setting, which write and read everyone grants.
    /// With the setting on, an everyone grant under a rule that admits
    /// anyone records [`Audience::SignedIn`](crate::Audience::SignedIn)
    /// and opens to every signed-in person while the setting stays on.
    #[must_use]
    pub fn admitting(mut self, admission: Admission, everyone_signed_in: bool) -> Self {
        self.admission = admission;
        self.everyone_signed_in = everyone_signed_in;
        self
    }

    /// The same service naming people by `kind`.
    #[must_use]
    pub fn with_identity(mut self, kind: IdentityKind) -> Self {
        self.kind = kind;
        self
    }

    /// The identifier kind the service names people by.
    #[must_use]
    pub fn identity(&self) -> IdentityKind {
        self.kind
    }

    /// The audience that a new everyone grant would record under the
    /// deployment's admit rule, or `None` when an everyone grant is
    /// refused, as it is under a rule that admits anyone while
    /// `everyone_signed_in` is off.
    #[must_use]
    pub fn everyone_audience(&self) -> Option<crate::Audience> {
        self.admission.audience(self.everyone_signed_in)
    }
}
