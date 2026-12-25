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
use flare_core::CursorName;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The file this module keeps.
const FILE: StateFile = StateFile::Cursors;

/// The content of the file. Reading it checks the JSON type of every
/// value and parses every name and cursor, so content that is not one is
/// refused when the file is read, with a fixed sentence that quotes none
/// of it.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(try_from = "Value")]
struct Saved {
    /// Each server's named cursors, keyed by the server's origin.
    cursors: BTreeMap<String, BTreeMap<CursorName, Cursor>>,
}

impl TryFrom<Value> for Saved {
    type Error = String;

    fn try_from(content: Value) -> Result<Self, String> {
        let Value::Object(mut fields) = content else {
            return Err(String::from("it is not a map of fields"));
        };
        let Some(servers) = fields.remove("cursors") else {
            return Err(String::from("it has no cursors field"));
        };
        if !fields.is_empty() {
            return Err(String::from("it holds a field other than cursors"));
        }
        let Value::Object(servers) = servers else {
            return Err(String::from(
                "its cursors field is not a map of server origins to named cursors",
            ));
        };
        let mut cursors = BTreeMap::new();
        for (server, names) in servers {
            let Value::Object(names) = names else {
                return Err(String::from(
                    "a server in its cursors field does not hold a map of names to cursors",
                ));
            };
            let mut named = BTreeMap::new();
            for (name, cursor) in names {
                let Value::String(cursor) = cursor else {
                    return Err(String::from("a cursor in its cursors field is not text"));
                };
                // Neither parse error repeats the text it refuses.
                let name =
                    CursorName::try_from(name.as_str()).map_err(|error| error.to_string())?;
                let cursor =
                    Cursor::try_from(cursor.as_str()).map_err(|error| error.to_string())?;
                named.insert(name, cursor);
            }
            cursors.insert(server, named);
        }
        Ok(Self { cursors })
    }
}

fn load(env: &Snapshot) -> Result<Saved, Failed> {
    Ok(FILE.load(env)?.unwrap_or_default())
}

/// The cursor saved under `name` for `server`, or `None`.
///
/// # Errors
///
/// Returns the failures of [`StateFile::load`], which refuses a file that
/// holds a name or cursor that does not parse.
pub(crate) fn read(
    env: &Snapshot,
    server: &ServerOrigin,
    name: &CursorName,
) -> Result<Option<Cursor>, Failed> {
    Ok(load(env)?
        .cursors
        .get(server.as_str())
        .and_then(|names| names.get(name))
        .copied())
}

/// Saves `cursor` under `name` for `server`, unless a larger one is saved.
/// It holds the file's lock from its one read to the write.
///
/// # Errors
///
/// Returns the failures of [`StateFile::update`], which refuses a file
/// that holds a name or cursor that does not parse.
pub(crate) fn save(
    env: &Snapshot,
    server: &ServerOrigin,
    name: &CursorName,
    cursor: Cursor,
) -> Result<(), Failed> {
    FILE.update(env, |saved: &mut Saved| {
        let names = saved.cursors.entry(server.to_string()).or_default();
        if names.get(name).is_some_and(|earlier| *earlier >= cursor) {
            return Ok(false);
        }
        names.insert(name.clone(), cursor);
        Ok(true)
    })
}

#[cfg(test)]
pub(crate) mod tests;
