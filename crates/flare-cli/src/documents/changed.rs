//! The people and groups that a command changed, as a table cell and in JSON.

use crumbkit::Shown;
use crumbkit::schemars::{JsonSchema, Schema, SchemaGenerator};
use crumbkit::serde::{Serialize as _, Serializer};
use std::fmt;

/// The addresses, `team:<name>` and `everyone` that a command changed.
/// JSON holds them as an array. A text cell holds the same array, or `none`
/// when the command changed nobody: crumbkit's table leaves out a column
/// whose cells are all empty, and the text would then not say so.
#[derive(Debug)]
pub(crate) struct Changed(pub(crate) Vec<String>);

impl fmt::Display for Changed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("none");
        }
        f.write_str(&serde_json::to_string(&self.0).map_err(|_| fmt::Error)?)
    }
}

impl Shown for Changed {
    fn json<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }

    fn schema(generator: &mut SchemaGenerator) -> Schema {
        Vec::<String>::json_schema(generator)
    }
}

crumbkit::shown!(Changed);
