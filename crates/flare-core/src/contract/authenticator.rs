//! The [`Authenticator`] contract suite.

use super::{Clause, Violation, ensure, unexpected};
use crate::{AuthError, Authenticator, Credential};

/// The credentials that the suite uses. The implementation under test
/// supplies them, because only it knows what it accepts.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AuthFixture {
    accepted: Credential,
    rejected: Credential,
}

impl AuthFixture {
    /// Builds a fixture. `accepted` is a credential the implementation
    /// accepts and `rejected` one it rejects.
    #[must_use]
    pub fn new(accepted: Credential, rejected: Credential) -> Self {
        Self { accepted, rejected }
    }
}

/// An accepted credential returns the same principal each time.
///
/// # Errors
///
/// Returns [`Clause::AcceptedCredentialGivesTheSamePrincipal`] otherwise.
pub async fn accepted_credential_gives_the_same_principal<A: Authenticator>(
    authenticator: &A,
    contract_fixture: &AuthFixture,
) -> Result<(), Violation> {
    let first = unexpected(authenticator.authenticate(&contract_fixture.accepted).await)?;
    let second = unexpected(authenticator.authenticate(&contract_fixture.accepted).await)?;
    ensure(
        first == second,
        Clause::AcceptedCredentialGivesTheSamePrincipal,
        || format!("{first:?} then {second:?}"),
    )
}

/// A rejected credential returns `Rejected`.
///
/// # Errors
///
/// Returns [`Clause::RejectedCredentialIsRejected`] otherwise.
pub async fn rejected_credential_is_rejected<A: Authenticator>(
    authenticator: &A,
    contract_fixture: &AuthFixture,
) -> Result<(), Violation> {
    let answer = authenticator.authenticate(&contract_fixture.rejected).await;
    ensure(
        answer == Err(AuthError::Rejected),
        Clause::RejectedCredentialIsRejected,
        || format!("{answer:?}"),
    )
}
