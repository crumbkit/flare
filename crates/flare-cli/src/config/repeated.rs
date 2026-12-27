//! The first key that one object of a config gives twice.
//!
//! A JSON object read into a `serde_json::Value` or a map keeps only the
//! last of two equal keys, so a second `admit` line would silently replace
//! the first. This walk reads the text once, before anything else does,
//! and stops at the second of two equal keys in any object at any depth.
//! It keeps no value, so its refusal can name only the key and its line.

use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::collections::HashSet;
use std::fmt;

/// What the walk of a config's text found wrong.
#[derive(Debug)]
pub(super) enum Walked {
    /// The text is not JSON, at this line and column.
    NotJson {
        /// The line, counted from 1.
        line: usize,
        /// The column, counted from 1.
        column: usize,
    },
    /// An object gives the key at `key` twice, the second time on `line`.
    Repeated {
        /// The key's place, such as `oidc.admit`, `hosted.names.ana` or
        /// `hosted.names["x.y"]` for a key that is not plain.
        key: String,
        /// The line of the second key, counted from 1.
        line: usize,
    },
}

/// Walks `text` and refuses JSON that is malformed or that gives one key
/// twice in one object.
///
/// # Errors
///
/// Returns [`Walked::NotJson`] or [`Walked::Repeated`].
pub(super) fn walk(text: &str) -> Result<(), Walked> {
    let mut repeated = None;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let walked = Walk {
        at: String::new(),
        repeated: &mut repeated,
    }
    .deserialize(&mut deserializer)
    .and_then(|()| deserializer.end());
    match (walked, repeated) {
        (Err(error), Some(key)) => Err(Walked::Repeated {
            key,
            line: error.line(),
        }),
        (Err(error), None) => Err(Walked::NotJson {
            line: error.line(),
            column: error.column(),
        }),
        (Ok(()), _) => Ok(()),
    }
}

/// The walk of one value at the place `at`, which records the place of the
/// first repeated key in `repeated` and then stops.
struct Walk<'r> {
    at: String,
    repeated: &'r mut Option<String>,
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        let mut index = 0_usize;
        loop {
            let seed = Walk {
                at: format!("{}[{index}]", self.at),
                repeated: &mut *self.repeated,
            };
            if items.next_element_seed(seed)?.is_none() {
                return Ok(());
            }
            index += 1;
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            let at = place(&self.at, &key);
            if !seen.insert(key) {
                *self.repeated = Some(at);
                return Err(de::Error::custom("a key is given twice"));
            }
            map.next_value_seed(Walk {
                at,
                repeated: &mut *self.repeated,
            })?;
        }
        Ok(())
    }
}

/// Whether `key` is plain: letters, digits, hyphens and underscores, and
/// not empty.
pub(super) fn plain(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// The place of `key` in the object at `at`: `at.key` for a key of
/// letters, digits, hyphens and underscores, and `at["key"]`, with every
/// other character escaped, for any other key.
pub(super) fn place(at: &str, key: &str) -> String {
    match (plain(key), at.is_empty()) {
        (true, true) => key.to_owned(),
        (true, false) => format!("{at}.{key}"),
        (false, _) => format!("{at}[\"{}\"]", key.escape_default()),
    }
}

#[cfg(test)]
mod tests;
