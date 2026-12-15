//! [`Flares::responses_to`]: the shares that respond to one flare, newest
//! first, as the flare's reading page lists them.
//!
//! A response is listed only to a caller who can open both it and the
//! flare. The call reads the flare's links, which name every response
//! whoever can open it, and opens each response again for the caller,
//! skipping those the caller cannot open without a trace: the page holds
//! no count of them and no gap where they were. A cursor names only a
//! position, so it grants nothing by itself.
//!
//! A call reads the links in batches of up to [`MAX_PAGE`] and stops
//! inside a batch once the page is full. One call examines at most
//! [`MAX_EXAMINED`] links. Only links to
//! responses the caller cannot open can fill that many without filling
//! the page, so a page cut by it can be short and still say that more
//! follow, and the next call reads on below it.

use super::activity::{MAX_EXAMINED, ResponseActivity};
use super::{FlareError, Flares, flare_refused};
use crate::auth::Principal;
use crate::response::ResponseLink;
use crate::response::{MAX_PAGE, Position};
use crate::share::{Share, ShareId};
use crate::sharing::ShareError;
use crate::store::{CommentStore, CursorStore, GrantStore, ResponseStore, ShareStore};
use crate::teams::Teams;

/// How many responses the first page of a flare holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResponseTally {
    /// The responses on the page that the caller can open.
    pub shown: usize,
    /// Whether more responses may follow the page.
    pub more: bool,
}

/// One page of the responses to a flare.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResponsesPage {
    /// The responses, newest first.
    pub items: Vec<ResponseActivity>,
    /// The position to pass as `before` for the next page, present only
    /// when more responses may follow.
    pub before: Option<Position>,
}

impl<
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    T: Teams,
    K,
    P,
> Flares<S, G, R, C, U, T, K, P>
{
    /// The responses to `flare` below `before`, or from the newest without
    /// it, that the caller can open, newest first, at most `limit` of them
    /// (1 to [`MAX_PAGE`]).
    ///
    /// # Errors
    ///
    /// Returns [`FlareError::NotFound`] when the caller cannot open
    /// `flare`, as for a missing flare, [`FlareError::Share`] when the
    /// share store fails, and [`FlareError::ResponsesUnavailable`]. A
    /// failure after some rows were read answers the error, never a page
    /// that skips a row it could not check.
    pub async fn responses_to(
        &self,
        who: &Principal,
        flare: &ShareId,
        before: Option<Position>,
        limit: usize,
    ) -> Result<ResponsesPage, FlareError> {
        let (shown, before) = self.shown_links(who, flare, before, limit).await?;
        let mut items = Vec::with_capacity(shown.len());
        for (link, response) in shown {
            let also = self.also(who, response.id(), flare).await?;
            items.push(ResponseActivity {
                flare: link.flare,
                response,
                version: link.version,
                at: link.at,
                also,
                position: link.position,
            });
        }
        Ok(ResponsesPage { items, before })
    }

    /// How many of the newest `limit` responses to `flare` the caller can
    /// open, and whether more may follow, as [`Flares::responses_to`]
    /// would list them from the newest. It checks each response can be
    /// opened and reads nothing else of it.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Flares::responses_to`].
    pub async fn responses_counted(
        &self,
        who: &Principal,
        flare: &ShareId,
        limit: usize,
    ) -> Result<ResponseTally, FlareError> {
        let (shown, before) = self.shown_links(who, flare, None, limit).await?;
        Ok(ResponseTally {
            shown: shown.len(),
            more: before.is_some(),
        })
    }

    /// The links to `flare` below `before` whose response the caller can
    /// open, newest first, at most `limit` of them, each with its
    /// response, and the position the next page starts below when more
    /// may follow.
    async fn shown_links(
        &self,
        who: &Principal,
        flare: &ShareId,
        before: Option<Position>,
        limit: usize,
    ) -> Result<(Vec<(ResponseLink, Share)>, Option<Position>), FlareError> {
        self.shares
            .readable(who, flare)
            .await
            .map_err(flare_refused)?;
        let limit = limit.clamp(1, MAX_PAGE);
        let mut below = before.unwrap_or(Position::new(u64::MAX));
        let mut shown = Vec::new();
        let mut examined = 0_usize;
        loop {
            let wanted = MAX_PAGE.min(MAX_EXAMINED.saturating_sub(examined));
            let links = self
                .responses
                .to_flare_newest(flare, below, wanted)
                .await
                .map_err(|_| FlareError::ResponsesUnavailable)?;
            let read_all = links.len() < wanted;
            let count = links.len();
            for (index, link) in links.into_iter().enumerate() {
                examined = examined.saturating_add(1);
                below = link.position;
                match self.shares.readable(who, &link.response).await {
                    Ok((response, _)) => shown.push((link, response)),
                    Err(ShareError::NotFound) => {}
                    Err(other) => return Err(FlareError::Share(other)),
                }
                let last = index.saturating_add(1) == count;
                if shown.len() == limit && !(read_all && last) {
                    return Ok((shown, Some(below)));
                }
            }
            if read_all {
                return Ok((shown, None));
            }
            if examined >= MAX_EXAMINED {
                return Ok((shown, Some(below)));
            }
        }
    }
}
