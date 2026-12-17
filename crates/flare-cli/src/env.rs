//! The environment snapshot: the variables and the working directory,
//! read once when the command starts (BASE-6). Every other module reads
//! them from here, and reads only the variables that [`Var`] names, which
//! docs/environment.md lists.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// A variable that the command reads. docs/environment.md lists each one
/// with its purpose, its form, and what happens when it is unset, empty or
/// not usable, and a test checks that the page names every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Var {
    /// `FLARE_BOARD`: the board program.
    Board,
    /// `FLARE_KEYCHAIN`: the program that stores the CLI token.
    Keychain,
    /// `FLARE_OPENER`: the program that opens a page in the browser.
    Opener,
    /// `HOME`: the home folder.
    Home,
    /// `PATH`: the folders searched for `board` and `xdg-open`.
    Path,
    /// `USER`: the name in the local principal `local:<name>`.
    User,
    /// `XDG_CONFIG_HOME`: the folder that holds `flare/config.json`.
    XdgConfigHome,
    /// `XDG_STATE_HOME`: the folder that holds flare's state.
    XdgStateHome,
}

impl Var {
    /// Every variable, in the order of docs/environment.md.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 8] = [
        Self::Board,
        Self::Keychain,
        Self::Opener,
        Self::Home,
        Self::Path,
        Self::User,
        Self::XdgConfigHome,
        Self::XdgStateHome,
    ];

    /// The variable's name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Board => "FLARE_BOARD",
            Self::Keychain => "FLARE_KEYCHAIN",
            Self::Opener => "FLARE_OPENER",
            Self::Home => "HOME",
            Self::Path => "PATH",
            Self::User => "USER",
            Self::XdgConfigHome => "XDG_CONFIG_HOME",
            Self::XdgStateHome => "XDG_STATE_HOME",
        }
    }
}

/// The environment as the command found it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot {
    vars: HashMap<OsString, OsString>,
    current_dir: Option<PathBuf>,
}

impl Snapshot {
    /// Reads the process's environment and working directory.
    pub(crate) fn capture() -> Self {
        #[expect(
            clippy::disallowed_methods,
            reason = "the entry point captures the environment once (BASE-6)"
        )]
        let vars = std::env::vars_os().collect();
        #[expect(
            clippy::disallowed_methods,
            reason = "the entry point captures the working directory once (BASE-6)"
        )]
        let current_dir = std::env::current_dir().ok();
        Self { vars, current_dir }
    }

    /// A snapshot that holds only `name`, set to `value`, for unit tests.
    #[cfg(test)]
    pub(crate) fn with_var(var: Var, value: impl Into<OsString>) -> Self {
        Self {
            vars: HashMap::from([(OsString::from(var.name()), value.into())]),
            current_dir: None,
        }
    }

    /// The value of `var`, when it is set and not empty.
    pub(crate) fn get(&self, var: Var) -> Option<&OsStr> {
        self.vars
            .get(OsStr::new(var.name()))
            .map(OsString::as_os_str)
            .filter(|value| !value.is_empty())
    }

    /// Every variable, for a program that the person configured and that
    /// runs as they would run it.
    pub(crate) fn vars(&self) -> impl Iterator<Item = (&OsStr, &OsStr)> {
        self.vars
            .iter()
            .map(|(name, value)| (name.as_os_str(), value.as_os_str()))
    }

    /// The working directory, when the process could read it.
    pub(crate) fn current_dir(&self) -> Option<&PathBuf> {
        self.current_dir.as_ref()
    }

    /// `PATH`, or an empty value.
    pub(crate) fn search_path(&self) -> OsString {
        self.get(Var::Path).map(OsStr::to_owned).unwrap_or_default()
    }

    /// The name of the person who runs the command, from `USER`, for the
    /// local principal `local:<name>`. A missing name gives `owner`.
    pub(crate) fn user(&self) -> String {
        self.get(Var::User)
            .and_then(OsStr::to_str)
            .filter(|name| name.bytes().all(|byte| byte.is_ascii_graphic()))
            .unwrap_or("owner")
            .to_owned()
    }
}

#[cfg(test)]
mod tests;
