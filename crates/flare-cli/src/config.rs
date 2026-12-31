//! The config file: `flare serve --config <path>`, else
//! `$XDG_CONFIG_HOME/flare/config.json`, else `~/.config/flare/config.json`.
//!
//! A missing file means a config with no section. A `hosted` section makes
//! `flare serve` serve the hosted site, behind a TLS proxy, and needs exactly
//! one of an `oidc` section with `client_secret_file`, because a host has no
//! Keychain, and a `proxy` section, which trusts the signed token of a single
//! sign-on proxy in front of the site. `flare serve` refuses a config without a
//! `hosted` section, and every command refuses an `oidc` or `proxy` section
//! without one. A `client` section names the server that the share commands
//! call and the token command that gives them its token. The hosted section's
//! `stores` key, which it needs, names the share API's table and bucket. The
//! share API is what a hosted site serves: `creators` limits it, `names` serves
//! and `get_flare` links the reading page's Get Flare link to, and
//! `content_origin` names the second origin that serves uploaded HTML shares.
//! `identity` says whether people are named by email or by username, and
//! `everyone_signed_in` lets an everyone grant under an `anyone` rule open to
//! every signed-in person, `teams` says where the teams come from, and
//! `no_access` says what a person without access to a flare sees. A `brand` key
//! in the hosted section sets the deployment's name, logos, header links and
//! accent colour, as config/brand.rs says. A `log` section with `"metrics":
//! true` turns on the metric lines of docs/metrics.md; they are off without it.
//! Every object refuses unknown keys, a key given twice and a JSON list in
//! its place, as config/object.rs says. A `client_secret` key anywhere is
//! refused, because the secret lives only in the file `client_secret_file`
//! names. A refusal names the key, and no message repeats a value from the
//! file.

use flare_auth_oidc::{Admit, ClientId, ConfigError, Identity, IssuerUrl, OidcConfig, RedirectUri};
use flare_server::PublicOrigin;
use serde::Deserialize;
use serde_json::Value;
use std::net::SocketAddr;
use std::path::PathBuf;

mod admit;
mod brand;
mod client;
mod identity;
mod object;
mod problem;
mod proxy;
mod read;
mod repeated;
mod shape;
mod sharing;
mod sign_in;
mod teams;
#[cfg(test)]
mod tests;
mod usage;

use admit::{AdmitSection, Listed, Section, admit};
pub(crate) use client::{Client, TokenCommand};
use object::Object;
pub(crate) use problem::{OidcKey, Problem};
use proxy::ProxySection;
pub(crate) use read::{load, path};
pub(crate) use sharing::{HostedCreators, NoAccess, Sharing};
pub(crate) use sign_in::SignIn;
pub(crate) use teams::TeamsSource;

/// A parsed config.
#[derive(Debug)]
pub(crate) struct Config {
    /// The hosted site `flare serve` serves, when the file has a `hosted`
    /// section.
    pub(crate) site: Option<Hosted>,
    /// Whether the server writes a metric line for each counted event.
    pub(crate) metrics: bool,
    /// The share commands' server and token command, when the file has a
    /// `client` section.
    pub(crate) client: Option<Client>,
}

/// The hosted site's settings.
#[derive(Debug)]
pub(crate) struct Hosted {
    /// The public origin, such as `https://flare.example.com`.
    pub(crate) origin: PublicOrigin,
    /// The address the plain-HTTP listener binds, which only the proxy
    /// reaches.
    pub(crate) listen: SocketAddr,
    /// How the site signs people in.
    pub(crate) sign_in: SignIn,
    /// The share API's settings.
    pub(crate) sharing: Box<Sharing>,
    /// Who may see the usage page, when `hosted.usage` turns it on.
    pub(crate) usage: Option<Box<flare_server::UsageReaders>>,
    /// The deployment's brand: flare's own without `hosted.brand`.
    pub(crate) brand: Box<flare_server::Brand>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    hosted: Option<Object<HostedSection>>,
    oidc: Option<Object<OidcSection>>,
    proxy: Option<Object<ProxySection>>,
    client: Option<Object<client::ClientSection>>,
    log: Option<Object<LogSection>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogSection {
    #[serde(default)]
    metrics: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostedSection {
    origin: String,
    listen: String,
    stores: Option<flare_aws::HostedConfig>,
    creators: Option<sharing::CreatorsSection>,
    names: Option<std::collections::BTreeMap<String, String>>,
    get_flare: Option<String>,
    content_origin: Option<String>,
    identity: Option<identity::IdentitySection>,
    everyone_signed_in: Option<bool>,
    teams: Option<teams::TeamsSection>,
    usage: Option<usage::UsageSection>,
    admins: Option<usage::AdminsSection>,
    brand: Option<brand::BrandSection>,
    no_access: Option<sharing::NoAccessSection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OidcSection {
    issuer: String,
    client_id: String,
    client_secret_file: Option<String>,
    admit: Object<AdmitSection>,
}

/// Parses a config's text.
///
/// # Errors
///
/// Returns [`Problem::NotJson`], [`Problem::RepeatedKey`] for a key that
/// one object gives twice at any depth, [`Problem::ClientSecret`], or
/// the variant that says what else is wrong.
pub(crate) fn parse(text: &str) -> Result<Config, Problem> {
    repeated::walk(text).map_err(|walked| match walked {
        repeated::Walked::NotJson { line, column } => Problem::NotJson { line, column },
        repeated::Walked::Repeated { key, line } => Problem::RepeatedKey { key, line },
    })?;
    let value: Value = serde_json::from_str(text).map_err(|error| Problem::NotJson {
        line: error.line(),
        column: error.column(),
    })?;
    if holds_client_secret(&value) {
        return Err(Problem::ClientSecret);
    }
    let Object(file) = shape::read::<Object<File>>(value).map_err(Problem::Shape)?;
    let metrics = file.log.is_some_and(|Object(log)| log.metrics);
    let client = file
        .client
        .map(|Object(section)| client::client(section))
        .transpose()
        .map_err(Problem::Client)?;
    let site = match (
        file.hosted.map(|Object(hosted)| hosted),
        file.oidc.map(|Object(oidc)| oidc),
        file.proxy.map(|Object(proxy)| proxy),
    ) {
        (None, None, None) => None,
        (None, Some(_), None) => return Err(Problem::OidcWithoutHosted),
        (None, _, Some(_)) => return Err(Problem::ProxyWithoutHosted),
        (Some(hosted), Some(oidc), None) => Some(self::hosted(hosted, HostedSignIn::Oidc(oidc))?),
        (Some(hosted), None, Some(proxy)) => {
            Some(self::hosted(hosted, HostedSignIn::Proxy(proxy))?)
        }
        (Some(_), oidc, _) => {
            return Err(Problem::SignInSections {
                both: oidc.is_some(),
            });
        }
    };
    Ok(Config {
        site,
        metrics,
        client,
    })
}

/// The sign-in section that a hosted section came with.
enum HostedSignIn {
    Oidc(OidcSection),
    Proxy(ProxySection),
}

/// The secret file's path: absolute, or a refusal that names the key.
fn secret_file(text: &str) -> Result<PathBuf, Problem> {
    let path = PathBuf::from(text);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(Problem::SecretFileNotAbsolute)
    }
}

fn hosted(mut section: HostedSection, sign_in: HostedSignIn) -> Result<Hosted, Problem> {
    let Some(stores) = section.stores.take() else {
        return Err(Problem::NoStores);
    };
    let origin = PublicOrigin::try_from(section.origin.as_str()).map_err(Problem::Origin)?;
    let listen = section
        .listen
        .parse::<SocketAddr>()
        .map_err(|_| Problem::Listen)?;
    let identity = identity::identity(section.identity.as_ref()).map_err(Problem::Identity)?;
    let admit = match &sign_in {
        HostedSignIn::Oidc(oidc) => admit(&oidc.admit.0, Section::Oidc, Listed::Addresses),
        HostedSignIn::Proxy(proxy) => proxy.admit(identity.kind()),
    }
    .map_err(Problem::Admit)?;
    let usage = usage::usage(&section, &admit, identity.kind()).map_err(Problem::Usage)?;
    let brand = Box::new(brand::brand(section.brand.take()).map_err(Problem::Brand)?);
    let sharing = sharing::sharing(
        sharing::Keys {
            stores,
            creators: section.creators,
            names: section.names,
            get_flare: section.get_flare,
            content_origin: section.content_origin,
            origin: &origin,
            everyone_signed_in: section.everyone_signed_in,
            teams: section.teams,
            no_access: section.no_access,
        },
        &admit,
        identity.kind(),
    )
    .map(Box::new)
    .map_err(Problem::Sharing)?;
    let sign_in = match sign_in {
        HostedSignIn::Oidc(oidc_section) => hosted_oidc(&origin, oidc_section, identity, admit)?,
        HostedSignIn::Proxy(proxy) => {
            SignIn::Proxy(proxy::proxy(proxy, identity, admit).map_err(Problem::Proxy)?)
        }
    };
    Ok(Hosted {
        origin,
        listen,
        sign_in,
        sharing,
        usage,
        brand,
    })
}

/// The hosted site's OpenID Connect sign-in, which reads its client secret
/// from a file, admits people as `admit` says and names them as `identity`
/// says.
fn hosted_oidc(
    origin: &PublicOrigin,
    section: OidcSection,
    identity: Identity,
    admit: Admit,
) -> Result<SignIn, Problem> {
    let Some(text) = &section.client_secret_file else {
        return Err(Problem::NoSecretFile);
    };
    let secret_file = secret_file(text)?;
    let redirect = RedirectUri::try_from(origin.redirect_uri().as_str())
        .map_err(oidc_refusal(OidcKey::RedirectUri))?;
    Ok(SignIn::Oidc {
        config: oidc(&section, redirect, identity, admit)?,
        secret_file,
    })
}

/// Whether any object in `value` has a `client_secret` key.
fn holds_client_secret(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.contains_key("client_secret") || map.values().any(holds_client_secret)
        }
        Value::Array(items) => items.iter().any(holds_client_secret),
        _ => false,
    }
}

/// The OpenID Connect settings with the parsed `admit` rule, which judges
/// the verified email under either kind, so its list entries are
/// addresses.
fn oidc(
    section: &OidcSection,
    redirect: RedirectUri,
    identity: Identity,
    admit: Admit,
) -> Result<OidcConfig, Problem> {
    let issuer =
        IssuerUrl::try_from(section.issuer.as_str()).map_err(oidc_refusal(OidcKey::Issuer))?;
    let client =
        ClientId::try_from(section.client_id.as_str()).map_err(oidc_refusal(OidcKey::ClientId))?;
    Ok(OidcConfig::new(issuer, client, redirect, admit).with_identity(identity))
}

/// The refusal of the OpenID Connect value at `key`.
fn oidc_refusal(key: OidcKey) -> impl Fn(ConfigError) -> Problem {
    move |error| Problem::Oidc { key, error }
}
