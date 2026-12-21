//! The route table of the hosted site: one static array, so the tests can
//! walk it and compare it with the list of routes the tests probe.

use crate::handlers::ApiRoute;
use flare_core::Credential;
use http::Method;

/// Whether `path` is one of the share API's, whose refusals are all
/// problem documents with an [`ApiCode`](flare_contract::ApiCode).
pub(crate) fn is_api(path: &str) -> bool {
    path.starts_with("/api/")
}

/// The credential a route needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// None: the route is open.
    Nothing,
    /// A bearer token or a session.
    Credential,
    /// A bearer token that the share API checks itself; the hosted site
    /// reads no cookie for these routes.
    Token,
    /// A bearer token that the share API checks itself, or, when the
    /// request has no Authorization header, the session cookie of a page
    /// of this site.
    TokenOrCookie,
    /// A session, or, for a request whose `Accept` header names JSON, a
    /// bearer token that the share API checks as it checks its own.
    CookieOrJsonToken,
}

impl Need {
    /// Whether the route's handler checks `credential` itself, or needs
    /// none, so the site's sign-in does not read it first.
    pub(crate) fn left_to_handler(self, credential: Option<&Credential>) -> bool {
        matches!(
            (self, credential),
            (Self::Nothing | Self::Token | Self::TokenOrCookie, _)
                | (Self::CookieOrJsonToken, Some(Credential::Bearer(_)))
        )
    }
}

/// What a route does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handler {
    Up,
    Ready,
    Style,
    Asset,
    Appearance,
    Read,
    Ask,
    Compare,
    Root,
    Inbox,
    Mine,
    Usage,
    OidcStart,
    OidcCallback,
    Api(ApiRoute),
}

/// One route.
#[derive(Debug)]
pub(crate) struct Route {
    /// The method.
    pub(crate) method: Method,
    /// The path, or with `<name>` the prefix before the one name segment.
    /// Several `<…>` segments take one non-empty segment each and name the
    /// path from the first; such a pattern precedes a `<name>` that takes it.
    pub(crate) pattern: &'static str,
    /// The credential it needs.
    pub(crate) credential: Need,
    /// What it does.
    pub(crate) handler: Handler,
}

pub(super) const fn route(
    method: Method,
    pattern: &'static str,
    credential: Need,
    handler: Handler,
) -> Route {
    Route {
        method,
        pattern,
        credential,
        handler,
    }
}

mod find;
mod table;

pub(crate) use table::ROUTES;

#[cfg(test)]
pub(crate) use find::find;
pub(crate) use find::{Found, find_served};

#[cfg(test)]
mod tests;
