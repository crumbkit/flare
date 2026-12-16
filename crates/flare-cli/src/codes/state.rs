//! The one step that repairs a file of flare's own whose content it does
//! not read.

use super::sign_in::sign_in;
use crumbkit::{Recovery, Then};

/// How a person repairs the saved login, the login labels file or the
/// activity cursors file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateRepair {
    /// A later flare wrote the file.
    Upgrade,
    /// Signing in again replaces the file.
    SignIn,
    /// The server's answer to a sign-in is too long to save, so the same
    /// server would fail the next sign-in too.
    CheckServer,
    /// flare starts the file again once it is gone.
    Delete,
    /// The same for the labels file, whose label a sign-in needs to revoke
    /// the earlier login's token.
    DeleteLabels,
}

impl StateRepair {
    /// The recovery for the file at `path`.
    pub(super) fn recovery(self, path: &str) -> Recovery {
        match self {
            Self::Upgrade => Recovery::hint("upgrade flare to the version that wrote the file"),
            Self::SignIn => sign_in(None),
            Self::CheckServer => Recovery::hint(
                "check that the server runs flare, because its answer to the sign-in is longer than flare's",
            ),
            Self::Delete => Recovery::after(format!("delete {path}"), Then::Retry),
            Self::DeleteLabels => Recovery::after(
                format!(
                    "the earlier login's token stays valid until it expires, unless the person signs in with --label <the earlier label>, so note the label in {path} and delete the file"
                ),
                Then::Retry,
            ),
        }
    }
}
