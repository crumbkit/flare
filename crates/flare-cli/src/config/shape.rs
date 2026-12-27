//! The wording of a refusal that serde gives while it reads a config into
//! flare's types. serde's own text can repeat a value from the file, such
//! as `invalid type: string "yes", expected a boolean`, so a refusal here
//! names the key path and what the key must be, and nothing from its
//! value.
//!
//! The path is written as config/repeated.rs writes a place: a plain key
//! after a dot, any other key quoted and escaped, and a list item as
//! `[index]`. The three serde shapes that hold a value, a wrong type, a
//! wrong value and an unknown variant, become `<path> must be <kind>`.
//! serde's messages for a missing, unknown or repeated field and for a
//! wrong length name only keys and counts, and the refusals of
//! `hosted.stores` hold no values; these keep their text after
//! `<path>: `, with a key that is not plain quoted and escaped. Any other
//! message becomes `<path> is not valid`.

use super::repeated::{place, plain};
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_path_to_error::{Path, Segment};

/// The serde messages that hold a value; each ends with `, expected
/// <what>`.
const HOLDS_A_VALUE: [&str; 3] = ["invalid type: ", "invalid value: ", "unknown variant "];

/// The serde messages that name only keys or counts.
const NAMES_KEYS: [&str; 4] = [
    "missing field `",
    "unknown field `",
    "duplicate field `",
    "invalid length ",
];

/// Reads `value` into `T`.
///
/// # Errors
///
/// Returns the refusal, naming the key path and repeating no value.
pub(super) fn read<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_path_to_error::deserialize(value)
        .map_err(|error| worded(error.path(), &error.inner().to_string()))
}

/// The refusal of `message`, which serde gave at `path`.
fn worded(path: &Path, message: &str) -> String {
    let (at, last_key) = written(path);
    let at = if at.is_empty() {
        "the config".to_owned()
    } else {
        at
    };
    if HOLDS_A_VALUE.iter().any(|shape| message.starts_with(shape)) {
        return match message
            .rsplit_once(", expected ")
            .and_then(|(_, what)| kind(what))
        {
            Some(kind) => format!("{at} must be {kind}"),
            None => format!("{at} is not valid"),
        };
    }
    let mut keys = path.iter().map(|segment| match segment {
        Segment::Map { key } => key.as_str(),
        _ => "",
    });
    let stores = keys.next() == Some("hosted") && keys.next() == Some("stores");
    if !stores && !NAMES_KEYS.iter().any(|shape| message.starts_with(shape)) {
        return format!("{at} is not valid");
    }
    let message = match last_key {
        Some(key) if !plain(key) => message.replacen(&format!("`{key}`"), &quoted(key), 1),
        _ => message.to_owned(),
    };
    format!("{at}: {}", one_line(&message))
}

/// The key path of `path` as a refusal writes it, and its last key.
fn written(path: &Path) -> (String, Option<&str>) {
    let mut at = String::new();
    let mut last_key = None;
    for segment in path.iter() {
        match segment {
            Segment::Map { key } | Segment::Enum { variant: key } => {
                at = place(&at, key);
                last_key = Some(key.as_str());
            }
            Segment::Seq { index } => at.push_str(&format!("[{index}]")),
            Segment::Unknown => at.push_str("[?]"),
        }
    }
    (at, last_key)
}

/// `key` quoted, with every character that is not plain text escaped.
fn quoted(key: &str) -> String {
    format!("\"{}\"", key.escape_default())
}

/// `text` with each control character escaped, so it prints on one line.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                character.escape_default().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

/// What serde's `expected` text asks for, in flare's words, or `None` for
/// a text flare does not know.
fn kind(expected: &str) -> Option<String> {
    let kind = match expected {
        "a boolean" => "true or false",
        "a string" => "text",
        "a sequence" => "a list",
        "a map" => "an object",
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => "a whole number of 0 or more",
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" => "a whole number",
        "f32" | "f64" => "a number",
        _ if expected.starts_with("struct ") || expected.starts_with("a table ") => "an object",
        _ if variants(expected) => return Some(expected.to_owned()),
        _ => return None,
    };
    Some(kind.to_owned())
}

/// Whether `expected` lists variant names, such as ``one of `a`, `b` ``,
/// which are flare's own words and hold nothing from the file.
fn variants(expected: &str) -> bool {
    let names = expected.strip_prefix("one of ").unwrap_or(expected);
    names.starts_with('`')
        && names
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'`' | b'_' | b',' | b' '))
}
