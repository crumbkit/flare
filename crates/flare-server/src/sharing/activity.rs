//! The activity route of [`Sharing`]: responses and comments on named
//! flares after a position, from the larger of `since` and a saved cursor.

use super::convert::{flare_error, item};
use super::run::json;
use super::{Answer, Sharing};
use flare_contract::{ActivityPage, Cursor};
use flare_core::{
    CommentStore, Creators, CursorName, CursorStore, GrantStore, Position, Principal,
    RecipientStore, Recipients, ResponseStore, ShareId, ShareStore, Teams, TokenStore,
};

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
    pub(super) async fn activity(
        &self,
        who: &Principal,
        flares: &[ShareId],
        (since, since_last): (Option<Cursor>, Option<&CursorName>),
        limit: usize,
    ) -> Answer {
        let given = since.map_or(0, |cursor| cursor.position());
        let saved = match since_last {
            Some(name) => self.saved_position(who, name).await?.unwrap_or(0),
            None => 0,
        };
        let after = given.max(saved);
        let page = self
            .flares
            .activity(who, flares, Position::new(after), limit)
            .await
            .map_err(flare_error)?;
        json(
            200,
            &ActivityPage {
                items: page.items.iter().filter_map(item).collect(),
                cursor: Cursor::new(page.last.get()).to_string(),
                more: page.more,
            },
        )
    }
}
