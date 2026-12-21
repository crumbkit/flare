//! An authenticator that breaks a clause of the Authenticator suite.

use crate::fixed_authenticator::FixedAuthenticator;
use flare_core::{AuthError, Authenticator, Credential, Principal};

/// An authenticator that answers like the one it wraps, except that it
/// accepts every credential and answers with the principal of `secret`.
pub(crate) struct AcceptsEveryCredential {
    pub(crate) inner: FixedAuthenticator,
    pub(crate) secret: &'static str,
}

impl Authenticator for AcceptsEveryCredential {
    async fn authenticate(&self, _credential: &Credential) -> Result<Principal, AuthError> {
        self.inner
            .authenticate(&Credential::bearer(self.secret))
            .await
    }
}
