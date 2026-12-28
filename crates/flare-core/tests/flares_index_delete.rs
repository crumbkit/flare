//! A grant on a live flare while a response to it is being deleted: the
//! grant writes the entries of the live responses and none for the marked
//! one.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryCursorStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemorySequence, MemoryShareDeletes, MemoryShareStore,
};
use flare_core::{
    AllAdmitted, DocumentText, Flares, NewFlare, Person, Principal, PrincipalId, ShareContent,
    ShareDeletes, ShareId, ShareTitle, Timestamp,
};

type Service = Flares<
    MemoryShareStore,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
>;

fn email(name: &str) -> Person {
    Person::try_from(format!("{name}@example.com").as_str()).unwrap()
}

fn person(name: &str) -> Principal {
    let address = format!("{name}@example.com");
    Principal::with_person(
        PrincipalId::try_from(address.as_str()).unwrap(),
        email(name),
        None,
    )
}

fn id(n: u8) -> ShareId {
    ShareId::from_random([n; 16])
}

fn flare(n: u8, with: &[&str], re: &[u8]) -> NewFlare {
    NewFlare::new(
        id(n),
        ShareTitle::try_from(format!("Flare {n}").as_str()).unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        with.iter().map(|name| email(name)).collect(),
        re.iter().map(|n| id(*n)).collect(),
    )
}

/// Alice's flare 1, shared with Bob and Dan, and their responses 2 and 3
/// to it, each shared with Carol, over memory stores that a delete links.
fn site() -> (Service, MemoryShareDeletes, MemoryResponseStore) {
    let sequence = MemorySequence::new();
    let shares = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let responses = MemoryResponseStore::with_sequence(sequence.clone());
    let comments = MemoryCommentStore::with_sequence(sequence);
    let deletes = MemoryShareDeletes::new(
        &shares,
        &grants,
        &comments,
        &MemoryAccessRequests::new(),
        &responses,
        &MemorySeenStore::new(),
    );
    let flares = Flares::new(
        shares,
        grants,
        responses.clone(),
        comments,
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let at = Timestamp::from_secs(1);
    block_on(flares.share(&person("alice"), flare(1, &["bob", "dan"], &[]), at)).unwrap();
    block_on(flares.share(&person("bob"), flare(2, &["carol"], &[1]), at)).unwrap();
    block_on(flares.share(&person("dan"), flare(3, &["carol"], &[1]), at)).unwrap();
    (flares, deletes, responses)
}

/// Grants Carol flare 1, and answers the responses of her entries on it.
fn grant_carol(flares: &Service, responses: &MemoryResponseStore) -> Vec<ShareId> {
    let at = Timestamp::from_secs(2);
    block_on(flares.grant_all(&person("alice"), &id(1), &[email("carol")], &[], &[], at)).unwrap();
    let mut found: Vec<ShareId> = responses
        .entries()
        .into_iter()
        .filter(|entry| entry.reader.grantee().as_str() == "carol@example.com")
        .filter(|entry| entry.flare == id(1))
        .map(|entry| entry.response)
        .collect();
    found.sort();
    found
}

#[test]
fn a_grant_while_a_response_is_being_deleted_indexes_only_the_live_responses() {
    let (flares, deletes, responses) = site();
    block_on(deletes.mark(&id(2), Timestamp::from_secs(2))).unwrap();
    assert_eq!(grant_carol(&flares, &responses), vec![id(3)]);
}

#[test]
fn a_grant_with_no_delete_indexes_every_response() {
    let (flares, _deletes, responses) = site();
    assert_eq!(grant_carol(&flares, &responses), vec![id(2), id(3)]);
}
