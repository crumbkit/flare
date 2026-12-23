//! Unit tests of the domain that a view token carries, and what a `domain`
//! rule makes of the viewer it opens to.

use super::{LABEL, Refused, open, seal_with};
use flare_auth_oidc::{Admit, AdmitRefusal, DomainRule, WorkspaceDomain};
use flare_core::{
    Email, KeyBytes, KeyId, MailDomain, SealingKey, ShareId, ShareVersion, Timestamp,
};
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
    ))
}

/// The plain text of a well-formed token, with no `d`.
fn plain() -> Value {
    json!({
        "s": "0123456789abcdef0123456789abcdef",
        "v": 1,
        "p": "bo@example.com",
        "w": "bo@example.com",
        "m": "bo@example.com",
        "i": NOW,
        "x": NOW + 60,
    })
}

/// Opens a token sealed from the plain text `plain`.
fn sealed(plain: &[u8]) -> Result<super::Claims, Refused> {
    let text = seal_with(&key(), LABEL, plain.to_vec()).unwrap();
    let body = text.split_once('.').unwrap().1;
    open(&key(), body, NOW)
}

/// Opens a token sealed from [`plain`] with `name` set to `value`, or
/// with no `name` when `value` is `None`.
fn with(name: &str, value: Option<Value>) -> Result<super::Claims, Refused> {
    let mut plain = plain();
    match value {
        Some(value) => plain[name] = value,
        None => {
            plain.as_object_mut().unwrap().remove(name);
        }
    }
    sealed(plain.to_string().as_bytes())
}

/// Opens a token sealed from claims with `d` set to `domain`, or with no
/// `d` when `domain` is `None`.
fn opened(domain: Option<Value>) -> Result<super::Claims, Refused> {
    with("d", domain)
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

#[test]
fn a_view_token_with_a_malformed_m_is_refused() {
    for address in [
        json!("not an address"),
        json!(""),
        json!(7),
        json!(["bo@example.com"]),
    ] {
        assert_eq!(
            with("m", Some(address.clone())).map(|_| ()),
            Err(Refused::Invalid),
            "{address}"
        );
    }
}

#[test]
fn a_view_token_with_a_malformed_w_is_refused_as_a_malformed_m_is() {
    for person in [json!(""), json!(7)] {
        assert_eq!(
            with("w", Some(person.clone())).map(|_| ()),
            Err(Refused::Invalid),
            "{person}"
        );
    }
}

#[test]
fn a_view_token_with_a_well_formed_m_opens_to_that_address() {
    let claims = with("m", Some(json!("bo@example.com"))).unwrap();
    assert_eq!(
        claims.viewer.email(),
        Some(&Email::try_from("bo@example.com").unwrap())
    );
}

#[test]
fn a_view_token_with_no_m_opens_and_its_viewer_keeps_the_address_of_their_person() {
    for address in [None, Some(Value::Null)] {
        let claims = with("m", address).unwrap();
        assert_eq!(
            claims.viewer.email(),
            Some(&Email::try_from("bo@example.com").unwrap())
        );
    }
}

#[test]
fn a_view_token_whose_share_or_version_is_malformed_does_not_open() {
    for (name, value) in [
        ("s", json!("not-hex")),
        ("s", json!(7)),
        ("v", json!(0)),
        ("v", json!(4_294_967_296_u64)),
        ("v", json!("1")),
    ] {
        assert_eq!(
            with(name, Some(value.clone())).map(|_| ()),
            Err(Refused::Invalid),
            "{name}: {value}"
        );
    }
}

#[test]
fn a_token_sealed_before_this_change_still_opens() {
    // The plain text exactly as the release before typed claims wrote
    // it, field for field, with a `null` domain.
    let before = format!(
        r#"{{"d":null,"i":{NOW},"m":"bo@example.com","p":"bo@example.com","s":"0123456789abcdef0123456789abcdef","v":3,"w":"bo@example.com","x":{}}}"#,
        NOW + 60
    );
    let claims = sealed(before.as_bytes()).unwrap();
    assert_eq!(
        claims.share,
        ShareId::try_from("0123456789abcdef0123456789abcdef").unwrap()
    );
    assert_eq!(claims.version, ShareVersion::try_from(3).unwrap());
    assert_eq!(claims.viewer.id().as_str(), "bo@example.com");
    assert_eq!(claims.viewer.admit_domain(), None);
}
