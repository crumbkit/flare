//! A deployment's brand: the name, logos, header links and accent colour
//! that [`App::with_brand`](crate::App::with_brand) puts on every flare
//! page. Each value is checked when it is made, because the operator's
//! config reaches every reader's page: a name and a label are plain text
//! that the pages escape, a link is an https address, an accent is a hex
//! colour, and a logo is a PNG, WebP or SVG file of at most 64 KiB.
//!
//! [`Branding`] is the brand as the server uses it: the stylesheet with the
//! brand's rules appended and an address that changes with them, and the
//! logo files under names that hold a hash of their bytes, so a browser
//! caches each for a year. Without a brand, every page is as it was:
//! "flare", flare's blue and `/flare/style.css`.

mod branding;
pub(crate) mod colour;
mod link;
mod logo;

pub(crate) use branding::Branding;
pub use link::{BrandLink, LinkRefusal};
pub use logo::{Logo, LogoRefusal};
use std::fmt;

/// The most header links a brand holds.
pub const MAX_LINKS: usize = 6;

/// The largest logo file, in bytes.
pub const MAX_LOGO_BYTES: usize = 64 * 1024;

/// The longest name, in characters.
const MAX_NAME: usize = 40;

/// The longest link label, in characters.
const MAX_LABEL: usize = 24;

/// Whether `text` holds `1..=most` characters and no control character.
fn plain(text: &str, most: usize) -> bool {
    let count = text.chars().count();
    (1..=most).contains(&count) && !text.chars().any(char::is_control)
}

/// The deployment's name, which replaces "flare" in each page's header,
/// band and title: 1 to 40 characters with no control character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandName(String);

/// A name that is empty, longer than 40 characters or holds a control
/// character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotBrandName;

impl fmt::Display for NotBrandName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a name is 1 to 40 characters with no control character")
    }
}

impl std::error::Error for NotBrandName {}

impl std::str::FromStr for BrandName {
    type Err = NotBrandName;

    /// # Errors
    ///
    /// Returns [`NotBrandName`] for an empty or long name, or one with a
    /// control character.
    fn from_str(text: &str) -> Result<Self, NotBrandName> {
        plain(text, MAX_NAME)
            .then(|| Self(text.to_owned()))
            .ok_or(NotBrandName)
    }
}
flare_core::try_from_str!(BrandName);

impl BrandName {
    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The accent colour, a six-digit hex colour such as `#2b7a63`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accent {
    rgb: (u8, u8, u8),
}

/// An accent that is not `#` and six hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAccent;

impl fmt::Display for NotAccent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an accent is # and six hex digits, such as #2b7a63")
    }
}

impl std::error::Error for NotAccent {}

impl std::str::FromStr for Accent {
    type Err = NotAccent;

    /// # Errors
    ///
    /// Returns [`NotAccent`] for anything but `#` and six hex digits.
    fn from_str(text: &str) -> Result<Self, NotAccent> {
        let digits = text.strip_prefix('#').ok_or(NotAccent)?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(NotAccent);
        }
        let channel = |at: usize| {
            digits
                .get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or(NotAccent)
        };
        Ok(Self {
            rgb: (channel(0)?, channel(2)?, channel(4)?),
        })
    }
}
flare_core::try_from_str!(Accent);

/// Too many header links: a brand holds at most [`MAX_LINKS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyLinks;

impl fmt::Display for TooManyLinks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "a brand holds at most {MAX_LINKS} links")
    }
}

impl std::error::Error for TooManyLinks {}

/// A deployment's brand. Each part is optional; the default brand is
/// flare's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Brand {
    name: Option<BrandName>,
    logo: Option<Logo>,
    logo_dark: Option<Logo>,
    accent: Option<Accent>,
    links: Vec<BrandLink>,
}

impl Brand {
    /// The same brand with `name` in place of "flare".
    #[must_use]
    pub fn with_name(mut self, name: BrandName) -> Self {
        self.name = Some(name);
        self
    }

    /// The same brand with `logo` beside the name.
    #[must_use]
    pub fn with_logo(mut self, logo: Logo) -> Self {
        self.logo = Some(logo);
        self
    }

    /// The same brand with `logo` beside the name in the dark theme.
    #[must_use]
    pub fn with_logo_dark(mut self, logo: Logo) -> Self {
        self.logo_dark = Some(logo);
        self
    }

    /// The same brand with `accent` in place of flare's blue.
    #[must_use]
    pub fn with_accent(mut self, accent: Accent) -> Self {
        self.accent = Some(accent);
        self
    }

    /// The same brand with `links` after the name, in order.
    ///
    /// # Errors
    ///
    /// Returns [`TooManyLinks`] for more than [`MAX_LINKS`] links.
    pub fn with_links(mut self, links: Vec<BrandLink>) -> Result<Self, TooManyLinks> {
        if links.len() > MAX_LINKS {
            return Err(TooManyLinks);
        }
        self.links = links;
        Ok(self)
    }
}

#[cfg(test)]
mod tests;
