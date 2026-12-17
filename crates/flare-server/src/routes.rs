//! The route table of the launch host and the hosted site: one static
//! array, so the tests can walk it and see that no GET route writes and
//! that no writing route serves the hosted site. Each route names the
//! sites that serve it. The local sign-in host's two routes are in
//! `handlers/oidc.rs`.

use crate::handlers::ApiRoute;
use crate::site::SiteKind;
use flare_core::{Access, Credential};
use http::Method;

/// Whether `path` is one of the share API's, whose refusals are all
/// problem documents with an [`ApiCode`](flare_contract::ApiCode).
pub(crate) fn is_api(path: &str) -> bool {
    path.starts_with("/api/")
}

/// The sites that serve a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sites {
    /// The local site's launch host only.
    Local,
    /// The hosted site only.
    Hosted,
    /// Both.
    Both,
}

impl Sites {
    /// Whether `site` serves a route with these sites.
    pub(crate) fn serves(self, site: SiteKind) -> bool {
        matches!(
            (self, site),
            (Self::Both, _) | (Self::Local, SiteKind::Local) | (Self::Hosted, SiteKind::Hosted)
        )
    }
}

/// The credential a route needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// None: the route is open.
    Nothing,
    /// A bearer token or a session.
    Credential,
    /// A session cookie; a bearer token is refused.
    Session,
    /// The bearer token; a session is refused.
    Bearer,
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
    Launch,
    Finish,
    Style,
    Asset,
    Appearance,
    Read,
    Ask,
    Compare,
    Root,
    Index,
    Inbox,
    Mine,
    Usage,
    Page,
    Binding,
    Edit,
    Codes,
    Probe,
    OidcStart,
    OidcCallback,
    Api(ApiRoute),
}

#[cfg(test)]
impl Handler {
    /// Whether the handler writes a record, a page or a binding.
    pub(crate) fn writes(self) -> bool {
        self == Self::Edit
    }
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
    /// The access its handler asks `authorize` for, on each resource it
    /// reads or writes.
    pub(crate) access: Option<Access>,
    /// What it does.
    pub(crate) handler: Handler,
    /// The sites that serve it.
    pub(crate) sites: Sites,
}

pub(super) const fn route(
    method: Method,
    pattern: &'static str,
    (credential, access): (Need, Option<Access>),
    handler: Handler,
    sites: Sites,
) -> Route {
    Route {
        method,
        pattern,
        credential,
        access,
        handler,
        sites,
    }
}

mod find;
mod table;

pub(crate) use table::ROUTES;

#[cfg(test)]
pub(crate) use find::find;
pub(crate) use find::{Found, find_served, listed};

#[cfg(test)]
mod tests;
