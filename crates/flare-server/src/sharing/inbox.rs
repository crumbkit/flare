//! The Inbox routes of [`Sharing`]: `GET /api/inbox`, the caller's Inbox
//! as `Flares::inbox` reads it, and `PUT /api/seen/{id}`, which stores what
//! the caller's reading page showed. [`NoSeen`] is the seen store of a
//! share API that [`Sharing::with_seen`] has not given one, under which
//! both routes answer 503.

use super::convert::{flare_error, format_of, share_error};
use super::run::{json, share_id};
use super::{Answer, Sharing};
use flare_contract::{
    ApiCode, Cursor, FlareRef, InboxList, InboxNew, InboxRow as WireRow, SeenMarker, utc,
};
use flare_core::{
    CommentStore, Creators, CursorStore, FlareError, Fresh, GrantStore, Group, InboxRow, Position,
    Principal, PrincipalId, RecipientStore, ResponseStore, SeenMark, SeenStore, SeenStoreError,
    ShareError, ShareId, ShareStore, ShareVersion, Teams, Timestamp,
};

/// The seen store of a share API with none: every call answers
/// `Unavailable`, so the Inbox and every seen write answer 503.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct NoSeen;

impl SeenStore for NoSeen {
    async fn mark(
        &self,
        _reader: &PrincipalId,
        _flare: &ShareId,
        _mark: SeenMark,
    ) -> Result<SeenMark, SeenStoreError> {
        Err(SeenStoreError::Unavailable)
    }

    async fn get_many(
        &self,
        _reader: &PrincipalId,
        _flares: &[ShareId],
    ) -> Result<Vec<Option<SeenMark>>, SeenStoreError> {
        Err(SeenStoreError::Unavailable)
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// The same share API keeping each reader's seen markers in `seen`.
    #[must_use]
    #[expect(
        clippy::type_complexity,
        reason = "Sharing takes one type parameter for each store it holds, thirteen in all"
    )]
    pub fn with_seen<V: SeenStore>(
        self,
        seen: V,
    ) -> Sharing<S, G, R, C, U, T, X, M, K, F, V, P, A> {
        Sharing {
            flares: self.flares,
            files: self.files,
            seen,
            tokens: self.tokens,
            recipients: self.recipients,
            admit: self.admit,
            get_flare: self.get_flare,
            access: self.access,
            ask_owner: self.ask_owner,
        }
    }
}

/// The contract's form of what is new on a row, with the count of new
/// comments in its `comments` kind.
fn fresh(new: Option<Fresh>) -> Option<InboxNew> {
    match new {
        Some(Fresh::Share) => Some(InboxNew::Share),
        Some(Fresh::Response) => Some(InboxNew::Response),
        Some(Fresh::Comments(number)) => Some(InboxNew::Comments {
            count: count(number),
        }),
        Some(Fresh::Version) => Some(InboxNew::Version),
        Some(_) | None => None,
    }
}

/// `number` as the contract's count, which holds every count flare makes.
fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// The contract's row of an Inbox row. A row reached through a grant that
/// names the caller says so, and otherwise names the first team.
fn row(row: &InboxRow) -> WireRow {
    let team = row.groups.iter().find_map(|group| match group {
        Group::Team(name) if !row.direct => Some(name.as_str().to_owned()),
        _ => None,
    });
    let new = fresh(row.new);
    WireRow {
        id: row.share.id().as_str().to_owned(),
        title: row.share.title().as_str().to_owned(),
        format: format_of(&row.share),
        owner: row.share.owner().as_str().to_owned(),
        version: row.share.latest().get(),
        team,
        new,
        comments: count(row.comments),
        responds_to: row
            .responds_to
            .iter()
            .map(|share| FlareRef {
                id: share.id().as_str().to_owned(),
                title: share.title().as_str().to_owned(),
            })
            .collect(),
        at: utc(row.activity.as_secs()),
    }
}

/// The refusal of an Inbox read: a caller with no person is refused as
/// every share route refuses them, and any store that did not answer is
/// `flare::inbox::unavailable`.
fn inbox_error(error: FlareError) -> ApiCode {
    match error {
        FlareError::Share(ShareError::NoPerson(kind)) => share_error(ShareError::NoPerson(kind)),
        _ => ApiCode::InboxUnavailable,
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    M: Teams,
    K: Creators,
    P: RecipientStore,
    E: SeenStore,
{
    pub(super) async fn inbox(&self, who: &Principal) -> Answer {
        let inbox = self
            .flares
            .inbox(who, &self.seen)
            .await
            .map_err(inbox_error)?;
        json(
            200,
            &InboxList {
                items: inbox.rows.iter().map(row).collect(),
                more: inbox.more,
            },
        )
    }

    /// Stores what the caller's reading page of `id` showed, and answers
    /// the marker held after.
    pub(super) async fn mark_seen(
        &self,
        who: &Principal,
        id: &str,
        marker: &SeenMarker,
        now: Timestamp,
    ) -> Answer {
        let id = share_id(id)?;
        let cursor = Cursor::try_from(marker.cursor.as_str()).map_err(|_| ApiCode::BadCursor)?;
        let version = ShareVersion::try_from(marker.version).map_err(|_| ApiCode::BadBody)?;
        let held = self
            .flares
            .mark_seen(
                who,
                &id,
                Position::new(cursor.position()),
                version,
                &self.seen,
                now,
            )
            .await
            .map_err(|error| match error {
                FlareError::SeenUnavailable => ApiCode::SeenUnavailable.into(),
                other => flare_error(other),
            })?;
        json(
            200,
            &SeenMarker {
                cursor: Cursor::new(held.position.get()).to_string(),
                version: held.version.get(),
            },
        )
    }
}
