//! The `admit` rule of the `oidc` and `proxy` sections: a list of the
//! people it admits, one domain, or anyone. The list is `emails`, which
//! holds addresses, or `usernames`, which holds usernames and only a proxy
//! site under `hosted.identity`'s `username_claim` takes. Both lists build
//! the same [`Admit::Emails`] allow-list.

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
    usernames: Option<Vec<UsernameSection>>,
    domain: Option<String>,
    anyone: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmailSection {
    email: String,
    principal: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsernameSection {
    username: String,
    principal: String,
}

/// The section that holds an `admit` rule.
#[derive(Clone, Copy)]
pub(super) enum Section {
    /// flare's own OpenID Connect sign-in.
    Oidc,
    /// A single sign-on proxy's signed token.
    Proxy,
}

impl Section {
    fn key(self) -> &'static str {
        match self {
            Self::Oidc => "oidc",
            Self::Proxy => "proxy",
        }
    }
}

/// Which list a section's `admit` rule takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Listed {
    /// `emails`, a list of addresses.
    Addresses,
    /// `usernames`, a list of usernames.
    Usernames,
}

impl From<IdentityKind> for Listed {
    fn from(kind: IdentityKind) -> Self {
        match kind {
            IdentityKind::Email => Self::Addresses,
            IdentityKind::Username => Self::Usernames,
        }
    }
}

impl Listed {
    fn list(self) -> &'static str {
        match self {
            Self::Addresses => "emails",
            Self::Usernames => "usernames",
        }
    }

    fn kind(self) -> IdentityKind {
        match self {
            Self::Addresses => IdentityKind::Email,
            Self::Usernames => IdentityKind::Username,
        }
    }
}

impl AdmitSection {
    /// Whether the rule admits anyone. An `anyone` key of false admits no
    /// one: [`admit`] refuses it, naming the rule.
    pub(super) fn is_anyone(&self) -> bool {
        matches!(
            (&self.emails, &self.usernames, &self.domain, self.anyone),
            (None, None, None, Some(true))
        )
    }
}

/// The refusal of the list that `section` does not take when it takes
/// `listed`, naming the list to use.
fn other_list(section: Section, listed: Listed) -> String {
    match (section, listed) {
        (Section::Oidc, _) => "oidc.admit.usernames is refused, because flare's own sign-in admits people by their verified address; list addresses under oidc.admit.emails".to_owned(),
        (Section::Proxy, Listed::Usernames) => r#"proxy.admit.emails lists addresses, but hosted.identity names people by username; list them under proxy.admit.usernames, each as {"username", "principal"}"#.to_owned(),
        (Section::Proxy, Listed::Addresses) => "proxy.admit.usernames needs hosted.identity's username_claim; list addresses under proxy.admit.emails".to_owned(),
    }
}

/// The rule that `admit`, the `admit` key of `section`, gives, where the
/// section takes the list `listed`. Each problem names its key.
///
/// # Errors
///
/// Returns the problem.
pub(super) fn admit(
    admit: AdmitSection,
    section: Section,
    listed: Listed,
) -> Result<Admit, String> {
    let key = section.key();
    let given = [
        admit.emails.is_some(),
        admit.usernames.is_some(),
        admit.domain.is_some(),
        admit.anyone.is_some(),
    ];
    if given.iter().filter(|given| **given).count() != 1 {
        return Err(format!(
            "{key}.admit must hold exactly one of {}, domain or anyone",
            listed.list()
        ));
    }
    let entries = match (admit.emails, admit.usernames, listed) {
        (Some(list), None, Listed::Addresses) => Some(
            list.into_iter()
                .map(|entry| (entry.email, entry.principal))
                .collect::<Vec<_>>(),
        ),
        (None, Some(list), Listed::Usernames) => Some(
            list.into_iter()
                .map(|entry| (entry.username, entry.principal))
                .collect(),
        ),
        (None, None, _) => None,
        _ => return Err(other_list(section, listed)),
    };
    if let Some(entries) = entries {
        let list = format!("{key}.admit.{}", listed.list());
        return allow_list(entries, listed.kind())
            .map(Admit::Emails)
            .map_err(|problem| format!("{list}: {problem}"));
    }
    Ok(match (admit.domain, admit.anyone) {
        (Some(domain), _) => {
            let domain = WorkspaceDomain::try_from(domain.as_str())
                .map_err(|error| format!("{key}.admit.domain: {error}"))?;
            Admit::Domain(DomainRule::new(domain))
        }
        (None, Some(true)) => Admit::Anyone,
        (None, _) => {
            return Err(format!(
                "{key}.admit.anyone must be true; to admit fewer people, list {} or a domain",
                listed.list()
            ));
        }
    })
}

/// The allow-list of `entries`, each a person of `kind` and a principal.
fn allow_list(entries: Vec<(String, String)>, kind: IdentityKind) -> Result<AllowList, String> {
    let mut allowed = Vec::new();
    for (person, principal) in entries {
        let person = kind
            .person(person.as_str())
            .map_err(|error| error.to_string())?;
        let principal = PrincipalId::try_from(principal.as_str())
            .map_err(|error| format!("a principal is not valid: {error}"))?;
        allowed.push(AllowEntry::new(person, principal));
    }
    AllowList::new(allowed).map_err(|error| error.to_string())
}
