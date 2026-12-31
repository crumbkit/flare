//! The files that travel in a form with a share: the images of a Markdown
//! document, or the file of an HTML share.

use flare_core::ImagePath;

/// One file that travels in a form with its share.
pub(crate) enum LocalPart {
    /// An image a Markdown document shows, named by its path as the
    /// Markdown wrote it, which the command parsed before it read the file.
    Image {
        /// The image's path.
        path: ImagePath,
        /// The image's bytes as read from disk.
        bytes: Vec<u8>,
    },
    /// The file of an HTML share, named by its file name.
    Html {
        /// The file's name.
        name: String,
        /// The file's bytes as read from disk.
        bytes: Vec<u8>,
    },
}

impl LocalPart {
    /// The part's `name` in the form.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Image { .. } => "image",
            Self::Html { .. } => "html",
        }
    }

    /// The part's `Content-Type`.
    pub(crate) const fn content_type(&self) -> &'static str {
        match self {
            Self::Image { .. } => "application/octet-stream",
            Self::Html { .. } => "text/html",
        }
    }

    /// The part's `filename` in the form: an image's path, or the HTML
    /// file's name.
    pub(crate) fn filename(&self) -> &str {
        match self {
            Self::Image { path, .. } => path.as_str(),
            Self::Html { name, .. } => name,
        }
    }

    /// The file's bytes.
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Image { bytes, .. } | Self::Html { bytes, .. } => bytes,
        }
    }

    /// The image's path, or `None` for the file of an HTML share.
    pub(crate) const fn image_path(&self) -> Option<&ImagePath> {
        match self {
            Self::Image { path, .. } => Some(path),
            Self::Html { .. } => None,
        }
    }
}
