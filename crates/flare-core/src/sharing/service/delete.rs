//! Deleting a share: [`Shares::begin_delete`] checks that the caller owns
//! the share and marks it, [`finish_delete`] removes everything stored
//! under it, and [`finish_stopped`] finishes the deletes that stopped.

use super::Shares;
use crate::auth::Principal;
use crate::file::SWEEP_AGE;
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

    /// Whether a delete marked the share and the caller is the owner that
    /// the mark names. A caller that read the share as not found asks
    /// this, so the owner learns that a delete of it stopped, and every
    /// other caller still reads not found.
    ///
    /// # Errors
    ///
    /// Returns [`ShareError::NoPerson`] and [`ShareError::Unavailable`].
    pub async fn deleting<D: ShareDeletes>(
        &self,
        deletes: &D,
        who: &Principal,
        id: &ShareId,
    ) -> Result<bool, ShareError> {
        let actor = self.actor(who)?;
        let mark = deletes.marked(id).await?;
        Ok(mark.is_some_and(|mark| mark.owner() == &actor.id))
    }
}

/// What [`finish_stopped`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeletesSwept {
    /// The stopped deletes it finished.
    pub finished: u64,
    /// The stopped deletes it could not finish because a store did not
    /// answer or held an item it could not read. Each keeps its mark, so
    /// its share stays unreadable and the next run tries it again.
    pub failed: u64,
    /// The stored marks that could not be read, which it skipped.
    pub unreadable: u64,
}

/// Finishes each delete marked at least [`SWEEP_AGE`] before `now`, at
/// most [`MAX_STOPPED`](crate::MAX_STOPPED) in one call, oldest first. A
/// younger mark belongs to a delete that may still run, and is left. A
/// delete that fails is counted and the rest go on.
///
/// # Errors
///
/// Returns [`ShareDeletesError::Unavailable`] when the marks cannot be
/// read.
pub async fn finish_stopped<D: ShareDeletes, F: FileStore>(
    deletes: &D,
    files: &F,
    now: Timestamp,
) -> Result<DeletesSwept, ShareDeletesError> {
    let before = Timestamp::from_secs(now.as_secs().saturating_sub(SWEEP_AGE));
    let stopped = deletes.stopped(before).await?;
    let mut swept = DeletesSwept {
        unreadable: stopped.unreadable,
        ..DeletesSwept::default()
    };
    for mark in &stopped.marks {
        match finish_delete(deletes, files, mark).await {
            Ok(_) => swept.finished = swept.finished.saturating_add(1),
            // Another run finished it first.
            Err(ShareError::NotFound) => {}
            Err(_) => swept.failed = swept.failed.saturating_add(1),
        }
    }
    Ok(swept)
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
