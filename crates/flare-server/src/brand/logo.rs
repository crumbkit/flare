//! A brand's logo file, typed from its first bytes.

use super::MAX_LOGO_BYTES;
use hyper::body::Bytes;
use std::fmt;

/// A logo file's type, read from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogoKind {
    Png,
    Webp,
    Svg,
}

/// A logo file: a PNG, WebP or SVG image of at most 64 KiB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    kind: LogoKind,
    bytes: Bytes,
}

/// Why a logo file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoRefusal {
    /// It is longer than 64 KiB.
    Size,
    /// Its first bytes are not those of a PNG, WebP or SVG image.
    Type,
}

impl fmt::Display for LogoRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Size => "a logo is at most 64 KiB",
            Self::Type => "a logo is a PNG, WebP or SVG file",
        })
    }
}

impl std::error::Error for LogoRefusal {}

/// The type of an image whose first bytes are `bytes`. An SVG file is
/// UTF-8 text whose first tag, after an optional XML declaration, comment
/// or byte order mark, is `<svg`. This reads only the start of the file;
/// the browser parses the rest under the logo's sandbox policy.
fn kind(bytes: &[u8]) -> Option<LogoKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(LogoKind::Png);
    }
    if bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(LogoKind::Webp);
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(after) = rest.strip_prefix("<?xml") {
            rest = after.split_once("?>")?.1.trim_start();
        } else if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.split_once("-->")?.1.trim_start();
        } else {
            break;
        }
    }
    let tag = rest.strip_prefix("<svg")?;
    tag.starts_with(|character: char| character.is_whitespace() || character == '>')
        .then_some(LogoKind::Svg)
}

impl TryFrom<Vec<u8>> for Logo {
    type Error = LogoRefusal;

    /// # Errors
    ///
    /// Returns [`LogoRefusal`] for a file over 64 KiB or of another type.
    fn try_from(bytes: Vec<u8>) -> Result<Self, LogoRefusal> {
        if bytes.len() > MAX_LOGO_BYTES {
            return Err(LogoRefusal::Size);
        }
        let kind = kind(&bytes).ok_or(LogoRefusal::Type)?;
        Ok(Self {
            kind,
            bytes: Bytes::from(bytes),
        })
    }
}

impl Logo {
    /// The file's extension, which gives its media type when it is served.
    pub(crate) fn extension(&self) -> &'static str {
        match self.kind {
            LogoKind::Png => "png",
            LogoKind::Webp => "webp",
            LogoKind::Svg => "svg",
        }
    }

    /// The file's bytes.
    pub(crate) fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    /// Whether the file is an SVG image, which is served under its own
    /// sandbox policy.
    pub(crate) fn is_svg(&self) -> bool {
        self.kind == LogoKind::Svg
    }
}
