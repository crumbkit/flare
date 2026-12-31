//! The `proxy` section: the hosted site signs people in with the signed
//! token that a single sign-on proxy in front of it sets as a cookie. It
//! holds no secret. A refusal names the key.

use super::admit::{AdmitSection, Listed, Section, admit};
use super::object::Object;
use flare_auth_oidc::{
    Admit, Audience, CookieName, Identity, IdentityClaim, KeySetUrl, ProxyAlgorithm,
    ProxyAlgorithms, ProxyConfig, ProxyIssuer, ProxyLink,
};
use flare_core::IdentityKind;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProxySection {
    issuer: String,
    audience: String,
    jwks_url: String,
    cookie: String,
    algorithms: Vec<String>,
    identity_claim: Option<String>,
    admit: Object<AdmitSection>,
    sign_in_url: Option<String>,
    sign_out_url: Option<String>,
}

impl ProxySection {
    /// The admit rule, which lists people of `kind`.
    pub(super) fn admit(&self, kind: IdentityKind) -> Result<Admit, String> {
        admit(&self.admit.0, Section::Proxy, Listed::from(kind))
    }
}

/// `result` with its error prefixed by the key it is for.
fn at<T, E: std::fmt::Display>(key: &str, result: Result<T, E>) -> Result<T, String> {
    result.map_err(|error| format!("proxy.{key} is not valid: {error}"))
}

/// The proxy sign-in's settings from the section and its parsed `admit`
/// rule, naming people as `identity` says. Under the username kind the
/// admit rule lists `usernames`, and under the email kind `emails`.
///
/// # Errors
///
/// Returns the problem, naming the key.
pub(super) fn proxy(
    section: ProxySection,
    identity: Identity,
    admit: Admit,
) -> Result<ProxyConfig, String> {
    if matches!(identity, Identity::Username(_)) && section.identity_claim.is_some() {
        return Err(
            "proxy.identity_claim cannot be set beside hosted.identity's username_claim, which names the claim that holds the username"
                .to_owned(),
        );
    }
    let listed = section
        .algorithms
        .iter()
        .map(|name| ProxyAlgorithm::try_from(name.as_str()))
        .collect::<Result<Vec<_>, _>>();
    let algorithms = at(
        "algorithms",
        listed.and_then(|listed| ProxyAlgorithms::new(&listed)),
    )?;
    let mut config = ProxyConfig::new(
        at("issuer", ProxyIssuer::try_from(section.issuer.as_str()))?,
        at("audience", Audience::try_from(section.audience.as_str()))?,
        at("jwks_url", KeySetUrl::try_from(section.jwks_url.as_str()))?,
        at("cookie", CookieName::try_from(section.cookie.as_str()))?,
        algorithms,
        admit,
    );
    if let Some(claim) = &section.identity_claim {
        config = config.with_identity_claim(at(
            "identity_claim",
            IdentityClaim::try_from(claim.as_str()),
        )?);
    }
    config = config.with_identity(identity);
    if let Some(link) = &section.sign_in_url {
        config = config.with_sign_in_url(at("sign_in_url", ProxyLink::try_from(link.as_str()))?);
    }
    if let Some(link) = &section.sign_out_url {
        config = config.with_sign_out_url(at("sign_out_url", ProxyLink::try_from(link.as_str()))?);
    }
    Ok(config)
}

#[cfg(test)]
mod tests;
