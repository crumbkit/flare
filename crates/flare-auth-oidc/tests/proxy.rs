//! The proxy sign-in: a token that a single sign-on proxy signed is
//! accepted from the cookie or as a bearer only when every check passes,
//! and each check refuses its own fault. Every refusal test has a twin that
//! shows the admitted case.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/fake_proxy.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake issuer is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod fake_proxy;

use fake_proxy::{
    AUDIENCE, DOMAIN, EMAIL, FakeProxy, KeysReply, PRINCIPAL, Sign, allow_list, domain_rule,
};
use flare_auth_oidc::{
    Admit, Clock as _, Identity, IdentityClaim, ProxyAlgorithm, ProxyAlgorithms,
    ProxyAuthenticator, ProxyConnectError, ProxyRefusal, TestClock,
};
use flare_core::{AuthError, Authenticator as _, Credential, Person, Principal};
use serde_json::{Value, json};
use std::time::{Duration, UNIX_EPOCH};

async fn check(
    authenticator: &ProxyAuthenticator<flare_auth_oidc::TestClock>,
    token: &str,
) -> Result<Principal, ProxyRefusal> {
    authenticator.check(&Credential::session(token)).await
}

#[tokio::test]
async fn an_rs256_token_in_the_cookie_signs_the_allow_listed_person_in() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let principal = check(&proxy, &fake.token(Sign::Rs256)).await.unwrap();
    assert_eq!(principal.id().as_str(), PRINCIPAL);
    assert_eq!(principal.email().unwrap().as_str(), EMAIL);
}

#[tokio::test]
async fn an_es256_token_signs_the_person_in() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let principal = check(&proxy, &fake.token(Sign::Es256)).await.unwrap();
    assert_eq!(principal.id().as_str(), PRINCIPAL);
}

#[tokio::test]
async fn the_same_token_as_a_bearer_signs_the_person_in() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let bearer = Credential::bearer(fake.token(Sign::Rs256));
    let principal = proxy.authenticate(&bearer).await.unwrap();
    assert_eq!(principal.id().as_str(), PRINCIPAL);
}

#[tokio::test]
async fn an_unsigned_token_is_refused_before_any_key_is_fetched() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let before = fake.fetches();
    let refused = check(&proxy, &fake.token(Sign::AlgNone)).await;
    assert_eq!(refused, Err(ProxyRefusal::Algorithm));
    assert_eq!(fake.fetches(), before);
}

#[tokio::test]
async fn an_hs256_token_keyed_with_the_public_key_is_refused() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let refused = check(&proxy, &fake.token(Sign::Hs256WithPublicKey)).await;
    assert_eq!(refused, Err(ProxyRefusal::Algorithm));
}

#[tokio::test]
async fn an_algorithm_the_config_does_not_list_is_refused_and_a_listed_one_accepted() {
    let fake = FakeProxy::start().await;
    let rs256_only = ProxyAlgorithms::new(&[ProxyAlgorithm::Rs256]).unwrap();
    let config = fake.config_with_algorithms(Admit::Emails(allow_list()), rs256_only);
    let (proxy, _clock) = fake.connect_config(config).await;
    let refused = check(&proxy, &fake.token(Sign::Es256)).await;
    assert_eq!(refused, Err(ProxyRefusal::Algorithm));
    assert!(check(&proxy, &fake.token(Sign::Rs256)).await.is_ok());
}

#[tokio::test]
async fn every_listed_alg_verifies_with_its_own_algorithm_and_any_other_is_refused() {
    let fake = FakeProxy::start().await;
    let listings: [&[ProxyAlgorithm]; 3] = [
        &[ProxyAlgorithm::Rs256],
        &[ProxyAlgorithm::Es256],
        &[ProxyAlgorithm::Rs256, ProxyAlgorithm::Es256],
    ];
    for listed in listings {
        let algorithms = ProxyAlgorithms::new(listed).unwrap();
        let config = fake.config_with_algorithms(Admit::Emails(allow_list()), algorithms);
        let (proxy, _clock) = fake.connect_config(config).await;
        for (sign, algorithm) in [
            (Sign::Rs256, ProxyAlgorithm::Rs256),
            (Sign::Es256, ProxyAlgorithm::Es256),
        ] {
            let checked = check(&proxy, &fake.token(sign)).await;
            if listed.contains(&algorithm) {
                assert!(checked.is_ok(), "{listed:?} {sign:?}: {checked:?}");
            } else {
                assert_eq!(checked, Err(ProxyRefusal::Algorithm), "{listed:?} {sign:?}");
            }
        }
        for sign in [Sign::AlgNone, Sign::Hs256WithPublicKey] {
            let checked = check(&proxy, &fake.token(sign)).await;
            assert_eq!(checked, Err(ProxyRefusal::Algorithm), "{listed:?} {sign:?}");
        }
    }
}

#[tokio::test]
async fn a_changed_signature_is_refused() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let refused = check(&proxy, &fake.token(Sign::BadSignature)).await;
    assert_eq!(refused, Err(ProxyRefusal::Signature));
}

#[tokio::test]
async fn an_unknown_key_is_refused_after_one_refetch_and_a_second_waits_a_minute() {
    let fake = FakeProxy::start().await;
    let (proxy, clock) = fake.connect().await;
    let before = fake.fetches();
    let refused = check(&proxy, &fake.token(Sign::UnpublishedKey)).await;
    assert_eq!(refused, Err(ProxyRefusal::UnknownKey));
    assert_eq!(fake.fetches(), before + 1);
    let again = check(&proxy, &fake.token(Sign::UnpublishedKey)).await;
    assert_eq!(again, Err(ProxyRefusal::UnknownKey));
    assert_eq!(
        fake.fetches(),
        before + 1,
        "no second fetch within a minute"
    );
    clock.advance(Duration::from_secs(61));
    let _ = check(&proxy, &fake.token(Sign::UnpublishedKey)).await;
    assert_eq!(fake.fetches(), before + 2);
}

#[tokio::test]
async fn a_key_the_key_set_no_longer_lists_is_refused_after_a_refetch() {
    let fake = FakeProxy::start().await;
    let (proxy, clock) = fake.connect().await;
    assert!(check(&proxy, &fake.token(Sign::Es256)).await.is_ok());
    fake.unpublish(fake_proxy::EC_KID);
    // The cached set is used for an hour, so the key is still known.
    assert!(check(&proxy, &fake.token(Sign::Es256)).await.is_ok());
    clock.advance(Duration::from_secs(60 * 60 + 1));
    let refused = check(&proxy, &fake.token(Sign::Es256)).await;
    assert_eq!(refused, Err(ProxyRefusal::UnknownKey));
}

#[tokio::test]
async fn an_unknown_key_whose_refetch_fails_leaves_the_proxy_unavailable() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    fake.keys_reply(KeysReply::Down);
    let answer = proxy
        .authenticate(&Credential::session(fake.token(Sign::UnpublishedKey)))
        .await;
    assert_eq!(answer, Err(AuthError::Unavailable));
    // The failed fetch counts against the one-a-minute limit, so the next
    // unknown key fetches nothing and is still unavailable, because the
    // last fetch failed.
    let before = fake.fetches();
    let refused = check(&proxy, &fake.token(Sign::UnpublishedKey)).await;
    assert_eq!(refused, Err(ProxyRefusal::KeysUnavailable));
    assert_eq!(fake.fetches(), before);
}

/// A token that every check accepts once `clock` has moved on by `ahead`
/// seconds from now.
fn token_ahead(fake: &FakeProxy, sign: Sign, ahead: u64) -> String {
    let now = fake_proxy::now_seconds() + ahead;
    fake.token_with(sign, |claims| {
        claims.insert("iat".into(), serde_json::json!(now));
        claims.insert("exp".into(), serde_json::json!(now + 300));
    })
}

#[tokio::test]
async fn a_key_set_over_an_hour_old_keeps_its_keys_while_its_address_is_down_and_fetches_once_a_minute()
 {
    let fake = FakeProxy::start().await;
    let (proxy, clock) = fake.connect().await;
    fake.keys_reply(KeysReply::Down);
    let hour = 60 * 60 + 1;
    clock.advance(Duration::from_secs(hour));
    let before = fake.fetches();
    for _ in 0..3 {
        let token = token_ahead(&fake, Sign::Rs256, hour);
        assert!(
            check(&proxy, &token).await.is_ok(),
            "the held key still verifies"
        );
    }
    assert_eq!(fake.fetches(), before + 1, "one fetch for three requests");
    clock.advance(Duration::from_secs(61));
    let token = token_ahead(&fake, Sign::Rs256, hour + 61);
    assert!(check(&proxy, &token).await.is_ok());
    assert_eq!(
        fake.fetches(),
        before + 2,
        "a minute later it fetches again"
    );
    // The admitted twin: once the address answers, the next fetch replaces
    // the set, and an unpublished key is refused.
    fake.keys_reply(KeysReply::Normal);
    fake.unpublish(fake_proxy::RSA_KID);
    clock.advance(Duration::from_secs(61));
    let token = token_ahead(&fake, Sign::Rs256, hour + 122);
    assert_eq!(check(&proxy, &token).await, Err(ProxyRefusal::UnknownKey));
}

/// A token that every check accepts at the time `clock` reads.
fn token_at(fake: &FakeProxy, clock: &TestClock) -> String {
    let now = clock
        .wall()
        .duration_since(UNIX_EPOCH)
        .expect("a time after 1970")
        .as_secs();
    fake.token_with(Sign::Rs256, |claims| {
        claims.insert("iat".into(), serde_json::json!(now));
        claims.insert("exp".into(), serde_json::json!(now + 300));
    })
}

#[tokio::test]
async fn a_held_key_refused_a_day_after_the_last_fetch_stays_refused_after_the_clock_steps_back() {
    let fake = FakeProxy::start().await;
    let (proxy, clock) = fake.connect().await;
    fake.keys_reply(KeysReply::Down);
    // The admitted twin: within the day after the last successful fetch,
    // the held key answers while the key set address is down.
    clock.advance(Duration::from_secs(23 * 60 * 60));
    assert!(check(&proxy, &token_at(&fake, &clock)).await.is_ok());
    clock.advance(Duration::from_secs(2 * 60 * 60));
    let refused = check(&proxy, &token_at(&fake, &clock)).await;
    assert_eq!(refused, Err(ProxyRefusal::KeysUnavailable));
    // The system clock is set back a week. No time has passed for the
    // cache, so the key it refused stays refused, now and after the next
    // failed fetch.
    clock.step_back(Duration::from_secs(7 * 24 * 60 * 60));
    let after_the_step = check(&proxy, &token_at(&fake, &clock)).await;
    assert_eq!(after_the_step, Err(ProxyRefusal::KeysUnavailable));
    clock.advance(Duration::from_secs(61));
    let a_minute_later = check(&proxy, &token_at(&fake, &clock)).await;
    assert_eq!(a_minute_later, Err(ProxyRefusal::KeysUnavailable));
}

#[tokio::test]
async fn after_the_host_is_suspended_the_set_is_fetched_and_a_held_key_refused_on_wall_time() {
    let fake = FakeProxy::start().await;
    let (proxy, clock) = fake.connect().await;
    let before = fake.fetches();
    // The twin: after 59 minutes asleep the set is under an hour old, so
    // the key answers without a fetch.
    clock.suspend(Duration::from_secs(59 * 60));
    assert!(check(&proxy, &token_at(&fake, &clock)).await.is_ok());
    assert_eq!(fake.fetches(), before);
    // Two more minutes asleep make the set over an hour old by the wall
    // clock, although the monotonic clock did not move, so it is fetched.
    clock.suspend(Duration::from_secs(2 * 60));
    assert!(check(&proxy, &token_at(&fake, &clock)).await.is_ok());
    assert_eq!(fake.fetches(), before + 1);
    // A day asleep with the address down: the held key is refused.
    fake.keys_reply(KeysReply::Down);
    clock.suspend(Duration::from_secs(25 * 60 * 60));
    let refused = check(&proxy, &token_at(&fake, &clock)).await;
    assert_eq!(refused, Err(ProxyRefusal::KeysUnavailable));
}

#[tokio::test]
async fn a_header_algorithm_of_another_family_than_its_key_is_refused_and_a_matching_one_accepted()
{
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    for sign in [Sign::Es256NamingTheRsaKey, Sign::Rs256NamingTheEcKey] {
        let refused = check(&proxy, &fake.token(sign)).await;
        assert_eq!(refused, Err(ProxyRefusal::Algorithm), "{sign:?}");
    }
    for sign in [Sign::Es256, Sign::Rs256] {
        assert!(check(&proxy, &fake.token(sign)).await.is_ok(), "{sign:?}");
    }
}

#[tokio::test]
async fn the_refusal_of_an_unavailable_key_set_is_temporary() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    fake.keys_reply(KeysReply::Down);
    let refused = check(&proxy, &fake.token(Sign::UnpublishedKey)).await;
    assert_eq!(refused, Err(ProxyRefusal::KeysUnavailable));
    assert!(ProxyRefusal::KeysUnavailable.is_temporary());
    assert!(!ProxyRefusal::Signature.is_temporary());
}

#[tokio::test]
async fn a_token_for_another_application_is_refused_and_an_audience_list_holding_ours_accepted() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let other = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("aud".into(), json!("another-app"));
    });
    assert_eq!(check(&proxy, &other).await, Err(ProxyRefusal::Audience));
    let listed = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("aud".into(), json!(["another-app", AUDIENCE]));
    });
    assert!(check(&proxy, &listed).await.is_ok());
}

#[tokio::test]
async fn a_token_from_another_issuer_is_refused() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let other = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("iss".into(), json!("https://sso.example.com/other"));
    });
    assert_eq!(check(&proxy, &other).await, Err(ProxyRefusal::Issuer));
}

fn at(offset: i64) -> Value {
    let now = i64::try_from(fake_proxy::now_seconds()).unwrap();
    json!(now + offset)
}

#[tokio::test]
async fn a_token_expired_past_the_leeway_is_refused_and_one_within_it_accepted() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let expired = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("exp".into(), at(-120));
    });
    assert_eq!(check(&proxy, &expired).await, Err(ProxyRefusal::Expired));
    let within = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("exp".into(), at(-30));
    });
    assert!(check(&proxy, &within).await.is_ok());
}

#[tokio::test]
async fn a_token_with_no_expiry_is_refused() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let endless = fake.token_with(Sign::Rs256, |claims| {
        claims.remove("exp");
    });
    assert_eq!(check(&proxy, &endless).await, Err(ProxyRefusal::Malformed));
}

#[tokio::test]
async fn a_token_not_yet_valid_or_issued_ahead_is_refused_and_one_within_the_leeway_accepted() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    for claim in ["nbf", "iat"] {
        let ahead = fake.token_with(Sign::Rs256, |claims| {
            claims.insert(claim.into(), at(120));
        });
        assert_eq!(
            check(&proxy, &ahead).await,
            Err(ProxyRefusal::NotYetValid),
            "{claim}"
        );
        let within = fake.token_with(Sign::Rs256, |claims| {
            claims.insert(claim.into(), at(30));
        });
        assert!(check(&proxy, &within).await.is_ok(), "{claim}");
    }
}

#[tokio::test]
async fn a_token_without_an_address_in_the_identity_claim_is_refused() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let missing = fake.token_with(Sign::Rs256, |claims| {
        claims.remove("email");
    });
    assert_eq!(check(&proxy, &missing).await, Err(ProxyRefusal::NoIdentity));
    let not_an_address = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("email".into(), json!("ada"));
    });
    assert_eq!(
        check(&proxy, &not_an_address).await,
        Err(ProxyRefusal::NoIdentity)
    );
}

#[tokio::test]
async fn a_configured_identity_claim_names_the_person() {
    let fake = FakeProxy::start().await;
    let config = fake
        .config(Admit::Emails(allow_list()))
        .with_identity_claim(IdentityClaim::try_from("upn").unwrap());
    let (proxy, _clock) = fake.connect_config(config).await;
    let token = fake.token_with(Sign::Rs256, |claims| {
        claims.remove("email");
        claims.insert("upn".into(), json!(EMAIL));
    });
    assert_eq!(
        check(&proxy, &token).await.unwrap().id().as_str(),
        PRINCIPAL
    );
}

#[tokio::test]
async fn an_unverified_address_is_refused_and_one_with_no_verified_claim_accepted() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let unverified = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("email_verified".into(), json!(false));
    });
    assert_eq!(
        check(&proxy, &unverified).await,
        Err(ProxyRefusal::EmailUnverified)
    );
    let unstated = fake.token_with(Sign::Rs256, |claims| {
        claims.remove("email_verified");
    });
    assert!(check(&proxy, &unstated).await.is_ok());
}

#[tokio::test]
async fn an_address_off_the_allow_list_is_not_admitted() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let stranger = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("email".into(), json!("eve@example.com"));
    });
    assert_eq!(
        check(&proxy, &stranger).await,
        Err(ProxyRefusal::NotAdmitted)
    );
}

#[tokio::test]
async fn the_domain_rule_compares_the_address_domain_exactly() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect_config(fake.config(domain_rule())).await;
    let colleague = fake.token_with(Sign::Rs256, |claims| {
        claims.insert(
            "email".into(),
            json!(format!("Grace@{}", DOMAIN.to_uppercase())),
        );
    });
    let principal = check(&proxy, &colleague).await.unwrap();
    assert_eq!(principal.id().as_str(), "grace@example.com");
    for outsider in [
        "eve@other.com",
        "eve@sub.example.com",
        "eve@example.com.evil",
    ] {
        let token = fake.token_with(Sign::Rs256, |claims| {
            claims.insert("email".into(), json!(outsider));
        });
        assert_eq!(
            check(&proxy, &token).await,
            Err(ProxyRefusal::NotAdmitted),
            "{outsider}"
        );
    }
}

#[tokio::test]
async fn an_address_that_starts_with_team_names_no_person_and_a_colleague_signs_in() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect_config(fake.config(domain_rule())).await;
    for email in ["team:ana@example.com", "Team:Ana@Example.com"] {
        let token = fake.token_with(Sign::Rs256, |claims| {
            claims.insert("email".into(), json!(email));
        });
        assert_eq!(
            check(&proxy, &token).await,
            Err(ProxyRefusal::NoIdentity),
            "{email}"
        );
    }
    let colleague = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("email".into(), json!("ana@example.com"));
    });
    assert!(check(&proxy, &colleague).await.is_ok());
}

#[tokio::test]
async fn a_token_over_8_kib_is_refused_before_it_is_decoded() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let big = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("padding".into(), json!("x".repeat(8 * 1024)));
    });
    assert_eq!(check(&proxy, &big).await, Err(ProxyRefusal::TooLong));
    let fits = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("padding".into(), json!("x".repeat(4 * 1024)));
    });
    assert!(check(&proxy, &fits).await.is_ok());
}

#[tokio::test]
async fn connect_fails_when_the_key_set_cannot_be_fetched_and_succeeds_when_it_can() {
    let fake = FakeProxy::start().await;
    fake.keys_reply(KeysReply::Down);
    let config = fake.config(Admit::Emails(allow_list()));
    let refused = ProxyAuthenticator::connect(config.clone()).await;
    assert_eq!(refused.err(), Some(ProxyConnectError::Unreachable));
    fake.keys_reply(KeysReply::Normal);
    assert!(ProxyAuthenticator::connect(config).await.is_ok());
}

#[tokio::test]
async fn connect_fails_on_a_key_set_with_no_usable_key_or_more_than_20_keys() {
    let fake = FakeProxy::start().await;
    let config = fake.config(Admit::Emails(allow_list()));
    let symmetric = json!({ "keys": [{ "kty": "oct", "kid": "k", "k": "c2VjcmV0" }] });
    fake.keys_reply(KeysReply::Json(symmetric));
    let refused = ProxyAuthenticator::connect(config.clone()).await;
    assert_eq!(refused.err(), Some(ProxyConnectError::Unusable));
    let many: Vec<Value> = (0..21)
        .map(|n| json!({ "kty": "EC", "crv": "P-256", "kid": format!("k{n}"), "x": "AA", "y": "AA" }))
        .collect();
    fake.keys_reply(KeysReply::Json(json!({ "keys": many })));
    let refused = ProxyAuthenticator::connect(config).await;
    assert_eq!(refused.err(), Some(ProxyConnectError::Unusable));
}

#[tokio::test]
async fn a_refusal_names_its_check_and_never_the_token() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect().await;
    let token = fake.token(Sign::BadSignature);
    let refusal = check(&proxy, &token).await.unwrap_err();
    assert_eq!(refusal.check(), "signature");
    let shown = format!("{refusal} {refusal:?} {proxy:?}");
    assert!(
        !shown.contains(&token),
        "the refusal or the proxy prints the token"
    );
    assert!(
        !shown.contains(EMAIL),
        "the refusal or the proxy prints the email address"
    );
}

fn usernames(fake: &FakeProxy, admit: Admit) -> flare_auth_oidc::ProxyConfig {
    fake.config(admit).with_identity(Identity::Username(
        IdentityClaim::try_from("preferred_username").unwrap(),
    ))
}

fn username_list() -> flare_auth_oidc::AllowList {
    flare_auth_oidc::AllowList::new(vec![flare_auth_oidc::AllowEntry::new(
        Person::try_from("ada").unwrap(),
        flare_core::PrincipalId::try_from(PRINCIPAL).unwrap(),
    )])
    .unwrap()
}

#[tokio::test]
async fn a_username_token_with_email_verified_false_or_absent_signs_in_by_username() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake
        .connect_config(usernames(&fake, Admit::Emails(username_list())))
        .await;
    let unverified = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
        claims.insert("email_verified".into(), json!(false));
    });
    let principal = check(&proxy, &unverified).await.unwrap();
    assert_eq!(principal.person(), Some(&Person::try_from("ada").unwrap()));
    assert_eq!(principal.id().as_str(), PRINCIPAL);
    assert_eq!(principal.email(), None, "an unverified email is not kept");
    let absent = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
        claims.remove("email_verified");
    });
    assert!(check(&proxy, &absent).await.unwrap().email().is_none());
    let verified = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
    });
    let kept = check(&proxy, &verified).await.unwrap();
    assert_eq!(kept.email().unwrap().as_str(), EMAIL);
}

#[tokio::test]
async fn a_username_token_whose_claim_is_missing_or_an_address_is_refused_with_no_identity() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect_config(usernames(&fake, Admit::Anyone)).await;
    let missing = fake.token(Sign::Rs256);
    assert_eq!(check(&proxy, &missing).await, Err(ProxyRefusal::NoIdentity));
    let address = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!(EMAIL));
    });
    assert_eq!(check(&proxy, &address).await, Err(ProxyRefusal::NoIdentity));
    let named = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("bo"));
    });
    let principal = check(&proxy, &named).await.unwrap();
    assert_eq!(principal.person(), Some(&Person::try_from("bo").unwrap()));
}

#[tokio::test]
async fn a_list_entry_admits_only_the_username_it_names() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake
        .connect_config(usernames(&fake, Admit::Emails(username_list())))
        .await;
    let other = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("bo"));
    });
    assert_eq!(check(&proxy, &other).await, Err(ProxyRefusal::NotAdmitted));
    let listed = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
    });
    assert!(check(&proxy, &listed).await.is_ok());
}

#[tokio::test]
async fn a_domain_rule_admits_a_username_only_with_a_verified_email_at_the_domain() {
    let fake = FakeProxy::start().await;
    let (proxy, _clock) = fake.connect_config(usernames(&fake, domain_rule())).await;
    let at_domain = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
    });
    let principal = check(&proxy, &at_domain).await.unwrap();
    assert_eq!(principal.email().unwrap().as_str(), EMAIL);
    let unverified = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
        claims.insert("email_verified".into(), json!(false));
    });
    assert_eq!(
        check(&proxy, &unverified).await,
        Err(ProxyRefusal::NotAdmitted)
    );
    let elsewhere = fake.token_with(Sign::Rs256, |claims| {
        claims.insert("preferred_username".into(), json!("ada"));
        claims.insert("email".into(), json!("ada@outside.example"));
    });
    assert_eq!(
        check(&proxy, &elsewhere).await,
        Err(ProxyRefusal::NotAdmitted)
    );
}
