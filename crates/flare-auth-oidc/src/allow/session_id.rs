//! The id that one person's browser sessions are kept under, which an
//! operator's sign-out reads.

use super::Admit;
use flare_core::{Person, PrincipalId};

impl Admit {
    /// The id that `person`'s browser sessions are kept under, which an
    /// operator's sign-out of the person ends. Under [`Admit::Emails`] it
    /// is the principal of the entry that names the person. A person the
    /// list no longer names signed in under an entry that is gone, so it is
    /// their own id, unless another entry holds that id as its principal,
    /// when it is `None`, because those sessions are that entry's. Under
    /// [`Admit::Domain`] and [`Admit::Anyone`] it is the person's own id.
    #[must_use]
    pub fn session_id(&self, person: &Person) -> Option<PrincipalId> {
        match self {
            Self::Emails(allow) => match allow.by_person(person) {
                Some(entry) => Some(entry.principal().clone()),
                None => {
                    let own = person.principal_id();
                    let held = allow.entries.iter().any(|entry| entry.principal == own);
                    (!held).then_some(own)
                }
            },
            Self::Domain(_) | Self::Anyone => Some(person.principal_id()),
        }
    }
}
