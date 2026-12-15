//! The compare page's read: two versions of a Markdown share, each opened
//! through `Shares::open`, so the compare page has the reading page's
//! access check and not-found answer.

use super::{ReadRefusal, Sharing};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Opened, Principal, ResponseStore,
    ShareContent, ShareError, ShareId, ShareStore, ShareVersion, Teams,
};

/// Two versions of a share, as the compare page shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Versions {
    /// The share's id.
    pub(crate) id: String,
    /// The share's title.
    pub(crate) title: String,
    /// The share's latest version, which the page's selects list down from.
    pub(crate) latest: u32,
    /// The older version's number.
    pub(crate) older: u32,
    /// The newer version's number, the same as `older` when the page names
    /// one version twice.
    pub(crate) newer: u32,
    /// The Markdown of the older and the newer version, or `None` when the
    /// page names one version twice, so nothing is compared.
    pub(crate) texts: Option<(String, String)>,
}

/// The Markdown of `opened`; an HTML version has none to compare, so it
/// answers as a missing one.
fn markdown(opened: &Opened) -> Result<String, ReadRefusal> {
    match opened.version.content() {
        ShareContent::Document(text) => Ok(text.as_str().to_owned()),
        _ => Err(ReadRefusal::NotFound),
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
{
    /// Versions `older` and `newer` of share `id` for `who`. A missing or
    /// refused share, a version number of 0 or above the latest, and an
    /// HTML version each answer not found, as on the reading page.
    pub(super) async fn versions(
        &self,
        who: &Principal,
        id: &str,
        older: u32,
        newer: u32,
    ) -> Result<Versions, ReadRefusal> {
        let refused = |error: ShareError| match error {
            ShareError::Unavailable => ReadRefusal::Unavailable,
            _ => ReadRefusal::NotFound,
        };
        let number =
            |number: u32| ShareVersion::try_from(number).map_err(|_| ReadRefusal::NotFound);
        let id = ShareId::try_from(id).map_err(|_| ReadRefusal::NotFound)?;
        let shares = self.flares.shares();
        let first = shares
            .open(who, &id, Some(number(older)?))
            .await
            .map_err(refused)?;
        let old = markdown(&first)?;
        let (texts, latest) = if older == newer {
            (None, first.share.latest().get())
        } else {
            let second = shares
                .open(who, &id, Some(number(newer)?))
                .await
                .map_err(refused)?;
            (Some((old, markdown(&second)?)), second.share.latest().get())
        };
        Ok(Versions {
            id: id.as_str().to_owned(),
            title: first.share.title().as_str().to_owned(),
            latest,
            older,
            newer,
            texts,
        })
    }
}
