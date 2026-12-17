//! The activity cursors this computer keeps for `flare activity
//! --since-last`: the `cursors` of `<state home>/flare/cursors.json` maps
//! each server's origin to its named cursors and each name to the position
//! last read.
//!
//! A cursor only moves forward. The file holds at most 64 KiB; a save that
//! would pass that fails with `flare::state::unusable`, which deleting the
//! file clears. The server keeps its own cursors under the same names, and
//! a call reads from the larger of the two.

use crate::codes::Failed;
use crate::env::Snapshot;
use crate::login::saved::StateFile;
use flare_contract::Cursor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file this module keeps.
const FILE: StateFile = StateFile::Cursors;

/// The content of the file.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    /// Each server's named cursors, as cursor text.
    cursors: BTreeMap<String, BTreeMap<String, String>>,
}

fn load(env: &Snapshot) -> Result<Saved, Failed> {
    Ok(FILE.load(env)?.unwrap_or_default())
}

/// The cursor saved under `name` for `server`, or `None`.
///
/// # Errors
///
/// Returns the failures of [`StateFile::load`], and
/// [`Failed::StateFileRefused`] for text that is not a cursor.
pub(crate) fn read(env: &Snapshot, server: &str, name: &str) -> Result<Option<Cursor>, Failed> {
    load(env)?
        .cursors
        .get(server)
        .and_then(|names| names.get(name))
        .map(|text| Cursor::try_from(text.as_str()).map_err(|error| FILE.bad_value(env, error)))
        .transpose()
}

/// Saves `cursor` under `name` for `server`, unless a larger one is saved.
///
/// # Errors
///
/// Returns the failures of [`read`] and [`StateFile::store`].
pub(crate) fn save(env: &Snapshot, server: &str, name: &str, cursor: Cursor) -> Result<(), Failed> {
    if read(env, server, name)?.is_some_and(|saved| saved >= cursor) {
        return Ok(());
    }
    let mut saved = load(env)?;
    saved
        .cursors
        .entry(server.to_owned())
        .or_default()
        .insert(name.to_owned(), cursor.to_string());
    FILE.store(env, &saved)
}
