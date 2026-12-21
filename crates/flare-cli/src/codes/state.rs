//! The one step that repairs a file of flare's own whose content it does
//! not read.

use super::sign_in::sign_in;
use crumbkit::help::quote;
use crumbkit::{Recovery, Then};

/// How a person repairs the saved login, the login labels file or the
/// activity cursors file.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    DeleteLabels {
        /// The origin of the server that the login was for.
        server: String,
    },
}

impl StateRepair {
    /// The recovery for the file at `path`.
    pub(super) fn recovery(&self, path: &str) -> Recovery {
        match self {
            Self::Upgrade => Recovery::hint("upgrade flare to the version that wrote the file"),
            Self::SignIn => sign_in(None),
            Self::CheckServer => Recovery::hint(
                "ask the server's operator whether it runs flare; its answer to the sign-in is longer than a flare server's",
            ),
            Self::Delete => Recovery::after(format!("delete {path}"), Then::Retry),
            Self::DeleteLabels { server } => Recovery::hint(format!(
                "write down the label of every server that {path} lists; then delete the file; then run `flare login <server> --label <its noted label>` once for each of those servers, and last for {}; a server you skip keeps its earlier token, which stays valid until it expires",
                quote(server)
            )),
        }
    }
}
