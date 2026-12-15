//! `Shares::reach`: whether a signed-in person who holds a share's id can
//! open it, has no standing in it, or holds the id of no share. The
//! no-access page of the hosted site reads it.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{MemoryGrantStore, MemoryShareStore};
use flare_core::{
    DocumentText, Person, Principal, PrincipalId, Reach, Role, ShareContent, ShareError, ShareId,
    ShareTitle, Shares, Standing, Timestamp,
};

type Memory = Shares<MemoryShareStore, MemoryGrantStore>;

fn person(address: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(address).unwrap(),
        Person::try_from(address).unwrap(),
        None,
    )
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

/// A service in which alice owns share 1 and bob reads it.
fn shares() -> Memory {
    let shares = Shares::new(MemoryShareStore::new(), MemoryGrantStore::new());
    let alice = person("alice@example.com");
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    block_on(shares.create(&alice, id(1), title, content, Timestamp::from_secs(1))).unwrap();
    let bob = Person::try_from("bob@example.com").unwrap();
    block_on(shares.grant(&alice, &id(1), &bob, Role::Reader, Timestamp::from_secs(2))).unwrap();
    shares
}

#[test]
fn a_person_with_no_standing_reaches_the_share_as_a_stranger_with_its_owner() {
    let reach = block_on(shares().reach(&person("eve@example.com"), &id(1))).unwrap();
    let Reach::Stranger(share) = reach else {
        panic!("{reach:?}")
    };
    assert_eq!(share.owner().as_str(), "alice@example.com");
}

#[test]
fn the_owner_and_a_reader_reach_the_share_with_their_standing() {
    let shares = shares();
    let owner = block_on(shares.reach(&person("alice@example.com"), &id(1))).unwrap();
    let reader = block_on(shares.reach(&person("bob@example.com"), &id(1))).unwrap();
    assert_eq!(owner, Reach::Opens(Standing::Owner));
    assert_eq!(reader, Reach::Opens(Standing::Reader));
}

#[test]
fn a_missing_share_is_not_found_for_a_stranger_and_for_the_owner_of_another() {
    let shares = shares();
    for who in ["eve@example.com", "alice@example.com"] {
        assert_eq!(
            block_on(shares.reach(&person(who), &id(2))),
            Err(ShareError::NotFound),
            "{who}"
        );
    }
}
