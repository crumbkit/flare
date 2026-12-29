//! [`Site`]: the hosted site behind a TLS proxy and its sign-in, and
//! [`PublicOrigin`], the hosted site's one origin.

use crate::auth::Admitted;
use crate::sign_in::{HostedRefusal, HostedSignIn};
use flare_auth_oidc::{Clock as OidcClock, OidcAuthenticator};
use flare_core::Credential;
use std::fmt;
use url::Url;

/// The site a server serves. `H` is the site's sign-in: flare's own OpenID
/// Connect sign-in by default, the proxy sign-in, or an embedding app's own
/// [`HostedSignIn`].
pub enum Site<H = OidcAuthenticator> {
    /// The server behind a TLS-terminating proxy: one plain-HTTP listener
    /// that serves `origin` only, signs people in with `sign_in` alone,
    /// reads only the cookie it names, writes no file and never exits by
    /// itself.
    Hosted {
        /// The one origin the site serves.
        origin: PublicOrigin,
        /// The sign-in.
        sign_in: H,
    },
}

/// The site's home, `/`, which leads a reader to their Inbox. The brand
/// mark links here, and a return path that is missing or refused falls
/// back to it.
pub(crate) const HOME: &str = "/";

impl<H> Site<H> {
    /// The site's sign-in.
    pub(crate) fn hosted_sign_in(&self) -> &H {
        let Self::Hosted { sign_in, .. } = self;
        sign_in
    }

    /// The site's origin.
    pub(crate) fn origin(&self) -> &PublicOrigin {
        let Self::Hosted { origin, .. } = self;
        origin
    }

    /// The OpenID Connect authenticator, when the sign-in is flare's own.
    pub(crate) fn oidc<K: OidcClock>(&self) -> Option<&OidcAuthenticator<K>>
    where
        H: HostedSignIn<K>,
    {
        self.hosted_sign_in().oidc()
    }

    /// Asks the site's sign-in who `credential` names, and why it refused
    /// it. A handler asks `Ctx::signed_in`, which also asks the share API's
    /// admit rule.
    pub(crate) async fn sign_in<K: OidcClock>(
        &self,
        credential: &Credential,
    ) -> Result<Admitted, HostedRefusal>
    where
        H: HostedSignIn<K>,
    {
        Ok(Admitted {
            principal: self.hosted_sign_in().sign_in(credential).await?,
        })
    }
}

impl<H: fmt::Debug> fmt::Debug for Site<H> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Hosted { origin, sign_in } = self;
        formatter
            .debug_struct("Hosted")
            .field("origin", origin)
            .field("sign_in", sign_in)
            .finish()
    }
}

/// Why a public origin was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum OriginError {
    /// The text is not an https URL with a host and nothing after it.
    #[error(
        "the origin must be https://<host> or https://<host>:<port>, with no user, path, query or fragment, not even a trailing slash, and a host that does not end with a dot"
    )]
    NotAnOrigin,
}

/// The one origin a hosted site serves, such as `https://flare.example.com`.
/// It is built with `url::Url`, so the host is lower-cased, an
/// internationalised name is in its ASCII form and port 443 is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicOrigin {
    serialized: String,
    authority: String,
}

impl std::str::FromStr for PublicOrigin {
    type Err = OriginError;

    /// Admits `https://<host>` or `https://<host>:<port>` and nothing more,
    /// with a host that does not end with a dot.
    fn from_str(text: &str) -> Result<Self, OriginError> {
        Self::parse(text, "https")
    }
}
flare_core::try_from_str!(PublicOrigin);

impl PublicOrigin {
    fn parse(text: &str, scheme: &str) -> Result<Self, OriginError> {
        let refused = OriginError::NotAnOrigin;
        let (_, rest) = text.split_once("://").ok_or(refused)?;
        if rest.is_empty() || rest.contains(['/', '?', '#', '\\', '@']) {
            return Err(refused);
        }
        let url = Url::parse(text).map_err(|_| refused)?;
        let plain = url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/";
        if url.scheme() != scheme || !plain {
            return Err(refused);
        }
        // A browser treats `flare.example.com.` and `flare.example.com` as
        // one site for cookies, so a host that ends with a dot would pass
        // the separate-domain check while sharing the site's cookies.
        let host = url
            .host_str()
            .filter(|host| !host.is_empty() && !host.ends_with('.'))
            .ok_or(refused)?;
        let authority = match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        };
        Ok(Self {
            serialized: format!("{scheme}://{authority}"),
            authority,
        })
    }

    /// Admits `http://localhost:<port>` and `http://<name>.localhost:<port>`, for tests that serve a hosted site
    /// without TLS. `flare serve` never enables the `testing` feature, and
    /// no config key reaches this.
    ///
    /// # Errors
    ///
    /// Returns [`OriginError::NotAnOrigin`] for any other text.
    #[cfg(feature = "testing")]
    pub fn loopback_http(text: &str) -> Result<Self, OriginError> {
        let origin = Self::parse(text, "http")?;
        let host = Url::parse(text).map_err(|_| OriginError::NotAnOrigin)?;
        match host.host() {
            Some(url::Host::Domain(name))
                if name == "localhost" || name.ends_with(".localhost") =>
            {
                Ok(origin)
            }
            _ => Err(OriginError::NotAnOrigin),
        }
    }

    /// The origin, such as `https://flare.example.com`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.serialized
    }

    /// What a request's Host header must be: the host, and the port when
    /// it is not the scheme's default.
    #[must_use]
    pub fn authority(&self) -> &str {
        &self.authority
    }

    /// Whether `self` and `other` are on separate domains: their hosts
    /// differ, on any port, and neither host ends with `.` followed by the
    /// other. Two sibling names under one registrable domain, such as
    /// `a.example.com` and `b.example.com`, still pass, because telling
    /// them apart needs the Public Suffix List.
    #[must_use]
    pub fn is_separate_domain_from(&self, other: &Self) -> bool {
        let under = |inner: &str, outer: &str| {
            inner
                .strip_suffix(outer)
                .is_some_and(|rest| rest.ends_with('.'))
        };
        let (mine, theirs) = (self.host(), other.host());
        mine != theirs && !under(mine, theirs) && !under(theirs, mine)
    }

    /// The host without its port. A domain or IPv4 host holds no `:`, and
    /// an IPv6 host ends with `]`, so a port follows the last `:` only when
    /// the authority does not end with `]`.
    fn host(&self) -> &str {
        if self.authority.ends_with(']') {
            return &self.authority;
        }
        self.authority
            .rsplit_once(':')
            .map_or(self.authority.as_str(), |(host, _)| host)
    }

    /// The redirect URI to register with the provider:
    /// `<origin>/auth/oidc/callback`.
    #[must_use]
    pub fn redirect_uri(&self) -> String {
        format!("{}/auth/oidc/callback", self.serialized)
    }
}

#[cfg(test)]
mod tests;
