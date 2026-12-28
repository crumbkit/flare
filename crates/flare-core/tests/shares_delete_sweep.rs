//! A delete after its request: the owner reads a marked share as being
//! deleted, the sweep finishes each delete marked over 30 minutes ago and
//! goes on past one that fails, and the file sweep removes a file stored
//! after a delete listed the share's files.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryFileStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemoryShareDeletes, MemoryShareStore,
};
use flare_core::{
    DeleteStep, DeletesSwept, DocumentText, FileBytes, FileId, FileStore, MAX_SWEPT_FILES, Marked,
    MediaType, NewFile, Person, Principal, PrincipalId, Role, SWEEP_AGE, ShareContent,
    ShareDeletes, ShareDeletesError, ShareId, ShareTitle, Shares, Stopped, Timestamp,
    finish_delete, finish_stopped, sweep_files,
};

/// The time the shares are created at.
const CREATED: u64 = 1_800_000_000;

type Memory = Shares<MemoryShareStore, MemoryGrantStore>;

/// The service, its share store, the deletes over its stores and a file
/// store.
struct Site {
    shares: Memory,
    store: MemoryShareStore,
    deletes: MemoryShareDeletes,
    files: MemoryFileStore,
}

fn person(address: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(address).unwrap(),
        Person::try_from(address).unwrap(),
        None,
    )
}

fn alice() -> Principal {
    person("alice@example.com")
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(CREATED + seconds)
}

fn file(share: &ShareId, byte: u8) -> NewFile {
    NewFile::new(
        share.clone(),
        FileId::from_random([byte; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(vec![byte; 4]).unwrap(),
    )
}

/// A site in which alice owns shares 1, 2 and 3, each with a file, and
/// grants share 1 to bob as an admin and to carol as a reader.
fn site() -> Site {
    let store = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let deletes = MemoryShareDeletes::new(
        &store,
        &grants,
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    );
    let shares = Shares::new(store.clone(), grants);
    let files = MemoryFileStore::new();
    files.set_time(at(0));
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    for byte in [1, 2, 3] {
        let share = id(byte);
        block_on(shares.create(
            &alice(),
            share.clone(),
            title.clone(),
            content.clone(),
            at(0),
        ))
        .unwrap();
        block_on(files.put(file(&share, byte))).unwrap();
    }
    for (grantee, role) in [
        ("bob@example.com", Role::Admin),
        ("carol@example.com", Role::Reader),
    ] {
        let grantee = Person::try_from(grantee).unwrap();
        block_on(shares.grant(&alice(), &id(1), &grantee, role, at(1))).unwrap();
    }
    Site {
        shares,
        store,
        deletes,
        files,
    }
}

impl Site {
    fn mark(&self, share: u8, seconds: u64) -> Marked {
        block_on(
            self.shares
                .begin_delete(&self.deletes, &alice(), &id(share), at(seconds)),
        )
        .unwrap()
    }

    fn marked(&self, share: u8) -> Option<Marked> {
        block_on(self.deletes.marked(&id(share))).unwrap()
    }

    fn deleting(&self, who: &Principal, share: u8) -> bool {
        block_on(self.shares.deleting(&self.deletes, who, &id(share))).unwrap()
    }

    fn files_of(&self, share: u8) -> usize {
        let page = block_on(self.files.list(None, 100)).unwrap();
        page.files
            .iter()
            .filter(|listed| listed.share() == &id(share))
            .count()
    }
}

#[test]
fn the_owner_reads_a_marked_share_as_being_deleted_and_nobody_else_does() {
    let site = site();
    assert!(!site.deleting(&alice(), 1));
    site.mark(1, 10);
    assert!(site.deleting(&alice(), 1));
    for who in ["bob@example.com", "carol@example.com", "dan@example.com"] {
        assert!(!site.deleting(&person(who), 1), "{who}");
    }
    assert!(!site.deleting(&alice(), 2));
    assert!(!site.deleting(&alice(), 9));
}

#[test]
fn the_sweep_finishes_a_delete_marked_over_30_minutes_ago() {
    let site = site();
    site.mark(1, 10);
    let swept = block_on(finish_stopped(
        &site.deletes,
        &site.files,
        at(10 + SWEEP_AGE + 1),
    ))
    .unwrap();
    assert_eq!((swept.finished, swept.failed, swept.unreadable), (1, 0, 0));
    assert_eq!(site.marked(1), None);
    assert_eq!(site.files_of(1), 0);
    assert_eq!(site.files_of(2), 1);
}

#[test]
fn the_sweep_leaves_a_delete_marked_less_than_30_minutes_ago() {
    let site = site();
    let mark = site.mark(1, 10);
    let swept = block_on(finish_stopped(
        &site.deletes,
        &site.files,
        at(10 + SWEEP_AGE),
    ))
    .unwrap();
    assert_eq!(swept, DeletesSwept::default());
    assert_eq!(site.marked(1), Some(mark));
    assert_eq!(site.files_of(1), 1);
}

/// Deletes that stop answering at the versions step of one share.
#[derive(Debug)]
struct FailsFor(MemoryShareDeletes, ShareId);

impl ShareDeletes for FailsFor {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.0.mark(share, now).await
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        self.0.marked(share).await
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        let mut stopped = self.0.stopped(before).await?;
        stopped.unreadable = 1;
        Ok(stopped)
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        if mark.share() == &self.1 && step == DeleteStep::Versions {
            return Err(ShareDeletesError::Unavailable);
        }
        self.0.remove(mark, step).await
    }
}

#[test]
fn a_delete_that_fails_in_the_sweep_is_counted_and_the_others_finish() {
    let site = site();
    site.mark(1, 10);
    let kept = site.mark(2, 20);
    site.mark(3, 30);
    let failing = FailsFor(site.deletes.clone(), id(2));
    let swept = block_on(finish_stopped(
        &failing,
        &site.files,
        at(30 + SWEEP_AGE + 1),
    ))
    .unwrap();
    assert_eq!((swept.finished, swept.failed, swept.unreadable), (2, 1, 1));
    assert_eq!(site.marked(1), None);
    assert_eq!(site.marked(2), Some(kept));
    assert_eq!(site.marked(3), None);
    let read = block_on(site.shares.open(&alice(), &id(2), None));
    assert!(read.is_err());
}

#[test]
fn a_file_stored_after_the_delete_listed_the_files_goes_with_the_next_file_sweep() {
    let site = site();
    let mark = site.mark(1, 10);
    let deleted = block_on(finish_delete(&site.deletes, &site.files, &mark)).unwrap();
    assert_eq!(deleted.files, 1);
    // A publish that stored its file before the mark and sent it late.
    site.files.set_time(at(20));
    block_on(site.files.put(file(&id(1), 9))).unwrap();
    assert_eq!(site.files_of(1), 1);
    let early = block_on(sweep_files(
        &site.store,
        &site.files,
        at(20 + SWEEP_AGE - 1),
        MAX_SWEPT_FILES,
        &id(0),
    ))
    .unwrap();
    // The early sweep may take the other shares' files, which no version
    // lists, and keeps the late file, which is younger than 30 minutes.
    assert!(early.examined > 0);
    assert_eq!(site.files_of(1), 1);
    let swept = block_on(sweep_files(
        &site.store,
        &site.files,
        at(20 + SWEEP_AGE),
        MAX_SWEPT_FILES,
        &id(0),
    ))
    .unwrap();
    assert_eq!(swept.deleted, 1);
    assert_eq!(site.files_of(1), 0);
}

#[test]
fn a_grantees_list_leaves_out_a_share_from_its_mark_on() {
    let site = site();
    let carol = person("carol@example.com");
    let before = block_on(site.shares.shared_with_me(&carol, false)).unwrap();
    assert_eq!(before.items().len(), 1);
    site.mark(1, 10);
    let after = block_on(site.shares.shared_with_me(&carol, false)).unwrap();
    assert!(after.items().is_empty());
}

#[test]
fn the_usage_counts_leave_out_a_response_whose_flare_is_marked() {
    use flare_core::contract::usage_counts::weeks;
    use flare_core::memory::{MemoryTeamStore, MemoryUsage};
    use flare_core::{Budget, NewLink, ResponseStore, ShareVersion, UsageCounts};
    let store = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let comments = MemoryCommentStore::new();
    let responses = MemoryResponseStore::new();
    let deletes = MemoryShareDeletes::new(
        &store,
        &grants,
        &comments,
        &MemoryAccessRequests::new(),
        &responses,
        &MemorySeenStore::new(),
    );
    let usage = MemoryUsage::new(
        &store,
        &grants,
        &comments,
        &responses,
        &MemoryTeamStore::new(),
    );
    let shares = Shares::new(store, grants);
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    for share in [id(1), id(2)] {
        block_on(shares.create(&alice(), share, title.clone(), content.clone(), at(0))).unwrap();
    }
    block_on(responses.link(NewLink::new(id(2), id(1), ShareVersion::first(), at(1)))).unwrap();
    let budget = || {
        Budget::new(
            crumbkit_clock::now() + std::time::Duration::from_secs(60),
            1_000,
        )
    };
    let before = block_on(usage.count(&weeks(), &budget())).unwrap();
    block_on(shares.begin_delete(&deletes, &alice(), &id(1), at(10))).unwrap();
    let after = block_on(usage.count(&weeks(), &budget())).unwrap();
    assert_eq!((before.responses, after.responses), (1, 0));
    assert_eq!((before.documents, after.documents), (2, 1));
}
