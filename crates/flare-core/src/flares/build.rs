//! Building a [`Flares`] service: its stores, its teams, the deployment's
//! admit rule and identifier kind, and its list of past recipients.

use super::Flares;
use crate::person::IdentityKind;
use crate::sharing::Shares;
use crate::store::NoRecipients;
use crate::teams::{Admission, NoTeams};

impl<S, G, R, C, U, K> Flares<S, G, R, C, U, NoTeams, K> {
    /// A service over the five stores, whose `creators` rule says who may
    /// create, with no teams and no lists of past recipients. The response
    /// and comment stores share one position sequence.
    #[must_use]
    pub fn new(shares: S, grants: G, responses: R, comments: C, cursors: U, creators: K) -> Self {
        Self {
            shares: Shares::new(shares, grants),
            responses,
            comments,
            cursors,
            creators,
            recipients: NoRecipients,
        }
    }
}

impl<S, G, R, C, U, T, K, P> Flares<S, G, R, C, U, T, K, P> {
    /// The same service, reading and managing teams through `teams`.
    #[must_use]
    pub fn with_teams<V>(self, teams: V) -> Flares<S, G, R, C, U, V, K, P> {
        Flares {
            shares: self.shares.with_teams(teams),
            responses: self.responses,
            comments: self.comments,
            cursors: self.cursors,
            creators: self.creators,
            recipients: self.recipients,
        }
    }

    /// The same service, keeping each granter's past recipients in
    /// `recipients`. A share or a grant to a person records them there.
    #[must_use]
    pub fn with_recipients<Q>(self, recipients: Q) -> Flares<S, G, R, C, U, T, K, Q> {
        Flares {
            shares: self.shares,
            responses: self.responses,
            comments: self.comments,
            cursors: self.cursors,
            creators: self.creators,
            recipients,
        }
    }

    /// The same service under the deployment's admit rule and its
    /// `everyone_signed_in` setting, as [`Shares::admitting`] takes them.
    #[must_use]
    pub fn admitting(mut self, admission: Admission, everyone_signed_in: bool) -> Self {
        self.shares = self.shares.admitting(admission, everyone_signed_in);
        self
    }

    /// The same service naming people by `kind`.
    #[must_use]
    pub fn with_identity(mut self, kind: IdentityKind) -> Self {
        self.shares = self.shares.with_identity(kind);
        self
    }

    /// The share service, for reads and lists. A grant or a revoke made
    /// through it writes no activity index entry; use [`Flares::grant_all`]
    /// and [`Flares::revoke`].
    #[must_use]
    pub fn shares(&self) -> &Shares<S, G, T> {
        &self.shares
    }
}
