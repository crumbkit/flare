//! Who may sign in, as which principal, and what each one may reach: the
//! allow-list of emails, or every account of one Google Workspace domain.

use crate::config::ConfigError;
use crate::refusal::SignInRefusal;
use flare_core::{Email, MailDomain, Person, Principal, PrincipalId, Resource, Username};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;

/// What a principal on the allow-list may reach, for read and for write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reach {
    /// Every resource.
    Everything,
    /// Only the resources listed.
    Only(Vec<Resource>),
}

impl Reach {
    /// Whether this reach includes `resource`.
    pub(crate) fn reaches(&self, resource: &Resource) -> bool {
        match self {
            Self::Everything => true,
            Self::Only(resources) => resources.contains(resource),
        }
    }
}

/// One person on the allow-list, named by email or by username.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AllowEntry {
    person: Person,
    principal: PrincipalId,
    reach: Reach,
}

impl AllowEntry {
    /// The person `person`, a verified email or a username, signs in as
    /// `principal` and may reach `reach`.
    #[must_use]
    pub fn new(person: Person, principal: PrincipalId, reach: Reach) -> Self {
        Self {
            person,
            principal,
            reach,
        }
    }

    /// The principal that this person signs in as.
    pub(crate) fn principal(&self) -> &PrincipalId {
        &self.principal
    }

    /// What this person may reach.
    pub(crate) fn reach(&self) -> &Reach {
        &self.reach
    }
}

/// The people who may sign in. Each person and each principal appears once.
/// Its `Debug` output gives only the number of entries. It has no
/// default, because an empty list would admit no one: [`AllowList::new`]
/// is the only way to build one.
#[derive(Clone)]
pub struct AllowList {
    entries: Vec<AllowEntry>,
}

impl AllowList {
    /// Builds the list.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::EmptyAllowList`] when the list names no one,
    /// because then no one could sign in, [`ConfigError::DuplicateEmail`]
    /// when two entries name one person, or
    /// [`ConfigError::DuplicatePrincipal`] when two share one principal.
    pub fn new(entries: Vec<AllowEntry>) -> Result<Self, ConfigError> {
        if entries.is_empty() {
            return Err(ConfigError::EmptyAllowList);
        }
        let mut people = HashSet::new();
        let mut principals = HashSet::new();
        for entry in &entries {
            if !people.insert(&entry.person) {
                return Err(ConfigError::DuplicateEmail);
            }
            if !principals.insert(&entry.principal) {
                return Err(ConfigError::DuplicatePrincipal);
            }
        }
        Ok(Self { entries })
    }

    /// The entry for `person`.
    pub(crate) fn by_person(&self, person: &Person) -> Option<&AllowEntry> {
        self.entries.iter().find(|entry| entry.person == *person)
    }

    /// The entry for the verified `email`.
    pub(crate) fn by_email(&self, email: &Email) -> Option<&AllowEntry> {
        self.entries
            .iter()
            .find(|entry| entry.person.as_email() == Some(email))
    }

    /// The entry for `principal`.
    pub(crate) fn by_principal(&self, principal: &PrincipalId) -> Option<&AllowEntry> {
        self.entries
            .iter()
            .find(|entry| entry.principal == *principal)
    }
}

impl fmt::Debug for AllowList {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AllowList")
            .field("entries", &self.entries.len())
            .finish()
    }
}

/// The longest DNS name, in bytes, without a trailing dot.
const MAX_DOMAIN: usize = 253;
/// The longest DNS label, in bytes.
const MAX_LABEL: usize = 63;

/// A Google Workspace domain, such as `example.com`: a DNS name of at least
/// two labels, held in lower case. Its `Debug` output hides the name.
///
/// Shortcut: only ASCII names are admitted, and no internationalised name
/// is converted to its `xn--` form, because Google sends `hd` in that ASCII
/// form and the crate only compares the two. A deployer configures an
/// internationalised domain by its `xn--` form.
#[derive(Clone, PartialEq, Eq)]
pub struct WorkspaceDomain(MailDomain);

/// Whether `label` is 1 to 63 letters, digits or hyphens that neither
/// starts nor ends with a hyphen.
fn is_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let clean = bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-');
    (1..=MAX_LABEL).contains(&bytes.len())
        && clean
        && bytes.first() != Some(&b'-')
        && bytes.last() != Some(&b'-')
}

impl TryFrom<&str> for WorkspaceDomain {
    type Error = ConfigError;

    /// Admits 1 to 253 ASCII bytes of at least two labels joined by single
    /// dots, and keeps them in lower case.
    fn try_from(text: &str) -> Result<Self, ConfigError> {
        let labels = text.split('.').count();
        if text.len() > MAX_DOMAIN || labels < 2 || !text.split('.').all(is_label) {
            return Err(ConfigError::Domain);
        }
        // Every name that passes the checks above is a mail domain.
        MailDomain::try_from(text)
            .map(Self)
            .map_err(|_| ConfigError::Domain)
    }
}

impl WorkspaceDomain {
    /// The domain in lower case.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Whether a signed `hd` claim names this domain: a JSON string equal
    /// to it without regard to ASCII letter case. Nothing is trimmed, and no
    /// subdomain, parent domain or suffix matches.
    fn is_named_by(&self, hd: &Value) -> bool {
        matches!(hd, Value::String(hd) if hd.eq_ignore_ascii_case(self.as_str()))
    }

    /// Whether `email` is an address of this domain: the part after its
    /// `@` equals the domain. No subdomain, parent domain or suffix
    /// matches.
    fn owns(&self, email: &Email) -> bool {
        email
            .as_str()
            .rsplit_once('@')
            .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(self.as_str()))
    }
}

impl fmt::Debug for WorkspaceDomain {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WorkspaceDomain(<hidden>)")
    }
}

/// Every verified account of one Google Workspace domain may sign in, and
/// each one may reach the same resources.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DomainRule {
    domain: WorkspaceDomain,
    reach: Reach,
}

impl DomainRule {
    /// The accounts whose signed `hd` claim names `domain` sign in as their
    /// email in lower case, and each may reach `reach`.
    #[must_use]
    pub fn new(domain: WorkspaceDomain, reach: Reach) -> Self {
        Self { domain, reach }
    }

    /// What every admitted principal may reach.
    pub(crate) fn reach(&self) -> &Reach {
        &self.reach
    }

    /// The principal of a verified `email` whose ID token carries the `hd`
    /// claim `hd`: its id is the email in lower case, and it carries the
    /// email.
    ///
    /// Shortcut: `hd` is a Google claim, and the rule does not check that
    /// the issuer is Google. With another issuer, the rule trusts that
    /// issuer's `hd`.
    fn principal(&self, email: &str, hd: Option<&Value>) -> Result<Principal, SignInRefusal> {
        let hd = hd.ok_or(SignInRefusal::NoHostedDomain)?;
        if !self.domain.is_named_by(hd) {
            return Err(SignInRefusal::OtherHostedDomain);
        }
        // The email's own domain is not compared: an account of the
        // organisation may have an email in a secondary domain.
        let email = Email::try_from(email).map_err(|_| SignInRefusal::NotAllowed)?;
        let principal = Principal::with_email(email.principal_id(), email);
        Ok(principal.with_admit_domain(Some(self.domain.0.clone())))
    }
}

/// Why the admit rule refuses the owner of a stored session, login code or
/// token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AdmitRefusal {
    /// The `emails` rule names neither the owner nor their address.
    NotListed,
    /// The `domain` rule refuses a credential that the `domain` rule of
    /// another domain admitted.
    OtherDomain,
    /// The `domain` rule refuses a credential that no `domain` rule
    /// admitted, such as one made under an `anyone` rule.
    NoDomain,
}

impl AdmitRefusal {
    /// The cause that the operator's log names for a refusal by the
    /// `domain` rule: `other_domain` or `no_domain`. `None` for any other
    /// refusal.
    #[must_use]
    pub fn domain_cause(self) -> Option<&'static str> {
        match self {
            Self::NotListed => None,
            Self::OtherDomain => Some("other_domain"),
            Self::NoDomain => Some("no_domain"),
        }
    }
}

/// Who may sign in.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Admit {
    /// The emails on the list. Each entry gives its principal and reach,
    /// and the `hd` claim is ignored.
    Emails(AllowList),
    /// Every verified account of one Google Workspace domain, as the signed
    /// `hd` claim of its ID token says. It is meant for the Google issuer.
    Domain(DomainRule),
    /// Every account whose email the provider verified, each signing in
    /// as its own address and reaching the resources given. It lets people
    /// outside the operator's organisation sign in and read the shares
    /// granted to them. This rule does not widen who may create a share,
    /// which is the server's creators setting, except that a creators
    /// setting of `"anyone admitted"` under this rule lets every such
    /// account create shares: with the Google issuer, any Google account.
    Anyone(Reach),
}

impl Admit {
    /// The principal that a verified `email`, with the `hd` claim `hd`,
    /// signs in as. It carries the verified email, in lower case, which
    /// shares are decided by, whatever principal id the rule gives.
    pub(crate) fn principal(
        &self,
        email: &str,
        hd: Option<&Value>,
    ) -> Result<Principal, SignInRefusal> {
        match self {
            Self::Emails(allow) => {
                let email = Email::try_from(email).map_err(|_| SignInRefusal::NotAllowed)?;
                let id = allow
                    .by_email(&email)
                    .map(|entry| entry.principal().clone())
                    .ok_or(SignInRefusal::NotAllowed)?;
                Ok(Principal::with_email(id, email))
            }
            Self::Domain(rule) => rule.principal(email, hd),
            Self::Anyone(_) => {
                let email = Email::try_from(email).map_err(|_| SignInRefusal::NotAllowed)?;
                Ok(Principal::with_email(email.principal_id(), email))
            }
        }
    }

    /// Whether the rule admits the owner of a stored session, login code
    /// or token: `owner`, whose verified email is `email`, and whom the
    /// `domain` rule of `admit_domain` admitted when the credential was
    /// made, if one did. Every request with such a credential asks this.
    ///
    /// Under [`Admit::Emails`] the owner or the email must be on the list.
    /// Under [`Admit::Domain`] the credential must have been made under the
    /// `domain` rule of this rule's domain, because the `hd` claim that
    /// decides a domain sign-in is only in an ID token. A person who leaves
    /// the domain is still admitted, because the credential was made under
    /// this domain's rule. [`Admit::Anyone`] admits every owner.
    ///
    /// # Errors
    ///
    /// Returns the [`AdmitRefusal`] that says why the rule refuses.
    pub fn admits(
        &self,
        owner: &Person,
        email: Option<&Email>,
        admit_domain: Option<&MailDomain>,
    ) -> Result<(), AdmitRefusal> {
        match self {
            Self::Emails(allow) => {
                let listed = allow.by_person(owner).is_some()
                    || email.is_some_and(|email| allow.by_email(email).is_some());
                if listed {
                    Ok(())
                } else {
                    Err(AdmitRefusal::NotListed)
                }
            }
            Self::Domain(rule) => match admit_domain {
                Some(domain) if *domain == rule.domain.0 => Ok(()),
                Some(_) => Err(AdmitRefusal::OtherDomain),
                None => Err(AdmitRefusal::NoDomain),
            },
            Self::Anyone(_) => Ok(()),
        }
    }

    /// The domain that a principal this rule admits carries: the rule's own
    /// under [`Admit::Domain`], and `None` under any other rule.
    fn admitted_domain(&self) -> Option<MailDomain> {
        self.domain().map(|domain| domain.0.clone())
    }

    /// The principal of an address that a proxy's signed token names,
    /// judged from the address alone, because such a token has no `hd`
    /// claim. Under [`Admit::Emails`] it is the list entry's principal,
    /// under [`Admit::Domain`] the address of an address whose domain is the
    /// rule's, and under [`Admit::Anyone`] the address. `None` when the rule
    /// does not admit the address.
    pub(crate) fn principal_of_address(&self, email: Email) -> Option<Principal> {
        let id = match self {
            Self::Emails(allow) => allow.by_email(&email)?.principal().clone(),
            Self::Domain(rule) if rule.domain.owns(&email) => email.principal_id(),
            Self::Domain(_) => return None,
            Self::Anyone(_) => email.principal_id(),
        };
        Some(Principal::with_email(id, email).with_admit_domain(self.admitted_domain()))
    }

    /// The principal of a username that a proxy's signed token names,
    /// beside the email the token marks verified, if any. Under
    /// [`Admit::Emails`] it is the principal of the entry that names the
    /// username, under [`Admit::Domain`] the username's own when the
    /// verified email's domain is the rule's, and under [`Admit::Anyone`]
    /// the username's own. `None` when the rule does not admit the person.
    pub(crate) fn principal_of_username(
        &self,
        username: Username,
        email: Option<Email>,
    ) -> Option<Principal> {
        let person = Person::Username(username);
        let id = match self {
            Self::Emails(allow) => allow.by_person(&person)?.principal().clone(),
            Self::Domain(rule) if email.as_ref().is_some_and(|email| rule.domain.owns(email)) => {
                person.principal_id()
            }
            Self::Domain(_) => return None,
            Self::Anyone(_) => person.principal_id(),
        };
        let principal = Principal::with_person(id, person, email);
        Some(principal.with_admit_domain(self.admitted_domain()))
    }

    /// Whether a principal that [`Admit::principal_of_address`] gave
    /// reaches `resource`: the list entry's reach, or the rule's reach for
    /// an address the rule still admits.
    pub(crate) fn address_reaches(&self, principal: &Principal, resource: &Resource) -> bool {
        match self {
            Self::Emails(allow) => allow
                .by_principal(principal.id())
                .is_some_and(|entry| entry.reach().reaches(resource)),
            Self::Domain(rule) => {
                principal
                    .email()
                    .is_some_and(|email| rule.domain.owns(email))
                    && rule.reach.reaches(resource)
            }
            Self::Anyone(reach) => reach.reaches(resource),
        }
    }

    /// The Google Workspace domain that a domain rule admits, or `None`
    /// for any other rule.
    #[must_use]
    pub fn domain(&self) -> Option<&WorkspaceDomain> {
        match self {
            Self::Emails(_) | Self::Anyone(_) => None,
            Self::Domain(rule) => Some(&rule.domain),
        }
    }

    /// The domain to send as the `hd` parameter of the authorisation
    /// request. Google then offers only that organisation's accounts. A
    /// person can change the parameter, so it admits nobody.
    pub(crate) fn hosted_domain_hint(&self) -> Option<&str> {
        match self {
            Self::Emails(_) | Self::Anyone(_) => None,
            Self::Domain(rule) => Some(rule.domain.as_str()),
        }
    }
}

#[cfg(test)]
mod tests;
