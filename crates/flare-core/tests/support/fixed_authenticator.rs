//! An authenticator with a fixed table, for the Authenticator suite.

use flare_core::{AuthError, Authenticator, Credential, Principal, PrincipalId};
use secrecy::ExposeSecret;

/// Accepts one secret and answers with one principal.
pub(crate) struct FixedAuthenticator {
    secret: &'static str,
    principal: Principal,
}

impl FixedAuthenticator {
    pub(crate) fn new(secret: &'static str, principal_id: &str) -> Self {
        let id = PrincipalId::try_from(principal_id).expect("a valid principal id");
        Self {
            secret,
            principal: Principal::new(id),
        }
    }
}

impl Authenticator for FixedAuthenticator {
    async fn authenticate(&self, credential: &Credential) -> Result<Principal, AuthError> {
        match credential {
            Credential::Bearer(secret) | Credential::Session(secret)
                if secret.expose_secret() == self.secret =>
            {
                Ok(self.principal.clone())
            }
            _ => Err(AuthError::Rejected),
        }
    }
}
