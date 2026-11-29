//! The clause of [`CommentStore::latest`]: a flare's comments and replies,
//! newest first.

use super::{CommentFixture, created, flare_id};
use crate::contract::{Clause, Violation, ensure, unexpected};
use crate::{CommentStore, Timestamp};

/// A flare's newest list holds its comments and replies, deleted ones
/// included, newest first by creation, at most the limit, and none of
/// another flare. An edit does not move a comment in the list.
///
/// # Errors
///
/// Returns [`Clause::TheLatestCommentsListHoldsAFlaresCommentsNewestFirst`]
/// otherwise.
pub async fn the_latest_comments_list_holds_a_flares_comments_newest_first<C: CommentStore>(
    store: &C,
    contract_fixture: &CommentFixture,
) -> Result<(), Violation> {
    let clause = Clause::TheLatestCommentsListHoldsAFlaresCommentsNewestFirst;
    let first = unexpected(store.add(contract_fixture.comment(1, 1, None)?).await)?;
    let reply = unexpected(store.add(contract_fixture.comment(2, 1, Some(1))?).await)?;
    let third = unexpected(store.add(contract_fixture.comment(3, 1, None)?).await)?;
    unexpected(store.add(contract_fixture.comment(4, 9, None)?).await)?;
    let (Some(first), Some(reply), Some(third)) = (created(first), created(reply), created(third))
    else {
        return Err(Violation::new(
            clause,
            "a new comment was answered as a repeat",
        ));
    };
    unexpected(store.delete(&reply.id, Timestamp::from_secs(300)).await)?;
    let edited = super::body("edited")?;
    unexpected(
        store
            .edit(&first.id, edited, Timestamp::from_secs(301))
            .await,
    )?;
    let all = unexpected(store.latest(&flare_id(1), 10).await)?;
    let two = unexpected(store.latest(&flare_id(1), 2).await)?;
    let ids: Vec<_> = all.iter().map(|comment| comment.id.clone()).collect();
    let cut: Vec<_> = two.iter().map(|comment| comment.id.clone()).collect();
    let deleted = all
        .iter()
        .find(|comment| comment.id == reply.id)
        .is_some_and(crate::Comment::is_deleted);
    ensure(
        ids == [third.id.clone(), reply.id.clone(), first.id.clone()]
            && cut == [third.id.clone(), reply.id.clone()]
            && deleted,
        clause,
        || format!("all {all:?}, two {two:?}"),
    )
}
