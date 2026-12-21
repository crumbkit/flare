//! A share or a version whose content is one uploaded HTML file.
//!
//! The file is stored as one file of the share, and the version names it.
//! The create and the publish are the ones in `commit.rs`: the file is put
//! before the version is written and is deleted when the write is refused,
//! so a version never names a file that is missing.

use super::{Payload, Sharing, Timing, new_share_id, unavailable};
use crate::sharing::convert::{flare_error, share_error};
use crate::sharing::run::share_id;
use crate::sharing::tokens::random_id;
use crate::sharing::{Answer, check_html_share, check_html_version};
use flare_contract::{ShareRequest, VersionRequest};
use flare_core::{
    CommentStore, Creators, CursorStore, FileId, FileStore, GrantStore, Principal, RecipientStore,
    Recipients, ResponseStore, ShareContent, ShareStore, Teams, TokenStore,
};
use hyper::body::Bytes;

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
    F: FileStore,
{
    pub(super) async fn create_html(
        &self,
        who: &Principal,
        request: ShareRequest,
        bytes: Bytes,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let (title, html) = check_html_share(&request, bytes)?;
        let file = FileId::from_random(random_id().ok_or_else(unavailable)?);
        let content = ShareContent::Html(html.stored_as(file.clone()));
        let draft = self.draft(&request, title, content).await?;
        let first = new_share_id()?;
        self.flares
            .may_share(who, &draft.flare(first.clone()))
            .await
            .map_err(flare_error)?;
        let payload = Payload::Html(file, html);
        let flare = |id| draft.flare(id);
        self.create_share(who, flare, &payload, first, timing, cleanup_failed)
            .await
    }

    pub(super) async fn publish_html(
        &self,
        who: &Principal,
        id: &str,
        request: VersionRequest,
        bytes: Bytes,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let id = share_id(id)?;
        let html = check_html_version(&request, bytes)?;
        let shares = self.flares.shares();
        shares.may_publish(who, &id).await.map_err(share_error)?;
        let file = FileId::from_random(random_id().ok_or_else(unavailable)?);
        let content = ShareContent::Html(html.stored_as(file.clone()));
        let payload = Payload::Html(file, html);
        self.publish_share(who, &id, content, &payload, timing, cleanup_failed)
            .await
    }
}
