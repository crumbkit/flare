//! Deleting a share: [`Shares::begin_delete`] checks that the caller owns
//! the share and marks it, and [`finish_delete`] removes everything stored
//! under it.

use super::Shares;
use crate::auth::Principal;
use crate::share::ShareId;
use crate::sharing::error::ShareError;
use crate::store::{
    DeleteStep, FileStore, FileStoreError, GrantStore, MAX_FILE_PAGE, Marked, ShareDeletes,
    ShareDeletesError, ShareStore, ShareStoreError,
};
use crate::teams::Teams;
use crate::time::Timestamp;

/// What a finished delete removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Deleted {
    /// The stored items it removed from the share stores.
    pub items: u64,
    /// The files it removed from the file store.
    pub files: u64,
}

impl From<ShareDeletesError> for ShareError {
    /// A missing share is the caller's `NotFound`; every other failure is
    /// `Unavailable`.
    fn from(error: ShareDeletesError) -> Self {
        match error {
            ShareDeletesError::NotFound => Self::NotFound,
            ShareDeletesError::Unavailable => Self::Unavailable,
        }
    }
}

impl<S: ShareStore, G: GrantStore, T: Teams> Shares<S, G, T> {
    /// Checks that the caller owns the share and marks it as being deleted
    /// at `now`. A share that an earlier delete marked answers its mark
    /// when the caller is the owner the mark names, so the owner finishes
    /// a delete that stopped. The caller then runs [`finish_delete`].
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NotFound`] for a missing share and for every
    /// caller who is not the owner, an admin or a reader of the share
    /// included, [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub async fn begin_delete<D: ShareDeletes>(
        &self,
        deletes: &D,
        who: &Principal,
        id: &ShareId,
        now: Timestamp,
    ) -> Result<Marked, ShareError> {
        let actor = self.actor(who)?;
        let owner = match self.shares.get(id).await {
            Ok(share) => share.owner().clone(),
            Err(ShareStoreError::NotFound) => match deletes.marked(id).await? {
                Some(mark) => mark.owner().clone(),
                None => return Err(ShareError::NotFound),
            },
            Err(_) => return Err(ShareError::Unavailable),
        };
        if owner != actor.id {
            return Err(ShareError::NotFound);
        }
        Ok(deletes.mark(id, now).await?)
    }
}

/// Runs every step of the delete that `mark` began, in order: the items
/// under the share, then its files, then the share itself. A run that
/// stops leaves the mark, and a later run with the same mark finishes the
/// delete.
///
/// # Errors
///
/// Returns [`ShareError::NotFound`] when the store holds no such mark,
/// which is the answer once another run finished the delete, and
/// [`ShareError::Unavailable`] when a store does not answer; the steps
/// before it are done and the share stays marked.
pub async fn finish_delete<D: ShareDeletes, F: FileStore>(
    deletes: &D,
    files: &F,
    mark: &Marked,
) -> Result<Deleted, ShareError> {
    let mut deleted = Deleted::default();
    for step in DeleteStep::BEFORE_FILES {
        let removed = deletes.remove(mark, step).await?;
        deleted.items = deleted.items.saturating_add(removed);
    }
    deleted.files = delete_files(files, mark.share())
        .await
        .map_err(|_| ShareError::Unavailable)?;
    let removed = deletes.remove(mark, DeleteStep::Share).await?;
    deleted.items = deleted.items.saturating_add(removed);
    Ok(deleted)
}

/// Deletes every file stored under `share` and answers how many it
/// deleted. Only [`finish_delete`] calls it, after the steps that check the
/// share's mark. It lists from [`FileStore::cursor_at`] and stops at the first
/// file of another share, or lists every file of a store that has no such
/// cursor.
///
/// # Errors
///
/// Returns [`FileStoreError::Unavailable`] when the store does not
/// answer; the files deleted before it stay deleted.
pub(crate) async fn delete_files<F: FileStore>(
    files: &F,
    share: &ShareId,
) -> Result<u64, FileStoreError> {
    let start = files.cursor_at(share);
    let ordered = start.is_some();
    let mut after = start;
    let mut deleted: u64 = 0;
    loop {
        let page = files.list(after.as_ref(), MAX_FILE_PAGE).await?;
        for file in &page.files {
            if file.share() == share {
                files.delete(share, file.id()).await?;
                deleted = deleted.saturating_add(1);
            } else if ordered {
                return Ok(deleted);
            }
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(deleted),
        }
    }
}

#[cfg(test)]
mod tests;
