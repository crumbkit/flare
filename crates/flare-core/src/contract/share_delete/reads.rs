//! What the suite reads back: the traces a share leaves in every store,
//! whether a share reads, and a picture of a share to compare.

use super::{DeleteFixture, DeleteStores, NOW, Seeded, readers};
use crate::contract::{Violation, unexpected};
use crate::{
    AccessRequests, CommentStore, CommentStoreError, FileStore, FileStoreError, GrantStore,
    Position, Reader, ResponseStore, SeenStore, ShareDeletes, ShareId, ShareStore, ShareStoreError,
    ShareVersion, Timestamp,
};

/// The most items a read of the suite asks for.
const LIMIT: usize = 100;

/// Every position, as a bound.
const ALL: Position = Position::new(u64::MAX);

/// A read that answers not found reads as absent.
fn absent<T, E: PartialEq + std::fmt::Debug>(
    result: Result<T, E>,
    not_found: E,
) -> Result<Option<T>, Violation> {
    match result {
        Ok(found) => Ok(Some(found)),
        Err(error) if error == not_found => Ok(None),
        Err(error) => unexpected(Err(error)),
    }
}

/// Names every stored item of a seeded share that the stores still read
/// back: an empty list means the share left no trace.
pub(super) async fn traces<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
    seeded: &Seeded,
) -> Result<Vec<&'static str>, Violation>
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
    let id = &seeded.share;
    let mut found = Vec::new();
    if readable(stores.shares, people, id).await? {
        found.push("the share");
    }
    let marked = unexpected(stores.deletes.marked(id).await)?;
    found.extend(marked.map(|_| "the mark"));
    found.extend(grant_traces(stores.grants, people, id).await?);
    found.extend(comment_traces(stores.comments, seeded).await?);
    found.extend(response_traces(stores.responses, people, seeded).await?);
    let request = stores
        .requests
        .get(id, &people.requester, Timestamp::from_secs(NOW));
    if unexpected(request.await)?.is_some() {
        found.push("the access request");
    }
    let owner_list = stores
        .requests
        .of_owner(&people.owner, Timestamp::from_secs(NOW));
    if unexpected(owner_list.await)?
        .items
        .iter()
        .any(|ask| &ask.flare == id)
    {
        found.push("the owner's access request");
    }
    let marker = unexpected(
        stores
            .seen
            .get_many(&people.reader, std::slice::from_ref(id))
            .await,
    )?;
    if marker.iter().any(Option::is_some) {
        found.push("the seen marker");
    }
    for file in &seeded.files {
        let read = absent(stores.files.get(id, file).await, FileStoreError::NotFound)?;
        found.extend(read.map(|_| "a file"));
    }
    Ok(found)
}

/// Whether any read of the share store still answers the share: a get, a
/// version, or the owner's list.
pub(super) async fn readable<S: ShareStore>(
    shares: &S,
    people: &DeleteFixture,
    id: &ShareId,
) -> Result<bool, Violation> {
    let share = absent(shares.get(id).await, ShareStoreError::NotFound)?;
    let first = shares.version(id, ShareVersion::first()).await;
    let version = absent(first, ShareStoreError::NotFound)?;
    let owned = unexpected(shares.owned_by(&people.owner).await)?;
    let listed = owned.items().iter().any(|share| share.id() == id);
    Ok(share.is_some() || version.is_some() || listed)
}

async fn grant_traces<G: GrantStore>(
    grants: &G,
    people: &DeleteFixture,
    id: &ShareId,
) -> Result<Vec<&'static str>, Violation> {
    let mut found = Vec::new();
    if !unexpected(grants.of_share(id).await)?.is_empty() {
        found.push("a grant");
    }
    for reader in readers(people) {
        let page = unexpected(grants.granted_page(&reader, None, LIMIT).await)?;
        if page.items().iter().any(|grant| grant.share() == id) {
            found.push("a grantee's entry");
        }
    }
    Ok(found)
}

async fn comment_traces<C: CommentStore>(
    comments: &C,
    seeded: &Seeded,
) -> Result<Vec<&'static str>, Violation> {
    let id = &seeded.share;
    let mut found = Vec::new();
    if !unexpected(comments.of_flare(id).await)?.is_empty() {
        found.push("a comment");
    }
    for comment in &seeded.comments {
        let read = absent(comments.get(comment).await, CommentStoreError::NotFound)?;
        found.extend(read.map(|_| "a comment by id"));
    }
    let events = comments.events(id, Position::new(0), ALL, LIMIT).await;
    if !unexpected(events)?.is_empty() {
        found.push("a comment event");
    }
    Ok(found)
}

async fn response_traces<R: ResponseStore>(
    responses: &R,
    people: &DeleteFixture,
    seeded: &Seeded,
) -> Result<Vec<&'static str>, Violation> {
    let id = &seeded.share;
    let mut found = Vec::new();
    if !unexpected(responses.to_flare_newest(id, ALL, LIMIT).await)?.is_empty() {
        found.push("a response to it");
    }
    if !unexpected(responses.of_response(id).await)?.is_empty() {
        found.push("its response");
    }
    let from = unexpected(responses.of_response(&seeded.responder).await)?;
    if from.iter().any(|link| &link.flare == id) {
        found.push("the responder's link");
    }
    let to = unexpected(responses.to_flare_newest(&seeded.target, ALL, LIMIT).await)?;
    if to.iter().any(|link| &link.response == id) {
        found.push("the target's link");
    }
    let reader = Reader::Person(people.reader.clone());
    for flare in [id, &seeded.target] {
        let entries = unexpected(responses.latest_visible(&reader, flare, LIMIT).await)?;
        if entries
            .iter()
            .any(|entry| &entry.flare == id || &entry.response == id)
        {
            found.push("an activity entry");
        }
    }
    Ok(found)
}

/// Every read of a seeded share that a delete of another share must leave
/// as it was, the grantees' lists, the owner's list and the owner's access
/// requests included, written out so two pictures compare.
pub(super) async fn picture<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
    seeded: &Seeded,
) -> Result<String, Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
{
    let id = &seeded.share;
    let now = Timestamp::from_secs(NOW);
    let share = unexpected(stores.shares.get(id).await)?;
    let mut versions = Vec::new();
    for number in [ShareVersion::first(), share.latest()] {
        versions.push(unexpected(stores.shares.version(id, number).await)?);
    }
    let grants = unexpected(stores.grants.of_share(id).await)?;
    let comments = unexpected(stores.comments.of_flare(id).await)?;
    let events = unexpected(
        stores
            .comments
            .events(id, Position::new(0), ALL, LIMIT)
            .await,
    )?;
    let to = unexpected(stores.responses.to_flare_newest(id, ALL, LIMIT).await)?;
    let from = unexpected(stores.responses.of_response(id).await)?;
    let reader = Reader::Person(people.reader.clone());
    let entries = unexpected(stores.responses.latest_visible(&reader, id, LIMIT).await)?;
    let request = unexpected(stores.requests.get(id, &people.requester, now).await)?;
    let marker = unexpected(
        stores
            .seen
            .get_many(&people.reader, std::slice::from_ref(id))
            .await,
    )?;
    let mut files = Vec::new();
    for file in &seeded.files {
        files.push(unexpected(stores.files.get(id, file).await)?);
    }
    let mut listed = Vec::new();
    for grantee in readers(people) {
        let page = unexpected(stores.grants.granted_page(&grantee, None, LIMIT).await)?;
        listed.extend(
            page.items()
                .iter()
                .filter(|grant| grant.share() == id)
                .cloned(),
        );
    }
    let owned = unexpected(stores.shares.owned_by(&people.owner).await)?;
    let owned: Vec<_> = owned
        .items()
        .iter()
        .filter(|share| share.id() == id)
        .cloned()
        .collect();
    let asks = unexpected(stores.requests.of_owner(&people.owner, now).await)?;
    let asks: Vec<_> = asks
        .items
        .iter()
        .filter(|ask| &ask.flare == id)
        .cloned()
        .collect();
    Ok(format!(
        "{share:?} {versions:?} {grants:?} {comments:?} {events:?} {to:?} {from:?} \
         {entries:?} {request:?} {marker:?} {files:?} {listed:?} {owned:?} {asks:?}"
    ))
}
