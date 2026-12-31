//! `hosted.identity`: how the hosted site names people. `"email"`, the
//! default, names each person by their verified email. `{"username_claim":
//! "<claim>"}` names each person by the username in that claim of the
//! sign-in's token, and keeps the verified email beside it when there is
//! one. Every grant, team and token of the deployment uses the same kind.

use super::object::Object;
use flare_auth_oidc::{Identity, IdentityClaim};
use serde::Deserialize;
use serde::de::IgnoredAny;

/// `hosted.identity` as the file gives it. Any other value is kept as
/// [`IdentitySection::Other`], so the refusal names the key in flare's own
/// words and repeats no value.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum IdentitySection {
    /// `"email"`.
    Email(EmailWord),
    /// `{"username_claim": "<claim>"}`.
    Claim(Object<ClaimSection>),
    /// Anything else.
    Other(IgnoredAny),
}

/// The word `"email"`.
#[derive(Deserialize)]
pub(super) enum EmailWord {
    #[serde(rename = "email")]
    Email,
}

/// `{"username_claim": "<claim>"}`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ClaimSection {
    username_claim: String,
}

/// The kind that `section`, the `hosted.identity` key, names.
///
/// # Errors
///
/// Returns the problem, naming the key.
pub(super) fn identity(section: Option<&IdentitySection>) -> Result<Identity, String> {
    let bad = || {
        "hosted.identity must be \"email\" or {\"username_claim\": \"<claim>\"}, where the claim is 1 to 64 letters, digits, dots, hyphens, underscores or colons"
            .to_owned()
    };
    match section {
        None | Some(IdentitySection::Email(EmailWord::Email)) => Ok(Identity::Email),
        Some(IdentitySection::Claim(Object(claim))) => {
            IdentityClaim::try_from(claim.username_claim.as_str())
                .map(Identity::Username)
                .map_err(|_| bad())
        }
        Some(IdentitySection::Other(_)) => Err(bad()),
    }
}

#[cfg(test)]
mod tests;
