//! What the sharing dialog learns before any everyone grant exists: the
//! audience a new one would record, and whether the caller owns the share.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{MemoryGrantStore, MemoryShareStore};
use flare_core::{
    Admission, Audience, DocumentText, MailDomain, Person, Principal, PrincipalId, Role,
    ShareContent, ShareId, ShareTitle, Shares, Standing, Timestamp,
};

fn principal(text: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(text).unwrap(),
        Person::try_from(text).unwrap(),
        None,
    )
}

fn domain() -> MailDomain {
    MailDomain::try_from("example.com").unwrap()
}

#[test]
fn an_anyone_rule_with_everyone_signed_in_off_offers_no_everyone_audience() {
    let shares = Shares::new(MemoryShareStore::new(), MemoryGrantStore::new());
    assert_eq!(shares.everyone_audience(), None);
}

#[test]
fn a_domain_rule_offers_its_domain_and_a_list_offers_the_admitted() {
    let base = || Shares::new(MemoryShareStore::new(), MemoryGrantStore::new());
    assert_eq!(
        base()
            .admitting(Admission::Domain(domain()), false)
            .everyone_audience(),
        Some(Audience::Domain(domain()))
    );
    assert_eq!(
        base()
            .admitting(Admission::Listed, false)
            .everyone_audience(),
        Some(Audience::Admitted)
    );
    assert_eq!(
        base()
            .admitting(Admission::Anyone, true)
            .everyone_audience(),
        Some(Audience::SignedIn)
    );
}

#[test]
fn the_grant_list_says_the_owner_owns_the_share_and_an_admin_does_not() {
    let shares = Shares::new(MemoryShareStore::new(), MemoryGrantStore::new());
    let owner = principal("ana@example.com");
    let admin = principal("ben@example.com");
    let id = ShareId::from_random([3; 16]);
    block_on(shares.create(
        &owner,
        id.clone(),
        ShareTitle::try_from("Notes").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        Timestamp::from_secs(1),
    ))
    .unwrap();
    let ben = Person::try_from("ben@example.com").unwrap();
    block_on(shares.grant(&owner, &id, &ben, Role::Admin, Timestamp::from_secs(2))).unwrap();
    let (_, mine) = block_on(shares.grants_and_standing(&owner, &id)).unwrap();
    let (listed, theirs) = block_on(shares.grants_and_standing(&admin, &id)).unwrap();
    assert_eq!(mine, Standing::Owner);
    assert_ne!(theirs, Standing::Owner);
    assert_eq!(listed.len(), 1);
}
