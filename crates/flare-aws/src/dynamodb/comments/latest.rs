//! The newest-first read of a flare's comments and replies.

use super::items::comment_from;
use crate::dynamodb::Table;
use crate::dynamodb::items::ItemKind;
use crate::dynamodb::keys::{comment_partition, comment_sort_key};
use crate::dynamodb::settle::malformed;
use flare_core::{Comment, CommentStoreError, Position, ShareId};

/// The comments and replies of `flare`, deleted ones included, newest
/// first by the position of their creation, at most `limit` of them: one
/// descending query of the comment items under the flare's partition.
pub(super) async fn latest(
    table: &Table,
    flare: &ShareId,
    limit: usize,
) -> Result<Vec<Comment>, CommentStoreError> {
    let low = comment_sort_key(Position::new(0));
    let high = comment_sort_key(Position::new(u64::MAX));
    let read = table
        .query_between_descending(
            &comment_partition(flare),
            (&low, &high),
            limit,
            ItemKind::Comment,
        )
        .await
        .map_err(|_| CommentStoreError::Unavailable)?;
    read.iter()
        .map(|item| comment_from(item).map(|(comment, _)| comment))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            malformed(error);
            CommentStoreError::Unavailable
        })
}
