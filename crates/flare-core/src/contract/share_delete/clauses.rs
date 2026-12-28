//! The clauses about marks, a finished delete, a stopped delete and the
//! stopped list.

use super::reads::{picture, readable, traces};
use super::{DeleteFixture, DeleteStores, new_share, seed};
use crate::contract::{Clause, Violation, ensure, unexpected};
use crate::sharing::delete_files;
use crate::{
    AccessRequests, CommentStore, DeleteStep, FileStore, GrantStore, Marked, ResponseStore,
    SeenStore, ShareDeletes, ShareDeletesError, ShareId, ShareStore, Timestamp, finish_delete,
};

/// A share that no delete marked carries no mark, and a mark of a share
/// that does not exist answers not found.
///
/// # Errors
///
/// Returns [`Clause::AShareCarriesNoMarkUntilADelete`] otherwise.
pub async fn a_share_carries_no_mark_until_a_delete<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    D: ShareDeletes,
{
    let clause = Clause::AShareCarriesNoMarkUntilADelete;
    let id = ShareId::from_random([0x51; 16]);
    unexpected(
        stores
            .shares
            .create(new_share(people, &id, &people.owner, 10))
            .await,
    )?;
    let mark = unexpected(stores.deletes.marked(&id).await)?;
    ensure(mark.is_none(), clause, || {
        format!("a new share has {mark:?}")
    })?;
    let missing = ShareId::from_random([0x52; 16]);
    let marked = stores
        .deletes
        .mark(&missing, Timestamp::from_secs(20))
        .await;
    ensure(marked == Err(ShareDeletesError::NotFound), clause, || {
        format!("a mark of a missing share gave {marked:?}")
    })?;
    let stopped = unexpected(stores.deletes.stopped(Timestamp::from_secs(u64::MAX)).await)?;
    ensure(
        stopped.marks.is_empty() && stopped.unreadable == 0,
        clause,
        || format!("stopped {stopped:?}"),
    )
}

/// From its mark on, a share and its versions answer not found and the
/// owner's list leaves it out, and a second mark answers the first.
///
/// # Errors
///
/// Returns [`Clause::AMarkedShareIsGoneFromEveryRead`] otherwise.
pub async fn a_marked_share_is_gone_from_every_read<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
    D: ShareDeletes,
{
    let clause = Clause::AMarkedShareIsGoneFromEveryRead;
    let seeded = seed(stores, people, 1).await?;
    let first = unexpected(
        stores
            .deletes
            .mark(&seeded.share, Timestamp::from_secs(70))
            .await,
    )?;
    let again = unexpected(
        stores
            .deletes
            .mark(&seeded.share, Timestamp::from_secs(80))
            .await,
    )?;
    let read = unexpected(stores.deletes.marked(&seeded.share).await)?;
    ensure(
        first.share() == &seeded.share
            && first.owner() == &people.owner
            && first.started() == Timestamp::from_secs(70)
            && again == first
            && read.as_ref() == Some(&first),
        clause,
        || format!("first {first:?}, again {again:?}, read {read:?}"),
    )?;
    let still = readable(stores.shares, people, &seeded.share).await?;
    ensure(!still, clause, || "the marked share still reads".to_owned())
}

/// A finished delete leaves no item that names the share in any store.
///
/// # Errors
///
/// Returns [`Clause::ADeletedShareLeavesNoItemThatNamesIt`] otherwise.
pub async fn a_deleted_share_leaves_no_item_that_names_it<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
    D: ShareDeletes,
{
    let clause = Clause::ADeletedShareLeavesNoItemThatNamesIt;
    let seeded = seed(stores, people, 1).await?;
    let before = traces(stores, people, &seeded).await?;
    let mark = unexpected(
        stores
            .deletes
            .mark(&seeded.share, Timestamp::from_secs(70))
            .await,
    )?;
    let deleted = unexpected(finish_delete(stores.deletes, stores.files, &mark).await)?;
    let after = traces(stores, people, &seeded).await?;
    ensure(
        after.is_empty() && deleted.files == 2 && deleted.items > 0 && before.len() > 10,
        clause,
        || format!("before {before:?}, deleted {deleted:?}, left {after:?}"),
    )
}

/// A delete leaves every read of another share as it was.
///
/// # Errors
///
/// Returns [`Clause::ADeleteLeavesEveryOtherShareUnchanged`] otherwise.
pub async fn a_delete_leaves_every_other_share_unchanged<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
    D: ShareDeletes,
{
    let clause = Clause::ADeleteLeavesEveryOtherShareUnchanged;
    let deleted = seed(stores, people, 1).await?;
    let kept = seed(stores, people, 2).await?;
    let before = picture(stores, people, &kept).await?;
    let mark = unexpected(
        stores
            .deletes
            .mark(&deleted.share, Timestamp::from_secs(70))
            .await,
    )?;
    unexpected(finish_delete(stores.deletes, stores.files, &mark).await)?;
    let after = picture(stores, people, &kept).await?;
    let left = traces(stores, people, &kept).await?;
    ensure(before == after && left.len() > 10, clause, || {
        format!("before {before}\nafter {after}\ntraces {left:?}")
    })
}

/// A delete that stops after any step leaves the share unreadable, and
/// running every step again leaves nothing that names it.
///
/// # Errors
///
/// Returns [`Clause::AStoppedDeleteIsFinishedByARerun`] otherwise.
pub async fn a_delete_stopped_after_each_step_leaves_the_share_unreadable_and_a_rerun_finishes_it<
    S,
    G,
    C,
    A,
    R,
    N,
    F,
    D,
>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
    D: ShareDeletes,
{
    let clause = Clause::AStoppedDeleteIsFinishedByARerun;
    // Stop after the mark, after each step before the files, and after the
    // files.
    let stops = DeleteStep::BEFORE_FILES.len() + 2;
    for (tag, stop) in (1..).zip(0..stops) {
        let seeded = seed(stores, people, tag).await?;
        let at = Timestamp::from_secs(70);
        let mark = unexpected(stores.deletes.mark(&seeded.share, at).await)?;
        for step in DeleteStep::BEFORE_FILES.iter().take(stop) {
            unexpected(stores.deletes.remove(&mark, *step).await)?;
        }
        if stop > DeleteStep::BEFORE_FILES.len() {
            unexpected(delete_files(stores.files, &seeded.share).await)?;
        }
        let still = readable(stores.shares, people, &seeded.share).await?;
        let kept = unexpected(stores.deletes.marked(&seeded.share).await)?;
        ensure(!still && kept.as_ref() == Some(&mark), clause, || {
            format!("after {stop} steps: readable {still}, mark {kept:?}")
        })?;
        unexpected(finish_delete(stores.deletes, stores.files, &mark).await)?;
        let left = traces(stores, people, &seeded).await?;
        ensure(left.is_empty(), clause, || {
            format!("a rerun after {stop} steps left {left:?}")
        })?;
    }
    Ok(())
}

/// A step run with a mark that the store does not hold removes nothing
/// and answers not found: a mark built for a share that no delete marked,
/// and a mark of a marked share with another start time.
///
/// # Errors
///
/// Returns [`Clause::AStepNeedsTheStoredMark`] otherwise.
pub async fn a_step_without_the_stored_mark_removes_nothing<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
    D: ShareDeletes,
{
    let clause = Clause::AStepNeedsTheStoredMark;
    let live = seed(stores, people, 1).await?;
    let marked = seed(stores, people, 2).await?;
    let held = unexpected(
        stores
            .deletes
            .mark(&marked.share, Timestamp::from_secs(70))
            .await,
    )?;
    let built = [
        Marked::new(
            live.share.clone(),
            people.owner.clone(),
            Timestamp::from_secs(70),
        ),
        Marked::new(
            marked.share.clone(),
            people.owner.clone(),
            Timestamp::from_secs(71),
        ),
    ];
    let before = (
        traces(stores, people, &live).await?,
        traces(stores, people, &marked).await?,
    );
    for mark in &built {
        let steps = DeleteStep::BEFORE_FILES
            .into_iter()
            .chain([DeleteStep::Share]);
        for step in steps {
            let answer = stores.deletes.remove(mark, step).await;
            ensure(answer == Err(ShareDeletesError::NotFound), clause, || {
                format!("{step:?} with {mark:?} answered {answer:?}")
            })?;
        }
    }
    let after = (
        traces(stores, people, &live).await?,
        traces(stores, people, &marked).await?,
    );
    let kept = unexpected(stores.deletes.marked(&marked.share).await)?;
    ensure(before == after && kept == Some(held), clause, || {
        format!("before {before:?}, after {after:?}, mark {kept:?}")
    })
}

/// The stopped list holds each mark put on before the given time, oldest
/// first, and no younger mark.
///
/// # Errors
///
/// Returns [`Clause::StoppedDeletesAreFoundByAge`] otherwise.
pub async fn stopped_deletes_are_found_by_age<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    D: ShareDeletes,
{
    let clause = Clause::StoppedDeletesAreFoundByAge;
    let mut marks = Vec::new();
    for (tag, started) in [(0x63_u8, 300), (0x61, 100), (0x62, 200)] {
        let id = ShareId::from_random([tag; 16]);
        unexpected(
            stores
                .shares
                .create(new_share(people, &id, &people.owner, 10))
                .await,
        )?;
        let at = Timestamp::from_secs(started);
        marks.push(unexpected(stores.deletes.mark(&id, at).await)?);
    }
    marks.sort_by_key(|mark| mark.started());
    let older = unexpected(stores.deletes.stopped(Timestamp::from_secs(250)).await)?;
    let none = unexpected(stores.deletes.stopped(Timestamp::from_secs(100)).await)?;
    ensure(
        older.marks.as_slice() == marks.get(..2).unwrap_or_default()
            && none.marks.is_empty()
            && older.unreadable == 0,
        clause,
        || format!("before 250 {older:?}, before 100 {none:?}"),
    )
}
