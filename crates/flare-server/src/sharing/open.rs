//! `GET /api/shares/{id}`: one version of a share, as the caller sees it.

use super::convert::{share_error, standing, summary};
use super::run::json;
use super::{Answer, Refusal, Sharing};
use flare_contract::{ApiCode, OpenedShare};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Principal, RecipientStore, ResponseStore,
    ShareContent, ShareError, ShareId, ShareStore, ShareVersion, Teams,
};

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
{
    /// Opens version `number` of a share, or its latest. A number above
    /// the latest answers `flare::shares::not_found`, as a share the caller
    /// cannot open does, after the caller's standing is checked. The
    /// answer for an HTML share holds an empty `content`, because its
    /// file is served only to a frame by the content host. The owner of a
    /// share whose delete stopped gets `flare::shares::deleting`, and every
    /// other caller the not found of a missing share.
    pub(super) async fn open(
        &self,
        who: &Principal,
        id: &ShareId,
        number: Option<ShareVersion>,
    ) -> Answer {
        let opened = match self.flares.shares().open(who, id, number).await {
            Ok(opened) => opened,
            Err(ShareError::NotFound) if self.deleting(who, id).await => {
                return Err(Refusal {
                    share: Some(id.to_string()),
                    ..Refusal::from(ApiCode::ShareDeleting)
                });
            }
            Err(error) => return Err(share_error(error).into()),
        };
        let content = match opened.version.content() {
            ShareContent::Document(text) => text.as_str().to_owned(),
            _ => String::new(),
        };
        let version = opened.version.number().get();
        let mut share = summary(&opened.share, standing(opened.standing));
        share.comments = self.live_comments(who, id).await.ok();
        json(
            200,
            &OpenedShare {
                share,
                version,
                content,
            },
        )
    }
}
