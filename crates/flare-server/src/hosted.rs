//! The hosted site's request checks, which run before the route table, in
//! this order:
//!
//! 1. Exactly one Host header, equal to the public origin's authority, or
//!    403 `request::host`. A proxy in front passes Host through unchanged.
//! 2. For any method other than GET and HEAD, exactly one Origin header
//!    equal to the public origin and exactly one `Sec-Fetch-Site:
//!    same-origin`, or 403 `request::origin`.
//! 3. No Authorization header, and at most one cookie pair named exactly
//!    as the site's sign-in names its cookie (`__Host-flare_session` for
//!    flare's own OpenID Connect sign-in, the configured cookie for the
//!    proxy sign-in) whose value is a token, or 401
//!    `auth::bad_credential`. Every other cookie pair is skipped, even one
//!    that is not ASCII, so a cookie set by a sibling domain cannot lock a
//!    browser out. When the usage page is on, a GET of `/flare/usage` whose
//!    `Accept` header names JSON instead takes one `Authorization: Bearer
//!    <token>` header as its credential, as an API route does, so an agent
//!    reads the counts with its CLI token; a browser cannot be made to send
//!    that header. When the page is off, its path is checked as any unknown
//!    path is.
//!
//! For a path under `/api/`, checks 2 and 3 are replaced. A request with an
//! Authorization header, or for a route that takes no cookie, has at most
//! one `Authorization: Bearer <token>` header as its credential, or 401
//! `flare::tokens::bad_credential`, and no cookie is read. A page on
//! another site can make a browser send cookies, and never an Authorization
//! header, so those routes cannot be driven through a signed-in browser.
//! The routes whose row in the route table (routes/table.rs) needs
//! `Need::TokenOrCookie` read the session cookie as `page_request` says,
//! when the request has no Authorization header.
//! Check 1 refuses such a path with `flare::requests::wrong_host`.
//!
//! The checks read no `X-Forwarded-*` or `Forwarded` header, no
//! `Remote-User` or other unsigned identity header, and take no peer
//! address: behind a proxy every peer is the proxy.

use crate::cookies::{Cookie, cookie};
use crate::problem::{Code, wants_json};
use crate::routes::{self, Found, Need};
use crate::site::{PublicOrigin, SiteKind};
use flare_core::Credential;
use http::header::{AUTHORIZATION, CONTENT_TYPE, HOST, HeaderName, ORIGIN};
use http::{HeaderMap, Method};

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// The one value of `name`, when the request has exactly one.
fn one<'h>(headers: &'h HeaderMap, name: &HeaderName) -> Option<&'h [u8]> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (Some(value), None) => Some(value.as_bytes()),
        _ => None,
    }
}

/// Runs the three checks and returns the credential in the cookie named
/// `session`, if the request carries one. `usage` says whether the
/// deployment turned the usage page on.
pub(crate) fn check(
    origin: &PublicOrigin,
    session: &str,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    usage: bool,
) -> Result<Option<Credential>, Code> {
    if one(headers, &HOST) != Some(origin.authority().as_bytes()) {
        return Err(Code::Host);
    }
    if routes::is_api(path) {
        if headers.contains_key(AUTHORIZATION) || !takes_cookie(method, path, usage) {
            return bearer(headers);
        }
        return page_request(origin, session, method, headers);
    }
    if method != Method::GET && method != Method::HEAD {
        let same_origin = one(headers, &ORIGIN) == Some(origin.as_str().as_bytes());
        let same_site = one(headers, &SEC_FETCH_SITE) == Some(b"same-origin".as_slice());
        if !same_origin || !same_site {
            return Err(Code::Origin);
        }
    }
    if headers.contains_key(AUTHORIZATION) {
        if wants_json(headers) && needs(method, path, usage) == Some(Need::CookieOrJsonToken) {
            return bearer(headers);
        }
        return Err(Code::BadCredential);
    }
    match cookie(headers, session) {
        Cookie::Absent => Ok(None),
        Cookie::One(value) => Ok(Some(Credential::session(value))),
        Cookie::Bad => Err(Code::BadCredential),
    }
}

/// Whether the route table lets this API request carry the session cookie.
fn takes_cookie(method: &Method, path: &str, usage: bool) -> bool {
    needs(method, path, usage) == Some(Need::TokenOrCookie)
}

/// The credential the route table's hosted route for this request needs,
/// among the routes the site serves with the usage page on or off.
fn needs(method: &Method, path: &str, usage: bool) -> Option<Need> {
    match routes::find_served(method, path, SiteKind::Hosted, usage) {
        Found::Route(route, _) => Some(route.credential),
        Found::MethodNotAllowed | Found::Nothing => None,
    }
}

/// The session cookie of a script on one of this site's pages, which is
/// the credential of an API request with no Authorization header. A
/// request that carries the cookie must say it comes from this site with
/// `Sec-Fetch-Site: same-origin`, and a write must also carry the exact
/// Origin and `Content-Type: application/json`, which a cross-site form
/// cannot send; otherwise it is refused as `flare::requests::wrong_origin`.
fn page_request(
    origin: &PublicOrigin,
    session: &str,
    method: &Method,
    headers: &HeaderMap,
) -> Result<Option<Credential>, Code> {
    let value = match cookie(headers, session) {
        Cookie::Absent => return Ok(None),
        Cookie::One(value) => value,
        Cookie::Bad => return Err(Code::BadCredential),
    };
    if one(headers, &SEC_FETCH_SITE) != Some(b"same-origin".as_slice()) {
        return Err(Code::Origin);
    }
    if method != Method::GET && method != Method::HEAD {
        let same_origin = one(headers, &ORIGIN) == Some(origin.as_str().as_bytes());
        let json = one(headers, &CONTENT_TYPE).is_some_and(is_json);
        if !same_origin || !json {
            return Err(Code::Origin);
        }
    }
    Ok(Some(Credential::session(value)))
}

/// Whether a Content-Type is `application/json`, with or without
/// parameters.
fn is_json(value: &[u8]) -> bool {
    let media = value.split(|byte| *byte == b';').next().unwrap_or_default();
    media.trim_ascii().eq_ignore_ascii_case(b"application/json")
}

/// The one bearer token of an API request, if it carries one.
fn bearer(headers: &HeaderMap) -> Result<Option<Credential>, Code> {
    if !headers.contains_key(AUTHORIZATION) {
        return Ok(None);
    }
    let value = one(headers, &AUTHORIZATION).ok_or(Code::BadCredential)?;
    let token = std::str::from_utf8(value)
        .ok()
        .and_then(|text| text.strip_prefix("Bearer "))
        .filter(|token| !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_graphic()))
        .ok_or(Code::BadCredential)?;
    Ok(Some(Credential::bearer(token)))
}

#[cfg(test)]
mod tests;
