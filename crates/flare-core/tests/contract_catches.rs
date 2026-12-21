//! Runs the Authenticator suite against a deliberately wrong implementation
//! and asserts the clause that fails, so a suite that stops checking a
//! clause fails these tests. Each store's suite has its own
//! `contract_catches_*` file.
#![cfg(test)]

#[path = "support/fixed_authenticator.rs"]
mod fixed_authenticator;
#[path = "support/flawed_authenticator.rs"]
mod flawed_authenticator;

use fixed_authenticator::FixedAuthenticator;
use flare_core::Credential;
use flare_core::contract::authenticator::{self, AuthFixture};
use flare_core::contract::{Clause, block_on};
use flawed_authenticator::AcceptsEveryCredential;

#[test]
fn an_authenticator_that_accepts_every_credential_fails_the_rejection_clause() {
    let accepting = AcceptsEveryCredential {
        inner: FixedAuthenticator::new("right-secret", "ada"),
        secret: "right-secret",
    };
    let fixture = AuthFixture::new(
        Credential::bearer("right-secret"),
        Credential::bearer("wrong-secret"),
    );
    let violation = block_on(authenticator::rejected_credential_is_rejected(
        &accepting, &fixture,
    ))
    .unwrap_err();
    assert_eq!(violation.clause(), Clause::RejectedCredentialIsRejected);
}

#[test]
fn the_fixed_authenticator_passes_the_rejection_clause_that_the_flawed_one_fails() {
    let fixed = FixedAuthenticator::new("right-secret", "ada");
    let fixture = AuthFixture::new(
        Credential::bearer("right-secret"),
        Credential::bearer("wrong-secret"),
    );
    block_on(authenticator::rejected_credential_is_rejected(
        &fixed, &fixture,
    ))
    .unwrap();
}
