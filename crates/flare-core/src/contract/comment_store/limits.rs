//! The clauses of the two limits on [`CommentStore::add`]: the most
//! comments of one flare, and the most of one author on one flare.

use super::{CommentFixture, comment_id, created, flare_id};
use crate::contract::{Clause, Violation, ensure, unexpected};
use crate::{Added, CommentStore, CommentStoreError, Timestamp};

/// A flare that holds `limit` comments refuses the next with too many and
/// writes nothing, a repeat of an earlier key still answers the first
/// comment, and another flare is not affected. The caller builds the store
/// with that limit.
///
/// # Errors
///
/// Returns [`Clause::TheFlareLimitHolds`] otherwise.
pub async fn the_flare_limit_holds<C: CommentStore>(
    store: &C,
    contract_fixture: &CommentFixture,
    limit: u8,
) -> Result<(), Violation> {
    for tag in 1..=limit {
        unexpected(store.add(contract_fixture.comment(tag, 1, None)?).await)?;
    }
    let over = store
        .add(contract_fixture.comment(limit.saturating_add(1), 1, None)?)
        .await;
    let repeat = unexpected(store.add(contract_fixture.comment(2, 1, None)?).await)?;
    let other = unexpected(
        store
            .add(contract_fixture.comment(limit.saturating_add(2), 2, None)?)
            .await,
    )?;
    let listed = unexpected(store.of_flare(&flare_id(1)).await)?;
    ensure(
        over == Err(CommentStoreError::TooMany)
            && matches!(repeat, Added::Repeated(_))
            && created(other).is_some()
            && listed.len() == usize::from(limit),
        Clause::TheFlareLimitHolds,
        || format!("over {over:?}, repeat {repeat:?}, listed {}", listed.len()),
    )
}

/// An author who wrote `limit` comments and replies on a flare is refused
/// the next with too many of theirs and nothing is written, a repeat of an
/// earlier key still answers the first comment, and a deleted comment
/// still counts. Another author, the flare's owner and another flare are
/// not affected. The caller builds the store with that person limit and a
/// flare limit above `3 * limit`.
///
/// # Errors
///
/// Returns [`Clause::ThePersonLimitHolds`] otherwise.
pub async fn the_person_limit_holds<C: CommentStore>(
    store: &C,
    contract_fixture: &CommentFixture,
    limit: u8,
) -> Result<(), Violation> {
    let clause = Clause::ThePersonLimitHolds;
    let mut tag: u8 = 0;
    let mut next = || {
        tag = tag.saturating_add(1);
        tag
    };
    let first = next();
    unexpected(store.add(contract_fixture.comment(first, 1, None)?).await)?;
    for _ in 1..limit {
        let reply = next();
        unexpected(
            store
                .add(contract_fixture.comment(reply, 1, Some(first))?)
                .await,
        )?;
    }
    let over = store.add(contract_fixture.comment(next(), 1, None)?).await;
    let repeat = unexpected(store.add(contract_fixture.comment(first, 1, None)?).await)?;
    let other = contract_fixture.by(&contract_fixture.jo, next(), 1, None, "jo-1")?;
    let other = unexpected(store.add(other).await)?;
    let mut owner_wrote = 0;
    for _ in 0..=limit {
        let tag = next();
        let own = contract_fixture
            .by(&contract_fixture.bo, tag, 1, None, &format!("bo-{tag}"))?
            .with_by_owner(true);
        if created(unexpected(store.add(own).await)?).is_some() {
            owner_wrote += 1;
        }
    }
    unexpected(
        store
            .delete(&comment_id(first), Timestamp::from_secs(500))
            .await,
    )?;
    let after_delete = store.add(contract_fixture.comment(next(), 1, None)?).await;
    let elsewhere = unexpected(store.add(contract_fixture.comment(next(), 2, None)?).await)?;
    let listed = unexpected(store.of_flare(&flare_id(1)).await)?;
    let expected = usize::from(limit) * 2 + 2;
    ensure(
        over == Err(CommentStoreError::TooManyYours)
            && matches!(repeat, Added::Repeated(_))
            && created(other).is_some()
            && owner_wrote == usize::from(limit) + 1
            && after_delete == Err(CommentStoreError::TooManyYours)
            && created(elsewhere).is_some()
            && listed.len() == expected,
        clause,
        || {
            format!(
                "over {over:?}, repeat {repeat:?}, owner wrote {owner_wrote}, after delete {after_delete:?}, listed {} of {expected}",
                listed.len()
            )
        },
    )
}
