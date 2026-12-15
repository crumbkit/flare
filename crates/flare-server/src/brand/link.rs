//! A brand's header link: a label and an https address.

use super::{MAX_LABEL, plain};
use std::fmt;
use url::Url;

/// One header link: a label and an https address, opened in a new tab
/// when `new_tab` is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandLink {
    label: String,
    href: String,
    new_tab: bool,
}

/// Which part of a link was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// The label is empty, longer than 24 characters, or holds a control
    /// character.
    Label,
    /// The address is not an https URL with a host and no user name or
    /// password.
    Href,
}

impl fmt::Display for LinkRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Label => "a label is 1 to 24 characters with no control character",
            Self::Href => "an address is an https URL with a host and no user name or password",
        })
    }
}

impl std::error::Error for LinkRefusal {}

impl BrandLink {
    /// The link to `href` labelled `label`.
    ///
    /// # Errors
    ///
    /// Returns [`LinkRefusal`] naming the refused part.
    pub fn new(label: &str, href: &str, new_tab: bool) -> Result<Self, LinkRefusal> {
        if !plain(label, MAX_LABEL) {
            return Err(LinkRefusal::Label);
        }
        // The URL parser drops tabs and line breaks, so a raw one is
        // refused before parsing.
        if href.chars().any(char::is_control) || !href.starts_with("https://") {
            return Err(LinkRefusal::Href);
        }
        let url = Url::parse(href).map_err(|_| LinkRefusal::Href)?;
        let safe = url.scheme() == "https"
            && url.host_str().is_some_and(|host| !host.is_empty())
            && url.username().is_empty()
            && url.password().is_none();
        if !safe {
            return Err(LinkRefusal::Href);
        }
        Ok(Self {
            label: label.to_owned(),
            href: url.into(),
            new_tab,
        })
    }

    /// The label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The address, as the URL parser normalised it.
    #[must_use]
    pub fn href(&self) -> &str {
        &self.href
    }

    /// Whether the link opens in a new tab.
    #[must_use]
    pub fn new_tab(&self) -> bool {
        self.new_tab
    }
}
