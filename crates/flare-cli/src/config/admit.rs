//! The `admit` rule of the `oidc` and `proxy` sections: a list of emails,
//! one domain, or anyone.

use flare_auth_oidc::{Admit, AllowEntry, AllowList, DomainRule, WorkspaceDomain};
use flare_core::{IdentityKind, PrincipalId};
use serde::Deserialize;

/// The `admit` key as written. It is one struct, so that serde names a key
/// it does not know, such as the `reach` key of an older config, and
/// [`admit`] then checks that exactly one rule is given.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AdmitSection {
    emails: Option<Vec<EmailSection>>,
    domain: Option<String>,
    anyone: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmailSection {
    email: String,
    principal: String,
}

impl AdmitSection {
    /// Whether the rule admits anyone. An `anyone` key of false admits no
    /// one: [`admit`] refuses it, naming the rule.
    pub(super) fn is_anyone(&self) -> bool {
        matches!(
            (&self.emails, &self.domain, self.anyone),
            (None, None, Some(true))
        )
    }
}

/// The rule that `section`, the `admit` key of the section `key` names,
/// gives. Each list entry's `email` names a person of `kind`: an address
/// under the email kind, a username under the username kind.
///
/// # Errors
///
/// Returns the problem.
pub(super) fn admit(section: AdmitSection, key: &str, kind: IdentityKind) -> Result<Admit, String> {
    Ok(match (section.emails, section.domain, section.anyone) {
        (Some(list), None, None) => {
            let mut entries = Vec::new();
            for entry in list {
                let person = kind
                    .person(entry.email.as_str())
                    .map_err(|error| error.to_string())?;
                let principal = PrincipalId::try_from(entry.principal.as_str())
                    .map_err(|error| format!("a principal is not valid: {error}"))?;
                entries.push(AllowEntry::new(person, principal));
            }
            Admit::Emails(AllowList::new(entries).map_err(|error| error.to_string())?)
        }
        (None, Some(domain), None) => {
            let domain =
                WorkspaceDomain::try_from(domain.as_str()).map_err(|error| error.to_string())?;
            Admit::Domain(DomainRule::new(domain))
        }
        (None, None, Some(true)) => Admit::Anyone,
        (None, None, Some(false)) => {
            return Err(format!(
                "{key}.admit.anyone must be true; to admit fewer people, list emails or a domain"
            ));
        }
        _ => {
            return Err(format!(
                "{key}.admit must hold exactly one of emails, domain or anyone"
            ));
        }
    })
}
