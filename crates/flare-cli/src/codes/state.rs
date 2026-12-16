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
    /// flare starts the file again once it is gone.
    Delete,
}

impl StateRepair {
    /// The recovery for the file at `path`.
    pub(super) fn recovery(self, path: &str) -> Recovery {
        match self {
            Self::Upgrade => Recovery::hint("upgrade flare to the version that wrote the file"),
            Self::SignIn => sign_in(None),
            Self::Delete => Recovery::after(format!("delete {path}"), Then::Retry),
        }
    }
}
