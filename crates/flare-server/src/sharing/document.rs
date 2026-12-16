//! One version of a share as a browser shows it. [`Sharing::opened`] is the
//! one access check that every read of a share makes, [`Opening`] is what it
//! opened, and [`rendered`] turns that into the HTML of a Markdown version or
//! the address of an uploaded HTML file. The reading page and
//! `GET /api/shares/{id}/document` both show what [`rendered`] returns.

use super::convert::share_error;
use super::run::share_id;
use super::{Refusal, Sharing};
use crate::content::{Claims, ContentHost};
use crate::problem::Code;
use flare_contract::{ApiCode, Cursor};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Opened, Principal, ResponseStore,
    ShareContent, ShareError, ShareId, ShareStore, ShareVersion, SharedVersion, Teams, Timestamp,
};
use flare_render::{Article, ImageSources, article};

/// What a version holds, before it is rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A Markdown version, and where a page loads each image it lists.
    Markdown { text: String, images: ImageSources },
    /// An uploaded HTML file, which the content host serves in a frame.
    Html,
}

/// One version of a share that the caller may open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    /// The share's title.
    pub(crate) title: String,
    /// The version opened.
    pub(crate) version: u32,
    /// The share's latest version.
    pub(crate) latest: u32,
    /// The activity cursor of the head read after the access check, or
    /// `None` when the response store did not answer.
    pub(crate) head: Option<String>,
    /// What the version holds.
    pub(crate) source: Source,
}

/// What a browser shows of a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rendered {
    /// The rendered Markdown.
    Markdown(Article),
    /// The address that a frame loads the uploaded HTML file from.
    Html { frame: String },
}

/// Why a version that the caller may open cannot be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotRendered {
    /// The version is an uploaded HTML file and the site has no content
    /// host to serve it.
    NoContentHost,
    /// The Markdown renders to more than 4 MiB of HTML.
    TooLarge,
    /// The store of the view tokens' keys did not answer.
    Unavailable,
}

impl From<NotRendered> for ApiCode {
    fn from(refusal: NotRendered) -> Self {
        match refusal {
            NotRendered::NoContentHost => Self::ShareNotFound,
            NotRendered::TooLarge => Self::DocumentTooLarge,
            NotRendered::Unavailable => Self::SharesUnavailable,
        }
    }
}

impl From<NotRendered> for Code {
    fn from(refusal: NotRendered) -> Self {
        match refusal {
            NotRendered::NoContentHost => Self::ShareNotFound,
            NotRendered::TooLarge => Self::DocumentTooLarge,
            NotRendered::Unavailable => Self::SharesUnavailable,
        }
    }
}

/// Renders `source`, the version that `claims` names, for the viewer that
/// `claims` names. The address of an uploaded HTML file holds a view token
/// from `host`, minted at `now`.
pub(crate) async fn rendered(
    source: &Source,
    claims: &Claims,
    host: Option<&ContentHost>,
    now: Timestamp,
) -> Result<Rendered, NotRendered> {
    match source {
        Source::Markdown { text, images } => article(text, images)
            .map(Rendered::Markdown)
            .map_err(|_| NotRendered::TooLarge),
        Source::Html => {
            let host = host.ok_or(NotRendered::NoContentHost)?;
            let token = host
                .mint(claims, now.as_secs())
                .await
                .map_err(|_| NotRendered::Unavailable)?;
            let frame = format!("{}/v/{token}", host.origin().as_str());
            Ok(Rendered::Html { frame })
        }
    }
}

/// What version `version` of share `id` holds, or `None` for a kind of
/// content that this build does not know.
pub(super) fn source(id: &ShareId, version: &SharedVersion) -> Option<Source> {
    match version.content() {
        ShareContent::Document(text) => Some(Source::Markdown {
            text: text.as_str().to_owned(),
            images: image_sources(id, version),
        }),
        ShareContent::Html(_) => Some(Source::Html),
        _ => None,
    }
}

/// The file route of each image that `version` of share `id` lists, by
/// the path its Markdown wrote.
fn image_sources(id: &ShareId, version: &SharedVersion) -> ImageSources {
    let number = version.number().get();
    ImageSources::new(version.images().rows().iter().map(|row| {
        (
            row.path().as_str().to_owned(),
            format!(
                "/api/shares/{}/versions/{number}/files/{}",
                id.as_str(),
                row.file().as_str()
            ),
        )
    }))
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// Whether the site's admit rule admits `who`.
    pub(super) fn admitted(&self, who: &Principal) -> bool {
        who.person()
            .is_some_and(|person| self.admit.admits(person, who.email()))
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
    /// Version `number` of share `id`, or its latest, for a caller whom the
    /// site's admit rule admits and who has standing in the share. Every
    /// other person gets the answer a missing share gets. The reading page,
    /// the compare page, `GET /api/shares/{id}` and
    /// `GET /api/shares/{id}/document` open a share only through this.
    pub(super) async fn opened(
        &self,
        who: &Principal,
        id: &ShareId,
        number: Option<ShareVersion>,
    ) -> Result<Opened, ShareError> {
        // `Shares::open` refuses a caller who names no person, and its
        // refusal says which identifier is missing.
        if who.person().is_some() && !self.admitted(who) {
            return Err(ShareError::NotFound);
        }
        self.flares.shares().open(who, id, number).await
    }

    /// Opens version `number` of share `id`, or its latest, for the route
    /// that answers its rendered document.
    pub(super) async fn opening(
        &self,
        who: &Principal,
        id: &str,
        number: Option<ShareVersion>,
    ) -> Result<Opening, Refusal> {
        let id = share_id(id)?;
        let opened = self.opened(who, &id, number).await.map_err(share_error)?;
        Ok(Opening {
            title: opened.share.title().as_str().to_owned(),
            version: opened.version.number().get(),
            latest: opened.share.latest().get(),
            head: self.head_cursor().await,
            source: source(&id, &opened.version).ok_or(ApiCode::ShareNotFound)?,
        })
    }

    /// The activity cursor of the head, which a client stores as its seen
    /// marker, or `None` when the response store did not answer.
    pub(super) async fn head_cursor(&self) -> Option<String> {
        match self.flares.activity_head().await {
            Ok(head) => Some(Cursor::new(head.get()).to_string()),
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "the activity head could not be read, so the document names no seen marker"
                );
                None
            }
        }
    }
}
