//! The frame that holds an uploaded HTML page on its reading page: an
//! `<iframe>` whose sandbox grants scripts and nothing else, loading the
//! page from the content host.

use crate::dates::{self, Form};
use crate::docs::escape;

/// The frame markup for the uploaded page that the content host serves at
/// `src`, with a caption that names its version and the date that version
/// was published, `published` seconds since 1970. The sandbox grants scripts
/// and nothing else, so the page runs in an opaque origin that reaches
/// neither flare's storage nor its session, and it sends no referrer and
/// asks for no browser feature.
pub(crate) fn uploaded(src: &str, version: u32, published: u64) -> String {
    format!(
        "<div class=\"mat\"><div class=\"cap\"><span>Page content, uploaded by its owner</span><span>Version {version}, {}</span></div><iframe sandbox=\"allow-scripts\" src=\"{}\" referrerpolicy=\"no-referrer\" allow=\"\" class=\"frame\" title=\"Uploaded page\"></iframe></div>",
        dates::element(published, Form::Short),
        escape(src)
    )
}

#[cfg(test)]
mod tests;
