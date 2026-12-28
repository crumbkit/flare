//! Store and directory wrappers that fail every call while a test holds
//! their switch on, and pass every call through otherwise.

use flare_core::memory::MemoryFileStore;
use flare_core::memory::{
    MemoryRecipientStore, MemoryResponseStore, MemorySeenStore, MemoryShareDeletes,
    MemoryShareStore, MemoryTokenStore,
};
use flare_core::{
    ByIdentity, CreatorList, Creators, CreatorsError, Digest, IdentityKind, IndexEntry, Listing,
    LoginCode, NewEntry, NewLink, NewShare, NewToken, NewVersion, PastRecipient, Person, PersonId,
    Position, Principal, Reader, RecipientError, RecipientStore, RecipientStoreError, Recipients,
    ResponseLink, ResponseStore, ResponseStoreError, SeenMark, SeenStore, SeenStoreError, Share,
    ShareId, ShareStore, ShareStoreError, ShareVersion, SharedVersion, SpentCode, StoredToken,
    Timestamp, TokenId, TokenStore, TokenStoreError, UsedCode,
};
use flare_core::{
    DeleteStep, FileCursor, FileId, FilePage, FileStore, FileStoreError, Marked, NewFile,
    ShareDeletes, ShareDeletesError, Stopped, StoredFile,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::Notify;

/// The switches of the four wrappers.
#[derive(Debug, Clone, Default)]
pub struct Faults {
    /// Fails the share store.
    pub shares: Arc<AtomicBool>,
    /// Fails the token store.
    pub tokens: Arc<AtomicBool>,
    /// Fails the response store.
    pub responses: Arc<AtomicBool>,
    /// Fails only the response store's index writes.
    pub index: Arc<AtomicBool>,
    /// Fails the recipients directory.
    pub recipients: Arc<AtomicBool>,
    /// Fails the creators rule.
    pub creators: Arc<AtomicBool>,
    /// Fails the seen store.
    pub seen: Arc<AtomicBool>,
    /// Fails the store of past recipients.
    pub past_recipients: Arc<AtomicBool>,
    /// Fails the access request store.
    pub access: Arc<AtomicBool>,
    /// Holds each step of a delete until the switch is off again.
    pub deletes: Arc<AtomicBool>,
    /// Counts the calls the share and response stores answer or refuse.
    pub calls: Arc<AtomicUsize>,
}

fn on(switch: &AtomicBool) -> bool {
    switch.load(Ordering::SeqCst)
}

/// A share store that fails while its switch is on.
#[derive(Debug, Default, Clone)]
pub struct FaultyShares {
    /// The store that answers while the switch is off, which a test may
    /// also reach through a clone.
    pub inner: Arc<MemoryShareStore>,
    /// The switch.
    pub fail: Arc<AtomicBool>,
    /// Counts each call.
    pub calls: Arc<AtomicUsize>,
}

impl FaultyShares {
    fn check(&self) -> Result<(), ShareStoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if on(&self.fail) {
            Err(ShareStoreError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl ShareStore for FaultyShares {
    async fn create(&self, new: NewShare) -> Result<Share, ShareStoreError> {
        self.check()?;
        self.inner.create(new).await
    }
    async fn get(&self, id: &ShareId) -> Result<Share, ShareStoreError> {
        self.check()?;
        self.inner.get(id).await
    }
    async fn publish(
        &self,
        id: &ShareId,
        version: NewVersion,
    ) -> Result<ShareVersion, ShareStoreError> {
        self.check()?;
        self.inner.publish(id, version).await
    }
    async fn version(
        &self,
        id: &ShareId,
        number: ShareVersion,
    ) -> Result<SharedVersion, ShareStoreError> {
        self.check()?;
        self.inner.version(id, number).await
    }
    async fn owned_by(&self, owner: &PersonId) -> Result<Listing<Share>, ShareStoreError> {
        self.check()?;
        self.inner.owned_by(owner).await
    }
}

/// What a [`FaultyTokens`] does with a call in place of answering it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stuck {
    /// Answers it.
    #[default]
    No,
    /// Never answers it, so the request meets its deadline.
    Waits,
    /// Panics, so the server catches the handler's panic.
    Panics,
}

/// A token store that fails while its switch is on.
#[derive(Debug, Default)]
pub struct FaultyTokens {
    /// The store that answers while the switch is off.
    pub inner: Arc<MemoryTokenStore>,
    /// The switch.
    pub fail: Arc<AtomicBool>,
    /// What each call does in place of an answer.
    pub stuck: Stuck,
    /// Holds a token create until the test lets it go.
    pub hold: Arc<Hold>,
    /// Holds a login code's issue until the test lets it go.
    pub issue_hold: Arc<Hold>,
}

/// A hold on one kind of store call: while it is on, each such call says
/// it has arrived and waits until the test lets it go.
#[derive(Debug, Default)]
pub struct Hold {
    on: AtomicBool,
    arrived: Notify,
    released: Notify,
}

impl Hold {
    /// Holds every later call.
    pub fn arm(&self) {
        self.on.store(true, Ordering::SeqCst);
    }

    /// Waits until a held call has arrived.
    pub async fn arrived(&self) {
        self.arrived.notified().await;
    }

    /// Lets the held call go on and holds no later one.
    pub fn release(&self) {
        self.on.store(false, Ordering::SeqCst);
        self.released.notify_one();
    }

    async fn pass(&self) {
        if self.on.load(Ordering::SeqCst) {
            let released = self.released.notified();
            self.arrived.notify_one();
            released.await;
        }
    }
}

impl FaultyTokens {
    async fn check(&self) -> Result<(), TokenStoreError> {
        match self.stuck {
            Stuck::No => {}
            Stuck::Waits => std::future::pending().await,
            Stuck::Panics => panic!("a panicking token store"),
        }
        if on(&self.fail) {
            Err(TokenStoreError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl TokenStore for FaultyTokens {
    async fn issue_code(
        &self,
        code: LoginCode,
        session: Option<Digest>,
    ) -> Result<(), TokenStoreError> {
        self.check().await?;
        self.issue_hold.pass().await;
        self.inner.issue_code(code, session).await
    }
    async fn use_code(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> Result<(UsedCode, SpentCode), TokenStoreError> {
        self.check().await?;
        self.inner.use_code(digest, now).await
    }
    async fn create(
        &self,
        token: NewToken,
        spent: &SpentCode,
    ) -> Result<Option<TokenId>, TokenStoreError> {
        self.check().await?;
        self.hold.pass().await;
        self.inner.create(token, spent).await
    }
    async fn get(&self, id: &TokenId) -> Result<StoredToken, TokenStoreError> {
        self.check().await?;
        self.inner.get(id).await
    }
    async fn revoke(
        &self,
        id: &TokenId,
        owner: &Person,
        at: Timestamp,
    ) -> Result<(), TokenStoreError> {
        self.check().await?;
        self.inner.revoke(id, owner, at).await
    }
    async fn active_of(&self, owner: &Person) -> Result<Vec<TokenId>, TokenStoreError> {
        self.check().await?;
        self.inner.active_of(owner).await
    }
    async fn codes_of(&self, owner: &Person) -> Result<Vec<Digest>, TokenStoreError> {
        self.check().await?;
        self.inner.codes_of(owner).await
    }
    async fn remove_code(&self, digest: &Digest) -> Result<(), TokenStoreError> {
        self.check().await?;
        self.inner.remove_code(digest).await
    }
}

/// A response store that fails while its switch is on, and fails its
/// index writes alone while `fail_index` is on.
#[derive(Debug, Default)]
pub struct FaultyResponses {
    /// The store that answers while the switch is off.
    pub inner: MemoryResponseStore,
    /// The switch.
    pub fail: Arc<AtomicBool>,
    /// The switch of the index writes.
    pub fail_index: Arc<AtomicBool>,
    /// Counts each call.
    pub calls: Arc<AtomicUsize>,
}

impl FaultyResponses {
    fn check(&self) -> Result<(), ResponseStoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if on(&self.fail) {
            Err(ResponseStoreError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl ResponseStore for FaultyResponses {
    async fn link(&self, link: NewLink) -> Result<ResponseLink, ResponseStoreError> {
        self.check()?;
        self.inner.link(link).await
    }
    async fn head(&self) -> Result<Position, ResponseStoreError> {
        self.check()?;
        self.inner.head().await
    }
    async fn to_flare_newest(
        &self,
        flare: &ShareId,
        before: Position,
        limit: usize,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.check()?;
        self.inner.to_flare_newest(flare, before, limit).await
    }
    async fn of_response(
        &self,
        response: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.check()?;
        self.inner.of_response(response).await
    }
    async fn pairs(
        &self,
        responses: &[ShareId],
        flare: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.check()?;
        self.inner.pairs(responses, flare).await
    }
    async fn index(&self, entries: Vec<NewEntry>) -> Result<(), ResponseStoreError> {
        self.check()?;
        if on(&self.fail_index) {
            return Err(ResponseStoreError::Unavailable);
        }
        self.inner.index(entries).await
    }
    async fn unindex(&self, reader: &Reader, response: &ShareId) -> Result<(), ResponseStoreError> {
        self.check()?;
        if on(&self.fail_index) {
            return Err(ResponseStoreError::Unavailable);
        }
        self.inner.unindex(reader, response).await
    }
    async fn visible(
        &self,
        reader: &Reader,
        flare: &ShareId,
        after: Position,
        upto: Position,
        limit: usize,
    ) -> Result<Vec<IndexEntry>, ResponseStoreError> {
        self.check()?;
        self.inner.visible(reader, flare, after, upto, limit).await
    }
    async fn latest_visible(
        &self,
        reader: &Reader,
        flare: &ShareId,
        limit: usize,
    ) -> Result<Vec<IndexEntry>, ResponseStoreError> {
        self.check()?;
        self.inner.latest_visible(reader, flare, limit).await
    }
}

/// The address-only recipients, failing while its switch is on.
#[derive(Debug, Default)]
pub struct FaultyRecipients {
    /// The switch.
    pub fail: Arc<AtomicBool>,
}

impl Recipients for FaultyRecipients {
    async fn resolve(&self, identifier: &str) -> Result<Person, RecipientError> {
        if on(&self.fail) {
            return Err(RecipientError::Unavailable);
        }
        ByIdentity(IdentityKind::Email).resolve(identifier).await
    }
}

/// A creators list, failing while its switch is on.
#[derive(Debug)]
pub struct FaultyCreators {
    /// The switch.
    pub fail: Arc<AtomicBool>,
    /// The list it asks while the switch is off.
    pub inner: CreatorList,
}

impl Creators for FaultyCreators {
    async fn may_create(&self, who: &Principal) -> Result<bool, CreatorsError> {
        if on(&self.fail) {
            return Err(CreatorsError::Unavailable);
        }
        self.inner.may_create(who).await
    }
}

/// A seen store that fails while its switch is on.
#[derive(Debug, Default, Clone)]
pub struct FaultySeen {
    /// The store that answers while the switch is off.
    pub inner: Arc<MemorySeenStore>,
    /// The switch.
    pub fail: Arc<AtomicBool>,
}

impl FaultySeen {
    fn check(&self) -> Result<(), SeenStoreError> {
        if on(&self.fail) {
            Err(SeenStoreError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl SeenStore for FaultySeen {
    async fn mark(
        &self,
        reader: &PersonId,
        flare: &ShareId,
        mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        self.check()?;
        self.inner.mark(reader, flare, mark).await
    }

    async fn get_many(
        &self,
        reader: &PersonId,
        flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        self.check()?;
        self.inner.get_many(reader, flares).await
    }
}

/// A store of past recipients that fails while its switch is on.
#[derive(Debug, Default, Clone)]
pub struct FaultyPastRecipients {
    /// The store that answers while the switch is off.
    pub inner: Arc<MemoryRecipientStore>,
    /// The switch.
    pub fail: Arc<AtomicBool>,
}

impl FaultyPastRecipients {
    fn check(&self) -> Result<(), RecipientStoreError> {
        if on(&self.fail) {
            Err(RecipientStoreError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl RecipientStore for FaultyPastRecipients {
    async fn record(
        &self,
        granter: &PersonId,
        recipient: &Person,
        at: Timestamp,
    ) -> Result<(), RecipientStoreError> {
        self.check()?;
        self.inner.record(granter, recipient, at).await
    }

    async fn list(&self, granter: &PersonId) -> Result<Vec<PastRecipient>, RecipientStoreError> {
        self.check()?;
        self.inner.list(granter).await
    }

    async fn forget(
        &self,
        granter: &PersonId,
        recipient: &Person,
    ) -> Result<bool, RecipientStoreError> {
        self.check()?;
        self.inner.forget(granter, recipient).await
    }
}

/// An access request store that fails while its switch is on.
#[derive(Debug, Default, Clone)]
pub struct FaultyAccess {
    /// The store that answers while the switch is off.
    pub inner: Arc<flare_core::memory::MemoryAccessRequests>,
    /// The switch.
    pub fail: Arc<AtomicBool>,
}

impl FaultyAccess {
    fn check(&self) -> Result<(), flare_core::AccessRequestsError> {
        if on(&self.fail) {
            Err(flare_core::AccessRequestsError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl flare_core::AccessRequests for FaultyAccess {
    async fn ask(
        &self,
        request: flare_core::AccessRequest,
    ) -> Result<flare_core::Asked, flare_core::AccessRequestsError> {
        self.check()?;
        self.inner.ask(request).await
    }

    async fn get(
        &self,
        flare: &ShareId,
        requester: &PersonId,
        now: flare_core::Timestamp,
    ) -> Result<Option<flare_core::AccessRequest>, flare_core::AccessRequestsError> {
        self.check()?;
        self.inner.get(flare, requester, now).await
    }

    async fn on_flare(
        &self,
        flare: &ShareId,
        owner: &PersonId,
        now: flare_core::Timestamp,
    ) -> Result<flare_core::RequestList, flare_core::AccessRequestsError> {
        self.check()?;
        self.inner.on_flare(flare, owner, now).await
    }

    async fn of_owner(
        &self,
        owner: &PersonId,
        now: flare_core::Timestamp,
    ) -> Result<flare_core::RequestList, flare_core::AccessRequestsError> {
        self.check()?;
        self.inner.of_owner(owner, now).await
    }
}

/// Deletes over the memory stores whose steps wait while their switch is
/// on, as the steps of a large share's delete take long.
#[derive(Debug, Clone)]
pub struct PausedDeletes {
    /// The deletes that answer.
    pub inner: MemoryShareDeletes,
    /// The switch.
    pub paused: Arc<AtomicBool>,
    /// While on, every step of a delete fails as a store that does not
    /// answer.
    pub failing: Arc<AtomicBool>,
    /// How many times a delete began, by its first step.
    pub begun: Arc<AtomicUsize>,
}

impl ShareDeletes for PausedDeletes {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.inner.mark(share, now).await
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        self.inner.marked(share).await
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        self.inner.stopped(before).await
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        if Some(&step) == DeleteStep::BEFORE_FILES.first() {
            self.begun.fetch_add(1, Ordering::SeqCst);
        }
        while on(&self.paused) {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        if on(&self.failing) {
            return Err(ShareDeletesError::Unavailable);
        }
        self.inner.remove(mark, step).await
    }
}

/// The memory file store that the API and a test both hold.
#[derive(Debug, Clone, Default)]
pub struct SharedFiles(pub Arc<MemoryFileStore>);

impl FileStore for SharedFiles {
    async fn put(&self, file: NewFile) -> Result<(), FileStoreError> {
        self.0.put(file).await
    }

    async fn get(&self, share: &ShareId, id: &FileId) -> Result<StoredFile, FileStoreError> {
        self.0.get(share, id).await
    }

    async fn delete(&self, share: &ShareId, id: &FileId) -> Result<(), FileStoreError> {
        self.0.delete(share, id).await
    }

    async fn list(
        &self,
        after: Option<&FileCursor>,
        limit: usize,
    ) -> Result<FilePage, FileStoreError> {
        self.0.list(after, limit).await
    }

    fn cursor_at(&self, share: &ShareId) -> Option<FileCursor> {
        self.0.cursor_at(share)
    }
}
