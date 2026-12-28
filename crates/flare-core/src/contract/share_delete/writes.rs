//! The clauses about writes to a share that a delete marked or removed: a
//! write that adds an item under the share is refused from the mark on and
//! after the delete finished, and the same write before the mark succeeds.

use super::{DeleteFixture, DeleteStores, NOW, new_share};
use crate::contract::{Clause, Violation, ensure, fixture, unexpected};
use crate::{
    AccessRequest, AccessRequests, AccessRequestsError, CommentId, CommentKey, CommentStore,
    CommentStoreError, FileStore, GrantStore, GrantStoreError, GrantWrite, Grantee, Granter,
    NewComment, NewEntry, NewLink, NewVersion, Position, Reader, ResponseStore, ResponseStoreError,
    Role, SeenMark, SeenStore, SeenStoreError, ShareDeletes, ShareId, ShareStore, ShareStoreError,
    ShareVersion, Timestamp, finish_delete,
};

/// What each write answered, as text, in the order [`write_all`] runs
/// them.
type Answers = [String; 10];

/// The comment that [`two_shares`] writes on the share before any mark, so
/// a reply has a parent.
fn parent() -> CommentId {
    CommentId::from_random([0x70; 16])
}

/// A comment by the reader on `share`, with `key`, answering `parent`.
fn comment(
    people: &DeleteFixture,
    id: CommentId,
    share: &ShareId,
    parent: Option<CommentId>,
    key: &str,
    at: Timestamp,
) -> Result<NewComment, Violation> {
    Ok(NewComment::new(
        id,
        share.clone(),
        parent,
        people.reader.clone(),
        people.body.clone(),
        fixture(CommentKey::try_from(key))?,
        at,
    ))
}

/// Runs a publish, a grant, a comment, a reply, an access request, a link
/// from the share, a link to it, an activity entry for a link each way and
/// a seen mark on `share`, whose response target is `other`, and writes
/// down each answer.
async fn write_all<S, G, C, A, R, N>(
    stores: (&S, &G, &C, &A, &R, &N),
    people: &DeleteFixture,
    share: &ShareId,
    other: &ShareId,
) -> Result<Answers, Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
{
    let (shares, grants, comments, requests, responses, seen) = stores;
    let at = Timestamp::from_secs(NOW);
    let version = NewVersion::new(people.content.clone(), people.owner.clone(), at);
    let published = shares.publish(share, version).await;
    let grantee = Grantee::Person {
        id: people.reader.clone(),
        role: Role::Reader,
    };
    let by = Granter::Owner(people.owner.clone());
    let granted = grants
        .grant(GrantWrite::new(share.clone(), grantee, None, by, at))
        .await;
    let late = CommentId::from_random([0x71; 16]);
    let commented = comments
        .add(comment(people, late, share, None, "late", at)?)
        .await;
    let reply = CommentId::from_random([0x72; 16]);
    let replied = comments
        .add(comment(people, reply, share, Some(parent()), "reply", at)?)
        .await;
    let ask = AccessRequest::new(
        share.clone(),
        people.owner.clone(),
        people.requester.clone(),
        at,
    );
    let asked = requests.ask(ask).await;
    let first = ShareVersion::first();
    let from = responses
        .link(NewLink::new(share.clone(), other.clone(), first, at))
        .await;
    let to = responses
        .link(NewLink::new(other.clone(), share.clone(), first, at))
        .await;
    let link = NewLink::new(other.clone(), share.clone(), first, at).at_position(Position::new(1));
    let entry = NewEntry::new(Reader::Person(people.reader.clone()), link);
    let indexed = responses.index(vec![entry]).await;
    let link = NewLink::new(share.clone(), other.clone(), first, at).at_position(Position::new(1));
    let entry = NewEntry::new(Reader::Person(people.reader.clone()), link);
    let indexed_from = responses.index(vec![entry]).await;
    let mark = SeenMark::new(Position::new(1), first, at);
    let marked = seen.mark(&people.reader, share, mark).await;
    Ok([
        format!("{published:?}"),
        format!("{granted:?}"),
        format!("{commented:?}"),
        format!("{replied:?}"),
        format!("{asked:?}"),
        format!("{from:?}"),
        format!("{to:?}"),
        format!("{indexed:?}"),
        format!("{indexed_from:?}"),
        format!("{marked:?}"),
    ])
}

/// Names each item that a write of [`write_all`] would add under `share`,
/// or under `other` for the activity entry of the link from `share`, and
/// that the stores read back.
async fn written<S, G, C, A, R, N>(
    stores: (&S, &G, &C, &A, &R, &N),
    people: &DeleteFixture,
    (share, other): (&ShareId, &ShareId),
) -> Result<Vec<&'static str>, Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
{
    let (_, grants, comments, requests, responses, seen) = stores;
    let now = Timestamp::from_secs(NOW);
    let mut found = Vec::new();
    if !unexpected(grants.of_share(share).await)?.is_empty() {
        found.push("a grant");
    }
    let held = unexpected(comments.of_flare(share).await)?;
    let added = held.iter().filter(|comment| comment.id != parent());
    found.extend(added.map(|_| "a comment"));
    if unexpected(requests.get(share, &people.requester, now).await)?.is_some() {
        found.push("an access request");
    }
    if !unexpected(responses.of_response(share).await)?.is_empty() {
        found.push("a link from it");
    }
    let all = Position::new(u64::MAX);
    if !unexpected(responses.to_flare_newest(share, all, 10).await)?.is_empty() {
        found.push("a link to it");
    }
    let reader = Reader::Person(people.reader.clone());
    if !unexpected(responses.latest_visible(&reader, share, 10).await)?.is_empty() {
        found.push("an activity entry");
    }
    let on_other = unexpected(responses.latest_visible(&reader, other, 10).await)?;
    if on_other.iter().any(|entry| &entry.response == share) {
        found.push("an activity entry from it");
    }
    let markers = unexpected(
        seen.get_many(&people.reader, std::slice::from_ref(share))
            .await,
    )?;
    if markers.iter().any(Option::is_some) {
        found.push("a seen marker");
    }
    Ok(found)
}

/// Creates the share to write to, the share its links name, and a comment
/// on the first that a reply answers.
async fn two_shares<S: ShareStore, C: CommentStore>(
    shares: &S,
    comments: &C,
    people: &DeleteFixture,
    tag: u8,
) -> Result<(ShareId, ShareId), Violation> {
    let share = ShareId::from_random([tag; 16]);
    let other = ShareId::from_random([tag.wrapping_add(1); 16]);
    let first = new_share(people, &share, &people.owner, 10);
    unexpected(shares.create(first).await)?;
    let second = new_share(people, &other, &people.reader, 11);
    unexpected(shares.create(second).await)?;
    let at = Timestamp::from_secs(12);
    let first = comment(people, parent(), &share, None, "first", at)?;
    unexpected(comments.add(first).await)?;
    Ok((share, other))
}

/// What each write of [`write_all`] answers to a share that a delete
/// marked or removed: a publish answers not found, and every other write
/// answers that the share does not exist or is being deleted.
fn refused() -> Answers {
    let comment = || {
        format!(
            "{:?}",
            Err::<(), _>(CommentStoreError::ShareMissingOrDeleting)
        )
    };
    let response = || {
        format!(
            "{:?}",
            Err::<(), _>(ResponseStoreError::ShareMissingOrDeleting)
        )
    };
    [
        format!("{:?}", Err::<(), _>(ShareStoreError::NotFound)),
        format!(
            "{:?}",
            Err::<(), _>(GrantStoreError::ShareMissingOrDeleting)
        ),
        comment(),
        comment(),
        format!(
            "{:?}",
            Err::<(), _>(AccessRequestsError::ShareMissingOrDeleting)
        ),
        response(),
        response(),
        response(),
        response(),
        format!("{:?}", Err::<(), _>(SeenStoreError::ShareMissingOrDeleting)),
    ]
}

/// After a share's mark, a publish answers not found, and a grant, a
/// comment, a reply, an access request, a link from or to it, an activity
/// entry for a link either way and a seen mark each answer that the share does not exist or is
/// being deleted; none of them writes anything.
///
/// # Errors
///
/// Returns [`Clause::AWriteAfterTheMarkIsRefused`] otherwise.
pub async fn a_write_after_the_mark_is_refused<S, G, C, A, R, N, F, D>(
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
    let clause = Clause::AWriteAfterTheMarkIsRefused;
    let (share, other) = two_shares(stores.shares, stores.comments, people, 0x81).await?;
    unexpected(stores.deletes.mark(&share, Timestamp::from_secs(20)).await)?;
    let all = (
        stores.shares,
        stores.grants,
        stores.comments,
        stores.requests,
        stores.responses,
        stores.seen,
    );
    let answers = write_all(all, people, &share, &other).await?;
    let left = written(all, people, (&share, &other)).await?;
    ensure(answers == refused() && left.is_empty(), clause, || {
        format!("answers {answers:?}, written {left:?}")
    })
}

/// After a delete finished, the writes of
/// [`a_write_after_the_mark_is_refused`] on the removed share are refused
/// in the same way, and none of them writes anything.
///
/// # Errors
///
/// Returns [`Clause::AWriteAfterTheDeleteIsRefused`] otherwise.
pub async fn a_write_after_the_delete_is_refused<S, G, C, A, R, N, F, D>(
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
    let clause = Clause::AWriteAfterTheDeleteIsRefused;
    let (share, other) = two_shares(stores.shares, stores.comments, people, 0xa1).await?;
    let mark = unexpected(stores.deletes.mark(&share, Timestamp::from_secs(20)).await)?;
    unexpected(finish_delete(stores.deletes, stores.files, &mark).await)?;
    let all = (
        stores.shares,
        stores.grants,
        stores.comments,
        stores.requests,
        stores.responses,
        stores.seen,
    );
    let answers = write_all(all, people, &share, &other).await?;
    let left = written(all, people, (&share, &other)).await?;
    ensure(answers == refused() && left.is_empty(), clause, || {
        format!("answers {answers:?}, written {left:?}")
    })
}

/// The writes of [`a_write_after_the_mark_is_refused`] to a share that no
/// delete marked each succeed and write their item.
///
/// # Errors
///
/// Returns [`Clause::AWriteAfterTheMarkIsRefused`] otherwise.
pub async fn the_same_writes_before_the_mark_succeed<S, G, C, A, R, N, F, D>(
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
    let clause = Clause::AWriteAfterTheMarkIsRefused;
    let (share, other) = two_shares(stores.shares, stores.comments, people, 0x91).await?;
    let all = (
        stores.shares,
        stores.grants,
        stores.comments,
        stores.requests,
        stores.responses,
        stores.seen,
    );
    let answers = write_all(all, people, &share, &other).await?;
    let refused = answers
        .iter()
        .filter(|answer| answer.starts_with("Err"))
        .count();
    let found = written(all, people, (&share, &other)).await?;
    // A grant, two comments, an access request, a link each way, an
    // activity entry for a link each way and a seen marker.
    ensure(refused == 0 && found.len() == 9, clause, || {
        format!("answers {answers:?}, written {found:?}")
    })
}
