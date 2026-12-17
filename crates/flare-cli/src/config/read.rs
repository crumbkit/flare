//! Finding and reading the config file: its path, from `--config`, else
//! `XDG_CONFIG_HOME`, else `HOME`, and its text, at most 64 KiB, which
//! `parse` reads.

use super::{Config, Problem, Site, parse};
use crate::codes::Failed;
use crate::env::{Snapshot, Var};
use std::io::Read as _;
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
/// means loopback only; a missing file that `--config` names is refused.
///
/// # Errors
///
/// Returns [`Failed::ConfigUnreadable`] or [`Failed::ConfigInvalid`].
pub(crate) fn load(given: Option<&Path>, env: &Snapshot) -> Result<Config, Failed> {
    let local = || Config {
        site: Site::Local { oidc: None },
        metrics: false,
        client: None,
    };
    let Some(path) = path(given, env) else {
        return Ok(local());
    };
    let shown = path.display().to_string();
    let unreadable = |problem: String| Failed::ConfigUnreadable {
        path: shown.clone(),
        problem,
    };
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && given.is_none() => {
            return Ok(local());
        }
        Err(error) => return Err(unreadable(error.to_string())),
    };
    let mut text = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| unreadable(error.to_string()))?;
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_BYTES {
        return Err(unreadable(format!("it is longer than {MAX_BYTES} bytes")));
    }
    parse(&text).map_err(|problem: Problem| Failed::ConfigInvalid {
        path: shown.clone(),
        problem: problem.to_string(),
    })
}
