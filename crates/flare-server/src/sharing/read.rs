//! The reading page's read of a share, and [`GetFlare`], the address its
//! foot links a reader to when that reader has never shared a flare.

use super::convert::grant_entry;
use super::{ReadRefusal, Reading, ResponseCount, Sharing};
use flare_core::{
    CommentStore, Creators, CursorStore, GrantStore, Principal, ResponseStore, ShareContent,
    ShareError, ShareId, ShareStore, ShareVersion, SharedVersion, Standing, Teams,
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

impl TryFrom<&str> for GetFlare {
    type Error = NotGetFlare;

    /// Admits an absolute `https` URL, written with a lower-case scheme,
    /// whose host is not empty and which names no user. The text kept is
    /// the URL as `url::Url` writes it. The check on the text comes first
    /// because `url::Url` reads `https:///x` as the host `x`.
    fn try_from(text: &str) -> Result<Self, NotGetFlare> {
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

impl GetFlare {
    /// The address, as the link's `href` holds it before escaping.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<S, G, R, C, U, T, X, M, K, F> Sharing<S, G, R, C, U, T, X, M, K, F> {
    /// The share API of `self`, whose reading pages link a reader who has
    /// never shared a flare to `address`.
    #[must_use]
    pub fn with_get_flare(mut self, address: GetFlare) -> Self {
        self.get_flare = Some(address);
        self
    }
}

impl<S, G, R, C, U, T, X, M, K, F> Sharing<S, G, R, C, U, T, X, M, K, F>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    M: Teams,
    K: Creators,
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
        let opened = shares.open(who, &id, number).await.map_err(refused)?;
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
        Ok(Reading {
            id: id.as_str().to_owned(),
            comments: self.shown_count(who, &id).await.ok(),
            title: opened.share.title().as_str().to_owned(),
            owner: opened.share.owner().as_str().to_owned(),
            own: opened.standing == Standing::Owner,
            with,
            version: opened.version.number().get(),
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
        })
    }

    /// The count of the first page of the responses to `id` that `who`
    /// can open, or `None` when a store did not answer, so the page's
    /// script reads them again.
    async fn response_count(&self, who: &Principal, id: &ShareId) -> Option<ResponseCount> {
        match self.flares.responses_to(who, id, None, FIRST_PAGE).await {
            Ok(page) => Some(ResponseCount {
                shown: page.items.len(),
                more: page.before.is_some(),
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

/// The responses the reading page counts, which is the page the responses
/// section shows first.
const FIRST_PAGE: usize = 50;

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
