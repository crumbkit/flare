//! flare's state home, under which the saved login, the labels file and
//! the cursors file live, and the words of the refusals that name it.

use crate::codes::Failed;
use crate::env::{Snapshot, Var};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// The state home: `XDG_STATE_HOME`, else `~/.local/state`.
///
/// # Errors
///
/// Returns [`Failed::StateUnusable`] when neither is an absolute path.
pub(crate) fn state_home(env: &Snapshot) -> Result<PathBuf, Failed> {
    home_of(env.get(Var::XdgStateHome), env.get(Var::Home)).map_err(|error| state_unusable(&error))
}

/// [`Failed::StateUnusable`] for `error`, with the path it names.
pub(crate) fn state_unusable(error: &StateError) -> Failed {
    Failed::StateUnusable {
        path: error.path().map(|path| path.display().to_string()),
        problem: error.to_string(),
    }
}

/// The state home: `xdg_state_home` when it is an absolute path, and
/// `<home>/.local/state` otherwise. The caller passes the values of
/// `XDG_STATE_HOME` and `HOME` from its environment snapshot.
///
/// # Errors
///
/// Returns [`StateError::NoStateHome`] when neither gives an absolute path.
fn home_of(xdg_state_home: Option<&OsStr>, home: Option<&OsStr>) -> Result<PathBuf, StateError> {
    if let Some(xdg) = absolute(xdg_state_home) {
        return Ok(xdg.to_owned());
    }
    absolute(home)
        .map(|home| home.join(".local/state"))
        .ok_or(StateError::NoStateHome)
}

fn absolute(value: Option<&OsStr>) -> Option<&Path> {
    value.map(Path::new).filter(|path| path.is_absolute())
}

/// Why the state home or a state file could not be used.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StateError {
    /// Neither `XDG_STATE_HOME` nor `HOME` is an absolute path.
    #[error("neither XDG_STATE_HOME nor HOME is an absolute path, so flare has no state directory")]
    NoStateHome,
    /// The file has a version newer than this flare knows (DUR-3).
    #[error("{} has version {version}, which this flare cannot read; upgrade flare", path.display())]
    Newer {
        /// The file.
        path: PathBuf,
        /// The file's version.
        version: u64,
    },
}

impl StateError {
    /// The file the error names, or `None` for an error that names no path.
    fn path(&self) -> Option<&Path> {
        match self {
            Self::Newer { path, .. } => Some(path),
            Self::NoStateHome => None,
        }
    }
}
