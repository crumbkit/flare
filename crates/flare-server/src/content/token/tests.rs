//! Unit tests of the domain that a view token carries, and what a `domain`
//! rule makes of the viewer it opens to.

use super::{LABEL, Refused, open, seal_with};
use flare_auth_oidc::{Admit, AdmitRefusal, DomainRule, Reach, WorkspaceDomain};
use flare_core::{KeyBytes, KeyId, MailDomain, SealingKey, Timestamp};
use serde_json::{Value, json};

const NOW: u64 = 1_000;

fn key() -> SealingKey {
    SealingKey::new(
        KeyId::new(1).unwrap(),
        KeyBytes::new([7; 32]),
        Timestamp::from_secs(0),
    )
}

/// The rule that admits every account of example.com.
fn rule() -> Admit {
    Admit::Domain(DomainRule::new(
        WorkspaceDomain::try_from("example.com").unwrap(),
        Reach::Everything,
    ))
}

/// Opens a token sealed from claims with `d` set to `domain`, or with no
/// `d` when `domain` is `None`.
fn opened(domain: Option<Value>) -> Result<super::Claims, Refused> {
    let mut plain = json!({
        "s": "0123456789abcdef0123456789abcdef",
        "v": 1,
        "p": "bo@example.com",
        "w": "bo@example.com",
        "m": "bo@example.com",
        "i": NOW,
        "x": NOW + 60,
    });
    if let Some(domain) = domain {
        plain["d"] = domain;
    }
    let text = seal_with(&key(), LABEL, plain.to_string().into_bytes()).unwrap();
    let body = text.split_once('.').unwrap().1;
    open(&key(), body, NOW)
}

/// What the `domain` rule answers the viewer of `claims`.
fn judged(claims: &super::Claims) -> Result<(), AdmitRefusal> {
    let viewer = &claims.viewer;
    rule().admits(
        viewer.person().unwrap(),
        viewer.email(),
        viewer.admit_domain(),
    )
}

#[test]
fn a_view_token_whose_domain_is_not_text_does_not_open() {
    for domain in [
        json!(7),
        json!(["example.com"]),
        json!({"d": "example.com"}),
    ] {
        assert_eq!(opened(Some(domain)).map(|_| ()), Err(Refused::Invalid));
    }
}

#[test]
fn a_view_token_whose_domain_is_not_a_domain_does_not_open() {
    for domain in ["", "example", "exa mple.com", "example.com/x"] {
        assert_eq!(
            opened(Some(json!(domain))).map(|_| ()),
            Err(Refused::Invalid),
            "{domain}"
        );
    }
}

#[test]
fn a_view_token_without_a_domain_opens_to_a_viewer_whom_a_domain_rule_refuses() {
    for domain in [None, Some(Value::Null)] {
        let claims = opened(domain).unwrap();
        assert_eq!(claims.viewer.admit_domain(), None);
        assert_eq!(judged(&claims), Err(AdmitRefusal::NoDomain));
    }
}

#[test]
fn a_view_token_with_another_domain_opens_to_a_viewer_whom_the_rule_refuses() {
    let claims = opened(Some(json!("example.org"))).unwrap();
    assert_eq!(judged(&claims), Err(AdmitRefusal::OtherDomain));
}

#[test]
fn a_view_token_with_the_rules_domain_opens_to_a_viewer_whom_the_rule_admits() {
    let claims = opened(Some(json!("example.com"))).unwrap();
    assert_eq!(
        claims.viewer.admit_domain(),
        Some(&MailDomain::try_from("example.com").unwrap())
    );
    assert_eq!(judged(&claims), Ok(()));
}
