//! The return path of a sign-in: the path on this site that the browser
//! goes back to afterwards. The hosted start refuses a `return_to` that is
//! not one, and the callback's redirect falls back to the home page for a
//! sealed path that is not one. `flare_auth_oidc::ReturnTo` checks only the
//! length, so this check is what stops `/auth/oidc/start` from redirecting
//! to another host.

#[cfg(test)]
mod tests;

/// The longest return path in bytes.
const MAX_RETURN_PATH: usize = 2048;

/// A path on this server to send the browser to after it signs in, such
/// as `/b/name?x=1`. It starts with one `/`, and holds only visible ASCII
/// with no backslash, so it can never name another host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReturnPath(String);

impl ReturnPath {
    /// The path as text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for ReturnPath {
    type Err = ReturnPathError;

    fn from_str(text: &str) -> Result<Self, ReturnPathError> {
        if text.len() > MAX_RETURN_PATH {
            return Err(ReturnPathError::TooLong);
        }
        let on_this_server = text.starts_with('/') && !text.starts_with("//");
        let plain = text
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'\\');
        if on_this_server && plain {
            Ok(Self(text.to_owned()))
        } else {
            Err(ReturnPathError::Malformed)
        }
    }
}
flare_core::try_from_str!(ReturnPath);

/// Why a return path was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub(crate) enum ReturnPathError {
    /// The path is longer than 2,048 bytes.
    #[error("the return path is longer than 2048 bytes")]
    TooLong,
    /// The path is empty, does not start with exactly one `/`, or holds a
    /// space, a control character, a non-ASCII character or a backslash.
    #[error(
        "the return path must start with one slash and hold only visible ASCII without a backslash"
    )]
    Malformed,
}
