//! The Shared by me page's read: one page of the flares the caller owns,
//! newest first by the time each was first shared, after the key of a
//! share cursor of the caller's own list, with the count of every flare
//! the caller owns.

use super::convert::{list_key, share_cursor};
use super::{Scope, Sharing};
use flare_contract::ShareCursor;
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Principal, ResponseStore, ShareError,
    ShareKind, ShareStore, Teams,
};

/// The rows a page of the Shared by me page holds.
pub(crate) const OWNED_PAGE: usize = 50;

/// One flare on the Shared by me page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnedRow {
    /// The share's id, which the title links to.
    pub(crate) id: String,
    /// The share's title.
    pub(crate) title: String,
    /// Whether the share is an uploaded HTML file.
    pub(crate) html: bool,
    /// The latest version's number.
    pub(crate) version: u32,
    /// When the share was first shared, in seconds since 1970.
    pub(crate) shared: u64,
}

/// One page of the Shared by me page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Owned {
    /// Every flare the caller owns, on this page and the others.
    pub(crate) total: usize,
    /// The flares on this page.
    pub(crate) rows: Vec<OwnedRow>,
    /// The share cursor of the next page, when more flares follow.
    pub(crate) next: Option<String>,
}

/// Why the Shared by me page cannot show a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnedRefusal {
    /// The caller has no person of the deployment's kind, so they own no
    /// share.
    NotFound,
    /// The cursor is malformed or was issued for another list.
    BadCursor,
    /// The share store did not answer.
    Unavailable,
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
{
    /// The page of the caller's flares after the cursor `after`, or the
    /// first page. The cursor is read before any store call.
    pub(super) async fn owned_page(
        &self,
        who: &Principal,
        after: Option<&str>,
    ) -> Result<Owned, OwnedRefusal> {
        let after = after
            .map(|text| {
                ShareCursor::try_from(text)
                    .ok()
                    .filter(|cursor| cursor.scope() == Scope::Mine)
                    .and_then(|cursor| list_key(cursor).ok())
                    .ok_or(OwnedRefusal::BadCursor)
            })
            .transpose()?;
        let page = self
            .flares
            .shares()
            .mine_page(who, after.as_ref(), OWNED_PAGE)
            .await
            .map_err(|error| match error {
                ShareError::NoPerson(_) => OwnedRefusal::NotFound,
                _ => OwnedRefusal::Unavailable,
            })?;
        let next = page
            .next
            .map(|key| share_cursor(Scope::Mine, &key))
            .transpose()
            .map_err(|_| OwnedRefusal::Unavailable)?;
        let rows = page
            .items
            .iter()
            .map(|share| OwnedRow {
                id: share.id().as_str().to_owned(),
                title: share.title().as_str().to_owned(),
                html: share.kind() == ShareKind::Html,
                version: share.latest().get(),
                shared: share.created().as_secs(),
            })
            .collect();
        Ok(Owned {
            total: page.total,
            rows,
            next,
        })
    }
}
