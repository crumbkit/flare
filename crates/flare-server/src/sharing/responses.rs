//! The responses route of [`Sharing`]: the shares that respond to one
//! flare and that the caller can open, newest first, each with the count
//! of comments its own page shows.

use super::convert::{flare_error, response_row};
use super::run::{json, share_id};
use super::{Answer, Sharing};
use flare_contract::{ApiCode, ResponseCursor, ResponseList};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Position, Principal, RecipientStore,
    Recipients, ResponseStore, ShareId, ShareStore, Teams, TokenStore,
};

/// How many responses the first page of a flare's responses holds when
/// the caller names no limit. The reading page counts that many, so its
/// count chip describes the page the responses section shows first.
pub(crate) const FIRST_PAGE: usize = 50;

/// How many responses the first page of a flare's responses holds, as
/// the reading page counts them, and whether more may follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResponseCount {
    /// The responses the reader can open on the first page.
    pub(crate) shown: usize,
    /// Whether more responses may follow that page.
    pub(crate) more: bool,
}

/// The position that `text`, a cursor of the responses to `flare`, names.
/// A cursor of another flare is refused as one that is malformed.
fn below(flare: &ShareId, text: &str) -> Result<Position, ApiCode> {
    let cursor = ResponseCursor::try_from(text).map_err(|_| ApiCode::ResponsesBadCursor)?;
    if cursor.flare_hex() == flare.as_str() {
        Ok(Position::new(cursor.position()))
    } else {
        Err(ApiCode::ResponsesBadCursor)
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    T: TokenStore,
    X: Recipients,
    M: Teams,
    K: Creators,
    P: RecipientStore,
{
    pub(super) async fn responses(
        &self,
        who: &Principal,
        flare: &str,
        before: Option<&str>,
        limit: usize,
    ) -> Answer {
        let id = share_id(flare)?;
        let before = before.map(|text| below(&id, text)).transpose()?;
        let page = self
            .flares
            .responses_to(who, &id, before, limit)
            .await
            .map_err(flare_error)?;
        let mut rows = Vec::with_capacity(page.items.len());
        for item in &page.items {
            let count = self.shown_count(who, item.response.id()).await?;
            rows.push(response_row(item, count.comments));
        }
        let before = page
            .before
            .map(|position| ResponseCursor::from_hex(id.as_str(), position.get()))
            .transpose()
            .map_err(|_| ApiCode::SharesUnavailable)?;
        json(
            200,
            &ResponseList {
                flare: id.as_str().to_owned(),
                responses: rows,
                before: before.map(|cursor| cursor.to_string()),
            },
        )
    }
}
