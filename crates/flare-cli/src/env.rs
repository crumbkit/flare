//! The environment snapshot: the variables and the working directory,
//! read once when the command starts (BASE-6). Every other module reads
//! them from here, and reads only the variables that [`Var`] names, which
//! docs/environment.md lists.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::Command;

/// Declares [`Var`], its [`Var::ALL`] and its [`Var::name`] from one list,
/// so a new variable is in `ALL` by construction and the page test covers
/// it.
macro_rules! vars {
    ($($(#[doc = $doc:literal])* $variant:ident => $name:literal,)*) => {
        /// A variable that the command reads. docs/environment.md lists
        /// each one with its purpose, its form, and what happens when it is
        /// unset, empty or not usable, and a test checks that the page
        /// names every one.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Var {
            $($(#[doc = $doc])* $variant,)*
        }

        impl Var {
            /// Every variable, in the order of docs/environment.md.
            #[cfg(test)]
            pub(crate) const ALL: &[Self] = &[$(Self::$variant),*];

            /// The variable's name.
            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

vars! {
    /// `FLARE_BOARD`: the board program.
    Board => "FLARE_BOARD",
    /// `FLARE_KEYCHAIN`: the program that stores the CLI token.
    Keychain => "FLARE_KEYCHAIN",
    /// `FLARE_OPENER`: the program that opens a page in the browser.
    Opener => "FLARE_OPENER",
    /// `HOME`: the home folder.
    Home => "HOME",
    /// `PATH`: the folders searched for `board` and `xdg-open`.
    Path => "PATH",
    /// `USER`: the name in the local principal `local:<name>`.
    User => "USER",
    /// `XDG_CONFIG_HOME`: the folder that holds `flare/config.json`.
    XdgConfigHome => "XDG_CONFIG_HOME",
    /// `XDG_STATE_HOME`: the folder that holds flare's state.
    XdgStateHome => "XDG_STATE_HOME",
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

    /// Gives `command` exactly the variables of this snapshot, for a
    /// program that the person configured and that runs as they would run
    /// it, such as the token command. The variables pass to the program
    /// without flare reading them, so flare itself still reads only the
    /// variables that [`Var`] names.
    pub(crate) fn hand_to<'c>(&self, command: &'c mut Command) -> &'c mut Command {
        command.env_clear().envs(&self.vars)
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
