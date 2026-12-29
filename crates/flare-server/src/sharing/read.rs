//! The reading page's read of a share, and [`GetFlare`], the address its
//! foot links a reader to when that reader has never shared a flare.

use super::convert::grant_entry;
use super::{FIRST_PAGE, ResponseCount, Sharing};
use flare_contract::Cursor;
use flare_core::{
    AccessRequests, CommentStore, Creators, CursorStore, GrantStore, Principal, RecipientStore,
    ResponseStore, ShareContent, ShareError, ShareId, ShareStore, ShareVersion, SharedVersion,
    Standing, Teams, Timestamp,
};
use flare_render::ImageSources;
use std::fmt;
use url::Url;

/// The deployment's get flare address: an `https` URL with a host and no
/// user name or password. The reading page links a reader who has never
/// shared a flare to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetFlare(String);

/// Why a text is not a get flare address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotGetFlare;

impl fmt::Display for NotGetFlare {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("it is not an https URL with a host")
    }
}

impl std::error::Error for NotGetFlare {}

impl std::str::FromStr for GetFlare {
    type Err = NotGetFlare;

    /// Admits an absolute `https` URL, written with a lower-case scheme,
    /// whose host is not empty and which names no user. The text kept is
    /// the URL as `url::Url` writes it. The check on the text comes first
    /// because `url::Url` reads `https:///x` as the host `x`.
    fn from_str(text: &str) -> Result<Self, NotGetFlare> {
        let rest = text.strip_prefix("https://").ok_or(NotGetFlare)?;
        if rest.starts_with(['/', '\\']) {
            return Err(NotGetFlare);
        }
        let url = Url::parse(text).map_err(|_| NotGetFlare)?;
        let plain = url.username().is_empty() && url.password().is_none();
        let hosted = url.host_str().is_some_and(|host| !host.is_empty());
        if url.scheme() == "https" && plain && hosted {
            Ok(Self(url.into()))
        } else {
            Err(NotGetFlare)
        }
    }
}
flare_core::try_from_str!(GetFlare);

impl GetFlare {
    /// The address, as the link's `href` holds it before escaping.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The comments and replies of a share, as the reading page counts them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Count {
    /// The top-level comments the section shows.
    pub(crate) comments: u32,
    /// The replies that are not deleted.
    pub(crate) replies: u32,
}

/// One version of a share, as the reading page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The share's id, which the comments section reads its thread by.
    pub(crate) id: String,
    /// The share's comments and replies as its comments section counts
    /// them, or `None` when the comment store did not answer.
    pub(crate) comments: Option<Count>,
    /// The share's title.
    pub(crate) title: String,
    /// The owner's address.
    pub(crate) owner: String,
    /// Whether the reader is the owner.
    pub(crate) own: bool,
    /// The addresses the share is granted to, for its owner and its
    /// admins. A reader may not list the grants, so the page says it is
    /// shared with them.
    pub(crate) with: Option<Vec<String>>,
    /// The version shown.
    pub(crate) version: u32,
    /// The share's latest version, read from the share the read already
    /// loads, so the picker and the banner cost no store read.
    pub(crate) latest: u32,
    /// When the version was published, in seconds since 1970.
    pub(crate) published: u64,
    /// The version's Markdown, empty for an HTML share.
    pub(crate) markdown: String,
    /// Whether the version is an uploaded HTML file, which the page shows
    /// in a frame from the content host.
    pub(crate) html: bool,
    /// Where the page loads each image the version lists.
    pub(crate) images: flare_render::ImageSources,
    /// The get flare address the page's foot links to, for a reader who
    /// has never shared a flare on a site that sets one.
    pub(crate) badge: Option<String>,
    /// The responses the reader can open, or `None` when a store did not
    /// answer.
    pub(crate) responses: Option<ResponseCount>,
    /// Who asked for access to the share, newest first, on its owner's page
    /// of a deployment that shows the no-access page; empty otherwise.
    pub(crate) asked: Vec<String>,
    /// The activity cursor of the head read before the page's other reads,
    /// which the page's seen marker stores, or `None` when the response
    /// store did not answer, so the page stores no marker.
    pub(crate) head: Option<String>,
    /// How the deployment names people, `email` or `username`, which the
    /// sharing dialog's words follow.
    pub(crate) identity: &'static str,
}

/// Why the reading page cannot show a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadRefusal {
    /// The share is missing, the reader has no standing in it, the version
    /// does not exist or the share is not Markdown. Each answers the same,
    /// so a reader cannot tell a refused share from a missing one.
    NotFound,
    /// The share exists and the reader has no standing in it, on a
    /// deployment that shows the no-access page, with the time of the
    /// reader's live request for access, in seconds since 1970, if any.
    NoAccess(Option<u64>),
    /// A store did not answer.
    Unavailable,
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A> {
    /// The share API of `self`, whose reading pages link a reader who has
    /// never shared a flare to `address`.
    #[must_use]
    pub fn with_get_flare(mut self, address: GetFlare) -> Self {
        self.get_flare = Some(address);
        self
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
    P: RecipientStore,
    A: AccessRequests,
{
    /// The get flare address for `who`, reading a share whose standing is
    /// `standing`: the configured address when `who` owns no share, and
    /// `None` when the site sets none, when `who` is the owner, when `who`
    /// owns a share, or when the store cannot list `who`'s shares.
    async fn badge(&self, who: &Principal, standing: Standing) -> Option<String> {
        let address = self.get_flare.as_ref()?;
        if standing == Standing::Owner {
            return None;
        }
        match self.flares.shares().mine(who).await {
            Ok(owned) if owned.items().is_empty() => Some(address.as_str().to_owned()),
            Ok(_) => None,
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "the reader's shares could not be listed, so the reading page shows no get flare link"
                );
                None
            }
        }
    }

    pub(super) async fn reading(
        &self,
        who: &Principal,
        id: &str,
        version: Option<&str>,
        now: Timestamp,
    ) -> Result<Reading, ReadRefusal> {
        let refused = |error: ShareError| match error {
            ShareError::Unavailable => ReadRefusal::Unavailable,
            _ => ReadRefusal::NotFound,
        };
        let id = ShareId::try_from(id).map_err(|_| ReadRefusal::NotFound)?;
        let number = version
            .map(|text| {
                text.parse::<u32>()
                    .ok()
                    .and_then(|number| ShareVersion::try_from(number).ok())
                    .ok_or(ReadRefusal::NotFound)
            })
            .transpose()?;
        let shares = self.flares.shares();
        let opened = match shares.open(who, &id, number).await {
            Ok(opened) => opened,
            Err(ShareError::NotFound) => return Err(self.no_access(who, &id, now).await),
            Err(error) => return Err(refused(error)),
        };
        // The head is read before the page's other reads, so the marker
        // the page stores never covers activity the page did not read.
        let head = self.head_cursor().await;
        let (markdown, html) = match opened.version.content() {
            ShareContent::Document(text) => (text.as_str().to_owned(), false),
            ShareContent::Html(_) => (String::new(), true),
            _ => return Err(ReadRefusal::NotFound),
        };
        let with = match opened.standing {
            Standing::Owner | Standing::Admin => Some(
                shares
                    .listed_grants(who, &id)
                    .await
                    .map_err(refused)?
                    .iter()
                    .map(|listed| grant_entry(listed).grantee)
                    .collect(),
            ),
            Standing::Reader | Standing::Stranger => None,
        };
        let own = opened.standing == Standing::Owner;
        let asked = if own {
            self.asked_for(&id, opened.share.owner(), now).await
        } else {
            Vec::new()
        };
        Ok(Reading {
            id: id.as_str().to_owned(),
            comments: self.shown_count(who, &id).await.ok(),
            title: opened.share.title().as_str().to_owned(),
            owner: opened.share.owner().as_str().to_owned(),
            own,
            asked,
            with,
            version: opened.version.number().get(),
            latest: opened.share.latest().get(),
            published: opened.version.created().as_secs(),
            markdown,
            html,
            images: image_sources(&id, &opened.version),
            badge: self.badge(who, opened.standing).await,
            responses: if html {
                None
            } else {
                self.response_count(who, &id).await
            },
            head,
            identity: shares.identity().as_str(),
        })
    }

    /// The activity cursor of the head, which a reading page stores as
    /// its seen marker, or `None` when the response store did not answer.
    async fn head_cursor(&self) -> Option<String> {
        match self.flares.activity_head().await {
            Ok(head) => Some(Cursor::new(head.get()).to_string()),
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "the activity head could not be read, so the reading page stores no seen marker"
                );
                None
            }
        }
    }

    /// The count of the first page of the responses to `id` that `who`
    /// can open, or `None` when a store did not answer, so the page's
    /// script reads them again.
    async fn response_count(&self, who: &Principal, id: &ShareId) -> Option<ResponseCount> {
        match self.flares.responses_counted(who, id, FIRST_PAGE).await {
            Ok(tally) => Some(ResponseCount {
                shown: tally.shown,
                more: tally.more,
            }),
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "the responses could not be read, so the reading page shows no response count"
                );
                None
            }
        }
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
