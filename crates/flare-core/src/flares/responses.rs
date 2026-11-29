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
//! One call examines at most [`MAX_EXAMINED`] links. Only links to
//! responses the caller cannot open can fill that many without filling
//! the page, so a page cut by it can be short and still say that more
//! follow, and the next call reads on below it.

use super::activity::{MAX_EXAMINED, ResponseActivity};
use super::{FlareError, Flares, flare_refused};
use crate::auth::Principal;
use crate::response::{MAX_PAGE, Position};
use crate::share::ShareId;
use crate::store::{CommentStore, CursorStore, GrantStore, ResponseStore, ShareStore};
use crate::teams::Teams;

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

impl<S: ShareStore, G: GrantStore, R: ResponseStore, C: CommentStore, U: CursorStore, T: Teams, K>
    Flares<S, G, R, C, U, T, K>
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
        self.shares
            .open(who, flare, None)
            .await
            .map_err(flare_refused)?;
        let limit = limit.clamp(1, MAX_PAGE);
        let mut below = before.unwrap_or(Position::new(u64::MAX));
        let mut items = Vec::new();
        let mut examined = 0_usize;
        loop {
            let wanted = limit
                .saturating_sub(items.len())
                .min(MAX_EXAMINED.saturating_sub(examined));
            let links = self
                .responses
                .to_flare_newest(flare, below, wanted)
                .await
                .map_err(|_| FlareError::ResponsesUnavailable)?;
            let read_all = links.len() < wanted;
            for link in links {
                examined = examined.saturating_add(1);
                below = link.position;
                if let Some((response, also)) =
                    self.opened_response(who, &link.response, flare).await?
                {
                    items.push(ResponseActivity {
                        flare: link.flare,
                        response,
                        version: link.version,
                        at: link.at,
                        also,
                        position: link.position,
                    });
                }
            }
            if read_all {
                return Ok(ResponsesPage {
                    items,
                    before: None,
                });
            }
            if items.len() == limit || examined >= MAX_EXAMINED {
                return Ok(ResponsesPage {
                    items,
                    before: Some(below),
                });
            }
        }
    }
}
