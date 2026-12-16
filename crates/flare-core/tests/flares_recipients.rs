//! `Flares` records each person a share or a grant reaches in the
//! granter's list of past recipients, and reads and forgets that list for
//! its granter alone.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryRecipientStore,
    MemoryResponseStore, MemorySequence, MemoryShareStore,
};
use flare_core::{
    Admission, AllAdmitted, DocumentText, FlareError, Flares, Group, IdentityKind, MailDomain,
    NewFlare, NoTeams, PastRecipient, Person, Principal, PrincipalId, RecipientStore,
    RecipientStoreError, ShareContent, ShareError, ShareId, ShareTitle, Timestamp,
};

type Memory<P = MemoryRecipientStore> = Flares<
    MemoryShareStore,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
    NoTeams,
    AllAdmitted,
    P,
>;

/// A recipient store whose every call fails.
struct Broken;

impl RecipientStore for Broken {
    async fn record(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
        _at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        Err(RecipientStoreError::Unavailable)
    }

    async fn list(
        &self,
        _granter: &PrincipalId,
    ) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        Err(RecipientStoreError::Unavailable)
    }

    async fn forget(
        &self,
        _granter: &PrincipalId,
        _recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        Err(RecipientStoreError::Unavailable)
    }
}

fn service<P>(recipients: P) -> Memory<P> {
    let sequence = MemorySequence::new();
    Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::with_sequence(sequence.clone()),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .admitting(
        Admission::Domain(MailDomain::try_from("example.com").unwrap()),
        false,
    )
    .with_recipients(recipients)
}

fn memory() -> Memory {
    service(MemoryRecipientStore::new())
}

fn person(text: &str) -> Person {
    Person::try_from(text).unwrap()
}

fn principal(text: &str) -> Principal {
    Principal::with_person(PrincipalId::try_from(text).unwrap(), person(text), None)
}

fn alice() -> Principal {
    principal("alice@example.com")
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

fn flare(byte: u8, with: &[&str], re: &[ShareId]) -> NewFlare {
    NewFlare::new(
        id(byte),
        ShareTitle::try_from(format!("Flare {byte}").as_str()).unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        with.iter().map(|text| person(text)).collect(),
        re.to_vec(),
    )
}

/// The caller's list as (identifier, last shared, shares).
fn listed<P: RecipientStore>(
    flares: &Memory<P>,
    who: &Principal,
    like: &str,
) -> Vec<(String, u64, u32)> {
    block_on(flares.past_recipients(who, like, 20))
        .unwrap()
        .into_iter()
        .map(|entry| {
            (
                entry.person.as_str().to_owned(),
                entry.last_shared.as_secs(),
                entry.shares,
            )
        })
        .collect()
}

fn row(text: &str, seconds: u64, shares: u32) -> (String, u64, u32) {
    (text.to_owned(), seconds, shares)
}

#[test]
fn a_share_records_each_person_it_granted_in_the_sharers_list() {
    let flares = memory();
    let shared = block_on(flares.share(
        &alice(),
        flare(1, &["bob@example.com", "carol@example.com"], &[]),
        at(10),
    ))
    .unwrap();
    assert_eq!(shared.unrecorded, 0);
    assert_eq!(
        listed(&flares, &alice(), ""),
        [
            row("bob@example.com", 10, 1),
            row("carol@example.com", 10, 1)
        ]
    );
}

#[test]
fn a_second_flare_to_one_person_adds_a_share_and_moves_the_time() {
    let flares = memory();
    block_on(flares.share(&alice(), flare(1, &["bob@example.com"], &[]), at(10))).unwrap();
    block_on(flares.share(&alice(), flare(2, &["bob@example.com"], &[]), at(20))).unwrap();
    assert_eq!(
        listed(&flares, &alice(), ""),
        [row("bob@example.com", 20, 2)]
    );
}

#[test]
fn a_grant_records_the_people_it_granted_and_skips_those_who_held_a_grant() {
    let flares = memory();
    block_on(flares.share(&alice(), flare(1, &["bob@example.com"], &[]), at(10))).unwrap();
    let with = [person("bob@example.com"), person("dan@example.com")];
    block_on(flares.grant_all(&alice(), &id(1), &with, &[], &[], at(30))).unwrap();
    assert_eq!(
        listed(&flares, &alice(), ""),
        [row("dan@example.com", 30, 1), row("bob@example.com", 10, 1)]
    );
}

#[test]
fn an_everyone_grant_and_the_owner_grant_of_a_response_are_not_recorded() {
    let flares = memory();
    block_on(flares.share(
        &alice(),
        flare(1, &["bob@example.com"], &[]).with_groups(vec![Group::Everyone]),
        at(10),
    ))
    .unwrap();
    let bob = principal("bob@example.com");
    block_on(flares.share(&bob, flare(2, &[], &[id(1)]), at(20))).unwrap();
    assert_eq!(
        listed(&flares, &alice(), ""),
        [row("bob@example.com", 10, 1)]
    );
    assert!(listed(&flares, &bob, "").is_empty());
}

#[test]
fn a_failed_list_write_keeps_the_grant_and_counts_the_person() {
    let flares = service(Broken);
    let shared =
        block_on(flares.share(&alice(), flare(1, &["bob@example.com"], &[]), at(10))).unwrap();
    assert_eq!(shared.granted.len(), 1);
    assert_eq!(shared.unrecorded, 1);
    let bob = principal("bob@example.com");
    assert!(block_on(flares.shares().open(&bob, &id(1), None)).is_ok());
}

#[test]
fn a_list_that_cannot_be_read_answers_unavailable_and_a_working_one_answers() {
    let broken = service(Broken);
    assert_eq!(
        block_on(broken.past_recipients(&alice(), "", 8)),
        Err(FlareError::PastRecipientsUnavailable)
    );
    assert!(block_on(memory().past_recipients(&alice(), "", 8)).is_ok());
}

#[test]
fn past_recipients_match_the_text_in_any_case_and_stop_at_the_limit() {
    let flares = memory();
    for (byte, name) in [
        (1, "ana@example.com"),
        (2, "daniel@example.com"),
        (3, "ola@example.com"),
    ] {
        block_on(flares.share(&alice(), flare(byte, &[name], &[]), at(u64::from(byte)))).unwrap();
    }
    assert_eq!(
        listed(&flares, &alice(), "AN"),
        [
            row("daniel@example.com", 2, 1),
            row("ana@example.com", 1, 1)
        ]
    );
    let first = block_on(flares.past_recipients(&alice(), "example", 1)).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].person.as_str(), "ola@example.com");
}

#[test]
fn one_granters_list_is_never_read_by_another() {
    let flares = memory();
    block_on(flares.share(&alice(), flare(1, &["bob@example.com"], &[]), at(10))).unwrap();
    assert!(listed(&flares, &principal("carol@example.com"), "").is_empty());
}

#[test]
fn forget_removes_a_suggestion_and_keeps_the_grant() {
    let flares = memory();
    block_on(flares.share(&alice(), flare(1, &["bob@example.com"], &[]), at(10))).unwrap();
    let bob = person("bob@example.com");
    assert_eq!(block_on(flares.forget_recipient(&alice(), &bob)), Ok(true));
    assert_eq!(block_on(flares.forget_recipient(&alice(), &bob)), Ok(false));
    assert!(listed(&flares, &alice(), "").is_empty());
    let reader = principal("bob@example.com");
    assert!(block_on(flares.shares().open(&reader, &id(1), None)).is_ok());
}

#[test]
fn a_caller_without_a_person_of_the_kind_has_no_list_and_one_with_it_has() {
    let flares = memory().with_identity(IdentityKind::Username);
    assert_eq!(
        block_on(flares.past_recipients(&alice(), "", 8)),
        Err(FlareError::Share(ShareError::NoPerson(
            IdentityKind::Username
        )))
    );
    assert!(block_on(flares.past_recipients(&principal("ana"), "", 8)).is_ok());
}

#[test]
fn a_username_deployment_records_usernames() {
    let flares = memory().with_identity(IdentityKind::Username);
    block_on(flares.share(&principal("ana"), flare(1, &["bo"], &[]), at(10))).unwrap();
    assert_eq!(listed(&flares, &principal("ana"), "b"), [row("bo", 10, 1)]);
}
