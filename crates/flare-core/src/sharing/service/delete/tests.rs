use super::delete_files;
use crate::contract::block_on;
use crate::memory::MemoryFileStore;
use crate::{
    FileBytes, FileCursor, FileId, FilePage, FileStore, FileStoreError, MAX_FILE_PAGE, MediaType,
    NewFile, ShareId, StoredFile,
};
use std::sync::atomic::{AtomicUsize, Ordering};

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

/// A file store over memory that counts its list calls, and lists only
/// from the start when `start_only` is set, as a store that keeps the
/// trait's default `cursor_at` does.
#[derive(Debug, Default)]
struct Counted {
    files: MemoryFileStore,
    start_only: bool,
    lists: AtomicUsize,
}

impl FileStore for Counted {
    async fn put(&self, file: NewFile) -> Result<(), FileStoreError> {
        self.files.put(file).await
    }

    async fn get(&self, share: &ShareId, id: &FileId) -> Result<StoredFile, FileStoreError> {
        self.files.get(share, id).await
    }

    async fn delete(&self, share: &ShareId, id: &FileId) -> Result<(), FileStoreError> {
        self.files.delete(share, id).await
    }

    async fn list(
        &self,
        after: Option<&FileCursor>,
        limit: usize,
    ) -> Result<FilePage, FileStoreError> {
        self.lists.fetch_add(1, Ordering::Relaxed);
        self.files.list(after, limit).await
    }

    fn cursor_at(&self, share: &ShareId) -> Option<FileCursor> {
        if self.start_only {
            None
        } else {
            self.files.cursor_at(share)
        }
    }
}

/// Stores `count` files under each of shares 1, 2 and 3.
fn filled(start_only: bool, count: u16) -> Counted {
    let store = Counted {
        start_only,
        ..Counted::default()
    };
    let media = MediaType::try_from("image/png").unwrap();
    let bytes = FileBytes::try_from(vec![1; 4]).unwrap();
    for share in [id(1), id(2), id(3)] {
        for number in 0..count {
            let mut file = [0; 16];
            file[..2].copy_from_slice(&number.to_be_bytes());
            let new = NewFile::new(
                share.clone(),
                FileId::from_random(file),
                media.clone(),
                bytes.clone(),
            );
            block_on(store.put(new)).unwrap();
        }
    }
    store
}

/// Every share that still has a file, once per file.
fn left(store: &Counted) -> Vec<ShareId> {
    let mut shares = Vec::new();
    let mut after = None;
    loop {
        let page = block_on(store.files.list(after.as_ref(), MAX_FILE_PAGE)).unwrap();
        shares.extend(page.files.iter().map(|file| file.share().clone()));
        match page.next {
            Some(next) => after = Some(next),
            None => return shares,
        }
    }
}

#[test]
fn deleting_files_over_two_pages_removes_only_the_shares_files_and_stops_at_the_next_share() {
    let count = u16::try_from(MAX_FILE_PAGE).unwrap() + 1;
    let store = filled(false, count);
    let deleted = block_on(delete_files(&store, &id(2))).unwrap();
    assert_eq!(deleted, u64::from(count));
    let shares = left(&store);
    assert_eq!(shares.len(), 2 * usize::from(count));
    assert!(shares.iter().all(|share| *share != id(2)));
    // The share's 1,001 files take two pages; the second page reaches
    // share 3, where the walk stops, though share 3 fills two more pages.
    assert_eq!(store.lists.load(Ordering::Relaxed), 2);
}

#[test]
fn deleting_files_from_a_store_that_lists_only_from_the_start_walks_every_page() {
    let store = filled(true, 400);
    let deleted = block_on(delete_files(&store, &id(2))).unwrap();
    assert_eq!(deleted, 400);
    let shares = left(&store);
    assert_eq!(shares.len(), 800);
    assert!(shares.iter().all(|share| *share != id(2)));
    assert_eq!(store.lists.load(Ordering::Relaxed), 2);
}
