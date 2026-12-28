//! Runs the delete suite against deletes that each break one clause, and
//! asserts the clause that fails.
#![cfg(test)]

use flare_core::contract::share_delete::{self, DeleteFixture, DeleteStores};
use flare_core::contract::{Clause, People, block_on};
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryFileStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemoryShareDeletes, MemoryShareStore,
};
use flare_core::{
    DeleteStep, Listing, Marked, NewShare, NewVersion, PersonId, Reader, ResponseStore, Share,
    ShareDeletes, ShareDeletesError, ShareId, ShareStore, ShareStoreError, ShareVersion,
    SharedVersion, Stopped, Timestamp,
};

/// How a [`Flawed`] delete breaks its contract.
#[derive(Debug, Clone, Copy)]
enum Flaw {
    /// The step removes nothing.
    Skips(DeleteStep),
    /// `marked` answers no mark.
    ForgetsMarks,
    /// `stopped` answers every mark, whatever its age.
    StopsEveryMark,
    /// `remove` runs with any mark it is given, by putting one on first.
    IgnoresTheStoredMark,
    /// The responses step also removes the reader's activity entry of
    /// another share: the one for the link from that share's responder.
    AlsoUnindexes([u8; 16]),
}

/// The memory deletes with one flaw.
#[derive(Debug)]
struct Flawed {
    inner: MemoryShareDeletes,
    responses: MemoryResponseStore,
    flaw: Flaw,
}

impl ShareDeletes for Flawed {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.inner.mark(share, now).await
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        match self.flaw {
            Flaw::ForgetsMarks => Ok(None),
            _ => self.inner.marked(share).await,
        }
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        match self.flaw {
            Flaw::StopsEveryMark => self.inner.stopped(Timestamp::from_secs(u64::MAX)).await,
            _ => self.inner.stopped(before).await,
        }
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        match self.flaw {
            Flaw::Skips(skipped) if skipped == step => Ok(0),
            Flaw::IgnoresTheStoredMark => {
                let held = self.inner.mark(mark.share(), mark.started()).await?;
                self.inner.remove(&held, step).await
            }
            Flaw::AlsoUnindexes(responder) if step == DeleteStep::Responses => {
                let removed = self.inner.remove(mark, step).await?;
                let reader = Reader::Person(PersonId::try_from("reader@example.com").unwrap());
                self.responses
                    .unindex(&reader, &ShareId::from_random(responder))
                    .await
                    .map_err(|_| ShareDeletesError::Unavailable)?;
                Ok(removed)
            }
            _ => self.inner.remove(mark, step).await,
        }
    }
}

/// Runs the clause named `name` of the suite against deletes with `flaw`
/// and answers the clause that failed.
macro_rules! failed {
    ($flaw:expr, $name:ident) => {{
        let fixture = DeleteFixture::of(People::Emails).unwrap();
        let shares = MemoryShareStore::new();
        let grants = MemoryGrantStore::new();
        let comments = MemoryCommentStore::new();
        let requests = MemoryAccessRequests::new();
        let responses = MemoryResponseStore::new();
        let seen = MemorySeenStore::new();
        let files = MemoryFileStore::new();
        let inner =
            MemoryShareDeletes::new(&shares, &grants, &comments, &requests, &responses, &seen);
        let deletes = Flawed {
            inner,
            responses: responses.clone(),
            flaw: $flaw,
        };
        let stores = DeleteStores::new(
            &shares, &grants, &comments, &requests, &responses, &seen, &files, &deletes,
        );
        block_on(share_delete::$name(&stores, &fixture))
            .expect_err(&format!("{:?}", $flaw))
            .clause()
    }};
}

/// Each step that removes something from the memory stores. The memory
/// share store lists an owner's shares from the shares themselves, and it
/// keeps a share's versions inside the share, so the owner entry step has
/// nothing to remove and the share step also removes the versions.
#[test]
fn deletes_that_skip_any_step_fail_the_no_item_clause() {
    let steps = DeleteStep::BEFORE_FILES
        .into_iter()
        .filter(|step| ![DeleteStep::OwnerEntry, DeleteStep::Versions].contains(step))
        .chain([DeleteStep::Share]);
    for step in steps {
        let clause = failed!(
            Flaw::Skips(step),
            a_deleted_share_leaves_no_item_that_names_it
        );
        assert_eq!(
            clause,
            Clause::ADeletedShareLeavesNoItemThatNamesIt,
            "{step:?}"
        );
    }
}

/// The suite's second share, numbered 2, has a responder whose link to it
/// is listed to the reader; a delete of the first share that also removes
/// that entry changes what the second share reads.
#[test]
fn a_delete_that_also_removes_an_item_of_another_share_fails_the_other_share_clause() {
    let flaw = Flaw::AlsoUnindexes([2; 16]);
    let clause = failed!(flaw, a_delete_leaves_every_other_share_unchanged);
    assert_eq!(clause, Clause::ADeleteLeavesEveryOtherShareUnchanged);
}

#[test]
fn deletes_that_skip_a_step_fail_the_rerun_clause() {
    let clause = failed!(
        Flaw::Skips(DeleteStep::Comments),
        a_delete_stopped_after_each_step_leaves_the_share_unreadable_and_a_rerun_finishes_it
    );
    assert_eq!(clause, Clause::AStoppedDeleteIsFinishedByARerun);
}

#[test]
fn deletes_that_forget_their_marks_fail_the_mark_clause() {
    let clause = failed!(Flaw::ForgetsMarks, a_marked_share_is_gone_from_every_read);
    assert_eq!(clause, Clause::AMarkedShareIsGoneFromEveryRead);
}

#[test]
fn deletes_that_list_young_marks_as_stopped_fail_the_age_clause() {
    let clause = failed!(Flaw::StopsEveryMark, stopped_deletes_are_found_by_age);
    assert_eq!(clause, Clause::StoppedDeletesAreFoundByAge);
}

/// A share store that writes each new share to two memory share stores
/// and does everything else on the first, so a store linked to the second
/// sees the suite's shares and none of its marks or deletes.
#[derive(Debug)]
struct Mirrored {
    shares: MemoryShareStore,
    mirror: MemoryShareStore,
}

impl ShareStore for Mirrored {
    async fn create(&self, new: NewShare) -> Result<Share, ShareStoreError> {
        self.mirror.create(new.clone()).await?;
        self.shares.create(new).await
    }

    async fn get(&self, id: &ShareId) -> Result<Share, ShareStoreError> {
        self.shares.get(id).await
    }

    async fn publish(
        &self,
        id: &ShareId,
        version: NewVersion,
    ) -> Result<ShareVersion, ShareStoreError> {
        self.shares.publish(id, version).await
    }

    async fn version(
        &self,
        id: &ShareId,
        number: ShareVersion,
    ) -> Result<SharedVersion, ShareStoreError> {
        self.shares.version(id, number).await
    }

    async fn owned_by(&self, owner: &PersonId) -> Result<Listing<Share>, ShareStoreError> {
        self.shares.owned_by(owner).await
    }
}

/// Runs a write clause on stores that are linked to a mirror of the share
/// store, so the deletes' marks and removals reach none of them, and
/// answers the clause that failed.
macro_rules! unlinked {
    ($clause:ident) => {{
        let fixture = DeleteFixture::of(People::Emails).unwrap();
        let shares = Mirrored {
            shares: MemoryShareStore::new(),
            mirror: MemoryShareStore::new(),
        };
        let grants = MemoryGrantStore::new();
        let comments = MemoryCommentStore::new();
        let requests = MemoryAccessRequests::new();
        let responses = MemoryResponseStore::new();
        let seen = MemorySeenStore::new();
        let files = MemoryFileStore::new();
        // A store keeps its first link, so the stores read the mirror.
        let _mirrored = MemoryShareDeletes::new(
            &shares.mirror,
            &grants,
            &comments,
            &requests,
            &responses,
            &seen,
        );
        let deletes = MemoryShareDeletes::new(
            &shares.shares,
            &grants,
            &comments,
            &requests,
            &responses,
            &seen,
        );
        let stores = DeleteStores::new(
            &shares, &grants, &comments, &requests, &responses, &seen, &files, &deletes,
        );
        block_on(share_delete::$clause(&stores, &fixture))
            .unwrap_err()
            .clause()
    }};
}

#[test]
fn stores_that_never_see_the_mark_fail_the_write_clause() {
    let clause = unlinked!(a_write_after_the_mark_is_refused);
    assert_eq!(clause, Clause::AWriteAfterTheMarkIsRefused);
}

#[test]
fn stores_that_never_see_the_delete_fail_the_finished_write_clause() {
    let clause = unlinked!(a_write_after_the_delete_is_refused);
    assert_eq!(clause, Clause::AWriteAfterTheDeleteIsRefused);
}

#[test]
fn deletes_that_ignore_the_stored_mark_fail_the_mark_check_clause() {
    let clause = failed!(
        Flaw::IgnoresTheStoredMark,
        a_step_without_the_stored_mark_removes_nothing
    );
    assert_eq!(clause, Clause::AStepNeedsTheStoredMark);
}
