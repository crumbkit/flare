//! One version of a share, rendered for a browser.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `GET /api/shares/{id}/document?version=n`: version `n` of a share the
/// caller can open, rendered as the reading page shows it, or its latest
/// version without `n`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RenderedDocument {
    /// The share's id.
    pub share: String,
    /// The share's title, as plain text.
    pub title: String,
    /// The number of the version that `document` holds.
    pub version: u32,
    /// The share's latest version.
    pub latest: u32,
    /// The activity cursor of the newest activity when the server made this
    /// answer, which a client stores as the caller's seen marker once it
    /// shows the document. It is absent when the activity store did not
    /// answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The rendered document.
    pub document: DocumentBody,
}

/// A rendered document, by the format of the version it was rendered from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum DocumentBody {
    /// A Markdown version.
    Markdown {
        /// The HTML of the document, which holds no title, script or style
        /// sheet. The server escaped the author's text, so a client may
        /// insert it into a page.
        html: String,
    },
    /// An uploaded HTML version, which a page shows in a sandboxed frame.
    Html {
        /// The address of the file on the content host. It opens only
        /// inside a frame, for ten minutes, while the caller may still open
        /// the share.
        frame: String,
    },
}
