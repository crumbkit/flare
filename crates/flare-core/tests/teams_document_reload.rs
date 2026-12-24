//! A request that reads a directory team's members and its id while the
//! teams document is read again answers from one copy of the document, so
//! it never opens a share or records an id that no single copy allows.
//! Invented values only.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySequence,
    MemoryShareStore,
};
use flare_core::{
    Admission, AllAdmitted, DOCUMENT_MAX_AGE, DocumentTeams, DocumentText, DocumentUnreadable,
    Flares, Group, IdentityKind, MailDomain, NewFlare, Person, Principal, PrincipalId,
    ShareContent, ShareError, ShareId, ShareTitle, TeamName, Teams, TeamsDocument,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A teams document that answers each read with the next queued text, and
/// keeps answering the last one.
#[derive(Clone, Default)]
struct Queue(Arc<Mutex<VecDeque<&'static str>>>);

impl Queue {
    fn push(&self, text: &'static str) {
        flare_core::lock::recovered(&self.0).push_back(text);
    }

    fn drop_front(&self) {
        flare_core::lock::recovered(&self.0).pop_front();
    }
}

impl TeamsDocument for Queue {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        let mut queue = flare_core::lock::recovered(&self.0);
        let text = if queue.len() > 1 {
            queue.pop_front()
        } else {
            queue.front().copied()
        };
        text.map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| DocumentUnreadable::new("no document"))
    }
}

/// A clock that moves `step` seconds on each reading.
#[derive(Clone)]
struct Clock {
    base: Instant,
    at: Arc<AtomicU64>,
    step: Arc<AtomicU64>,
}

impl Clock {
    fn new() -> Self {
        Self {
            base: flare_core::clock::instant(),
            at: Arc::new(AtomicU64::new(0)),
            step: Arc::new(AtomicU64::new(0)),
        }
    }

    /// From now on every teams call finds the copy 61 seconds old and reads
    /// the next document.
    fn reread_on_every_call(&self) {
        self.at.fetch_add(61, Ordering::SeqCst);
        self.step.store(61, Ordering::SeqCst);
    }

    fn reader(&self) -> impl Fn() -> Instant + Send + Sync + use<> {
        let clock = self.clone();
        move || {
            let secs = clock
                .at
                .fetch_add(clock.step.load(Ordering::SeqCst), Ordering::SeqCst);
            clock.base + Duration::from_secs(secs)
        }
    }
}

fn person(name: &str) -> Principal {
    let address = format!("{name}@example.com");
    Principal::with_person(
        PrincipalId::try_from(address.as_str()).unwrap(),
        Person::try_from(address.as_str()).unwrap(),
        None,
    )
}

fn design() -> Group {
    Group::Team(TeamName::try_from("design").unwrap())
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn flare(byte: u8) -> NewFlare {
    NewFlare::new(
        id(byte),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        Vec::new(),
        Vec::new(),
    )
}

type Service<T> = Flares<
    MemoryShareStore,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
    T,
>;

fn service<T: Teams>(teams: T) -> Service<T> {
    let sequence = MemorySequence::new();
    Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::with_sequence(sequence.clone()),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_teams(teams)
    .admitting(
        Admission::Domain(MailDomain::try_from("example.com").unwrap()),
        false,
    )
}

/// design is group g-old with alice.
const OLD: &str = r#"{"teams": {"design": {"id": "g-old", "members": ["alice@example.com"]}}}"#;
/// The name design belongs to another group, g-other, with mallory; g-old
/// is not listed.
const OTHER: &str =
    r#"{"teams": {"design": {"id": "g-other", "members": ["mallory@example.com"]}}}"#;
/// design is group g-new with mallory; alice is not in it.
const NEW: &str = r#"{"teams": {"design": {"id": "g-new", "members": ["mallory@example.com"]}}}"#;

/// A grant to design records g-old. No single copy of the document lets
/// mallory open it: where she is in design, design is g-other, and where
/// design is g-old, she is not in it. A request whose teams calls straddle
/// a reload must not combine the two copies.
#[test]
fn a_reader_never_opens_a_team_grant_by_mixing_two_copies_of_the_document() {
    let queue = Queue::default();
    queue.push(OLD);
    let clock = Clock::new();
    let teams = block_on(DocumentTeams::load(queue.clone(), IdentityKind::Email))
        .unwrap()
        .with_clock(clock.reader());
    let flares = service(teams);
    let at = flare_core::Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1), at)).unwrap();
    block_on(
        flares
            .shares()
            .grant_group(&person("alice"), &id(1), &design(), at),
    )
    .unwrap();
    // mallory's first teams call reads OTHER, and every later one OLD.
    queue.push(OTHER);
    queue.push(OLD);
    queue.drop_front();
    clock.reread_on_every_call();
    let opened = block_on(flares.shares().open(&person("mallory"), &id(1), None));
    assert_eq!(
        opened.err(),
        Some(ShareError::NotFound),
        "mallory opened a share granted to group g-old, of which no copy of the document lists her a member"
    );
}

/// alice may grant a share only to a team she belongs to. When the
/// document is read again between her membership check and the id the
/// grant records, the grant must not record the id of a group she is not
/// in.
#[test]
fn a_team_grant_never_records_the_id_of_a_group_the_granter_is_not_in() {
    for old_reads in 0..4 {
        let queue = Queue::default();
        queue.push(OLD);
        let clock = Clock::new();
        let teams = block_on(DocumentTeams::load(queue.clone(), IdentityKind::Email))
            .unwrap()
            .with_clock(clock.reader());
        let flares = service(teams);
        let at = flare_core::Timestamp::from_secs(5);
        block_on(flares.share(&person("alice"), flare(1), at)).unwrap();
        // The grant's first `old_reads` teams calls read OLD; every later
        // call reads NEW.
        for _ in 0..old_reads {
            queue.push(OLD);
        }
        queue.push(NEW);
        queue.drop_front();
        clock.reread_on_every_call();
        let granted = block_on(flares.shares().grant_group(
            &person("alice"),
            &id(1),
            &design(),
            at,
        ));
        let opened = block_on(flares.shares().open(&person("mallory"), &id(1), None));
        assert!(
            granted.is_err() || opened.is_err(),
            "after {old_reads} reads of the old copy, alice's grant recorded {:?}, the id of a group she is not in, and opened to mallory",
            granted.ok().and_then(|grant| grant.team_id().cloned())
        );
    }
}

#[derive(Clone)]
struct Written(Arc<Mutex<&'static [u8]>>);

impl TeamsDocument for Written {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        Ok(flare_core::lock::recovered(&self.0).to_vec())
    }
}

/// A clock that, once armed, answers `base` for `fresh` more calls and
/// `base + DOCUMENT_MAX_AGE` from then on.
#[derive(Default)]
struct Steps {
    base: Option<Instant>,
    armed: bool,
    fresh: usize,
    calls: usize,
}

/// design is group g-new with alice and bob.
const RECYCLED: &[u8] = br#"{"teams": {"design": {"id": "g-new", "members": ["alice@example.com", "bob@example.com"]}}}"#;
/// design is group g-old with alice and carol.
const BEFORE: &[u8] = br#"{"teams": {"design": {"id": "g-old", "members": ["alice@example.com", "carol@example.com"]}}}"#;

/// Carol is a member only of the old group `g-old`. The grant records
/// `g-new`. A request that starts while the process holds the old copy and
/// that crosses the copy's age must not open the share to carol. `fresh`
/// picks which of the request's reads of the teams first sees the copy as
/// old.
fn carol_opens_with_reload_after(fresh: usize) -> Result<(), ShareError> {
    let sync = Written(Arc::new(Mutex::new(RECYCLED)));
    let steps = Arc::new(Mutex::new(Steps {
        base: Some(flare_core::clock::instant()),
        ..Steps::default()
    }));
    let clock = Arc::clone(&steps);
    let teams = block_on(DocumentTeams::load(sync.clone(), IdentityKind::Email))
        .unwrap()
        .with_clock(move || {
            let mut steps = flare_core::lock::recovered(&clock);
            let base = steps.base.unwrap();
            if steps.armed {
                steps.calls += 1;
                if steps.calls > steps.fresh {
                    return base + DOCUMENT_MAX_AGE;
                }
            }
            base
        });
    let flares = service(teams);
    let at = flare_core::Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1).with_groups(vec![design()]), at)).unwrap();
    // The process now holds the old copy: carol in g-old.
    *flare_core::lock::recovered(&sync.0) = BEFORE;
    {
        let mut steps = flare_core::lock::recovered(&steps);
        steps.base = Some(steps.base.unwrap() + DOCUMENT_MAX_AGE);
    }
    let name = TeamName::try_from("design").unwrap();
    assert!(block_on(flares.shares().teams().exists(&name)).unwrap());
    assert_eq!(
        block_on(flares.shares().open(&person("carol"), &id(1), None)).err(),
        Some(ShareError::NotFound),
        "carol is refused while the process holds the old copy"
    );
    // The sync job writes the new document; carol's next request crosses
    // the copy's age part way.
    *flare_core::lock::recovered(&sync.0) = RECYCLED;
    {
        let mut steps = flare_core::lock::recovered(&steps);
        steps.armed = true;
        steps.fresh = fresh;
        steps.calls = 0;
    }
    block_on(flares.shares().open(&person("carol"), &id(1), None)).map(|_| ())
}

#[test]
fn a_reload_inside_one_request_does_not_open_a_new_groups_share_to_an_old_member() {
    let opened: Vec<usize> = (0..8)
        .filter(|fresh| carol_opens_with_reload_after(*fresh).is_ok())
        .collect();
    assert!(
        opened.is_empty(),
        "carol, a member only of the old group, opened the share granted to the new group when the copy aged after read(s) {opened:?} of one request"
    );
}
