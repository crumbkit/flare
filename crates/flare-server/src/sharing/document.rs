//! One version of a share as the reading page and
//! `GET /api/shares/{id}/document` show it. [`Sharing::document`] is the one
//! read that both make: it opens the version through `Shares::open`, which
//! checks the caller's standing, and then reads the activity head. So the
//! page and the route admit the same readers.

use super::Sharing;
use flare_contract::Cursor;
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Opened, Principal, RecipientStore,
    ResponseStore, ShareContent, ShareError, ShareId, ShareStore, ShareVersion, SharedVersion,
    Teams,
};
use flare_render::ImageSources;

/// One version of a share that the caller may open, and the activity
/// cursor read after the access check.
#[derive(Debug)]
pub(crate) struct Document {
    /// The share's id.
    pub(crate) id: ShareId,
    /// The share, the version and the caller's standing in the share.
    pub(crate) opened: Opened,
    /// The activity cursor of the head, or `None` when the response store
    /// did not answer.
    pub(crate) head: Option<Cursor>,
}

/// What a version holds, before it is rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A Markdown version, and where a page loads each image it lists.
    Markdown { text: String, images: ImageSources },
    /// An uploaded HTML file, which only the content host serves.
    Html,
}

impl Document {
    /// What the version holds, or `None` for a kind of content that this
    /// build does not know.
    pub(crate) fn source(&self) -> Option<Source> {
        match self.opened.version.content() {
            ShareContent::Document(text) => Some(Source::Markdown {
                text: text.as_str().to_owned(),
                images: image_sources(&self.id, &self.opened.version),
            }),
            ShareContent::Html(_) => Some(Source::Html),
            _ => None,
        }
    }

    /// The number of the version opened.
    pub(crate) fn version(&self) -> ShareVersion {
        self.opened.version.number()
    }

    /// The number of the share's latest version.
    pub(crate) fn latest(&self) -> ShareVersion {
        self.opened.share.latest()
    }

    /// The share's title.
    pub(crate) fn title(&self) -> &str {
        self.opened.share.title().as_str()
    }
}

/// The file route of each image that `version` of share `id` lists, by
/// the path its Markdown wrote.
pub(super) fn image_sources(id: &ShareId, version: &SharedVersion) -> ImageSources {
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
    /// Version `number` of share `id`, or its latest, for a caller with
    /// standing in the share, with the activity head read after the access
    /// check. The reading page and the document route open a version only
    /// through this.
    pub(super) async fn document(
        &self,
        who: &Principal,
        id: &ShareId,
        number: Option<ShareVersion>,
    ) -> Result<Document, ShareError> {
        let opened = self.flares.shares().open(who, id, number).await?;
        // The head is read before the page's other reads, so the marker
        // the page stores never covers activity the page did not read.
        let head = self.head_cursor().await;
        Ok(Document {
            id: id.clone(),
            opened,
            head,
        })
    }

    /// The activity cursor of the head, which a reading page stores as
    /// its seen marker, or `None` when the response store did not answer.
    async fn head_cursor(&self) -> Option<Cursor> {
        match self.flares.activity_head().await {
            Ok(head) => Some(Cursor::new(head.get())),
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
