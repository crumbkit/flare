//! Unit tests of the allow-list, the domain rule and the principals they
//! build.

use super::*;
use flare_core::{Email, Person};
use serde_json::{Value, json};

fn address(text: &str) -> Email {
    Email::try_from(text).unwrap()
}

fn entry(email: &str, principal: &str) -> AllowEntry {
    AllowEntry::new(
        Email::try_from(email).unwrap().into(),
        PrincipalId::try_from(principal).unwrap(),
    )
}

#[test]
fn an_allow_list_refuses_one_email_or_one_principal_twice_and_admits_distinct_entries() {
    assert_eq!(
        AllowList::new(vec![entry("a@x.net", "a"), entry("A@x.net", "b")]).map(|_| ()),
        Err(ConfigError::DuplicateEmail)
    );
    assert_eq!(
        AllowList::new(vec![entry("a@x.net", "a"), entry("b@x.net", "a")]).map(|_| ()),
        Err(ConfigError::DuplicatePrincipal)
    );
    assert!(AllowList::new(vec![entry("a@x.net", "a"), entry("b@x.net", "b")]).is_ok());
}

#[test]
fn an_allow_list_that_names_no_one_is_refused_because_no_one_could_sign_in() {
    assert_eq!(
        AllowList::new(Vec::new()).map(|_| ()),
        Err(ConfigError::EmptyAllowList)
    );
}

#[test]
fn a_workspace_domain_is_admitted_in_lower_case_whatever_case_it_is_written_in() {
    let lower = WorkspaceDomain::try_from("example.com").unwrap();
    let mixed = WorkspaceDomain::try_from("Example.COM").unwrap();
    assert_eq!(lower, mixed);
    assert_eq!(mixed.as_str(), "example.com");
    for text in ["eu.example.com", "a-b.example.co.uk", "x1.io"] {
        assert_eq!(WorkspaceDomain::try_from(text).unwrap().as_str(), text);
    }
    let longest_label = format!("{}.com", "a".repeat(63));
    assert!(WorkspaceDomain::try_from(longest_label.as_str()).is_ok());
    let longest_name = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    assert_eq!(longest_name.len(), 253);
    assert!(WorkspaceDomain::try_from(longest_name.as_str()).is_ok());
}

#[test]
fn a_workspace_domain_that_is_not_a_dns_name_of_two_labels_is_refused() {
    let long_label = format!("{}.com", "a".repeat(64));
    let long_name = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(62)
    );
    assert_eq!(long_name.len(), 254);
    for text in [
        "",
        "localhost",
        ".example.com",
        "example.com.",
        "example..com",
        "ada@example.com",
        "example .com",
        " example.com",
        "ex\u{00E4}mple.com",
        "-example.com",
        "example-.com",
        "exa_mple.com",
        long_label.as_str(),
        long_name.as_str(),
    ] {
        assert_eq!(
            WorkspaceDomain::try_from(text),
            Err(ConfigError::Domain),
            "{text:?}"
        );
    }
}

#[test]
fn an_allow_list_sign_in_builds_its_principal_with_the_verified_email_in_lower_case() {
    let allow = AllowList::new(vec![entry("ada@example.com", "google:ada")]).unwrap();
    let principal = Admit::Emails(allow)
        .principal(Some(&address("Ada@Example.com")), &Hd::Absent)
        .unwrap();
    assert_eq!(principal.id().as_str(), "google:ada");
    assert_eq!(
        principal.email(),
        Some(&Email::try_from("ada@example.com").unwrap())
    );
}

#[test]
fn an_entry_that_maps_one_address_to_another_address_shaped_principal_keeps_the_first_address() {
    let allow = AllowList::new(vec![entry("mallory@x.com", "bob@y.com")]).unwrap();
    let principal = Admit::Emails(allow)
        .principal(Some(&address("mallory@x.com")), &Hd::Absent)
        .unwrap();
    assert_eq!(principal.id().as_str(), "bob@y.com");
    assert_eq!(principal.email().map(Email::as_str), Some("mallory@x.com"));
    // The admitted twin: an address off the list is refused.
    let allow = AllowList::new(vec![entry("mallory@x.com", "bob@y.com")]).unwrap();
    assert!(
        Admit::Emails(allow)
            .principal(Some(&address("bob@y.com")), &Hd::Absent)
            .is_err()
    );
}

#[test]
fn a_domain_sign_in_builds_its_principal_with_the_verified_email_in_lower_case() {
    let rule = DomainRule::new(WorkspaceDomain::try_from("example.com").unwrap());
    let hd = Hd::Domain(MailDomain::try_from("example.com").unwrap());
    let principal = Admit::Domain(rule)
        .principal(Some(&address("Ada@Example.com")), &hd)
        .unwrap();
    assert_eq!(principal.id().as_str(), "ada@example.com");
    assert_eq!(
        principal.email().map(Email::as_str),
        Some("ada@example.com")
    );
}

/// A sign-in under the domain rule of example.com by a verified `email`
/// whose ID token carries the `hd` claim `hd`, or none.
fn domain_sign_in(email: &str, hd: Option<Value>) -> Result<Principal, SignInRefusal> {
    let rule = DomainRule::new(WorkspaceDomain::try_from("example.com").unwrap());
    let email = Email::try_from(email).ok();
    Admit::Domain(rule).principal(email.as_ref(), &Hd::of(hd.as_ref()))
}

#[test]
fn the_domain_rule_names_hd_before_the_address() {
    let bad = "not an address";
    let refused = [
        (None, bad, SignInRefusal::NoHostedDomain),
        (
            Some(json!("other.example")),
            bad,
            SignInRefusal::OtherHostedDomain,
        ),
        (Some(json!("example.com")), bad, SignInRefusal::NotAllowed),
        (Some(json!(null)), bad, SignInRefusal::OtherHostedDomain),
        (Some(json!(7)), bad, SignInRefusal::OtherHostedDomain),
        (
            Some(json!(["example.com"])),
            bad,
            SignInRefusal::OtherHostedDomain,
        ),
        (
            Some(json!(null)),
            "ada@example.com",
            SignInRefusal::OtherHostedDomain,
        ),
        (
            Some(json!(" example.com")),
            "ada@example.com",
            SignInRefusal::OtherHostedDomain,
        ),
    ];
    for (hd, email, refusal) in refused {
        let answer = domain_sign_in(email, hd.clone()).map(|principal| principal.id().clone());
        assert_eq!(answer, Err(refusal), "hd {hd:?}, email {email}");
    }
    let admitted = domain_sign_in("ada@example.com", Some(json!("Example.COM"))).unwrap();
    assert_eq!(admitted.id().as_str(), "ada@example.com");
    // U+212A KELVIN SIGN lower-cases to k under Unicode rules, so an hd
    // that holds it in place of k must not match the domain work.example.
    let rule = DomainRule::new(WorkspaceDomain::try_from("work.example").unwrap());
    let kelvin = json!("wor\u{212A}.example");
    let email = Email::try_from("ada@work.example").ok();
    let answer = Admit::Domain(rule).principal(email.as_ref(), &Hd::of(Some(&kelvin)));
    assert_eq!(
        answer.map(|principal| principal.id().clone()),
        Err(SignInRefusal::OtherHostedDomain)
    );
}

#[test]
fn the_anyone_rule_admits_any_verified_address_as_its_own_principal_and_refuses_a_malformed_one() {
    let admit = Admit::Anyone;
    let principal = admit
        .principal(Some(&address("Ola@Outside.Example")), &Hd::Absent)
        .unwrap();
    assert_eq!(principal.id().as_str(), "ola@outside.example");
    assert_eq!(principal.email().unwrap().as_str(), "ola@outside.example");
    assert_eq!(
        admit.principal(None, &Hd::Absent).unwrap_err(),
        SignInRefusal::NotAllowed
    );
    assert_eq!(admit.hosted_domain_hint(), None);
}

#[test]
fn an_allow_list_still_admits_a_listed_address_and_no_longer_admits_one_taken_off_the_list() {
    let both = AllowList::new(vec![
        entry("ana@example.org", "ana"),
        entry("bob@example.org", "bob"),
    ])
    .unwrap();
    let ana = Email::try_from("Ana@Example.org").unwrap();
    let bob = Email::try_from("bob@example.org").unwrap();
    assert!(
        Admit::Emails(both)
            .admits(&Person::from(ana.clone()), Some(&ana), None)
            .is_ok()
    );
    let bob_only = AllowList::new(vec![entry("bob@example.org", "bob")]).unwrap();
    assert!(
        !Admit::Emails(bob_only.clone())
            .admits(&Person::from(ana.clone()), Some(&ana), None)
            .is_ok()
    );
    // The admitted twin: the address still on the list is admitted.
    assert!(
        Admit::Emails(bob_only)
            .admits(&Person::from(bob.clone()), Some(&bob), None)
            .is_ok()
    );
}

#[test]
fn a_domain_rule_admits_a_credential_made_under_its_own_domain_and_refuses_any_other() {
    let rule = Admit::Domain(DomainRule::new(
        WorkspaceDomain::try_from("Example.com").unwrap(),
    ));
    // The address is in a secondary domain, which a domain rule allows.
    let elsewhere = Email::try_from("ana@secondary.example").unwrap();
    let ana = Person::from(elsewhere.clone());
    let own = MailDomain::try_from("example.com").unwrap();
    let other = MailDomain::try_from("example.org").unwrap();
    assert_eq!(rule.admits(&ana, Some(&elsewhere), Some(&own)), Ok(()));
    assert_eq!(
        rule.admits(&ana, Some(&elsewhere), Some(&other)),
        Err(AdmitRefusal::OtherDomain)
    );
    assert_eq!(
        rule.admits(&ana, Some(&elsewhere), None),
        Err(AdmitRefusal::NoDomain)
    );
    assert_eq!(
        AdmitRefusal::OtherDomain.domain_cause(),
        Some("other_domain")
    );
    assert_eq!(AdmitRefusal::NoDomain.domain_cause(), Some("no_domain"));
    assert_eq!(AdmitRefusal::NotListed.domain_cause(), None);
}

#[test]
fn the_anyone_rule_admits_every_credential_whatever_domain_admitted_it() {
    let rule = Admit::Anyone;
    let elsewhere = Email::try_from("ana@secondary.example").unwrap();
    let ana = Person::from(elsewhere.clone());
    let own = MailDomain::try_from("example.com").unwrap();
    assert_eq!(rule.admits(&ana, Some(&elsewhere), Some(&own)), Ok(()));
    assert_eq!(rule.admits(&ana, Some(&elsewhere), None), Ok(()));
}

#[test]
fn an_allow_list_refuses_an_unlisted_owner_as_not_listed_whatever_domain_admitted_them() {
    let list = Admit::Emails(AllowList::new(vec![entry("bob@example.org", "bob")]).unwrap());
    let ana = Email::try_from("ana@example.org").unwrap();
    let own = MailDomain::try_from("example.org").unwrap();
    assert_eq!(
        list.admits(&Person::from(ana.clone()), Some(&ana), Some(&own)),
        Err(AdmitRefusal::NotListed)
    );
}

#[test]
fn a_username_owner_is_admitted_by_a_list_entry_naming_it_or_its_verified_email() {
    let ada = Person::try_from("ada").unwrap();
    let by_name = AllowList::new(vec![AllowEntry::new(
        ada.clone(),
        PrincipalId::try_from("ada").unwrap(),
    )])
    .unwrap();
    assert!(
        Admit::Emails(by_name.clone())
            .admits(&ada, None, None)
            .is_ok()
    );
    let bo = Person::try_from("bo").unwrap();
    assert!(!Admit::Emails(by_name).admits(&bo, None, None).is_ok());
    let by_email = AllowList::new(vec![entry("bo@example.org", "bo")]).unwrap();
    let email = Email::try_from("bo@example.org").unwrap();
    assert!(
        Admit::Emails(by_email.clone())
            .admits(&bo, Some(&email), None)
            .is_ok()
    );
    assert!(!Admit::Emails(by_email).admits(&bo, None, None).is_ok());
}

#[test]
fn an_allow_list_refuses_one_person_named_twice() {
    let twice = AllowList::new(vec![
        AllowEntry::new(
            Person::try_from("ada").unwrap(),
            PrincipalId::try_from("one").unwrap(),
        ),
        AllowEntry::new(
            Person::try_from("Ada").unwrap(),
            PrincipalId::try_from("two").unwrap(),
        ),
    ]);
    assert!(matches!(twice, Err(ConfigError::DuplicateEmail)));
    let distinct = AllowList::new(vec![
        AllowEntry::new(
            Person::try_from("ada").unwrap(),
            PrincipalId::try_from("one").unwrap(),
        ),
        entry("ada@example.org", "two"),
    ]);
    assert!(distinct.is_ok());
}

#[test]
fn every_workspace_domain_converts_to_the_mail_domain_of_the_same_name() {
    for text in [
        "example.com",
        "EXAMPLE.org",
        "a-b.c-d.example",
        "xn--bcher-kva.example",
    ] {
        let workspace = WorkspaceDomain::try_from(text).unwrap();
        let mail = MailDomain::from(&workspace);
        assert_eq!(mail.as_str(), workspace.as_str());
        assert_eq!(
            MailDomain::try_from(text.to_ascii_lowercase().as_str()),
            Ok(mail)
        );
    }
}
