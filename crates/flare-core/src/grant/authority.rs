//! [`Granter`] and [`Revoker`]: the authority a grant or a revoke acts
//! under.

use crate::name::PrincipalId;
use crate::share::HiddenPrincipal;
use std::fmt;

/// The authority a grant acts under.
#[derive(Clone, PartialEq, Eq)]
pub enum Granter {
    /// The share's owner.
    Owner(PrincipalId),
    /// A person who holds an Admin grant on the share. A store applies the
    /// write only while that person still holds it.
    Admin(PrincipalId),
}

impl Granter {
    /// The person the write acts for.
    #[must_use]
    pub fn principal(&self) -> &PrincipalId {
        match self {
            Self::Owner(principal) | Self::Admin(principal) => principal,
        }
    }

    /// The admin whose Admin grant a store checks at write time, if any.
    #[must_use]
    pub fn admin(&self) -> Option<&PrincipalId> {
        match self {
            Self::Owner(_) => None,
            Self::Admin(principal) => Some(principal),
        }
    }
}

impl fmt::Debug for Granter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Owner(_) => formatter
                .debug_tuple("Owner")
                .field(&HiddenPrincipal)
                .finish(),
            Self::Admin(_) => formatter
                .debug_tuple("Admin")
                .field(&HiddenPrincipal)
                .finish(),
        }
    }
}

/// The authority a revoke acts under.
#[derive(Clone, PartialEq, Eq)]
pub enum Revoker {
    /// The share's owner.
    Owner(PrincipalId),
    /// A person who holds an Admin grant on the share. A store applies the
    /// revoke only while that person still holds it.
    Admin(PrincipalId),
    /// The grantee, ending their own grant. A store applies it under the
    /// expected role alone.
    Grantee,
}

impl Revoker {
    /// The admin whose Admin grant a store checks at write time, if any.
    #[must_use]
    pub fn admin(&self) -> Option<&PrincipalId> {
        match self {
            Self::Owner(_) | Self::Grantee => None,
            Self::Admin(principal) => Some(principal),
        }
    }
}

impl fmt::Debug for Revoker {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Owner(_) => formatter
                .debug_tuple("Owner")
                .field(&HiddenPrincipal)
                .finish(),
            Self::Admin(_) => formatter
                .debug_tuple("Admin")
                .field(&HiddenPrincipal)
                .finish(),
            Self::Grantee => formatter.write_str("Grantee"),
        }
    }
}
