//! `Flares::responses`: the shares that respond to one flare, newest first,
//! listed only to a caller who can open both the response and the flare.
#![cfg(test)]

#[path = "support/instrumented_responses.rs"]
mod instrumented_responses;

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySequence,
    MemoryShareStore,
};
use flare_core::{
    AllAdmitted, DocumentText, FlareError, Flares, MAX_EXAMINED, NewFlare, NoTeams, Person,
    Position, Principal, PrincipalId, ResponsesPage, ShareContent, ShareError, ShareId, ShareTitle,
    ShareVersion, Timestamp,
};
use instrumented_responses::Instrumented;
use std::sync::atomic::Ordering;

type Memory = Flares<
    MemoryShareStore,
    MemoryGrantStore,
    Instrumented,
    MemoryCommentStore,
    MemoryCursorStore,
    NoTeams,
    AllAdmitted,
>;

fn memory() -> Memory {
    let sequence = MemorySequence::new();
    Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        Instrumented::over(MemoryResponseStore::with_sequence(sequence.clone())),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
}

fn email(text: &str) -> Person {
    Person::try_from(text).unwrap()
}

fn person(address: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(address).unwrap(),
        email(address),
        None,
    )
}

fn alice() -> Principal {
    person("alice@example.com")
}

fn bob() -> Principal {
    person("bob@example.com")
}

fn carol() -> Principal {
    person("carol@example.com")
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn wide_id(number: u32) -> ShareId {
    let mut bytes = [0xee; 16];
    bytes[..4].copy_from_slice(&number.to_be_bytes());
    ShareId::from_random(bytes)
}

fn new_flare(share: ShareId, with: &[&str], re: &[ShareId]) -> NewFlare {
    NewFlare::new(
        share,
        ShareTitle::try_from("A flare").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        with.iter().map(|text| email(text)).collect(),
        re.to_vec(),
    )
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

/// A service in which alice shared flare 1 with bob and carol.
fn with_flare() -> Memory {
    let flares = memory();
    block_on(flares.share(
        &alice(),
        new_flare(id(1), &["bob@example.com", "carol@example.com"], &[]),
        at(1),
    ))
    .unwrap();
    flares
}

fn first_page(flares: &Memory, who: &Principal, limit: usize) -> Result<ResponsesPage, FlareError> {
    block_on(flares.responses_to(who, &id(1), None, limit))
}

fn listed(page: &ResponsesPage) -> Vec<ShareId> {
    page.items
        .iter()
        .map(|item| item.response.id().clone())
        .collect()
}

#[test]
fn a_reader_who_can_open_both_shares_sees_the_responses_newest_first_with_the_version_each_named() {
    let flares = with_flare();
    block_on(flares.share(
        &bob(),
        new_flare(id(2), &["carol@example.com"], &[id(1)]),
        at(3),
    ))
    .unwrap();
    let content = ShareContent::Document(DocumentText::try_from("# Two\n").unwrap());
    block_on(flares.shares().publish(&alice(), &id(1), content, at(4))).unwrap();
    block_on(flares.share(
        &bob(),
        new_flare(id(3), &["carol@example.com"], &[id(1)]),
        at(5),
    ))
    .unwrap();
    let page = first_page(&flares, &carol(), 50).unwrap();
    assert_eq!(listed(&page), vec![id(3), id(2)]);
    let versions: Vec<ShareVersion> = page.items.iter().map(|item| item.version).collect();
    assert_eq!(
        versions,
        vec![ShareVersion::try_from(2).unwrap(), ShareVersion::first()]
    );
    assert_eq!(page.items[0].at, at(5));
    assert_eq!(page.before, None);
}

#[test]
fn a_reader_who_can_open_only_the_flare_sees_no_row_and_their_twin_who_can_open_both_sees_it() {
    let flares = with_flare();
    // Bob responds and shares the response with alice, as its flare's
    // owner, and with no one else.
    block_on(flares.share(&bob(), new_flare(id(2), &[], &[id(1)]), at(3))).unwrap();
    let hidden = first_page(&flares, &carol(), 50).unwrap();
    assert!(hidden.items.is_empty());
    assert_eq!(hidden.before, None);
    let shown = first_page(&flares, &alice(), 50).unwrap();
    assert_eq!(listed(&shown), vec![id(2)]);
}

#[test]
fn a_revoked_grant_on_a_response_removes_its_row_on_the_next_read() {
    let flares = with_flare();
    block_on(flares.share(
        &bob(),
        new_flare(id(2), &["carol@example.com"], &[id(1)]),
        at(3),
    ))
    .unwrap();
    assert_eq!(
        listed(&first_page(&flares, &carol(), 50).unwrap()),
        vec![id(2)]
    );
    block_on(flares.revoke(&bob(), &id(2), &[email("carol@example.com")], &[])).unwrap();
    assert!(first_page(&flares, &carol(), 50).unwrap().items.is_empty());
}

#[test]
fn a_flare_the_caller_cannot_open_gives_the_answer_of_a_missing_flare() {
    let flares = with_flare();
    let stranger = person("dan@example.com");
    let refused = block_on(flares.responses_to(&stranger, &id(1), None, 50)).unwrap_err();
    let missing = block_on(flares.responses_to(&stranger, &id(9), None, 50)).unwrap_err();
    assert_eq!(refused, FlareError::NotFound);
    assert_eq!(missing, FlareError::NotFound);
    assert!(first_page(&flares, &bob(), 50).is_ok());
}

#[test]
fn a_page_cut_by_its_limit_names_where_the_next_page_starts_and_the_last_page_names_none() {
    let flares = with_flare();
    for (share, second) in [(2, 3), (3, 4), (4, 5)] {
        block_on(flares.share(
            &bob(),
            new_flare(id(share), &["carol@example.com"], &[id(1)]),
            at(second),
        ))
        .unwrap();
    }
    let first = first_page(&flares, &carol(), 2).unwrap();
    assert_eq!(listed(&first), vec![id(4), id(3)]);
    let before = first
        .before
        .expect("a cut page names where the next starts");
    let second = block_on(flares.responses_to(&carol(), &id(1), Some(before), 2)).unwrap();
    assert_eq!(listed(&second), vec![id(2)]);
    assert_eq!(second.before, None);
}

#[test]
fn a_response_lists_the_other_flares_it_responds_to_only_when_the_reader_can_open_them() {
    let flares = with_flare();
    block_on(flares.share(
        &alice(),
        new_flare(id(5), &["bob@example.com", "carol@example.com"], &[]),
        at(2),
    ))
    .unwrap();
    block_on(flares.share(&alice(), new_flare(id(6), &["bob@example.com"], &[]), at(2))).unwrap();
    block_on(flares.share(
        &bob(),
        new_flare(id(2), &["carol@example.com"], &[id(1), id(5), id(6)]),
        at(3),
    ))
    .unwrap();
    let page = first_page(&flares, &carol(), 50).unwrap();
    let also: Vec<ShareId> = page.items[0]
        .also
        .iter()
        .map(|share| share.id().clone())
        .collect();
    assert_eq!(also, vec![id(5)]);
}

#[test]
fn hidden_links_that_fill_the_examined_limit_give_a_short_page_that_says_more_follow() {
    let flares = with_flare();
    // A response carol can open, older than every hidden one.
    block_on(flares.share(
        &bob(),
        new_flare(id(2), &["carol@example.com"], &[id(1)]),
        at(2),
    ))
    .unwrap();
    // More hidden responses than one call examines, from owners who each
    // stay under the share limit, shared with no one but alice.
    let owners: Vec<Person> = (0..4)
        .map(|n| email(&format!("p{n}@example.com")))
        .collect();
    block_on(flares.grant_all(&alice(), &id(1), &owners, &[], &[], at(2))).unwrap();
    let hidden = u32::try_from(MAX_EXAMINED).unwrap() + 1;
    for number in 0..hidden {
        let owner = person(&format!("p{}@example.com", number % 4));
        block_on(flares.share(&owner, new_flare(wide_id(number), &[], &[id(1)]), at(3))).unwrap();
    }
    let short = first_page(&flares, &carol(), 50).unwrap();
    assert!(short.items.is_empty());
    let before = short
        .before
        .expect("a page cut by the examined limit says more follow");
    let rest = block_on(flares.responses_to(&carol(), &id(1), Some(before), 50)).unwrap();
    assert_eq!(listed(&rest), vec![id(2)]);
    assert_eq!(rest.before, None);
}

#[test]
fn the_limit_is_held_between_one_and_the_largest_page() {
    let flares = with_flare();
    block_on(flares.share(
        &bob(),
        new_flare(id(2), &["carol@example.com"], &[id(1)]),
        at(3),
    ))
    .unwrap();
    let page =
        block_on(flares.responses_to(&carol(), &id(1), Some(Position::new(u64::MAX)), 0)).unwrap();
    assert_eq!(listed(&page), vec![id(2)]);
}

#[test]
fn a_page_that_fills_early_reads_its_hidden_links_in_full_batches() {
    let flares = with_flare();
    let owners: Vec<Person> = (0..4)
        .map(|n| email(&format!("p{n}@example.com")))
        .collect();
    block_on(flares.grant_all(&alice(), &id(1), &owners, &[], &[], at(2))).unwrap();
    for number in 0..60 {
        let owner = person(&format!("p{}@example.com", number % 4));
        block_on(flares.share(&owner, new_flare(wide_id(number), &[], &[id(1)]), at(3))).unwrap();
    }
    for share in [2, 3] {
        block_on(flares.share(
            &bob(),
            new_flare(id(share), &["carol@example.com"], &[id(1)]),
            at(4),
        ))
        .unwrap();
    }
    flares.responses().newest_reads.store(0, Ordering::SeqCst);
    flares.responses().take_examined();
    let page = first_page(&flares, &carol(), 3).unwrap();
    assert_eq!(listed(&page), vec![id(3), id(2)]);
    assert_eq!(page.before, None);
    assert_eq!(flares.responses().newest_reads.load(Ordering::SeqCst), 1);
    assert_eq!(flares.responses().take_examined(), 62);
}

#[test]
fn a_page_full_inside_a_batch_stops_at_its_last_row_and_names_it() {
    let flares = with_flare();
    for (share, second) in [(2, 3), (3, 4), (4, 5), (5, 6)] {
        block_on(flares.share(
            &bob(),
            new_flare(id(share), &["carol@example.com"], &[id(1)]),
            at(second),
        ))
        .unwrap();
    }
    let first = first_page(&flares, &carol(), 2).unwrap();
    let rest = block_on(flares.responses_to(&carol(), &id(1), first.before, 50)).unwrap();
    assert_eq!(listed(&first), vec![id(5), id(4)]);
    assert_eq!(listed(&rest), vec![id(3), id(2)]);
}

#[test]
fn the_count_of_a_first_page_agrees_with_the_page_and_skips_what_the_reader_cannot_open() {
    let flares = with_flare();
    block_on(flares.share(&bob(), new_flare(id(2), &[], &[id(1)]), at(3))).unwrap();
    for (share, second) in [(3, 4), (4, 5), (5, 6)] {
        block_on(flares.share(
            &bob(),
            new_flare(id(share), &["carol@example.com"], &[id(1)]),
            at(second),
        ))
        .unwrap();
    }
    let cut = block_on(flares.responses_counted(&carol(), &id(1), 2)).unwrap();
    assert_eq!((cut.shown, cut.more), (2, true));
    let whole = block_on(flares.responses_counted(&carol(), &id(1), 50)).unwrap();
    assert_eq!((whole.shown, whole.more), (3, false));
    let stranger = person("dan@example.com");
    assert_eq!(
        block_on(flares.responses_counted(&stranger, &id(1), 50)).unwrap_err(),
        FlareError::NotFound
    );
}

#[test]
fn a_response_link_that_the_store_refuses_as_deleting_answers_not_found() {
    let flares = with_flare();
    flares.responses().refuse_link.store(true, Ordering::SeqCst);
    let created = block_on(flares.share(&bob(), new_flare(id(2), &[], &[id(1)]), at(3)));
    assert!(
        matches!(
            created,
            Err(FlareError::PartlyShared {
                ref share,
                cause: ShareError::NotFound,
                ..
            }) if share == &id(2)
        ),
        "{created:?}"
    );
    block_on(flares.share(&bob(), new_flare(id(3), &[], &[]), at(4))).unwrap();
    let linked = block_on(flares.grant_all(&bob(), &id(3), &[], &[], &[id(1)], at(5)));
    assert_eq!(linked.unwrap_err(), FlareError::Share(ShareError::NotFound));
}

#[test]
fn a_response_link_whose_index_cannot_be_written_stays_partly_shared() {
    let flares = with_flare();
    block_on(flares.share(&bob(), new_flare(id(3), &[], &[]), at(4))).unwrap();
    flares.responses().fail_index.store(true, Ordering::SeqCst);
    let linked = block_on(flares.grant_all(&bob(), &id(3), &[], &[], &[id(1)], at(5)));
    assert!(
        matches!(
            linked,
            Err(FlareError::PartlyShared {
                cause: ShareError::Unavailable,
                ..
            })
        ),
        "{linked:?}"
    );
}
