//! Why a config's text was refused: one variant for each refusal that
//! config.rs makes itself, one for the brand's value checks, and one for
//! each section that words its own refusals.

use super::brand::BrandRefusal;
use flare_auth_oidc::ConfigError;
use flare_server::OriginError;

/// Why a config's text was refused.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Problem {
    /// The text is not JSON.
    #[error("it is not JSON (line {line}, column {column})")]
    NotJson {
        /// The line, counted from 1.
        line: usize,
        /// The column, counted from 1.
        column: usize,
    },
    /// The file holds a `client_secret` key, at any depth.
    #[error(
        "it holds a client_secret key; remove it and keep the secret in the file that oidc.client_secret_file names"
    )]
    ClientSecret,
    /// One object gives a key twice. The message names the key's place
    /// and the line of the second key, and neither value.
    #[error(
        "it gives the key {key} twice, the second time on line {line}; keep one of them, because flare would otherwise use only the last"
    )]
    RepeatedKey {
        /// The key's place, such as `oidc.admit`.
        key: String,
        /// The line of the second key, counted from 1.
        line: usize,
    },
    /// The file does not have the shape of a flare config, such as an
    /// unknown key or a value of the wrong type, worded by config/shape.rs.
    #[error("{0}")]
    Shape(String),
    /// An `oidc` section without a `hosted` section.
    #[error(
        "the oidc section signs people in to a hosted site, and this config has no hosted section: delete the oidc section, or add a hosted section"
    )]
    OidcWithoutHosted,
    /// A `proxy` section without a `hosted` section.
    #[error(
        "a proxy section needs a hosted section, because only the hosted site signs people in through a proxy"
    )]
    ProxyWithoutHosted,
    /// A `hosted` section with both an `oidc` and a `proxy` section, or
    /// with neither.
    #[error(
        "a hosted section takes exactly one of oidc and proxy, and this file has {}",
        if *both { "both" } else { "neither" }
    )]
    SignInSections {
        /// Whether the file has both, rather than neither.
        both: bool,
    },
    /// A `hosted` section without `stores`.
    #[error("{}", super::sharing::NO_STORES)]
    NoStores,
    /// `hosted.origin` is not a public origin.
    #[error("hosted.origin is not valid: {0}")]
    Origin(OriginError),
    /// `hosted.listen` is not an IP address and a port.
    #[error("hosted.listen must be an IP address and a port, such as 0.0.0.0:8080 or [::]:8080")]
    Listen,
    /// A hosted `oidc` section without `client_secret_file`.
    #[error(
        "a hosted section needs oidc.client_secret_file, the absolute path of the file that holds the client secret, because a host has no Keychain"
    )]
    NoSecretFile,
    /// `oidc.client_secret_file` is not an absolute path.
    #[error("oidc.client_secret_file must be an absolute path")]
    SecretFileNotAbsolute,
    /// A value of the OpenID Connect sign-in that its type refuses.
    #[error("{error}")]
    Oidc {
        /// The value that was refused.
        key: OidcKey,
        /// Why.
        error: ConfigError,
    },
    /// A value of `hosted.brand` that its type refuses.
    #[error(transparent)]
    Brand(BrandRefusal),
    /// A refusal of `hosted.identity`.
    #[error("{0}")]
    Identity(String),
    /// A refusal of the `admit` rule of `oidc` or `proxy`.
    #[error("{0}")]
    Admit(String),
    /// A refusal of the `proxy` section's other keys.
    #[error("{0}")]
    Proxy(String),
    /// A refusal of `hosted.usage` or `hosted.admins`.
    #[error("{0}")]
    Usage(String),
    /// A refusal of the share API's keys of the hosted section, such as
    /// `hosted.creators`, `hosted.teams` or `hosted.content_origin`.
    #[error("{0}")]
    Sharing(String),
    /// A refusal of the `client` section.
    #[error("{0}")]
    Client(String),
}

/// A value of the OpenID Connect sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OidcKey {
    /// `oidc.issuer`.
    Issuer,
    /// `oidc.client_id`.
    ClientId,
    /// The redirect URI, which `hosted.origin` gives.
    RedirectUri,
}
