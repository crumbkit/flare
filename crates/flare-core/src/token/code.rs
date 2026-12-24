//! Login codes: the one-use code that a signed-in browser hands to the
//! CLI, and what it gave once it was used.

use super::{CODE_LIFE, Digest};
use crate::email::Email;
use crate::person::Person;
use crate::share::HiddenPrincipal;
use crate::teams::MailDomain;
use crate::time::Timestamp;
use std::fmt;

/// A one-use login code that a signed-in browser hands to the CLI.
#[derive(Clone, PartialEq, Eq)]
pub struct LoginCode {
    digest: Digest,
    owner: Person,
    email: Option<Email>,
    admit_domain: Option<MailDomain>,
    port: u16,
    expires: Timestamp,
}

impl LoginCode {
    /// A code of `owner` for the CLI listening on `port`, issued at
    /// `issued` and expiring [`CODE_LIFE`] seconds later.
    #[must_use]
    pub fn new(digest: Digest, owner: Person, port: u16, issued: Timestamp) -> Self {
        Self {
            digest,
            owner,
            email: None,
            admit_domain: None,
            port,
            expires: Timestamp::from_secs(issued.as_secs().saturating_add(CODE_LIFE)),
        }
    }

    /// The same code, keeping `email`, the address the owner's sign-in
    /// verified, beside an owner named by username. An owner named by an
    /// address keeps only that address, so `email` is then ignored.
    #[must_use]
    pub fn with_email(mut self, email: Option<Email>) -> Self {
        self.email = email.filter(|_| self.owner.as_email().is_none());
        self
    }

    /// The same code, made by a sign-in that the `domain` rule of `domain`
    /// admitted, or that no `domain` rule admitted when it is `None`.
    #[must_use]
    pub fn with_admit_domain(mut self, domain: Option<MailDomain>) -> Self {
        self.admit_domain = domain;
        self
    }

    /// The Google Workspace domain whose `domain` rule admitted the sign-in
    /// that made the code, if one did.
    #[must_use]
    pub fn admit_domain(&self) -> Option<&MailDomain> {
        self.admit_domain.as_ref()
    }

    /// The digest of the code.
    #[must_use]
    pub fn digest(&self) -> &Digest {
        &self.digest
    }

    /// The person the code signs in.
    #[must_use]
    pub fn owner(&self) -> &Person {
        &self.owner
    }

    /// The email address kept beside the owner, as [`StoredToken::email`](crate::StoredToken::email)
    /// answers it.
    #[must_use]
    pub fn email(&self) -> Option<&Email> {
        self.email.as_ref().or_else(|| self.owner.as_email())
    }

    /// The CLI's loopback port.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// When the code stops working.
    #[must_use]
    pub fn expires(&self) -> Timestamp {
        self.expires
    }

    /// Whether the code is before its expiry at `now`.
    #[must_use]
    pub fn is_live(&self, now: Timestamp) -> bool {
        now < self.expires
    }

    /// What a successful use of the code answers.
    #[must_use]
    pub fn used(&self) -> UsedCode {
        UsedCode {
            owner: self.owner.clone(),
            email: self.email().cloned(),
            admit_domain: self.admit_domain.clone(),
            port: self.port,
        }
    }
}

impl fmt::Debug for LoginCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LoginCode")
            .field("owner", &HiddenPrincipal)
            .field("port", &self.port)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

/// What a login code gave once it was used: the person it signs in and the
/// port it was issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UsedCode {
    /// The person the code signs in.
    pub owner: Person,
    /// The email address the owner's sign-in verified, if any.
    pub email: Option<Email>,
    /// The Google Workspace domain whose `domain` rule admitted the sign-in
    /// that made the code, if one did.
    pub admit_domain: Option<MailDomain>,
    /// The CLI's loopback port the code was issued for.
    pub port: u16,
}

impl UsedCode {
    /// What a used code of `owner`, issued for `port`, gave. An owner
    /// named by an address has that address as its email.
    #[must_use]
    pub fn new(owner: Person, port: u16) -> Self {
        let email = owner.as_email().cloned();
        Self {
            owner,
            email,
            admit_domain: None,
            port,
        }
    }

    /// The same answer, with `email` kept beside an owner named by
    /// username.
    #[must_use]
    pub fn with_email(mut self, email: Option<Email>) -> Self {
        if self.owner.as_email().is_none() {
            self.email = email;
        }
        self
    }

    /// The same answer, from a code that the `domain` rule of `domain`
    /// admitted, or that no `domain` rule admitted when it is `None`.
    #[must_use]
    pub fn with_admit_domain(mut self, domain: Option<MailDomain>) -> Self {
        self.admit_domain = domain;
        self
    }
}

/// The mark that one use of a login code wrote on it: a value that the
/// store chose, which no other use of the code writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendMark(String);

impl SpendMark {
    /// The mark that a store spells as `text`.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The mark as the store spells it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A login code that one use spent: the code's digest and the mark that
/// use wrote. [`TokenStore::create`](crate::TokenStore::create) writes a
/// token only while the code item still holds this mark, so a code that an
/// operator's sign-out deleted buys no token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpentCode {
    digest: Digest,
    mark: SpendMark,
}

impl SpentCode {
    /// The code with `digest`, spent by the use that wrote `mark`.
    #[must_use]
    pub fn new(digest: Digest, mark: SpendMark) -> Self {
        Self { digest, mark }
    }

    /// The digest of the code.
    #[must_use]
    pub fn digest(&self) -> &Digest {
        &self.digest
    }

    /// The mark that the use wrote.
    #[must_use]
    pub fn mark(&self) -> &SpendMark {
        &self.mark
    }
}
