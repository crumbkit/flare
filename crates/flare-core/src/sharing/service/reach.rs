//! [`Shares::reach`]: whether a caller can open a share or has no standing
//! in one that exists. Only a deployment that shows a no-access page reads
//! it; every other request answers a stranger and a missing share alike.

use super::{Shares, Standing};
use crate::auth::Principal;
use crate::share::{Share, ShareId};
use crate::sharing::error::ShareError;
use crate::store::{GrantStore, ShareStore};
use crate::teams::Teams;

/// What a share is to a caller who holds its id.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reach {
    /// The caller has this standing in the share, which is never
    /// [`Standing::Stranger`].
    Opens(Standing),
    /// The share exists and the caller has no standing in it.
    Stranger(Share),
}

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// What share `id` is to the caller. This tells a stranger that a
    /// share exists, which every other method keeps from them, so only a
    /// caller that shows a stranger a no-access page on purpose calls it.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`] for a missing share,
    /// [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub async fn reach(&self, who: &Principal, id: &ShareId) -> Result<Reach, ShareError> {
        let actor = self.actor(who)?;
        let (share, standing) = self.standing(&actor, id).await?;
        Ok(match standing {
            Standing::Stranger => Reach::Stranger(share),
            opens => Reach::Opens(opens),
        })
    }
}
