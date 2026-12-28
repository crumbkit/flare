//! The `Debug` and `Display` output of every public value carries no secret,
//! code, token or email.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/fake_provider.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    reason = "the fake provider is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod fake_provider;

use fake_provider::{
    CLIENT_SECRET, DOMAIN, EMAIL, Fake, config, connect, connect_domain, domain_config, return_to,
    secret, sign_in,
};
use flare_auth_oidc::{
    ConnectError, Email, FixedSecret, KeptState, MetadataFault, SecretError, SignInRefusal,
    TokenFault,
};
use secrecy::ExposeSecret;
use serde_json::json;

/// Fails, naming `place` and the kind of each secret that `shown` holds,
/// when `shown` holds one of `secrets`, each a `(kind, value)` pair. The
/// message never prints a value or `shown`: CI's logs are public.
fn assert_hidden(place: &str, shown: &str, secrets: &[(&str, &str)]) {
    let held: Vec<&str> = secrets
        .iter()
        .filter(|(_, value)| shown.contains(value))
        .map(|(kind, _)| *kind)
        .collect();
    assert!(held.is_empty(), "{place} holds {}", held.join(", "));
}

#[tokio::test]
async fn debug_output_of_the_config_authenticator_start_and_sign_in_hides_every_secret() {
    let fake = Fake::start().await;
    let (authenticator, _clock) = connect(&fake).await;
    let start = authenticator.start(return_to()).await.unwrap();
    let state = start.kept().expose().to_owned();
    let query = fake.approve(start.redirect());
    let code = query
        .split('&')
        .next()
        .unwrap()
        .trim_start_matches("code=")
        .to_owned();
    let nonce = start
        .redirect()
        .query_pairs()
        .find(|(name, _)| name == "nonce")
        .unwrap()
        .1
        .into_owned();
    let signed_in = authenticator
        .complete(&query, Some(start.kept()), None)
        .await
        .unwrap();
    let flare_core::Credential::Session(session) = signed_in.session() else {
        panic!("a session credential");
    };
    let secrets = [
        ("the client secret", CLIENT_SECRET),
        ("the email", EMAIL),
        ("the state", state.as_str()),
        ("the code", code.as_str()),
        ("the nonce", nonce.as_str()),
        ("the session", session.expose_secret()),
    ];
    for (place, shown) in [
        ("the config's Debug", format!("{:?}", config(&fake))),
        ("the authenticator's Debug", format!("{authenticator:?}")),
        ("the start's Debug", format!("{start:?}")),
        ("the kept state's Debug", format!("{:?}", start.kept())),
        (
            "the Debug of a kept state read from a cookie",
            format!("{:?}", KeptState::from_cookie(&state)),
        ),
        ("the sign-in's Debug", format!("{signed_in:?}")),
        ("the secret's Debug", format!("{:?}", secret())),
        (
            "the email's Debug",
            format!("{:?}", Email::try_from(EMAIL).unwrap()),
        ),
        (
            "the fixed secret's Debug",
            format!("{:?}", FixedSecret::new(CLIENT_SECRET.into())),
        ),
    ] {
        assert_hidden(place, &shown, &secrets);
    }
}

#[test]
fn every_refusal_formats_without_a_secret_or_an_email() {
    let refusals = [
        SignInRefusal::Malformed,
        SignInRefusal::NoKeptState,
        SignInRefusal::WrongState,
        SignInRefusal::UnknownState,
        SignInRefusal::ProviderDenied,
        SignInRefusal::CodeRejected,
        SignInRefusal::ProviderUnavailable,
        SignInRefusal::ProviderMisbehaved,
        SignInRefusal::TokenRejected(TokenFault::Nonce),
        SignInRefusal::EmailUnverified,
        SignInRefusal::NotAllowed,
        SignInRefusal::TooManySessions,
        SignInRefusal::NoRandomness,
        SignInRefusal::NoHostedDomain,
        SignInRefusal::OtherHostedDomain,
    ];
    let errors = [
        ConnectError::Secret(SecretError::Failed),
        ConnectError::Unreachable,
        ConnectError::Metadata(MetadataFault::NoTokenEndpoint),
        ConnectError::Keys,
    ];
    // Each output is named by its position in the list, never by its own
    // text, which is what the test checks.
    let mut shown: Vec<(String, String)> = refusals
        .iter()
        .enumerate()
        .flat_map(|(number, refusal)| {
            [
                (
                    format!("the Debug of refusal {number}"),
                    format!("{refusal:?}"),
                ),
                (
                    format!("the Display of refusal {number}"),
                    refusal.to_string(),
                ),
            ]
        })
        .collect();
    shown.extend(errors.iter().enumerate().flat_map(|(number, error)| {
        [
            (format!("the Debug of error {number}"), format!("{error:?}")),
            (format!("the Display of error {number}"), error.to_string()),
        ]
    }));
    for (place, text) in shown {
        assert!(!text.is_empty(), "{place} is empty");
        assert_hidden(
            &place,
            &text,
            &[
                ("the client secret", CLIENT_SECRET),
                ("the email", EMAIL),
                ("an @", "@"),
            ],
        );
    }
}

#[test]
fn the_two_hosted_domain_refusals_format_without_an_email_or_an_hd_value() {
    for refusal in [
        SignInRefusal::NoHostedDomain,
        SignInRefusal::OtherHostedDomain,
    ] {
        assert!(!refusal.is_temporary());
        for (place, text) in [
            ("a hosted-domain refusal's Debug", format!("{refusal:?}")),
            ("a hosted-domain refusal's Display", refusal.to_string()),
        ] {
            assert!(!text.is_empty(), "{place} is empty");
            assert_hidden(
                place,
                &text,
                &[
                    ("the email", EMAIL),
                    ("the domain", DOMAIN),
                    ("an @", "@"),
                    ("the word example", "example"),
                ],
            );
        }
    }
}

#[tokio::test]
async fn debug_output_of_a_domain_config_and_a_domain_sign_in_hides_the_email_and_the_domain() {
    let fake = Fake::start().await;
    fake.set_hd(Some(json!(DOMAIN)));
    let (authenticator, _clock) = connect_domain(&fake).await;
    let signed_in = sign_in(&authenticator, &fake).await.unwrap();
    // The principal itself names the email: the admitted value is there.
    assert_eq!(signed_in.principal().id().as_str(), EMAIL);
    for (place, shown) in [
        (
            "the domain config's Debug",
            format!("{:?}", domain_config(&fake)),
        ),
        ("the authenticator's Debug", format!("{authenticator:?}")),
        ("the sign-in's Debug", format!("{signed_in:?}")),
    ] {
        assert_hidden(
            place,
            &shown,
            &[("the email", EMAIL), ("the domain", DOMAIN)],
        );
    }
}
