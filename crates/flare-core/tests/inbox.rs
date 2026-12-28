//! `Flares::inbox` and `Flares::mark_seen`: every share granted to the
//! reader, directly or through a team, newest activity first, each saying
//! what is new to the reader since they last opened it.
#![cfg(test)]

#[path = "support/counted_stores.rs"]
mod counted_stores;

use counted_stores::{Counted, Probe};
use flare_core::MAX_TEAMS_JOINED;
use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryCursorStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemorySequence, MemoryShareDeletes, MemoryShareStore,
    MemoryTeamStore,
};
use flare_core::{
    AllAdmitted, CommentBody, CommentDraft, CommentId, CommentKey, DocumentText, FlareError,
    FlareTeams, Flares, Fresh, Group, Inbox, InboxRow, MAX_LISTED, NewFlare, Person, PersonId,
    Position, Principal, PrincipalId, SeenMark, SeenStore, SeenStoreError, ShareContent, ShareId,
    ShareTitle, ShareVersion, TeamName, Teams, Timestamp,
};
use flare_core::{IndexEntry, NewEntry, NewLink, Reader, ResponseStore};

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
    .with_teams(FlareTeams::new(
        MemoryTeamStore::new(),
        flare_core::memory::sequential_team_bits,
    ))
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
    let carol_id = PersonId::try_from("carol@example.com").unwrap();
    assert_eq!(
        block_on(seen.get_many(&carol_id, &[id(1)])).unwrap(),
        [None]
    );
    let admitted =
        block_on(flares.mark_seen(&bob(), &id(1), Position::new(1), first, &seen, at(2)));
    assert!(admitted.is_ok());
}

#[test]
fn a_seen_store_that_does_not_hold_the_flare_answers_not_found() {
    let flares = memory();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    // The seen store reads a share store that holds no flare.
    let seen = MemorySeenStore::new();
    let _linked = MemoryShareDeletes::new(
        &MemoryShareStore::new(),
        &MemoryGrantStore::new(),
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &seen,
    );
    let first = ShareVersion::first();
    let refused = block_on(flares.mark_seen(&bob(), &id(1), Position::new(1), first, &seen, at(2)));
    assert_eq!(refused.unwrap_err(), FlareError::NotFound);
}

/// A seen store that never answers.
struct DownSeen;

impl SeenStore for DownSeen {
    async fn mark(
        &self,
        _reader: &PersonId,
        _flare: &ShareId,
        _mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        Err(SeenStoreError::Unavailable)
    }

    async fn get_many(
        &self,
        _reader: &PersonId,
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

type Counting = Flares<
    Counted<MemoryShareStore>,
    Counted<MemoryGrantStore>,
    Counted<MemoryResponseStore>,
    Counted<MemoryCommentStore>,
    MemoryCursorStore,
    FlareTeams<Counted<MemoryTeamStore>>,
    AllAdmitted,
>;

/// Flares over memory stores that count their reads in the probe.
fn counting() -> (Counting, Probe) {
    let probe = Probe::default();
    let sequence = MemorySequence::new();
    let flares = Flares::new(
        Counted::new(MemoryShareStore::new(), &probe),
        Counted::new(MemoryGrantStore::new(), &probe),
        Counted::new(MemoryResponseStore::with_sequence(sequence.clone()), &probe),
        Counted::new(MemoryCommentStore::with_sequence(sequence), &probe),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_teams(FlareTeams::new(
        Counted::new(MemoryTeamStore::new(), &probe),
        flare_core::memory::sequential_team_bits,
    ));
    (flares, probe)
}

fn counted_share(flares: &Counting, who: &Principal, flare: NewFlare, seconds: u64) {
    block_on(flares.share(who, flare, at(seconds))).unwrap();
}

/// Shares `flare` and publishes its version 2, so a row reads the time of
/// its latest version.
fn counted_share_twice(flares: &Counting, who: &Principal, flare: NewFlare, seconds: u64) {
    let shared = block_on(flares.share(who, flare, at(seconds))).unwrap();
    let content = ShareContent::Document(DocumentText::try_from("# Two\n").unwrap());
    block_on(
        flares
            .shares()
            .publish(who, shared.share.id(), content, at(seconds + 1)),
    )
    .unwrap();
}

/// Links `response` to `flare` and writes an index entry for `reader`
/// that lists it, as an entry left behind after the reader lost the
/// response would be.
fn stale_entry(flares: &Counting, reader: &Principal, response: &ShareId, flare: &ShareId) {
    stale_entry_of(
        flares,
        Reader::Person(PersonId::try_from(reader.id().as_str()).unwrap()),
        response,
        flare,
    );
}

fn stale_entry_of(flares: &Counting, reader: Reader, response: &ShareId, flare: &ShareId) {
    let new = NewLink::new(
        response.clone(),
        flare.clone(),
        ShareVersion::first(),
        at(5),
    );
    let link = block_on(flares.responses().link(new)).unwrap();
    block_on(flares.responses().index(vec![NewEntry::new(reader, link)])).unwrap();
}

fn entries_of(flares: &Counting, reader: &Principal, flare: &ShareId) -> Vec<IndexEntry> {
    let reader = Reader::Person(PersonId::try_from(reader.id().as_str()).unwrap());
    block_on(flares.responses().latest_visible(&reader, flare, 100)).unwrap()
}

/// Dan's team `ops`, which bob is not in, and `count` flares of dan's
/// shared with it, so that bob's check of each reads the share, bob's
/// grant and the share's grants before refusing it.
fn dans_hidden_responses(flares: &Counting, count: u8) -> Vec<ShareId> {
    let ops = TeamName::try_from("ops").unwrap();
    block_on(flares.create_team(&dan(), ops.clone(), at(1))).unwrap();
    (0..count)
        .map(|tag| {
            let response =
                ShareId::from_random([0xd0, tag, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9]);
            let flare =
                new_flare(response.clone(), &[], &[]).with_groups(vec![Group::Team(ops.clone())]);
            counted_share(flares, &dan(), flare, 2);
            response
        })
        .collect()
}

/// The store reads of one row of a share granted to the caller alone and
/// published more than once, besides the share's read in the listing and
/// the checks of responses: the caller's grant, the latest version, the
/// newest comments, the caller's index entries and the response links.
const ROW_READS: usize = 5;

/// The reads of a check of a response the caller cannot open, shared with
/// a team: the share, the caller's grant and the share's grants. The
/// caller's teams were read once for the call.
const HIDDEN_RESPONSE_READS: usize = 3;

/// The reads of the call itself for a caller in no team: the caller's
/// teams for the listing, the caller's grants, the caller's own shares
/// and the caller's teams again for the checks.
const CALL_READS: usize = 4;

#[test]
fn a_row_reads_nothing_for_responses_the_reader_owns_and_checks_at_most_two_they_cannot_open() {
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    counted_share_twice(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com", "dan@example.com"], &[]),
        1,
    );
    for tag in 0..8 {
        counted_share(&flares, &bob(), new_flare(id(0x40 + tag), &[], &[id(1)]), 3);
    }
    for response in dans_hidden_responses(&flares, 8) {
        stale_entry(&flares, &bob(), &response, &id(1));
    }
    assert_eq!(entries_of(&flares, &bob(), &id(1)).len(), 16);
    probe.take_reads();
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(read.rows.len(), 1);
    assert_eq!(row(&read, &id(1)).new, Some(Fresh::Share));
    // The listing reads the share once more.
    assert_eq!(
        probe.take_reads(),
        CALL_READS + 1 + ROW_READS + 2 * HIDDEN_RESPONSE_READS
    );
}

#[test]
fn a_response_the_reader_can_open_behind_their_own_responses_is_still_new() {
    let (flares, _) = counting();
    let seen = MemorySeenStore::new();
    let readers = ["bob@example.com", "carol@example.com"];
    counted_share(&flares, &alice(), new_flare(id(1), &readers, &[]), 1);
    let head = block_on(flares.activity_head()).unwrap();
    block_on(flares.mark_seen(&bob(), &id(1), head, ShareVersion::first(), &seen, at(2))).unwrap();
    counted_share(
        &flares,
        &carol(),
        new_flare(id(2), &["bob@example.com"], &[id(1)]),
        3,
    );
    for tag in 0..8 {
        counted_share(&flares, &bob(), new_flare(id(0x40 + tag), &[], &[id(1)]), 4);
    }
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(row(&read, &id(1)).new, Some(Fresh::Response));
}

#[test]
fn an_inbox_of_five_hundred_shares_each_with_responses_the_reader_cannot_open_stays_within_its_worst_case()
 {
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    counted_share(&flares, &bob(), new_flare(id(0xb0), &[], &[]), 1);
    let hidden = dans_hidden_responses(&flares, 3);
    for number in 0..u32::try_from(MAX_LISTED).unwrap() {
        let owner = if number % 2 == 0 { alice() } else { carol() };
        let flare = wide_id(number);
        let with = ["bob@example.com", "dan@example.com"];
        counted_share_twice(&flares, &owner, new_flare(flare.clone(), &with, &[]), 3);
        for response in &hidden {
            stale_entry(&flares, &bob(), response, &flare);
        }
    }
    probe.take_reads();
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(read.rows.len(), MAX_LISTED);
    let worst = CALL_READS + MAX_LISTED * (1 + ROW_READS + 2 * HIDDEN_RESPONSE_READS);
    assert_eq!(probe.take_reads(), worst);
    assert_eq!(worst, 6_004, "docs/inbox.md states this figure");
}

#[test]
fn an_inbox_of_five_hundred_shares_through_the_most_teams_a_reader_joins_stays_within_its_worst_case()
 {
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    counted_share(&flares, &bob(), new_flare(id(0xb0), &[], &[]), 1);
    let hidden = dans_hidden_responses(&flares, 3);
    let teams: Vec<(Principal, TeamName)> = (0..MAX_TEAMS_JOINED)
        .map(|number| {
            let owner = if number % 2 == 0 { alice() } else { carol() };
            let team = TeamName::try_from(format!("team-{number}").as_str()).unwrap();
            block_on(flares.create_team(&owner, team.clone(), at(1))).unwrap();
            let by = owner.person().unwrap().clone();
            block_on(
                flares
                    .shares()
                    .teams()
                    .add(&by, &team, &email("bob@example.com")),
            )
            .unwrap();
            (owner, team)
        })
        .collect();
    for number in 0..u32::try_from(MAX_LISTED).unwrap() {
        let (owner, team) = &teams[usize::try_from(number).unwrap() % teams.len()];
        let flare = wide_id(number);
        let to_team =
            new_flare(flare.clone(), &[], &[]).with_groups(vec![Group::Team(team.clone())]);
        counted_share_twice(&flares, owner, to_team, 3);
        for response in &hidden {
            stale_entry_of(
                &flares,
                Reader::Group(Group::Team(team.clone())),
                response,
                &flare,
            );
        }
    }
    probe.take_reads();
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(read.rows.len(), MAX_LISTED);
    // The call reads bob's teams twice, each one read and one read per
    // team, and the grants of bob and of each team, and bob's shares. A
    // row reads the listed share, bob's grant and the share's grants and
    // its latest version, the comments, the index of bob and of the
    // team, the response links, and checks two hidden responses.
    let call = 2 * (1 + MAX_TEAMS_JOINED) + (1 + MAX_TEAMS_JOINED) + 1;
    let worst = call + MAX_LISTED * (1 + 3 + 1 + 2 + 1 + 2 * HIDDEN_RESPONSE_READS);
    assert_eq!(probe.take_reads(), worst);
    assert_eq!(worst, 7_100, "docs/inbox.md states this figure");
}

#[test]
fn an_inbox_of_five_hundred_shares_never_republished_with_no_responses_reads_four_times_per_share()
{
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    for number in 0..u32::try_from(MAX_LISTED).unwrap() {
        let owner = if number % 2 == 0 { alice() } else { carol() };
        let flare = new_flare(wide_id(number), &["bob@example.com"], &[]);
        counted_share(&flares, &owner, flare, u64::from(number) + 1);
    }
    probe.take_reads();
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(read.rows.len(), MAX_LISTED);
    // The listed share, bob's grant, the comments and bob's index entries.
    // Bob owns no flare, so no row reads its response links.
    assert_eq!(probe.take_reads(), CALL_READS + MAX_LISTED * 4);
    counted_share(&flares, &bob(), new_flare(id(0xb0), &[], &[]), 9_000);
    probe.take_reads();
    block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(probe.take_reads(), CALL_READS + MAX_LISTED * 5);
}

#[test]
fn a_marker_written_before_a_revoke_is_left_unused_and_the_inbox_lists_nothing() {
    let flares = memory();
    let seen = MemorySeenStore::new();
    share(
        &flares,
        &alice(),
        new_flare(id(1), &["bob@example.com"], &[]),
        1,
    );
    open(&flares, &bob(), &id(1), &seen, 2);
    block_on(flares.revoke(&alice(), &id(1), &[email("bob@example.com")], &[])).unwrap();
    let bob_id = PersonId::try_from("bob@example.com").unwrap();
    assert!(block_on(seen.get_many(&bob_id, &[id(1)])).unwrap()[0].is_some());
    assert!(inbox(&flares, &bob(), &seen).rows.is_empty());
}

#[test]
fn a_grant_revoked_after_the_listing_leaves_its_row_out() {
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    let with = ["bob@example.com"];
    counted_share(&flares, &alice(), new_flare(id(1), &with, &[]), 1);
    counted_share(&flares, &alice(), new_flare(id(2), &with, &[]), 2);
    assert_eq!(block_on(flares.inbox(&bob(), &seen)).unwrap().rows.len(), 2);
    probe.revoke_after_listing(id(1), bob().id().clone());
    let read = block_on(flares.inbox(&bob(), &seen)).unwrap();
    let listed: Vec<&ShareId> = read.rows.iter().map(|row| row.share.id()).collect();
    assert_eq!(listed, [&id(2)]);
    assert!(!read.more);
}

#[test]
fn a_reader_removed_from_a_team_after_the_listing_loses_the_teams_row_and_keeps_their_own() {
    let (flares, probe) = counting();
    let seen = MemorySeenStore::new();
    let design = TeamName::try_from("design").unwrap();
    block_on(flares.create_team(&alice(), design.clone(), at(1))).unwrap();
    block_on(flares.shares().teams().add(
        &email("alice@example.com"),
        &design,
        &email("bob@example.com"),
    ))
    .unwrap();
    let to_team = new_flare(id(1), &[], &[]).with_groups(vec![Group::Team(design.clone())]);
    counted_share(&flares, &alice(), to_team, 2);
    counted_share(
        &flares,
        &alice(),
        new_flare(id(2), &["bob@example.com"], &[]),
        3,
    );
    let before = block_on(flares.inbox(&bob(), &seen)).unwrap();
    assert_eq!(before.rows.len(), 2);
    probe.leave_after_listing(design);
    let after = block_on(flares.inbox(&bob(), &seen)).unwrap();
    let listed: Vec<&ShareId> = after.rows.iter().map(|row| row.share.id()).collect();
    assert_eq!(listed, [&id(2)]);
}
