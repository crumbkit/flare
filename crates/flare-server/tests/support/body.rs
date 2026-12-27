//! A reply's body as the harness read it. CI's logs are public, so a body
//! in a failure message prints its length and, for a problem document, its
//! code, and never its text, which can hold a token, a share link or a
//! person's comment.

use std::fmt;
use std::ops::{Deref, DerefMut};

/// The body of a reply as text. A test reads the text through `Deref` to
/// `str`; `Display` and `Debug` print only its length and problem code.
#[derive(Clone, PartialEq, Eq)]
pub struct Body(String);

impl Body {
    /// The body whose text is `text`.
    pub fn new(text: String) -> Self {
        Self(text)
    }

    /// The body's text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The problem code in the body, from JSON or from the HTML document's
    /// `data-code` attribute.
    pub fn code(&self) -> Option<String> {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&self.0) {
            return value["code"].as_str().map(str::to_owned);
        }
        let start = self.0.find("data-code=\"")? + "data-code=\"".len();
        let rest = &self.0[start..];
        Some(rest[..rest.find('"')?].to_owned())
    }
}

impl Deref for Body {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Body {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for Body {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Body {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for Body {
    fn eq(&self, other: &String) -> bool {
        &self.0 == other
    }
}

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a body of {} bytes", self.0.len())?;
        if let Some(code) = self.code() {
            write!(f, " with the problem code {code}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A reply's body parsed as JSON, as [`crate::api::Api::read`] and
/// [`crate::api::Api::json`] return it. A test reads the value through
/// `Deref` to [`serde_json::Value`]; `Display` and `Debug` print only its
/// shape and problem code, so a failure message that names the whole reply
/// prints neither a token nor a person's words.
#[derive(Clone, PartialEq)]
pub struct Json(serde_json::Value);

impl Json {
    /// The parsed body `value`.
    pub fn new(value: serde_json::Value) -> Self {
        Self(value)
    }

    /// `text` parsed as JSON, or `null` when it is not JSON.
    pub fn parse(text: &str) -> Self {
        Self(serde_json::from_str(text).unwrap_or(serde_json::Value::Null))
    }

    /// `text` parsed as JSON. A test that needs JSON fails when it is not,
    /// naming the text's length and not the text.
    pub fn of(text: &str) -> Self {
        match serde_json::from_str(text) {
            Ok(value) => Self(value),
            Err(_) => panic!("the body of {} bytes is not JSON", text.len()),
        }
    }

    /// The value as JSON text, for a test that searches it. `to_string`
    /// gives the shape that `Display` prints, not the text.
    pub fn text(&self) -> String {
        self.0.to_string()
    }

    /// The value, for a test that hands it on whole.
    pub fn into_value(self) -> serde_json::Value {
        self.0
    }
}

impl Deref for Json {
    type Target = serde_json::Value;

    fn deref(&self) -> &serde_json::Value {
        &self.0
    }
}

/// A test may edit the value, such as removing a key before it compares two
/// replies; `Display` and `Debug` still print only the shape and code.
impl DerefMut for Json {
    fn deref_mut(&mut self) -> &mut serde_json::Value {
        &mut self.0
    }
}

impl PartialEq<serde_json::Value> for Json {
    fn eq(&self, other: &serde_json::Value) -> bool {
        self.0 == *other
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use serde_json::Value;
        match &self.0 {
            Value::Object(map) => write!(f, "a JSON object of {} keys", map.len())?,
            Value::Array(items) => write!(f, "a JSON list of {} items", items.len())?,
            Value::Null => write!(f, "no JSON body")?,
            Value::Bool(_) => write!(f, "a JSON boolean")?,
            Value::Number(_) => write!(f, "a JSON number")?,
            Value::String(_) => write!(f, "a JSON string")?,
        }
        if let Some(code) = self.0["code"].as_str() {
            write!(f, " with the problem code {code}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
