//! Stores that create each share a write names before they pass the write
//! on, so a suite written for stores that see no shares runs against
//! DynamoDB stores, which refuse a write under a share that does not
//! exist.
//!
//! Each share is created by an owner of its own, with one version, so no
//! owner reaches the share limit. A share that exists already is left as
//! it is.

use flare_aws::Stores;
use flare_core::{
    AccessRequest, AccessRequests, AccessRequestsError, Added, Asked, Comment, CommentBody,
    CommentEvent, CommentId, CommentStore, CommentStoreError, DocumentText, Email, Grant,
    GrantRevoke, GrantStore, GrantStoreError, GrantWrite, IndexEntry, ListKey, Listing, NewComment,
    NewEntry, NewLink, PersonId, Position, Principal, Reader, RequestList, ResponseLink,
    ResponseStore, ResponseStoreError, SeenMark, SeenStore, SeenStoreError, ShareContent,
    ShareError, ShareId, ShareTitle, Shares, Timestamp,
};

/// A store that creates, in `stores`, every share that a write names.
#[derive(Debug)]
pub struct Created<'a, T> {
    stores: &'a Stores,
    inner: &'a T,
}

impl<'a, T> Created<'a, T> {
    /// `inner`, with its shares created in `stores` before each write.
    pub fn new(stores: &'a Stores, inner: &'a T) -> Self {
        Self { stores, inner }
    }

    /// Creates each share of `ids` that `stores` does not hold.
    pub async fn create(&self, ids: &[&ShareId]) {
        create(self.stores, ids).await;
    }
}

/// Creates each share of `ids` that `stores` does not hold, each with an
/// owner of its own.
///
/// # Panics
///
/// Panics when the service refuses a create for any other reason.
pub async fn create(stores: &Stores, ids: &[&ShareId]) {
    let shares = Shares::new(stores.shares.clone(), stores.grants.clone());
    for id in ids {
        let email = Email::try_from(format!("owner-{}@example.com", id.as_str()).as_str()).unwrap();
        let owner = Principal::with_email(email.principal_id(), email);
        let created = shares
            .create(
                &owner,
                (*id).clone(),
                ShareTitle::try_from("Created").unwrap(),
                ShareContent::Document(DocumentText::try_from("# Created\n").unwrap()),
                Timestamp::from_secs(1),
            )
            .await;
        match created {
            Ok(_) | Err(ShareError::IdTaken) => {}
            Err(error) => panic!("creating {} failed: {error:?}", id.as_str()),
        }
    }
}

impl<T: GrantStore> GrantStore for Created<'_, T> {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        self.create(&[write.share()]).await;
        self.inner.grant(write).await
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        self.inner.revoke(revoke).await
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &Reader,
    ) -> Result<Option<Grant>, GrantStoreError> {
        self.inner.get(share, grantee).await
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        self.inner.of_share(share).await
    }

    async fn granted_page(
        &self,
        grantee: &Reader,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<Listing<Grant>, GrantStoreError> {
        self.inner.granted_page(grantee, after, limit).await
    }
}

impl<T: CommentStore> CommentStore for Created<'_, T> {
    async fn add(&self, comment: NewComment) -> Result<Added, CommentStoreError> {
        self.create(&[&comment.flare]).await;
        self.inner.add(comment).await
    }

    async fn get(&self, id: &CommentId) -> Result<Comment, CommentStoreError> {
        self.inner.get(id).await
    }

    async fn of_flare(&self, flare: &ShareId) -> Result<Vec<Comment>, CommentStoreError> {
        self.inner.of_flare(flare).await
    }

    async fn edit(
        &self,
        id: &CommentId,
        body: CommentBody,
        at: Timestamp,
    ) -> Result<Comment, CommentStoreError> {
        self.inner.edit(id, body, at).await
    }

    async fn delete(&self, id: &CommentId, at: Timestamp) -> Result<Comment, CommentStoreError> {
        self.inner.delete(id, at).await
    }

    async fn events(
        &self,
        flare: &ShareId,
        after: Position,
        upto: Position,
        limit: usize,
    ) -> Result<Vec<CommentEvent>, CommentStoreError> {
        self.inner.events(flare, after, upto, limit).await
    }

    async fn latest(
        &self,
        flare: &ShareId,
        limit: usize,
    ) -> Result<Vec<Comment>, CommentStoreError> {
        self.inner.latest(flare, limit).await
    }
}

impl<T: AccessRequests> AccessRequests for Created<'_, T> {
    async fn ask(&self, request: AccessRequest) -> Result<Asked, AccessRequestsError> {
        self.create(&[&request.flare]).await;
        self.inner.ask(request).await
    }

    async fn get(
        &self,
        flare: &ShareId,
        requester: &PersonId,
        now: Timestamp,
    ) -> Result<Option<AccessRequest>, AccessRequestsError> {
        self.inner.get(flare, requester, now).await
    }

    async fn on_flare(
        &self,
        flare: &ShareId,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.inner.on_flare(flare, owner, now).await
    }

    async fn of_owner(
        &self,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.inner.of_owner(owner, now).await
    }
}

impl<T: ResponseStore> ResponseStore for Created<'_, T> {
    async fn link(&self, link: NewLink) -> Result<ResponseLink, ResponseStoreError> {
        self.create(&[&link.response, &link.flare]).await;
        self.inner.link(link).await
    }

    async fn head(&self) -> Result<Position, ResponseStoreError> {
        self.inner.head().await
    }

    async fn to_flare_newest(
        &self,
        flare: &ShareId,
        before: Position,
        limit: usize,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.inner.to_flare_newest(flare, before, limit).await
    }

    async fn of_response(
        &self,
        response: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.inner.of_response(response).await
    }

    async fn pairs(
        &self,
        responses: &[ShareId],
        flare: &ShareId,
    ) -> Result<Vec<ResponseLink>, ResponseStoreError> {
        self.inner.pairs(responses, flare).await
    }

    async fn index(&self, entries: Vec<NewEntry>) -> Result<(), ResponseStoreError> {
        for entry in &entries {
            self.create(&[&entry.link.response, &entry.link.flare])
                .await;
        }
        self.inner.index(entries).await
    }

    async fn unindex(&self, reader: &Reader, response: &ShareId) -> Result<(), ResponseStoreError> {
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
        self.inner.visible(reader, flare, after, upto, limit).await
    }

    async fn latest_visible(
        &self,
        reader: &Reader,
        flare: &ShareId,
        limit: usize,
    ) -> Result<Vec<IndexEntry>, ResponseStoreError> {
        self.inner.latest_visible(reader, flare, limit).await
    }
}

impl<T: SeenStore> SeenStore for Created<'_, T> {
    async fn mark(
        &self,
        reader: &PersonId,
        flare: &ShareId,
        mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        self.create(&[flare]).await;
        self.inner.mark(reader, flare, mark).await
    }

    async fn get_many(
        &self,
        reader: &PersonId,
        flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        self.inner.get_many(reader, flares).await
    }
}
