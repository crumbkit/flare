//! The [`ShareDeletes`](crate::ShareDeletes) contract suite. Each function seeds the share,
//! grant, comment, access request, response, seen and file stores through
//! their own traits and then deletes, so the caller passes new, empty
//! stores and a [`ShareDeletes`](crate::ShareDeletes) over them.
//!
//! The clauses live in submodules, and this module re-exports them.

mod clauses;
mod reads;
mod writes;

pub use clauses::{
    a_delete_leaves_every_other_share_unchanged,
    a_delete_stopped_after_each_step_leaves_the_share_unreadable_and_a_rerun_finishes_it,
    a_deleted_share_leaves_no_item_that_names_it, a_marked_share_is_gone_from_every_read,
    a_share_carries_no_mark_until_a_delete, a_step_without_the_stored_mark_removes_nothing,
    stopped_deletes_are_found_by_age,
};
pub use writes::{
    a_write_after_the_delete_is_refused, a_write_after_the_mark_is_refused,
    the_same_writes_before_the_mark_succeed,
};

use super::{People, Violation, fixture, unexpected};
use crate::teams::{Audience, TeamId, TeamName};
use crate::{
    AccessRequest, AccessRequests, CommentBody, CommentId, CommentKey, CommentStore, DocumentText,
    FileBytes, FileId, FileStore, GrantStore, GrantWrite, Grantee, Granter, MediaType, NewComment,
    NewEntry, NewFile, NewLink, NewShare, NewVersion, PersonId, Position, Reader, ResponseStore,
    Role, SeenMark, SeenStore, ShareContent, ShareId, ShareStore, ShareTitle, ShareVersion,
    Timestamp,
};

/// The time the suite asks and reads access requests at, so none has
/// expired.
const NOW: u64 = 1_000;

/// The stores a delete removes from, and the deletes over them.
#[derive(Debug)]
#[non_exhaustive]
pub struct DeleteStores<'a, S, G, C, A, R, N, F, D> {
    /// The share store.
    pub shares: &'a S,
    /// The grant store.
    pub grants: &'a G,
    /// The comment store.
    pub comments: &'a C,
    /// The access request store.
    pub requests: &'a A,
    /// The response store.
    pub responses: &'a R,
    /// The seen store.
    pub seen: &'a N,
    /// The file store.
    pub files: &'a F,
    /// The deletes over those stores.
    pub deletes: &'a D,
}

impl<'a, S, G, C, A, R, N, F, D> DeleteStores<'a, S, G, C, A, R, N, F, D> {
    /// The stores and the deletes over them.
    #[expect(
        clippy::too_many_arguments,
        reason = "a delete removes from each of seven stores"
    )]
    pub fn new(
        shares: &'a S,
        grants: &'a G,
        comments: &'a C,
        requests: &'a A,
        responses: &'a R,
        seen: &'a N,
        files: &'a F,
        deletes: &'a D,
    ) -> Self {
        Self {
            shares,
            grants,
            comments,
            requests,
            responses,
            seen,
            files,
            deletes,
        }
    }
}

/// The people, team, title, contents and file values the suite writes.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DeleteFixture {
    owner: PersonId,
    reader: PersonId,
    requester: PersonId,
    team: TeamName,
    team_id: TeamId,
    title: ShareTitle,
    content: ShareContent,
    media: MediaType,
    bytes: FileBytes,
    body: CommentBody,
}

impl DeleteFixture {
    /// The fixture with `people` as the people it names.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn of(people: People) -> Result<Self, Violation> {
        Ok(Self {
            owner: people.id("owner")?,
            reader: people.id("reader")?,
            requester: people.id("asker")?,
            team: fixture(TeamName::try_from("design"))?,
            team_id: fixture(TeamId::try_from("03x8tuzt3hqdv5p"))?,
            title: fixture(ShareTitle::try_from("Delete notes"))?,
            content: ShareContent::Document(fixture(DocumentText::try_from("# Notes\n"))?),
            media: fixture(MediaType::try_from("image/png"))?,
            bytes: fixture(FileBytes::try_from(b"image bytes".to_vec()))?,
            body: fixture(CommentBody::try_from("A comment"))?,
        })
    }
}

/// Sixteen bytes that name one item of the share numbered `tag`: the tag,
/// then `kind` in every other byte.
fn bytes(tag: u8, kind: u8) -> [u8; 16] {
    let mut bytes = [kind; 16];
    bytes[0] = tag;
    bytes
}

/// The ids of one seeded share and of the items under it.
#[derive(Debug, Clone)]
struct Seeded {
    /// The share.
    share: ShareId,
    /// A share of the reader that responds to it.
    responder: ShareId,
    /// A share of the reader that it responds to.
    target: ShareId,
    /// Its two files.
    files: [FileId; 2],
    /// A comment and a reply to it.
    comments: [CommentId; 2],
}

impl Seeded {
    /// The ids of the share numbered `tag`.
    fn of(tag: u8) -> Self {
        Self {
            share: ShareId::from_random(bytes(tag, 1)),
            responder: ShareId::from_random(bytes(tag, 2)),
            target: ShareId::from_random(bytes(tag, 3)),
            files: [
                FileId::from_random(bytes(tag, 4)),
                FileId::from_random(bytes(tag, 5)),
            ],
            comments: [
                CommentId::from_random(bytes(tag, 6)),
                CommentId::from_random(bytes(tag, 7)),
            ],
        }
    }
}

/// The people who appear under a seeded share: its owner, a reader who
/// holds a grant, comments, responds and has a seen marker, a team and
/// everyone.
fn readers(people: &DeleteFixture) -> [Reader; 3] {
    [
        Reader::Person(people.reader.clone()),
        Reader::Group(crate::teams::Group::Team(people.team.clone())),
        Reader::Group(crate::teams::Group::Everyone),
    ]
}

/// A new share of `owner` numbered by `id`, created at `at`.
fn new_share(people: &DeleteFixture, id: &ShareId, owner: &PersonId, at: u64) -> NewShare {
    NewShare::new(
        id.clone(),
        owner.clone(),
        people.title.clone(),
        people.content.clone(),
        Timestamp::from_secs(at),
    )
}

/// Writes the share numbered `tag` with an item of every kind under it:
/// two versions and two files; grants to a person, a team and everyone; a
/// comment and a reply, then an edit of the comment and a delete of the
/// reply; a response to it and a response from it, each listed to the
/// reader; an access request; and the reader's seen marker.
async fn seed<S, G, C, A, R, N, F, D>(
    stores: &DeleteStores<'_, S, G, C, A, R, N, F, D>,
    people: &DeleteFixture,
    tag: u8,
) -> Result<Seeded, Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    A: AccessRequests,
    R: ResponseStore,
    N: SeenStore,
    F: FileStore,
{
    let seeded = Seeded::of(tag);
    let at = |secs: u64| Timestamp::from_secs(secs);
    let share = new_share(people, &seeded.share, &people.owner, 10);
    unexpected(stores.shares.create(share).await)?;
    for (id, secs) in [(&seeded.responder, 11), (&seeded.target, 12)] {
        let share = new_share(people, id, &people.reader, secs);
        unexpected(stores.shares.create(share).await)?;
    }
    let version = NewVersion::new(people.content.clone(), people.owner.clone(), at(20));
    unexpected(stores.shares.publish(&seeded.share, version).await)?;
    for file in &seeded.files {
        let new = NewFile::new(
            seeded.share.clone(),
            file.clone(),
            people.media.clone(),
            people.bytes.clone(),
        );
        unexpected(stores.files.put(new).await)?;
    }
    seed_grants(stores.grants, people, &seeded.share).await?;
    seed_comments(stores.comments, people, &seeded).await?;
    seed_responses(stores.responses, people, &seeded).await?;
    let ask = AccessRequest::new(
        seeded.share.clone(),
        people.owner.clone(),
        people.requester.clone(),
        at(NOW),
    );
    unexpected(stores.requests.ask(ask).await)?;
    let mark = SeenMark::new(Position::new(1), ShareVersion::first(), at(30));
    unexpected(stores.seen.mark(&people.reader, &seeded.share, mark).await)?;
    Ok(seeded)
}

/// Grants `share` to the reader, the team and everyone.
async fn seed_grants<G: GrantStore>(
    grants: &G,
    people: &DeleteFixture,
    share: &ShareId,
) -> Result<(), Violation> {
    let grantees = [
        Grantee::Person {
            id: people.reader.clone(),
            role: Role::Reader,
        },
        Grantee::Team {
            name: people.team.clone(),
            id: Some(people.team_id.clone()),
        },
        Grantee::Everyone {
            audience: Audience::Admitted,
        },
    ];
    for grantee in grantees {
        let write = GrantWrite::new(
            share.clone(),
            grantee,
            None,
            Granter::Owner(people.owner.clone()),
            Timestamp::from_secs(40),
        );
        unexpected(grants.grant(write).await)?;
    }
    Ok(())
}

/// Writes a comment and a reply by the reader, edits the comment and
/// deletes the reply.
async fn seed_comments<C: CommentStore>(
    comments: &C,
    people: &DeleteFixture,
    seeded: &Seeded,
) -> Result<(), Violation> {
    let [comment, reply] = &seeded.comments;
    for (id, parent, key) in [(comment, None, "first"), (reply, Some(comment), "second")] {
        let new = NewComment::new(
            id.clone(),
            seeded.share.clone(),
            parent.cloned(),
            people.reader.clone(),
            people.body.clone(),
            fixture(CommentKey::try_from(key))?,
            Timestamp::from_secs(50),
        );
        unexpected(comments.add(new).await)?;
    }
    let at = Timestamp::from_secs(51);
    unexpected(comments.edit(comment, people.body.clone(), at).await)?;
    unexpected(comments.delete(reply, at).await)?;
    Ok(())
}

/// Links the responder to the share and the share to its target, and lists
/// each link to the reader.
async fn seed_responses<R: ResponseStore>(
    responses: &R,
    people: &DeleteFixture,
    seeded: &Seeded,
) -> Result<(), Violation> {
    let pairs = [
        (&seeded.responder, &seeded.share),
        (&seeded.share, &seeded.target),
    ];
    for (response, flare) in pairs {
        let new = NewLink::new(
            response.clone(),
            flare.clone(),
            ShareVersion::first(),
            Timestamp::from_secs(60),
        );
        let link = unexpected(responses.link(new).await)?;
        let entry = NewEntry::new(Reader::Person(people.reader.clone()), link);
        unexpected(responses.index(vec![entry]).await)?;
    }
    Ok(())
}
