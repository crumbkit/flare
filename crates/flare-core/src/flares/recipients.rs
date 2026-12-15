//! The caller's list of past recipients: recording a person a grant
//! reached, searching the list for the sharing dialog's suggestions, and
//! forgetting one suggestion.
//!
//! Only the caller reads or changes their own list. A search matches text
//! anywhere in an identifier, in any case, because an identifier is held
//! in lower case.

use super::{FlareError, Flares};
use crate::auth::Principal;
use crate::name::PrincipalId;
use crate::person::Person;
use crate::recipients::{MAX_SUGGESTED, PastRecipient};
use crate::store::RecipientStore;
use crate::time::Timestamp;

impl<S, G, R, C, U, T, K, P: RecipientStore> Flares<S, G, R, C, U, T, K, P> {
    /// Records `person` in the list of `granter` at `at`, and answers
    /// whether the store kept it. A failure never undoes the grant that
    /// came before it.
    pub(super) async fn remember(
        &self,
        granter: &PrincipalId,
        person: &Person,
        at: Timestamp,
    ) -> bool {
        self.recipients.record(granter, person, at).await.is_ok()
    }
}

impl<
    S: crate::store::ShareStore,
    G: crate::store::GrantStore,
    R: crate::store::ResponseStore,
    C: crate::store::CommentStore,
    U: crate::store::CursorStore,
    T: crate::teams::Teams,
    K,
    P: RecipientStore,
> Flares<S, G, R, C, U, T, K, P>
{
    /// The people in the caller's list whose identifier contains `like`,
    /// in any case, most recently shared first, at most `limit` of them and
    /// never more than [`MAX_SUGGESTED`]. An empty `like` matches everyone.
    ///
    /// # Errors
    ///
    /// Returns [`FlareError::Share`] with
    /// [`ShareError::NoPerson`](crate::ShareError::NoPerson) for a caller
    /// with no person of the deployment's kind, and
    /// [`FlareError::PastRecipientsUnavailable`].
    pub async fn past_recipients(
        &self,
        who: &Principal,
        like: &str,
        limit: usize,
    ) -> Result<Vec<PastRecipient>, FlareError> {
        let granter = self.person_id(who)?;
        let like = like.to_ascii_lowercase();
        let list = self
            .recipients
            .list(&granter)
            .await
            .map_err(|_| FlareError::PastRecipientsUnavailable)?;
        Ok(list
            .into_iter()
            .filter(|entry| entry.person.as_str().contains(like.as_str()))
            .take(limit.min(MAX_SUGGESTED))
            .collect())
    }

    /// Removes `person` from the caller's list, and answers whether the
    /// list held them. It changes no grant.
    ///
    /// # Errors
    ///
    /// Returns the refusals of [`Flares::past_recipients`].
    pub async fn forget_recipient(
        &self,
        who: &Principal,
        person: &Person,
    ) -> Result<bool, FlareError> {
        let granter = self.person_id(who)?;
        self.recipients
            .forget(&granter, person)
            .await
            .map_err(|_| FlareError::PastRecipientsUnavailable)
    }
}
