//! The images of a Markdown share: which relative paths a document shows,
//! and where the reading page loads each from.

use flare_core::ImagePath;
use pulldown_cmark::{Event, Parser, Tag};
use std::collections::BTreeMap;
use std::fmt;

/// Where the reading page loads each image the version lists: its path as
/// the Markdown wrote it, and the URL of the file route. A relative image
/// path the map does not hold shows as its alternative text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageSources(BTreeMap<ImagePath, String>);

impl ImageSources {
    /// No listed images.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// The sources that `pairs` of path and URL give.
    #[must_use]
    pub fn new(pairs: impl IntoIterator<Item = (ImagePath, String)>) -> Self {
        Self(pairs.into_iter().collect())
    }

    /// The URL for `path`, if the version lists it. A path that
    /// [`ImagePath`] refuses is never listed.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&str> {
        let path = ImagePath::try_from(path).ok()?;
        self.0.get(&path).map(String::as_str)
    }
}

/// One relative image source that a document shows.
#[derive(Clone, PartialEq, Eq)]
pub enum ShownImage {
    /// A path that a version can list, parsed once here.
    Path(ImagePath),
    /// A relative source that [`ImagePath`] refuses, such as `./a.png`,
    /// `../a.png` or `/a.png`, as the Markdown wrote it. No version lists
    /// it, so the reading page shows its alternative text, and the `flare`
    /// command refuses to send it.
    Refused(String),
}

impl ShownImage {
    /// The source as the Markdown wrote it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Path(path) => path.as_str(),
            Self::Refused(text) => text,
        }
    }
}

/// A source may name a person, as an [`ImagePath`] may, so the `Debug`
/// output of a refused one gives only its length.
impl fmt::Debug for ShownImage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(path) => formatter.debug_tuple("Path").field(path).finish(),
            Self::Refused(text) => write!(formatter, "Refused(<{} bytes>)", text.len()),
        }
    }
}

/// The relative image sources that `markdown` shows, in the order it shows
/// them, each once, each parsed as an [`ImagePath`] or kept as the text
/// that `ImagePath` refuses. A source that is not relative, such as an
/// `https` URL or a `data:` URL, is not listed, because the renderer never
/// shows it.
#[must_use]
pub fn image_paths(markdown: &str) -> Vec<ShownImage> {
    let mut paths: Vec<ShownImage> = Vec::new();
    for event in Parser::new_ext(markdown, super::OPTIONS) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event
            && super::relative(&dest_url)
            && !paths.iter().any(|path| path.as_str() == dest_url.as_ref())
        {
            paths.push(match ImagePath::try_from(dest_url.as_ref()) {
                Ok(path) => ShownImage::Path(path),
                Err(_) => ShownImage::Refused(dest_url.to_string()),
            });
        }
    }
    paths
}

/// The image sources that `markdown` shows that name no scheme and no
/// host, as a file in the document's folder would, but that the renderer
/// does not treat as relative, because they hold whitespace, a control
/// character or a backslash, such as `<Screenshot 1.png>`. The renderer
/// shows each as its alternative text, so the `flare` command refuses a
/// document that shows one rather than share it without that image.
#[must_use]
pub fn unsendable_image_paths(markdown: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for event in Parser::new_ext(markdown, super::OPTIONS) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event
            && !super::relative(&dest_url)
            && !dest_url.is_empty()
            && local(&dest_url)
            && !paths.iter().any(|path| path.as_str() == dest_url.as_ref())
        {
            paths.push(dest_url.to_string());
        }
    }
    paths
}

/// Whether `target` names no scheme before its first `/`, `?` or `#`, and
/// no host through a leading `//`, as a path does.
pub(super) fn local(target: &str) -> bool {
    let head = target.split(['/', '?', '#']).next().unwrap_or_default();
    !head.contains(':') && !target.starts_with("//")
}
