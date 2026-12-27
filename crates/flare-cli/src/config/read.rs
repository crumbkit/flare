//! Finding and reading the config file: its path, from `--config`, else
//! `XDG_CONFIG_HOME`, else `HOME`, and its text, at most 64 KiB, which
//! `parse` reads.

use super::{Config, Problem, parse};
use crate::bounded;
use crate::codes::Failed;
use crate::env::{Snapshot, Var};
use std::path::{Path, PathBuf};

/// The config file's path: `given`, else under `XDG_CONFIG_HOME`, else
/// under `HOME`. `None` when neither variable is an absolute path.
pub(crate) fn path(given: Option<&Path>, env: &Snapshot) -> Option<PathBuf> {
    if let Some(given) = given {
        return Some(given.to_path_buf());
    }
    let absolute = |name| {
        env.get(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute(Var::XdgConfigHome)
        .or_else(|| absolute(Var::Home).map(|home| home.join(".config")))
        .map(|base| base.join("flare").join("config.json"))
}

/// The largest config file flare reads, in bytes.
const MAX_BYTES: u64 = 64 * 1024;

/// Reads and parses the config file. A missing file at the default path
/// means a config with no section; a missing file that `--config` names is
/// refused.
///
/// # Errors
///
/// Returns [`Failed::ConfigUnreadable`] or [`Failed::ConfigInvalid`].
pub(crate) fn load(given: Option<&Path>, env: &Snapshot) -> Result<Config, Failed> {
    let empty = || Config {
        site: None,
        metrics: false,
        client: None,
    };
    let Some(path) = path(given, env) else {
        return Ok(empty());
    };
    let shown = path.display().to_string();
    let unreadable = |problem: String| Failed::ConfigUnreadable {
        path: shown.clone(),
        problem,
    };
    let text = match bounded::text(&path, MAX_BYTES) {
        Ok(text) => text,
        Err(bounded::Error::Io(error))
            if error.kind() == std::io::ErrorKind::NotFound && given.is_none() =>
        {
            return Ok(empty());
        }
        Err(error) => return Err(unreadable(error.to_string())),
    };
    parse(&text).map_err(|problem: Problem| Failed::ConfigInvalid {
        path: shown.clone(),
        problem: problem.to_string(),
    })
}
