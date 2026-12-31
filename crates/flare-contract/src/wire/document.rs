//! The answer of `GET /api/shares/{id}/document`: one version of a share
//! as the reading page shows it.

use crate::Cursor;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `GET /api/shares/{id}/document?version=n`: version `n` of a share the
/// caller can open, or its latest version without `n`, rendered as the
/// reading page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RenderedDocument {
    /// The share's id.
    pub share: String,
    /// The share's title, as plain text.
    pub title: String,
    /// The number of the version that `document` holds.
    pub version: u32,
    /// The number of the share's latest version.
    pub latest: u32,
    /// The activity cursor read when the answer was made, which a client
    /// sends to `PUT /api/seen/{id}` once it shows the document. Absent
    /// when the activity store did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub cursor: Option<Cursor>,
    /// The version's content as a browser shows it.
    pub document: DocumentBody,
}

/// What a browser shows of one version, by the version's format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum DocumentBody {
    /// A Markdown version, rendered.
    Markdown {
        /// The rendered HTML, which the reading page shows inside its
        /// article. flare escapes the author's text and writes every tag.
        html: String,
    },
    /// An uploaded HTML file. The answer holds neither the file nor an
    /// address of it; the reading page at `/s/{id}?version=n` shows it in
    /// a frame.
    Html {},
}
