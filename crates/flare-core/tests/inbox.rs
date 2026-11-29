//! `Flares::inbox` and `Flares::mark_seen`: every share granted to the
//! reader, directly or through a team, newest activity first, each saying
//! what is new to the reader since they last opened it.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySeenStore,
    MemorySequence, MemoryShareStore, MemoryTeamStore,
};
use flare_core::{
    AllAdmitted, CommentBody, CommentDraft, CommentId, CommentKey, DocumentText, FlareError,
    FlareTeams, Flares, Fresh, Group, Inbox, InboxRow, MAX_LISTED, NewFlare, Person, Position,
    Principal, PrincipalId, SeenMark, SeenStore, SeenStoreError, ShareContent, ShareId, ShareTitle,
    ShareVersion, TeamName, Teams, Timestamp,
};

type Memory = Flares<
    MemoryShareStore,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
    FlareTeams<MemoryTeamStore>,
    AllAdmitted,
>;

fn memory() -> Memory {
    let sequence = MemorySequence::new();
    Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::with_sequence(sequence.clone()),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_teams(FlareTeams::new(MemoryTeamStore::new()))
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

fn dan() -> Principal {
    person("dan@example.com")
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn wide_id(number: u32) -> ShareId {
    let mut bytes = [0xee; 16];
    bytes[..4].copy_from_slice(&number.to_be_bytes());
    ShareId::from_random(bytes)
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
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

fn share(flares: &Memory, who: &Principal, flare: NewFlare, seconds: u64) {
    block_on(flares.share(who, flare, at(seconds))).unwrap();
}

fn comment(flares: &Memory, who: &Principal, flare: &ShareId, tag: u16, seconds: u64) {
    let [high, low] = tag.to_be_bytes();
    let draft = CommentDraft::new(
        CommentId::from_random([high, low, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3]),
        flare.clone(),
        None,
        CommentBody::try_from(format!("words {tag}").as_str()).unwrap(),
        CommentKey::try_from(format!("key-{tag}").as_str()).unwrap(),
    );
    block_on(flares.post_comment(who, draft, at(seconds))).unwrap();
}

fn inbox(flares: &Memory, who: &Principal, seen: &MemorySeenStore) -> Inbox {
    block_on(flares.inbox(who, seen)).unwrap()
}

fn row<'a>(inbox: &'a Inbox, flare: &ShareId) -> &'a InboxRow {
    inbox
        .rows
        .iter()
        .find(|row| row.share.id() == flare)
        .unwrap()
}

/// Opens `flare` as its reading page does: at the head and the latest
/// version.
fn open(flares: &Memory, who: &Principal, flare: &ShareId, seen: &MemorySeenStore, seconds: u64) {
    let head = block_on(flares.activity_head()).unwrap();
    let opened = block_on(flares.shares().open(who, flare, None)).unwrap();
    block_on(flares.mark_seen(who, flare, head, opened.share.latest(), seen, at(seconds))).unwrap();
}

#[test]
fn a_share_the_reader_never_opened_is_a_new_share_and_opening_it_clears_the_row() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    let before = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&before, &id(1)).new, Some(Fresh::Share));
    open(&flares, &bob(), &id(1), &seen, 2);
    let after = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&after, &id(1)).new, None);
    assert!(row(&after, &id(1)).direct);
    assert_eq!(after.rows.len(), 1);
}

#[test]
fn a_comment_by_someone_else_after_the_mark_is_new_and_the_readers_own_comment_is_not() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com", "carol@example.com"], &[]),
        1,
    );
    open(&flares, &bob(), &id(1), &seen, 2);
    comment(&flares, &bob(), &id(1), 1, 3);
    let own = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&own, &id(1)).new, None);
    assert_eq!(row(&own, &id(1)).comments, 1);
    comment(&flares, &carol(), &id(1), 2, 4);
    let other = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&other, &id(1)).new, Some(Fresh::Comments(1)));
    assert_eq!(row(&other, &id(1)).comments, 2);
}

#[test]
fn new_comments_are_counted_to_fifty_one() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com", "carol@example.com"], &[]),
        1,
    );
    open(&flares, &bob(), &id(1), &seen, 2);
    for tag in 0..60 {
        comment(&flares, &carol(), &id(1), tag, 3);
    }
    let read = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&read, &id(1)).new, Some(Fresh::Comments(51)));
    assert_eq!(row(&read, &id(1)).comments, 51);
}

#[test]
fn a_response_the_reader_can_open_is_new_and_one_they_cannot_open_changes_nothing_beside_a_twin_who_can()
 {
    let flares = memory();
    let seen = MemorySeenStore::new();
    let readers = ["bob@example.com", "carol@example.com", "dan@example.com"];
    share(&flares, &alice(), new_flare(id(1), &readers, &[]), 1);
    open(&flares, &bob(), &id(1), &seen, 2);
    open(&flares, &carol(), &id(1), &seen, 2);
    // Carol's own response is not new to her, and bob cannot open it.
    share(&flares, &carol(), new_flare(id(3), &[], &[id(1)]), 3);
    assert_eq!(row(&inbox(&flares, &bob(), &seen), &id(1)).new, None);
    assert_eq!(row(&inbox(&flares, &carol(), &seen), &id(1)).new, None);
    // Dan's response is shared with carol and not with bob.
    share(
        &flares,
        &dan(),
        new_flare(id(4), &["carol@example.com"], &[id(1)]),
        4,
    );
    let bob_reads = inbox(&flares, &bob(), &seen);
    let carol_reads = inbox(&flares, &carol(), &seen);
    assert_eq!(row(&bob_reads, &id(1)).new, None);
    assert_eq!(row(&carol_reads, &id(1)).new, Some(Fresh::Response));
    assert_eq!(row(&carol_reads, &id(1)).activity, at(4));
}

#[test]
fn a_version_newer_than_the_one_the_reader_opened_is_new() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    open(&flares, &bob(), &id(1), &seen, 2);
    let content = ShareContent::Document(DocumentText::try_from("# Two\n").unwrap());
    block_on(flares.shares().publish(&alice(), &id(1), content, at(3))).unwrap();
    let read = inbox(&flares, &bob(), &seen);
    assert_eq!(row(&read, &id(1)).new, Some(Fresh::Version));
    assert_eq!(row(&read, &id(1)).activity, at(3));
}

#[test]
fn rows_list_the_newest_activity_first() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    share(
        &flares,
        &alice(),
        new_flare(id(2), &["bob@example.com"], &[]),
        2,
    );
    share(
        &flares,
        &alice(),
        new_flare(id(3), &["bob@example.com"], &[]),
        3,
    );
    comment(&flares, &alice(), &id(1), 1, 9);
    let read = inbox(&flares, &bob(), &seen);
    let order: Vec<&ShareId> = read.rows.iter().map(|row| row.share.id()).collect();
    assert_eq!(order, [&id(1), &id(3), &id(2)]);
    assert_eq!(row(&read, &id(1)).activity, at(9));
}

#[test]
fn a_share_that_responds_to_a_flare_the_reader_owns_names_it() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &bob(),
        new_flare(id(1), &["alice@example.com"], &[]),
        1,
    );
    share(&flares, &alice(), new_flare(id(2), &[], &[id(1)]), 2);
    share(
        &flares,
        &alice(),
        new_flare(id(3), &["bob@example.com"], &[]),
        3,
    );
    let read = inbox(&flares, &bob(), &seen);
    let mine: Vec<&ShareId> = row(&read, &id(2))
        .responds_to
        .iter()
        .map(|flare| flare.id())
        .collect();
    assert_eq!(mine, [&id(1)]);
    assert!(row(&read, &id(3)).responds_to.is_empty());
    assert_eq!(read.rows.len(), 2, "bob's own flare is not in his inbox");
}

#[test]
fn a_share_granted_through_a_team_names_the_team() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    let design = TeamName::try_from("design").unwrap();
    block_on(flares.create_team(&alice(), design.clone(), at(1))).unwrap();
    block_on(flares.shares().teams().add(
        &email("alice@example.com"),
        &design,
        &email("bob@example.com"),
    ))
    .unwrap();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &[], &[]).with_groups(vec![Group::Team(design.clone())]),
        2,
    );
    let read = inbox(&flares, &bob(), &seen);
    assert!(!row(&read, &id(1)).direct);
    assert_eq!(row(&read, &id(1)).groups, [Group::Team(design)]);
}

#[test]
fn past_the_most_shares_listed_the_inbox_lists_the_newest_and_says_more_follow() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    for number in 0..=u32::try_from(MAX_LISTED).unwrap() {
        let owner = if number % 2 == 0 { alice() } else { carol() };
        let flare = new_flare(wide_id(number), &["bob@example.com"], &[]);
        share(&flares, &owner, flare, u64::from(number) + 1);
    }
    let read = inbox(&flares, &bob(), &seen);
    assert_eq!(read.rows.len(), MAX_LISTED);
    assert!(read.more);
    assert!(read.rows.iter().all(|row| row.share.id() != &wide_id(0)));
}

#[test]
fn a_mark_above_the_head_is_clamped_to_the_head_and_an_older_mark_changes_nothing() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    comment(&flares, &alice(), &id(1), 1, 2);
    let head = block_on(flares.activity_head()).unwrap();
    let far = Position::new(head.get() + 1_000);
    let first = ShareVersion::first();
    let held = block_on(flares.mark_seen(&bob(), &id(1), far, first, &seen, at(3))).unwrap();
    assert_eq!(held.position, head);
    let older =
        block_on(flares.mark_seen(&bob(), &id(1), Position::new(0), first, &seen, at(4))).unwrap();
    assert_eq!(older, held);
}

#[test]
fn a_mark_on_a_flare_the_reader_cannot_open_is_not_found_and_writes_nothing() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    let first = ShareVersion::first();
    let refused =
        block_on(flares.mark_seen(&carol(), &id(1), Position::new(1), first, &seen, at(2)));
    let missing = block_on(flares.mark_seen(&bob(), &id(9), Position::new(1), first, &seen, at(2)));
    assert_eq!(refused.unwrap_err(), FlareError::NotFound);
    assert_eq!(missing.unwrap_err(), FlareError::NotFound);
    let carol_id = PrincipalId::try_from("carol@example.com").unwrap();
    assert_eq!(
        block_on(seen.get_many(&carol_id, &[id(1)])).unwrap(),
        [None]
    );
    let admitted =
        block_on(flares.mark_seen(&bob(), &id(1), Position::new(1), first, &seen, at(2)));
    assert!(admitted.is_ok());
}

/// A seen store that never answers.
struct DownSeen;

impl SeenStore for DownSeen {
    async fn mark(
        &self,
        _reader: &PrincipalId,
        _flare: &ShareId,
        _mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        Err(SeenStoreError::Unavailable)
    }

    async fn get_many(
        &self,
        _reader: &PrincipalId,
        _flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        Err(SeenStoreError::Unavailable)
    }
}

#[test]
fn a_seen_store_that_does_not_answer_fails_the_inbox_and_shows_no_row() {
    let flares = memory();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    let failed = block_on(flares.inbox(&bob(), &DownSeen));
    assert_eq!(failed.unwrap_err(), FlareError::SeenUnavailable);
    let answered = block_on(flares.inbox(&bob(), &MemorySeenStore::new()));
    assert_eq!(answered.unwrap().rows.len(), 1);
}
