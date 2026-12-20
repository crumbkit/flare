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
