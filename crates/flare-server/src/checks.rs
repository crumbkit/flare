//! The listener's checks that `hosted::check` does not make: the size of
//! the header block and credentialed cross-site requests.

use crate::problem::Code;
use http::header::HeaderName;
use http::{HeaderMap, Uri};

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");
const SEC_FETCH_MODE: HeaderName = HeaderName::from_static("sec-fetch-mode");
const SEC_FETCH_DEST: HeaderName = HeaderName::from_static("sec-fetch-dest");

/// The bytes the header block takes: each name, value, colon, space and
/// line end.
pub(crate) fn header_bytes(headers: &HeaderMap) -> usize {
    headers
        .iter()
        .map(|(name, value)| name.as_str().len() + value.len() + 4)
        .sum()
}

/// Refuses a request that carries a credential and that the browser marks
/// as cross-site, unless it is a navigation. A sandboxed frame's
/// subresource requests are cross-site, and Safari sends the session cookie
/// on them; the OpenID Connect callback is reached by a cross-site
/// navigation.
///
/// It also refuses a credentialed request whose `Sec-Fetch-Dest` is
/// `iframe` or `frame`: a link in a page's content, clicked inside the
/// sandboxed frame, would load a page of the site in the frame with the
/// session.
/// No flare document is ever framed, and the frame's `srcdoc` sends no
/// request, so nothing a reader does is refused by this.
pub(crate) fn cross_site(headers: &HeaderMap, has_credential: bool) -> Result<(), Code> {
    if !has_credential {
        return Ok(());
    }
    let is = |name: &HeaderName, value: &[u8]| {
        headers
            .get_all(name)
            .iter()
            .any(|header| header.as_bytes().eq_ignore_ascii_case(value))
    };
    if is(&SEC_FETCH_DEST, b"iframe") || is(&SEC_FETCH_DEST, b"frame") {
        return Err(Code::Framed);
    }
    if is(&SEC_FETCH_SITE, b"cross-site") && !is(&SEC_FETCH_MODE, b"navigate") {
        return Err(Code::CrossSite);
    }
    Ok(())
}

/// The one value of `name` in the URI's query, decoded; `None` when it is
/// missing or given twice.
pub(crate) fn query_value(uri: &Uri, name: &str) -> Option<String> {
    let query = uri.query()?;
    let mut values = form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned());
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests;
