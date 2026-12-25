//! A reply's body as the harness read it. CI's logs are public, so a body
//! in a failure message prints its length and, for a problem document, its
//! code, and never its text, which can hold a token, a share link or a
//! person's comment.

use std::fmt;
use std::ops::Deref;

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
