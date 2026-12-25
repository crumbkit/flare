//! A URL path as a failure message prints it. On the content host a path
//! under `/v/` holds a view token, which opens a flare's content, so the
//! token prints as `<token>`.

use std::borrow::Cow;

/// `path` with the segment after a leading `/v/` printed as `<token>`.
/// Every other path prints whole.
#[must_use]
pub fn hidden(path: &str) -> Cow<'_, str> {
    match path.strip_prefix("/v/") {
        Some(rest) => {
            let after = rest.find('/').map_or("", |at| &rest[at..]);
            Cow::Owned(format!("/v/<token>{after}"))
        }
        None => Cow::Borrowed(path),
    }
}
