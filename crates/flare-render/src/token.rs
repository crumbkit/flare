//! The token that a form of the server carries (BASE-24). This file is the
//! only one in the crate's source that calls `expose_secret`.

use secrecy::{ExposeSecret, SecretString};

/// The token that a form of the server carries, such as the sealed token of
/// a `/cli/login` confirmation page. The server issues it and checks it when
/// the form is posted. Its `Debug` output is a placeholder.
#[derive(Debug, Clone)]
pub struct FormToken(SecretString);

impl FormToken {
    /// Wraps the token text that the server issued.
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(SecretString::from(token.into()))
    }
}

impl ExposeSecret<str> for FormToken {
    /// The token text, for the server to look up.
    fn expose_secret(&self) -> &str {
        self.0.expose_secret()
    }
}

#[cfg(test)]
mod tests;
