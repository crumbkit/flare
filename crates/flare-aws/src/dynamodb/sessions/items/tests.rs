//! Unit tests of the session item's `admit_domain` attribute.

use super::{session_from, session_item};
use crate::dynamodb::items::{ItemKind, Malformed, attr, number, text};
use flare_core::{Digest, Email, MailDomain, Principal, Timestamp};

fn principal() -> Principal {
    let email = Email::try_from("ana@example.com").unwrap();
    Principal::with_email(email.principal_id(), email)
}

fn domain() -> MailDomain {
    MailDomain::try_from("example.com").unwrap()
}

fn item_of(principal: &Principal) -> super::Item {
    session_item(
        &Digest::from_bytes([1; 32]),
        principal,
        Timestamp::from_secs(10),
        Timestamp::from_secs(20),
    )
}

#[test]
fn a_session_item_writes_its_admit_domain_and_reads_it_back() {
    let admitted = principal().with_admit_domain(Some(domain()));
    let item = item_of(&admitted);
    assert_eq!(item.get(attr::ADMIT_DOMAIN), Some(&text("example.com")));
    assert_eq!(session_from(&item).map(|held| held.principal), Ok(admitted));
}

#[test]
fn a_session_item_without_an_admit_domain_reads_as_admitted_by_no_domain_rule() {
    let item = item_of(&principal());
    assert!(!item.contains_key(attr::ADMIT_DOMAIN));
    let read = session_from(&item).map(|held| held.principal);
    assert_eq!(read.as_ref().map(Principal::admit_domain), Ok(None));
}

#[test]
fn a_session_item_whose_admit_domain_is_not_a_text_domain_is_malformed() {
    for value in [number(7), text("no-dot"), text("exa mple.com")] {
        let mut item = item_of(&principal());
        item.insert(attr::ADMIT_DOMAIN.to_owned(), value);
        assert_eq!(
            session_from(&item).map(|_| ()),
            Err(Malformed(ItemKind::Session))
        );
    }
}

#[test]
fn a_stored_session_whose_address_starts_with_team_is_malformed() {
    for stored in ["team:ana@example.com", "Team:Ana@Example.com"] {
        let mut item = item_of(&principal());
        item.insert(attr::EMAIL.to_owned(), text(stored));
        assert_eq!(
            session_from(&item).map(|_| ()),
            Err(Malformed(ItemKind::Session)),
            "{stored}"
        );
        let mut item = item_of(&principal());
        item.insert(attr::PERSON.to_owned(), text(stored));
        assert_eq!(
            session_from(&item).map(|_| ()),
            Err(Malformed(ItemKind::Session)),
            "{stored}"
        );
    }
}

#[test]
fn a_guard_with_a_rev_that_does_not_parse_is_malformed() {
    for refused in ["not a rev", "", &"A".repeat(32), &"0".repeat(31)] {
        let guard = super::Item::from([(attr::REV.to_owned(), text(refused))]);
        assert_eq!(
            super::guard_rev(&guard),
            Err(Malformed(ItemKind::SessionGuard))
        );
    }
}

#[test]
fn a_guard_with_the_rev_a_sign_in_wrote_reads_as_that_rev() {
    let rev = crate::dynamodb::items::Rev::from_bytes([7; 16]);
    let guard = super::Item::from([(attr::REV.to_owned(), text(rev.as_str()))]);
    assert_eq!(super::guard_rev(&guard), Ok(rev));
}
