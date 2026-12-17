//! A flare server's origin, checked once where flare reads it: from the
//! command line, from `FLARE_BUILD_DEFAULT_SERVER`, from the config's
//! `client.server` and from `login.json`. The rest of the command takes a
//! [`ServerOrigin`], so no unchecked server text reaches a request, the
//! Keychain or a state file.

use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::fmt;

#[cfg(test)]
mod tests;

/// The origin of a flare server: an `https` URL, or an `http` URL on a
/// loopback host, with no path, query or user, as the URL standard
/// serializes an origin, such as `https://flare.example.org`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct ServerOrigin(String);

impl ServerOrigin {
    /// The origin of `server`.
    ///
    /// # Errors
    ///
    /// Returns the reason that `server` is not a flare server's origin.
    pub(crate) fn parse(server: &str) -> Result<Self, &'static str> {
        let url = Url::parse(server).map_err(|_| "it is not a URL")?;
        let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        match url.scheme() {
            "https" => {}
            "http" if loopback => {}
            _ => return Err("flare sends its token only over https"),
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err("it holds a user name or password");
        }
        if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
            return Err("it holds a path, a query or a fragment");
        }
        Ok(Self(url.origin().ascii_serialization()))
    }

    /// The origin as text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ServerOrigin {
    type Error = String;

    /// The origin in a state file. The refusal leaves the text out, because
    /// it may hold a user name, a password or a key.
    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text)
            .map_err(|problem| format!("the saved server is not an origin: {problem}"))
    }
}

/// `server` as a refusal prints it: its scheme and host, with the port, and
/// none of its user name, password, path, query or fragment, which may hold
/// a secret. Text that is no URL with a host prints as "the address".
pub(crate) fn redacted(server: &str) -> String {
    let Ok(url) = Url::parse(server) else {
        return "the address".to_owned();
    };
    let Some(host) = url.host_str() else {
        return "the address".to_owned();
    };
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}

impl From<ServerOrigin> for String {
    fn from(origin: ServerOrigin) -> Self {
        origin.0
    }
}

impl fmt::Display for ServerOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl PartialEq<&str> for ServerOrigin {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}
