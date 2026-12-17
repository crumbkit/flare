//! The activity cursors this computer keeps for `flare activity
//! --since-last`: the `cursors` of `<state home>/flare/cursors.json` maps
//! each server's origin to its named cursors and each name to the position
//! last read.
//!
//! A cursor only moves forward. The file holds at most 64 KiB; a save that
//! would pass that fails with `flare::state::unusable`, which deleting the
//! file clears. A save holds `cursors.lock` from its read to its write, so
//! two commands that save at once both keep their cursor. The server keeps
//! its own cursors under the same names, and a call reads from the larger
//! of the two.

use crate::codes::Failed;
use crate::env::Snapshot;
use crate::login::saved::StateFile;
use crate::origin::ServerOrigin;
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
pub(crate) fn read(
    env: &Snapshot,
    server: &ServerOrigin,
    name: &str,
) -> Result<Option<Cursor>, Failed> {
    load(env)?
        .cursors
        .get(server.as_str())
        .and_then(|names| names.get(name))
        .map(|text| Cursor::try_from(text.as_str()).map_err(|error| FILE.bad_value(env, error)))
        .transpose()
}

/// Saves `cursor` under `name` for `server`, unless a larger one is saved.
/// It holds the file's lock from the read to the write.
///
/// # Errors
///
/// Returns the failures of [`StateFile::update`], and
/// [`Failed::StateFileRefused`] for saved text that is not a cursor.
pub(crate) fn save(
    env: &Snapshot,
    server: &ServerOrigin,
    name: &str,
    cursor: Cursor,
) -> Result<(), Failed> {
    FILE.update(env, |saved: &mut Saved| {
        let names = saved.cursors.entry(server.to_string()).or_default();
        if let Some(text) = names.get(name) {
            let earlier =
                Cursor::try_from(text.as_str()).map_err(|error| FILE.bad_value(env, error))?;
            if earlier >= cursor {
                return Ok(false);
            }
        }
        names.insert(name.to_owned(), cursor.to_string());
        Ok(true)
    })
}
