//! The saved login: `<state home>/flare/login.json`, which names the server,
//! the token's id and label, and the owner. The token itself is only in the
//! Keychain. crumbkit-durable replaces the file whole with mode 0600 (DUR-1),
//! so a reader sees the old login or the new one.
//!
//! `<state home>/flare/labels.json` maps each server's origin to the label
//! of the last login to it. `flare login` writes it before the exchange, so
//! a login whose token never reaches the Keychain still gives its label to
//! the next login, and the server revokes the lost token then. The file
//! keeps one entry per server ever logged in to and never drops one; it
//! holds at most 64 KiB, and a login that would pass that fails with
//! `flare::state::unusable`, which deleting the file clears.
//!
//! [`StateFile`] reads and writes these two files and the cursors file. A
//! change to `labels.json` or `cursors.json` reads the file and replaces
//! it while it holds the lock file `labels.lock` or `cursors.lock` beside
//! it, so two commands that change one file at once both keep their
//! change. A command waits up to 5 seconds for the lock.
//! Each file is a JSON object whose `version` is 1. A higher version is
//! refused with the words of [`StateError::Newer`], and a file with no
//! version is refused too. The refusal names the one step that repairs the
//! file: upgrading flare, signing in again, or deleting the file.

use crate::codes::{Failed, SharingFailed, StateRepair};
use crate::env::Snapshot;
use crate::origin::ServerOrigin;
use crate::state_home::{StateError, state_home};
use crumbkit_durable::{LockError, Mode, PathLock, write_atomically};
use flare_core::{TokenId, TokenLabel};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// The largest login file flare reads, in bytes.
const MAX_BYTES: u64 = 4096;

/// The largest labels file flare reads or writes, in bytes.
const MAX_LABEL_BYTES: u64 = 64 * 1024;

/// How long a change waits for another command's lock on the same file.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// The version of every file that [`StateFile`] names.
const VERSION: u64 = 1;

/// A state file as it is written: its version, then its content's fields.
#[derive(Serialize)]
struct Versioned<'a, T> {
    version: u64,
    #[serde(flatten)]
    content: &'a T,
}

/// What `flare login` saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Saved {
    /// The server's origin, which is checked when the file is read.
    pub(crate) server: ServerOrigin,
    /// The token's id, which `flare logout` revokes. A file whose id is not
    /// 32 lower-case hexadecimal characters is refused when it is read, so
    /// no other text reaches the path of the revoke.
    #[serde(with = "token_id")]
    pub(crate) token_id: TokenId,
    /// The token's label.
    pub(crate) label: String,
    /// The address the token signs in as.
    pub(crate) owner: String,
}

/// A [`TokenId`] in `login.json`, as its text.
mod token_id {
    use flare_core::TokenId;
    use serde::de::Error as _;
    use serde::{Deserialize as _, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(id: &TokenId, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(id.as_str())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<TokenId, D::Error> {
        let text = String::deserialize(deserializer)?;
        TokenId::try_from(text.as_str()).map_err(D::Error::custom)
    }
}

/// The files that flare keeps in its state directory: this module's two,
/// and `cursors.json`, which `crate::cursors` keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateFile {
    /// `login.json`, the saved login.
    Login,
    /// `labels.json`, the label of the last login to each server.
    Labels,
    /// `cursors.json`, the named activity cursors of `flare activity
    /// --since-last`.
    Cursors,
}

impl StateFile {
    /// The file's path under the state home that `env` names.
    fn path(self, env: &Snapshot) -> Result<PathBuf, Failed> {
        let name = match self {
            Self::Login => "login.json",
            Self::Labels => "labels.json",
            Self::Cursors => "cursors.json",
        };
        Ok(state_home(env)?.join("flare").join(name))
    }

    /// The most bytes flare reads from the file or writes to it.
    const fn limit(self) -> u64 {
        match self {
            Self::Login => MAX_BYTES,
            Self::Labels | Self::Cursors => MAX_LABEL_BYTES,
        }
    }

    /// What a failure calls the file.
    const fn name(self) -> &'static str {
        match self {
            Self::Login => "the saved login",
            Self::Labels => "the login labels file",
            Self::Cursors => "the activity cursors file",
        }
    }

    /// [`Failed::StateUnusable`] for this file at `path`, which the
    /// operating system did not read, write or remove. The message names the
    /// file and starts with its path.
    fn unusable(self, path: &Path, problem: impl std::fmt::Display) -> Failed {
        Failed::StateUnusable {
            path: Some(path.display().to_string()),
            problem: self.problem(path, problem),
        }
    }

    /// [`Failed::StateFileRefused`] for this file at `path`, whose content
    /// is not one that flare reads. Signing in again writes a new login
    /// file, and a labels or cursors file starts again once it is deleted.
    fn refused(self, path: &Path, problem: impl std::fmt::Display) -> Failed {
        let repair = match self {
            Self::Login => StateRepair::SignIn,
            Self::Labels | Self::Cursors => StateRepair::Delete,
        };
        self.repaired_by(repair, path, problem)
    }

    /// [`Failed::StateFileRefused`] for this file at `path`, which `repair`
    /// repairs.
    fn repaired_by(
        self,
        repair: StateRepair,
        path: &Path,
        problem: impl std::fmt::Display,
    ) -> Failed {
        Failed::StateFileRefused {
            path: path.display().to_string(),
            problem: self.problem(path, problem),
            repair,
        }
    }

    /// What a failure says of this file at `path`.
    fn problem(self, path: &Path, problem: impl std::fmt::Display) -> String {
        format!(
            "{} {} could not be used: {problem}",
            self.name(),
            path.display()
        )
    }

    /// The file's content, or `None` when there is no file.
    ///
    /// # Errors
    ///
    /// Returns [`Failed::StateUnusable`] for a file that cannot be read, and
    /// [`Failed::StateFileRefused`] for one that is too long, is not JSON,
    /// has a version other than 1 or has none, or does not hold a `T`.
    pub(crate) fn load<T: DeserializeOwned>(self, env: &Snapshot) -> Result<Option<T>, Failed> {
        let path = self.path(env)?;
        let Some(text) = read_capped(self, &path)? else {
            return Ok(None);
        };
        let refused = |error: serde_json::Error| self.refused(&path, error);
        let mut content: serde_json::Value = serde_json::from_str(&text).map_err(refused)?;
        let version = content
            .as_object_mut()
            .and_then(|fields| fields.remove("version"))
            .and_then(|version| version.as_u64());
        match version {
            Some(VERSION) => serde_json::from_value(content).map(Some).map_err(refused),
            Some(version) if version > VERSION => Err(Failed::StateFileRefused {
                path: path.display().to_string(),
                problem: StateError::Newer { path, version }.to_string(),
                repair: StateRepair::Upgrade,
            }),
            _ => Err(self.refused(&path, "it has no version that flare reads")),
        }
    }

    /// Replaces the file with `content` under version 1.
    ///
    /// # Errors
    ///
    /// Returns [`Failed::StateUnusable`] for a file that cannot be written,
    /// and [`Failed::StateFileRefused`] when it would pass its limit.
    pub(crate) fn store<T: Serialize>(self, env: &Snapshot, content: &T) -> Result<(), Failed> {
        let path = self.path(env)?;
        let versioned = Versioned {
            version: VERSION,
            content,
        };
        let bytes =
            serde_json::to_vec_pretty(&versioned).map_err(|error| self.unusable(&path, error))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > self.limit() {
            let problem = format!("it would pass {} bytes", self.limit());
            return Err(match self {
                // The server gave the content, so signing in again fails too.
                Self::Login => self.repaired_by(StateRepair::CheckServer, &path, problem),
                Self::Labels | Self::Cursors => self.refused(&path, problem),
            });
        }
        write(&path, self, &bytes)
    }

    /// Reads the file, lets `change` change its content, and replaces the
    /// file when `change` returns true, all while it holds the file's lock.
    /// A missing file reads as the default content.
    ///
    /// # Errors
    ///
    /// Returns [`Failed::StateBusy`] when another command holds the lock
    /// for 5 seconds, [`Failed::StateUnusable`] when the lock file cannot be
    /// used, and the failures of [`StateFile::load`],
    /// [`StateFile::store`] and `change`.
    pub(crate) fn update<T, F>(self, env: &Snapshot, change: F) -> Result<(), Failed>
    where
        T: DeserializeOwned + Serialize + Default,
        F: FnOnce(&mut T) -> Result<bool, Failed>,
    {
        let path = self.path(env)?;
        let lock = path.with_extension("lock");
        if let Some(directory) = lock.parent() {
            std::fs::create_dir_all(directory)
                .map_err(|error| directory_uncreatable(directory, error))?;
        }
        let _held = PathLock::acquire(&lock, flare_core::clock::instant() + LOCK_WAIT).map_err(
            |error| match error {
                LockError::Busy { .. } => Failed::StateBusy {
                    file: self.name(),
                    path: path.display().to_string(),
                    seconds: LOCK_WAIT.as_secs(),
                },
                other => Failed::StateUnusable {
                    path: Some(lock.display().to_string()),
                    problem: format!(
                        "{} {} could not be changed: {other}",
                        self.name(),
                        path.display()
                    ),
                },
            },
        )?;
        let mut content = self.load(env)?.unwrap_or_default();
        if change(&mut content)? {
            self.store(env, &content)?;
        }
        Ok(())
    }

    /// [`Failed::StateFileRefused`] for a value in the file that is not
    /// what flare wrote there.
    pub(crate) fn bad_value(self, env: &Snapshot, problem: impl std::fmt::Display) -> Failed {
        match self.path(env) {
            Ok(path) => self.refused(&path, problem),
            Err(failed) => failed,
        }
    }
}

/// The text of `file` at `path`, at most its limit in bytes, or `None`
/// when there is no file.
fn read_capped(file: StateFile, path: &Path) -> Result<Option<String>, Failed> {
    use std::io::{ErrorKind, Read as _};
    let limit = file.limit();
    let opened = match std::fs::File::open(path) {
        Ok(opened) => opened,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file.unusable(path, error)),
    };
    let mut text = String::new();
    opened
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|error| match error.kind() {
            ErrorKind::InvalidData => file.refused(path, error),
            _ => file.unusable(path, error),
        })?;
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > limit {
        return Err(file.refused(path, format!("it is longer than {limit} bytes")));
    }
    Ok(Some(text))
}

/// Replaces `file` at `path` with `bytes`, mode 0600, creating its
/// directory first.
fn write(path: &Path, file: StateFile, bytes: &[u8]) -> Result<(), Failed> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .map_err(|error| directory_uncreatable(directory, error))?;
    }
    write_atomically(path, bytes, Mode::Private).map_err(|error| file.unusable(path, error))
}

/// [`Failed::StateUnusable`] for a state directory that `create_dir_all`
/// could not create.
fn directory_uncreatable(directory: &Path, error: std::io::Error) -> Failed {
    Failed::StateUnusable {
        path: Some(directory.display().to_string()),
        problem: format!(
            "the state directory {} could not be created: {error}",
            directory.display()
        ),
    }
}

/// The content of `labels.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Labels {
    /// The label of the last login to each server, by the server's origin.
    labels: BTreeMap<String, String>,
}

/// The labels file, for a login to `server`.
fn labels(env: &Snapshot, server: &ServerOrigin) -> Result<Labels, Failed> {
    let labels = StateFile::Labels.load(env);
    Ok(labels
        .map_err(|failed| keeping_the_label(failed, server))?
        .unwrap_or_default())
}

/// `failed` of the labels file in a login to `server`. A repair that deletes
/// the file also says how the sign-in keeps the server's label.
fn keeping_the_label(failed: Failed, server: &ServerOrigin) -> Failed {
    match failed {
        Failed::StateFileRefused {
            path,
            problem,
            repair: StateRepair::Delete,
        } => Failed::StateFileRefused {
            path,
            problem,
            repair: StateRepair::DeleteLabels {
                server: server.to_string(),
            },
        },
        other => other,
    }
}

/// The label of the last login to `server`, or `None`. A saved label that
/// no token can have counts as none: an earlier build saved such a label
/// before the server refused it, so no token has it, and the login draws a
/// new one.
///
/// # Errors
///
/// Returns the failures of [`StateFile::load`].
pub(crate) fn label(env: &Snapshot, server: &ServerOrigin) -> Result<Option<TokenLabel>, Failed> {
    Ok(labels(env, server)?
        .labels
        .remove(server.as_str())
        .and_then(|label| TokenLabel::try_from(label.as_str()).ok()))
}

/// Records `label` as the label of the last login to `server`.
///
/// # Errors
///
/// Returns the failures of [`StateFile::update`].
pub(crate) fn remember_label(
    env: &Snapshot,
    server: &ServerOrigin,
    label: &TokenLabel,
) -> Result<(), Failed> {
    StateFile::Labels
        .update(env, |labels: &mut Labels| {
            if labels.labels.get(server.as_str()).map(String::as_str) == Some(label.as_str()) {
                return Ok(false);
            }
            labels
                .labels
                .insert(server.to_string(), label.as_str().to_owned());
            Ok(true)
        })
        .map_err(|failed| keeping_the_label(failed, server))
}

/// The saved login, or `None` when there is none.
///
/// # Errors
///
/// Returns the failures of [`StateFile::load`].
pub(crate) fn load(env: &Snapshot) -> Result<Option<Saved>, Failed> {
    StateFile::Login.load(env)
}

/// Refuses a login file of a later version, which signing in would
/// overwrite. Any other file that flare cannot read passes, because signing
/// in is what repairs it.
///
/// # Errors
///
/// Returns [`Failed::StateFileRefused`].
pub(crate) fn refuse_newer(env: &Snapshot) -> Result<(), Failed> {
    match load(env) {
        Err(
            failed @ Failed::StateFileRefused {
                repair: StateRepair::Upgrade,
                ..
            },
        ) => Err(failed),
        _ => Ok(()),
    }
}

/// The saved login, or [`SharingFailed::LoginNeeded`].
///
/// # Errors
///
/// Returns [`SharingFailed::LoginNeeded`] and the failures of [`load`].
pub(crate) fn required(env: &Snapshot) -> Result<Saved, Failed> {
    load(env)?.ok_or_else(|| SharingFailed::LoginNeeded { server: None }.into())
}

/// Saves `saved`, replacing any earlier login.
///
/// # Errors
///
/// Returns the failures of [`StateFile::store`].
pub(crate) fn store(env: &Snapshot, saved: &Saved) -> Result<(), Failed> {
    StateFile::Login.store(env, saved)
}

/// Removes the saved login. A missing file counts as removed.
///
/// # Errors
///
/// Returns [`Failed::StateUnusable`].
pub(crate) fn forget(env: &Snapshot) -> Result<(), Failed> {
    let file = StateFile::Login;
    let path = file.path(env)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(file.unusable(&path, error)),
    }
}
