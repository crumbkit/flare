//! Trusted markup, the escaping that builds it and the stylesheet.

use std::fmt;

/// HTML markup that only this crate builds.
///
/// Every value that reaches it from outside the crate, such as a record
/// field, a label or a message, is escaped first, so a holder of an `Html`
/// may put it in a document as it is. [`Html::text`] is the one public way
/// to build one, and it escapes its text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Html(String);

impl Html {
    /// Escaped text: `&`, `<`, `>`, `"` and `'` become character
    /// references and NUL becomes U+FFFD, so the result is safe in element
    /// content and in a quoted attribute value.
    #[must_use]
    pub fn text(text: &str) -> Self {
        let mut out = String::with_capacity(text.len());
        escape_into(&mut out, text);
        Self(out)
    }

    /// Markup this crate built, with every outside value escaped.
    pub(crate) fn trusted(markup: String) -> Self {
        Self(markup)
    }

    /// The markup.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The markup, as an owned string.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }

    /// Appends other markup.
    pub fn push(&mut self, other: &Html) {
        self.0.push_str(&other.0);
    }
}

impl fmt::Display for Html {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The stylesheet of the page document, the edit form and the conflict view:
/// board-ui's light and dark custom properties, flare's chrome properties
/// and the rules for the class names this crate writes. It holds no `<` and
/// no outside URL.
#[must_use]
pub fn stylesheet() -> &'static str {
    include_str!("../assets/flare.css")
}

/// Appends `text` to `out` with `&`, `<`, `>`, `"` and `'` escaped and NUL
/// replaced by U+FFFD.
pub(crate) fn escape_into(out: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\0' => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests;
