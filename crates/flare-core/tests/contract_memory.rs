//! Runs the Authenticator suite against the fixed-table authenticator, so
//! the suite is known to pass on a correct implementation. Each store's
//! suite runs from its own `contract_memory_*` file.
#![cfg(test)]

#[path = "support/fixed_authenticator.rs"]
mod fixed_authenticator;

use fixed_authenticator::FixedAuthenticator;
use flare_core::Credential;
use flare_core::contract::authenticator::{self, AuthFixture};
use flare_core::contract::block_on;

fn authenticator_fixture() -> (FixedAuthenticator, AuthFixture) {
    let fixed = FixedAuthenticator::new("right-secret", "ada");
    let fixture = AuthFixture::new(
        Credential::bearer("right-secret"),
        Credential::bearer("wrong-secret"),
    );
    (fixed, fixture)
}

macro_rules! authenticator_suite {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let (fixed, fixture) = authenticator_fixture();
            block_on(authenticator::$name(&fixed, &fixture)).unwrap();
        }
    )*};
}

authenticator_suite!(
    accepted_credential_gives_the_same_principal,
    rejected_credential_is_rejected,
);
